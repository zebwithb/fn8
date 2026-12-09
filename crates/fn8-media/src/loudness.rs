//! ITU-R BS.1770-4 loudness measurement and AAC clip audio normalization.

use std::collections::VecDeque;
use std::f64::consts::PI;
use std::ptr;
use std::sync::Arc;

use fn8_types::Ticks;
use fn8_types::media::{AudioChunk, AudioCodec, AudioStreamInfo, ClipPackets, Packet};
use rsmpeg::ffi;

use crate::aac::AacEncoder;
use crate::error::{MediaError, ffmpeg_err};

/// Default integrated loudness target in LUFS.
pub const DEFAULT_TARGET_LUFS: f64 = -16.0;

/// Default sample-peak ceiling after gain in dBFS.
pub const DEFAULT_PEAK_CEILING_DBFS: f64 = -1.0;

/// Absolute gating threshold in LUFS (ITU-R BS.1770-4).
const ABSOLUTE_GATE_LUFS: f64 = -70.0;

/// Relative gating offset in LU below the ungated loudness above the absolute gate.
const RELATIVE_GATE_OFFSET_LU: f64 = 10.0;

/// Minimum gain applied by [`normalize_audio`] in dB.
const MIN_GAIN_DB: f64 = -20.0;

/// Maximum gain applied by [`normalize_audio`] in dB.
const MAX_GAIN_DB: f64 = 30.0;

/// Deadband around 0 dB within which [`normalize_audio`] leaves packets untouched.
const GAIN_DEADBAND_DB: f64 = 0.5;

/// Target integrated loudness and peak ceiling for [`normalize_audio`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LoudnessTarget {
    /// Target integrated loudness in LUFS (default [`DEFAULT_TARGET_LUFS`], `-16.0`).
    pub target_lufs: f64,
    /// Maximum allowed sample peak in dBFS after gain (default [`DEFAULT_PEAK_CEILING_DBFS`], `-1.0`).
    pub peak_ceiling_dbfs: f64,
}

impl Default for LoudnessTarget {
    fn default() -> Self {
        Self {
            target_lufs: DEFAULT_TARGET_LUFS,
            peak_ceiling_dbfs: DEFAULT_PEAK_CEILING_DBFS,
        }
    }
}

impl LoudnessTarget {
    /// Creates a loudness target with `target_lufs` and `peak_ceiling_dbfs`.
    pub const fn new(target_lufs: f64, peak_ceiling_dbfs: f64) -> Self {
        Self {
            target_lufs,
            peak_ceiling_dbfs,
        }
    }
}

/// Summary returned by [`normalize_audio`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LoudnessReport {
    /// Measured integrated loudness (ITU-R BS.1770-4) in LUFS, or [`f64::NEG_INFINITY`] for silence.
    pub measured_lufs: f64,
    /// Measured sample peak of the decoded audio in dBFS, or [`f64::NEG_INFINITY`] for digital zero.
    pub peak_dbfs: f64,
    /// Gain in dB (`0.0` when `applied` is `false`).
    pub gain_db: f64,
    /// `true` when `gain_db` was applied and `clip.audio` was re-encoded.
    pub applied: bool,
}

/// Normalizes the AAC audio track of `clip` in place to `target`.
///
/// Decodes `clip.audio` with FFmpeg's `aac` decoder, measures integrated loudness
/// (ITU-R BS.1770-4) and sample peak, computes one clip-wide gain clamped to
/// `-20.0..=+30.0` dB and `target.peak_ceiling_dbfs`, and re-encodes with [`AacEncoder`]
/// at the same bitrate while preserving each packet's QPC `time`.
///
/// Leaves `clip.audio` unchanged (`applied = false`, `gain_db = 0.0`) when `clip.audio`
/// is empty, when the measured loudness is below `-70.0` LUFS, or when the computed gain
/// is within `0.5` dB of `0.0`.
pub fn normalize_audio(
    clip: &mut ClipPackets,
    target: LoudnessTarget,
) -> Result<LoudnessReport, MediaError> {
    if !target.target_lufs.is_finite() || !target.peak_ceiling_dbfs.is_finite() {
        return Err(MediaError::InvalidConfig(format!(
            "non-finite loudness target: target_lufs={}, peak_ceiling_dbfs={}",
            target.target_lufs, target.peak_ceiling_dbfs
        )));
    }

    if clip.audio.is_empty() {
        return Ok(LoudnessReport {
            measured_lufs: f64::NEG_INFINITY,
            peak_dbfs: f64::NEG_INFINITY,
            gain_db: 0.0,
            applied: false,
        });
    }

    let Some(a_info) = clip.info.audio.clone() else {
        return Err(MediaError::MissingAudioInfo);
    };
    validate_audio_info(&a_info)?;

    let decoded = decode_aac_packets(&a_info, &clip.audio)?;
    if decoded.samples.is_empty() {
        return Ok(LoudnessReport {
            measured_lufs: f64::NEG_INFINITY,
            peak_dbfs: f64::NEG_INFINITY,
            gain_db: 0.0,
            applied: false,
        });
    }

    let (measured_lufs, peak_dbfs) =
        measure_loudness(&decoded.samples, a_info.sample_rate, a_info.channels)?;

    let Some(gain_db) = compute_gain_db(measured_lufs, peak_dbfs, target) else {
        return Ok(LoudnessReport {
            measured_lufs,
            peak_dbfs,
            gain_db: 0.0,
            applied: false,
        });
    };

    let reencoded = reencode_with_gain(
        &a_info,
        decoded,
        gain_db,
        target.peak_ceiling_dbfs,
        peak_dbfs,
    )?;
    clip.info.audio = Some(reencoded.0);
    clip.audio = reencoded.1;

    Ok(LoudnessReport {
        measured_lufs,
        peak_dbfs,
        gain_db,
        applied: true,
    })
}

