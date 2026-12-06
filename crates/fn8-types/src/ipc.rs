//! Messages between `fn8-ui.exe` (client) and `fn8.exe` (server).
//!
//! Wire format: one JSON object per line, UTF-8, `\n` at the end of each line.
//! The `type` field names the message.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::events::RecorderState;

/// Base name of the pipe. The transport adds the user name, so each Windows user has one pipe.
pub const PIPE_BASE_NAME: &str = "fn8";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Request {
    GetStatus,
    SetBuffer {
        on: bool,
    },
    SaveNow,
    ReloadConfig,
    /// The next save-key press sends `Event::HotkeyPressed` and does not save.
    /// The test ends after that press, after 10 s, on `CancelHotkeyTest`, or when the
    /// UI disconnects. Then the save key saves clips again.
    TestHotkey,
    /// Ends a running `TestHotkey` at once.
    CancelHotkeyTest,
    /// The recorder finishes a running save, then exits. `fn8-update.exe` sends it
    /// before it replaces the program files.
    Quit,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    Status(Status),
    ClipSaved { path: PathBuf, bytes: u64 },
    HotkeyPressed,
    Error { message: String },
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
    /// `false` while a buffer runs, and for a real Off (a manual Off with
    /// `capture.auto_buffer` off). A recorder of an older version sends no such field: it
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
}
