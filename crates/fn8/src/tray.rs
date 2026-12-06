//! System tray icon state machine, tooltip formatting, menu command handling, and shell helpers.
//!
//! All state transitions, tooltip truncation, and menu dispatch live in pure functions so unit
//! tests can verify them without creating a visible tray icon or opening Explorer or an editor.

use std::fs::OpenOptions;
use std::io::Write;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::process::Command;

use crate::out::say;
use anyhow::Context;
use fn8_shell::{Tray, TrayCommand, TrayIcons};
use fn8_types::config::Config;
use fn8_types::events::RecorderState;
use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{PCWSTR, w};

static ICON_OFF: &[u8] = include_bytes!("../../../assets/tray/off.ico");
static ICON_AUTO: &[u8] = include_bytes!("../../../assets/tray/auto.ico");
static ICON_BUFFERING: &[u8] = include_bytes!("../../../assets/tray/buffering.ico");
static ICON_SAVING: &[u8] = include_bytes!("../../../assets/tray/saving.ico");
static ICON_ERROR: &[u8] = include_bytes!("../../../assets/tray/error.ico");

/// Maximum length of a Windows tray tooltip in UTF-16 code units.
///
/// `NOTIFYICONDATAW::szTip` holds 128 `u16` elements including the terminating NUL, so at most
/// 127 UTF-16 code units fit.
pub const MAX_TOOLTIP_UTF16: usize = 127;

/// Returns the embedded ICO bytes of the tray icons; `auto` is the icon of `Off` while fn8 waits
/// for a game.
pub const fn embedded_icons() -> TrayIcons {
    TrayIcons {
        off: TrayIcon::Off.ico(),
        auto: TrayIcon::Auto.ico(),
        buffering: TrayIcon::Buffering.ico(),
        saving: TrayIcon::Saving.ico(),
        error: TrayIcon::Error.ico(),
    }
}

/// The icon that the tray shows: the icon of a [`RecorderState`], or `Auto` while the buffer is
/// off and fn8 waits for a game (`design/v2/spec.md` section 17.7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayIcon {
    /// An empty square frame: the buffer is off and no game starts it.
    Off,
    /// The 4 corners of the frame of `Off`: the buffer is off and fn8 waits for a game.
    Auto,
    /// A square frame with a solid square in the center: the buffer records.
    Buffering,
    /// A solid square with a down arrow: a clip is saved.
    Saving,
    /// A solid triangle with an exclamation mark.
    Error,
}

impl TrayIcon {
    /// The embedded ICO file of the icon (`assets/tray/<name>.ico`, made by
    /// `design/v2/icons/make_icons.py`).
    pub const fn ico(self) -> &'static [u8] {
        match self {
            TrayIcon::Off => ICON_OFF,
            TrayIcon::Auto => ICON_AUTO,
            TrayIcon::Buffering => ICON_BUFFERING,
            TrayIcon::Saving => ICON_SAVING,
            TrayIcon::Error => ICON_ERROR,
        }
    }
}

/// Static run metadata used when formatting tray tooltips.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TooltipContext {
    /// Clip length in seconds.
    pub seconds: u32,
    /// Size limit of a clip in bytes (decimal megabytes: `1 MB = 1_000_000` bytes), or `None`
    /// for no size limit (Advanced: a fixed bitrate or constant quality).
    pub limit_bytes: Option<u64>,
}

/// Logical tooltip variant before length truncation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TooltipKind<'a> {
    /// The buffer is off and nothing starts it until a manual On.
    Off,
    /// The buffer is off and fn8 waits for a game (the state `Auto`).
    Auto {
        /// What fn8 waits for, for example `a game`.
        waiting_for: &'a str,
    },
    /// Buffer is running and recording packets.
    Buffering {
        /// What the buffer records, for example `Overwatch (window)`.
        label: &'a str,
        /// Human-readable audio description (from `Recorder::audio_label`).
        audio_label: &'a str,
    },
    /// Saving a clip.
    Saving,
    /// Error state with a human-readable reason.
    Error {
        /// Reason for the error.
        reason: &'a str,
    },
    /// Short notice shown when save is pressed while the buffer is off.
    BufferOffNotice,
}

