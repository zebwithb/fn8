//! The view rules of Highlights (`design/v2/spec.md` section 20, `ui/src/lib/highlights.ts`).
//!
//! Covers card labels, Settings > Highlights kind and game rows, top-bar status signs, the
//! `No detection` info bar, cap meter formatting, and library tab visibility. Engine rules
//! (`HighlightLabel::text`, `HighlightsConfig::game_is_off`, `LibraryClip::list`,
//! `fn8_ui::highlights::expires_room`, `fn8_ui::highlights::EXPIRES_ROOM_CLIPS`,
//! `fn8_library::Library::expiring_highlights`) come directly from Rust.

use std::collections::HashSet;

use fn8_types::config::HighlightsConfig;
use fn8_types::events::RecorderState;
use fn8_types::highlight::{DetectionState, HighlightKind, HighlightsStatus, LostReason};
use fn8_types::ipc::Status;
use fn8_ui::{HighlightGame, LibraryClip};

use crate::format::{gb, limit_gb, time_of_day};

/// The label text of a clip card (`"Ace"`, `"3 kills"`, etc.), or `None` for a clip with no label.
pub fn card_label(clip: &LibraryClip) -> Option<String> {
    clip.highlight
        .as_ref()
        .and_then(|h| h.label)
        .map(|label| label.text())
}

/// One switch row in Settings > Highlights.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KindRow {
    /// Every kill of the player.
    Kill,
    /// Two or more kills combined into one clip.
    MultiKill,
    /// Five kills in one round.
    Ace,
    /// Round win as the last living player.
    Clutch,
    /// Death of the player.
    Death,
}

/// Display name and tooltip for one [`KindRow`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KindRowMeta {
    /// Switch identifier.
    pub key: KindRow,
    /// Visible row name.
    pub name: &'static str,
    /// Tooltip explanation.
    pub tip: &'static str,
}

/// The rows of the highlight kinds in section order (spec sections 20.4 and 20.10).
pub const KIND_ROWS: [KindRowMeta; 5] = [
    KindRowMeta {
        key: KindRow::Kill,
        name: "Kill",
        tip: "Each kill of yours is in a clip.",
    },
    KindRowMeta {
        key: KindRow::MultiKill,
        name: "Multi-kill",
        tip: "2 or more kills in the length of 1 clip: fn8 keeps 1 clip that counts them.",
    },
    KindRowMeta {
        key: KindRow::Ace,
        name: "Ace",
        tip: "You kill each of the 5 enemies in one round.",
    },
    KindRowMeta {
        key: KindRow::Clutch,
        name: "Clutch",
        tip: "You win a round as the last player of your team who is alive.",
    },
    KindRowMeta {
        key: KindRow::Death,
        name: "Death",
        tip: "Your own death, so that you can see how it happened.",
    },
];

/// The kind rows to show for the detectors in `games` (WP-AC8 decision 1): a row shows only if
/// at least one detector provides that kind (`Kill` enables both `Kill` and `Multi-kill`).
pub fn kind_rows(games: &[HighlightGame]) -> Vec<KindRow> {
    let kinds: HashSet<HighlightKind> = games
        .iter()
        .flat_map(|game| game.kinds.iter().copied())
        .collect();
    KIND_ROWS
        .iter()
        .map(|row| row.key)
        .filter(|&key| match key {
            KindRow::Kill | KindRow::MultiKill => kinds.contains(&HighlightKind::Kill),
            KindRow::Ace => kinds.contains(&HighlightKind::Ace),
            KindRow::Clutch => kinds.contains(&HighlightKind::Clutch),
            KindRow::Death => kinds.contains(&HighlightKind::Death),
        })
        .collect()
}

/// State of a row in the Settings > Highlights `Games` list (`data-detect`, spec section 20.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Detect {
    /// Supported and enabled; not currently watching.
    Ready,
    /// Currently watching this recording game.
    Watching,
    /// Recording game lost detection (wrong aspect ratio or black bars).
    Lost,
    /// Recording game has no detector.
    Unsupported,
    /// User turned highlights off for this game.
    Off,
}

