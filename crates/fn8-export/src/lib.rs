//! Export of saved clips with their edits.
//!
//! Work packages WP-X1 (trim, cuts, size targets), WP-X2 (every edit of
//! `fn8_types::edit::ClipEdits`, and the Smooth export) and WP-X3 (speed, AMD, the resolution
//! and the advanced settings). Used by the export queue of fn8-ui
//! (crates/fn8-ui/src/export_queue.rs). Runs only when the owner exports a clip in the
//! editor, never during play.
//!
//! # API
//!
//! - `ExportJob { source: PathBuf, out: PathBuf, edits: ClipEdits, target: ExportTarget, mode: ExportMode, profile: EncodeProfile, settings: ExportSettings }`.
//!   The edits are clip times (`fn8_types::edit`): the kept parts with their speed, the 9:16
//!   crop, the text items, the track lanes and Smooth. `settings` comes from
//!   `Config::clip_encode` ([`ExportSettings::from`]): the output rule (frame rate, `Auto` or
//!   a fixed height, quality floor), the audio bitrate, the encoder speed and the GPU.
//! - [`ExportTarget`]: `Original`, `Fit { limit_bytes, max_height, max_fps }`, `Bitrate` and
//!   `Quality` (the size rules `SizeRule::Bitrate` and `SizeRule::Quality` of Advanced mode;
//!   `From<SizeRule>`). A `Fit` above 50 MB stops at `fn8_types::budget::capped_bitrate`.
//! - `ExportMode::KeyframeCopy` ("Save copy"): no re-encode. Only for edits that
//!   `ClipEdits::is_cuts_only` accepts, else [`ExportError::CopyNeedsReencode`]. Each kept range
//!   snaps to whole GOPs (1 s). Instant. Only for a target that the copy already fits.
//! - `ExportMode::Reencode`: exact cut points. Decode and encode on the GPU of the settings:
//!   NVIDIA (NVDEC, NVENC) or AMD (D3D11 decode, AMF), with the codec of the profile (AV1 for
//!   `Fluid` and `Sharp`, H.264 for `Classic`). Output format and bitrate from
//!   `fn8_types::budget` for the export length (after speed) and the picture after the crop.
//!   A job that the source already fits unchanged copies the source instead
//!   ([`ExportPlan::copies_source`]).
//! - `plan(job: &ExportJob) -> Result<ExportPlan, ExportError>`: output width, height, fps,
//!   video bitrate, export length, predicted bytes and export time. No file is written.
//!   [`plan_source`] gives the same plan from [`SourceInfo`] and the settings without a file.
//! - `export(job: &ExportJob, progress: &dyn Fn(f32), cancel: &AtomicBool) -> Result<ExportResult, ExportError>`:
//!   writes `<out>.part`, then renames it to `out`. `progress` gets 0.0 to 1.0. On `cancel`,
//!   it stops within 1 s, deletes the `.part` file and every temporary file, and returns
//!   `ExportError::Cancelled`.
//! - Size retry: when the file is over the target limit, encode again with a bitrate lowered by
//!   the measured overshoot plus 3%, at most 2 times. The result never exceeds the limit.
//!   A Smooth export with a size limit encodes the planned bitrate and 90% and 80% of it in
//!   the same run (3 encoder sessions), so a size retry does not run RIFE again.
//! - Audio without speed, volume or mute edits: the first audio track, copied when the cuts
//!   fall on AAC frame borders and the audio bitrate stays, else re-encoded with
//!   `fn8_media::AacEncoder`. The audio bitrate of the settings only lowers the source bitrate.
//! - [`smooth_available`]: true when the Smooth helper files are present.
//! - [`thumbnail`] (WP-U14): the picture of a clip card. `thumbnail(clip: &Path, max_width: u32)
//!   -> Result<Thumbnail, ExportError>`: the key frame at 1 s (or the last one before) as a
//!   JPEG, `max_width` wide or less, with an even height. 1 packet into a software decoder with
//!   1 thread (`libdav1d`, `h264`), `swscale`, `mjpeg`: no GPU. The clip opens as a Rust `File`
//!   (it shares delete), so a rename or a delete of the clip during the read succeeds.
//!
//! # The edits in the re-encode
//!
//! - Speed: output frame `k` at `k / fps` shows the source frame at the matching source time
//!   of its part, so a 0.5x part shows each frame twice and a 2x part drops every second
//!   frame (constant frame rate out). The sound of a part goes through `atempo` (the pitch
//!   stays), then gets the exact length of the part in the export.
//! - Crop 9:16: [`crop_area`] (full height, width 9/16 of the height, even, never scaled up),
//!   in the NVDEC decoder (NVIDIA) or on the D3D11 video processor (AMD).
//! - Text: Cascadia Mono Bold from the system fonts (DirectWrite), white with a black edge, em
//!   size `TextSize::height_fraction` of the export picture height, centered at `x`, `y`.
//!   FFmpeg `drawtext` is in the LGPL build, but it cannot select the Bold instance of the
//!   variable font `CascadiaMono.ttf`. A frame shows a text item when the source time of the
//!   frame is inside the item, so the times follow the cuts and the speed. Only frames with
//!   text go through the CPU (download, blend, upload).
//! - Subtitles (`ClipEdits::subtitles`, WP-SB2 and WP-SB4, `design/v2/spec.md` sections 18.7
//!   and 22.8): drawn last, after the crop, the scale and Smooth, at the size of the export
//!   picture, with the same DirectWrite path. The bold face of `SubtitleStyle::font`
//!   (Cascadia Mono when the family is not on the PC or lacks a glyph of the words), em size
//!   `SubtitleSize::height_fraction` of the picture height, the color of the speaker of the
//!   line (`Subtitles::color_of`) and the edge of a text item (black, white for a dark
//!   color), at most 90% of the picture width, inside the picture. 2 slots
//!   (`ClipEdits::placed_lines`, the rule that the player uses too): the lower slot has the
//!   bottom center of the block at `SubtitleStyle::block_position`, the upper slot is 1.6 em
//!   above it (below it when the block has no room above). A line keeps its slot; a third
//!   line waits for a free slot and does not show with less than 0.5 s left. `Line`: the rows
//!   of the line 2 at a time, 1 at a time for a line that shares its time; the next rows show
//!   when their first word starts. `Word pop`: groups of up to 3 words that fit; the current
//!   word (the last word that started) in the highlight color, or white for a speaker in the
//!   highlight color; with 2 or more speakers a group of 1 word keeps the color of its
//!   speaker. Only the lines of `ClipEdits::shown_lines` show (a muted track and a hidden
//!   speaker hide their lines). Their times are clip times as for a text item, so a line in
//!   a removed part never shows and a line in a 0.5x part shows twice as long. Subtitles need
//!   a re-encode (`ClipEdits::is_cuts_only` is false) and change neither the length nor the
//!   predicted size.
//! - [`font_families`]: the font families of Windows (DirectWrite), A to Z, each with
//!   [`FontFamily::bold`], for the select `Font`.
//! - Track mix: with a `<clip>.tracks.m4a` and a lane with a gain or a mute, the export mixes
//!   the tracks (the stored `fn8_gain_db` first, then the lane gain), with no loudness rule,
//!   and limits the sum at -1 dBFS. Without lanes, the clip sound gets `mix_gain_db` and
//!   `mix_muted`. All lanes muted give a silent track.
//! - Smooth (`docs/research/smooth-motion.md`): RIFE v4.6 (`rife-ncnn-vulkan.exe`, hidden, below
//!   normal priority) makes 4 frames for each output frame, `tmix` with 4 equal weights blends
//!   them back to the output rate, then the normal encode. Frames go through a temporary
//!   folder in chunks. The folder is deleted at the end, on an error and on cancel.
//!   Measured on an RTX 4070: 29 s for 5 s of 1280 x 720 at 60 fps (about 3 min for 30 s).
//!
//! # Details of this implementation
//!
//! - [`plan_source`] holds the size rules without a file. `fn8-ui` predicts with it, so the
//!   prediction in the editor and the export use the same rules.
//! - A keyframe copy also moves each range end up to the next keyframe (whole GOPs), and
//!   joins ranges that then touch or overlap. [`snap_segments`] gives these cut points.
//!   It keeps the codec of the source.
//! - The GPU: `ExportSettings::gpu` names a DXGI adapter; without it, or when it is not
//!   present, the first adapter with an NVIDIA or AMD encoder. NVIDIA always takes the CUDA
//!   path (the CUDA device with the LUID of the adapter): `*_cuvid` decode with the crop and
//!   the scale in the decoder, NVENC. AMD takes the D3D11 path: `d3d11va` decode on the
//!   adapter, crop and scale on the D3D11 video processor, AMF. Another GPU gives
//!   [`ExportError::NoEncoder`].
//! - When the AV1 encoder does not open (a GPU without an AV1 encoder), an AV1 profile encodes
//!   with the H.264 encoder of the same GPU, the format order of the profile and the H.264
//!   quality floor. [`ExportResult::codec`] tells which codec the file has.
//! - Decode (with the crop and scale) runs on its own thread, the text, Smooth and the encode
//!   on the calling thread, the audio on a third thread during the first encode
//!   (`docs/research/export-speed.md`). The encoder preset follows `ExportSettings::speed`.
//!   With a size limit, a budget guard (token bucket of 0.75 s) repeats the last frame while
//!   the encoder output is above the bitrate, as the recorder does.