/// Formats `bytes` in decimal megabytes without trailing zeros: `20_000_000` gives `"20"`,
/// `12_500_000` gives `"12.5"`.
pub fn format_limit_mb(bytes: u64) -> String {
    let text = format!("{:.2}", bytes as f64 / 1e6);
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Cleans whitespace/line breaks and truncates `text` to at most [`MAX_TOOLTIP_UTF16`] UTF-16
/// code units, appending `'…'` (U+2026) when cut.
///
/// Truncation operates on Unicode scalar values (`char`), so it never splits inside a UTF-16
/// surrogate pair. Trailing ASCII periods are stripped to match `design/spec.md` section 4.1.
pub fn truncate_tooltip(text: &str) -> String {
    let mut cleaned = String::with_capacity(text.len());
    let mut prev_space = false;
    for ch in text.chars() {
        if ch.is_control() || ch.is_whitespace() {
            if !cleaned.is_empty() && !prev_space {
                cleaned.push(' ');
                prev_space = true;
            }
        } else {
            cleaned.push(ch);
            prev_space = false;
        }
    }
    let trimmed = cleaned.trim_end_matches(|c: char| c.is_whitespace() || c == '.');
    if trimmed.encode_utf16().count() <= MAX_TOOLTIP_UTF16 {
        return trimmed.to_string();
    }

    // Reserve 1 UTF-16 code unit for the horizontal ellipsis `'…'` (U+2026).
    let budget = MAX_TOOLTIP_UTF16 - 1;
    let mut out = String::new();
    let mut utf16_len = 0usize;
    for ch in trimmed.chars() {
        let ch_utf16 = ch.len_utf16();
        if utf16_len + ch_utf16 > budget {
            break;
        }
        out.push(ch);
        utf16_len += ch_utf16;
    }
    while out.ends_with(|c: char| c.is_whitespace() || c == '.') {
        out.pop();
    }
    out.push('…');
    out
}

/// Formats the tray tooltip for `kind`, guaranteed to fit within [`MAX_TOOLTIP_UTF16`] UTF-16
/// code units.
pub fn format_tooltip(ctx: &TooltipContext, kind: &TooltipKind<'_>) -> String {
    let raw = match kind {
        TooltipKind::Off => "fn8: off".to_string(),
        TooltipKind::Auto { waiting_for } => {
            let what = waiting_for.trim();
            format!(
                "fn8: auto, waits for {}",
                if what.is_empty() { "a game" } else { what }
            )
        }
        TooltipKind::Buffering { label, audio_label } => {
            let mb = ctx.limit_bytes.map_or_else(
                || "no limit".to_string(),
                |l| format!("{} MB", format_limit_mb(l)),
            );
            if audio_label.trim().is_empty() {
                format!("fn8: buffering {} | {} s, {mb}", label.trim(), ctx.seconds)
            } else {
                format!(
                    "fn8: buffering {} | {} s, {mb} | {}",
                    label.trim(),
                    ctx.seconds,
                    audio_label.trim()
                )
            }
        }
        TooltipKind::Saving => "fn8: saving clip".to_string(),
        TooltipKind::Error { reason } => {
            let reason = reason.trim();
            if reason.is_empty() {
                "fn8: error".to_string()
            } else {
                format!("fn8: error: {reason}")
            }
        }
        TooltipKind::BufferOffNotice => "fn8: buffer is off".to_string(),
    };
    truncate_tooltip(&raw)
}

/// What a started buffer records, for the tooltip.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BufferStatus {
    /// The game and the capture mode, for example `Overwatch (window)`.
    pub label: String,
    /// Description of the active audio sources.
    pub audio_label: String,
}

/// Events fed into [`TrayStateMachine`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrayEvent {
    /// fn8 waits for a game (the text after "waiting for", for example `a game`).
    WaitingForGame(String),
    /// The buffer started (a game armed, or the user turned the buffer on).
    BufferStarted(BufferStatus),
    /// The capture changed while buffering, for example a window capture fell back to the
    /// monitor. The new label names the game and the capture mode.
    CaptureChanged {
        /// The new label.
        label: String,
    },
    /// Audio sources changed while buffering (for example, default audio device switched).
    AudioUpdated {
        /// Updated audio description.
        audio_label: String,
    },
    /// A clip save completed cleanly.
    SaveOk,
    /// A clip save failed or exceeded the size limit.
    SaveError(String),
    /// Save was requested while the buffer is off.
    SaveWhileOff,
    /// The 1-second "buffer is off" error notice finished.
    OffNoticeExpired,
    /// The video pipeline stopped and could not recover.
    VideoStopped(String),
    /// The buffer was stopped by the user.
    BufferStopped,
    /// The user requested shutdown (Quit menu or Ctrl+C).
    Quit,
}

/// Side effect to apply to [`fn8_shell::Tray`] after a [`TrayStateMachine`] transition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrayEffect {
    /// Update the icon, tooltip, status menu line, and "Buffer on" check mark.
    SetState {
        /// New recorder state.
        state: RecorderState,
        /// The icon of the state: `Auto` for an `Off` while fn8 waits for a game.
        icon: TrayIcon,
        /// Tooltip text (already truncated to [`MAX_TOOLTIP_UTF16`] UTF-16 code units).
        tooltip: String,
    },
    /// Flash the saving icon for ~1 second, then restore the current icon state.
    Flash,
}

/// Pure state machine driving the system tray icon and tooltip.
#[derive(Clone, Debug)]
pub struct TrayStateMachine {
    context: TooltipContext,
    state: RecorderState,
    tooltip: String,
    /// What fn8 waits for while the buffer is off (the state `Auto`), else `None`.
    waiting_for: Option<String>,
    label: String,
    audio_label: String,
    buffer_running: bool,
    off_notice_active: bool,
    quit_requested: bool,
    /// The reason of the last save or video error.
    error: String,
}

impl TrayStateMachine {
    /// Creates a new state machine in the `Off` state.
    pub fn new(context: TooltipContext) -> Self {
        let tooltip = format_tooltip(&context, &TooltipKind::Off);
        Self {
            context,
            state: RecorderState::Off,
            tooltip,
            waiting_for: None,
            label: String::new(),
            audio_label: String::new(),
            buffer_running: false,
            off_notice_active: false,
            quit_requested: false,
            error: String::new(),
        }
    }

    /// Uses a new clip length and size limit in the tooltip (config reload).
    pub fn set_context(&mut self, context: TooltipContext) -> Vec<TrayEffect> {
        self.context = context;
        self.refresh_buffering()
    }

    /// The reason of the error while the state is `Error` because of a save or video error,
    /// else `None`. The short "buffer is off" notice is no error.
    pub fn error(&self) -> Option<&str> {
        (self.state == RecorderState::Error && !self.off_notice_active)
            .then_some(self.error.as_str())
    }

    /// Current steady icon state.
    pub const fn state(&self) -> RecorderState {
        self.state
    }

    /// The icon of the current state: `Auto` while the buffer is off and fn8 waits for a game.
    pub const fn icon(&self) -> TrayIcon {
        match self.state {
            RecorderState::Off if self.waiting_for.is_some() => TrayIcon::Auto,
            RecorderState::Off => TrayIcon::Off,
            RecorderState::Buffering => TrayIcon::Buffering,
            RecorderState::Saving => TrayIcon::Saving,
            RecorderState::Error => TrayIcon::Error,
        }
    }

    /// Current formatted tooltip text.
    pub fn tooltip(&self) -> &str {
        &self.tooltip
    }

    /// Whether the recorder buffer is currently running.
    pub const fn is_buffer_running(&self) -> bool {
        self.buffer_running
    }

