//! Trim and export of saved clips.
//!
//! Work package WP-X1 (`docs/workplan/WP-X1.md`). Used by `fn8-ui` (`RealBackend::export_clip`).
//! Runs only when the owner exports a clip in the editor, never during play.
//!
//! # API to deliver
//!
//! - `ExportJob { source: PathBuf, out: PathBuf, segments: Vec<Segment>, target: ExportTarget, mode: ExportMode, profile: EncodeProfile }`.
//!   `Segment { start_ms: u32, end_ms: u32 }`: the kept ranges of the source, in source order,
//!   not overlapping. One segment is a plain trim. Several segments are cuts: the parts
//!   between them are removed and the segments are joined.
//! - `ExportMode::KeyframeCopy`: no re-encode. Each segment start snaps back to the keyframe
//!   at or before it (1 s GOP). Instant. Only for a target that the copy already fits.
//! - `ExportMode::Reencode`: exact cut points. Decode on the GPU (NVDEC), encode with the
//!   codec of the profile (`av1_nvenc` for `Fluid` and `Sharp`, `h264_nvenc` for `Classic`).
//!   Output format and bitrate from `fn8_types::budget` for the kept length and the profile.
//! - `plan(job: &ExportJob) -> Result<ExportPlan, ExportError>`: output width, height, fps,
//!   video bitrate, kept length, predicted bytes. No file is written.
//! - `export(job: &ExportJob, progress: &dyn Fn(f32), cancel: &AtomicBool) -> Result<ExportResult, ExportError>`:
//!   writes `<out>.part`, then renames it to `out`. `progress` gets 0.0 to 1.0. On `cancel`,
//!   it deletes the `.part` file and returns `ExportError::Cancelled`.
//! - Size retry: when the file is over the target limit, encode again with a bitrate lowered by
//!   the measured overshoot plus 3%, at most 2 times. The result never exceeds the limit.
//! - Audio: the first audio track, copied when the cuts fall on AAC frame borders, else
//!   re-encoded with `fn8_media::AacEncoder`.
//!
//! # Details of this implementation
//!
//! - [`plan_source`] holds the size rules without a file. `fn8-ui` predicts with it, so the
//!   prediction in the editor and the export use the same rules.
//! - A keyframe copy also moves each segment end up to the next keyframe (whole GOPs), and
//!   joins segments that then touch or overlap. [`snap_segments`] gives these cut points.
//!   It keeps the codec of the source.
//! - When `av1_nvenc` does not open (a GPU without an AV1 encoder), an AV1 profile encodes
//!   with `h264_nvenc`, the format order of the profile and the H.264 quality floor.
//!   [`ExportResult::codec`] tells which codec the file has.
//! - The re-encode decodes with NVDEC into CUDA frames, scales with `scale_cuda` when the
//!   output is smaller, and encodes with the settings of `docs/PLAN.md` section 5.4. With a
//!   size limit, a budget guard (token bucket of 0.75 s) repeats the last frame while the
//!   encoder output is above the bitrate, as the recorder does.
//! - The output is a constant frame rate: output frame `k` shows the source frame at the
//!   matching source time, so frames repeat or drop when the frame rate changes.

#![warn(missing_docs)]

mod audio;
mod av;
mod copy;
mod error;
mod plan;
mod probe;
mod reencode;
mod run;

use std::path::PathBuf;

use fn8_types::config::EncodeProfile;
use fn8_types::media::VideoCodec;
use serde::{Deserialize, Serialize};

pub use error::ExportError;
pub use plan::{
    kept_ms, plan_source, retry_bitrate, snap_segments, validate_segments, whole_second_keyframes,
};
pub use run::{MAX_SIZE_RETRIES, export, plan};

/// One kept range of the source clip, in milliseconds from the first video frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Segment {
    /// First kept millisecond.
    pub start_ms: u32,
    /// End of the range (exclusive). Greater than `start_ms`.
    pub end_ms: u32,
}

impl Segment {
    /// Length of the segment in milliseconds.
    pub const fn len_ms(self) -> u32 {
        self.end_ms.saturating_sub(self.start_ms)
    }
}