/// Measures ITU-R BS.1770-4 integrated loudness (LUFS) and sample peak (dBFS) on
/// interleaved `f32` PCM `samples`.
///
/// Returns `(measured_lufs, peak_dbfs)`. Silent input yields [`f64::NEG_INFINITY`] for
/// the corresponding metric.
pub fn measure_loudness(
    samples: &[f32],
    sample_rate: u32,
    channels: u16,
) -> Result<(f64, f64), MediaError> {
    if sample_rate < 8_000 || sample_rate > i32::MAX as u32 {
        return Err(MediaError::InvalidConfig(format!(
            "unsupported sample rate for loudness measurement: {sample_rate}"
        )));
    }
    if channels == 0 || channels > 8 {
        return Err(MediaError::InvalidConfig(format!(
            "unsupported channel count for loudness measurement: {channels} (expected 1..=8)"
        )));
    }
    let ch = usize::from(channels);
    if !samples.len().is_multiple_of(ch) {
        return Err(MediaError::InvalidConfig(format!(
            "sample slice length {} is not a multiple of {ch} channels",
            samples.len()
        )));
    }

    let total_frames = samples.len() / ch;
    if total_frames == 0 {
        return Ok((f64::NEG_INFINITY, f64::NEG_INFINITY));
    }

    let (stage1, stage2) = k_weight_coeffs(sample_rate);
    let mut max_abs = 0.0_f64;

    // Fast single-pass path for stereo at standard 10 Hz-divisible rates (e.g. 48 kHz):
    // avoids iterator/function-call overhead so 30 s audio stays fast even in debug builds.
    if ch == 2 && sample_rate.is_multiple_of(10) {
        let step_frames = (sample_rate / 10) as usize;
        let block_frames = step_frames * 4;
        if total_frames < block_frames {
            let mut i = 0;
            while i < samples.len() {
                let s = samples[i];
                if s.is_finite() {
                    let a = f64::from(s).abs();
                    if a > max_abs {
                        max_abs = a;
                    }
                }
                i += 1;
            }
            let peak_dbfs = if max_abs > 0.0 {
                20.0 * max_abs.log10()
            } else {
                f64::NEG_INFINITY
            };
            return Ok((f64::NEG_INFINITY, peak_dbfs));
        }

        let num_sub = total_frames / step_frames;
        let mut sub_blocks = Vec::with_capacity(num_sub);
        let (b10, b11, b12, a11, a12) = (stage1.b0, stage1.b1, stage1.b2, stage1.a1, stage1.a2);
        let (b20, b21, b22, a21, a22) = (stage2.b0, stage2.b1, stage2.b2, stage2.a1, stage2.a2);
        let (mut l1_w1, mut l1_w2, mut l2_w1, mut l2_w2) = (0.0_f64, 0.0, 0.0, 0.0);
        let (mut r1_w1, mut r1_w2, mut r2_w1, mut r2_w2) = (0.0_f64, 0.0, 0.0, 0.0);

        let (pairs, _) = samples.as_chunks::<2>();
        for sub_pairs in pairs.chunks_exact(step_frames) {
            let mut sum = 0.0_f64;
            for &[sl, sr] in sub_pairs {
                let xl = if sl.is_finite() {
                    let v = f64::from(sl);
                    let a = v.abs();
                    if a > max_abs {
                        max_abs = a;
                    }
                    v
                } else {
                    0.0
                };
                let xr = if sr.is_finite() {
                    let v = f64::from(sr);
                    let a = v.abs();
                    if a > max_abs {
                        max_abs = a;
                    }
                    v
                } else {
                    0.0
                };

                let l1_w0 = xl - a11 * l1_w1 - a12 * l1_w2;
                let l1_y = b10 * l1_w0 + b11 * l1_w1 + b12 * l1_w2;
                l1_w2 = l1_w1;
                l1_w1 = l1_w0;
                let l2_w0 = l1_y - a21 * l2_w1 - a22 * l2_w2;
                let yl = b20 * l2_w0 + b21 * l2_w1 + b22 * l2_w2;
                l2_w2 = l2_w1;
                l2_w1 = l2_w0;

                let r1_w0 = xr - a11 * r1_w1 - a12 * r1_w2;
                let r1_y = b10 * r1_w0 + b11 * r1_w1 + b12 * r1_w2;
                r1_w2 = r1_w1;
                r1_w1 = r1_w0;
                let r2_w0 = r1_y - a21 * r2_w1 - a22 * r2_w2;
                let yr = b20 * r2_w0 + b21 * r2_w1 + b22 * r2_w2;
                r2_w2 = r2_w1;
                r2_w1 = r2_w0;

                sum += yl * yl + yr * yr;
            }
            sub_blocks.push(sum);
        }
        // Check peak on any trailing partial sub-block (< 100 ms).
        for &s in &samples[num_sub * step_frames * 2..] {
            if s.is_finite() {
                let a = f64::from(s).abs();
                if a > max_abs {
                    max_abs = a;
                }
            }
        }

        let peak_dbfs = if max_abs > 0.0 {
            20.0 * max_abs.log10()
        } else {
            f64::NEG_INFINITY
        };
        let inv_block = 1.0 / (block_frames as f64);
        let block_energies: Vec<f64> = sub_blocks
            .windows(4)
            .map(|w| (w[0] + w[1] + w[2] + w[3]) * inv_block)
            .collect();
        return Ok((gated_loudness_lufs(&block_energies), peak_dbfs));
    }

    for &s in samples {
        if s.is_finite() {
            let a = f64::from(s).abs();
            if a > max_abs {
                max_abs = a;
            }
        }
    }
    let peak_dbfs = if max_abs > 0.0 {
        20.0 * max_abs.log10()
    } else {
        f64::NEG_INFINITY
    };

    let weights = channel_weights(channels);
    let mut filters: Vec<(Biquad, Biquad)> = (0..ch)
        .map(|_| (Biquad::new(stage1), Biquad::new(stage2)))
        .collect();

    let block_energies = if sample_rate.is_multiple_of(10) {
        let step_frames = (sample_rate / 10) as usize;
        let block_frames = step_frames * 4;
        if total_frames < block_frames {
            return Ok((f64::NEG_INFINITY, peak_dbfs));
        }

        let mut sub_blocks = Vec::with_capacity(total_frames / step_frames);
        for chunk in samples.chunks_exact(step_frames * ch) {
            let mut sum = 0.0_f64;
            for frame in chunk.chunks_exact(ch) {
                sum += filter_and_weight_frame(frame, &mut filters, &weights);
            }
            sub_blocks.push(sum);
        }

        let inv_block = 1.0 / (block_frames as f64);
        sub_blocks
            .windows(4)
            .map(|w| (w[0] + w[1] + w[2] + w[3]) * inv_block)
            .collect::<Vec<f64>>()
    } else {
        let block_frames = ((u64::from(sample_rate) * 4) / 10) as usize;
        if total_frames < block_frames || block_frames == 0 {
            return Ok((f64::NEG_INFINITY, peak_dbfs));
        }
        let mut prefix = Vec::with_capacity(total_frames + 1);
        prefix.push(0.0_f64);
        let mut acc = 0.0_f64;
        for frame in samples.chunks_exact(ch) {
            acc += filter_and_weight_frame(frame, &mut filters, &weights);
            prefix.push(acc);
        }
        let inv_block = 1.0 / (block_frames as f64);
        let mut blocks = Vec::new();
        let mut step_idx = 0u64;
        loop {
            let start = ((step_idx * u64::from(sample_rate)) / 10) as usize;
            let end = start + block_frames;
            if end > total_frames {
                break;
            }
            blocks.push((prefix[end] - prefix[start]) * inv_block);
            step_idx += 1;
        }
        blocks
    };

    let integrated_lufs = gated_loudness_lufs(&block_energies);
    Ok((integrated_lufs, peak_dbfs))
}

