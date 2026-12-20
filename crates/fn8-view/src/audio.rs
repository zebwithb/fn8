//! The sound of the player (`design/v2/spec.md` section 13.4 rule 10): the tracks of a clip play
//! with the volume and mute of each lane, on the time line of the export (removed parts
//! skipped, each part at its speed with its pitch kept). The Rust form of the math of
//! `ui/src/lib/audio.ts`.
//!
//! The Svelte app builds a Web Audio graph. Here the mix is data: [`mix_plan`] gives the pieces
//! of each lane in the order of the export, [`StretchCache`] the samples of a part at a speed
//! other than 1x, and [`lane_gain`] the gain of a lane. The player (`fn8-player`) plays them.
//! The decoded track comes from `Backend::decode_track` as `fn8_ui::types::TrackAudio`, with no
//! byte form to parse. The limiter of the export is `fn8_media::limit` with
//! `fn8_media::LIMIT_CEILING` (-1 dBFS); the player limits its mix block by block with
//! [`PlayerLimiter`], with the same ceiling.

use std::collections::HashMap;

use fn8_types::edit::{ClipEdits, Speed};
use fn8_ui::types::TrackAudio;

use crate::edits::{OutputSegment, output_segments, round_half_up};

/// The samples of `audio` as one list for each channel.
pub fn deinterleave(audio: &TrackAudio) -> Vec<Vec<f32>> {
    let channels = usize::from(audio.channels.max(1));
    let frames = audio.samples.len() / channels;
    (0..channels)
        .map(|c| {
            audio
                .samples
                .chunks_exact(channels)
                .take(frames)
                .map(|frame| frame[c])
                .collect()
        })
        .collect()
}

/// Plays `channels` at `speed` with the same pitch (WSOLA: overlap-add of 40 ms windows, each
/// shifted up to 10 ms to fit the window before it). The result is `length / speed` long.
pub fn stretch(channels: &[Vec<f32>], speed: f64, sample_rate: u32) -> Vec<Vec<f32>> {
    let length = channels.first().map_or(0, Vec::len);
    if speed == 1.0 || length == 0 {
        return channels.to_vec();
    }
    let out_length = round_half_up(length as f64 / speed) as usize;
    let rate = f64::from(sample_rate);
    let window = (2 * round_half_up(rate * 0.02) as usize).max(8);
    let hop = window / 2;
    let tolerance = round_half_up(rate * 0.01) as i64;
    let weights: Vec<f32> = (0..window)
        .map(|i| (0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / window as f64).cos()) as f32)
        .collect();
    let mut mono = vec![0f32; length];
    for channel in channels {
        for (m, &s) in mono.iter_mut().zip(channel) {
            *m += s / channels.len() as f32;
        }
    }
    let mut out = vec![vec![0f32; out_length + window]; channels.len()];
    let mut norm = vec![0f32; out_length + window];
    let mut previous = 0usize;
    let mut k = 0usize;
    while k * hop < out_length {
        let nominal = round_half_up((k * hop) as f64 * speed) as i64;
        let mut position = nominal.min(length.saturating_sub(window) as i64);
        if k > 0 {
            // The window that continues the previous one best: the highest correlation with
            // the samples that follow it.
            let follow = previous + hop;
            let mut best = f64::NEG_INFINITY;
            let mut shift = -tolerance;
            while shift <= tolerance {
                let at = nominal + shift;
                shift += 2;
                if at < 0 || at as usize + window > length || follow + hop > length {
                    continue;
                }
                let at = at as usize;
                let score: f64 = (0..hop)
                    .step_by(4)
                    .map(|i| f64::from(mono[at + i]) * f64::from(mono[follow + i]))
                    .sum();
                if score > best {
                    best = score;
                    position = at as i64;
                }
            }
        }
        let position = position.max(0) as usize;
        let out_at = k * hop;
        let count = window.min(length.saturating_sub(position));
        for (i, &weight) in weights.iter().enumerate().take(count) {
            for (o, channel) in out.iter_mut().zip(channels) {
                o[out_at + i] += channel[position + i] * weight;
            }
            norm[out_at + i] += weight;
        }
        previous = position;
        k += 1;
    }
    for channel in &mut out {
        for (sample, &n) in channel.iter_mut().zip(&norm).take(out_length) {
            if n > 1e-3 {
                *sample /= n;
            }
        }
        channel.truncate(out_length);
    }
    out
}

