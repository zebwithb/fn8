//! Pure sample and chunk mixing for game audio and optional microphone input.

use std::collections::VecDeque;

use fn8_types::media::AudioChunk;

/// Finite headroom clamp applied to individual inputs before summation so that
/// opposite-sign infinities (`+inf + -inf`) cannot produce `NaN`, while preserving
/// floating-point headroom above `1.0` before the final `-1.0..=1.0` limiter.
const INPUT_HEADROOM_LIMIT: f32 = 100.0;

#[inline]
fn sanitize_input(sample: f32) -> f32 {
    if sample.is_nan() {
        0.0
    } else {
        sample.clamp(-INPUT_HEADROOM_LIMIT, INPUT_HEADROOM_LIMIT)
    }
}

/// Sums two 32-bit float audio samples and clamps the result to `-1.0..=1.0` without wrap-around.
///
/// Non-finite values are handled safely: `NaN` is treated as silence (`0.0`), and
/// infinities saturate to `-1.0` or `1.0`.
#[inline]
pub fn mix_sample(primary: f32, secondary: f32) -> f32 {
    (sanitize_input(primary) + sanitize_input(secondary)).clamp(-1.0, 1.0)
}

/// Mixes `secondary` into `primary` in place and clamps all samples of `primary` to `-1.0..=1.0`.
///
/// If `secondary` is shorter than `primary`, the remaining tail of `primary` is mixed with
/// silence (`0.0`) and clamped to `-1.0..=1.0`. If `secondary` is longer than `primary`,
/// the extra samples in `secondary` are ignored.
pub fn mix_samples_in_place(primary: &mut [f32], secondary: &[f32]) {
    let common = primary.len().min(secondary.len());
    for (p, &s) in primary[..common].iter_mut().zip(&secondary[..common]) {
        *p = mix_sample(*p, s);
    }
    for p in &mut primary[common..] {
        *p = mix_sample(*p, 0.0);
    }
}

/// Sums two sample slices element-wise and clamps every output sample to `-1.0..=1.0`.
///
/// When the slices have different lengths, missing samples on the shorter side are
/// treated as silence (`0.0`), so the returned vector has length
/// `primary.len().max(secondary.len())`.
pub fn mix_samples(primary: &[f32], secondary: &[f32]) -> Vec<f32> {
    let out_len = primary.len().max(secondary.len());
    let common = primary.len().min(secondary.len());
    let mut out = Vec::with_capacity(out_len);

    for i in 0..common {
        out.push(mix_sample(primary[i], secondary[i]));
    }
    if primary.len() > common {
        for &p in &primary[common..] {
            out.push(mix_sample(p, 0.0));
        }
    } else if secondary.len() > common {
        for &s in &secondary[common..] {
            out.push(mix_sample(0.0, s));
        }
    }

    out
}

/// Duplicates each mono sample into an interleaved stereo `(left, right)` frame.
pub fn upmix_mono_to_stereo(mono: &[f32]) -> Vec<f32> {
    let mut stereo = Vec::with_capacity(mono.len() * 2);
    for &s in mono {
        stereo.push(s);
        stereo.push(s);
    }
    stereo
}

/// Mixes a game [`AudioChunk`] and a microphone [`AudioChunk`] into one [`AudioChunk`].
///
/// The returned chunk carries `game.time`, `game.sample_rate`, and `game.channels`.
/// If `game` is stereo (`channels == 2`) and `mic` is mono (`channels == 1`), `mic` is
/// upmixed to stereo before summing. Different chunk lengths are handled by treating
/// missing frames on the shorter side as silence (`0.0`).
pub fn mix_chunks(game: &AudioChunk, mic: &AudioChunk) -> AudioChunk {
    let samples = if game.channels == 2 && mic.channels == 1 {
        let mic_stereo = upmix_mono_to_stereo(&mic.samples);
        mix_samples(&game.samples, &mic_stereo)
    } else {
        mix_samples(&game.samples, &mic.samples)
    };

    AudioChunk {
        time: game.time,
        sample_rate: game.sample_rate,
        channels: game.channels,
        samples,
    }
}

/// Bounded streaming mixer that aligns asynchronous microphone samples onto master game chunks.
///
/// Game loopback (with silence fill) drives the output chunk cadence and QPC timestamps,
/// while microphone samples are buffered in a bounded FIFO and summed into each outgoing
/// game chunk without altering its frame count or timestamp.
#[derive(Debug)]
pub struct StreamMixer {
    channels: u16,
    max_buffered_samples: usize,
    mic_fifo: VecDeque<f32>,
}

