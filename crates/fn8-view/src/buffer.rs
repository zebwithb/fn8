//! The recorder status, the 3 top-bar cells `Off` / `Auto` / `On`, the `No video` info bar,
//! and the row `Now` of Settings > Games (`design/v2/spec.md` sections 17 and 21,
//! `ui/src/lib/buffer.ts`).
//!
//! Uses [`Config::clip_encode`] from `fn8-types` directly.

use fn8_types::config::{BufferMode, Config, SizeRule};
use fn8_types::events::RecorderState;
use fn8_types::ipc::{BufferHealth, Status};

use crate::format::{clip_length, limit_mb};
use crate::icon::Icon;

/// Top-bar status state (`data-state`, spec section 17.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BufferState {
    /// Buffer is off.
    Off,
    /// Waiting for a game.
    Auto,
    /// Recording into the ring buffer.
    Buffering,
    /// Writing a clip to disk.
    Saving,
    /// Recorder error state.
    Error,
}

/// Source currently recorded by the buffer (`data-source`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    /// A detected game.
    Game,
    /// The Windows desktop.
    Desktop,
}

/// Health state of the buffer (`data-health`, spec section 21.7).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Health {
    /// No video for 5 s; fn8 restarts the buffer.
    Restarting,
    /// Restart did not help; buffer stopped with `No video`.
    Stalled,
}

/// Complete view model for the top bar recorder status.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BufferView {
    /// `None` when the recorder process is not running.
    pub state: Option<BufferState>,
    /// Recorded source while buffering or saving.
    pub source: Option<Source>,
    /// Watchdog health state when restarting or stalled.
    pub health: Option<Health>,
    /// Selected cell (`Status::buffer_mode`), or `None` when the recorder is absent.
    pub mode: Option<BufferMode>,
    /// Symbol beside the status text, or `None` for the waiting mark (`Restarting`).
    pub icon: Option<Icon>,
    /// True when the `Desktop` tag renders before the text.
    pub desktop_tag: bool,
    /// Status text displayed after the symbol and tag.
    pub text: String,
    /// True when `text` is data (game name, numbers, or error) rather than UI copy.
    pub data: bool,
    /// Full accessible label (`aria-label` and hover `title`).
    pub full: String,
    /// True in the error state.
    pub error: bool,
}

/// One cell of the top-bar buffer mode control (`Off`, `Auto`, `On`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModeOption {
    /// Mode value sent to `set_buffer_mode`.
    pub value: BufferMode,
    /// Visible cell label.
    pub label: &'static str,
    /// Hover tooltip title.
    pub title: &'static str,
}

/// The 3 cells of the top bar and the tray menu, in order.
pub const MODES: [ModeOption; 3] = [
    ModeOption {
        value: BufferMode::Off,
        label: "Off",
        title: "No game starts the buffer until you select Auto or On",
    },
    ModeOption {
        value: BufferMode::Auto,
        label: "Auto",
        title: "A game with focus starts the buffer, and its exit stops it",
    },
    ModeOption {
        value: BufferMode::On,
        label: "On",
        title: "fn8 records now: the game, else the desktop",
    },
];

/// Full accessible text when the buffer is in `Auto` waiting for a game.
pub const TEXT_AUTO: &str = "Auto. The buffer starts when a game has focus.";
/// Full accessible text when the buffer is `Off`.
pub const TEXT_OFF: &str = "Off. The buffer stays off until you select Auto or On.";

/// The size rule of the config (spec section 15.5 rule 4): `"20 MB"`, `"20 Mbps"`,
/// `"Quality 80"`, or `"No limit"`.
pub fn size_rule(status: &Status, config: Option<&Config>) -> String {
    if let Some(config) = config {
        match config.clip_encode().size {
            SizeRule::Bitrate(bps) => return format!("{} Mbps", limit_mb(u64::from(bps))),
            SizeRule::Quality(quality) => return format!("Quality {quality}"),
            SizeRule::Limit(_) => {}
        }
    }
    if status.limit_bytes == 0 {
        "No limit".to_owned()
    } else {
        format!("{} MB", limit_mb(status.limit_bytes))
    }
}

