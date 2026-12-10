//! `Balance` (WP-A8): the sound sources of a clip about equally loud, at the save of the
//! clip.
//!
//! The rule is rule S of `docs/research/clip-sound-balance.md` (section 5.2), variant
//! `S-eq`, with each source measured as it plays in the mix (section 11). The owner heard its
//! files on 2026-12-09 and chose it: "Build the rule for the sources". Each source (a track
//! of the clip) gets one gain for the whole clip, the sum of the sources gets one mix gain,
//! and the limiter of the export (-1 dBFS) runs on the sum.
//!
//! [`balance`] is the rule on PCM (no FFmpeg call, no file, no thread). It reads the 16-bit
//! PCM of the track ring in 2 passes (the meter, then the sum) and holds no float copy of a
//! track: it holds the mix (2 channels of `f32`) and, for each track, its 20 ms frame levels.
//! [`balance_audio`] runs it at a save and encodes the new mix one time.

use std::fmt;
use std::sync::Arc;
use std::time::{Duration, Instant};

use fn8_types::Ticks;
use fn8_types::media::{AudioChunk, ClipPackets};
use fn8_types::tracks::TrackId;

use crate::aac::AacEncoder;
use crate::error::MediaError;
use crate::limiter::{LIMIT_CEILING, LimiterCount, limit_from, limiter_changes_from};
use crate::loudness::{Biquad, gated_loudness_lufs, k_weight_coeffs, measure_loudness};
use crate::tracks::{ClipTracks, DecodedTrack};

/// The numbers of the rule. [`BalanceRule::default`] gives the numbers that the owner heard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BalanceRule {
    /// The loudness of each source as it plays in the mix, in LUFS: -20. Fixed by the owner's
    /// test (variant `S-eq`, 2026-12-09: "Files 2 and 3 are both good", file 2 had each source
    /// at this level). Section 5.2 step 3 of the document.
    pub source_lufs: f64,
    /// The lowest and the highest gain of `Game` and `Music` in dB: -20 to +30. Fixed by the
    /// owner's test ("The game alone, 30 louder: Good."). +30 is the cap of `Loudness`.
    /// Measured: a gain of +30 dB after the 16-bit ring and the track encoder adds no
    /// audible loss to normal sound (sections 4.1 and 4.2, a proxy).
    pub sound_gain_db: (f64, f64),
    /// The lowest and the highest gain of `Discord` and `Mic` in dB: -20 to +20. Measured: the
    /// voices of the owner's clips are 2 to 12 LU from the target (section 3.2).
    pub voice_gain_db: (f64, f64),
    /// The loudness of the mix after its gain, in LUFS: -16. Fixed by the owner's test
    /// (section 5.2 step 6), the target of `Loudness`.
    pub mix_lufs: f64,
    /// The lowest and the highest mix gain in dB: -6 to +6. Fixed by the owner's test
    /// (section 5.2 step 6).
    pub mix_gain_db: (f64, f64),
    /// The limiter peak: -1 dBFS ([`LIMIT_CEILING`], the limiter of the export). Fixed by
    /// the owner's test (section 5.2 step 7).
    pub ceiling: f32,
    /// The share of the sample values that the limiter may change: 1 %. More gives a step
    /// of the mix gain. Fixed by the owner's test (section 5.2 step 7).
    pub limiter_share: f64,
    /// A sample value counts as changed when the limiter moves it by more than this: 1e-7.
    /// Fixed by the owner's test (the reference code of the files that the owner heard).
    pub changed_by: f32,
    /// The step of the mix gain in dB: 1. Fixed by the owner's test (section 5.2 step 7).
    pub step_db: f64,
    /// The most steps: 10. Fixed by the owner's test (section 5.2 step 7).
    pub max_steps: u32,
    /// The length of a frame of the frame levels in seconds: 0.02. Fixed by the owner's test
    /// (section 5.1 term 1).
    pub frame_seconds: f64,
    /// The noise floor of a track is this percentile of its frame levels: 10. Fixed by the
    /// owner's test (section 5.1 term 3).
    pub floor_percentile: f64,
    /// A frame has sound when its level is this far over the floor, in dB: 15. Fixed by the
    /// owner's test (section 5.1 term 4, section 5.2 step 2).
    pub over_floor_db: f64,
    /// `Game` and `Music`: a frame has sound only over this level, in LUFS: -70. Fixed by the
    /// owner's test (section 5.2 step 2).
    pub sound_floor_lufs: f64,
    /// `Game` and `Music` have real sound with this many seconds of frames with sound: 1.0.
    /// Fixed by the owner's test (section 5.2 step 2).
    pub sound_seconds: f64,
    /// `Discord` and `Mic`: a frame has speech only over this level, in LUFS: -55. Fixed by
    /// the owner's test (section 5.1 term 4).
    pub voice_floor_lufs: f64,
    /// `Discord` and `Mic`: a gap shorter than this between frames with speech is filled, in
    /// seconds: 0.25. Fixed by the owner's test (section 5.1 term 4).
    pub voice_fill_seconds: f64,
    /// `Discord` and `Mic` have real sound with 1 run of this many seconds or more: 0.5.
    /// Fixed by the owner's test (section 5.1 term 4, section 5.2 step 2).
    pub voice_seconds: f64,
}

impl Default for BalanceRule {
    fn default() -> Self {
        Self {
            source_lufs: -20.0,
            sound_gain_db: (-20.0, 30.0),
            voice_gain_db: (-20.0, 20.0),
            mix_lufs: -16.0,
            mix_gain_db: (-6.0, 6.0),
            ceiling: LIMIT_CEILING,
            limiter_share: 0.01,
            changed_by: 1e-7,
            step_db: 1.0,
            max_steps: 10,
            frame_seconds: 0.02,
            floor_percentile: 10.0,
            over_floor_db: 15.0,
            sound_floor_lufs: -70.0,
            sound_seconds: 1.0,
            voice_floor_lufs: -55.0,
            voice_fill_seconds: 0.25,
            voice_seconds: 0.5,
        }
    }
}

impl BalanceRule {
    /// True for the voice sources (`Discord` and `Mic`): their test for real sound looks for
    /// speech, and their gain has the limits of [`BalanceRule::voice_gain_db`].
    pub const fn is_voice(id: TrackId) -> bool {
        matches!(id, TrackId::Discord | TrackId::Mic)
    }

    /// The lowest and the highest gain of source `id` in dB.
    pub const fn gain_limits(&self, id: TrackId) -> (f64, f64) {
        if Self::is_voice(id) {
            self.voice_gain_db
        } else {
            self.sound_gain_db
        }
    }
}

/// The samples of one part of a track.
#[derive(Clone, Copy, Debug)]
pub enum PcmSamples<'a> {
    /// 16-bit samples of the track ring (full level `i16::MAX`).
    I16(&'a [i16]),
    /// Float samples, for example of a decoded tracks file (full level 1.0).
    F32(&'a [f32]),
}

impl PcmSamples<'_> {
    fn len(&self) -> usize {
        match self {
            PcmSamples::I16(s) => s.len(),
            PcmSamples::F32(s) => s.len(),
        }
    }
}

/// One part of a track: interleaved samples from frame `at` of the clip window on.
#[derive(Clone, Copy, Debug)]
pub struct PcmPart<'a> {
    /// The frame of the window of the first sample. A part that starts before the window
    /// (a negative value) loses its samples before frame 0.
    pub at: i64,
    /// The samples, with the channels of the track.
    pub samples: PcmSamples<'a>,
}

/// The sound of one source over the clip window: its parts in time order. A frame of the
/// window without a part is silence.
#[derive(Clone, Debug)]
pub struct SourcePcm<'a> {
    /// The source.
    pub id: TrackId,
    /// Samples per second.
    pub sample_rate: u32,
    /// The channels of the track: 1 (it plays on both channels of the mix) or 2.
    pub channels: u16,
    /// The parts, in time order.
    pub parts: Vec<PcmPart<'a>>,
}

