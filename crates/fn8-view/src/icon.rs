//! Icon identifiers returned by `fn8-view` modules (`ui/src/lib/icons.ts`).
//!
//! `fn8-app` draws each symbol on a 16 x 16 grid and maps every variant of [`Icon`] to its
//! vector path.

/// A symbol that a view model asks the UI to draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    /// Recorder buffer is off (`state-off`).
    StateOff,
    /// Recorder waits for a game (`state-auto`).
    StateAuto,
    /// Recorder buffer is active (`state-buffering`).
    StateBuffering,
    /// Recorder saves a clip (`state-saving`).
    StateSaving,
    /// Recorder error or blocking PC check finding (`state-error`).
    StateError,
    /// Warning exclamation mark (`bang`).
    Bang,
    /// Informational mark (`info`).
    Info,
}

impl Icon {
    /// The kebab-case icon name matching `ui/src/lib/icons.ts`.
    pub const fn name(self) -> &'static str {
        match self {
            Icon::StateOff => "state-off",
            Icon::StateAuto => "state-auto",
            Icon::StateBuffering => "state-buffering",
            Icon::StateSaving => "state-saving",
            Icon::StateError => "state-error",
            Icon::Bang => "bang",
            Icon::Info => "info",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_icon_has_its_design_v2_name() {
        let pairs = [
            (Icon::StateOff, "state-off"),
            (Icon::StateAuto, "state-auto"),
            (Icon::StateBuffering, "state-buffering"),
            (Icon::StateSaving, "state-saving"),
            (Icon::StateError, "state-error"),
            (Icon::Bang, "bang"),
            (Icon::Info, "info"),
        ];
        for (icon, expected) in pairs {
            assert_eq!(icon.name(), expected);
        }
    }
}
