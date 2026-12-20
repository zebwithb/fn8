//! Messages between `fn8-ui.exe` (client) and `fn8.exe` (server).
//!
//! Wire format: one JSON object per line, UTF-8, `\n` at the end of each line.
//! The `type` field names the message.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::config::BufferMode;
use crate::events::RecorderState;
use crate::highlight::HighlightsStatus;

/// Base name of the pipe. The transport adds the user name, so each Windows user has one pipe.
pub const PIPE_BASE_NAME: &str = "fn8";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Request {
    GetStatus,
    /// An app of an older version: `on` true is `SetBufferMode { mode: on }`, false is
    /// `SetBufferMode { mode: off }`.
    SetBuffer {
        on: bool,
    },
    /// Selects the state of the buffer: `off`, `auto` or `on` (`design/v2/spec.md` section
    /// 21.8). The answer is the `Status` after it; a request that changes nothing answers with
    /// the true `Status` too. The recorder keeps the mode in `capture.buffer_mode`.
    SetBufferMode {
        mode: BufferMode,
    },
    SaveNow,
    ReloadConfig,
    /// The key test of `key` (Settings > Save `Test`, Settings > Audio `Test`). The next press
    /// of the save key, the long key or the mark key sends `Event::HotkeyPressed` and does not
    /// save or mark; the next key-down of the push-to-talk key sends it and opens the
    /// microphone as usual. A press of another key works as usual. The test ends after that
    /// press, after 10 s, on `CancelHotkeyTest`, or when the UI disconnects. A request without
    /// `key` (an older app) tests the save key.
    TestHotkey {
        #[serde(default)]
        key: TestKey,
    },
    /// Ends a running `TestHotkey` at once.
    CancelHotkeyTest,
    /// The recorder finishes a running save, then exits. `fn8-update.exe` sends it
    /// before it replaces the program files.
    Quit,
}

/// The key of a key test (`Request::TestHotkey`, and the command `test_hotkey` of the app).
/// JSON: `save`, `long`, `talk`, `bookmark`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TestKey {
    /// The save key (`hotkey.save_vk`).
    #[default]
    Save,
    /// The long key (`hotkey.long_vk`).
    Long,
    /// The push-to-talk key (`audio.push_to_talk_vk`, WP-MD5): the test waits for its key-down.
    Talk,
    /// The mark key (`hotkey.bookmark_vk`, WP-MD6).
    Bookmark,
}

// One event for each change of the state, never in a hot loop: a `Box` would only change the
// patterns of each reader.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    Status(Status),
    ClipSaved {
        path: PathBuf,
        bytes: u64,
    },
    /// fn8 saved a clip by itself into the list `Highlights` (`design/v2/spec.md` section 20).
    /// The recorder sends no `ClipSaved` for it: the app starts no subtitles job, and the save
    /// copies nothing to the clipboard (section 20.15, decision 8). An app of an older version
    /// logs the line and ignores it.
    HighlightSaved {
        path: PathBuf,
        bytes: u64,
        /// The older clips of the list that the new clip replaced: fn8 deleted them for good
        /// (section 20.3, rule 6).
        #[serde(default)]
        replaced: Vec<PathBuf>,
        /// The count of the oldest clips of the list that went to the Recycle Bin for the cap
        /// (section 20.5). A count and no paths: a line of the pipe has a size limit.
        #[serde(default)]
        expired: u32,
    },
    HotkeyPressed,
    Error {
        message: String,
    },
    /// The tray of the recorder asks the connected app to show its window (`Open fn8`, a
    /// click on the icon) on `screen` (`Settings`), or on the screen that it shows when
    /// `screen` is `None`. An app of an older version logs the line and ignores it.
    ShowWindow {
        #[serde(default)]
        screen: Option<Screen>,
    },
    /// The tray item `Exit`: the recorder stops, and the app closes too.
    Exit,
}

/// A screen of the app that the tray can open.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Screen {
    Library,
    Settings,
}

