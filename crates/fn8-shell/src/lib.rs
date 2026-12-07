//! Tray icon, sounds, clipboard and autostart for the recorder.
//!
//! Work package WP-S1 (`docs/workplan/WP-S1.md`). Windows only.
//!
//! # API to deliver
//!
//! - `Tray::new(icons: TrayIcons, tx: Sender<TrayCommand>) -> Result<Tray, ShellError>`. Runs on the
//!   recorder main thread, which has a message loop. `TrayIcons` holds ICO bytes for each
//!   `RecorderState` and `auto`, the `Off` while fn8 waits for a game (the files come from
//!   `assets/tray/`; the caller passes the bytes).
//!   `set_state(&self, RecorderState, auto: bool, tooltip: &str)`, `flash(&self)` (about 1 s),
//!   `set_buffer_mode(&self, BufferMode)` (the check mark of `Off`, `Auto` or `On`).
//!   The menu is `MENU` (`MenuLine`), `design/v2/spec.md` section 21.8: the title `fn8`
//!   (`MENU_TITLE`), `Open fn8` (the default item, bold), the group `Buffer` with the radio
//!   items `Off`, `Auto` and `On` (`BufferMode`, the one of `fn8_types::config`), `Settings`,
//!   `Restart`, `Exit`. `TrayCommand::{OpenApp, SetBuffer(BufferMode), OpenSettings, Restart,
//!   Exit}`. A left click and a double click on the icon send `OpenApp`; a right click opens
//!   the menu. Line 2 of the menu (WP-AC7, spec 20.9): `set_highlights_line(&self,
//!   Option<&str>)` shows the gray line of the highlights below the title, or removes it
//!   (`None`: `Save highlights` is off); `tray::menu_lines(highlights)` and
//!   `tray::menu_styles(&lines)` give the lines and the positions of the radio items and the
//!   default item in both states.
//! - `Sounds::new(saved_wav: &'static [u8], error_wav: &'static [u8])`, `play_saved(volume)`,
//!   `play_error(volume)`: asynchronous, never blocks the caller. Volume 0 to 100 scales the samples.
//! - `copy_file_to_clipboard(path: &Path) -> Result<(), ShellError>`: `CF_HDROP` plus
//!   `Preferred DropEffect` = copy, so Ctrl+V in Discord attaches the file.
//! - `set_start_with_windows(enabled: bool, exe: &Path) -> Result<(), ShellError>`: HKCU `Run` value `fn8`.
//! - Pure functions with tests: the `DROPFILES` buffer builder, the `Run` value string,
//!   and the volume scaling of a WAV buffer.

#![cfg(windows)]
#![deny(missing_docs)]

pub mod autostart;
pub mod clipboard;
pub mod error;
pub mod sounds;
pub mod tray;

pub use autostart::{
    RUN_SUBKEY, RUN_VALUE_NAME, delete_hkcu_key, delete_hkcu_value, format_run_value,
    is_start_with_windows_enabled, read_hkcu_string, set_start_with_windows, write_hkcu_string,
};
pub use clipboard::{
    DROPEFFECT_COPY, DROPFILES_HEADER_SIZE, PREFERRED_DROP_EFFECT_FORMAT, build_dropfiles_buffer,
    copy_file_to_clipboard, preferred_drop_effect_copy_bytes,
};
pub use error::ShellError;
pub use sounds::{Sounds, WavInfo, parse_pcm16_wav, scale_wav_volume};
pub use tray::{
    BufferMode, IcoEntry, MENU, MENU_TITLE, MenuLine, Tray, TrayCommand, TrayIcons,
    parse_ico_entries, select_best_ico_entry,
};
