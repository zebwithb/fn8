//! The requests that select the state of the buffer, from the tray (`Off`, `Auto`, `On`), from
//! `Request::SetBufferMode`, and from the switch with 2 cells of the app (`Request::SetBuffer`),
//! and their log line (`docs/workplan/WP-R3.md`, items 2, 3 and 7; `design/v2/spec.md`
//! section 21.9).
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

/// What the user asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BufferAction {
    /// Select a mode: the tray, `Request::SetBufferMode`, and the On of the switch with 2
    /// cells (`SetBuffer { on: true }` is the mode `On`).
    Mode(BufferMode),
    /// The Off of the switch with 2 cells (`SetBuffer { on: false }`), by the rules of
    /// `capture.auto_buffer` (`GameController::manual_off`).
    SwitchOff,
}

impl BufferAction {
    /// The action of `SetBuffer { on }`.
    pub fn of_switch(on: bool) -> BufferAction {
        if on {
            BufferAction::Mode(BufferMode::On)
        } else {
            BufferAction::SwitchOff
        }
    }

    fn name(self) -> &'static str {
        match self {
            BufferAction::Mode(mode) => mode_name(mode),
            BufferAction::SwitchOff => "Off (switch)",
        }
    }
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
    /// Does `action`: the game rules change, and the buffer follows them.
    fn apply(&mut self, action: BufferAction);
}

/// Why `action` changes nothing, or `None`. Uses `recording` (the real pipeline) and the mode
/// of the recorder. In the error state each request acts: it is the retry.
pub fn unchanged(action: BufferAction, recording: bool, shown: &Shown) -> Option<&'static str> {
    if matches!(shown.records, Records::Error(_)) {
        return None;
    }
    match action {
        BufferAction::Mode(BufferMode::On) if recording && shown.mode == BufferMode::On => {
            Some("the buffer records already")
        }
        BufferAction::Mode(BufferMode::Auto) if shown.mode == BufferMode::Auto => {
            Some("the buffer follows the games already")
        }
        BufferAction::Mode(BufferMode::Off) if !recording && shown.mode == BufferMode::Off => {
            Some("the buffer is off already")
        }
        BufferAction::SwitchOff if !recording => Some("no buffer runs"),
        _ => None,
    }
}

/// Handles one request. Returns its one log line.
pub fn request(control: &mut dyn BufferControl, source: Source, action: BufferAction) -> String {
    let before = control.shown();
    let start = format!("Buffer {} from {}", action.name(), source.name());
    if let Some(why) = unchanged(action, control.recording(), &before) {
        return format!("{start}: no change, {why}: {before}.");
    }
    control.apply(action);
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
        applied: Vec<BufferAction>,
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

        fn apply(&mut self, action: BufferAction) {
            self.applied.push(action);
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
                BufferAction::Mode(On),
                "Buffer On from the app: Auto (records nothing) -> On (records the desktop).",
            ),
            (
                fake(true, shown(Auto, valorant()), shown(Off, Records::Nothing)),
                Source::App,
                BufferAction::SwitchOff,
                "Buffer Off (switch) from the app: Auto (records VALORANT) -> Off (records nothing).",
            ),
            (
                fake(true, shown(On, valorant()), shown(Off, Records::Nothing)),
                Source::Tray,
                BufferAction::Mode(Off),
                "Buffer Off from the tray: On (records VALORANT) -> Off (records nothing).",
            ),
            (
                fake(false, shown(Off, Records::Nothing), shown(Auto, valorant())),
                Source::Tray,
                BufferAction::Mode(Auto),
                "Buffer Auto from the tray: Off (records nothing) -> Auto (records VALORANT).",
            ),
            (
                fake(true, shown(On, valorant()), shown(On, valorant())),
                Source::Tray,
                BufferAction::Mode(On),
                "Buffer On from the tray: no change, the buffer records already: On (records VALORANT).",
            ),
            (
                fake(
                    false,
                    shown(Off, Records::Nothing),
                    shown(Off, Records::Nothing),
                ),
                Source::App,
                BufferAction::Mode(Off),
                "Buffer Off from the app: no change, the buffer is off already: Off (records nothing).",
            ),
            (
                fake(true, shown(Auto, valorant()), shown(Auto, valorant())),
                Source::Tray,
                BufferAction::Mode(Auto),
                "Buffer Auto from the tray: no change, the buffer follows the games already: Auto (records VALORANT).",
            ),
            (
                fake(
                    false,
                    shown(Auto, Records::Nothing),
                    shown(Auto, Records::Nothing),
                ),
                Source::App,
                BufferAction::SwitchOff,
                "Buffer Off (switch) from the app: no change, no buffer runs: Auto (records nothing).",
            ),
            (
                fake(
                    false,
                    shown(On, Records::Error("No video".into())),
                    shown(On, Records::Desktop),
                ),
                Source::App,
                BufferAction::Mode(On),
                "Buffer On from the app: On (error: No video) -> On (records the desktop).",
            ),
        ];
        for (mut control, source, action, want) in cases {
            let line = request(&mut control, source, action);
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
        let line = request(&mut stale, Source::App, BufferAction::Mode(On));
        assert_eq!(stale.applied, [BufferAction::Mode(On)]);
        assert!(!line.contains("no change"), "{line}");

        let mut hidden = fake(
            true,
            shown(Off, Records::Desktop),
            shown(Off, Records::Nothing),
        );
        let line = request(&mut hidden, Source::Tray, BufferAction::Mode(Off));
        assert_eq!(hidden.applied, [BufferAction::Mode(Off)]);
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
}
