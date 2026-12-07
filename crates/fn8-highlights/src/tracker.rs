//! Step 6 of the rule of round 3 (research document, section 30): track the own rows over the
//! samples, and give an event for each confirmed row. A port of `Tracker` of
//! `rules3.frozen.py`, with the confirm limit of the review (section 38, point 5; the Python
//! reference is `Tracker2(p, deadline=3.0)` of the review).

use fn8_types::Ticks;
use fn8_types::highlight::HighlightKind;

use crate::Highlight;
use crate::evidence::RowEvidence;
use crate::feed::{OwnRow, Side};
use crate::rule::KillFeedRule;

/// The numbers of one tracker: the rule, or the second set of numbers.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TrackRule {
    pub hold: u32,
    pub strong: u32,
    pub confirm_within: Option<Ticks>,
    pub plate_tolerance: f64,
    pub down: i32,
    pub grace: Ticks,
    pub life: Ticks,
}

impl TrackRule {
    /// The tracker of the rule (`strong` = [`KillFeedRule::strong_samples`]), or of the second
    /// set with its own count of strong samples.
    pub(crate) fn new(rule: &KillFeedRule, strong: u32) -> Self {
        TrackRule {
            hold: rule.hold,
            strong,
            confirm_within: rule.confirm_within,
            plate_tolerance: rule.plate_tolerance,
            down: rule.track_down,
            grace: rule.grace,
            life: rule.life,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Track {
    /// The top of the row in the last sample that saw it.
    y: i32,
    /// The plate boundary of the row, -1 if none was seen.
    plate: i32,
    side: Side,
    /// The time of the first sample that saw it: the time of its event.
    first: Ticks,
    /// The time of the last sample that saw it.
    last: Ticks,
    /// The count of the samples that saw it.
    seen: u32,
    /// The count of the strong samples.
    strong: u32,
    /// The row gave its event.
    confirmed: bool,
    /// The numbers of the samples of the row.
    evidence: RowEvidence,
    /// The smallest and the largest plate boundary.
    plates: Option<(i32, i32)>,
}

impl Track {
    fn add(&mut self, row: &OwnRow) {
        self.evidence.add(row);
        if row.plate >= 0 {
            let (lo, hi) = self.plates.unwrap_or((row.plate, row.plate));
            self.plates = Some((lo.min(row.plate), hi.max(row.plate)));
            self.evidence.plate_spread = (self.plates.map_or(0, |(lo, hi)| hi - lo)) as u32;
        }
    }
}

/// The own rows (kills and deaths) over the samples.
#[derive(Debug, Default)]
pub(crate) struct Tracker {
    tracks: Vec<Track>,
    /// The time of the sample before.
    previous: Option<Ticks>,
    free_track: Vec<bool>,
    free_row: Vec<bool>,
    pairs: Vec<(i32, i64, usize, usize)>,
    shown: Vec<i32>,
}

impl Tracker {
    /// `_can` of the prototype: the distance of a row from a track, if they can match.
    fn can(
        &self,
        rule: &TrackRule,
        track: &Track,
        row: &OwnRow,
        at: Ticks,
        exact: bool,
    ) -> Option<i32> {
        if track.side != row.side {
            return None;
        }
        if row.plate >= 0
            && track.plate >= 0
            && f64::from((track.plate - row.plate).abs()) > rule.plate_tolerance
        {
            return None; // another row: its plates meet at another x
        }
        let up = track.y - row.y;
        if exact && up.abs() > rule.down {
            return None;
        }
        if !exact && up <= rule.down {
            return None; // a row does not move down
        }
        let seen_last = self.previous.is_some_and(|p| track.last >= p);
        if !seen_last && at - track.first > rule.life {
            return None; // the row of this track left: a row after a gap is a new row
        }
        Some(up.abs())
    }

    /// Takes the own rows of one sample at time `at`. Adds each new event with the numbers of
    /// its row to `events`, and returns the count of the rows that ended with no event.
    pub(crate) fn step(
        &mut self,
        rule: &TrackRule,
        rows: &[OwnRow],
        at: Ticks,
        events: &mut Vec<(Highlight, RowEvidence)>,
    ) -> u64 {
        let previous = self.previous;
        self.shown.clear();
        self.shown.extend(
            self.tracks
                .iter()
                .filter(|t| previous.is_some_and(|p| t.last >= p))
                .map(|t| t.y),
        );
        self.free_row.clear();
        self.free_row.resize(rows.len(), true);
        self.free_track.clear();
        self.free_track.resize(self.tracks.len(), true);
        // 4 passes: confirmed rows at their place, confirmed rows that moved up, then the same
        // for rows that are not confirmed. In each pass the nearest pairs match first.
        for (confirmed, exact) in [(true, true), (true, false), (false, true), (false, false)] {
            let mut pairs = std::mem::take(&mut self.pairs);
            pairs.clear();
            for (j, track) in self.tracks.iter().enumerate() {
                if !self.free_track[j] || track.confirmed != confirmed {
                    continue;
                }
                for (i, row) in rows.iter().enumerate() {
                    if !self.free_row[i] {
                        continue;
                    }
                    if let Some(d) = self.can(rule, track, row, at, exact) {
                        pairs.push((d, -i64::from(track.seen), j, i));
                    }
                }
            }
            pairs.sort_unstable();
            for &(_, _, j, i) in &pairs {
                if !(self.free_track[j] && self.free_row[i]) {
                    continue;
                }
                self.free_track[j] = false;
                self.free_row[i] = false;
                let row = &rows[i];
                let track = &mut self.tracks[j];
                track.y = row.y;
                track.last = at;
                if row.plate >= 0 {
                    track.plate = row.plate;
                }
                track.seen += 1;
                track.strong += u32::from(row.strong);
                track.add(row);
                let in_time = rule.confirm_within.is_none_or(|d| at - track.first <= d);
                if !track.confirmed
                    && track.seen >= rule.hold
                    && track.strong >= rule.strong
                    && in_time
                {
                    track.confirmed = true;
                    let kind = match track.side {
                        Side::Kill => HighlightKind::Kill,
                        Side::Death => HighlightKind::Death,
                    };
                    events.push((
                        Highlight {
                            kind,
                            at: track.first,
                        },
                        track.evidence,
                    ));
                }
            }
            self.pairs = pairs;
        }
        for (i, row) in rows.iter().enumerate() {
            if !self.free_row[i] || self.shown.iter().any(|&ys| row.y < ys - rule.down) {
                continue; // a new row comes only below the rows that show
            }
            let mut track = Track {
                y: row.y,
                plate: row.plate,
                side: row.side,
                first: at,
                last: at,
                seen: 1,
                strong: u32::from(row.strong),
                confirmed: false,
                evidence: RowEvidence::default(),
                plates: None,
            };
            track.add(row);
            self.tracks.push(track);
        }
        let mut ended = 0;
        self.tracks.retain(|t| {
            let keep = at - t.last <= rule.grace || (t.confirmed && at - t.first <= rule.life);
            ended += u64::from(!keep && !t.confirmed);
            keep
        });
        self.previous = Some(at);
        ended
    }

    /// The first time of the rows that can still give an event, if any: rows that are not
    /// confirmed and that a later sample can still confirm within the confirm limit.
    pub(crate) fn pending_since(&self, rule: &TrackRule) -> Option<Ticks> {
        let last = self.previous?;
        self.tracks
            .iter()
            .filter(|t| !t.confirmed && rule.confirm_within.is_none_or(|d| last - t.first < d))
            .map(|t| t.first)
            .min()
    }

    /// Forgets each row.
    pub(crate) fn reset(&mut self) {
        self.tracks.clear();
        self.previous = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(y: i32, plate: i32, side: Side, strong: bool) -> OwnRow {
        OwnRow {
            y,
            plate,
            side,
            strong,
            score: 0.5,
            arrow: if strong { 0.9 } else { 0.0 },
            ally: 100.0,
            enemy: -100.0,
        }
    }

    fn run(samples: &[(f64, Vec<OwnRow>)]) -> Vec<f64> {
        let rule = TrackRule::new(&KillFeedRule::default(), 2);
        let mut tracker = Tracker::default();
        let mut events = Vec::new();
        for (t, rows) in samples {
            let at = Ticks((t * Ticks::PER_SECOND as f64).round() as i64);
            tracker.step(&rule, rows, at, &mut events);
        }
        events.iter().map(|(h, _)| h.at.as_secs_f64()).collect()
    }

    #[test]
    fn a_row_gives_one_event_at_the_time_of_its_first_sample() {
        let samples: Vec<(f64, Vec<OwnRow>)> = (0..10)
            .map(|i| {
                (
                    1.0 + 0.5 * f64::from(i),
                    vec![row(38, 250, Side::Kill, true)],
                )
            })
            .collect();
        assert_eq!(run(&samples), [1.0]);
    }

    #[test]
    fn a_confirmed_row_stays_until_its_life_ends() {
        // Seen from 0.0 to 1.5 s, gone for 2.0 s, then back 1 row higher with the same plate
        // boundary before its first sample + 5.0 s: the same row.
        let mut samples: Vec<(f64, Vec<OwnRow>)> = (0..4)
            .map(|i| (0.5 * f64::from(i), vec![row(38, 250, Side::Kill, true)]))
            .collect();
        samples.extend((4..8).map(|i| (0.5 * f64::from(i), Vec::new())));
        samples.extend((8..12).map(|i| (0.5 * f64::from(i), vec![row(11, 250, Side::Kill, true)])));
        assert_eq!(run(&samples), [0.0]);
    }
}
