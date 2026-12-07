//! The requests that turn the buffer on or off, from the tray (`Off`, `Auto`, `On`) and from
//! the switch of the app (`Request::SetBuffer`), and their log line (`docs/workplan/WP-R3.md`,
//! items 2, 3 and 7).
//!
//! Each request writes exactly one line: where it came from, the state before and after, or
//! why it changed nothing. The decision uses the real pipeline ([`BufferControl::recording`]),
//! never the tray: a tray that shows another state than the pipeline cannot make a click do
//! nothing without a trace.

use std::fmt;

use fn8_shell::BufferMode;
use fn8_types::events::RecorderState;
use fn8_types::ipc::Status;

/// Where a request came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// The tray menu of `fn8.exe`.
    Tray,
    /// The switch in the top bar of the app (`Request::SetBuffer`).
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
    /// Record now: tray `On`, or the switch of the app to on. The game that the user turned
    /// off, the game with focus, else the desktop.
    On,
    /// The switch of the app to off (the rules of WP-G3): with `capture.auto_buffer` the game
    /// that runs does not start the buffer again until it closes; without it, nothing starts
    /// the buffer until a manual On.
    Off,
    /// Tray `Off`: no buffer, and no game starts it until `Auto` or `On`.
    OffUntilOn,
    /// Tray `Auto`: the buffer follows the games. A game that runs records, else fn8 waits.
    Auto,
}

impl BufferAction {
    /// The action of a tray item.
    pub fn of_mode(mode: BufferMode) -> BufferAction {
        match mode {
            BufferMode::Off => BufferAction::OffUntilOn,
            BufferMode::Auto => BufferAction::Auto,
            BufferMode::On => BufferAction::On,
        }
    }

    fn name(self) -> &'static str {
        match self {
            BufferAction::On => "On",
            BufferAction::Off | BufferAction::OffUntilOn => "Off",
            BufferAction::Auto => "Auto",
        }
    }
}

/// The state that the top bar of the app and the tray show (`design/v2/spec.md` section
/// 17.3), read from a [`Status`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shown {
    /// No buffer, and no game starts it.
    Off,
    /// No buffer, and the next game starts it.
    Auto,
    /// The buffer records the game (its name), or the desktop (`None`).
    On(Option<String>),
    /// The error state with its reason.
    Error(String),
}

impl Shown {
    /// The state of `status`.
    pub fn of(status: &Status) -> Shown {
        match status.state {
            RecorderState::Buffering | RecorderState::Saving => Shown::On(status.game.clone()),
            RecorderState::Error => Shown::Error(status.error.clone().unwrap_or_default()),
            RecorderState::Off if status.watching => Shown::Auto,
            RecorderState::Off => Shown::Off,
        }
    }

    /// The item of the tray with the check mark: the same word as the top bar. The error
    /// state shows `Off`, as the first cell of the switch does (rule 4 of section 17.4).
    pub fn mode(&self) -> BufferMode {
        match self {
            Shown::On(_) => BufferMode::On,
            Shown::Auto => BufferMode::Auto,
            Shown::Off | Shown::Error(_) => BufferMode::Off,
        }
    }
}

impl fmt::Display for Shown {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Shown::Off => f.write_str("Off"),
            Shown::Auto => f.write_str("Auto (waits for a game)"),
            Shown::On(Some(game)) => write!(f, "On ({game})"),
            Shown::On(None) => f.write_str("On (the desktop)"),
            Shown::Error(reason) => write!(f, "Error ({reason})"),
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

/// Why `action` changes nothing, or `None`. Uses `recording` (the real pipeline) for `On`,
/// and the shown state for the other actions while no recorder runs.
pub fn unchanged(action: BufferAction, recording: bool, shown: &Shown) -> Option<&'static str> {
    match (action, recording, shown) {
        (BufferAction::On, true, _) => Some("the buffer records already"),
        (BufferAction::Off | BufferAction::OffUntilOn, false, Shown::Off) => {
            Some("the buffer is off already")
        }
        (BufferAction::Auto, false, Shown::Auto) => Some("fn8 waits for a game already"),
        _ => None,
    }
}

