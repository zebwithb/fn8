//! The PC check view rules (`design/v2/spec.md` sections 21.3 to 21.5, `ui/src/lib/pc_check.ts`).
//!
//! Covers list ordering, the counts of `Found`, single-line truncation of names and details,
//! per-finding actions, and the `PC check` line of step 1 of the first run. The check engine
//! itself lives in `fn8_ui::pc_check`.

use fn8_ui::{FindingLevel, PcCheck, PcFinding, WindowsSettingsPage};

use crate::icon::Icon;

/// Visual emphasis of a finding severity mark.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LevelStyle {
    /// Inverse mark (`mark--inv`) for `Blocks`.
    Inverse,
    /// Mid-contrast mark (`mark--mid`) for `May affect`.
    Mid,
    /// Plain mark (`mark`) for `Info`.
    Plain,
}

/// Display metadata for one [`FindingLevel`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LevelMeta {
    /// Severity level from `fn8-ui`.
    pub level: FindingLevel,
    /// Kebab-case attribute value (`"blocks"`, `"may-affect"`, `"info"`).
    pub attr: &'static str,
    /// Short display label (`"Blocks"`, `"May affect"`, `"Info"`).
    pub word: &'static str,
    /// Hover title explaining the severity.
    pub title: &'static str,
    /// Symbol drawn beside the finding.
    pub icon: Icon,
    /// Mark emphasis.
    pub style: LevelStyle,
}

/// The levels in list order: most severe first (spec section 21.12).
pub const LEVELS: [LevelMeta; 3] = [
    LevelMeta {
        level: FindingLevel::Blocks,
        attr: "blocks",
        word: "Blocks",
        title: "Blocks: Clips fail until you fix this",
        icon: Icon::StateError,
        style: LevelStyle::Inverse,
    },
    LevelMeta {
        level: FindingLevel::MayAffect,
        attr: "may-affect",
        word: "May affect",
        title: "May affect: This can cost FPS, sound or a clip",
        icon: Icon::Bang,
        style: LevelStyle::Mid,
    },
    LevelMeta {
        level: FindingLevel::Info,
        attr: "info",
        word: "Info",
        title: "Info: No action is necessary",
        icon: Icon::Info,
        style: LevelStyle::Plain,
    },
];

/// Maximum characters of a finding name shown on one line (spec section 21.10).
pub const NAME_LIMIT: usize = 22;
/// Maximum characters of a finding detail shown on one line (spec section 21.10).
pub const DETAIL_LIMIT: usize = 30;
/// Maximum findings listed below the `PC check` line on the first-run screen (spec section 21.5).
pub const FIRST_RUN_LIMIT: usize = 5;

/// Tooltip of `Last run`.
pub const TIP_LAST_RUN: &str =
    "fn8 checks this PC when it starts and when a game starts, and it uses no network.";
/// Tooltip of `Found`.
pub const TIP_FOUND: &str = "fn8 looks for other recorders, key conflicts, overlays, sound mixers, PC limits and anti-cheat software.";
/// Tooltip of `PC check` on step 1 of the first run.
pub const TIP_FIRST_RUN: &str =
    "These programs or settings can stop or slow clips, and Settings > PC check shows them again.";
/// Hover title of the `Run` button.
pub const TITLE_RUN: &str = "Check this PC again now";

/// Finding ID of the encoder check: the `Encoder` line of the first run shows it instead.
const ENCODER_ID: &str = "encoder";

/// Return a copy of `findings` sorted with the most severe level first, preserving engine order
/// within each level.
pub fn sort_findings(findings: &[PcFinding]) -> Vec<PcFinding> {
    let mut sorted = findings.to_vec();
    sorted.sort_by_key(|finding| finding.level);
    sorted
}

/// Counts for the row `Found`, one per level in the order of [`LEVELS`]:
/// `[blocks, may_affect, info]`.
pub fn count_findings(findings: &[PcFinding]) -> [usize; 3] {
    let mut counts = [0; 3];
    for finding in findings {
        match finding.level {
            FindingLevel::Blocks => counts[0] += 1,
            FindingLevel::MayAffect => counts[1] += 1,
            FindingLevel::Info => counts[2] += 1,
        }
    }
    counts
}

/// Truncate `text` to at most `limit` characters, appending `…` when longer.
pub fn shorten(text: &str, limit: usize) -> String {
    let count = text.chars().count();
    if count <= limit {
        return text.to_owned();
    }
    if limit == 0 {
        return String::new();
    }
    let mut out: String = text.chars().take(limit - 1).collect();
    out.push('…');
    out
}

