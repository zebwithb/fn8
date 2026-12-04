//! Pure mixing of one or more QPC-aligned audio streams.
//!
//! [`MultiStreamMixer`] combines any number of capture streams (for example game
//! loopback, one or more Discord voice trees, and an optional microphone) onto one
//! continuous QPC timeline at a fixed sample rate and channel count (48 kHz stereo
//! 32-bit float). Each stream fills its own silence gaps; sources that attach late
//! start with silence, and sources that drop end with silence. The sum is limited to
//! `-1.0..=1.0` without wrap-around.
//!
//! [`StreamMixer`] and [`mix_sample`] are kept for backwards compatibility with WP-A1.

use std::collections::{HashMap, VecDeque};

use fn8_types::Ticks;
use fn8_types::media::AudioChunk;

use crate::silence::DEFAULT_MIN_SILENCE_GAP;

/// Clamp applied to each input before the sum, so that `+inf + -inf` cannot give `NaN`.
/// It keeps headroom above `1.0`, so `1.5 + -1.0` still gives `0.5`.
const INPUT_HEADROOM_LIMIT: f32 = 100.0;

#[inline]
fn sanitize_input(sample: f32) -> f32 {
    if sample.is_nan() {
        0.0
    } else {
        sample.clamp(-INPUT_HEADROOM_LIMIT, INPUT_HEADROOM_LIMIT)
    }
}

/// Sums two 32-bit float samples and limits the result to `-1.0..=1.0` without wrap-around.
///
/// `NaN` counts as silence (`0.0`). Infinities saturate to `-1.0` or `1.0`.
#[inline]
pub fn mix_sample(primary: f32, secondary: f32) -> f32 {
    (sanitize_input(primary) + sanitize_input(secondary)).clamp(-1.0, 1.0)
}

/// Bounded streaming mixer that sums queued microphone samples into game chunks.
///
/// Alignment is by sample count: microphone frame `k` is summed into game frame `k`.
/// Both streams run at the same rate on the same QPC timeline, so the FIFO depth equals
/// the delivery lag between them. Use [`StreamMixer::push_mic_silence`] once to align the
/// first microphone packet with the start of the game timeline.
#[derive(Debug)]
pub struct StreamMixer {
    channels: u16,
    max_buffered_samples: usize,
    mic_fifo: VecDeque<f32>,
}

impl StreamMixer {
    /// Creates a mixer for `channels` output channels that queues at most
    /// `max_buffered_frames` microphone frames. Older frames are dropped first.
    pub fn new(channels: u16, max_buffered_frames: usize) -> Self {
        let channels = channels.max(1);
        let max_buffered_samples = max_buffered_frames.saturating_mul(channels as usize);
        Self {
            channels,
            max_buffered_samples,
            mic_fifo: VecDeque::with_capacity(max_buffered_samples),
        }
    }

    /// Number of complete microphone frames in the FIFO.
    pub fn buffered_frames(&self) -> usize {
        self.mic_fifo.len() / self.channels as usize
    }

    /// Queues `frames` frames of microphone silence, for example to align the first
    /// microphone packet with the game timeline.
    pub fn push_mic_silence(&mut self, frames: usize) {
        let samples = frames.saturating_mul(self.channels as usize);
        self.mic_fifo.extend(std::iter::repeat_n(
            0.0,
            samples.min(self.max_buffered_samples),
        ));
        self.enforce_capacity();
    }

    /// Queues interleaved microphone samples with `mic_channels` channels.
    ///
    /// Each input frame is mapped to the output channel count: a missing channel repeats
    /// the first input channel (mono becomes stereo), extra input channels are dropped.
    /// When the FIFO exceeds its capacity, the oldest whole frames are dropped, so
    /// microphone latency stays bounded.
    pub fn push_mic_samples(&mut self, samples: &[f32], mic_channels: u16) {
        if mic_channels == 0 || self.max_buffered_samples == 0 {
            return;
        }
        if mic_channels == self.channels {
            self.mic_fifo.extend(samples.iter().copied());
        } else {
            let out_channels = self.channels as usize;
            for frame in samples.chunks_exact(mic_channels as usize) {
                for ch in 0..out_channels {
                    self.mic_fifo
                        .push_back(frame.get(ch).copied().unwrap_or(frame[0]));
                }
            }
        }
        self.enforce_capacity();
    }

