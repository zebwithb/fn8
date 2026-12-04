use fn8_types::budget::OutputFormat;
use fn8_types::media::VideoCodec;

use crate::EncodeError;

/// NVENC speed and quality preset. P1 is the fastest, P7 the best quality.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum NvencPreset {
    /// Fastest.
    P1,
    /// Faster.
    P2,
    /// Fast.
    P3,
    /// Medium.
    P4,
    /// Slow. The fn8 default (`docs/PLAN.md` section 5.4).
    #[default]
    P5,
    /// Slower.
    P6,
    /// Slowest, best quality.
    P7,
}

impl NvencPreset {
    /// The FFmpeg option value, for example `"p5"`.
    pub fn as_str(self) -> &'static str {
        match self {
            NvencPreset::P1 => "p1",
            NvencPreset::P2 => "p2",
            NvencPreset::P3 => "p3",
            NvencPreset::P4 => "p4",
            NvencPreset::P5 => "p5",
            NvencPreset::P6 => "p6",
            NvencPreset::P7 => "p7",
        }
    }

    /// Parses `"p1"` to `"p7"`.
    pub fn parse(value: &str) -> Option<NvencPreset> {
        [
            NvencPreset::P1,
            NvencPreset::P2,
            NvencPreset::P3,
            NvencPreset::P4,
            NvencPreset::P5,
            NvencPreset::P6,
            NvencPreset::P7,
        ]
        .into_iter()
        .find(|p| p.as_str().eq_ignore_ascii_case(value))
    }
}

/// Encoder settings.
///
/// Fixed by fn8 (`docs/PLAN.md` section 5.4): `rc=vbr`, `maxrate` = `bitrate`,
/// `bufsize` = `bitrate` x 1 s, `forced-idr=1`, `tune=hq`, `profile=high` (H.264),
/// spatial AQ, temporal AQ, lookahead and multipass off, BT.709 limited range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EncoderSettings {
    /// H.264 or AV1.
    pub codec: VideoCodec,
    /// Output size and frame rate. The frame rate is also the time base (1/fps).
    pub output: OutputFormat,
    /// Target and maximum video bitrate in bits per second.
    pub bitrate: u32,
    /// Frames from one keyframe to the next.
    pub gop_frames: u32,
    /// B-frames between reference frames. 0 in M0.
    pub b_frames: u32,
    /// NVENC preset.
    pub preset: NvencPreset,
}

impl EncoderSettings {
    /// The fn8 start values: H.264, a 1 s GOP, no B-frames, preset P5.
    pub fn new(output: OutputFormat, bitrate: u32) -> EncoderSettings {
        EncoderSettings {
            codec: VideoCodec::H264,
            output,
            bitrate,
            gop_frames: output.fps,
            b_frames: 0,
            preset: NvencPreset::P5,
        }
    }

    pub(crate) fn validate(&self) -> Result<(), EncodeError> {
        let o = &self.output;
        let problem = if o.width == 0
            || o.height == 0
            || !o.width.is_multiple_of(2)
            || !o.height.is_multiple_of(2)
        {
            Some(format!(
                "size {} x {} must be even and not zero",
                o.width, o.height
            ))
        } else if o.fps == 0 {
            Some("fps must not be zero".to_string())
        } else if self.bitrate == 0 || self.bitrate > i32::MAX as u32 {
            Some(format!("bitrate {} is out of range", self.bitrate))
        } else if self.gop_frames == 0 {
            Some("gop_frames must not be zero".to_string())
        } else {
            None
        };
        problem.map_or(Ok(()), |p| Err(EncodeError::InvalidSettings(p)))
    }
}
