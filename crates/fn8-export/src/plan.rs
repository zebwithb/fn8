//! The size rules: edit checks, keyframe snapping, crop, output format, predicted size and
//! export time. No file access, so `fn8-ui` predicts with the same code.

use fn8_types::budget::{
    Encoding, OutputFormat, OutputRule, Resolution, capped_bitrate, pick_output, video_bitrate,
};
use fn8_types::config::{EncoderSpeed, NORMAL_MAX_LIMIT_BYTES};
use fn8_types::edit::{ClipEdits, KeptSegment, Speed};
use fn8_types::media::VideoCodec;

use crate::smooth::CHUNK_FRAMES;
use crate::{ExportError, ExportMode, ExportPlan, ExportSettings, ExportTarget, SourceInfo};

/// About 1 KB/s of MP4 overhead (`docs/PLAN.md` section 5.6).
const MP4_OVERHEAD_BYTES_PER_SECOND: f64 = 1000.0;

/// Part of the overshoot that a size retry removes in addition to the overshoot itself.
const RETRY_EXTRA: f64 = 0.03;

/// A retry never lowers the bitrate below this part of the previous bitrate.
const RETRY_MIN_FACTOR: f64 = 0.1;

/// The average bitrate of an AAC track varies around its nominal bitrate. A lower audio
/// bitrate in the settings re-encodes the sound only when it is below this part of the
/// source bitrate.
const AUDIO_KEEP_FACTOR: f64 = 0.9;

/// The constant quality estimate ([`quality_bitrate`]): bits per pixel at quality 80, and the
/// quality points that double the bitrate (6 quantizer steps, 0.35 steps per point).
const QUALITY_BPP_AT_80: f64 = 0.1;
const QUALITY_POINTS_PER_DOUBLE: f64 = 6.0 / 0.35;

/// Export time model, measured on the owner's PC (RTX 4070, Ryzen 7 5800X3D) with the
/// reference exports of `docs/research/export-speed.md`: a fixed start, then the larger of
/// the decode (decode thread) and the encode with the text items (encode thread), then
/// Smooth.
const START_MS: f64 = 300.0;
/// Milliseconds per million decoded source pixels (NVDEC: 2.95 s for 30 s of H.264 1440p60,
/// 1.95 s for AV1).
const fn decode_ms_per_mpixel(codec: Option<VideoCodec>) -> f64 {
    match codec {
        Some(VideoCodec::Av1) => 0.3,
        Some(VideoCodec::H264) | None => 0.45,
    }
}
/// Milliseconds per million output pixels of a frame with text (download, blend, upload).
const TEXT_MS_PER_MPIXEL: f64 = 1.7;
/// Milliseconds per million output pixels of a Smooth frame (frame files, RIFE, blend).
const SMOOTH_MS_PER_MPIXEL: f64 = 78.0;
/// Milliseconds to start the RIFE helper for one chunk of frames.
const SMOOTH_START_MS: f64 = 1700.0;
/// Milliseconds of a keyframe copy per second of kept clip.
const COPY_MS_PER_SECOND: f64 = 10.0;

/// Milliseconds per million encoded output pixels with the preset of `speed`.
const fn encode_ms_per_mpixel(codec: VideoCodec, speed: EncoderSpeed) -> f64 {
    match (codec, speed) {
        (VideoCodec::H264, EncoderSpeed::Fast) => 0.5,
        (VideoCodec::H264, EncoderSpeed::Balanced) => 0.7,
        (VideoCodec::H264, EncoderSpeed::Slow) => 1.5,
        (VideoCodec::Av1, EncoderSpeed::Fast) => 0.45,
        (VideoCodec::Av1, EncoderSpeed::Balanced) => 0.62,
        (VideoCodec::Av1, EncoderSpeed::Slow) => 1.35,
    }
}

fn invalid<T>(text: &str) -> Result<T, ExportError> {
    Err(ExportError::InvalidJob(text.into()))
}

/// Summed length of `segments` in source milliseconds.
pub fn kept_ms(segments: &[KeptSegment]) -> u32 {
    segments.iter().map(|s| s.end_ms - s.start_ms).sum()
}

/// One keyframe each whole second of a clip of `duration_ms`: the 1 s GOP of fn8 clips.
pub fn whole_second_keyframes(duration_ms: u32) -> Vec<u32> {
    (0..duration_ms).step_by(1000).collect()
}

/// Cut points of a keyframe copy. Each start moves back to the keyframe at or before it.
/// Each end moves up to the next keyframe at or after it, or to the clip end. Ranges that
/// then touch or overlap become one range. The result has the speed 1x.
///
/// `keyframes_ms` is ascending. Empty: [`whole_second_keyframes`].
pub fn snap_segments(
    segments: &[KeptSegment],
    keyframes_ms: &[u32],
    duration_ms: u32,
) -> Vec<KeptSegment> {
    let default_keyframes;
    let keyframes = if keyframes_ms.is_empty() {
        default_keyframes = whole_second_keyframes(duration_ms);
        &default_keyframes
    } else {
        keyframes_ms
    };
    let mut snapped: Vec<KeptSegment> = Vec::with_capacity(segments.len());
    for segment in segments {
        let below = keyframes.partition_point(|&k| k <= segment.start_ms);
        let start = if below == 0 { 0 } else { keyframes[below - 1] };
        let above = keyframes.partition_point(|&k| k < segment.end_ms);
        let end = keyframes
            .get(above)
            .copied()
            .unwrap_or(duration_ms)
            .min(duration_ms);
        match snapped.last_mut() {
            Some(last) if start <= last.end_ms => last.end_ms = last.end_ms.max(end),
            _ => snapped.push(KeptSegment {
                start_ms: start,
                end_ms: end,
                speed: Speed::Normal,
            }),
        }
    }
    snapped
}

