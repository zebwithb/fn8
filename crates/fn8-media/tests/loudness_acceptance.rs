//! Acceptance tests for WP-A3: ITU-R BS.1770-4 loudness measurement and AAC clip normalization.

use std::f64::consts::TAU;
use std::ffi::{CStr, CString};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr;
use std::sync::Arc;

use bytes::Bytes;
use fn8_media::{
    AacEncoder, DEFAULT_AAC_BITRATE, LoudnessTarget, measure_loudness, mux_clip, normalize_audio,
    save_within_limit,
};
use fn8_types::Ticks;
use fn8_types::media::{
    AudioChunk, ClipPackets, Packet, Rational, StreamInfo, StreamKind, VideoCodec, VideoStreamInfo,
};
use rsmpeg::ffi;
use tempfile::TempDir;

const SAMPLE_RATE: u32 = 48_000;
const CHANNELS: u16 = 2;

/// Deterministic SplitMix64 uniform PRNG in `[-1.0, 1.0]`.
struct SplitMix64(u64);

impl SplitMix64 {
    fn next_f64(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        // 53-bit mantissa in [0, 1), mapped to [-1, 1).
        let unit = ((z >> 11) as f64) * (1.0 / ((1u64 << 53) as f64));
        unit * 2.0 - 1.0
    }
}

/// Paul Kellet's 1/f (-3 dB/octave) pink-noise filter state.
#[derive(Default)]
struct PinkFilter {
    b0: f64,
    b1: f64,
    b2: f64,
    b3: f64,
    b4: f64,
    b5: f64,
    b6: f64,
}

impl PinkFilter {
    fn process(&mut self, white: f64) -> f64 {
        self.b0 = 0.99886 * self.b0 + white * 0.0555179;
        self.b1 = 0.99332 * self.b1 + white * 0.0750759;
        self.b2 = 0.96900 * self.b2 + white * 0.1538520;
        self.b3 = 0.86650 * self.b3 + white * 0.3104856;
        self.b4 = 0.55000 * self.b4 + white * 0.5329522;
        self.b5 = -0.7616 * self.b5 - white * 0.0168980;
        let pink =
            self.b0 + self.b1 + self.b2 + self.b3 + self.b4 + self.b5 + self.b6 + white * 0.5362;
        self.b6 = white * 0.115926;
        pink * 0.11
    }
}

/// Signal 1: 5 s stereo 1 kHz sine wave at -23.0 dBFS sample peak.
fn make_1khz_sine_minus_23dbfs() -> Vec<f32> {
    let frames = 5 * SAMPLE_RATE as usize;
    let peak = 10.0_f64.powf(-23.0 / 20.0);
    let mut out = Vec::with_capacity(frames * usize::from(CHANNELS));
    for n in 0..frames {
        let s = (peak * (TAU * 1_000.0 * (n as f64) / f64::from(SAMPLE_RATE)).sin()) as f32;
        out.extend([s, s]);
    }
    out
}

/// Signal 2: 5 s deterministic stereo pink noise scaled to -30.0 dBFS RMS.
fn make_pink_noise_minus_30dbfs() -> Vec<f32> {
    let frames = 5 * SAMPLE_RATE as usize;
    let mut rng_l = SplitMix64(0x5EED_CAFE_1770_0001);
    let mut rng_r = SplitMix64(0x5EED_CAFE_1770_0002);
    let mut pink_l = PinkFilter::default();
    let mut pink_r = PinkFilter::default();

    let mut raw = Vec::with_capacity(frames * 2);
    let mut sum_sq = 0.0_f64;
    for _ in 0..frames {
        let l = pink_l.process(rng_l.next_f64());
        let r = pink_r.process(rng_r.next_f64());
        sum_sq += l * l + r * r;
        raw.push(l);
        raw.push(r);
    }
    let rms = (sum_sq / (raw.len() as f64)).sqrt();
    let target_rms = 10.0_f64.powf(-30.0 / 20.0);
    let scale = target_rms / rms;
    raw.into_iter().map(|x| (x * scale) as f32).collect()
}

/// Signal 3: 10 s of digital silence followed by 5 s of deterministic pink noise at -30.0 dBFS RMS.
fn make_10s_silence_then_5s_noise() -> Vec<f32> {
    let silence_samples = 10 * SAMPLE_RATE as usize * usize::from(CHANNELS);
    let noise = make_pink_noise_minus_30dbfs();
    let mut out = vec![0.0_f32; silence_samples];
    out.extend_from_slice(&noise);
    out
}

