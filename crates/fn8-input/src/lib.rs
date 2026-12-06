//! Save hotkey and game detection.
//!
//! Work package WP-I1 (`docs/workplan/WP-I1.md`). Windows only.
//!
//! # API to deliver
//!
//! - `HotkeyListener::start(vk: u16, tx: Sender<InputEvent>) -> Result<HotkeyListener, InputError>`:
//!   own thread, message-only window (`HWND_MESSAGE`), `RegisterRawInputDevices` with
//!   `RIDEV_INPUTSINK` for the keyboard. Sends `InputEvent::SaveKey { time }` on key-down only
//!   (no auto-repeat). `set_key(&self, vk)`, `stop(self)`. Never `RegisterHotKey`, never a
//!   low-level keyboard hook, never `RIDEV_NOLEGACY`: the game must still receive the key.
//! - `GameWatcher::start(tx: Sender<GameEvent>) -> Result<GameWatcher, InputError>`:
//!   `SetWinEventHook(EVENT_SYSTEM_FOREGROUND, ..., WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS)`.
//!   Sends `GameEvent::Foreground` with the full path and the file name of the program
//!   (`QueryFullProcessImageNameW`, process opened with `PROCESS_QUERY_LIMITED_INFORMATION`
//!   only) and the fullscreen flag. The rules that decide which program is a game are in
//!   `fn8-games`.
//!   `GameWatcher::watch_exit(Option<u32>)`: `GameEvent::Exited` is sent only for the process
//!   that this call names (the armed game).
//! - Pure functions with tests: `is_fullscreen(window_rect, monitor_rect)` (each window edge
//!   can end `FULLSCREEN_SLACK_PX` = 2 pixels inside the monitor edge), and the parser for one
//!   `RAWKEYBOARD` record.

#![cfg(windows)]
#![warn(missing_docs)]

mod game_detect;
mod raw_input;
mod win_util;

use thiserror::Error;

pub use game_detect::{FULLSCREEN_SLACK_PX, GameWatcher, Rect, is_elevated, is_fullscreen};
pub use raw_input::{HotkeyListener, HotkeyState, RawKeyEvent, parse_raw_keyboard};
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