/// Whether the running buffer gets video (`docs/workplan/WP-R3.md`, item 4,
/// `design/v2/spec.md` section 21.7). JSON: an object with the tag `kind`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BufferHealth {
    /// No buffer runs. Also the value of a recorder of an older version.
    #[default]
    Idle,
    /// The buffer started and waits for its first video packet.
    Starting,
    /// Video packets arrive.
    Ok,
    /// No video packet came for 5 s (`reason`): fn8 starts the buffer again, from that moment
    /// until the new buffer gives video (then `ok`) or does not (then `failed`). `state`
    /// stays `buffering`.
    Restarting { reason: String },
    /// The restart did not help: the buffer stopped, `state` is `error`, and `error` is the
    /// short reason `No video`. `reason` is the long reason for the log.
    Failed { reason: String },
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Status {
    pub state: RecorderState,
    /// Name of the game that armed the buffer (`docs/games.md`, section "Names"), for example
    /// `VALORANT`. The clip folder has the same name.
    pub game: Option<String>,
    /// The full path of the program of the game that armed the buffer. `None` when `game` is
    /// `None`. A recorder of an older version sends no such field: it reads as `None`.
    #[serde(default)]
    pub game_path: Option<PathBuf>,
    /// fn8 watches for games and no buffer runs (`state` is `Off`): the app shows `Auto`.
    /// `false` while a buffer runs, and in the mode `off`. A recorder of an older version sends no such field: it
    /// reads as `false`. While the buffer records the desktop, `state` is `Buffering` and
    /// `game` is `None`.
    #[serde(default)]
    pub watching: bool,
    pub clip_seconds: u32,
    /// The size limit of a clip in bytes. 0 = no size limit (`SizeMode::Bitrate` or
    /// `SizeMode::Quality` in Advanced mode): the app shows `No limit`, never "0 MB".
    pub limit_bytes: u64,
    /// For example "h264_nvenc 1600x900 60 fps 4.94 Mbps".
    pub encoder: String,
    pub error: Option<String>,
    /// The last press of the save key since the start of the recorder, or `None` when there
    /// was none. A recorder of an older version sends no such field: it reads as `None`.
    #[serde(default)]
    pub last_press: Option<KeyPress>,
    /// Whether the running buffer gets video. A recorder of an older version sends no such
    /// field: it reads as `idle`.
    #[serde(default)]
    pub health: BufferHealth,
    /// The buffer restarts since the recorder started: by the health check, and by the
    /// video check of the recorder (a lost GPU device included). A recorder of an older
    /// version sends no such field: it reads as 0.
    #[serde(default)]
    pub buffer_restarts: u32,
    /// The state of the buffer that the user selected: the bullet of the tray and the cell of
    /// the window.
    /// A recorder of an older version sends no such field: it reads as `auto`.
    #[serde(default)]
    pub buffer_mode: BufferMode,
    /// The version of the running recorder (`version.json` next to `fn8.exe`, else the
    /// version of the crate), for example `0.1.238`. The app starts a recorder of another
    /// version again. A recorder of an older version sends no such field: it reads as "".
    #[serde(default)]
    pub version: String,
    /// What the highlights do for the game that records (`design/v2/spec.md` section 20.6).
    /// A recorder of an older version sends no such field: it reads as `off`.
    #[serde(default)]
    pub highlights: HighlightsStatus,
    /// The free space of the drive of the clip folder (`docs/workplan/WP-MD2.md`). A recorder
    /// of an older version sends no such field: it reads as `ok` with 0 bytes.
    #[serde(default)]
    pub disk: DiskStatus,
    /// Push-to-talk is set (`audio.push_to_talk_vk`) and its key is up: the microphone of a clip
    /// is silent now (WP-MD5). The app shows `Held` in the row `Mic level`. A recorder of an
    /// older version sends no such field: it reads as `false`.
    #[serde(default)]
    pub mic_held: bool,
}

/// The free space of the drive of the clip folder, as the recorder last read it: every 30 s
/// while a buffer runs, at the start of a buffer and right before each save.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiskStatus {
    pub state: DiskState,
    /// The bytes free for the user on the drive. 0 before the first read.
    pub free_bytes: u64,
}