/// Computes the gain in dB according to the WP-A3 rules, or `None` when no gain should be applied.
fn compute_gain_db(measured_lufs: f64, peak_dbfs: f64, target: LoudnessTarget) -> Option<f64> {
    if !measured_lufs.is_finite() || measured_lufs < ABSOLUTE_GATE_LUFS {
        return None;
    }
    let desired_db = target.target_lufs - measured_lufs;
    let max_for_peak_db = if peak_dbfs.is_finite() {
        target.peak_ceiling_dbfs - peak_dbfs
    } else {
        f64::INFINITY
    };
    let gain_db = desired_db
        .min(max_for_peak_db)
        .clamp(MIN_GAIN_DB, MAX_GAIN_DB);
    if gain_db.abs() <= GAIN_DEADBAND_DB {
        return None;
    }
    Some(gain_db)
}

/// The coefficients of one biquad section (normalized: `a0 = 1`).
#[derive(Clone, Copy)]
pub(crate) struct BiquadCoeffs {
    pub(crate) b0: f64,
    pub(crate) b1: f64,
    pub(crate) b2: f64,
    pub(crate) a1: f64,
    pub(crate) a2: f64,
}

/// One biquad section in direct form II, with its state.
#[derive(Clone, Copy)]
pub(crate) struct Biquad {
    c: BiquadCoeffs,
    w1: f64,
    w2: f64,
}

impl Biquad {
    /// A section with `c` and an empty state.
    pub(crate) const fn new(c: BiquadCoeffs) -> Self {
        Self {
            c,
            w1: 0.0,
            w2: 0.0,
        }
    }

