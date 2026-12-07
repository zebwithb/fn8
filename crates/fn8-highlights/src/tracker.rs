//! Steps 6 and 7 of the rule: track the rows of one side over the samples, and give an event for
//! each new row. A port of `track_events` (`rules2.py` of round 2, with `life` and `gap`).

use fn8_types::Ticks;

use crate::rule::KillFeedRule;

#[derive(Clone, Copy, Debug)]
struct Track {
    /// The top of the row in the last sample that saw it.
    y: i32,
    /// The time of the last sample that saw it.
    last: Ticks,
    /// The row gave its event, or it is a row that came back (it gives no event).
    confirmed: bool,
    /// The time of the first sample that saw it: the time of its event.
    first: Ticks,
    /// The count of the samples that saw it.
    seen: u32,
}

/// The rows of one side (kills or deaths) over the samples.
#[derive(Debug, Default)]
pub(crate) struct RowTracker {
    tracks: Vec<Track>,
    /// The top of confirmed rows that left the tracker, and the last time at which a row that
    /// comes back is the same row (the first sample of the row + [`KillFeedRule::life`]).
    lost: Vec<(i32, Ticks)>,
    used: Vec<bool>,
}

impl RowTracker {
    /// Takes the row tops of one sample at time `at`, and adds the time of each new event to
    /// `events`.
    pub(crate) fn step(
        &mut self,
        rule: &KillFeedRule,
        rows: &mut [i32],
        at: Ticks,
        events: &mut Vec<Ticks>,
    ) {
        rows.sort_unstable();
        self.used.clear();
        self.used.resize(self.tracks.len(), false);
        let fits = |d: i32| -rule.track_down <= d && d <= rule.track_up;
        for &y in rows.iter() {
            let mut best: Option<(usize, i32)> = None;
            for (j, track) in self.tracks.iter().enumerate() {
                if self.used[j] || (at - track.last > rule.gap && at - track.first > rule.life) {
                    // Used, or the row of this track ended its life: a row after a gap is new.
                    continue;
                }
                let d = track.y - y;
                if fits(d) && best.is_none_or(|(_, bd)| d.abs() < bd) {
                    best = Some((j, d.abs()));
                }
            }
            match best {
                None => {
                    let known = self
                        .lost
                        .iter()
                        .any(|&(ly, until)| at <= until && fits(ly - y));
                    self.tracks.push(Track {
                        y,
                        last: at,
                        confirmed: known,
                        first: at,
                        seen: 1,
                    });
                    self.used.push(true);
                }
                Some((j, _)) => {
                    let track = &mut self.tracks[j];
                    track.y = y;
                    track.last = at;
                    track.seen += 1;
                    self.used[j] = true;
                    if !track.confirmed && track.seen >= rule.hold {
                        track.confirmed = true;
                        events.push(track.first);
                    }
                }
            }
        }
        let mut j = 0;
        let used = &self.used;
        let lost = &mut self.lost;
        self.tracks.retain(|track| {
            let keep = used[j] || at - track.last <= rule.grace;
            j += 1;
            if !keep && track.confirmed {
                lost.push((track.y, track.first + rule.life));
            }
            keep
        });
        lost.retain(|&(_, until)| at <= until);
    }

    /// The first time of the rows that can still give an event, if any.
    pub(crate) fn pending_since(&self) -> Option<Ticks> {
        self.tracks
            .iter()
            .filter(|t| !t.confirmed)
            .map(|t| t.first)
            .min()
    }

    /// Forgets each row.
    pub(crate) fn reset(&mut self) {
        self.tracks.clear();
        self.lost.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(samples: &[(f64, &[i32])]) -> Vec<f64> {
        let rule = KillFeedRule::default();
        let mut tracker = RowTracker::default();
        let mut events = Vec::new();
        for &(t, rows) in samples {
            let at = Ticks((t * Ticks::PER_SECOND as f64).round() as i64);
            tracker.step(&rule, &mut rows.to_vec(), at, &mut events);
        }
        events.iter().map(|e| e.as_secs_f64()).collect()
    }

    #[test]
    fn a_row_gives_one_event_at_the_time_of_its_first_sample() {
        let rows: &[i32] = &[38];
        let samples: Vec<(f64, &[i32])> =
            (0..10).map(|i| (1.0 + 0.5 * f64::from(i), rows)).collect();
        assert_eq!(run(&samples), [1.0]);
    }

    #[test]
    fn two_new_rows_in_one_sample_give_two_events() {
        let rows: &[i32] = &[38, 65];
        let samples: Vec<(f64, &[i32])> = (0..KillFeedRule::default().hold)
            .map(|i| (0.5 * f64::from(i), rows))
            .collect();
        assert_eq!(run(&samples), [0.0, 0.0]);
    }

    #[test]
    fn a_row_that_comes_back_within_its_life_gives_no_second_event() {
        let row: &[i32] = &[38];
        let none: &[i32] = &[];
        let higher: &[i32] = &[11];
        // Seen from 0.0 to 1.5 s, then not seen for 2.5 s (more than the grace of 1.5 s).
        let seen: Vec<(f64, &[i32])> = vec![(0.0, row), (0.5, row), (1.0, row), (1.5, row)];
        let mut samples = seen.clone();
        samples.extend([
            (2.0, none),
            (2.5, none),
            (3.0, none),
            (3.5, none),
            (4.0, none),
        ]);
        // Back 1 row higher at 4.5 s, before the first sample + the life of 5.0 s.
        samples.extend([(4.5, higher), (5.0, higher), (5.5, higher), (6.0, higher)]);
        assert_eq!(run(&samples), [0.0]);
        // Back at the first sample + 5.5 s: a new row.
        let mut samples = seen;
        samples.extend((4..11).map(|i| (0.5 * f64::from(i), none)));
        samples.extend([(5.5, higher), (6.0, higher), (6.5, higher), (7.0, higher)]);
        assert_eq!(run(&samples), [0.0, 5.5]);
    }
}
