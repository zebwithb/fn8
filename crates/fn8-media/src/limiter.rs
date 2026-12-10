//! The peak limiter of fn8 (moved from `fn8-export` in WP-A8, its output unchanged): the
//! export limits an edited sound with it, and `Balance` (`crate::balance`) limits the new mix
//! of a clip.
//!
//! The limiter runs in one streaming pass: it holds the state of about 10 ms of frames, not a
//! copy of the sound. Each frame before the first frame over the ceiling keeps the gain 1, so
//! the pass starts shortly before that frame.

use std::collections::VecDeque;

/// The peak limit: -1 dBFS (`design/v2/spec.md` section 13.4 rule 6).
pub const LIMIT_CEILING: f32 = 0.891_250_9;
/// The limiter looks this far ahead and behind a peak, in milliseconds.
pub const LIMIT_LOOKAHEAD_MS: u32 = 5;
/// The time constant of the limiter release, in seconds.
pub const LIMIT_RELEASE_SECONDS: f64 = 0.08;

/// Limits the interleaved `samples` to `ceiling` with a look-ahead limiter: the gain falls
/// smoothly over 5 ms before a peak, so each sample stays at or below `ceiling`, and rises
/// again with a release of 80 ms. Samples that stay below `ceiling` do not change.
pub fn limit(samples: &mut [f32], channels: usize, sr: u32, ceiling: f32) {
    let channels = channels.max(1);
    let Some(first) = first_over_from(samples, channels, ceiling, 1.0, 0) else {
        return;
    };
    limit_from(samples, channels, sr, ceiling, first);
}

/// Limits `samples` starting from a known `first` frame over `ceiling` (all earlier frames
/// must already satisfy `|s| <= ceiling`).
pub(crate) fn limit_from(
    samples: &mut [f32],
    channels: usize,
    sr: u32,
    ceiling: f32,
    first: usize,
) {
    let channels = channels.max(1);
    let mut apply = Apply { samples, ceiling };
    run(&mut apply, channels, sr, ceiling, 1.0, first);
}

/// What [`limiter_changes`] counted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LimiterCount {
    /// The sample values that [`limit`] changes by more than the epsilon: all of them when
    /// `complete`, else the count at the moment it passed the stop value.
    pub changed: usize,
    /// The count went to the end of the sound.
    pub complete: bool,
}

/// Counts the sample values of `samples` times `scale` (each value `s * scale` in `f32`, as a
/// copy with this gain holds them) that [`limit`] with `ceiling` changes by more than
/// `epsilon`. It makes no copy of the sound and does not change `samples`. The count stops
/// when it passes `stop_above` (then `complete` is false). The count is exact: equal to a
/// count on a limited copy.
pub fn limiter_changes(
    samples: &[f32],
    channels: usize,
    sr: u32,
    ceiling: f32,
    scale: f32,
    epsilon: f32,
    stop_above: usize,
) -> LimiterCount {
    limiter_changes_from(
        samples, channels, sr, ceiling, scale, epsilon, stop_above, 0,
    )
    .0
}

/// Like [`limiter_changes`], but starts scanning for the first frame over `ceiling` at
/// `start_frame` (caller guarantees no earlier frame exceeds `ceiling` at `scale`), and also
/// returns the first frame found over `ceiling` (if any).
#[allow(clippy::too_many_arguments)]
pub(crate) fn limiter_changes_from(
    samples: &[f32],
    channels: usize,
    sr: u32,
    ceiling: f32,
    scale: f32,
    epsilon: f32,
    stop_above: usize,
    start_frame: usize,
) -> (LimiterCount, Option<usize>) {
    let channels = channels.max(1);
    let Some(first) = first_over_from(samples, channels, ceiling, scale, start_frame) else {
        return (
            LimiterCount {
                changed: 0,
                complete: true,
            },
            None,
        );
    };
    let mut count = Count {
        samples,
        ceiling,
        epsilon,
        stop_above,
        changed: 0,
    };
    let complete = run(&mut count, channels, sr, ceiling, scale, first);
    (
        LimiterCount {
            changed: count.changed,
            complete,
        },
        Some(first),
    )
}

