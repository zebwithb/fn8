//! The games with a detector.

use fn8_types::Ticks;
use fn8_types::config::HighlightsConfig;
use fn8_types::highlight::{DetectionState, HighlightKind};

use crate::Switches;
use crate::region::{Cut, FEED_REGION, PicturePart, SAMPLE_INTERVAL};

/// The detector code of a game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DetectorKind {
    /// [`crate::KillFeedDetector`]: the kill feed of Valorant.
    KillFeed,
    /// [`crate::OverwatchDetector`]: the multi-kill line and the death box of Overwatch 2.
    Overwatch,
}

/// A game with a detector: the kinds that the detector gives now, the parts of the picture
/// that it reads, and the time between 2 samples. The recorder takes the parts and the
/// interval from here ([`detector_for`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GameDetector {
    /// The name of the game as the recorder knows it (`docs/games.md`, section "Names").
    pub game: &'static str,
    /// The kinds that the detector gives now. `Ace` and `Clutch` come in step 2 (WP-AC4 measures
    /// them first). Until then, an ace in one clip has the label `5 kills`.
    pub kinds: &'static [HighlightKind],
    /// The parts of the frame that the detector reads, 1 to [`crate::MAX_PARTS`]: the recorder
    /// copies no other pixel of the frame for this game. A sample has one picture of each
    /// part, in this order, of one frame.
    pub parts: &'static [PicturePart],
    /// The time between 2 samples that the rule expects. The detector uses the capture times,
    /// so a sample that is late or missing is not an error.
    pub interval: Ticks,
    /// The detector code of the game.
    pub(crate) detector: DetectorKind,
}

/// The most parts of the frame that a detector reads.
pub const MAX_PARTS: usize = 4;

/// The kill feed region of Valorant (x 0.68 to 1.00, y 0.07 to 0.42), each value rounded down.
const VALORANT_PARTS: &[PicturePart] = &[PicturePart {
    name: "kill feed",
    cut: Cut::Down(FEED_REGION),
}];

/// The 2 parts of Overwatch 2 with the yes of the owner (2026-12-09, research document
/// section 45): the notice part (x 0.390 to 0.610, y 0.675 to 0.858: 422x198 at (749, 729) at
/// 1080p) and the band part (x 0.660 to 0.941, y 0.100 to 0.1454: 540x49 at (1267, 108)).
const OVERWATCH_PARTS: &[PicturePart] = &[
    PicturePart {
        name: "notice",
        cut: Cut::Nearest([0.39, 0.675, 0.61, 0.858]),
    },
    PicturePart {
        name: "band",
        cut: Cut::Nearest([0.66, 0.1, 0.941, 0.1454]),
    },
];

/// Each game with a detector. Valorant first, Overwatch 2 after it (the owner, 2026-12-07).
///
/// Overwatch 2 (`Overwatch`, the name of `crates/fn8-games/index.toml`): the detector follows
/// the multi-kill line of the game ("Follow the game: a clip when the game shows DOUBLE KILL or
/// more", the owner, 2026-12-08). A line of the level L gives L highlights `Kill`, and a kill
/// also counts when a teammate made the last hit. fn8 sees no single kill in this game: the
/// game shows no line for it, and the single `Kill` (a final blow of the player) needs a name
/// test that is not built. A death box gives `Death`. The game text must be English. 4 samples
/// each second ("Yes, 4 times each second", the owner, 2026-12-09).
const GAMES: &[GameDetector] = &[
    GameDetector {
        game: "VALORANT",
        kinds: &[HighlightKind::Kill, HighlightKind::Death],
        parts: VALORANT_PARTS,
        interval: SAMPLE_INTERVAL,
        detector: DetectorKind::KillFeed,
    },
    GameDetector {
        game: "Overwatch",
        kinds: &[HighlightKind::Kill, HighlightKind::Death],
        parts: OVERWATCH_PARTS,
        interval: Ticks::from_millis(250),
        detector: DetectorKind::Overwatch,
    },
];

/// The detector of a game, by the name that the recorder knows (`Status.game`, for example
/// `VALORANT` or `Overwatch`). The compare ignores case. `None`: the game has no detector
/// (`Not supported`).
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

    /// WP-AC19, test 11: 2 games. Overwatch 2 gives `Kill` and `Death` from 2 parts, 4 times
    /// each second; the rectangles are the rectangles of the yes of the owner (the cutter of the
    /// reference: each edge rounded to the nearest pixel). Valorant keeps its kill feed region.
    #[test]
    fn overwatch_reads_2_parts_4_times_each_second() {
        assert_eq!(games().len(), 2);
        assert_eq!(games()[0].game, "VALORANT");
        let overwatch = detector_for("Overwatch").expect("Overwatch has a detector");
        assert_eq!(games()[1], *overwatch);
        assert_eq!(overwatch.kinds, [HighlightKind::Kill, HighlightKind::Death]);
        assert_eq!(overwatch.interval, Ticks::from_millis(250));
        assert_eq!(overwatch.detector, DetectorKind::Overwatch);
        let rect = |part: &PicturePart, w, h| {
            let r = part.pixels(w, h);
            (r.width, r.height, r.x, r.y)
        };
        let [notice, band] = overwatch.parts else {
            panic!("2 parts: {:?}", overwatch.parts);
        };
        assert_eq!((notice.name, band.name), ("notice", "band"));
        assert_eq!(rect(notice, 1920, 1080), (422, 198, 749, 729));
        assert_eq!(rect(band, 1920, 1080), (540, 49, 1267, 108));
        assert_eq!(rect(notice, 2560, 1440), (564, 264, 998, 972));
        assert_eq!(rect(band, 2560, 1440), (719, 65, 1690, 144));

        let valorant = detector_for("VALORANT").unwrap();
        assert_eq!(valorant.interval, Ticks::from_millis(500));
        let [feed] = valorant.parts else {
            panic!("1 part: {:?}", valorant.parts);
        };
        assert_eq!(rect(feed, 1920, 1080), (614, 378, 1305, 75));
        assert_eq!(rect(feed, 2560, 1440), (819, 504, 1740, 100));
        assert!(
            games()
                .iter()
                .all(|g| (1..=MAX_PARTS).contains(&g.parts.len()))
        );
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