/// One row of the `Games` list in Settings > Highlights.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameRow {
    /// Game name as the recorder knows it.
    pub name: String,
    /// Detection state of the row.
    pub detect: Detect,
    /// True when this game is currently recording.
    pub records: bool,
    /// True when the row switch is on.
    pub on: bool,
    /// True when the row switch is disabled (unsupported game).
    pub locked: bool,
    /// Hover title text of the row.
    pub title: String,
}

/// Case-insensitive game name comparison matching `HighlightsConfig::game_is_off`.
pub fn same_game(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

fn lost_title(reason: LostReason, game: &str) -> String {
    match reason {
        LostReason::PictureShape => {
            format!("fn8 reads the kill feed of {game} only in a 16:9 picture")
        }
        LostReason::BlackBars => format!("The picture of {game} has black bars"),
    }
}

/// Tooltip of the `No detection` info bar for `reason` (WP-AC8 decision 2).
pub const fn lost_tip(reason: LostReason) -> &'static str {
    match reason {
        LostReason::PictureShape => {
            "fn8 reads the kill feed only in a 16:9 picture, so it saves no highlights now, but F8 works."
        }
        LostReason::BlackBars => {
            "The picture has black bars, so fn8 cannot read the kill feed and saves no highlights, but F8 works."
        }
    }
}

/// Build the rows of the `Games` list in Settings > Highlights (spec section 20.4).
pub fn game_rows(
    games: &[HighlightGame],
    status: Option<&Status>,
    config: &HighlightsConfig,
) -> Vec<GameRow> {
    let state = status.map_or(DetectionState::Off, |s| s.highlights.state);
    let recording = status.and_then(|s| {
        matches!(s.state, RecorderState::Buffering | RecorderState::Saving)
            .then_some(s.game.as_deref())
            .flatten()
    });
    let mut rows = Vec::with_capacity(games.len() + 1);
    if state == DetectionState::Unsupported
        && let Some(game) = recording
    {
        rows.push(GameRow {
            name: game.to_owned(),
            detect: Detect::Unsupported,
            records: true,
            on: false,
            locked: true,
            title: format!("fn8 finds no highlights in {game}, and F8 still saves a clip"),
        });
    }
    let lost = status.and_then(|s| s.highlights.lost.as_ref());
    for entry in games {
        let game = entry.game.as_str();
        let now = recording.is_some_and(|rec| same_game(game, rec));
        if now && state == DetectionState::Watching {
            rows.push(GameRow {
                name: game.to_owned(),
                detect: Detect::Watching,
                records: true,
                on: true,
                locked: false,
                title: format!("The detection works in {game} now"),
            });
        } else if now
            && state == DetectionState::Lost
            && let Some(lost) = lost
        {
            rows.push(GameRow {
                name: game.to_owned(),
                detect: Detect::Lost,
                records: true,
                on: true,
                locked: false,
                title: lost_title(lost.reason, game),
            });
        } else if config.game_is_off(game) {
            rows.push(GameRow {
                name: game.to_owned(),
                detect: Detect::Off,
                records: false,
                on: false,
                locked: false,
                title: format!("Highlights are off for {game}"),
            });
        } else {
            rows.push(GameRow {
                name: game.to_owned(),
                detect: Detect::Ready,
                records: false,
                on: true,
                locked: false,
                title: format!("fn8 looks for highlights when {game} records"),
            });
        }
    }
    rows
}

/// Mark kind drawn beside a [`Detect`] state word.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DetectMark {
    /// Positive checkmark (`Watching`).
    Ok,
    /// Warning mark (`No detection`).
    Warning,
    /// Informational mark (`Not supported`).
    Info,
}

/// Mark and visible text for a [`Detect`] state (spec section 20.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DetectWord {
    /// Optional status mark.
    pub mark: Option<DetectMark>,
    /// Visible state text (`""` for [`Detect::Off`]).
    pub text: &'static str,
}

