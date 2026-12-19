//! The rows `Last F8` and `Logs` of Settings > App (`design/v2/spec.md` section 19,
//! `ui/src/lib/logs.ts`).

use fn8_types::ipc::{PressResult, Status};
use fn8_ui::log_export::Stamp;
use fn8_ui::{LogExport, LogExportError};

use crate::format::{date_text, file_name};

/// A path of this many characters or fewer shows whole (spec section 19.4).
pub const PATH_LIMIT: usize = 48;
/// Characters kept at the start of a longer path (the other 32 stay at the end).
const PATH_HEAD: usize = 15;

/// The log folder as the row shows it: whole up to 48 characters, else its first 15, `…` and its
/// last 32.
pub fn short_path(path: &str) -> String {
    let chars: Vec<char> = path.chars().collect();
    if chars.len() <= PATH_LIMIT {
        return path.to_owned();
    }
    let tail = PATH_LIMIT - PATH_HEAD - 1;
    let head: String = chars[..PATH_HEAD].iter().collect();
    let end: String = chars[chars.len() - tail..].iter().collect();
    format!("{head}…{end}")
}

/// The size of the zip: below 1 MB in whole kB (at least `"1 kB"`), from 1 MB in MB with 1
/// decimal. 1 kB = 1,000 bytes.
pub fn zip_size(bytes: u64) -> String {
    let kb = ((bytes + 500) / 1_000).max(1);
    if kb < 1_000 {
        format!("{kb} kB")
    } else {
        format!("{:.1} MB", bytes as f64 / 1_000_000.0)
    }
}

/// The data of the snackbar: the file name, a middle dot, the size.
pub fn zip_text(made: &LogExport) -> String {
    format!(
        "{} · {}",
        file_name(&made.path.to_string_lossy()),
        zip_size(made.bytes)
    )
}

/// The title of the button `Folder` of the snackbar.
pub const FOLDER_TITLE: &str = "Show the zip in Downloads";

/// The tooltip of the row `Logs`: the privacy rule. Visible text does not say it.
pub const LOGS_TIP: &str =
    "fn8 replaces your user name and PC name in the zip, but game and app names stay.";

/// The info bar below the row `Logs` after a failed export (spec section 19.6).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogFailure {
    /// Short title (`"Disk full"`, `"No access"`, or `"Export failed"`).
    pub title: &'static str,
    /// Tooltip text explaining the failure.
    pub tip: String,
}

/// The info bar for a [`LogExportError`] returned by `export_logs`.
pub fn log_failure(err: &LogExportError) -> LogFailure {
    match err {
        LogExportError::DiskFull => LogFailure {
            title: "Disk full",
            tip: "The disk of the Downloads folder is full, so make room and try again.".into(),
        },
        LogExportError::NoAccess => LogFailure {
            title: "No access",
            tip: "fn8 cannot write to the Downloads folder, so check that the folder exists."
                .into(),
        },
        LogExportError::Other { message } => log_failure_message(message.clone()),
    }
}

/// The info bar for any non-structured export failure (for example an IPC error).
pub fn log_failure_message(message: impl Into<String>) -> LogFailure {
    LogFailure {
        title: "Export failed",
        tip: message.into(),
    }
}

/// The states of the row `Last F8` (`data-press`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PressState {
    /// No press since the recorder started.
    None,
    /// Save is currently in progress.
    Saving,
    /// Clip saved successfully.
    Saved,
    /// Buffer was off when the key was pressed.
    BufferOff,
    /// Save failed with an error.
    SaveFailed,
    /// Buffer had no frames yet.
    NoFrames,
    /// Drive had too little free space.
    DiskFull,
    /// Key test captured the press.
    Test,
    /// Recorder process is not running.
    NotRunning,
    /// Result kind from a newer recorder version.
    Other,
}

impl PressState {
    /// The kebab-case state name matching `data-press` in the Svelte UI.
    pub const fn attr(self) -> &'static str {
        match self {
            PressState::None => "none",
            PressState::Saving => "saving",
            PressState::Saved => "saved",
            PressState::BufferOff => "buffer-off",
            PressState::SaveFailed => "save-failed",
            PressState::NoFrames => "no-frames",
            PressState::DiskFull => "disk-full",
            PressState::Test => "test",
            PressState::NotRunning => "not-running",
            PressState::Other => "other",
        }
    }
}

