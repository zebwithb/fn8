//! The update check state machine of the window (WP-UP2, WP-UP3, `ui/src/lib/update_check.ts`).
//!
//! Checks at startup, once an hour, and on each click of `Check` in Settings > App. A click
//! restarts the hourly schedule. Pure state machine: timestamps (`now_ms`) and check results
//! come in as arguments.

use fn8_ui::UpdateInfo;

/// How often the open window checks for updates: once an hour (milliseconds).
pub const UPDATE_CHECK_MS: u64 = 3_600_000;

/// The state of the last update check.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum CheckState {
    /// No check has run yet.
    #[default]
    Idle,
    /// A check is currently running.
    Checking,
    /// The check completed and fn8 is up to date.
    None,
    /// The check found a newer release.
    Ready,
    /// The check failed with an error message.
    Failed {
        /// Reason reported by `fn8-update.exe` or IPC.
        error: String,
    },
}

/// Request emitted by [`UpdateChecker`] asking the app to run `check_update(manual)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CheckTrigger {
    /// True only when triggered by a click on `Check` (always checks online).
    pub manual: bool,
}

/// Pure state machine for the update check schedule and single-flight coalescing.
///
/// Rules:
/// - Only one check runs at a time.
/// - During [`CheckState::Checking`], the previously known [`UpdateInfo`] stays intact.
/// - A manual click during a manual check starts no second check.
/// - A manual click during an automatic check queues one manual check to run as soon as the
///   automatic check finishes.
/// - Each [`UpdateChecker::start`] and [`UpdateChecker::check_now`] restarts the hourly timer.
#[derive(Clone, Debug, Default)]
pub struct UpdateChecker {
    state: CheckState,
    update: Option<UpdateInfo>,
    next_check_at_ms: Option<u64>,
    running_manual: Option<bool>,
    queued_manual: bool,
}

impl UpdateChecker {
    /// Create a new idle checker with no scheduled timer.
    pub const fn new() -> Self {
        Self {
            state: CheckState::Idle,
            update: None,
            next_check_at_ms: None,
            running_manual: None,
            queued_manual: false,
        }
    }

    /// Current check state.
    pub fn state(&self) -> &CheckState {
        &self.state
    }

    /// Latest known update, kept while a new check is running.
    pub fn update(&self) -> Option<&UpdateInfo> {
        self.update.as_ref()
    }

    /// Next hourly automatic check timestamp in milliseconds, or `None` when stopped.
    pub const fn next_check_at_ms(&self) -> Option<u64> {
        self.next_check_at_ms
    }

    /// True while a check is in flight.
    pub const fn is_running(&self) -> bool {
        self.running_manual.is_some()
    }

    /// Start the checker at `now_ms`: schedules the next hourly check and starts an automatic
    /// check if none is running.
    pub fn start(&mut self, now_ms: u64) -> Option<CheckTrigger> {
        self.restart_hour(now_ms);
        self.begin(false)
    }

    /// Stop the hourly check schedule.
    pub fn stop(&mut self) {
        self.next_check_at_ms = None;
    }

    /// Handle a click on `Check` at `now_ms`: restarts the hourly timer and triggers a manual
    /// check (or queues one behind a running automatic check).
    pub fn check_now(&mut self, now_ms: u64) -> Option<CheckTrigger> {
        self.restart_hour(now_ms);
        self.begin(true)
    }

    /// Advance the hourly timer to `now_ms`. Triggers an automatic check when the deadline is
    /// reached and no check is already running.
    pub fn tick(&mut self, now_ms: u64) -> Option<CheckTrigger> {
        let deadline = self.next_check_at_ms?;
        if now_ms < deadline {
            return None;
        }
        self.restart_hour(now_ms);
        self.begin(false)
    }

    /// Complete the running check with `result`. If a manual check was requested while an
    /// automatic check was in flight, returns the follow-up [`CheckTrigger`] immediately.
    pub fn finish(&mut self, result: Result<Option<UpdateInfo>, String>) -> Option<CheckTrigger> {
        self.running_manual.take()?;
        match result {
            Ok(Some(info)) => {
                self.update = Some(info);
                self.state = CheckState::Ready;
            }
            Ok(None) => {
                self.update = None;
                self.state = CheckState::None;
            }
            Err(error) => {
                self.update = None;
                self.state = CheckState::Failed { error };
            }
        }
        if self.queued_manual {
            self.queued_manual = false;
            return self.begin(true);
        }
        None
    }

    fn restart_hour(&mut self, now_ms: u64) {
        self.next_check_at_ms = Some(now_ms.saturating_add(UPDATE_CHECK_MS));
    }

    fn begin(&mut self, manual: bool) -> Option<CheckTrigger> {
        if let Some(current_manual) = self.running_manual {
            if manual && !current_manual {
                self.queued_manual = true;
            }
            return None;
        }
        self.running_manual = Some(manual);
        self.state = CheckState::Checking;
        Some(CheckTrigger { manual })
    }
}

/// The `Check` button of Settings > App.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CheckButton {
    /// `"Check"` or `"Checking"`.
    pub label: &'static str,
    /// True during a check or in a development build (`sha` is `None`).
    pub disabled: bool,
    /// Tooltip text of the button.
    pub tip: &'static str,
}

