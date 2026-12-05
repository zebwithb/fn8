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
    /// Executable name of the game that armed the buffer.
    pub game: Option<String>,
    pub clip_seconds: u32,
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
        assert!(matches!(
            status,
            Event::Status(Status {
                state: RecorderState::Buffering,
                ..
            })
        ));
    }
}
