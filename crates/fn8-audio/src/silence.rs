//! Silence detection and zero-sample gap filling on the QPC timeline.
//!
//! WASAPI loopback delivers no buffers while the target process or output endpoint
//! is silent. [`SilenceFiller`] turns gaps in QPC [`Ticks`]
//! into zero-valued [`AudioChunk`]s so downstream AAC encoding sees an unbroken stream.

use fn8_types::Ticks;
use fn8_types::media::AudioChunk;

/// Default minimum QPC gap (`2 ms`) treated as missing loopback audio rather than clock jitter.
///
/// WASAPI shared-mode periods are typically `10 ms` (minimum `2.67 ms`), whereas normal
/// QPC timestamp jitter between consecutive packets is under `0.5 ms`.
pub const DEFAULT_MIN_SILENCE_GAP: Ticks = Ticks::from_millis(2);

/// Returns the number of zero audio frames needed to fill `gap` at `sample_rate`.
///
/// Returns `0` when `gap < min_gap`, `gap <= Ticks::ZERO`, or `sample_rate == 0`.
pub fn silence_frames_for_gap(gap: Ticks, sample_rate: u32, min_gap: Ticks) -> usize {
    if sample_rate == 0 || gap <= Ticks::ZERO || gap < min_gap {
        return 0;
    }
    let half_sec = Ticks::PER_SECOND as i128 / 2;
    ((gap.0 as i128 * sample_rate as i128 + half_sec) / Ticks::PER_SECOND as i128) as usize
}

/// Stateful QPC timeline tracker that fills silent loopback intervals with zero samples.
#[derive(Clone, Debug)]
pub struct SilenceFiller {
    sample_rate: u32,
    channels: u16,
    anchor_time: Option<Ticks>,
    frames_since_anchor: u64,
    last_emitted_time: Option<Ticks>,
    last_was_silence_fill: bool,
}

impl SilenceFiller {
    /// Creates a silence filler that anchors its timeline on the first pushed chunk.
    pub fn new(sample_rate: u32, channels: u16) -> Self {
        Self {
            sample_rate,
            channels,
            anchor_time: None,
            frames_since_anchor: 0,
            last_emitted_time: None,
            last_was_silence_fill: false,
        }
    }

    /// Creates a silence filler anchored at `start_time` so initial silence is filled
    /// even if WASAPI sends no packets at the start of capture.
    pub fn with_start_time(sample_rate: u32, channels: u16, start_time: Ticks) -> Self {
        Self {
            sample_rate,
            channels,
            anchor_time: Some(start_time),
            frames_since_anchor: 0,
            last_emitted_time: None,
            last_was_silence_fill: false,
        }
    }

    /// Expected QPC [`Ticks`] of the next sample frame based on the current anchor.
    pub fn expected_next_time(&self) -> Option<Ticks> {
        let anchor = self.anchor_time?;
        if self.sample_rate == 0 {
            return Some(anchor);
        }
        let offset_ticks = (self.frames_since_anchor as i128 * Ticks::PER_SECOND as i128
            / self.sample_rate as i128) as i64;
        Some(Ticks(anchor.0 + offset_ticks))
    }

    /// Processes an incoming capture `chunk`, emitting any needed zero-fill chunks first
    /// followed by `chunk` (with strictly increasing QPC [`Ticks`]).
    pub fn push_chunk(&mut self, mut chunk: AudioChunk, out: &mut Vec<AudioChunk>) {
        if chunk.frames() == 0 || self.sample_rate == 0 || self.channels == 0 {
            return;
        }

        let Some(expected) = self.expected_next_time() else {
            self.anchor_time = Some(chunk.time);
            self.frames_since_anchor = chunk.frames() as u64;
            self.last_emitted_time = Some(chunk.time);
            self.last_was_silence_fill = false;
            out.push(chunk);
            return;
        };

        let gap = chunk.time - expected;
        if gap >= DEFAULT_MIN_SILENCE_GAP {
            let gap_frames = silence_frames_for_gap(gap, self.sample_rate, DEFAULT_MIN_SILENCE_GAP);
            if gap_frames > 0 {
                self.emit_zero_frames(gap_frames, out);
            }
            chunk.time = self.ensure_increasing_time(chunk.time);
            self.anchor_time = Some(chunk.time);
            self.frames_since_anchor = chunk.frames() as u64;
            self.last_emitted_time = Some(chunk.time);
            self.last_was_silence_fill = false;
            out.push(chunk);
            return;
        }

        if gap < Ticks::ZERO && self.last_was_silence_fill {
            // Trim frames already covered by an earlier real-time silence fill.
            let overlap_ticks = expected.0 - chunk.time.0;
            let half_sec = Ticks::PER_SECOND as i128 / 2;
            let overlap_frames = ((overlap_ticks as i128 * self.sample_rate as i128 + half_sec)
                / Ticks::PER_SECOND as i128) as usize;
            if overlap_frames >= chunk.frames() {
                return;
            }
            if overlap_frames > 0 {
                let drop_samples = overlap_frames * chunk.channels as usize;
                chunk.samples.drain(..drop_samples);
                chunk.time = expected;
            }
        }

        chunk.time = self.ensure_increasing_time(chunk.time);
        self.anchor_time = Some(chunk.time);
        self.frames_since_anchor = chunk.frames() as u64;
        self.last_emitted_time = Some(chunk.time);
        self.last_was_silence_fill = false;
        out.push(chunk);
    }