/// The columns of the source that a 9:16 crop keeps (`design/v2/spec.md` section 6.11).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CropArea {
    /// The first kept column (even).
    pub x: u32,
    /// The kept width (even): 9/16 of the height, or the source width if that is smaller.
    pub width: u32,
}

/// The 9:16 crop of a `width` x `height` picture at `position` (the left edge as a part of
/// the free width: 0.0 left, 0.5 center, 1.0 right). Full height, width 9/16 of the height
/// rounded to an even number, never wider than the source (no scale up).
pub fn crop_area(width: u32, height: u32, position: f64) -> CropArea {
    let even = |value: f64| ((value / 2.0).round() as u32 * 2).max(2);
    let crop_width = even(f64::from(height) * 9.0 / 16.0).min(width & !1).max(2);
    let free = width.saturating_sub(crop_width);
    let x = even(position.clamp(0.0, 1.0) * f64::from(free)).min(free & !1);
    let x = if position <= 0.0 { 0 } else { x };
    CropArea {
        x,
        width: crop_width,
    }
}

/// The source format that `target` permits: a [`ExportTarget::Fit`] can lower the height
/// (same aspect ratio, even width) and the frame rate.
fn capped_source(target: ExportTarget, width: u32, height: u32, fps: u32) -> (u32, u32, u32) {
    let ExportTarget::Fit {
        max_height,
        max_fps,
        ..
    } = target
    else {
        return (width, height, fps);
    };
    let fps = max_fps.map_or(fps, |max| fps.min(max.max(1)));
    match max_height {
        Some(max) if max > 0 && max < height => {
            let exact = f64::from(width) * f64::from(max) / f64::from(height);
            let even = ((exact / 2.0).round() * 2.0).max(2.0) as u32;
            (even, max, fps)
        }
        _ => (width, height, fps),
    }
}

/// The audio bitrate of an export of a source track of `source_bps` with `wanted` in the
/// settings: never above the source, and lower only when `wanted` is clearly lower
/// ([`AUDIO_KEEP_FACTOR`]). `0` without audio.
pub(crate) fn audio_bitrate(source_bps: u32, wanted: u32) -> u32 {
    if source_bps == 0 || f64::from(wanted) >= f64::from(source_bps) * AUDIO_KEEP_FACTOR {
        source_bps
    } else {
        wanted.max(1)
    }
}

/// The bitrate that constant quality `quality` (1 to 100) gives at `output`, on average: the
/// estimate behind the predicted size of [`ExportTarget::Quality`].
pub(crate) fn quality_bitrate(quality: u8, output: &OutputFormat) -> u32 {
    let bpp =
        QUALITY_BPP_AT_80 * 2f64.powf((f64::from(quality) - 80.0) / QUALITY_POINTS_PER_DOUBLE);
    let bits = bpp * f64::from(output.width) * f64::from(output.height) * f64::from(output.fps);
    bits.round().clamp(1.0, f64::from(u32::MAX)) as u32
}

/// True if a re-encode job of `source` can copy the packets of the source instead: the edits
/// keep the whole clip as recorded, the source has the codec of `encoding`, the sound keeps
/// its bitrate, and the target allows the source as it is ([`ExportTarget::Original`], or a
/// [`ExportTarget::Fit`] that the source fits with its format and the rule of `settings`).
fn copies_source(
    source: &SourceInfo,
    edits: &ClipEdits,
    target: ExportTarget,
    encoding: Encoding,
    settings: &ExportSettings,
) -> bool {
    let whole = edits.is_cuts_only()
        && matches!(
            edits.kept_segments()[..],
            [KeptSegment { start_ms: 0, end_ms, .. }] if end_ms == source.duration_ms
        );
    if !whole
        || source.codec != Some(encoding.codec)
        || audio_bitrate(source.audio_bitrate, settings.audio_bitrate) != source.audio_bitrate
    {
        return false;
    }
    match target {
        ExportTarget::Original => true,
        ExportTarget::Fit {
            limit_bytes,
            max_height,
            max_fps,
        } => {
            source.bytes <= limit_bytes
                && max_height.is_none_or(|h| h >= source.height)
                && max_fps.is_none_or(|f| f >= source.fps)
                && settings
                    .rule
                    .resolution
                    .height()
                    .is_none_or(|h| h >= source.height)
                && settings.rule.max_fps >= source.fps
        }
        ExportTarget::Bitrate { .. } | ExportTarget::Quality { .. } => false,
    }
}

/// Estimated export time in milliseconds (see [`START_MS`]).
fn estimate_ms(
    source: &SourceInfo,
    edits: &ClipEdits,
    output: &OutputFormat,
    output_ms: u32,
    codec: VideoCodec,
    speed: EncoderSpeed,
) -> u32 {
    let mpixel = |w: u32, h: u32| f64::from(w) * f64::from(h) / 1e6;
    let decoded_frames =
        f64::from(kept_ms(&edits.kept_segments())) / 1000.0 * f64::from(source.fps);
    let out_frames = (u64::from(output_ms) * u64::from(output.fps)).div_ceil(1000) as f64;
    let out_mpixel = mpixel(output.width, output.height);
    let text_ms: u32 = edits
        .texts
        .iter()
        .map(|t| {
            edits
                .kept_segments()
                .iter()
                .map(|s| {
                    let start = t.start_ms.max(s.start_ms);
                    let end = t.end_ms.min(s.end_ms);
                    s.speed.output_ms(end.saturating_sub(start))
                })
                .sum::<u32>()
        })
        .sum();
    let text_frames = f64::from(text_ms) / 1000.0 * f64::from(output.fps);
    let decode =
        decoded_frames * mpixel(source.width, source.height) * decode_ms_per_mpixel(source.codec);
    let encode = out_frames * out_mpixel * encode_ms_per_mpixel(codec, speed)
        + text_frames * out_mpixel * TEXT_MS_PER_MPIXEL;
    let mut total = START_MS + decode.max(encode);
    if edits.smooth {
        let chunks: f64 = edits
            .kept_segments()
            .iter()
            .map(|s| {
                let frames = u64::from(s.speed.output_ms(s.end_ms - s.start_ms))
                    * u64::from(output.fps)
                    / 1000;
                frames.div_ceil(CHUNK_FRAMES as u64).max(1) as f64
            })
            .sum();
        total += out_frames * out_mpixel * SMOOTH_MS_PER_MPIXEL + chunks * SMOOTH_START_MS;
    }
    total.round().clamp(0.0, f64::from(u32::MAX)) as u32
}

