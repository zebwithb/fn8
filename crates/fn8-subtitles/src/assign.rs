//! The speaker of each line after the voice split (`design/v2/spec.md` sections 22.6, 22.10
//! and 22.11; the rules that WP-SB3 measured, `docs/research/subtitles-diarization.md`).
//!
//! The model part ([`crate::VoiceEngine`]) gives speech segments with a cluster for each voice
//! and a voice print for each cluster. This module does the rest without a model, so each
//! rule has a unit test:
//!
//! 1. The limit: a `Discord` track keeps the 6 voices with the most speech (a `Mix` track 7).
//!    A line of a different voice goes to the nearest kept voice (cosine similarity of the
//!    prints) and is not sure ([`Unsure::Limit`]).
//! 2. Voice memory: the kept voices and the stored voices match 1 to 1 (the Hungarian method
//!    on cosine similarity); a pair gets the stored name at [`VOICE_MATCH`] or more. A pair
//!    that the user refused (`Not Mira`, an [`Exclusion`]) does not match. The voice of the
//!    owner matches only in a `Mix` track: in a clip with a `Mic` track the owner is speaker 1.
//!    A second voice of the clip that is near a matched stored voice joins that speaker.
//! 3. A word takes the segment that overlaps it most, else the nearest segment within 0.5 s,
//!    else no speaker. A line takes the speaker of most of its words (rule R1). It is not sure
//!    when that speaker has less than [`SURE_SHARE`] percent of its words, or when no segment
//!    covers a word ([`Unsure::NoSegment`]: it takes the nearest segment in time).
//! 4. The numbers: in a clip with a `Mic` track the owner is 1 and the voices are 2 to 7 in
//!    the order of their first line. In a `Mix` track the voices are 1 to 7 in that order, and
//!    a recognized owner is 1.

use std::collections::{BTreeMap, BTreeSet};

use fn8_types::edit::{
    FoundSpeaker, RecognizedVoice, SURE_SHARE, SpeakerSegment, SubtitleLine, Unsure, VoiceSplit,
    VoiceTrack,
};

/// The similarity from which a stored voice gives its name (decision 4 of WP-SB3).
pub const VOICE_MATCH: f32 = 0.55;
/// The most voices of a `Discord` track (a party of 6 with the owner on the `Mic` track).
pub const DISCORD_VOICES: usize = 6;
/// The most voices of the `Mix` track of an old clip.
pub const MIX_VOICES: usize = 7;
/// A word with no segment takes the nearest segment within this time.
const NEAR_MS: u32 = 500;

/// One speech segment of the split track, as the model found it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RawSegment {
    /// Clip time of the start.
    pub start_ms: u32,
    /// Clip time of the end (exclusive).
    pub end_ms: u32,
    /// The voice (cluster) of the model, from 0.
    pub cluster: usize,
}

/// A stored voice that the split can recognize.
#[derive(Clone, Debug, PartialEq)]
pub struct VoiceCandidate {
    /// The ID of the voice.
    pub id: String,
    /// Its name.
    pub name: String,
    /// Its color, `#RRGGBB`.
    pub color: String,
    /// True for the voice of the owner (from the `Mic` tracks).
    pub own: bool,
    /// The mean of its prints, with length 1.
    pub print: Vec<f32>,
}

/// A pair that does not match: the user said that the speaker with this print is none of
/// these voices (`Not Mira`, section 22.10 rule 6).
#[derive(Clone, Debug, PartialEq)]
pub struct Exclusion {
    /// The print of the speaker that the user corrected.
    pub print: Vec<f32>,
    /// The voices that it is not.
    pub voices: Vec<String>,
}

/// What the assignment needs besides the lines.
#[derive(Clone, Copy, Debug)]
pub struct SplitInput<'a> {
    /// The split track: `Discord`, or the `Mix` of an old clip.
    pub track: VoiceTrack,
    /// The segments of the model, in any order.
    pub segments: &'a [RawSegment],
    /// The print of each cluster (index = cluster), `None` for too little speech.
    pub prints: &'a [Option<Vec<f32>>],
    /// The clip has a `Mic` track: the owner is speaker 1 there.
    pub mic: bool,
    /// The print of the owner from the `Mic` track.
    pub owner_print: Option<&'a [f32]>,
    /// The stored voices (empty with `Remember voices` off).
    pub voices: &'a [VoiceCandidate],
    /// The refused pairs of this clip.
    pub exclusions: &'a [Exclusion],
}

