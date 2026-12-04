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
    /// Keep the source quality: no size limit.
    Original,
    /// Fit inside the Discord free upload limit (20,000,000 bytes).
    #[serde(rename = "fit_20mb")]
    Fit20Mb,
    /// Fit inside the Discord Nitro Basic upload limit (50,000,000 bytes).
    #[serde(rename = "fit_50mb")]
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
///
/// A size target never raises the bitrate above the source bitrate, so
/// "Fit 50 MB" on a 14 MB clip does not make a larger file.
pub fn predict_export_budget(
    req: &ExportPredictionRequest,
) -> Result<ExportPrediction, BackendError> {
    let invalid = |msg: &str| Err(BackendError::InvalidInput(msg.into()));
    if req.source_width == 0 || req.source_height == 0 || req.source_fps == 0 {
        return invalid("source dimensions and fps must be greater than zero");
    }
    if req.source_duration_ms == 0 {
        return invalid("source duration must be greater than zero");
    }
    if req.end_ms <= req.start_ms {
        return invalid("trim end must be after trim start");
    }
    if req.end_ms > req.source_duration_ms {
        return invalid("trim end cannot exceed the clip length");
    }
    if req.target.limit_bytes() == Some(0) {
        return invalid("size limit must be greater than zero");
    }

    let duration_ms = req.end_ms - req.start_ms;
    let seconds = f64::from(duration_ms) / 1000.0;
    let source_total_bps =
        req.source_bytes as f64 * 8.0 * 1000.0 / f64::from(req.source_duration_ms);
    let source_video_bps =
        (source_total_bps - f64::from(req.audio_bitrate)).clamp(0.0, f64::from(u32::MAX)) as u32;
    let source_output = OutputFormat {
        width: req.source_width,
        height: req.source_height,
        fps: req.source_fps,
        below_quality_floor: false,
    };

    let Some(limit_bytes) = req.target.limit_bytes() else {
        let ratio = f64::from(duration_ms) / f64::from(req.source_duration_ms);
        return Ok(ExportPrediction {
            target: req.target,
            duration_ms,
            limit_bytes: None,
            predicted_bytes: (req.source_bytes as f64 * ratio).round().max(1.0) as u64,
            video_bitrate: Some(source_video_bps),
            audio_bitrate: req.audio_bitrate,
            output: source_output,
            fits_limit: true,
            keyframe_copy_only: true,
        });
    };

    let budget = video_bitrate(limit_bytes, duration_ms.div_ceil(1000), req.audio_bitrate);
    let Some(budget) = budget else {
        return Ok(ExportPrediction {
            target: req.target,
            duration_ms,
            limit_bytes: Some(limit_bytes),
            predicted_bytes: (f64::from(req.audio_bitrate) * seconds / 8.0).round() as u64,
            video_bitrate: None,
            audio_bitrate: req.audio_bitrate,
            output: pick_output(req.source_width, req.source_height, 1, req.source_fps),
            fits_limit: false,
            keyframe_copy_only: false,
        });
    };
    let video_bps = if source_video_bps > 0 {
        budget.min(source_video_bps)
    } else {
        budget
    };
    let output = if video_bps < budget {
        source_output
    } else {
        pick_output(
            req.source_width,
            req.source_height,
            video_bps,
            req.source_fps,
        )
    };
    let stream_bytes = (f64::from(video_bps) + f64::from(req.audio_bitrate)) * seconds / 8.0;
    // About 1 KB/s of MP4 overhead (docs/PLAN.md section 5.6).
    let predicted_bytes = (stream_bytes + seconds * 1000.0).round() as u64;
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

/// Cut points of a keyframe copy ("Save copy"): the start moves down and the
/// end moves up to whole seconds, and the end stays inside the clip.
pub fn snap_to_seconds(start_ms: u32, end_ms: u32, duration_ms: u32) -> (u32, u32) {
    let start = start_ms / 1000 * 1000;
    let end = end_ms.div_ceil(1000).saturating_mul(1000).min(duration_ms);
    (start, end)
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

#[cfg(test)]
mod tests {
    use fn8_types::budget::DEFAULT_AUDIO_BITRATE;

    use super::*;

    fn request(target: ExportTarget, source_bytes: u64, end_ms: u32) -> ExportPredictionRequest {
        ExportPredictionRequest {
            source_width: 1920,
            source_height: 1080,
            source_fps: 60,
            source_bytes,
            source_duration_ms: 60_000,
            start_ms: 0,
            end_ms,
            target,
            audio_bitrate: DEFAULT_AUDIO_BITRATE,
        }
    }

    #[test]
    fn fit_targets_never_exceed_their_limit() {
        let targets = [
            ExportTarget::Fit20Mb,
            ExportTarget::Fit50Mb,
            ExportTarget::Custom {
                limit_bytes: 8_000_000,
            },
        ];
        for target in targets {
            for end_ms in [1_500, 5_000, 15_000, 30_000, 45_500, 60_000] {
                let p = predict_export_budget(&request(target, 400_000_000, end_ms)).unwrap();
                let limit = target.limit_bytes().unwrap();
                assert!(
                    p.predicted_bytes <= limit,
                    "{target:?} {end_ms} ms: {} B",
                    p.predicted_bytes
                );
                assert!(p.fits_limit);
            }
        }
    }

    #[test]
    fn fit_uses_the_plan_output_formats() {
        let p =
            predict_export_budget(&request(ExportTarget::Fit20Mb, 400_000_000, 30_000)).unwrap();
        assert_eq!(
            (p.output.width, p.output.height, p.output.fps),
            (1600, 900, 60)
        );
        let p =
            predict_export_budget(&request(ExportTarget::Fit50Mb, 400_000_000, 30_000)).unwrap();
        assert_eq!(
            (p.output.width, p.output.height, p.output.fps),
            (1920, 1080, 60)
        );
    }

    #[test]
    fn fit_never_makes_a_larger_file_than_the_source_part() {
        // 14 MB for 60 s: Fit 50 MB of 30 s must stay near 7 MB, at source size.
        let p = predict_export_budget(&request(ExportTarget::Fit50Mb, 14_000_000, 30_000)).unwrap();
        assert!(p.predicted_bytes <= 7_100_000, "{} B", p.predicted_bytes);
        assert_eq!((p.output.width, p.output.height), (1920, 1080));
    }

    #[test]
    fn original_scales_with_the_trim() {
        let p =
            predict_export_budget(&request(ExportTarget::Original, 40_000_000, 15_000)).unwrap();
        assert_eq!(p.predicted_bytes, 10_000_000);
        assert!(p.keyframe_copy_only && p.fits_limit);
    }

    #[test]
    fn too_small_limit_reports_no_video() {
        let p = predict_export_budget(&request(
            ExportTarget::Custom {
                limit_bytes: 100_000,
            },
            40_000_000,
            60_000,
        ))
        .unwrap();
        assert_eq!(p.video_bitrate, None);
        assert!(!p.fits_limit);
    }

    #[test]
    fn invalid_trims_are_errors() {
        let mut r = request(ExportTarget::Original, 1, 10_000);
        r.start_ms = 10_000;
        assert!(predict_export_budget(&r).is_err());
        r.start_ms = 0;
        r.end_ms = 60_001;
        assert!(predict_export_budget(&r).is_err());
        let zero = request(ExportTarget::Custom { limit_bytes: 0 }, 1, 10_000);
        assert!(predict_export_budget(&zero).is_err());
    }

    #[test]
    fn snap_moves_cuts_outward_to_whole_seconds() {
        assert_eq!(snap_to_seconds(1_400, 9_200, 30_000), (1_000, 10_000));
        assert_eq!(snap_to_seconds(2_000, 29_500, 29_700), (2_000, 29_700));
    }

    #[test]
    fn export_target_wire_names() {
        let names: Vec<String> = [
            ExportTarget::Original,
            ExportTarget::Fit20Mb,
            ExportTarget::Fit50Mb,
        ]
        .iter()
        .map(|t| serde_json::to_string(t).unwrap())
        .collect();
        assert_eq!(
            names,
            [
                r#"{"kind":"original"}"#,
                r#"{"kind":"fit_20mb"}"#,
                r#"{"kind":"fit_50mb"}"#
            ]
        );
    }
}