/// Build the top-bar [`BufferView`] for `status` (`None`: recorder is not running).
pub fn buffer_view(status: Option<&Status>, config: Option<&Config>) -> BufferView {
    let Some(status) = status else {
        return BufferView {
            state: None,
            source: None,
            health: None,
            mode: None,
            icon: Some(Icon::StateOff),
            desktop_tag: false,
            text: "Not running".into(),
            data: false,
            full: "The recorder is not running".into(),
            error: false,
        };
    };

    let mode = status.buffer_mode;
    let records = matches!(
        status.state,
        RecorderState::Buffering | RecorderState::Saving
    );
    if records {
        let source = if status.game.is_some() {
            Source::Game
        } else {
            Source::Desktop
        };
        if status.state == RecorderState::Saving {
            return BufferView {
                state: Some(BufferState::Saving),
                source: Some(source),
                health: None,
                mode: Some(mode),
                icon: Some(Icon::StateSaving),
                desktop_tag: false,
                text: "Saving".into(),
                data: false,
                full: "Saving clip".into(),
                error: false,
            };
        }
        if matches!(status.health, BufferHealth::Restarting { .. }) {
            let subject = status.game.as_deref().unwrap_or("the desktop");
            return BufferView {
                state: Some(BufferState::Buffering),
                source: Some(source),
                health: Some(Health::Restarting),
                mode: Some(mode),
                icon: None,
                desktop_tag: false,
                text: "Restarting".into(),
                data: false,
                full: format!("No video from {subject} for 5 s. fn8 restarts the buffer."),
                error: false,
            };
        }
        let len = clip_length(status.clip_seconds);
        let rule = size_rule(status, config);
        if let Some(game) = &status.game {
            return BufferView {
                state: Some(BufferState::Buffering),
                source: Some(Source::Game),
                health: None,
                mode: Some(mode),
                icon: Some(Icon::StateBuffering),
                desktop_tag: false,
                text: format!("{game} · {len} · {rule}"),
                data: true,
                full: format!("Buffering: {game}, {len}, {rule}"),
                error: false,
            };
        }
        return BufferView {
            state: Some(BufferState::Buffering),
            source: Some(Source::Desktop),
            health: None,
            mode: Some(mode),
            icon: Some(Icon::StateBuffering),
            desktop_tag: true,
            text: format!("{len} · {rule}"),
            data: true,
            full: format!("Buffering: the desktop, {len}, {rule}"),
            error: false,
        };
    }

    if status.state == RecorderState::Error {
        let text = status.error.as_deref().unwrap_or("Error");
        let stalled = matches!(status.health, BufferHealth::Failed { .. });
        let full = if stalled {
            format!(
                "Error: {text} from {}",
                status.game.as_deref().unwrap_or("the desktop")
            )
        } else {
            format!("Error: {text}")
        };
        return BufferView {
            state: Some(BufferState::Error),
            source: None,
            health: stalled.then_some(Health::Stalled),
            mode: Some(mode),
            icon: Some(Icon::StateError),
            desktop_tag: false,
            text: text.to_owned(),
            data: true,
            full,
            error: true,
        };
    }

    if mode == BufferMode::Auto {
        return BufferView {
            state: Some(BufferState::Auto),
            source: None,
            health: None,
            mode: Some(mode),
            icon: Some(Icon::StateAuto),
            desktop_tag: false,
            text: "Auto".into(),
            data: false,
            full: TEXT_AUTO.into(),
            error: false,
        };
    }

    BufferView {
        state: Some(BufferState::Off),
        source: None,
        health: None,
        mode: Some(mode),
        icon: Some(Icon::StateOff),
        desktop_tag: false,
        text: "Off".into(),
        data: false,
        full: TEXT_OFF.into(),
        error: false,
    }
}

/// The info bar `No video` of the library (spec section 21.7): the error came from the watchdog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoVideoView {
    /// Short title from `Status::error`, for example `"No video"`.
    pub title: String,
    /// Game name and time of the error, for example `"Valorant · 21:44"`.
    pub detail: String,
    /// One-sentence tooltip explanation.
    pub tip: String,
}