impl<'a> SourcePcm<'a> {
    /// A decoded track of a tracks file, in a window that starts at `start` after the clip
    /// time zero: the track starts at frame `track.start - start`.
    pub fn from_decoded(track: &'a DecodedTrack, start: Ticks) -> SourcePcm<'a> {
        SourcePcm {
            id: track.info.id,
            sample_rate: track.sample_rate,
            channels: track.info.channels,
            parts: vec![PcmPart {
                at: frames_at(track.start - start, track.sample_rate),
                samples: PcmSamples::F32(&track.samples),
            }],
        }
    }

    /// Calls `f` with the runs of the window `0..frames` in time order: silence where no part
    /// is, else the samples of a part (interleaved, the channels of the track).
    fn for_each_run(&self, frames: usize, mut f: impl FnMut(Run<'_>)) {
        let ch = usize::from(self.channels);
        let mut next = 0usize;
        for part in &self.parts {
            let len = (part.samples.len() / ch) as i64;
            let from = part.at.max(next as i64).min(frames as i64);
            let to = (part.at + len).clamp(from, frames as i64);
            if from as usize > next {
                f(Run::Silence(from as usize - next));
            }
            if to > from {
                let range = (from - part.at) as usize * ch..(to - part.at) as usize * ch;
                f(match part.samples {
                    PcmSamples::I16(s) => Run::I16(&s[range]),
                    PcmSamples::F32(s) => Run::F32(&s[range]),
                });
            }
            next = to as usize;
        }
        if frames > next {
            f(Run::Silence(frames - next));
        }
    }
}

/// One run of the window of a source ([`SourcePcm::for_each_run`]).
enum Run<'a> {
    /// This many frames of digital silence.
    Silence(usize),
    /// 16-bit samples of the track ring.
    I16(&'a [i16]),
    /// Float samples.
    F32(&'a [f32]),
}

/// A 16-bit sample at full level 1.0, as the encoder of the tracks file reads it.
#[inline]
fn from_i16(s: i16) -> f32 {
    f32::from(s) * (1.0 / f32::from(i16::MAX))
}

/// Adds `samples` (`ch` channels) times `gain` to the stereo `mix` from its first frame. A
/// track with 1 channel plays on both channels.
#[inline]
fn add_to_mix<T: Copy>(
    mix: &mut [f32],
    samples: &[T],
    ch: usize,
    gain: f32,
    value: impl Fn(T) -> f32,
) {
    let out = mix.as_chunks_mut::<2>().0.iter_mut();
    if ch == 2 {
        for (frame, &[left, right]) in out.zip(samples.as_chunks::<2>().0) {
            frame[0] += value(left) * gain;
            frame[1] += value(right) * gain;
        }
    } else {
        for (frame, &x) in out.zip(samples) {
            let v = value(x) * gain;
            frame[0] += v;
            frame[1] += v;
        }
    }
}

/// The frames of `ticks` at `sample_rate`, rounded to the nearest frame.
pub(crate) fn frames_at(ticks: Ticks, sample_rate: u32) -> i64 {
    let n = i128::from(ticks.0) * i128::from(sample_rate);
    let per = i128::from(Ticks::PER_SECOND);
    ((2 * n + n.signum() * per) / (2 * per)) as i64
}

/// The numbers of one source in a report.
#[derive(Clone, Debug, PartialEq)]
pub struct SourceReport {
    /// The source.
    pub id: TrackId,
    /// Its integrated loudness (BS.1770-4) as it plays in the mix, in LUFS: a track with 1
    /// channel on both channels. `None`: silent for the meter (no block passes its gates).
    pub lufs: Option<f64>,
    /// Its noise floor: the 10th percentile of its 20 ms frame levels, in dB (-140 for
    /// digital silence).
    pub floor_db: f64,
    /// The seconds of its test for real sound: frames with sound (`Game`, `Music`) or the
    /// runs of speech of 0.5 s or more (`Discord`, `Mic`).
    pub seconds: f64,
    /// It has real sound. A source without real sound never gets a gain over 0 dB.
    pub real: bool,
    /// Its gain in dB.
    pub gain_db: f64,
}

/// The share of the sample values that the limiter changed at one step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LimiterShare {
    /// The share (0 to 1). A share that is not `complete` is the count at the moment it
    /// passed the limit of the rule: the true share is at least this value.
    pub share: f64,
    /// The count went to the end of the clip.
    pub complete: bool,
}

/// The numbers of the mix in a report.
#[derive(Clone, Debug, PartialEq)]
pub struct MixReport {
    /// The loudness of the sum of the sources with their gains, in LUFS. `None`: silent.
    pub sum_lufs: Option<f64>,
    /// The mix gain in dB, after the steps.
    pub gain_db: f64,
    /// The steps of -1 dB of the mix gain.
    pub steps: u32,
    /// The share of the limiter at each run: 1 more than `steps`.
    pub shares: Vec<LimiterShare>,
    /// The loudness of the result in LUFS. `None`: silent.
    pub lufs: Option<f64>,
    /// The sample peak of the result in dBFS. `None`: digital silence.
    pub peak_dbfs: Option<f64>,
}

/// What [`balance`] did: numbers only.
#[derive(Clone, Debug, PartialEq)]
pub struct BalanceReport {
    /// Each source, in the order of the input.
    pub sources: Vec<SourceReport>,
    /// The mix.
    pub mix: MixReport,
}

impl BalanceReport {
    /// True when the result is the plain sum of the sources: each gain is 0 dB (each source
    /// and the mix) and the limiter changed no sample. Then a save keeps the live sound.
    pub fn changes_nothing(&self) -> bool {
        self.sources.iter().all(|s| s.gain_db == 0.0)
            && self.mix.gain_db == 0.0
            && self
                .mix
                .shares
                .last()
                .is_some_and(|s| s.complete && s.share == 0.0)
    }

    /// The gain of source `id` in dB, or `None` when the clip has no such track.
    pub fn gain_db(&self, id: TrackId) -> Option<f64> {
        self.sources.iter().find(|s| s.id == id).map(|s| s.gain_db)
    }
}

/// `-20.1 LUFS`, or `silent`.
fn lufs(value: Option<f64>) -> String {
    value.map_or_else(|| "silent".to_string(), |v| format!("{v:.1} LUFS"))
}

impl fmt::Display for BalanceReport {
    /// One log line, for example `Game -49.8 LUFS +28.4 dB, Discord -21.7 LUFS +1.7 dB,
    /// Music silent | sum -17.5 LUFS, mix +1.5 dB after 0 steps, limiter 0.31% | result
    /// -20.1 LUFS, peak -1.0 dBFS`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, s) in self.sources.iter().enumerate() {
            if i > 0 {
                f.write_str(", ")?;
            }
            match s.lufs {
                None => write!(f, "{} silent", s.id.title())?,
                Some(l) => {
                    write!(f, "{} {l:.1} LUFS {:+.1} dB", s.id.title(), s.gain_db)?;
                    if !s.real {
                        f.write_str(" (no real sound)")?;
                    }
                }
            }
        }
        let m = &self.mix;
        write!(
            f,
            " | sum {}, mix {:+.1} dB after {} step{}, limiter",
            lufs(m.sum_lufs),
            m.gain_db,
            m.steps,
            if m.steps == 1 { "" } else { "s" }
        )?;
        for s in &m.shares {
            let over = if s.complete { "" } else { ">" };
            write!(f, " {over}{:.2}%", s.share * 100.0)?;
        }
        let peak = m
            .peak_dbfs
            .map_or_else(|| "silent".to_string(), |p| format!("{p:.1} dBFS"));
        write!(f, " | result {}, peak {peak}", lufs(m.lufs))
    }
}

/// The result of [`balance`].
#[derive(Clone, Debug, PartialEq)]
pub struct Balanced {
    /// The mix after the limiter: interleaved, 2 channels.
    pub mix: Vec<f32>,
    /// The numbers.
    pub report: BalanceReport,
}