    /// Sums queued microphone samples into `game_chunk` in place and limits every sample
    /// to `-1.0..=1.0`. When the FIFO runs out, the rest of the chunk mixes with silence.
    /// The frame count and the time of `game_chunk` do not change.
    pub fn mix_into_chunk(&mut self, game_chunk: &mut AudioChunk) {
        let take = game_chunk.samples.len().min(self.mic_fifo.len());
        let (mixed, rest) = game_chunk.samples.split_at_mut(take);
        for (g, m) in mixed.iter_mut().zip(self.mic_fifo.drain(..take)) {
            *g = mix_sample(*g, m);
        }
        for g in rest {
            *g = mix_sample(*g, 0.0);
        }
    }

    fn enforce_capacity(&mut self) {
        if self.mic_fifo.len() > self.max_buffered_samples {
            let ch = self.channels as usize;
            let excess = self.mic_fifo.len() - self.max_buffered_samples;
            let drop = (excess.div_ceil(ch) * ch).min(self.mic_fifo.len());
            self.mic_fifo.drain(..drop);
        }
    }
}

/// Default lookahead buffer cap for [`MultiStreamMixer`] (`2 s` in frames at the mixer sample rate).
const DEFAULT_MAX_LOOKAHEAD_SECS: usize = 2;

/// Handle identifying one input stream registered in [`MultiStreamMixer`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StreamId(u64);

#[derive(Clone, Copy, Debug, Default)]
struct StreamCursor {
    next_expected_frame: Option<i64>,
}

/// QPC-aligned N-stream mixer producing one continuous stereo float output timeline.
///
/// Each registered stream pushes chunks with QPC timestamps in [`Ticks`]. Gaps of at
/// least [`DEFAULT_MIN_SILENCE_GAP`] inside a stream become silence for that stream,
/// while small QPC jitter below that threshold is bridged seamlessly. A stream that
/// attaches after start contributes silence before its first packet; a stream that is
/// removed contributes silence after its last buffered packet.
///
/// Call [`MultiStreamMixer::emit_until`] with `now - lag` (100 ms in live capture) to
/// hold an output window open for late packets from all streams before clamping the sum
/// to `-1.0..=1.0` and emitting [`AudioChunk`]s.
#[derive(Debug)]
pub struct MultiStreamMixer {
    sample_rate: u32,
    channels: u16,
    anchor_time: Ticks,
    emitted_frames: u64,
    max_buffer_frames: usize,
    accum: VecDeque<f32>,
    streams: HashMap<StreamId, StreamCursor>,
    next_stream_id: u64,
}

impl MultiStreamMixer {
    /// Creates a mixer anchored at `start_time` for `sample_rate` Hz and `channels` output channels.
    pub fn new(sample_rate: u32, channels: u16, start_time: Ticks) -> Self {
        let channels = channels.max(1);
        let max_buffer_frames = (sample_rate as usize)
            .saturating_mul(DEFAULT_MAX_LOOKAHEAD_SECS)
            .max(1);
        Self {
            sample_rate,
            channels,
            anchor_time: start_time,
            emitted_frames: 0,
            max_buffer_frames,
            accum: VecDeque::new(),
            streams: HashMap::new(),
            next_stream_id: 1,
        }
    }

    /// Registers a new input stream and returns its [`StreamId`].
    ///
    /// Until the stream pushes its first packet, it contributes silence (`0.0`).
    pub fn add_stream(&mut self) -> StreamId {
        let id = StreamId(self.next_stream_id);
        self.next_stream_id += 1;
        self.streams.insert(id, StreamCursor::default());
        id
    }

