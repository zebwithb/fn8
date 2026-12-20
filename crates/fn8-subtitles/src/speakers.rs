//! The changes of the speakers in the editor (`design/v2/spec.md` sections 22.6 and 22.7):
//! move lines to a speaker (keys 1 to 7), to a new speaker, merge 2 speakers, split a line at
//! a word, rename, hide, show only one, color, and `Not Mira`. Each function changes the
//! subtitles of one clip in memory; the screens store the result as 1 step of `Undo`.
//!
//! The rule of overlaps (section 22.7 rule 4): the lines of one speaker do not overlap. When a
//! line comes to a speaker with a line at the same time, the line that starts first ends at
//! the start of the other line. If that leaves less than 0.5 s for it (or a word of it starts
//! later), the 2 lines become 1 line (the rule of `Join`).

use fn8_types::edit::{
    MAX_SPEAKER_NAME, MAX_SPEAKERS, MIN_LINE_MS, Speaker, SubtitleLine, Subtitles, parse_hex_color,
};

/// Why a change of the speakers cannot be made.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SpeakerError {
    /// The clip has no subtitles.
    #[error("the clip has no subtitles")]
    NoSubtitles,
    /// The line does not exist.
    #[error("line {0} does not exist")]
    NoLine(usize),
    /// The speaker does not exist.
    #[error("speaker {0} does not exist")]
    NoSpeaker(u8),
    /// The clip has 7 speakers (`A clip has 7 speakers at most`).
    #[error("a clip has 7 speakers at most")]
    Full,
    /// A key that is not a speaker and not the first free number does nothing (section 22.7
    /// rule 1).
    #[error("{0} is not a speaker and not the first free number")]
    NotFree(u8),
    /// A name is longer than 24 characters.
    #[error("a name has 24 characters at most")]
    LongName,
    /// A color is not `#RRGGBB`.
    #[error("a color is not #RRGGBB")]
    Color,
    /// A split needs a word with 0.5 s of the line on each side of its start.
    #[error("a split needs 0.5 s of the line on each side of the word")]
    CannotSplit,
    /// A speaker cannot merge into itself.
    #[error("a speaker cannot merge into itself")]
    SameSpeaker,
    /// The owner of the `Mic` track stays: its lines can go to a different speaker, but it
    /// cannot merge away (section 22.6 rule 3).
    #[error("the owner cannot merge into a different speaker")]
    Owner,
}

/// The first number from 1 to 7 that no speaker has, or `None` with 7 speakers.
pub fn first_free(subtitles: &Subtitles) -> Option<u8> {
    (1..=MAX_SPEAKERS).find(|&n| subtitles.speaker(n).is_none())
}

fn speaker_mut(subtitles: &mut Subtitles, number: u8) -> Result<&mut Speaker, SpeakerError> {
    subtitles
        .speaker_mut(number)
        .ok_or(SpeakerError::NoSpeaker(number))
}

fn check_lines(subtitles: &Subtitles, lines: &[usize]) -> Result<(), SpeakerError> {
    match lines.iter().find(|&&i| i >= subtitles.lines.len()) {
        Some(&i) => Err(SpeakerError::NoLine(i)),
        None => Ok(()),
    }
}

/// Sorts the lines and the speakers, and returns the new index of each line that `marked`
/// had, in order.
fn sort_marked(subtitles: &mut Subtitles, marked: Vec<bool>) -> Vec<usize> {
    let mut tagged: Vec<(SubtitleLine, bool)> = std::mem::take(&mut subtitles.lines)
        .into_iter()
        .zip(marked)
        .collect();
    tagged.sort_by_key(|(l, _)| (l.start_ms, l.speaker));
    let mut found = Vec::new();
    for (i, (line, mark)) in tagged.into_iter().enumerate() {
        if mark {
            found.push(i);
        }
        subtitles.lines.push(line);
    }
    subtitles.speakers.sort_by_key(|s| s.number);
    found
}