/// The linear gain of a lane: the gain of the track in the saved mix (`file_gain_db`,
/// `TrackAudio::gain_db`), then the volume of the lane (`gain_db`). 0 when muted.
pub fn lane_gain(file_gain_db: f64, gain_db: f64, muted: bool) -> f64 {
    if muted {
        0.0
    } else {
        10f64.powf((file_gain_db + gain_db) / 20.0)
    }
}

/// The span of the decoded sound of one lane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LaneSpan {
    /// The clip time of the first sample (`TrackAudio::start_ms`).
    pub start_ms: f64,
    /// Samples per second.
    pub sample_rate: u32,
    /// The samples of one channel.
    pub frames: usize,
}

impl LaneSpan {
    /// The span of `audio`.
    pub fn of(audio: &TrackAudio) -> Self {
        LaneSpan {
            start_ms: audio.start_ms,
            sample_rate: audio.sample_rate,
            frames: audio.samples.len() / usize::from(audio.channels.max(1)),
        }
    }
}

/// What a piece of the mix plays.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MixSource {
    /// The samples of the track itself (a part at 1x).
    Track,
    /// The stretched samples of this segment ([`StretchCache::get`]): a part at another speed.
    Stretched(OutputSegment),
}

/// One piece of the mix: lane `lane` plays `duration_s` of `source` from `offset_s`, at
/// `at_s` after the start of the player.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MixPiece {
    /// The index of the lane.
    pub lane: usize,
    /// The start, in seconds after the start of the player.
    pub at_s: f64,
    /// The samples that it plays.
    pub source: MixSource,
    /// The place in the samples of `source`, in seconds.
    pub offset_s: f64,
    /// The length, in seconds.
    pub duration_s: f64,
}

/// The frames of the stretched copy of `segment` at `sample_rate` ([`stretched_part`]).
pub fn stretched_frames(segment: &OutputSegment, sample_rate: u32) -> usize {
    let length = round_half_up(
        f64::from(segment.end_ms - segment.start_ms) * f64::from(sample_rate) / 1000.0,
    )
    .max(1.0);
    if segment.speed == Speed::Normal {
        return length as usize;
    }
    (round_half_up(length / segment.speed.factor()) as usize).max(1)
}

/// The pieces that play the lanes `lanes` on the time line of the export of `edits`, from
/// export time `from_ms`. A part at 1x plays from the track; a part at another speed plays its
/// stretched copy. The pieces of lane 0 come first, each lane in the order of the export.
pub fn mix_plan(lanes: &[LaneSpan], edits: &ClipEdits, from_ms: f64) -> Vec<MixPiece> {
    let segments: Vec<OutputSegment> = output_segments(edits)
        .into_iter()
        .filter(|s| f64::from(s.out_end_ms) > from_ms)
        .collect();
    let mut pieces = Vec::with_capacity(lanes.len() * segments.len());
    for (lane, span) in lanes.iter().enumerate() {
        let rate = f64::from(span.sample_rate.max(1));
        for segment in &segments {
            let skip_ms = (from_ms - f64::from(segment.out_start_ms)).max(0.0);
            let mut at_s = (f64::from(segment.out_start_ms) - from_ms).max(0.0) / 1000.0;
            let (source, mut offset_s, mut duration_s, frames) = if segment.speed == Speed::Normal {
                (
                    MixSource::Track,
                    (f64::from(segment.start_ms) + skip_ms - span.start_ms) / 1000.0,
                    (f64::from(segment.end_ms - segment.start_ms) - skip_ms) / 1000.0,
                    span.frames.max(1),
                )
            } else {
                (
                    MixSource::Stretched(*segment),
                    skip_ms / 1000.0,
                    (f64::from(segment.out_end_ms - segment.out_start_ms) - skip_ms) / 1000.0,
                    stretched_frames(segment, span.sample_rate),
                )
            };
            if offset_s < 0.0 {
                at_s -= offset_s;
                duration_s += offset_s;
                offset_s = 0.0;
            }
            let length_s = frames as f64 / rate;
            if duration_s <= 0.0 || offset_s >= length_s {
                continue;
            }
            pieces.push(MixPiece {
                lane,
                at_s,
                source,
                offset_s,
                duration_s: duration_s.min(length_s - offset_s),
            });
        }
    }
    pieces
}

