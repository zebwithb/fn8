//! The log of the save key: one line for each press, and one line for the end of its save
//! (`docs/workplan/WP-LG1.md`). The last press goes to the app in `Status::last_press`.
//!
//! A press that the game never gives to fn8 (for example a game that runs as administrator)
//! leaves no line. The log export of the app then shows "no press since the start".

use fn8_types::Ticks;
use fn8_types::ipc::{KeyPress, PressResult};

/// The start of each line of this log. The log export of the app looks for it.
pub const LINE_START: &str = "Save key ";
/// The reason of a press while another save still runs.
pub const BUSY_REASON: &str = "another save still runs";

/// What the recorder did with a save request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveStart {
    /// The save thread got the job.
    Started,
    /// Another save still runs: the request does nothing.
    Busy,
    /// No buffer runs: no clip.
    BufferOff,
    /// The drive of the clip folder has `free_bytes` free, too little for the clip
    /// (`disk::DiskWatch::before_save`): no save, no file. The recorder played the error
    /// sound and wrote the log line.
    DiskFull {
        /// The free bytes of the drive.
        free_bytes: u64,
    },
}

/// The parts of the recorder that a press of the save key uses. The live recorder and the
/// tests implement it.
pub trait PressTarget {
    /// The name of what the buffer records (a game, `Desktop`), or `None` when no buffer runs.
    fn buffer(&self) -> Option<String>;
    /// Ends a running key test of the app for the save key, or for the long key when `long`.
    /// True when one ran for that key: the press belongs to it. A test of the other key stays.
    fn take_key_test(&mut self, long: bool) -> bool;
    /// Tells the app that the key test saw the press.
    fn key_test_pressed(&mut self);
    /// Asks for a save of the clip before `press`: the clip length, or the long length when
    /// `long` (a press of the long key).
    fn request_save(&mut self, press: Ticks, long: bool) -> SaveStart;
    /// The feedback of a press while the buffer is off: error sound, tray notice, app error.
    fn save_while_off(&mut self);
    /// The press log of the recorder.
    fn presses(&mut self) -> &mut PressLog;
}

/// Handles one press of the save key or the long key (`long`) named `key` (for example `F8`,
/// `Ctrl+F9`) at the QPC time `time` and the wall time `now_ms` (milliseconds since 1970
/// UTC): the key test, or a save. Returns the one line for the log.
pub fn on_save_key(
    target: &mut dyn PressTarget,
    key: &str,
    long: bool,
    time: Ticks,
    now_ms: u64,
) -> String {
    let buffer = target.buffer();
    let result = if target.take_key_test(long) {
        target.key_test_pressed();
        PressResult::Test
    } else {
        match target.request_save(time, long) {
            SaveStart::Started => PressResult::Saving,
            SaveStart::Busy => PressResult::SaveFailed {
                reason: BUSY_REASON.to_owned(),
            },
            SaveStart::BufferOff => {
                target.save_while_off();
                PressResult::BufferOff
            }
            SaveStart::DiskFull { free_bytes } => PressResult::DiskFull { free_bytes },
        }
    };
    let press = KeyPress {
        key: key.to_owned(),
        at_ms: now_ms,
        buffer_on: buffer.is_some(),
        result,
    };
    target.presses().record(press, buffer.as_deref())
}

/// The last press of the save key, and whether its save still runs.
#[derive(Debug, Default)]
pub struct PressLog {
    last: Option<KeyPress>,
}

impl PressLog {
    /// The last press since the start, for `Status::last_press`.
    pub fn last(&self) -> Option<&KeyPress> {
        self.last.as_ref()
    }

    /// Stores `press` as the last press and returns its line. `buffer`: what the buffer
    /// records, or `None`.
    pub fn record(&mut self, press: KeyPress, buffer: Option<&str>) -> String {
        let state = match buffer {
            Some(name) => format!("buffer on ({name})"),
            None => "buffer off".to_owned(),
        };
        let what = match &press.result {
            PressResult::Saving => "the save starts.".to_owned(),
            PressResult::BufferOff => "no clip saved.".to_owned(),
            PressResult::Test => "the key test of the app took the press, no save.".to_owned(),
            other => format!("{}.", result_text(other)),
        };
        let line = format!("{LINE_START}{} pressed: {state}, {what}", press.key);
        self.last = Some(press);
        line
    }

    /// The save of the last press ended with `result`. Returns the result line, or `None` when
    /// the save did not come from a press of the save key (the tray, the app, `--save-after`).
    pub fn save_done(&mut self, result: PressResult) -> Option<String> {
        let press = self
            .last
            .as_mut()
            .filter(|press| press.result == PressResult::Saving)?;
        let line = format!(
            "{LINE_START}{} result: {}.",
            press.key,
            result_text(&result)
        );
        press.result = result;
        Some(line)
    }
}

