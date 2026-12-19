//! The noise filter of the microphone (WP-MD4, `docs/workplan/WP-MD4.md`).
//!
//! [`MicDenoiser`] runs RNNoise (`nnnoiseless`, a pure Rust port) on the microphone samples
//! before they reach the mixer, so the clip mix, the `Mic` track and the editor all get the
//! cleaned sound. RNNoise takes frames of [`DENOISE_FRAME`] mono samples at 48 kHz (10 ms). The
//! filter averages the channels of the microphone to mono, buffers up to 1 frame, and gives each
//! cleaned frame 1 frame later than its input ([`DENOISE_DELAY_FRAMES`]).
//!
//! The delay does not reach the clip: [`MicDenoiser::held_frames`] gives the frames that the
//! filter holds, and the caller stamps the output with the time of its input
//! ([`push_packet`]). The sound only reaches the mixer 10 to 20 ms later, well inside the
//! wait of the realtime mix for late packets.

use fn8_types::Ticks;
use nnnoiseless::DenoiseState;

use crate::capture::SAMPLE_RATE;
use crate::mixer::{MultiStreamMixer, StreamId};
use crate::talk::MicGate;

/// The frame of RNNoise: 480 mono samples, 10 ms at 48 kHz.
pub(crate) const DENOISE_FRAME: usize = DenoiseState::FRAME_SIZE;

/// RNNoise gives the cleaned sound of an input frame with the next frame (its overlap-add
/// window). The filter drops this many output samples at the start, so output sample `n` is
/// input sample `n`.
pub(crate) const DENOISE_DELAY_FRAMES: usize = DENOISE_FRAME;

/// RNNoise works on the range of 16-bit PCM, fn8 on -1.0 to 1.0.
const PCM_SCALE: f32 = 32_768.0;

/// After this many input frames of only zeros (250 ms: a mute key, or WASAPI silent packets),
/// the filter gives zeros without running RNNoise. Its state decays into subnormal floats on
/// digital silence, and each frame on subnormals is slow on some CPUs.
const SILENT_FRAMES_TO_SKIP: u32 = 25;

/// The largest input sample magnitude the filter takes, as the mixer takes
/// (`MultiStreamMixer`): a larger value is clamped, a value that is not finite becomes 0.
const INPUT_LIMIT: f32 = 100.0;

/// The noise filter of one microphone stream. A new stream gets a new filter.
pub(crate) struct MicDenoiser {
    state: Box<DenoiseState<'static>>,
    /// The mono input of the next frame, in the range of 16-bit PCM.
    input: Vec<f32>,
    /// The cleaned frame of the last [`DenoiseState::process_frame`].
    output: Vec<f32>,
    /// The mono frames taken in.
    frames_in: u64,
    /// The mono frames given out.
    frames_out: u64,
    /// The output samples still to drop at the start ([`DENOISE_DELAY_FRAMES`]).
    skip: usize,
    /// The input frames of only zeros in a row, up to [`SILENT_FRAMES_TO_SKIP`].
    zero_frames: u32,
}

impl MicDenoiser {
    /// A filter with no input yet.
    pub(crate) fn new() -> MicDenoiser {
        MicDenoiser {
            state: DenoiseState::new(),
            input: Vec::with_capacity(DENOISE_FRAME),
            output: vec![0.0; DENOISE_FRAME],
            frames_in: 0,
            frames_out: 0,
            skip: DENOISE_DELAY_FRAMES,
            zero_frames: 0,
        }
    }

    /// The frames taken in that the filter has not given out yet: at most
    /// `DENOISE_FRAME + DENOISE_DELAY_FRAMES - 1`.
    pub(crate) fn held_frames(&self) -> usize {
        // The difference is below 2 frames, so it fits.
        (self.frames_in - self.frames_out) as usize
    }

