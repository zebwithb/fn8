//! The keys that move the playhead to a mark of the timeline of the editor: N and Shift+N for
//! the highlights (`design/v2/spec.md` section 20.7), B and Shift+B for the presses of the mark
//! key (WP-MD6). The Rust form of `ui/src/lib/marks.ts`.

/// The time of the first mark after `playhead_ms` (`next` true) or of the last mark before it
/// (`next` false), or `None` when there is none (`stepMark`). A mark within 1 ms of the playhead
/// counts as the playhead itself, so a second press goes on to the next mark. `times` can be in
/// any order.
pub fn step_mark(times: &[f64], playhead_ms: f64, next: bool) -> Option<f64> {
    let mut sorted = times.to_vec();
    sorted.sort_by(f64::total_cmp);
    if next {
        sorted.into_iter().find(|ms| *ms > playhead_ms + 1.0)
    } else {
        sorted.into_iter().rev().find(|ms| *ms < playhead_ms - 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MARKS: [f64; 3] = [21_000.0, 8_500.0, 47_300.0];

    #[test]
    fn b_goes_to_the_next_mark_shift_b_to_the_previous_one() {
        assert_eq!(step_mark(&MARKS, 0.0, true), Some(8_500.0));
        assert_eq!(step_mark(&MARKS, 10_000.0, true), Some(21_000.0));
        assert_eq!(step_mark(&MARKS, 10_000.0, false), Some(8_500.0));
        assert_eq!(step_mark(&MARKS, 60_000.0, false), Some(47_300.0));
    }

    #[test]
    fn a_playhead_on_a_mark_goes_on_to_the_mark_after_or_before_it() {
        assert_eq!(step_mark(&MARKS, 21_000.0, true), Some(47_300.0));
        assert_eq!(step_mark(&MARKS, 21_000.0, false), Some(8_500.0));
        // The seek of the player can land a little off the mark.
        assert_eq!(step_mark(&MARKS, 21_000.6, true), Some(47_300.0));
        assert_eq!(step_mark(&MARKS, 20_999.4, false), Some(8_500.0));
    }

    #[test]
    fn past_the_last_or_before_the_first_mark_and_no_mark_give_nothing() {
        assert_eq!(step_mark(&MARKS, 47_300.0, true), None);
        assert_eq!(step_mark(&MARKS, 8_500.0, false), None);
        assert_eq!(step_mark(&[], 5_000.0, true), None);
        assert_eq!(step_mark(&[], 5_000.0, false), None);
    }
}