/// The info bar `No video` for `status` (with the formatted time `at`), or `None` when the
/// error did not come from the watchdog.
pub fn no_video_view(status: Option<&Status>, at: &str) -> Option<NoVideoView> {
    let status = status?;
    if status.state != RecorderState::Error || !matches!(status.health, BufferHealth::Failed { .. })
    {
        return None;
    }
    let name = status.game.as_deref().unwrap_or("The desktop");
    let detail_name = status.game.as_deref().unwrap_or("Desktop");
    Some(NoVideoView {
        title: status.error.clone().unwrap_or_else(|| "No video".into()),
        detail: format!("{detail_name} · {at}"),
        tip: format!(
            "{name} gave no picture for 5 s and a restart did not help, so run the PC check."
        ),
    })
}

/// State kind of the `Now` row in Settings > Games (spec section 17.8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NowKind {
    /// Recording a game.
    Game,
    /// Recording the desktop.
    Desktop,
    /// Waiting for a game (`Auto`).
    Auto,
    /// Buffer is off or recorder is not running.
    Off,
}

/// View model for the `Now` row of Settings > Games (spec section 17.8).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NowView {
    /// Current state kind.
    pub kind: NowKind,
    /// Symbol drawn beside the row text.
    pub icon: Icon,
    /// Active game name when `kind` is [`NowKind::Game`].
    pub game: Option<String>,
    /// Tooltip explanation.
    pub tip: &'static str,
}

/// Tooltip of `Now` while recording a game.
pub const TIP_NOW_GAME: &str = "fn8 records this game now.";
/// Tooltip of `Now` while recording the desktop.
pub const TIP_NOW_DESKTOP: &str = "fn8 records the desktop now, because no game runs.";
/// Tooltip of `Now` while waiting for a game (`Auto`).
pub const TIP_NOW_AUTO: &str = "fn8 waits for a game, so use Add game if your game runs.";
/// Tooltip of `Now` when off or not running.
pub const TIP_NOW_OFF: &str = "fn8 records no game now, so use Add game if your game runs.";

/// Build the `Now` row view for `status` (`None`: recorder is not running or not read yet).
pub fn now_view(status: Option<&Status>) -> NowView {
    let icon = match status.map(|s| s.state) {
        Some(RecorderState::Buffering) => Icon::StateBuffering,
        Some(RecorderState::Saving) => Icon::StateSaving,
        Some(RecorderState::Error) => Icon::StateError,
        Some(RecorderState::Off) | None => Icon::StateOff,
    };
    if let Some(game) = status.and_then(|s| s.game.as_ref()) {
        return NowView {
            kind: NowKind::Game,
            icon,
            game: Some(game.clone()),
            tip: TIP_NOW_GAME,
        };
    }
    if matches!(
        status.map(|s| s.state),
        Some(RecorderState::Buffering | RecorderState::Saving)
    ) {
        return NowView {
            kind: NowKind::Desktop,
            icon,
            game: None,
            tip: TIP_NOW_DESKTOP,
        };
    }
    if let Some(s) = status
        && s.state == RecorderState::Off
        && s.buffer_mode == BufferMode::Auto
    {
        return NowView {
            kind: NowKind::Auto,
            icon: Icon::StateAuto,
            game: None,
            tip: TIP_NOW_AUTO,
        };
    }
    NowView {
        kind: NowKind::Off,
        icon,
        game: None,
        tip: TIP_NOW_OFF,
    }
}

#[cfg(test)]
mod tests {
    use fn8_types::config::SizeMode;

    use super::*;

    fn status_with(
        state: RecorderState,
        mode: BufferMode,
        game: Option<&str>,
        health: BufferHealth,
        error: Option<&str>,
    ) -> Status {
        Status {
            state,
            buffer_mode: mode,
            game: game.map(str::to_owned),
            clip_seconds: 30,
            limit_bytes: 20_000_000,
            health,
            error: error.map(str::to_owned),
            ..Status::default()
        }
    }

    fn assert_table_row(
        status: &Status,
        expected_mode: BufferMode,
        expected_state: Option<BufferState>,
        expected_source: Option<Source>,
        expected_health: Option<Health>,
    ) {
        let view = buffer_view(Some(status), None);
        assert_eq!(view.mode, Some(expected_mode));
        assert_eq!(view.state, expected_state);
        assert_eq!(view.source, expected_source);
        assert_eq!(view.health, expected_health);
    }

    // ---- The 10 rows of spec section 21.9 (buffer_table.json) ----