/// The plan of an export of `source` with `edits`, `encoding` (the codec and the format order
/// of the re-encode) and `settings`, without a file.
///
/// Rules:
/// - The edits must pass `ClipEdits::validate` for the source length.
/// - A keyframe copy needs `ClipEdits::is_cuts_only` ([`ExportError::CopyNeedsReencode`]).
///   It uses [`snap_segments`], keeps the source format, and its size is the part of the
///   source size that its kept length is.
/// - A re-encode job copies the source instead when the source already fits it without a
///   change ([`ExportPlan::copies_source`]): no edits, the codec of `encoding`, the source
///   audio bitrate, and the source size and format allowed by the target and the rule.
/// - A re-encode lasts `ClipEdits::output_ms` (the speed of each part applies). A 9:16 crop
///   ([`crop_area`]) makes the picture narrower, and the source video bitrate that a target
///   may use shrinks with the kept part of the picture.
/// - The audio bitrate is the one of the source, or the lower one of `settings`.
/// - [`ExportTarget::Original`] keeps the source format (after the crop) and the source video
///   bitrate (for the kept part of the picture). It ignores the rule of `settings`.
/// - The other targets pick the format with `pick_output` and the rule of `settings`: its
///   highest frame rate, `Auto` or a fixed height (never scaled up), and its quality floor.
/// - A [`ExportTarget::Fit`] re-encode uses `fn8_types::budget::video_bitrate` for the export
///   length in whole seconds (rounded up), but never more than that source video bitrate.
///   With `Auto` and a source bitrate below the budget, it keeps the source format. Above
///   50 MB, the bitrate stops at `capped_bitrate` of the format.
/// - [`ExportTarget::Bitrate`] encodes its bitrate. [`ExportTarget::Quality`] keeps the
///   source size (or the fixed height) and predicts the size with [`quality_bitrate`].
pub fn plan_source(
    source: &SourceInfo,
    edits: &ClipEdits,
    target: ExportTarget,
    mode: ExportMode,
    encoding: Encoding,
    settings: &ExportSettings,
) -> Result<ExportPlan, ExportError> {
    plan_with(source, edits, target, mode, encoding, settings, true)
}

/// [`plan_source`]; with `allow_copy` false, a re-encode job never copies the source.
pub(crate) fn plan_with(
    source: &SourceInfo,
    edits: &ClipEdits,
    target: ExportTarget,
    mode: ExportMode,
    encoding: Encoding,
    settings: &ExportSettings,
    allow_copy: bool,
) -> Result<ExportPlan, ExportError> {
    if source.width == 0 || source.height == 0 || source.fps == 0 {
        return invalid("source dimensions and fps must be greater than zero");
    }
    if source.duration_ms == 0 {
        return invalid("source duration must be greater than zero");
    }
    edits
        .validate(source.duration_ms)
        .map_err(|err| ExportError::InvalidJob(err.to_string()))?;
    match target {
        ExportTarget::Fit { limit_bytes: 0, .. } => {
            return invalid("size limit must be greater than zero");
        }
        ExportTarget::Bitrate { video_bitrate: 0 } => {
            return invalid("video bitrate must be greater than zero");
        }
        ExportTarget::Quality { quality } if !(1..=100).contains(&quality) => {
            return invalid("quality must be 1 to 100");
        }
        _ => {}
    }
    if mode == ExportMode::KeyframeCopy && !edits.is_cuts_only() {
        return Err(ExportError::CopyNeedsReencode);
    }
    let limit = target.limit_bytes();
    let copy = mode == ExportMode::KeyframeCopy
        || (allow_copy && copies_source(source, edits, target, encoding, settings));

    let segments = if copy {
        snap_segments(
            &edits.kept_segments(),
            &source.keyframes_ms,
            source.duration_ms,
        )
    } else {
        edits.kept_segments()
    };
    let kept = kept_ms(&segments);
    let output_ms = if copy { kept } else { edits.output_ms() };
    let seconds = f64::from(output_ms) / 1000.0;
    let source_total_bps = source.bytes as f64 * 8.0 * 1000.0 / f64::from(source.duration_ms);
    let source_video_bps =
        (source_total_bps - f64::from(source.audio_bitrate)).clamp(0.0, f64::from(u32::MAX));
    let audio_bps = if copy {
        source.audio_bitrate
    } else {
        audio_bitrate(source.audio_bitrate, settings.audio_bitrate)
    };
    let plan = |output: OutputFormat, video: Option<u32>, predicted_bytes: u64| ExportPlan {
        segments: segments.clone(),
        copies_source: copy,
        kept_ms: kept,
        output_ms,
        width: output.width,
        height: output.height,
        fps: output.fps,
        below_quality_floor: output.below_quality_floor,
        video_bitrate: video,
        audio_bitrate: audio_bps,
        limit_bytes: limit,
        predicted_bytes,
        fits_limit: limit.is_none_or(|l| predicted_bytes <= l),
        estimated_ms: if copy {
            (START_MS + seconds * COPY_MS_PER_SECOND).round() as u32
        } else {
            estimate_ms(
                source,
                edits,
                &output,
                output_ms,
                encoding.codec,
                settings.speed,
            )
        },
    };

    if copy {
        let ratio = f64::from(kept) / f64::from(source.duration_ms);
        let predicted = (source.bytes as f64 * ratio).round().max(1.0) as u64;
        let output = OutputFormat {
            width: source.width,
            height: source.height,
            fps: source.fps,
            below_quality_floor: false,
        };
        return Ok(plan(output, Some(source_video_bps as u32), predicted));
    }

    let crop_width = edits.crop_9x16.map_or(source.width, |p| {
        crop_area(source.width, source.height, p).width
    });
    let source_video_bps =
        (source_video_bps * f64::from(crop_width) / f64::from(source.width)).round() as u32;
    let (width, height, fps) = capped_source(target, crop_width, source.height, source.fps);
    let rule = OutputRule {
        max_fps: fps.min(settings.rule.max_fps.max(1)),
        ..settings.rule
    };
    let source_output = OutputFormat {
        width,
        height,
        fps: rule.max_fps,
        below_quality_floor: false,
    };
    let predict = |video_bps: u32| {
        let stream_bytes = (f64::from(video_bps) + f64::from(audio_bps)) * seconds / 8.0;
        ((stream_bytes + seconds * MP4_OVERHEAD_BYTES_PER_SECOND).round() as u64).max(1)
    };

    match target {
        ExportTarget::Original => {
            let output = OutputFormat {
                fps,
                ..source_output
            };
            Ok(plan(
                output,
                Some(source_video_bps),
                predict(source_video_bps),
            ))
        }
        ExportTarget::Bitrate { video_bitrate } => {
            let output = pick_output(width, height, video_bitrate, rule, encoding);
            Ok(plan(output, Some(video_bitrate), predict(video_bitrate)))
        }
        ExportTarget::Quality { quality } => {
            let output = pick_output(width, height, u32::MAX, rule, encoding);
            let estimate = quality_bitrate(quality, &output);
            Ok(plan(output, Some(estimate), predict(estimate)))
        }
        ExportTarget::Fit { limit_bytes, .. } => {
            let Some(budget) = video_bitrate(limit_bytes, output_ms.div_ceil(1000), audio_bps)
            else {
                let predicted = (f64::from(audio_bps) * seconds / 8.0).round() as u64;
                return Ok(plan(
                    pick_output(width, height, 1, rule, encoding),
                    None,
                    predicted,
                ));
            };
            let video_bps = if source_video_bps > 0 {
                budget.min(source_video_bps)
            } else {
                budget
            };
            let output = if rule.resolution == Resolution::Auto && video_bps < budget {
                source_output
            } else {
                pick_output(width, height, video_bps, rule, encoding)
            };
            let video_bps = if limit_bytes > NORMAL_MAX_LIMIT_BYTES {
                capped_bitrate(video_bps, &output)
            } else {
                video_bps
            };
            Ok(plan(output, Some(video_bps), predict(video_bps)))
        }
    }
}

