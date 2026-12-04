//! MP4 mux with a size check, and the AAC encoder.
//!
//! Work package WP-M1 (`docs/workplan/WP-M1.md`). Uses FFmpeg (libavformat,
//! libavcodec `aac`) through `rsmpeg`. No GPU API, so it builds on any platform
//! that has FFmpeg 8.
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
//!
//! # Rules
//!
//! - The file on disk is never larger than `limit_bytes` when `over_limit` is false.
//! - The saved MP4 plays in a browser `<video>` element (H.264 High + AAC-LC, `moov` first).

mod aac;
mod error;
mod mux;

pub use aac::{AacEncoder, AacSink, DEFAULT_AAC_BITRATE};
pub use error::MediaError;
pub use mux::{MAX_GOPS_DROPPED, MuxStats, SaveOutcome, mux_clip, save_within_limit};