/// The cosine similarity of 2 prints (0 for an empty or zero print).
pub fn cosine(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let (mut dot, mut na, mut nb) = (0.0f64, 0.0f64, 0.0f64);
    for (&x, &y) in a.iter().zip(b) {
        dot += f64::from(x) * f64::from(y);
        na += f64::from(x) * f64::from(x);
        nb += f64::from(y) * f64::from(y);
    }
    if na == 0.0 || nb == 0.0 {
        return 0.0;
    }
    (dot / (na.sqrt() * nb.sqrt())) as f32
}

/// The print `print` with length 1 (a zero print stays zero).
pub fn normalized(print: &[f32]) -> Vec<f32> {
    let norm = print
        .iter()
        .map(|&x| f64::from(x) * f64::from(x))
        .sum::<f64>()
        .sqrt();
    if norm == 0.0 {
        return print.to_vec();
    }
    print
        .iter()
        .map(|&x| (f64::from(x) / norm) as f32)
        .collect()
}

/// The assignment of rows to columns with the largest sum of `score` (the Hungarian method).
/// `score[r][c]`; a row gets `None` when no column is left for it.
pub fn best_pairs(score: &[Vec<f32>]) -> Vec<Option<usize>> {
    let rows = score.len();
    let cols = score.first().map_or(0, Vec::len);
    let n = rows.max(cols);
    if n == 0 {
        return Vec::new();
    }
    // A square cost matrix (minimum cost = largest score); the padding costs 0.
    let cost = |r: usize, c: usize| -> f64 {
        if r < rows && c < cols {
            -f64::from(score[r][c])
        } else {
            0.0
        }
    };
    let inf = f64::INFINITY;
    let mut u = vec![0.0; n + 1];
    let mut v = vec![0.0; n + 1];
    let mut p = vec![0usize; n + 1];
    let mut way = vec![0usize; n + 1];
    for i in 1..=n {
        p[0] = i;
        let mut j0 = 0;
        let mut minv = vec![inf; n + 1];
        let mut used = vec![false; n + 1];
        loop {
            used[j0] = true;
            let i0 = p[j0];
            let mut delta = inf;
            let mut j1 = 0;
            for j in 1..=n {
                if !used[j] {
                    let cur = cost(i0 - 1, j - 1) - u[i0] - v[j];
                    if cur < minv[j] {
                        minv[j] = cur;
                        way[j] = j0;
                    }
                    if minv[j] < delta {
                        delta = minv[j];
                        j1 = j;
                    }
                }
            }
            for j in 0..=n {
                if used[j] {
                    u[p[j]] += delta;
                    v[j] -= delta;
                } else {
                    minv[j] -= delta;
                }
            }
            j0 = j1;
            if p[j0] == 0 {
                break;
            }
        }
        loop {
            let j1 = way[j0];
            p[j0] = p[j1];
            j0 = j1;
            if j0 == 0 {
                break;
            }
        }
    }
    let mut answer = vec![None; rows];
    for (j, &r) in p.iter().enumerate().skip(1) {
        if r >= 1 && r <= rows && j <= cols {
            answer[r - 1] = Some(j - 1);
        }
    }
    answer
}

/// The choice for one line: the cluster, why it is not sure, the share of its words.
type Choice = (usize, Option<Unsure>, Option<u8>);

/// The overlap of 2 ranges in ms.
fn overlap(a: (u32, u32), b: (u32, u32)) -> u32 {
    a.1.min(b.1).saturating_sub(a.0.max(b.0))
}

/// The distance in time between 2 ranges (0 when they overlap).
fn distance(a: (u32, u32), b: (u32, u32)) -> u32 {
    if a.1 <= b.0 {
        b.0 - a.1
    } else {
        a.0.saturating_sub(b.1)
    }
}

