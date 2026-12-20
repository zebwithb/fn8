//! MP4 mux with a size check, the AAC encoder, clip loudness normalization, the separate
//! tracks file, the peak limiter, and `Balance` (the sources of a clip about equally loud).
//!
//! Work packages WP-M1 (`docs/workplan/WP-M1.md`), WP-A3 (`docs/workplan/WP-A3.md`),
//! WP-A4 (`docs/workplan/WP-A4.md`) and WP-A8 (`docs/workplan/WP-A8.md`).
//! Uses FFmpeg (libavformat, libavcodec `aac`) through `rsmpeg`. No GPU API, so it builds
//! on any platform that has FFmpeg 8.
//!
//! # API to deliver
//!
//! - `mux_clip(clip: &ClipPackets, out: &Path) -> Result<MuxStats, MediaError>`:
//!   MP4 with `movflags=+faststart`. Writes `<out>.part`, then renames it to `out`.
//!   Uses `clip.video[0].time` as time zero for both streams. Drops audio before it.
//! - `save_within_limit(clip: ClipPackets, out: &Path, limit_bytes: u64) -> Result<SaveOutcome, MediaError>`:
//!   mux, measure the file, and while it is over the limit remove the oldest GOP (and the
//!   audio before the new first keyframe) and mux again, at most 3 times.
//!   `SaveOutcome { bytes, duration, gops_dropped, over_limit }`.
//! - `AacEncoder::new(sample_rate, channels, bitrate) -> Result<AacEncoder, MediaError>`,
//!   `info(&self) -> AudioStreamInfo`, `encode(&mut self, chunk: &AudioChunk) -> Result<Vec<Packet>, MediaError>`,
//!   `flush(&mut self)`. Packets carry QPC `time` from the chunk time plus the sample offset.
//!   `AacEncoder::new_fast` (the second encode of `Loudness`), `AacEncoder::new_track` (the
//!   tracks file) and `AacEncoder::new_mix` (the new mix of `Balance`: `fast` with
//!   intensity stereo off) take the same arguments.
//! - `AacSink::new(encoder: AacEncoder, out: Arc<dyn PacketSink>)` implements
//!   `fn8_types::media::AudioSink`.
//! - `normalize_audio(clip: &mut ClipPackets, target: LoudnessTarget) -> Result<LoudnessReport, MediaError>`:
//!   decodes the clip's AAC packets, measures integrated loudness (ITU-R BS.1770-4) and
//!   sample peak, applies one bounded gain, and re-encodes at the same bitrate while
//!   keeping QPC `time` aligned with video.
//! - WP-A4, the separate tracks (`fn8_types::tracks`):
//!   - `TrackRing::new(keep)`, `push(id, &AudioChunk)`, `clear()`, `bytes()`,
//!     `clip(start, end) -> ClipTracks`: the sound of each track during the recording, as
//!     16-bit PCM (no encoding while the game runs).
//!   - `write_tracks(tracks: &ClipTracks, origin, gains: TrackGains, out) -> Result<Option<TracksWritten>, MediaError>`:
//!     encodes `<clip name>.tracks.m4a` (`AacEncoder::new_track`: the `fast` coder without
//!     PNS, TNS, intensity and mid/side stereo) with time zero `origin` (the first video frame
//!     of the clip). The save calls it after the save line. `TrackGains::mix_only(mix_db)`
//!     and `with_track(id, db)` give the metadata: the gain of the mix and of each track.
//!   - `read_tracks(path) -> TracksFileInfo { tracks, gains, duration }`,
//!     `decode_track(path, id) -> DecodedTrack { info, sample_rate, start, samples }`.
//!     A reader applies `gains.total_db(id)` (the gain of the track plus the gain of the mix)
//!     to track `id`; a file without the key of a track gives it 0 dB.
//!   - `track_levels(path, track_id, columns) -> Result<Vec<(peak_db, rms_db)>, MediaError>`:
//!     the waveform columns of one track in one decode pass.
//! - WP-GP24, the mixed sound of a clip file itself (for a clip with no tracks file):
//!   `decode_mix(path) -> Result<DecodedMix { sample_rate, channels, start, samples }, MediaError>`,
//!   the default audio stream in the form of `decode_track`. It opens the clip with a handle
//!   that lets other programs rename and delete it. No audio stream: `MediaError::NoAudio`.
//! - The limiter of the export (moved from `fn8-export` in WP-A8, output unchanged):
//!   `limit(samples: &mut [f32], channels, sample_rate, ceiling)` with `LIMIT_CEILING`
//!   (-1 dBFS), `LIMIT_LOOKAHEAD_MS` and `LIMIT_RELEASE_SECONDS`, and
//!   `limiter_changes(samples, channels, sample_rate, ceiling, scale, epsilon, stop_above) -> LimiterCount { changed, complete }`:
//!   the count of the values that `limit` changes, without a copy.
//! - WP-A8, `Balance` (rule S of `docs/research/clip-sound-balance.md`, `S-eq`):
//!   - `BalanceRule` (the numbers, `Default` = the numbers that the owner heard).
//!   - `balance(sources: &[SourcePcm], sample_rate, frames, rule: &BalanceRule) -> Result<Balanced { mix, report }, MediaError>`:
//!     the rule on PCM. `SourcePcm { id, sample_rate, channels, parts: Vec<PcmPart { at, samples: PcmSamples::I16 | F32 }> }`;
//!     `ClipTracks::sources(start)` and `SourcePcm::from_decoded(track, start)` make them.
//!     `BalanceReport { sources: Vec<SourceReport { id, lufs, floor_db, seconds, real, gain_db }>, mix: MixReport { sum_lufs, gain_db, steps, shares: Vec<LimiterShare { share, complete }>, lufs, peak_dbfs } }`
//!     with `Display` (1 log line), `changes_nothing()` and `gain_db(id)`.
//!   - `balance_audio(clip: &mut ClipPackets, tracks: &ClipTracks, rule) -> Result<Option<BalanceOutcome { report, applied, rule_time, encode_time }>, MediaError>`:
//!     at a save, the rule over the time of the live sound and 1 encode of the new mix
//!     (`AacEncoder::new_mix` at the live bitrate) into `clip`.
//!
//! # Rules
//!
//! - The file on disk is never larger than `limit_bytes` when `over_limit` is false.
//! - The saved MP4 plays in a browser `<video>` element (H.264 High + AAC-LC, `moov` first).