/// Encodes interleaved stereo 48 kHz PCM into AAC packets (fed in 10 ms WASAPI-sized chunks)
/// paired with a minimal valid H.264 video stream starting at `t0`.
fn build_clip_from_pcm(t0: Ticks, video_seconds: u32, samples: &[f32]) -> ClipPackets {
    let fps = 30u32;
    let (video_info, video_pkts) = encode_synthetic_h264(
        c"h264_mf",
        320,
        240,
        fps,
        fps,
        600_000,
        fps * video_seconds.max(1),
        t0,
    );

    let mut aac = AacEncoder::new(SAMPLE_RATE, CHANNELS, DEFAULT_AAC_BITRATE).expect("open AAC");
    let audio_info = aac.info();
    let ch = usize::from(CHANNELS);
    let chunk_frames = 480usize; // 10 ms
    let mut packets = Vec::new();
    let total_frames = samples.len() / ch;
    let mut frame_offset = 0usize;
    while frame_offset < total_frames {
        let take_frames = (total_frames - frame_offset).min(chunk_frames);
        let start_idx = frame_offset * ch;
        let end_idx = (frame_offset + take_frames) * ch;
        let chunk_time =
            t0 + Ticks(((frame_offset as i128) * i128::from(Ticks::PER_SECOND) / 48_000) as i64);
        let chunk = AudioChunk {
            time: chunk_time,
            sample_rate: SAMPLE_RATE,
            channels: CHANNELS,
            samples: samples[start_idx..end_idx].to_vec(),
        };
        packets.extend(aac.encode(&chunk).expect("encode AAC chunk"));
        frame_offset += take_frames;
    }
    packets.extend(aac.flush().expect("flush AAC"));

    ClipPackets {
        info: StreamInfo {
            video: video_info,
            audio: Some(audio_info),
        },
        video: video_pkts,
        audio: packets.into_iter().map(Arc::new).collect(),
    }
}

