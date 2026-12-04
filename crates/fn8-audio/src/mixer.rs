//! Pure mixing of game audio and optional microphone input.
//!
//! Game loopback (with silence fill) drives the output cadence and QPC timestamps.
//! Microphone samples wait in a bounded FIFO and are summed into each outgoing game
//! chunk. The sum is limited to `-1.0..=1.0`, so loud input saturates and never wraps.

use std::collections::VecDeque;

use fn8_types::media::AudioChunk;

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
}
