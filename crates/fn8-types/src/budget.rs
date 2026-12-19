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

/// The AAC bitrate of the clip sound: the value while Advanced mode is off, and the default of
/// `audio.bitrate`. The owner (2026-12-09): "would like to set the default sound quality to
/// 256 (double current default)". Before that it was 128 kbps. The 128 kbps more come out of
/// the size budget ([`video_bitrate`]): 2.6% of the video bitrate at 20 MB and 30 s.
pub const DEFAULT_AUDIO_BITRATE: u32 = 256_000;

/// Lowest H.264 quality fn8 accepts before it lowers the resolution or the frame rate.
/// WP-Q2 (`docs/research/1080p60-budget.md`): H.264 at 1080p60 below this value is not
/// better than 900p60.
pub const MIN_BITS_PER_PIXEL_H264: f64 = 0.05;

/// Lowest AV1 quality fn8 accepts. WP-Q2 measured AV1 1080p60 at 0.040 bpp with VMAF 82.2,
/// against 75.1 for H.264 900p60 at 0.057 bpp.
pub const MIN_BITS_PER_PIXEL_AV1: f64 = 0.035;

/// Highest quality fn8 spends bits on in the `Limit` size mode ([`capped_bitrate`]). A large
/// limit (Advanced mode, up to 1 GB) would else give a 30 s clip hundreds of Mbps that only
/// make the file larger. 0.2 bits per pixel is 25 Mbps at 1080p60, about 2x the YouTube
/// upload recommendation for 1080p60 (12 Mbps).
pub const MAX_BITS_PER_PIXEL: f64 = 0.2;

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

/// The picture height of the clips (`clip.resolution`). The owner (2026-12-06): "1080p60
/// option resize option for higher resolution". Chosen: a fixed height at the highest frame
/// rate (60 fps by default). A larger source scales down to it. A smaller source keeps its
/// own height: fn8 never scales up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Resolution {
    /// The size budget picks the height and the frame rate ([`HEIGHT_LADDER`], profile order).
    #[default]
    #[serde(rename = "auto")]
    Auto,
    /// 1280 x 720 for a 16:9 source.
    #[serde(rename = "720p")]
    P720,
    /// 1920 x 1080 for a 16:9 source.
    #[serde(rename = "1080p")]
    P1080,
    /// 2560 x 1440 for a 16:9 source.
    #[serde(rename = "1440p")]
    P1440,
    /// 3840 x 2160 for a 16:9 source.
    #[serde(rename = "2160p")]
    P2160,
}

impl Resolution {
    /// The fixed output height, or `None` for [`Resolution::Auto`].
    pub const fn height(self) -> Option<u32> {
        match self {
            Resolution::Auto => None,
            Resolution::P720 => Some(720),
            Resolution::P1080 => Some(1080),
            Resolution::P1440 => Some(1440),
            Resolution::P2160 => Some(2160),
        }
    }
}

/// The rules of [`pick_output`] besides the codec and the format order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OutputRule {
    /// Highest output frame rate.
    pub max_fps: u32,
    /// `Auto`, or a fixed height at `max_fps`.
    pub resolution: Resolution,
    /// Quality floor in bits per pixel. `None`: [`min_bits_per_pixel`] of the codec.
    pub min_bits_per_pixel: Option<f64>,
}

impl OutputRule {
    /// The rule of the default settings: the ladder, up to `max_fps`, the floor of the codec.
    pub const fn auto(max_fps: u32) -> OutputRule {
        OutputRule {
            max_fps,
            resolution: Resolution::Auto,
            min_bits_per_pixel: None,
        }
    }
}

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

