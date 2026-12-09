use fn8_types::budget::{MAX_BITS_PER_PIXEL, OutputFormat};
use fn8_types::config::EncoderSpeed;
use fn8_types::media::VideoCodec;

use crate::EncodeError;

/// PCI vendor ID of NVIDIA.
pub const VENDOR_NVIDIA: u32 = 0x10DE;
/// PCI vendor ID of AMD.
pub const VENDOR_AMD: u32 = 0x1002;

/// The hardware encoder family of a GPU vendor. Each family is one set of FFmpeg encoders.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EncoderFamily {
    /// NVIDIA NVENC: `h264_nvenc`, `av1_nvenc`.
    Nvenc,
    /// AMD VCN through AMF, the encoder of AMD ReLive: `h264_amf`, `av1_amf`.
    Amf,
}

/// The vendor table: the PCI vendor ID of the D3D11 adapter decides the encoder family.
/// Intel (0x8086, QSV) is one more row later.
const VENDORS: [(u32, EncoderFamily); 2] = [
    (VENDOR_NVIDIA, EncoderFamily::Nvenc),
    (VENDOR_AMD, EncoderFamily::Amf),
];

impl EncoderFamily {
    /// The family for the PCI vendor ID of the adapter, or `None` when fn8 has no encoder for
    /// that vendor.
    pub fn for_vendor(vendor_id: u32) -> Option<EncoderFamily> {
        VENDORS
            .iter()
            .find(|(id, _)| *id == vendor_id)
            .map(|&(_, family)| family)
    }

    /// The FFmpeg encoder name for `codec`, for example `h264_amf`.
    pub const fn encoder_name(self, codec: VideoCodec) -> &'static str {
        match (self, codec) {
            (EncoderFamily::Nvenc, VideoCodec::H264) => "h264_nvenc",
            (EncoderFamily::Nvenc, VideoCodec::Av1) => "av1_nvenc",
            (EncoderFamily::Amf, VideoCodec::H264) => "h264_amf",
            (EncoderFamily::Amf, VideoCodec::Av1) => "av1_amf",
        }
    }

    /// The short name for the console, `NVENC` or `AMF`.
    pub const fn label(self) -> &'static str {
        match self {
            EncoderFamily::Nvenc => "NVENC",
            EncoderFamily::Amf => "AMF",
        }
    }
}

/// How the encoder sets the bitrate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RateControl {
    /// VBR with this target and maximum bitrate in bits per second, and the bitrate guard at
    /// this bitrate (`SizeRule::Limit` after the budget and the cap, `SizeRule::Bitrate`).
    Bitrate(u32),
    /// Constant quality 1 to 100 (100 = best), no bitrate target. The maximum bitrate is
    /// [`quality_ceiling`] of the output (`SizeRule::Quality`), and the bitrate guard holds
    /// it: NVENC in CQ mode drops the VBV buffer and then does not keep `maxrate` (measured:
    /// 101 Mbps of noise for a 49.8 Mbps ceiling at 1080p60). Content inside the ceiling never
    /// meets the guard.
    Quality(u8),
}

/// The quantizer scale of one encoder for [`RateControl::Quality`]: the FFmpeg option and its
/// values at quality 1 and quality 100. Quality 1 to 100 maps linearly between them, rounded.
///
/// | Encoder | Option | Scale | Quality 1 | Quality 80 | Quality 100 |
/// |---|---|---|---|---|---|
/// | `h264_nvenc` | `cq` (with `rc=vbr`) | 1 to 51, lower is better | 45 | 21 | 15 |
/// | `av1_nvenc` | `cq` (with `rc=vbr`) | 1 to 63, lower is better | 56 | 27 | 20 |
/// | `h264_amf` | `qvbr_quality_level` (with `rc=qvbr`) | 1 to 51, higher is better | 7 | 31 | 37 |
/// | `av1_amf` | `qvbr_quality_level` (with `rc=qvbr`) | 1 to 51, higher is better | 7 | 31 | 37 |
///
/// AMF QVBR: "1 to be the worst quality, and 51 to be the best quality. 23 is set to be the
/// default quality" (AMF wiki, Rate Control Methods). Its quantizer equivalent is
/// `52 - level`, so all 4 rows span the same H.264 quantizers 45 to 15.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QualityScale {
    /// The FFmpeg option.
    pub option: &'static str,
    /// The option value at quality 1.
    pub worst: u32,
    /// The option value at quality 100.
    pub best: u32,
    /// True when a higher option value is a better picture (AMF QVBR).
    pub higher_is_better: bool,
}

