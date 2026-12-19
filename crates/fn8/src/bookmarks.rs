//! The mark key (WP-MD6): the presses in memory, and their places in a saved clip.
//!
//! A press of the mark key stores its time and writes no file. A save (the save key, the long
//! key, an automatic highlight) takes the presses at its request, and the presses inside the
//! saved file become `ClipMeta::bookmarks`: milliseconds from the first video frame.

use std::collections::VecDeque;

use fn8_types::Ticks;

/// The most presses that the list keeps: the oldest goes first.
pub const MAX_PRESSES: usize = 64;

/// The presses of the mark key, oldest first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bookmarks {
    presses: VecDeque<Ticks>,
}

impl Bookmarks {
    /// Keeps the press at `time` (a QPC time). Drops each press that is more than `keep` (the
    /// longest ring: no clip can hold it) before `time`, and the oldest press over
    /// [`MAX_PRESSES`].
    pub fn push(&mut self, time: Ticks, keep: Ticks) {
        while self
            .presses
            .front()
            .is_some_and(|&first| (time - first).0 > keep.0)
        {
            self.presses.pop_front();
        }
        if self.presses.len() == MAX_PRESSES {
            self.presses.pop_front();
        }
        self.presses.push_back(time);
    }

    /// The presses now, oldest first: the copy that a save request takes.
    pub fn presses(&self) -> Vec<Ticks> {
        self.presses.iter().copied().collect()
    }
}

/// The places of `presses` in a clip whose first video frame is at `start` and that is
/// `duration` long: milliseconds from `start` of each press from `start` to `start +
/// duration` (both edges count), in time order, each place once.
pub fn offsets(presses: &[Ticks], start: Ticks, duration: Ticks) -> Vec<u32> {
    let end = start + duration;
    let mut places: Vec<u32> = presses
        .iter()
        .filter(|&&t| t.0 >= start.0 && t.0 <= end.0)
        .map(|&t| u32::try_from((t - start).as_millis()).unwrap_or(u32::MAX))
        .collect();
    places.sort_unstable();
    places.dedup();
    places
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(value: i64) -> Ticks {
        Ticks::from_millis(value)
    }

    #[test]
    fn the_list_keeps_the_last_64_presses() {
        let mut marks = Bookmarks::default();
        for i in 0..100 {
            marks.push(ms(i * 100), Ticks::from_secs(3600));
        }
        let kept = marks.presses();
        assert_eq!(kept.len(), MAX_PRESSES);
        assert_eq!(kept.first(), Some(&ms(36 * 100)));
        assert_eq!(kept.last(), Some(&ms(99 * 100)));
    }

    #[test]
    fn a_press_older_than_the_longest_ring_goes() {
        let ring = Ticks::from_secs(30);
        let mut marks = Bookmarks::default();
        marks.push(ms(1_000), ring);
        marks.push(ms(20_000), ring);
        // 31 s after the first press: it is 1 s older than the ring.
        marks.push(ms(32_000), ring);
        assert_eq!(marks.presses(), [ms(20_000), ms(32_000)]);
        // Exactly the ring length: the press stays.
        marks.push(ms(50_000), ring);
        assert_eq!(marks.presses(), [ms(20_000), ms(32_000), ms(50_000)]);
        // A longer ring (the long key) keeps older presses.
        let mut long = Bookmarks::default();
        long.push(ms(1_000), Ticks::from_secs(300));
        long.push(ms(200_000), Ticks::from_secs(300));
        assert_eq!(long.presses(), [ms(1_000), ms(200_000)]);
    }

    #[test]
    fn a_save_takes_the_presses_inside_its_window_with_the_edges() {
        // The clip: first frame at 100 s, 30 s long.
        let start = ms(100_000);
        let duration = ms(30_000);
        let presses = [
            ms(99_999),  // 1 ms before the start: outside
            ms(100_000), // the start edge
            ms(112_345), // inside
            ms(112_345), // the same press twice: one mark
            ms(130_000), // the end edge
            ms(130_001), // 1 ms after the end: outside
            ms(200_000), // after the clip
        ];
        assert_eq!(offsets(&presses, start, duration), [0, 12_345, 30_000]);
        // The order of the list does not matter.
        let mut shuffled = presses;
        shuffled.reverse();
        assert_eq!(offsets(&shuffled, start, duration), [0, 12_345, 30_000]);
        // No press inside: no mark.
        assert!(offsets(&[ms(1_000), ms(500_000)], start, duration).is_empty());
        assert!(offsets(&[], start, duration).is_empty());
    }
}
