//! The subtitles of one clip in the editor (`design/v2/spec.md` sections 18 and 22, WP-U9 and
//! WP-U12): the rules of the picture that the player repeats, and the operations of the tab
//! `Subtitles`. The Rust form of `ui/src/lib/subtitles.ts`.
//!
//! Each operation returns the new edits, or `None` when nothing changes, so each change is 1
//! step of `Undo` (section 18.3 rule 8). All times are clip times in ms.
//!
//! These rules are in Rust already and are not copied here: `fn8_types::edit` (`MIN_LINE_MS`,
//! `DEFAULT_SUBTITLE_FONT`, `SubtitleStyle::default`, `SubtitleSize::height_fraction`,
//! `SubtitleKind::default_position`, `SubtitleStyle::block_position`, `parse_hex_color`,
//! `SubtitleLine::text`, `ClipEdits::track_muted`, `validate_lines` and the subtitle rules of
//! `ClipEdits::validate`), and `fn8_subtitles::voice_sources` (the voice tracks of a clip).

use fn8_subtitles::{DownloadFailure, ModelState, voice_sources};
use fn8_types::clip::ClipMeta;
use fn8_types::edit::{
    ClipEdits, MIN_LINE_MS, SubtitleKind, SubtitleLine, SubtitlePosition, SubtitleStyle,
    SubtitleWord, VoiceTrack, parse_hex_color,
};

use crate::edits::{Drag, dragged, round_half_up};
use crate::speakers::{next_of_speaker, previous_of_speaker};

/// The 6 colors of a palette (section 18.8 rule 1): the name and `#RRGGBB` of each.
pub const PALETTE: [(&str, &str); 6] = [
    ("White", "#FFFFFF"),
    ("Yellow", "#FFE600"),
    ("Green", "#5CFF5C"),
    ("Cyan", "#33E0FF"),
    ("Pink", "#FF5CCD"),
    ("Red", "#FF4D4D"),
];
/// The block goes to the center line within this distance (section 18.8 rule 6).
pub const SNAP: f64 = 0.02;
/// The widest block: a part of the width of the export picture or of the crop frame (section
/// 18.7). The same value as the private width limit of `fn8_export` text.rs.
pub const WIDTH_LIMIT: f64 = 0.9;
/// The most words of a group of Word pop (section 18.7 rule 1).
const GROUP_WORDS: usize = 3;

/// The tooltip of `Subtitles failed`, in the tab and in the queue (section 18.14).
pub const SUBTITLES_FAILED: &str =
    "The speech model stopped with an error, and the clip did not change.";

/// The tooltip of `Download failed` for each reason (section 18.14).
pub fn failed_tip(reason: DownloadFailure) -> &'static str {
    match reason {
        DownloadFailure::Network => {
            "fn8 cannot get the speech model, so check the network and try again."
        }
        DownloadFailure::Check => "The file did not pass its check, so fn8 deleted it.",
        DownloadFailure::DiskFull => {
            "The disk has less than 0.6 GB free, so make room and try again."
        }
    }
}

/// A dark text color (a luma below 50%) gets a white edge (section 18.7 rule 3). The luma of
/// the Svelte app: BT.601 weights on 0 to 255. A text that is not `#RRGGBB` is not dark.
pub fn is_dark(hex: &str) -> bool {
    parse_hex_color(hex).is_some_and(|[r, g, b]| {
        0.299 * f64::from(r) + 0.587 * f64::from(g) + 0.114 * f64::from(b) < 128.0
    })
}

/// The voice tracks of a clip (`fn8_subtitles::voice_sources`): `Mic` and `Discord`, or `Mix`
/// for an old clip. Empty: no voice track.
pub fn voices_of(clip: &ClipMeta) -> Vec<VoiceTrack> {
    let tracks: Vec<_> = clip.tracks.iter().map(|t| t.id).collect();
    voice_sources(&clip.path, &tracks)
        .map(|sources| sources.into_iter().map(|s| s.track).collect())
        .unwrap_or_default()
}