/// The cluster of a word: the segment that overlaps it most, else the nearest within
/// [`NEAR_MS`].
fn word_cluster(word: (u32, u32), segments: &[RawSegment]) -> Option<usize> {
    let best = segments
        .iter()
        .map(|s| (overlap(word, (s.start_ms, s.end_ms)), s.cluster))
        .filter(|&(o, _)| o > 0)
        .max_by_key(|&(o, c)| (o, std::cmp::Reverse(c)));
    if let Some((_, cluster)) = best {
        return Some(cluster);
    }
    segments
        .iter()
        .map(|s| (distance(word, (s.start_ms, s.end_ms)), s.cluster))
        .filter(|&(d, _)| d <= NEAR_MS)
        .min_by_key(|&(d, c)| (d, c))
        .map(|(_, c)| c)
}

/// Rule R1 for one line: (cluster, share in percent), or `None` when no word has a cluster.
/// `map` gives the cluster that a cluster counts as.
fn line_cluster(
    line: &SubtitleLine,
    segments: &[RawSegment],
    map: &dyn Fn(usize) -> usize,
) -> Option<(usize, u8)> {
    let mut votes: BTreeMap<usize, usize> = BTreeMap::new();
    for word in &line.words {
        if let Some(c) = word_cluster(
            (word.start_ms, word.end_ms.max(word.start_ms + 1)),
            segments,
        ) {
            *votes.entry(map(c)).or_default() += 1;
        }
    }
    let (&cluster, &count) = votes
        .iter()
        .max_by_key(|&(&c, &n)| (n, std::cmp::Reverse(c)))?;
    let share = (count * 100 / line.words.len().max(1)) as u8;
    Some((cluster, share))
}

