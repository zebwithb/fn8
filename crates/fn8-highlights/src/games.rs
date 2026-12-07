//! The games with a detector.

use fn8_types::highlight::HighlightKind;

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
}