/// The mark shown beside the `Last F8` result.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PressMark {
    /// Positive checkmark (`ok`).
    Ok,
    /// Failure cross (`fail`).
    Fail,
    /// In-progress spinner/wait mark (`wait`).
    Wait,
    /// Informational mark (`info`).
    Info,
}

/// What the row `Last F8` shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PressView {
    /// State of the row.
    pub state: PressState,
    /// Optional status mark.
    pub mark: Option<PressMark>,
    /// UI result label, or `None` for [`PressState::Other`].
    pub word: Option<&'static str>,
    /// Recorder result text shown as data for [`PressState::Other`].
    pub data: Option<String>,
    /// Local time of the press (`"21:28:41"` or `"Sun 6 Dec · 21:28:41"`), or `None`.
    pub time: Option<String>,
    /// Tooltip explanation.
    pub tip: String,
}

const NO_PRESS_TIP: &str = "fn8 saw no press since it started, and it cannot see the key if the game runs as administrator.";
const NOT_RUNNING_TIP: &str = "The recorder is not running, so fn8 cannot see the key.";

/// The local time of a press with seconds, 24 hours: `"21:28:41"`. A press of a different day
/// puts the date first: `"Sun 6 Dec · 21:28:41"`.
pub fn press_time(at_ms: u64, now_ms: i64, offset_min: i32) -> String {
    let at_s = (at_ms / 1000) as i64;
    let at = Stamp::from_unix(at_s, offset_min);
    let now = Stamp::from_unix(now_ms.div_euclid(1000), offset_min);
    let time = format!("{:02}:{:02}:{:02}", at.hour, at.minute, at.second);
    let same_day = at.year == now.year && at.month == now.month && at.day == now.day;
    if same_day {
        time
    } else {
        format!("{} · {time}", date_text(at_ms as i64, now_ms, offset_min))
    }
}

/// The row `Last F8` for the recorder status: `None` means the recorder is not running.
pub fn press_view(status: Option<&Status>, now_ms: i64, offset_min: i32) -> PressView {
    let Some(status) = status else {
        return PressView {
            state: PressState::NotRunning,
            mark: None,
            word: Some("Not running"),
            data: None,
            time: None,
            tip: NOT_RUNNING_TIP.into(),
        };
    };
    let Some(press) = &status.last_press else {
        return PressView {
            state: PressState::None,
            mark: None,
            word: Some("None"),
            data: None,
            time: None,
            tip: NO_PRESS_TIP.into(),
        };
    };
    let time = Some(press_time(press.at_ms, now_ms, offset_min));
    let (state, mark, word, tip) = match &press.result {
        PressResult::Saving => (
            PressState::Saving,
            PressMark::Wait,
            "Saving",
            "fn8 saw the key and writes the clip now.",
        ),
        PressResult::Saved { .. } => (
            PressState::Saved,
            PressMark::Ok,
            "Saved",
            "fn8 saw the key and saved a clip.",
        ),
        PressResult::BufferOff => (
            PressState::BufferOff,
            PressMark::Fail,
            "Buffer off",
            "fn8 saw the key, but the buffer was off, so there was nothing to save.",
        ),
        PressResult::SaveFailed { .. } => (
            PressState::SaveFailed,
            PressMark::Fail,
            "Save failed",
            "fn8 saw the key, but it could not write the clip, and the logs have the reason.",
        ),
        PressResult::NoFrames => (
            PressState::NoFrames,
            PressMark::Fail,
            "No frames",
            "fn8 saw the key, but the buffer had no frames, so set the game to borderless mode.",
        ),
        PressResult::DiskFull { .. } => (
            PressState::DiskFull,
            PressMark::Fail,
            "Disk full",
            "fn8 saw the key, but the disk had no room, so free some space.",
        ),
        PressResult::Test => (
            PressState::Test,
            PressMark::Info,
            "Test",
            "fn8 saw the key during the key test, so it saved no clip.",
        ),
    };
    PressView {
        state,
        mark: Some(mark),
        word: Some(word),
        data: None,
        time,
        tip: tip.into(),
    }
}

/// Fallback [`PressView`] for a `PressResult` kind sent by a newer recorder version.
pub fn press_view_unknown(kind: &str, at_ms: u64, now_ms: i64, offset_min: i32) -> PressView {
    let text = kind.replace('_', " ");
    PressView {
        state: PressState::Other,
        mark: Some(PressMark::Info),
        word: None,
        data: Some(text.clone()),
        time: Some(press_time(at_ms, now_ms, offset_min)),
        tip: text,
    }
}

