//! System tray icon state machine, tooltip formatting, and the actions of the tray commands.
//!
//! All state transitions, tooltip truncation, and the command mapping live in pure functions
//! so unit tests can verify them without creating a visible tray icon or starting the app.

use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};

use anyhow::Context;
use fn8_shell::{BufferMode, Tray, TrayCommand, TrayIcons};
use fn8_types::events::RecorderState;
use fn8_types::highlight::DetectionState;
use fn8_types::ipc::{DiskState, Screen};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};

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
        /// The state of the highlights while a game with a detector records: the end of the
        /// tooltip (`design/v2/spec.md` section 20.9).
        highlights: Option<HighlightTip>,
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
    /// No video for 5 s: fn8 restarts the buffer (`design/v2/spec.md` section 21.8).
    Restarting {
        /// The game, or `the desktop`.
        source: &'a str,
    },
    /// The restart did not help: the state Error with the short reason `No video`.
    NoVideo {
        /// The game, or `the desktop`.
        source: &'a str,
    },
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
        TooltipKind::Buffering {
            label,
            audio_label,
            highlights,
        } => {
            let mb = ctx.limit_bytes.map_or_else(
                || "no limit".to_string(),
                |l| format!("{} MB", format_limit_mb(l)),
            );
            let data = format!(" | {}, {mb}", format_clip_length(ctx.seconds));
            match highlights {
                None if audio_label.trim().is_empty() => {
                    format!("fn8: buffering {}{data}", label.trim())
                }
                None => format!(
                    "fn8: buffering {}{data} | {}",
                    label.trim(),
                    audio_label.trim()
                ),
                Some(tip) => return buffering_with_end(label, &data, audio_label, tip.end()),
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
        TooltipKind::Restarting { source } => {
            fit_name("fn8: no video from ", source, ", restarting")
        }
        TooltipKind::NoVideo { source } => fit_name(&format!("fn8: {NO_VIDEO} from "), source, ""),
    };
    truncate_tooltip(&raw)
}

/// Formats a clip length as `"30 s"`, `"90 s"`, or whole minutes from 2 min on (`"2 min"`, `"5 min"`).
fn format_clip_length(seconds: u32) -> String {
    if seconds >= 120 && seconds.is_multiple_of(60) {
        format!("{} min", seconds / 60)
    } else {
        format!("{seconds} s")
    }
}

/// The short reason of `Status.error` after a restart that did not help (need 10 of
/// `design/v2/spec.md` section 21.14: 24 characters or fewer).
pub const NO_VIDEO: &str = "No video";

/// `before`, `name` and `after` in at most [`MAX_TOOLTIP_UTF16`] UTF-16 code units: a long
/// name is cut and ends with `…`, never the text after it.
fn fit_name(before: &str, name: &str, after: &str) -> String {
    let name = name.trim();
    let room = MAX_TOOLTIP_UTF16
        .saturating_sub(before.encode_utf16().count() + after.encode_utf16().count());
    if name.encode_utf16().count() <= room {
        return format!("{before}{name}{after}");
    }
    let mut cut = String::new();
    let mut used = 0;
    for ch in name.chars() {
        if used + ch.len_utf16() > room.saturating_sub(1) {
            break;
        }
        cut.push(ch);
        used += ch.len_utf16();
    }
    format!("{before}{}…{after}", cut.trim_end())
}

/// What the tooltip of a game that records says about the highlights (section 20.9).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HighlightTip {
    /// fn8 watches the game: the tooltip ends with `, highlights on`.
    On,
    /// The detection stopped: the tooltip ends with `, no highlight detection`.
    NoDetection,
}

impl HighlightTip {
    /// The tip of the state of the highlights while the buffer records a game, or `None`.
    pub fn of(state: DetectionState) -> Option<HighlightTip> {
        match state {
            DetectionState::Watching => Some(HighlightTip::On),
            DetectionState::Lost => Some(HighlightTip::NoDetection),
            _ => None,
        }
    }