/// The action button of a finding (spec section 21.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FindingAction {
    /// Opens Settings > Save to change the save key.
    Key {
        /// Visible button text (`"Change key"`).
        label: &'static str,
        /// Screen-reader name (`"Change save key"`).
        aria: &'static str,
        /// Hover title.
        title: &'static str,
    },
    /// Opens a Windows Settings page.
    Windows {
        /// Visible button text (`"Open"`).
        label: &'static str,
        /// Screen-reader name (`"Open Windows settings"`).
        aria: &'static str,
        /// Hover title.
        title: &'static str,
        /// Fixed Windows Settings page to open.
        page: WindowsSettingsPage,
    },
}

impl FindingAction {
    /// Visible button label.
    pub const fn label(self) -> &'static str {
        match self {
            FindingAction::Key { label, .. } | FindingAction::Windows { label, .. } => label,
        }
    }
}

/// The action button for `finding`, or `None` when no direct button applies.
pub fn finding_action(finding: &PcFinding) -> Option<FindingAction> {
    match finding.id.as_str() {
        "save_key_taken" => Some(FindingAction::Key {
            label: "Change key",
            aria: "Change save key",
            title: "Open Settings > Save and change the key",
        }),
        "xbox_game_bar" => Some(FindingAction::Windows {
            label: "Open",
            aria: "Open Windows settings",
            title: "Open Windows Settings > Gaming > Captures",
            page: WindowsSettingsPage::GamingCaptures,
        }),
        _ => None,
    }
}

/// Progress state of the `PC check` line on step 1 of the first run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FirstRunState {
    /// No check result yet.
    Running,
    /// Check finished.
    Done,
}

/// The `PC check` line of step 1 of the first run (spec section 21.5).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FirstRunLine {
    /// Whether the check is still running or done.
    pub state: FirstRunState,
    /// Findings shown below the line: no `Info`, no encoder finding, most severe first, at most 5.
    pub shown: Vec<PcFinding>,
    /// Total count of `Blocks` and `May affect` findings (excluding `encoder`).
    pub count: usize,
}

/// Compute the `PC check` line for the latest check result (`None` while still running).
pub fn first_run_line(check: Option<&PcCheck>) -> FirstRunLine {
    let Some(check) = check else {
        return FirstRunLine {
            state: FirstRunState::Running,
            shown: Vec::new(),
            count: 0,
        };
    };
    let relevant: Vec<PcFinding> = sort_findings(&check.findings)
        .into_iter()
        .filter(|finding| finding.level != FindingLevel::Info && finding.id != ENCODER_ID)
        .collect();
    let count = relevant.len();
    let shown = relevant.into_iter().take(FIRST_RUN_LIMIT).collect();
    FirstRunLine {
        state: FirstRunState::Done,
        shown,
        count,
    }
}

#[cfg(test)]
mod tests {
    use fn8_ui::FindingGroup;
    use fn8_ui::pc_check::{Facts, GameFacts, findings};

    use super::*;

    fn at(level: FindingLevel, name: &str, id: &str) -> PcFinding {
        PcFinding {
            id: id.into(),
            group: FindingGroup::PcState,
            level,
            name: name.into(),
            detail: String::new(),
            fix: None,
        }
    }