/// Mark and visible text for `detect`.
pub const fn detect_words(detect: Detect) -> DetectWord {
    match detect {
        Detect::Ready => DetectWord {
            mark: None,
            text: "Ready",
        },
        Detect::Watching => DetectWord {
            mark: Some(DetectMark::Ok),
            text: "Watching",
        },
        Detect::Lost => DetectWord {
            mark: Some(DetectMark::Warning),
            text: "No detection",
        },
        Detect::Unsupported => DetectWord {
            mark: Some(DetectMark::Info),
            text: "Not supported",
        },
        Detect::Off => DetectWord {
            mark: None,
            text: "",
        },
    }
}

/// Variant of the highlights tag shown in the top-bar status.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StatusSignDetect {
    /// `HIGHLIGHTS` tag.
    Watching,
    /// `NO DETECTION` tag.
    Lost,
}

/// Highlights sign shown in the top-bar recorder status (spec section 20.6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StatusSign {
    /// Tag variant.
    pub detect: StatusSignDetect,
    /// Suffix appended to the full accessible status text.
    pub suffix: &'static str,
}

/// The `HIGHLIGHTS` or `NO DETECTION` tag: shown only while a game is actively buffering.
pub fn status_sign(status: Option<&Status>) -> Option<StatusSign> {
    let status = status?;
    if status.state != RecorderState::Buffering || status.game.is_none() {
        return None;
    }
    match status.highlights.state {
        DetectionState::Watching => Some(StatusSign {
            detect: StatusSignDetect::Watching,
            suffix: ", highlights on",
        }),
        DetectionState::Lost => Some(StatusSign {
            detect: StatusSignDetect::Lost,
            suffix: ", no highlight detection",
        }),
        DetectionState::Off
        | DetectionState::Idle
        | DetectionState::Unsupported
        | DetectionState::GameOff => None,
    }
}

/// Data for the `No detection` info bar (stays visible after the game closes while `lost` is set).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LostBar {
    /// Game name for the `Turn off` action.
    pub game: String,
    /// Formatted detail such as `"Valorant · 21:44"`.
    pub detail: String,
    /// Tooltip explaining why detection stopped.
    pub tip: &'static str,
}

/// Build the `No detection` info bar, or `None` when `Save highlights` is off or no loss exists.
pub fn lost_bar(
    highlights: Option<&HighlightsStatus>,
    config: Option<&HighlightsConfig>,
    offset_min: i32,
) -> Option<LostBar> {
    let config = config?;
    if !config.enabled {
        return None;
    }
    let lost = highlights?.lost.as_ref()?;
    Some(LostBar {
        game: lost.game.clone(),
        detail: format!(
            "{} · {}",
            lost.game,
            time_of_day(lost.since_ms as i64, offset_min)
        ),
        tip: lost_tip(lost.reason),
    })
}

/// `Turn off` button of the `No detection` info bar: adds `game` to `games_off` once.
pub fn turn_off(config: &HighlightsConfig, game: &str) -> HighlightsConfig {
    if config.game_is_off(game) {
        return config.clone();
    }
    let mut next = config.clone();
    next.games_off.push(game.to_owned());
    next
}

/// Toggle a game switch in Settings > Highlights > `Games`.
pub fn set_game(config: &HighlightsConfig, game: &str, on: bool) -> HighlightsConfig {
    let mut next = config.clone();
    next.games_off.retain(|off| !same_game(off, game));
    if !on {
        next.games_off.push(game.to_owned());
    }
    next
}

/// Formatted text and fill percentage of the Highlights cap meter.
#[derive(Clone, Debug, PartialEq)]
pub struct CapMeter {
    /// Text such as `"3.0/10 GB"`.
    pub text: String,
    /// Fill percentage clamped to `[0.0, 100.0]`.
    pub percent: f64,
}

