//! The rules that make lines from words (`design/v2/spec.md` section 18.3, rules 1 and 5, and
//! section 22.3 rule 1).
//!
//! 1. A new line starts after a pause of [`LineRules::pause_ms`] or more, after a word that
//!    ends with `.`, `?` or `!`, and after [`LineRules::max_words`] words.
//! 2. A line ends [`LineRules::tail_ms`] after its last word, or at the start of the next line
//!    of its track, and lasts at least [`LineRules::min_ms`].
//! 3. The lines of the voice tracks go into 1 list in the order of their start. The lines of
//!    one speaker never overlap: a line that starts before the end of the line before it of
//!    the same speaker waits for that end (its words move with it). The lines of 2 speakers
//!    keep their real times (section 22.18 need 2). A line that cannot get its shortest
//!    length before the end of the clip is dropped.

use fn8_types::edit::{MIN_LINE_MS, SubtitleLine, SubtitleWord, VoiceTrack, default_speaker};

/// The values of the line rules. [`LineRules::default`] has the values of the design.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LineRules {
    /// A pause of this length or more between 2 words starts a new line.
    pub pause_ms: u32,
    /// The most words in a line.
    pub max_words: usize,
    /// A line shows this long after the end of its last word.
    pub tail_ms: u32,
    /// The shortest line.
    pub min_ms: u32,
}

impl Default for LineRules {
    fn default() -> Self {
        LineRules {
            pause_ms: 600,
            max_words: 12,
            tail_ms: 300,
            min_ms: MIN_LINE_MS,
        }
    }
}

fn ends_sentence(word: &SubtitleWord) -> bool {
    word.text
        .trim_end_matches(['"', '\'', ')', '\u{201D}', '\u{2019}'])
        .ends_with(['.', '?', '!', '\u{2026}'])
}

/// The lines of one track. `words` must be in the order of time.
pub fn track_lines(
    words: &[SubtitleWord],
    track: VoiceTrack,
    rules: &LineRules,
) -> Vec<SubtitleLine> {
    let mut groups: Vec<Vec<SubtitleWord>> = Vec::new();
    for word in words {
        let new = match groups.last() {
            None => true,
            Some(group) => {
                let last = group.last().expect("groups are never empty");
                word.start_ms.saturating_sub(last.end_ms) >= rules.pause_ms
                    || ends_sentence(last)
                    || group.len() >= rules.max_words
            }
        };
        if new {
            groups.push(vec![word.clone()]);
        } else {
            groups.last_mut().expect("checked above").push(word.clone());
        }
    }
    let starts: Vec<u32> = groups.iter().map(|g| g[0].start_ms).collect();
    groups
        .into_iter()
        .enumerate()
        .map(|(i, words)| {
            let start_ms = words[0].start_ms;
            let last_end = words.iter().map(|w| w.end_ms).max().unwrap_or(start_ms);
            let mut end_ms = (last_end + rules.tail_ms).max(start_ms + rules.min_ms);
            if let Some(&next) = starts.get(i + 1)
                && next < end_ms
                && next >= start_ms + rules.min_ms
                && next >= last_end
            {
                end_ms = next;
            }
            SubtitleLine {
                start_ms,
                end_ms,
                words,
                track,
                speaker: default_speaker(track),
                unsure: None,
                share: None,
            }
        })
        .collect()
}

/// The lines of all voice tracks in 1 list inside a clip of `duration_ms`, in the order of
/// their start, without overlaps between lines of one speaker.
pub fn merge_lines(
    mut lines: Vec<SubtitleLine>,
    duration_ms: u32,
    rules: &LineRules,
) -> Vec<SubtitleLine> {
    lines.sort_by_key(|l| (l.start_ms, l.speaker));
    let mut speaker_end = [0u32; 256];
    let mut out: Vec<SubtitleLine> = Vec::with_capacity(lines.len());
    for mut line in lines {
        let earliest = speaker_end[usize::from(line.speaker)];
        if line.start_ms < earliest {
            let delay = earliest - line.start_ms;
            line.start_ms += delay;
            line.end_ms += delay;
            for word in &mut line.words {
                word.start_ms += delay;
                word.end_ms += delay;
            }
        }
        if line.start_ms + rules.min_ms > duration_ms {
            continue;
        }
        line.end_ms = line.end_ms.min(duration_ms);
        for word in &mut line.words {
            word.start_ms = word.start_ms.min(line.end_ms);
            word.end_ms = word.end_ms.min(line.end_ms);
        }
        speaker_end[usize::from(line.speaker)] = line.end_ms;
        out.push(line);
    }
    out.sort_by_key(|l| (l.start_ms, l.speaker));
    out
}