    /// The end of the tooltip.
    pub fn end(self) -> &'static str {
        match self {
            HighlightTip::On => ", highlights on",
            HighlightTip::NoDetection => ", no highlight detection",
        }
    }
}

/// `text` cut to at most `room` UTF-16 code units: a cut text ends with `…`.
fn cut_text(text: &str, room: usize) -> String {
    if text.encode_utf16().count() <= room {
        return text.to_owned();
    }
    let mut cut = String::new();
    let mut used = 0;
    for ch in text.chars() {
        if used + ch.len_utf16() > room.saturating_sub(1) {
            break;
        }
        cut.push(ch);
        used += ch.len_utf16();
    }
    if room > 0 {
        cut = cut.trim_end().to_owned();
        cut.push('…');
    }
    cut
}

/// The tooltip of a buffer with the end of the highlights: `fn8: buffering <label> | 30 s,
/// 20 MB | <audio><end>` in at most [`MAX_TOOLTIP_UTF16`] UTF-16 code units. The end is
/// never cut: the audio part is cut first, then the name of the game (section 20.9, rule 4).
fn buffering_with_end(label: &str, data: &str, audio: &str, end: &str) -> String {
    const BEFORE: &str = "fn8: buffering ";
    const SEP: &str = " | ";
    let label = label.trim();
    let audio = audio.trim();
    let len = |text: &str| text.encode_utf16().count();
    let fixed = len(BEFORE) + len(data) + len(end);
    let room = MAX_TOOLTIP_UTF16.saturating_sub(fixed);
    if audio.is_empty() || len(label) + len(SEP) + len(audio) <= room {
        let audio_part = if audio.is_empty() {
            String::new()
        } else {
            format!("{SEP}{audio}")
        };
        if len(label) + len(&audio_part) <= room {
            return format!("{BEFORE}{label}{data}{audio_part}{end}");
        }
    }
    // The name keeps up to 24 characters before the audio part is cut.
    let label_room = len(label).min(HIGHLIGHT_NAME_CHARS).min(room);
    let audio_room = room.saturating_sub(label_room + len(SEP));
    if !audio.is_empty() && audio_room >= 2 {
        let audio = cut_text(audio, audio_room);
        let label = cut_text(label, room - len(SEP) - len(&audio));
        return format!("{BEFORE}{label}{data}{SEP}{audio}{end}");
    }
    format!("{BEFORE}{}{data}{end}", cut_text(label, room))
}

/// A name of a game in the line of the highlights of the menu keeps this many characters; a
/// longer name is cut with `…` (WP-AC7, part 6.1).
pub const HIGHLIGHT_NAME_CHARS: usize = 24;

/// `name` in at most [`HIGHLIGHT_NAME_CHARS`] characters: a longer name ends with `…`.
fn short_name(name: &str) -> String {
    let name = name.trim();
    if name.chars().count() <= HIGHLIGHT_NAME_CHARS {
        return name.to_owned();
    }
    let mut short: String = name.chars().take(HIGHLIGHT_NAME_CHARS - 1).collect();
    short = short.trim_end().to_owned();
    short.push('…');
    short
}

/// Line 2 of the tray menu (`design/v2/spec.md` section 20.9 and 21.8): gray, no click,
/// only while `Save highlights` is on (`None` for the state `Off`). `game`: the game that
/// records.
pub fn highlights_line(state: DetectionState, game: Option<&str>) -> Option<String> {
    let name = short_name(game.unwrap_or("the game"));
    match state {
        DetectionState::Off => None,
        DetectionState::Idle => Some("Highlights: on".to_owned()),
        DetectionState::Watching => Some(format!("Highlights: watching {name}")),
        DetectionState::Lost => Some(format!("Highlights: no detection in {name}")),
        DetectionState::Unsupported => Some(format!("Highlights: not in {name}")),
        DetectionState::GameOff => Some(format!("Highlights: off for {name}")),
    }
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
    /// No video for 5 s: fn8 restarts the buffer. The icon of Buffering stays; only the
    /// tooltip says it (`design/v2/spec.md` section 21.8, rule 1).
    Restarting {
        /// The game, or `the desktop`.
        source: String,
    },
    /// The restart did not help: the state Error with [`NO_VIDEO`].
    NoVideo {
        /// The game, or `the desktop`.
        source: String,
    },
    /// The buffer was stopped by the user.
    BufferStopped,
}

