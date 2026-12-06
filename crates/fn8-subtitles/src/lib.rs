//! Subtitles of fn8 clips, made on this PC (work package WP-SB2, `design/v2/spec.md`
//! section 18).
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
//!   start of the next line; 0.5 s at least). The lines of `Mic` and `Discord` never overlap:
//!   the later line waits for the end of the line before it.
//! - A job ([`transcribe_clip`], [`voice_sources`], [`ClipVoices`]): the `Mic` and `Discord`
//!   tracks (an old clip: its `Mix`; no voice track: [`SubtitleError::NoVoiceTrack`]) of the
//!   whole clip into a `fn8_types::edit::Transcript`. `progress(done_ms, total_ms)` in clip
//!   time; `cancel` stops it within 1 s.
//! - The language: [`LANGUAGES`] (the 25 languages of the model) and [`is_language`].
//!   sherpa-onnx reports no language for Parakeet, so `Transcript::detected_language` is
//!   always `None`, and the select stays `Auto` without a code. Parakeet takes no language
//!   setting: a selected language goes into the transcript and the subtitles only.
//! - The runtime ([`runtime_check`]): the path of the `onnxruntime.dll` of the process when it
//!   is the file next to `sherpa-onnx-c-api.dll`, else an error (Windows 11 has an other
//!   `onnxruntime.dll` in `System32`).
//!
//! The data types (`Transcript`, `Subtitles`, `SubtitleLine`, `SubtitleWord`,
//! `SubtitleStyle`, `VoiceTrack`) are in `fn8_types::edit`, the config fields in
//! `fn8_types::config` (`subtitles.auto`, `subtitles.language`, `ui.subtitle_style`).

#![warn(missing_docs)]

mod asr;
mod audio;
mod error;
mod job;
mod languages;
mod lines;
#[cfg(test)]
mod live;
mod manager;
mod model;
mod runtime;
mod threads;

pub use asr::{Engine, THREADS, TimedWord, tokens_to_words};
pub use audio::{SAMPLE_RATE, VoiceAudio, decode_voice};
pub use error::{DownloadError, DownloadFailure, SubtitleError};
pub use job::{ClipVoices, VoiceSource, transcribe_clip, voice_sources};
pub use languages::{LANGUAGES, Language, is_language};
pub use lines::{LineRules, make_lines, merge_lines, track_lines};
pub use manager::{ModelListener, ModelManager, ModelState, REMOVE_UNDO};
pub use model::{MODEL_CREDIT, MODEL_FOLDER, ModelPaths, ModelStore};
pub use runtime::{ONNXRUNTIME_DLL, SHERPA_DLL, check as runtime_check};
