//! Steps 6 and 7 of the rule: track the rows of one side over the samples, and give an event for
//! each new row. A port of `track_events` (`rules.py`) of the prototype.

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
    /// The top and the last time of confirmed rows that left the tracker.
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
                let d = track.y - y;
                if !self.used[j] && fits(d) && best.is_none_or(|(_, bd)| d.abs() < bd) {
                    best = Some((j, d.abs()));
                }
            }
            match best {
                None => {
                    let known = self
                        .lost
                        .iter()
                        .any(|&(ly, lt)| at - lt <= rule.memory && fits(ly - y));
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
                lost.push((track.y, track.last));
            }
            keep
        });
        lost.retain(|&(_, lt)| at - lt <= rule.memory);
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
        assert_eq!(run(&[(0.0, rows), (0.5, rows), (1.0, rows)]), [0.0, 0.0]);
    }

    #[test]
    fn a_row_that_comes_back_within_the_memory_gives_no_second_event() {
        let row: &[i32] = &[38];
        let none: &[i32] = &[];
        let mut samples: Vec<(f64, &[i32])> = vec![(0.0, row), (0.5, row), (1.0, row)];
        // Not seen for 2 s (more than the grace of 1.5 s), back 1 row higher.
        samples.extend([(1.5, none), (2.0, none), (2.5, none), (3.0, none)]);
        let higher: &[i32] = &[11];
        samples.extend([(3.5, higher), (4.0, higher), (4.5, higher)]);
        assert_eq!(run(&samples), [0.0]);
    }
}
