//! Request and response data types shared between the Rust backend and Svelte UI.

use std::path::PathBuf;

use fn8_export::{ExportMode, Segment, SourceInfo, plan_source};
use fn8_types::budget::{
    DISCORD_FREE_LIMIT_BYTES, DISCORD_NITRO_BASIC_LIMIT_BYTES, Encoding, NO_AV1_MARK, OutputFormat,
};
use fn8_types::clip::ClipMeta;
use fn8_types::config::EncodeProfile;
use fn8_types::edit::{ClipEdits, Speed};
use fn8_types::ipc::Status;
use serde::{Deserialize, Serialize};

use crate::error::BackendError;

/// Sort order of the clip list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClipSort {
    /// Newest clip first. The order when the window opens.
    #[default]
    Newest,
    /// Oldest clip first.
    Oldest,
    /// Largest file first.
    Largest,
    /// Smallest file first.
    Smallest,
}

/// Filter applied when listing clips in the library.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClipFilter {
    /// Optional exact game name filter (case-insensitive).
    pub game: Option<String>,
    /// When true, return only clips marked as favorites.
    pub favorites_only: bool,
    /// Optional substring query matched against title, file name, and game.
    /// Not case-sensitive.
    pub query: Option<String>,
    /// Order of the result.
    pub sort: ClipSort,
}

impl ClipFilter {
    /// Keep the clips that match this filter, in the order of [`ClipFilter::sort`].
    ///
    /// Ties keep a stable order: the newer clip first, then the path.
    pub fn apply(&self, clips: Vec<ClipMeta>) -> Vec<ClipMeta> {
        let normalize = |value: &Option<String>| {
            value
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_lowercase)
        };
        let game = normalize(&self.game);
        let query = normalize(&self.query);
        let mut clips: Vec<ClipMeta> = clips
            .into_iter()
            .filter(|clip| !self.favorites_only || clip.favorite)
            .filter(|clip| game.as_ref().is_none_or(|g| clip.game.to_lowercase() == *g))
            .filter(|clip| {
                let Some(query) = &query else { return true };
                let file = clip
                    .path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_lowercase())
                    .unwrap_or_default();
                clip.game.to_lowercase().contains(query)
                    || file.contains(query)
                    || clip
                        .title
                        .as_deref()
                        .is_some_and(|t| t.to_lowercase().contains(query))
            })
            .collect();
        let newest_first = |a: &ClipMeta, b: &ClipMeta| {
            b.created_unix_ms
                .cmp(&a.created_unix_ms)
                .then_with(|| b.path.cmp(&a.path))
        };
        match self.sort {
            ClipSort::Newest => clips.sort_by(newest_first),
            ClipSort::Oldest => clips.sort_by(|a, b| newest_first(b, a)),
            ClipSort::Largest => {
                clips.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| newest_first(a, b)))
            }
            ClipSort::Smallest => {
                clips.sort_by(|a, b| a.bytes.cmp(&b.bytes).then_with(|| newest_first(a, b)))
            }
        }
        clips
    }
}

/// Something that happened in the recorder. The UI receives it as the
/// Tauri event [`UI_EVENT`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum UiEvent {
    /// The recorder status changed. `None`: the recorder is not running.
    Status {
        /// The new status, or `None` when the pipe closed.
        status: Option<Status>,
    },
    /// The recorder saved a clip and added it to the library.
    ClipSaved {
        /// The new clip file.
        path: PathBuf,
        /// Its size in bytes.
        bytes: u64,
    },
    /// The recorder reported an error.
    RecorderError {
        /// The error text of the recorder.
        message: String,
    },
    /// Progress of the running export.
    ExportProgress {
        /// Encoded length of the selection in milliseconds.
        done_ms: u32,
        /// Length of the selection in milliseconds.
        total_ms: u32,
    },
}

/// Name of the Tauri event that carries a [`UiEvent`].
pub const UI_EVENT: &str = "fn8://event";