    /// Takes `samples` (interleaved, `channels` per frame, -1.0 to 1.0), averages each frame to
    /// mono, and appends the cleaned mono samples that are ready to `out` (cleared first). The
    /// first appended sample is the input frame [`MicDenoiser::held_frames`] before the first
    /// frame of `samples`. A sample that is not finite counts as 0. After
    /// [`SILENT_FRAMES_TO_SKIP`] frames of only zeros, the output is zeros and RNNoise does not
    /// run, up to the next frame with a sample that is not 0.
    pub(crate) fn process(&mut self, samples: &[f32], channels: u16, out: &mut Vec<f32>) {
        out.clear();
        let channels = usize::from(channels.max(1));
        let scale = PCM_SCALE / channels as f32;
        let sanitize = |s: f32| {
            if s.is_finite() {
                s.clamp(-INPUT_LIMIT, INPUT_LIMIT)
            } else {
                0.0
            }
        };
        for frame in samples.chunks_exact(channels) {
            self.input
                .push(frame.iter().map(|&s| sanitize(s)).sum::<f32>() * scale);
            self.frames_in += 1;
            if self.input.len() < DENOISE_FRAME {
                continue;
            }
            if self.input.iter().all(|&s| s == 0.0) {
                self.zero_frames = (self.zero_frames + 1).min(SILENT_FRAMES_TO_SKIP);
            } else {
                self.zero_frames = 0;
            }
            if self.zero_frames >= SILENT_FRAMES_TO_SKIP {
                self.output.fill(0.0);
            } else {
                self.state.process_frame(&mut self.output, &self.input);
            }
            self.input.clear();
            let skip = self.skip.min(DENOISE_FRAME);
            self.skip -= skip;
            out.extend(self.output[skip..].iter().map(|s| s / PCM_SCALE));
            self.frames_out += (DENOISE_FRAME - skip) as u64;
        }
    }
}

/// The duration of `frames` at [`SAMPLE_RATE`].
fn frames_to_ticks(frames: usize) -> Ticks {
    Ticks(frames as i64 * Ticks::PER_SECOND / i64::from(SAMPLE_RATE))
}

/// The steps of the microphone before the mixer, in this order: the noise filter (WP-MD4)
/// and the push-to-talk gate (WP-MD5). Every other stream has neither.
pub(crate) struct MicSteps<'a> {
    /// The noise filter, when `audio.noise_suppression` is on.
    pub(crate) denoise: Option<&'a mut MicDenoiser>,
    /// The push-to-talk gate.
    pub(crate) gate: Option<&'a mut MicGate>,
}

