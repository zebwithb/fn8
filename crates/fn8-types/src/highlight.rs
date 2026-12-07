//! Highlights: the moments that fn8 finds in its own recording, and the label of a clip that
//! shows them (`design/v2/spec.md` section 20, `docs/research/auto-clip-detector.md`).
//!
//! The owner (2026-12-07): "new feature: auto-clipping, how do existing  software implement it
//! and how can we make it better?" The owner then chose the kinds (each kill, a multi-kill, an
//! ace, a clutch and the death of the player) and the word: "Call it Highlights."
//!
//! Rules of these types:
//!
//! - A highlight has a kind and a time. A multi-kill is not a kind: it is 2 or more kills in
//!   one clip, and only the [`HighlightLabel`] of the clip names it.
//! - An ace is the kill that makes it, so [`HighlightKind::Ace`] counts as a kill.
//! - This module has only the data. The clip rule of section 20.3 (the wait, the label of a
//!   clip, the clip that replaces an older clip) is in the crate `fn8-highlights`.

use serde::{Deserialize, Serialize};

/// The kind of one highlight (`design/v2/spec.md` section 20.3). JSON: `kill`, `ace`, `clutch`
/// or `death`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HighlightKind {
    /// The player kills an enemy.
    Kill,
    /// The kill with which the player has killed each of the 5 enemies in one round.
    Ace,
    /// The player wins a round as the last living player of the team.
    Clutch,
    /// An enemy kills the player.
    Death,
}

impl HighlightKind {
    /// True for a kill of the player: [`HighlightKind::Kill`] and [`HighlightKind::Ace`].
    pub const fn is_kill(self) -> bool {
        matches!(self, HighlightKind::Kill | HighlightKind::Ace)
    }

    /// The word of the kind in the name of an editor mark (section 20.7: `Kill at 0:19.0`).
    pub const fn title(self) -> &'static str {
        match self {
            HighlightKind::Kill => "Kill",
            HighlightKind::Ace => "Ace",
            HighlightKind::Clutch => "Clutch",
            HighlightKind::Death => "Death",
        }
    }
}

/// One highlight that a clip shows: a mark in the highlights lane of the editor
/// (`design/v2/spec.md` section 20.7).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct HighlightMark {
    /// The kind of the highlight.
    pub kind: HighlightKind,
    /// The time of the highlight from the start of the clip, in milliseconds.
    pub at_ms: u32,
}

/// The one label of a clip with a highlight (`design/v2/spec.md` section 20.3, rule 3). A card
/// shows [`HighlightLabel::text`] in capitals: `KILL`, `3 KILLS`, `ACE`, `CLUTCH`, `DEATH`.
///
/// JSON: an object with the tag `kind`, for example `{"kind":"kills","count":3}`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum HighlightLabel {
    /// The clip shows the kill that makes an ace.
    Ace,
    /// The clip shows the end of a round that the player won as the last living player.
    Clutch,
    /// The clip shows `count` kills of the player. `count` is 2 or more. The owner
    /// (2026-12-07): "1 clip, label 2 KILLS. The second clip shows both kills, so it replaces
    /// the first clip."
    Kills {
        /// The count of the kills of the player in the clip.
        count: u8,
    },
    /// The clip shows 1 kill of the player. With `Multi-kill` off, it is also the label of a
    /// clip that shows 2 kills or more (section 20.3, rule 4).
    Kill,
    /// The clip shows the death of the player and no stronger highlight.
    Death,
}

impl HighlightLabel {
    /// The text of the label as the spec writes it: `Ace`, `Clutch`, `3 kills`, `Kill`,
    /// `Death`.
    pub fn text(self) -> String {
        match self {
            HighlightLabel::Ace => "Ace".into(),
            HighlightLabel::Clutch => "Clutch".into(),
            HighlightLabel::Kills { count } => format!("{count} kills"),
            HighlightLabel::Kill => "Kill".into(),
            HighlightLabel::Death => "Death".into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wire_names_are_stable() {
        let kinds = [
            HighlightKind::Kill,
            HighlightKind::Ace,
            HighlightKind::Clutch,
            HighlightKind::Death,
        ];
        assert_eq!(
            serde_json::to_string(&kinds).unwrap(),
            r#"["kill","ace","clutch","death"]"#
        );
        let mark = HighlightMark {
            kind: HighlightKind::Death,
            at_ms: 27_600,
        };
        assert_eq!(
            serde_json::to_string(&mark).unwrap(),
            r#"{"kind":"death","at_ms":27600}"#
        );
        let labels = [
            HighlightLabel::Ace,
            HighlightLabel::Clutch,
            HighlightLabel::Kills { count: 3 },
            HighlightLabel::Kill,
            HighlightLabel::Death,
        ];
        let json = serde_json::to_string(&labels).unwrap();
        assert_eq!(
            json,
            r#"[{"kind":"ace"},{"kind":"clutch"},{"kind":"kills","count":3},{"kind":"kill"},{"kind":"death"}]"#
        );
        assert_eq!(
            serde_json::from_str::<Vec<HighlightLabel>>(&json).unwrap(),
            labels
        );
    }

    #[test]
    fn the_text_of_a_label_is_the_text_of_the_spec() {
        let texts: Vec<String> = [
            HighlightLabel::Ace,
            HighlightLabel::Clutch,
            HighlightLabel::Kills { count: 2 },
            HighlightLabel::Kill,
            HighlightLabel::Death,
        ]
        .into_iter()
        .map(HighlightLabel::text)
        .collect();
        assert_eq!(texts, ["Ace", "Clutch", "2 kills", "Kill", "Death"]);
    }

    #[test]
    fn an_ace_counts_as_a_kill() {
        assert!(HighlightKind::Kill.is_kill());
        assert!(HighlightKind::Ace.is_kill());
        assert!(!HighlightKind::Clutch.is_kill());
        assert!(!HighlightKind::Death.is_kill());
    }
}