    /// Whether the "Buffer on" tray menu item is currently checked.
    pub const fn is_buffer_checked(&self) -> bool {
        matches!(self.state, RecorderState::Buffering | RecorderState::Saving)
    }

    /// Whether the temporary 1-second "buffer is off" error notice is active.
    pub const fn off_notice_active(&self) -> bool {
        self.off_notice_active
    }

    /// Whether shutdown was requested.
    pub const fn quit_requested(&self) -> bool {
        self.quit_requested
    }

    /// What the buffer records and its audio, as last reported.
    pub fn buffer_status(&self) -> BufferStatus {
        BufferStatus {
            label: self.label.clone(),
            audio_label: self.audio_label.clone(),
        }
    }

    /// Returns the initial [`TrayEffect`] to push the starting state to the tray.
    pub fn initial_effect(&self) -> TrayEffect {
        self.current_set_state()
    }

    /// Applies `event` and returns the ordered list of [`TrayEffect`]s to apply to the tray.
    pub fn on_event(&mut self, event: TrayEvent) -> Vec<TrayEffect> {
        match event {
            TrayEvent::WaitingForGame(game) => {
                self.waiting_for = Some(game);
                self.buffer_running = false;
                self.off_notice_active = false;
                self.state = RecorderState::Off;
                self.tooltip = self.off_tooltip();
                vec![self.current_set_state()]
            }
            TrayEvent::BufferStarted(status) => {
                self.waiting_for = None;
                self.buffer_running = true;
                self.off_notice_active = false;
                self.label = status.label;
                self.audio_label = status.audio_label;
                self.state = RecorderState::Buffering;
                self.tooltip = self.buffering_tooltip();
                vec![self.current_set_state()]
            }
            TrayEvent::CaptureChanged { label } => {
                self.label = label;
                self.refresh_buffering()
            }
            TrayEvent::AudioUpdated { audio_label } => {
                self.audio_label = audio_label;
                self.refresh_buffering()
            }
            TrayEvent::SaveOk => {
                if !self.buffer_running {
                    return Vec::new();
                }
                self.off_notice_active = false;
                if self.state != RecorderState::Buffering {
                    self.state = RecorderState::Buffering;
                    self.tooltip = self.buffering_tooltip();
                    vec![self.current_set_state(), TrayEffect::Flash]
                } else {
                    vec![TrayEffect::Flash]
                }
            }
            TrayEvent::SaveError(reason) => {
                self.off_notice_active = false;
                self.state = RecorderState::Error;
                self.tooltip =
                    format_tooltip(&self.context, &TooltipKind::Error { reason: &reason });
                self.error = reason;
                vec![self.current_set_state()]
            }
            TrayEvent::SaveWhileOff => {
                if !self.buffer_running && self.state == RecorderState::Off {
                    self.off_notice_active = true;
                    self.state = RecorderState::Error;
                    self.tooltip = format_tooltip(&self.context, &TooltipKind::BufferOffNotice);
                    vec![self.current_set_state()]
                } else {
                    Vec::new()
                }
            }
            TrayEvent::OffNoticeExpired => {
                if self.off_notice_active && !self.buffer_running {
                    self.off_notice_active = false;
                    self.state = RecorderState::Off;
                    self.tooltip = self.off_tooltip();
                    vec![self.current_set_state()]
                } else {
                    Vec::new()
                }
            }
            TrayEvent::VideoStopped(reason) => {
                self.buffer_running = false;
                self.off_notice_active = false;
                self.state = RecorderState::Error;
                self.tooltip =
                    format_tooltip(&self.context, &TooltipKind::Error { reason: &reason });
                self.error = reason;
                vec![self.current_set_state()]
            }
            TrayEvent::BufferStopped => {
                self.buffer_running = false;
                self.waiting_for = None;
                self.off_notice_active = false;
                self.state = RecorderState::Off;
                self.tooltip = self.off_tooltip();
                vec![self.current_set_state()]
            }
            TrayEvent::Quit => {
                self.quit_requested = true;
                Vec::new()
            }
        }
    }

    /// The tooltip of `Off`: `Auto` while fn8 waits for a game.
    fn off_tooltip(&self) -> String {
        let kind = match &self.waiting_for {
            Some(what) => TooltipKind::Auto { waiting_for: what },
            None => TooltipKind::Off,
        };
        format_tooltip(&self.context, &kind)
    }

    fn buffering_tooltip(&self) -> String {
        format_tooltip(
            &self.context,
            &TooltipKind::Buffering {
                label: &self.label,
                audio_label: &self.audio_label,
            },
        )
    }

    /// Shows the new label or audio in the tooltip if the state is Buffering.
    fn refresh_buffering(&mut self) -> Vec<TrayEffect> {
        if self.state == RecorderState::Buffering {
            self.tooltip = self.buffering_tooltip();
            vec![self.current_set_state()]
        } else {
            Vec::new()
        }
    }

    fn current_set_state(&self) -> TrayEffect {
        TrayEffect::SetState {
            state: self.state,
            icon: self.icon(),
            tooltip: self.tooltip.clone(),
        }
    }
}

/// Applies a slice of [`TrayEffect`]s to the live [`Tray`] (no-op when `--no-tray` is active).
pub fn apply_effects(tray: Option<&Tray>, effects: &[TrayEffect]) {
    let Some(tray) = tray else {
        return;
    };
    for effect in effects {
        match effect {
            TrayEffect::SetState {
                state,
                icon,
                tooltip,
            } => tray.set_state(*state, *icon == TrayIcon::Auto, tooltip),
            TrayEffect::Flash => tray.flash(),
        }
    }
}