/// The meter of one source: its loudness as it plays and its frame levels.
struct Measured {
    lufs: f64,
    levels: Vec<f64>,
}

/// The running sums of the meter of one track: the K-weighting filters of its channels, the
/// power of the 20 ms frame and of the 100 ms step that run.
struct Meter {
    filters: [(Biquad, Biquad); 2],
    /// 2 for a track with 1 channel: its power as it plays on 2 channels.
    played: f64,
    frame_len: usize,
    step_len: usize,
    frame_sum: f64,
    frame_n: usize,
    step_sum: f64,
    step_n: usize,
    levels: Vec<f64>,
    steps: Vec<f64>,
}

impl Meter {
    /// Commits `count` frames with summed K-weighted `power` (guaranteed not to cross a frame
    /// or step boundary).
    #[inline]
    fn commit_block(&mut self, count: usize, power: f64) {
        self.frame_sum += power;
        self.frame_n += count;
        if self.frame_n == self.frame_len {
            let mean = self.frame_sum / self.frame_len as f64;
            let level = if mean > 0.0 {
                -0.691 + 10.0 * mean.log10()
            } else {
                f64::NEG_INFINITY
            };
            self.levels.push(level.max(-140.0));
            (self.frame_sum, self.frame_n) = (0.0, 0);
        }
        self.step_sum += power * self.played;
        self.step_n += count;
        if self.step_n == self.step_len {
            self.steps.push(self.step_sum);
            (self.step_sum, self.step_n) = (0.0, 0);
        }
    }

    /// True when the active biquad states have decayed below `1e-30`.
    #[inline]
    fn is_settled(&self, ch: usize) -> bool {
        let ch0 = self.filters[0].0.is_settled() && self.filters[0].1.is_settled();
        if ch == 2 {
            ch0 && self.filters[1].0.is_settled() && self.filters[1].1.is_settled()
        } else {
            ch0
        }
    }

    /// Clears active biquad states once settled.
    #[inline]
    fn clear_state(&mut self, ch: usize) {
        self.filters[0].0.clear_state();
        self.filters[0].1.clear_state();
        if ch == 2 {
            self.filters[1].0.clear_state();
            self.filters[1].1.clear_state();
        }
    }

    /// Advances `levels` and `steps` by `rem` zero-power frames in O(1) once the filters have
    /// settled.
    fn advance_settled_silence(&mut self, rem: usize) {
        if rem == 0 {
            return;
        }
        if self.frame_n > 0 {
            let need = self.frame_len - self.frame_n;
            if rem < need {
                self.frame_n += rem;
            } else {
                let mean = self.frame_sum / self.frame_len as f64;
                let level = if mean > 0.0 {
                    -0.691 + 10.0 * mean.log10()
                } else {
                    f64::NEG_INFINITY
                };
                self.levels.push(level.max(-140.0));
                self.frame_sum = 0.0;
                let left = rem - need;
                let full = left / self.frame_len;
                self.levels.resize(self.levels.len() + full, -140.0);
                self.frame_n = left % self.frame_len;
            }
        } else {
            let full = rem / self.frame_len;
            self.levels.resize(self.levels.len() + full, -140.0);
            self.frame_n = rem % self.frame_len;
        }

        if self.step_n > 0 {
            let need = self.step_len - self.step_n;
            if rem < need {
                self.step_n += rem;
            } else {
                self.steps.push(self.step_sum);
                self.step_sum = 0.0;
                let left = rem - need;
                let full = left / self.step_len;
                self.steps.resize(self.steps.len() + full, 0.0);
                self.step_n = left % self.step_len;
            }
        } else {
            let full = rem / self.step_len;
            self.steps.resize(self.steps.len() + full, 0.0);
            self.step_n = rem % self.step_len;
        }
    }

    /// Feeds `n` silent frames: runs biquads only until filter state decays below `1e-30`,
    /// then advances the remaining blocks in O(1).
    fn feed_silence(&mut self, mut n: usize, ch: usize) {
        if n == 0 {
            return;
        }
        if self.is_settled(ch) {
            self.clear_state(ch);
            self.advance_settled_silence(n);
            return;
        }
        let c1 = self.filters[0].0.coeffs();
        let c2 = self.filters[0].1.coeffs();
        let (mut l1_w1, mut l1_w2) = self.filters[0].0.state();
        let (mut l2_w1, mut l2_w2) = self.filters[0].1.state();
        let (mut r1_w1, mut r1_w2) = self.filters[1].0.state();
        let (mut r2_w1, mut r2_w2) = self.filters[1].1.state();

        while n > 0 {
            let settled = l1_w1.abs() < 1e-30
                && l1_w2.abs() < 1e-30
                && l2_w1.abs() < 1e-30
                && l2_w2.abs() < 1e-30
                && (ch != 2
                    || (r1_w1.abs() < 1e-30
                        && r1_w2.abs() < 1e-30
                        && r2_w1.abs() < 1e-30
                        && r2_w2.abs() < 1e-30));
            if settled {
                (l1_w1, l1_w2, l2_w1, l2_w2) = (0.0, 0.0, 0.0, 0.0);
                if ch == 2 {
                    (r1_w1, r1_w2, r2_w1, r2_w2) = (0.0, 0.0, 0.0, 0.0);
                }
                self.filters[0].0.set_state(l1_w1, l1_w2);
                self.filters[0].1.set_state(l2_w1, l2_w2);
                self.filters[1].0.set_state(r1_w1, r1_w2);
                self.filters[1].1.set_state(r2_w1, r2_w2);
                self.advance_settled_silence(n);
                return;
            }
            let until_frame = self.frame_len - self.frame_n;
            let until_step = self.step_len - self.step_n;
            let chunk = n.min(until_frame).min(until_step).min(256);
            let mut power = 0.0_f64;
            if ch == 2 {
                for _ in 0..chunk {
                    let l1_w0 = -c1.a1 * l1_w1 - c1.a2 * l1_w2;
                    let l1_y = c1.b0 * l1_w0 + c1.b1 * l1_w1 + c1.b2 * l1_w2;
                    l1_w2 = l1_w1;
                    l1_w1 = l1_w0;
                    let l2_w0 = l1_y - c2.a1 * l2_w1 - c2.a2 * l2_w2;
                    let yl = c2.b0 * l2_w0 + c2.b1 * l2_w1 + c2.b2 * l2_w2;
                    l2_w2 = l2_w1;
                    l2_w1 = l2_w0;

                    let r1_w0 = -c1.a1 * r1_w1 - c1.a2 * r1_w2;
                    let r1_y = c1.b0 * r1_w0 + c1.b1 * r1_w1 + c1.b2 * r1_w2;
                    r1_w2 = r1_w1;
                    r1_w1 = r1_w0;
                    let r2_w0 = r1_y - c2.a1 * r2_w1 - c2.a2 * r2_w2;
                    let yr = c2.b0 * r2_w0 + c2.b1 * r2_w1 + c2.b2 * r2_w2;
                    r2_w2 = r2_w1;
                    r2_w1 = r2_w0;

                    power += yl * yl + yr * yr;
                }
            } else {
                for _ in 0..chunk {
                    let l1_w0 = -c1.a1 * l1_w1 - c1.a2 * l1_w2;
                    let l1_y = c1.b0 * l1_w0 + c1.b1 * l1_w1 + c1.b2 * l1_w2;
                    l1_w2 = l1_w1;
                    l1_w1 = l1_w0;
                    let l2_w0 = l1_y - c2.a1 * l2_w1 - c2.a2 * l2_w2;
                    let yl = c2.b0 * l2_w0 + c2.b1 * l2_w1 + c2.b2 * l2_w2;
                    l2_w2 = l2_w1;
                    l2_w1 = l2_w0;
                    power += yl * yl;
                }
            }
            self.commit_block(chunk, power);
            n -= chunk;
        }

        self.filters[0].0.set_state(l1_w1, l1_w2);
        self.filters[0].1.set_state(l2_w1, l2_w2);
        self.filters[1].0.set_state(r1_w1, r1_w2);
        self.filters[1].1.set_state(r2_w1, r2_w2);
    }

