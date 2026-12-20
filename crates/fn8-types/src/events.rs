//! Events from input and game detection to the recorder, and the recorder state.

use serde::{Deserialize, Serialize};

use crate::time::Ticks;

/// What the tray icon shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecorderState {
    #[default]
    Off,
    Buffering,
    Saving,
    Error,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputEvent {
    /// The save key went down. `time` is the QPC time of the key event.
    SaveKey { time: Ticks },
    /// The long key (`hotkey.long_vk`) went down: save the last `clip.long_seconds`. `time`
    /// is the QPC time of the key event.
    LongKey { time: Ticks },
    /// The push-to-talk key (`audio.push_to_talk_vk`) went down: the microphone opens. `time`
    /// is the QPC time of the key event.
    TalkDown { time: Ticks },
    /// The push-to-talk key went up, or the stuck-key check of the listener found it up: the
    /// microphone closes after its release tail. `time` is the QPC time of the key event.
    TalkUp { time: Ticks },
    /// The mark key (`hotkey.bookmark_vk`, WP-MD6) went down: mark the moment `time` (the QPC
    /// time of the key event) for the next saves. It saves nothing.
    BookmarkKey { time: Ticks },
}

/// The window that has focus.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForegroundWindow {
    /// `HWND` value.
    pub hwnd: isize,
    pub pid: u32,
    /// Executable file name, for example `cs2.exe`.
    pub exe: String,
    /// Full path of the program, for example `C:\Games\Counter-Strike 2\game\bin\win64\cs2.exe`.
    /// Empty when Windows denies access to the process.
    pub path: String,
    /// True if the window covers its whole monitor (exclusive fullscreen or borderless). Each
    /// edge of the window can end up to 2 pixels before the edge of the monitor.
    pub fullscreen: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GameEvent {
    Foreground(ForegroundWindow),
    /// The process named in `GameWatcher::watch_exit` has ended.
    Exited {
        pid: u32,
    },
}
