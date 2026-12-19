//! Test clips for the player: a moving noise pattern (detail like a game, with motion),
//! encoded on the CPU with the encoders of the pinned FFmpeg (`libopenh264`, `libaom-av1`).
//! No clip of the owner is used. The tests and `examples/bench.rs` share this file.

use std::ffi::{CString, c_int};
use std::path::{Path, PathBuf};
use std::ptr;

use rsmpeg::ffi;

/// The codec of a test clip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TestCodec {
    /// H.264 High profile with CABAC, as fn8 records it.
    H264,
    /// AV1.
    Av1,
}

/// A test clip.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ClipSpec {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) fps: u32,
    pub(crate) seconds: u32,
    pub(crate) codec: TestCodec,
    /// Bits for each second.
    pub(crate) bitrate: i64,
}

impl ClipSpec {
    /// A file name that tells the spec.
    pub(crate) fn file_name(&self) -> String {
        let codec = match self.codec {
            TestCodec::H264 => "h264",
            TestCodec::Av1 => "av1",
        };
        format!(
            "pattern-{}x{}-{}fps-{}s-{codec}-{}k.mp4",
            self.width,
            self.height,
            self.fps,
            self.seconds,
            self.bitrate / 1000
        )
    }
}

/// The clip of `spec` in `dir`; makes it when it is not there.
pub(crate) fn clip(dir: &Path, spec: &ClipSpec) -> PathBuf {
    let path = dir.join(spec.file_name());
    if !path.exists() {
        std::fs::create_dir_all(dir).expect("make the folder of the test clips");
        let part = path.with_extension("part");
        make_clip(&part, spec);
        std::fs::rename(&part, &path).expect("move the test clip in place");
    }
    path
}

/// A pseudo-random noise in blocks of 4 x 4 pixels with fine grain, as luma values of the
/// limited range.
fn texture(width: usize, height: usize) -> Vec<u8> {
    let hash = |x: usize, y: usize| -> u32 {
        let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77);
        h ^= h >> 15;
        h = h.wrapping_mul(0x2C1B_3C6D);
        h ^ (h >> 13)
    };
    let mut out = vec![0u8; width * height];
    for (y, row) in out.chunks_exact_mut(width).enumerate() {
        for (x, v) in row.iter_mut().enumerate() {
            let coarse = hash(x / 4, y / 4) % 160;
            let fine = hash(x, y) % 40;
            *v = (24 + coarse + fine) as u8;
        }
    }
    out
}