/// The video bitrate of the next size retry: `bitrate` lowered by the measured overshoot of
/// `bytes` over `limit_bytes`, plus 3%. Never below 10% of `bitrate`, never below 1.
pub fn retry_bitrate(bitrate: u32, bytes: u64, limit_bytes: u64) -> u32 {
    let overshoot = (bytes as f64 / limit_bytes.max(1) as f64 - 1.0).max(0.0);
    let factor = (1.0 - overshoot - RETRY_EXTRA).max(RETRY_MIN_FACTOR);
    ((f64::from(bitrate) * factor).round() as u32).max(1)
}

#[cfg(test)]
mod tests {
    use fn8_types::config::EncodeProfile;
    use fn8_types::edit::{Part, TextItem, TextSize, TrackMix};
    use fn8_types::tracks::TrackId;

    use super::*;

    /// [`plan_source`] with the `Classic` profile (H.264), the rules of `docs/PLAN.md` 5.6.
    fn classic(
        source: &SourceInfo,
        edits: &ClipEdits,
        target: ExportTarget,
        mode: ExportMode,
    ) -> Result<ExportPlan, ExportError> {
        plan_source(
            source,
            edits,
            target,
            mode,
            EncodeProfile::Classic.encoding(true),
            &ExportSettings::default(),
        )
    }

    /// [`plan_source`] of a re-encode with `profile` and `settings`.
    fn with(
        source: &SourceInfo,
        edits: &ClipEdits,
        target: ExportTarget,
        profile: EncodeProfile,
        settings: &ExportSettings,
    ) -> ExportPlan {
        plan_source(
            source,
            edits,
            target,
            ExportMode::Reencode,
            profile.encoding(true),
            settings,
        )
        .unwrap()
    }

    fn rule(resolution: Resolution, max_fps: u32) -> ExportSettings {
        ExportSettings {
            rule: OutputRule {
                max_fps,
                resolution,
                min_bits_per_pixel: None,
            },
            ..ExportSettings::default()
        }
    }

    fn source_1440p(bytes: u64, codec: Option<VideoCodec>) -> SourceInfo {
        SourceInfo {
            width: 2560,
            height: 1440,
            codec,
            ..source_1600x900(bytes, 30_000)
        }
    }

    fn seg(start_ms: u32, end_ms: u32) -> KeptSegment {
        KeptSegment {
            start_ms,
            end_ms,
            speed: Speed::Normal,
        }
    }

    /// Edits of a clip of `duration_ms` that keep `kept` (in order, with their speed) and
    /// remove the rest.
    fn keeping(duration_ms: u32, kept: &[(u32, u32, Speed)]) -> ClipEdits {
        let removed = |start_ms, end_ms| Part {
            start_ms,
            end_ms,
            removed: true,
            speed: Speed::Normal,
        };
        let mut parts = Vec::new();
        let mut at = 0;
        for &(start_ms, end_ms, speed) in kept {
            if start_ms > at {
                parts.push(removed(at, start_ms));
            }
            parts.push(Part {
                start_ms,
                end_ms,
                removed: false,
                speed,
            });
            at = end_ms;
        }
        if at < duration_ms {
            parts.push(removed(at, duration_ms));
        }
        ClipEdits {
            parts,
            ..ClipEdits::new(duration_ms)
        }
    }