    #[test]
    fn sorts_most_severe_level_first_and_preserves_engine_order_inside_each_level() {
        let engine = vec![
            at(FindingLevel::Info, "A", "a"),
            at(FindingLevel::MayAffect, "B", "b"),
            at(FindingLevel::Blocks, "C", "c"),
            at(FindingLevel::MayAffect, "D", "d"),
            at(FindingLevel::Info, "E", "e"),
            at(FindingLevel::Blocks, "F", "f"),
        ];
        let sorted = sort_findings(&engine);
        let names: Vec<&str> = sorted.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["C", "F", "B", "D", "A", "E"]);
        let orig: Vec<&str> = engine.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(orig, ["A", "B", "C", "D", "E", "F"]);
    }

    #[test]
    fn counts_of_found_equal_the_list_for_each_level_including_engine_output() {
        let facts = Facts {
            processes: vec![
                "Medal.exe".into(),
                "RTSS.exe".into(),
                "Discord.exe".into(),
                "vgc.exe".into(),
            ],
            game_bar_background: Some(1),
            save_key: "F8".into(),
            fn8_elevated: Some(false),
            game: Some(GameFacts {
                name: "VALORANT".into(),
                exe: "VALORANT-Win64-Shipping.exe".into(),
                elevated: Some(true),
                ..GameFacts::default()
            }),
            ..Facts::default()
        };
        let list = sort_findings(&findings(&facts));
        let counts = count_findings(&list);
        assert_eq!(counts.iter().sum::<usize>(), list.len());
        for (index, meta) in LEVELS.iter().enumerate() {
            assert_eq!(
                counts[index],
                list.iter().filter(|f| f.level == meta.level).count()
            );
        }
        assert!(list.windows(2).all(|w| w[0].level <= w[1].level));
        assert_eq!(count_findings(&[]), [0, 0, 0]);
    }

    #[test]
    fn shorten_truncates_long_names_and_details_and_keeps_short_text_whole() {
        let name = "The Elder Scrolls V: Skyrim Special Edition";
        let short_name = shorten(name, NAME_LIMIT);
        assert_eq!(short_name, "The Elder Scrolls V: …");
        assert_eq!(short_name.chars().count(), NAME_LIMIT);
        assert_eq!(
            shorten(
                "Exclusive fullscreen on monitor 2, 2560 x 1440",
                DETAIL_LIMIT
            ),
            "Exclusive fullscreen on monit…"
        );
        assert_eq!(shorten("Xbox Game Bar", NAME_LIMIT), "Xbox Game Bar");
        let exact = "x".repeat(NAME_LIMIT);
        assert_eq!(shorten(&exact, NAME_LIMIT), exact);
    }

    #[test]
    fn only_save_key_and_game_bar_findings_have_a_button() {
        assert_eq!(
            finding_action(&at(FindingLevel::MayAffect, "F8", "save_key_taken"))
                .map(FindingAction::label),
            Some("Change key")
        );
        assert_eq!(
            finding_action(&at(
                FindingLevel::MayAffect,
                "Xbox Game Bar",
                "xbox_game_bar"
            )),
            Some(FindingAction::Windows {
                label: "Open",
                aria: "Open Windows settings",
                title: "Open Windows Settings > Gaming > Captures",
                page: WindowsSettingsPage::GamingCaptures,
            })
        );
        assert_eq!(
            finding_action(&at(FindingLevel::MayAffect, "Medal", "medal")),
            None
        );
    }

    #[test]
    fn first_run_line_waits_when_no_result_yet() {
        assert_eq!(
            first_run_line(None),
            FirstRunLine {
                state: FirstRunState::Running,
                shown: Vec::new(),
                count: 0,
            }
        );
    }

    #[test]
    fn first_run_line_drops_info_and_encoder_and_caps_shown_at_5() {
        let mut all = vec![
            at(FindingLevel::Info, "Vanguard", "vanguard"),
            at(FindingLevel::Blocks, "Encoder", "encoder"),
        ];
        for n in ["A", "B", "C", "D", "E", "F"] {
            all.push(at(FindingLevel::MayAffect, n, n));
        }
        all.push(at(FindingLevel::Blocks, "Disk", "disk"));
        let line = first_run_line(Some(&PcCheck {
            at_ms: 0,
            findings: all,
        }));
        let names: Vec<&str> = line.shown.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["Disk", "A", "B", "C", "D"]);
        assert_eq!(line.count, 7);
    }

    #[test]
    fn first_run_line_orders_blocks_first_and_handles_clear_pc() {
        let pc = PcCheck {
            at_ms: 0,
            findings: vec![
                at(FindingLevel::MayAffect, "Medal", "medal"),
                at(FindingLevel::Blocks, "VALORANT", "game_elevated"),
                at(FindingLevel::MayAffect, "Xbox Game Bar", "xbox_game_bar"),
                at(FindingLevel::Info, "Discord overlay", "discord_overlay"),
            ],
        };
        let line = first_run_line(Some(&pc));
        assert_eq!(line.count, 3);
        assert_eq!(line.shown[0].level, FindingLevel::Blocks);

        let clear = PcCheck {
            at_ms: 0,
            findings: vec![at(FindingLevel::Info, "Power plan", "power_plan")],
        };
        assert_eq!(
            first_run_line(Some(&clear)),
            FirstRunLine {
                state: FirstRunState::Done,
                shown: Vec::new(),
                count: 0,
            }
        );
    }
}
