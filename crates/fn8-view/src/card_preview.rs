//! The hover preview controller of the clip cards (WP-MD3, `ui/src/lib/card_preview.ts`).
//!
//! When the pointer rests on a card for [`PREVIEW_DELAY_MS`], its picture plays the clip muted
//! from the start in a loop. Only 1 card plays at a time. Pure state machine: the caller passes
//! the current timestamp in milliseconds (`now_ms`) and whether previews are allowed (`Preview`
//! on, motion on, window focused).

use std::path::{Path, PathBuf};

/// The pointer rests this long on a card before its preview starts playing.
pub const PREVIEW_DELAY_MS: u64 = 400;

/// Pending card waiting for its hover delay to finish.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Waiting {
    key: PathBuf,
    ready_at_ms: u64,
}

/// Pure state machine tracking which single clip card is playing or waiting to play a hover
/// preview.
#[derive(Clone, Debug)]
pub struct CardPreview {
    current: Option<PathBuf>,
    waiting: Option<Waiting>,
    delay_ms: u64,
}

impl Default for CardPreview {
    fn default() -> Self {
        Self::new()
    }
}

impl CardPreview {
    /// Create a preview controller with [`PREVIEW_DELAY_MS`].
    pub const fn new() -> Self {
        Self::with_delay(PREVIEW_DELAY_MS)
    }

    /// Create a preview controller with a custom hover delay in milliseconds.
    pub const fn with_delay(delay_ms: u64) -> Self {
        Self {
            current: None,
            waiting: None,
            delay_ms,
        }
    }

    /// The clip path currently playing, or `None`.
    pub fn playing(&self) -> Option<&Path> {
        self.current.as_deref()
    }

    /// The timestamp in milliseconds when the waiting card becomes ready to play, or `None` if
    /// no hover timer is pending.
    pub fn pending_deadline_ms(&self) -> Option<u64> {
        self.waiting.as_ref().map(|w| w.ready_at_ms)
    }

    /// The pointer enters card `key` at `now_ms`. Its preview starts after the hover delay if the
    /// pointer stays and `allowed` is true both now and when the delay expires.
    pub fn enter(&mut self, key: PathBuf, now_ms: u64, allowed: bool) {
        self.waiting = None;
        if self.current.as_deref() == Some(key.as_path()) || !allowed {
            return;
        }
        self.waiting = Some(Waiting {
            key,
            ready_at_ms: now_ms.saturating_add(self.delay_ms),
        });
    }

    /// Advance the hover timer to `now_ms`. Returns `Some(self.playing())` if the playing card
    /// changed (the waiting card started), or `None` if nothing changed.
    pub fn tick(&mut self, now_ms: u64, allowed: bool) -> Option<Option<&Path>> {
        let ready = self
            .waiting
            .as_ref()
            .is_some_and(|w| now_ms >= w.ready_at_ms);
        if !ready {
            return None;
        }
        let waiting = self.waiting.take()?;
        if !allowed || self.current.as_deref() == Some(waiting.key.as_path()) {
            return None;
        }
        self.current = Some(waiting.key);
        Some(self.current.as_deref())
    }

    /// The pointer leaves card `key`, or its playback failed: cancels any wait or playback for
    /// `key`. Returns `true` when `playing()` changed to `None`.
    pub fn leave(&mut self, key: &Path) -> bool {
        if self
            .waiting
            .as_ref()
            .is_some_and(|w| w.key.as_path() == key)
        {
            self.waiting = None;
        }
        if self.current.as_deref() == Some(key) {
            self.current = None;
            return true;
        }
        false
    }