/// The rule of overlaps for the lines of `number`; `marked` follows the lines (a joined line
/// is marked when one of its 2 lines was).
fn fix_overlaps(subtitles: &mut Subtitles, number: u8, marked: &mut Vec<bool>) {
    loop {
        let mut order: Vec<usize> = (0..subtitles.lines.len())
            .filter(|&i| subtitles.lines[i].speaker == number)
            .collect();
        order.sort_by_key(|&i| subtitles.lines[i].start_ms);
        let Some((a, b)) = order
            .windows(2)
            .map(|w| (w[0], w[1]))
            .find(|&(a, b)| subtitles.lines[a].end_ms > subtitles.lines[b].start_ms)
        else {
            return;
        };
        let cut = subtitles.lines[b].start_ms;
        let first = &subtitles.lines[a];
        let fits =
            cut >= first.start_ms + MIN_LINE_MS && first.words.iter().all(|w| w.start_ms < cut);
        if fits {
            let first = &mut subtitles.lines[a];
            first.end_ms = cut;
            for word in &mut first.words {
                word.end_ms = word.end_ms.min(cut);
            }
        } else {
            let second = subtitles.lines.remove(b);
            let mark = marked.remove(b);
            let a = if b < a { a - 1 } else { a };
            let first = &mut subtitles.lines[a];
            first.end_ms = first.end_ms.max(second.end_ms);
            first.words.extend(second.words);
            first.words.sort_by_key(|w| w.start_ms);
            first.unsure = None;
            marked[a] |= mark;
        }
    }
}

/// Moves the lines `lines` to the speaker `number` (the keys 1 to 7, a cell of the tools row,
/// a drag to a lane). The first free number makes a new speaker with the track of the first
/// line as its source. A moved line is sure; the key of its own speaker also makes it sure.
/// Returns the new index of the first moved line (it stays selected).
pub fn move_lines(
    subtitles: &mut Subtitles,
    lines: &[usize],
    number: u8,
) -> Result<usize, SpeakerError> {
    check_lines(subtitles, lines)?;
    let Some(&first) = lines.first() else {
        return Err(SpeakerError::NoLine(0));
    };
    if subtitles.speaker(number).is_none() {
        if first_free(subtitles) != Some(number) {
            return Err(SpeakerError::NotFree(number));
        }
        let source = subtitles.lines[first].track;
        subtitles.speakers.push(Speaker::new(number, source));
    }
    let mut marked = vec![false; subtitles.lines.len()];
    for &i in lines {
        let line = &mut subtitles.lines[i];
        line.speaker = number;
        line.unsure = None;
        marked[i] = true;
    }
    fix_overlaps(subtitles, number, &mut marked);
    Ok(sort_marked(subtitles, marked)[0])
}

/// `New`: moves the lines to a new speaker with the first free number. Returns that number
/// and the new index of the first line.
pub fn move_to_new(
    subtitles: &mut Subtitles,
    lines: &[usize],
) -> Result<(u8, usize), SpeakerError> {
    let number = first_free(subtitles).ok_or(SpeakerError::Full)?;
    let index = move_lines(subtitles, lines, number)?;
    Ok((number, index))
}

/// `Merge into`: each line of `from` goes to `into`, and `from` goes away (its number is
/// free). `into` keeps its name, color and hidden state, and gets the voice prints of `from`
/// (`Speaker::found`). The owner of the `Mic` track cannot go away.
pub fn merge(subtitles: &mut Subtitles, from: u8, into: u8) -> Result<(), SpeakerError> {
    if from == into {
        return Err(SpeakerError::SameSpeaker);
    }
    if speaker_mut(subtitles, from)?.is_owner() {
        return Err(SpeakerError::Owner);
    }
    let found = speaker_mut(subtitles, from)?.found.clone();
    let target = speaker_mut(subtitles, into)?;
    for f in found {
        if !target.found.contains(&f) {
            target.found.push(f);
        }
    }
    let mut marked = vec![false; subtitles.lines.len()];
    for line in &mut subtitles.lines {
        if line.speaker == from {
            line.speaker = into;
            line.unsure = None;
        }
    }
    subtitles.speakers.retain(|s| s.number != from);
    fix_overlaps(subtitles, into, &mut marked);
    sort_marked(subtitles, marked);
    Ok(())
}