/// Pushes one packet of a capture stream into `mixer` under `id`. `time`: the QPC time of its
/// first frame, `None` when WASAPI gives no valid time (the packet then follows the last
/// one). Without `steps` the samples go in as they are. With the noise filter, the cleaned
/// mono samples go in with the time of their input, so the filter adds no delay to the clip.
/// The push-to-talk gate then works on the cleaned samples, or on a copy of the packet; while
/// it passes the packet unchanged, no copy is made.
pub(crate) fn push_packet(
    mixer: &mut MultiStreamMixer,
    id: StreamId,
    time: Option<Ticks>,
    samples: &[f32],
    channels: u16,
    steps: MicSteps<'_>,
    cleaned: &mut Vec<f32>,
) {
    let MicSteps { denoise, gate } = steps;
    let held = frames_to_ticks(denoise.as_ref().map_or(0, |d| d.held_frames()));
    let time = time.unwrap_or_else(|| {
        mixer
            .stream_next_time(id)
            .map_or_else(crate::capture::qpc_now_ticks, |next| next + held)
    });
    match (denoise, gate) {
        (None, None) => mixer.push_samples(id, time, samples, channels),
        (None, Some(gate)) => {
            if gate.passes() {
                mixer.push_samples(id, time, samples, channels);
            } else {
                cleaned.clear();
                cleaned.extend_from_slice(samples);
                gate.process(cleaned, channels);
                mixer.push_samples(id, time, cleaned, channels);
            }
        }
        (Some(denoise), gate) => {
            denoise.process(samples, channels, cleaned);
            if let Some(gate) = gate {
                gate.process(cleaned, 1);
            }
            mixer.push_samples(id, time - held, cleaned, 1);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::test_signal::{Lcg, in_pause, in_syllable, voice};
    use super::*;

    /// The level in dB of the samples of `signal` where `keep` holds, from the frame `from`.
    fn level_db(signal: &[f32], from: usize, keep: fn(usize) -> bool) -> f64 {
        let (sum, n) = signal
            .iter()
            .enumerate()
            .skip(from)
            .filter(|&(i, _)| keep(i))
            .fold((0.0_f64, 0_usize), |(s, n), (_, &v)| {
                (s + f64::from(v) * f64::from(v), n + 1)
            });
        10.0 * (sum / n as f64).log10()
    }

    /// Runs `input` (mono) through a filter in packets of 441 frames (not a multiple of 480).
    fn filter_all(input: &[f32]) -> Vec<f32> {
        let mut denoise = MicDenoiser::new();
        let mut out = Vec::with_capacity(input.len());
        let mut part = Vec::new();
        for packet in input.chunks(441) {
            let held = denoise.held_frames();
            denoise.process(packet, 1, &mut part);
            assert_eq!(
                denoise.held_frames(),
                held + packet.len() - part.len(),
                "each frame in is held or given out"
            );
            assert!(denoise.held_frames() < DENOISE_FRAME + DENOISE_DELAY_FRAMES);
            out.extend_from_slice(&part);
        }
        out
    }

    /// WP-MD4 acceptance: on a voice-like tone with white noise, the filter lowers the noise
    /// floor (the pauses) by 10 dB or more and keeps the tone level (the syllables) within
    /// 3 dB.
    #[test]
    fn the_filter_lowers_the_noise_floor_and_keeps_the_voice() {
        let seconds = 6;
        let frames = SAMPLE_RATE as usize * seconds;
        let mut noise = Lcg(8);
        // White noise of about -45 dBFS RMS.
        let input: Vec<f32> = (0..frames)
            .map(|i| voice(i) + 0.01 * noise.next())
            .collect();
        let clean: Vec<f32> = (0..frames).map(voice).collect();
        let output = filter_all(&input);
        // Skip the first second: RNNoise learns the noise.
        let from = SAMPLE_RATE as usize;
        let floor_in = level_db(&input, from, in_pause);
        let floor_out = level_db(&output, from, in_pause);
        let voice_in = level_db(&clean, from, in_syllable);
        let voice_out = level_db(&output, from, in_syllable);
        println!(
            "noise floor {floor_in:.1} dB -> {floor_out:.1} dB, voice {voice_in:.1} dB -> {voice_out:.1} dB"
        );
        assert!(
            floor_in - floor_out >= 10.0,
            "the noise floor drops by {:.1} dB only",
            floor_in - floor_out
        );
        assert!(
            (voice_out - voice_in).abs() <= 3.0,
            "the voice level moves by {:.1} dB",
            voice_out - voice_in
        );
    }

    /// The lag in frames of `b` behind `a` with the largest correlation, from -`max` to `max`.
    fn best_lag(a: &[f32], b: &[f32], max: i64) -> i64 {
        let corr = |lag: i64| -> f64 {
            (0..a.len() as i64)
                .filter_map(|i| {
                    let j = i + lag;
                    (j >= 0 && (j as usize) < b.len())
                        .then(|| f64::from(a[i as usize]) * f64::from(b[j as usize]))
                })
                .sum()
        };
        (-max..=max)
            .map(|lag| (lag, corr(lag)))
            .max_by(|x, y| x.1.total_cmp(&y.1))
            .unwrap()
            .0
    }

    /// WP-MD4: the filter adds at most 10 ms of delay to the clip. The voice goes into a mixer
    /// in packets of 10 ms with their QPC times, once as it is and once through the filter;
    /// the 2 mixes line up within 480 frames (10 ms). Packets without a valid time follow
    /// the last one at the same place.
    #[test]
    fn the_filter_adds_at_most_10_ms_to_the_clip() {
        let start = Ticks::from_secs(100);
        let frames = SAMPLE_RATE as usize * 3;
        let mut noise = Lcg(3);
        let input: Vec<f32> = (0..frames)
            .map(|i| voice(i) + 0.01 * noise.next())
            .collect();
        let mix = |filter: bool, valid_times: bool| -> Vec<f32> {
            let mut mixer = MultiStreamMixer::new(SAMPLE_RATE, 1, start);
            let id = mixer.add_stream();
            let mut denoise = filter.then(MicDenoiser::new);
            let mut cleaned = Vec::new();
            let mut chunks = Vec::new();
            for (n, packet) in input.chunks(480).enumerate() {
                let time = start + frames_to_ticks(n * 480);
                // The first 2 packets give the filtered stream its start time.
                let valid = valid_times || n < 2;
                push_packet(
                    &mut mixer,
                    id,
                    valid.then_some(time),
                    packet,
                    1,
                    MicSteps {
                        denoise: denoise.as_mut(),
                        gate: None,
                    },
                    &mut cleaned,
                );
                // The realtime mix runs 100 ms behind the packets.
                mixer.emit_until(time - Ticks::from_millis(100), &mut chunks);
            }
            mixer.emit_until(start + frames_to_ticks(frames), &mut chunks);
            chunks.into_iter().flat_map(|c| c.samples).collect()
        };
        let plain = mix(false, true);
        assert_eq!(plain.len(), frames);
        // 1 s of the middle, with all lags of up to 30 ms in reach.
        let part = |s: &[f32]| s[SAMPLE_RATE as usize..2 * SAMPLE_RATE as usize].to_vec();
        for valid_times in [true, false] {
            let filtered = mix(true, valid_times);
            let lag = best_lag(&part(&plain), &part(&filtered), 1_440);
            println!("valid times {valid_times}: lag {lag} frames");
            assert!(
                lag.unsigned_abs() as usize <= DENOISE_FRAME,
                "the filtered mic lags {lag} frames (valid times: {valid_times})"
            );
        }
    }

    /// A stereo microphone is averaged to mono: 2 opposite channels give silence.
    #[test]
    fn stereo_is_averaged_to_mono() {
        let mut denoise = MicDenoiser::new();
        let mut noise = Lcg(5);
        let stereo: Vec<f32> = (0..DENOISE_FRAME * 4)
            .flat_map(|_| {
                let v = 0.1 * noise.next();
                [v, -v]
            })
            .collect();
        let mut out = Vec::new();
        denoise.process(&stereo, 2, &mut out);
        assert_eq!(out.len(), DENOISE_FRAME * 3, "the first frame is held");
        assert!(out.iter().all(|&s| s.abs() < 1e-6));
        assert_eq!(denoise.held_frames(), DENOISE_DELAY_FRAMES);
    }

    /// A NaN or an infinite sample counts as 0: the output after it stays finite, and the
    /// filter keeps working on the sound that follows.
    #[test]
    fn a_nan_in_the_input_does_not_reach_the_output() {
        let mut denoise = MicDenoiser::new();
        let mut noise = Lcg(9);
        let mut input: Vec<f32> = (0..SAMPLE_RATE as usize)
            .map(|i| voice(i) + 0.01 * noise.next())
            .collect();
        input[1_000] = f32::NAN;
        input[2_000] = f32::INFINITY;
        input[3_000] = f32::NEG_INFINITY;
        let mut out = Vec::new();
        let mut all = Vec::new();
        for packet in input.chunks(480) {
            denoise.process(packet, 1, &mut out);
            all.extend_from_slice(&out);
        }
        assert!(all.iter().all(|s| s.is_finite()), "a sample is not finite");
        assert!(
            all[SAMPLE_RATE as usize / 2..].iter().any(|&s| s != 0.0),
            "the filter gives no sound after the NaN"
        );
    }

    /// After 250 ms of digital zeros, the output is exact zeros (RNNoise does not run); the
    /// first frame with sound runs RNNoise again.
    #[test]
    fn digital_silence_gives_zeros_and_sound_comes_back() {
        let mut denoise = MicDenoiser::new();
        let mut noise = Lcg(4);
        let mut out = Vec::new();
        let noisy: Vec<f32> = (0..SAMPLE_RATE as usize / 2)
            .map(|i| voice(i) + 0.01 * noise.next())
            .collect();
        for packet in noisy.chunks(480) {
            denoise.process(packet, 1, &mut out);
        }
        let zeros = vec![0.0_f32; 480];
        for _ in 0..SILENT_FRAMES_TO_SKIP {
            denoise.process(&zeros, 1, &mut out);
        }
        for _ in 0..100 {
            denoise.process(&zeros, 1, &mut out);
            assert!(out.iter().all(|&s| s == 0.0), "digital silence gives sound");
        }
        assert_eq!(denoise.zero_frames, SILENT_FRAMES_TO_SKIP);
        let mut back = Vec::new();
        for packet in noisy.chunks(480) {
            denoise.process(packet, 1, &mut out);
            back.extend_from_slice(&out);
        }
        assert_eq!(denoise.zero_frames, 0);
        assert!(
            back.iter().any(|&s| s.abs() > 0.01),
            "the voice does not come back"
        );
    }

    /// The CPU time of the calling thread.
    fn thread_cpu_time() -> Duration {
        use windows::Win32::Foundation::FILETIME;
        use windows::Win32::System::Threading::{GetCurrentThread, GetThreadTimes};
        let mut times = [FILETIME::default(); 4];
        let [creation, exit, kernel, user] = &mut times;
        // SAFETY: the pseudo handle of the calling thread is valid; the 4 out pointers point to
        // local `FILETIME` values.
        unsafe { GetThreadTimes(GetCurrentThread(), creation, exit, kernel, user) }
            .expect("GetThreadTimes");
        let ticks = |t: &FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
        Duration::from_nanos((ticks(kernel) + ticks(user)).saturating_mul(100))
    }

    /// WP-MD4 cost limit: the filter of 1 mono stream at 48 kHz takes under 1.0 % of one core.
    /// Each run filters 10 s of test noise in packets of 10 ms; the PC is shared, so the value
    /// is the median of 5 runs. Run it in a release build:
    /// `cargo test --release -p fn8-audio -- --ignored measure_`.
    #[test]
    #[ignore = "measurement: run in a release build"]
    fn measure_denoise_cpu_10_s_mono() {
        let frames = SAMPLE_RATE as usize * 10;
        let mut noise = Lcg(11);
        let input: Vec<f32> = (0..frames).map(|_| 0.05 * noise.next()).collect();
        let run = || {
            let mut denoise = MicDenoiser::new();
            let mut out = Vec::with_capacity(DENOISE_FRAME * 2);
            let before = thread_cpu_time();
            let mut sink = 0.0_f32;
            for packet in input.chunks(480) {
                denoise.process(packet, 1, &mut out);
                sink += out.first().copied().unwrap_or(0.0);
            }
            std::hint::black_box(sink);
            thread_cpu_time() - before
        };
        run();
        let mut runs: Vec<Duration> = (0..5).map(|_| run()).collect();
        runs.sort();
        let median = runs[2];
        let percent = median.as_secs_f64() / 10.0 * 100.0;
        println!(
            "noise filter, 10 s of 48 kHz mono: {:.1} ms CPU (median of 5): {percent:.3} % of one core",
            median.as_secs_f64() * 1e3
        );
        assert!(percent < 1.0, "the filter takes {percent:.3} % of one core");
    }

    /// WP-MD4 cost limit on digital silence (a mute key, WASAPI silent packets): after 1 s of
    /// noise, 10 s of zeros take under 1.0 % of one core. Only the zeros are timed; the value
    /// is the median of 5 runs. Run it in a release build.
    #[test]
    #[ignore = "measurement: run in a release build"]
    fn measure_denoise_cpu_10_s_silence_after_noise() {
        let mut noise = Lcg(12);
        let noisy: Vec<f32> = (0..SAMPLE_RATE as usize)
            .map(|_| 0.05 * noise.next())
            .collect();
        let zeros = vec![0.0_f32; SAMPLE_RATE as usize * 10];
        let run = || {
            let mut denoise = MicDenoiser::new();
            let mut out = Vec::with_capacity(DENOISE_FRAME * 2);
            for packet in noisy.chunks(480) {
                denoise.process(packet, 1, &mut out);
            }
            let before = thread_cpu_time();
            let mut sink = 0.0_f32;
            for packet in zeros.chunks(480) {
                denoise.process(packet, 1, &mut out);
                sink += out.first().copied().unwrap_or(0.0);
            }
            std::hint::black_box(sink);
            thread_cpu_time() - before
        };
        run();
        let mut runs: Vec<Duration> = (0..5).map(|_| run()).collect();
        runs.sort();
        let median = runs[2];
        let percent = median.as_secs_f64() / 10.0 * 100.0;
        println!(
            "noise filter, 10 s of zeros after 1 s of noise: {:.1} ms CPU (median of 5): {percent:.3} % of one core",
            median.as_secs_f64() * 1e3
        );
        assert!(percent < 1.0, "the filter takes {percent:.3} % of one core");
    }
}

/// The test signals of the noise filter, for the tests of this module and of the meter.
#[cfg(test)]
pub(crate) mod test_signal {
    use std::f64::consts::TAU;

    use crate::capture::SAMPLE_RATE;

    /// A small linear congruential generator: the same white noise in each run.
    pub(crate) struct Lcg(pub(crate) u64);

    impl Lcg {
        /// A value from -1.0 to 1.0.
        pub(crate) fn next(&mut self) -> f32 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            ((self.0 >> 40) as f32 / (1u64 << 23) as f32) - 1.0
        }
    }

    /// A voice-like tone: a fundamental that glides from 120 to 200 Hz, with its harmonics up
    /// to about 4 kHz (amplitude 1/k), on for 400 ms and off for 200 ms, like syllables. The
    /// glide keeps the tone from repeating, so a lag of one period does not match it.
    pub(crate) fn voice(frame: usize) -> f32 {
        const SYLLABLE: usize = SAMPLE_RATE as usize * 600 / 1000;
        const ON: usize = SAMPLE_RATE as usize * 400 / 1000;
        let pos = frame % SYLLABLE;
        if pos >= ON {
            return 0.0;
        }
        let t = pos as f64 / f64::from(SAMPLE_RATE);
        let on = ON as f64 / f64::from(SAMPLE_RATE);
        // The phase of a fundamental of 120 + 80 t / on Hz.
        let phase = TAU * (120.0 * t + 40.0 * t * t / on);
        let sum: f64 = (1..=20).map(|k| (phase * k as f64).sin() / k as f64).sum();
        (0.07 * sum) as f32
    }

    /// True when `frame` is in a syllable, at least 50 ms from its edges.
    pub(crate) fn in_syllable(frame: usize) -> bool {
        let pos = frame % (SAMPLE_RATE as usize * 600 / 1000);
        let ms = pos * 1000 / SAMPLE_RATE as usize;
        (50..350).contains(&ms)
    }

    /// True when `frame` is in a pause, at least 50 ms from its edges.
    pub(crate) fn in_pause(frame: usize) -> bool {
        let pos = frame % (SAMPLE_RATE as usize * 600 / 1000);
        let ms = pos * 1000 / SAMPLE_RATE as usize;
        (450..550).contains(&ms)
    }
}