    #[test]
    fn table_row_auto() {
        let s = status_with(
            RecorderState::Off,
            BufferMode::Auto,
            None,
            BufferHealth::Idle,
            None,
        );
        assert_table_row(&s, BufferMode::Auto, Some(BufferState::Auto), None, None);
    }

    #[test]
    fn table_row_auto_game() {
        let s = status_with(
            RecorderState::Buffering,
            BufferMode::Auto,
            Some("Valorant"),
            BufferHealth::Ok,
            None,
        );
        assert_table_row(
            &s,
            BufferMode::Auto,
            Some(BufferState::Buffering),
            Some(Source::Game),
            None,
        );
    }

    #[test]
    fn table_row_on_game() {
        let s = status_with(
            RecorderState::Buffering,
            BufferMode::On,
            Some("Valorant"),
            BufferHealth::Ok,
            None,
        );
        assert_table_row(
            &s,
            BufferMode::On,
            Some(BufferState::Buffering),
            Some(Source::Game),
            None,
        );
    }

    #[test]
    fn table_row_on_desktop() {
        let s = status_with(
            RecorderState::Buffering,
            BufferMode::On,
            None,
            BufferHealth::Ok,
            None,
        );
        assert_table_row(
            &s,
            BufferMode::On,
            Some(BufferState::Buffering),
            Some(Source::Desktop),
            None,
        );
    }

    #[test]
    fn table_row_auto_desktop() {
        let s = status_with(
            RecorderState::Buffering,
            BufferMode::Auto,
            None,
            BufferHealth::Ok,
            None,
        );
        assert_table_row(
            &s,
            BufferMode::Auto,
            Some(BufferState::Buffering),
            Some(Source::Desktop),
            None,
        );
    }

    #[test]
    fn table_row_off() {
        let s = status_with(
            RecorderState::Off,
            BufferMode::Off,
            None,
            BufferHealth::Idle,
            None,
        );
        assert_table_row(&s, BufferMode::Off, Some(BufferState::Off), None, None);
    }

    #[test]
    fn table_row_saving() {
        let s = status_with(
            RecorderState::Saving,
            BufferMode::Auto,
            Some("Valorant"),
            BufferHealth::Ok,
            None,
        );
        assert_table_row(
            &s,
            BufferMode::Auto,
            Some(BufferState::Saving),
            Some(Source::Game),
            None,
        );
    }

    #[test]
    fn table_row_restarting() {
        let s = status_with(
            RecorderState::Buffering,
            BufferMode::Auto,
            Some("Valorant"),
            BufferHealth::Restarting {
                reason: "no video packet for 5 s".into(),
            },
            None,
        );
        assert_table_row(
            &s,
            BufferMode::Auto,
            Some(BufferState::Buffering),
            Some(Source::Game),
            Some(Health::Restarting),
        );
    }

    #[test]
    fn table_row_error_on() {
        let s = status_with(
            RecorderState::Error,
            BufferMode::On,
            Some("Valorant"),
            BufferHealth::Failed {
                reason: "no video".into(),
            },
            Some("No video"),
        );
        assert_table_row(
            &s,
            BufferMode::On,
            Some(BufferState::Error),
            None,
            Some(Health::Stalled),
        );
    }

    #[test]
    fn table_row_error_auto() {
        let s = status_with(
            RecorderState::Error,
            BufferMode::Auto,
            Some("Valorant"),
            BufferHealth::Failed {
                reason: "no video".into(),
            },
            Some("No video"),
        );
        assert_table_row(
            &s,
            BufferMode::Auto,
            Some(BufferState::Error),
            None,
            Some(Health::Stalled),
        );
    }

    #[test]
    fn three_cells_are_off_auto_on_in_order() {
        let labels: Vec<&str> = MODES.iter().map(|m| m.label).collect();
        assert_eq!(labels, ["Off", "Auto", "On"]);
    }

    // ---- Status text and views ----

    #[test]
    fn off_and_auto_say_what_starts_the_buffer() {
        let off = status_with(
            RecorderState::Off,
            BufferMode::Off,
            None,
            BufferHealth::Idle,
            None,
        );
        let auto = status_with(
            RecorderState::Off,
            BufferMode::Auto,
            None,
            BufferHealth::Idle,
            None,
        );
        assert_eq!(buffer_view(Some(&off), None).full, TEXT_OFF);
        assert_eq!(buffer_view(Some(&auto), None).full, TEXT_AUTO);
    }