#![warn(missing_docs)]

mod audio;
mod av;
mod copy;
mod d3d11;
mod error;
mod gpu;
mod graph;
mod plan;
mod probe;
mod reencode;
mod run;
mod smooth;
mod text;
mod thumb;
mod timeline;

use std::path::PathBuf;

use fn8_types::budget::OutputRule;
use fn8_types::config::{ClipEncode, Config, EncodeProfile, EncoderSpeed, SizeRule};
use fn8_types::edit::{ClipEdits, KeptSegment};
use fn8_types::media::VideoCodec;

pub use audio::mix_levels;
pub use error::ExportError;
pub use plan::{
    CropArea, crop_area, kept_ms, plan_source, retry_bitrate, snap_segments, whole_second_keyframes,
};
pub use run::{MAX_SIZE_RETRIES, export, plan};
pub use smooth::smooth_available;
pub use text::{FontFamily, font_families};
pub use thumb::{Thumbnail, thumbnail};

/// What the result must fit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportTarget {
    /// The source quality: the source format and the source video bitrate (for the part of
    /// the picture that a crop keeps). No size limit.
    Original,
    /// At or below `limit_bytes` (1 MB = 1,000,000 bytes), with an optional highest
    /// output height and frame rate. Above 50 MB (Advanced mode) the bitrate stops at
    /// `fn8_types::budget::capped_bitrate`, so a 1 GB target gives a smaller file.
    Fit {
        /// Size limit of the file in bytes.
        limit_bytes: u64,
        /// Highest output height in pixels. `None`: the source height.
        max_height: Option<u32>,
        /// Highest output frame rate. `None`: the source frame rate.
        max_fps: Option<u32>,
    },
    /// A fixed video bitrate in bits per second, no size check (`SizeRule::Bitrate`).
    Bitrate {
        /// Video bitrate in bits per second.
        video_bitrate: u32,
    },
    /// Constant quality 1 to 100 (100 = best), no size limit: the file grows with the content
    /// (`SizeRule::Quality`).
    Quality {
        /// Quality 1 to 100.
        quality: u8,
    },
}

