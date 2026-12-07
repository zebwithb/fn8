//! The requests that select the state of the buffer (`Off`, `Auto`, `On`), from the tray and
//! from the 3 cells of the app (`Request::SetBufferMode`, and `Request::SetBuffer` of older
//! apps: `on` is `On`, else `Off`), and their log line (`docs/workplan/WP-R3.md`, items 2, 3
//! and 7; `design/v2/spec.md` section 21.9).
//!
//! Each request writes exactly one line: where it came from, the state before and after, or
//! why it changed nothing. The decision uses the real pipeline ([`BufferControl::recording`])
//! and the mode of the recorder, never the tray: a tray that shows another state than the
//! pipeline cannot make a click do nothing without a trace.

use std::fmt;

use fn8_types::config::BufferMode;
use fn8_types::events::RecorderState;
use fn8_types::ipc::Status;

/// Where a request came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// The tray menu of `fn8.exe`.
    Tray,
    /// The app (`Request::SetBufferMode`, `Request::SetBuffer`).
    App,
}

impl Source {
    fn name(self) -> &'static str {
        match self {
            Source::Tray => "the tray",
            Source::App => "the app",
        }
    }
}

/// The mode of `Request::SetBuffer { on }`: `On`, else `Off`.
pub fn mode_of_switch(on: bool) -> BufferMode {
    if on { BufferMode::On } else { BufferMode::Off }
}

fn mode_name(mode: BufferMode) -> &'static str {
    match mode {
        BufferMode::Off => "Off",
        BufferMode::Auto => "Auto",
        BufferMode::On => "On",
    }
}

/// What the buffer records, read from a [`Status`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Records {
    /// Nothing.
    Nothing,
    /// The game (its name).
    Game(String),
    /// The desktop.
    Desktop,
    /// Nothing, in the error state with its reason.
    Error(String),
}

/// The state that the app and the tray show (`design/v2/spec.md` section 21.9): the selected
/// mode and what records.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    /// `Status.buffer_mode`: the bullet of the tray and the cell of the window.
    pub mode: BufferMode,
    /// What records.
    pub records: Records,
}

impl Shown {
    /// The state of `status`.
    pub fn of(status: &Status) -> Shown {
        let records = match status.state {
            RecorderState::Buffering | RecorderState::Saving => match &status.game {
                Some(game) => Records::Game(game.clone()),
                None => Records::Desktop,
            },
            RecorderState::Error => Records::Error(status.error.clone().unwrap_or_default()),
            RecorderState::Off => Records::Nothing,
        };
        Shown {
            mode: status.buffer_mode,
            records,
        }
    }
}

impl fmt::Display for Shown {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mode = mode_name(self.mode);
        match &self.records {
            Records::Nothing => write!(f, "{mode} (records nothing)"),
            Records::Game(game) => write!(f, "{mode} (records {game})"),
            Records::Desktop => write!(f, "{mode} (records the desktop)"),
            Records::Error(reason) => write!(f, "{mode} (error: {reason})"),
        }
    }
}

/// The parts of the recorder that a request uses. The live recorder and the tests implement
/// it.
pub trait BufferControl {
    /// True while a recorder runs: the real pipeline, not the tray.
    fn recording(&self) -> bool;
    /// The state that the app and the tray show now.
    fn shown(&self) -> Shown;
    /// Selects `mode`: the game rules change, and the buffer follows them.
    fn apply(&mut self, mode: BufferMode);
}

/// Why selecting `mode` changes nothing, or `None`. Uses `recording` (the real pipeline) and
/// the mode of the recorder. In the error state each request acts: it is the retry.
pub fn unchanged(mode: BufferMode, recording: bool, shown: &Shown) -> Option<&'static str> {
    if matches!(shown.records, Records::Error(_)) || shown.mode != mode {
        return None;
    }
    match mode {
        BufferMode::On if recording => Some("the buffer records already"),
        BufferMode::Auto => Some("the buffer follows the games already"),
        BufferMode::Off if !recording => Some("the buffer is off already"),
        _ => None,
    }
}

