//! The state of the rule between samples (`BoxTracker` for kind `D`, and `Detector._view`,
//! `Detector._moment` and `Detector.update` of the reference). It reads the numbers of a sample
//! only, so the parity test feeds it the stored numbers of the reference.

use fn8_types::Ticks;

use super::OverwatchRule;
use super::evidence::{OverwatchTotals, StopKind};
use super::line::{LineNumbers, line_level};
use super::notice::DeathBox;

/// The numbers of one sample that the state reads.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Numbers<'a> {
    /// The death boxes of the notice part, top first.
    pub boxes: &'a [DeathBox],
    /// The numbers of the line place, if a group of stroke columns starts near the centre.
    pub line: Option<&'a LineNumbers>,
    /// The step share of the band part, in thousandths (rounded as the reference does).
    pub step: u16,
}

/// An event of the rule (the `M` and `D` of `Detector.update`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Event {
    /// A known level of the multi-kill line.
    Multi {
        /// The first sample of the moment.
        first: Ticks,
        /// The sample that made the level known.
        at: Ticks,
        /// The level.
        level: u8,
        /// The kills of this event: the level at the first `M` of a moment, then the new
        /// levels.
        kills: u8,
        /// The time of the kills: the first sample of the moment at its first `M`, then the
        /// first of the 2 samples that made the level known.
        kill_at: Ticks,
    },
    /// A death of the player.
    Death {
        /// The first sample of the death box (the sample that gave the event).
        first: Ticks,
        /// The index of the box in the boxes of the sample.
        index: usize,
    },
}

/// A sign that the rule stopped (the log of the reference).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Stop {
    pub kind: StopKind,
    /// The first sample of the sign.
    pub first: Ticks,
    /// The sample that stopped it.
    pub at: Ticks,
    /// The level of the line (0 for a death box).
    pub level: u8,
}

/// The first `M` of a moment: not given yet, given at a time, or stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Out {
    Open,
    Given,
    Stopped,
}

/// The moment of the line (`Detector.cur`).
#[derive(Clone, Copy, Debug)]
struct Moment {
    first: Ticks,
    last: Ticks,
    /// The known level (also a level that the rule stopped).
    level: u8,
    out: Out,
    /// The level and the time of the last sample with a level.
    cand: (u8, Ticks),
    /// The level of the last `M` that the moment gave (0: none).
    given: u8,
    /// A sample of the moment was in a view.
    view: bool,
}

impl Moment {
    fn new(t: Ticks) -> Moment {
        Moment {
            first: t,
            last: t,
            level: 0,
            out: Out::Open,
            cand: (0, t),
            given: 0,
            view: false,
        }
    }
}

/// One death box that the tracker follows.
#[derive(Clone, Copy, Debug)]
struct Track {
    /// The mean width of the box.
    width: f64,
    first: Ticks,
    last: Ticks,
    samples: u32,
}

/// The state of the rule.
#[derive(Debug, Default)]
pub(crate) struct State {
    tracks: Vec<Track>,
    pairs: Vec<(f64, usize, usize)>,
    of_box: Vec<Option<usize>>,
    used: Vec<bool>,
    /// The time of the last sample of a view (2 samples with the edge in a row).
    last_view: Option<Ticks>,
    /// The samples with the edge in a row.
    view_run: u32,
    last_death: Option<Ticks>,
    moment: Option<Moment>,
    /// The time of the last sample.
    last: Option<Ticks>,
}

impl State {
    /// One sample at `t`: the events into `events` and the stopped signs into `stops`, in the
    /// order of the reference (`D`, then `M`).
    pub(crate) fn update(
        &mut self,
        rule: &OverwatchRule,
        t: Ticks,
        numbers: Numbers,
        events: &mut Vec<Event>,
        stops: &mut Vec<Stop>,
        totals: &mut OverwatchTotals,
    ) {
        self.last = Some(t);
        let level = line_level(rule, numbers.line);
        let now = f64::from(numbers.step) / 1000.0 >= rule.view_step;
        self.view_run = if now { self.view_run + 1 } else { 0 };
        if self.view_run >= rule.view_samples {
            self.last_view = Some(t);
        }
        totals.samples += 1;
        totals.line_samples += u64::from(level >= 1);
        totals.level_samples += u64::from(level >= 2);
        totals.step_samples += u64::from(now);

        let hold = rule.view_hold;
        let after_view = |first: Ticks, last_view: Option<Ticks>| {
            last_view.is_some_and(|view| first - view <= hold)
        };
        let start = events.len();
        self.track(rule, t, numbers.boxes, events);
        let new: Vec<Event> = events.drain(start..).collect();
        for event in new {
            let Event::Death { first, .. } = event else {
                continue;
            };
            // A grey box in a view with the top band is not the death of the player. One
            // sample with the edge does not stop a death: the box of the player can show for
            // the first time in the first sample of the kill cam.
            if after_view(first, self.last_view) {
                stops.push(Stop {
                    kind: StopKind::DeathInView,
                    first,
                    at: t,
                    level: 0,
                });
                totals.stopped_death_view += 1;
                continue;
            }
            if self
                .last_death
                .is_none_or(|last| first - last >= rule.death_again)
            {
                self.last_death = Some(first);
                totals.deaths += 1;
                events.push(event);
            }
        }
        let view = now || after_view(t, self.last_view);
        self.moment(rule, t, level, view, events, stops, totals);
    }

