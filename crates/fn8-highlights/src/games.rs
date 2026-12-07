//! The games with a detector.

use fn8_types::config::HighlightsConfig;
use fn8_types::highlight::{DetectionState, HighlightKind};

use crate::Switches;

/// A game with a detector, and the kinds that the detector gives now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GameDetector {
    /// The name of the game as the recorder knows it (`docs/games.md`, section "Names").
    pub game: &'static str,
    /// The kinds that the detector gives now. `Ace` and `Clutch` come in step 2 (WP-AC4 measures
    /// them first). Until then, an ace in one clip has the label `5 kills`.
    pub kinds: &'static [HighlightKind],
}

/// Each game with a detector. Valorant first, Overwatch 2 after it (the owner, 2026-12-07).
const GAMES: &[GameDetector] = &[GameDetector {
    game: "VALORANT",
    kinds: &[HighlightKind::Kill, HighlightKind::Death],
}];

/// The detector of a game, by the name that the recorder knows (`Status.game`, for example
/// `VALORANT`). The compare ignores case. `None`: the game has no detector (`Not supported`).
pub fn detector_for(game: &str) -> Option<&'static GameDetector> {
    GAMES.iter().find(|g| g.game.eq_ignore_ascii_case(game))
}

/// Each game with a detector, in the order of the list `Games` of Settings > Highlights
/// (`design/v2/spec.md` section 20.4).
pub fn games() -> &'static [GameDetector] {
    GAMES
}

impl GameDetector {
    /// True if a kind that this detector gives has its switch on. False: no highlight of the
    /// game can make a clip, so fn8 does no detector work for it (section 20.4, rule 8).
    pub fn has_work(&self, switches: &Switches) -> bool {
        self.kinds.iter().any(|kind| switches.counts(*kind))
    }
}

/// What the highlights do for `game`, the game that records (`None`: no game records), with
/// the settings `config` (section 20.6). The answer is never `Lost`: the recorder gives `Lost`
/// in the place of `Watching` while the detector cannot read the picture
/// ([`crate::is_16_by_9`], [`crate::KillFeedDetector::no_detection`]).
pub fn watch_state(config: &HighlightsConfig, game: Option<&str>) -> DetectionState {
    if !config.enabled {
        return DetectionState::Off;
    }
    let Some(game) = game else {
        return DetectionState::Idle;
    };
    let Some(detector) = detector_for(game) else {
        return DetectionState::Unsupported;
    };
    if config.game_is_off(game) {
        DetectionState::GameOff
    } else if detector.has_work(&Switches::from(config)) {
        DetectionState::Watching
    } else {
        DetectionState::Idle
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valorant_has_a_detector_for_kills_and_deaths() {
        let valorant = detector_for("VALORANT").expect("Valorant has a detector");
        assert_eq!(valorant.kinds, [HighlightKind::Kill, HighlightKind::Death]);
        assert!(detector_for("Valorant").is_some());
        assert!(detector_for("Elden Ring").is_none());
        assert!(detector_for("VALORANT-Win64-Shipping").is_none());
    }

    #[test]
    fn the_state_follows_the_settings_and_the_game() {
        let off = HighlightsConfig::default();
        let on = HighlightsConfig {
            enabled: true,
            ..off.clone()
        };
        assert_eq!(watch_state(&off, Some("VALORANT")), DetectionState::Off);
        assert_eq!(watch_state(&on, None), DetectionState::Idle);
        assert_eq!(
            watch_state(&on, Some("Elden Ring")),
            DetectionState::Unsupported
        );
        assert_eq!(watch_state(&on, Some("Valorant")), DetectionState::Watching);
        let game_off = HighlightsConfig {
            games_off: vec!["valorant".into()],
            ..on.clone()
        };
        assert_eq!(
            watch_state(&game_off, Some("VALORANT")),
            DetectionState::GameOff
        );
        // Step 1 gives kills and deaths only: `Ace` and `Clutch` alone are no work.
        let no_kind = HighlightsConfig {
            multi_kill: false,
            ..on.clone()
        };
        assert_eq!(
            watch_state(&no_kind, Some("VALORANT")),
            DetectionState::Idle
        );
        let death_only = HighlightsConfig {
            death: true,
            ..no_kind
        };
        assert_eq!(
            watch_state(&death_only, Some("VALORANT")),
            DetectionState::Watching
        );
    }

    #[test]
    fn the_settings_and_the_switches_have_the_same_defaults() {
        assert_eq!(
            Switches::from(&HighlightsConfig::default()),
            Switches::default()
        );
        assert!(games().iter().all(|g| detector_for(g.game) == Some(g)));
    }
}