impl QualityScale {
    /// The scale of `family` and `codec`.
    pub const fn of(family: EncoderFamily, codec: VideoCodec) -> QualityScale {
        match (family, codec) {
            (EncoderFamily::Nvenc, VideoCodec::H264) => QualityScale {
                option: "cq",
                worst: 45,
                best: 15,
                higher_is_better: false,
            },
            (EncoderFamily::Nvenc, VideoCodec::Av1) => QualityScale {
                option: "cq",
                worst: 56,
                best: 20,
                higher_is_better: false,
            },
            (EncoderFamily::Amf, _) => QualityScale {
                option: "qvbr_quality_level",
                worst: 7,
                best: 37,
                higher_is_better: true,
            },
        }
    }

    /// The option value for quality `q` (clamped to 1 to 100).
    pub fn value(self, q: u8) -> u32 {
        let q = i64::from(q.clamp(1, 100));
        let (worst, best) = (i64::from(self.worst), i64::from(self.best));
        let step = (q - 1) * (best - worst);
        // Round half away from zero: the division truncates toward zero.
        let offset = (2 * step + 99 * step.signum()) / (2 * 99);
        (worst + offset) as u32
    }

    /// The quantizer that quality `q` gives: lower is better. For AMF QVBR `52 - level`.
    pub fn quantizer(self, q: u8) -> u32 {
        let value = self.value(q);
        if self.higher_is_better {
            52 - value
        } else {
            value
        }
    }
}

/// The maximum bitrate of [`RateControl::Quality`]: 2 x `MAX_BITS_PER_PIXEL` of `output`, so a
/// noise frame cannot fill the memory. Capped to `i32::MAX` (the FFmpeg buffer size field).
pub fn quality_ceiling(output: &OutputFormat) -> u32 {
    let bits = 2.0
        * MAX_BITS_PER_PIXEL
        * f64::from(output.width)
        * f64::from(output.height)
        * f64::from(output.fps);
    bits.min(f64::from(i32::MAX)).floor() as u32
}

/// The bitrate fields and the private options of one encoder open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EncoderOptions {
    /// The FFmpeg encoder name.
    pub encoder: &'static str,
    /// `AVCodecContext::bit_rate`: the target, 0 for constant quality.
    pub bit_rate: i64,
    /// `AVCodecContext::rc_max_rate`.
    pub max_rate: i64,
    /// `AVCodecContext::rc_buffer_size`: 1 s of the maximum bitrate.
    pub buffer_size: i32,
    /// The private options of the encoder, in the order fn8 sets them.
    pub private: Vec<(&'static str, String)>,
}

/// Explicit NVENC preset (`p1` fastest to `p7` slowest) for tests and A/B experiments.
///
/// When [`EncoderSettings::nvenc_preset`] is `None`, [`EncoderSettings::speed`] chooses the
/// preset (`Fast` -> `p3`, `Balanced` -> `p5`, `Slow` -> `p7`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NvencPreset {
    /// Fastest preset (`p1`).
    P1,
    /// Very fast preset (`p2`).
    P2,
    /// Fast preset (`p3`).
    P3,
    /// Medium preset (`p4`).
    P4,
    /// Balanced preset (`p5`, the default).
    P5,
    /// Slower preset (`p6`).
    P6,
    /// Slowest preset (`p7`).
    P7,
}

impl NvencPreset {
    /// All NVENC presets from `p1` to `p7`.
    pub const ALL: [Self; 7] = [
        Self::P1,
        Self::P2,
        Self::P3,
        Self::P4,
        Self::P5,
        Self::P6,
        Self::P7,
    ];