/// Compute the cap meter text and fill percentage.
pub fn cap_meter(used_bytes: u64, cap_bytes: u64) -> CapMeter {
    let percent = if cap_bytes > 0 {
        ((used_bytes as f64 / cap_bytes as f64) * 100.0).min(100.0)
    } else {
        0.0
    };
    CapMeter {
        text: format!("{}/{} GB", gb(used_bytes), limit_gb(cap_bytes)),
        percent,
    }
}

/// The library shows the `Clips` and `Highlights` tabs while `Save highlights` is on or the list
/// has at least one clip (spec section 20.5).
pub fn tabs_shown(config: Option<&HighlightsConfig>, list_count: usize) -> bool {
    config.is_some_and(|c| c.enabled) || list_count > 0
}

/// Join supported game names for prose: `"Valorant"`, `"Valorant or Overwatch 2"`, `"A, B or C"`.
pub fn games_text(games: &[HighlightGame]) -> String {
    match games {
        [] => String::new(),
        [only] => only.game.clone(),
        [head @ .., last] => {
            let prefix: Vec<&str> = head.iter().map(|g| g.game.as_str()).collect();
            format!("{} or {}", prefix.join(", "), last.game)
        }
    }
}

/// Tooltip of the empty Highlights list (spec section 20.10, WP-AC8 decision 4).
pub fn empty_tip(games: &[HighlightGame]) -> String {
    format!(
        "fn8 saves a clip here when a highlight happens in {}, and F8 saves to Clips.",
        games_text(games)
    )
}

/// Tooltip of `Save highlights` (spec section 20.10).
pub const TIP_SAVE: &str = "fn8 saves a clip by itself when a highlight happens in a supported game, and F8 works as before.";
/// Tooltip explaining how fn8 reads its own recording.
pub const TIP_READS: &str =
    "fn8 looks only at its own recording, so it reads no game memory and puts nothing in the game.";
/// Tooltip of `Cap` in Settings > Highlights.
pub const TIP_CAP: &str =
    "Over the cap, the oldest clips go to the Recycle Bin: empty it to free the disk space.";
/// Tooltip of the cap meter in the library sidebar.
pub const TIP_CAP_METER: &str =
    "Over the cap, the oldest clips go to the Recycle Bin, but never a clip that you kept.";
/// Tooltip of `Sound` in Settings > Highlights.
pub const TIP_SOUND: &str =
    "fn8 plays the save sound when it saves a highlight, at the volume of the section Save.";
/// Tooltip of `Games` in Settings > Highlights.
pub const TIP_GAMES: &str =
    "fn8 finds highlights only in these games, and each row shows if the detection works.";