/// Side effect to apply to [`fn8_shell::Tray`] after a [`TrayStateMachine`] transition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrayEffect {
    /// Update the icon and the tooltip.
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
    /// Show line 2 of the menu with this text, or remove it (`None`).
    HighlightsLine(Option<String>),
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
    /// The reason of the last save or video error.
    error: String,
    /// The end of the tooltip of the buffer of a game: the state of the highlights.
    highlights: Option<HighlightTip>,
    /// Line 2 of the menu.
    highlights_line: Option<String>,
    /// The state of the drive of the clip folder (WP-MD2): `low` and `full` start the
    /// tooltips of Off, Auto and Buffering.
    disk: DiskState,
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
            error: String::new(),
            highlights: None,
            highlights_line: None,
            disk: DiskState::Ok,
        }
    }

    /// Uses a new clip length and size limit in the tooltip (config reload).
    pub fn set_context(&mut self, context: TooltipContext) -> Vec<TrayEffect> {
        self.context = context;
        self.refresh_buffering()
    }

    /// The state of the highlights: line 2 of the menu (`None`: no line) and the end of the
    /// tooltip of the buffer (`None`: no end). No state of the highlights changes the icon
    /// (`design/v2/spec.md` section 20.9, rule 3).
    pub fn set_highlights(
        &mut self,
        line: Option<String>,
        tip: Option<HighlightTip>,
    ) -> Vec<TrayEffect> {
        let mut effects = Vec::new();
        if line != self.highlights_line {
            self.highlights_line = line.clone();
            effects.push(TrayEffect::HighlightsLine(line));
        }
        if tip != self.highlights {
            self.highlights = tip;
            effects.extend(self.refresh_buffering());
        }
        effects
    }

    /// The state of the drive of the clip folder. A change shows in the tooltip of Off, Auto
    /// and Buffering at once (`fn8: disk low | buffering …`). No state of the drive changes
    /// the icon.
    pub fn set_disk(&mut self, disk: DiskState) -> Vec<TrayEffect> {
        if disk == self.disk {
            return Vec::new();
        }
        self.disk = disk;
        match self.state {
            RecorderState::Buffering => self.refresh_buffering(),
            RecorderState::Off => {
                self.tooltip = self.off_tooltip();
                vec![self.current_set_state()]
            }
            RecorderState::Saving | RecorderState::Error => Vec::new(),
        }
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

    /// Whether the temporary 1-second "buffer is off" error notice is active.
    pub const fn off_notice_active(&self) -> bool {
        self.off_notice_active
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
            TrayEvent::Restarting { source } => {
                self.buffer_running = true;
                self.waiting_for = None;
                self.off_notice_active = false;
                self.state = RecorderState::Buffering;
                self.tooltip =
                    format_tooltip(&self.context, &TooltipKind::Restarting { source: &source });
                vec![self.current_set_state()]
            }
            TrayEvent::NoVideo { source } => {
                self.buffer_running = false;
                self.off_notice_active = false;
                self.state = RecorderState::Error;
                self.tooltip =
                    format_tooltip(&self.context, &TooltipKind::NoVideo { source: &source });
                self.error = NO_VIDEO.into();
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
        }
    }

    /// The tooltip of `Off`: `Auto` while fn8 waits for a game.
    fn off_tooltip(&self) -> String {
        let kind = match &self.waiting_for {
            Some(what) => TooltipKind::Auto { waiting_for: what },
            None => TooltipKind::Off,
        };
        self.with_disk(format_tooltip(&self.context, &kind))
    }

    fn buffering_tooltip(&self) -> String {
        self.with_disk(format_tooltip(
            &self.context,
            &TooltipKind::Buffering {
                label: &self.label,
                audio_label: &self.audio_label,
                highlights: self.highlights,
            },
        ))
    }

    /// `tooltip` with the state of the drive at its start when the drive is low or full:
    /// `fn8: disk low | buffering …`, cut to [`MAX_TOOLTIP_UTF16`].
    fn with_disk(&self, tooltip: String) -> String {
        let word = match self.disk {
            DiskState::Ok => return tooltip,
            DiskState::Low => "disk low",
            DiskState::Full => "disk full",
        };
        let rest = tooltip.strip_prefix("fn8: ").unwrap_or(&tooltip);
        truncate_tooltip(&format!("fn8: {word} | {rest}"))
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
            TrayEffect::HighlightsLine(line) => tray.set_highlights_line(line.as_deref()),
        }
    }
}