    /// Returns the section's normalized coefficients.
    #[inline]
    pub(crate) const fn coeffs(&self) -> BiquadCoeffs {
        self.c
    }

    /// Returns the internal delay state `(w1, w2)`.
    #[inline]
    pub(crate) const fn state(&self) -> (f64, f64) {
        (self.w1, self.w2)
    }

    /// Replaces the internal delay state `(w1, w2)`.
    #[inline]
    pub(crate) fn set_state(&mut self, w1: f64, w2: f64) {
        self.w1 = w1;
        self.w2 = w2;
    }

    /// True when the delay state has decayed below `1e-30`, so further zero input produces
    /// negligible output (below -600 dBFS).
    #[inline]
    pub(crate) fn is_settled(&self) -> bool {
        self.w1.abs() < 1e-30 && self.w2.abs() < 1e-30
    }

    /// Zeros the delay state after settling.
    #[inline]
    pub(crate) fn clear_state(&mut self) {
        self.w1 = 0.0;
        self.w2 = 0.0;
    }

    /// Filters one sample.
    #[inline]
    pub(crate) fn process(&mut self, x: f64) -> f64 {
        let w0 = x - self.c.a1 * self.w1 - self.c.a2 * self.w2;
        let y = self.c.b0 * w0 + self.c.b1 * self.w1 + self.c.b2 * self.w2;
        self.w2 = self.w1;
        self.w1 = w0;
        y
    }
}

#[inline]
fn filter_and_weight_frame(
    frame: &[f32],
    filters: &mut [(Biquad, Biquad)],
    weights: &[f64],
) -> f64 {
    let mut sum = 0.0_f64;
    for ((&sample, (s1, s2)), &g) in frame.iter().zip(filters.iter_mut()).zip(weights.iter()) {
        let x = if sample.is_finite() {
            f64::from(sample)
        } else {
            0.0
        };
        let y = s2.process(s1.process(x));
        if g > 0.0 {
            sum += g * y * y;
        }
    }
    sum
}

/// ITU-R BS.1770-4 Stage 1 (acoustic head high-shelf) and Stage 2 (RLB high-pass) coefficients.
pub(crate) fn k_weight_coeffs(sample_rate: u32) -> (BiquadCoeffs, BiquadCoeffs) {
    if sample_rate == 48_000 {
        // Exact ITU-R BS.1770-4 Table 1 coefficients for 48 kHz.
        let stage1 = BiquadCoeffs {
            b0: 1.535_124_859_586_97,
            b1: -2.691_696_189_406_38,
            b2: 1.198_392_810_852_85,
            a1: -1.690_659_293_182_41,
            a2: 0.732_480_774_215_85,
        };
        let stage2 = BiquadCoeffs {
            b0: 1.0,
            b1: -2.0,
            b2: 1.0,
            a1: -1.990_047_454_833_98,
            a2: 0.990_072_250_366_21,
        };
        return (stage1, stage2);
    }

    let fs = f64::from(sample_rate);

    // Analytical bilinear design matching ITU-R BS.1770-4 / libebur128 for arbitrary sample rates.
    let f0_1 = 1_681.974_450_955_533_f64;
    let g_db = 3.999_843_853_973_347_f64;
    let q_1 = 0.707_175_236_955_419_6_f64;
    let k1 = (PI * f0_1 / fs).tan();
    let vh = 10.0_f64.powf(g_db / 20.0);
    let vb = vh.powf(0.499_666_774_154_541_6);
    let a0_1 = 1.0 + k1 / q_1 + k1 * k1;
    let stage1 = BiquadCoeffs {
        b0: (vh + vb * k1 / q_1 + k1 * k1) / a0_1,
        b1: 2.0 * (k1 * k1 - vh) / a0_1,
        b2: (vh - vb * k1 / q_1 + k1 * k1) / a0_1,
        a1: 2.0 * (k1 * k1 - 1.0) / a0_1,
        a2: (1.0 - k1 / q_1 + k1 * k1) / a0_1,
    };

    let f0_2 = 38.135_470_876_024_44_f64;
    let q_2 = 0.500_327_037_323_877_3_f64;
    let k2 = (PI * f0_2 / fs).tan();
    let a0_2 = 1.0 + k2 / q_2 + k2 * k2;
    // Preserve the 48 kHz passband normalization factor from BS.1770-4 Table 1.
    let k2_48k = (PI * f0_2 / 48_000.0).tan();
    let a0_48k = 1.0 + k2_48k / q_2 + k2_48k * k2_48k;
    let scale = a0_48k / a0_2;
    let stage2 = BiquadCoeffs {
        b0: scale,
        b1: -2.0 * scale,
        b2: scale,
        a1: 2.0 * (k2 * k2 - 1.0) / a0_2,
        a2: (1.0 - k2 / q_2 + k2 * k2) / a0_2,
    };

    (stage1, stage2)
}