/// The state of the row `Logs` for the screen.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LogExportView {
    /// True from the click to the reply of `export_logs`: the button reads `Exporting`.
    pub running: bool,
    /// The info bar of the last failed export, or `None`.
    pub failure: Option<LogFailure>,
}

/// Pure single-flight controller for `Export` and `Retry` in Settings > App > `Logs`.
///
/// One export runs at a time; a second click while an export runs is ignored (spec section 19.4
/// rule 1). Starting an export clears any previous failure info bar.
#[derive(Clone, Debug, Default)]
pub struct LogExporter {
    view: LogExportView,
}

impl LogExporter {
    /// Create an idle exporter.
    pub const fn new() -> Self {
        Self {
            view: LogExportView {
                running: false,
                failure: None,
            },
        }
    }

    /// Current view state of the row.
    pub fn view(&self) -> &LogExportView {
        &self.view
    }

    /// True while a log export is currently running.
    pub const fn running(&self) -> bool {
        self.view.running
    }

    /// Begin an export. Returns `true` if started (caller should invoke `export_logs`), or
    /// `false` if an export is already running.
    pub fn start(&mut self) -> bool {
        if self.view.running {
            return false;
        }
        self.view = LogExportView {
            running: true,
            failure: None,
        };
        true
    }

    /// Finish a running export successfully.
    pub fn finish_ok(&mut self) {
        self.view = LogExportView {
            running: false,
            failure: None,
        };
    }

    /// Finish a running export with a structured [`LogExportError`].
    pub fn finish_err(&mut self, err: &LogExportError) {
        self.view = LogExportView {
            running: false,
            failure: Some(log_failure(err)),
        };
    }

    /// Finish a running export with an unstructured error message.
    pub fn finish_message_err(&mut self, message: impl Into<String>) {
        self.view = LogExportView {
            running: false,
            failure: Some(log_failure_message(message)),
        };
    }