/// The lines of a clip of `duration_ms` from the words of each voice track.
pub fn make_lines(
    tracks: &[(VoiceTrack, Vec<SubtitleWord>)],
    duration_ms: u32,
    rules: &LineRules,
) -> Vec<SubtitleLine> {
    let lines = tracks
        .iter()
        .flat_map(|(track, words)| track_lines(words, *track, rules))
        .collect();
    merge_lines(lines, duration_ms, rules)
}

#[cfg(test)]
mod tests {
    use fn8_types::edit::validate_lines;

    use super::*;

    /// Words of `text` (space-separated), each 250 ms long, 50 ms apart, from `start_ms`.
    fn said(text: &str, start_ms: u32) -> Vec<SubtitleWord> {
        text.split_whitespace()
            .enumerate()
            .map(|(i, w)| {
                let start = start_ms + i as u32 * 300;
                SubtitleWord {
                    text: w.into(),
                    start_ms: start,
                    end_ms: start + 250,
                }
            })
            .collect()
    }

    fn texts(lines: &[SubtitleLine]) -> Vec<String> {
        lines.iter().map(SubtitleLine::text).collect()
    }

    /// Acceptance 3 of WP-SB2 and acceptance 1 of WP-SB4: each line inside the clip, in the
    /// order of the starts, after the line before it of its speaker, each word inside its
    /// line, the word times rising.
    fn assert_valid(lines: &[SubtitleLine], duration_ms: u32) {
        validate_lines(lines, duration_ms).unwrap();
        for (i, line) in lines.iter().enumerate() {
            for later in &lines[i + 1..] {
                assert!(later.start_ms >= line.start_ms);
                if later.speaker == line.speaker {
                    assert!(line.end_ms <= later.start_ms, "{line:?} {later:?}");
                }
            }
        }
        for line in lines {
            for pair in line.words.windows(2) {
                assert!(pair[0].start_ms <= pair[1].start_ms);
            }
            for word in &line.words {
                assert!(word.start_ms >= line.start_ms && word.end_ms <= line.end_ms);
            }
        }
    }

    #[test]
    fn a_pause_of_600_ms_starts_a_line_and_550_ms_does_not() {
        let mut words = said("he is low", 1_000);
        // "low" ends at 1_850. 600 ms later: a new line.
        words.extend(said("push now", 2_450));
        // "now" ends at 2_450 + 300 + 250 = 3_000. 550 ms later: the same line.
        words.extend(said("go", 3_550));
        let lines = track_lines(&words, VoiceTrack::Discord, &LineRules::default());
        assert_eq!(texts(&lines), vec!["he is low", "push now go"]);
        // The first line ends 0.3 s after its last word: before the next line starts.
        assert_eq!(lines[0].end_ms, 1_850 + 300);
        assert_eq!(lines[1].end_ms, 3_550 + 250 + 300);
        assert_valid(&lines, 30_000);
    }

    #[test]
    fn a_sentence_end_and_12_words_start_a_line() {
        let words = said(
            "nice. what? go! one two three four five six seven eight nine ten eleven twelve thirteen",
            0,
        );
        let lines = track_lines(&words, VoiceTrack::Mic, &LineRules::default());
        assert_eq!(
            texts(&lines),
            vec![
                "nice.",
                "what?",
                "go!",
                "one two three four five six seven eight nine ten eleven twelve",
                "thirteen"
            ]
        );
        // "nice." ends at 250 and "what?" starts at 300: the shortest line (0.5 s) wins over
        // the next start, so the line keeps its tail (250 + 300 ms) and the merge moves
        // "what?".
        assert_eq!(lines[0].end_ms, 550);
        assert_eq!(lines[1].start_ms, 300);
        let merged = merge_lines(lines, 30_000, &LineRules::default());
        assert_valid(&merged, 30_000);
        assert_eq!(merged.len(), 5);
    }