/// ITU-R BS.1770-4 channel weights $G_i$ for standard FFmpeg channel layouts.
fn channel_weights(channels: u16) -> Vec<f64> {
    const SURROUND_WEIGHT: f64 = 1.412_537_544_622_754_4; // 10^(1.5 / 10) (~1.41 in BS.1770-4)
    match channels {
        1 => vec![1.0],
        2 => vec![1.0, 1.0],
        3 => vec![1.0, 1.0, 1.0],
        4 => vec![1.0, 1.0, SURROUND_WEIGHT, SURROUND_WEIGHT],
        5 => vec![1.0, 1.0, 1.0, SURROUND_WEIGHT, SURROUND_WEIGHT],
        // 5.1 (L, R, C, LFE, Ls, Rs): LFE has weight 0.
        6 => vec![1.0, 1.0, 1.0, 0.0, SURROUND_WEIGHT, SURROUND_WEIGHT],
        7 => vec![
            1.0,
            1.0,
            1.0,
            0.0,
            SURROUND_WEIGHT,
            SURROUND_WEIGHT,
            SURROUND_WEIGHT,
        ],
        8 => vec![
            1.0,
            1.0,
            1.0,
            0.0,
            SURROUND_WEIGHT,
            SURROUND_WEIGHT,
            SURROUND_WEIGHT,
            SURROUND_WEIGHT,
        ],
        _ => vec![1.0; usize::from(channels)],
    }
}

/// Applies the ITU-R BS.1770-4 absolute (-70 LUFS) and relative (-10 LU) gates.
pub(crate) fn gated_loudness_lufs(block_energies: &[f64]) -> f64 {
    if block_energies.is_empty() {
        return f64::NEG_INFINITY;
    }

    let abs_energy_threshold = 10.0_f64.powf((ABSOLUTE_GATE_LUFS + 0.691) / 10.0);

    let mut abs_sum = 0.0_f64;
    let mut abs_count = 0usize;
    for &z in block_energies {
        if z > abs_energy_threshold {
            abs_sum += z;
            abs_count += 1;
        }
    }
    if abs_count == 0 {
        return f64::NEG_INFINITY;
    }

    let z_abs_mean = abs_sum / (abs_count as f64);
    let gamma_r = -0.691 + 10.0 * z_abs_mean.log10() - RELATIVE_GATE_OFFSET_LU;
    let rel_threshold_lufs = gamma_r.max(ABSOLUTE_GATE_LUFS);
    let rel_energy_threshold = 10.0_f64.powf((rel_threshold_lufs + 0.691) / 10.0);

    let mut rel_sum = 0.0_f64;
    let mut rel_count = 0usize;
    for &z in block_energies {
        if z > rel_energy_threshold {
            rel_sum += z;
            rel_count += 1;
        }
    }
    if rel_count == 0 {
        return f64::NEG_INFINITY;
    }

    -0.691 + 10.0 * (rel_sum / (rel_count as f64)).log10()
}

fn validate_audio_info(info: &AudioStreamInfo) -> Result<(), MediaError> {
    if info.sample_rate == 0 || info.sample_rate > i32::MAX as u32 {
        return Err(MediaError::InvalidConfig(format!(
            "invalid audio sample rate {}",
            info.sample_rate
        )));
    }
    if info.channels == 0 || info.channels > 8 {
        return Err(MediaError::InvalidConfig(format!(
            "invalid audio channel count {} (expected 1..=8)",
            info.channels
        )));
    }
    if info.time_base.num <= 0 || info.time_base.den <= 0 {
        return Err(MediaError::InvalidConfig(format!(
            "invalid audio time_base {}/{}",
            info.time_base.num, info.time_base.den
        )));
    }
    Ok(())
}

pub(crate) struct DecodedAudio {
    /// Interleaved `f32` samples across all decoded frames.
    pub(crate) samples: Vec<f32>,
    /// `(frame_qpc_time, nb_samples_per_channel)` for each decoded frame.
    frame_spans: Vec<(Ticks, usize)>,
}

struct DecoderGuard {
    ctx: *mut ffi::AVCodecContext,
    frame: *mut ffi::AVFrame,
    pkt: *mut ffi::AVPacket,
}

impl Drop for DecoderGuard {
    fn drop(&mut self) {
        // SAFETY: Pointers are either null or owned allocations from FFmpeg `av_*_alloc*`.
        unsafe {
            ffi::av_packet_free(&raw mut self.pkt);
            ffi::av_frame_free(&raw mut self.frame);
            ffi::avcodec_free_context(&raw mut self.ctx);
        }
    }
}