/// Side effects triggered by [`TrayCommand`] menu selections.
///
/// Abstracted behind a trait so menu-command handling can be unit-tested with a fake recorder
/// and no OS shell calls.
pub trait MenuTarget {
    /// Queues a clip save. Returns `true` if the buffer was running, `false` if it was off.
    fn save_now(&mut self) -> bool;
    /// Stops the recorder and clears the packet ring.
    fn stop_buffer(&mut self);
    /// Starts the recorder, returning what it records on success or an error message on failure.
    fn start_buffer(&mut self) -> Result<BufferStatus, String>;
    /// Opens the clip folder in File Explorer.
    fn open_library(&mut self) -> Result<(), String>;
    /// Creates `%APPDATA%\fn8\config.toml` if missing and opens it with the default editor.
    fn open_settings(&mut self) -> Result<(), String>;
    /// Plays the error confirmation sound when sounds are enabled.
    fn play_error_sound(&mut self);
    /// True while no buffer runs and a game can start it (`Status.watching`): a manual Off
    /// then shows `Auto`.
    fn is_watching(&self) -> bool;
}

/// Dispatches one [`TrayCommand`] against `model` and `target`, returning the tray effects to apply.
pub fn handle_tray_command(
    cmd: TrayCommand,
    model: &mut TrayStateMachine,
    target: &mut dyn MenuTarget,
) -> Vec<TrayEffect> {
    match cmd {
        TrayCommand::SaveNow => {
            if target.save_now() {
                Vec::new()
            } else {
                target.play_error_sound();
                model.on_event(TrayEvent::SaveWhileOff)
            }
        }
        TrayCommand::ToggleBuffer => {
            if model.is_buffer_checked() {
                target.stop_buffer();
                if target.is_watching() {
                    model.on_event(TrayEvent::WaitingForGame("a game".into()))
                } else {
                    model.on_event(TrayEvent::BufferStopped)
                }
            } else if model.is_buffer_running() {
                // Buffer is still running (e.g. after a save error); restore the Buffering state.
                let status = model.buffer_status();
                model.on_event(TrayEvent::BufferStarted(status))
            } else {
                match target.start_buffer() {
                    Ok(status) => model.on_event(TrayEvent::BufferStarted(status)),
                    Err(reason) => {
                        target.play_error_sound();
                        model.on_event(TrayEvent::VideoStopped(reason))
                    }
                }
            }
        }
        TrayCommand::OpenLibrary => {
            if let Err(err) = target.open_library() {
                tracing::warn!(%err, "failed to open clip folder");
                say!("Cannot open the clip folder: {err}");
            }
            Vec::new()
        }
        TrayCommand::OpenSettings => {
            if let Err(err) = target.open_settings() {
                tracing::warn!(%err, "failed to open settings file");
                say!("Cannot open the settings file: {err}");
            }
            Vec::new()
        }
        TrayCommand::Quit => model.on_event(TrayEvent::Quit),
    }
}

/// Ensures `path` exists by writing `Config::default()` serialized as TOML when missing.
///
/// Never overwrites an existing file.
pub fn ensure_config_file(path: &Path) -> anyhow::Result<()> {
    if path.exists() {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("cannot make the folder {}", parent.display()))?;
    }
    let text = toml::to_string_pretty(&Config::default())
        .context("cannot serialize the default config")?;
    match OpenOptions::new().write(true).create_new(true).open(path) {
        Ok(mut file) => {
            file.write_all(text.as_bytes())
                .with_context(|| format!("cannot write {}", path.display()))?;
            Ok(())
        }
        Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
        Err(err) => Err(err).with_context(|| format!("cannot create {}", path.display())),
    }
}

/// Opens `dir` in File Explorer, creating it first if it does not exist.
pub fn open_folder_in_explorer(dir: &Path) -> anyhow::Result<()> {
    std::fs::create_dir_all(dir)
        .with_context(|| format!("cannot make the folder {}", dir.display()))?;
    Command::new("explorer.exe")
        .arg(dir)
        .spawn()
        .with_context(|| format!("cannot start explorer.exe for {}", dir.display()))?;
    Ok(())
}

/// Opens `path` with the Windows default editor on a helper STA thread so the main message loop
/// never blocks or conflicts with COM apartment mode.
///
/// Falls back to `notepad.exe` if no default editor is registered for the file extension.
pub fn open_file_in_default_editor(path: &Path) -> anyhow::Result<()> {
    let path = path.to_path_buf();
    std::thread::Builder::new()
        .name("fn8-open-settings".into())
        .spawn(move || {
            if let Err(err) = shell_open_or_notepad(&path) {
                tracing::warn!(%err, path = %path.display(), "failed to open settings file");
            }
        })
        .context("cannot start helper thread to open settings")?;
    Ok(())
}