#[allow(clippy::too_many_arguments)]
fn encode_synthetic_h264(
    encoder_name: &CStr,
    width: u32,
    height: u32,
    fps: u32,
    gop_frames: u32,
    bitrate: u32,
    total_frames: u32,
    start_time: Ticks,
) -> (VideoStreamInfo, Vec<Arc<Packet>>) {
    // SAFETY: `encoder_name` is a valid C string; looks up static FFmpeg encoder descriptor.
    let codec = unsafe { ffi::avcodec_find_encoder_by_name(encoder_name.as_ptr()) };
    assert!(
        !codec.is_null(),
        "FFmpeg encoder {encoder_name:?} not found"
    );

    // SAFETY: `codec` is non-null; allocates owned FFmpeg structs.
    let mut ctx = unsafe { ffi::avcodec_alloc_context3(codec) };
    // SAFETY: Allocates owned `AVFrame`.
    let mut frame = unsafe { ffi::av_frame_alloc() };
    // SAFETY: Allocates owned `AVPacket`.
    let mut pkt = unsafe { ffi::av_packet_alloc() };
    assert!(!ctx.is_null() && !frame.is_null() && !pkt.is_null());

    // SAFETY: Configuring `ctx` before `avcodec_open2`.
    let open_ret = unsafe {
        (*ctx).width = width as i32;
        (*ctx).height = height as i32;
        (*ctx).pix_fmt = ffi::AV_PIX_FMT_NV12;
        (*ctx).time_base = ffi::AVRational {
            num: 1,
            den: fps as i32,
        };
        (*ctx).framerate = ffi::AVRational {
            num: fps as i32,
            den: 1,
        };
        (*ctx).bit_rate = i64::from(bitrate);
        (*ctx).rc_max_rate = i64::from(bitrate);
        (*ctx).rc_buffer_size = bitrate as i32;
        (*ctx).gop_size = gop_frames as i32;
        (*ctx).max_b_frames = 0;
        (*ctx).profile = ffi::AV_PROFILE_H264_HIGH as i32;
        (*ctx).color_range = ffi::AVCOL_RANGE_MPEG;
        (*ctx).color_primaries = ffi::AVCOL_PRI_BT709;
        (*ctx).color_trc = ffi::AVCOL_TRC_BT709;
        (*ctx).colorspace = ffi::AVCOL_SPC_BT709;
        (*ctx).flags |= ffi::AV_CODEC_FLAG_GLOBAL_HEADER as i32;
        ffi::avcodec_open2(ctx, codec, ptr::null_mut())
    };
    assert!(open_ret >= 0, "avcodec_open2 failed: {open_ret}");

    // SAFETY: Allocating reusable NV12 planes on `frame`.
    let buf_ret = unsafe {
        (*frame).format = ffi::AV_PIX_FMT_NV12;
        (*frame).width = width as i32;
        (*frame).height = height as i32;
        ffi::av_frame_get_buffer(frame, 32)
    };
    assert!(buf_ret >= 0, "av_frame_get_buffer failed: {buf_ret}");

    let mut raw_packets: Vec<(Bytes, bool)> = Vec::with_capacity(total_frames as usize);
    let eagain = ffi::AVERROR(ffi::EAGAIN);
    let drain =
        |ctx: *mut ffi::AVCodecContext, pkt: *mut ffi::AVPacket, out: &mut Vec<(Bytes, bool)>| {
            loop {
                // SAFETY: `ctx` and `pkt` are owned exclusively in this helper.
                let r = unsafe { ffi::avcodec_receive_packet(ctx, pkt) };
                if r == eagain || r == ffi::AVERROR_EOF {
                    break;
                }
                assert!(r >= 0, "avcodec_receive_packet failed: {r}");
                // SAFETY: `pkt` holds valid encoded bytes until `av_packet_unref`.
                unsafe {
                    let slice = std::slice::from_raw_parts((*pkt).data, (*pkt).size as usize);
                    let is_key = ((*pkt).flags & ffi::AV_PKT_FLAG_KEY as i32) != 0;
                    out.push((Bytes::copy_from_slice(slice), is_key));
                    ffi::av_packet_unref(pkt);
                }
            }
        };

    for idx in 0..total_frames {
        // SAFETY: Writing deterministic NV12 pixels into writable `frame`.
        unsafe {
            assert!(ffi::av_frame_make_writable(frame) >= 0);
            let y_stride = (*frame).linesize[0] as usize;
            let uv_stride = (*frame).linesize[1] as usize;
            let w = width as usize;
            let h = height as usize;
            let y_plane = std::slice::from_raw_parts_mut((*frame).data[0], y_stride * h);
            for row in 0..h {
                for (col, px) in y_plane[row * y_stride..row * y_stride + w]
                    .iter_mut()
                    .enumerate()
                {
                    *px = 32 + (((col + row + idx as usize * 5) & 0x7F) as u8);
                }
            }
            let uv_plane = std::slice::from_raw_parts_mut((*frame).data[1], uv_stride * (h / 2));
            uv_plane.fill(128);

            (*frame).pts = i64::from(idx);
            if idx % gop_frames == 0 {
                (*frame).pict_type = ffi::AV_PICTURE_TYPE_I;
                (*frame).flags = ffi::AV_FRAME_FLAG_KEY as i32;
            } else {
                (*frame).pict_type = ffi::AV_PICTURE_TYPE_NONE;
                (*frame).flags = 0;
            }
            assert!(ffi::avcodec_send_frame(ctx, frame) >= 0);
        }
        drain(ctx, pkt, &mut raw_packets);
    }

    // SAFETY: Passing NULL drains remaining frames.
    unsafe {
        assert!(ffi::avcodec_send_frame(ctx, ptr::null()) >= 0);
    }
    drain(ctx, pkt, &mut raw_packets);

    // SAFETY: Reading codec extradata before freeing `ctx`.
    let extradata = unsafe {
        if !(*ctx).extradata.is_null() && (*ctx).extradata_size > 0 {
            Bytes::copy_from_slice(std::slice::from_raw_parts(
                (*ctx).extradata,
                (*ctx).extradata_size as usize,
            ))
        } else {
            Bytes::new()
        }
    };

    // SAFETY: Freeing owned FFmpeg allocations.
    unsafe {
        ffi::av_packet_free(&raw mut pkt);
        ffi::av_frame_free(&raw mut frame);
        ffi::avcodec_free_context(&raw mut ctx);
    }

    let packets = raw_packets
        .into_iter()
        .enumerate()
        .map(|(i, (data, keyframe))| {
            let offset_ticks = (i as i128 * i128::from(Ticks::PER_SECOND)) / i128::from(fps);
            Arc::new(Packet {
                stream: StreamKind::Audio, // overwritten below
                data,
                pts: i as i64,
                dts: i as i64,
                duration: 1,
                keyframe,
                time: start_time + Ticks(offset_ticks as i64),
            })
        })
        .map(|mut p| {
            Arc::make_mut(&mut p).stream = StreamKind::Video;
            p
        })
        .collect();

    let info = VideoStreamInfo {
        codec: VideoCodec::H264,
        width,
        height,
        fps: Rational::new(fps as i32, 1),
        time_base: Rational::new(1, fps as i32),
        extradata,
        bitrate,
    };
    (info, packets)
}

fn pinned_ffmpeg_exe() -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")?;
    let candidate = PathBuf::from(local)
        .join("fn8-dev")
        .join("ffmpeg-8.1.3-lgpl-shared-20261130")
        .join("bin")
        .join("ffmpeg.exe");
    candidate.is_file().then_some(candidate)
}

/// Runs `ffmpeg.exe -hide_banner -nostats -i <mp4> -af ebur128=peak=sample -f null -`
/// and parses the summary `I: <val> LUFS`.
fn run_ffmpeg_ebur128_mp4(ffmpeg: &Path, mp4_path: &Path) -> f64 {
    let out = Command::new(ffmpeg)
        .args(["-hide_banner", "-nostats", "-i"])
        .arg(mp4_path)
        .args(["-af", "ebur128=peak=sample", "-f", "null", "-"])
        .output()
        .expect("run ffmpeg ebur128 on mp4");
    assert!(
        out.status.success(),
        "ffmpeg ebur128 mp4 failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    parse_ebur128_integrated(&String::from_utf8_lossy(&out.stderr))
}

fn parse_ebur128_integrated(stderr: &str) -> f64 {
    let summary_pos = stderr
        .rfind("Integrated loudness:")
        .expect("missing Integrated loudness summary in ffmpeg stderr");
    let tail = &stderr[summary_pos..];
    for line in tail.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("I:") {
            let num_str = rest
                .split_whitespace()
                .next()
                .expect("missing LUFS number after I:");
            return num_str.parse::<f64>().expect("parse LUFS float");
        }
    }
    panic!("could not parse I: <LUFS> from:\n{tail}");
}

