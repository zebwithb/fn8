//! The size rules: segment checks, keyframe snapping, output format and predicted size.
//! No file access, so `fn8-ui` predicts with the same code.

use fn8_types::budget::{Encoding, OutputFormat, pick_output, video_bitrate};

use crate::{ExportError, ExportMode, ExportPlan, ExportTarget, Segment, SourceInfo};

/// About 1 KB/s of MP4 overhead (`docs/PLAN.md` section 5.6).
const MP4_OVERHEAD_BYTES_PER_SECOND: f64 = 1000.0;

/// Part of the overshoot that a size retry removes in addition to the overshoot itself.
const RETRY_EXTRA: f64 = 0.03;

/// A retry never lowers the bitrate below this part of the previous bitrate.
const RETRY_MIN_FACTOR: f64 = 0.1;

fn invalid<T>(text: &str) -> Result<T, ExportError> {
    Err(ExportError::InvalidJob(text.into()))
}

/// Checks that `segments` are kept ranges of a clip of `duration_ms`: at least one, each
/// longer than 0, in order, not overlapping, and inside the clip.
pub fn validate_segments(segments: &[Segment], duration_ms: u32) -> Result<(), ExportError> {
    if segments.is_empty() {
        return invalid("no segment to keep");
    }
    let mut previous_end = 0;
    for segment in segments {
        if segment.end_ms <= segment.start_ms {
            return invalid("a segment ends before it starts");
        }
        if segment.start_ms < previous_end {
            return invalid("segments overlap or are out of order");
        }
        if segment.end_ms > duration_ms {
            return invalid("a segment ends after the clip");
        }
        previous_end = segment.end_ms;
    }
    Ok(())
}

/// Summed length of `segments` in milliseconds.
pub fn kept_ms(segments: &[Segment]) -> u32 {
    segments.iter().map(|s| s.len_ms()).sum()
}

/// One keyframe each whole second of a clip of `duration_ms`: the 1 s GOP of fn8 clips.
pub fn whole_second_keyframes(duration_ms: u32) -> Vec<u32> {
    (0..duration_ms).step_by(1000).collect()
}

/// Cut points of a keyframe copy. Each start moves back to the keyframe at or before it.
/// Each end moves up to the next keyframe at or after it, or to the clip end. Segments that
/// then touch or overlap become one segment.
///
/// `keyframes_ms` is ascending. Empty: [`whole_second_keyframes`].
pub fn snap_segments(segments: &[Segment], keyframes_ms: &[u32], duration_ms: u32) -> Vec<Segment> {
    let default_keyframes;
    let keyframes = if keyframes_ms.is_empty() {
        default_keyframes = whole_second_keyframes(duration_ms);
        &default_keyframes
    } else {
        keyframes_ms
    };
    let mut snapped: Vec<Segment> = Vec::with_capacity(segments.len());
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
            _ => snapped.push(Segment {
                start_ms: start,
                end_ms: end,
            }),
        }
    }
    snapped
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

