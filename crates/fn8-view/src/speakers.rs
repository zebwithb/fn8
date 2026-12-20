//! The speakers of the subtitles (`design/v2/spec.md` section 22, WP-U12): the rules of the
//! screens that the engine has no function for. The Rust form of `ui/src/lib/speakers.ts`.
//!
//! Most of `speakers.ts` is a TypeScript copy of Rust rules, for the browser mock. Use these
//! instead of a port:
//!
//! - The values: `fn8_types::edit` (`MAX_SPEAKERS`, `MAX_SPEAKER_NAME`, `SLOT_GAP_EM`,
//!   `SPEAKER_COLORS`, `speaker_color`, `default_speaker`, `Speaker::new`, `Speaker::is_owner`,
//!   `Speaker::label`, `Subtitles::speaker`, `Subtitles::color_of`, `Subtitles::is_hidden`,
//!   `Subtitles::prune_speakers`, `Transcript::speakers`, `Transcript::subtitles`). Stored
//!   edits of earlier builds get their speakers when they load (`Subtitles` deserializes with
//!   the rule of `Subtitles::from_lines`), so each line has a speaker.
//! - The 2 slots of the picture: `ClipEdits::placed_lines`.
//! - The changes of the editor: `Backend::edit_speakers` (`fn8_ui::speakers::edit_speakers`
//!   with `fn8_subtitles::speakers`), and `fn8_subtitles::speakers::first_free`.

use fn8_types::edit::{
    ClipEdits, KeptSegment, PlacedLine, SPEAKER_COLORS, Slot, Speaker, SubtitleKind, Subtitles,
    Unsure,
};
use serde::{Deserialize, Serialize};

use crate::subtitles::current_word;

/// The names of the start colors of the speaker numbers 1 to 7 (section 22.9), in the order of
/// `fn8_types::edit::SPEAKER_COLORS`.
pub const SPEAKER_COLOR_NAMES: [&str; 7] =
    ["White", "Cyan", "Green", "Pink", "Orange", "Violet", "Red"];

/// The swatches of the speaker colors: the name and `#RRGGBB` of each.
pub fn speaker_swatches() -> impl Iterator<Item = (&'static str, &'static str)> {
    SPEAKER_COLOR_NAMES.into_iter().zip(SPEAKER_COLORS)
}

/// The speakers with a lane: a speaker with no line has none (section 22.5 rule 2).
pub fn lane_speakers(subtitles: Option<&Subtitles>) -> Vec<&Speaker> {
    let Some(subtitles) = subtitles else {
        return Vec::new();
    };
    subtitles
        .speakers
        .iter()
        .filter(|s| subtitles.lines.iter().any(|l| l.speaker == s.number))
        .collect()
}

/// The lines that the list shows (section 22.12).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineFilter {
    /// Every line.
    All,
    /// The lines that fn8 is not sure of.
    Unsure,
    /// The lines of the speaker with this number.
    Speaker(u8),
}

/// The indexes of the lines that the filter shows.
pub fn filtered_lines(subtitles: Option<&Subtitles>, filter: LineFilter) -> Vec<usize> {
    let lines = subtitles.map_or(&[][..], |s| &s.lines[..]);
    lines
        .iter()
        .enumerate()
        .filter(|(_, line)| match filter {
            LineFilter::All => true,
            LineFilter::Unsure => line.unsure.is_some(),
            LineFilter::Speaker(number) => line.speaker == number,
        })
        .map(|(index, _)| index)
        .collect()
}

/// The next line of the same speaker after line `index`, or `None` (the rule of `Join`, section
/// 22.7).
pub fn next_of_speaker(subtitles: Option<&Subtitles>, index: usize) -> Option<usize> {
    let lines = &subtitles?.lines;
    let speaker = lines.get(index)?.speaker;
    (index + 1..lines.len()).find(|&i| lines[i].speaker == speaker)
}

