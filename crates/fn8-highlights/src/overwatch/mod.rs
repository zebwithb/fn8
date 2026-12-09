//! The detector of Overwatch 2: the multi-kill line of the game (`M`) and the death box (`D`),
//! from 2 parts of the picture. A port of the fixed rule of round 3 (research document
//! `docs/research/auto-clip-detector-overwatch.md`, section 38, `rules_ow3.frozen.py`) with the
//! decisions of WP-AC19 (`docs/workplan/WP-AC19.md`).

mod band;
mod evidence;
mod line;
mod notice;
mod rule;
mod state;

#[cfg(test)]
mod private_parity;
#[cfg(test)]
mod tests;

use fn8_types::Ticks;
use fn8_types::highlight::HighlightKind;

pub use evidence::{DeathEvidence, MultiKillEvidence, OverwatchTotals, StopKind, Stopped};
pub use rule::OverwatchRule;

use crate::picture::{FeedPicture, PictureError, Scaler};
use crate::{Evidence, Highlight};
use band::BandMaps;
use line::{LineMaps, LineNumbers};
use notice::{DeathBox, NoticeMaps};
use state::{Event, Numbers, State, Stop};

/// The thousandths of a share that is 0 or more, as `round(x, 3)` of Python gives them: the
/// exact binary value of `x` rounded to the nearest thousandth, a tie to the even thousandth.
pub(crate) fn milli(x: f64) -> u16 {
    if x.is_nan() || x <= 0.0 {
        return 0;
    }
    let bits = x.to_bits();
    let exponent = ((bits >> 52) & 0x7ff) as i32;
    let fraction = bits & ((1u64 << 52) - 1);
    let (mantissa, exponent) = if exponent == 0 {
        (fraction, -1074)
    } else {
        (fraction | (1u64 << 52), exponent - 1075)
    };
    // x * 1000 = mantissa * 1000 * 2^exponent.
    let scaled = u128::from(mantissa) * 1000;
    let value = if exponent >= 0 {
        u64::MAX as u128
    } else {
        let shift = (-exponent) as u32;
        if shift >= 128 {
            0
        } else {
            let whole = scaled >> shift;
            let rest = scaled - (whole << shift);
            let half = 1u128 << (shift - 1);
            if rest > half || (rest == half && whole & 1 == 1) {
                whole + 1
            } else {
                whole
            }
        }
    };
    value.min(u128::from(u16::MAX)) as u16
}

/// Finds the multi-kill lines of the game and the deaths of the player in Overwatch 2, from 2
/// parts of the picture: the notice part (the notices below the crosshair) and the band part
/// (the lower edge of the dark top band of a view). It keeps its state between samples: one
/// detector lives for the whole watch of a game, not for one clip.
///
/// A multi-kill line of the level L (`DOUBLE KILL` = 2 to `SEXTUPLE KILL` = 6) gives L
/// highlights `Kill`. The game shows no line for a single kill, so this detector gives no single
/// kill. A kill also counts when a teammate made the last hit (the owner, 2026-12-08: "Follow
/// the game").
#[derive(Debug)]
pub struct OverwatchDetector {
    rule: OverwatchRule,
    notice_scaler: Scaler,
    band_scaler: Scaler,
    notice: Vec<u8>,
    band: Vec<u8>,
    notice_maps: NoticeMaps,
    line_maps: LineMaps,
    band_maps: BandMaps,
    boxes: Vec<DeathBox>,
    line: Option<LineNumbers>,
    /// The step share of the last sample, in thousandths, and its line.
    step: (u16, u32),
    state: State,
    last: Option<Ticks>,
    events: Vec<Event>,
    stops: Vec<Stop>,
    evidence: Vec<Evidence>,
    stopped: Vec<Stopped>,
    totals: OverwatchTotals,
}

impl Default for OverwatchDetector {
    /// The measured rule.
    fn default() -> Self {
        Self::new(OverwatchRule::default())
    }
}