/// Facts about the app for the Settings screen.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppInfo {
    /// The installed version from `version.json` next to `fn8-ui.exe`, else the version of
    /// `fn8-ui` (a development build), for example `0.1.412`.
    pub version: String,
    /// The short git commit from `version.json`, or `None` for a development build.
    pub sha: Option<String>,
    /// The config file, or `None` when the backend has no file.
    pub config_path: Option<PathBuf>,
}

/// A complete package in the local update folder that is newer than the installed
/// version: the `update` of `fn8-update --check`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateInfo {
    /// The version, for example `0.1.413`.
    pub version: String,
    /// The short git commit.
    pub sha: String,
    /// The build time in UTC, `YYYY-MM-DDTHH:MM:SSZ`.
    pub built_at: String,
    /// The subjects of the merge commits since the previous package.
    pub notes: Vec<String>,
    /// The package folder.
    pub package: PathBuf,
}

/// A program that runs now, for the Always and Never lists.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunningProgram {
    /// Executable file name, for example `cs2.exe`.
    pub exe: String,
    /// True when the program has a visible top-level window.
    pub window: bool,
}

/// An active microphone (capture endpoint), for the `Mic device` setting.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InputDevice {
    /// Endpoint ID, the value of `audio.microphone_device`.
    pub id: String,
    /// Full Windows name, for example `Sonar - Microphone (SteelSeries Sonar Virtual Audio
    /// Device)`.
    pub name: String,
    /// True for the Windows default input device.
    pub is_default: bool,
}

impl From<fn8_audio::InputDevice> for InputDevice {
    fn from(device: fn8_audio::InputDevice) -> Self {
        let fn8_audio::InputDevice {
            id,
            name,
            is_default,
        } = device;
        InputDevice {
            id,
            name,
            is_default,
        }
    }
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
    /// Fit inside a user-specified decimal byte limit, with an optional
    /// highest picture height and frame rate.
    Custom {
        /// Target file size limit in bytes (1 MB = 1,000,000 bytes).
        limit_bytes: u64,
        /// Highest output height in pixels. `None`: the source height.
        #[serde(default)]
        max_height: Option<u32>,
        /// Highest output frame rate. `None`: the source frame rate.
        #[serde(default)]
        max_fps: Option<u32>,
    },
}

impl ExportTarget {
    /// Return the byte limit for this target, or `None` for [`ExportTarget::Original`].
    pub const fn limit_bytes(self) -> Option<u64> {
        match self {
            ExportTarget::Original => None,
            ExportTarget::Fit20Mb => Some(DISCORD_FREE_LIMIT_BYTES),
            ExportTarget::Fit50Mb => Some(DISCORD_NITRO_BASIC_LIMIT_BYTES),
            ExportTarget::Custom { limit_bytes, .. } => Some(limit_bytes),
        }
    }

    /// The target of the export engine.
    pub const fn to_export(self) -> fn8_export::ExportTarget {
        match self {
            ExportTarget::Original => fn8_export::ExportTarget::Original,
            ExportTarget::Fit20Mb => fn8_export::ExportTarget::Fit {
                limit_bytes: DISCORD_FREE_LIMIT_BYTES,
                max_height: None,
                max_fps: None,
            },
            ExportTarget::Fit50Mb => fn8_export::ExportTarget::Fit {
                limit_bytes: DISCORD_NITRO_BASIC_LIMIT_BYTES,
                max_height: None,
                max_fps: None,
            },
            ExportTarget::Custom {
                limit_bytes,
                max_height,
                max_fps,
            } => fn8_export::ExportTarget::Fit {
                limit_bytes,
                max_height,
                max_fps,
            },
        }
    }
}

/// Parameters required to predict output format and file size before exporting.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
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
    /// Kept ranges of the source at 1x, in order. One segment is a plain trim; several are
    /// cuts. Ignored when [`ExportPredictionRequest::edits`] is set.
    pub segments: Vec<Segment>,
    /// The edits of the editor (cuts, speed, crop, Smooth). When set, they replace
    /// [`ExportPredictionRequest::segments`].
    #[serde(default)]
    pub edits: Option<ClipEdits>,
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

