//! One subtitles job: the voice tracks of a clip, the speech model on each, the lines of all
//! of them (`design/v2/spec.md` sections 18.3 and 18.12), then the voice split of the
//! `Discord` (or `Mix`) track (section 22.11, WP-SB4). The split is also a job of its own
//! (`Split voices`): [`split_clip`] on the lines of the edits.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use fn8_types::edit::{SubtitleLine, SubtitleWord, Transcript, VoiceSplit, VoiceTrack};
use fn8_types::tracks::{TrackId, tracks_path};
use serde::{Deserialize, Serialize};

use crate::asr::Engine;
use crate::assign::{Exclusion, SplitInput, VoiceCandidate, mic_spans, own_speech, split_lines};
use crate::audio::{VoiceAudio, decode_voice};
use crate::diarize::VoiceEngine;
use crate::error::SubtitleError;
use crate::lines::{LineRules, make_lines};

/// The part of a subtitles job (section 22.11 rule 8): the label changes from
/// `TRANSCRIBING` to `SPLITTING VOICES`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobStep {
    /// The speech model makes the words and the lines.
    Transcribing,
    /// The voice model finds the speaker of each line.
    Splitting,
}

/// The progress of one part of a job.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JobProgress {
    /// The part.
    pub step: JobStep,
    /// The track that the part reads now (`24.1/30.0 s · Discord`).
    pub track: VoiceTrack,
    /// The clip time of that track that is done.
    pub done_ms: u32,
    /// The clip length.
    pub total_ms: u32,
    /// The part of this step that is done, 0.0 to 1.0, over all its tracks.
    pub part: f64,
}

/// The work of the split for each second of its track, against 1 for the speech model of
/// each voice track (WP-SB3: 2.4 s to 2.9 s for 30 s, against 1.0 s to 1.6 s for Parakeet).
pub const SPLIT_WEIGHT: f64 = 2.0;

/// The part of a whole subtitles job that the split takes, with `tracks` the voice tracks
/// of the clip: the split weight over the work of both parts. 0 without a track to split.
pub fn split_share(tracks: &[VoiceTrack]) -> f64 {
    if split_track(tracks).is_none() {
        return 0.0;
    }
    SPLIT_WEIGHT / (tracks.len() as f64 + SPLIT_WEIGHT)
}

/// The track that the voice split reads: `Discord`, else the `Mix` of an old clip.
pub fn split_track(tracks: &[VoiceTrack]) -> Option<VoiceTrack> {
    [VoiceTrack::Discord, VoiceTrack::Mix]
        .into_iter()
        .find(|t| tracks.contains(t))
}

/// What the voice split needs: the loaded voice model, the stored voices (empty with
/// `Remember voices` off), and the refused pairs of the clip (`Not Mira`).
#[derive(Clone, Copy)]
pub struct VoiceSplitter<'a> {
    /// The voice model.
    pub engine: &'a VoiceEngine,
    /// The stored voices that can name a speaker.
    pub voices: &'a [VoiceCandidate],
    /// The pairs that do not match in this clip.
    pub exclusions: &'a [Exclusion],
}

/// One voice of a clip: its track and the file that has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VoiceSource {
    /// `Mic`, `Discord` or `Mix`.
    pub track: VoiceTrack,
    /// The tracks file, or the clip file for `Mix`.
    pub file: PathBuf,
}

/// The voices of the clip at `clip` with the tracks `tracks` of its tracks file (empty: no
/// tracks file). The `Mic` and `Discord` tracks; an old clip without tracks gives its `Mix`.
/// Tracks without `Mic` and `Discord` give [`SubtitleError::NoVoiceTrack`] (no game voice
/// lines: the owner's choice).
pub fn voice_sources(clip: &Path, tracks: &[TrackId]) -> Result<Vec<VoiceSource>, SubtitleError> {
    if tracks.is_empty() {
        return Ok(vec![VoiceSource {
            track: VoiceTrack::Mix,
            file: clip.to_path_buf(),
        }]);
    }
    let file = tracks_path(clip);
    let voices: Vec<VoiceSource> = [VoiceTrack::Mic, VoiceTrack::Discord]
        .into_iter()
        .filter(|v| v.track_id().is_some_and(|id| tracks.contains(&id)))
        .map(|track| VoiceSource {
            track,
            file: file.clone(),
        })
        .collect();
    if voices.is_empty() {
        Err(SubtitleError::NoVoiceTrack)
    } else {
        Ok(voices)
    }
}

/// What a job needs to know about its clip.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClipVoices {
    /// The clip file.
    pub clip: PathBuf,
    /// The length of the clip.
    pub duration_ms: u32,
    /// The tracks of its tracks file, empty without one.
    pub tracks: Vec<TrackId>,
}