    /// Unregisters a stream. Samples already buffered from that stream remain in the
    /// lookahead accumulator; subsequent output frames receive silence from it.
    pub fn remove_stream(&mut self, id: StreamId) {
        self.streams.remove(&id);
    }

    /// Returns the number of currently registered input streams.
    pub fn stream_count(&self) -> usize {
        self.streams.len()
    }

    /// QPC [`Ticks`] of the next sample frame that [`MultiStreamMixer::emit_until`] will emit.
    pub fn next_emit_time(&self) -> Ticks {
        self.frame_to_time(self.emitted_frames as i64)
    }

    /// Total number of output frames emitted since `start_time`.
    pub fn emitted_frames(&self) -> u64 {
        self.emitted_frames
    }

    /// Expected QPC [`Ticks`] of the next packet for `id`, if that stream has pushed at least one packet.
    pub fn stream_next_time(&self, id: StreamId) -> Option<Ticks> {
        let next_frame = self.streams.get(&id)?.next_expected_frame?;
        Some(self.frame_to_time(next_frame))
    }

    /// Pushes interleaved float samples for `stream_id` starting at QPC `time`.
    ///
    /// Input channels are mapped to the mixer's output channel count: missing channels
    /// repeat channel 0 (mono becomes stereo) and extra channels are ignored.
    /// Packets from an unknown `stream_id` or with zero frames are ignored.
    pub fn push_samples(
        &mut self,
        stream_id: StreamId,
        time: Ticks,
        samples: &[f32],
        in_channels: u16,
    ) {
        if in_channels == 0 || self.sample_rate == 0 || self.channels == 0 {
            return;
        }
        let in_ch = in_channels as usize;
        let pkt_frames = samples.len() / in_ch;
        if pkt_frames == 0 {
            return;
        }

        let Some(prev_expected) = self.streams.get(&stream_id).map(|c| c.next_expected_frame)
        else {
            return;
        };

        let qpc_frame = self.time_to_frame(time);
        let (mut start_frame, mut skip_frames) = match prev_expected {
            None => (qpc_frame, 0usize),
            Some(prev_end) => {
                let prev_end_time = self.frame_to_time(prev_end);
                let gap = time - prev_end_time;
                if gap >= DEFAULT_MIN_SILENCE_GAP {
                    // Real silence gap on this stream: leave zeros in between and jump to QPC time.
                    (qpc_frame, 0usize)
                } else if gap <= Ticks(-DEFAULT_MIN_SILENCE_GAP.0) {
                    // Packet timestamp is > min_gap earlier than `prev_end`: trim covered frames
                    // so we never double-sum this stream and stay synced to QPC.
                    let overlap = prev_end.saturating_sub(qpc_frame).max(0) as usize;
                    (prev_end, overlap)
                } else {
                    // Within +/- min_gap: normal QPC jitter on a continuous stream.
                    (prev_end, 0usize)
                }
            }
        };

        if skip_frames >= pkt_frames {
            return;
        }

        let emitted = self.emitted_frames as i64;
        if start_frame < emitted {
            let late_overlap = (emitted - start_frame) as usize;
            skip_frames = skip_frames.saturating_add(late_overlap);
            start_frame = emitted;
        }

        if skip_frames >= pkt_frames {
            // Entire packet fell behind the already-emitted horizon.
            let end_frame = qpc_frame.saturating_add(pkt_frames as i64);
            if let Some(cursor) = self.streams.get_mut(&stream_id) {
                cursor.next_expected_frame = Some(
                    cursor
                        .next_expected_frame
                        .map_or(end_frame, |prev| prev.max(end_frame)),
                );
            }
            return;
        }

        let offset_frames = (start_frame - emitted) as usize;
        if offset_frames >= self.max_buffer_frames {
            return;
        }

        let write_frames = (pkt_frames - skip_frames).min(self.max_buffer_frames - offset_frames);
        let needed_frames = offset_frames + write_frames;
        let out_ch = self.channels as usize;
        let needed_samples = needed_frames * out_ch;
        if self.accum.len() < needed_samples {
            self.accum.resize(needed_samples, 0.0);
        }

        let src = &samples[skip_frames * in_ch..(skip_frames + write_frames) * in_ch];
        let base_idx = offset_frames * out_ch;
        if in_ch == out_ch {
            for (i, &s) in src.iter().enumerate() {
                self.accum[base_idx + i] += sanitize_input(s);
            }
        } else {
            for (f_idx, frame) in src.chunks_exact(in_ch).enumerate() {
                let dst_base = base_idx + f_idx * out_ch;
                for ch in 0..out_ch {
                    let s = frame.get(ch).copied().unwrap_or(frame[0]);
                    self.accum[dst_base + ch] += sanitize_input(s);
                }
            }
        }

        if let Some(cursor) = self.streams.get_mut(&stream_id) {
            cursor.next_expected_frame = Some(start_frame + write_frames as i64);
        }
    }