/// Request to export a clip with its edits.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExportRequest {
    /// Path to the source clip.
    pub clip_path: PathBuf,
    /// The edits of the editor. Until the export engine applies every edit (WP-X2), the export
    /// keeps [`ClipEdits::kept_segments`] at 1x ([`edit_segments`]).
    pub edits: ClipEdits,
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

/// The decoded sound of one track of the tracks file, for the player of the editor
/// ([`crate::Backend::decode_track`]).
#[derive(Clone, Debug, PartialEq)]
pub struct TrackAudio {
    /// Samples per second.
    pub sample_rate: u32,
    /// The channels of the samples: 1 or 2.
    pub channels: u16,
    /// The clip time of the first sample in milliseconds (the time after the first video
    /// frame).
    pub start_ms: f64,
    /// The loudness gain in dB that the saved mix has (`fn8_gain_db`): the player applies it
    /// before the volume of the lane.
    pub gain_db: f64,
    /// Interleaved samples with [`TrackAudio::channels`] channels, full level 1.0.
    pub samples: Vec<f32>,
}

impl TrackAudio {
    /// The size of the header of [`TrackAudio::to_bytes`].
    pub const HEADER_BYTES: usize = 24;

    /// The binary answer of the command `decode_track`, little endian: the sample rate (u32),
    /// the channels (u32), the start in ms (f64), the gain in dB (f64), then the samples
    /// (f32). `ui/src/lib/audio.ts` reads it. JSON would be about 4 times larger.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(Self::HEADER_BYTES + self.samples.len() * 4);
        bytes.extend_from_slice(&self.sample_rate.to_le_bytes());
        bytes.extend_from_slice(&u32::from(self.channels).to_le_bytes());
        bytes.extend_from_slice(&self.start_ms.to_le_bytes());
        bytes.extend_from_slice(&self.gain_db.to_le_bytes());
        for sample in &self.samples {
            bytes.extend_from_slice(&sample.to_le_bytes());
        }
        bytes
    }
}

/// The kept ranges of `edits` ([`ClipEdits::kept_segments`]) as export segments, at 1x.
pub fn edit_segments(edits: &ClipEdits) -> Vec<Segment> {
    edits
        .kept_segments()
        .iter()
        .map(|s| Segment {
            start_ms: s.start_ms,
            end_ms: s.end_ms,
        })
        .collect()
}

/// The width of the 9:16 crop of a `width` x `height` picture (`design/v2/spec.md` section
/// 6.11 rule 5): 9/16 of the height, an even number, never wider than the picture.
pub fn crop_9x16_width(width: u32, height: u32) -> u32 {
    let even = ((f64::from(height) * 9.0 / 16.0 / 2.0).round() * 2.0).max(2.0) as u32;
    even.min(width)
}

/// The source and the kept ranges that the size rules get for `req`.
///
/// Without edits: the source and `req.segments`. With edits, until `fn8_export::plan_source`
/// takes the edits (WP-X2): the kept parts at 1x stay ranges of the source; with a part at
/// another speed, the ranges become one range of the export length
/// ([`ClipEdits::output_ms`]) of a source with the same bitrate (longer when the export is
/// longer than the clip); the 9:16 crop gives a source of the crop width with the same bits
/// per pixel.
fn planned_source(
    req: &ExportPredictionRequest,
) -> Result<(SourceInfo, Vec<Segment>), BackendError> {
    let mut source = SourceInfo {
        width: req.source_width,
        height: req.source_height,
        fps: req.source_fps,
        duration_ms: req.source_duration_ms,
        bytes: req.source_bytes,
        audio_bitrate: req.audio_bitrate,
        keyframes_ms: Vec::new(),
    };
    let Some(edits) = &req.edits else {
        return Ok((source, req.segments.clone()));
    };
    edits
        .validate(req.source_duration_ms)
        .map_err(|err| BackendError::InvalidInput(err.to_string()))?;
    let width = if edits.crop_9x16.is_some() {
        crop_9x16_width(req.source_width, req.source_height)
    } else {
        req.source_width
    };
    let at_normal_speed = edits
        .kept_segments()
        .iter()
        .all(|s| s.speed == Speed::Normal);
    let (duration_ms, segments) = if at_normal_speed {
        (req.source_duration_ms, edit_segments(edits))
    } else {
        let output_ms = edits.output_ms();
        let segment = Segment {
            start_ms: 0,
            end_ms: output_ms,
        };
        (req.source_duration_ms.max(output_ms), vec![segment])
    };
    let scale = (f64::from(duration_ms) / f64::from(req.source_duration_ms))
        * (f64::from(width) / f64::from(req.source_width));
    source.bytes = (req.source_bytes as f64 * scale).round() as u64;
    source.width = width;
    source.duration_ms = duration_ms;
    Ok((source, segments))
}