/// Transcribes the voices of a clip with `engine`: the whole clip, also outside the handles
/// (section 18.3 rule 3). Parakeet finds the language by itself. The lines have the speaker
/// of their track; [`split_clip`] splits them after. `progress` counts clip time over all
/// voices.
pub fn transcribe_clip(
    engine: &Engine,
    clip: &ClipVoices,
    progress: &dyn Fn(JobProgress),
    cancel: &AtomicBool,
) -> Result<Transcript, SubtitleError> {
    let voices = voice_sources(&clip.clip, &clip.tracks)?;
    let duration = clip.duration_ms;
    let count = voices.len() as f64;
    let mut words_of = Vec::new();
    for (i, voice) in voices.iter().enumerate() {
        let audio = decode_voice(&voice.file, voice.track.track_id(), cancel)?;
        let report = |part: f64| {
            let part = part.clamp(0.0, 1.0);
            progress(JobProgress {
                step: JobStep::Transcribing,
                track: voice.track,
                done_ms: (part * f64::from(duration)).round() as u32,
                total_ms: duration,
                part: (i as f64 + part) / count,
            });
        };
        let words = engine.transcribe(&audio.samples, &report, cancel)?;
        let to_ms = |s: f64| {
            (audio.start_ms + s * 1000.0)
                .round()
                .clamp(0.0, f64::from(duration)) as u32
        };
        let words: Vec<SubtitleWord> = words
            .into_iter()
            .map(|w| SubtitleWord {
                text: w.text,
                start_ms: to_ms(w.start_s),
                end_ms: to_ms(w.end_s),
            })
            .collect();
        words_of.push((voice.track, words));
    }
    Ok(Transcript {
        lines: make_lines(&words_of, duration, &LineRules::default()),
        tracks: voices.iter().map(|v| v.track).collect(),
        split: None,
    })
}

/// The voice split of a clip (section 22.11): the speaker of each line of `lines` of the
/// `Discord` track (or of the `Mix` of an old clip), and the print of the owner from the
/// `Mic` track. The lines of the `Mic` track, the words and the times do not change. A clip
/// with only a `Mic` track gets the print of the owner only. `progress` gets the clip time of
/// the split track; the model call itself reports an estimate.
pub fn split_clip(
    splitter: &VoiceSplitter<'_>,
    clip: &ClipVoices,
    lines: &mut [SubtitleLine],
    progress: &dyn Fn(JobProgress),
    cancel: &AtomicBool,
) -> Result<VoiceSplit, SubtitleError> {
    let voices = voice_sources(&clip.clip, &clip.tracks)?;
    let tracks: Vec<VoiceTrack> = voices.iter().map(|v| v.track).collect();
    let duration = clip.duration_ms;
    let target = split_track(&tracks);
    let report = |part: f64| {
        let part = part.clamp(0.0, 1.0);
        progress(JobProgress {
            step: JobStep::Splitting,
            track: target.unwrap_or(VoiceTrack::Mic),
            done_ms: (part * f64::from(duration)).round() as u32,
            total_ms: duration,
            part,
        });
    };
    report(0.0);
    let decode = |track: VoiceTrack| -> Result<Option<VoiceAudio>, SubtitleError> {
        voices
            .iter()
            .find(|v| v.track == track)
            .map(|v| decode_voice(&v.file, track.track_id(), cancel))
            .transpose()
    };
    let engine = splitter.engine;
    let mic = tracks.contains(&VoiceTrack::Mic);
    let owner_print = match decode(VoiceTrack::Mic)? {
        Some(audio) => {
            let spans = relative(&mic_spans(lines), &audio);
            engine.print(&audio.samples, &spans)
        }
        None => None,
    };
    let (segments, prints) = match target {
        Some(track) => {
            let audio = decode(track)?.ok_or(SubtitleError::NoVoiceTrack)?;
            let raw = engine.diarize(&audio.samples, &|p| report(p * 0.9), cancel)?;
            let clusters = raw.iter().map(|s| s.cluster + 1).max().unwrap_or(0);
            let prints: Vec<Option<Vec<f32>>> = (0..clusters)
                .map(|c| engine.print(&audio.samples, &own_speech(&raw, c)))
                .collect();
            let offset = audio.start_ms;
            let to_clip = |ms: u32| {
                (offset + f64::from(ms))
                    .round()
                    .clamp(0.0, f64::from(duration)) as u32
            };
            let segments = raw
                .into_iter()
                .map(|s| crate::assign::RawSegment {
                    start_ms: to_clip(s.start_ms),
                    end_ms: to_clip(s.end_ms),
                    cluster: s.cluster,
                })
                .filter(|s| s.end_ms > s.start_ms)
                .collect();
            (segments, prints)
        }
        None => (Vec::new(), Vec::new()),
    };
    let input = SplitInput {
        track: target.unwrap_or(VoiceTrack::Discord),
        segments: &segments,
        prints: &prints,
        mic,
        owner_print: owner_print.as_deref(),
        voices: splitter.voices,
        exclusions: splitter.exclusions,
    };
    let split = split_lines(lines, &input);
    report(1.0);
    Ok(split)
}

/// Clip-time spans as milliseconds from the first sample of `audio`.
fn relative(spans: &[(u32, u32)], audio: &VoiceAudio) -> Vec<(u32, u32)> {
    let at = |ms: u32| (f64::from(ms) - audio.start_ms).max(0.0).round() as u32;
    spans.iter().map(|&(a, b)| (at(a), at(b))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voices_are_mic_and_discord_or_the_mix_of_an_old_clip() {
        let clip = Path::new("clips/Valorant/Flick.mp4");
        let all = [
            TrackId::Game,
            TrackId::Discord,
            TrackId::Music,
            TrackId::Mic,
        ];
        let voices = voice_sources(clip, &all).unwrap();
        let tracks: Vec<VoiceTrack> = voices.iter().map(|v| v.track).collect();
        assert_eq!(tracks, vec![VoiceTrack::Mic, VoiceTrack::Discord]);
        assert_eq!(voices[0].file, tracks_path(clip));
        let old = voice_sources(clip, &[]).unwrap();
        assert_eq!(old[0].track, VoiceTrack::Mix);
        assert_eq!(old[0].file, clip);
        assert!(matches!(
            voice_sources(clip, &[TrackId::Game, TrackId::Music]),
            Err(SubtitleError::NoVoiceTrack)
        ));
    }
}