/// What the recorder does for one tray command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayAction {
    /// Show the window of the app: on `screen`, or on the screen that it shows (`None`). The
    /// running app gets `Event::ShowWindow`; else fn8 starts `fn8-ui.exe` ([`start_app`]).
    Open(Option<Screen>),
    /// A request for the buffer mode (`control::request` from the tray).
    Buffer(BufferMode),
    /// The recorder starts again: this process ends, and a new one starts after it.
    Restart,
    /// The recorder ends, and the app closes (`Event::Exit`).
    Exit,
}

/// The action of `cmd`. `Settings` opens the window on Settings, never `config.toml`.
pub fn tray_action(cmd: TrayCommand) -> TrayAction {
    match cmd {
        TrayCommand::OpenApp => TrayAction::Open(None),
        TrayCommand::OpenSettings => TrayAction::Open(Some(Screen::Settings)),
        TrayCommand::SetBuffer(mode) => TrayAction::Buffer(mode),
        TrayCommand::Restart => TrayAction::Restart,
        TrayCommand::Exit => TrayAction::Exit,
    }
}

/// The file name of the app, in the folder of `fn8.exe`.
pub const APP_EXE: &str = "fn8-ui.exe";

/// The flags of `fn8-ui.exe` that open it on `screen`.
pub fn app_args(screen: Option<Screen>) -> &'static [&'static str] {
    match screen {
        None => &[],
        Some(Screen::Library) => &["--screen", "library"],
        Some(Screen::Settings) => &["--screen", "settings"],
    }
}

/// Lets the window of the app take the focus: a click in the tray gave fn8 that right, and
/// the app (a new process, or the running one after `Event::ShowWindow`) needs it.
pub fn allow_app_focus() {
    // SAFETY: a plain call without pointers; it fails when fn8 has no right to give.
    if let Err(err) = unsafe { AllowSetForegroundWindow(ASFW_ANY) } {
        tracing::debug!("AllowSetForegroundWindow: {err}");
    }
}