impl ExportTarget {
    /// The size limit, or `None` for a target without one.
    pub const fn limit_bytes(self) -> Option<u64> {
        match self {
            ExportTarget::Fit { limit_bytes, .. } => Some(limit_bytes),
            ExportTarget::Original
            | ExportTarget::Bitrate { .. }
            | ExportTarget::Quality { .. } => None,
        }
    }
}

impl From<SizeRule> for ExportTarget {
    /// The target of a size rule of the settings: `Limit` is a [`ExportTarget::Fit`] without
    /// a height or frame rate cap.
    fn from(rule: SizeRule) -> Self {
        match rule {
            SizeRule::Limit(limit_bytes) => ExportTarget::Fit {
                limit_bytes,
                max_height: None,
                max_fps: None,
            },
            SizeRule::Bitrate(video_bitrate) => ExportTarget::Bitrate { video_bitrate },
            SizeRule::Quality(quality) => ExportTarget::Quality { quality },
        }
    }
}

/// The encode settings of an export: the part of `Config::clip_encode` besides the size,
/// which [`ExportTarget`] sets.
#[derive(Clone, Debug, PartialEq)]
pub struct ExportSettings {
    /// Highest frame rate, `Auto` or a fixed height (never scaled up), and the quality floor.
    /// [`ExportTarget::Original`] keeps the source format and ignores it.
    pub rule: OutputRule,
    /// Audio bitrate in bits per second of a re-encoded audio track. The export never goes
    /// above the bitrate of the source track.
    pub audio_bitrate: u32,
    /// Encoder speed against quality: the preset of the encoder.
    pub speed: EncoderSpeed,
    /// The DXGI adapter description of the GPU of the export, or `None` for the first GPU with
    /// an NVIDIA or AMD encoder. An adapter that is not present gives the same default.
    pub gpu: Option<String>,
}