/// The line of the same speaker before line `index`, or `None`.
pub fn previous_of_speaker(subtitles: Option<&Subtitles>, index: usize) -> Option<usize> {
    let lines = &subtitles?.lines;
    let speaker = lines.get(index)?.speaker;
    (0..index).rev().find(|&i| lines[i].speaker == speaker)
}

/// True when the clip has a line from a voice over the limit of 7 (the info bar `Speaker
/// limit`, section 22.11 rule 2).
pub fn over_limit(subtitles: Option<&Subtitles>) -> bool {
    subtitles.is_some_and(|s| s.lines.iter().any(|l| l.unsure == Some(Unsure::Limit)))
}

/// One line that the picture shows at one time.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShownLine {
    /// The index of the line in `Subtitles::lines`.
    pub line: usize,
    /// `Lower` or `Upper`.
    pub slot: Slot,
    /// The line shares its time with a different line: `Line` shows 1 row at a time (section
    /// 22.8 rule 7).
    pub shared: bool,
    /// When the line shows on the picture (later than its start for a third line that waited).
    pub start_ms: u32,
    /// The color of the speaker.
    pub color: String,
    /// `Word pop` only: the index of the current word of the line.
    pub current_word: Option<usize>,
    /// `Word pop` only: the color of the current word: the highlight color, or white for a
    /// speaker in the highlight color (section 22.9 rule 5).
    pub word_color: Option<String>,
}