/// Handles one request. Returns its one log line.
pub fn request(control: &mut dyn BufferControl, source: Source, mode: BufferMode) -> String {
    let before = control.shown();
    let start = format!("Buffer {} from {}", mode_name(mode), source.name());
    if let Some(why) = unchanged(mode, control.recording(), &before) {
        return format!("{start}: no change, {why}: {before}.");
    }
    control.apply(mode);
    let after = control.shown();
    format!("{start}: {before} -> {after}.")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A recorder whose pipeline can differ from what it shows, as the tray could before.
    struct Fake {
        recording: bool,
        shown: Shown,
        applied: Vec<BufferMode>,
        /// The state after an apply.
        next: Shown,
    }

    impl BufferControl for Fake {
        fn recording(&self) -> bool {
            self.recording
        }

        fn shown(&self) -> Shown {
            self.shown.clone()
        }

        fn apply(&mut self, mode: BufferMode) {
            self.applied.push(mode);
            self.shown = self.next.clone();
            self.recording = matches!(self.next.records, Records::Game(_) | Records::Desktop);
        }
    }

    fn shown(mode: BufferMode, records: Records) -> Shown {
        Shown { mode, records }
    }

    fn fake(recording: bool, now: Shown, next: Shown) -> Fake {
        Fake {
            recording,
            shown: now,
            applied: Vec::new(),
            next,
        }
    }

    use BufferMode::{Auto, Off, On};

    /// Acceptance 2: each request writes exactly one line with its source, the state before
    /// and after, or the reason of no change.
    #[test]
    fn each_request_writes_one_line_with_its_reason() {
        let valorant = || Records::Game("VALORANT".into());
        let cases = [
            (
                fake(
                    false,
                    shown(Auto, Records::Nothing),
                    shown(On, Records::Desktop),
                ),
                Source::App,
                On,
                "Buffer On from the app: Auto (records nothing) -> On (records the desktop).",
            ),
            (
                fake(true, shown(On, valorant()), shown(Off, Records::Nothing)),
                Source::App,
                mode_of_switch(false),
                "Buffer Off from the app: On (records VALORANT) -> Off (records nothing).",
            ),
            (
                fake(true, shown(On, valorant()), shown(Off, Records::Nothing)),
                Source::Tray,
                Off,
                "Buffer Off from the tray: On (records VALORANT) -> Off (records nothing).",
            ),
            (
                fake(false, shown(Off, Records::Nothing), shown(Auto, valorant())),
                Source::Tray,
                Auto,
                "Buffer Auto from the tray: Off (records nothing) -> Auto (records VALORANT).",
            ),
            (
                fake(true, shown(On, valorant()), shown(On, valorant())),
                Source::Tray,
                On,
                "Buffer On from the tray: no change, the buffer records already: On (records VALORANT).",
            ),
            (
                fake(
                    false,
                    shown(Off, Records::Nothing),
                    shown(Off, Records::Nothing),
                ),
                Source::App,
                Off,
                "Buffer Off from the app: no change, the buffer is off already: Off (records nothing).",
            ),
            (
                fake(true, shown(Auto, valorant()), shown(Auto, valorant())),
                Source::Tray,
                Auto,
                "Buffer Auto from the tray: no change, the buffer follows the games already: Auto (records VALORANT).",
            ),
            (
                fake(
                    false,
                    shown(Off, Records::Nothing),
                    shown(Off, Records::Nothing),
                ),
                Source::App,
                mode_of_switch(false),
                "Buffer Off from the app: no change, the buffer is off already: Off (records nothing).",
            ),
            (
                fake(
                    false,
                    shown(On, Records::Error("No video".into())),
                    shown(On, Records::Desktop),
                ),
                Source::App,
                mode_of_switch(true),
                "Buffer On from the app: On (error: No video) -> On (records the desktop).",
            ),
        ];
        for (mut control, source, mode, want) in cases {
            let line = request(&mut control, source, mode);
            assert_eq!(line, want);
            assert!(!line.contains('\n'), "one line: {line}");
            let acted = !line.contains("no change");
            assert_eq!(control.applied.len(), usize::from(acted), "{line}");
        }
    }

    /// Item 3: the decision uses the real pipeline. A request for On while the mode says On,
    /// but no recorder runs, starts the buffer. A request for Off while a recorder runs, but
    /// the mode says Off, stops it.
    #[test]
    fn the_decision_uses_the_pipeline_not_the_shown_state() {
        let mut stale = fake(
            false,
            shown(On, Records::Nothing),
            shown(On, Records::Desktop),
        );
        let line = request(&mut stale, Source::App, On);
        assert_eq!(stale.applied, [On]);
        assert!(!line.contains("no change"), "{line}");

        let mut hidden = fake(
            true,
            shown(Off, Records::Desktop),
            shown(Off, Records::Nothing),
        );
        let line = request(&mut hidden, Source::Tray, Off);
        assert_eq!(hidden.applied, [Off]);
        assert!(!line.contains("no change"), "{line}");
    }

    /// The bullet of the tray is the mode of `Status`, and what records comes from its state.
    #[test]
    fn the_shown_state_comes_from_the_status() {
        let status = |state, mode, game: Option<&str>| Status {
            state,
            buffer_mode: mode,
            game: game.map(str::to_owned),
            error: (state == RecorderState::Error).then(|| "No video".to_owned()),
            ..Status::default()
        };
        let cases = [
            (
                status(RecorderState::Off, Auto, None),
                shown(Auto, Records::Nothing),
            ),
            (
                status(RecorderState::Off, Off, None),
                shown(Off, Records::Nothing),
            ),
            (
                status(RecorderState::Buffering, Auto, Some("VALORANT")),
                shown(Auto, Records::Game("VALORANT".into())),
            ),
            (
                status(RecorderState::Buffering, On, None),
                shown(On, Records::Desktop),
            ),
            (
                status(RecorderState::Saving, On, None),
                shown(On, Records::Desktop),
            ),
            (
                status(RecorderState::Error, On, None),
                shown(On, Records::Error("No video".into())),
            ),
        ];
        for (status, want) in cases {
            assert_eq!(Shown::of(&status), want, "{status:?}");
        }
    }

    /// WP-U11 acceptance 2, the table of `design/v2/spec.md` section 21.9: each row is a
    /// `Status`, and the bullet of the tray menu is its `buffer_mode`, also while a game or
    /// the desktop records in `Auto`, during `Restarting` and in the error state. The rows go
    /// to `ui/src/lib/fixtures/buffer_table.json` (`FN8_UPDATE_FIXTURES=1` writes it), and
    /// `bun test` (`ui/src/lib/buffer.test.ts`) gives the same status to the top bar, which
    /// must select the same cell.
    #[test]
    fn the_table_of_section_21_9_selects_the_same_cell_in_the_tray_and_the_window() {
        use fn8_types::ipc::BufferHealth;

        let base = Status {
            clip_seconds: 30,
            limit_bytes: 20_000_000,
            encoder: "h264_nvenc 1600x900 60 fps 4.94 Mbps".into(),
            version: "0.1.240".into(),
            ..Status::default()
        };
        let row = |state, mode, game: Option<&str>| Status {
            state,
            buffer_mode: mode,
            game: game.map(str::to_owned),
            watching: state == RecorderState::Off && mode == Auto,
            health: if matches!(state, RecorderState::Buffering | RecorderState::Saving) {
                BufferHealth::Ok
            } else {
                BufferHealth::Idle
            },
            ..base.clone()
        };
        let restarting = Status {
            health: BufferHealth::Restarting {
                reason: "no video packet for 5 s".into(),
            },
            buffer_restarts: 1,
            ..row(RecorderState::Buffering, On, Some("Valorant"))
        };
        let failed = |mode| Status {
            error: Some("No video".into()),
            health: BufferHealth::Failed {
                reason: "no video packet for 5 s after a restart".into(),
            },
            buffer_restarts: 1,
            ..row(RecorderState::Error, mode, Some("Valorant"))
        };
        let rows = [
            ("auto", row(RecorderState::Off, Auto, None), Auto),
            (
                "auto_game",
                row(RecorderState::Buffering, Auto, Some("Valorant")),
                Auto,
            ),
            (
                "on_game",
                row(RecorderState::Buffering, On, Some("Valorant")),
                On,
            ),
            ("on_desktop", row(RecorderState::Buffering, On, None), On),
            (
                "auto_desktop",
                row(RecorderState::Buffering, Auto, None),
                Auto,
            ),
            ("off", row(RecorderState::Off, Off, None), Off),
            (
                "saving",
                row(RecorderState::Saving, Auto, Some("Valorant")),
                Auto,
            ),
            ("restarting", restarting, On),
            ("error_on", failed(On), On),
            ("error_auto", failed(Auto), Auto),
        ];
        let mut table = Vec::new();
        for (name, status, bullet) in rows {
            assert_eq!(Shown::of(&status).mode, bullet, "{name}");
            table.push(serde_json::json!({ "row": name, "status": status, "bullet": bullet }));
        }

        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../ui/src/lib/fixtures/buffer_table.json");
        let expected = serde_json::to_string_pretty(&table).unwrap() + "\n";
        if std::env::var_os("FN8_UPDATE_FIXTURES").is_some_and(|v| v == "1") {
            std::fs::write(&path, &expected).unwrap();
        }
        let actual = std::fs::read_to_string(&path)
            .unwrap_or_default()
            .replace("\r\n", "\n");
        assert!(
            actual == expected,
            "buffer_table.json is out of date: run `FN8_UPDATE_FIXTURES=1 cargo test -p fn8 table_of_section_21_9`"
        );
    }
}