/// Splits the lines of `input.track` among the voices of the split (the rules of this module)
/// and returns the split. The lines of the other tracks keep their speaker. The lines keep
/// their order, words and times.
pub fn split_lines(lines: &mut [SubtitleLine], input: &SplitInput<'_>) -> VoiceSplit {
    let track = input.track;
    let print_of = |c: usize| input.prints.get(c).and_then(|p| p.as_deref());
    // The speech of each cluster.
    let mut speech: BTreeMap<usize, u32> = BTreeMap::new();
    for s in input.segments {
        *speech.entry(s.cluster).or_default() += s.end_ms.saturating_sub(s.start_ms);
    }
    speech.retain(|_, ms| *ms > 0);
    let voices_found = speech.len() as u32;
    let limit = if track == VoiceTrack::Mix {
        MIX_VOICES
    } else {
        DISCORD_VOICES
    };

    // 1. The limit: the voices with the most speech stay.
    let mut by_speech: Vec<(usize, u32)> = speech.iter().map(|(&c, &ms)| (c, ms)).collect();
    by_speech.sort_by_key(|&(c, ms)| (std::cmp::Reverse(ms), c));
    let kept: Vec<usize> = by_speech.iter().take(limit).map(|&(c, _)| c).collect();
    let dropped: BTreeSet<usize> = by_speech.iter().skip(limit).map(|&(c, _)| c).collect();
    let nearest_kept = |c: usize| -> usize {
        kept.iter()
            .copied()
            .max_by(|&a, &b| {
                let sim = |k: usize| match (print_of(c), print_of(k)) {
                    (Some(p), Some(q)) => cosine(p, q),
                    _ => -1.0,
                };
                sim(a)
                    .total_cmp(&sim(b))
                    .then(speech[&a].cmp(&speech[&b]))
                    .then(b.cmp(&a))
            })
            .unwrap_or(c)
    };

    // 2. Voice memory: the kept voices with a print against the stored voices.
    let candidates: Vec<&VoiceCandidate> = input
        .voices
        .iter()
        .filter(|v| !v.print.is_empty() && (track == VoiceTrack::Mix || !v.own))
        .collect();
    let printed: Vec<usize> = kept
        .iter()
        .copied()
        .filter(|&c| print_of(c).is_some())
        .collect();
    let similarity = |c: usize, v: &VoiceCandidate| -> f32 {
        let Some(p) = print_of(c) else { return -1.0 };
        let refused = input
            .exclusions
            .iter()
            .any(|e| e.voices.contains(&v.id) && cosine(&e.print, p) >= VOICE_MATCH);
        if refused { -1.0 } else { cosine(p, &v.print) }
    };
    let scores: Vec<Vec<f32>> = printed
        .iter()
        .map(|&c| candidates.iter().map(|v| similarity(c, v)).collect())
        .collect();
    let mut matched: BTreeMap<usize, (usize, f32)> = BTreeMap::new();
    if !candidates.is_empty() {
        for (row, col) in best_pairs(&scores).into_iter().enumerate() {
            if let Some(col) = col
                && scores[row][col] >= VOICE_MATCH
            {
                matched.insert(printed[row], (col, scores[row][col]));
            }
        }
    }
    // A second voice near a matched stored voice joins the speaker of that voice.
    let mut joins: BTreeMap<usize, usize> = BTreeMap::new();
    for &c in &printed {
        if matched.contains_key(&c) {
            continue;
        }
        let best = matched
            .iter()
            .map(|(&owner, &(col, _))| (owner, similarity(c, candidates[col])))
            .filter(|&(_, sim)| sim >= VOICE_MATCH)
            .max_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((owner, _)) = best {
            joins.insert(c, owner);
        }
    }
    let joined = |c: usize| joins.get(&c).copied().unwrap_or(c);

    // 3. The speaker of each line of the track (rule R1).
    let segments = input.segments;
    let mut first_line: BTreeMap<usize, u32> = BTreeMap::new();
    let mut chosen: Vec<Option<Choice>> = vec![None; lines.len()];
    for (i, line) in lines.iter().enumerate() {
        if line.track != track {
            continue;
        }
        let (cluster, unsure, share) = match line_cluster(line, segments, &joined) {
            Some((c, share)) if dropped.contains(&c) => {
                (joined(nearest_kept(c)), Some(Unsure::Limit), Some(share))
            }
            Some((c, share)) => (
                c,
                (share < SURE_SHARE).then_some(Unsure::Share),
                Some(share),
            ),
            None => {
                let span = (line.start_ms, line.end_ms);
                let nearest = segments
                    .iter()
                    .min_by_key(|s| (distance(span, (s.start_ms, s.end_ms)), s.cluster))
                    .map(|s| s.cluster);
                match nearest {
                    Some(c) if dropped.contains(&c) => {
                        (joined(nearest_kept(c)), Some(Unsure::Limit), None)
                    }
                    Some(c) => (joined(c), Some(Unsure::NoSegment), None),
                    None => continue,
                }
            }
        };
        first_line
            .entry(cluster)
            .and_modify(|t| *t = (*t).min(line.start_ms))
            .or_insert(line.start_ms);
        chosen[i] = Some((cluster, unsure, share));
    }

    // 4. The numbers.
    let owner_cluster = (track == VoiceTrack::Mix)
        .then(|| {
            matched
                .iter()
                .find(|(_, (col, _))| candidates[*col].own)
                .map(|(&c, _)| c)
        })
        .flatten()
        .filter(|c| first_line.contains_key(c));
    let mut order: Vec<(u32, usize)> = first_line
        .iter()
        .filter(|(c, _)| Some(**c) != owner_cluster)
        .map(|(&c, &t)| (t, c))
        .collect();
    order.sort();
    let mut number_of: BTreeMap<usize, u8> = BTreeMap::new();
    // The voices of `Discord` are 2 to 7 also in a clip with no `Mic` track (the number in a
    // name is the key); a `Mix` track starts at 1 unless the owner is 1.
    let first: u8 = if track == VoiceTrack::Mix && owner_cluster.is_none() {
        1
    } else {
        2
    };
    if let Some(c) = owner_cluster {
        number_of.insert(c, 1);
    }
    for (number, (_, c)) in (first..).zip(order) {
        number_of.insert(c, number);
    }
    for (line, choice) in lines.iter_mut().zip(&chosen) {
        if let Some((cluster, unsure, share)) = *choice {
            line.speaker = number_of[&cluster];
            line.unsure = unsure;
            line.share = share;
        }
    }

    // The split: the owner of the `Mic` track, then each numbered voice.
    let mut speakers: Vec<FoundSpeaker> = Vec::new();
    let mut found_segments: Vec<SpeakerSegment> = Vec::new();
    if input.mic {
        let spans = mic_spans(lines);
        speakers.push(FoundSpeaker {
            number: 1,
            track: VoiceTrack::Mic,
            speech_ms: spans.iter().map(|s| s.1 - s.0).sum(),
            print: input.owner_print.map(<[f32]>::to_vec).unwrap_or_default(),
            voice: None,
        });
        found_segments.extend(spans.into_iter().map(|(start_ms, end_ms)| SpeakerSegment {
            start_ms,
            end_ms,
            speaker: 1,
        }));
    }
    let final_cluster = |c: usize| -> usize {
        if dropped.contains(&c) {
            joined(nearest_kept(c))
        } else {
            joined(c)
        }
    };
    for (&cluster, &number) in &number_of {
        let speech_ms = speech
            .iter()
            .filter(|(c, _)| final_cluster(**c) == cluster)
            .map(|(_, ms)| *ms)
            .sum();
        let voice = matched.get(&cluster).map(|&(col, sim)| {
            let v = candidates[col];
            RecognizedVoice {
                id: v.id.clone(),
                name: v.name.clone(),
                color: v.color.clone(),
                similarity: (sim * 100.0).round().clamp(0.0, 100.0) as u8,
            }
        });
        speakers.push(FoundSpeaker {
            number,
            track,
            speech_ms,
            print: print_of(cluster).map(<[f32]>::to_vec).unwrap_or_default(),
            voice,
        });
    }
    for s in segments {
        if let Some(&speaker) = number_of.get(&final_cluster(s.cluster)) {
            found_segments.push(SpeakerSegment {
                start_ms: s.start_ms,
                end_ms: s.end_ms,
                speaker,
            });
        }
    }
    speakers.sort_by_key(|s| s.number);
    found_segments.sort_by_key(|s| (s.start_ms, s.speaker));
    VoiceSplit {
        voices_found,
        speakers,
        segments: found_segments,
    }
}