/// `Split` at the word `word` (Shift+Enter): the second line starts at the start of that word.
/// Both lines keep the speaker, so the next key moves the second line (section 22.7 rule 6).
/// Returns the index of the second line.
pub fn split_line(
    subtitles: &mut Subtitles,
    index: usize,
    word: usize,
) -> Result<usize, SpeakerError> {
    check_lines(subtitles, &[index])?;
    let line = &subtitles.lines[index];
    let Some(at) = line.words.get(word).map(|w| w.start_ms) else {
        return Err(SpeakerError::CannotSplit);
    };
    if word == 0 || at < line.start_ms + MIN_LINE_MS || line.end_ms < at + MIN_LINE_MS {
        return Err(SpeakerError::CannotSplit);
    }
    let mut first = line.clone();
    let mut second = line.clone();
    second.words = first.words.split_off(word);
    first.end_ms = at;
    for w in &mut first.words {
        w.end_ms = w.end_ms.min(at);
    }
    second.start_ms = at;
    subtitles.lines[index] = first;
    subtitles.lines.insert(index + 1, second);
    let mut marked = vec![false; subtitles.lines.len()];
    marked[index + 1] = true;
    Ok(sort_marked(subtitles, marked)[0])
}

/// The name of the speaker: trimmed, `None` when empty (`Speaker` and the number again).
pub fn clean_name(name: &str) -> Result<Option<String>, SpeakerError> {
    let name = name.trim();
    if name.chars().count() > MAX_SPEAKER_NAME {
        return Err(SpeakerError::LongName);
    }
    Ok((!name.is_empty()).then(|| name.to_string()))
}

/// A name that the user typed (or took from a stored voice) for the speaker `number`, with
/// the stored voice that gets its print (`None`: no voice). The name is not `Recognized`.
pub fn rename(
    subtitles: &mut Subtitles,
    number: u8,
    name: &str,
    voice: Option<String>,
) -> Result<(), SpeakerError> {
    let name = clean_name(name)?;
    let speaker = speaker_mut(subtitles, number)?;
    speaker.voice = name.as_ref().and(voice);
    speaker.name = name;
    speaker.recognized = false;
    Ok(())
}

/// `Not Mira`: the speaker loses the name and the voice, and that voice does not name it in
/// this clip again. Returns the refused voice.
pub fn not_voice(subtitles: &mut Subtitles, number: u8) -> Result<Option<String>, SpeakerError> {
    let speaker = speaker_mut(subtitles, number)?;
    let voice = speaker.voice.take();
    if let Some(id) = &voice
        && !speaker.not_voices.contains(id)
    {
        speaker.not_voices.push(id.clone());
    }
    speaker.name = None;
    speaker.recognized = false;
    Ok(voice)
}

/// The rule of overlaps for each speaker, then the lines in order: after a change that did
/// not go through the functions of this module (`Split voices` on edited lines).
pub fn normalize(subtitles: &mut Subtitles) {
    let mut marked = vec![false; subtitles.lines.len()];
    for number in 1..=MAX_SPEAKERS {
        fix_overlaps(subtitles, number, &mut marked);
    }
    sort_marked(subtitles, marked);
}