/// The `Check` button for the build commit (`None`: a development build) and the check state.
pub fn check_button(sha: Option<&str>, state: &CheckState) -> CheckButton {
    let checking = matches!(state, CheckState::Checking);
    CheckButton {
        label: if checking { "Checking" } else { "Check" },
        disabled: sha.is_none() || checking,
        tip: if sha.is_none() {
            "Only the installed fn8 updates."
        } else {
            "Look for a new version now."
        },
    }
}

/// Download progress of `Install` in the update bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DownloadState {
    /// Bytes downloaded so far.
    pub done_bytes: u64,
    /// Total bytes to download.
    pub total_bytes: u64,
}

#[cfg(test)]
mod tests {
    use crate::format::{NOTE_LINES, note_lines, version_text};

    use super::*;

    fn sample_update() -> UpdateInfo {
        UpdateInfo {
            version: "0.1.418".into(),
            sha: "9b1c2d3".into(),
            built_at: "2026-12-05T14:03:22Z".into(),
            notes: vec![
                "Merge WP-UP1: install folder, one shortcut, in-app update".into(),
                "Merge WP-D5: F8 app icon".into(),
                "Merge WP-A5: choose the microphone (input device)".into(),
                "Merge WP-Q2: measurement, 1080p60 inside 20 MB".into(),
                "Merge WP-X1: export engine and editor cuts".into(),
                "Merge WP-U2F: whole playhead drag, removable split".into(),
            ],
            package: None,
        }
    }

    #[test]
    fn update_notes_never_show_more_than_5_lines_and_keep_every_note_up_to_5() {
        for count in 1..=12 {
            let notes: Vec<String> = (0..count)
                .map(|i| format!("Merge WP-{i}: change {i}"))
                .collect();
            let lines = note_lines(&notes);
            assert!(lines.len() <= NOTE_LINES);
            if count <= NOTE_LINES {
                assert_eq!(lines, notes);
            } else {
                assert_eq!(
                    lines.last().unwrap(),
                    &format!("+{} more", count - (NOTE_LINES - 1))
                );
            }
        }
        assert_eq!(note_lines(&[]), vec!["No notes"]);
    }

    #[test]
    fn the_six_notes_of_the_sample_are_four_notes_and_plus_2_more() {
        let info = sample_update();
        let mut expected = info.notes[..4].to_vec();
        expected.push("+2 more".into());
        assert_eq!(note_lines(&info.notes), expected);
    }

    #[test]
    fn version_text_shows_the_commit_of_an_installed_build() {
        assert_eq!(
            version_text("0.1.412", Some("fc74e60")),
            "0.1.412 · fc74e60"
        );
        assert_eq!(version_text("0.1.0", None), "0.1.0");
    }

    #[test]
    fn each_state_checking_up_to_date_update_ready_failed() {
        let mut checker = UpdateChecker::new();
        let mut states = Vec::new();
        let info = sample_update();

        assert_eq!(checker.start(0), Some(CheckTrigger { manual: false }));
        states.push(checker.state().clone());
        assert_eq!(checker.finish(Ok(None)), None);
        states.push(checker.state().clone());

        assert_eq!(checker.check_now(10), Some(CheckTrigger { manual: true }));
        states.push(checker.state().clone());
        assert_eq!(checker.finish(Ok(Some(info.clone()))), None);
        states.push(checker.state().clone());
        assert_eq!(
            checker.update().map(|u| u.version.as_str()),
            Some("0.1.418")
        );

        assert_eq!(checker.check_now(20), Some(CheckTrigger { manual: true }));
        states.push(checker.state().clone());
        // During checking, the previous update stays available.
        assert_eq!(
            checker.update().map(|u| u.version.as_str()),
            Some("0.1.418")
        );
        assert_eq!(
            checker.finish(Err("no internet connection (refused)".into())),
            None
        );
        states.push(checker.state().clone());
        assert_eq!(checker.update(), None);

        assert_eq!(
            states,
            vec![
                CheckState::Checking,
                CheckState::None,
                CheckState::Checking,
                CheckState::Ready,
                CheckState::Checking,
                CheckState::Failed {
                    error: "no internet connection (refused)".into(),
                },
            ]
        );
    }

    #[test]
    fn checks_once_an_hour_and_a_click_restarts_the_hour() {
        assert_eq!(UPDATE_CHECK_MS, 3_600_000);
        let mut checker = UpdateChecker::new();
        let mut checks = 0;

        if checker.start(1_000).is_some() {
            checks += 1;
            checker.finish(Ok(None));
        }
        assert_eq!(checks, 1);
        assert_eq!(checker.next_check_at_ms(), Some(1_000 + UPDATE_CHECK_MS));

        // Click at 10 minutes restarts the hour.
        if checker.check_now(600_000).is_some() {
            checks += 1;
            checker.finish(Ok(None));
        }
        assert_eq!(checks, 2);
        assert_eq!(checker.next_check_at_ms(), Some(600_000 + UPDATE_CHECK_MS));

        // Old deadline does not fire.
        assert_eq!(checker.tick(1_000 + UPDATE_CHECK_MS), None);
        // New deadline fires.
        if checker.tick(600_000 + UPDATE_CHECK_MS).is_some() {
            checks += 1;
            checker.finish(Ok(None));
        }
        assert_eq!(checks, 3);

        checker.stop();
        assert_eq!(checker.next_check_at_ms(), None);
        assert_eq!(checker.tick(10 * UPDATE_CHECK_MS), None);
    }

