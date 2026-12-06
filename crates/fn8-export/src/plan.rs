//! The size rules: edit checks, keyframe snapping, crop, output format, predicted size and
//! export time. No file access, so `fn8-ui` predicts with the same code.

use fn8_types::budget::{Encoding, OutputFormat, OutputRule, pick_output, video_bitrate};
use fn8_types::edit::{ClipEdits, KeptSegment, Speed};

use crate::smooth::CHUNK_FRAMES;
use crate::{ExportError, ExportMode, ExportPlan, ExportTarget, SourceInfo};

/// About 1 KB/s of MP4 overhead (`docs/PLAN.md` section 5.6).
const MP4_OVERHEAD_BYTES_PER_SECOND: f64 = 1000.0;

/// Part of the overshoot that a size retry removes in addition to the overshoot itself.
const RETRY_EXTRA: f64 = 0.03;

/// A retry never lowers the bitrate below this part of the previous bitrate.
const RETRY_MIN_FACTOR: f64 = 0.1;

/// Export time model, measured on the owner's PC (RTX 4070, Ryzen 7 5800X3D) with the
/// `gpu_` tests of this crate: a fixed start, then time per pixel of each decoded source frame,
/// each encoded output frame, each output frame with text, and each Smooth output frame.
const START_MS: f64 = 400.0;
/// Milliseconds per million decoded source pixels.
const DECODE_MS_PER_MPIXEL: f64 = 0.55;
/// Milliseconds per million encoded output pixels.
const ENCODE_MS_PER_MPIXEL: f64 = 1.1;
/// Milliseconds per million output pixels of a frame with text (download, blend, upload).
const TEXT_MS_PER_MPIXEL: f64 = 2.5;
/// Milliseconds per million output pixels of a Smooth frame (frame files, RIFE, blend).
const SMOOTH_MS_PER_MPIXEL: f64 = 78.0;
/// Milliseconds to start the RIFE helper for one chunk of frames.
const SMOOTH_START_MS: f64 = 1700.0;
/// Milliseconds of a keyframe copy per second of kept clip.
const COPY_MS_PER_SECOND: f64 = 10.0;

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

/// Estimated export time in milliseconds (see [`START_MS`]).
fn estimate_ms(
    source: &SourceInfo,
    edits: &ClipEdits,
    output: &OutputFormat,
    output_ms: u32,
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
    let mut total = START_MS
        + decoded_frames * mpixel(source.width, source.height) * DECODE_MS_PER_MPIXEL
        + out_frames * out_mpixel * ENCODE_MS_PER_MPIXEL
        + text_frames * out_mpixel * TEXT_MS_PER_MPIXEL;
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

/// The plan of an export of `source` with `edits` and `encoding` (the codec and the format
/// order of the re-encode), without a file.
///
/// Rules:
/// - The edits must pass `ClipEdits::validate` for the source length.
/// - A keyframe copy needs `ClipEdits::is_cuts_only` ([`ExportError::CopyNeedsReencode`]).
///   It uses [`snap_segments`], keeps the source format, and its size is the part of the
///   source size that its kept length is.
/// - A re-encode lasts `ClipEdits::output_ms` (the speed of each part applies). A 9:16 crop
///   ([`crop_area`]) makes the picture narrower, and the source video bitrate that a target
///   may use shrinks with the kept part of the picture.
/// - [`ExportTarget::Original`] keeps the source format (after the crop) and the source video
///   bitrate (for the kept part of the picture).
/// - A [`ExportTarget::Fit`] re-encode uses `fn8_types::budget::video_bitrate` for the export
///   length in whole seconds (rounded up), but never more than that source video bitrate.
///   The output format is `pick_output` with `encoding`, or the source format when the
///   source bitrate is lower than the budget.
pub fn plan_source(
    source: &SourceInfo,
    edits: &ClipEdits,
    target: ExportTarget,
    mode: ExportMode,
    encoding: Encoding,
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
    let limit = target.limit_bytes();
    if limit == Some(0) {
        return invalid("size limit must be greater than zero");
    }
    if mode == ExportMode::KeyframeCopy && !edits.is_cuts_only() {
        return Err(ExportError::CopyNeedsReencode);
    }

    let segments = match mode {
        ExportMode::KeyframeCopy => snap_segments(
            &edits.kept_segments(),
            &source.keyframes_ms,
            source.duration_ms,
        ),
        ExportMode::Reencode => edits.kept_segments(),
    };
    let kept = kept_ms(&segments);
    let output_ms = match mode {
        ExportMode::KeyframeCopy => kept,
        ExportMode::Reencode => edits.output_ms(),
    };
    let seconds = f64::from(output_ms) / 1000.0;
    let source_total_bps = source.bytes as f64 * 8.0 * 1000.0 / f64::from(source.duration_ms);
    let source_video_bps =
        (source_total_bps - f64::from(source.audio_bitrate)).clamp(0.0, f64::from(u32::MAX));
    let plan = |output: OutputFormat, video: Option<u32>, predicted_bytes: u64| ExportPlan {
        segments: segments.clone(),
        kept_ms: kept,
        output_ms,
        width: output.width,
        height: output.height,
        fps: output.fps,
        below_quality_floor: output.below_quality_floor,
        video_bitrate: video,
        audio_bitrate: source.audio_bitrate,
        limit_bytes: limit,
        predicted_bytes,
        fits_limit: limit.is_none_or(|l| predicted_bytes <= l),
        estimated_ms: match mode {
            ExportMode::KeyframeCopy => (START_MS + seconds * COPY_MS_PER_SECOND).round() as u32,
            ExportMode::Reencode => estimate_ms(source, edits, &output, output_ms),
        },
    };

    if mode == ExportMode::KeyframeCopy {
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
    let source_output = OutputFormat {
        width,
        height,
        fps,
        below_quality_floor: false,
    };

    let Some(limit_bytes) = limit else {
        let stream_bytes =
            (f64::from(source_video_bps) + f64::from(source.audio_bitrate)) * seconds / 8.0;
        let predicted = (stream_bytes + seconds * MP4_OVERHEAD_BYTES_PER_SECOND).round() as u64;
        return Ok(plan(
            source_output,
            Some(source_video_bps),
            predicted.max(1),
        ));
    };

    let Some(budget) = video_bitrate(limit_bytes, output_ms.div_ceil(1000), source.audio_bitrate)
    else {
        let predicted = (f64::from(source.audio_bitrate) * seconds / 8.0).round() as u64;
        return Ok(plan(
            pick_output(width, height, 1, OutputRule::auto(fps), encoding),
            None,
            predicted,
        ));
    };
    let video_bps = if source_video_bps > 0 {
        budget.min(source_video_bps)
    } else {
        budget
    };
    let output = if video_bps < budget {
        source_output
    } else {
        pick_output(width, height, video_bps, OutputRule::auto(fps), encoding)
    };
    let stream_bytes = (f64::from(video_bps) + f64::from(source.audio_bitrate)) * seconds / 8.0;
    let predicted = (stream_bytes + seconds * MP4_OVERHEAD_BYTES_PER_SECOND).round() as u64;
    Ok(plan(output, Some(video_bps), predicted))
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
        )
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
        // docs/PLAN.md section 5.6: 20 MB, 30 s from 1600 x 900 is 4.94 Mbps at 900p60.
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
}