    /// Convenience wrapper around [`MultiStreamMixer::push_samples`] taking an [`AudioChunk`].
    pub fn push_chunk(&mut self, stream_id: StreamId, chunk: &AudioChunk) {
        self.push_samples(stream_id, chunk.time, &chunk.samples, chunk.channels);
    }

    /// Emits mixed [`AudioChunk`]s covering `[next_emit_time(), target_time)`, clamping
    /// every sample to `-1.0..=1.0` and filling any unpopulated frames with silence.
    ///
    /// Uses integer frame counts measured from `anchor_time`, so repeated calls over long
    /// sessions accumulate zero rounding drift.
    pub fn emit_until(&mut self, target_time: Ticks, out: &mut Vec<AudioChunk>) {
        if self.sample_rate == 0 || self.channels == 0 || target_time <= self.anchor_time {
            return;
        }
        let elapsed_ticks = (target_time.0 - self.anchor_time.0) as i128;
        let target_frames =
            (elapsed_ticks * self.sample_rate as i128 / Ticks::PER_SECOND as i128) as u64;
        if target_frames <= self.emitted_frames {
            return;
        }

        let max_chunk_frames = (self.sample_rate as usize).max(1);
        let out_ch = self.channels as usize;
        let mut remaining = (target_frames - self.emitted_frames) as usize;
        while remaining > 0 {
            let chunk_frames = remaining.min(max_chunk_frames);
            let chunk_samples = chunk_frames * out_ch;
            let time = self.frame_to_time(self.emitted_frames as i64);

            let take = chunk_samples.min(self.accum.len());
            let mut samples = Vec::with_capacity(chunk_samples);
            samples.extend(self.accum.drain(..take).map(|s| s.clamp(-1.0, 1.0)));
            if take < chunk_samples {
                samples.resize(chunk_samples, 0.0);
            }

            out.push(AudioChunk {
                time,
                sample_rate: self.sample_rate,
                channels: self.channels,
                samples,
            });
            self.emitted_frames += chunk_frames as u64;
            remaining -= chunk_frames;
        }
    }

    fn frame_to_time(&self, frame: i64) -> Ticks {
        if self.sample_rate == 0 {
            return self.anchor_time;
        }
        let offset_ticks =
            (frame as i128 * Ticks::PER_SECOND as i128).div_euclid(self.sample_rate as i128) as i64;
        Ticks(self.anchor_time.0 + offset_ticks)
    }

    fn time_to_frame(&self, time: Ticks) -> i64 {
        let delta = (time.0 - self.anchor_time.0) as i128;
        let scaled = delta * self.sample_rate as i128;
        let denom = Ticks::PER_SECOND as i128;
        if scaled >= 0 {
            ((scaled + denom / 2) / denom) as i64
        } else {
            ((scaled - denom / 2) / denom) as i64
        }
    }
}

#[cfg(test)]
mod tests {
    use fn8_types::Ticks;

    use super::*;

    fn game(samples: Vec<f32>) -> AudioChunk {
        AudioChunk {
            time: Ticks(123_456),
            sample_rate: 48_000,
            channels: 2,
            samples,
        }
    }