impl OverwatchDetector {
    /// A detector with the numbers of `rule`.
    pub fn new(rule: OverwatchRule) -> Self {
        OverwatchDetector {
            rule,
            notice_scaler: Scaler::default(),
            band_scaler: Scaler::default(),
            notice: Vec::new(),
            band: Vec::new(),
            notice_maps: NoticeMaps::default(),
            line_maps: LineMaps::default(),
            band_maps: BandMaps::default(),
            boxes: Vec::new(),
            line: None,
            step: (0, 0),
            state: State::default(),
            last: None,
            events: Vec::new(),
            stops: Vec::new(),
            evidence: Vec::new(),
            stopped: Vec::new(),
            totals: OverwatchTotals::default(),
        }
    }

    /// The numbers of the rule.
    pub fn rule(&self) -> &OverwatchRule {
        &self.rule
    }

    /// Takes the 2 pictures of one sample (BGRA, any size, one capture time: the notice part
    /// and the band part) and gives the new highlights, oldest first. A known level of the line
    /// gives its kills ([`MultiKillEvidence`]); a death box gives a `Death` with the time of its
    /// first sample ([`DeathEvidence`]). [`OverwatchDetector::evidence`] gives the numbers of
    /// each highlight, [`OverwatchDetector::stopped`] the signs that the rule stopped.
    ///
    /// The times of the kills (WP-AC19, decision 3): the first known level L of a moment gives
    /// L kills with the time of the first sample of the moment; a later, higher level gives 1
    /// kill for each new level with the time of the first of the 2 samples that made the level
    /// known.
    ///
    /// The detector expects 4 samples each second. A late or a missing sample is not an error:
    /// the rule uses the capture times. A picture that the detector cannot read, 2 pictures with
    /// other capture times, or a time that is not later than the last sample gives an error,
    /// and the detector keeps its state.
    pub fn sample(
        &mut self,
        notice: &FeedPicture,
        band: &FeedPicture,
    ) -> Result<Vec<Highlight>, PictureError> {
        self.evidence.clear();
        self.stopped.clear();
        self.events.clear();
        self.stops.clear();
        notice.check()?;
        band.check()?;
        if notice.at != band.at {
            return Err(PictureError::Parts);
        }
        let at = notice.at;
        if self.last.is_some_and(|last| at <= last) {
            return Err(PictureError::Time);
        }
        self.last = Some(at);
        let (nw, nh) = self.rule.notice_size;
        let (bw, bh) = self.rule.band_size;
        self.notice.resize(nw as usize * nh as usize * 3, 0);
        self.band.resize(bw as usize * bh as usize * 3, 0);
        self.notice_scaler
            .scale(notice, (nw, nh), nh as usize, &mut self.notice);
        self.band_scaler
            .scale(band, (bw, bh), bh as usize, &mut self.band);
        self.features();
        let numbers = Numbers {
            boxes: &self.boxes,
            line: self.line.as_ref(),
            step: self.step.0,
        };
        self.state.update(
            &self.rule,
            at,
            numbers,
            &mut self.events,
            &mut self.stops,
            &mut self.totals,
        );

        let step = f32::from(self.step.0) / 1000.0;
        let share = |milli: u16| f32::from(milli) / 1000.0;
        let mut found: Vec<(Highlight, Evidence)> = Vec::new();
        for event in &self.events {
            match *event {
                Event::Multi {
                    first,
                    at,
                    level,
                    kills,
                    kill_at,
                } => {
                    let line = self.line.unwrap_or_default();
                    for kill in 1..=kills {
                        let evidence = MultiKillEvidence {
                            first,
                            delay: at - first,
                            level,
                            kill,
                            kills,
                            width: line.width,
                            left: line.left,
                            right: line.right,
                            stars: line.stars_width,
                            strokes: share(line.fill),
                            light: share(line.light),
                            flat: share(line.flat),
                            letter_lines: line.tall,
                            step,
                        };
                        found.push((
                            Highlight {
                                kind: HighlightKind::Kill,
                                at: kill_at,
                            },
                            Evidence::MultiKill(evidence),
                        ));
                    }
                }
                Event::Death { first, index } => {
                    let b = self.boxes[index];
                    found.push((
                        Highlight {
                            kind: HighlightKind::Death,
                            at: first,
                        },
                        Evidence::Death(DeathEvidence {
                            width: b.width,
                            groups: b.groups,
                            text: share(b.text),
                            step,
                        }),
                    ));
                }
            }
        }
        self.stopped.extend(self.stops.iter().map(|s| Stopped {
            kind: s.kind,
            first: s.first,
            at: s.at,
            level: s.level,
            step,
        }));
        // Oldest first; a stable sort keeps the order of the rule for equal times.
        found.sort_by_key(|(h, _)| h.at);
        self.evidence.extend(found.iter().map(|(_, e)| *e));
        Ok(found.into_iter().map(|(h, _)| h).collect())
    }