/// The sound of `channels` (a lane that starts at clip time `start_ms`) from clip time
/// `segment.start_ms` to `segment.end_ms`, stretched to its speed. Time before or after the
/// samples is silence.
pub fn stretched_part(
    channels: &[Vec<f32>],
    start_ms: f64,
    sample_rate: u32,
    segment: &OutputSegment,
) -> Vec<Vec<f32>> {
    let rate = f64::from(sample_rate);
    let first = round_half_up((f64::from(segment.start_ms) - start_ms) * rate / 1000.0) as i64;
    let length = (round_half_up(f64::from(segment.end_ms - segment.start_ms) * rate / 1000.0)
        as usize)
        .max(1);
    let slices: Vec<Vec<f32>> = channels
        .iter()
        .map(|data| {
            (0..length as i64)
                .map(|i| {
                    usize::try_from(first + i)
                        .ok()
                        .and_then(|at| data.get(at))
                        .copied()
                        .unwrap_or(0.0)
                })
                .collect()
        })
        .collect();
    stretch(&slices, segment.speed.factor(), sample_rate)
}

/// Stretched copies of the parts at a speed other than 1x, kept for each lane, so a new start
/// of the player does not compute them again. Call [`StretchCache::clear`] when the lanes
/// change (another clip).
#[derive(Debug, Default)]
pub struct StretchCache {
    parts: HashMap<(usize, u32, u32, Speed), Vec<Vec<f32>>>,
}

impl StretchCache {
    /// The sound of lane `lane` (the samples `channels`, from clip time `start_ms`) from clip
    /// time `segment.start_ms` to `segment.end_ms` at its speed ([`stretched_part`]).
    pub fn get(
        &mut self,
        lane: usize,
        channels: &[Vec<f32>],
        start_ms: f64,
        sample_rate: u32,
        segment: &OutputSegment,
    ) -> &[Vec<f32>] {
        self.parts
            .entry((lane, segment.start_ms, segment.end_ms, segment.speed))
            .or_insert_with(|| stretched_part(channels, start_ms, sample_rate, segment))
    }

    /// Forgets every part.
    pub fn clear(&mut self) {
        self.parts.clear();
    }
}

/// The ceiling of the limiter of the player: -1 dBFS, the ceiling of the limiter of the export
/// (`fn8_media::LIMIT_CEILING`, which `fn8-view` does not depend on).
pub const LIMIT_CEILING: f32 = 0.891_250_9;

/// The release time of [`PlayerLimiter`] in seconds (`fn8_media::LIMIT_RELEASE_SECONDS`).
pub const LIMIT_RELEASE_SECONDS: f64 = 0.08;

/// The limiter of the sound of the player: block by block, with no look-ahead (the player
/// plays each block at once). Each sample stays at or below [`LIMIT_CEILING`]: the gain falls
/// at once to the gain that a peak needs (instant attack) and rises again with a release of
/// [`LIMIT_RELEASE_SECONDS`]. The export limits the whole sound with `fn8_media::limit`, which
/// looks 5 ms ahead: both keep each sample at or below the same ceiling, and they differ only
/// in the shape of the gain around a peak.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayerLimiter {
    gain: f32,
}

impl Default for PlayerLimiter {
    fn default() -> Self {
        Self { gain: 1.0 }
    }
}

