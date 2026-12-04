//! Size budget: the bitrate and output format that make a clip fit a size limit.
//!
//! Discord measures size in decimal megabytes: 1 MB = 1,000,000 bytes.

use serde::{Deserialize, Serialize};

pub const DISCORD_FREE_LIMIT_BYTES: u64 = 20_000_000;
pub const DISCORD_NITRO_BASIC_LIMIT_BYTES: u64 = 50_000_000;

/// Part of the limit that the streams may use. The rest covers encoder buffer
/// overshoot and MP4 overhead (about 1 KB/s).
pub const SIZE_MARGIN: f64 = 0.95;

pub const DEFAULT_AUDIO_BITRATE: u32 = 128_000;

/// Lowest quality fn8 accepts before it lowers the resolution or the frame rate.
/// Start value; milestone M2 tunes it with real clips.
pub const MIN_BITS_PER_PIXEL: f64 = 0.05;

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
    /// True if even the smallest format is below [`MIN_BITS_PER_PIXEL`].
    /// The UI shows a quality warning for this case.
    pub below_quality_floor: bool,
}

pub fn bits_per_pixel(video_bitrate: u32, width: u32, height: u32, fps: u32) -> f64 {
    f64::from(video_bitrate) / (f64::from(width) * f64::from(height) * f64::from(fps))
}

/// The largest output format with at least [`MIN_BITS_PER_PIXEL`].
///
/// Order: every height at `max_fps`, then every height at 30 fps. The source
/// height is the first candidate when it is not on the ladder. Widths keep the
/// source aspect ratio and are even.
pub fn pick_output(
    source_width: u32,
    source_height: u32,
    video_bitrate: u32,
    max_fps: u32,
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

    for &fps in rates {
        for &height in &heights {
            let width = scaled_width(source_width, source_height, height);
            if bits_per_pixel(video_bitrate, width, height, fps) >= MIN_BITS_PER_PIXEL {
                return OutputFormat {
                    width,
                    height,
                    fps,
                    below_quality_floor: false,
                };
            }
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

    fn out(w: u32, h: u32, fps: u32) -> OutputFormat {
        OutputFormat {
            width: w,
            height: h,
            fps,
            below_quality_floor: false,
        }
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

    #[test]
    fn output_from_1080p_source() {
        let pick = |limit, s| {
            pick_output(
                1920,
                1080,
                video_bitrate(limit, s, DEFAULT_AUDIO_BITRATE).unwrap(),
                60,
            )
        };
        assert_eq!(pick(MB20, 15), out(1920, 1080, 60));
        assert_eq!(pick(MB20, 30), out(1600, 900, 60));
        assert_eq!(pick(MB20, 60), out(1600, 900, 30));
        assert_eq!(pick(MB50, 30), out(1920, 1080, 60));
        assert_eq!(pick(MB50, 60), out(1600, 900, 60));
    }

    #[test]
    fn output_from_1440p_source() {
        let pick = |limit, s| {
            pick_output(
                2560,
                1440,
                video_bitrate(limit, s, DEFAULT_AUDIO_BITRATE).unwrap(),
                60,
            )
        };
        assert_eq!(pick(MB20, 30), out(1600, 900, 60));
        assert_eq!(pick(MB50, 15), out(2560, 1440, 60));
        assert_eq!(pick(MB50, 30), out(2560, 1440, 60));
        assert_eq!(pick(MB50, 60), out(1600, 900, 60));
    }

    #[test]
    fn output_never_scales_up_and_keeps_odd_sources_first() {
        let o = pick_output(1920, 1200, 50_000_000, 60);
        assert_eq!(o, out(1920, 1200, 60));
        let small = pick_output(1280, 600, 50_000_000, 60);
        assert_eq!(small, out(1280, 600, 60));
    }

    #[test]
    fn output_flags_quality_floor() {
        let o = pick_output(
            1920,
            1080,
            video_bitrate(MB20, 120, DEFAULT_AUDIO_BITRATE).unwrap(),
            60,
        );
        assert_eq!(
            (o.width, o.height, o.fps, o.below_quality_floor),
            (1280, 720, 30, true)
        );
    }
}