    fn cuts(duration_ms: u32, kept: &[(u32, u32)]) -> ClipEdits {
        let kept: Vec<_> = kept.iter().map(|&(s, e)| (s, e, Speed::Normal)).collect();
        keeping(duration_ms, &kept)
    }

    fn source_1600x900(bytes: u64, duration_ms: u32) -> SourceInfo {
        SourceInfo {
            width: 1600,
            height: 900,
            fps: 60,
            duration_ms,
            bytes,
            audio_bitrate: 128_000,
            keyframes_ms: Vec::new(),
            codec: None,
        }
    }

    fn fit(limit_bytes: u64) -> ExportTarget {
        ExportTarget::Fit {
            limit_bytes,
            max_height: None,
            max_fps: None,
        }
    }

    #[test]
    fn edits_must_pass_the_rules_of_the_contract() {
        let source = source_1600x900(60_000_000, 30_000);
        let gap = ClipEdits {
            parts: vec![Part {
                start_ms: 0,
                end_ms: 20_000,
                removed: false,
                speed: Speed::Normal,
            }],
            ..ClipEdits::new(30_000)
        };
        assert!(matches!(
            classic(&source, &gap, fit(20_000_000), ExportMode::Reencode),
            Err(ExportError::InvalidJob(_))
        ));
        let mut crop = ClipEdits::new(30_000);
        crop.crop_9x16 = Some(1.5);
        assert!(matches!(
            classic(&source, &crop, fit(20_000_000), ExportMode::Reencode),
            Err(ExportError::InvalidJob(_))
        ));
    }

    #[test]
    fn copy_snaps_starts_down_and_ends_up_to_keyframes_and_joins() {
        let keyframes = whole_second_keyframes(30_000);
        assert_eq!(
            snap_segments(&[seg(1_400, 9_250)], &keyframes, 30_000),
            vec![seg(1_000, 10_000)]
        );
        // The end of the clip is the last cut point after the last keyframe.
        assert_eq!(
            snap_segments(&[seg(29_100, 29_900)], &keyframes, 29_950),
            vec![seg(29_000, 29_950)]
        );
        // Two cuts that land in the same GOP become one range.
        assert_eq!(
            snap_segments(&[seg(0, 4_200), seg(4_800, 9_000)], &keyframes, 30_000),
            vec![seg(0, 9_000)]
        );
        assert_eq!(
            snap_segments(&[seg(0, 4_200), seg(12_500, 20_000)], &[], 30_000),
            vec![seg(0, 5_000), seg(12_000, 20_000)]
        );
        // Keyframes that are not on whole seconds.
        assert_eq!(
            snap_segments(&[seg(2_000, 2_100)], &[0, 1_017, 2_033, 3_050], 4_000),
            vec![seg(1_017, 3_050)]
        );
    }

    #[test]
    fn copy_refuses_every_edit_that_is_not_a_cut() {
        let source = source_1600x900(30_000_000, 30_000);
        let copy = |edits: &ClipEdits| {
            classic(
                &source,
                edits,
                ExportTarget::Original,
                ExportMode::KeyframeCopy,
            )
        };
        assert!(copy(&cuts(30_000, &[(0, 10_000), (16_000, 30_000)])).is_ok());
        let mut variants = Vec::new();
        variants.push(keeping(30_000, &[(0, 30_000, Speed::Double)]));
        let mut e = ClipEdits::new(30_000);
        e.crop_9x16 = Some(0.5);
        variants.push(e);
        let mut e = ClipEdits::new(30_000);
        e.texts.push(TextItem {
            start_ms: 1_000,
            end_ms: 4_000,
            text: "GG".into(),
            x: 0.5,
            y: 0.7,
            size: TextSize::M,
        });
        variants.push(e);
        let mut e = ClipEdits::new(30_000);
        e.tracks.push(TrackMix {
            id: TrackId::Mic,
            gain_db: 0,
            muted: true,
        });
        variants.push(e);
        let mut e = ClipEdits::new(30_000);
        e.mix_gain_db = -6;
        variants.push(e);
        let mut e = ClipEdits::new(30_000);
        e.smooth = true;
        variants.push(e);
        for edits in &variants {
            assert!(
                matches!(copy(edits), Err(ExportError::CopyNeedsReencode)),
                "{edits:?}"
            );
            assert!(classic(&source, edits, ExportTarget::Original, ExportMode::Reencode).is_ok());
        }
    }

    #[test]
    fn fit_20mb_matches_the_plan_table() {
        // The size budget (docs/PLAN.md section 5.6) with the 128 kbps sound of this source:
        // 20 MB, 30 s from 1600 x 900 is 4.94 Mbps at 900p60.
        let source = source_1600x900(60_000_000, 30_000);
        let plan = classic(
            &source,
            &ClipEdits::new(30_000),
            fit(20_000_000),
            ExportMode::Reencode,
        )
        .unwrap();
        assert_eq!(plan.video_bitrate, Some(4_938_666));
        assert_eq!((plan.width, plan.height, plan.fps), (1600, 900, 60));
        assert!(plan.fits_limit);
        assert!(plan.predicted_bytes <= 20_000_000);
        // 60 s drops to 30 fps.
        let source = source_1600x900(120_000_000, 60_000);
        let plan = classic(
            &source,
            &ClipEdits::new(60_000),
            fit(20_000_000),
            ExportMode::Reencode,
        )
        .unwrap();
        assert_eq!((plan.height, plan.fps), (900, 30));
    }