/// Runs `ffmpeg.exe -f f32le -ar 48000 -ac 2 -i <raw> -af ebur128=peak=sample -f null -`
/// and parses the summary `I: <val> LUFS`.
fn run_ffmpeg_ebur128(ffmpeg: &Path, samples: &[f32]) -> f64 {
    let dir = TempDir::new().unwrap();
    let raw_path = dir.path().join("signal.f32le");
    {
        let mut f = std::fs::File::create(&raw_path).unwrap();
        let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
        f.write_all(&bytes).unwrap();
    }
    let out = Command::new(ffmpeg)
        .args([
            "-hide_banner",
            "-nostats",
            "-f",
            "f32le",
            "-ar",
            "48000",
            "-ac",
            "2",
            "-i",
        ])
        .arg(&raw_path)
        .args(["-af", "ebur128=peak=sample", "-f", "null", "-"])
        .output()
        .expect("run ffmpeg ebur128");
    assert!(
        out.status.success(),
        "ffmpeg ebur128 failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    parse_ebur128_integrated(&String::from_utf8_lossy(&out.stderr))
}

/// Acceptance 1: Loudness accuracy within 0.5 LU of FFmpeg's `ebur128` filter for:
/// 1. 1 kHz stereo sine at -23 dBFS peak
/// 2. Stereo pink noise at -30 dBFS RMS
/// 3. 10 s of silence followed by 5 s of stereo pink noise at -30 dBFS RMS
///
/// Reference values below were measured by writing each deterministic 48 kHz stereo `f32le`
/// buffer to a temp file and running:
/// `%LOCALAPPDATA%\fn8-dev\ffmpeg-8.1.3-lgpl-shared-20261130\bin\ffmpeg.exe -hide_banner -nostats -f f32le -ar 48000 -ac 2 -i signal.f32le -af ebur128=peak=sample -f null -`
/// and reading `Integrated loudness: I: <value> LUFS` from the summary output.
#[test]
fn acceptance_1_loudness_matches_ffmpeg_ebur128_within_half_lu() {
    // Reference values measured with pinned FFmpeg 8.1.3 `ebur128` (also cross-checked live
    // below whenever `%LOCALAPPDATA%\fn8-dev\...\ffmpeg.exe` is present). The AAC values belong
    // to the default audio bitrate: 256 kbps since 2026-12-09. At 128 kbps the pink noise read
    // -27.9 LUFS and the gated signal -27.6 LUFS.
    const REF_PCM_SINE_LUFS: f64 = -23.0;
    const REF_AAC_SINE_LUFS: f64 = -23.0;
    const REF_PCM_PINK_LUFS: f64 = -27.3;
    const REF_AAC_PINK_LUFS: f64 = -27.6;
    const REF_PCM_GATED_LUFS: f64 = -27.4;
    const REF_AAC_GATED_LUFS: f64 = -27.7;

    let cases: [(&str, Vec<f32>, u32, f64, f64); 3] = [
        (
            "1 kHz sine at -23 dBFS",
            make_1khz_sine_minus_23dbfs(),
            5,
            REF_PCM_SINE_LUFS,
            REF_AAC_SINE_LUFS,
        ),
        (
            "pink noise at -30 dBFS",
            make_pink_noise_minus_30dbfs(),
            5,
            REF_PCM_PINK_LUFS,
            REF_AAC_PINK_LUFS,
        ),
        (
            "10 s silence + 5 s noise",
            make_10s_silence_then_5s_noise(),
            15,
            REF_PCM_GATED_LUFS,
            REF_AAC_GATED_LUFS,
        ),
    ];

    let live_ffmpeg = pinned_ffmpeg_exe();
    let dir = TempDir::new().unwrap();

    for (idx, (name, pcm, secs, pcm_ref, aac_ref)) in cases.iter().enumerate() {
        if let Some(ffmpeg) = &live_ffmpeg {
            let live_pcm = run_ffmpeg_ebur128(ffmpeg, pcm);
            println!("{name}: live ffmpeg PCM ebur128 = {live_pcm:.2} LUFS (const = {pcm_ref:.2})");
            assert!(
                (live_pcm - *pcm_ref).abs() <= 0.15,
                "{name}: PCM reference {pcm_ref:.2} drifted from ffmpeg {live_pcm:.2}"
            );
        }

        // 1. Direct PCM BS.1770-4 measurement against FFmpeg `ebur128` on the PCM signal.
        let (pcm_lufs, _pcm_peak) = measure_loudness(pcm, SAMPLE_RATE, CHANNELS).unwrap();
        let pcm_diff = (pcm_lufs - *pcm_ref).abs();
        println!(
            "{name}: PCM measured = {pcm_lufs:.3} LUFS, ref = {pcm_ref:.2} LUFS, |diff| = {pcm_diff:.3} LU"
        );
        assert!(
            pcm_diff <= 0.5,
            "{name}: PCM loudness {pcm_lufs:.3} LUFS differs from ebur128 {pcm_ref:.2} LUFS by {pcm_diff:.3} LU (> 0.5 LU)"
        );

        // 2. Full `normalize_audio` pipeline against FFmpeg `ebur128` on the pre-normalized AAC MP4.
        let mut clip = build_clip_from_pcm(Ticks::from_secs(1), *secs, pcm);
        if let Some(ffmpeg) = &live_ffmpeg {
            let pre_mp4 = dir.path().join(format!("pre_{idx}.mp4"));
            mux_clip(&clip, &pre_mp4).unwrap();
            let live_aac = run_ffmpeg_ebur128_mp4(ffmpeg, &pre_mp4);
            println!("{name}: live ffmpeg AAC ebur128 = {live_aac:.2} LUFS (const = {aac_ref:.2})");
            assert!(
                (live_aac - *aac_ref).abs() <= 0.15,
                "{name}: AAC reference {aac_ref:.2} drifted from ffmpeg {live_aac:.2}"
            );
        }
        let report = normalize_audio(&mut clip, LoudnessTarget::default()).unwrap();
        let aac_diff = (report.measured_lufs - *aac_ref).abs();
        println!(
            "{name}: AAC normalize_audio measured = {:.3} LUFS, ref = {aac_ref:.2} LUFS, |diff| = {aac_diff:.3} LU, gain = {:+.2} dB",
            report.measured_lufs, report.gain_db
        );
        assert!(
            aac_diff <= 0.5,
            "{name}: AAC loudness {:.3} LUFS differs from ebur128 {aac_ref:.2} LUFS by {aac_diff:.3} LU (> 0.5 LU)",
            report.measured_lufs
        );
    }
}

/// Decodes all audio packets of a muxed MP4 file and returns `(integrated_lufs, sample_peak_dbfs)`.
fn decode_mp4_loudness_and_peak(path: &Path) -> (f64, f64) {
    let c_path = CString::new(path.to_str().unwrap()).unwrap();
    let mut fmt: *mut ffi::AVFormatContext = ptr::null_mut();
    // SAFETY: Test-only FFmpeg demux + AAC decode; all pointers checked and freed before return.
    unsafe {
        assert!(
            ffi::avformat_open_input(&raw mut fmt, c_path.as_ptr(), ptr::null(), ptr::null_mut())
                >= 0
        );
        assert!(ffi::avformat_find_stream_info(fmt, ptr::null_mut()) >= 0);
        let streams = std::slice::from_raw_parts((*fmt).streams, (*fmt).nb_streams as usize);
        let a_idx = streams
            .iter()
            .position(|&s| (*(*s).codecpar).codec_type == ffi::AVMEDIA_TYPE_AUDIO)
            .expect("missing audio stream");
        let a_st = streams[a_idx];
        let sr = (*(*a_st).codecpar).sample_rate as u32;
        let ch = (*(*a_st).codecpar).ch_layout.nb_channels as u16;

        let codec = ffi::avcodec_find_decoder((*(*a_st).codecpar).codec_id);
        assert!(!codec.is_null());
        let mut dec = ffi::avcodec_alloc_context3(codec);
        assert!(ffi::avcodec_parameters_to_context(dec, (*a_st).codecpar) >= 0);
        assert!(ffi::avcodec_open2(dec, codec, ptr::null_mut()) >= 0);

        let mut pkt = ffi::av_packet_alloc();
        let mut frame = ffi::av_frame_alloc();
        let mut samples = Vec::new();

        while ffi::av_read_frame(fmt, pkt) >= 0 {
            if (*pkt).stream_index as usize == a_idx {
                assert!(ffi::avcodec_send_packet(dec, pkt) >= 0);
                while ffi::avcodec_receive_frame(dec, frame) >= 0 {
                    assert_eq!((*frame).format, ffi::AV_SAMPLE_FMT_FLTP);
                    let n = (*frame).nb_samples as usize;
                    let planes =
                        std::slice::from_raw_parts((*frame).extended_data, usize::from(ch));
                    for i in 0..n {
                        for &p in planes {
                            let s = *p.cast::<f32>().add(i);
                            samples.push(s);
                        }
                    }
                    ffi::av_frame_unref(frame);
                }
            }
            ffi::av_packet_unref(pkt);
        }

        ffi::av_frame_free(&raw mut frame);
        ffi::av_packet_free(&raw mut pkt);
        ffi::avcodec_free_context(&raw mut dec);
        ffi::avformat_close_input(&raw mut fmt);

        measure_loudness(&samples, sr, ch).unwrap()
    }
}

/// Acceptance 2: Gain rules:
/// - Quiet clip (-46 LUFS, peak -31 dBFS) gets +30 dB (the cap), resulting in ~ -16 LUFS.
/// - Clip with a high peak gets less gain and its peak stays at or below -1.0 dBFS.
/// - Silent clip gets no gain (and packets are untouched).
#[test]
fn acceptance_2_gain_rules_quiet_high_peak_and_silent() {
    let dir = TempDir::new().unwrap();

    // Case A: Quiet clip at ~ -46.5 LUFS with peak ~ -31.2 dBFS (a -46.8 dBFS 1 kHz bed
    // with a 10 ms 440 Hz peak at -31.2 dBFS so ceiling - peak > +30.0 dB and target - measured > +30.0 dB).
    let frames = 5 * SAMPLE_RATE as usize;
    let bed_amp = 10.0_f64.powf(-46.8 / 20.0);
    let burst_amp = 10.0_f64.powf(-31.2 / 20.0);
    let mut quiet_pcm = Vec::with_capacity(frames * 2);
    for n in 0..frames {
        let s = if (48_000..48_480).contains(&n) {
            burst_amp * (TAU * 440.0 * (n as f64) / 48_000.0).sin()
        } else {
            bed_amp * (TAU * 1_000.0 * (n as f64) / 48_000.0).sin()
        } as f32;
        quiet_pcm.extend([s, s]);
    }
    let mut quiet_clip = build_clip_from_pcm(Ticks::from_secs(2), 5, &quiet_pcm);
    let quiet_report = normalize_audio(&mut quiet_clip, LoudnessTarget::default()).unwrap();
    println!("quiet_report: {quiet_report:?}");
    assert!(quiet_report.applied);
    assert!(
        (quiet_report.measured_lufs - (-46.0)).abs() <= 1.0,
        "expected ~ -46 LUFS input, got {:.2} LUFS",
        quiet_report.measured_lufs
    );
    assert!(
        (quiet_report.peak_dbfs - (-31.2)).abs() <= 0.6,
        "expected ~ -31 dBFS peak, got {:.2} dBFS",
        quiet_report.peak_dbfs
    );
    assert!(
        (quiet_report.gain_db - 30.0).abs() <= 1e-6,
        "expected +30.0 dB cap, got {:+.3} dB",
        quiet_report.gain_db
    );
    let quiet_mp4 = dir.path().join("quiet_norm.mp4");
    mux_clip(&quiet_clip, &quiet_mp4).unwrap();
    let (after_quiet_lufs, after_quiet_peak) = decode_mp4_loudness_and_peak(&quiet_mp4);
    println!(
        "after quiet normalization: {after_quiet_lufs:.2} LUFS, peak {after_quiet_peak:.2} dBFS"
    );
    assert!(
        (after_quiet_lufs - (-16.0)).abs() <= 1.0,
        "expected normalized quiet clip near -16 LUFS, got {after_quiet_lufs:.2} LUFS"
    );
    assert!(
        after_quiet_peak <= -1.0 + 0.15,
        "expected normalized quiet clip peak near -1.2 dBFS, got {after_quiet_peak:.2} dBFS"
    );

    // Case B: Clip with a high peak (~ -26 LUFS integrated, with a 10 ms -5.0 dBFS 440 Hz burst).
    // Desired loudness gain is ~ +10 dB, but the -1.0 dBFS ceiling limits gain to ~ +4 dB.
    let bed_amp_b = 10.0_f64.powf(-26.5 / 20.0);
    let high_peak_amp = 10.0_f64.powf(-5.0 / 20.0);
    let mut high_peak_pcm = Vec::with_capacity(frames * 2);
    for n in 0..frames {
        let s = if (96_000..96_480).contains(&n) {
            high_peak_amp * (TAU * 440.0 * (n as f64) / 48_000.0).sin()
        } else {
            bed_amp_b * (TAU * 1_000.0 * (n as f64) / 48_000.0).sin()
        } as f32;
        high_peak_pcm.extend([s, s]);
    }
    let mut high_peak_clip = build_clip_from_pcm(Ticks::from_secs(2), 5, &high_peak_pcm);
    // Check a second normalize pass on `high_peak_clip` or measure its post-normalize clip directly!
    let hp_report = normalize_audio(&mut high_peak_clip, LoudnessTarget::default()).unwrap();
    println!("high_peak_report: {hp_report:?}");
    assert!(hp_report.applied);
    let desired_unclamped = -16.0 - hp_report.measured_lufs;
    assert!(
        hp_report.gain_db < desired_unclamped - 5.0,
        "expected gain ({:.2} dB) to be much less than loudness delta ({desired_unclamped:.2} dB)",
        hp_report.gain_db
    );
    assert!(
        hp_report.peak_dbfs + hp_report.gain_db <= -1.0 + 1e-9,
        "scaled PCM peak {:.6} dBFS must stay at or below -1.0 dBFS",
        hp_report.peak_dbfs + hp_report.gain_db
    );
    // Also check decoded AAC peak of the normalized MP4 (allowing <= 0.1 dB AAC MDCT quantization
    // ripple, which is why the -1.0 dBFS ceiling leaves 1 dB headroom below 0.0 dBFS).
    let hp_mp4 = dir.path().join("high_peak_norm.mp4");
    mux_clip(&high_peak_clip, &hp_mp4).unwrap();
    let (_hp_after_lufs, hp_after_peak) = decode_mp4_loudness_and_peak(&hp_mp4);
    println!("high-peak after AAC re-encode decoded peak: {hp_after_peak:.3} dBFS");
    assert!(
        hp_after_peak <= -0.9,
        "decoded AAC peak {hp_after_peak:.3} dBFS exceeded ceiling tolerance (-0.9 dBFS)"
    );

    // Case C: Clip already within 0.5 dB of -16.0 LUFS gets no gain and is not re-encoded.
    let near_amp = 10.0_f64.powf(-16.2 / 20.0);
    let mut near_pcm = Vec::with_capacity(frames * 2);
    for n in 0..frames {
        let s = (near_amp * (TAU * 1_000.0 * (n as f64) / 48_000.0).sin()) as f32;
        near_pcm.extend([s, s]);
    }
    let mut near_clip = build_clip_from_pcm(Ticks::from_secs(2), 5, &near_pcm);
    let near_orig_first = Arc::clone(&near_clip.audio[0]);
    let near_report = normalize_audio(&mut near_clip, LoudnessTarget::default()).unwrap();
    println!("near_target_report: {near_report:?}");
    assert!(!near_report.applied);
    assert_eq!(near_report.gain_db, 0.0);
    assert!(Arc::ptr_eq(&near_orig_first, &near_clip.audio[0]));

    // Case D: Silent clip gets no gain and leaves `clip.audio` untouched.
    let silent_pcm = vec![0.0_f32; frames * 2];
    let mut silent_clip = build_clip_from_pcm(Ticks::from_secs(2), 5, &silent_pcm);
    let orig_first_pkt = Arc::clone(&silent_clip.audio[0]);
    let silent_report = normalize_audio(&mut silent_clip, LoudnessTarget::default()).unwrap();
    println!("silent_report: {silent_report:?}");
    assert!(!silent_report.applied);
    assert_eq!(silent_report.gain_db, 0.0);
    assert!(
        Arc::ptr_eq(&orig_first_pkt, &silent_clip.audio[0]),
        "silent clip packets must not be re-encoded"
    );
}

/// Decodes the audio track of `path` and returns `(video_start_s, audio_onset_s)` where
/// `audio_onset_s` is the timestamp of the first left-channel sample with `|x| >= threshold`.
fn video_start_and_audio_onset_s(path: &Path, threshold: f32) -> (f64, f64) {
    let c_path = CString::new(path.to_str().unwrap()).unwrap();
    let mut fmt: *mut ffi::AVFormatContext = ptr::null_mut();
    // SAFETY: Test-only FFmpeg demux and decode; every pointer is checked and freed.
    unsafe {
        assert!(
            ffi::avformat_open_input(&raw mut fmt, c_path.as_ptr(), ptr::null(), ptr::null_mut())
                >= 0
        );
        assert!(ffi::avformat_find_stream_info(fmt, ptr::null_mut()) >= 0);
        let streams = std::slice::from_raw_parts((*fmt).streams, (*fmt).nb_streams as usize);
        let kind = |t| {
            streams
                .iter()
                .position(|&s| (*(*s).codecpar).codec_type == t)
                .unwrap()
        };
        let (v_idx, a_idx) = (kind(ffi::AVMEDIA_TYPE_VIDEO), kind(ffi::AVMEDIA_TYPE_AUDIO));
        let v_tb = (*streams[v_idx]).time_base;
        let a_st = streams[a_idx];
        let a_tb = (*a_st).time_base;
        let sample_rate = f64::from((*(*a_st).codecpar).sample_rate);

        let codec = ffi::avcodec_find_decoder((*(*a_st).codecpar).codec_id);
        assert!(!codec.is_null());
        let mut dec = ffi::avcodec_alloc_context3(codec);
        assert!(ffi::avcodec_parameters_to_context(dec, (*a_st).codecpar) >= 0);
        (*dec).pkt_timebase = a_tb;
        assert!(ffi::avcodec_open2(dec, codec, ptr::null_mut()) >= 0);
        let mut pkt = ffi::av_packet_alloc();
        let mut frame = ffi::av_frame_alloc();

        let mut video_start = None;
        let mut onset = None;
        while onset.is_none() && ffi::av_read_frame(fmt, pkt) >= 0 {
            let si = (*pkt).stream_index as usize;
            if si == v_idx && video_start.is_none() {
                video_start = Some((*pkt).pts as f64 * f64::from(v_tb.num) / f64::from(v_tb.den));
            } else if si == a_idx {
                assert!(ffi::avcodec_send_packet(dec, pkt) >= 0);
                while ffi::avcodec_receive_frame(dec, frame) >= 0 {
                    assert_eq!((*frame).format, ffi::AV_SAMPLE_FMT_FLTP);
                    let left = std::slice::from_raw_parts(
                        (*frame).data[0].cast::<f32>(),
                        (*frame).nb_samples as usize,
                    );
                    if onset.is_none()
                        && let Some(i) = left.iter().position(|x| x.abs() >= threshold)
                    {
                        let frame_s =
                            (*frame).pts as f64 * f64::from(a_tb.num) / f64::from(a_tb.den);
                        onset = Some(frame_s + i as f64 / sample_rate);
                    }
                    ffi::av_frame_unref(frame);
                }
            }
            ffi::av_packet_unref(pkt);
        }

        ffi::av_frame_free(&raw mut frame);
        ffi::av_packet_free(&raw mut pkt);
        ffi::avcodec_free_context(&raw mut dec);
        ffi::avformat_close_input(&raw mut fmt);
        (
            video_start.expect("no video packet before the audio onset"),
            onset.expect("no audio onset found"),
        )
    }
}

/// Acceptance 3: A/V sync after normalization.
/// Re-runs the WP-M1 onset test (audio starts 300 ms before video time zero, tone begins
/// 500 ms after video time zero, quiet enough that `normalize_audio` applies ~ +18 dB and
/// re-encodes all packets) and checks that the decoded tone onset is still 500 ms within 3 ms.
#[test]
fn acceptance_3_av_sync_onset_after_normalization_within_3ms() {
    const RATE: usize = 48_000;
    let video_t0 = Ticks::from_secs(10);
    let audio_t0 = video_t0 - Ticks::from_millis(300);
    let onset_after_video = Ticks::from_millis(500);
    let onset_sample =
        (RATE as i64 * (onset_after_video + video_t0 - audio_t0).0 / Ticks::PER_SECOND) as usize;

    let (video_info, video_pkts) =
        encode_synthetic_h264(c"h264_mf", 320, 240, 60, 60, 800_000, 120, video_t0);

    let mut aac = AacEncoder::new(RATE as u32, 2, DEFAULT_AAC_BITRATE).unwrap();
    let audio_info = aac.info();
    let total = RATE * 23 / 10;
    let mut audio = Vec::new();
    // Quiet tone (amplitude 0.05 ~ -26 dBFS) so `normalize_audio` applies ~ +10 dB gain and re-encodes.
    for start in (0..total).step_by(480) {
        let mut samples = Vec::with_capacity(480 * 2);
        for i in start..start + 480 {
            let v = if i >= onset_sample {
                0.05 * (std::f32::consts::TAU * 440.0 * ((i - onset_sample) as f32 / RATE as f32))
                    .sin()
            } else {
                0.0
            };
            samples.extend([v, v]);
        }
        let chunk = AudioChunk {
            time: audio_t0 + Ticks(start as i64 * Ticks::PER_SECOND / RATE as i64),
            sample_rate: RATE as u32,
            channels: 2,
            samples,
        };
        audio.extend(aac.encode(&chunk).unwrap());
    }
    audio.extend(aac.flush().unwrap());

    let mut clip = ClipPackets {
        info: StreamInfo {
            video: video_info,
            audio: Some(audio_info),
        },
        video: video_pkts,
        audio: audio.into_iter().map(Arc::new).collect(),
    };

    let report = normalize_audio(&mut clip, LoudnessTarget::default()).unwrap();
    println!("onset clip normalization report: {report:?}");
    assert!(
        report.applied,
        "expected normalization to re-encode quiet onset clip"
    );
    assert!(report.gain_db > 5.0);

    let dir = TempDir::new().unwrap();
    let out_path = dir.path().join("onset_normalized.mp4");
    // Also exercise `save_within_limit` after `normalize_audio`.
    let outcome = save_within_limit(clip, &out_path, 20_000_000).unwrap();
    assert!(!outcome.over_limit);

    // Normalized peak is ~ -16 LUFS (~ 0.16 peak for stereo 440 Hz sine), so half-amplitude
    // onset threshold is 0.08.
    let (video_start_s, onset_s) = video_start_and_audio_onset_s(&out_path, 0.08);
    let measured = onset_s - video_start_s;
    let expected = onset_after_video.as_secs_f64();
    println!(
        "normalized tone onset after video time zero: {measured:.6} s (expected {expected:.6} s)"
    );
    assert!(
        (measured - expected).abs() <= 0.003,
        "normalized tone starts {measured:.6} s after video time zero, expected {expected:.6} s (limit 3 ms)"
    );
}