/// Compute the predicted export size and output format of a re-encode with `encoding` and
/// the rules of the export engine ([`fn8_export::plan_source`]), so the prediction and the
/// export agree. With edits, the planned source of the edits (see `planned_source`) is the
/// input of the rules, so the predicted length is [`ClipEdits::output_ms`].
///
/// A size target never raises the bitrate above the source bitrate, so
/// "Fit 50 MB" on a 14 MB clip does not make a larger file. For the size of a keyframe
/// copy, send the snapped segments ([`fn8_export::snap_segments`]) with
/// [`ExportTarget::Original`].
pub fn predict_export_budget(
    req: &ExportPredictionRequest,
    encoding: Encoding,
) -> Result<ExportPrediction, BackendError> {
    let (source, segments) = planned_source(req)?;
    let plan = plan_source(
        &source,
        &segments,
        req.target.to_export(),
        ExportMode::Reencode,
        encoding,
    )
    .map_err(|err| BackendError::InvalidInput(err.to_string()))?;
    Ok(ExportPrediction {
        target: req.target,
        duration_ms: plan.kept_ms,
        limit_bytes: plan.limit_bytes,
        predicted_bytes: plan.predicted_bytes,
        video_bitrate: plan.video_bitrate,
        audio_bitrate: plan.audio_bitrate,
        output: OutputFormat {
            width: plan.width,
            height: plan.height,
            fps: plan.fps,
            below_quality_floor: plan.below_quality_floor,
        },
        fits_limit: plan.fits_limit,
        keyframe_copy_only: req.target == ExportTarget::Original,
    })
}