/// The result of a save as words.
fn result_text(result: &PressResult) -> String {
    match result {
        PressResult::Saving => "the save runs".to_owned(),
        PressResult::Saved { path, bytes } => format!(
            "clip saved, {:.2} MB, {}",
            *bytes as f64 / 1e6,
            path.display()
        ),
        PressResult::BufferOff => "buffer off, no clip saved".to_owned(),
        PressResult::Test => "key test, no save".to_owned(),
        PressResult::SaveFailed { reason } => format!("save failed: {reason}"),
        PressResult::NoFrames => "no clip saved: the buffer had no frames yet".to_owned(),
        PressResult::DiskFull { free_bytes } => format!(
            "no clip saved: the disk is full ({} free)",
            crate::disk::gb(*free_bytes)
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::disk::{DiskWatch, FixedFreeSpace, SaveCheck};

    /// A recorder without capture: a buffer name or none, a key test, a busy save thread, and
    /// the drive of its clip folder.
    struct FakeRecorder {
        buffer: Option<String>,
        /// A running key test: of the long key when `Some(true)`.
        key_test: Option<bool>,
        busy: bool,
        saves: Vec<(Ticks, bool)>,
        off_feedback: usize,
        key_test_events: usize,
        presses: PressLog,
        /// The clip folder (a temp folder): a started save writes its file here.
        folder: tempfile::TempDir,
        disk: DiskWatch,
    }

    impl Default for FakeRecorder {
        fn default() -> Self {
            Self::on_drive(u64::MAX)
        }
    }

    impl FakeRecorder {
        /// A recorder whose clip folder is on a drive with `free` bytes free.
        fn on_drive(free: u64) -> Self {
            let folder = tempfile::tempdir().unwrap();
            let disk = DiskWatch::new(
                Box::new(FixedFreeSpace(free)),
                folder.path().into(),
                std::time::Instant::now(),
            );
            Self {
                buffer: None,
                key_test: None,
                busy: false,
                saves: Vec::new(),
                off_feedback: 0,
                key_test_events: 0,
                presses: PressLog::default(),
                folder,
                disk,
            }
        }

        /// The count of the files in the clip folder.
        fn files(&self) -> usize {
            std::fs::read_dir(self.folder.path()).unwrap().count()
        }
    }

    impl PressTarget for FakeRecorder {
        fn buffer(&self) -> Option<String> {
            self.buffer.clone()
        }
        fn take_key_test(&mut self, long: bool) -> bool {
            let taken = self.key_test == Some(long);
            if taken {
                self.key_test = None;
            }
            taken
        }
        fn key_test_pressed(&mut self) {
            self.key_test_events += 1;
        }
        fn request_save(&mut self, press: Ticks, long: bool) -> SaveStart {
            match (&self.buffer, self.busy) {
                (None, _) => SaveStart::BufferOff,
                (Some(_), true) => SaveStart::Busy,
                (Some(_), false) => {
                    // The live recorder: the disk check, then the save thread gets the job.
                    if let SaveCheck::Full { free_bytes } = self.disk.before_save(20_000_000) {
                        return SaveStart::DiskFull { free_bytes };
                    }
                    std::fs::write(self.folder.path().join("Valorant 1.mp4"), b"clip").unwrap();
                    self.saves.push((press, long));
                    self.busy = true;
                    SaveStart::Started
                }
            }
        }
        fn save_while_off(&mut self) {
            self.off_feedback += 1;
        }
        fn presses(&mut self) -> &mut PressLog {
            &mut self.presses
        }
    }

    /// Each press, its lines (the press line, and the result line when its save ends).
    fn press(rec: &mut FakeRecorder, at_ms: u64) -> Vec<String> {
        vec![on_save_key(
            rec,
            "F8",
            false,
            Ticks::from_millis(at_ms as i64),
            at_ms,
        )]
    }

    #[test]
    fn each_press_logs_one_line_with_the_buffer_state() {
        // Buffer on: one line, and a save starts.
        let mut rec = FakeRecorder {
            buffer: Some("Valorant".into()),
            ..FakeRecorder::default()
        };
        let lines = press(&mut rec, 1_000);
        assert_eq!(
            lines,
            ["Save key F8 pressed: buffer on (Valorant), the save starts."]
        );
        assert_eq!(rec.saves, [(Ticks::from_millis(1_000), false)]);
        assert_eq!(
            rec.presses.last(),
            Some(&KeyPress {
                key: "F8".into(),
                at_ms: 1_000,
                buffer_on: true,
                result: PressResult::Saving
            })
        );

        // A second press during the save: one line, no second save.
        let lines = press(&mut rec, 1_200);
        assert_eq!(lines.len(), 1);
        assert!(lines[0].contains("buffer on (Valorant)"), "{lines:?}");
        assert_eq!(rec.saves.len(), 1);
        assert_eq!(
            rec.presses.last().unwrap().result,
            PressResult::SaveFailed {
                reason: BUSY_REASON.into()
            }
        );

        // Buffer off: one line, the off feedback, no save.
        let mut rec = FakeRecorder::default();
        let lines = press(&mut rec, 2_000);
        assert_eq!(lines, ["Save key F8 pressed: buffer off, no clip saved."]);
        assert_eq!((rec.saves.len(), rec.off_feedback), (0, 1));
        let last = rec.presses.last().unwrap();
        assert_eq!(
            (last.buffer_on, &last.result),
            (false, &PressResult::BufferOff)
        );

        // The key test of the app: one line, no save, also with the buffer off.
        let mut rec = FakeRecorder {
            key_test: Some(false),
            ..FakeRecorder::default()
        };
        let lines = press(&mut rec, 3_000);
        assert_eq!(lines.len(), 1);
        assert!(lines[0].starts_with("Save key F8 pressed: buffer off, the key test"));
        assert_eq!(
            (rec.saves.len(), rec.off_feedback, rec.key_test_events),
            (0, 0, 1)
        );
        assert_eq!(rec.presses.last().unwrap().result, PressResult::Test);
    }

    #[test]
    fn a_press_of_the_long_key_asks_for_a_long_save_and_logs_its_key() {
        let mut rec = FakeRecorder {
            buffer: Some("Valorant".into()),
            ..FakeRecorder::default()
        };
        let line = on_save_key(&mut rec, "Ctrl+F9", true, Ticks::from_millis(5_000), 5_000);
        assert_eq!(
            line,
            "Save key Ctrl+F9 pressed: buffer on (Valorant), the save starts."
        );
        assert_eq!(rec.saves, [(Ticks::from_millis(5_000), true)]);
        assert_eq!(rec.presses.last().unwrap().key, "Ctrl+F9");
    }

    /// The test of the long key takes only a press of the long key: the save key saves.
    #[test]
    fn a_key_test_takes_only_the_press_of_its_key() {
        let mut rec = FakeRecorder {
            buffer: Some("Valorant".into()),
            key_test: Some(true),
            ..FakeRecorder::default()
        };
        on_save_key(&mut rec, "F8", false, Ticks::from_millis(1_000), 1_000);
        assert_eq!((rec.saves.len(), rec.key_test_events), (1, 0));
        assert_eq!(
            rec.key_test,
            Some(true),
            "the test of the long key still runs"
        );
        rec.busy = false;
        on_save_key(&mut rec, "Ctrl+F9", true, Ticks::from_millis(2_000), 2_000);
        assert_eq!((rec.saves.len(), rec.key_test_events), (1, 1));
        assert_eq!(rec.presses.last().unwrap().result, PressResult::Test);
    }

    #[test]
    fn a_press_on_a_full_disk_writes_no_file_and_gives_disk_full() {
        // 400 MB free: under the 20 MB clip plus 500 MB.
        let mut rec = FakeRecorder::on_drive(400_000_000);
        rec.buffer = Some("Valorant".into());
        let lines = press(&mut rec, 1_000);
        assert_eq!(
            lines,
            [
                "Save key F8 pressed: buffer on (Valorant), no clip saved: the disk is full (0.40 GB free)."
            ]
        );
        assert_eq!((rec.saves.len(), rec.files()), (0, 0));
        let last = rec.presses.last().unwrap();
        assert_eq!(
            (last.buffer_on, &last.result),
            (
                true,
                &PressResult::DiskFull {
                    free_bytes: 400_000_000
                }
            )
        );
        // No save runs, so no result line follows.
        assert_eq!(rec.presses.save_done(PressResult::NoFrames), None);

        // A low disk (1 GB free) saves.
        let mut rec = FakeRecorder::on_drive(1_000_000_000);
        rec.buffer = Some("Valorant".into());
        let lines = press(&mut rec, 2_000);
        assert_eq!(
            lines,
            ["Save key F8 pressed: buffer on (Valorant), the save starts."]
        );
        assert_eq!((rec.saves.len(), rec.files()), (1, 1));
    }

    #[test]
    fn the_end_of_the_save_of_a_press_logs_its_result() {
        let results = [
            (
                PressResult::Saved {
                    path: r"C:\Users\Sam\Videos\fn8\Valorant\Valorant 1.mp4".into(),
                    bytes: 18_420_000,
                },
                r"Save key F8 result: clip saved, 18.42 MB, C:\Users\Sam\Videos\fn8\Valorant\Valorant 1.mp4.",
            ),
            (
                PressResult::SaveFailed {
                    reason: "disk full".into(),
                },
                "Save key F8 result: save failed: disk full.",
            ),
            (
                PressResult::NoFrames,
                "Save key F8 result: no clip saved: the buffer had no frames yet.",
            ),
        ];
        for (result, line) in results {
            let mut rec = FakeRecorder {
                buffer: Some("Valorant".into()),
                ..FakeRecorder::default()
            };
            press(&mut rec, 1_000);
            assert_eq!(rec.presses.save_done(result.clone()).as_deref(), Some(line));
            assert_eq!(rec.presses.last().unwrap().result, result);
            // One result line for each press.
            assert_eq!(rec.presses.save_done(PressResult::NoFrames), None);
        }

        // A save of the tray or the app: no line, and the last press stays.
        let mut log = PressLog::default();
        assert_eq!(log.save_done(PressResult::NoFrames), None);
        let mut rec = FakeRecorder::default();
        press(&mut rec, 1_000);
        assert_eq!(rec.presses.save_done(PressResult::NoFrames), None);
        assert_eq!(rec.presses.last().unwrap().result, PressResult::BufferOff);
    }
}