/// Tooltip of the `Clips expire` info bar.
pub const TIP_EXPIRE: &str =
    "The list is over this cap, so the next save moves its oldest clips to the Recycle Bin.";

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use fn8_types::clip::ClipMeta;
    use fn8_types::config::{Config, SizeMode};
    use fn8_types::highlight::{HighlightLabel, LostDetection};
    use fn8_ui::highlights::{ClipHighlight, detector_games, expires_room};

    use super::*;

    fn recording(game: Option<&str>, highlights: HighlightsStatus) -> Status {
        Status {
            state: if game.is_some() {
                RecorderState::Buffering
            } else {
                RecorderState::Off
            },
            game: game.map(str::to_owned),
            highlights,
            ..Status::default()
        }
    }

    fn enabled_config() -> HighlightsConfig {
        HighlightsConfig {
            enabled: true,
            ..HighlightsConfig::default()
        }
    }

    fn mock_games() -> Vec<HighlightGame> {
        vec![
            HighlightGame {
                game: "VALORANT".into(),
                kinds: vec![
                    HighlightKind::Kill,
                    HighlightKind::Ace,
                    HighlightKind::Clutch,
                    HighlightKind::Death,
                ],
            },
            HighlightGame {
                game: "Overwatch".into(),
                kinds: vec![HighlightKind::Kill, HighlightKind::Death],
            },
        ]
    }

    #[test]
    fn highlight_label_texts_match_rust_engine() {
        let cases = [
            (HighlightLabel::Ace, "Ace"),
            (HighlightLabel::Clutch, "Clutch"),
            (HighlightLabel::Kills { count: 3 }, "3 kills"),
            (HighlightLabel::Kill, "Kill"),
            (HighlightLabel::Death, "Death"),
        ];
        for (label, expected) in cases {
            assert_eq!(label.text(), expected);
        }
    }

    #[test]
    fn kind_rows_follow_detectors_real_and_mock() {
        let real = detector_games();
        assert_eq!(
            kind_rows(&real),
            vec![KindRow::Kill, KindRow::MultiKill, KindRow::Death]
        );
        assert_eq!(
            kind_rows(&mock_games()),
            vec![
                KindRow::Kill,
                KindRow::MultiKill,
                KindRow::Ace,
                KindRow::Clutch,
                KindRow::Death,
            ]
        );
        assert_eq!(kind_rows(&[]), Vec::<KindRow>::new());
    }

    #[test]
    fn expires_room_from_fn8_ui_computes_5_limits_or_5_newest_clips() {
        let mut config = Config::default();
        config.clip.limit_bytes = 20_000_000;
        assert_eq!(expires_room(&config, 18_000_000), 100_000_000);
        config.advanced.enabled = true;
        config.advanced.size_mode = SizeMode::Bitrate;
        assert_eq!(expires_room(&config, 18_000_000), 90_000_000);
        config.advanced.size_mode = SizeMode::Quality;
        assert_eq!(expires_room(&config, 12_000_000), 60_000_000);
    }

    #[test]
    fn cap_meter_formats_text_and_clamps_percent() {
        let small = cap_meter(100_000_000, 1_000_000_000);
        assert_eq!(small.text, "0.1/1 GB");
        assert!((small.percent - 10.0).abs() < 0.01);
        assert_eq!(cap_meter(3_010_000_000, 10_000_000_000).text, "3.0/10 GB");
        assert_eq!(cap_meter(9_952_000_000, 10_000_000_000).text, "10.0/10 GB");
        assert_eq!(cap_meter(12_000_000_000, 10_000_000_000).percent, 100.0);
        assert_eq!(cap_meter(100, 0).percent, 0.0);
    }

    #[test]
    fn game_rows_follow_watch_state_of_fn8_highlights() {
        let real = detector_games();
        let on = enabled_config();
        let off_val = turn_off(&on, "VALORANT");
        let no_kinds = HighlightsConfig {
            kill: false,
            multi_kill: false,
            ace: false,
            clutch: false,
            death: false,
            ..on.clone()
        };

        let rows_for = |cfg: &HighlightsConfig, game: Option<&str>| {
            let state = fn8_highlights::watch_state(cfg, game);
            let status = recording(game, HighlightsStatus { state, lost: None });
            game_rows(&real, Some(&status), cfg)
                .into_iter()
                .map(|r| (r.name, r.detect, r.records, r.on, r.locked))
                .collect::<Vec<_>>()
        };

        assert_eq!(
            fn8_highlights::watch_state(&HighlightsConfig::default(), Some("VALORANT")),
            DetectionState::Off
        );
        // Idle (no game recording).
        let idle = rows_for(&on, None);
        assert_eq!(
            idle[0],
            ("VALORANT".into(), Detect::Ready, false, true, false)
        );
        // Unsupported game appears first, locked.
        let unsup = rows_for(&on, Some("ELDEN RING"));
        assert_eq!(
            unsup[0],
            ("ELDEN RING".into(), Detect::Unsupported, true, false, true)
        );
        assert_eq!(unsup[1].1, Detect::Ready);
        // Game turned off.
        let off = rows_for(&off_val, Some("VALORANT"));
        assert_eq!(
            off[0],
            ("VALORANT".into(), Detect::Off, false, false, false)
        );
        // Watching.
        let watching = rows_for(&on, Some("VALORANT"));
        assert_eq!(
            watching[0],
            ("VALORANT".into(), Detect::Watching, true, true, false)
        );
        // Idle with no kind enabled still shows Ready.
        let idle_no_kinds = rows_for(&no_kinds, Some("VALORANT"));
        assert_eq!(
            idle_no_kinds[0],
            ("VALORANT".into(), Detect::Ready, false, true, false)
        );
    }

    #[test]
    fn no_detection_updates_row_status_sign_and_lost_bar() {
        let real = detector_games();
        let on = enabled_config();
        let watching = HighlightsStatus {
            state: DetectionState::Watching,
            lost: None,
        };
        let shape = HighlightsStatus {
            state: DetectionState::Lost,
            lost: Some(LostDetection {
                game: "VALORANT".into(),
                since_ms: 1_796_676_240_000,
                reason: LostReason::PictureShape,
            }),
        };
        let bars = HighlightsStatus {
            state: DetectionState::Lost,
            lost: Some(LostDetection {
                game: "VALORANT".into(),
                since_ms: 1_796_676_240_000,
                reason: LostReason::BlackBars,
            }),
        };
        let closed = HighlightsStatus {
            state: DetectionState::Idle,
            lost: shape.lost.clone(),
        };

        assert_eq!(
            status_sign(Some(&recording(Some("VALORANT"), watching.clone()))),
            Some(StatusSign {
                detect: StatusSignDetect::Watching,
                suffix: ", highlights on",
            })
        );
        assert_eq!(
            status_sign(Some(&recording(Some("VALORANT"), shape.clone()))),
            Some(StatusSign {
                detect: StatusSignDetect::Lost,
                suffix: ", no highlight detection",
            })
        );
        assert_eq!(status_sign(Some(&recording(None, closed.clone()))), None);
        let mut saving = recording(Some("VALORANT"), watching.clone());
        saving.state = RecorderState::Saving;
        assert_eq!(status_sign(Some(&saving)), None);

        assert_eq!(
            game_rows(
                &real,
                Some(&recording(Some("VALORANT"), shape.clone())),
                &on
            )[0]
            .detect,
            Detect::Lost
        );
        assert_eq!(
            lost_bar(Some(&shape), Some(&on), 0).unwrap().tip,
            lost_tip(LostReason::PictureShape)
        );
        assert_eq!(
            lost_bar(Some(&bars), Some(&on), 0).unwrap().tip,
            lost_tip(LostReason::BlackBars)
        );
        // Bar stays after the game closes, and hides when Save highlights is off.
        let after_close = lost_bar(Some(&closed), Some(&on), 0).unwrap();
        assert!(after_close.detail.starts_with("VALORANT · "));
        assert_eq!(after_close.detail.len(), "VALORANT · HH:MM".len());
        assert_eq!(
            lost_bar(Some(&closed), Some(&HighlightsConfig::default()), 0),
            None
        );
        assert_eq!(lost_bar(Some(&watching), Some(&on), 0), None);

        // Turn off appends once case-insensitively and engine reports GameOff.
        let off = turn_off(&turn_off(&on, "VALORANT"), "valorant");
        assert_eq!(off.games_off, vec!["VALORANT"]);
        assert_eq!(
            fn8_highlights::watch_state(&off, Some("VALORANT")),
            DetectionState::GameOff
        );
    }

    #[test]
    fn tabs_hidden_only_when_disabled_and_list_empty() {
        let off = HighlightsConfig::default();
        let on = enabled_config();
        assert!(!tabs_shown(Some(&off), 0));
        assert!(tabs_shown(Some(&off), 1));
        assert!(tabs_shown(Some(&on), 0));
        assert!(!tabs_shown(None, 0));
        assert!(tabs_shown(None, 2));
    }

    #[test]
    fn card_label_reads_highlight_label_text() {
        let mut clip = LibraryClip::from(ClipMeta {
            path: PathBuf::from(r"C:\Users\Sam\Videos\fn8\Highlights\a.mp4"),
            game: "Valorant".into(),
            created_unix_ms: 0,
            duration_ms: 30_000,
            bytes: 18_000_000,
            limit_bytes: Some(20_000_000),
            width: 1600,
            height: 900,
            fps: 60,
            favorite: false,
            title: None,
            tracks: Vec::new(),
            bookmarks: Vec::new(),
        });
        assert_eq!(card_label(&clip), None);
        clip.highlight = Some(ClipHighlight {
            label: Some(HighlightLabel::Kills { count: 4 }),
            marks: Vec::new(),
            listed: true,
            kept: false,
        });
        assert_eq!(card_label(&clip).as_deref(), Some("4 kills"));
    }

    #[test]
    fn set_game_toggles_game_in_games_off_case_insensitively() {
        let on = enabled_config();
        let off = set_game(&on, "VALORANT", false);
        assert!(off.game_is_off("valorant"));
        let back = set_game(&off, "valorant", true);
        assert!(!back.game_is_off("VALORANT"));
        assert!(back.games_off.is_empty());
    }

    #[test]
    fn detect_words_match_spec_section_20_4() {
        assert_eq!(
            detect_words(Detect::Ready),
            DetectWord {
                mark: None,
                text: "Ready",
            }
        );
        assert_eq!(
            detect_words(Detect::Watching),
            DetectWord {
                mark: Some(DetectMark::Ok),
                text: "Watching",
            }
        );
        assert_eq!(
            detect_words(Detect::Lost),
            DetectWord {
                mark: Some(DetectMark::Warning),
                text: "No detection",
            }
        );
        assert_eq!(
            detect_words(Detect::Unsupported),
            DetectWord {
                mark: Some(DetectMark::Info),
                text: "Not supported",
            }
        );
        assert_eq!(
            detect_words(Detect::Off),
            DetectWord {
                mark: None,
                text: "",
            }
        );
    }

    #[test]
    fn games_text_and_empty_tip_join_names_with_or() {
        let g = |name: &str| HighlightGame {
            game: name.into(),
            kinds: vec![HighlightKind::Kill],
        };
        assert_eq!(games_text(&[]), "");
        assert_eq!(games_text(&[g("Valorant")]), "Valorant");
        assert_eq!(
            games_text(&[g("Valorant"), g("Overwatch 2")]),
            "Valorant or Overwatch 2"
        );
        assert_eq!(games_text(&[g("A"), g("B"), g("C")]), "A, B or C");
        assert_eq!(
            empty_tip(&[g("Valorant"), g("Overwatch 2")]),
            "fn8 saves a clip here when a highlight happens in Valorant or Overwatch 2, and F8 saves to Clips."
        );
    }

    #[test]
    fn game_rows_handles_none_status() {
        let on = enabled_config();
        let rows = game_rows(&mock_games(), None, &on);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].detect, Detect::Ready);
        assert!(!rows[0].records);
    }

    #[test]
    fn lost_title_covers_both_reasons() {
        let on = enabled_config();
        let real = detector_games();
        let bars = HighlightsStatus {
            state: DetectionState::Lost,
            lost: Some(LostDetection {
                game: "VALORANT".into(),
                since_ms: 1_796_676_240_000,
                reason: LostReason::BlackBars,
            }),
        };
        let rows = game_rows(&real, Some(&recording(Some("VALORANT"), bars)), &on);
        assert_eq!(rows[0].title, "The picture of VALORANT has black bars");
    }

    #[test]
    fn tooltips_match_spec_section_20_10() {
        assert!(TIP_SAVE.contains("F8 works as before"));
        assert!(TIP_READS.contains("reads no game memory"));
        assert!(TIP_CAP.contains("Recycle Bin"));
        assert!(TIP_CAP_METER.contains("never a clip that you kept"));
        assert!(TIP_SOUND.contains("section Save"));
        assert!(TIP_GAMES.contains("only in these games"));
        assert!(TIP_EXPIRE.contains("Recycle Bin"));
    }
}