    #[test]
    fn fit_50mb_of_60_s_from_1080p_is_900p60() {
        let source = SourceInfo {
            width: 1920,
            height: 1080,
            ..source_1600x900(190_000_000, 60_000)
        };
        let plan = classic(
            &source,
            &ClipEdits::new(60_000),
            fit(50_000_000),
            ExportMode::Reencode,
        )
        .unwrap();
        assert_eq!(plan.video_bitrate, Some(6_205_333));
        assert_eq!((plan.width, plan.height, plan.fps), (1600, 900, 60));
    }

    #[test]
    fn cuts_count_only_the_kept_length() {
        let source = source_1600x900(60_000_000, 30_000);
        let edits = cuts(30_000, &[(0, 8_000), (12_000, 20_000), (26_000, 30_000)]);
        let plan = classic(&source, &edits, fit(20_000_000), ExportMode::Reencode).unwrap();
        assert_eq!((plan.kept_ms, plan.output_ms), (20_000, 20_000));
        assert_eq!(plan.segments, edits.kept_segments());
        assert_eq!(plan.video_bitrate, video_bitrate(20_000_000, 20, 128_000));
    }

    #[test]
    fn speed_sets_the_export_length_and_the_budget() {
        // 10 s at 1x + 10 s at 2x + 10 s at 0.5x = 10 + 5 + 20 s.
        let source = source_1600x900(60_000_000, 30_000);
        let edits = keeping(
            30_000,
            &[
                (0, 10_000, Speed::Normal),
                (10_000, 20_000, Speed::Double),
                (20_000, 30_000, Speed::Half),
            ],
        );
        let plan = classic(&source, &edits, fit(50_000_000), ExportMode::Reencode).unwrap();
        assert_eq!((plan.kept_ms, plan.output_ms), (30_000, 35_000));
        assert_eq!(plan.video_bitrate, video_bitrate(50_000_000, 35, 128_000));
        assert!(plan.fits_limit);
        let seconds = 35.0;
        let expected = (f64::from(plan.video_bitrate.unwrap()) + 128_000.0) * seconds / 8.0
            + seconds * MP4_OVERHEAD_BYTES_PER_SECOND;
        assert_eq!(plan.predicted_bytes, expected.round() as u64);
    }

    #[test]
    fn crop_9x16_is_full_height_even_and_never_scaled_up() {
        assert_eq!(crop_area(1600, 900, 0.5), CropArea { x: 548, width: 506 });
        assert_eq!(crop_area(1600, 900, 0.0), CropArea { x: 0, width: 506 });
        assert_eq!(
            crop_area(1600, 900, 1.0),
            CropArea {
                x: 1094,
                width: 506
            }
        );
        assert_eq!(crop_area(1920, 1080, 0.5).width, 608);
        // A picture that is narrower than 9:16 keeps its width.
        assert_eq!(crop_area(400, 900, 0.5), CropArea { x: 0, width: 400 });

        let source = source_1600x900(60_000_000, 30_000);
        let mut edits = ClipEdits::new(30_000);
        edits.crop_9x16 = Some(0.5);
        let plan = classic(
            &source,
            &edits,
            ExportTarget::Original,
            ExportMode::Reencode,
        )
        .unwrap();
        assert_eq!((plan.width, plan.height, plan.fps), (506, 900, 60));
        // Original keeps the source bitrate for the kept part of the picture.
        let source_video: f64 = 60_000_000.0 * 8.0 / 30.0 - 128_000.0;
        assert_eq!(
            plan.video_bitrate,
            Some((source_video * 506.0 / 1600.0).round() as u32)
        );
        let plan = classic(&source, &edits, fit(20_000_000), ExportMode::Reencode).unwrap();
        assert_eq!((plan.width, plan.height), (506, 900));
        assert!(plan.fits_limit);
    }

    #[test]
    fn a_target_never_raises_the_source_bitrate() {
        let source = source_1600x900(14_000_000, 30_000);
        let plan = classic(
            &source,
            &ClipEdits::new(30_000),
            fit(50_000_000),
            ExportMode::Reencode,
        )
        .unwrap();
        let source_video = (14_000_000.0 * 8.0 / 30.0 - 128_000.0) as u32;
        assert_eq!(plan.video_bitrate, Some(source_video));
        assert_eq!((plan.width, plan.height, plan.fps), (1600, 900, 60));
    }

    #[test]
    fn a_tiny_limit_leaves_no_video() {
        let source = source_1600x900(60_000_000, 30_000);
        let whole = ClipEdits::new(30_000);
        let plan = classic(&source, &whole, fit(100_000), ExportMode::Reencode).unwrap();
        assert_eq!(plan.video_bitrate, None);
        assert!(!plan.fits_limit);
        assert!(classic(&source, &whole, fit(0), ExportMode::Reencode).is_err());
    }

    #[test]
    fn copy_size_is_the_part_of_the_source_with_snapped_ranges() {
        let source = source_1600x900(30_000_000, 30_000);
        let plan = classic(
            &source,
            &cuts(30_000, &[(1_400, 9_250)]),
            ExportTarget::Original,
            ExportMode::KeyframeCopy,
        )
        .unwrap();
        assert_eq!(plan.segments, vec![seg(1_000, 10_000)]);
        assert_eq!(plan.predicted_bytes, 9_000_000);
        assert_eq!((plan.width, plan.height, plan.fps), (1600, 900, 60));
        // A copy for a Fit target only fits when the copy is small enough.
        let plan = classic(
            &source,
            &ClipEdits::new(30_000),
            fit(20_000_000),
            ExportMode::KeyframeCopy,
        )
        .unwrap();
        assert!(!plan.fits_limit);
    }