impl StreamMixer {
    /// Creates a streaming mixer for `channels` output channels, keeping at most
    /// `max_buffered_frames` of queued microphone audio.
    pub fn new(channels: u16, max_buffered_frames: usize) -> Self {
        let ch = channels.max(1) as usize;
        let cap = max_buffered_frames.saturating_mul(ch);
        Self {
            channels: channels.max(1),
            max_buffered_samples: cap,
            mic_fifo: VecDeque::with_capacity(cap.min(48_000 * ch)),
        }
    }

    /// Number of complete output frames currently queued in the microphone FIFO.
    pub fn buffered_frames(&self) -> usize {
        self.mic_fifo.len() / self.channels as usize
    }

    /// Appends interleaved microphone samples to the FIFO, upmixing mono to stereo if needed.
    ///
    /// If the FIFO exceeds its capacity, the oldest samples are dropped so microphone
    /// latency cannot grow without bound.
    pub fn push_mic_samples(&mut self, samples: &[f32], mic_channels: u16) {
        if samples.is_empty() || self.max_buffered_samples == 0 {
            return;
        }

        if self.channels == 2 && mic_channels == 1 {
            for &s in samples {
                self.mic_fifo.push_back(s);
                self.mic_fifo.push_back(s);
            }
        } else if self.channels == mic_channels {
            self.mic_fifo.extend(samples.iter().copied());
        } else if mic_channels > 0 {
            // Generic channel adaptation: map frame-by-frame to `self.channels`.
            let out_ch = self.channels as usize;
            for frame in samples.chunks_exact(mic_channels as usize) {
                for ch_idx in 0..out_ch {
                    let sample = frame.get(ch_idx).copied().unwrap_or(frame[0]);
                    self.mic_fifo.push_back(sample);
                }
            }
        }

        if self.mic_fifo.len() > self.max_buffered_samples {
            let excess = self.mic_fifo.len() - self.max_buffered_samples;
            // Drop whole frames so channel alignment never shifts.
            let ch = self.channels as usize;
            let drop_samples = excess.div_ceil(ch) * ch;
            let drop_clamped = drop_samples.min(self.mic_fifo.len());
            self.mic_fifo.drain(..drop_clamped);
        }
    }