/// The encoding of `profile` for the recorder that sent `status`: H.264 when its encoder line
/// has [`NO_AV1_MARK`] (the GPU has no AV1 encoder), else the codec of the profile.
pub fn profile_encoding(profile: EncodeProfile, status: Option<&Status>) -> Encoding {
    let av1 = !status.is_some_and(|s| s.encoder.contains(NO_AV1_MARK));
    profile.encoding(av1)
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
    use fn8_types::budget::{DEFAULT_AUDIO_BITRATE, OutputOrder};
    use fn8_types::media::VideoCodec;

    use super::*;

    /// [`predict_export_budget`] with the `Classic` profile (H.264).
    fn predict(req: &ExportPredictionRequest) -> Result<ExportPrediction, BackendError> {
        predict_export_budget(req, EncodeProfile::Classic.encoding(true))
    }

    fn request(target: ExportTarget, source_bytes: u64, end_ms: u32) -> ExportPredictionRequest {
        ExportPredictionRequest {
            source_width: 1920,
            source_height: 1080,
            source_fps: 60,
            source_bytes,
            source_duration_ms: 60_000,
            segments: vec![Segment {
                start_ms: 0,
                end_ms,
            }],
            target,
            edits: None,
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
                max_height: None,
                max_fps: None,
            },
        ];
        for target in targets {
            for end_ms in [1_500, 5_000, 15_000, 30_000, 45_500, 60_000] {
                let p = predict(&request(target, 400_000_000, end_ms)).unwrap();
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
        let p = predict(&request(ExportTarget::Fit20Mb, 400_000_000, 30_000)).unwrap();
        assert_eq!(
            (p.output.width, p.output.height, p.output.fps),
            (1600, 900, 60)
        );
        let p = predict(&request(ExportTarget::Fit50Mb, 400_000_000, 30_000)).unwrap();
        assert_eq!(
            (p.output.width, p.output.height, p.output.fps),
            (1920, 1080, 60)
        );
    }

    #[test]
    fn fit_follows_the_profile_and_the_reported_encoder() {
        let req = request(ExportTarget::Fit20Mb, 400_000_000, 30_000);
        let format = |encoding| {
            let p = predict_export_budget(&req, encoding).unwrap();
            (p.output.width, p.output.height, p.output.fps)
        };
        assert_eq!(
            format(EncodeProfile::Fluid.encoding(true)),
            (1920, 1080, 60)
        );
        assert_eq!(
            format(EncodeProfile::Classic.encoding(true)),
            (1600, 900, 60)
        );

        let status = |encoder: &str| Status {
            encoder: encoder.into(),
            ..Status::default()
        };
        let av1 = status("av1_nvenc 1920x1080 60 fps 4.94 Mbps");
        let no_av1 = status("h264_nvenc (no AV1) 1600x900 60 fps 4.94 Mbps");
        assert_eq!(
            profile_encoding(EncodeProfile::Sharp, Some(&av1)),
            Encoding {
                codec: VideoCodec::Av1,
                order: OutputOrder::SizeFirst
            }
        );
        assert_eq!(
            profile_encoding(EncodeProfile::Sharp, Some(&no_av1)),
            Encoding {
                codec: VideoCodec::H264,
                order: OutputOrder::SizeFirst
            }
        );
        assert_eq!(
            profile_encoding(EncodeProfile::Fluid, None).codec,
            VideoCodec::Av1
        );
    }

    #[test]
    fn fit_never_makes_a_larger_file_than_the_source_part() {
        // 14 MB for 60 s: Fit 50 MB of 30 s must stay near 7 MB, at source size.
        let p = predict(&request(ExportTarget::Fit50Mb, 14_000_000, 30_000)).unwrap();
        assert!(p.predicted_bytes <= 7_100_000, "{} B", p.predicted_bytes);
        assert_eq!((p.output.width, p.output.height), (1920, 1080));
    }

    #[test]
    fn custom_caps_height_and_frame_rate() {
        let target = ExportTarget::Custom {
            limit_bytes: 50_000_000,
            max_height: Some(720),
            max_fps: Some(30),
        };
        let p = predict(&request(target, 400_000_000, 30_000)).unwrap();
        assert_eq!(
            (p.output.width, p.output.height, p.output.fps),
            (1280, 720, 30)
        );
        assert!(p.predicted_bytes <= 50_000_000);
    }

    #[test]
    fn original_scales_with_the_trim() {
        let p = predict(&request(ExportTarget::Original, 40_000_000, 15_000)).unwrap();
        assert_eq!(p.predicted_bytes, 10_000_000);
        assert!(p.keyframe_copy_only && p.fits_limit);
    }

    #[test]
    fn too_small_limit_reports_no_video() {
        let p = predict(&request(
            ExportTarget::Custom {
                limit_bytes: 100_000,
                max_height: None,
                max_fps: None,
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
        r.segments[0].start_ms = 10_000;
        assert!(predict(&r).is_err());
        r.segments[0].start_ms = 0;
        r.segments[0].end_ms = 60_001;
        assert!(predict(&r).is_err());
        r.segments.clear();
        assert!(predict(&r).is_err());
        let zero = request(
            ExportTarget::Custom {
                limit_bytes: 0,
                max_height: None,
                max_fps: None,
            },
            1,
            10_000,
        );
        assert!(predict(&zero).is_err());
    }

    #[test]
    fn cuts_predict_only_the_kept_parts() {
        let mut r = request(ExportTarget::Fit20Mb, 400_000_000, 60_000);
        r.segments = vec![
            Segment {
                start_ms: 0,
                end_ms: 10_000,
            },
            Segment {
                start_ms: 40_000,
                end_ms: 60_000,
            },
        ];
        let cuts = predict(&r).unwrap();
        let trim = predict(&request(ExportTarget::Fit20Mb, 400_000_000, 30_000)).unwrap();
        assert_eq!(cuts.duration_ms, 30_000);
        assert_eq!(cuts.predicted_bytes, trim.predicted_bytes);
        assert_eq!(cuts.output, trim.output);
    }

    /// Edits of a 60 s clip: `parts` as (end in s, removed, speed), from 0.
    fn edited(parts: &[(u32, bool, Speed)]) -> ClipEdits {
        let mut edits = ClipEdits::new(60_000);
        let mut start_ms = 0;
        edits.parts = parts
            .iter()
            .map(|&(end_s, removed, speed)| {
                let part = fn8_types::edit::Part {
                    start_ms,
                    end_ms: end_s * 1000,
                    removed,
                    speed,
                };
                start_ms = part.end_ms;
                part
            })
            .collect();
        edits
    }

    #[test]
    fn edits_at_1x_predict_like_their_kept_segments() {
        let edits = edited(&[
            (10, false, Speed::Normal),
            (40, true, Speed::Normal),
            (60, false, Speed::Normal),
        ]);
        for target in [ExportTarget::Original, ExportTarget::Fit20Mb] {
            let mut by_segments = request(target, 400_000_000, 60_000);
            by_segments.segments = edit_segments(&edits);
            let by_edits = ExportPredictionRequest {
                segments: Vec::new(),
                edits: Some(edits.clone()),
                ..by_segments.clone()
            };
            assert_eq!(predict(&by_edits).unwrap(), predict(&by_segments).unwrap());
            assert_eq!(predict(&by_edits).unwrap().duration_ms, 30_000);
        }
    }

    #[test]
    fn speed_changes_the_predicted_length_and_size() {
        let with = |edits: ClipEdits, target| {
            predict(&ExportPredictionRequest {
                edits: Some(edits),
                ..request(target, 60_000_000, 60_000)
            })
            .unwrap()
        };
        // 20 s at 1x + 20 s at 0.5x + 20 s removed: 20 + 40 s.
        let slow = edited(&[
            (20, false, Speed::Normal),
            (40, false, Speed::Half),
            (60, true, Speed::Normal),
        ]);
        let p = with(slow.clone(), ExportTarget::Original);
        assert_eq!(p.duration_ms, 60_000);
        assert_eq!(p.predicted_bytes, 60_000_000);
        let fast = edited(&[(40, false, Speed::Double), (60, true, Speed::Normal)]);
        let p = with(fast, ExportTarget::Original);
        assert_eq!(p.duration_ms, 20_000);
        assert_eq!(p.predicted_bytes, 20_000_000);
        // Longer than the clip: 30 s at 0.5x + 30 s at 1x = 90 s, at the same bitrate.
        let longer = edited(&[(30, false, Speed::Half), (60, false, Speed::Normal)]);
        let p = with(longer.clone(), ExportTarget::Original);
        assert_eq!(p.duration_ms, 90_000);
        assert_eq!(p.predicted_bytes, 90_000_000);
        let fit = with(longer, ExportTarget::Fit20Mb);
        assert_eq!(fit.duration_ms, 90_000);
        assert!(fit.predicted_bytes <= 20_000_000 && fit.fits_limit);
    }

    #[test]
    fn the_crop_predicts_the_crop_width_with_the_same_bits_per_pixel() {
        assert_eq!(crop_9x16_width(1600, 900), 506);
        assert_eq!(crop_9x16_width(1920, 1080), 608);
        assert_eq!(crop_9x16_width(400, 900), 400);
        let mut edits = ClipEdits::new(60_000);
        edits.crop_9x16 = Some(0.5);
        let p = predict(&ExportPredictionRequest {
            edits: Some(edits),
            ..request(ExportTarget::Original, 48_000_000, 60_000)
        })
        .unwrap();
        assert_eq!((p.output.width, p.output.height), (608, 1080));
        assert_eq!(p.predicted_bytes, 15_200_000);
    }

    #[test]
    fn invalid_edits_are_invalid_input() {
        let all_removed = edited(&[(60, true, Speed::Normal)]);
        let req = ExportPredictionRequest {
            edits: Some(all_removed),
            ..request(ExportTarget::Fit20Mb, 1, 60_000)
        };
        assert!(matches!(predict(&req), Err(BackendError::InvalidInput(_))));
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