    /// Clear the failure info bar when the user switches to a different section.
    pub fn dismiss(&mut self) {
        self.view.failure = None;
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use fn8_types::ipc::KeyPress;

    use super::*;

    fn utc_ms(year: i64, month: u32, day: u32, hour: u32, minute: u32, second: u32) -> i64 {
        Stamp {
            year,
            month,
            day,
            hour,
            minute,
            second,
        }
        .to_unix()
            * 1000
    }

    fn with_result(result: PressResult) -> Status {
        Status {
            last_press: Some(KeyPress {
                key: "F8".into(),
                at_ms: utc_ms(2026, 12, 4, 21, 28, 41) as u64,
                buffer_on: true,
                result,
            }),
            ..Status::default()
        }
    }

    fn now_ms() -> i64 {
        utc_ms(2026, 12, 4, 22, 0, 0)
    }

    #[test]
    fn press_result_saving() {
        assert_eq!(
            press_view(Some(&with_result(PressResult::Saving)), now_ms(), 0),
            PressView {
                state: PressState::Saving,
                mark: Some(PressMark::Wait),
                word: Some("Saving"),
                data: None,
                time: Some("21:28:41".into()),
                tip: "fn8 saw the key and writes the clip now.".into(),
            }
        );
    }

    #[test]
    fn press_result_saved() {
        let status = with_result(PressResult::Saved {
            path: PathBuf::from(r"C:\Users\Sam\Videos\fn8\Valorant\a.mp4"),
            bytes: 18_420_000,
        });
        assert_eq!(
            press_view(Some(&status), now_ms(), 0),
            PressView {
                state: PressState::Saved,
                mark: Some(PressMark::Ok),
                word: Some("Saved"),
                data: None,
                time: Some("21:28:41".into()),
                tip: "fn8 saw the key and saved a clip.".into(),
            }
        );
    }

    #[test]
    fn press_result_buffer_off() {
        assert_eq!(
            press_view(Some(&with_result(PressResult::BufferOff)), now_ms(), 0),
            PressView {
                state: PressState::BufferOff,
                mark: Some(PressMark::Fail),
                word: Some("Buffer off"),
                data: None,
                time: Some("21:28:41".into()),
                tip: "fn8 saw the key, but the buffer was off, so there was nothing to save."
                    .into(),
            }
        );
    }

    #[test]
    fn press_result_save_failed() {
        let status = with_result(PressResult::SaveFailed {
            reason: "Disk full".into(),
        });
        assert_eq!(
            press_view(Some(&status), now_ms(), 0),
            PressView {
                state: PressState::SaveFailed,
                mark: Some(PressMark::Fail),
                word: Some("Save failed"),
                data: None,
                time: Some("21:28:41".into()),
                tip: "fn8 saw the key, but it could not write the clip, and the logs have the reason.".into(),
            }
        );
    }

    #[test]
    fn press_result_no_frames() {
        assert_eq!(
            press_view(Some(&with_result(PressResult::NoFrames)), now_ms(), 0),
            PressView {
                state: PressState::NoFrames,
                mark: Some(PressMark::Fail),
                word: Some("No frames"),
                data: None,
                time: Some("21:28:41".into()),
                tip: "fn8 saw the key, but the buffer had no frames, so set the game to borderless mode.".into(),
            }
        );
    }

    #[test]
    fn press_result_disk_full() {
        let status = with_result(PressResult::DiskFull {
            free_bytes: 412_000_000,
        });
        assert_eq!(
            press_view(Some(&status), now_ms(), 0),
            PressView {
                state: PressState::DiskFull,
                mark: Some(PressMark::Fail),
                word: Some("Disk full"),
                data: None,
                time: Some("21:28:41".into()),
                tip: "fn8 saw the key, but the disk had no room, so free some space.".into(),
            }
        );
    }

    #[test]
    fn press_result_test() {
        assert_eq!(
            press_view(Some(&with_result(PressResult::Test)), now_ms(), 0),
            PressView {
                state: PressState::Test,
                mark: Some(PressMark::Info),
                word: Some("Test"),
                data: None,
                time: Some("21:28:41".into()),
                tip: "fn8 saw the key during the key test, so it saved no clip.".into(),
            }
        );
    }

    #[test]
    fn no_press_older_recorder_and_no_recorder_show_no_time() {
        let none = PressView {
            state: PressState::None,
            mark: None,
            word: Some("None"),
            data: None,
            time: None,
            tip: "fn8 saw no press since it started, and it cannot see the key if the game runs as administrator.".into(),
        };
        assert_eq!(press_view(Some(&Status::default()), now_ms(), 0), none);
        assert_eq!(
            press_view(None, now_ms(), 0),
            PressView {
                state: PressState::NotRunning,
                mark: None,
                word: Some("Not running"),
                data: None,
                time: None,
                tip: "The recorder is not running, so fn8 cannot see the key.".into(),
            }
        );
    }

    #[test]
    fn a_result_of_a_newer_recorder_shows_info_mark_and_text_as_data() {
        let press = utc_ms(2026, 12, 4, 21, 28, 41) as u64;
        let view = press_view_unknown("too_short", press, now_ms(), 0);
        assert_eq!(view.state, PressState::Other);
        assert_eq!(view.mark, Some(PressMark::Info));
        assert_eq!(view.word, None);
        assert_eq!(view.data.as_deref(), Some("too short"));
        assert_eq!(view.time.as_deref(), Some("21:28:41"));
    }

    #[test]
    fn press_time_is_24_hour_local_with_date_first_on_different_day() {
        let now = now_ms();
        assert_eq!(
            press_time(utc_ms(2026, 12, 4, 21, 28, 41) as u64, now, 0),
            "21:28:41"
        );
        assert_eq!(
            press_time(utc_ms(2026, 12, 4, 7, 5, 9) as u64, now, 0),
            "07:05:09"
        );
        assert_eq!(
            press_time(utc_ms(2026, 12, 6, 21, 28, 41) as u64, now, 0),
            "Sun 6 Dec · 21:28:41"
        );
        // Midnight is the border of the day, in local time.
        assert_eq!(
            press_time(utc_ms(2026, 12, 3, 23, 59, 59) as u64, now, 0),
            "Thu 3 Dec · 23:59:59"
        );
        assert_eq!(
            press_time(utc_ms(2026, 12, 4, 0, 0, 0) as u64, now, 0),
            "00:00:00"
        );
    }

    #[test]
    fn path_of_48_chars_shows_whole_and_longer_keeps_first_15_and_last_32() {
        let default_folder = r"C:\Users\Sam\AppData\Local\fn8\logs";
        let default48 = format!("{default_folder}{}", "x".repeat(48 - default_folder.len()));
        assert_eq!(short_path(&default48), default48);
        assert_eq!(short_path(default_folder), default_folder);
        let long = r"E:\Shared PCs\Living room\Sam\AppData\Local\fn8\logs";
        let shortened = short_path(long);
        assert_eq!(
            shortened,
            r"E:\Shared PCs\L… room\Sam\AppData\Local\fn8\logs"
        );
        assert_eq!(shortened.chars().count(), 48);
    }

    #[test]
    fn zip_size_is_whole_kb_below_1_mb_else_mb_with_1_decimal() {
        assert_eq!(zip_size(184_312), "184 kB");
        assert_eq!(zip_size(300), "1 kB");
        assert_eq!(zip_size(999_400), "999 kB");
        assert_eq!(zip_size(999_600), "1.0 MB");
        assert_eq!(zip_size(2_412_000), "2.4 MB");
        let made = LogExport {
            path: PathBuf::from(r"C:\Users\Sam\Downloads\fn8-logs-2026-12-07-213004.zip"),
            bytes: 184_312,
            copied: true,
        };
        assert_eq!(zip_text(&made), "fn8-logs-2026-12-07-213004.zip · 184 kB");
    }

    #[test]
    fn each_log_export_error_gives_its_title_and_tooltip() {
        assert_eq!(
            log_failure(&LogExportError::DiskFull),
            LogFailure {
                title: "Disk full",
                tip: "The disk of the Downloads folder is full, so make room and try again.".into(),
            }
        );
        assert_eq!(
            log_failure(&LogExportError::NoAccess),
            LogFailure {
                title: "No access",
                tip: "fn8 cannot write to the Downloads folder, so check that the folder exists."
                    .into(),
            }
        );
        let other = LogExportError::Other {
            message: "cannot read the logs: busy".into(),
        };
        assert_eq!(
            log_failure(&other),
            LogFailure {
                title: "Export failed",
                tip: "cannot read the logs: busy".into(),
            }
        );
        assert_eq!(
            log_failure_message("IPC closed"),
            LogFailure {
                title: "Export failed",
                tip: "IPC closed".into(),
            }
        );
    }

    #[test]
    fn second_click_while_running_starts_no_second_export() {
        let mut exporter = LogExporter::new();
        assert!(exporter.start());
        assert!(exporter.running());
        assert!(!exporter.start());
        assert!(!exporter.start());
        assert_eq!(
            exporter.view(),
            &LogExportView {
                running: true,
                failure: None,
            }
        );
        exporter.finish_ok();
        assert_eq!(
            exporter.view(),
            &LogExportView {
                running: false,
                failure: None,
            }
        );
        // After completion, a new click starts a fresh export.
        assert!(exporter.start());
    }

    #[test]
    fn failed_export_shows_info_bar_and_retry_or_dismiss_clears_it() {
        let mut exporter = LogExporter::new();
        assert!(exporter.start());
        exporter.finish_err(&LogExportError::DiskFull);
        assert_eq!(
            exporter.view(),
            &LogExportView {
                running: false,
                failure: Some(LogFailure {
                    title: "Disk full",
                    tip: "The disk of the Downloads folder is full, so make room and try again."
                        .into(),
                }),
            }
        );
        // Retry clears the failure while running.
        assert!(exporter.start());
        assert_eq!(
            exporter.view(),
            &LogExportView {
                running: true,
                failure: None,
            }
        );
        exporter.finish_err(&LogExportError::NoAccess);
        assert!(exporter.view().failure.is_some());
        exporter.dismiss();
        assert_eq!(exporter.view().failure, None);
    }

    #[test]
    fn press_state_attributes_match_spec() {
        assert_eq!(PressState::None.attr(), "none");
        assert_eq!(PressState::BufferOff.attr(), "buffer-off");
        assert_eq!(PressState::SaveFailed.attr(), "save-failed");
        assert_eq!(PressState::NoFrames.attr(), "no-frames");
        assert_eq!(PressState::DiskFull.attr(), "disk-full");
        assert_eq!(PressState::NotRunning.attr(), "not-running");
        assert_eq!(PressState::Other.attr(), "other");
    }
}