/// The first frame at or after `start_frame` with a value of `|s * scale| > ceiling`.
fn first_over_from(
    samples: &[f32],
    channels: usize,
    ceiling: f32,
    scale: f32,
    start_frame: usize,
) -> Option<usize> {
    let offset = start_frame.saturating_mul(channels);
    let tail = samples.get(offset..)?;
    tail.iter()
        .position(|&s| (s * scale).abs() > ceiling)
        .map(|i| (offset + i) / channels)
}

/// The sound of one limiter pass. The pass reads frames ahead of the frame that gets its gain.
trait Frames {
    /// The interleaved samples.
    fn samples(&self) -> &[f32];
    /// Frame `j` (its values at `range`) gets `gain`. Returns `false` to stop the pass.
    fn gain(&mut self, range: std::ops::Range<usize>, scale: f32, gain: f32) -> bool;
}

/// Writes the limited sound in place ([`limit`]).
struct Apply<'a> {
    samples: &'a mut [f32],
    ceiling: f32,
}

impl Frames for Apply<'_> {
    #[inline]
    fn samples(&self) -> &[f32] {
        self.samples
    }

    #[inline]
    fn gain(&mut self, range: std::ops::Range<usize>, _scale: f32, gain: f32) -> bool {
        if gain == 1.0 {
            for s in &mut self.samples[range] {
                if s.abs() > self.ceiling {
                    *s = s.clamp(-self.ceiling, self.ceiling);
                }
            }
            return true;
        }
        for s in &mut self.samples[range] {
            *s = (*s * gain).clamp(-self.ceiling, self.ceiling);
        }
        true
    }
}

/// Counts the changed values ([`limiter_changes`]).
struct Count<'a> {
    samples: &'a [f32],
    ceiling: f32,
    epsilon: f32,
    stop_above: usize,
    changed: usize,
}

impl Frames for Count<'_> {
    #[inline]
    fn samples(&self) -> &[f32] {
        self.samples
    }

    #[inline]
    fn gain(&mut self, range: std::ops::Range<usize>, scale: f32, gain: f32) -> bool {
        if gain == 1.0 {
            for &s in &self.samples[range] {
                let x = s * scale;
                if x.abs() - self.ceiling > self.epsilon {
                    self.changed += 1;
                }
            }
            return self.changed <= self.stop_above;
        }
        for &s in &self.samples[range] {
            let x = s * scale;
            if ((x * gain).clamp(-self.ceiling, self.ceiling) - x).abs() > self.epsilon {
                self.changed += 1;
            }
        }
        self.changed <= self.stop_above
    }
}