    #[test]
    fn custom_caps_height_and_fps() {
        let source = source_1600x900(60_000_000, 30_000);
        let target = ExportTarget::Fit {
            limit_bytes: 25_000_000,
            max_height: Some(720),
            max_fps: Some(30),
        };
        let plan = classic(
            &source,
            &ClipEdits::new(30_000),
            target,
            ExportMode::Reencode,
        )
        .unwrap();
        assert_eq!((plan.width, plan.height, plan.fps), (1280, 720, 30));
    }

    #[test]
    fn fit_20mb_of_30_s_from_1440p_follows_the_profile() {
        let source = SourceInfo {
            width: 2560,
            height: 1440,
            ..source_1600x900(100_000_000, 30_000)
        };
        let format = |profile: EncodeProfile, av1: bool| {
            let plan = plan_source(
                &source,
                &ClipEdits::new(30_000),
                fit(20_000_000),
                ExportMode::Reencode,
                profile.encoding(av1),
                &ExportSettings::default(),
            )
            .unwrap();
            assert!(plan.fits_limit);
            (plan.width, plan.height, plan.fps)
        };
        assert_eq!(format(EncodeProfile::Fluid, true), (1920, 1080, 60));
        assert_eq!(format(EncodeProfile::Sharp, true), (2560, 1440, 30));
        assert_eq!(format(EncodeProfile::Classic, true), (1600, 900, 60));
        // Without an AV1 encoder: H.264 with the order of the profile.
        assert_eq!(format(EncodeProfile::Fluid, false), (1600, 900, 60));
        assert_eq!(format(EncodeProfile::Sharp, false), (1920, 1080, 30));
    }

    #[test]
    fn smooth_and_text_add_export_time() {
        let source = source_1600x900(60_000_000, 30_000);
        let plain = ClipEdits::new(30_000);
        let time = |edits: &ClipEdits| {
            classic(&source, edits, fit(20_000_000), ExportMode::Reencode)
                .unwrap()
                .estimated_ms
        };
        let mut text = plain.clone();
        text.texts.push(TextItem {
            start_ms: 0,
            end_ms: 10_000,
            text: "ACE".into(),
            x: 0.5,
            y: 0.7,
            size: TextSize::L,
        });
        let mut smooth = plain.clone();
        smooth.smooth = true;
        assert!(time(&plain) < time(&text));
        assert!(time(&smooth) > 10 * time(&plain));
    }

    #[test]
    fn retry_lowers_the_bitrate_by_the_overshoot_plus_3_percent() {
        assert_eq!(retry_bitrate(5_000_000, 21_000_000, 20_000_000), 4_600_000);
        assert_eq!(retry_bitrate(5_000_000, 20_000_000, 20_000_000), 4_850_000);
        assert_eq!(retry_bitrate(5_000_000, 100_000_000, 20_000_000), 500_000);
    }

    /// The owner's "1080p60 option": a fixed height scales a larger source down, never a
    /// smaller one up, at the highest frame rate, also when the bitrate is under the floor
    /// (the flag tells the editor) and when the source bitrate is under the budget.
    #[test]
    fn a_fixed_resolution_scales_down_never_up_at_the_highest_frame_rate() {
        let whole = ClipEdits::new(30_000);
        let source = source_1440p(100_000_000, None);
        let format = |profile, settings: &ExportSettings, target| {
            let p = with(&source, &whole, target, profile, settings);
            assert!(p.fits_limit);
            (p.width, p.height, p.fps, p.below_quality_floor)
        };
        let p1080 = rule(Resolution::P1080, 60);
        assert_eq!(
            format(EncodeProfile::Fluid, &p1080, fit(20_000_000)),
            (1920, 1080, 60, false)
        );
        // H.264 at 1080p60 and 4.94 Mbps is under its floor of 0.05: still 1080p60.
        assert_eq!(
            format(EncodeProfile::Classic, &p1080, fit(20_000_000)),
            (1920, 1080, 60, true)
        );
        assert_eq!(
            format(
                EncodeProfile::Fluid,
                &rule(Resolution::P2160, 60),
                fit(50_000_000)
            ),
            (2560, 1440, 60, false)
        );
        assert_eq!(
            format(
                EncodeProfile::Sharp,
                &rule(Resolution::P720, 30),
                fit(20_000_000)
            ),
            (1280, 720, 30, false)
        );
        // Auto with a highest frame rate of 30: the ladder at 30 fps only.
        assert_eq!(
            format(
                EncodeProfile::Fluid,
                &rule(Resolution::Auto, 30),
                fit(20_000_000)
            ),
            (2560, 1440, 30, false)
        );
        // A source bitrate under the budget: the fixed height still applies.
        let low = source_1440p(14_000_000, None);
        let p = with(
            &low,
            &whole,
            fit(50_000_000),
            EncodeProfile::Fluid,
            &rule(Resolution::P720, 60),
        );
        assert_eq!((p.width, p.height, p.fps), (1280, 720, 60));
        assert_eq!(p.video_bitrate, Some(14_000_000 * 8 / 30 - 128_000));
        // A smaller source keeps its size.
        let small = source_1600x900(60_000_000, 30_000);
        let p = with(
            &small,
            &whole,
            fit(20_000_000),
            EncodeProfile::Fluid,
            &p1080,
        );
        assert_eq!((p.width, p.height), (1600, 900));
    }