    /// Mixes queued microphone samples into `game_chunk` in place, clamping all output samples
    /// to `-1.0..=1.0`. Missing microphone samples are treated as silence (`0.0`).
    pub fn mix_into_chunk(&mut self, game_chunk: &mut AudioChunk) {
        let take = game_chunk.samples.len().min(self.mic_fifo.len());
        for (g, m) in game_chunk.samples[..take]
            .iter_mut()
            .zip(self.mic_fifo.drain(..take))
        {
            *g = mix_sample(*g, m);
        }
        for g in &mut game_chunk.samples[take..] {
            *g = mix_sample(*g, 0.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use fn8_types::Ticks;

    use super::*;

    fn assert_slice_approx_eq(got: &[f32], expected: &[f32]) {
        assert_eq!(got.len(), expected.len(), "slice length mismatch");
        for (idx, (&g, &e)) in got.iter().zip(expected.iter()).enumerate() {
            assert!(
                (g - e).abs() < 1e-6,
                "sample[{idx}] got {g}, expected {e}"
            );
        }
    }

    #[test]
    fn sums_samples_accurately_within_range() {
        let game = [0.25_f32, -0.4, 0.1, -0.1, 0.5, -0.5];
        let mic = [0.5_f32, 0.15, -0.35, 0.1, -0.5, 0.25];
        let mixed = mix_samples(&game, &mic);
        let expected = [0.75_f32, -0.25, -0.25, 0.0, 0.0, -0.25];
        assert_slice_approx_eq(&mixed, &expected);
    }

    #[test]
    fn clips_to_minus_one_and_plus_one_without_wraparound() {
        let game = [0.8_f32, -0.8, 1.0, -1.0, 15.0, -15.0, f32::INFINITY, f32::NAN];
        let mic = [0.7_f32, -0.7, 0.9, -0.9, 25.0, -25.0, 0.5, 0.4];
        let mixed = mix_samples(&game, &mic);

        assert_eq!(mixed[0], 1.0);
        assert_eq!(mixed[1], -1.0);
        assert_eq!(mixed[2], 1.0);
        assert_eq!(mixed[3], -1.0);
        assert_eq!(mixed[4], 1.0);
        assert_eq!(mixed[5], -1.0);
        assert_eq!(mixed[6], 1.0);
        assert!((mixed[7] - 0.4).abs() < 1e-6);

        for &s in &mixed {
            assert!(s.is_finite(), "mixed sample must be finite, got {s}");
            assert!(
                (-1.0..=1.0).contains(&s),
                "mixed sample {s} exceeded -1.0..=1.0"
            );
        }

        // Opposite infinities must not produce NaN.
        let opposite_inf = mix_sample(f32::INFINITY, f32::NEG_INFINITY);
        assert!(opposite_inf.is_finite());
        assert!((-1.0..=1.0).contains(&opposite_inf));
    }

    #[test]
    fn handles_different_chunk_lengths() {
        // Primary longer than secondary (with out-of-range tail sample to verify tail clamping).
        let game_long = [0.3_f32, -0.3, 0.5, 1.4];
        let mic_short = [0.2_f32, 0.1];
        let out1 = mix_samples(&game_long, &mic_short);
        assert_slice_approx_eq(&out1, &[0.5, -0.2, 0.5, 1.0]);

        // Secondary longer than primary.
        let game_short = [0.2_f32, -0.2];
        let mic_long = [0.4_f32, -0.4, 0.6, -1.5];
        let out2 = mix_samples(&game_short, &mic_long);
        assert_slice_approx_eq(&out2, &[0.6, -0.6, 0.6, -1.0]);

        // In-place mixing with shorter secondary also clamps primary tail.
        let mut in_place_buf = [0.3_f32, -0.3, 0.5, 1.4];
        mix_samples_in_place(&mut in_place_buf, &mic_short);
        assert_slice_approx_eq(&in_place_buf, &[0.5, -0.2, 0.5, 1.0]);

        // Chunk-level mixing with different frame counts preserves game metadata.
        let game_chunk = AudioChunk {
            time: Ticks(123_456),
            sample_rate: 48_000,
            channels: 2,
            samples: vec![0.25, -0.25, 0.5, -0.5, 0.75, -0.75],
        };
        let mic_chunk = AudioChunk {
            time: Ticks(999_999),
            sample_rate: 48_000,
            channels: 2,
            samples: vec![0.25, 0.25],
        };
        let mixed_chunk = mix_chunks(&game_chunk, &mic_chunk);
        assert_eq!(mixed_chunk.time, Ticks(123_456));
        assert_eq!(mixed_chunk.sample_rate, 48_000);
        assert_eq!(mixed_chunk.channels, 2);
        assert_eq!(mixed_chunk.frames(), 3);
        assert_eq!(mixed_chunk.samples, vec![0.5, 0.0, 0.5, -0.5, 0.75, -0.75]);
    }

    #[test]
    fn handles_one_side_silent_or_empty() {
        let signal = [0.1_f32, -0.2, 0.9, -0.95];
        let zeros = [0.0_f32; 4];

        assert_eq!(mix_samples(&signal, &zeros), signal);
        assert_eq!(mix_samples(&zeros, &signal), signal);
        assert_eq!(mix_samples(&signal, &[]), signal);
        assert_eq!(mix_samples(&[], &signal), signal);
        assert!(mix_samples(&[], &[]).is_empty());
    }

    #[test]
    fn stream_mixer_aligns_mismatched_chunk_sizes_and_mono_mic() {
        let mut mixer = StreamMixer::new(2, 4_800);
        // Push 3 mono frames (becomes 6 stereo samples).
        mixer.push_mic_samples(&[0.2, 0.4, -0.3], 1);
        assert_eq!(mixer.buffered_frames(), 3);

        // First game chunk has 2 stereo frames (4 samples).
        let mut chunk1 = AudioChunk {
            time: Ticks(1_000),
            sample_rate: 48_000,
            channels: 2,
            samples: vec![0.5, -0.1, 0.8, 0.8],
        };
        mixer.mix_into_chunk(&mut chunk1);
        assert_eq!(chunk1.frames(), 2);
        assert_eq!(mixer.buffered_frames(), 1);
        let expected1 = [0.7_f32, 0.1, 1.0, 1.0];
        for (got, exp) in chunk1.samples.iter().zip(expected1.iter()) {
            assert!((got - exp).abs() < 1e-6);
        }

        // Second game chunk has 2 stereo frames; only 1 mic frame remains, second frame gets silence.
        let mut chunk2 = AudioChunk {
            time: Ticks(2_000),
            sample_rate: 48_000,
            channels: 2,
            samples: vec![0.1, 0.5, 0.3, -0.3],
        };
        mixer.mix_into_chunk(&mut chunk2);
        assert_eq!(mixer.buffered_frames(), 0);
        let expected2 = [-0.2_f32, 0.2, 0.3, -0.3];
        for (got, exp) in chunk2.samples.iter().zip(expected2.iter()) {
            assert!((got - exp).abs() < 1e-6);
        }
    }
}