    #[test]
    fn desktop_has_tag_and_no_name_while_game_has_name_and_no_tag() {
        let desktop = buffer_view(
            Some(&status_with(
                RecorderState::Buffering,
                BufferMode::Auto,
                None,
                BufferHealth::Ok,
                None,
            )),
            None,
        );
        assert!(desktop.desktop_tag);
        assert_eq!(desktop.text, "30 s · 20 MB");
        assert_eq!(desktop.full, "Buffering: the desktop, 30 s, 20 MB");

        let game = buffer_view(
            Some(&status_with(
                RecorderState::Buffering,
                BufferMode::Auto,
                Some("Valorant"),
                BufferHealth::Ok,
                None,
            )),
            None,
        );
        assert!(!game.desktop_tag);
        assert_eq!(game.text, "Valorant · 30 s · 20 MB");
        assert_eq!(game.full, "Buffering: Valorant, 30 s, 20 MB");
    }

    #[test]
    fn restarting_has_waiting_mark_and_stalled_error_names_the_game() {
        let restarting = buffer_view(
            Some(&status_with(
                RecorderState::Buffering,
                BufferMode::Auto,
                Some("Valorant"),
                BufferHealth::Restarting {
                    reason: "no video".into(),
                },
                None,
            )),
            None,
        );
        assert_eq!(restarting.icon, None);
        assert_eq!(restarting.text, "Restarting");
        assert_eq!(
            restarting.full,
            "No video from Valorant for 5 s. fn8 restarts the buffer."
        );

        let stalled = buffer_view(
            Some(&status_with(
                RecorderState::Error,
                BufferMode::On,
                Some("Valorant"),
                BufferHealth::Failed {
                    reason: "no video".into(),
                },
                Some("No video"),
            )),
            None,
        );
        assert_eq!(stalled.text, "No video");
        assert_eq!(stalled.full, "Error: No video from Valorant");
        assert_eq!(stalled.mode, Some(BufferMode::On));
    }

    #[test]
    fn no_video_bar_shows_only_for_watchdog_failure() {
        let stalled = status_with(
            RecorderState::Error,
            BufferMode::On,
            Some("Valorant"),
            BufferHealth::Failed {
                reason: "no video".into(),
            },
            Some("No video"),
        );
        assert_eq!(
            no_video_view(Some(&stalled), "21:44"),
            Some(NoVideoView {
                title: "No video".into(),
                detail: "Valorant · 21:44".into(),
                tip: "Valorant gave no picture for 5 s and a restart did not help, so run the PC check."
                    .into(),
            })
        );
        let encoder_err = status_with(
            RecorderState::Error,
            BufferMode::Auto,
            None,
            BufferHealth::Idle,
            Some("Encoder failed"),
        );
        assert_eq!(no_video_view(Some(&encoder_err), "21:44"), None);
        let restarting = status_with(
            RecorderState::Buffering,
            BufferMode::Auto,
            Some("Valorant"),
            BufferHealth::Restarting {
                reason: "no video".into(),
            },
            None,
        );
        assert_eq!(no_video_view(Some(&restarting), "21:44"), None);
    }

    #[test]
    fn no_recorder_gives_no_state_and_no_selected_cell() {
        let view = buffer_view(None, None);
        assert_eq!(view.state, None);
        assert_eq!(view.mode, None);
        assert_eq!(view.text, "Not running");
    }

    #[test]
    fn now_row_has_four_states() {
        let game = status_with(
            RecorderState::Buffering,
            BufferMode::Auto,
            Some("Valorant"),
            BufferHealth::Ok,
            None,
        );
        let desktop = status_with(
            RecorderState::Buffering,
            BufferMode::Auto,
            None,
            BufferHealth::Ok,
            None,
        );
        let auto = status_with(
            RecorderState::Off,
            BufferMode::Auto,
            None,
            BufferHealth::Idle,
            None,
        );
        let off = status_with(
            RecorderState::Off,
            BufferMode::Off,
            None,
            BufferHealth::Idle,
            None,
        );
        assert_eq!(now_view(Some(&game)).kind, NowKind::Game);
        assert_eq!(now_view(Some(&desktop)).kind, NowKind::Desktop);
        assert_eq!(now_view(Some(&auto)).kind, NowKind::Auto);
        assert_eq!(now_view(Some(&off)).kind, NowKind::Off);
        assert_eq!(now_view(None).kind, NowKind::Off);
    }