/// The speaker of each line of `track` in `lines` from the segments of a finished split
/// (rule R1 on the numbered segments): for the lines of the transcript after `Split voices`
/// ran on the lines of the edits. A line with no segment near keeps its speaker.
pub fn assign_found(lines: &mut [SubtitleLine], split: &VoiceSplit, track: VoiceTrack) {
    let segments: Vec<RawSegment> = split
        .segments
        .iter()
        .filter(|s| {
            split
                .speakers
                .iter()
                .any(|f| f.number == s.speaker && f.track == track)
        })
        .map(|s| RawSegment {
            start_ms: s.start_ms,
            end_ms: s.end_ms,
            cluster: usize::from(s.speaker),
        })
        .collect();
    for line in lines.iter_mut().filter(|l| l.track == track) {
        if let Some((number, share)) = line_cluster(line, &segments, &|c| c) {
            line.speaker = number as u8;
            line.share = Some(share);
            line.unsure = (share < SURE_SHARE).then_some(Unsure::Share);
        }
    }
}

/// The times in which the owner speaks: the words of the `Mic` lines, joined across gaps of
/// less than 0.3 s.
pub fn mic_spans(lines: &[SubtitleLine]) -> Vec<(u32, u32)> {
    let mut words: Vec<(u32, u32)> = lines
        .iter()
        .filter(|l| l.track == VoiceTrack::Mic)
        .flat_map(|l| {
            l.words
                .iter()
                .map(|w| (w.start_ms, w.end_ms.max(w.start_ms)))
        })
        .collect();
    words.sort();
    let mut spans: Vec<(u32, u32)> = Vec::new();
    for (start, end) in words {
        match spans.last_mut() {
            Some(last) if start <= last.1 + 300 => last.1 = last.1.max(end),
            _ => spans.push((start, end)),
        }
    }
    spans.retain(|s| s.1 > s.0);
    spans
}