    /// Stop all waiting and playing previews (window lost focus, `Preview` or motion went off,
    /// or library closed). Returns `true` when a playing preview was stopped.
    pub fn stop(&mut self) -> bool {
        self.waiting = None;
        self.current.take().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Harness {
        now: u64,
        preview: CardPreview,
        played: Vec<Option<PathBuf>>,
    }

    impl Harness {
        fn new() -> Self {
            Self {
                now: 0,
                preview: CardPreview::new(),
                played: Vec::new(),
            }
        }

        fn enter(&mut self, key: &str, allowed: bool) {
            self.preview.enter(PathBuf::from(key), self.now, allowed);
        }

        fn advance(&mut self, ms: u64, allowed: bool) {
            self.now += ms;
            if let Some(next) = self.preview.tick(self.now, allowed) {
                self.played.push(next.map(Path::to_path_buf));
            }
        }

        fn leave(&mut self, key: &str) {
            if self.preview.leave(Path::new(key)) {
                self.played.push(None);
            }
        }

        fn stop(&mut self) {
            if self.preview.stop() {
                self.played.push(None);
            }
        }
    }

    #[test]
    fn the_preview_plays_only_after_the_pointer_rests_400_ms() {
        let mut h = Harness::new();
        assert_eq!(PREVIEW_DELAY_MS, 400);
        h.enter("a", true);
        h.advance(399, true);
        assert_eq!(h.preview.playing(), None);
        h.advance(1, true);
        assert_eq!(h.preview.playing(), Some(Path::new("a")));
        assert_eq!(h.played, vec![Some(PathBuf::from("a"))]);
    }

    #[test]
    fn a_leave_before_the_delay_cancels_the_preview() {
        let mut h = Harness::new();
        h.enter("a", true);
        h.advance(300, true);
        h.leave("a");
        assert_eq!(h.preview.pending_deadline_ms(), None);
        h.advance(1000, true);
        assert_eq!(h.preview.playing(), None);
        assert!(h.played.is_empty());
    }

    #[test]
    fn no_preview_when_not_allowed_at_enter_or_at_end_of_delay() {
        let mut h = Harness::new();
        h.enter("a", false);
        h.advance(500, false);
        assert_eq!(h.preview.playing(), None);
        h.enter("b", true);
        h.advance(500, false);
        assert_eq!(h.preview.playing(), None);
        assert!(h.played.is_empty());
    }

    #[test]
    fn leave_and_stop_end_a_preview_that_plays() {
        let mut h = Harness::new();
        h.enter("a", true);
        h.advance(400, true);
        h.leave("a");
        assert_eq!(h.preview.playing(), None);
        h.enter("b", true);
        h.advance(400, true);
        h.stop();
        assert_eq!(h.preview.playing(), None);
        assert_eq!(
            h.played,
            vec![
                Some(PathBuf::from("a")),
                None,
                Some(PathBuf::from("b")),
                None,
            ]
        );
    }

    #[test]
    fn stop_cancels_a_preview_that_waits() {
        let mut h = Harness::new();
        h.enter("a", true);
        h.stop();
        assert_eq!(h.preview.pending_deadline_ms(), None);
        h.advance(1000, true);
        assert_eq!(h.preview.playing(), None);
    }

    #[test]
    fn a_new_card_that_starts_stops_the_card_that_plays() {
        let mut h = Harness::new();
        h.enter("a", true);
        h.advance(400, true);
        // The pointer goes to card b without a leave event of card a (a scroll under the pointer).
        h.enter("b", true);
        assert_eq!(h.preview.playing(), Some(Path::new("a")));
        h.advance(400, true);
        assert_eq!(h.preview.playing(), Some(Path::new("b")));
        assert_eq!(
            h.played,
            vec![Some(PathBuf::from("a")), Some(PathBuf::from("b"))]
        );
    }

    #[test]
    fn only_the_last_card_that_the_pointer_enters_waits() {
        let mut h = Harness::new();
        h.enter("a", true);
        h.advance(200, true);
        h.enter("b", true);
        h.advance(200, true);
        assert_eq!(h.preview.pending_deadline_ms(), Some(600));
        assert_eq!(h.preview.playing(), None);
        h.advance(200, true);
        assert_eq!(h.preview.playing(), Some(Path::new("b")));
    }

    #[test]
    fn the_leave_of_another_card_does_not_stop_the_card_that_plays() {
        let mut h = Harness::new();
        h.enter("a", true);
        h.advance(400, true);
        h.leave("b");
        assert_eq!(h.preview.playing(), Some(Path::new("a")));
    }

    #[test]
    fn an_enter_of_the_card_that_plays_does_not_restart_it() {
        let mut h = Harness::new();
        h.enter("a", true);
        h.advance(400, true);
        h.enter("a", true);
        assert_eq!(h.preview.pending_deadline_ms(), None);
        h.advance(400, true);
        assert_eq!(h.played, vec![Some(PathBuf::from("a"))]);
    }

    #[test]
    fn custom_delay_sets_the_pending_deadline() {
        let mut preview = CardPreview::with_delay(150);
        preview.enter(PathBuf::from("a"), 1_000, true);
        assert_eq!(preview.pending_deadline_ms(), Some(1_150));
        assert_eq!(preview.tick(1_149, true), None);
        assert_eq!(preview.tick(1_150, true), Some(Some(Path::new("a"))));
        assert_eq!(preview.pending_deadline_ms(), None);
    }
}
