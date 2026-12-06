//! One subtitles job: the voice tracks of a clip, the model on each, the lines of all of them
//! (`design/v2/spec.md` sections 18.3 and 18.12).

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use fn8_types::edit::{SubtitleWord, Transcript, VoiceTrack};
use fn8_types::tracks::{TrackId, tracks_path};

use crate::asr::Engine;
use crate::audio::decode_voice;
use crate::error::SubtitleError;
use crate::lines::{LineRules, make_lines};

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
/// (section 18.3 rule 3). `language` goes into the transcript: Parakeet finds the language by
/// itself and takes no language setting. `progress(done_ms, total_ms)` counts clip time over
/// all voices, so `total_ms` is the clip length.
pub fn transcribe_clip(
    engine: &Engine,
    clip: &ClipVoices,
    language: &str,
    progress: &dyn Fn(u32, u32),
    cancel: &AtomicBool,
) -> Result<Transcript, SubtitleError> {
    let voices = voice_sources(&clip.clip, &clip.tracks)?;
    let duration = clip.duration_ms;
    let count = voices.len() as f64;
    let mut words_of = Vec::new();
    for (i, voice) in voices.iter().enumerate() {
        let audio = decode_voice(&voice.file, voice.track.track_id(), cancel)?;
        let report = |part: f64| {
            let done = (i as f64 + part.clamp(0.0, 1.0)) / count * f64::from(duration);
            progress(done.round() as u32, duration);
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
    progress(duration, duration);
    Ok(Transcript {
        lines: make_lines(&words_of, duration, &LineRules::default()),
        language: language.to_string(),
        detected_language: None,
        tracks: voices.iter().map(|v| v.track).collect(),
    })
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