/// How full the drive of the clip folder is. JSON: `ok`, `low` or `full`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiskState {
    /// 5 GB or more free, and room for the next clip. Also the value before the first read.
    #[default]
    Ok,
    /// Under 5 GB free: a save still runs, and the app shows `Disk low`.
    Low,
    /// Under the expected clip size plus 500 MB free: a save does not start (`disk_full`).
    Full,
}

/// Under this many free bytes the drive is `low` (5 GB, 1 GB = 1,000,000,000 bytes).
pub const DISK_LOW_BELOW: u64 = 5_000_000_000;
/// The room that a save or an export needs above the expected clip size (500 MB): the
/// tracks file, the index and the other programs of the PC.
pub const DISK_FULL_MARGIN: u64 = 500_000_000;

impl DiskState {
    /// The state of a drive with `free_bytes` free for a clip of about `expected_clip` bytes:
    /// `full` under the clip plus [`DISK_FULL_MARGIN`], else `low` under [`DISK_LOW_BELOW`],
    /// else `ok`. The recorder and the export queue of the app use the same rule.
    pub fn of(free_bytes: u64, expected_clip: u64) -> Self {
        if free_bytes < expected_clip.saturating_add(DISK_FULL_MARGIN) {
            DiskState::Full
        } else if free_bytes < DISK_LOW_BELOW {
            DiskState::Low
        } else {
            DiskState::Ok
        }
    }
}

/// One press of the save key, as the recorder saw it (`docs/workplan/WP-LG1.md`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyPress {
    /// The name of the save key, for example `F8`.
    pub key: String,
    /// The time of the press: milliseconds since 1970-01-01 00:00 UTC.
    pub at_ms: u64,
    /// True when a buffer ran at the press.
    pub buffer_on: bool,
    /// What the press did. `Saving` until the save ends.
    pub result: PressResult,
}