impl PlayerLimiter {
    /// Limit the interleaved stereo `samples` of `rate` samples each second, then apply
    /// `volume` (the volume of the player, 0 to 1). The state goes on into the next block.
    pub fn apply(&mut self, samples: &mut [f32], rate: f64, volume: f32) {
        let release = 1.0 - (-1.0 / (LIMIT_RELEASE_SECONDS * rate)).exp() as f32;
        let (frames, _) = samples.as_chunks_mut::<2>();
        for [left, right] in frames {
            let peak = left.abs().max(right.abs());
            let need = if peak > LIMIT_CEILING {
                LIMIT_CEILING / peak
            } else {
                1.0
            };
            self.gain = if need < self.gain {
                need
            } else {
                self.gain + (1.0 - self.gain) * release
            };
            let gain = self.gain.min(need) * volume;
            *left *= gain;
            *right *= gain;
        }
    }

    /// The gain of the limiter now (1: no limit).
    pub fn gain(&self) -> f32 {
        self.gain
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edits::{new_edits, set_speed, split_at};
    use crate::waveform::tests::RATE;

    /// A sine of `hz` at half level for `seconds`.
    fn tone(hz: f64, seconds: f64) -> Vec<f32> {
        let count = round_half_up(seconds * f64::from(RATE)) as usize;
        (0..count)
            .map(|i| {
                (0.5 * (2.0 * std::f64::consts::PI * hz * i as f64 / f64::from(RATE)).sin()) as f32
            })
            .collect()
    }

    /// The strongest of `candidates` (Hz) in `samples`: the Goertzel power of each.
    fn strongest(samples: &[f32], candidates: &[f64]) -> f64 {
        let power = |hz: f64| {
            let k = 2.0 * (2.0 * std::f64::consts::PI * hz / f64::from(RATE)).cos();
            let (mut s1, mut s2) = (0.0, 0.0);
            for &x in samples {
                (s1, s2) = (f64::from(x) + k * s1 - s2, s1);
            }
            s1 * s1 + s2 * s2 - k * s1 * s2
        };
        candidates
            .iter()
            .copied()
            .reduce(|best, hz| if power(hz) > power(best) { hz } else { best })
            .unwrap()
    }

    #[test]
    fn a_part_at_2x_lasts_half_as_long_and_keeps_its_pitch() {
        let fast = &stretch(&[tone(500.0, 2.0)], 2.0, RATE)[0];
        assert_eq!(fast.len(), RATE as usize);
        assert_eq!(strongest(&fast[800..7200], &[250.0, 500.0, 1000.0]), 500.0);
        let slow = &stretch(&[tone(500.0, 1.0)], 0.5, RATE)[0];
        assert_eq!(slow.len(), 2 * RATE as usize);
        assert_eq!(strongest(&slow[800..15200], &[250.0, 500.0, 1000.0]), 500.0);
    }

    #[test]
    fn a_lane_gain_is_the_file_gain_then_the_lane_volume_and_mute_is_silence() {
        assert_eq!(lane_gain(0.0, 0.0, false), 1.0);
        assert!((lane_gain(3.0, -9.0, false) - 0.5012).abs() < 5e-4);
        assert_eq!(lane_gain(3.0, 0.0, true), 0.0);
    }

    #[test]
    fn interleaved_samples_split_into_channels() {
        let audio = TrackAudio {
            sample_rate: RATE,
            channels: 2,
            start_ms: 0.0,
            gain_db: 0.0,
            samples: vec![1.0, 2.0, 3.0, 4.0],
        };
        assert_eq!(deinterleave(&audio), [vec![1.0, 3.0], vec![2.0, 4.0]]);
    }

    fn lane(start_ms: f64, seconds: usize) -> LaneSpan {
        LaneSpan {
            start_ms,
            sample_rate: RATE,
            frames: seconds * RATE as usize,
        }
    }

    #[test]
    fn the_mix_skips_removed_parts_and_plays_a_fast_part_from_its_stretched_copy() {
        // 0 to 10 s at 1x, 10 to 20 s at 2x (5 s of the export).
        let edits = new_edits(20_000, &[]);
        let edits = split_at(&edits, 10_000.0, 1000.0 / 60.0).unwrap();
        let edits = set_speed(&edits, 15_000.0, Speed::Double).unwrap();
        let plan = mix_plan(&[lane(0.0, 20)], &edits, 0.0);
        assert_eq!(plan.len(), 2);
        assert_eq!(plan[0].source, MixSource::Track);
        assert_eq!(
            (plan[0].at_s, plan[0].offset_s, plan[0].duration_s),
            (0.0, 0.0, 10.0)
        );
        assert!(matches!(plan[1].source, MixSource::Stretched(s) if s.speed == Speed::Double));
        assert_eq!(
            (plan[1].at_s, plan[1].offset_s, plan[1].duration_s),
            (10.0, 0.0, 5.0)
        );
        // From export time 12 s: 2 s into the stretched copy, at once.
        let late = mix_plan(&[lane(0.0, 20)], &edits, 12_000.0);
        assert_eq!(late.len(), 1);
        assert_eq!(
            (late[0].at_s, late[0].offset_s, late[0].duration_s),
            (0.0, 2.0, 3.0)
        );
    }

    #[test]
    fn a_track_that_starts_late_starts_late_in_the_mix() {
        // The first sample is at clip time 0.5 s: the lane is silent before it.
        let edits = new_edits(4_000, &[]);
        let plan = mix_plan(&[lane(500.0, 2)], &edits, 0.0);
        assert_eq!(plan.len(), 1);
        assert_eq!(
            (plan[0].at_s, plan[0].offset_s, plan[0].duration_s),
            (0.5, 0.0, 2.0)
        );
    }

    #[test]
    fn the_cache_keeps_the_stretched_copy_of_a_part() {
        let segment = OutputSegment {
            start_ms: 0,
            end_ms: 1_000,
            speed: Speed::Half,
            out_start_ms: 0,
            out_end_ms: 2_000,
        };
        let channels = vec![tone(500.0, 2.0)];
        let mut cache = StretchCache::default();
        let first = cache.get(0, &channels, 0.0, RATE, &segment).to_vec();
        assert_eq!(first[0].len(), stretched_frames(&segment, RATE));
        assert_eq!(first[0].len(), 2 * RATE as usize);
        // Other samples for the same key give the kept copy.
        let again = cache.get(0, &[vec![0.0; 16_000]], 0.0, RATE, &segment);
        assert_eq!(again, first.as_slice());
        cache.clear();
        let silent = cache.get(0, &[vec![0.0; 16_000]], 0.0, RATE, &segment);
        assert!(silent[0].iter().all(|&s| s == 0.0));
    }

    #[test]
    fn the_player_limiter_keeps_each_sample_under_the_ceiling_and_lets_go_again() {
        let rate = 48_000.0;
        let mut limiter = PlayerLimiter::default();
        // A quiet block does not change.
        let mut quiet = vec![0.5f32, -0.5, 0.25, -0.25];
        limiter.apply(&mut quiet, rate, 1.0);
        assert_eq!(quiet, vec![0.5, -0.5, 0.25, -0.25]);
        // A loud block: each sample at or below the ceiling.
        let mut loud: Vec<f32> = (0..9600)
            .map(|i| if i % 2 == 0 { 1.6 } else { -1.2 })
            .collect();
        limiter.apply(&mut loud, rate, 1.0);
        assert!(
            loud.iter().all(|s| s.abs() <= LIMIT_CEILING + 1e-6),
            "a sample over the ceiling"
        );
        assert!(limiter.gain() < 0.6);
        // The gain rises again in the next blocks (80 ms release): 1 s of quiet sound.
        let mut after = vec![0.1f32; 96_000];
        limiter.apply(&mut after, rate, 1.0);
        assert!(limiter.gain() > 0.99, "the gain is {}", limiter.gain());
        // The volume of the player applies after the limit.
        let mut half = vec![0.5f32, 0.5];
        limiter.apply(&mut half, rate, 0.5);
        assert!((half[0] - 0.25).abs() < 0.01);
    }
}
