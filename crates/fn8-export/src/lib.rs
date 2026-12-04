//! Trim and export of saved clips.
//!
//! Work package WP-X1 (`docs/workplan/WP-X1.md`). Used by `fn8-ui` (`RealBackend::export_clip`).
//! Runs only when the owner exports a clip in the editor, never during play.
//!
//! # API to deliver
//!
//! - `ExportJob { source: PathBuf, out: PathBuf, segments: Vec<Segment>, target: ExportTarget, mode: ExportMode }`.
//!   `Segment { start_ms: u32, end_ms: u32 }`: the kept ranges of the source, in source order,
//!   not overlapping. One segment is a plain trim. Several segments are cuts: the parts
//!   between them are removed and the segments are joined.
//! - `ExportMode::KeyframeCopy`: no re-encode. Each segment start snaps back to the keyframe
//!   at or before it (1 s GOP). Instant. Only for a target that the copy already fits.
//! - `ExportMode::Reencode`: exact cut points. Decode on the GPU (NVDEC), encode with
//!   `h264_nvenc`. Output format and bitrate from `fn8_types::budget` for the kept length.
//! - `plan(job: &ExportJob) -> Result<ExportPlan, ExportError>`: output width, height, fps,
//!   video bitrate, kept length, predicted bytes. No file is written.
//! - `export(job: &ExportJob, progress: &dyn Fn(f32), cancel: &AtomicBool) -> Result<ExportResult, ExportError>`:
//!   writes `<out>.part`, then renames it to `out`. `progress` gets 0.0 to 1.0. On `cancel`,
//!   it deletes the `.part` file and returns `ExportError::Cancelled`.
//! - Size retry: when the file is over the target limit, encode again with a bitrate lowered by
//!   the measured overshoot plus 3%, at most 2 times. The result never exceeds the limit.
//! - Audio: the first audio track, copied when the cuts fall on AAC frame borders, else
//!   re-encoded with `fn8_media::AacEncoder`.