/// The current word of `line` at `ms` (fn8_export text.rs): the last word that started at or
/// before `ms`, else the first word. Between 2 words, the word before stays (section 18.7 rule
/// 2).
pub fn current_word(line: &SubtitleLine, ms: f64) -> usize {
    line.words
        .iter()
        .rposition(|w| f64::from(w.start_ms) <= ms)
        .unwrap_or(0)
}

/// The pieces of a line: for `Line` the rows (each at most `max_width` wide) `rows_at_once` at
/// a time (2, or 1 for a line that shares its time with a different line, section 22.8 rule 7),
/// for `Word pop` groups of up to 3 words that fit `max_width`. A piece is a list of rows, each
/// a list of word indexes. `widths[i]` is the width of word `i`.
///
/// A second copy of the private `pieces` of `fn8_export` text.rs (contract change request:
/// make it public with the word indexes of each piece).
pub fn pieces(
    kind: SubtitleKind,
    widths: &[f32],
    space: f32,
    max_width: f32,
    rows_at_once: usize,
) -> Vec<Vec<Vec<usize>>> {
    let mut groups: Vec<Vec<Vec<usize>>> = Vec::new();
    match kind {
        SubtitleKind::Line => {
            let mut rows: Vec<Vec<usize>> = Vec::new();
            let mut row_width = 0.0;
            for (w, &width) in widths.iter().enumerate() {
                match rows.last_mut() {
                    Some(row) if row_width + space + width <= max_width => {
                        row.push(w);
                        row_width += space + width;
                    }
                    _ => {
                        rows.push(vec![w]);
                        row_width = width;
                    }
                }
            }
            groups.extend(rows.chunks(rows_at_once.max(1)).map(<[Vec<usize>]>::to_vec));
        }
        SubtitleKind::Pop => {
            let mut group: Vec<usize> = Vec::new();
            let mut group_width = 0.0;
            for (w, &width) in widths.iter().enumerate() {
                if !group.is_empty()
                    && (group.len() == GROUP_WORDS || group_width + space + width > max_width)
                {
                    groups.push(vec![std::mem::take(&mut group)]);
                }
                group_width = if group.is_empty() {
                    width
                } else {
                    group_width + space + width
                };
                group.push(w);
            }
            if !group.is_empty() {
                groups.push(vec![group]);
            }
        }
    }
    groups
}

/// The piece of `line` that shows at `ms`: a piece starts at its first word, the first piece
/// at the line start. `list` can be the pieces of an older line: a word that went starts no
/// piece.
pub fn piece_at<'a>(line: &SubtitleLine, list: &'a [Vec<Vec<usize>>], ms: f64) -> &'a [Vec<usize>] {
    let at = list
        .iter()
        .enumerate()
        .rposition(|(index, piece)| {
            index == 0
                || piece
                    .first()
                    .and_then(|row| row.first())
                    .and_then(|&word| line.words.get(word))
                    .is_some_and(|word| f64::from(word.start_ms) <= ms)
        })
        .unwrap_or(0);
    list.get(at).map_or(&[], Vec::as_slice)
}

/// The edits with `lines`; no line removes the subtitles.
fn with_lines(edits: &ClipEdits, lines: Vec<SubtitleLine>) -> Option<ClipEdits> {
    let subtitles = edits.subtitles.as_ref()?;
    let mut next = edits.clone();
    next.subtitles = (!lines.is_empty()).then(|| {
        let mut subtitles = subtitles.clone();
        subtitles.lines = lines;
        subtitles
    });
    Some(next)
}

/// Set the style (section 18.8). A new `kind` keeps a position that the user set (rule 7):
/// the caller changes only the fields of the control.
pub fn set_style(edits: &ClipEdits, style: &SubtitleStyle) -> Option<ClipEdits> {
    let subtitles = edits.subtitles.as_ref()?;
    if subtitles.style == *style {
        return None;
    }
    let mut next = edits.clone();
    next.subtitles.as_mut()?.style = style.clone();
    Some(next)
}

