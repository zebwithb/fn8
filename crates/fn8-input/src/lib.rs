//! Save hotkey and game detection.
//!
//! Work package WP-I1 (`docs/workplan/WP-I1.md`), with the key chords of WP-MD1, the
//! push-to-talk key of WP-MD5 and the mark key of WP-MD6. Windows only.
//!
//! # API to deliver
//!
//! - `HotkeyListener::start(keys: HotkeyKeys, tx: Sender<InputEvent>) -> Result<HotkeyListener, InputError>`:
//!   own thread, message-only window (`HWND_MESSAGE`), `RegisterRawInputDevices` with
//!   `RIDEV_INPUTSINK` for the keyboard, and for the mouse only while a key is a mouse side
//!   button. Sends `InputEvent::SaveKey { time }` on a press of the save key,
//!   `InputEvent::LongKey { time }` on a press of the long key and
//!   `InputEvent::BookmarkKey { time }` on a press of the mark key (no auto-repeat), and
//!   `InputEvent::TalkDown { time }` / `InputEvent::TalkUp { time }` at the key-down and the
//!   key-up of the push-to-talk key (`HotkeyKeys::talk`). While that key is held, a timer
//!   checks it every 1 s and sends `TalkUp` for a lost key-up (`ChordMatcher::check_talk`).
//!   The 4 keys share one `AtomicU64` (12 bits each: an 8-bit key code and 4 modifier bits).
//!   `set_keys(&self, keys)`, `keys(&self)`, `stop(self)`. Never `RegisterHotKey`, never a
//!   low-level keyboard or mouse hook, never `RIDEV_NOLEGACY`: the game must still receive
//!   the key and the click.
//! - `ChordMatcher`: the one matcher of the key chords (`fn8_types::config::KeyChord`): a key
//!   with exactly its modifiers (Ctrl, Alt, Shift, Win), or a mouse side button. The save key,
//!   the long key, the push-to-talk key and the mark key use it.
//! - `GameWatcher::start(tx: Sender<GameEvent>) -> Result<GameWatcher, InputError>`:
//!   `SetWinEventHook(EVENT_SYSTEM_FOREGROUND, ..., WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS)`.
//!   Sends `GameEvent::Foreground` with the full path and the file name of the program
//!   (`QueryFullProcessImageNameW`, process opened with `PROCESS_QUERY_LIMITED_INFORMATION`
//!   only) and the fullscreen flag. The rules that decide which program is a game are in
//!   `fn8-games`.
//!   `GameWatcher::watch_exit(Option<u32>)`: `GameEvent::Exited` is sent only for the process
//!   that this call names (the armed game).
//! - Pure functions with tests: `is_fullscreen(window_rect, monitor_rect)` (each window edge
//!   can end `FULLSCREEN_SLACK_PX` = 2 pixels inside the monitor edge), the parser for one
//!   `RAWKEYBOARD` record, and the parser of the side buttons of one `RAWMOUSE` record.

#![cfg(windows)]
#![warn(missing_docs)]

mod chord;
mod game_detect;
mod raw_input;
mod win_util;

use thiserror::Error;

pub use chord::{ChordMatcher, HotkeyKeys, KeyRole, SIDE_VKS, parse_mouse_buttons};
pub use game_detect::{FULLSCREEN_SLACK_PX, GameWatcher, Rect, is_elevated, is_fullscreen};
pub use raw_input::{HotkeyListener, RawKeyEvent, parse_raw_keyboard};
pub use win_util::{qpc_now, qpc_to_ticks};
pub use windows::Win32::UI::Input::RAWKEYBOARD;

/// Errors returned when starting the hotkey listener or foreground game watcher.
#[derive(Debug, Error)]
pub enum InputError {
    /// Failed to spawn the background Win32 message-loop thread.
    #[error("failed to spawn input thread: {0}")]
    ThreadSpawn(#[source] std::io::Error),

    /// A Win32 API call failed during initialization.
    #[error("Win32 call `{action}` failed: {source}")]
    Win32 {
        /// Name of the Win32 function that failed.
        action: &'static str,
        /// Underlying Win32 error code.
        #[source]
        source: windows::core::Error,
    },

    /// The background thread exited before signaling initialization success or failure.
    #[error("input worker thread exited before completing startup")]
    StartupAborted,
}
