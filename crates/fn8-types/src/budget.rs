//! Size budget: the bitrate and output format that make a clip fit a size limit.
//!
//! Discord measures size in decimal megabytes: 1 MB = 1,000,000 bytes.

use serde::{Deserialize, Serialize};

use crate::media::VideoCodec;

pub const DISCORD_FREE_LIMIT_BYTES: u64 = 20_000_000;
pub const DISCORD_NITRO_BASIC_LIMIT_BYTES: u64 = 50_000_000;

/// Part of the limit that the streams may use. The rest covers encoder buffer
/// overshoot and MP4 overhead (about 1 KB/s).
pub const SIZE_MARGIN: f64 = 0.95;

pub const DEFAULT_AUDIO_BITRATE: u32 = 128_000;

/// Lowest H.264 quality fn8 accepts before it lowers the resolution or the frame rate.
/// WP-Q2 (`docs/research/1080p60-budget.md`): H.264 at 1080p60 below this value is not
/// better than 900p60.
pub const MIN_BITS_PER_PIXEL_H264: f64 = 0.05;

/// Lowest AV1 quality fn8 accepts. WP-Q2 measured AV1 1080p60 at 0.040 bpp with VMAF 82.2,
/// against 75.1 for H.264 900p60 at 0.057 bpp.
pub const MIN_BITS_PER_PIXEL_AV1: f64 = 0.035;

/// Part of `Status.encoder` when the profile asks for AV1 and the GPU has no AV1 encoder,
/// for example `h264_nvenc (no AV1) 1600x900 60 fps 4.94 Mbps`.
pub const NO_AV1_MARK: &str = "(no AV1)";

/// The quality floor of `codec` in bits per pixel.
pub const fn min_bits_per_pixel(codec: VideoCodec) -> f64 {
    match codec {
        VideoCodec::H264 => MIN_BITS_PER_PIXEL_H264,
        VideoCodec::Av1 => MIN_BITS_PER_PIXEL_AV1,
    }
}

/// The order in which [`pick_output`] tries output formats.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputOrder {
    /// Every height at the highest frame rate, then every height at 30 fps: long clips get
    /// a smaller picture first.
    FrameRateFirst,
    /// Both frame rates at each height, largest height first: long clips drop to 30 fps
    /// first (1440p30 before 1080p60).
    SizeFirst,
}

/// The codec and the format order of one encode. The codec sets the quality floor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Encoding {
    /// The codec that the encoder uses.
    pub codec: VideoCodec,
    /// The order of the output formats.
    pub order: OutputOrder,
}

/// Output heights fn8 tries, largest first. fn8 never scales up.
pub const HEIGHT_LADDER: [u32; 5] = [2160, 1440, 1080, 900, 720];

