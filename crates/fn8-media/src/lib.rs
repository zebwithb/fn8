//! MP4 mux with a size check, the AAC encoder, clip loudness normalization, and the separate
//! tracks file.
//!
//! Work packages WP-M1 (`docs/workplan/WP-M1.md`), WP-A3 (`docs/workplan/WP-A3.md`) and
//! WP-A4 (`docs/workplan/WP-A4.md`).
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
//!   - `write_tracks(tracks: &ClipTracks, origin, gain_db, out) -> Result<Option<TracksWritten>, MediaError>`:
//!     encodes `<clip name>.tracks.m4a` (`AacEncoder::new_track`: the `fast` coder without
//!     PNS, TNS, intensity and mid/side stereo) with time zero `origin` (the first video frame
//!     of the clip). The save calls it after the save line.
//!   - `read_tracks(path) -> TracksFileInfo { tracks, gain_db, duration }`,
//!     `decode_track(path, id) -> DecodedTrack { info, sample_rate, start, samples }`.
//!   - `track_levels(path, track_id, columns) -> Result<Vec<(peak_db, rms_db)>, MediaError>`:
//!     the waveform columns of one track in one decode pass.
//!
//! # Rules
//!
//! - The file on disk is never larger than `limit_bytes` when `over_limit` is false.
//! - The saved MP4 plays in a browser `<video>` element (H.264 High + AAC-LC, `moov` first).

#![warn(missing_docs)]

mod aac;
mod error;
mod loudness;
mod mux;
mod tracks;

pub use aac::{AacEncoder, AacSink, DEFAULT_AAC_BITRATE};
pub use error::MediaError;
pub use loudness::{
    DEFAULT_PEAK_CEILING_DBFS, DEFAULT_TARGET_LUFS, LoudnessReport, LoudnessTarget,
    measure_loudness, normalize_audio,
};
pub use mux::{MAX_GOPS_DROPPED, MuxStats, SaveOutcome, mux_clip, save_within_limit};
pub use tracks::{
    ClipTracks, DecodedTrack, TrackPcm, TrackRing, TracksFileInfo, TracksWritten, decode_track,
    read_tracks, track_levels, write_tracks,
};
