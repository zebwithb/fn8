//! Subtitles of fn8 clips, made on this PC (work packages WP-SB2 and WP-SB4,
//! `design/v2/spec.md` sections 18 and 22).
//!
//! The owner asked (2026-12-06): "asr speech transcription locally hosted customisable
//! subtitles", and after the measurement of WP-SB1: "i think parakeet might be the best".
//! The model is Parakeet TDT 0.6B v3 int8 through sherpa-onnx, with Silero VAD in front, on
//! the CPU only. Only `fn8-ui.exe` links this crate; the recorder `fn8.exe` never loads the
//! model and never uses the network.
//!
//! # API
//!
//! - Model files ([`ModelStore`]): `%LOCALAPPDATA%\fn8\models` ([`ModelStore::default_dir`]).
//!   [`ModelStore::download`] gets the 2 files of the `asr-models` release of k2-fsa/sherpa-onnx
//!   (487.9 MB, [`ModelStore::download_bytes`]) into `.part` files, continues a `.part` file
//!   with an HTTP range request after a network error, checks each SHA-256 value (a file that
//!   fails is deleted), and unpacks the 4 model files (671.2 MB on the disk,
//!   [`ModelStore::disk_bytes`]). [`ModelStore::installed`], [`ModelStore::paths`],
//!   [`ModelStore::remove`] (returns the bytes that the disk got back),
//!   [`ModelStore::discard_partial`]. [`MODEL_CREDIT`]: the name and license of the model.
//! - The model for the app ([`ModelManager`]): 1 state for every screen, [`ModelState`] (JSON
//!   tag `state`): `none { download_bytes, disk_bytes }`, `downloading { done_bytes,
//!   total_bytes }`, `failed { reason, download_bytes, disk_bytes }` with the reason
//!   [`DownloadFailure`] (`network`, `check`, `disk_full`), `ready { disk_bytes }`.
//!   [`ModelManager::start_download`] (`Download`, `Retry`; 1 download at a time, on its own
//!   thread, an event for each whole percent), [`ModelManager::cancel_download`] (deletes the
//!   `.part` files), [`ModelManager::remove`] (the model goes away at once, the files after
//!   [`REMOVE_UNDO`] = 8 s), [`ModelManager::undo_remove`], [`ModelManager::shutdown`] (the
//!   app exits: the download stops and keeps its `.part` files), [`ModelManager::subscribe`].
//! - Speech to words ([`Engine`]): [`Engine::load`] (2 s to 3 s, about 0.9 GB of RAM; drop it
//!   to free the RAM), [`Engine::transcribe`] (16 kHz mono samples to [`TimedWord`]s; VAD
//!   threshold 0.5, silence 0.3 s, speech 0.25 s to 20 s). CPU provider, [`THREADS`] = 4
//!   threads at below-normal priority: the load lowers the threads that ONNX Runtime makes,
//!   and the job thread lowers itself while it runs.
//! - Sound ([`decode_voice`]): a track of the tracks file by its title, or the first audio
//!   track of an old clip, as 16 kHz mono with its clip time ([`VoiceAudio`]).
//! - Lines ([`make_lines`], [`track_lines`], [`merge_lines`], [`LineRules`]): the rules of
//!   section 18.3 (a pause of 0.6 s, `.` `?` `!`, 12 words; 0.3 s after the last word or the
//!   start of the next line; 0.5 s at least). The lines of one speaker never overlap (the
//!   later line waits); the lines of 2 speakers keep their real times (section 22.18 need 2).
//! - A job ([`transcribe_clip`], [`voice_sources`], [`ClipVoices`]): the `Mic` and `Discord`
//!   tracks (an old clip: its `Mix`; no voice track: [`SubtitleError::NoVoiceTrack`]) of the
//!   whole clip into a `fn8_types::edit::Transcript` whose lines have the speaker of their
//!   track. [`JobProgress`] (`step`: [`JobStep`] `transcribing` or `splitting`, `track`,
//!   `done_ms`, `total_ms`, `part`); `cancel` stops it within 1 s.
//! - No language: Parakeet finds the language of the speech by itself, takes no language
//!   setting and reports none (the owner, 2026-12-06: "Remove the Language select (editor
//!   and Settings)").
//! - The runtime ([`runtime_check`]): the path of the `onnxruntime.dll` of the process when it
//!   is the file next to `sherpa-onnx-c-api.dll`, else an error (Windows 11 has an other
//!   `onnxruntime.dll` in `System32`).
//!
//! # The voice split (WP-SB4, section 22)
//!
//! The owner said (2026-12-07): "the subtitles track must include editing for multiple
//! speakers. discord may have more than one (edge case in parties), up to 5 or 6 (considering
//! overwatch) -> and own subs." fn8 records Discord as 1 mixed track, so it splits the voices
//! on this PC, on the CPU only, then the owner fixes wrong lines by hand.
//!
//! - The voice model: [`ModelStore::voice`] (pyannote segmentation 3.0 fp32, MIT, and CAM++,
//!   Apache-2.0; 36.6 MB download, 35.6 MB on the disk, [`VOICE_MODEL_CREDIT`]),
//!   [`ModelStore::voice_paths`], and a second [`ModelManager`] with the same states.
//! - The model part ([`VoiceEngine`]): [`VoiceEngine::load`], [`VoiceEngine::diarize`]
//!   (sherpa-onnx `OfflineSpeakerDiarization`, automatic count, threshold
//!   [`CLUSTER_THRESHOLD`] = 0.7, `min_duration_on` 0.3 s, `min_duration_off` 0.5 s),
//!   [`VoiceEngine::print`] (a CAM++ voice print of the own speech of a voice).
//! - The job part ([`split_clip`], [`VoiceSplitter`], [`split_track`], [`split_share`]):
//!   the speaker of each `Discord` (or `Mix`) line and a `fn8_types::edit::VoiceSplit`
//!   (`voices_found`, the speakers with their prints, the speech segments). One subtitles job
//!   runs both parts with 1 percent; `Split voices` runs the split alone on the lines of the
//!   edits.
//! - The rules without a model ([`split_lines`], [`SplitInput`], [`RawSegment`]): the limit
//!   of 6 voices (7 in `Mix`), rule R1 with [`SURE_SHARE`](fn8_types::edit::SURE_SHARE) = 80 %,
//!   voice memory at [`VOICE_MATCH`] = 0.55 with the Hungarian method ([`best_pairs`]), the
//!   numbers (the owner 1, `Discord` 2 to 7 in the order of the first line).
//! - The voices ([`VoiceStore`], `voices.json` next to the library database,
//!   [`VOICES_FILE`]): [`VoiceStore::list`] ([`VoiceInfo`]), [`VoiceStore::candidates`],
//!   [`VoiceStore::voice_for_name`], [`VoiceStore::sync_clip`] (after each write of the edits
//!   of a clip), [`VoiceStore::rename`], [`VoiceStore::remove`] (empty list: `Remove all`),
//!   [`VoiceStore::undo_remove`], [`VoiceStore::exclusions`] (`Not Mira`).
//! - The changes of the editor ([`speakers`]): [`speakers::move_lines`] (keys 1 to 7),
//!   [`speakers::move_to_new`] (`New`), [`speakers::merge`] (`Merge into`),
//!   [`speakers::split_line`] (`Split` at a word), [`speakers::rename`],
//!   [`speakers::not_voice`] (`Not Mira`), [`speakers::set_hidden`] (H),
//!   [`speakers::show_only`] (Shift+H), [`speakers::set_color`]; errors [`SpeakerError`].
//!
//! The data types (`Transcript`, `Subtitles`, `Speaker`, `SubtitleLine`, `SubtitleWord`,
//! `SubtitleStyle`, `VoiceTrack`, `VoiceSplit`, `FoundSpeaker`, `SpeakerSegment`, `Unsure`,
//! `PlacedLine`) are in `fn8_types::edit`, the config fields in `fn8_types::config`
//! (`subtitles.auto`, `subtitles.remember_voices`, `subtitles.own_name`,
//! `ui.subtitle_style`, `ui.subtitles_workspace`).