    #[test]
    fn clip_lengths_format_as_minutes_from_2_min_on_in_buffer_view() {
        let mut s = status_with(
            RecorderState::Buffering,
            BufferMode::Auto,
            Some("Valorant"),
            BufferHealth::Ok,
            None,
        );
        s.clip_seconds = 300;
        let view = buffer_view(Some(&s), None);
        assert_eq!(view.text, "Valorant · 5 min · 20 MB");
        assert_eq!(view.full, "Buffering: Valorant, 5 min, 20 MB");
    }

    #[test]
    fn size_rule_respects_advanced_bitrate_quality_and_no_limit() {
        let s = status_with(
            RecorderState::Buffering,
            BufferMode::Auto,
            Some("Valorant"),
            BufferHealth::Ok,
            None,
        );
        let mut cfg = Config::default();
        cfg.advanced.enabled = true;
        cfg.advanced.size_mode = SizeMode::Bitrate;
        cfg.advanced.video_bitrate = 20_000_000;
        assert_eq!(size_rule(&s, Some(&cfg)), "20 Mbps");

        cfg.advanced.size_mode = SizeMode::Quality;
        cfg.advanced.quality = 80;
        assert_eq!(size_rule(&s, Some(&cfg)), "Quality 80");

        cfg.advanced.enabled = false;
        let no_limit = Status {
            limit_bytes: 0,
            ..s
        };
        assert_eq!(size_rule(&no_limit, Some(&cfg)), "No limit");
    }

    #[test]
    fn no_video_bar_uses_desktop_when_no_game_is_named() {
        let stalled = status_with(
            RecorderState::Error,
            BufferMode::On,
            None,
            BufferHealth::Failed {
                reason: "no video".into(),
            },
            None,
        );
        let bar = no_video_view(Some(&stalled), "21:44").unwrap();
        assert_eq!(bar.title, "No video");
        assert_eq!(bar.detail, "Desktop · 21:44");
        assert!(bar.tip.starts_with("The desktop gave no picture"));
    }

    #[test]
    fn now_row_keeps_game_with_error_icon_in_error_state() {
        let err = status_with(
            RecorderState::Error,
            BufferMode::Auto,
            Some("Valorant"),
            BufferHealth::Failed {
                reason: "no video".into(),
            },
            Some("No video"),
        );
        let view = now_view(Some(&err));
        assert_eq!(view.kind, NowKind::Game);
        assert_eq!(view.icon, Icon::StateError);
        assert_eq!(view.game.as_deref(), Some("Valorant"));
    }

    #[test]
    fn non_stalled_error_omits_source_suffix() {
        let err = status_with(
            RecorderState::Error,
            BufferMode::Auto,
            Some("Valorant"),
            BufferHealth::Idle,
            Some("NVENC busy"),
        );
        let view = buffer_view(Some(&err), None);
        assert_eq!(view.state, Some(BufferState::Error));
        assert_eq!(view.health, None);
        assert_eq!(view.full, "Error: NVENC busy");
        assert!(view.error);
    }

    #[test]
    fn restarting_on_desktop_says_the_desktop() {
        let s = status_with(
            RecorderState::Buffering,
            BufferMode::On,
            None,
            BufferHealth::Restarting {
                reason: "timeout".into(),
            },
            None,
        );
        let view = buffer_view(Some(&s), None);
        assert_eq!(view.source, Some(Source::Desktop));
        assert_eq!(
            view.full,
            "No video from the desktop for 5 s. fn8 restarts the buffer."
        );
    }

    #[test]
    fn saving_status_uses_saving_icon_and_text() {
        let s = status_with(
            RecorderState::Saving,
            BufferMode::On,
            None,
            BufferHealth::Ok,
            None,
        );
        let view = buffer_view(Some(&s), None);
        assert_eq!(view.icon, Some(Icon::StateSaving));
        assert_eq!(view.text, "Saving");
        assert_eq!(view.full, "Saving clip");
        assert_eq!(view.source, Some(Source::Desktop));
    }
}
