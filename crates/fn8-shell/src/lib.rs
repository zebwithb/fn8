//! Tray icon, sounds, clipboard and autostart for the recorder.
//!
//! Work package WP-S1 (`docs/workplan/WP-S1.md`). Windows only.
//!
//! # API to deliver
//!
//! - `Tray::new(icons: TrayIcons, tx: Sender<TrayCommand>) -> Result<Tray, ShellError>`. Runs on the
//!   recorder main thread, which has a message loop. `TrayIcons` holds ICO bytes for each
//!   `RecorderState` (the files come from `assets/tray/` of WP-D1; the caller passes the bytes).
//!   `set_state(&self, RecorderState, tooltip: &str)`, `flash(&self)` (about 1 s).
//!   `TrayCommand::{SaveNow, ToggleBuffer, OpenLibrary, OpenSettings, Quit}`.
//! - `Sounds::new(saved_wav: &'static [u8], error_wav: &'static [u8])`, `play_saved(volume)`,
//!   `play_error(volume)`: asynchronous, never blocks the caller. Volume 0 to 100 scales the samples.
//! - `copy_file_to_clipboard(path: &Path) -> Result<(), ShellError>`: `CF_HDROP` plus
//!   `Preferred DropEffect` = copy, so Ctrl+V in Discord attaches the file.
//! - `set_start_with_windows(enabled: bool, exe: &Path) -> Result<(), ShellError>`: HKCU `Run` value `fn8`.
//! - Pure functions with tests: the `DROPFILES` buffer builder, the `Run` value string,
//!   and the volume scaling of a WAV buffer.

#![cfg(windows)]