/// The lines of the edits at the end of a `Split voices` run (section 22.11 rule 3): each line
/// of `current` (the stored lines now) takes the speaker, the doubt and the share of the line of
/// `split` (the lines of the run, with their new speakers) with the same start, end and track.
/// The user can edit the lines while the run works: each such edit stays. A line that the run
/// did not have (a split or a join of the user) keeps its speaker.
pub fn split_speakers(current: &[SubtitleLine], split: &[SubtitleLine]) -> Vec<SubtitleLine> {
    let mut taken = vec![false; split.len()];
    current
        .iter()
        .map(|line| {
            let mut line = line.clone();
            let found = split.iter().enumerate().position(|(i, job)| {
                !taken[i]
                    && job.start_ms == line.start_ms
                    && job.end_ms == line.end_ms
                    && job.track == line.track
            });
            if let Some(at) = found {
                taken[at] = true;
                let job = &split[at];
                line.speaker = job.speaker;
                line.unsure = job.unsure;
                line.share = job.share;
            }
            line
        })
        .collect()
}

/// The result of `Split voices` in the edits (section 22.11 rule 3): `lines` (the lines of
/// the edits with their new speakers) and `found` (the speakers of the new split,
/// `Transcript::speakers`). The owner of the `Mic` track keeps its name, color and hidden
/// state; each other speaker comes from the split.
pub fn apply_split(subtitles: &mut Subtitles, lines: Vec<SubtitleLine>, found: Vec<Speaker>) {
    let owner = subtitles.speakers.iter().find(|s| s.is_owner()).cloned();
    subtitles.lines = lines;
    subtitles.speakers = found;
    if let Some(mut owner) = owner {
        if owner.found.is_empty() {
            owner.found.push(1);
        }
        subtitles.speakers.retain(|s| s.number != 1);
        subtitles.speakers.push(owner);
    }
    for line in &subtitles.lines {
        if subtitles.speaker(line.speaker).is_none() {
            subtitles
                .speakers
                .push(Speaker::new(line.speaker, line.track));
        }
    }
    normalize(subtitles);
}

/// `Hide` or `Show` (H): the lines of the speaker on the picture.
pub fn set_hidden(subtitles: &mut Subtitles, number: u8, hidden: bool) -> Result<(), SpeakerError> {
    speaker_mut(subtitles, number)?.hidden = hidden;
    Ok(())
}

/// `Show only` (Shift+H): each other speaker is hidden and this one shows. When each other
/// speaker is hidden already, each speaker shows again.
pub fn show_only(subtitles: &mut Subtitles, number: u8) -> Result<(), SpeakerError> {
    speaker_mut(subtitles, number)?;
    let others_hidden = subtitles
        .speakers
        .iter()
        .filter(|s| s.number != number)
        .all(|s| s.hidden);
    for speaker in &mut subtitles.speakers {
        speaker.hidden = !others_hidden && speaker.number != number;
    }
    Ok(())
}