/// One pass of the limiter. `first`: the first frame over the ceiling. Returns `false` when
/// `frames` stopped the pass.
///
/// The steps for each frame: the gain that the frame needs (`ceiling / peak`, or 1), the
/// lowest need within `reach` frames on each side (a monotonic queue), the mean of that low
/// over the same window (from running sums in `f64`), then the release:
/// `gain = min(mean, gain + (1 - gain) * coef)`. The pass gives the numbers of these steps
/// over whole arrays from frame 0: each frame before `first` needs 1, so each frame before
/// `base` has the low 1, the running sum at a frame `k <= base` is `k`, and each frame whose
/// window ends at or before `base` keeps the gain 1.
fn run(
    frames: &mut impl Frames,
    channels: usize,
    sr: u32,
    ceiling: f32,
    scale: f32,
    first: usize,
) -> bool {
    let total = frames.samples().len() / channels;
    let reach = (sr * LIMIT_LOOKAHEAD_MS / 1000).max(1) as usize;
    let coef = (1.0 - (-1.0 / (f64::from(sr) * LIMIT_RELEASE_SECONDS)).exp()) as f32;
    let start = first.saturating_sub(reach);
    let base = start.saturating_sub(reach);
    // Power-of-two ring buffer for prefix sums: avoids 4 integer divisions per frame.
    let ring = (2 * reach + 2).next_power_of_two();
    let mask = ring - 1;
    let mut sums = vec![0f64; ring];
    let sum_at =
        |sums: &[f64], k: usize| -> f64 { if k <= base { k as f64 } else { sums[k & mask] } };
    let mut queue: VecDeque<(usize, f32)> = VecDeque::with_capacity(2 * reach + 2);
    let mut gain = 1f32;
    // The next frame that gets its gain.
    let mut next = base.saturating_sub(reach);
    let two_reach = 2 * reach;
    for i in start..total + reach {
        if i < total {
            let samples = frames.samples();
            let peak = if channels == 2 {
                let idx = i * 2;
                (samples[idx] * scale)
                    .abs()
                    .max((samples[idx + 1] * scale).abs())
            } else if channels == 1 {
                (samples[i] * scale).abs()
            } else {
                samples[i * channels..(i + 1) * channels]
                    .iter()
                    .fold(0f32, |m, &s| m.max((s * scale).abs()))
            };
            // Frames with `need == 1.0` never lower the sliding minimum (empty queue defaults
            // to 1.0), so skipping them leaves `queue` empty across all quiet stretches.
            if peak > ceiling {
                let need = ceiling / peak;
                while queue.back().is_some_and(|&(_, b)| b >= need) {
                    queue.pop_back();
                }
                queue.push_back((i, need));
            }
        }
        if i < reach {
            continue;
        }
        let center = i - reach;
        while queue.front().is_some_and(|&(f, _)| f + two_reach < i) {
            queue.pop_front();
        }
        let low = queue.front().map_or(1.0, |&(_, need)| need);
        sums[(center + 1) & mask] = sum_at(&sums, center) + f64::from(low);
        // Each frame whose window ends at `center` (or the last frames) has its mean now.
        let last = if center + 1 == total {
            total
        } else {
            (center + 1).saturating_sub(reach)
        };
        while next < last {
            let from = next.saturating_sub(reach);
            let to = (next + reach + 1).min(total);
            let smooth = ((sum_at(&sums, to) - sum_at(&sums, from)) / (to - from) as f64) as f32;
            gain = smooth.min(gain + (1.0 - gain) * coef);
            if !frames.gain(next * channels..(next + 1) * channels, scale, gain) {
                return false;
            }
            next += 1;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fixed test signal for the limiter: `frames` of LCG noise in `channels` channels at
    /// 0.4, with bursts over the ceiling at the start, in the middle and at the end.
    fn limiter_signal(frames: usize, channels: usize, seed: u64) -> Vec<f32> {
        let mut state = seed;
        let mut out = Vec::with_capacity(frames * channels);
        for i in 0..frames {
            let level = match i {
                0..=100 => 1.6,
                _ if (frames / 3..frames / 3 + 480).contains(&i) => 2.5,
                _ if (frames / 2..frames / 2 + 2_400).contains(&i) => 0.95,
                _ if i + 50 >= frames => 1.2,
                _ => 0.4,
            };
            for _ in 0..channels {
                state = state
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                let unit = (state >> 40) as f32 / (1u64 << 24) as f32 * 2.0 - 1.0;
                out.push(level * unit);
            }
        }
        out
    }

    /// FNV-1a over the bits of `samples`.
    fn bits_hash(samples: &[f32]) -> u64 {
        samples.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, s| {
            s.to_bits()
                .to_le_bytes()
                .iter()
                .fold(h, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
        })
    }

    /// The limiter of `fn8-export` before the move (master `c19355b`), as it was: the
    /// reference of the streaming pass.
    fn limit_before_move(samples: &mut [f32], channels: usize, sr: u32, ceiling: f32) {
        let frames = samples.len() / channels.max(1);
        if samples.iter().all(|s| s.abs() <= ceiling) {
            return;
        }
        let needed: Vec<f32> = samples
            .chunks_exact(channels)
            .map(|frame| {
                let peak = frame.iter().fold(0f32, |m, s| m.max(s.abs()));
                if peak > ceiling { ceiling / peak } else { 1.0 }
            })
            .collect();
        let reach = (sr * LIMIT_LOOKAHEAD_MS / 1000).max(1) as usize;
        let mut low = vec![1f32; frames];
        let mut queue: VecDeque<usize> = VecDeque::new();
        for i in 0..frames + reach {
            if i < frames {
                while queue.back().is_some_and(|&b| needed[b] >= needed[i]) {
                    queue.pop_back();
                }
                queue.push_back(i);
            }
            if i >= reach {
                let center = i - reach;
                while queue.front().is_some_and(|&f| f + 2 * reach < i) {
                    queue.pop_front();
                }
                low[center] = queue.front().map_or(1.0, |&f| needed[f]);
            }
        }
        let mut sums = vec![0f64; frames + 1];
        for i in 0..frames {
            sums[i + 1] = sums[i] + f64::from(low[i]);
        }
        let coef = (1.0 - (-1.0 / (f64::from(sr) * LIMIT_RELEASE_SECONDS)).exp()) as f32;
        let mut gain = 1f32;
        for i in 0..frames {
            let from = i.saturating_sub(reach);
            let to = (i + reach + 1).min(frames);
            let smooth = ((sums[to] - sums[from]) / (to - from) as f64) as f32;
            gain = smooth.min(gain + (1.0 - gain) * coef);
            for s in &mut samples[i * channels..(i + 1) * channels] {
                *s = (*s * gain).clamp(-ceiling, ceiling);
            }
        }
    }

    /// Test 6 of WP-A8: the output after the move is equal, bit for bit, to the output before
    /// it. The hashes come from `fn8_export::audio::limit` at master `c19355b`, before the move
    /// (a test of that code printed them).
    #[test]
    fn the_moved_limiter_gives_the_output_of_before_the_move() {
        for (channels, ceiling, seed, input, output) in [
            (
                2usize,
                LIMIT_CEILING,
                7u64,
                0x2737_2f37_c653_e802u64,
                0xcfab_e5a3_fa01_f72au64,
            ),
            (
                1,
                LIMIT_CEILING,
                11,
                0xfcdc_a839_8b51_f38c,
                0xad17_a949_742b_16b3,
            ),
            (2, 0.5, 13, 0xbabf_4b85_a679_7e86, 0x2c49_70a1_4061_42d9),
        ] {
            let mut x = limiter_signal(96_000, channels, seed);
            assert_eq!(bits_hash(&x), input);
            // The code of before the move gives this output too.
            let mut old = x.clone();
            limit_before_move(&mut old, channels, 48_000, ceiling);
            assert_eq!(bits_hash(&old), output, "the code of before the move");
            limit(&mut x, channels, 48_000, ceiling);
            assert_eq!(
                bits_hash(&x),
                output,
                "{channels} channels, ceiling {ceiling}"
            );
        }
    }

    /// The streaming pass gives the samples of the whole-array limiter, also where the first
    /// peak is in the first frames, late, or in the last frames, and for short sounds.
    #[test]
    fn the_streaming_pass_equals_the_whole_array_limiter() {
        let mut state = 99u64;
        let mut unit = move || {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (state >> 40) as f32 / (1u64 << 24) as f32 * 2.0 - 1.0
        };
        for (frames, channels, peaks) in [
            (48_000usize, 2usize, vec![0usize]),
            (48_000, 2, vec![30_000]),
            (48_000, 1, vec![100, 101, 600]),
            (48_000, 2, vec![47_999]),
            (48_000, 2, vec![239, 240, 241, 480, 481]),
            (300, 2, vec![150]),
            (10, 2, vec![3]),
            (48_000, 2, vec![10_000, 10_300, 20_000, 40_000]),
        ] {
            let mut x: Vec<f32> = (0..frames * channels).map(|_| 0.3 * unit()).collect();
            for &p in &peaks {
                x[p * channels] = 1.7 * unit().signum();
            }
            let mut want = x.clone();
            limit_before_move(&mut want, channels, 48_000, LIMIT_CEILING);
            // The count of the changed values, with and without a gain on the input.
            for scale in [1.0f32, 0.8, 1.9] {
                let mut scaled: Vec<f32> = x.iter().map(|s| s * scale).collect();
                let before = scaled.clone();
                limit_before_move(&mut scaled, channels, 48_000, LIMIT_CEILING);
                let changed = scaled
                    .iter()
                    .zip(&before)
                    .filter(|(a, b)| (*a - *b).abs() > 1e-7)
                    .count();
                let count =
                    limiter_changes(&x, channels, 48_000, LIMIT_CEILING, scale, 1e-7, usize::MAX);
                assert_eq!(
                    count,
                    LimiterCount {
                        changed,
                        complete: true
                    },
                    "{frames} frames, peaks {peaks:?}, scale {scale}"
                );
                if changed > 0 {
                    let stopped = limiter_changes(
                        &x,
                        channels,
                        48_000,
                        LIMIT_CEILING,
                        scale,
                        1e-7,
                        changed / 2,
                    );
                    assert!(!stopped.complete && stopped.changed > changed / 2);
                }
            }
            limit(&mut x, channels, 48_000, LIMIT_CEILING);
            assert_eq!(
                bits_hash(&x),
                bits_hash(&want),
                "{frames} frames, peaks {peaks:?}"
            );
        }
    }

    /// The streaming pass against the whole-array limiter on 300 sounds from a fixed seed:
    /// lengths around the window of the limiter, 1 or 2 channels, 0 to 6 peaks at any place,
    /// 2 ceilings, a gain on the input of the count. The samples are equal bit for bit, and
    /// the count of the changed values is the count on a limited copy.
    #[test]
    fn the_streaming_pass_equals_the_whole_array_limiter_on_many_sounds() {
        let mut state = 2026u64;
        // 24 bits.
        let mut next = move || {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (state >> 40) as u32
        };
        for case in 0..300 {
            let channels = 1 + (next() % 2) as usize;
            let frames = 1 + (next() % 3_000) as usize;
            let level = (next() % 700) as f32 / 1_000.0;
            let ceiling = if next() % 2 == 0 { LIMIT_CEILING } else { 0.5 };
            let mut x: Vec<f32> = (0..frames * channels)
                .map(|_| level * (next() as f32 / (1u32 << 23) as f32 - 1.0))
                .collect();
            for _ in 0..next() % 7 {
                let at = next() as usize % x.len();
                x[at] = 0.9 + (next() % 2_100) as f32 / 1_000.0;
            }
            let scale = 0.5 + (next() % 1_500) as f32 / 1_000.0;
            let mut scaled: Vec<f32> = x.iter().map(|s| s * scale).collect();
            let before = scaled.clone();
            limit_before_move(&mut scaled, channels, 48_000, ceiling);
            let changed = scaled
                .iter()
                .zip(&before)
                .filter(|(a, b)| (*a - *b).abs() > 1e-7)
                .count();
            assert_eq!(
                limiter_changes(&x, channels, 48_000, ceiling, scale, 1e-7, usize::MAX),
                LimiterCount {
                    changed,
                    complete: true
                },
                "case {case}: {frames} frames, {channels} channels, scale {scale}"
            );
            let mut want = x.clone();
            limit_before_move(&mut want, channels, 48_000, ceiling);
            limit(&mut x, channels, 48_000, ceiling);
            assert_eq!(
                bits_hash(&x),
                bits_hash(&want),
                "case {case}: {frames} frames, {channels} channels"
            );
        }
    }

    #[test]
    fn the_limiter_holds_the_ceiling_and_leaves_quiet_sound_alone() {
        let sr = 48_000u32;
        // 1 kHz stereo at 0.3, with a burst at 2.0 from 0.5 s to 0.51 s.
        let mut samples = Vec::new();
        for i in 0..sr {
            let t = f64::from(i) / f64::from(sr);
            let level = if (0.5..0.51).contains(&t) { 2.0 } else { 0.3 };
            let v = (level * (2.0 * std::f64::consts::PI * 1000.0 * t).sin()) as f32;
            samples.extend([v, v]);
        }
        let original = samples.clone();
        limit(&mut samples, 2, sr, LIMIT_CEILING);
        let peak = samples.iter().fold(0f32, |m, s| m.max(s.abs()));
        assert!(peak <= LIMIT_CEILING, "peak {peak}");
        // More than the look-ahead before the burst: unchanged.
        let before = (0.49 * f64::from(sr)) as usize * 2;
        assert_eq!(&samples[..before], &original[..before]);
        // 0.4 s after the burst the release is done.
        let after = (0.91 * f64::from(sr)) as usize * 2;
        for (a, b) in samples[after..].iter().zip(&original[after..]) {
            assert!((a - b).abs() <= 0.003, "{a} vs {b}");
        }
        // Sound below the ceiling does not change at all.
        let mut quiet = original[..before].to_vec();
        limit(&mut quiet, 2, sr, LIMIT_CEILING);
        assert_eq!(quiet, &original[..before]);
    }
}
