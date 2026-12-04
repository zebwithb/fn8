//! Request and response data types shared between the Rust backend and Svelte UI.

use std::path::PathBuf;

use fn8_types::budget::{
    DISCORD_FREE_LIMIT_BYTES, DISCORD_NITRO_BASIC_LIMIT_BYTES, OutputFormat, pick_output,
    video_bitrate,
};
use fn8_types::clip::ClipMeta;
use serde::{Deserialize, Serialize};

use crate::error::BackendError;

/// Filter applied when listing clips in the library.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClipFilter {
    /// Optional exact game name filter (case-insensitive).
    pub game: Option<String>,
    /// When true, return only clips marked as favorites.
    pub favorites_only: bool,
    /// Optional substring query matched against title, file name, and game.
    pub query: Option<String>,
}

/// Disk usage summary for the clip folder shown in the library storage bar.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StorageUsage {
    /// Total bytes occupied by clips in the library.
    pub used_bytes: u64,
    /// Configured storage cap in bytes, or `None` when no cap is set.
    pub cap_bytes: Option<u64>,
    /// Number of clips currently in the library.
    pub clip_count: usize,
    /// Root folder where clips are stored (also used for Tauri asset protocol scope).
    pub clip_folder: PathBuf,
}

/// Export size target chosen on the trim and export screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ExportTarget {
    /// Keep source streams with keyframe-cut copy (no re-encode).
    Original,
    /// Fit inside Discord free upload limit (20,000,000 bytes).
    Fit20Mb,
    /// Fit inside Discord Nitro Basic upload limit (50,000,000 bytes).
    Fit50Mb,
    /// Fit inside a user-specified decimal byte limit.
    Custom {
        /// Target file size limit in bytes (1 MB = 1,000,000 bytes).
        limit_bytes: u64,
    },
}

impl ExportTarget {
    /// Return the byte limit for this target, or `None` for [`ExportTarget::Original`].
    pub const fn limit_bytes(self) -> Option<u64> {
        match self {
            ExportTarget::Original => None,
            ExportTarget::Fit20Mb => Some(DISCORD_FREE_LIMIT_BYTES),
            ExportTarget::Fit50Mb => Some(DISCORD_NITRO_BASIC_LIMIT_BYTES),
            ExportTarget::Custom { limit_bytes } => Some(limit_bytes),
        }
    }
}

/// Parameters required to predict output format and file size before exporting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportPredictionRequest {
    /// Source clip width in pixels.
    pub source_width: u32,
    /// Source clip height in pixels.
    pub source_height: u32,
    /// Source clip frame rate in frames per second.
    pub source_fps: u32,
    /// Source clip total file size in bytes.
    pub source_bytes: u64,
    /// Source clip total duration in milliseconds.
    pub source_duration_ms: u32,
    /// Trim start position in milliseconds.
    pub start_ms: u32,
    /// Trim end position in milliseconds.
    pub end_ms: u32,
    /// Desired export size target.
    pub target: ExportTarget,
    /// Audio track bitrate in bits per second.
    pub audio_bitrate: u32,
}

/// Predicted export size and output video format calculated from `fn8_types::budget`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportPrediction {
    /// The export target that was evaluated.
    pub target: ExportTarget,
    /// Trimmed clip duration in milliseconds.
    pub duration_ms: u32,
    /// Active size limit in bytes, or `None` for Original.
    pub limit_bytes: Option<u64>,
    /// Predicted output file size in bytes.
    pub predicted_bytes: u64,
    /// Target video bitrate in bits per second, or `None` if nothing remains for video.
    pub video_bitrate: Option<u32>,
    /// Audio bitrate in bits per second.
    pub audio_bitrate: u32,
    /// Selected output resolution, frame rate, and quality floor flag.
    pub output: OutputFormat,
    /// Whether `predicted_bytes` is at or below `limit_bytes` (always true for Original).
    pub fits_limit: bool,
    /// True when the export can run as an instant keyframe copy without re-encoding.
    pub keyframe_copy_only: bool,
}

/// Request to export a trimmed clip.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportRequest {
    /// Path to the source clip.
    pub clip_path: PathBuf,
    /// Trim start position in milliseconds.
    pub start_ms: u32,
    /// Trim end position in milliseconds.
    pub end_ms: u32,
    /// Desired size target.
    pub target: ExportTarget,
    /// Whether to copy the exported file to the clipboard after export finishes.
    pub copy_to_clipboard: bool,
    /// Whether to perform an instant keyframe copy (no re-encode).
    pub keyframe_copy: bool,
}

/// Result of deleting a clip through the recycler.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeletedClip {
    /// Metadata of the deleted clip.
    pub clip: ClipMeta,
    /// True when the backend supports undoing the deletion.
    pub can_undo: bool,
}