    /// Feeds `samples` (`ch` channels) through the meter in branchless chunks with
    /// register-local biquad states.
    #[inline]
    fn feed<T: Copy>(&mut self, samples: &[T], ch: usize, value: impl Fn(T) -> f32) {
        let c1 = self.filters[0].0.coeffs();
        let c2 = self.filters[0].1.coeffs();
        let (mut l1_w1, mut l1_w2) = self.filters[0].0.state();
        let (mut l2_w1, mut l2_w2) = self.filters[0].1.state();

        if ch == 2 {
            let (mut r1_w1, mut r1_w2) = self.filters[1].0.state();
            let (mut r2_w1, mut r2_w2) = self.filters[1].1.state();
            let mut pairs = samples.as_chunks::<2>().0;
            while !pairs.is_empty() {
                let until_frame = self.frame_len - self.frame_n;
                let until_step = self.step_len - self.step_n;
                let chunk_len = pairs.len().min(until_frame).min(until_step);
                let (chunk, rest) = pairs.split_at(chunk_len);
                pairs = rest;
                let mut power = 0.0_f64;
                for &[left, right] in chunk {
                    let xl = f64::from(value(left));
                    let xr = f64::from(value(right));

                    let l1_w0 = xl - c1.a1 * l1_w1 - c1.a2 * l1_w2;
                    let l1_y = c1.b0 * l1_w0 + c1.b1 * l1_w1 + c1.b2 * l1_w2;
                    l1_w2 = l1_w1;
                    l1_w1 = l1_w0;
                    let l2_w0 = l1_y - c2.a1 * l2_w1 - c2.a2 * l2_w2;
                    let yl = c2.b0 * l2_w0 + c2.b1 * l2_w1 + c2.b2 * l2_w2;
                    l2_w2 = l2_w1;
                    l2_w1 = l2_w0;

                    let r1_w0 = xr - c1.a1 * r1_w1 - c1.a2 * r1_w2;
                    let r1_y = c1.b0 * r1_w0 + c1.b1 * r1_w1 + c1.b2 * r1_w2;
                    r1_w2 = r1_w1;
                    r1_w1 = r1_w0;
                    let r2_w0 = r1_y - c2.a1 * r2_w1 - c2.a2 * r2_w2;
                    let yr = c2.b0 * r2_w0 + c2.b1 * r2_w1 + c2.b2 * r2_w2;
                    r2_w2 = r2_w1;
                    r2_w1 = r2_w0;

                    power += yl * yl + yr * yr;
                }
                self.commit_block(chunk_len, power);
            }
            self.filters[1].0.set_state(r1_w1, r1_w2);
            self.filters[1].1.set_state(r2_w1, r2_w2);
        } else {
            let mut rest = samples;
            while !rest.is_empty() {
                let until_frame = self.frame_len - self.frame_n;
                let until_step = self.step_len - self.step_n;
                let chunk_len = rest.len().min(until_frame).min(until_step);
                let (chunk, tail) = rest.split_at(chunk_len);
                rest = tail;
                let mut power = 0.0_f64;
                for &x in chunk {
                    let xl = f64::from(value(x));
                    let l1_w0 = xl - c1.a1 * l1_w1 - c1.a2 * l1_w2;
                    let l1_y = c1.b0 * l1_w0 + c1.b1 * l1_w1 + c1.b2 * l1_w2;
                    l1_w2 = l1_w1;
                    l1_w1 = l1_w0;
                    let l2_w0 = l1_y - c2.a1 * l2_w1 - c2.a2 * l2_w2;
                    let yl = c2.b0 * l2_w0 + c2.b1 * l2_w1 + c2.b2 * l2_w2;
                    l2_w2 = l2_w1;
                    l2_w1 = l2_w0;
                    power += yl * yl;
                }
                self.commit_block(chunk_len, power);
            }
        }
        self.filters[0].0.set_state(l1_w1, l1_w2);
        self.filters[0].1.set_state(l2_w1, l2_w2);
    }

    /// Feeds the stereo `f32` mix in one pass: computes only the 100 ms loudness `steps` (the
    /// mix never uses 20 ms `levels`) and returns the sample peak `max(|s|)`.
    fn feed_mix_and_peak(&mut self, samples: &[f32]) -> f32 {
        let c1 = self.filters[0].0.coeffs();
        let c2 = self.filters[0].1.coeffs();
        let (mut l1_w1, mut l1_w2) = self.filters[0].0.state();
        let (mut l2_w1, mut l2_w2) = self.filters[0].1.state();
        let (mut r1_w1, mut r1_w2) = self.filters[1].0.state();
        let (mut r2_w1, mut r2_w2) = self.filters[1].1.state();

        let pairs = samples.as_chunks::<2>().0;
        let step_len = self.step_len;
        self.steps.reserve(pairs.len() / step_len);
        let mut peak = 0.0_f32;
        let mut iter = pairs.chunks_exact(step_len);
        for block in iter.by_ref() {
            let mut power = 0.0_f64;
            for &[left, right] in block {
                peak = peak.max(left.abs()).max(right.abs());
                let xl = f64::from(left);
                let xr = f64::from(right);

                let l1_w0 = xl - c1.a1 * l1_w1 - c1.a2 * l1_w2;
                let l1_y = c1.b0 * l1_w0 + c1.b1 * l1_w1 + c1.b2 * l1_w2;
                l1_w2 = l1_w1;
                l1_w1 = l1_w0;
                let l2_w0 = l1_y - c2.a1 * l2_w1 - c2.a2 * l2_w2;
                let yl = c2.b0 * l2_w0 + c2.b1 * l2_w1 + c2.b2 * l2_w2;
                l2_w2 = l2_w1;
                l2_w1 = l2_w0;

                let r1_w0 = xr - c1.a1 * r1_w1 - c1.a2 * r1_w2;
                let r1_y = c1.b0 * r1_w0 + c1.b1 * r1_w1 + c1.b2 * r1_w2;
                r1_w2 = r1_w1;
                r1_w1 = r1_w0;
                let r2_w0 = r1_y - c2.a1 * r2_w1 - c2.a2 * r2_w2;
                let yr = c2.b0 * r2_w0 + c2.b1 * r2_w1 + c2.b2 * r2_w2;
                r2_w2 = r2_w1;
                r2_w1 = r2_w0;

                power += yl * yl + yr * yr;
            }
            self.steps.push(power);
        }
        for &[left, right] in iter.remainder() {
            peak = peak.max(left.abs()).max(right.abs());
        }
        self.filters[0].0.set_state(l1_w1, l1_w2);
        self.filters[0].1.set_state(l2_w1, l2_w2);
        self.filters[1].0.set_state(r1_w1, r1_w2);
        self.filters[1].1.set_state(r2_w1, r2_w2);
        peak
    }

    /// A meter for a track with `ch` channels at `sample_rate`, with the frame length of
    /// `rule`.
    fn new(sample_rate: u32, ch: usize, rule: &BalanceRule) -> Meter {
        let (s1, s2) = k_weight_coeffs(sample_rate);
        Meter {
            filters: [(Biquad::new(s1), Biquad::new(s2)); 2],
            played: if ch == 1 { 2.0 } else { 1.0 },
            frame_len: ((rule.frame_seconds * f64::from(sample_rate)) as usize).max(1),
            step_len: (sample_rate / 10).max(1) as usize,
            frame_sum: 0.0,
            frame_n: 0,
            step_sum: 0.0,
            step_n: 0,
            levels: Vec::new(),
            steps: Vec::new(),
        }
    }
}