    /// Emits zero samples up to `target_time` when no capture packets have arrived.
    ///
    /// Uses integer frame counts measured from `anchor_time` so repeated calls over long
    /// silences accumulate zero rounding drift.
    pub fn fill_until(&mut self, target_time: Ticks, out: &mut Vec<AudioChunk>) {
        if self.sample_rate == 0 || self.channels == 0 {
            return;
        }
        let Some(anchor) = self.anchor_time else {
            return;
        };
        let Some(expected) = self.expected_next_time() else {
            return;
        };
        if target_time <= expected || (target_time - expected) < DEFAULT_MIN_SILENCE_GAP {
            return;
        }

        let elapsed_ticks = target_time.0 - anchor.0;
        if elapsed_ticks <= 0 {
            return;
        }
        let target_frames =
            (elapsed_ticks as i128 * self.sample_rate as i128 / Ticks::PER_SECOND as i128) as u64;
        if target_frames > self.frames_since_anchor {
            let needed = (target_frames - self.frames_since_anchor) as usize;
            self.emit_zero_frames(needed, out);
        }
    }

    fn ensure_increasing_time(&self, candidate: Ticks) -> Ticks {
        match self.last_emitted_time {
            Some(prev) if candidate <= prev => {
                let next_floor = Ticks(prev.0 + 1);
                self.expected_next_time()
                    .map_or(next_floor, |exp| exp.max(next_floor))
            }
            _ => candidate,
        }
    }