/// Decodes raw AAC-LC packets into interleaved `f32` samples while tracking each packet's QPC `time`.
pub(crate) fn decode_aac_packets(
    info: &AudioStreamInfo,
    packets: &[Arc<Packet>],
) -> Result<DecodedAudio, MediaError> {
    // SAFETY: `c"aac"` is a valid C string; reads FFmpeg's static codec registry.
    let mut codec = unsafe { ffi::avcodec_find_decoder_by_name(c"aac".as_ptr()) };
    if codec.is_null() {
        let codec_id = match info.codec {
            AudioCodec::AacLc => ffi::AV_CODEC_ID_AAC,
        };
        // SAFETY: Static codec lookup by ID.
        codec = unsafe { ffi::avcodec_find_decoder(codec_id) };
    }
    if codec.is_null() {
        return Err(MediaError::ComponentNotFound("decoder 'aac'"));
    }

    let guard = DecoderGuard {
        // SAFETY: `codec` is non-null; returns owned `AVCodecContext` or null.
        ctx: unsafe { ffi::avcodec_alloc_context3(codec) },
        // SAFETY: Returns owned `AVFrame` or null.
        frame: unsafe { ffi::av_frame_alloc() },
        // SAFETY: Returns owned `AVPacket` or null.
        pkt: unsafe { ffi::av_packet_alloc() },
    };
    if guard.ctx.is_null() || guard.frame.is_null() || guard.pkt.is_null() {
        return Err(MediaError::InvalidConfig(
            "FFmpeg allocation for the AAC decoder failed".into(),
        ));
    }

    if !info.extradata.is_empty() {
        let alloc_len = info.extradata.len() + ffi::AV_INPUT_BUFFER_PADDING_SIZE as usize;
        // SAFETY: `av_mallocz` allocates zeroed memory freed by `avcodec_free_context`.
        let buf = unsafe { ffi::av_mallocz(alloc_len) }.cast::<u8>();
        if buf.is_null() {
            return Err(MediaError::InvalidConfig(
                "av_mallocz failed for AAC decoder extradata".into(),
            ));
        }
        // SAFETY: `guard.ctx` is valid and unopened; `buf` has `info.extradata.len()` writable bytes.
        unsafe {
            ptr::copy_nonoverlapping(info.extradata.as_ptr(), buf, info.extradata.len());
            (*guard.ctx).extradata = buf;
            (*guard.ctx).extradata_size = info.extradata.len() as i32;
        }
    }

    // SAFETY: `guard.ctx` is valid, owned, and unopened.
    let open_ret = unsafe {
        (*guard.ctx).sample_rate = info.sample_rate as i32;
        ffi::av_channel_layout_default(&raw mut (*guard.ctx).ch_layout, i32::from(info.channels));
        (*guard.ctx).pkt_timebase = ffi::AVRational {
            num: info.time_base.num,
            den: info.time_base.den,
        };
        ffi::avcodec_open2(guard.ctx, codec, ptr::null_mut())
    };
    if open_ret < 0 {
        return Err(ffmpeg_err("avcodec_open2(aac decoder)", open_ret));
    }

    let ch = usize::from(info.channels);
    let mut samples = Vec::with_capacity(packets.len() * 1024 * ch);
    let mut frame_spans = Vec::with_capacity(packets.len());
    let mut pending_times: VecDeque<Ticks> = VecDeque::with_capacity(4);
    let mut fallback_next_time = packets[0].time;

    for pkt in packets {
        pending_times.push_back(pkt.time);

        // SAFETY: `av_new_packet` allocates a padded buffer in `guard.pkt`, copied from
        // `pkt.data`, sent to `guard.ctx`, and immediately unreferenced.
        let send_ret = unsafe {
            let alloc_ret = ffi::av_new_packet(guard.pkt, pkt.data.len() as i32);
            if alloc_ret < 0 {
                return Err(ffmpeg_err("av_new_packet(aac decode)", alloc_ret));
            }
            if !pkt.data.is_empty() {
                ptr::copy_nonoverlapping(pkt.data.as_ptr(), (*guard.pkt).data, pkt.data.len());
            }
            (*guard.pkt).pts = pkt.pts;
            (*guard.pkt).dts = pkt.dts;
            (*guard.pkt).duration = pkt.duration;
            let r = ffi::avcodec_send_packet(guard.ctx, guard.pkt);
            ffi::av_packet_unref(guard.pkt);
            r
        };
        if send_ret < 0 {
            return Err(ffmpeg_err("avcodec_send_packet(aac decode)", send_ret));
        }

        drain_decoded_frames(
            &guard,
            info.sample_rate,
            ch,
            &mut pending_times,
            &mut fallback_next_time,
            &mut samples,
            &mut frame_spans,
        )?;
    }

    // Flush the decoder.
    // SAFETY: Passing NULL flushes any buffered frames in `guard.ctx`.
    let flush_ret = unsafe { ffi::avcodec_send_packet(guard.ctx, ptr::null()) };
    if flush_ret < 0 && flush_ret != ffi::AVERROR_EOF {
        return Err(ffmpeg_err(
            "avcodec_send_packet(aac decode flush)",
            flush_ret,
        ));
    }
    drain_decoded_frames(
        &guard,
        info.sample_rate,
        ch,
        &mut pending_times,
        &mut fallback_next_time,
        &mut samples,
        &mut frame_spans,
    )?;

    Ok(DecodedAudio {
        samples,
        frame_spans,
    })
}