/// The integrated loudness (BS.1770-4: blocks of 400 ms each 100 ms, the absolute and the
/// relative gate) from the K-weighted power of the 100 ms steps of `step_len` frames, each
/// times `power_gain`.
fn integrated(steps: &[f64], step_len: usize, power_gain: f64) -> f64 {
    let block = 4.0 * step_len as f64;
    let blocks: Vec<f64> = steps
        .windows(4)
        .map(|w| (w[0] + w[1] + w[2] + w[3]) / block * power_gain)
        .collect();
    gated_loudness_lufs(&blocks)
}

/// The meter pass over one source: K-weighting (BS.1770-4) of each channel of the track, the
/// 20 ms frame levels from the channels of the track itself, and the integrated loudness as
/// the track plays (a track with 1 channel on 2 channels: twice its power).
fn measure(source: &SourcePcm<'_>, frames: usize, rule: &BalanceRule) -> Measured {
    let ch = usize::from(source.channels);
    let mut meter = Meter::new(source.sample_rate, ch, rule);
    meter.levels.reserve(frames / meter.frame_len + 1);
    meter.steps.reserve(frames / meter.step_len + 1);
    source.for_each_run(frames, |run| match run {
        Run::Silence(n) => meter.feed_silence(n, ch),
        Run::I16(s) => meter.feed(s, ch, from_i16),
        Run::F32(s) => meter.feed(s, ch, |x| x),
    });
    Measured {
        lufs: integrated(&meter.steps, meter.step_len, 1.0),
        levels: meter.levels,
    }
}

/// The `p`-th percentile of `values` with linear interpolation (`numpy.percentile`).
fn percentile(values: &[f64], p: f64) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let rank = p / 100.0 * (sorted.len() - 1) as f64;
    let lo = rank.floor() as usize;
    let hi = rank.ceil() as usize;
    Some(sorted[lo] + (sorted[hi] - sorted[lo]) * (rank - lo as f64))
}

/// The runs of `true` in `mask` as `(start, end)` frame pairs.
fn runs(mask: &[bool]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, &on) in mask.iter().enumerate() {
        match (on, start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                out.push((s, i));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        out.push((s, mask.len()));
    }
    out
}

/// The numbers of one source from its meter.
fn source_report(id: TrackId, measured: &Measured, rule: &BalanceRule) -> SourceReport {
    let levels = &measured.levels;
    let floor = percentile(levels, rule.floor_percentile).unwrap_or(-140.0);
    let seconds = if BalanceRule::is_voice(id) {
        // Speech: frames over max(-55, floor + 15); each gap shorter than 0.25 s filled; the
        // runs of 0.5 s or more.
        let over = rule.voice_floor_lufs.max(floor + rule.over_floor_db);
        let active: Vec<bool> = levels.iter().map(|&l| l > over).collect();
        let mut filled = active.clone();
        let gap = (rule.voice_fill_seconds / rule.frame_seconds).round_ties_even() as usize;
        let found = runs(&active);
        for pair in found.windows(2) {
            let ((_, end), (next, _)) = (pair[0], pair[1]);
            if next - end < gap {
                filled[end..next].fill(true);
            }
        }
        let frames: usize = runs(&filled)
            .into_iter()
            .filter(|(s, e)| (e - s) as f64 * rule.frame_seconds >= rule.voice_seconds)
            .map(|(s, e)| e - s)
            .sum();
        frames as f64 * rule.frame_seconds
    } else {
        let over = (floor + rule.over_floor_db).max(rule.sound_floor_lufs);
        levels.iter().filter(|&&l| l > over).count() as f64 * rule.frame_seconds
    };
    let real = if BalanceRule::is_voice(id) {
        seconds >= rule.voice_seconds
    } else {
        seconds >= rule.sound_seconds
    };
    let lufs = measured.lufs.is_finite().then_some(measured.lufs);
    let gain_db = match lufs {
        None => 0.0,
        Some(l) => {
            let (lo, hi) = rule.gain_limits(id);
            let gain = (rule.source_lufs - l).clamp(lo, hi);
            if real { gain } else { gain.min(0.0) }
        }
    };
    SourceReport {
        id,
        lufs,
        floor_db: floor,
        seconds,
        real,
        gain_db,
    }
}

/// `db` as a linear gain.
fn linear(db: f64) -> f32 {
    10f64.powf(db / 20.0) as f32
}