    #[test]
    fn a_line_lasts_at_least_half_a_second() {
        let lines = track_lines(&said("gg", 5_000), VoiceTrack::Mic, &LineRules::default());
        assert_eq!((lines[0].start_ms, lines[0].end_ms), (5_000, 5_550));
        let short = vec![SubtitleWord {
            text: "ok".into(),
            start_ms: 5_000,
            end_ms: 5_050,
        }];
        let lines = track_lines(&short, VoiceTrack::Mic, &LineRules::default());
        assert_eq!(lines[0].end_ms, 5_500);
    }

    /// Section 22.18 need 2: Mic and Discord speech at the same time keep their real times
    /// (2 speakers), and lines of one speaker never overlap: the later line waits.
    #[test]
    fn two_speakers_keep_their_times_and_one_speaker_waits() {
        let discord = said("he is low he is one shot", 9_000);
        let mic = said("i got him", 9_400);
        let lines = make_lines(
            &[(VoiceTrack::Mic, mic), (VoiceTrack::Discord, discord)],
            30_000,
            &LineRules::default(),
        );
        assert_valid(&lines, 30_000);
        assert_eq!(texts(&lines), vec!["he is low he is one shot", "i got him"]);
        assert_eq!((lines[0].track, lines[0].speaker), (VoiceTrack::Discord, 2));
        assert_eq!((lines[1].track, lines[1].speaker), (VoiceTrack::Mic, 1));
        assert_eq!(lines[1].start_ms, 9_400, "the Mic line keeps its time");
        assert!(lines[1].start_ms < lines[0].end_ms);

        // 2 lines of one speaker that overlap: the later one moves with its words.
        let mut late = track_lines(
            &said("i got him", 9_400),
            VoiceTrack::Mic,
            &LineRules::default(),
        );
        late.extend(track_lines(
            &said("go go", 9_800),
            VoiceTrack::Mic,
            &LineRules::default(),
        ));
        let merged = merge_lines(late, 30_000, &LineRules::default());
        assert_valid(&merged, 30_000);
        assert_eq!(merged[1].start_ms, merged[0].end_ms);
        assert_eq!(merged[1].words[0].start_ms, merged[1].start_ms);
        let gap = merged[1].words[1].start_ms - merged[1].words[0].start_ms;
        assert_eq!(gap, 300, "the words keep their rhythm");
    }

    #[test]
    fn many_overlapping_lines_stay_in_order_inside_the_clip() {
        let mut tracks = Vec::new();
        for (k, track) in [VoiceTrack::Mic, VoiceTrack::Discord]
            .into_iter()
            .enumerate()
        {
            let mut words = Vec::new();
            for i in 0..20u32 {
                words.extend(said("a b c.", i * 1_400 + k as u32 * 200));
            }
            tracks.push((track, words));
        }
        let lines = make_lines(&tracks, 30_000, &LineRules::default());
        assert_valid(&lines, 30_000);
        assert!(lines.len() > 10);
        assert!(lines.last().unwrap().end_ms <= 30_000);
    }

    #[test]
    fn a_line_at_the_clip_end_is_cut_or_dropped() {
        let lines = make_lines(
            &[(VoiceTrack::Mic, said("last words", 29_300))],
            30_000,
            &LineRules::default(),
        );
        assert_valid(&lines, 30_000);
        assert_eq!(lines[0].end_ms, 30_000);
        let none = make_lines(
            &[(VoiceTrack::Mic, said("late", 29_800))],
            30_000,
            &LineRules::default(),
        );
        assert!(none.is_empty());
    }
}