/// What the result must fit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportTarget {
    /// The source quality: the source format and the source video bitrate. No size limit.
    Original,
    /// At or below `limit_bytes` (1 MB = 1,000,000 bytes), with an optional highest
    /// output height and frame rate.
    Fit {
        /// Size limit of the file in bytes.
        limit_bytes: u64,
        /// Highest output height in pixels. `None`: the source height.
        max_height: Option<u32>,
        /// Highest output frame rate. `None`: the source frame rate.
        max_fps: Option<u32>,
    },
}

impl ExportTarget {
    /// The size limit, or `None` for [`ExportTarget::Original`].
    pub const fn limit_bytes(self) -> Option<u64> {
        match self {
            ExportTarget::Original => None,
            ExportTarget::Fit { limit_bytes, .. } => Some(limit_bytes),
        }
    }
}

/// How the export makes the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportMode {
    /// Remux only: cut on keyframes, no re-encode ("Save copy").
    KeyframeCopy,
    /// NVDEC decode and NVENC encode: exact cut points, any target.
    Reencode,
}

/// One export: the source clip, the output file, the kept ranges, the target and the mode.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportJob {
    /// The source MP4. It does not change.
    pub source: PathBuf,
    /// The output MP4. The export writes `<out>.part` first.
    pub out: PathBuf,
    /// Kept ranges of the source, in order, not overlapping.
    pub segments: Vec<Segment>,
    /// The size target.
    pub target: ExportTarget,
    /// Keyframe copy or re-encode.
    pub mode: ExportMode,
    /// The encoding profile of a re-encode: the codec and the order of the output formats.
    /// A keyframe copy ignores it.
    pub profile: EncodeProfile,
}

/// The facts about a source clip that the size rules need.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceInfo {
    /// Video width in pixels.
    pub width: u32,
    /// Video height in pixels.
    pub height: u32,
    /// Video frame rate, rounded to whole frames per second.
    pub fps: u32,
    /// Length of the video track in milliseconds.
    pub duration_ms: u32,
    /// Size of the file in bytes.
    pub bytes: u64,
    /// Bitrate of the output audio track in bits per second. `0`: no audio.
    pub audio_bitrate: u32,
    /// Keyframe times in milliseconds, ascending. Empty: one keyframe each whole second
    /// (the 1 s GOP of fn8 clips).
    pub keyframes_ms: Vec<u32>,
}

/// What an export will make. [`plan`] and [`plan_source`] give it without writing a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportPlan {
    /// The cut points that the export uses: for a keyframe copy, the snapped and joined
    /// segments; for a re-encode, the segments of the job.
    pub segments: Vec<Segment>,
    /// Summed length of [`ExportPlan::segments`] in milliseconds.
    pub kept_ms: u32,
    /// Output width in pixels.
    pub width: u32,
    /// Output height in pixels.
    pub height: u32,
    /// Output frame rate.
    pub fps: u32,
    /// True if even the smallest output format is below the quality floor of
    /// `fn8_types::budget`.
    pub below_quality_floor: bool,
    /// Video bitrate in bits per second. `None`: the limit leaves nothing for video.
    pub video_bitrate: Option<u32>,
    /// Audio bitrate in bits per second (`0` without audio).
    pub audio_bitrate: u32,
    /// The size limit of the target, `None` for [`ExportTarget::Original`].
    pub limit_bytes: Option<u64>,
    /// Predicted size of the file in bytes.
    pub predicted_bytes: u64,
    /// True if `predicted_bytes` is at or below `limit_bytes` (always true without a limit).
    pub fits_limit: bool,
}

/// What [`export`] made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportResult {
    /// The output file.
    pub path: PathBuf,
    /// Size of the file in bytes.
    pub bytes: u64,
    /// Length of the video track in milliseconds.
    pub duration_ms: u32,
    /// Output width in pixels.
    pub width: u32,
    /// Output height in pixels.
    pub height: u32,
    /// Output frame rate.
    pub fps: u32,
    /// Video codec of the file: the source codec for a keyframe copy.
    pub codec: VideoCodec,
    /// Video bitrate of the last encode, `None` for a keyframe copy.
    pub video_bitrate: Option<u32>,
    /// Encodes after the first one that the size limit needed (`0..=2`).
    pub retries: u32,
    /// Output frames that the budget guard replaced with a repeat of the last frame.
    pub frames_held: u64,
    /// True if the audio packets were copied, false if the audio was re-encoded.
    pub audio_copied: bool,
}