    #[test]
    fn only_a_click_is_manual_start_and_hourly_are_not() {
        let mut checker = UpdateChecker::new();
        let mut manual = Vec::new();

        let first = checker.start(0).unwrap();
        manual.push(first.manual);
        checker.finish(Ok(None));

        let second = checker.tick(UPDATE_CHECK_MS).unwrap();
        manual.push(second.manual);
        checker.finish(Ok(None));

        let third = checker.tick(2 * UPDATE_CHECK_MS).unwrap();
        manual.push(third.manual);
        checker.finish(Ok(None));

        let click = checker.check_now(2 * UPDATE_CHECK_MS + 500).unwrap();
        manual.push(click.manual);
        checker.finish(Ok(None));

        assert_eq!(manual, vec![false, false, false, true]);
    }

    #[test]
    fn click_during_click_starts_no_second_check_and_during_auto_runs_after_it() {
        let mut checker = UpdateChecker::new();
        let mut manual = Vec::new();

        if let Some(t) = checker.check_now(0) {
            manual.push(t.manual);
        }
        // Second click while manual check is running does nothing.
        assert_eq!(checker.check_now(10), None);
        assert_eq!(checker.finish(Ok(None)), None);
        assert_eq!(manual, vec![true]);

        // Click during an automatic check queues one manual follow-up.
        if let Some(t) = checker.start(100) {
            manual.push(t.manual);
        }
        assert_eq!(checker.check_now(110), None);
        let follow_up = checker.finish(Ok(None)).unwrap();
        manual.push(follow_up.manual);
        assert_eq!(checker.finish(Ok(None)), None);
        assert_eq!(manual, vec![true, false, true]);
    }

    #[test]
    fn check_button_reads_checking_and_disables_during_check_or_dev_build() {
        assert_eq!(
            check_button(Some("fc74e60"), &CheckState::Idle),
            CheckButton {
                label: "Check",
                disabled: false,
                tip: "Look for a new version now.",
            }
        );
        assert_eq!(
            check_button(Some("fc74e60"), &CheckState::Checking),
            CheckButton {
                label: "Checking",
                disabled: true,
                tip: "Look for a new version now.",
            }
        );
        assert!(!check_button(Some("fc74e60"), &CheckState::None).disabled);
        assert_eq!(
            check_button(None, &CheckState::Idle),
            CheckButton {
                label: "Check",
                disabled: true,
                tip: "Only the installed fn8 updates.",
            }
        );
    }

    #[test]
    fn online_check_off_means_only_manual_trigger_sets_manual_true() {
        // The backend checks online only when `trigger.manual || config.updates.check_online`.
        let mut checker = UpdateChecker::new();
        let mut checks = 0;
        let mut online = 0;
        let check_online = false;

        let run = |trigger: CheckTrigger, checks: &mut u32, online: &mut u32| {
            *checks += 1;
            if trigger.manual || check_online {
                *online += 1;
                Ok(Some(sample_update()))
            } else {
                Ok(None)
            }
        };

        let t = checker.start(0).unwrap();
        let res = run(t, &mut checks, &mut online);
        checker.finish(res);
        for hour in 1..=3 {
            let t = checker.tick(hour * UPDATE_CHECK_MS).unwrap();
            let res = run(t, &mut checks, &mut online);
            checker.finish(res);
        }
        assert_eq!((checks, online), (4, 0));
        assert_eq!(checker.update(), None);

        let t = checker.check_now(3 * UPDATE_CHECK_MS + 100).unwrap();
        let res = run(t, &mut checks, &mut online);
        checker.finish(res);
        assert_eq!(online, 1);
        assert_eq!(
            checker.update().map(|u| u.version.as_str()),
            Some("0.1.418")
        );
    }

    #[test]
    fn hourly_tick_while_running_does_not_start_second_check() {
        let mut checker = UpdateChecker::new();
        assert_eq!(checker.start(0), Some(CheckTrigger { manual: false }));
        assert!(checker.is_running());
        assert_eq!(checker.tick(UPDATE_CHECK_MS), None);
        assert_eq!(checker.finish(Ok(None)), None);
        assert!(!checker.is_running());
    }

    #[test]
    fn finish_when_idle_is_a_noop() {
        let mut checker = UpdateChecker::new();
        assert_eq!(checker.finish(Ok(Some(sample_update()))), None);
        assert_eq!(checker.state(), &CheckState::Idle);
        assert_eq!(checker.update(), None);
    }

    #[test]
    fn download_state_defaults_to_zero() {
        let dl = DownloadState::default();
        assert_eq!((dl.done_bytes, dl.total_bytes), (0, 0));
    }
}