/// Video bitrate in bits per second for a clip of `clip_seconds` that must fit
/// `limit_bytes` together with `audio_bitrate`. `None` if nothing is left for video.
pub fn video_bitrate(limit_bytes: u64, clip_seconds: u32, audio_bitrate: u32) -> Option<u32> {
    if clip_seconds == 0 {
        return None;
    }
    let total = limit_bytes as f64 * 8.0 * SIZE_MARGIN / f64::from(clip_seconds);
    let video = total - f64::from(audio_bitrate);
    if video < 1.0 {
        None
    } else {
        Some(video.min(f64::from(u32::MAX)).floor() as u32)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutputFormat {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    /// True if even the smallest format is below the quality floor of the codec.
    /// The UI shows a quality warning for this case.
    pub below_quality_floor: bool,
}

pub fn bits_per_pixel(video_bitrate: u32, width: u32, height: u32, fps: u32) -> f64 {
    f64::from(video_bitrate) / (f64::from(width) * f64::from(height) * f64::from(fps))
}

/// The first output format in `encoding.order` with at least the quality floor of
/// `encoding.codec` ([`min_bits_per_pixel`]).
///
/// The source height is the first candidate when it is not on the ladder. Widths keep the
/// source aspect ratio and are even. The frame rates are `max_fps`, then 30 fps. When no
/// format reaches the floor, the result is the smallest height at the lowest frame rate.
pub fn pick_output(
    source_width: u32,
    source_height: u32,
    video_bitrate: u32,
    max_fps: u32,
    encoding: Encoding,
) -> OutputFormat {
    let mut heights: Vec<u32> = HEIGHT_LADDER
        .iter()
        .copied()
        .filter(|&h| h <= source_height)
        .collect();
    if heights.first().is_none_or(|&top| source_height > top) {
        heights.insert(0, source_height);
    }
    let rates: &[u32] = if max_fps > 30 {
        &[max_fps, 30]
    } else {
        &[max_fps]
    };
    let candidates: Vec<(u32, u32)> = match encoding.order {
        OutputOrder::FrameRateFirst => rates
            .iter()
            .flat_map(|&fps| heights.iter().map(move |&height| (height, fps)))
            .collect(),
        OutputOrder::SizeFirst => heights
            .iter()
            .flat_map(|&height| rates.iter().map(move |&fps| (height, fps)))
            .collect(),
    };
    let floor = min_bits_per_pixel(encoding.codec);
    for (height, fps) in candidates {
        let width = scaled_width(source_width, source_height, height);
        if bits_per_pixel(video_bitrate, width, height, fps) >= floor {
            return OutputFormat {
                width,
                height,
                fps,
                below_quality_floor: false,
            };
        }
    }
    let height = *heights.last().expect("heights is never empty");
    let fps = *rates.last().expect("rates is never empty");
    OutputFormat {
        width: scaled_width(source_width, source_height, height),
        height,
        fps,
        below_quality_floor: true,
    }
}

fn scaled_width(source_width: u32, source_height: u32, height: u32) -> u32 {
    let exact = f64::from(source_width) * f64::from(height) / f64::from(source_height);
    ((exact / 2.0).round() as u32 * 2).max(2)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MB20: u64 = DISCORD_FREE_LIMIT_BYTES;
    const MB50: u64 = DISCORD_NITRO_BASIC_LIMIT_BYTES;

    /// The encodings of the profiles `Fluid`, `Sharp` and `Classic` (`config::EncodeProfile`).
    const FLUID: Encoding = Encoding {
        codec: VideoCodec::Av1,
        order: OutputOrder::FrameRateFirst,
    };
    const SHARP: Encoding = Encoding {
        codec: VideoCodec::Av1,
        order: OutputOrder::SizeFirst,
    };
    const CLASSIC: Encoding = Encoding {
        codec: VideoCodec::H264,
        order: OutputOrder::FrameRateFirst,
    };

    fn out(w: u32, h: u32, fps: u32) -> OutputFormat {
        OutputFormat {
            width: w,
            height: h,
            fps,
            below_quality_floor: false,
        }
    }

    /// The output format for a source, a limit and a clip length, as (width, height, fps).
    fn pick(source: (u32, u32), limit: u64, seconds: u32, encoding: Encoding) -> (u32, u32, u32) {
        let bitrate = video_bitrate(limit, seconds, DEFAULT_AUDIO_BITRATE).unwrap();
        let o = pick_output(source.0, source.1, bitrate, 60, encoding);
        assert!(!o.below_quality_floor, "{o:?}");
        (o.width, o.height, o.fps)
    }

    #[test]
    fn bitrate_matches_plan_table() {
        assert_eq!(
            video_bitrate(MB20, 15, DEFAULT_AUDIO_BITRATE),
            Some(10_005_333)
        );
        assert_eq!(
            video_bitrate(MB20, 30, DEFAULT_AUDIO_BITRATE),
            Some(4_938_666)
        );
        assert_eq!(
            video_bitrate(MB20, 60, DEFAULT_AUDIO_BITRATE),
            Some(2_405_333)
        );
        assert_eq!(
            video_bitrate(MB50, 30, DEFAULT_AUDIO_BITRATE),
            Some(12_538_666)
        );
        assert_eq!(
            video_bitrate(MB50, 60, DEFAULT_AUDIO_BITRATE),
            Some(6_205_333)
        );
    }

    #[test]
    fn bitrate_streams_fit_the_limit() {
        for limit in [MB20, MB50] {
            for seconds in [5, 15, 30, 60, 120] {
                let video = video_bitrate(limit, seconds, DEFAULT_AUDIO_BITRATE).unwrap();
                let stream_bytes =
                    (u64::from(video) + u64::from(DEFAULT_AUDIO_BITRATE)) * u64::from(seconds) / 8;
                assert!(
                    stream_bytes <= limit * 95 / 100,
                    "{limit} B, {seconds} s: {stream_bytes} B"
                );
            }
        }
    }

    #[test]
    fn bitrate_none_when_audio_uses_everything() {
        assert_eq!(video_bitrate(1_000, 60, DEFAULT_AUDIO_BITRATE), None);
        assert_eq!(video_bitrate(MB20, 0, DEFAULT_AUDIO_BITRATE), None);
    }

    /// `docs/PLAN.md` section 5.6: the H.264 table, which `Classic` keeps.
    #[test]
    fn classic_matches_the_plan_table() {
        let rows = [
            (MB20, 15, (1920, 1080, 60), (1920, 1080, 60)),
            (MB20, 30, (1600, 900, 60), (1600, 900, 60)),
            (MB20, 60, (1600, 900, 30), (1600, 900, 30)),
            (MB50, 30, (1920, 1080, 60), (2560, 1440, 60)),
            (MB50, 60, (1600, 900, 60), (1600, 900, 60)),
        ];
        for (limit, seconds, from_1080p, from_1440p) in rows {
            assert_eq!(
                pick((1920, 1080), limit, seconds, CLASSIC),
                from_1080p,
                "1080p, {limit} B, {seconds} s"
            );
            assert_eq!(
                pick((2560, 1440), limit, seconds, CLASSIC),
                from_1440p,
                "1440p, {limit} B, {seconds} s"
            );
        }
    }

    /// `docs/workplan/WP-E1.md`: the formats of the 3 profiles for a 2560x1440 source.
    #[test]
    fn profiles_from_a_1440p_source() {
        let source = (2560, 1440);
        let rows = [
            (MB20, 30, FLUID, (1920, 1080, 60)),
            (MB20, 30, SHARP, (2560, 1440, 30)),
            (MB20, 30, CLASSIC, (1600, 900, 60)),
            (MB20, 60, FLUID, (1280, 720, 60)),
            (MB20, 60, SHARP, (1920, 1080, 30)),
            (MB20, 60, CLASSIC, (1600, 900, 30)),
        ];
        for (limit, seconds, encoding, expected) in rows {
            assert_eq!(
                pick(source, limit, seconds, encoding),
                expected,
                "{limit} B, {seconds} s, {encoding:?}"
            );
        }
    }

    /// Each floor is exact: 1 bit per second below it, fn8 takes the next format.
    #[test]
    fn floors_are_0_05_for_h264_and_0_035_for_av1() {
        // 0.035 x 1920 x 1080 x 60 = 4,354,560 and 0.05 x 1920 x 1080 x 60 = 6,220,800.
        for (encoding, floor) in [(FLUID, 4_354_560), (CLASSIC, 6_220_800)] {
            assert_eq!(
                pick_output(1920, 1080, floor + 1, 60, encoding),
                out(1920, 1080, 60),
                "{encoding:?}"
            );
            assert_eq!(
                pick_output(1920, 1080, floor - 1, 60, encoding),
                out(1600, 900, 60),
                "{encoding:?}"
            );
        }
        assert_eq!(min_bits_per_pixel(VideoCodec::H264), 0.05);
        assert_eq!(min_bits_per_pixel(VideoCodec::Av1), 0.035);
    }

    #[test]
    fn size_first_keeps_one_rate_when_max_fps_is_30() {
        let bitrate = video_bitrate(MB20, 60, DEFAULT_AUDIO_BITRATE).unwrap();
        assert_eq!(
            pick_output(2560, 1440, bitrate, 30, SHARP),
            out(1920, 1080, 30)
        );
    }

    #[test]
    fn output_never_scales_up_and_keeps_odd_sources_first() {
        for encoding in [FLUID, SHARP, CLASSIC] {
            let o = pick_output(1920, 1200, 50_000_000, 60, encoding);
            assert_eq!(o, out(1920, 1200, 60));
            let small = pick_output(1280, 600, 50_000_000, 60, encoding);
            assert_eq!(small, out(1280, 600, 60));
        }
    }

    #[test]
    fn output_flags_quality_floor() {
        // 0.9 Mbps at 720p30 is 0.033 bits per pixel: below both floors.
        for encoding in [FLUID, SHARP, CLASSIC] {
            let o = pick_output(1920, 1080, 900_000, 60, encoding);
            assert_eq!(
                (o.width, o.height, o.fps, o.below_quality_floor),
                (1280, 720, 30, true),
                "{encoding:?}"
            );
        }
        // 20 MB for 120 s is 0.041 at 720p30: below the H.264 floor only.
        let bitrate = video_bitrate(MB20, 120, DEFAULT_AUDIO_BITRATE).unwrap();
        assert!(pick_output(1920, 1080, bitrate, 60, CLASSIC).below_quality_floor);
        assert_eq!(
            pick_output(1920, 1080, bitrate, 60, FLUID),
            out(1280, 720, 30)
        );
    }
}