/// The plan of an export of `source` with `encoding` (the codec and the format order of the
/// re-encode), without a file.
///
/// Rules:
/// - A keyframe copy uses [`snap_segments`]. It keeps the source format, and its size is
///   the part of the source size that its kept length is.
/// - [`ExportTarget::Original`] keeps the source format and the source video bitrate.
/// - A [`ExportTarget::Fit`] re-encode uses `fn8_types::budget::video_bitrate` for the kept
///   length in whole seconds (rounded up), but never more than the source video bitrate.
///   The output format is `pick_output` with `encoding`, or the source format when the
///   source bitrate is lower than the budget.
pub fn plan_source(
    source: &SourceInfo,
    segments: &[Segment],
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
    validate_segments(segments, source.duration_ms)?;
    let limit = target.limit_bytes();
    if limit == Some(0) {
        return invalid("size limit must be greater than zero");
    }

    let segments = match mode {
        ExportMode::KeyframeCopy => {
            snap_segments(segments, &source.keyframes_ms, source.duration_ms)
        }
        ExportMode::Reencode => segments.to_vec(),
    };
    let kept = kept_ms(&segments);
    let seconds = f64::from(kept) / 1000.0;
    let source_total_bps = source.bytes as f64 * 8.0 * 1000.0 / f64::from(source.duration_ms);
    let source_video_bps =
        (source_total_bps - f64::from(source.audio_bitrate)).clamp(0.0, f64::from(u32::MAX)) as u32;
    let plan = |output: OutputFormat, video: Option<u32>, predicted_bytes: u64| ExportPlan {
        segments: segments.clone(),
        kept_ms: kept,
        width: output.width,
        height: output.height,
        fps: output.fps,
        below_quality_floor: output.below_quality_floor,
        video_bitrate: video,
        audio_bitrate: source.audio_bitrate,
        limit_bytes: limit,
        predicted_bytes,
        fits_limit: limit.is_none_or(|l| predicted_bytes <= l),
    };

    let (width, height, fps) = match mode {
        ExportMode::KeyframeCopy => (source.width, source.height, source.fps),
        ExportMode::Reencode => capped_source(target, source.width, source.height, source.fps),
    };
    let source_output = OutputFormat {
        width,
        height,
        fps,
        below_quality_floor: false,
    };

    let Some(limit_bytes) = limit.filter(|_| mode == ExportMode::Reencode) else {
        let ratio = f64::from(kept) / f64::from(source.duration_ms);
        let predicted = (source.bytes as f64 * ratio).round().max(1.0) as u64;
        return Ok(plan(source_output, Some(source_video_bps), predicted));
    };

    let Some(budget) = video_bitrate(limit_bytes, kept.div_ceil(1000), source.audio_bitrate) else {
        let predicted = (f64::from(source.audio_bitrate) * seconds / 8.0).round() as u64;
        return Ok(plan(
            pick_output(width, height, 1, fps, encoding),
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
        pick_output(width, height, video_bps, fps, encoding)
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

    use super::*;

    /// [`plan_source`] with the `Classic` profile (H.264), the rules of `docs/PLAN.md` 5.6.
    fn classic(
        source: &SourceInfo,
        segments: &[Segment],
        target: ExportTarget,
        mode: ExportMode,
    ) -> Result<ExportPlan, ExportError> {
        plan_source(
            source,
            segments,
            target,
            mode,
            EncodeProfile::Classic.encoding(true),
        )
    }

    fn seg(start_ms: u32, end_ms: u32) -> Segment {
        Segment { start_ms, end_ms }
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
    fn segments_must_be_ordered_non_empty_and_inside_the_clip() {
        assert!(validate_segments(&[], 1000).is_err());
        assert!(validate_segments(&[seg(5, 5)], 1000).is_err());
        assert!(validate_segments(&[seg(0, 1001)], 1000).is_err());
        assert!(validate_segments(&[seg(500, 900), seg(100, 200)], 1000).is_err());
        assert!(validate_segments(&[seg(0, 500), seg(400, 900)], 1000).is_err());
        assert!(validate_segments(&[seg(0, 500), seg(500, 900)], 1000).is_ok());
        assert!(validate_segments(&[seg(0, 300), seg(600, 1000)], 1000).is_ok());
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
    fn fit_20mb_matches_the_plan_table() {
        // docs/PLAN.md section 5.6: 20 MB, 30 s from 1600 x 900 is 4.94 Mbps at 900p60.
        let source = source_1600x900(60_000_000, 30_000);
        let plan = classic(
            &source,
            &[seg(0, 30_000)],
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
            &[seg(0, 60_000)],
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
            &[seg(0, 60_000)],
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
        let cuts = [seg(0, 8_000), seg(12_000, 20_000), seg(26_000, 30_000)];
        let plan = classic(&source, &cuts, fit(20_000_000), ExportMode::Reencode).unwrap();
        assert_eq!(plan.kept_ms, 20_000);
        assert_eq!(plan.segments, cuts.to_vec());
        assert_eq!(plan.video_bitrate, video_bitrate(20_000_000, 20, 128_000));
    }

    #[test]
    fn a_target_never_raises_the_source_bitrate() {
        let source = source_1600x900(14_000_000, 30_000);
        let plan = classic(
            &source,
            &[seg(0, 30_000)],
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
        let plan = classic(
            &source,
            &[seg(0, 30_000)],
            fit(100_000),
            ExportMode::Reencode,
        )
        .unwrap();
        assert_eq!(plan.video_bitrate, None);
        assert!(!plan.fits_limit);
        assert!(classic(&source, &[seg(0, 30_000)], fit(0), ExportMode::Reencode).is_err());
    }

    #[test]
    fn copy_size_is_the_part_of_the_source_with_snapped_ranges() {
        let source = source_1600x900(30_000_000, 30_000);
        let plan = classic(
            &source,
            &[seg(1_400, 9_250)],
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
            &[seg(0, 30_000)],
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
        let plan = classic(&source, &[seg(0, 30_000)], target, ExportMode::Reencode).unwrap();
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
                &[seg(0, 30_000)],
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
    fn retry_lowers_the_bitrate_by_the_overshoot_plus_3_percent() {
        assert_eq!(retry_bitrate(5_000_000, 21_000_000, 20_000_000), 4_600_000);
        assert_eq!(retry_bitrate(5_000_000, 20_000_000, 20_000_000), 4_850_000);
        assert_eq!(retry_bitrate(5_000_000, 100_000_000, 20_000_000), 500_000);
    }
}