/// Move the block to `x`, `y`: parts of the export picture, which is the crop frame with a crop
/// (section 18.8 rule 6). It goes to the center line within 2%, and it stays inside the
/// picture.
pub fn place_block(x: f64, y: f64) -> SubtitlePosition {
    let snapped = if (x - 0.5).abs() <= SNAP { 0.5 } else { x };
    let round = |n: f64| round_half_up(n.clamp(0.0, 1.0) * 1000.0) / 1000.0;
    SubtitlePosition {
        x: round(snapped),
        y: round(y),
    }
}

/// New words for line `index` from the typed `text` (section 18.9 rule 3). A word that did not
/// change keeps its times. A new or changed word gets a part of the time between the words
/// around it, by its number of characters. No word: the line goes away (rule `X` while the
/// user types).
pub fn set_words(edits: &ClipEdits, index: usize, text: &str) -> Option<ClipEdits> {
    let lines = &edits.subtitles.as_ref()?.lines;
    let line = lines.get(index)?;
    let texts: Vec<&str> = text.split_whitespace().collect();
    if texts.join(" ") == line.text() {
        return None;
    }
    let mut next = lines.clone();
    if texts.is_empty() {
        next.remove(index);
    } else {
        next[index].words = retime(line, &texts);
    }
    with_lines(edits, next)
}

/// The length of a word as the Svelte app counts it (UTF-16 units).
fn chars(word: &str) -> usize {
    word.encode_utf16().count()
}