#![warn(missing_docs)]

mod aac;
mod balance;
mod error;
mod limiter;
mod loudness;
mod mix;
mod mux;
mod tracks;

pub use aac::{AacEncoder, AacSink, DEFAULT_AAC_BITRATE};
pub use balance::{
    BalanceOutcome, BalanceReport, BalanceRule, Balanced, LimiterShare, MixReport, PcmPart,
    PcmSamples, SourcePcm, SourceReport, balance, balance_audio,
};
pub use error::MediaError;
pub use limiter::{
    LIMIT_CEILING, LIMIT_LOOKAHEAD_MS, LIMIT_RELEASE_SECONDS, LimiterCount, limit, limiter_changes,
};
pub use loudness::{
    DEFAULT_PEAK_CEILING_DBFS, DEFAULT_TARGET_LUFS, LoudnessReport, LoudnessTarget,
    measure_loudness, normalize_audio,
};
pub use mix::{DecodedMix, decode_mix};
pub use mux::{MAX_GOPS_DROPPED, MuxStats, SaveOutcome, mux_clip, save_within_limit};
pub use tracks::{
    ClipTracks, DecodedTrack, TrackGains, TrackPcm, TrackRing, TracksFileInfo, TracksWritten,
    decode_track, read_tracks, track_levels, write_tracks,
};
