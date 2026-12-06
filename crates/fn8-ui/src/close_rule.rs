//! What a close of the window does while exports run or wait. The owner (2026-12-06, answer
//! `1`): "the window hides, the queue finishes, then the app exits". No question to the user.
//! With an empty queue a close exits at once, as before. An exit from the system (or an update
//! that installs) still cancels the jobs ([`crate::ExportQueue::shutdown`]).
//!
//! A second start of `fn8-ui.exe` while the window is hidden shows the window again
//! ([`crate::focus_running_window`]); the window then gets the focus, and the app stays open
//! when the last job ends.

use std::sync::atomic::{AtomicBool, Ordering};

/// What the window does with a close request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseAction {
    /// Close the window: the app exits, as with no exports.
    Exit,
    /// Hide the window and keep the app running until the last job ends.
    Hide,
}

/// The close rule of the main window: the state between a hidden close and the end of the
/// queue. The window thread and the export worker share it.
#[derive(Debug, Default)]
pub struct CloseRule {
    /// True while the window is hidden because of a close with unfinished jobs.
    hidden: AtomicBool,
}

impl CloseRule {
    /// The user closes the window. `unfinished`: a job runs or waits.
    pub fn on_close(&self, unfinished: bool) -> CloseAction {
        if unfinished {
            self.hidden.store(true, Ordering::SeqCst);
            CloseAction::Hide
        } else {
            CloseAction::Exit
        }
    }

    /// The window has the focus again: it shows, so the end of the queue does not exit.
    pub fn on_focus(&self) {
        self.hidden.store(false, Ordering::SeqCst);
    }

    /// The queue changed. True when the app must exit now: the window hid for the exports,
    /// it did not show again, and no job runs or waits.
    pub fn on_queue_change(&self, unfinished: bool) -> bool {
        !unfinished && self.hidden.swap(false, Ordering::SeqCst)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_close_with_no_jobs_exits_at_once() {
        let rule = CloseRule::default();
        assert_eq!(rule.on_close(false), CloseAction::Exit);
        assert!(!rule.on_queue_change(false), "no hidden window waits");
    }

    #[test]
    fn a_close_with_jobs_hides_and_the_app_exits_after_the_last_job() {
        let rule = CloseRule::default();
        assert_eq!(rule.on_close(true), CloseAction::Hide);
        // A progress event and the end of one of 2 jobs: the app stays.
        assert!(!rule.on_queue_change(true));
        assert!(!rule.on_queue_change(true));
        // The last job ends: exit, once.
        assert!(rule.on_queue_change(false));
        assert!(!rule.on_queue_change(false));
    }

    #[test]
    fn a_window_that_shows_again_stays_open_after_the_last_job() {
        let rule = CloseRule::default();
        assert_eq!(rule.on_close(true), CloseAction::Hide);
        rule.on_focus();
        assert!(!rule.on_queue_change(false));
        // A later close with jobs hides again.
        assert_eq!(rule.on_close(true), CloseAction::Hide);
        assert!(rule.on_queue_change(false));
    }
}