/// The words `texts` in `line`: the longest run of kept words keeps its times, the others share
/// the gaps by characters.
fn retime(line: &SubtitleLine, texts: &[&str]) -> Vec<SubtitleWord> {
    let old = &line.words;
    // The longest common subsequence of the old and the new words.
    let mut table = vec![vec![0usize; texts.len() + 1]; old.len() + 1];
    for i in (0..old.len()).rev() {
        for j in (0..texts.len()).rev() {
            table[i][j] = if old[i].text == texts[j] {
                table[i + 1][j + 1] + 1
            } else {
                table[i + 1][j].max(table[i][j + 1])
            };
        }
    }
    let mut kept: Vec<Option<&SubtitleWord>> = vec![None; texts.len()];
    let (mut i, mut j) = (0, 0);
    while i < old.len() && j < texts.len() {
        if old[i].text == texts[j] {
            kept[j] = Some(&old[i]);
            i += 1;
            j += 1;
        } else if table[i + 1][j] >= table[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    let mut words: Vec<SubtitleWord> = Vec::with_capacity(texts.len());
    let mut j = 0;
    while j < texts.len() {
        if let Some(same) = kept[j] {
            words.push(same.clone());
            j += 1;
            continue;
        }
        let end = (j..texts.len())
            .find(|&e| kept[e].is_some())
            .unwrap_or(texts.len());
        // The gap between the word before (or the line start) and the next kept word (or the
        // line end).
        let to = kept
            .get(end)
            .copied()
            .flatten()
            .map_or(line.end_ms, |w| w.start_ms);
        let from = words
            .last()
            .map_or(line.start_ms, |p| p.end_ms.max(p.start_ms))
            .min(to);
        let run = &texts[j..end];
        let total: usize = run.iter().map(|w| chars(w)).sum();
        let (mut at, mut used) = (from, 0);
        for word in run {
            used += chars(word);
            let stop =
                round_half_up(f64::from(from) + f64::from(to - from) * used as f64 / total as f64)
                    as u32;
            words.push(SubtitleWord {
                text: (*word).to_string(),
                start_ms: at,
                end_ms: stop,
            });
            at = stop;
        }
        j = end;
    }
    words
}

/// The word before which a split of `line` at the playhead `ms` cuts: the playhead is between 2
/// words. `None` else.
pub fn split_word_at(line: &SubtitleLine, ms: f64) -> Option<usize> {
    let at = line.words.iter().position(|w| f64::from(w.start_ms) > ms)?;
    (at > 0 && ms >= f64::from(line.start_ms)).then_some(at)
}

/// True when a split before word `at` leaves 0.5 s of the line on each side (the rule of
/// `fn8_subtitles::speakers::split_line`).
pub fn can_split_at(line: &SubtitleLine, at: Option<usize>) -> bool {
    let Some(at) = at.filter(|&a| a > 0 && a < line.words.len()) else {
        return false;
    };
    let cut = line.words[at].start_ms;
    cut >= line.start_ms + MIN_LINE_MS && line.end_ms >= cut + MIN_LINE_MS
}

/// Join line `index` with the next line of its speaker (J, section 22.7): 1 line from the start
/// of the first to the end of the second. `None` when the speaker has no later line.
pub fn join_lines(edits: &ClipEdits, index: usize) -> Option<ClipEdits> {
    let subtitles = edits.subtitles.as_ref()?;
    let at = next_of_speaker(Some(subtitles), index)?;
    let mut lines = subtitles.lines.clone();
    let next = lines.remove(at);
    let line = &mut lines[index];
    line.end_ms = next.end_ms;
    line.words.extend(next.words);
    with_lines(edits, lines)
}

/// Remove line `index` (X). The last line removes the subtitles.
pub fn remove_line(edits: &ClipEdits, index: usize) -> Option<ClipEdits> {
    let lines = &edits.subtitles.as_ref()?.lines;
    if index >= lines.len() {
        return None;
    }
    let mut next = lines.clone();
    next.remove(index);
    with_lines(edits, next)
}

/// A drag in a subtitle lane, or a key on an end of the selected bar (section 18.6 rules 7 to
/// 9): `Start` moves the start, `End` the end, `Move` the whole line to start at `ms`. The line
/// stops at the lines of its speaker before and after it, and at 0.5 s; its words scale to the
/// new length. The lines stay in the order of their start. Returns the edits and the new place
/// of the line, or `None` when nothing changes.
pub fn move_line_time(
    edits: &ClipEdits,
    index: usize,
    mode: Drag,
    ms: f64,
    duration_ms: u32,
) -> Option<(ClipEdits, usize)> {
    let subtitles = edits.subtitles.as_ref()?;
    let line = subtitles.lines.get(index)?;
    let low = previous_of_speaker(Some(subtitles), index).map_or(0, |b| subtitles.lines[b].end_ms);
    let high = next_of_speaker(Some(subtitles), index)
        .map_or(duration_ms, |a| subtitles.lines[a].start_ms);
    let (start, end) = dragged(
        (line.start_ms, line.end_ms),
        (low, high),
        mode,
        ms,
        MIN_LINE_MS,
    );
    if start == line.start_ms && end == line.end_ms {
        return None;
    }
    let length = f64::from(line.end_ms - line.start_ms);
    let scale = |t: u32| {
        let scaled = round_half_up(
            f64::from(start)
                + (f64::from(t) - f64::from(line.start_ms)) * f64::from(end - start) / length,
        );
        (scaled.max(0.0) as u32).min(end)
    };
    let mut moved = line.clone();
    moved.start_ms = start;
    moved.end_ms = end;
    for word in &mut moved.words {
        word.start_ms = scale(word.start_ms);
        word.end_ms = scale(word.end_ms);
    }
    let mut order: Vec<(usize, SubtitleLine)> =
        subtitles.lines.iter().cloned().enumerate().collect();
    order[index].1 = moved;
    order.sort_by_key(|(_, l)| (l.start_ms, l.speaker));
    let place = order.iter().position(|&(i, _)| i == index)?;
    let lines = order.into_iter().map(|(_, l)| l).collect();
    Some((with_lines(edits, lines)?, place))
}

/// The bytes of the model state for a progress bar or a size: done and total of a download, or
/// the size on the disk.
pub fn model_bytes(model: &ModelState) -> (u64, u64) {
    match *model {
        ModelState::Downloading {
            done_bytes,
            total_bytes,
        } => (done_bytes, total_bytes),
        ModelState::Ready { disk_bytes } => (disk_bytes, disk_bytes),
        ModelState::None { download_bytes, .. } | ModelState::Failed { download_bytes, .. } => {
            (0, download_bytes)
        }
    }
}

/// The percent of a download, 0 to 100.
pub fn download_percent(model: &ModelState) -> u64 {
    match *model {
        ModelState::Downloading {
            done_bytes,
            total_bytes,
        } if total_bytes > 0 => done_bytes.saturating_mul(100) / total_bytes,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use fn8_types::edit::Subtitles;
    use fn8_types::tracks::{TrackId, TrackInfo};
    use fn8_ui::MockBackend;
    use fn8_ui::speakers::edit_speakers;
    use fn8_ui::types::SpeakerChange;
    use serde::Deserialize;

    use super::*;
    use crate::edits::new_edits;
    use crate::speakers::shown_at;

    /// The answers of the engine that `crates/fn8-ui/tests/contract.rs` writes for the Svelte
    /// app: a muted track hides its lines, a line in a removed part hides, and the current word
    /// of `Word pop`.
    const SUBTITLE_RULES: &str = include_str!("../../../ui/src/lib/fixtures/subtitle_rules.json");

    #[derive(Deserialize)]
    struct RuleCase {
        name: String,
        edits: ClipEdits,
        at_ms: u32,
        line: Option<usize>,
        current_word: Option<usize>,
    }

    fn cases() -> Vec<RuleCase> {
        serde_json::from_str(SUBTITLE_RULES).unwrap()
    }

    #[test]
    fn the_fixture_has_each_of_the_3_rules() {
        let cases = cases();
        let names: Vec<&str> = cases.iter().map(|c| c.name.as_str()).collect();
        let names = names.join(" | ");
        for rule in ["muted", "removed part", "Word pop"] {
            assert!(names.contains(rule), "{rule}");
        }
        assert!(cases.iter().any(|c| c.line.is_none()));
        assert!(cases.iter().any(|c| c.current_word.is_some_and(|w| w > 0)));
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

    /// The picture shows what the export draws in case `index` of `subtitle_rules.json`.
    fn subtitle_rule(index: usize) {
        let c = &cases()[index];
        let (placed, kept) = (c.edits.placed_lines(), c.edits.kept_segments());
        let ms = f64::from(c.at_ms);
        let shown = shown_at(&c.edits, ms, &placed, &kept);
        assert_eq!(shown.first().map(|s| s.line), c.line, "{}", c.name);
        let subtitles = c.edits.subtitles.as_ref().unwrap();
        let pop = subtitles.style.kind == SubtitleKind::Pop;
        let word = c
            .line
            .filter(|_| pop)
            .map(|l| current_word(&subtitles.lines[l], ms));
        assert_eq!(word, c.current_word, "{}", c.name);
    }

    fixture_cases!(subtitle_rule:
        shows_a_mic_line = 0,
        shows_no_line_of_the_muted_mic = 1,
        shows_a_discord_line_with_mic_muted = 2,
        shows_no_line_in_a_removed_part = 3,
        shows_a_line_after_the_removed_part_at_half_speed = 4,
        shows_no_line_before_the_start_handle = 5,
        shows_nothing_between_2_lines = 6,
        shows_no_line_of_the_muted_mix_of_an_old_clip = 7,
        word_pop_before_the_first_word_shows_the_first_word = 8,
        word_pop_at_the_start_of_word_2 = 9,
        word_pop_between_word_2_and_word_3_shows_word_2 = 10,
        word_pop_shows_the_last_word_until_the_end = 11,
        line_has_no_current_word = 12,
    );

    #[test]
    fn each_case_of_subtitle_rules_has_its_test() {
        assert_eq!(cases().len(), 13);
    }

    /// A line of `texts`, 1 word each 300 ms from `start`, 250 ms long; the line ends 300 ms
    /// after its last word.
    fn line(texts: &str, start: u32) -> SubtitleLine {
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
            track: VoiceTrack::Mic,
            speaker: 0,
            unsure: None,
            share: None,
        }
    }

    const DURATION: u32 = 30_000;

    fn base(lines: Vec<SubtitleLine>) -> ClipEdits {
        ClipEdits {
            subtitles: Some(Subtitles::from_lines(SubtitleStyle::default(), lines)),
            ..new_edits(DURATION, &[TrackId::Game, TrackId::Discord, TrackId::Mic])
        }
    }

    fn subs(edits: &ClipEdits) -> &[SubtitleLine] {
        edits.subtitles.as_ref().map_or(&[], |s| &s.lines[..])
    }

    fn two() -> ClipEdits {
        base(vec![
            line("he is low he is one shot", 9_000),
            line("last one on site", 12_300),
        ])
    }

    #[test]
    fn a_changed_word_gets_the_time_of_the_old_word_and_unchanged_words_keep_theirs() {
        let edits = two();
        let next = set_words(&edits, 0, "he is low he is one shot now").unwrap();
        let l = &subs(&next)[0];
        assert_eq!(l.text(), "he is low he is one shot now");
        assert_eq!(l.words[..7], subs(&edits)[0].words[..]);
        assert!(l.words[7].start_ms >= l.words[6].end_ms);
        assert!(l.words[7].end_ms <= l.end_ms);
        assert_eq!(next.validate(DURATION), Ok(()));
        let changed = set_words(&edits, 0, "she is low he is one shot").unwrap();
        let changed = &subs(&changed)[0];
        assert_eq!(changed.words[0].start_ms, 9_000);
        assert_eq!(changed.words[1..], subs(&edits)[0].words[1..]);
    }

    #[test]
    fn new_words_share_their_gap_by_characters_and_the_edits_stay_valid() {
        let next = set_words(&two(), 0, "he is low, really really low, he is one shot").unwrap();
        assert_eq!(next.validate(DURATION), Ok(()));
        let really: Vec<&SubtitleWord> = subs(&next)[0]
            .words
            .iter()
            .filter(|w| w.text == "really")
            .collect();
        assert_eq!(
            really[0].end_ms - really[0].start_ms,
            really[1].end_ms - really[1].start_ms
        );
    }

    #[test]
    fn no_words_remove_the_line_and_the_same_words_change_nothing() {
        let edits = two();
        assert_eq!(subs(&set_words(&edits, 0, "   ").unwrap()).len(), 1);
        assert_eq!(set_words(&edits, 0, "he is low he is one shot"), None);
    }

    #[test]
    fn split_cuts_at_the_start_of_a_word_and_needs_half_a_second_on_each_side() {
        let edits = two();
        let change = SpeakerChange::SplitLine { line: 0, word: 3 };
        let split = edit_speakers(
            &MockBackend::new(),
            Path::new("clip.mp4"),
            edits.clone(),
            change,
        )
        .unwrap();
        let (a, b) = (&subs(&split.edits)[0], &subs(&split.edits)[1]);
        assert_eq!(split.line, Some(1));
        assert_eq!(a.text(), "he is low");
        assert_eq!(b.text(), "he is one shot");
        assert_eq!(a.end_ms, b.start_ms);
        assert_eq!(b.start_ms, 9_900);
        assert_eq!(split.edits.validate(DURATION), Ok(()));
        let first = &subs(&edits)[0];
        assert!(can_split_at(first, Some(3)));
        assert!(!can_split_at(first, Some(1)));
        assert!(!can_split_at(first, Some(0)));
        assert_eq!(split_word_at(first, 9_950.0), Some(4));
        assert_eq!(split_word_at(first, 8_000.0), None);
    }

    #[test]
    fn join_makes_1_line_of_2_and_the_last_line_has_no_join() {
        let edits = two();
        let next = join_lines(&edits, 0).unwrap();
        assert_eq!(subs(&next).len(), 1);
        assert_eq!(subs(&next)[0].end_ms, subs(&edits)[1].end_ms);
        assert_eq!(next.validate(DURATION), Ok(()));
        assert_eq!(join_lines(&edits, 1), None);
    }

    #[test]
    fn remove_of_the_last_line_removes_the_subtitles() {
        let one = remove_line(&two(), 0).unwrap();
        assert_eq!(subs(&one).len(), 1);
        let none = remove_line(&one, 0).unwrap();
        assert!(none.subtitles.is_none());
    }

    #[test]
    fn the_ends_stop_at_the_next_line_of_the_speaker_and_at_half_a_second_and_the_words_scale() {
        let edits = two();
        let (first, second) = (subs(&edits)[0].clone(), subs(&edits)[1].clone());
        let moved =
            |index, mode, ms: f64| move_line_time(&edits, index, mode, ms, DURATION).unwrap().0;
        assert_eq!(
            subs(&moved(0, Drag::End, 20_000.0))[0].end_ms,
            second.start_ms
        );
        assert_eq!(subs(&moved(1, Drag::Start, 0.0))[1].start_ms, first.end_ms);
        assert_eq!(
            subs(&moved(0, Drag::Start, 20_000.0))[0].start_ms,
            first.end_ms - 500
        );
        let start = moved(0, Drag::Move, 0.0);
        assert_eq!(subs(&start)[0].start_ms, 0);
        assert_eq!(subs(&start)[0].words[0].start_ms, 0);
        // 2350 ms to 2820 ms: each word time grows by 1.2.
        let longer = moved(0, Drag::End, f64::from(first.end_ms + 470));
        assert_eq!(longer.validate(DURATION), Ok(()));
        let l = &subs(&longer)[0];
        assert_eq!(l.words[1].start_ms - l.start_ms, 360);
    }

    #[test]
    fn a_new_style_keeps_a_position_that_the_user_set() {
        let edits = base(vec![line("gg", 1_000)]);
        let style = |e: &ClipEdits| e.subtitles.as_ref().unwrap().style.clone();
        let position = Some(SubtitlePosition { x: 0.3, y: 0.5 });
        let placed = set_style(
            &edits,
            &SubtitleStyle {
                position,
                ..style(&edits)
            },
        )
        .unwrap();
        let pop = SubtitleStyle {
            kind: SubtitleKind::Pop,
            ..style(&placed)
        };
        assert_eq!(
            set_style(&placed, &pop)
                .unwrap()
                .subtitles
                .unwrap()
                .style
                .position,
            position
        );
        let line_kind = SubtitleStyle {
            kind: SubtitleKind::Line,
            ..style(&edits)
        };
        assert_eq!(set_style(&edits, &line_kind), None);
    }

    #[test]
    fn the_block_goes_to_the_center_line_within_2_percent_and_stays_inside_the_picture() {
        assert_eq!(place_block(0.515, 0.5).x, 0.5);
        assert_eq!(place_block(0.53, 0.5).x, 0.53);
        assert_eq!(place_block(1.3, 1.4), SubtitlePosition { x: 1.0, y: 1.0 });
    }

    #[test]
    fn a_dark_text_color_gets_a_white_edge() {
        assert!(!is_dark("#FFFFFF"));
        assert!(!is_dark("#FFE600"));
        assert!(is_dark("#202020"));
        assert!(!is_dark("black"));
    }

    const WIDTHS: [f32; 5] = [3.0, 2.0, 5.0, 4.0, 2.0];

    #[test]
    fn word_pop_shows_3_words_or_fewer_when_3_do_not_fit() {
        assert_eq!(
            pieces(SubtitleKind::Pop, &WIDTHS, 1.0, 100.0, 2),
            [vec![vec![0, 1, 2]], vec![vec![3, 4]]]
        );
        assert_eq!(
            pieces(SubtitleKind::Pop, &WIDTHS, 1.0, 8.0, 2),
            [vec![vec![0, 1]], vec![vec![2]], vec![vec![3, 4]]]
        );
    }

    #[test]
    fn line_shows_rows_of_the_width_limit_2_rows_at_a_time() {
        let list = pieces(SubtitleKind::Line, &WIDTHS, 1.0, 7.0, 2);
        assert_eq!(list, [vec![vec![0, 1], vec![2]], vec![vec![3, 4]]]);
        let l = line("a b c d e", 0);
        assert_eq!(piece_at(&l, &list, 0.0), [vec![0, 1], vec![2]]);
        assert_eq!(
            piece_at(&l, &list, f64::from(l.words[3].start_ms)),
            [vec![3, 4]]
        );
        let shared = pieces(SubtitleKind::Line, &WIDTHS, 1.0, 7.0, 1);
        assert_eq!(shared.len(), 3);
    }

    #[test]
    fn the_pieces_of_an_older_line_start_no_piece_at_a_word_that_went() {
        let list = pieces(SubtitleKind::Line, &WIDTHS, 1.0, 7.0, 2);
        // The line lost its last 2 words; the pieces are the pieces of before.
        let l = line("a b c", 0);
        assert_eq!(piece_at(&l, &list, 60_000.0), [vec![0, 1], vec![2]]);
    }

    #[test]
    fn the_current_word_is_the_last_word_that_started() {
        let l = line("a b c", 1_000);
        assert_eq!(current_word(&l, 500.0), 0);
        assert_eq!(current_word(&l, 1_300.0), 1);
        assert_eq!(current_word(&l, 1_550.0), 1);
        assert_eq!(current_word(&l, 9_000.0), 2);
    }

    #[test]
    fn a_model_shows_its_bytes_and_the_percent_of_its_download() {
        let downloading = ModelState::Downloading {
            done_bytes: 13_000_000,
            total_bytes: 36_555_423,
        };
        assert_eq!(model_bytes(&downloading), (13_000_000, 36_555_423));
        assert_eq!(download_percent(&downloading), 35);
        let ready = ModelState::Ready {
            disk_bytes: 35_589_892,
        };
        assert_eq!(model_bytes(&ready), (35_589_892, 35_589_892));
        assert_eq!(download_percent(&ready), 0);
        let failed = ModelState::Failed {
            reason: DownloadFailure::Check,
            download_bytes: 36_555_423,
            disk_bytes: 35_589_892,
        };
        assert_eq!(model_bytes(&failed), (0, 36_555_423));
        let empty = ModelState::Downloading {
            done_bytes: 0,
            total_bytes: 0,
        };
        assert_eq!(download_percent(&empty), 0);
    }

    #[test]
    fn each_failure_has_its_tooltip() {
        assert_eq!(
            failed_tip(DownloadFailure::DiskFull),
            "The disk has less than 0.6 GB free, so make room and try again."
        );
        assert_eq!(
            failed_tip(DownloadFailure::Network),
            "fn8 cannot get the speech model, so check the network and try again."
        );
        assert!(SUBTITLES_FAILED.ends_with("the clip did not change."));
    }

    #[test]
    fn a_clip_has_mic_and_discord_voices_or_the_mix_of_an_old_clip() {
        let clip = |ids: &[TrackId]| ClipMeta {
            path: PathBuf::from("Valorant/clip.mp4"),
            game: "Valorant".into(),
            created_unix_ms: 0,
            duration_ms: DURATION,
            bytes: 1,
            limit_bytes: None,
            width: 1600,
            height: 900,
            fps: 60,
            favorite: false,
            title: None,
            tracks: ids.iter().map(|&id| TrackInfo::new(id, 2)).collect(),
            bookmarks: Vec::new(),
        };
        assert_eq!(voices_of(&clip(&[])), [VoiceTrack::Mix]);
        assert_eq!(
            voices_of(&clip(&[TrackId::Game, TrackId::Discord, TrackId::Mic])),
            [VoiceTrack::Mic, VoiceTrack::Discord]
        );
        assert_eq!(voices_of(&clip(&[TrackId::Game])), []);
    }
}