fn shell_open_or_notepad(path: &Path) -> anyhow::Result<()> {
    // SAFETY: Standard COM STA initialization on a fresh dedicated helper thread; balanced by
    // `CoUninitialize` below when `is_ok()`.
    let com_hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };

    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: `wide` is NUL-terminated UTF-16 and lives for the duration of `ShellExecuteW`;
    // `w!("open")` is a valid static NUL-terminated wide string.
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(wide.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };

    if com_hr.is_ok() {
        // SAFETY: Paired with the successful `CoInitializeEx` on this same thread.
        unsafe { CoUninitialize() };
    }

    // Per Win32 documentation, `ShellExecuteW` returns a value > 32 on success.
    if (result.0 as isize) > 32 {
        return Ok(());
    }

    Command::new("notepad.exe")
        .arg(path)
        .spawn()
        .with_context(|| format!("cannot open {} in notepad.exe", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> TooltipContext {
        TooltipContext {
            seconds: 30,
            limit_bytes: Some(20_000_000),
        }
    }

    fn status(label: &str, audio_label: &str) -> BufferStatus {
        BufferStatus {
            label: label.into(),
            audio_label: audio_label.into(),
        }
    }

    const ALL_ICONS: [TrayIcon; 5] = [
        TrayIcon::Off,
        TrayIcon::Auto,
        TrayIcon::Buffering,
        TrayIcon::Saving,
        TrayIcon::Error,
    ];

    /// The pixels of the `size` px image of `ico` as `[r, g, b, a]`, top row first. Fails if
    /// the image is missing, not square or not a 32-bit bitmap.
    fn ico_pixels(ico: &[u8], size: u32) -> Vec<[u8; 4]> {
        let entry = fn8_shell::parse_ico_entries(ico)
            .unwrap()
            .into_iter()
            .find(|entry| entry.width == size)
            .unwrap_or_else(|| panic!("no {size} px image"));
        assert_eq!(entry.height, size, "the {size} px image is not square");
        let dib = &ico[entry.offset..entry.offset + entry.len];
        let word = |at: usize| u32::from_le_bytes([dib[at], dib[at + 1], dib[at + 2], dib[at + 3]]);
        let header = word(0) as usize;
        assert_eq!(word(4), size, "bitmap width");
        assert_eq!(word(8), size * 2, "bitmap height (color and mask)");
        assert_eq!(u16::from_le_bytes([dib[14], dib[15]]), 32, "bits per pixel");
        let size = size as usize;
        (0..size)
            .flat_map(|y| {
                // Bitmap rows run from the bottom up.
                let start = header + (size - 1 - y) * size * 4;
                dib[start..start + size * 4]
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|&[b, g, r, a]| [r, g, b, a])
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    /// The tray icon checks of `design/icons/check_icons.py` that the bytes alone decide: each
    /// icon has a square 32-bit image at 16, 20, 24 and 32 px, and no pixel has a hue.
    #[test]
    fn each_tray_icon_has_4_square_sizes_and_no_hue() {
        for icon in ALL_ICONS {
            for size in [16, 20, 24, 32] {
                let pixels = ico_pixels(icon.ico(), size);
                let hue = pixels
                    .iter()
                    .filter(|[r, g, b, _]| !(r == g && g == b))
                    .count();
                assert_eq!(hue, 0, "{icon:?} at {size} px: {hue} pixels with a hue");
                assert!(
                    pixels.iter().any(|p| p[3] == 255 && p[0] == 255),
                    "{icon:?} at {size} px has no white pixel"
                );
            }
        }
        let bytes: Vec<&[u8]> = ALL_ICONS.iter().map(|icon| icon.ico()).collect();
        for (i, a) in bytes.iter().enumerate() {
            for b in &bytes[i + 1..] {
                assert_ne!(a, b, "2 tray icons are the same file");
            }
        }
    }

    /// `Auto` is the frame of `Off` with open sides: the corners are white, the middle of each
    /// side and the center are empty, where `Off` has its white frame.
    #[test]
    fn auto_icon_is_the_4_corners_of_the_off_frame() {
        for (size, edge) in [(16usize, 1usize), (20, 1), (24, 1), (32, 2)] {
            let auto = ico_pixels(TrayIcon::Auto.ico(), size as u32);
            let off = ico_pixels(TrayIcon::Off.ico(), size as u32);
            let at = |pixels: &[[u8; 4]], x: usize, y: usize| pixels[y * size + x];
            let white = [255, 255, 255, 255];
            let (low, high, mid) = (edge, size - 1 - edge, size / 2);
            for (x, y) in [(low, low), (high, low), (high, high), (low, high)] {
                assert_eq!(at(&auto, x, y), white, "{size} px: corner {x},{y} of Auto");
                assert_eq!(at(&off, x, y), white, "{size} px: corner {x},{y} of Off");
            }
            for (x, y) in [(mid, low), (high, mid), (mid, high), (low, mid)] {
                assert_eq!(
                    at(&auto, x, y)[3],
                    0,
                    "{size} px: side {x},{y} of Auto is not open"
                );
                assert_eq!(at(&off, x, y), white, "{size} px: side {x},{y} of Off");
            }
            assert_eq!(at(&auto, mid, mid)[3], 0, "{size} px: the center of Auto");
        }
    }

    /// The state `Auto` (fn8 waits for a game) picks the 4-corner icon. It keeps it after the
    /// 1 s notice of F8, and a buffer that starts or a manual Off leaves it.
    #[test]
    fn waiting_for_a_game_picks_the_auto_icon() {
        let mut sm = TrayStateMachine::new(ctx());
        assert_eq!(sm.icon(), TrayIcon::Off);
        let fx = sm.on_event(TrayEvent::WaitingForGame("a game".into()));
        assert_eq!(sm.icon(), TrayIcon::Auto);
        assert_eq!(
            sm.icon().ico(),
            include_bytes!("../../../assets/tray/auto.ico").as_slice()
        );
        assert!(!sm.is_buffer_checked());
        assert_eq!(
            fx,
            vec![TrayEffect::SetState {
                state: RecorderState::Off,
                icon: TrayIcon::Auto,
                tooltip: "fn8: auto, waits for a game".into(),
            }]
        );
        assert_eq!(sm.initial_effect(), fx[0]);

        // F8 while fn8 waits: the Error icon for 1 s, then Auto again.
        sm.on_event(TrayEvent::SaveWhileOff);
        assert_eq!(sm.icon(), TrayIcon::Error);
        assert_eq!(sm.tooltip(), "fn8: buffer is off");
        sm.on_event(TrayEvent::OffNoticeExpired);
        assert_eq!(sm.icon(), TrayIcon::Auto);
        assert_eq!(sm.tooltip(), "fn8: auto, waits for a game");

        // A game starts the buffer; a change of the source keeps the Buffering icon.
        sm.on_event(TrayEvent::BufferStarted(status("Desktop (monitor)", "")));
        assert_eq!(sm.icon(), TrayIcon::Buffering);
        let fx = sm.on_event(TrayEvent::BufferStarted(status("Overwatch (window)", "")));
        assert!(matches!(
            fx.as_slice(),
            [TrayEffect::SetState {
                icon: TrayIcon::Buffering,
                ..
            }]
        ));

        // The game ends: Auto again. A manual Off with no game detection: Off.
        sm.on_event(TrayEvent::WaitingForGame("a game".into()));
        assert_eq!(sm.icon(), TrayIcon::Auto);
        sm.on_event(TrayEvent::BufferStopped);
        assert_eq!(sm.icon(), TrayIcon::Off);
        assert_eq!(sm.tooltip(), "fn8: off");
    }

    #[test]
    fn no_tray_cli_flag_parses() {
        let default_args = crate::cli::parse_args(std::iter::empty::<String>()).unwrap();
        assert!(!default_args.no_tray);
        let parsed = crate::cli::parse_args(["--no-tray".to_string()]).unwrap();
        assert!(parsed.no_tray);
    }

    #[test]
    fn state_machine_full_lifecycle() {
        let mut sm = TrayStateMachine::new(ctx());

        // Start: off.
        assert_eq!(sm.state(), RecorderState::Off);
        assert_eq!(sm.tooltip(), "fn8: off");
        assert!(!sm.is_buffer_running());
        assert!(!sm.is_buffer_checked());
        assert!(!sm.quit_requested());

        // Waiting for a game: still off.
        let fx = sm.on_event(TrayEvent::WaitingForGame("a game".into()));
        assert_eq!(sm.state(), RecorderState::Off);
        assert_eq!(sm.tooltip(), "fn8: auto, waits for a game");
        assert_eq!(
            fx,
            vec![TrayEffect::SetState {
                state: RecorderState::Off,
                icon: TrayIcon::Auto,
                tooltip: "fn8: auto, waits for a game".into(),
            }]
        );

        // Game armed -> buffering, the tooltip names the game and the capture mode.
        let fx = sm.on_event(TrayEvent::BufferStarted(status(
            "Overwatch (window)",
            "game audio + Discord voice + microphone",
        )));
        assert_eq!(sm.state(), RecorderState::Buffering);
        assert!(sm.is_buffer_running());
        assert!(sm.is_buffer_checked());
        assert_eq!(
            sm.tooltip(),
            "fn8: buffering Overwatch (window) | 30 s, 20 MB | game audio + Discord voice + microphone"
        );
        assert_eq!(
            fx,
            vec![TrayEffect::SetState {
                state: RecorderState::Buffering,
                icon: TrayIcon::Buffering,
                tooltip: sm.tooltip().to_string(),
            }]
        );

        // Save ok -> flash, steady state remains buffering.
        let fx = sm.on_event(TrayEvent::SaveOk);
        assert_eq!(fx, vec![TrayEffect::Flash]);
        assert_eq!(sm.state(), RecorderState::Buffering);

        // Save error -> error state naming the error, buffer still running.
        let fx = sm.on_event(TrayEvent::SaveError("the buffer has no clip yet".into()));
        assert_eq!(sm.state(), RecorderState::Error);
        assert!(sm.is_buffer_running());
        assert_eq!(sm.tooltip(), "fn8: error: the buffer has no clip yet");
        assert_eq!(
            fx,
            vec![TrayEffect::SetState {
                state: RecorderState::Error,
                icon: TrayIcon::Error,
                tooltip: "fn8: error: the buffer has no clip yet".into(),
            }]
        );

        // A later successful save restores buffering and flashes.
        let fx = sm.on_event(TrayEvent::SaveOk);
        assert_eq!(sm.state(), RecorderState::Buffering);
        assert_eq!(
            fx,
            vec![
                TrayEffect::SetState {
                    state: RecorderState::Buffering,
                    icon: TrayIcon::Buffering,
                    tooltip:
                        "fn8: buffering Overwatch (window) | 30 s, 20 MB | game audio + Discord voice + microphone"
                            .into(),
                },
                TrayEffect::Flash,
            ]
        );

        // The window capture falls back to the monitor: the tooltip says why.
        let fx = sm.on_event(TrayEvent::CaptureChanged {
            label: "Overwatch (monitor: no window frames)".into(),
        });
        assert_eq!(
            sm.tooltip(),
            "fn8: buffering Overwatch (monitor: no window frames) | 30 s, 20 MB | game audio + Discord voice + microphone"
        );
        assert_eq!(fx.len(), 1);

        // Video stopped -> error state, buffer no longer running.
        let fx = sm.on_event(TrayEvent::VideoStopped("no video packet for 2 s".into()));
        assert_eq!(sm.state(), RecorderState::Error);
        assert!(!sm.is_buffer_running());
        assert_eq!(sm.tooltip(), "fn8: error: no video packet for 2 s");
        assert_eq!(
            fx,
            vec![TrayEffect::SetState {
                state: RecorderState::Error,
                icon: TrayIcon::Error,
                tooltip: "fn8: error: no video packet for 2 s".into(),
            }]
        );

        // Buffer toggled on again -> buffering.
        let fx = sm.on_event(TrayEvent::BufferStarted(status(
            "Desktop (monitor)",
            "system audio",
        )));
        assert_eq!(sm.state(), RecorderState::Buffering);
        assert!(sm.is_buffer_running());
        assert_eq!(
            sm.tooltip(),
            "fn8: buffering Desktop (monitor) | 30 s, 20 MB | system audio"
        );
        assert_eq!(fx.len(), 1);

        // Buffer toggled off -> off.
        let fx = sm.on_event(TrayEvent::BufferStopped);
        assert_eq!(sm.state(), RecorderState::Off);
        assert!(!sm.is_buffer_running());
        assert_eq!(sm.tooltip(), "fn8: off");
        assert_eq!(
            fx,
            vec![TrayEffect::SetState {
                state: RecorderState::Off,
                icon: TrayIcon::Off,
                tooltip: "fn8: off".into(),
            }]
        );

        // Save while off -> brief error notice, then back to off.
        let fx = sm.on_event(TrayEvent::SaveWhileOff);
        assert_eq!(sm.state(), RecorderState::Error);
        assert!(sm.off_notice_active());
        assert_eq!(sm.tooltip(), "fn8: buffer is off");
        assert_eq!(
            fx,
            vec![TrayEffect::SetState {
                state: RecorderState::Error,
                icon: TrayIcon::Error,
                tooltip: "fn8: buffer is off".into(),
            }]
        );
        let fx = sm.on_event(TrayEvent::OffNoticeExpired);
        assert_eq!(sm.state(), RecorderState::Off);
        assert!(!sm.off_notice_active());
        assert_eq!(sm.tooltip(), "fn8: off");
        assert_eq!(
            fx,
            vec![TrayEffect::SetState {
                state: RecorderState::Off,
                icon: TrayIcon::Off,
                tooltip: "fn8: off".into(),
            }]
        );

        // Quit.
        let fx = sm.on_event(TrayEvent::Quit);
        assert!(fx.is_empty());
        assert!(sm.quit_requested());
    }

    #[test]
    fn tooltips_for_every_state_match_spec() {
        let c = ctx();
        assert_eq!(format_tooltip(&c, &TooltipKind::Off), "fn8: off");
        assert_eq!(
            format_tooltip(
                &c,
                &TooltipKind::Auto {
                    waiting_for: "a game"
                }
            ),
            "fn8: auto, waits for a game"
        );
        assert_eq!(
            format_tooltip(&c, &TooltipKind::Auto { waiting_for: " " }),
            "fn8: auto, waits for a game"
        );
        assert_eq!(
            format_tooltip(
                &c,
                &TooltipKind::Buffering {
                    label: "Overwatch (window)",
                    audio_label: "game audio + Discord voice + microphone"
                }
            ),
            "fn8: buffering Overwatch (window) | 30 s, 20 MB | game audio + Discord voice + microphone"
        );
        assert_eq!(
            format_tooltip(
                &c,
                &TooltipKind::Buffering {
                    label: "Overwatch (window)",
                    audio_label: ""
                }
            ),
            "fn8: buffering Overwatch (window) | 30 s, 20 MB"
        );
        assert_eq!(format_tooltip(&c, &TooltipKind::Saving), "fn8: saving clip");
        assert_eq!(
            format_tooltip(
                &c,
                &TooltipKind::Error {
                    reason: "Encoder stopped."
                }
            ),
            "fn8: error: Encoder stopped"
        );
        assert_eq!(
            format_tooltip(&c, &TooltipKind::BufferOffNotice),
            "fn8: buffer is off"
        );
    }

    #[test]
    fn tooltip_truncation_respects_utf16_limit_and_never_splits_surrogate_pairs() {
        // Exact 127 UTF-16 code units: unchanged, no ellipsis.
        let exact = "a".repeat(MAX_TOOLTIP_UTF16);
        let out = truncate_tooltip(&exact);
        assert_eq!(out, exact);
        assert_eq!(out.encode_utf16().count(), MAX_TOOLTIP_UTF16);

        // 128 UTF-16 code units: cut to 126 + '…' = 127.
        let over = "b".repeat(MAX_TOOLTIP_UTF16 + 1);
        let out = truncate_tooltip(&over);
        assert!(out.ends_with('…'));
        assert_eq!(out.encode_utf16().count(), MAX_TOOLTIP_UTF16);
        assert_eq!(out, format!("{}…", "b".repeat(MAX_TOOLTIP_UTF16 - 1)));

        // Surrogate pair right at the cut boundary: 125 ASCII + 1 astral emoji (2 UTF-16 units)
        // + more text. Total = 130 UTF-16 units. Budget before '…' is 126; 125 + 2 = 127 > 126,
        // so the emoji MUST be excluded whole (never split), giving 125 + '…' = 126 UTF-16 units.
        let boundary = format!("{}🎮xyz", "c".repeat(125));
        let out = truncate_tooltip(&boundary);
        assert!(out.ends_with('…'));
        assert!(!out.contains('🎮'));
        let units: Vec<u16> = out.encode_utf16().collect();
        assert_eq!(units.len(), 126);
        assert!(String::from_utf16(&units).is_ok());

        // Surrogate pair that DOES fit: 124 ASCII + 1 emoji (2 UTF-16) = 126, plus '…' = 127.
        let fits = format!("{}🎮xyz", "d".repeat(124));
        let out = truncate_tooltip(&fits);
        assert!(out.ends_with('…'));
        assert!(out.contains('🎮'));
        let units: Vec<u16> = out.encode_utf16().collect();
        assert_eq!(units.len(), MAX_TOOLTIP_UTF16);
        assert!(String::from_utf16(&units).is_ok());

        // All astral characters (every char is a surrogate pair = 2 UTF-16 units).
        let emojis = "🎮".repeat(100);
        let out = truncate_tooltip(&emojis);
        assert!(out.ends_with('…'));
        let units: Vec<u16> = out.encode_utf16().collect();
        assert_eq!(units.len(), MAX_TOOLTIP_UTF16);
        assert_eq!(out.chars().filter(|&c| c == '🎮').count(), 63);
        assert!(String::from_utf16(&units).is_ok());

        // Multiline error collapses cleanly into one line with no trailing period.
        let multiline = "fn8: error: line one\r\nline two.\n";
        assert_eq!(truncate_tooltip(multiline), "fn8: error: line one line two");
    }

    #[derive(Default)]
    struct FakeRecorder {
        running: bool,
        /// Game detection stays on after a manual Off (`capture.auto_buffer`).
        watching: bool,
        ring_cleared_count: usize,
        saves_requested: usize,
        start_calls: usize,
        stop_calls: usize,
        library_opens: usize,
        settings_opens: usize,
        error_sounds: usize,
        fail_next_start: Option<String>,
    }

    impl MenuTarget for FakeRecorder {
        fn save_now(&mut self) -> bool {
            if self.running {
                self.saves_requested += 1;
                true
            } else {
                false
            }
        }

        fn stop_buffer(&mut self) {
            self.stop_calls += 1;
            self.running = false;
            self.ring_cleared_count += 1;
        }

        fn start_buffer(&mut self) -> Result<BufferStatus, String> {
            self.start_calls += 1;
            if let Some(err) = self.fail_next_start.take() {
                return Err(err);
            }
            self.running = true;
            Ok(status("Overwatch (window)", "game audio + microphone"))
        }

        fn open_library(&mut self) -> Result<(), String> {
            self.library_opens += 1;
            Ok(())
        }

        fn open_settings(&mut self) -> Result<(), String> {
            self.settings_opens += 1;
            Ok(())
        }

        fn play_error_sound(&mut self) {
            self.error_sounds += 1;
        }

        fn is_watching(&self) -> bool {
            self.watching && !self.running
        }
    }

    #[test]
    fn menu_commands_control_fake_recorder() {
        let mut sm = TrayStateMachine::new(ctx());
        let mut fake = FakeRecorder::default();

        // SaveNow while off -> does not queue save, plays error sound, sets buffer-off notice.
        let fx = handle_tray_command(TrayCommand::SaveNow, &mut sm, &mut fake);
        assert_eq!(fake.saves_requested, 0);
        assert_eq!(fake.error_sounds, 1);
        assert_eq!(sm.state(), RecorderState::Error);
        assert_eq!(sm.tooltip(), "fn8: buffer is off");
        assert_eq!(fx.len(), 1);

        // Expire notice -> back to off.
        sm.on_event(TrayEvent::OffNoticeExpired);
        assert_eq!(sm.state(), RecorderState::Off);

        // ToggleBuffer while off -> starts buffer.
        let fx = handle_tray_command(TrayCommand::ToggleBuffer, &mut sm, &mut fake);
        assert!(fake.running);
        assert_eq!(fake.start_calls, 1);
        assert_eq!(sm.state(), RecorderState::Buffering);
        assert_eq!(
            fx,
            vec![TrayEffect::SetState {
                state: RecorderState::Buffering,
                icon: TrayIcon::Buffering,
                tooltip:
                    "fn8: buffering Overwatch (window) | 30 s, 20 MB | game audio + microphone"
                        .into(),
            }]
        );

        // SaveNow while buffering -> queues save, no error sound.
        let fx = handle_tray_command(TrayCommand::SaveNow, &mut sm, &mut fake);
        assert_eq!(fake.saves_requested, 1);
        assert_eq!(fake.error_sounds, 1);
        assert!(fx.is_empty());

        // Save error while running, then ToggleBuffer restores Buffering without stopping.
        sm.on_event(TrayEvent::SaveError("disk full".into()));
        assert_eq!(sm.state(), RecorderState::Error);
        let fx = handle_tray_command(TrayCommand::ToggleBuffer, &mut sm, &mut fake);
        assert!(fake.running);
        assert_eq!(fake.stop_calls, 0);
        assert_eq!(sm.state(), RecorderState::Buffering);
        assert_eq!(fx.len(), 1);

        // ToggleBuffer while buffering -> stops buffer and clears ring.
        let fx = handle_tray_command(TrayCommand::ToggleBuffer, &mut sm, &mut fake);
        assert!(!fake.running);
        assert_eq!(fake.stop_calls, 1);
        assert_eq!(fake.ring_cleared_count, 1);
        assert_eq!(sm.state(), RecorderState::Off);
        assert_eq!(
            fx,
            vec![TrayEffect::SetState {
                state: RecorderState::Off,
                icon: TrayIcon::Off,
                tooltip: "fn8: off".into(),
            }]
        );

        // With Follow games on, a manual Off shows Auto: fn8 still waits for a game.
        fake.watching = true;
        handle_tray_command(TrayCommand::ToggleBuffer, &mut sm, &mut fake);
        let fx = handle_tray_command(TrayCommand::ToggleBuffer, &mut sm, &mut fake);
        assert_eq!(
            fx,
            vec![TrayEffect::SetState {
                state: RecorderState::Off,
                icon: TrayIcon::Auto,
                tooltip: "fn8: auto, waits for a game".into(),
            }]
        );
        fake.watching = false;

        // ToggleBuffer when start fails -> error state and error sound.
        fake.fail_next_start = Some("NVENC busy".into());
        let fx = handle_tray_command(TrayCommand::ToggleBuffer, &mut sm, &mut fake);
        assert!(!fake.running);
        assert_eq!(fake.error_sounds, 2);
        assert_eq!(sm.state(), RecorderState::Error);
        assert_eq!(sm.tooltip(), "fn8: error: NVENC busy");
        assert_eq!(fx.len(), 1);

        // ToggleBuffer from Error (stopped) -> retries and succeeds.
        handle_tray_command(TrayCommand::ToggleBuffer, &mut sm, &mut fake);
        assert!(fake.running);
        assert_eq!(sm.state(), RecorderState::Buffering);

        // OpenLibrary and OpenSettings dispatch cleanly without side effects.
        handle_tray_command(TrayCommand::OpenLibrary, &mut sm, &mut fake);
        handle_tray_command(TrayCommand::OpenSettings, &mut sm, &mut fake);
        assert_eq!(fake.library_opens, 1);
        assert_eq!(fake.settings_opens, 1);

        // Quit sets quit_requested.
        handle_tray_command(TrayCommand::Quit, &mut sm, &mut fake);
        assert!(sm.quit_requested());
    }

    #[test]
    fn ensure_config_file_creates_defaults_and_preserves_existing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fn8").join("config.toml");

        assert!(!path.exists());
        ensure_config_file(&path).unwrap();
        assert!(path.exists());

        let content = std::fs::read_to_string(&path).unwrap();
        let parsed: Config = toml::from_str(&content).unwrap();
        assert_eq!(parsed, Config::default());

        // Existing file must not be overwritten.
        let custom = "[clip]\nseconds = 45\n";
        std::fs::write(&path, custom).unwrap();
        ensure_config_file(&path).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), custom);
    }
}