    /// The picture features of the sample in `self.notice` and `self.band`.
    fn features(&mut self) {
        let rule = &self.rule;
        self.notice_maps
            .death_boxes(rule, &self.notice, rule.notice_size, &mut self.boxes);
        self.line = self.line_maps.numbers(rule, &self.notice, rule.notice_size);
        let (count, row) = self.band_maps.step(rule, &self.band, rule.band_size);
        let width = rule.band_size.0.max(1);
        self.step = (milli(f64::from(count) / f64::from(width)), row);
    }

    /// The numbers of each highlight that the last call of [`OverwatchDetector::sample`] gave,
    /// in the same order: [`Evidence::MultiKill`] or [`Evidence::Death`].
    pub fn evidence(&self) -> &[Evidence] {
        &self.evidence
    }

    /// The signs that the rule stopped in the last call of [`OverwatchDetector::sample`]: a
    /// known level of the line in a view or too late, a death box in a view. They give no
    /// highlight: they are for the log.
    pub fn stopped(&self) -> &[Stopped] {
        &self.stopped
    }

    /// Each highlight with a time before this value is already out of
    /// [`OverwatchDetector::sample`]. It is never more than 3.0 s before the last sample
    /// ([`OverwatchRule::moment_within`]): the first sample of a moment that can still give its
    /// first level, or the last sample with a level that a next sample can make known. Give it
    /// to [`crate::ClipPlanner::poll`]. Before the first sample: the earliest time.
    pub fn complete_before(&self) -> Ticks {
        self.state.complete_before(&self.rule)
    }

    /// The counts since the last [`OverwatchDetector::reset`].
    pub fn totals(&self) -> OverwatchTotals {
        self.totals
    }

    /// The counts since the last reset or the last call, and a new count from 0 (the state of
    /// the rule stays).
    pub(crate) fn take_totals(&mut self) -> OverwatchTotals {
        std::mem::take(&mut self.totals)
    }

    /// Forgets the state (the death boxes, the moment of the line, the time of the last view
    /// and of the last death) and the totals. Call it when the game or the capture changes.
    pub fn reset(&mut self) {
        self.state = State::default();
        self.last = None;
        self.evidence.clear();
        self.stopped.clear();
        self.totals = OverwatchTotals::default();
    }

    /// The death boxes, the line numbers, the level and the step (thousandths, line) of the
    /// last sample (for the tests).
    #[cfg(test)]
    pub(crate) fn features_of_last(&self) -> (&[DeathBox], Option<LineNumbers>, u8, (u16, u32)) {
        (
            &self.boxes,
            self.line,
            line::line_level(&self.rule, self.line.as_ref()),
            self.step,
        )
    }

    /// The events of the rule in the last sample (for the parity test).
    #[cfg(test)]
    pub(crate) fn events(&self) -> &[Event] {
        &self.events
    }
}