    /// `BoxTracker.step` for kind `D`: a death box gives its event at its first sample. A box
    /// of a later sample is the same box as a live track: the pairs go by the difference of
    /// the widths, smallest first.
    fn track(
        &mut self,
        rule: &OverwatchRule,
        t: Ticks,
        boxes: &[DeathBox],
        events: &mut Vec<Event>,
    ) {
        self.pairs.clear();
        for (j, track) in self.tracks.iter().enumerate() {
            if t - track.first > rule.box_life {
                continue;
            }
            for (i, b) in boxes.iter().enumerate() {
                self.pairs
                    .push(((track.width - f64::from(b.width)).abs(), j, i));
            }
        }
        self.pairs
            .sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
        self.of_box.clear();
        self.of_box.resize(boxes.len(), None);
        self.used.clear();
        self.used.resize(self.tracks.len(), false);
        for &(_, j, i) in &self.pairs {
            if self.of_box[i].is_none() && !self.used[j] {
                self.of_box[i] = Some(j);
                self.used[j] = true;
            }
        }
        for (i, b) in boxes.iter().enumerate() {
            let width = f64::from(b.width);
            match self.of_box[i] {
                Some(j) => {
                    let track = &mut self.tracks[j];
                    track.last = t;
                    track.samples += 1;
                    track.width += (width - track.width) / f64::from(track.samples);
                }
                None => {
                    self.tracks.push(Track {
                        width,
                        first: t,
                        last: t,
                        samples: 1,
                    });
                    events.push(Event::Death { first: t, index: i });
                }
            }
        }
        self.tracks.retain(|track| t - track.last <= rule.box_grace);
    }

    /// `Detector._moment`: `level` is the level of the line in this sample (0 no line, 1 a
    /// line with no level, 2 to 6), `view` is true while a view shows or held.
    #[allow(clippy::too_many_arguments)]
    fn moment(
        &mut self,
        rule: &OverwatchRule,
        t: Ticks,
        level: u8,
        view: bool,
        events: &mut Vec<Event>,
        stops: &mut Vec<Stop>,
        totals: &mut OverwatchTotals,
    ) {
        if level == 0 {
            return;
        }
        if let Some(cur) = &self.moment {
            let limit = if cur.level > 0 {
                rule.moment_gap
            } else {
                rule.moment_start
            };
            if t - cur.last > limit {
                self.moment = None;
            }
        }
        let cur = self.moment.get_or_insert_with(|| {
            totals.moments += 1;
            Moment::new(t)
        });
        cur.last = t;
        cur.view |= view;
        if level < 2 {
            return;
        }
        let (cl, ct) = cur.cand;
        cur.cand = (level, t);
        if !(cl == level && t - ct <= rule.moment_pair) {
            return;
        }
        if level < cur.level {
            // A lower level: the line of a new moment, from the first of the 2 samples.
            *cur = Moment {
                first: ct,
                last: t,
                level: 0,
                out: Out::Open,
                cand: (level, t),
                given: 0,
                view,
            };
            totals.moments += 1;
        }
        if level <= cur.level {
            return;
        }
        let first_m = cur.out == Out::Open;
        if view || (first_m && (cur.view || t - cur.first > rule.moment_within)) {
            let kind = if view || cur.view {
                StopKind::MultiKillInView
            } else {
                StopKind::MultiKillTooLate
            };
            stops.push(Stop {
                kind,
                first: cur.first,
                at: t,
                level,
            });
            match kind {
                StopKind::MultiKillTooLate => totals.stopped_late += 1,
                _ => totals.stopped_view += 1,
            }
            // The level counts as known: no later `M` for it.
            cur.level = level;
            if first_m {
                cur.out = Out::Stopped;
            }
        } else if cur.out != Out::Stopped {
            let (kills, kill_at) = if first_m {
                (level, cur.first)
            } else {
                (level - cur.given, ct)
            };
            cur.level = level;
            cur.out = Out::Given;
            cur.given = level;
            totals.multi_kills += 1;
            totals.kills += u64::from(kills);
            events.push(Event::Multi {
                first: cur.first,
                at: t,
                level,
                kills,
                kill_at,
            });
        }
    }

    /// Each event that a later sample gives has a time that is not before this value: the
    /// first sample of a moment that can still give its first `M` (at most
    /// [`OverwatchRule::moment_within`] before the last sample), and the last sample with a
    /// level that a next sample can pair (at most [`OverwatchRule::moment_pair`] before it).
    pub(crate) fn complete_before(&self, rule: &OverwatchRule) -> Ticks {
        let Some(last) = self.last else {
            return Ticks(i64::MIN);
        };
        let mut before = last + Ticks(1);
        if let Some(m) = &self.moment {
            if m.out == Out::Open && last - m.first < rule.moment_within {
                before = before.min(m.first);
            }
            if m.cand.0 >= 2 && last - m.cand.1 < rule.moment_pair {
                before = before.min(m.cand.1);
            }
        }
        before
    }
}