    /// The FFmpeg `preset` option value (`"p1"` to `"p7"`).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::P1 => "p1",
            Self::P2 => "p2",
            Self::P3 => "p3",
            Self::P4 => "p4",
            Self::P5 => "p5",
            Self::P6 => "p6",
            Self::P7 => "p7",
        }
    }

    /// Parses `"p1"` through `"p7"` (ASCII case-insensitive).
    pub fn parse(text: &str) -> Option<Self> {
        match text.to_ascii_lowercase().as_str() {
            "p1" => Some(Self::P1),
            "p2" => Some(Self::P2),
            "p3" => Some(Self::P3),
            "p4" => Some(Self::P4),
            "p5" => Some(Self::P5),
            "p6" => Some(Self::P6),
            "p7" => Some(Self::P7),
            _ => None,
        }
    }
}

/// Encoder settings.
///
/// Fixed by fn8 (`docs/PLAN.md` section 5.4): VBR with `maxrate` = `bitrate` and `bufsize` =
/// 1 s, `profile=high` (H.264), no B-frames, every option that costs GPU time of the game off
/// (NVENC: AQ, lookahead, multipass; AMF: pre-analysis, pre-encode, VBAQ), BT.709 limited range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EncoderSettings {
    /// NVENC or AMF: the vendor of the D3D11 adapter.
    pub family: EncoderFamily,
    /// H.264 or AV1.
    pub codec: VideoCodec,
    /// Output size and frame rate. The frame rate is also the time base (1/fps).
    pub output: OutputFormat,
    /// Bitrate or constant quality.
    pub rate: RateControl,
    /// Frames from one keyframe to the next.
    pub gop_frames: u32,
    /// B-frames between reference frames. 0 in M0.
    pub b_frames: u32,
    /// Encoder speed against quality.
    pub speed: EncoderSpeed,
    /// Optional explicit NVENC preset override (`p1`..`p7`). `None` uses `speed` (default `p5`).
    pub nvenc_preset: Option<NvencPreset>,
}

impl EncoderSettings {
    /// The fn8 start values: H.264, a 1 s GOP, no B-frames, `Balanced`.
    pub fn new(family: EncoderFamily, output: OutputFormat, rate: RateControl) -> EncoderSettings {
        EncoderSettings {
            family,
            codec: VideoCodec::H264,
            output,
            rate,
            gop_frames: output.fps,
            b_frames: 0,
            speed: EncoderSpeed::Balanced,
            nvenc_preset: None,
        }
    }