/// The times of `cluster` in `segments` without the times of the other clusters: the speech
/// for its print (WP-SB3 recommendation 6).
pub fn own_speech(segments: &[RawSegment], cluster: usize) -> Vec<(u32, u32)> {
    let others: Vec<(u32, u32)> = segments
        .iter()
        .filter(|s| s.cluster != cluster)
        .map(|s| (s.start_ms, s.end_ms))
        .collect();
    let mut out = Vec::new();
    for s in segments.iter().filter(|s| s.cluster == cluster) {
        let mut parts = vec![(s.start_ms, s.end_ms)];
        for &(a, b) in &others {
            parts = parts
                .into_iter()
                .flat_map(|(x, y)| {
                    if b <= x || a >= y {
                        vec![(x, y)]
                    } else {
                        [(x, a.max(x)), (b.min(y), y)]
                            .into_iter()
                            .filter(|p| p.1 > p.0)
                            .collect()
                    }
                })
                .collect();
        }
        out.extend(parts);
    }
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use fn8_types::edit::{SubtitleWord, validate_lines};

    use super::*;

    /// A line of `words` words on `track`, 1 word each 400 ms from `start_ms`.
    fn line(track: VoiceTrack, start_ms: u32, words: u32) -> SubtitleLine {
        let words: Vec<SubtitleWord> = (0..words)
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
            track,
            speaker: fn8_types::edit::default_speaker(track),
            unsure: None,
            share: None,
        }
    }

    fn seg(start_ms: u32, end_ms: u32, cluster: usize) -> RawSegment {
        RawSegment {
            start_ms,
            end_ms,
            cluster,
        }
    }

    /// A unit print along axis `axis` with a little of axis `mix` (dimension 8).
    fn print(axis: usize, mix: usize, amount: f32) -> Vec<f32> {
        let mut p = vec![0.0; 8];
        p[axis] = 1.0;
        p[mix] += amount;
        normalized(&p)
    }

    fn input<'a>(
        segments: &'a [RawSegment],
        prints: &'a [Option<Vec<f32>>],
        voices: &'a [VoiceCandidate],
    ) -> SplitInput<'a> {
        SplitInput {
            track: VoiceTrack::Discord,
            segments,
            prints,
            mic: true,
            owner_print: None,
            voices,
            exclusions: &[],
        }
    }

    /// Acceptance 1: R1 gives the speaker of most words, the 80 % rule marks a line unsure,
    /// a line with no segment is unsure, and lines of one speaker never overlap.
    #[test]
    fn r1_takes_the_speaker_of_most_words_and_marks_unsure_lines() {
        let mut lines = vec![
            line(VoiceTrack::Mic, 500, 3),
            // 5 words, 1.0 to 2.9 s: all in cluster 0.
            line(VoiceTrack::Discord, 1_000, 5),
            // 5 words, 4.0 to 5.9 s: 4 in cluster 1 (80 %), 1 in cluster 0.
            line(VoiceTrack::Discord, 4_000, 5),
            // 5 words, 8.0 to 9.9 s: 3 in cluster 0 (60 %), 2 in cluster 1.
            line(VoiceTrack::Discord, 8_000, 5),
            // 3 words at 14 s: no segment near.
            line(VoiceTrack::Discord, 14_000, 3),
        ];
        let segments = [
            seg(900, 3_000, 0),
            seg(3_950, 5_500, 1),
            seg(5_550, 6_000, 0),
            seg(7_900, 9_100, 0),
            seg(9_100, 10_000, 1),
            seg(12_000, 12_500, 1),
        ];
        let prints = [Some(print(0, 1, 0.0)), Some(print(1, 0, 0.0))];
        let split = split_lines(&mut lines, &input(&segments, &prints, &[]));
        let got: Vec<(u8, Option<Unsure>, Option<u8>)> = lines
            .iter()
            .map(|l| (l.speaker, l.unsure, l.share))
            .collect();
        assert_eq!(
            got,
            vec![
                (1, None, None),
                (2, None, Some(100)),
                (3, None, Some(80)),
                (2, Some(Unsure::Share), Some(60)),
                (3, Some(Unsure::NoSegment), None),
            ]
        );
        assert_eq!(split.voices_found, 2);
        let numbers: Vec<(u8, VoiceTrack)> =
            split.speakers.iter().map(|s| (s.number, s.track)).collect();
        assert_eq!(
            numbers,
            vec![
                (1, VoiceTrack::Mic),
                (2, VoiceTrack::Discord),
                (3, VoiceTrack::Discord)
            ]
        );
        assert!(split.segments.iter().any(|s| s.speaker == 1));
        assert!(
            split
                .segments
                .windows(2)
                .all(|w| w[0].start_ms <= w[1].start_ms)
        );
        validate_lines(&lines, 30_000).unwrap();
    }

    /// Acceptance 1: lines of one speaker never overlap after the split (the lines of one
    /// track never overlap), and 2 speakers can.
    #[test]
    fn split_lines_of_one_speaker_never_overlap() {
        let mut lines = vec![
            line(VoiceTrack::Discord, 1_000, 4),
            line(VoiceTrack::Mic, 1_500, 4),
            line(VoiceTrack::Discord, 3_000, 4),
            line(VoiceTrack::Discord, 5_000, 4),
        ];
        let segments = [
            seg(1_000, 2_800, 0),
            seg(3_000, 4_500, 1),
            seg(5_000, 6_800, 0),
        ];
        let prints = [Some(print(0, 1, 0.0)), Some(print(1, 0, 0.0))];
        split_lines(&mut lines, &input(&segments, &prints, &[]));
        let speakers: Vec<u8> = lines.iter().map(|l| l.speaker).collect();
        assert_eq!(speakers, vec![2, 1, 3, 2]);
        validate_lines(&lines, 30_000).unwrap();
        for (i, a) in lines.iter().enumerate() {
            for b in &lines[i + 1..] {
                if a.speaker == b.speaker {
                    assert!(a.end_ms <= b.start_ms);
                }
            }
        }
    }

    /// Decision 5: 8 voices in a `Discord` track keep the 6 with the most speech; the lines of
    /// the 2 others go to the nearest kept voice and are not sure, and the count is 8.
    #[test]
    fn more_than_6_voices_keep_the_6_with_most_speech() {
        let mut lines = Vec::new();
        let mut segments = Vec::new();
        let mut prints = Vec::new();
        for c in 0..8u32 {
            let start = c * 3_000;
            lines.push(line(VoiceTrack::Discord, start, 3));
            // Voices 6 and 7 speak least; 6 sounds like 0, 7 like 3.
            let len = if c >= 6 { 1_100 } else { 2_000 + c * 10 };
            segments.push(seg(start, start + len, c as usize));
            prints.push(Some(match c {
                6 => print(0, 6, 0.3),
                7 => print(3, 7, 0.3),
                c => print(c as usize, 7, 0.0),
            }));
        }
        let split = split_lines(&mut lines, &input(&segments, &prints, &[]));
        assert_eq!(split.voices_found, 8);
        assert_eq!(split.speakers.len(), 7, "the owner and 6 voices");
        assert_eq!(lines[6].speaker, lines[0].speaker);
        assert_eq!(lines[6].unsure, Some(Unsure::Limit));
        assert_eq!(lines[7].speaker, lines[3].speaker);
        assert_eq!(lines[7].unsure, Some(Unsure::Limit));
        assert!(lines[..6].iter().all(|l| l.unsure.is_none()));
        let numbers: BTreeSet<u8> = lines.iter().map(|l| l.speaker).collect();
        assert_eq!(numbers, (2..=7).collect());
    }

    fn voice(id: &str, name: &str, print: Vec<f32>) -> VoiceCandidate {
        VoiceCandidate {
            id: id.into(),
            name: name.into(),
            color: "#33E0FF".into(),
            own: false,
            print,
        }
    }

    /// Acceptance 3: fixed prints of 3 voices, stored from a first window. The second window
    /// of the same 3 voices gets the stored names, and a stranger gets no name.
    #[test]
    fn known_voices_get_their_names_and_a_stranger_does_not() {
        let stored = vec![
            voice("a", "Mira", print(0, 4, 0.2)),
            voice("b", "Jonas", print(1, 4, 0.2)),
            voice("c", "Kai", print(2, 4, 0.2)),
        ];
        // The second window: the same voices with other noise, and a stranger (axis 3).
        let prints = [
            Some(print(1, 5, 0.4)),
            Some(print(3, 5, 0.3)),
            Some(print(0, 6, 0.4)),
            Some(print(2, 6, 0.4)),
        ];
        let mut lines: Vec<SubtitleLine> = (0..4)
            .map(|c| line(VoiceTrack::Discord, 1_000 + c * 3_000, 3))
            .collect();
        let segments: Vec<RawSegment> = (0..4)
            .map(|c| seg(1_000 + c as u32 * 3_000, 2_200 + c as u32 * 3_000, c))
            .collect();
        let split = split_lines(&mut lines, &input(&segments, &prints, &stored));
        let names: Vec<Option<&str>> = split
            .speakers
            .iter()
            .filter(|s| s.track == VoiceTrack::Discord)
            .map(|s| s.voice.as_ref().map(|v| v.name.as_str()))
            .collect();
        assert_eq!(names, vec![Some("Jonas"), None, Some("Mira"), Some("Kai")]);
        let jonas = split.speakers[1].voice.as_ref().unwrap();
        assert!(jonas.similarity >= 55, "{jonas:?}");
        // The 1:1 rule: 2 voices near one stored voice: only the nearer one gets the name,
        // and the other joins its speaker (section 22.10 rule 4).
        let twins = [Some(print(0, 5, 0.1)), Some(print(0, 6, 0.3))];
        let mut lines: Vec<SubtitleLine> = (0..2)
            .map(|c| line(VoiceTrack::Discord, 1_000 + c * 3_000, 3))
            .collect();
        let segments = [seg(1_000, 2_200, 0), seg(4_000, 5_200, 1)];
        let split = split_lines(&mut lines, &input(&segments, &twins, &stored));
        assert_eq!(lines[0].speaker, lines[1].speaker);
        assert_eq!(split.speakers.len(), 2, "{:?}", split.speakers);
    }

    /// `Not Mira`: a refused pair does not match again in this clip; the owner's voice
    /// matches only in a `Mix` track, where it becomes speaker 1.
    #[test]
    fn a_refused_pair_does_not_match_and_the_owner_is_1_in_a_mix() {
        let stored = vec![
            voice("a", "Mira", print(0, 4, 0.2)),
            VoiceCandidate {
                own: true,
                ..voice("own", "Sam", print(1, 4, 0.2))
            },
        ];
        let prints = [Some(print(0, 5, 0.3)), Some(print(1, 5, 0.3))];
        let segments = [seg(1_000, 2_200, 0), seg(4_000, 5_200, 1)];
        let lines: Vec<SubtitleLine> = (0..2)
            .map(|c| line(VoiceTrack::Discord, 1_000 + c * 3_000, 3))
            .collect();
        let exclusions = [Exclusion {
            print: print(0, 5, 0.35),
            voices: vec!["a".into()],
        }];
        let mut refused = lines.clone();
        let split = split_lines(
            &mut refused,
            &SplitInput {
                exclusions: &exclusions,
                ..input(&segments, &prints, &stored)
            },
        );
        assert!(
            split.speakers.iter().all(|s| s.voice.is_none()),
            "{split:?}"
        );

        let mut mix: Vec<SubtitleLine> = lines
            .iter()
            .map(|l| SubtitleLine {
                track: VoiceTrack::Mix,
                ..l.clone()
            })
            .collect();
        let split = split_lines(
            &mut mix,
            &SplitInput {
                track: VoiceTrack::Mix,
                mic: false,
                ..input(&segments, &prints, &stored)
            },
        );
        assert_eq!(mix[1].speaker, 1, "the owner is speaker 1");
        assert_eq!(mix[0].speaker, 2);
        assert_eq!(split.speakers[0].voice.as_ref().unwrap().id, "own");
    }

    #[test]
    fn the_hungarian_method_finds_the_best_sum() {
        // Greedy would take 0.9 (row 0, col 0) and then 0.1; the best sum is 0.8 + 0.85.
        let score = vec![vec![0.9, 0.8], vec![0.85, 0.1]];
        assert_eq!(best_pairs(&score), vec![Some(1), Some(0)]);
        let wide = vec![vec![0.1, 0.2, 0.7]];
        assert_eq!(best_pairs(&wide), vec![Some(2)]);
        let tall = vec![vec![0.3], vec![0.6], vec![0.2]];
        assert_eq!(best_pairs(&tall), vec![None, Some(0), None]);
        assert!(best_pairs(&[]).is_empty());
    }

    #[test]
    fn own_speech_leaves_out_the_times_of_other_voices() {
        let segments = [seg(0, 4_000, 0), seg(1_000, 2_000, 1), seg(3_500, 6_000, 1)];
        assert_eq!(own_speech(&segments, 0), vec![(0, 1_000), (2_000, 3_500)]);
        assert_eq!(own_speech(&segments, 1), vec![(4_000, 6_000)]);
    }
}