    fn assert_approx(got: &[f32], expected: &[f32]) {
        assert_eq!(got.len(), expected.len(), "length mismatch");
        for (i, (&g, &e)) in got.iter().zip(expected).enumerate() {
            assert!((g - e).abs() < 1e-6, "sample[{i}] got {g}, expected {e}");
        }
    }

    #[test]
    fn sums_game_and_microphone() {
        let mut mixer = StreamMixer::new(2, 4_800);
        mixer.push_mic_samples(&[0.5, 0.15, -0.35, 0.1, -0.5, 0.25], 2);
        let mut chunk = game(vec![0.25, -0.4, 0.1, -0.1, 0.5, -0.5]);
        mixer.mix_into_chunk(&mut chunk);
        assert_approx(&chunk.samples, &[0.75, -0.25, -0.25, 0.0, 0.0, -0.25]);
        assert_eq!(chunk.time, Ticks(123_456), "mixing must keep the game time");
        assert_eq!(mixer.buffered_frames(), 0);
    }

    #[test]
    fn clips_to_unit_range_without_wraparound() {
        let mut mixer = StreamMixer::new(2, 4_800);
        mixer.push_mic_samples(&[0.7, -0.7, 0.9, -0.9, 25.0, -25.0, 0.5, 0.4], 2);
        let mut chunk = game(vec![
            0.8,
            -0.8,
            1.0,
            -1.0,
            15.0,
            -15.0,
            f32::INFINITY,
            f32::NAN,
        ]);
        mixer.mix_into_chunk(&mut chunk);
        assert_eq!(&chunk.samples[..7], &[1.0, -1.0, 1.0, -1.0, 1.0, -1.0, 1.0]);
        assert!(
            (chunk.samples[7] - 0.4).abs() < 1e-6,
            "NaN must count as silence"
        );
        assert!(chunk.samples.iter().all(|s| (-1.0..=1.0).contains(s)));

        // Opposite infinities must not give NaN, and headroom above 1.0 survives the sum.
        assert!((-1.0..=1.0).contains(&mix_sample(f32::INFINITY, f32::NEG_INFINITY)));
        assert!((mix_sample(1.5, -1.0) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn handles_different_chunk_lengths() {
        let mut mixer = StreamMixer::new(2, 4_800);
        // 3 mono microphone frames become 3 stereo frames.
        mixer.push_mic_samples(&[0.2, 0.4, -0.3], 1);
        assert_eq!(mixer.buffered_frames(), 3);

        // A game chunk of 2 frames takes 2 microphone frames.
        let mut c1 = game(vec![0.5, -0.1, 0.8, 0.8]);
        mixer.mix_into_chunk(&mut c1);
        assert_approx(&c1.samples, &[0.7, 0.1, 1.0, 1.0]);
        assert_eq!(mixer.buffered_frames(), 1);

        // The next game chunk of 3 frames gets the last microphone frame, then silence.
        let mut c2 = game(vec![0.1, 0.5, 0.3, -0.3, 1.4, -1.4]);
        mixer.mix_into_chunk(&mut c2);
        assert_approx(&c2.samples, &[-0.2, 0.2, 0.3, -0.3, 1.0, -1.0]);
        assert_eq!(c2.frames(), 3, "mixing must keep the game frame count");
        assert_eq!(mixer.buffered_frames(), 0);
    }

    #[test]
    fn one_side_silent_passes_the_other_side() {
        let signal = vec![0.1_f32, -0.2, 0.9, -0.95];

        // No microphone samples: game passes unchanged.
        let mut mixer = StreamMixer::new(2, 4_800);
        let mut chunk = game(signal.clone());
        mixer.mix_into_chunk(&mut chunk);
        assert_eq!(chunk.samples, signal);

        // Silent game: microphone passes unchanged.
        mixer.push_mic_samples(&signal, 2);
        let mut silent = game(vec![0.0; 4]);
        mixer.mix_into_chunk(&mut silent);
        assert_eq!(silent.samples, signal);
    }

    #[test]
    fn fifo_cap_drops_oldest_whole_frames_and_silence_aligns() {
        let mut mixer = StreamMixer::new(2, 3);
        mixer.push_mic_silence(1);
        mixer.push_mic_samples(&[0.1, 0.1, 0.2, 0.2, 0.3, 0.3], 2);
        assert_eq!(mixer.buffered_frames(), 3, "FIFO must stay at its cap");
        let mut chunk = game(vec![0.0; 6]);
        mixer.mix_into_chunk(&mut chunk);
        assert_approx(&chunk.samples, &[0.1, 0.1, 0.2, 0.2, 0.3, 0.3]);

        // Alignment silence delays the microphone by whole frames.
        let mut mixer = StreamMixer::new(2, 100);
        mixer.push_mic_silence(2);
        mixer.push_mic_samples(&[0.5, -0.5], 2);
        let mut chunk = game(vec![0.0; 6]);
        mixer.mix_into_chunk(&mut chunk);
        assert_approx(&chunk.samples, &[0.0, 0.0, 0.0, 0.0, 0.5, -0.5]);
    }

    #[test]
    fn multi_stream_mixes_three_streams_including_mono_mic() {
        let t0 = Ticks::from_secs(10);
        let mut mixer = MultiStreamMixer::new(48_000, 2, t0);
        let game = mixer.add_stream();
        let discord = mixer.add_stream();
        let mic = mixer.add_stream();
        assert_eq!(mixer.stream_count(), 3);

        // 10 ms = 480 frames.
        let mut game_samples = Vec::with_capacity(480 * 2);
        let mut discord_samples = Vec::with_capacity(480 * 2);
        for _ in 0..480 {
            game_samples.extend_from_slice(&[0.2, -0.3]);
            discord_samples.extend_from_slice(&[0.3, 0.1]);
        }
        let mic_mono = vec![0.25_f32; 480];

        mixer.push_samples(game, t0, &game_samples, 2);
        mixer.push_samples(discord, t0, &discord_samples, 2);
        mixer.push_samples(mic, t0, &mic_mono, 1);

        let mut out = Vec::new();
        mixer.emit_until(t0 + Ticks::from_millis(10), &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].time, t0);
        assert_eq!(out[0].sample_rate, 48_000);
        assert_eq!(out[0].channels, 2);
        assert_eq!(out[0].frames(), 480);

        for frame in out[0].samples.as_chunks::<2>().0 {
            assert!((frame[0] - 0.75).abs() < 1e-6, "L got {}", frame[0]);
            assert!((frame[1] - 0.05).abs() < 1e-6, "R got {}", frame[1]);
        }
    }

    #[test]
    fn multi_stream_clips_without_wraparound_and_preserves_headroom() {
        let t0 = Ticks::from_secs(1);
        let mut mixer = MultiStreamMixer::new(48_000, 2, t0);
        let s1 = mixer.add_stream();
        let s2 = mixer.add_stream();
        let s3 = mixer.add_stream();

        // 4 stereo frames testing +clip, -clip, headroom recovery, and NaN/Inf sanitization.
        mixer.push_samples(
            s1,
            t0,
            &[0.6, -0.6, 1.5, f32::INFINITY, f32::NAN, 0.3, 0.8, -0.8],
            2,
        );
        mixer.push_samples(
            s2,
            t0,
            &[0.5, -0.5, -1.0, f32::NEG_INFINITY, 0.4, f32::NAN, 0.8, -0.8],
            2,
        );
        mixer.push_samples(s3, t0, &[0.5, -0.5, 0.1, 0.25, 0.1, 0.2, 0.8, -0.8], 2);

        let mut out = Vec::new();
        mixer.emit_until(t0 + Ticks::from_millis(1), &mut out);
        assert_eq!(out.len(), 1);
        assert_approx(
            &out[0].samples[..8],
            &[1.0, -1.0, 0.6, 0.25, 0.5, 0.5, 1.0, -1.0],
        );
        assert!(out[0].samples.iter().all(|s| (-1.0..=1.0).contains(s)));
    }

    #[test]
    fn multi_stream_late_attaching_source_starts_with_silence() {
        let t0 = Ticks::from_secs(20);
        let mut mixer = MultiStreamMixer::new(48_000, 2, t0);
        let game = mixer.add_stream();

        // First 20 ms: only game runs at +0.2.
        mixer.push_samples(game, t0, &vec![0.2; 960 * 2], 2);
        let mut out = Vec::new();
        mixer.emit_until(t0 + Ticks::from_millis(10), &mut out);
        assert_eq!(out.len(), 1);
        assert!(out[0].samples.iter().all(|&s| (s - 0.2).abs() < 1e-6));

        // Discord attaches at t0 + 10 ms, but stays silent until t0 + 15 ms.
        let discord = mixer.add_stream();
        mixer.push_samples(discord, t0 + Ticks::from_millis(15), &vec![0.5; 240 * 2], 2);

        mixer.emit_until(t0 + Ticks::from_millis(20), &mut out);
        assert_eq!(out.len(), 2);
        assert_eq!(out[1].time, t0 + Ticks::from_millis(10));
        assert_eq!(out[1].frames(), 480);

        // First 5 ms (240 frames): Discord is still silent -> game only (0.2).
        for &s in &out[1].samples[..240 * 2] {
            assert!(
                (s - 0.2).abs() < 1e-6,
                "expected 0.2 before late source, got {s}"
            );
        }
        // Last 5 ms (240 frames): game + Discord = 0.7.
        for &s in &out[1].samples[240 * 2..] {
            assert!(
                (s - 0.7).abs() < 1e-6,
                "expected 0.7 after late source, got {s}"
            );
        }
    }

    #[test]
    fn multi_stream_dropped_source_ends_with_silence() {
        let t0 = Ticks::from_secs(30);
        let mut mixer = MultiStreamMixer::new(48_000, 2, t0);
        let game = mixer.add_stream();
        let discord = mixer.add_stream();

        // Game covers 0..20 ms at +0.25; Discord covers 0..10 ms at +0.5 then drops.
        mixer.push_samples(game, t0, &vec![0.25; 960 * 2], 2);
        mixer.push_samples(discord, t0, &vec![0.5; 480 * 2], 2);
        mixer.remove_stream(discord);
        assert_eq!(mixer.stream_count(), 1);

        // Packets pushed for a removed stream are ignored.
        mixer.push_samples(discord, t0 + Ticks::from_millis(10), &vec![0.9; 480 * 2], 2);

        let mut out = Vec::new();
        mixer.emit_until(t0 + Ticks::from_millis(20), &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].frames(), 960);

        // First 10 ms: buffered Discord audio still plays out (0.75).
        for &s in &out[0].samples[..480 * 2] {
            assert!((s - 0.75).abs() < 1e-6, "expected 0.75, got {s}");
        }
        // Second 10 ms: Discord dropped -> silence from Discord, game continues (0.25).
        for &s in &out[0].samples[480 * 2..] {
            assert!((s - 0.25).abs() < 1e-6, "expected 0.25 after drop, got {s}");
        }
    }

    #[test]
    fn multi_stream_handles_different_chunk_lengths_and_silence_gaps() {
        let t0 = Ticks::from_secs(40);
        let mut mixer = MultiStreamMixer::new(48_000, 2, t0);
        let game = mixer.add_stream();
        let discord = mixer.add_stream();
        let mic = mixer.add_stream();

        // Game: 10 ms chunks (480 frames) covering 0..30 ms continuously at +0.1.
        for i in 0..3 {
            mixer.push_samples(
                game,
                t0 + Ticks::from_millis(i * 10),
                &vec![0.1; 480 * 2],
                2,
            );
        }
        // Discord: 20 ms chunk at 0..20 ms (+0.3), then silence 20..25 ms, then 5 ms chunk at 25..30 ms (+0.4).
        mixer.push_samples(discord, t0, &vec![0.3; 960 * 2], 2);
        mixer.push_samples(discord, t0 + Ticks::from_millis(25), &vec![0.4; 240 * 2], 2);
        // Mic (mono): 5 ms chunks (240 frames) at 0..5 ms (+0.2) and 10..15 ms (+0.2).
        mixer.push_samples(mic, t0, &vec![0.2; 240], 1);
        mixer.push_samples(mic, t0 + Ticks::from_millis(10), &vec![0.2; 240], 1);

        // Emit in 7 ms / 8 ms / 15 ms steps to exercise arbitrary emit boundaries.
        let mut out = Vec::new();
        mixer.emit_until(t0 + Ticks::from_millis(7), &mut out);
        mixer.emit_until(t0 + Ticks::from_millis(15), &mut out);
        mixer.emit_until(t0 + Ticks::from_millis(30), &mut out);

        assert_eq!(out.len(), 3);
        let all_samples: Vec<f32> = out.iter().flat_map(|c| c.samples.iter().copied()).collect();
        assert_eq!(all_samples.len(), 1_440 * 2);

        let check_range = |ms_start: usize, ms_end: usize, expected: f32| {
            let start = ms_start * 48 * 2;
            let end = ms_end * 48 * 2;
            for (idx, &s) in all_samples[start..end].iter().enumerate() {
                assert!(
                    (s - expected).abs() < 1e-6,
                    "range {ms_start}..{ms_end}ms idx {idx}: got {s}, expected {expected}"
                );
            }
        };

        check_range(0, 5, 0.6); // game 0.1 + discord 0.3 + mic 0.2
        check_range(5, 10, 0.4); // game 0.1 + discord 0.3
        check_range(10, 15, 0.6); // game 0.1 + discord 0.3 + mic 0.2
        check_range(15, 20, 0.4); // game 0.1 + discord 0.3
        check_range(20, 25, 0.1); // game 0.1 only (discord silent gap)
        check_range(25, 30, 0.5); // game 0.1 + discord 0.4
    }

    #[test]
    fn multi_stream_late_packet_trims_overlap_and_zero_drift_over_steps() {
        let t0 = Ticks::from_secs(50);
        let mut mixer = MultiStreamMixer::new(48_000, 2, t0);
        let s = mixer.add_stream();

        let mut out = Vec::new();
        // Emit 100 ms of silence.
        mixer.emit_until(t0 + Ticks::from_millis(100), &mut out);
        assert_eq!(mixer.emitted_frames(), 4_800);

        // Late packet stamped at 90 ms for 20 ms (960 frames): first 10 ms trimmed, last 10 ms kept.
        mixer.push_samples(s, t0 + Ticks::from_millis(90), &vec![0.5; 960 * 2], 2);

        // Emit next 10 ms -> should carry the remaining 10 ms of the late packet.
        mixer.emit_until(t0 + Ticks::from_millis(110), &mut out);
        let last = out.last().unwrap();
        assert_eq!(last.time, t0 + Ticks::from_millis(100));
        assert_eq!(last.frames(), 480);
        assert!(last.samples.iter().all(|&v| (v - 0.5).abs() < 1e-6));

        // Irregular steps totaling 3.000 s from t0 produce exact 144,000 frames with zero drift.
        let mut cur = t0 + Ticks::from_millis(110);
        for step_idx in 0..289 {
            let delta = if step_idx % 2 == 0 { 93_333 } else { 106_667 };
            cur = cur + Ticks(delta);
            if cur > t0 + Ticks::from_secs(3) {
                cur = t0 + Ticks::from_secs(3);
            }
            mixer.emit_until(cur, &mut out);
        }
        mixer.emit_until(t0 + Ticks::from_secs(3), &mut out);
        assert_eq!(mixer.emitted_frames(), 3 * 48_000);
        for pair in out.windows(2) {
            assert!(pair[0].time < pair[1].time);
        }
    }
}