/// The color of the lines of the speaker, `#RRGGBB` (a swatch, the hex field or the wheel).
pub fn set_color(subtitles: &mut Subtitles, number: u8, color: &str) -> Result<(), SpeakerError> {
    let [r, g, b] = parse_hex_color(color).ok_or(SpeakerError::Color)?;
    speaker_mut(subtitles, number)?.color = format!("#{r:02X}{g:02X}{b:02X}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use fn8_types::edit::{SubtitleStyle, SubtitleWord, Unsure, VoiceTrack, validate_lines};

    use super::*;

    /// A line of `n` words of the speaker `speaker`, 1 word each 400 ms from `start_ms`.
    fn line(speaker: u8, start_ms: u32, n: u32) -> SubtitleLine {
        let words: Vec<SubtitleWord> = (0..n)
            .map(|i| SubtitleWord {
                text: format!("w{i}"),
                start_ms: start_ms + i * 400,
                end_ms: start_ms + i * 400 + 300,
            })
            .collect();
        SubtitleLine {
            start_ms,
            end_ms: words.last().unwrap().end_ms + 300,
            words,
            track: if speaker == 1 {
                VoiceTrack::Mic
            } else {
                VoiceTrack::Discord
            },
            speaker,
            unsure: Some(Unsure::Share),
            share: Some(60),
        }
    }

    /// Subtitles of `lines` with the speakers of a split: You (1), 2 and 3.
    fn subs(lines: Vec<SubtitleLine>) -> Subtitles {
        let mut s = Subtitles::from_lines(SubtitleStyle::default(), lines);
        for n in 1..=3 {
            if s.speaker(n).is_none() {
                s.speakers.push(Speaker::new(n, VoiceTrack::Discord));
            }
        }
        s.speaker_mut(2).unwrap().found = vec![2];
        s.speaker_mut(3).unwrap().found = vec![3];
        s.sort();
        s
    }

    fn speakers_of(s: &Subtitles) -> Vec<u8> {
        s.lines.iter().map(|l| l.speaker).collect()
    }

    #[test]
    fn a_key_moves_a_line_and_makes_it_sure() {
        let mut s = subs(vec![
            line(2, 1_000, 3),
            line(2, 3_000, 3),
            line(3, 6_000, 3),
        ]);
        assert_eq!(move_lines(&mut s, &[1], 3), Ok(1));
        assert_eq!(speakers_of(&s), vec![2, 3, 3]);
        assert_eq!(s.lines[1].unsure, None);
        // The key of its own speaker makes a line sure and moves nothing.
        assert_eq!(move_lines(&mut s, &[0], 2), Ok(0));
        assert_eq!(s.lines[0].unsure, None);
        // A free number that is not the first free number does nothing.
        assert_eq!(move_lines(&mut s, &[0], 6), Err(SpeakerError::NotFree(6)));
        // The first free number makes a new speaker.
        assert_eq!(move_lines(&mut s, &[0], 4), Ok(0));
        let new = s.speaker(4).unwrap();
        assert_eq!(
            (new.color.as_str(), new.source),
            ("#FF5CCD", VoiceTrack::Discord)
        );
        assert!(new.found.is_empty());
        assert_eq!(move_lines(&mut s, &[9], 2), Err(SpeakerError::NoLine(9)));
    }

    /// Section 22.7 rule 4: a line that comes over a line of its new speaker: the first one
    /// ends at the start of the other, or both become 1 line when less than 0.5 s is left.
    #[test]
    fn a_move_over_a_line_of_the_new_speaker_cuts_or_joins() {
        // Line 0 (speaker 2) 1.0 to 2.4 s, line 1 (speaker 3) 2.0 to 3.4 s.
        let mut s = subs(vec![line(2, 1_000, 3), line(3, 2_000, 3)]);
        move_lines(&mut s, &[1], 2).unwrap();
        assert_eq!(s.lines.len(), 2);
        assert_eq!(s.lines[0].end_ms, 2_000);
        assert!(s.lines[0].words.iter().all(|w| w.end_ms <= 2_000));
        validate_lines(&s.lines, 30_000).unwrap();
        // 0.3 s apart: they join.
        let mut s = subs(vec![line(2, 1_000, 3), line(3, 1_300, 3)]);
        assert_eq!(move_lines(&mut s, &[1], 2), Ok(0));
        assert_eq!(s.lines.len(), 1);
        assert_eq!((s.lines[0].start_ms, s.lines[0].end_ms), (1_000, 2_700));
        assert_eq!(s.lines[0].words.len(), 6);
        validate_lines(&s.lines, 30_000).unwrap();
    }

    #[test]
    fn new_takes_the_first_free_number_and_stops_at_7() {
        let mut s = subs(vec![line(2, 1_000, 3), line(3, 3_000, 3)]);
        assert_eq!(move_to_new(&mut s, &[1]), Ok((4, 1)));
        for n in 5..=7 {
            s.speakers.push(Speaker::new(n, VoiceTrack::Discord));
        }
        assert_eq!(move_to_new(&mut s, &[0]), Err(SpeakerError::Full));
    }

    #[test]
    fn merge_gives_each_line_and_the_prints_to_the_other_speaker() {
        let mut s = subs(vec![
            line(2, 1_000, 3),
            line(3, 2_000, 3),
            line(3, 8_000, 2),
        ]);
        s.speaker_mut(2).unwrap().name = Some("Mira".into());
        s.speaker_mut(2).unwrap().color = "#B8A1FF".into();
        merge(&mut s, 3, 2).unwrap();
        assert!(s.speaker(3).is_none(), "3 is free");
        assert_eq!(speakers_of(&s), vec![2, 2, 2]);
        let mira = s.speaker(2).unwrap();
        assert_eq!(mira.found, vec![2, 3]);
        assert_eq!(
            (mira.name.as_deref(), mira.color.as_str()),
            (Some("Mira"), "#B8A1FF")
        );
        validate_lines(&s.lines, 30_000).unwrap();
        assert_eq!(merge(&mut s, 2, 2), Err(SpeakerError::SameSpeaker));
        assert_eq!(merge(&mut s, 3, 2), Err(SpeakerError::NoSpeaker(3)));
        assert_eq!(first_free(&s), Some(3));
    }

    #[test]
    fn split_at_a_word_keeps_the_speaker_and_selects_the_second_line() {
        let mut s = subs(vec![line(3, 1_000, 6)]);
        assert_eq!(split_line(&mut s, 0, 3), Ok(1));
        assert_eq!(s.lines[0].end_ms, 2_200);
        assert_eq!(s.lines[1].start_ms, 2_200);
        assert_eq!(speakers_of(&s), vec![3, 3]);
        validate_lines(&s.lines, 30_000).unwrap();
        assert_eq!(split_line(&mut s, 0, 0), Err(SpeakerError::CannotSplit));
        assert_eq!(split_line(&mut s, 0, 1), Err(SpeakerError::CannotSplit));
        // Then the key of another speaker moves the second line.
        assert_eq!(move_lines(&mut s, &[1], 2), Ok(1));
        assert_eq!(speakers_of(&s), vec![3, 2]);
    }

    #[test]
    fn rename_not_voice_hide_show_only_and_color() {
        let mut s = subs(vec![line(1, 500, 2), line(2, 1_000, 3), line(3, 3_000, 3)]);
        rename(&mut s, 2, "  Mira ", Some("v1".into())).unwrap();
        let mira = s.speaker(2).unwrap();
        assert_eq!(
            (mira.name.as_deref(), mira.voice.as_deref(), mira.recognized),
            (Some("Mira"), Some("v1"), false)
        );
        assert_eq!(s.speaker(2).unwrap().label("You"), "Mira");
        assert_eq!(
            rename(&mut s, 2, &"x".repeat(25), None),
            Err(SpeakerError::LongName)
        );
        s.speaker_mut(2).unwrap().recognized = true;
        assert_eq!(not_voice(&mut s, 2), Ok(Some("v1".into())));
        let back = s.speaker(2).unwrap();
        assert_eq!(back.label("You"), "Speaker 2");
        assert_eq!(back.not_voices, vec!["v1".to_string()]);
        assert!(!back.recognized && back.voice.is_none());
        rename(&mut s, 3, "", Some("v2".into())).unwrap();
        assert_eq!(
            s.speaker(3).unwrap().voice,
            None,
            "an empty name has no voice"
        );
        assert_eq!(
            merge(&mut s, 1, 2),
            Err(SpeakerError::Owner),
            "the owner stays"
        );

        show_only(&mut s, 1).unwrap();
        let hidden: Vec<bool> = s.speakers.iter().map(|x| x.hidden).collect();
        assert_eq!(hidden, vec![false, true, true]);
        show_only(&mut s, 1).unwrap();
        assert!(
            s.speakers.iter().all(|x| !x.hidden),
            "a second press shows each"
        );
        set_hidden(&mut s, 3, true).unwrap();
        assert!(s.is_hidden(3));
        set_color(&mut s, 3, "#5cff5c").unwrap();
        assert_eq!(s.color_of(3), "#5CFF5C");
        assert_eq!(set_color(&mut s, 3, "green"), Err(SpeakerError::Color));
    }
}