/// The output format for a source, a video bitrate, an encoding and a rule.
///
/// [`Resolution::Auto`]: the first format in `encoding.order` with at least the quality
/// floor. The source height is the first candidate when it is not on the ladder. The frame
/// rates are `max_fps`, then 30 fps. When no format reaches the floor, the result is the
/// smallest height at the lowest frame rate.
///
/// A fixed height: that height, or the source height when it is smaller, always at
/// `max_fps`. `below_quality_floor` tells if the bitrate is under the floor there.
///
/// Widths keep the source aspect ratio and are even. Without a bitrate (constant quality),
/// pass `u32::MAX`: `Auto` then gives the source size at `max_fps`.
pub fn pick_output(
    source_width: u32,
    source_height: u32,
    video_bitrate: u32,
    rule: OutputRule,
    encoding: Encoding,
) -> OutputFormat {
    let floor = rule
        .min_bits_per_pixel
        .unwrap_or_else(|| min_bits_per_pixel(encoding.codec));
    let max_fps = rule.max_fps.max(1);
    if let Some(fixed) = rule.resolution.height() {
        let height = fixed.min(source_height);
        let width = scaled_width(source_width, source_height, height);
        return OutputFormat {
            width,
            height,
            fps: max_fps,
            below_quality_floor: bits_per_pixel(video_bitrate, width, height, max_fps) < floor,
        };
    }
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

/// `bitrate` limited to [`MAX_BITS_PER_PIXEL`] of `output`. The `Limit` size mode uses it, so
/// a large limit gives a smaller file instead of bits nobody can see.
pub fn capped_bitrate(bitrate: u32, output: &OutputFormat) -> u32 {
    let cap = MAX_BITS_PER_PIXEL
        * f64::from(output.width)
        * f64::from(output.height)
        * f64::from(output.fps);
    bitrate.min(cap.min(f64::from(u32::MAX)).floor() as u32)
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
        let o = pick_output(source.0, source.1, bitrate, OutputRule::auto(60), encoding);
        assert!(!o.below_quality_floor, "{o:?}");
        (o.width, o.height, o.fps)
    }

    #[test]
    fn bitrate_matches_plan_table() {
        assert_eq!(
            video_bitrate(MB20, 15, DEFAULT_AUDIO_BITRATE),
            Some(9_877_333)
        );
        assert_eq!(
            video_bitrate(MB20, 30, DEFAULT_AUDIO_BITRATE),
            Some(4_810_666)
        );
        assert_eq!(
            video_bitrate(MB20, 60, DEFAULT_AUDIO_BITRATE),
            Some(2_277_333)
        );
        assert_eq!(
            video_bitrate(MB50, 30, DEFAULT_AUDIO_BITRATE),
            Some(12_410_666)
        );
        assert_eq!(
            video_bitrate(MB50, 60, DEFAULT_AUDIO_BITRATE),
            Some(6_077_333)
        );
    }

    #[test]
    fn bitrate_streams_fit_the_limit() {
        for limit in [MB20, MB50] {
            for seconds in [5, 15, 30, 60, 120, 180, 240, 300] {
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
                pick_output(1920, 1080, floor + 1, OutputRule::auto(60), encoding),
                out(1920, 1080, 60),
                "{encoding:?}"
            );
            assert_eq!(
                pick_output(1920, 1080, floor - 1, OutputRule::auto(60), encoding),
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
            pick_output(2560, 1440, bitrate, OutputRule::auto(30), SHARP),
            out(1920, 1080, 30)
        );
    }

    #[test]
    fn output_never_scales_up_and_keeps_odd_sources_first() {
        for encoding in [FLUID, SHARP, CLASSIC] {
            let o = pick_output(1920, 1200, 50_000_000, OutputRule::auto(60), encoding);
            assert_eq!(o, out(1920, 1200, 60));
            let small = pick_output(1280, 600, 50_000_000, OutputRule::auto(60), encoding);
            assert_eq!(small, out(1280, 600, 60));
        }
    }

    #[test]
    fn output_flags_quality_floor() {
        // 0.9 Mbps at 720p30 is 0.033 bits per pixel: below both floors.
        for encoding in [FLUID, SHARP, CLASSIC] {
            let o = pick_output(1920, 1080, 900_000, OutputRule::auto(60), encoding);
            assert_eq!(
                (o.width, o.height, o.fps, o.below_quality_floor),
                (1280, 720, 30, true),
                "{encoding:?}"
            );
        }
        // 20 MB for 120 s is 0.037 at 720p30: below the H.264 floor only.
        let bitrate = video_bitrate(MB20, 120, DEFAULT_AUDIO_BITRATE).unwrap();
        assert!(
            pick_output(1920, 1080, bitrate, OutputRule::auto(60), CLASSIC).below_quality_floor
        );
        assert_eq!(
            pick_output(1920, 1080, bitrate, OutputRule::auto(60), FLUID),
            out(1280, 720, 30)
        );
        // 5 min (300 s) in 20 MB is below both floors; in 50 MB it matches 120 s in 20 MB.
        let b20_5m = video_bitrate(MB20, 300, DEFAULT_AUDIO_BITRATE).unwrap();
        assert!(pick_output(1920, 1080, b20_5m, OutputRule::auto(60), FLUID).below_quality_floor);
        let b50_5m = video_bitrate(MB50, 300, DEFAULT_AUDIO_BITRATE).unwrap();
        assert!(pick_output(1920, 1080, b50_5m, OutputRule::auto(60), CLASSIC).below_quality_floor);
        assert_eq!(
            pick_output(1920, 1080, b50_5m, OutputRule::auto(60), FLUID),
            out(1280, 720, 30)
        );
    }

    fn fixed(resolution: Resolution, max_fps: u32) -> OutputRule {
        OutputRule {
            max_fps,
            resolution,
            min_bits_per_pixel: None,
        }
    }

    /// The owner's "1080p60 option": a larger screen scales down, a smaller one never up, and
    /// the frame rate stays at `max_fps` even below the floor (the flag tells the UI).
    #[test]
    fn fixed_resolution_scales_down_never_up_and_keeps_the_frame_rate() {
        let b30 = video_bitrate(MB20, 30, DEFAULT_AUDIO_BITRATE).unwrap();
        let b60 = video_bitrate(MB20, 60, DEFAULT_AUDIO_BITRATE).unwrap();
        let p1080 = fixed(Resolution::P1080, 60);
        for encoding in [FLUID, SHARP] {
            assert_eq!(
                pick_output(2560, 1440, b30, p1080, encoding),
                out(1920, 1080, 60)
            );
        }
        // H.264 at 1080p60 and 4.81 Mbps is 0.0387 bpp: under its floor of 0.05.
        let classic = pick_output(2560, 1440, b30, p1080, CLASSIC);
        assert_eq!(
            (classic.width, classic.height, classic.fps),
            (1920, 1080, 60)
        );
        assert!(classic.below_quality_floor);
        // 60 s in 20 MB: 0.018 bpp at 1080p60, under the AV1 floor, still 1080p60.
        let long = pick_output(2560, 1440, b60, p1080, FLUID);
        assert_eq!((long.width, long.height, long.fps), (1920, 1080, 60));
        assert!(long.below_quality_floor);
        // Never up: a 1080p screen with 1440p or 2160p stays 1080p.
        for resolution in [Resolution::P1440, Resolution::P2160] {
            let o = pick_output(1920, 1080, 50_000_000, fixed(resolution, 60), FLUID);
            assert_eq!(o, out(1920, 1080, 60), "{resolution:?}");
        }
        // Ultrawide keeps its aspect ratio; a higher frame rate stays.
        let wide = pick_output(3440, 1440, 50_000_000, fixed(Resolution::P1080, 120), FLUID);
        assert_eq!(wide, out(2580, 1080, 120));
        assert_eq!(
            pick_output(2560, 1440, b30, fixed(Resolution::P720, 60), FLUID),
            out(1280, 720, 60)
        );
    }

    #[test]
    fn floor_override_and_constant_quality() {
        let b60 = video_bitrate(MB20, 60, DEFAULT_AUDIO_BITRATE).unwrap();
        // 0.02 bpp: 1080p60 has 0.0183 (no), 900p60 has 0.0264 (yes).
        let low_floor = OutputRule {
            min_bits_per_pixel: Some(0.02),
            ..OutputRule::auto(60)
        };
        assert_eq!(
            pick_output(2560, 1440, b60, low_floor, FLUID),
            out(1600, 900, 60)
        );
        // Without a bitrate, Auto keeps the source size at the highest frame rate.
        assert_eq!(
            pick_output(2560, 1440, u32::MAX, OutputRule::auto(60), CLASSIC),
            out(2560, 1440, 60)
        );
    }

    #[test]
    fn large_limits_stop_at_the_bits_per_pixel_cap() {
        let huge = video_bitrate(1_000_000_000, 30, DEFAULT_AUDIO_BITRATE).unwrap();
        let o = pick_output(1920, 1080, huge, OutputRule::auto(60), FLUID);
        // 0.2 x 1920 x 1080 x 60 = 24,883,200.
        assert_eq!(capped_bitrate(huge, &o), 24_883_200);
        let normal = video_bitrate(MB20, 30, DEFAULT_AUDIO_BITRATE).unwrap();
        assert_eq!(capped_bitrate(normal, &o), normal);
    }

    #[test]
    fn resolution_wire_names() {
        let names = [
            (Resolution::Auto, "\"auto\""),
            (Resolution::P720, "\"720p\""),
            (Resolution::P1080, "\"1080p\""),
            (Resolution::P1440, "\"1440p\""),
            (Resolution::P2160, "\"2160p\""),
        ];
        for (resolution, name) in names {
            assert_eq!(serde_json::to_string(&resolution).unwrap(), name);
            assert_eq!(
                serde_json::from_str::<Resolution>(name).unwrap(),
                resolution
            );
        }
    }
}
