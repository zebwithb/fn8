//! Acceptance and edge-case tests for `fn8-media` (WP-M1).

use std::f32::consts::TAU;
use std::ffi::{CStr, CString};
use std::path::Path;
use std::ptr;
use std::sync::{Arc, Mutex};

use bytes::Bytes;
use fn8_media::{
    AacEncoder, AacSink, DEFAULT_AAC_BITRATE, MAX_GOPS_DROPPED, MediaError, mux_clip,
    save_within_limit,
};
use fn8_types::Ticks;
use fn8_types::media::{
    AudioChunk, AudioSink, ClipPackets, Packet, PacketSink, Rational, StreamInfo, StreamKind,
    VideoCodec, VideoStreamInfo,
};
use rsmpeg::ffi;
use tempfile::TempDir;

/// Encodes `total_frames` synthetic NV12 frames with FFmpeg encoder `encoder_name`
/// (`"h264_mf"` for headless CPU tests or `"h264_nvenc"` for GPU tests).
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
        "FFmpeg encoder {:?} not found",
        encoder_name
    );

    // SAFETY: `codec` is non-null; allocates a fresh `AVCodecContext`.
    let mut ctx = unsafe { ffi::avcodec_alloc_context3(codec) };
    assert!(!ctx.is_null(), "avcodec_alloc_context3 failed");

    // SAFETY: `av_frame_alloc` and `av_packet_alloc` return owned FFmpeg structs.
    let mut frame = unsafe { ffi::av_frame_alloc() };
    // SAFETY: See above.
    let mut pkt = unsafe { ffi::av_packet_alloc() };
    assert!(!frame.is_null() && !pkt.is_null());

    // SAFETY: Configuring `ctx` prior to `avcodec_open2`.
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

        let mut opts: *mut ffi::AVDictionary = ptr::null_mut();
        if encoder_name.to_bytes() == b"h264_nvenc" {
            ffi::av_dict_set(&raw mut opts, c"forced-idr".as_ptr(), c"1".as_ptr(), 0);
            ffi::av_dict_set(&raw mut opts, c"preset".as_ptr(), c"p4".as_ptr(), 0);
        }
        let ret = ffi::avcodec_open2(ctx, codec, &raw mut opts);
        ffi::av_dict_free(&raw mut opts);
        ret
    };
    assert!(open_ret >= 0, "avcodec_open2 failed: {open_ret}");

    // SAFETY: Configuring reusable NV12 `AVFrame` buffer.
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
                // SAFETY: `ctx` and `pkt` are valid and owned exclusively in this helper.
                let r = unsafe { ffi::avcodec_receive_packet(ctx, pkt) };
                if r == eagain || r == ffi::AVERROR_EOF {
                    break;
                }
                assert!(r >= 0, "avcodec_receive_packet failed: {r}");
                // SAFETY: `pkt` holds a valid encoded packet until `av_packet_unref`.
                unsafe {
                    let slice = std::slice::from_raw_parts((*pkt).data, (*pkt).size as usize);
                    let is_key = ((*pkt).flags & ffi::AV_PKT_FLAG_KEY as i32) != 0;
                    out.push((Bytes::copy_from_slice(slice), is_key));
                    ffi::av_packet_unref(pkt);
                }
            }
        };

    for idx in 0..total_frames {
        // SAFETY: `frame` has valid NV12 planes; `av_frame_make_writable` guarantees
        // exclusive write access before filling synthetic luma and chroma planes.
        unsafe {
            let wr = ffi::av_frame_make_writable(frame);
            assert!(wr >= 0, "av_frame_make_writable failed: {wr}");

            let y_stride = (*frame).linesize[0] as usize;
            let uv_stride = (*frame).linesize[1] as usize;
            let w = width as usize;
            let h = height as usize;

            let y_plane = std::slice::from_raw_parts_mut((*frame).data[0], y_stride * h);
            let mut state =
                (idx as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xD1B5_4A32_D192_ED03;
            for row in 0..h {
                let row_slice = &mut y_plane[row * y_stride..row * y_stride + w];
                for (col, px) in row_slice.iter_mut().enumerate() {
                    // Mix moving gradient + deterministic texture so every GOP has rich entropy.
                    state ^= state >> 12;
                    state ^= state << 25;
                    state ^= state >> 27;
                    let noise = ((state.wrapping_mul(0x2545_F491_4F6C_DD1D)) >> 58) as u8;
                    let grad = ((col + row + idx as usize * 7) & 0x7F) as u8;
                    *px = 16u8.saturating_add((grad >> 1) + noise);
                }
            }

            let uv_plane = std::slice::from_raw_parts_mut((*frame).data[1], uv_stride * (h / 2));
            for row in 0..(h / 2) {
                let row_slice = &mut uv_plane[row * uv_stride..row * uv_stride + w];
                for (col, px) in row_slice.iter_mut().enumerate() {
                    *px = 96 + (((col + row + idx as usize * 3) & 0x3F) as u8);
                }
            }

            (*frame).pts = i64::from(idx);
            if idx % gop_frames == 0 {
                (*frame).pict_type = ffi::AV_PICTURE_TYPE_I;
                (*frame).flags = ffi::AV_FRAME_FLAG_KEY as i32;
            } else {
                (*frame).pict_type = ffi::AV_PICTURE_TYPE_NONE;
                (*frame).flags = 0;
            }

            let sr = ffi::avcodec_send_frame(ctx, frame);
            assert!(sr >= 0, "avcodec_send_frame failed at {idx}: {sr}");
        }
        drain(ctx, pkt, &mut raw_packets);
    }

    // Flush encoder.
    // SAFETY: Passing NULL flushes remaining frames from `ctx`.
    let flush_ret = unsafe { ffi::avcodec_send_frame(ctx, ptr::null()) };
    assert!(
        flush_ret >= 0,
        "avcodec_send_frame(NULL) failed: {flush_ret}"
    );
    drain(ctx, pkt, &mut raw_packets);

    // Read extradata after encoding (Media Foundation MFT populates extradata once streaming starts).
    // SAFETY: `ctx` is still alive and owned here.
    let extradata = unsafe {
        if !(*ctx).extradata.is_null() && (*ctx).extradata_size > 0 {
            let s = std::slice::from_raw_parts((*ctx).extradata, (*ctx).extradata_size as usize);
            Bytes::copy_from_slice(s)
        } else {
            Bytes::new()
        }
    };

    // SAFETY: Freeing FFmpeg resources owned by this helper.
    unsafe {
        ffi::av_packet_free(&raw mut pkt);
        ffi::av_frame_free(&raw mut frame);
        ffi::avcodec_free_context(&raw mut ctx);
    }

    assert_eq!(
        raw_packets.len(),
        total_frames as usize,
        "expected 1 output packet per input frame (bf=0)"
    );
    assert!(
        raw_packets[0].1,
        "first encoded H.264 packet must be a keyframe"
    );

    // Assign exact CFR frame index timestamps and QPC ticks (`bf=0`, so `pts == dts == i`).
    let packets: Vec<Arc<Packet>> = raw_packets
        .into_iter()
        .enumerate()
        .map(|(i, (data, keyframe))| {
            let offset_ticks = (i as i128 * i128::from(Ticks::PER_SECOND)) / i128::from(fps);
            Arc::new(Packet {
                stream: StreamKind::Video,
                data,
                pts: i as i64,
                dts: i as i64,
                duration: 1,
                keyframe,
                time: start_time + Ticks(offset_ticks as i64),
            })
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

/// Generates an interleaved stereo 440 Hz sine wave [`AudioChunk`].
fn make_sine_chunk(
    start_time: Ticks,
    sample_rate: u32,
    channels: u16,
    frames: usize,
) -> AudioChunk {
    let ch = usize::from(channels);
    let mut samples = Vec::with_capacity(frames * ch);
    for i in 0..frames {
        let phase = TAU * 440.0 * (i as f32 / sample_rate as f32);
        let val = 0.4 * phase.sin();
        for _ in 0..ch {
            samples.push(val);
        }
    }
    AudioChunk {
        time: start_time,
        sample_rate,
        channels,
        samples,
    }
}

/// Parses all top-level ISO-BMFF `(FourCC, size)` pairs from an MP4 file on disk.
fn parse_top_level_box_sizes(path: &Path) -> Vec<([u8; 4], u64)> {
    let bytes = std::fs::read(path).expect("read MP4 bytes");
    let mut boxes = Vec::new();
    let mut offset = 0usize;
    while offset + 8 <= bytes.len() {
        let size32 = u32::from_be_bytes(bytes[offset..offset + 4].try_into().unwrap()) as u64;
        let fourcc: [u8; 4] = bytes[offset + 4..offset + 8].try_into().unwrap();
        let box_size = if size32 == 1 {
            assert!(offset + 16 <= bytes.len(), "truncated 64-bit box header");
            u64::from_be_bytes(bytes[offset + 8..offset + 16].try_into().unwrap())
        } else if size32 == 0 {
            (bytes.len() - offset) as u64
        } else {
            assert!(
                size32 >= 8,
                "invalid MP4 box size {size32} at offset {offset}"
            );
            size32
        };
        boxes.push((fourcc, box_size));
        offset = offset.checked_add(box_size as usize).unwrap();
    }
    assert_eq!(offset, bytes.len(), "MP4 boxes must tile the entire file");
    boxes
}

/// Parses all top-level ISO-BMFF box FourCCs from an MP4 file on disk.
fn parse_top_level_boxes(path: &Path) -> Vec<[u8; 4]> {
    parse_top_level_box_sizes(path)
        .into_iter()
        .map(|(fourcc, _)| fourcc)
        .collect()
}

struct ProbedMp4 {
    container_duration_s: f64,
    video_duration_s: f64,
    video_codec_id: ffi::AVCodecID,
    audio_codec_id: ffi::AVCodecID,
    first_video_keyframe: bool,
    video_start_s: f64,
    audio_start_s: f64,
    video_packets: usize,
    audio_packets: usize,
}

/// Demuxes `path` with `libavformat` and inspects streams, durations, keyframe flags,
/// and first-packet timestamps.
fn probe_mp4(path: &Path) -> ProbedMp4 {
    let c_path = CString::new(path.to_str().unwrap()).unwrap();
    let mut fmt_ctx: *mut ffi::AVFormatContext = ptr::null_mut();

    // SAFETY: `c_path` is a valid C string; opens the MP4 file for reading.
    let open_ret = unsafe {
        ffi::avformat_open_input(
            &raw mut fmt_ctx,
            c_path.as_ptr(),
            ptr::null(),
            ptr::null_mut(),
        )
    };
    assert!(open_ret >= 0, "avformat_open_input failed: {open_ret}");

    // SAFETY: `fmt_ctx` was opened above; populates stream parameters and durations.
    let info_ret = unsafe { ffi::avformat_find_stream_info(fmt_ctx, ptr::null_mut()) };
    assert!(
        info_ret >= 0,
        "avformat_find_stream_info failed: {info_ret}"
    );

    // SAFETY: Reading stream descriptors from `fmt_ctx` and iterating packets via `av_read_frame`.
    unsafe {
        let nb = (*fmt_ctx).nb_streams as usize;
        assert_eq!(nb, 2, "expected 2 streams (video + audio), got {nb}");
        let streams = std::slice::from_raw_parts((*fmt_ctx).streams, nb);

        let mut v_idx = None;
        let mut a_idx = None;
        for (i, &st) in streams.iter().enumerate() {
            match (*(*st).codecpar).codec_type {
                ffi::AVMEDIA_TYPE_VIDEO => v_idx = Some(i),
                ffi::AVMEDIA_TYPE_AUDIO => a_idx = Some(i),
                other => panic!("unexpected stream media type {other}"),
            }
        }
        let v_idx = v_idx.expect("missing video stream");
        let a_idx = a_idx.expect("missing audio stream");

        let v_st = streams[v_idx];
        let a_st = streams[a_idx];
        let v_tb = (*v_st).time_base;
        let a_tb = (*a_st).time_base;

        let container_duration_s = (*fmt_ctx).duration as f64 / f64::from(ffi::AV_TIME_BASE);
        let video_duration_s = (*v_st).duration as f64 * f64::from(v_tb.num) / f64::from(v_tb.den);

        let video_codec_id = (*(*v_st).codecpar).codec_id;
        let audio_codec_id = (*(*a_st).codecpar).codec_id;

        let mut pkt = ffi::av_packet_alloc();
        assert!(!pkt.is_null());

        let mut first_video_keyframe = None;
        let mut first_video_pts_s = None;
        let mut first_audio_pts_s = None;
        let mut video_packets = 0usize;
        let mut audio_packets = 0usize;

        while ffi::av_read_frame(fmt_ctx, pkt) >= 0 {
            let si = (*pkt).stream_index as usize;
            if si == v_idx {
                video_packets += 1;
                if first_video_keyframe.is_none() {
                    first_video_keyframe = Some(((*pkt).flags & ffi::AV_PKT_FLAG_KEY as i32) != 0);
                    first_video_pts_s =
                        Some((*pkt).pts as f64 * f64::from(v_tb.num) / f64::from(v_tb.den));
                }
            } else if si == a_idx {
                audio_packets += 1;
                if first_audio_pts_s.is_none() {
                    first_audio_pts_s =
                        Some((*pkt).pts as f64 * f64::from(a_tb.num) / f64::from(a_tb.den));
                }
            }
            ffi::av_packet_unref(pkt);
        }

        ffi::av_packet_free(&raw mut pkt);
        ffi::avformat_close_input(&raw mut fmt_ctx);

        ProbedMp4 {
            container_duration_s,
            video_duration_s,
            video_codec_id,
            audio_codec_id,
            first_video_keyframe: first_video_keyframe.expect("no video packets read back"),
            video_start_s: first_video_pts_s.expect("no video pts"),
            audio_start_s: first_audio_pts_s.expect("no audio pts"),
            video_packets,
            audio_packets,
        }
    }
}

/// Acceptance 1: Round trip mux of a 10 s clip, read back with libavformat.
/// Checks: duration is 10 s within 1 frame, first video frame is a keyframe,
/// streams are h264 and aac, and top-level box order has `moov` before `mdat`.
#[test]
fn acceptance_1_round_trip_10s_mp4() {
    let fps = 30u32;
    let total_frames = 10 * fps; // 10.0 s = 300 frames
    let t0 = Ticks::from_secs(50);

    let (video_info, video_pkts) =
        encode_synthetic_h264(c"h264_mf", 640, 360, fps, fps, 1_200_000, total_frames, t0);

    let mut aac = AacEncoder::new(48_000, 2, DEFAULT_AAC_BITRATE).expect("open AAC");
    let audio_info = aac.info();
    let chunk = make_sine_chunk(t0, 48_000, 2, 10 * 48_000);
    let mut audio_raw = aac.encode(&chunk).expect("encode 10s sine");
    audio_raw.extend(aac.flush().expect("flush AAC"));
    let audio_pkts: Vec<Arc<Packet>> = audio_raw.into_iter().map(Arc::new).collect();

    let clip = ClipPackets {
        info: StreamInfo {
            video: video_info,
            audio: Some(audio_info),
        },
        video: video_pkts,
        audio: audio_pkts,
    };

    let dir = TempDir::new().unwrap();
    let out_path = dir.path().join("round_trip_10s.mp4");
    let stats = mux_clip(&clip, &out_path).expect("mux 10s clip");

    assert!(stats.bytes > 0);
    assert_eq!(stats.video_packets, total_frames as usize);

    // Check top-level MP4 box order: `moov` must appear before `mdat`.
    let boxes = parse_top_level_boxes(&out_path);
    let moov_pos = boxes
        .iter()
        .position(|b| b == b"moov")
        .expect("missing moov box");
    let mdat_pos = boxes
        .iter()
        .position(|b| b == b"mdat")
        .expect("missing mdat box");
    assert!(
        moov_pos < mdat_pos,
        "expected moov before mdat for +faststart, got boxes: {:?}",
        boxes
            .iter()
            .map(|b| std::str::from_utf8(b).unwrap_or("????"))
            .collect::<Vec<_>>()
    );

    // Read back with libavformat.
    let probed = probe_mp4(&out_path);
    let one_frame_s = 1.0 / f64::from(fps);
    assert!(
        (probed.video_duration_s - 10.0).abs() <= one_frame_s + 1e-4,
        "video duration {} s not within 1 frame ({:.4} s) of 10.0 s",
        probed.video_duration_s,
        one_frame_s
    );
    assert!(
        (probed.container_duration_s - 10.0).abs() <= one_frame_s + 0.03,
        "container duration {} s too far from 10.0 s",
        probed.container_duration_s
    );
    assert!(
        probed.first_video_keyframe,
        "first video packet must be a keyframe"
    );
    assert_eq!(probed.video_codec_id, ffi::AV_CODEC_ID_H264);
    assert_eq!(probed.audio_codec_id, ffi::AV_CODEC_ID_AAC);
    assert_eq!(probed.video_packets, total_frames as usize);
    // 10 s at 48 kHz = 468.75 AAC frames, padded to 469. All start at or after time zero.
    assert_eq!(stats.audio_packets, 469);
    assert_eq!(probed.audio_packets, 469);
}

/// Acceptance 2: A/V sync when audio packets start 300 ms before the first video keyframe.
/// After mux, audio start time is within one AAC frame (21.33 ms) of video time zero.
#[test]
fn acceptance_2_av_sync_audio_300ms_before_video() {
    let fps = 60u32;
    let video_t0 = Ticks::from_millis(10_000);
    let audio_t0 = video_t0 - Ticks::from_millis(300);

    let (video_info, video_pkts) =
        encode_synthetic_h264(c"h264_mf", 320, 240, fps, fps, 800_000, 120, video_t0);

    let mut aac = AacEncoder::new(48_000, 2, DEFAULT_AAC_BITRATE).unwrap();
    let audio_info = aac.info();
    // 2.3 s of audio starting 300 ms before `video_t0`.
    let chunk = make_sine_chunk(audio_t0, 48_000, 2, (48_000 * 23) / 10);
    let mut audio_raw = aac.encode(&chunk).unwrap();
    audio_raw.extend(aac.flush().unwrap());
    let total_audio_before_mux = audio_raw.len();
    let audio_pkts: Vec<Arc<Packet>> = audio_raw.into_iter().map(Arc::new).collect();
    // The first kept packet sets the expected audio start in the file, relative to video.
    let first_kept = audio_pkts
        .iter()
        .find(|p| p.time >= video_t0)
        .expect("audio after video time zero");
    let expected_offset_s = (first_kept.time - video_t0).as_secs_f64();

    let clip = ClipPackets {
        info: StreamInfo {
            video: video_info,
            audio: Some(audio_info),
        },
        video: video_pkts,
        audio: audio_pkts,
    };

    let dir = TempDir::new().unwrap();
    let out_path = dir.path().join("av_sync.mp4");
    let stats = mux_clip(&clip, &out_path).unwrap();

    // ~300 ms of leading audio (~14 AAC packets) must have been dropped.
    assert!(
        stats.audio_packets < total_audio_before_mux,
        "leading audio before video[0].time must be dropped"
    );

    let probed = probe_mp4(&out_path);
    let one_aac_frame_s = 1024.0 / 48_000.0; // 0.021333... s (21.33 ms)
    let sync_diff_s = (probed.audio_start_s - probed.video_start_s).abs();
    assert!(
        sync_diff_s <= one_aac_frame_s + 1e-6,
        "audio_start_s ({:.6} s) - video_start_s ({:.6} s) = {:.6} s exceeds one AAC frame ({:.6} s)",
        probed.audio_start_s,
        probed.video_start_s,
        sync_diff_s,
        one_aac_frame_s
    );
    assert!(
        probed.audio_start_s >= 0.0,
        "audio_start_s ({:.6} s) must not precede video time zero",
        probed.audio_start_s
    );
    // A muxer that rebases audio to zero on its own would pass the check above with up to
    // one AAC frame of error. Pin the start to the QPC offset of the first kept packet.
    let offset_s = probed.audio_start_s - probed.video_start_s;
    assert!(
        (offset_s - expected_offset_s).abs() <= 0.001,
        "audio starts {offset_s:.6} s after video, expected {expected_offset_s:.6} s"
    );
}

/// Decodes the audio track of `path` and returns the file time in seconds of the first
/// video packet and of the first decoded left-channel sample with `|x| >= threshold`.
fn video_start_and_audio_onset_s(path: &Path, threshold: f32) -> (f64, f64) {
    let c_path = CString::new(path.to_str().unwrap()).unwrap();
    let mut fmt: *mut ffi::AVFormatContext = ptr::null_mut();
    // SAFETY: Test-only FFmpeg demux and decode. Every pointer comes from the FFmpeg
    // allocator, is checked, and is freed before return.
    unsafe {
        let ret =
            ffi::avformat_open_input(&raw mut fmt, c_path.as_ptr(), ptr::null(), ptr::null_mut());
        assert!(ret >= 0, "avformat_open_input failed: {ret}");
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

/// The encoder delay (1024 priming samples) must not shift audio against video. A tone
/// starts at a known QPC time. After AAC encode, mux and AAC decode, it must start at the
/// same offset from video time zero. A priming error shifts it by one AAC frame (21.3 ms).
#[test]
fn audio_onset_lines_up_with_video_after_encoder_delay() {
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
    // 10 ms chunks (480 samples = 100,000 ticks exactly), as WASAPI delivers them.
    for start in (0..total).step_by(480) {
        let mut samples = Vec::with_capacity(480 * 2);
        for i in start..start + 480 {
            let v = if i >= onset_sample {
                0.5 * (TAU * 440.0 * ((i - onset_sample) as f32 / RATE as f32)).sin()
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

    let clip = ClipPackets {
        info: StreamInfo {
            video: video_info,
            audio: Some(audio_info),
        },
        video: video_pkts,
        audio: audio.into_iter().map(Arc::new).collect(),
    };
    let dir = TempDir::new().unwrap();
    let out_path = dir.path().join("onset.mp4");
    mux_clip(&clip, &out_path).unwrap();

    let (video_start_s, onset_s) = video_start_and_audio_onset_s(&out_path, 0.25);
    let measured = onset_s - video_start_s;
    let expected = onset_after_video.as_secs_f64();
    println!("tone onset after video time zero: {measured:.6} s (expected {expected:.6} s)");
    assert!(
        (measured - expected).abs() <= 0.003,
        "tone starts {measured:.6} s after video time zero, expected {expected:.6} s (limit 3 ms)"
    );
}

/// Acceptance 3: Size table test from far above to far below the clip size.
/// Verifies `file_size <= limit` whenever `over_limit == false`, `gops_dropped >= 1`
/// when the limit lies between full size and 1 GOP less, and `over_limit == true`
/// after 3 GOPs when the limit is far below.
#[test]
fn acceptance_3_size_table_save_within_limit() {
    let fps = 30u32;
    let gop_frames = 30u32; // 1 s GOPs
    let total_gops = 6u32; // 6 GOPs = 6 s clip
    let t0 = Ticks::from_secs(5);

    let (video_info, video_pkts) = encode_synthetic_h264(
        c"h264_mf",
        640,
        360,
        fps,
        gop_frames,
        1_500_000,
        gop_frames * total_gops,
        t0,
    );

    // Ensure keyframes exist at GOP boundaries so `save_within_limit` can trim GOPs.
    let keyframe_indices: Vec<usize> = video_pkts
        .iter()
        .enumerate()
        .filter_map(|(i, p)| p.keyframe.then_some(i))
        .collect();
    assert!(
        keyframe_indices.len() >= 5,
        "expected at least 5 keyframes across 6 GOPs, got {:?}",
        keyframe_indices
    );

    let mut aac = AacEncoder::new(48_000, 2, DEFAULT_AAC_BITRATE).unwrap();
    let audio_info = aac.info();
    let chunk = make_sine_chunk(t0, 48_000, 2, (total_gops as usize) * 48_000);
    let mut audio_raw = aac.encode(&chunk).unwrap();
    audio_raw.extend(aac.flush().unwrap());
    let audio_pkts: Vec<Arc<Packet>> = audio_raw.into_iter().map(Arc::new).collect();

    let base_clip = ClipPackets {
        info: StreamInfo {
            video: video_info,
            audio: Some(audio_info),
        },
        video: video_pkts,
        audio: audio_pkts,
    };

    let dir = TempDir::new().unwrap();

    // Measure exact muxed sizes with 0, 1, 2, and 3 GOPs dropped. The muxer drops the
    // audio before the new first keyframe itself.
    let mut sizes_by_drop = Vec::new();
    let mut probe_clip = base_clip.clone();
    for drop_idx in 0..=MAX_GOPS_DROPPED {
        let p = dir.path().join(format!("ref_drop_{drop_idx}.mp4"));
        let st = mux_clip(&probe_clip, &p).unwrap();
        sizes_by_drop.push(st.bytes);
        let next_kf = probe_clip
            .video
            .iter()
            .enumerate()
            .skip(1)
            .find_map(|(i, pk)| pk.keyframe.then_some(i))
            .unwrap();
        probe_clip.video.drain(0..next_kf);
    }

    let full_size = sizes_by_drop[0];
    let one_gop_less_size = sizes_by_drop[1];
    let two_gops_less_size = sizes_by_drop[2];
    let three_gops_less_size = sizes_by_drop[3];

    assert!(
        full_size > one_gop_less_size
            && one_gop_less_size > two_gops_less_size
            && two_gops_less_size > three_gops_less_size,
        "expected strictly decreasing sizes as GOPs are dropped: {sizes_by_drop:?}"
    );

    let mid_0_1 = (full_size + one_gop_less_size) / 2;
    let mid_1_2 = (one_gop_less_size + two_gops_less_size) / 2;
    let mid_2_3 = (two_gops_less_size + three_gops_less_size) / 2;

    let limits = [
        full_size * 10,           // far above
        full_size,                // exact full size
        full_size - 1,            // 1 byte below full size -> must drop >= 1 GOP
        mid_0_1,                  // between full and 1 GOP less
        one_gop_less_size,        // exact 1 GOP less
        mid_1_2,                  // between 1 and 2 GOPs less
        mid_2_3,                  // between 2 and 3 GOPs less
        three_gops_less_size,     // exact 3 GOPs less
        three_gops_less_size / 2, // below 3 GOPs less -> over_limit = true
        1_024,                    // far below -> over_limit = true
    ];

    for (case_idx, &limit) in limits.iter().enumerate() {
        let out_path = dir.path().join(format!("table_case_{case_idx}.mp4"));
        let outcome = save_within_limit(base_clip.clone(), &out_path, limit).unwrap();
        let disk_bytes = std::fs::metadata(&out_path).unwrap().len();
        assert!(
            !dir.path()
                .join(format!("table_case_{case_idx}.mp4.part"))
                .exists(),
            "limit={limit}: .part file remains after success"
        );
        // The fewest dropped GOPs that fit, or 3 and over_limit when nothing fits.
        match sizes_by_drop.iter().position(|&s| s <= limit) {
            Some(drops) => {
                assert!(
                    !outcome.over_limit,
                    "limit={limit}: {drops} dropped GOPs fit"
                );
                assert_eq!(outcome.gops_dropped, drops as u32, "limit={limit}");
            }
            None => {
                assert!(outcome.over_limit, "limit={limit}: nothing fits");
                assert_eq!(outcome.gops_dropped, MAX_GOPS_DROPPED, "limit={limit}");
            }
        }
        assert_eq!(
            outcome.bytes, disk_bytes,
            "SaveOutcome.bytes must equal actual file size on disk"
        );
        assert!(
            outcome.gops_dropped <= MAX_GOPS_DROPPED,
            "must drop at most {MAX_GOPS_DROPPED} GOPs"
        );

        if !outcome.over_limit {
            assert!(
                disk_bytes <= limit,
                "limit={limit}: over_limit is false, but disk_bytes={disk_bytes} > {limit}"
            );
        } else {
            assert!(
                disk_bytes > limit,
                "limit={limit}: over_limit is true, but disk_bytes={disk_bytes} <= {limit}"
            );
            assert_eq!(outcome.gops_dropped, MAX_GOPS_DROPPED);
        }

        if limit < full_size && limit >= one_gop_less_size {
            assert!(
                outcome.gops_dropped >= 1,
                "limit={limit} between full ({full_size}) and 1-GOP-less ({one_gop_less_size}) must have gops_dropped >= 1"
            );
            assert!(!outcome.over_limit);
        }
    }
}

/// Acceptance 4: No `.part` file remains after success or after an error
/// (tested by writing to a folder that does not exist).
#[test]
fn acceptance_4_no_part_file_after_success_or_error() {
    let t0 = Ticks::from_secs(1);
    let (video_info, video_pkts) =
        encode_synthetic_h264(c"h264_mf", 320, 240, 30, 30, 500_000, 30, t0);
    let clip = ClipPackets {
        info: StreamInfo {
            video: video_info,
            audio: None,
        },
        video: video_pkts,
        audio: Vec::new(),
    };

    let dir = TempDir::new().unwrap();

    // Success case: `ok.mp4` exists, `ok.mp4.part` does not.
    let ok_path = dir.path().join("ok.mp4");
    let ok_part = dir.path().join("ok.mp4.part");
    mux_clip(&clip, &ok_path).expect("mux to valid folder should succeed");
    assert!(ok_path.exists(), "final MP4 should exist");
    assert!(
        !ok_part.exists(),
        ".part file must not remain after success"
    );

    // Error case 1: writing to a folder that does not exist.
    let missing_dir = dir.path().join("does_not_exist_subdir");
    let bad_path = missing_dir.join("fail.mp4");
    let bad_part = missing_dir.join("fail.mp4.part");
    let err = mux_clip(&clip, &bad_path).expect_err("mux to missing folder must fail");
    assert!(
        matches!(err, MediaError::Ffmpeg { .. } | MediaError::Io { .. }),
        "unexpected error variant: {err:?}"
    );
    assert!(!bad_path.exists(), "partial output must not exist");
    assert!(!bad_part.exists(), ".part file must not exist");

    // Error case 2: error in existing folder (non-keyframe first packet) leaves neither `.part` nor output.
    let mut bad_clip = clip.clone();
    let mut non_kf = (*bad_clip.video[0]).clone();
    non_kf.keyframe = false;
    bad_clip.video[0] = Arc::new(non_kf);
    let invalid_out = dir.path().join("invalid.mp4");
    let invalid_part = dir.path().join("invalid.mp4.part");
    // Pre-create a stale `.part` file to verify error path removes any leftover `.part` too.
    std::fs::write(&invalid_part, b"stale").unwrap();
    let _ = mux_clip(&bad_clip, &invalid_out).expect_err("non-keyframe clip must fail");
    assert!(!invalid_out.exists());
    assert!(
        !invalid_part.exists(),
        "stale .part file must be removed on error"
    );

    // Error case 3: `save_within_limit` to a folder that does not exist.
    let err = save_within_limit(clip.clone(), &bad_path, 1_000)
        .expect_err("save to missing folder must fail");
    assert!(
        matches!(err, MediaError::Ffmpeg { .. }),
        "unexpected error: {err:?}"
    );
    assert!(!bad_path.exists() && !bad_part.exists());

    // Error case 4: the final rename fails after the `.part` file was written.
    let dir_target = dir.path().join("target_is_a_dir.mp4");
    let dir_target_part = dir.path().join("target_is_a_dir.mp4.part");
    std::fs::create_dir(&dir_target).unwrap();
    let rename_err = mux_clip(&clip, &dir_target).expect_err("rename onto directory must fail");
    assert!(matches!(rename_err, MediaError::Io { .. }));
    assert!(
        !dir_target_part.exists(),
        ".part file must be cleaned up when final rename fails"
    );
}

/// Acceptance 5: `AacEncoder` on 1 s of a 440 Hz sine at 48 kHz gives packets with
/// duration 1024, strictly increasing `time`, and 47 or 48 packets after `flush`.
#[test]
fn acceptance_5_aac_encoder_1s_sine() {
    let mut enc = AacEncoder::new(48_000, 2, DEFAULT_AAC_BITRATE).expect("open AacEncoder");
    let info = enc.info();
    assert_eq!(info.sample_rate, 48_000);
    assert_eq!(info.channels, 2);
    assert_eq!(info.bitrate, DEFAULT_AAC_BITRATE);
    assert!(
        !info.extradata.is_empty(),
        "AAC AudioSpecificConfig extradata required"
    );

    // Feed in realistic 10 ms (480-frame) WASAPI-sized chunks across 1.0 s = 100 chunks.
    let start = Ticks::from_secs(12);
    let full = make_sine_chunk(start, 48_000, 2, 48_000);
    let mut packets = Vec::new();
    for chunk_idx in 0..100usize {
        let frame_offset = chunk_idx * 480;
        let sample_start = frame_offset * 2;
        let sub = AudioChunk {
            time: start + Ticks(((frame_offset as i64) * Ticks::PER_SECOND) / 48_000),
            sample_rate: 48_000,
            channels: 2,
            samples: full.samples[sample_start..sample_start + 480 * 2].to_vec(),
        };
        packets.extend(enc.encode(&sub).expect("encode 10ms chunk"));
    }
    packets.extend(enc.flush().expect("flush AAC"));

    assert!(
        packets.len() == 47 || packets.len() == 48,
        "expected 47 or 48 AAC packets for 1 s at 48 kHz, got {}",
        packets.len()
    );
    assert_eq!(
        packets[0].time, start,
        "first AAC packet time must match input start"
    );
    assert_eq!(packets[0].pts, 0, "the priming packet must not be returned");

    for (i, pkt) in packets.iter().enumerate() {
        assert_eq!(pkt.stream, StreamKind::Audio);
        assert_eq!(pkt.duration, 1024, "packet {i} duration != 1024");
        assert!(pkt.keyframe);
        assert!(!pkt.data.is_empty(), "packet {i} payload is empty");
        if i > 0 {
            assert!(
                pkt.time > packets[i - 1].time,
                "packet {i} time {:?} not strictly greater than previous {:?}",
                pkt.time,
                packets[i - 1].time
            );
            assert_eq!(pkt.pts - packets[i - 1].pts, 1024);
        }
        // Packet `pts` counts input samples. Its time is that sample on the QPC clock.
        assert_eq!(
            pkt.time,
            start + Ticks(pkt.pts * Ticks::PER_SECOND / 48_000),
            "packet {i} time does not match input sample {}",
            pkt.pts
        );
    }
}

/// Acceptance 6: `AacSink` delivers encoded AAC packets to a test `PacketSink`.
#[test]
fn acceptance_6_aac_sink_delivers_packets() {
    #[derive(Default)]
    struct TestPacketSink {
        packets: Mutex<Vec<Packet>>,
    }

    impl PacketSink for TestPacketSink {
        fn push(&self, packet: Packet) {
            self.packets.lock().unwrap().push(packet);
        }
    }

    let test_sink = Arc::new(TestPacketSink::default());
    let encoder = AacEncoder::new(48_000, 2, DEFAULT_AAC_BITRATE).unwrap();
    let aac_sink = AacSink::new(encoder, test_sink.clone());

    let t0 = Ticks::from_secs(3);
    // Push two 250 ms chunks (total 0.5 s = 24,000 frames).
    aac_sink.push(make_sine_chunk(t0, 48_000, 2, 12_000));
    aac_sink.push(make_sine_chunk(
        t0 + Ticks::from_millis(250),
        48_000,
        2,
        12_000,
    ));
    aac_sink.flush().unwrap();

    let collected = test_sink.packets.lock().unwrap();
    // 24,000 / 1024 = 23.4375 -> 24 packets after flush.
    assert!(
        collected.len() >= 23 && collected.len() <= 24,
        "expected 23 or 24 packets for 0.5 s, got {}",
        collected.len()
    );
    assert!(
        collected
            .iter()
            .all(|p| p.stream == StreamKind::Audio && p.duration == 1024)
    );
}

/// GPU integration check: muxes real `h264_nvenc` High-profile packets + AAC and verifies
/// fast-start MP4 structure and stream metadata.
#[test]
#[ignore = "uses NVIDIA NVENC hardware encoder"]
fn gpu_nvenc_round_trip() {
    let fps = 60u32;
    let total_frames = 180u32; // 3.0 s
    let t0 = Ticks::from_secs(20);

    let (video_info, video_pkts) = encode_synthetic_h264(
        c"h264_nvenc",
        1280,
        720,
        fps,
        fps,
        4_000_000,
        total_frames,
        t0,
    );
    assert!(
        !video_info.extradata.is_empty(),
        "h264_nvenc with GLOBAL_HEADER must populate extradata"
    );

    let mut aac = AacEncoder::new(48_000, 2, DEFAULT_AAC_BITRATE).unwrap();
    let audio_info = aac.info();
    let chunk = make_sine_chunk(t0, 48_000, 2, 3 * 48_000);
    let mut audio_raw = aac.encode(&chunk).unwrap();
    audio_raw.extend(aac.flush().unwrap());

    let clip = ClipPackets {
        info: StreamInfo {
            video: video_info,
            audio: Some(audio_info),
        },
        video: video_pkts,
        audio: audio_raw.into_iter().map(Arc::new).collect(),
    };

    let dir = TempDir::new().unwrap();
    let out_path = dir.path().join("gpu_nvenc.mp4");
    let outcome = save_within_limit(clip, &out_path, 20_000_000).unwrap();
    assert!(!outcome.over_limit);
    assert_eq!(outcome.gops_dropped, 0);

    let boxes = parse_top_level_boxes(&out_path);
    let moov_pos = boxes.iter().position(|b| b == b"moov").unwrap();
    let mdat_pos = boxes.iter().position(|b| b == b"mdat").unwrap();
    assert!(moov_pos < mdat_pos);

    let probed = probe_mp4(&out_path);
    assert_eq!(probed.video_codec_id, ffi::AV_CODEC_ID_H264);
    assert_eq!(probed.audio_codec_id, ffi::AV_CODEC_ID_AAC);
    assert!(probed.first_video_keyframe);
    assert!((probed.video_duration_s - 3.0).abs() <= (1.0 / 60.0) + 1e-4);
}

/// WP-PF2 Decision 4.2: `reserved_moov_size` places `moov` before `mdat` in a single pass
/// while keeping unused `free` padding strictly under 16 KB.
#[test]
fn reserved_moov_places_moov_before_mdat_with_under_16kb_unused_space() {
    let fps = 30u32;
    let seconds = 4u32;
    let t0 = Ticks::from_secs(10);
    let (video_info, video_pkts) =
        encode_synthetic_h264(c"h264_mf", 320, 240, fps, fps, 800_000, fps * seconds, t0);
    let mut aac = AacEncoder::new(48_000, 2, DEFAULT_AAC_BITRATE).unwrap();
    let audio_info = aac.info();
    let chunk = make_sine_chunk(t0, 48_000, 2, seconds as usize * 48_000);
    let mut audio_raw = aac.encode(&chunk).unwrap();
    audio_raw.extend(aac.flush().unwrap());

    let clip = ClipPackets {
        info: StreamInfo {
            video: video_info,
            audio: Some(audio_info),
        },
        video: video_pkts,
        audio: audio_raw.into_iter().map(Arc::new).collect(),
    };
    let dir = TempDir::new().unwrap();
    let out_path = dir.path().join("reserved_moov.mp4");
    let stats = mux_clip(&clip, &out_path).unwrap();
    assert!(stats.bytes > 0);

    let boxes = parse_top_level_box_sizes(&out_path);
    let moov_pos = boxes.iter().position(|(b, _)| b == b"moov").unwrap();
    let mdat_pos = boxes.iter().position(|(b, _)| b == b"mdat").unwrap();
    assert!(moov_pos < mdat_pos, "boxes: {boxes:?}");

    let free_bytes: u64 = boxes
        .iter()
        .filter(|(b, _)| b == b"free")
        .map(|(_, sz)| *sz)
        .sum();
    assert!(
        free_bytes > 0 && free_bytes < 16_384,
        "expected single-pass reserved_moov_size free padding in 1..16384 B, got {free_bytes} B (boxes: {boxes:?})"
    );
}