#![warn(missing_docs)]

mod asr;
mod assign;
mod audio;
mod diarize;
mod error;
mod job;
mod lines;
#[cfg(test)]
mod live;
#[cfg(test)]
mod live_split;
mod manager;
mod model;
mod runtime;
pub mod speakers;
mod threads;
mod voices;

pub use asr::{Engine, THREADS, TimedWord, tokens_to_words};
pub use assign::{
    DISCORD_VOICES, Exclusion, MIX_VOICES, RawSegment, SplitInput, VOICE_MATCH, VoiceCandidate,
    assign_found, best_pairs, cosine, split_lines,
};
pub use audio::{SAMPLE_RATE, VoiceAudio, decode_voice};
pub use diarize::{CLUSTER_THRESHOLD, VoiceEngine};
pub use error::{DownloadError, DownloadFailure, SubtitleError};
pub use job::{
    ClipVoices, JobProgress, JobStep, SPLIT_WEIGHT, VoiceSource, VoiceSplitter, split_clip,
    split_share, split_track, transcribe_clip, voice_sources,
};
pub use lines::{LineRules, make_lines, merge_lines, track_lines};
pub use manager::{ModelListener, ModelManager, ModelState, REMOVE_UNDO};
pub use model::{
    MODEL_CREDIT, MODEL_FOLDER, ModelPaths, ModelStore, VOICE_MODEL_CREDIT, VOICE_MODEL_FOLDER,
    VoiceModelPaths,
};
pub use runtime::{ONNXRUNTIME_DLL, SHERPA_DLL, check as runtime_check};
pub use speakers::SpeakerError;
pub use voices::{
    ClipPrint, MAX_PRINTS, OWN_VOICE_ID, VOICES_FILE, Voice, VoiceInfo, VoiceStore, clip_key,
    voice_id,
};