    /// The FFmpeg encoder name, for example `h264_nvenc`.
    pub fn encoder_name(&self) -> &'static str {
        self.family.encoder_name(self.codec)
    }

    /// The bitrate of the bitrate guard: [`EncoderSettings::max_bitrate`].
    pub fn guard_bitrate(&self) -> u32 {
        self.max_bitrate()
    }

    /// The maximum bitrate: the bitrate, or [`quality_ceiling`] for constant quality.
    pub fn max_bitrate(&self) -> u32 {
        match self.rate {
            RateControl::Bitrate(bitrate) => bitrate,
            RateControl::Quality(_) => quality_ceiling(&self.output),
        }
    }

    /// The bitrate fields and the private options for the encoder open.
    ///
    /// NVENC speed presets: `Fast` p3, `Balanced` p5 (the setting of earlier builds), `Slow`
    /// p7. AMF: the `quality` option `speed`, `balanced`, `quality`.
    pub fn options(&self) -> EncoderOptions {
        let max_rate = self.max_bitrate();
        let bit_rate = match self.rate {
            RateControl::Bitrate(bitrate) => i64::from(bitrate),
            RateControl::Quality(_) => 0,
        };
        let scale = QualityScale::of(self.family, self.codec);
        let mut private: Vec<(&'static str, String)> = Vec::new();
        let mut set = |key: &'static str, value: &str| private.push((key, value.to_string()));
        match self.family {
            EncoderFamily::Nvenc => {
                let preset = self.nvenc_preset.map_or(
                    match self.speed {
                        EncoderSpeed::Fast => "p3",
                        EncoderSpeed::Balanced => "p5",
                        EncoderSpeed::Slow => "p7",
                    },
                    NvencPreset::as_str,
                );
                set("preset", preset);
                set("tune", "hq");
                set("rc", "vbr");
                if let RateControl::Quality(q) = self.rate {
                    set(scale.option, &scale.value(q).to_string());
                }
                set("forced-idr", "1");
                set("spatial-aq", "0");
                set("temporal-aq", "0");
                set("rc-lookahead", "0");
                set("multipass", "disabled");
                if self.codec == VideoCodec::H264 {
                    set("profile", "high");
                }
            }
            EncoderFamily::Amf => {
                set("usage", "transcoding");
                set(
                    "quality",
                    match self.speed {
                        EncoderSpeed::Fast => "speed",
                        EncoderSpeed::Balanced => "balanced",
                        EncoderSpeed::Slow => "quality",
                    },
                );
                match self.rate {
                    RateControl::Bitrate(_) => set("rc", "vbr_peak"),
                    RateControl::Quality(q) => {
                        set("rc", "qvbr");
                        set(scale.option, &scale.value(q).to_string());
                    }
                }
                set("bf", &self.b_frames.to_string());
                set("preanalysis", "0");
                set("preencode", "0");
                set("filler_data", "0");
                // At most 4 frames in the encoder, as the bitrate guard assumes.
                set("async_depth", "4");
                match self.codec {
                    VideoCodec::H264 => {
                        set("profile", "high");
                        set("vbaq", "0");
                        set("frame_skipping", "0");
                    }
                    VideoCodec::Av1 => {
                        set("profile", "main");
                        set("aq_mode", "none");
                        set("skip_frame", "0");
                    }
                }
            }
        }
        EncoderOptions {
            encoder: self.encoder_name(),
            bit_rate,
            max_rate: i64::from(max_rate),
            buffer_size: max_rate.min(i32::MAX as u32) as i32,
            private,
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
        } else if self.gop_frames == 0 {
            Some("gop_frames must not be zero".to_string())
        } else {
            match self.rate {
                RateControl::Bitrate(b) if b == 0 || b > i32::MAX as u32 => {
                    Some(format!("bitrate {b} is out of range"))
                }
                RateControl::Quality(q) if !(1..=100).contains(&q) => {
                    Some(format!("quality {q} is not 1 to 100"))
                }
                _ => None,
            }
        };
        problem.map_or(Ok(()), |p| Err(EncodeError::InvalidSettings(p)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn output(width: u32, height: u32, fps: u32) -> OutputFormat {
        OutputFormat {
            width,
            height,
            fps,
            below_quality_floor: false,
        }
    }

    fn pairs(options: &EncoderOptions) -> Vec<(&str, &str)> {
        options
            .private
            .iter()
            .map(|(k, v)| (*k, v.as_str()))
            .collect()
    }

    /// The options of the builds before WP-H1, written down before the change: the default
    /// config must give exactly these bytes on NVIDIA.
    #[test]
    fn nvidia_defaults_give_the_options_of_earlier_builds() {
        let bitrate = 4_938_666;
        for codec in [VideoCodec::H264, VideoCodec::Av1] {
            let settings = EncoderSettings {
                codec,
                ..EncoderSettings::new(
                    EncoderFamily::Nvenc,
                    output(1600, 900, 60),
                    RateControl::Bitrate(bitrate),
                )
            };
            let mut today: Vec<(&str, &str)> = vec![
                ("preset", "p5"),
                ("tune", "hq"),
                ("rc", "vbr"),
                ("forced-idr", "1"),
                ("spatial-aq", "0"),
                ("temporal-aq", "0"),
                ("rc-lookahead", "0"),
                ("multipass", "disabled"),
            ];
            if codec == VideoCodec::H264 {
                today.push(("profile", "high"));
            }
            let options = settings.options();
            assert_eq!(pairs(&options), today, "{codec:?}");
            assert_eq!(
                (options.bit_rate, options.max_rate, options.buffer_size),
                (i64::from(bitrate), i64::from(bitrate), bitrate as i32)
            );
            assert_eq!((settings.gop_frames, settings.b_frames), (60, 0));
            assert_eq!(
                options.encoder,
                match codec {
                    VideoCodec::H264 => "h264_nvenc",
                    VideoCodec::Av1 => "av1_nvenc",
                }
            );
        }
    }

    #[test]
    fn the_vendor_decides_the_encoder_family() {
        assert_eq!(
            EncoderFamily::for_vendor(0x10DE),
            Some(EncoderFamily::Nvenc)
        );
        assert_eq!(EncoderFamily::for_vendor(0x1002), Some(EncoderFamily::Amf));
        // Intel, Microsoft Basic Render Driver, Qualcomm: no encoder in fn8.
        for other in [0x8086, 0x1414, 0x5143, 0] {
            assert_eq!(EncoderFamily::for_vendor(other), None, "{other:#x}");
        }
        assert_eq!(
            EncoderFamily::Amf.encoder_name(VideoCodec::H264),
            "h264_amf"
        );
        assert_eq!(EncoderFamily::Amf.encoder_name(VideoCodec::Av1), "av1_amf");
    }

    #[test]
    fn speeds_pick_the_preset_of_each_family() {
        let rows = [
            (EncoderFamily::Nvenc, "preset", ["p3", "p5", "p7"]),
            (
                EncoderFamily::Amf,
                "quality",
                ["speed", "balanced", "quality"],
            ),
        ];
        for (family, key, values) in rows {
            for codec in [VideoCodec::H264, VideoCodec::Av1] {
                for (speed, value) in [
                    EncoderSpeed::Fast,
                    EncoderSpeed::Balanced,
                    EncoderSpeed::Slow,
                ]
                .into_iter()
                .zip(values)
                {
                    let settings = EncoderSettings {
                        codec,
                        speed,
                        ..EncoderSettings::new(
                            family,
                            output(1920, 1080, 60),
                            RateControl::Bitrate(8_000_000),
                        )
                    };
                    let options = settings.options();
                    let found = pairs(&options)
                        .into_iter()
                        .filter(|(k, _)| *k == key)
                        .collect::<Vec<_>>();
                    assert_eq!(found, vec![(key, value)], "{family:?} {codec:?} {speed:?}");
                }
            }
        }
    }

    #[test]
    fn amf_options_turn_off_the_gpu_work_and_set_the_rate() {
        let bitrate = 12_538_666;
        let h264 = EncoderSettings::new(
            EncoderFamily::Amf,
            output(1920, 1080, 60),
            RateControl::Bitrate(bitrate),
        )
        .options();
        assert_eq!(h264.encoder, "h264_amf");
        assert_eq!(
            pairs(&h264),
            vec![
                ("usage", "transcoding"),
                ("quality", "balanced"),
                ("rc", "vbr_peak"),
                ("bf", "0"),
                ("preanalysis", "0"),
                ("preencode", "0"),
                ("filler_data", "0"),
                ("async_depth", "4"),
                ("profile", "high"),
                ("vbaq", "0"),
                ("frame_skipping", "0"),
            ]
        );
        assert_eq!(
            (h264.bit_rate, h264.max_rate, h264.buffer_size),
            (i64::from(bitrate), i64::from(bitrate), bitrate as i32)
        );

        let av1 = EncoderSettings {
            codec: VideoCodec::Av1,
            ..EncoderSettings::new(
                EncoderFamily::Amf,
                output(1920, 1080, 60),
                RateControl::Quality(80),
            )
        };
        let options = av1.options();
        assert_eq!(options.encoder, "av1_amf");
        assert_eq!(
            pairs(&options),
            vec![
                ("usage", "transcoding"),
                ("quality", "balanced"),
                ("rc", "qvbr"),
                ("qvbr_quality_level", "31"),
                ("bf", "0"),
                ("preanalysis", "0"),
                ("preencode", "0"),
                ("filler_data", "0"),
                ("async_depth", "4"),
                ("profile", "main"),
                ("aq_mode", "none"),
                ("skip_frame", "0"),
            ]
        );
        assert_eq!(av1.guard_bitrate(), 49_766_400);
    }

    #[test]
    fn quality_has_no_target_and_a_guarded_ceiling() {
        let out = output(1920, 1080, 60);
        // 2 x 0.2 bits per pixel at 1080p60: 49.77 Mbps.
        assert_eq!(quality_ceiling(&out), 49_766_400);
        let settings = EncoderSettings::new(EncoderFamily::Nvenc, out, RateControl::Quality(80));
        let options = settings.options();
        assert_eq!(options.bit_rate, 0);
        assert_eq!(options.max_rate, 49_766_400);
        assert_eq!(options.buffer_size, 49_766_400);
        assert!(pairs(&options).contains(&("cq", "21")));
        assert!(pairs(&options).contains(&("rc", "vbr")));
        assert_eq!(settings.guard_bitrate(), 49_766_400);
        // A 4K240 ceiling stays inside the FFmpeg field.
        assert!(quality_ceiling(&output(3840, 2160, 240)) <= i32::MAX as u32);
    }

    #[test]
    fn a_fixed_bitrate_keeps_the_guard() {
        let settings = EncoderSettings::new(
            EncoderFamily::Nvenc,
            output(1920, 1080, 60),
            RateControl::Bitrate(20_000_000),
        );
        assert_eq!(settings.guard_bitrate(), 20_000_000);
        assert_eq!(settings.options().max_rate, 20_000_000);
    }

    #[test]
    fn a_higher_quality_never_gives_a_higher_quantizer() {
        for family in [EncoderFamily::Nvenc, EncoderFamily::Amf] {
            for codec in [VideoCodec::H264, VideoCodec::Av1] {
                let scale = QualityScale::of(family, codec);
                assert_eq!(scale.value(1), scale.worst, "{family:?} {codec:?}");
                assert_eq!(scale.value(100), scale.best, "{family:?} {codec:?}");
                for q in 1..100u8 {
                    assert!(
                        scale.quantizer(q + 1) <= scale.quantizer(q),
                        "{family:?} {codec:?}: q {} gives {}, q {q} gives {}",
                        q + 1,
                        scale.quantizer(q + 1),
                        scale.quantizer(q)
                    );
                }
                // The whole scale is used: quality 1 and 100 differ by at least 30 steps.
                assert!(scale.quantizer(1) >= scale.quantizer(100) + 30);
            }
        }
        // The documented rows at quality 80.
        assert_eq!(
            QualityScale::of(EncoderFamily::Nvenc, VideoCodec::H264).value(80),
            21
        );
        assert_eq!(
            QualityScale::of(EncoderFamily::Nvenc, VideoCodec::Av1).value(80),
            27
        );
        assert_eq!(
            QualityScale::of(EncoderFamily::Amf, VideoCodec::H264).value(80),
            31
        );
    }

    #[test]
    fn invalid_settings_are_rejected() {
        let ok = EncoderSettings::new(
            EncoderFamily::Nvenc,
            output(1920, 1080, 60),
            RateControl::Quality(100),
        );
        assert!(ok.validate().is_ok());
        for rate in [
            RateControl::Quality(0),
            RateControl::Quality(101),
            RateControl::Bitrate(0),
        ] {
            assert!(
                EncoderSettings { rate, ..ok }.validate().is_err(),
                "{rate:?}"
            );
        }
        assert!(
            EncoderSettings {
                output: output(1921, 1080, 60),
                ..ok
            }
            .validate()
            .is_err()
        );
    }

    #[test]
    fn explicit_nvenc_presets_p1_to_p7_are_reachable() {
        for (preset, expected) in NvencPreset::ALL
            .into_iter()
            .zip(["p1", "p2", "p3", "p4", "p5", "p6", "p7"])
        {
            assert_eq!(NvencPreset::parse(expected), Some(preset));
            let settings = EncoderSettings {
                nvenc_preset: Some(preset),
                ..EncoderSettings::new(
                    EncoderFamily::Nvenc,
                    output(1920, 1080, 60),
                    RateControl::Bitrate(4_938_666),
                )
            };
            let options = settings.options();
            assert!(
                pairs(&options).contains(&("preset", expected)),
                "{preset:?}"
            );
        }
        assert_eq!(NvencPreset::parse("p0"), None);
        assert_eq!(NvencPreset::parse("p8"), None);
    }
}
