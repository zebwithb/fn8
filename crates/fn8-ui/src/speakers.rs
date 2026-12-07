//! The speakers of the subtitles in the app (WP-SB4, `design/v2/spec.md` section 22): the
//! changes of the editor ([`edit_speakers`]) and each write of the edits with the voices that
//! fn8 remembers ([`store_edits`]).

use std::path::Path;

use fn8_subtitles::{SpeakerError, clip_key, speakers};
use fn8_types::config::DEFAULT_OWN_NAME;
use fn8_types::edit::{ClipEdits, Subtitles};

use crate::backend::Backend;
use crate::error::BackendError;
use crate::types::{SpeakerChange, SpeakerEdit};

/// Stores the edits of the clip at `path` (`None`: no edits), then, with `Remember voices`
/// on, the prints of its speakers in the voices (`fn8_subtitles::VoiceStore::sync_clip`).
/// A rename, a merge, `Not Mira` and their `Undo` change the voices with this write. An
/// error of the voices file writes a warning and keeps the edits.
pub fn store_edits(
    backend: &dyn Backend,
    path: &Path,
    edits: Option<&ClipEdits>,
) -> Result<(), BackendError> {
    backend.set_clip_edits(path, edits)?;
    let config = backend.read_config()?;
    if !config.subtitles.remember_voices {
        return Ok(());
    }
    let transcript = backend.transcript(path)?;
    let subtitles = edits.and_then(|e| e.subtitles.as_ref());
    if let Err(err) = backend.voices().sync_clip(
        &clip_key(path),
        subtitles,
        transcript.as_ref(),
        &config.subtitles.own_name,
    ) {
        tracing::warn!("cannot store the voices of a clip: {err}");
    }
    Ok(())
}

/// The stored edits of the clip at `path` for the editor: a speaker with no line goes away
/// (section 22.6 rule 3: the editor closed the clip), except the owner.
pub fn edits_for_editor(
    backend: &dyn Backend,
    path: &Path,
) -> Result<Option<ClipEdits>, BackendError> {
    let mut edits = backend.clip_edits(path)?;
    if let Some(subtitles) = edits.as_mut().and_then(|e| e.subtitles.as_mut()) {
        subtitles.prune_speakers();
    }
    Ok(edits)
}

/// One change of the speakers of `edits` of the clip at `path` (the command
/// `edit_speakers`). Returns the new edits and the line to select; stores nothing.
pub fn edit_speakers(
    backend: &dyn Backend,
    path: &Path,
    mut edits: ClipEdits,
    change: SpeakerChange,
) -> Result<SpeakerEdit, BackendError> {
    let subtitles = edits.subtitles.as_mut().ok_or(SpeakerError::NoSubtitles)?;
    let line = match change {
        SpeakerChange::MoveLines { lines, speaker } => {
            Some(speakers::move_lines(subtitles, &lines, speaker)?)
        }
        SpeakerChange::NewSpeaker { lines } => Some(speakers::move_to_new(subtitles, &lines)?.1),
        SpeakerChange::Merge { from, into } => {
            speakers::merge(subtitles, from, into)?;
            None
        }
        SpeakerChange::SplitLine { line, word } => {
            Some(speakers::split_line(subtitles, line, word)?)
        }
        SpeakerChange::Rename { speaker, name } => {
            rename(backend, path, subtitles, speaker, &name)?;
            None
        }
        SpeakerChange::TakeVoice { speaker, voice } => {
            let info = backend
                .voices()
                .get(&voice)
                .ok_or_else(|| BackendError::InvalidInput(format!("no voice {voice}")))?;
            speakers::rename(subtitles, speaker, &info.name, Some(info.id))?;
            None
        }
        SpeakerChange::NotVoice { speaker } => {
            speakers::not_voice(subtitles, speaker)?;
            None
        }
        SpeakerChange::Hide { speaker, hidden } => {
            speakers::set_hidden(subtitles, speaker, hidden)?;
            None
        }
        SpeakerChange::ShowOnly { speaker } => {
            speakers::show_only(subtitles, speaker)?;
            None
        }
        SpeakerChange::Color { speaker, color } => {
            speakers::set_color(subtitles, speaker, &color)?;
            None
        }
    };
    Ok(SpeakerEdit { edits, line })
}

/// A name for the speaker `number`. The owner of a `Mic` track: `subtitles.own_name` (and
/// the name of the voice of the owner), the same in each clip. Any other speaker: the name in
/// the edits, and with `Remember voices` on and a voice print, the stored voice of that name.
fn rename(
    backend: &dyn Backend,
    path: &Path,
    subtitles: &mut Subtitles,
    number: u8,
    name: &str,
) -> Result<(), BackendError> {
    let speaker = subtitles
        .speaker(number)
        .ok_or(SpeakerError::NoSpeaker(number))?
        .clone();
    let clean = speakers::clean_name(name)?;
    let mut config = backend.read_config()?;
    if speaker.is_owner() {
        let own = clean.unwrap_or_else(|| DEFAULT_OWN_NAME.to_string());
        if config.subtitles.own_name != own {
            config.subtitles.own_name = own.clone();
            backend.write_config(&config)?;
        }
        if let Some(voice) = backend.voices().own() {
            backend.voices().rename(&voice.id, &own)?;
        }
        return Ok(());
    }
    let mut voice = None;
    if let Some(clean) = &clean
        && config.subtitles.remember_voices
    {
        let has_print = backend
            .transcript(path)?
            .and_then(|t| t.split)
            .is_some_and(|split| {
                split
                    .speakers
                    .iter()
                    .any(|f| speaker.found.contains(&f.number) && !f.print.is_empty())
            });
        if has_print {
            voice = Some(backend.voices().voice_for_name(clean, &speaker.color)?);
        }
    }
    speakers::rename(subtitles, number, name, voice)?;
    Ok(())
}