    fn emit_zero_frames(&mut self, mut remaining_frames: usize, out: &mut Vec<AudioChunk>) {
        let max_chunk_frames = (self.sample_rate as usize).max(1);
        let ch = self.channels as usize;
        while remaining_frames > 0 {
            let chunk_frames = remaining_frames.min(max_chunk_frames);
            let raw_time = self.expected_next_time().unwrap_or(Ticks::ZERO);
            let time = self.ensure_increasing_time(raw_time);
            out.push(AudioChunk {
                time,
                sample_rate: self.sample_rate,
                channels: self.channels,
                samples: vec![0.0; chunk_frames * ch],
            });
            self.last_emitted_time = Some(time);
            self.frames_since_anchor += chunk_frames as u64;
            self.last_was_silence_fill = true;
            remaining_frames -= chunk_frames;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Feeds `chunks` through a filler anchored on the first chunk.
    fn fill_silence_gaps<I>(chunks: I, sample_rate: u32, channels: u16) -> Vec<AudioChunk>
    where
        I: IntoIterator<Item = AudioChunk>,
    {
        let mut filler = SilenceFiller::new(sample_rate, channels);
        let mut out = Vec::new();
        for chunk in chunks {
            filler.push_chunk(chunk, &mut out);
        }
        out
    }

    fn make_chunk(time: Ticks, frames: usize, value: f32) -> AudioChunk {
        AudioChunk {
            time,
            sample_rate: 48_000,
            channels: 2,
            samples: vec![value; frames * 2],
        }
    }

    #[test]
    fn fifty_ms_gap_gives_2400_zero_frames_at_48khz() {
        assert_eq!(
            silence_frames_for_gap(Ticks::from_millis(50), 48_000, DEFAULT_MIN_SILENCE_GAP),
            2_400
        );

        // Chunk 1: 10 ms (480 frames) starting at t = 1.000 s -> ends at 1.010 s.
        // Chunk 2: starts 50 ms later at t = 1.060 s.
        let t0 = Ticks::from_secs(1);
        let c1 = make_chunk(t0, 480, 0.25);
        let c2 = make_chunk(t0 + Ticks::from_millis(60), 480, 0.5);

        let filled = fill_silence_gaps([c1, c2], 48_000, 2);
        assert_eq!(filled.len(), 3, "expected [c1, silence_50ms, c2]");
        assert_eq!(filled[0].frames(), 480);
        assert_eq!(filled[1].frames(), 2_400);
        assert!(filled[1].samples.iter().all(|&s| s == 0.0));
        assert_eq!(filled[1].time, t0 + Ticks::from_millis(10));
        assert_eq!(filled[2].frames(), 480);
        assert_eq!(filled[2].time, t0 + Ticks::from_millis(60));
        assert!(filled[0].time < filled[1].time && filled[1].time < filled[2].time);
    }

    #[test]
    fn no_fill_when_chunks_are_continuous() {
        let t0 = Ticks::from_secs(5);
        // 10 consecutive 10 ms (480-frame) chunks with tiny realistic QPC jitter (+/- 5 us = 50 ticks).
        let jitter = [0_i64, 40, -30, 0, 50, -45, 20, -10, 0, 35];
        let mut input = Vec::new();
        for (i, &j) in jitter.iter().enumerate() {
            let nominal = t0 + Ticks::from_millis(i as i64 * 10);
            input.push(make_chunk(Ticks(nominal.0 + j), 480, 0.1));
        }

        let filled = fill_silence_gaps(input.clone(), 48_000, 2);
        assert_eq!(
            filled.len(),
            input.len(),
            "must not insert silence into continuous audio"
        );
        let total_frames: usize = filled.iter().map(AudioChunk::frames).sum();
        assert_eq!(total_frames, 10 * 480);
        for pair in filled.windows(2) {
            assert!(
                pair[0].time < pair[1].time,
                "timestamps must strictly increase"
            );
        }
    }

    #[test]
    fn times_stay_increasing_across_gaps_and_regressing_timestamps() {
        let t0 = Ticks::from_secs(10);
        let chunks = vec![
            make_chunk(t0, 480, 0.2),
            // Duplicate / regressing timestamp (e.g. driver timestamp glitch):
            make_chunk(t0, 480, 0.3),
            // 2.5 s silence gap (spans multiple 1-second silence chunks):
            make_chunk(t0 + Ticks::from_millis(2_520), 480, 0.4),
        ];

        let filled = fill_silence_gaps(chunks, 48_000, 2);
        assert!(filled.len() >= 5);
        for pair in filled.windows(2) {
            assert!(
                pair[0].time < pair[1].time,
                "non-increasing chunk times: {:?} then {:?}",
                pair[0].time,
                pair[1].time
            );
        }
    }

    #[test]
    fn fill_until_accumulates_zero_drift_over_many_steps() {
        let start = Ticks::from_secs(100);
        let mut filler = SilenceFiller::with_start_time(48_000, 2, start);
        let mut out = Vec::new();

        // Advance in irregular sub-steps totaling 3.000 s.
        let mut cur = start;
        for step_idx in 0..250 {
            let delta_ticks = if step_idx % 2 == 0 { 113_777 } else { 126_223 };
            cur = cur + Ticks(delta_ticks);
            filler.fill_until(cur, &mut out);
        }
        assert_eq!(cur - start, Ticks::from_secs(3));

        let total_frames: usize = out.iter().map(AudioChunk::frames).sum();
        assert_eq!(total_frames, 3 * 48_000);
        for pair in out.windows(2) {
            assert!(pair[0].time < pair[1].time);
        }
    }

    #[test]
    fn late_packet_after_realtime_fill_keeps_one_continuous_timeline() {
        let start = Ticks::from_secs(50);
        let mut filler = SilenceFiller::with_start_time(48_000, 2, start);
        let mut out = Vec::new();

        // Real-time fill covers 0..100 ms with silence.
        filler.fill_until(start + Ticks::from_millis(100), &mut out);
        assert_eq!(out.iter().map(AudioChunk::frames).sum::<usize>(), 4_800);

        // A packet stamped at 90 ms arrives late: its first 10 ms overlap the silence and
        // are dropped, the rest continues the timeline at exactly 100 ms.
        filler.push_chunk(
            make_chunk(start + Ticks::from_millis(90), 960, 0.5),
            &mut out,
        );
        let last = out.last().unwrap();
        assert_eq!(last.frames(), 480);
        assert_eq!(last.time, start + Ticks::from_millis(100));

        // A packet stamped entirely inside the filled range is dropped.
        filler.fill_until(start + Ticks::from_millis(200), &mut out);
        let before = out.len();
        filler.push_chunk(
            make_chunk(start + Ticks::from_millis(150), 480, 0.5),
            &mut out,
        );
        assert_eq!(out.len(), before);

        // Frame total matches elapsed QPC time, and times increase.
        assert_eq!(out.iter().map(AudioChunk::frames).sum::<usize>(), 9_600);
        for pair in out.windows(2) {
            assert!(pair[0].time < pair[1].time);
        }
    }
}