/// Writes the clip of `spec` to `path` (MP4, a key frame each second, no B-frames).
pub(crate) fn make_clip(path: &Path, spec: &ClipSpec) {
    let (w, h) = (spec.width as usize, spec.height as usize);
    const PAD: usize = 512;
    let tex_w = w + PAD;
    let tex = texture(tex_w, h + PAD);
    let c_path = CString::new(path.to_str().expect("a UTF-8 path")).expect("no NUL byte");
    let name = match spec.codec {
        TestCodec::H264 => c"libopenh264",
        TestCodec::Av1 => c"libaom-av1",
    };
    // SAFETY: test code. Each pointer comes from FFmpeg and is checked before use; each
    // object is freed at the end of this block.
    unsafe {
        let codec = ffi::avcodec_find_encoder_by_name(name.as_ptr());
        assert!(!codec.is_null(), "the pinned FFmpeg has no {name:?}");
        let mut c = ffi::avcodec_alloc_context3(codec);
        assert!(!c.is_null());
        (*c).width = spec.width as c_int;
        (*c).height = spec.height as c_int;
        (*c).pix_fmt = ffi::AV_PIX_FMT_YUV420P;
        (*c).time_base = ffi::AVRational {
            num: 1,
            den: spec.fps as c_int,
        };
        (*c).framerate = ffi::AVRational {
            num: spec.fps as c_int,
            den: 1,
        };
        (*c).gop_size = spec.fps as c_int;
        (*c).keyint_min = spec.fps as c_int;
        (*c).max_b_frames = 0;
        (*c).bit_rate = spec.bitrate;
        (*c).color_range = ffi::AVCOL_RANGE_MPEG;
        (*c).colorspace = ffi::AVCOL_SPC_BT709;
        (*c).color_primaries = ffi::AVCOL_PRI_BT709;
        (*c).color_trc = ffi::AVCOL_TRC_BT709;
        (*c).thread_count = 4;
        (*c).flags |= ffi::AV_CODEC_FLAG_GLOBAL_HEADER as c_int;
        let mut opts: *mut ffi::AVDictionary = ptr::null_mut();
        let mut set = |k: &std::ffi::CStr, v: &std::ffi::CStr| {
            ffi::av_dict_set(&raw mut opts, k.as_ptr(), v.as_ptr(), 0);
        };
        match spec.codec {
            TestCodec::H264 => {
                (*c).profile = ffi::AV_PROFILE_H264_HIGH as c_int;
                set(c"coder", c"cabac");
                set(c"allow_skip_frames", c"0");
            }
            TestCodec::Av1 => {
                set(c"cpu-used", c"8");
                set(c"usage", c"realtime");
                set(c"row-mt", c"1");
                set(c"tiles", c"2x2");
            }
        }
        let ret = ffi::avcodec_open2(c, codec, &raw mut opts);
        ffi::av_dict_free(&raw mut opts);
        assert!(ret >= 0, "open {name:?}: {ret}");

        let mut oc: *mut ffi::AVFormatContext = ptr::null_mut();
        assert!(
            ffi::avformat_alloc_output_context2(
                &raw mut oc,
                ptr::null(),
                c"mp4".as_ptr(),
                c_path.as_ptr()
            ) >= 0
        );
        let st = ffi::avformat_new_stream(oc, ptr::null());
        assert!(!st.is_null());
        assert!(ffi::avcodec_parameters_from_context((*st).codecpar, c) >= 0);
        (*st).time_base = (*c).time_base;
        (*st).avg_frame_rate = (*c).framerate;
        assert!(
            ffi::avio_open(
                &raw mut (*oc).pb,
                c_path.as_ptr(),
                ffi::AVIO_FLAG_WRITE as c_int
            ) >= 0
        );
        assert!(ffi::avformat_write_header(oc, ptr::null_mut()) >= 0);

        let mut frame = ffi::av_frame_alloc();
        (*frame).width = spec.width as c_int;
        (*frame).height = spec.height as c_int;
        (*frame).format = ffi::AV_PIX_FMT_YUV420P;
        assert!(ffi::av_frame_get_buffer(frame, 32) >= 0);
        let mut packet = ffi::av_packet_alloc();
        let drain = |packet: *mut ffi::AVPacket| {
            loop {
                let ret = ffi::avcodec_receive_packet(c, packet);
                if ret == ffi::AVERROR(ffi::EAGAIN) || ret == ffi::AVERROR_EOF {
                    return;
                }
                assert!(ret >= 0, "avcodec_receive_packet: {ret}");
                ffi::av_packet_rescale_ts(packet, (*c).time_base, (*st).time_base);
                (*packet).stream_index = 0;
                assert!(ffi::av_interleaved_write_frame(oc, packet) >= 0);
            }
        };
        let frames = spec.fps * spec.seconds;
        for index in 0..frames as usize {
            assert!(ffi::av_frame_make_writable(frame) >= 0);
            // Luma: the texture moves 3 pixels right and 2 down for each frame.
            let (dx, dy) = ((index * 3) % PAD, (index * 2) % PAD);
            let stride = (*frame).linesize[0] as usize;
            for row in 0..h {
                let src = &tex[(row + dy) * tex_w + dx..][..w];
                std::slice::from_raw_parts_mut((*frame).data[0].add(row * stride), w)
                    .copy_from_slice(src);
            }
            // Chroma: bands that move down.
            for plane in 1..3 {
                let stride = (*frame).linesize[plane] as usize;
                for row in 0..h.div_ceil(2) {
                    let v = 128 + (((row + index * (plane + 1)) / 8) % 32) as i32 - 16;
                    std::slice::from_raw_parts_mut((*frame).data[plane].add(row * stride), w / 2)
                        .fill(v as u8);
                }
            }
            (*frame).pts = index as i64;
            (*frame).pict_type = if index % spec.fps as usize == 0 {
                ffi::AV_PICTURE_TYPE_I
            } else {
                ffi::AV_PICTURE_TYPE_NONE
            };
            assert!(ffi::avcodec_send_frame(c, frame) >= 0);
            drain(packet);
        }
        assert!(ffi::avcodec_send_frame(c, ptr::null()) >= 0);
        drain(packet);
        assert!(ffi::av_write_trailer(oc) >= 0);
        ffi::avio_closep(&raw mut (*oc).pb);
        ffi::avformat_free_context(oc);
        ffi::av_packet_free(&raw mut packet);
        ffi::av_frame_free(&raw mut frame);
        ffi::avcodec_free_context(&raw mut c);
    }
}