/// Handles one request. Returns its one log line.
pub fn request(control: &mut dyn BufferControl, source: Source, action: BufferAction) -> String {
    let before = control.shown();
    let start = format!("Buffer {} from {}", action.name(), source.name());
    if let Some(why) = unchanged(action, control.recording(), &before) {
        return format!("{start}: no change, {why} ({before}).");
    }
    control.apply(action);
    let after = control.shown();
    format!("{start}: {before} -> {after}.")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A recorder whose shown state can differ from its pipeline, as the tray could before.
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
            self.recording = matches!(self.next, Shown::On(_));
        }
    }

    fn fake(recording: bool, shown: Shown, next: Shown) -> Fake {
        Fake {
            recording,
            shown,
            applied: Vec::new(),
            next,
        }
    }

    /// Acceptance 2: each request writes exactly one line with its source, the state before
    /// and after, or the reason of no change.
    #[test]
    fn each_request_writes_one_line_with_its_reason() {
        let valorant = || Shown::On(Some("VALORANT".into()));
        let cases = [
            (
                fake(false, Shown::Auto, Shown::On(None)),
                Source::App,
                BufferAction::On,
                "Buffer On from the app: Auto (waits for a game) -> On (the desktop).",
            ),
            (
                fake(true, valorant(), Shown::Off),
                Source::App,
                BufferAction::Off,
                "Buffer Off from the app: On (VALORANT) -> Off.",
            ),
            (
                fake(true, valorant(), Shown::Off),
                Source::Tray,
                BufferAction::OffUntilOn,
                "Buffer Off from the tray: On (VALORANT) -> Off.",
            ),
            (
                fake(false, Shown::Off, valorant()),
                Source::Tray,
                BufferAction::Auto,
                "Buffer Auto from the tray: Off -> On (VALORANT).",
            ),
            (
                fake(true, valorant(), valorant()),
                Source::Tray,
                BufferAction::On,
                "Buffer On from the tray: no change, the buffer records already (On (VALORANT)).",
            ),
            (
                fake(false, Shown::Off, Shown::Off),
                Source::Tray,
                BufferAction::OffUntilOn,
                "Buffer Off from the tray: no change, the buffer is off already (Off).",
            ),
            (
                fake(false, Shown::Auto, Shown::Auto),
                Source::Tray,
                BufferAction::Auto,
                "Buffer Auto from the tray: no change, fn8 waits for a game already (Auto (waits for a game)).",
            ),
            (
                fake(false, Shown::Error("no video packet for 5 s".into()), Shown::Auto),
                Source::App,
                BufferAction::On,
                "Buffer On from the app: Error (no video packet for 5 s) -> Auto (waits for a game).",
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

    /// Item 3: the decision uses the real pipeline. A request for On while the shown state
    /// says the buffer records, but no recorder runs, starts the buffer. A request for On
    /// while a recorder runs, but the shown state says Off, changes nothing and says why.
    #[test]
    fn the_decision_uses_the_pipeline_not_the_shown_state() {
        let mut stale = fake(false, Shown::On(None), Shown::On(None));
        let line = request(&mut stale, Source::App, BufferAction::On);
        assert_eq!(stale.applied, [BufferAction::On]);
        assert!(!line.contains("no change"), "{line}");

        let mut hidden = fake(true, Shown::Off, Shown::Off);
        let line = request(&mut hidden, Source::Tray, BufferAction::On);
        assert!(hidden.applied.is_empty());
        assert!(line.contains("the buffer records already"), "{line}");
    }

    /// The tray shows the same word as the top bar of the app for each status.
    #[test]
    fn the_tray_mode_is_the_word_of_the_top_bar() {
        let status = |state, watching, game: Option<&str>| Status {
            state,
            watching,
            game: game.map(str::to_owned),
            ..Status::default()
        };
        let cases = [
            (status(RecorderState::Off, true, None), BufferMode::Auto),
            (status(RecorderState::Off, false, None), BufferMode::Off),
            (
                status(RecorderState::Buffering, false, Some("VALORANT")),
                BufferMode::On,
            ),
            (status(RecorderState::Buffering, false, None), BufferMode::On),
            (status(RecorderState::Saving, false, None), BufferMode::On),
            (status(RecorderState::Error, false, None), BufferMode::Off),
        ];
        for (status, mode) in cases {
            assert_eq!(Shown::of(&status).mode(), mode, "{status:?}");
        }
    }
}