/// Starts `fn8-ui.exe` from the folder of `exe` (this `fn8.exe`) with the flags of
/// [`app_args`]. A running app gets the start as a second copy: it brings its window to the
/// front and exits.
pub fn start_app(exe: &Path, screen: Option<Screen>) -> anyhow::Result<()> {
    let app = exe.with_file_name(APP_EXE);
    let cwd = exe
        .parent()
        .and_then(Path::parent)
        .unwrap_or_else(|| Path::new("."));
    Command::new(&app)
        .args(app_args(screen))
        .current_dir(cwd)
        .creation_flags(CREATE_NO_WINDOW.0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .with_context(|| format!("cannot start {}", app.display()))?;
    Ok(())
}

/// Sets the check mark of the tray (no-op when `--no-tray` is active).
pub fn show_mode(tray: Option<&Tray>, mode: BufferMode) {
    if let Some(tray) = tray {
        tray.set_buffer_mode(mode);
    }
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
        assert_eq!(
            sm.tooltip(),
            "fn8: buffering Desktop (monitor) | 30 s, 20 MB | system audio"
        );
        assert_eq!(fx.len(), 1);

        // Buffer toggled off -> off.
        let fx = sm.on_event(TrayEvent::BufferStopped);
        assert_eq!(sm.state(), RecorderState::Off);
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
                    audio_label: "game audio + Discord voice + microphone",
                    highlights: None,
                }
            ),
            "fn8: buffering Overwatch (window) | 30 s, 20 MB | game audio + Discord voice + microphone"
        );
        assert_eq!(
            format_tooltip(
                &c,
                &TooltipKind::Buffering {
                    label: "Overwatch (window)",
                    audio_label: "",
                    highlights: None,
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

    /// WP-R3, acceptance 5: each tray command maps to its action. `Settings` opens the
    /// window on Settings (never `config.toml`), and each state of the buffer is its own
    /// request.
    #[test]
    fn each_tray_command_maps_to_its_action() {
        assert_eq!(tray_action(TrayCommand::OpenApp), TrayAction::Open(None));
        assert_eq!(
            tray_action(TrayCommand::OpenSettings),
            TrayAction::Open(Some(Screen::Settings))
        );
        assert_eq!(
            app_args(Some(Screen::Settings)),
            ["--screen", "settings"].as_slice()
        );
        assert!(app_args(None).is_empty());
        for mode in [BufferMode::Off, BufferMode::Auto, BufferMode::On] {
            assert_eq!(
                tray_action(TrayCommand::SetBuffer(mode)),
                TrayAction::Buffer(mode)
            );
        }
        assert_eq!(tray_action(TrayCommand::Restart), TrayAction::Restart);
        assert_eq!(tray_action(TrayCommand::Exit), TrayAction::Exit);
    }

    /// Need 15 of spec section 21.14: during a restart the icon of Buffering stays and the
    /// tooltip says it; after a restart that did not help, the icon of Error, the tooltip
    /// with the game, and the short reason `No video` (24 characters or fewer). A long name
    /// is cut, not the end of the text.
    #[test]
    fn restarting_and_no_video_keep_the_icon_and_say_it_in_the_tooltip() {
        let mut sm = TrayStateMachine::new(ctx());
        sm.on_event(TrayEvent::BufferStarted(status("VALORANT (window)", "")));
        let fx = sm.on_event(TrayEvent::Restarting {
            source: "VALORANT".into(),
        });
        assert_eq!(
            fx,
            vec![TrayEffect::SetState {
                state: RecorderState::Buffering,
                icon: TrayIcon::Buffering,
                tooltip: "fn8: no video from VALORANT, restarting".into(),
            }]
        );
        assert_eq!(sm.error(), None);
        sm.on_event(TrayEvent::NoVideo {
            source: "the desktop".into(),
        });
        assert_eq!(sm.icon(), TrayIcon::Error);
        assert_eq!(sm.tooltip(), "fn8: No video from the desktop");
        assert_eq!(sm.error(), Some(NO_VIDEO));
        assert!(NO_VIDEO.chars().count() <= 24);

        let long = "G".repeat(200);
        let tip = format_tooltip(&ctx(), &TooltipKind::Restarting { source: &long });
        assert_eq!(tip.encode_utf16().count(), MAX_TOOLTIP_UTF16);
        assert!(tip.ends_with("…, restarting"), "{tip}");
    }

    /// WP-AC7, test 5: the 5 lines of the highlights (spec 20.9), the cut of a long name, no
    /// line with `Save highlights` off.
    #[test]
    fn the_line_of_the_highlights_has_5_texts_and_cuts_a_long_name() {
        let game = Some("VALORANT");
        assert_eq!(highlights_line(DetectionState::Off, game), None);
        assert_eq!(
            highlights_line(DetectionState::Idle, None).as_deref(),
            Some("Highlights: on")
        );
        assert_eq!(
            highlights_line(DetectionState::Watching, game).as_deref(),
            Some("Highlights: watching VALORANT")
        );
        assert_eq!(
            highlights_line(DetectionState::Lost, game).as_deref(),
            Some("Highlights: no detection in VALORANT")
        );
        assert_eq!(
            highlights_line(DetectionState::Unsupported, Some("Elden Ring")).as_deref(),
            Some("Highlights: not in Elden Ring")
        );
        assert_eq!(
            highlights_line(DetectionState::GameOff, game).as_deref(),
            Some("Highlights: off for VALORANT")
        );
        // 24 characters stay whole; 25 are cut to 24 with `…`.
        let exact = "A".repeat(HIGHLIGHT_NAME_CHARS);
        assert_eq!(
            highlights_line(DetectionState::Watching, Some(&exact)).unwrap(),
            format!("Highlights: watching {exact}")
        );
        let long = "The Legend of a Very Long Game Name";
        let line = highlights_line(DetectionState::Lost, Some(long)).unwrap();
        assert_eq!(line, "Highlights: no detection in The Legend of a Very Lo…");
        let name = line.trim_start_matches("Highlights: no detection in ");
        assert_eq!(name.chars().count(), HIGHLIGHT_NAME_CHARS);
    }

    /// WP-AC7, test 5: the 2 tooltips of a game that records end with the state of the
    /// highlights and stay inside 127 characters: the name and the audio are cut, never the
    /// end. No state of the highlights changes the icon.
    #[test]
    fn the_tooltips_of_the_highlights_keep_their_end_inside_127_characters() {
        let c = ctx();
        let tip = |label: &str, audio: &str, tip| {
            format_tooltip(
                &c,
                &TooltipKind::Buffering {
                    label,
                    audio_label: audio,
                    highlights: Some(tip),
                },
            )
        };
        assert_eq!(
            tip("VALORANT (window)", "game audio", HighlightTip::On),
            "fn8: buffering VALORANT (window) | 30 s, 20 MB | game audio, highlights on"
        );
        assert_eq!(
            tip("VALORANT (window)", "", HighlightTip::NoDetection),
            "fn8: buffering VALORANT (window) | 30 s, 20 MB, no highlight detection"
        );
        let long_name = "N".repeat(200);
        let long_audio =
            "game audio + Discord voice (Discord.exe) + music (Spotify.exe) + microphone";
        for (label, audio) in [
            (long_name.as_str(), long_audio),
            (long_name.as_str(), ""),
            ("VALORANT (window)", &*"a".repeat(300)),
        ] {
            for (which, end) in [
                (HighlightTip::On, ", highlights on"),
                (HighlightTip::NoDetection, ", no highlight detection"),
            ] {
                let text = tip(label, audio, which);
                assert!(text.encode_utf16().count() <= MAX_TOOLTIP_UTF16, "{text}");
                assert!(text.ends_with(end), "{text}");
                assert!(text.starts_with("fn8: buffering "), "{text}");
                assert!(text.contains(" | 30 s, 20 MB"), "{text}");
            }
        }
        // A short name stays whole when the audio is cut.
        let text = tip("VALORANT (window)", &"a".repeat(300), HighlightTip::On);
        assert!(
            text.starts_with("fn8: buffering VALORANT (window) | "),
            "{text}"
        );

        // The state machine: the line and the end change, the icon does not.
        let mut sm = TrayStateMachine::new(c.clone());
        sm.on_event(TrayEvent::BufferStarted(status("VALORANT (window)", "")));
        let icon = sm.icon();
        let fx = sm.set_highlights(
            highlights_line(DetectionState::Watching, Some("VALORANT")),
            HighlightTip::of(DetectionState::Watching),
        );
        assert_eq!(
            fx[0],
            TrayEffect::HighlightsLine(Some("Highlights: watching VALORANT".into()))
        );
        assert_eq!(
            sm.tooltip(),
            "fn8: buffering VALORANT (window) | 30 s, 20 MB, highlights on"
        );
        assert_eq!(sm.icon(), icon);
        assert!(
            sm.set_highlights(
                highlights_line(DetectionState::Watching, Some("VALORANT")),
                HighlightTip::of(DetectionState::Watching),
            )
            .is_empty()
        );
        sm.set_highlights(None, None);
        assert_eq!(
            sm.tooltip(),
            "fn8: buffering VALORANT (window) | 30 s, 20 MB"
        );
    }

    /// WP-MD2: a low or full drive starts the tooltip of Off, Auto and Buffering, at once and
    /// with no new icon; a save and an error keep their own tooltip.
    #[test]
    fn the_tooltip_names_a_low_or_full_disk() {
        let mut sm = TrayStateMachine::new(ctx());
        sm.on_event(TrayEvent::WaitingForGame("a game".into()));
        let fx = sm.set_disk(DiskState::Low);
        assert_eq!(sm.tooltip(), "fn8: disk low | auto, waits for a game");
        assert_eq!(
            fx,
            [TrayEffect::SetState {
                state: RecorderState::Off,
                icon: TrayIcon::Auto,
                tooltip: "fn8: disk low | auto, waits for a game".into(),
            }]
        );
        // The same state again: nothing.
        assert!(sm.set_disk(DiskState::Low).is_empty());

        sm.on_event(TrayEvent::BufferStarted(status("VALORANT (window)", "")));
        assert_eq!(
            sm.tooltip(),
            "fn8: disk low | buffering VALORANT (window) | 30 s, 20 MB"
        );
        sm.set_disk(DiskState::Full);
        assert_eq!(
            sm.tooltip(),
            "fn8: disk full | buffering VALORANT (window) | 30 s, 20 MB"
        );
        assert_eq!(sm.icon(), TrayIcon::Buffering);

        // A long tooltip stays within the limit.
        sm.on_event(TrayEvent::AudioUpdated {
            audio_label: "a".repeat(300),
        });
        assert!(sm.tooltip().starts_with("fn8: disk full | buffering"));
        assert!(sm.tooltip().encode_utf16().count() <= MAX_TOOLTIP_UTF16);

        // An error keeps its tooltip; room again gives the plain tooltip.
        sm.on_event(TrayEvent::SaveError("disk full".into()));
        assert!(sm.set_disk(DiskState::Ok).is_empty());
        assert_eq!(sm.tooltip(), "fn8: error: disk full");
        sm.on_event(TrayEvent::BufferStopped);
        assert_eq!(sm.tooltip(), "fn8: off");
    }

    #[test]
    fn tooltip_formats_minutes_from_two_minutes_on() {
        assert_eq!(format_clip_length(30), "30 s");
        assert_eq!(format_clip_length(60), "60 s");
        assert_eq!(format_clip_length(90), "90 s");
        assert_eq!(format_clip_length(120), "2 min");
        assert_eq!(format_clip_length(150), "150 s");
        assert_eq!(format_clip_length(180), "3 min");
        assert_eq!(format_clip_length(240), "4 min");
        assert_eq!(format_clip_length(300), "5 min");
        let tip = format_tooltip(
            &TooltipContext {
                seconds: 300,
                limit_bytes: Some(50_000_000),
            },
            &TooltipKind::Buffering {
                label: "VALORANT (window)",
                audio_label: "",
                highlights: None,
            },
        );
        assert_eq!(tip, "fn8: buffering VALORANT (window) | 5 min, 50 MB");
    }
}