/// The lines that the picture shows at clip time `ms`, the lower slot first: the answer of the
/// engine for the player. `placed` is `edits.placed_lines()` and `kept` is
/// `edits.kept_segments()`, which the player computes once for each change of the edits.
pub fn shown_at(
    edits: &ClipEdits,
    ms: f64,
    placed: &[PlacedLine],
    kept: &[KeptSegment],
) -> Vec<ShownLine> {
    let Some(subtitles) = &edits.subtitles else {
        return Vec::new();
    };
    if !kept
        .iter()
        .any(|s| ms >= f64::from(s.start_ms) && ms < f64::from(s.end_ms))
    {
        return Vec::new();
    }
    let pop = subtitles.style.kind == SubtitleKind::Pop;
    let highlight = &subtitles.style.highlight;
    let mut shown: Vec<ShownLine> = placed
        .iter()
        .filter(|p| ms >= f64::from(p.start_ms) && ms < f64::from(p.end_ms))
        // `placed` can be the measure of older edits (a frame between 2 events): a line that
        // went shows nothing.
        .filter_map(|p| {
            let line = subtitles.lines.get(p.line)?;
            let color = subtitles.color_of(line.speaker).to_string();
            let word_color = pop.then(|| {
                if color.eq_ignore_ascii_case(highlight) {
                    "#FFFFFF".to_string()
                } else {
                    highlight.clone()
                }
            });
            Some(ShownLine {
                line: p.line,
                slot: p.slot,
                shared: p.shared,
                start_ms: p.start_ms,
                color,
                current_word: pop.then(|| current_word(line, ms)),
                word_color,
            })
        })
        .collect();
    shown.sort_by_key(|s| s.slot == Slot::Upper);
    shown
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use fn8_types::edit::{SubtitleLine, SubtitleStyle, SubtitleWord, VoiceTrack};
    use fn8_types::tracks::TrackId;
    use fn8_ui::backend::Backend;
    use fn8_ui::speakers::edit_speakers;
    use fn8_ui::types::{SpeakerChange, SpeakerEdit};
    use fn8_ui::{ClipFilter, MockBackend};
    use serde_json::Value;

    use super::*;
    use crate::edits::new_edits;
    use crate::subtitles::{join_lines, move_line_time};

    /// The answers of the engine that `crates/fn8-ui/tests/contract.rs` writes for the Svelte
    /// app (`speaker_rules.json`: the 2 slots of the picture).
    const SPEAKER_RULES: &str = include_str!("../../../ui/src/lib/fixtures/speaker_rules.json");
    /// The changes of `edit_speakers` and their answers (`speakers.json`).
    const SPEAKERS: &str = include_str!("../../../ui/src/lib/fixtures/speakers.json");

    #[derive(Deserialize)]
    struct RuleCase {
        name: String,
        edits: ClipEdits,
        at_ms: u32,
        shows: Vec<ShownLine>,
    }

    #[derive(Deserialize)]
    struct ChangeCase {
        name: String,
        change: SpeakerChange,
        result: SpeakerEdit,
    }

    fn rule_cases() -> Vec<RuleCase> {
        serde_json::from_str(SPEAKER_RULES).unwrap()
    }

    fn fixture() -> (ClipEdits, Vec<ChangeCase>) {
        let value: Value = serde_json::from_str(SPEAKERS).unwrap();
        (
            serde_json::from_value(value["edits"].clone()).unwrap(),
            serde_json::from_value(value["changes"].clone()).unwrap(),
        )
    }

    fn shown(edits: &ClipEdits, ms: u32) -> Vec<ShownLine> {
        let (placed, kept) = (edits.placed_lines(), edits.kept_segments());
        shown_at(edits, f64::from(ms), &placed, &kept)
    }

    #[test]
    fn a_measure_of_older_edits_shows_no_line_that_went() {
        let (mut edits, _) = fixture();
        let (placed, kept) = (edits.placed_lines(), edits.kept_segments());
        let last = edits.subtitles.as_ref().unwrap().lines.len() - 1;
        let at = placed
            .iter()
            .filter(|p| p.line == last)
            .map(|p| f64::from(p.start_ms))
            .find(|&ms| {
                kept.iter()
                    .any(|s| ms >= f64::from(s.start_ms) && ms < f64::from(s.end_ms))
            })
            .expect("the last line of the fixture shows");
        // The last line goes (a typed line with no words, an undo), and the picture draws 1
        // frame with the measure of before.
        edits.subtitles.as_mut().unwrap().lines.pop();
        let shown = shown_at(&edits, at, &placed, &kept);
        assert!(shown.iter().all(|line| line.line < last), "{shown:?}");
    }

    #[test]
    fn the_fixture_has_the_rules_of_section_22_8() {
        let names: Vec<String> = rule_cases().into_iter().map(|c| c.name).collect();
        let names = names.join(" | ");
        for rule in [
            "lower slot",
            "upper",
            "third line waits",
            "hidden speaker",
            "muted track",
            "removed part",
            "Word pop",
        ] {
            assert!(names.contains(rule), "{rule}");
        }
    }

    /// One test for each case of a fixture: `$check(index)` for each `name = index`.
    macro_rules! fixture_cases {
        ($check:ident: $($name:ident = $index:literal),+ $(,)?) => {
            $(
                #[test]
                fn $name() {
                    $check($index);
                }
            )+
        };
    }

    /// The player puts each line of case `index` of `speaker_rules.json` in the slot of the
    /// export.
    fn speaker_rule(index: usize) {
        let case = &rule_cases()[index];
        assert_eq!(shown(&case.edits, case.at_ms), case.shows, "{}", case.name);
    }

    fixture_cases!(speaker_rule:
        slot_rule_1_line_alone_is_in_the_lower_slot = 0,
        slot_rule_2_speakers_the_first_line_is_the_lower_line = 1,
        slot_rule_the_upper_line_keeps_its_slot = 2,
        slot_rule_the_same_start_the_lower_number_is_the_lower_line = 3,
        slot_rule_a_third_line_waits = 4,
        slot_rule_the_third_line_takes_the_slot_that_frees_first = 5,
        slot_rule_a_third_line_with_less_than_half_a_second_left_does_not_show = 6,
        slot_rule_a_hidden_speaker_takes_no_slot = 7,
        slot_rule_a_muted_track_takes_no_slot = 8,
        slot_rule_a_line_in_a_removed_part_takes_no_slot = 9,
        slot_rule_word_pop_2_lines_2_current_words = 10,
    );

    #[test]
    fn each_case_of_speaker_rules_has_its_test() {
        assert_eq!(rule_cases().len(), 11);
    }

    #[test]
    fn the_fixture_has_each_kind_of_change() {
        let value: Value = serde_json::from_str(SPEAKERS).unwrap();
        let kinds: Vec<&str> = value["changes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["change"]["kind"].as_str().unwrap())
            .collect();
        for kind in [
            "move_lines",
            "new_speaker",
            "merge",
            "split_line",
            "rename",
            "take_voice",
            "not_voice",
            "hide",
            "show_only",
            "color",
        ] {
            assert!(kinds.contains(&kind), "{kind}");
        }
    }

    /// The editor of the GPUI app sends each change to `Backend::edit_speakers`: change `index`
    /// of `speakers.json` gives the edits of the engine.
    fn speaker_change(index: usize) {
        let backend = MockBackend::new();
        backend
            .voices()
            .voice_for_name("Mira", "#B8A1FF")
            .expect("a stored voice");
        let (edits, changes) = fixture();
        let case = &changes[index];
        let result = edit_speakers(&backend, Path::new("clip.mp4"), edits, case.change.clone())
            .unwrap_or_else(|e| panic!("{}: {e}", case.name));
        assert_eq!(result, case.result, "{}", case.name);
        assert_eq!(result.edits.validate(60_000), Ok(()), "{}", case.name);
    }

    // Change 4, a rename of a speaker with a voice print, needs the transcript and the voices of
    // the clip of `contract.rs`, which checks that change itself.
    fixture_cases!(speaker_change:
        change_the_key_of_the_recognized_speaker = 0,
        change_new = 1,
        change_merge_into_mira = 2,
        change_split_at_word_2 = 3,
        change_the_name_of_a_stored_voice = 5,
        change_not_mira = 6,
        change_hide = 7,
        change_show_only_the_owner = 8,
        change_a_color_of_the_wheel = 9,
    );

    #[test]
    fn each_change_of_speakers_json_has_its_test() {
        let (_, changes) = fixture();
        assert_eq!(changes.len(), 10);
        assert!(matches!(changes[4].change, SpeakerChange::Rename { .. }));
    }

    #[test]
    fn a_key_that_is_not_a_speaker_and_not_the_first_free_number_does_nothing() {
        let (edits, _) = fixture();
        let change = SpeakerChange::MoveLines {
            lines: vec![0],
            speaker: 7,
        };
        let error = edit_speakers(&MockBackend::new(), Path::new("clip.mp4"), edits, change)
            .unwrap_err()
            .to_string();
        assert!(error.contains("not the first free number"), "{error}");
    }

    /// A line of `texts` of speaker `speaker`, 1 word each 300 ms from `start`.
    fn line(texts: &str, start: u32, speaker: u8) -> SubtitleLine {
        let words: Vec<SubtitleWord> = texts
            .split(' ')
            .enumerate()
            .map(|(i, text)| SubtitleWord {
                text: text.into(),
                start_ms: start + 300 * i as u32,
                end_ms: start + 300 * i as u32 + 250,
            })
            .collect();
        SubtitleLine {
            start_ms: start,
            end_ms: words.last().unwrap().end_ms + 300,
            words,
            track: if speaker == 1 {
                VoiceTrack::Mic
            } else {
                VoiceTrack::Discord
            },
            speaker,
            unsure: None,
            share: None,
        }
    }

    fn party() -> ClipEdits {
        ClipEdits {
            subtitles: Some(Subtitles::from_lines(
                SubtitleStyle::default(),
                vec![
                    line("push now", 1_000, 2),
                    line("i got him", 1_400, 1),
                    line("nice", 3_000, 3),
                    line("go go go", 5_000, 2),
                ],
            )),
            ..new_edits(30_000, &[TrackId::Game, TrackId::Discord, TrackId::Mic])
        }
    }

    fn lines(edits: &ClipEdits) -> &[SubtitleLine] {
        &edits.subtitles.as_ref().unwrap().lines
    }

    #[test]
    fn join_takes_the_next_line_of_the_same_speaker_across_other_speakers() {
        let edits = party();
        let joined = join_lines(&edits, 0).expect("a join");
        assert_eq!(lines(&joined).len(), 3);
        assert_eq!(lines(&joined)[0].end_ms, lines(&edits)[3].end_ms);
        assert_eq!(joined.validate(30_000), Ok(()));
        assert_eq!(join_lines(&edits, 1), None);
    }

    #[test]
    fn an_end_stops_at_the_lines_of_its_speaker_only_and_the_lines_stay_in_order() {
        let edits = party();
        let (longer, index) =
            move_line_time(&edits, 0, crate::edits::Drag::End, 20_000.0, 30_000).unwrap();
        assert_eq!(lines(&longer)[index].end_ms, 5_000);
        let (later, index) =
            move_line_time(&edits, 2, crate::edits::Drag::Move, 10_000.0, 30_000).unwrap();
        assert_eq!(index, 3);
        assert_eq!(lines(&later)[3].start_ms, 10_000);
        assert_eq!(later.validate(30_000), Ok(()));
    }

    #[test]
    fn the_filter_shows_the_lines_of_one_speaker_and_a_speaker_with_no_line_has_no_lane() {
        let edits = party();
        let subtitles = edits.subtitles.as_ref();
        assert_eq!(filtered_lines(subtitles, LineFilter::Speaker(2)), [0, 3]);
        let numbers = |e: &ClipEdits| -> Vec<u8> {
            lane_speakers(e.subtitles.as_ref())
                .iter()
                .map(|s| s.number)
                .collect()
        };
        assert_eq!(numbers(&edits), [1, 2, 3]);
        let change = SpeakerChange::MoveLines {
            lines: vec![2],
            speaker: 1,
        };
        let moved = edit_speakers(&MockBackend::new(), Path::new("clip.mp4"), edits, change)
            .unwrap()
            .edits;
        assert_eq!(numbers(&moved), [1, 2]);
        let all: Vec<u8> = moved
            .subtitles
            .unwrap()
            .speakers
            .iter()
            .map(|s| s.number)
            .collect();
        assert_eq!(all, [1, 2, 3]);
    }

    #[test]
    fn the_first_write_of_speakers_keeps_each_older_edit() {
        let backend = MockBackend::new();
        let clip = backend
            .list_clips(&ClipFilter::default())
            .unwrap()
            .into_iter()
            .find(|c| c.meta.title.as_deref() == Some("Clutch 1v3 on Ascent"))
            .unwrap();
        let path = clip.meta.path;
        // The stored edits of an earlier build: no speakers, subtitles in Cyan, cuts, a speed,
        // a crop, a text item, track volumes.
        let old: Value = serde_json::json!({
            "start_ms": 1_000,
            "end_ms": 28_000,
            "parts": [
                { "start_ms": 0, "end_ms": 6_000, "removed": false, "speed": "1x" },
                { "start_ms": 6_000, "end_ms": 9_000, "removed": true, "speed": "1x" },
                { "start_ms": 9_000, "end_ms": 15_000, "removed": false, "speed": "2x" },
                { "start_ms": 15_000, "end_ms": 30_000, "removed": false, "speed": "1x" },
            ],
            "crop_9x16": 0.4,
            "texts": [{ "text": "ace", "start_ms": 2_000, "end_ms": 5_000, "x": 0.5, "y": 0.2, "size": "l" }],
            "tracks": [
                { "id": "game", "gain_db": -6, "muted": false },
                { "id": "discord", "gain_db": 3, "muted": false },
                { "id": "music", "gain_db": 0, "muted": true },
                { "id": "mic", "gain_db": 2, "muted": false },
            ],
            "mix_gain_db": 0,
            "mix_muted": false,
            "smooth": true,
            "subtitles": {
                "style": { "kind": "pop", "size": "l", "font": "Impact", "color": "#33E0FF", "highlight": "#FF4D4D", "position": { "x": 0.5, "y": 0.6 } },
                "lines": [
                    { "start_ms": 1_500, "end_ms": 2_700, "words": [{ "text": "push", "start_ms": 1_500, "end_ms": 2_000 }], "track": "discord" },
                    { "start_ms": 4_500, "end_ms": 5_400, "words": [{ "text": "one", "start_ms": 4_500, "end_ms": 5_000 }], "track": "mic" },
                    { "start_ms": 16_000, "end_ms": 17_000, "words": [{ "text": "gg", "start_ms": 16_000, "end_ms": 16_500 }], "track": "discord" },
                ],
            },
        });
        // The load of stored edits: each line gets the speaker of its track, each speaker the
        // color of the style (section 22.3 rule 5).
        let loaded: ClipEdits = serde_json::from_value(old.clone()).unwrap();
        backend.set_clip_edits(&path, Some(&loaded)).unwrap();
        let loaded = backend.clip_edits(&path).unwrap().unwrap();
        let speakers = |e: &ClipEdits| -> Vec<(u8, String, VoiceTrack, bool)> {
            e.subtitles
                .as_ref()
                .unwrap()
                .speakers
                .iter()
                .map(|s| (s.number, s.color.clone(), s.source, s.hidden))
                .collect()
        };
        let cyan = || "#33E0FF".to_string();
        assert_eq!(
            speakers(&loaded),
            [
                (1, cyan(), VoiceTrack::Mic, false),
                (2, cyan(), VoiceTrack::Discord, false)
            ]
        );
        let change = SpeakerChange::Hide {
            speaker: 2,
            hidden: true,
        };
        let changed = edit_speakers(&backend, &path, loaded, change).unwrap();
        backend.set_clip_edits(&path, Some(&changed.edits)).unwrap();
        let again = backend.clip_edits(&path).unwrap().unwrap();
        let mut stored = serde_json::to_value(&again).unwrap();
        let mut subtitles = stored["subtitles"].take();
        let mut old_rest = old.clone();
        let old_subtitles = old_rest["subtitles"].take();
        stored.as_object_mut().unwrap().remove("subtitles");
        old_rest.as_object_mut().unwrap().remove("subtitles");
        assert_eq!(stored, old_rest);
        assert_eq!(subtitles["style"], old_subtitles["style"]);
        let numbers: Vec<u64> = subtitles["lines"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .map(|l| l.as_object_mut().unwrap().remove("speaker").unwrap())
            .map(|n| n.as_u64().unwrap())
            .collect();
        assert_eq!(subtitles["lines"], old_subtitles["lines"]);
        assert_eq!(numbers, [2, 1, 2]);
        assert_eq!(
            speakers(&again),
            [
                (1, cyan(), VoiceTrack::Mic, false),
                (2, cyan(), VoiceTrack::Discord, true)
            ]
        );
    }

    #[test]
    fn a_line_over_the_limit_shows_the_info_bar_and_neighbors_are_of_the_same_speaker() {
        let mut edits = party();
        let subtitles = edits.subtitles.as_ref();
        assert!(!over_limit(subtitles));
        assert_eq!(previous_of_speaker(subtitles, 3), Some(0));
        assert_eq!(previous_of_speaker(subtitles, 0), None);
        assert_eq!(next_of_speaker(subtitles, 2), None);
        assert_eq!(next_of_speaker(None, 0), None);
        let subtitles = edits.subtitles.as_mut().unwrap();
        subtitles.lines[2].unsure = Some(Unsure::Limit);
        assert!(over_limit(edits.subtitles.as_ref()));
        assert_eq!(
            filtered_lines(edits.subtitles.as_ref(), LineFilter::Unsure),
            [2]
        );
        assert_eq!(filtered_lines(None, LineFilter::All), Vec::<usize>::new());
    }

    #[test]
    fn the_swatches_name_the_colors_of_the_speaker_numbers() {
        let swatches: Vec<(&str, &str)> = speaker_swatches().collect();
        assert_eq!(swatches.len(), 7);
        assert_eq!(swatches[0], ("White", "#FFFFFF"));
        assert_eq!(swatches[1], ("Cyan", "#33E0FF"));
        assert_eq!(swatches[6], ("Red", "#FF4D4D"));
    }
}