/// What one press of the save key did: the row `Last F8` of Settings > App
/// (`design/v2/spec.md` section 19.7). JSON: an object with the tag `kind`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PressResult {
    /// The save started and did not end yet (`Saving`).
    Saving,
    /// The save wrote the clip `path` with `bytes` bytes.
    Saved { path: PathBuf, bytes: u64 },
    /// No buffer ran: no clip.
    BufferOff,
    /// The key test of the app (`Request::TestHotkey`) took the press: no save.
    Test,
    /// The save failed, the clip is over the limit or not on the clipboard, or another save
    /// still ran. `reason` is the error text of the recorder.
    SaveFailed { reason: String },
    /// The buffer held no frames yet: no clip.
    NoFrames,
    /// The drive of the clip folder had too little free space (`free_bytes`) for the clip:
    /// the save did not start, and no file exists.
    DiskFull { free_bytes: u64 },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_names_are_stable() {
        assert_eq!(
            serde_json::to_string(&Request::SetBuffer { on: true }).unwrap(),
            r#"{"type":"set_buffer","on":true}"#
        );
        assert_eq!(
            serde_json::to_string(&Request::GetStatus).unwrap(),
            r#"{"type":"get_status"}"#
        );
        assert_eq!(
            serde_json::to_string(&Request::CancelHotkeyTest).unwrap(),
            r#"{"type":"cancel_hotkey_test"}"#
        );
        for (key, word) in [
            (TestKey::Long, "long"),
            (TestKey::Talk, "talk"),
            (TestKey::Bookmark, "bookmark"),
        ] {
            let request = Request::TestHotkey { key };
            let text = serde_json::to_string(&request).unwrap();
            assert_eq!(text, format!(r#"{{"type":"test_hotkey","key":"{word}"}}"#));
            assert_eq!(serde_json::from_str::<Request>(&text).unwrap(), request);
        }
        // The request of an older app: the save key.
        assert_eq!(
            serde_json::from_str::<Request>(r#"{"type":"test_hotkey"}"#).unwrap(),
            Request::TestHotkey { key: TestKey::Save }
        );
        assert_eq!(
            serde_json::to_string(&Request::Quit).unwrap(),
            r#"{"type":"quit"}"#
        );
        let saved = Event::ClipSaved {
            path: "C:/clips/a.mp4".into(),
            bytes: 1,
        };
        assert_eq!(
            serde_json::to_string(&saved).unwrap(),
            r#"{"type":"clip_saved","path":"C:/clips/a.mp4","bytes":1}"#
        );
        let status: Event = serde_json::from_str(
            r#"{"type":"status","state":"buffering","game":"cs2.exe","clip_seconds":30,"limit_bytes":20000000,"encoder":"","error":null}"#,
        )
        .unwrap();
        // A recorder of an older version sends no `game_path` and no `watching`.
        assert!(matches!(
            status,
            Event::Status(Status {
                state: RecorderState::Buffering,
                game_path: None,
                watching: false,
                ..
            })
        ));
        let with_path = Event::Status(Status {
            game: Some("Celeste".into()),
            game_path: Some(r"D:\Games\Celeste\Celeste.exe".into()),
            ..Status::default()
        });
        let text = serde_json::to_string(&with_path).unwrap();
        assert!(
            text.contains(r#""game_path":"D:\\Games\\Celeste\\Celeste.exe""#),
            "{text}"
        );
        assert_eq!(serde_json::from_str::<Event>(&text).unwrap(), with_path);
    }

    /// The `Status` of a recorder before `last_press` (WP-LG1): the shape that an older app
    /// parses.
    #[derive(Debug, Deserialize)]
    struct OldStatus {
        state: RecorderState,
        game: Option<String>,
        clip_seconds: u32,
        limit_bytes: u64,
        encoder: String,
        error: Option<String>,
    }

    #[test]
    fn old_and_new_apps_and_recorders_parse_the_status_with_the_last_press() {
        // A new app reads the status of an older recorder: no `last_press`.
        let old = r#"{"state":"off","game":null,"game_path":null,"watching":true,"clip_seconds":30,"limit_bytes":20000000,"encoder":"","error":null}"#;
        let status: Status = serde_json::from_str(old).unwrap();
        assert_eq!(status.last_press, None);
        assert!(status.watching);

        // Each result kind goes over the pipe and back, and an older app reads each one.
        let results = [
            PressResult::Saving,
            PressResult::Saved {
                path: r"C:\Users\Sam\Videos\fn8\Valorant\Valorant 1.mp4".into(),
                bytes: 18_420_000,
            },
            PressResult::BufferOff,
            PressResult::Test,
            PressResult::SaveFailed {
                reason: "disk full".into(),
            },
            PressResult::NoFrames,
            PressResult::DiskFull {
                free_bytes: 412_000_000,
            },
        ];
        for result in results {
            let new = Status {
                state: RecorderState::Buffering,
                game: Some("Valorant".into()),
                clip_seconds: 30,
                limit_bytes: 20_000_000,
                last_press: Some(KeyPress {
                    key: "F8".into(),
                    at_ms: 1_796_678_400_000,
                    buffer_on: result != PressResult::BufferOff,
                    result,
                }),
                ..Status::default()
            };
            let text = serde_json::to_string(&Event::Status(new.clone())).unwrap();
            assert_eq!(
                serde_json::from_str::<Event>(&text).unwrap(),
                Event::Status(new)
            );
            let old: OldStatus =
                serde_json::from_str(text.replacen(r#""type":"status","#, "", 1).as_str()).unwrap();
            assert_eq!(old.state, RecorderState::Buffering);
            assert_eq!(old.game.as_deref(), Some("Valorant"));
            assert_eq!((old.clip_seconds, old.limit_bytes), (30, 20_000_000));
            assert_eq!((old.encoder.as_str(), old.error), ("", None));
        }

        let text = serde_json::to_string(&PressResult::SaveFailed {
            reason: "disk full".into(),
        })
        .unwrap();
        assert_eq!(text, r#"{"kind":"save_failed","reason":"disk full"}"#);
        assert_eq!(
            serde_json::to_string(&PressResult::DiskFull { free_bytes: 7 }).unwrap(),
            r#"{"kind":"disk_full","free_bytes":7}"#
        );
    }

    /// WP-R3: the health, the restarts, the mode and the version of the recorder, the request
    /// of the mode, and the 2 events of the tray. An app reads the status of an older
    /// recorder, and an older app reads the new status.
    #[test]
    fn health_mode_version_and_the_tray_events_go_over_the_pipe() {
        let old = r#"{"state":"buffering","game":null,"clip_seconds":30,"limit_bytes":20000000,"encoder":"","error":null}"#;
        let status: Status = serde_json::from_str(old).unwrap();
        assert_eq!(status.health, BufferHealth::Idle);
        assert_eq!(
            (
                status.buffer_restarts,
                status.buffer_mode,
                status.version.as_str()
            ),
            (0, BufferMode::Auto, "")
        );

        let new = Status {
            state: RecorderState::Error,
            error: Some("No video".into()),
            health: BufferHealth::Failed {
                reason: "no video packet for 5 s after a restart".into(),
            },
            buffer_restarts: 2,
            buffer_mode: BufferMode::On,
            version: "0.1.240".into(),
            ..Status::default()
        };
        let text = serde_json::to_string(&Event::Status(new.clone())).unwrap();
        for part in [
            r#""health":{"kind":"failed","reason":"no video packet for 5 s after a restart"}"#,
            r#""buffer_restarts":2"#,
            r#""buffer_mode":"on""#,
            r#""version":"0.1.240""#,
        ] {
            assert!(text.contains(part), "{part} in {text}");
        }
        assert_eq!(
            serde_json::from_str::<Event>(&text).unwrap(),
            Event::Status(new)
        );
        let old: OldStatus =
            serde_json::from_str(text.replacen(r#""type":"status","#, "", 1).as_str()).unwrap();
        assert_eq!(old.state, RecorderState::Error);

        for (health, json) in [
            (BufferHealth::Starting, r#"{"kind":"starting"}"#),
            (BufferHealth::Ok, r#"{"kind":"ok"}"#),
            (
                BufferHealth::Restarting {
                    reason: "no video packet for 5 s".into(),
                },
                r#"{"kind":"restarting","reason":"no video packet for 5 s"}"#,
            ),
        ] {
            assert_eq!(serde_json::to_string(&health).unwrap(), json);
        }

        for (mode, json) in [
            (
                BufferMode::Off,
                r#"{"type":"set_buffer_mode","mode":"off"}"#,
            ),
            (
                BufferMode::Auto,
                r#"{"type":"set_buffer_mode","mode":"auto"}"#,
            ),
            (BufferMode::On, r#"{"type":"set_buffer_mode","mode":"on"}"#),
        ] {
            let request = Request::SetBufferMode { mode };
            assert_eq!(serde_json::to_string(&request).unwrap(), json);
            assert_eq!(serde_json::from_str::<Request>(json).unwrap(), request);
        }

        let show = Event::ShowWindow {
            screen: Some(Screen::Settings),
        };
        assert_eq!(
            serde_json::to_string(&show).unwrap(),
            r#"{"type":"show_window","screen":"settings"}"#
        );
        assert_eq!(
            serde_json::from_str::<Event>(r#"{"type":"show_window"}"#).unwrap(),
            Event::ShowWindow { screen: None }
        );
        assert_eq!(
            serde_json::to_string(&Event::Exit).unwrap(),
            r#"{"type":"exit"}"#
        );
    }

    /// Highlights: the state in the status, and the event of an automatic save. An app reads
    /// the status of an older recorder, and an older app reads the new status.
    #[test]
    fn highlights_go_over_the_pipe() {
        use crate::highlight::DetectionState;

        let old = r#"{"state":"buffering","game":"VALORANT","clip_seconds":30,"limit_bytes":20000000,"encoder":"","error":null}"#;
        let status: Status = serde_json::from_str(old).unwrap();
        assert_eq!(status.highlights, HighlightsStatus::default());

        let new = Status {
            state: RecorderState::Buffering,
            game: Some("VALORANT".into()),
            highlights: HighlightsStatus {
                state: DetectionState::Watching,
                lost: None,
            },
            ..Status::default()
        };
        let text = serde_json::to_string(&Event::Status(new.clone())).unwrap();
        assert!(
            text.contains(r#""highlights":{"state":"watching","lost":null}"#),
            "{text}"
        );
        assert_eq!(
            serde_json::from_str::<Event>(&text).unwrap(),
            Event::Status(new)
        );
        let old: OldStatus =
            serde_json::from_str(text.replacen(r#""type":"status","#, "", 1).as_str()).unwrap();
        assert_eq!(old.game.as_deref(), Some("VALORANT"));

        let saved = Event::HighlightSaved {
            path: r"C:\Users\Sam\Videos\fn8\Highlights\VALORANT 1.mp4".into(),
            bytes: 18_900_000,
            replaced: vec![r"C:\Users\Sam\Videos\fn8\Highlights\VALORANT 0.mp4".into()],
            expired: 2,
        };
        let text = serde_json::to_string(&saved).unwrap();
        assert!(
            text.starts_with(r#"{"type":"highlight_saved","path":"#),
            "{text}"
        );
        assert!(text.ends_with(r#""expired":2}"#), "{text}");
        assert_eq!(serde_json::from_str::<Event>(&text).unwrap(), saved);
        // The list and the count have defaults.
        let short = r#"{"type":"highlight_saved","path":"a.mp4","bytes":1}"#;
        assert_eq!(
            serde_json::from_str::<Event>(short).unwrap(),
            Event::HighlightSaved {
                path: "a.mp4".into(),
                bytes: 1,
                replaced: Vec::new(),
                expired: 0,
            }
        );
    }

    /// WP-MD2: the disk part of the status. An app reads the status of an older recorder, and
    /// an older app reads the new status.
    #[test]
    fn the_disk_goes_over_the_pipe() {
        let old = r#"{"state":"buffering","game":null,"clip_seconds":30,"limit_bytes":20000000,"encoder":"","error":null}"#;
        let status: Status = serde_json::from_str(old).unwrap();
        assert_eq!(status.disk, DiskStatus::default());
        assert_eq!(status.disk.state, DiskState::Ok);

        for (state, word) in [
            (DiskState::Ok, "ok"),
            (DiskState::Low, "low"),
            (DiskState::Full, "full"),
        ] {
            let new = Status {
                disk: DiskStatus {
                    state,
                    free_bytes: 3_200_000_000,
                },
                ..Status::default()
            };
            let text = serde_json::to_string(&Event::Status(new.clone())).unwrap();
            let part = format!(r#""disk":{{"state":"{word}","free_bytes":3200000000}}"#);
            assert!(text.contains(&part), "{part} in {text}");
            assert_eq!(
                serde_json::from_str::<Event>(&text).unwrap(),
                Event::Status(new)
            );
            let old: OldStatus =
                serde_json::from_str(text.replacen(r#""type":"status","#, "", 1).as_str()).unwrap();
            assert_eq!(old.limit_bytes, 0);
        }
    }

    /// WP-MD5: the push-to-talk state of the status. An app reads the status of an older
    /// recorder as `false`, and an older app reads the new status.
    #[test]
    fn the_held_mic_goes_over_the_pipe() {
        let old = r#"{"state":"buffering","game":null,"clip_seconds":30,"limit_bytes":20000000,"encoder":"","error":null}"#;
        assert!(!serde_json::from_str::<Status>(old).unwrap().mic_held);
        let new = Status {
            mic_held: true,
            ..Status::default()
        };
        let text = serde_json::to_string(&Event::Status(new.clone())).unwrap();
        assert!(text.contains(r#""mic_held":true"#), "{text}");
        assert_eq!(
            serde_json::from_str::<Event>(&text).unwrap(),
            Event::Status(new)
        );
        let old: OldStatus =
            serde_json::from_str(text.replacen(r#""type":"status","#, "", 1).as_str()).unwrap();
        assert_eq!(old.state, RecorderState::Off);
    }
}