fn drain_decoded_frames(
    guard: &DecoderGuard,
    sample_rate: u32,
    expected_channels: usize,
    pending_times: &mut VecDeque<Ticks>,
    fallback_next_time: &mut Ticks,
    samples: &mut Vec<f32>,
    frame_spans: &mut Vec<(Ticks, usize)>,
) -> Result<(), MediaError> {
    let eagain = ffi::AVERROR(ffi::EAGAIN);
    loop {
        // SAFETY: `guard.ctx` and `guard.frame` are valid and owned by `guard`.
        let ret = unsafe { ffi::avcodec_receive_frame(guard.ctx, guard.frame) };
        if ret == eagain || ret == ffi::AVERROR_EOF {
            return Ok(());
        }
        if ret < 0 {
            return Err(ffmpeg_err("avcodec_receive_frame(aac decode)", ret));
        }

        // SAFETY: `guard.frame` holds a valid decoded audio frame until `av_frame_unref`.
        let frame_res = unsafe {
            let f = guard.frame;
            let nb_samples = (*f).nb_samples.max(0) as usize;
            let got_ch = (*f).ch_layout.nb_channels.max(0) as usize;
            let fmt = (*f).format;

            if got_ch != expected_channels {
                ffi::av_frame_unref(f);
                return Err(MediaError::InvalidConfig(format!(
                    "AAC decoder produced {got_ch} channels, expected {expected_channels}"
                )));
            }

            if nb_samples > 0 {
                samples.reserve(nb_samples * expected_channels);
                match fmt {
                    ffi::AV_SAMPLE_FMT_FLTP => {
                        let planes =
                            std::slice::from_raw_parts((*f).extended_data, expected_channels);
                        if expected_channels == 2 {
                            let l = std::slice::from_raw_parts(planes[0].cast::<f32>(), nb_samples);
                            let r = std::slice::from_raw_parts(planes[1].cast::<f32>(), nb_samples);
                            let base = samples.len();
                            samples.resize(base + nb_samples * 2, 0.0);
                            let (pairs, _) = samples[base..].as_chunks_mut::<2>();
                            for (dst, (&sl, &sr)) in pairs.iter_mut().zip(l.iter().zip(r.iter())) {
                                *dst = [sl, sr];
                            }
                        } else {
                            let base = samples.len();
                            samples.resize(base + nb_samples * expected_channels, 0.0);
                            let dst = &mut samples[base..];
                            let mut c = 0;
                            while c < expected_channels {
                                let p =
                                    std::slice::from_raw_parts(planes[c].cast::<f32>(), nb_samples);
                                let mut i = 0;
                                while i < nb_samples {
                                    dst[i * expected_channels + c] = p[i];
                                    i += 1;
                                }
                                c += 1;
                            }
                        }
                    }
                    ffi::AV_SAMPLE_FMT_FLT => {
                        let interleaved = std::slice::from_raw_parts(
                            (*f).data[0].cast::<f32>(),
                            nb_samples * expected_channels,
                        );
                        samples.extend_from_slice(interleaved);
                    }
                    other => {
                        ffi::av_frame_unref(f);
                        return Err(MediaError::InvalidConfig(format!(
                            "unexpected AAC decoder sample format {other}"
                        )));
                    }
                }
            }

            ffi::av_frame_unref(f);
            nb_samples
        };

        if frame_res > 0 {
            let frame_time = pending_times.pop_front().unwrap_or(*fallback_next_time);
            let dur_ticks = (i128::from(frame_res as u64) * i128::from(Ticks::PER_SECOND))
                / i128::from(sample_rate);
            *fallback_next_time = frame_time + Ticks(dur_ticks as i64);
            frame_spans.push((frame_time, frame_res));
        }
    }
}