/// Runs the rule on `sources` over a window of `frames` frames at `sample_rate`.
///
/// 1. Each source: its loudness as it plays, its frame levels, its noise floor, its test for
///    real sound and its gain ([`BalanceRule`]). One pass over its PCM.
/// 2. The sum of the sources with their gains (a track with 1 channel on both channels): a
///    second pass over each PCM, into the mix (2 channels of `f32`).
/// 3. The mix gain from the loudness of the sum, then the steps: while the limiter changes
///    more than [`BalanceRule::limiter_share`] of the sample values, the mix gain goes down
///    by [`BalanceRule::step_db`] ([`BalanceRule::max_steps`] times at most). A step counts
///    the changed values without a copy and stops counting at the limit.
/// 4. The mix with its gain through the limiter: the result. When the last step changes no
///    value, the limiter has nothing to do, and the loudness of the result comes from the
///    K-weighted steps of the sum times the power of the gain (no second meter pass).
///
/// Errors: a source with another sample rate, or with 0 or more than 2 channels.
pub fn balance(
    sources: &[SourcePcm<'_>],
    sample_rate: u32,
    frames: usize,
    rule: &BalanceRule,
) -> Result<Balanced, MediaError> {
    for s in sources {
        if s.sample_rate != sample_rate || !(1..=2).contains(&s.channels) {
            return Err(MediaError::InvalidConfig(format!(
                "track {} has {} Hz and {} channels; the balance needs {sample_rate} Hz and 1 or 2 channels",
                s.id.title(),
                s.sample_rate,
                s.channels
            )));
        }
    }
    let reports: Vec<SourceReport> = sources
        .iter()
        .map(|s| source_report(s.id, &measure(s, frames, rule), rule))
        .collect();

    let mut mix = vec![0f32; frames * 2];
    for (source, report) in sources.iter().zip(&reports) {
        let gain = linear(report.gain_db);
        let ch = usize::from(source.channels);
        let mut at = 0usize;
        source.for_each_run(frames, |run| {
            let out = &mut mix[at * 2..];
            at += match run {
                Run::Silence(n) => n,
                Run::I16(s) => {
                    add_to_mix(out, s, ch, gain, from_i16);
                    s.len() / ch
                }
                Run::F32(s) => {
                    add_to_mix(out, s, ch, gain, |x| x);
                    s.len() / ch
                }
            };
        });
    }

    // The sum: its loudness from the 100 ms steps of the meter (kept for the result) and its
    // peak in a single pass.
    let mut meter = Meter::new(sample_rate, 2, rule);
    let sum_peak = meter.feed_mix_and_peak(&mix);
    let sum = integrated(&meter.steps, meter.step_len, 1.0);
    let sum_lufs = sum.is_finite().then_some(sum);
    let mut gain_db = sum_lufs.map_or(0.0, |s| {
        (rule.mix_lufs - s).clamp(rule.mix_gain_db.0, rule.mix_gain_db.1)
    });
    let total = mix.len();
    // A count over this many values is a share over the limit.
    let stop_above = (rule.limiter_share * total as f64).floor() as usize;
    let mut shares = Vec::new();
    let mut first_hint = 0usize;
    let monotonic = rule.step_db >= 0.0;
    let last_first_over = loop {
        let scale = linear(gain_db);
        let (count, first_over) = if sum_peak * scale <= rule.ceiling.next_down() {
            (
                LimiterCount {
                    changed: 0,
                    complete: true,
                },
                None,
            )
        } else {
            limiter_changes_from(
                &mix,
                2,
                sample_rate,
                rule.ceiling,
                scale,
                rule.changed_by,
                stop_above,
                if monotonic { first_hint } else { 0 },
            )
        };
        if monotonic && let Some(frame) = first_over {
            first_hint = frame;
        }
        let share = if total == 0 {
            0.0
        } else {
            count.changed as f64 / total as f64
        };
        shares.push(LimiterShare {
            share,
            complete: count.complete,
        });
        if (count.complete && share <= rule.limiter_share) || shares.len() > rule.max_steps as usize
        {
            break first_over;
        }
        gain_db -= rule.step_db;
    };
    let scale = linear(gain_db);
    if scale != 1.0 {
        for s in &mut mix {
            *s *= scale;
        }
    }
    let unchanged = shares.last().is_some_and(|s| s.complete && s.share == 0.0);
    let (result, peak) = if unchanged {
        // The limiter changes no value: the result is the sum times its gain. Its steps are
        // the steps of the sum times the power of the gain; the gates run on them again.
        let power = f64::from(scale) * f64::from(scale);
        let peak = f64::from(sum_peak * scale);
        let peak = if peak > 0.0 {
            20.0 * peak.log10()
        } else {
            f64::NEG_INFINITY
        };
        (integrated(&meter.steps, meter.step_len, power), peak)
    } else {
        if let Some(first) = last_first_over {
            limit_from(&mut mix, 2, sample_rate, rule.ceiling, first);
        }
        measure_loudness(&mix, sample_rate, 2)?
    };
    let report = BalanceReport {
        sources: reports,
        mix: MixReport {
            sum_lufs,
            gain_db,
            steps: (shares.len() - 1) as u32,
            shares,
            lufs: result.is_finite().then_some(result),
            peak_dbfs: peak.is_finite().then_some(peak),
        },
    };
    Ok(Balanced { mix, report })
}

/// What [`balance_audio`] did at a save.
#[derive(Clone, Debug, PartialEq)]
pub struct BalanceOutcome {
    /// The numbers of the rule.
    pub report: BalanceReport,
    /// The clip got the new mix. `false`: the rule changed nothing
    /// ([`BalanceReport::changes_nothing`]) and the clip keeps its live sound.
    pub applied: bool,
    /// The time of the rule (the 2 passes, the steps and the limiter).
    pub rule_time: Duration,
    /// The time of the encode of the new mix (zero when not `applied`).
    pub encode_time: Duration,
}

/// Runs [`balance`] on the tracks of a clip at its save and puts the new mix into `clip`.
///
/// The window is the time of the live sound of `clip`: from its first packet to the end of
/// its last packet. A sample at time t of a track is at time t of the new sound (to the
/// nearest sample). The new mix is encoded one time with [`AacEncoder::new_mix`] at the
/// bitrate of the live sound; the live packets are not used. The tracks stay as they are.
///
/// `None` (the clip keeps its live sound): the clip has no live sound or no track. With
/// [`BalanceOutcome::applied`] false the clip keeps its live sound too. After an error `clip`
/// is unchanged: the rule changes it only after its last step that can fail.
pub fn balance_audio(
    clip: &mut ClipPackets,
    tracks: &ClipTracks,
    rule: &BalanceRule,
) -> Result<Option<BalanceOutcome>, MediaError> {
    let (Some(first), Some(last)) = (clip.audio.first(), clip.audio.last()) else {
        return Ok(None);
    };
    if tracks.tracks.is_empty() {
        return Ok(None);
    }
    let info = clip
        .info
        .audio
        .clone()
        .ok_or(MediaError::MissingAudioInfo)?;
    if info.channels != 2 {
        return Err(MediaError::InvalidConfig(format!(
            "the balance needs the stereo mix of the recorder, the clip sound has {} channels",
            info.channels
        )));
    }
    let sr = info.sample_rate;
    let start = first.time;
    let frames = (frames_at(last.time - start, sr).max(0) + 1024) as usize;
    let started = Instant::now();
    let sources = tracks.sources(start);
    let Balanced { mix, report } = balance(&sources, sr, frames, rule)?;
    let rule_time = started.elapsed();
    if report.changes_nothing() {
        return Ok(Some(BalanceOutcome {
            report,
            applied: false,
            rule_time,
            encode_time: Duration::ZERO,
        }));
    }
    let started = Instant::now();
    let mut encoder = AacEncoder::new_mix(sr, 2, info.bitrate)?;
    let mut packets = encoder.encode(&AudioChunk {
        time: start,
        sample_rate: sr,
        channels: 2,
        samples: mix,
    })?;
    packets.extend(encoder.flush()?);
    clip.info.audio = Some(encoder.info());
    clip.audio = packets.into_iter().map(Arc::new).collect();
    Ok(Some(BalanceOutcome {
        report,
        applied: true,
        rule_time,
        encode_time: started.elapsed(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::loudness::decode_aac_packets;

    const SR: u32 = 48_000;

    /// A fixed-seed noise source (xorshift64*), values in -1..1.
    struct Noise(u64);

    impl Noise {
        fn unit(&mut self) -> f32 {
            self.0 ^= self.0 >> 12;
            self.0 ^= self.0 << 25;
            self.0 ^= self.0 >> 27;
            let x = self.0.wrapping_mul(0x2545_F491_4F6C_DD1D);
            (x >> 40) as f32 / (1u64 << 23) as f32 - 1.0
        }
    }

    /// `seconds` of noise at `amp` in `channels` channels on each frame where `on(frame)`
    /// holds, digital silence on the other frames.
    fn noise(
        channels: u16,
        seconds: f64,
        amp: f32,
        seed: u64,
        on: impl Fn(usize) -> bool,
    ) -> Vec<f32> {
        let mut rng = Noise(seed);
        let frames = (seconds * f64::from(SR)) as usize;
        let mut out = Vec::with_capacity(frames * usize::from(channels));
        for f in 0..frames {
            for _ in 0..channels {
                out.push(if on(f) { amp * rng.unit() } else { 0.0 });
            }
        }
        out
    }

    /// The frame at `seconds`.
    fn at(seconds: f64) -> usize {
        (seconds * f64::from(SR)).round() as usize
    }

    fn source(id: TrackId, channels: u16, samples: &[f32]) -> SourcePcm<'_> {
        SourcePcm {
            id,
            sample_rate: SR,
            channels,
            parts: vec![PcmPart {
                at: 0,
                samples: PcmSamples::F32(samples),
            }],
        }
    }

    fn report(sources: &[SourcePcm<'_>], seconds: f64) -> BalanceReport {
        balance(sources, SR, at(seconds), &BalanceRule::default())
            .unwrap()
            .report
    }

    /// The gain that the rule gives a source with real sound at `lufs`.
    fn wanted(id: TrackId, lufs: f64) -> f64 {
        let rule = BalanceRule::default();
        let (lo, hi) = rule.gain_limits(id);
        (rule.source_lufs - lufs).clamp(lo, hi)
    }

    /// Speech-like bursts: 0.6 s on, 0.4 s off.
    fn speech(f: usize) -> bool {
        f % at(1.0) < at(0.6)
    }

    /// Test 1: a track with 1 channel reads 3.01 LU over the same track alone, and its gain
    /// follows that level. The 16-bit samples of the ring read the same.
    #[test]
    fn a_mono_track_plays_3_01_lu_louder_and_its_gain_follows() {
        let mono = noise(1, 6.0, 0.02, 1, speech);
        let alone = measure_loudness(&mono, SR, 1).unwrap().0;
        let r = report(&[source(TrackId::Mic, 1, &mono)], 6.0);
        let mic = &r.sources[0];
        let lufs = mic.lufs.unwrap();
        assert!((lufs - alone - 3.0103).abs() < 0.01, "{lufs} vs {alone}");
        assert!(mic.real);
        assert!((mic.gain_db - wanted(TrackId::Mic, lufs)).abs() < 1e-12);
        assert!((mic.gain_db - (-20.0 - lufs)).abs() < 1e-12, "{mic:?}");

        let stereo: Vec<f32> = mono.iter().flat_map(|&s| [s, s]).collect();
        let r2 = report(&[source(TrackId::Discord, 2, &stereo)], 6.0);
        assert!((r2.sources[0].lufs.unwrap() - lufs).abs() < 1e-9);

        let ring: Vec<i16> = mono
            .iter()
            .map(|&s| (s.clamp(-1.0, 1.0) * f32::from(i16::MAX)).round() as i16)
            .collect();
        let pcm = SourcePcm {
            id: TrackId::Mic,
            sample_rate: SR,
            channels: 1,
            parts: vec![PcmPart {
                at: 0,
                samples: PcmSamples::I16(&ring),
            }],
        };
        let r3 = report(&[pcm], 6.0);
        assert!((r3.sources[0].lufs.unwrap() - lufs).abs() < 0.01);
    }

    /// Test 2: a game at about -50 LUFS with a voice at about -22 LUFS: the game gets +30 dB
    /// (its limit) and the voice its exact gain. Each limit holds on each side for each source.
    #[test]
    fn the_gains_hit_their_limits_on_each_side() {
        let game = noise(2, 6.0, 0.002, 2, |f| f % at(1.0) < at(0.5));
        let voice = noise(2, 6.0, 0.08, 3, speech);
        let r = report(
            &[
                source(TrackId::Game, 2, &game),
                source(TrackId::Discord, 2, &voice),
            ],
            6.0,
        );
        let (g, v) = (&r.sources[0], &r.sources[1]);
        println!("game {g:?}\nvoice {v:?}");
        assert!(g.lufs.unwrap() < -50.0 && g.real);
        assert_eq!(g.gain_db, 30.0);
        let voice_lufs = v.lufs.unwrap();
        assert!((-24.0..-20.0).contains(&voice_lufs), "{voice_lufs}");
        assert!(v.real);
        assert!((v.gain_db - (-20.0 - voice_lufs)).abs() < 1e-12);

        // A square at 3 kHz at full level (about +6 LUFS): the lowest gain. Quiet bursts with
        // real sound (game -60 LUFS, voices -48 LUFS as played): the highest gain.
        let rule = BalanceRule::default();
        for id in TrackId::ALL {
            let channels = id.channels();
            let square: Vec<f32> = (0..at(4.0))
                .flat_map(|f| {
                    let v = if (f / 8) % 2 == 0 { 1.0 } else { -1.0 };
                    std::iter::repeat_n(v, usize::from(channels))
                })
                .collect();
            let loud = report(&[source(id, channels, &square)], 4.0);
            assert!(loud.sources[0].lufs.unwrap() > 0.0, "{loud:?}");
            assert_eq!(loud.sources[0].gain_db, rule.gain_limits(id).0, "{id:?}");

            let amp = if BalanceRule::is_voice(id) {
                0.0045
            } else {
                0.0011
            };
            let quiet = noise(channels, 6.0, amp, 4, speech);
            let q = report(&[source(id, channels, &quiet)], 6.0);
            let s = &q.sources[0];
            println!("{id:?} quiet {s:?}");
            assert!(s.real, "{s:?}");
            assert!(-20.0 - s.lufs.unwrap() > rule.gain_limits(id).1);
            assert_eq!(s.gain_db, rule.gain_limits(id).1, "{id:?}");
        }
    }

    /// Test 3: the test for real sound.
    #[test]
    fn the_test_for_real_sound() {
        // The game: 0.5 s of sound over its floor is not real sound, 1.0 s is.
        for (seconds, real) in [(0.5, false), (1.0, true)] {
            let game = noise(2, 5.0, 0.003, 5, |f| {
                (at(1.0)..at(1.0 + seconds)).contains(&f)
            });
            let r = report(&[source(TrackId::Game, 2, &game)], 5.0);
            let g = &r.sources[0];
            assert_eq!(g.real, real, "{seconds} s: {g:?}");
            assert!((g.seconds - seconds).abs() < 1e-9, "{g:?}");
            if real {
                assert!(g.gain_db > 0.0);
                assert_eq!(g.gain_db, wanted(TrackId::Game, g.lufs.unwrap()));
            } else {
                assert!(-20.0 - g.lufs.unwrap() > 0.0);
                assert_eq!(g.gain_db, 0.0, "{g:?}");
            }
        }
        // The microphone: runs of speech (each range is sound, the rest digital silence).
        let cases: [(&[(f64, f64)], bool); 4] = [
            (&[(1.0, 1.2)], false),
            (&[(1.0, 1.6)], true),
            (&[(1.0, 1.3), (1.4, 1.7)], true),
            (&[(1.0, 1.3), (1.6, 1.9)], false),
        ];
        for (runs, real) in cases {
            let mic = noise(1, 4.0, 0.02, 6, |f| {
                runs.iter().any(|&(a, b)| (at(a)..at(b)).contains(&f))
            });
            let r = report(&[source(TrackId::Mic, 1, &mic)], 4.0);
            let m = &r.sources[0];
            assert_eq!(m.real, real, "{runs:?}: {m:?}");
            if real {
                assert!(m.gain_db > 0.0);
                assert_eq!(m.gain_db, wanted(TrackId::Mic, m.lufs.unwrap()));
            } else {
                assert!(-20.0 - m.lufs.unwrap() > 0.0);
                assert_eq!(m.gain_db, 0.0, "{runs:?}: {m:?}");
            }
        }
    }

    /// Test 4: digital silence on each track: each gain is 0, no value of the report is not a
    /// number, and the rule changes nothing.
    #[test]
    fn digital_silence_changes_nothing() {
        let stereo = vec![0f32; at(3.0) * 2];
        let mono = vec![0f32; at(3.0)];
        let sources: Vec<SourcePcm<'_>> = TrackId::ALL
            .into_iter()
            .map(|id| {
                let samples = if id.channels() == 1 { &mono } else { &stereo };
                source(id, id.channels(), samples)
            })
            .collect();
        let Balanced { mix, report: r } =
            balance(&sources, SR, at(3.0), &BalanceRule::default()).unwrap();
        for s in &r.sources {
            assert_eq!(s.gain_db, 0.0);
            assert_eq!(s.lufs, None);
            assert_eq!(s.floor_db, -140.0);
            assert_eq!((s.seconds, s.real), (0.0, false));
        }
        assert_eq!(r.mix.sum_lufs, None);
        assert_eq!((r.mix.gain_db, r.mix.steps), (0.0, 0));
        assert_eq!(
            r.mix.shares,
            [LimiterShare {
                share: 0.0,
                complete: true
            }]
        );
        assert_eq!((r.mix.lufs, r.mix.peak_dbfs), (None, None));
        assert!(r.changes_nothing());
        assert!(mix.iter().all(|&s| s == 0.0));
        let line = r.to_string();
        assert!(!line.contains("NaN") && !line.contains("inf"), "{line}");
        assert_eq!(
            line,
            "Game silent, Discord silent, Music silent, Mic silent | sum silent, mix +0.0 dB \
             after 0 steps, limiter 0.00% | result silent, peak silent"
        );
    }

    /// Test 5: the mix gain stays inside -6 to +6 dB; a mix with peaks makes steps of 1 dB,
    /// 10 at most.
    #[test]
    fn the_mix_gain_and_its_steps() {
        let rule = BalanceRule::default();
        // A quiet microphone alone: +20 dB is not enough, the mix gain stops at +6 dB.
        let quiet = noise(1, 6.0, 0.0045, 7, speech);
        let r = report(&[source(TrackId::Mic, 1, &quiet)], 6.0);
        assert!(rule.mix_lufs - r.mix.sum_lufs.unwrap() > 6.0, "{r}");
        assert_eq!((r.mix.gain_db, r.mix.steps), (6.0, 0), "{r}");
        // 4 loud squares: each at -20 dB, the sum still over -10 LUFS: the mix gain stops at -6.
        let squares: Vec<Vec<f32>> = TrackId::ALL
            .iter()
            .enumerate()
            .map(|(i, id)| {
                (0..at(4.0))
                    .flat_map(|f| {
                        let v = if (f / (6 + i)) % 2 == 0 { 1.0 } else { -1.0 };
                        std::iter::repeat_n(v, usize::from(id.channels()))
                    })
                    .collect()
            })
            .collect();
        let loud: Vec<SourcePcm<'_>> = TrackId::ALL
            .iter()
            .zip(&squares)
            .map(|(&id, s)| source(id, id.channels(), s))
            .collect();
        let r = report(&loud, 4.0);
        assert!(rule.mix_lufs - r.mix.sum_lufs.unwrap() < -6.0, "{r}");
        assert_eq!((r.mix.gain_db, r.mix.steps), (-6.0, 0), "{r}");

        // A quiet game (+30 dB) with a click of 1 sample each second: steps of 1 dB until the
        // limiter changes 1 % or less. With louder clicks: 10 steps, and the share stays over
        // 1 %. The clicks are too short to change the loudness of the game.
        for (click, capped) in [(0.02f32, false), (0.05, true)] {
            let mut game = noise(2, 6.0, 0.002, 8, |f| f % at(1.0) < at(0.5));
            for second in 0..6 {
                let f = at(f64::from(second) + 0.25);
                game[f * 2..f * 2 + 2].fill(click);
            }
            let r = report(&[source(TrackId::Game, 2, &game)], 6.0);
            println!("click {click}: {r}");
            let m = &r.mix;
            let first = (rule.mix_lufs - m.sum_lufs.unwrap()).clamp(-6.0, 6.0);
            assert!(m.steps > 0);
            assert_eq!(m.shares.len(), m.steps as usize + 1);
            assert!((m.gain_db - (first - f64::from(m.steps))).abs() < 1e-9);
            for s in &m.shares[..m.shares.len() - 1] {
                assert!(s.share > rule.limiter_share);
            }
            let last = m.shares.last().unwrap();
            if capped {
                assert_eq!(m.steps, 10);
                assert!(last.share > rule.limiter_share);
            } else {
                assert!(m.steps < 10);
                assert!(last.complete && last.share <= rule.limiter_share);
            }
            assert!(m.peak_dbfs.unwrap() <= 20.0 * f64::from(LIMIT_CEILING).log10() + 1e-6);
        }
    }

    /// One section of a second-order filter (RBJ cookbook), for the band of test 19.
    struct Section {
        b: [f64; 3],
        a: [f64; 2],
        z: [f64; 2],
    }

    impl Section {
        fn new(high: bool, hz: f64) -> Section {
            let w = std::f64::consts::TAU * hz / f64::from(SR);
            let alpha = w.sin() / (2.0 * std::f64::consts::FRAC_1_SQRT_2);
            let c = w.cos();
            let a0 = 1.0 + alpha;
            let b = if high {
                [(1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0]
            } else {
                [(1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0]
            };
            Section {
                b: b.map(|v| v / a0),
                a: [-2.0 * c / a0, (1.0 - alpha) / a0],
                z: [0.0; 2],
            }
        }

        fn run(&mut self, x: f64) -> f64 {
            let y = self.b[0] * x + self.z[0];
            self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
            self.z[1] = self.b[2] * x - self.a[1] * y;
            y
        }
    }

    /// Channel `c` of `x` (2 channels) in the band 5.7 to 20 kHz (4th order on each side).
    fn band(x: &[f32], c: usize) -> Vec<f64> {
        let mut sections = [
            Section::new(true, 5_700.0),
            Section::new(true, 5_700.0),
            Section::new(false, 20_000.0),
            Section::new(false, 20_000.0),
        ];
        x.iter()
            .skip(c)
            .step_by(2)
            .map(|&v| sections.iter_mut().fold(f64::from(v), |v, s| s.run(v)))
            .collect()
    }

    /// The waveform SNR in dB of `encoder` on `x` (2 channels), in the band 5.7 to 20 kHz.
    fn band_snr(mut encoder: AacEncoder, x: &[f32]) -> f64 {
        let chunk = AudioChunk {
            time: Ticks::ZERO,
            sample_rate: SR,
            channels: 2,
            samples: x.to_vec(),
        };
        let mut packets = encoder.encode(&chunk).unwrap();
        packets.extend(encoder.flush().unwrap());
        let packets: Vec<Arc<_>> = packets.into_iter().map(Arc::new).collect();
        let y = decode_aac_packets(&encoder.info(), &packets)
            .unwrap()
            .samples;
        // The decoder output is aligned with the input (the encoder drops its priming packet);
        // the search below confirms it and finds any lag.
        let window = at(1.0)..at(1.1);
        let lag = (-1_100isize..=1_100)
            .min_by(|&a, &b| {
                let err = |lag: isize| -> f64 {
                    window
                        .clone()
                        .map(|i| {
                            let d =
                                f64::from(y[(i as isize + lag) as usize * 2]) - f64::from(x[i * 2]);
                            d * d
                        })
                        .sum()
                };
                err(a).total_cmp(&err(b))
            })
            .unwrap();
        let shift = lag.unsigned_abs() * 2;
        let y: Vec<f32> = if lag >= 0 {
            y[shift..].to_vec()
        } else {
            [vec![0.0; shift], y].concat()
        };
        let n = x.len().min(y.len());
        let error: Vec<f32> = x[..n].iter().zip(&y[..n]).map(|(a, b)| b - a).collect();
        let (mut signal, mut noise) = (0f64, 0f64);
        for c in 0..2 {
            let s = band(&x[..n], c);
            let e = band(&error, c);
            let keep = at(0.5)..s.len() - at(0.5);
            signal += s[keep.clone()].iter().map(|v| v * v).sum::<f64>();
            noise += e[keep].iter().map(|v| v * v).sum::<f64>();
        }
        println!("lag {lag}");
        10.0 * (signal / noise).log10()
    }

    /// Test 19: the encoder of the new mix has intensity stereo off. A loud sound whose 2
    /// channels differ above 6 kHz, at 256 kbps: the waveform SNR from 5.7 to 20 kHz (a proxy
    /// for the sound, not a listening test) is far higher than with the encoder of
    /// `new_fast`. The limit is set between the 2 measured numbers.
    #[test]
    fn the_mix_encoder_keeps_the_stereo_highs() {
        let mut rng = Noise(19);
        let mut highs = [
            [Section::new(true, 6_000.0), Section::new(true, 6_000.0)],
            [Section::new(true, 6_000.0), Section::new(true, 6_000.0)],
        ];
        let mut low = Section::new(false, 2_000.0);
        let mut x = Vec::with_capacity(at(4.0) * 2);
        for _ in 0..at(4.0) {
            let common = 0.5 * low.run(f64::from(rng.unit()));
            for h in &mut highs {
                let v = h.iter_mut().fold(f64::from(rng.unit()), |v, s| s.run(v));
                x.push((common + 0.45 * v) as f32);
            }
        }
        let peak = x.iter().fold(0f32, |m, v| m.max(v.abs()));
        assert!(peak < 1.0 && peak > 0.5, "peak {peak}");
        let mix = band_snr(AacEncoder::new_mix(SR, 2, 256_000).unwrap(), &x);
        let fast = band_snr(AacEncoder::new_fast(SR, 2, 256_000).unwrap(), &x);
        println!("waveform SNR 5.7-20 kHz at 256 kbps: new_mix {mix:.1} dB, new_fast {fast:.1} dB");
        assert!(mix >= LIMIT_SNR_DB, "new_mix {mix:.1} dB");
        assert!(fast < LIMIT_SNR_DB, "new_fast {fast:.1} dB");
    }

    /// The limit of test 19, between the 2 measured numbers (WP-A8, debug and release build:
    /// `new_mix` 15.1 dB, `new_fast` 2.7 dB).
    const LIMIT_SNR_DB: f64 = 9.0;
}