/// Result of running a hotkey test press (used in first run and settings).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HotkeyTestResult {
    /// True when the configured save key was detected.
    pub pressed: bool,
    /// Virtual-key code that was tested.
    pub vk: u16,
    /// Human-readable label for the key (for example `"F8"`).
    pub key_name: String,
}

/// Compute the predicted export size and output format using [`fn8_types::budget`].
pub fn predict_export_budget(
    req: &ExportPredictionRequest,
) -> Result<ExportPrediction, BackendError> {
    if req.source_width == 0 || req.source_height == 0 || req.source_fps == 0 {
        return Err(BackendError::InvalidInput(
            "source dimensions and fps must be greater than zero".into(),
        ));
    }
    if req.source_duration_ms == 0 {
        return Err(BackendError::InvalidInput(
            "source duration must be greater than zero".into(),
        ));
    }
    if req.end_ms <= req.start_ms {
        return Err(BackendError::InvalidInput(
            "trim end_ms must be greater than start_ms".into(),
        ));
    }
    if req.end_ms > req.source_duration_ms {
        return Err(BackendError::InvalidInput(
            "trim end_ms cannot exceed source duration".into(),
        ));
    }

    let duration_ms = req.end_ms - req.start_ms;
    let duration_secs_f = f64::from(duration_ms) / 1000.0;
    let duration_secs_ceil = duration_ms.div_ceil(1000).max(1);

    match req.target.limit_bytes() {
        None => {
            let ratio = f64::from(duration_ms) / f64::from(req.source_duration_ms);
            let predicted_bytes = ((req.source_bytes as f64) * ratio).round().max(1.0) as u64;
            let total_bps = ((predicted_bytes as f64) * 8.0 / duration_secs_f).round() as u64;
            let est_video_bps = total_bps
                .saturating_sub(u64::from(req.audio_bitrate))
                .min(u64::from(u32::MAX)) as u32;
            let output = OutputFormat {
                width: req.source_width,
                height: req.source_height,
                fps: req.source_fps,
                below_quality_floor: false,
            };
            Ok(ExportPrediction {
                target: req.target,
                duration_ms,
                limit_bytes: None,
                predicted_bytes,
                video_bitrate: Some(est_video_bps),
                audio_bitrate: req.audio_bitrate,
                output,
                fits_limit: true,
                keyframe_copy_only: true,
            })
        }
        Some(limit_bytes) => {
            if limit_bytes == 0 {
                return Err(BackendError::InvalidInput(
                    "custom size limit must be greater than zero".into(),
                ));
            }
            let v_bps = video_bitrate(limit_bytes, duration_secs_ceil, req.audio_bitrate);
            match v_bps {
                Some(video_bps) => {
                    let output =
                        pick_output(req.source_width, req.source_height, video_bps, req.source_fps);
                    let stream_bytes = (f64::from(video_bps) + f64::from(req.audio_bitrate))
                        * duration_secs_f
                        / 8.0;
                    // About 1 KB/s of MP4 container overhead (docs/PLAN.md section 5.6).
                    let mux_overhead = duration_secs_f * 1000.0;
                    let predicted_bytes = (stream_bytes + mux_overhead).round() as u64;
                    Ok(ExportPrediction {
                        target: req.target,
                        duration_ms,
                        limit_bytes: Some(limit_bytes),
                        predicted_bytes,
                        video_bitrate: Some(video_bps),
                        audio_bitrate: req.audio_bitrate,
                        output,
                        fits_limit: predicted_bytes <= limit_bytes,
                        keyframe_copy_only: false,
                    })
                }
                None => {
                    let output =
                        pick_output(req.source_width, req.source_height, 1, req.source_fps);
                    let audio_only_bytes =
                        (f64::from(req.audio_bitrate) * duration_secs_f / 8.0).round() as u64;
                    Ok(ExportPrediction {
                        target: req.target,
                        duration_ms,
                        limit_bytes: Some(limit_bytes),
                        predicted_bytes: audio_only_bytes,
                        video_bitrate: None,
                        audio_bitrate: req.audio_bitrate,
                        output,
                        fits_limit: false,
                        keyframe_copy_only: false,
                    })
                }
            }
        }
    }
}

/// Convert a Windows virtual-key code into a readable key label.
pub fn vk_to_label(vk: u16) -> String {
    match vk {
        0x70..=0x87 => format!("F{}", vk - 0x6F),
        0x30..=0x39 => format!("{}", (vk as u8) as char),
        0x41..=0x5A => format!("{}", (vk as u8) as char),
        0x20 => "Space".into(),
        0x2C => "PrintScreen".into(),
        0x2D => "Insert".into(),
        0x2E => "Delete".into(),
        0x91 => "ScrollLock".into(),
        0x13 => "Pause".into(),
        _ => format!("VK 0x{vk:02X}"),
    }
}