impl From<&ClipEncode> for ExportSettings {
    fn from(encode: &ClipEncode) -> Self {
        ExportSettings {
            rule: encode.rule,
            audio_bitrate: encode.audio_bitrate,
            speed: encode.speed,
            gpu: encode.gpu.clone(),
        }
    }
}

impl Default for ExportSettings {
    /// The settings of the default config.
    fn default() -> Self {
        ExportSettings::from(&Config::default().clip_encode())
    }
}

/// How the export makes the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportMode {
    /// Remux only: cut on keyframes, no re-encode ("Save copy"). Cuts only.
    KeyframeCopy,
    /// GPU decode and encode: exact cut points, every edit, any target.
    Reencode,
}

/// One export: the source clip, the output file, the edits, the target and the mode.
#[derive(Clone, Debug, PartialEq)]
pub struct ExportJob {
    /// The source MP4. It does not change. Its tracks file (`fn8_types::tracks::tracks_path`)
    /// gives the lanes of the track mix.
    pub source: PathBuf,
    /// The output MP4. The export writes `<out>.part` first.
    pub out: PathBuf,
    /// The edits of the clip, in clip times.
    pub edits: ClipEdits,
    /// The size target.
    pub target: ExportTarget,
    /// Keyframe copy or re-encode.
    pub mode: ExportMode,
    /// The encoding profile of a re-encode: the codec and the order of the output formats.
    /// A keyframe copy ignores it.
    pub profile: EncodeProfile,
    /// The encode settings: the output rule, the audio bitrate, the encoder speed and the GPU.
    pub settings: ExportSettings,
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
    /// The codec of the video track, if fn8 can copy it (H.264 or AV1). `None`: unknown; the
    /// export then never copies the source in place of a re-encode.
    pub codec: Option<VideoCodec>,
}

/// What an export will make. [`plan`] and [`plan_source`] give it without writing a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportPlan {
    /// The ranges of the source that the export uses, with their speed: for a keyframe copy,
    /// the snapped and joined ranges; for a re-encode, `ClipEdits::kept_segments`.
    pub segments: Vec<KeptSegment>,
    /// True if the export copies the packets of the source: a keyframe copy, or a re-encode
    /// job that the source already fits without a change (no edits, the codec of the profile,
    /// the format and the size that the target allows). The copy is instant and loses nothing.
    pub copies_source: bool,
    /// Summed length of [`ExportPlan::segments`] in source milliseconds.
    pub kept_ms: u32,
    /// Length of the export in milliseconds, after the speed of each range.
    pub output_ms: u32,
    /// Output width in pixels, after the crop.
    pub width: u32,
    /// Output height in pixels.
    pub height: u32,
    /// Output frame rate.
    pub fps: u32,
    /// True if even the smallest output format is below the quality floor of
    /// `fn8_types::budget`.
    pub below_quality_floor: bool,
    /// Video bitrate in bits per second. `None`: the limit leaves nothing for video. For
    /// [`ExportTarget::Quality`], the estimate behind `predicted_bytes`: the encoder keeps a
    /// constant quality, not this bitrate.
    pub video_bitrate: Option<u32>,
    /// Audio bitrate in bits per second (`0` without audio).
    pub audio_bitrate: u32,
    /// The size limit of the target, `None` for a target without one.
    pub limit_bytes: Option<u64>,
    /// Predicted size of the file in bytes.
    pub predicted_bytes: u64,
    /// True if `predicted_bytes` is at or below `limit_bytes` (always true without a limit).
    pub fits_limit: bool,
    /// Estimated time of the export in milliseconds on an RTX 4070 class GPU, without size
    /// retries. Smooth adds the RIFE time.
    pub estimated_ms: u32,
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