    /// Advanced limits above 50 MB stop at 0.2 bits per pixel: a 1 GB target gives a file far
    /// below 1 GB; every limit still holds.
    #[test]
    fn limits_above_50_mb_stop_at_the_bits_per_pixel_cap() {
        let whole = ClipEdits::new(30_000);
        let source = source_1440p(400_000_000, None);
        let auto = rule(Resolution::Auto, 60);
        let plan = |limit| with(&source, &whole, fit(limit), EncodeProfile::Fluid, &auto);
        let gb = plan(1_000_000_000);
        assert_eq!((gb.width, gb.height, gb.fps), (2560, 1440, 60));
        // 0.2 x 2560 x 1440 x 60.
        assert_eq!(gb.video_bitrate, Some(44_236_800));
        assert!(gb.predicted_bytes < 200_000_000, "{}", gb.predicted_bytes);
        let mb100 = plan(100_000_000);
        assert_eq!(mb100.video_bitrate, video_bitrate(100_000_000, 30, 128_000));
        for p in [&gb, &mb100] {
            assert!(p.fits_limit && p.predicted_bytes <= p.limit_bytes.unwrap());
        }
        // 50 MB is a normal limit: no cap, the size budget with the 128 kbps sound of the source.
        assert_eq!(plan(50_000_000).video_bitrate, Some(12_538_666));
    }

    #[test]
    fn bitrate_and_quality_targets_have_no_limit() {
        let whole = ClipEdits::new(30_000);
        let source = source_1440p(100_000_000, None);
        let auto = ExportSettings::default();
        let fixed = with(
            &source,
            &whole,
            ExportTarget::Bitrate {
                video_bitrate: 20_000_000,
            },
            EncodeProfile::Fluid,
            &auto,
        );
        assert_eq!((fixed.width, fixed.height, fixed.fps), (2560, 1440, 60));
        assert_eq!(fixed.video_bitrate, Some(20_000_000));
        assert_eq!(fixed.predicted_bytes, 75_510_000);
        assert_eq!((fixed.limit_bytes, fixed.fits_limit), (None, true));

        let quality = |q, settings: &ExportSettings| {
            with(
                &source,
                &whole,
                ExportTarget::Quality { quality: q },
                EncodeProfile::Fluid,
                settings,
            )
        };
        let q80 = quality(80, &auto);
        assert_eq!((q80.width, q80.height, q80.fps), (2560, 1440, 60));
        assert_eq!(q80.video_bitrate, Some(22_118_400));
        assert_eq!(q80.limit_bytes, None);
        let q80_1080 = quality(80, &rule(Resolution::P1080, 60));
        assert_eq!((q80_1080.width, q80_1080.height), (1920, 1080));
        assert!(quality(100, &auto).predicted_bytes > q80.predicted_bytes);
        assert!(quality(40, &auto).predicted_bytes < q80.predicted_bytes);
        for bad in [
            ExportTarget::Quality { quality: 0 },
            ExportTarget::Quality { quality: 101 },
            ExportTarget::Bitrate { video_bitrate: 0 },
        ] {
            assert!(matches!(
                classic(&source, &whole, bad, ExportMode::Reencode),
                Err(ExportError::InvalidJob(_))
            ));
        }
    }

    #[test]
    fn the_audio_bitrate_of_the_settings_only_lowers() {
        let source = source_1600x900(60_000_000, 30_000);
        let audio = |bps| ExportSettings {
            audio_bitrate: bps,
            ..ExportSettings::default()
        };
        let whole = ClipEdits::new(30_000);
        let fit20 = fit(20_000_000);
        let low = with(
            &source,
            &whole,
            fit20,
            EncodeProfile::Classic,
            &audio(96_000),
        );
        assert_eq!(low.audio_bitrate, 96_000);
        assert_eq!(low.video_bitrate, video_bitrate(20_000_000, 30, 96_000));
        for bps in [120_000, 128_000, 320_000] {
            let p = with(&source, &whole, fit20, EncodeProfile::Classic, &audio(bps));
            assert_eq!(p.audio_bitrate, 128_000, "{bps}");
        }
    }

    /// A job that the source already fits copies the source: instant, no quality loss.
    #[test]
    fn a_source_that_fits_unchanged_is_copied() {
        let source = SourceInfo {
            codec: Some(VideoCodec::Av1),
            ..source_1600x900(14_000_000, 30_000)
        };
        let whole = ClipEdits::new(30_000);
        let auto = ExportSettings::default();
        let fluid = EncodeProfile::Fluid;
        let fit20 = fit(20_000_000);
        let copy = with(&source, &whole, fit20, fluid, &auto);
        assert!(copy.copies_source);
        assert_eq!(copy.predicted_bytes, 14_000_000);
        assert_eq!((copy.width, copy.height, copy.fps), (1600, 900, 60));
        assert_eq!(copy.segments, vec![seg(0, 30_000)]);
        assert!(copy.estimated_ms < 1_000);
        assert!(with(&source, &whole, ExportTarget::Original, fluid, &auto).copies_source);

        let copies = |edits: &ClipEdits, target, profile, settings: &ExportSettings| {
            with(&source, edits, target, profile, settings).copies_source
        };
        // Another codec, a cut, a smaller limit, a smaller height or frame rate, lower sound.
        let cut = cuts(30_000, &[(1_000, 30_000)]);
        assert!(!copies(&whole, fit20, EncodeProfile::Classic, &auto));
        assert!(!copies(&cut, fit20, fluid, &auto));
        assert!(!copies(&whole, fit(10_000_000), fluid, &auto));
        assert!(!copies(&whole, fit20, fluid, &rule(Resolution::P720, 60)));
        assert!(!copies(&whole, fit20, fluid, &rule(Resolution::Auto, 30)));
        let low_audio = ExportSettings {
            audio_bitrate: 64_000,
            ..ExportSettings::default()
        };
        assert!(!copies(&whole, fit20, fluid, &low_audio));
        assert!(!copies(
            &whole,
            ExportTarget::Quality { quality: 80 },
            fluid,
            &auto
        ));
        // `export` plans again without the copy when the copied file is over the limit.
        let again = plan_with(
            &source,
            &whole,
            fit20,
            ExportMode::Reencode,
            fluid.encoding(true),
            &auto,
            false,
        )
        .unwrap();
        assert!(!again.copies_source);
    }
}