fn reencode_with_gain(
    info: &AudioStreamInfo,
    mut decoded: DecodedAudio,
    gain_db: f64,
    peak_ceiling_dbfs: f64,
    measured_peak_dbfs: f64,
) -> Result<(AudioStreamInfo, Vec<Arc<Packet>>), MediaError> {
    let mut encoder = AacEncoder::new_fast(info.sample_rate, info.channels, info.bitrate)?;
    let new_info = encoder.info();

    let gain_linear = 10.0_f64.powf(gain_db / 20.0);
    let ceiling_linear = 10.0_f64.powf(peak_ceiling_dbfs / 20.0);
    let mut max_f32 = ceiling_linear as f32;
    if f64::from(max_f32) > ceiling_linear {
        max_f32 = max_f32.next_down();
    }
    let min_f32 = -max_f32;
    let enforce_ceiling =
        !measured_peak_dbfs.is_finite() || measured_peak_dbfs + gain_db <= peak_ceiling_dbfs + 1e-9;

    // Scale all decoded samples in place in a single tight loop.
    let buf = decoded.samples.as_mut_slice();
    if enforce_ceiling {
        for p in buf.iter_mut() {
            let s = *p;
            let mut v = if s.is_finite() {
                (f64::from(s) * gain_linear) as f32
            } else {
                0.0
            };
            if v > max_f32 {
                v = max_f32;
            } else if v < min_f32 {
                v = min_f32;
            }
            *p = v;
        }
    } else {
        for p in buf.iter_mut() {
            let s = *p;
            *p = if s.is_finite() {
                (f64::from(s) * gain_linear) as f32
            } else {
                0.0
            };
        }
    }

    let ch = usize::from(info.channels);
    let mut out_packets = Vec::with_capacity(decoded.frame_spans.len() + 1);

    // Coalesce contiguous frames whose QPC timestamps follow sample progression cleanly
    // so continuous clips encode with zero per-frame `Vec` copies, while still splitting
    // if an audio discontinuity occurred.
    let sr = i128::from(info.sample_rate);
    let mut run_start_sample = 0usize;
    let mut run_frames = 0usize;
    let mut run_time = decoded.frame_spans[0].0;

    for &(frame_time, nb_samples) in &decoded.frame_spans {
        if run_frames > 0 {
            let expected_offset =
                (i128::from(run_frames as u64) * i128::from(Ticks::PER_SECOND)) / sr;
            let expected_time = run_time + Ticks(expected_offset as i64);
            if (frame_time - expected_time).0.abs() > 1 {
                let end_sample = run_start_sample + run_frames * ch;
                let chunk = AudioChunk {
                    time: run_time,
                    sample_rate: info.sample_rate,
                    channels: info.channels,
                    samples: decoded.samples[run_start_sample..end_sample].to_vec(),
                };
                out_packets.extend(encoder.encode(&chunk)?);
                run_start_sample = end_sample;
                run_frames = 0;
                run_time = frame_time;
            }
        } else {
            run_time = frame_time;
        }
        run_frames += nb_samples;
    }

    if run_frames > 0 {
        let samples = if run_start_sample == 0 && run_frames * ch == decoded.samples.len() {
            decoded.samples
        } else {
            decoded.samples[run_start_sample..run_start_sample + run_frames * ch].to_vec()
        };
        let chunk = AudioChunk {
            time: run_time,
            sample_rate: info.sample_rate,
            channels: info.channels,
            samples,
        };
        out_packets.extend(encoder.encode(&chunk)?);
    }

    out_packets.extend(encoder.flush()?);
    let arc_packets = out_packets.into_iter().map(Arc::new).collect();
    Ok((new_info, arc_packets))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gain_rules_silence_deadband_ceiling_and_range_caps() {
        let target = LoudnessTarget::default(); // -16 LUFS, -1 dBFS ceiling

        // Silence (< -70 LUFS) gets no gain.
        assert_eq!(
            compute_gain_db(f64::NEG_INFINITY, f64::NEG_INFINITY, target),
            None
        );
        assert_eq!(compute_gain_db(-70.1, -60.0, target), None);

        // Within 0.5 dB of 0 gets no gain.
        assert_eq!(compute_gain_db(-16.0, -10.0, target), None);
        assert_eq!(compute_gain_db(-16.5, -10.0, target), None);
        assert_eq!(compute_gain_db(-15.5, -10.0, target), None);

        // Quiet clip (-46 LUFS, peak -31 dBFS) gets +30 dB.
        let g = compute_gain_db(-46.0, -31.0, target).unwrap();
        assert!((g - 30.0).abs() < 1e-9);

        // Even quieter clip (-55 LUFS, peak -40 dBFS) caps at +30 dB.
        let g_cap = compute_gain_db(-55.0, -40.0, target).unwrap();
        assert!((g_cap - 30.0).abs() < 1e-9);

        // High peak (-30 LUFS, peak -5 dBFS) limits gain to +4 dB so peak <= -1 dBFS.
        let g_peak = compute_gain_db(-30.0, -5.0, target).unwrap();
        assert!((g_peak - 4.0).abs() < 1e-9);

        // Very loud clip (+10 LUFS) caps attenuation at -20 dB.
        let g_floor = compute_gain_db(10.0, 0.0, target).unwrap();
        assert!((g_floor - (-20.0)).abs() < 1e-9);
    }

    #[test]
    fn mono_and_non_ten_hz_paths_agree_with_stereo() {
        let sr = 48_000u32;
        let frames = 2 * sr as usize;
        let amp = 0.1_f32;
        let mut mono = Vec::with_capacity(frames);
        let mut stereo = Vec::with_capacity(frames * 2);
        for n in 0..frames {
            let s = amp * (std::f32::consts::TAU * 997.0 * (n as f32) / (sr as f32)).sin();
            mono.push(s);
            stereo.extend([s, s]);
        }
        let (l_mono, p_mono) = measure_loudness(&mono, sr, 1).unwrap();
        let (l_stereo, p_stereo) = measure_loudness(&stereo, sr, 2).unwrap();
        // Two identical stereo channels have twice the weighted energy (+3.0103 LU) of mono.
        assert!(((l_stereo - l_mono) - 3.0103).abs() < 0.02);
        assert!((p_mono - p_stereo).abs() < 1e-6);

        // Non-multiple-of-10 sample rate (e.g. 11,025 Hz) also measures cleanly.
        let sr_odd = 11_025u32;
        let mut odd_stereo = Vec::with_capacity(2 * sr_odd as usize * 2);
        for n in 0..(2 * sr_odd as usize) {
            let s = amp * (std::f32::consts::TAU * 997.0 * (n as f32) / (sr_odd as f32)).sin();
            odd_stereo.extend([s, s]);
        }
        let (l_odd, _) = measure_loudness(&odd_stereo, sr_odd, 2).unwrap();
        assert!((l_odd - l_stereo).abs() < 0.2);
    }
}
