//! Generates a 1600 x 900, 60 fps H.264 High + AAC-LC 128 kbps test clip through
//! `fn8_media::save_within_limit`.
//!
//! ```text
//! cargo run -p fn8-media --example sample_clip -- --out <path> [--seconds 15] [--limit-bytes 20000000] [--nvenc]
//! ```
//!
//! Uses `h264_mf` by default (headless, no GPU required). Pass `--nvenc` to encode with
//! `h264_nvenc`. The video contains scrolling BT.709 color bars, a moving motion marker,
//! and a bitmap frame counter. The stereo 48 kHz audio track is silent until 2.0 s and
//! then plays a 1 kHz sine tone.

use std::f64::consts::TAU;
use std::ffi::CStr;
use std::path::PathBuf;
use std::process::ExitCode;
use std::ptr;
use std::sync::Arc;

use bytes::Bytes;
use fn8_media::{AacEncoder, DEFAULT_AAC_BITRATE, save_within_limit};
use fn8_types::Ticks;
use fn8_types::budget::{DISCORD_FREE_LIMIT_BYTES, video_bitrate};
use fn8_types::media::{
    AudioChunk, ClipPackets, Packet, Rational, StreamInfo, StreamKind, VideoCodec, VideoStreamInfo,
};
use rsmpeg::ffi;

const WIDTH: u32 = 1600;
const HEIGHT: u32 = 900;
const FPS: u32 = 60;
const GOP_FRAMES: u32 = FPS;
const AUDIO_SAMPLE_RATE: u32 = 48_000;
const AUDIO_CHANNELS: u16 = 2;
const TONE_START_SAMPLES: usize = 2 * AUDIO_SAMPLE_RATE as usize;
const TONE_FREQ_HZ: f64 = 1000.0;
const TONE_AMPLITUDE: f32 = 0.35;

/// 5x7 bitmap glyphs for digits `0`-`9`, `.`, and space. Each row uses bits 4..=0 (MSB left).
const FONT_5X7: [[u8; 7]; 12] = [
    [
        0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110,
    ], // 0
    [
        0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
    ], // 1
    [
        0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111,
    ], // 2
    [
        0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110,
    ], // 3
    [
        0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010,
    ], // 4
    [
        0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110,
    ], // 5
    [
        0b01110, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b01110,
    ], // 6
    [
        0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
    ], // 7
    [
        0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110,
    ], // 8
    [
        0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110,
    ], // 9
    [
        0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b01100,
    ], // .
    [
        0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000,
    ], // space
];

/// BT.709 limited-range (Y: 16..=235, UV: 16..=240) SMPTE-style color bars: `(Y, U, V)`.
const COLOR_BARS: [(u8, u8, u8); 8] = [
    (235, 128, 128), // white
    (210, 16, 146),  // yellow
    (170, 166, 16),  // cyan
    (145, 54, 34),   // green
    (106, 202, 222), // magenta
    (81, 90, 240),   // red
    (41, 240, 110),  // blue
    (32, 128, 128),  // dark gray
];

enum Failure {
    Usage(String),
    Run(String),
}

struct Args {
    out: PathBuf,
    seconds: u32,
    limit_bytes: u64,
    use_nvenc: bool,
}

fn parse_args() -> Result<Args, Failure> {
    let mut args = Args {
        out: PathBuf::new(),
        seconds: 15,
        limit_bytes: DISCORD_FREE_LIMIT_BYTES,
        use_nvenc: false,
    };

    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut next_val = |flag: &str| {
            it.next()
                .ok_or_else(|| Failure::Usage(format!("{flag} requires a value")))
        };
        match arg.as_str() {
            "--out" => args.out = PathBuf::from(next_val("--out")?),
            "--seconds" => {
                args.seconds = next_val("--seconds")?
                    .parse()
                    .map_err(|_| Failure::Usage("--seconds must be a positive integer".into()))?;
            }
            "--limit-bytes" => {
                args.limit_bytes = next_val("--limit-bytes")?.parse().map_err(|_| {
                    Failure::Usage("--limit-bytes must be a positive integer".into())
                })?;
            }
            "--nvenc" => args.use_nvenc = true,
            "-h" | "--help" => {
                return Err(Failure::Usage(
                    "usage: sample_clip --out <path> [--seconds 15] [--limit-bytes 20000000] [--nvenc]"
                        .into(),
                ));
            }
            other => return Err(Failure::Usage(format!("unknown argument: {other}"))),
        }
    }

    if args.out.as_os_str().is_empty() {
        return Err(Failure::Usage("--out <path> is required".into()));
    }
    if args.seconds == 0 || args.seconds > 600 {
        return Err(Failure::Usage("--seconds must be between 1 and 600".into()));
    }
    if args.limit_bytes == 0 {
        return Err(Failure::Usage(
            "--limit-bytes must be greater than 0".into(),
        ));
    }
    Ok(args)
}

struct EncoderGuard {
    ctx: *mut ffi::AVCodecContext,
    frame: *mut ffi::AVFrame,
    pkt: *mut ffi::AVPacket,
}

impl Drop for EncoderGuard {
    fn drop(&mut self) {
        // SAFETY: `pkt`, `frame`, and `ctx` are uniquely owned by `EncoderGuard` and
        // allocated by FFmpeg's matching allocators (or null if allocation failed).
        unsafe {
            if !self.pkt.is_null() {
                ffi::av_packet_free(&raw mut self.pkt);
            }
            if !self.frame.is_null() {
                ffi::av_frame_free(&raw mut self.frame);
            }
            if !self.ctx.is_null() {
                ffi::avcodec_free_context(&raw mut self.ctx);
            }
        }
    }
}

struct PatternTemplates {
    y_row: Vec<u8>,
    uv_row: Vec<u8>,
}

impl PatternTemplates {
    fn new(width: usize) -> Self {
        let mut y_row = vec![16u8; width * 2];
        let mut uv_row = vec![128u8; width * 2];
        let bar_w = width / COLOR_BARS.len();

        for x in 0..width {
            let bar_idx = (x / bar_w).min(COLOR_BARS.len() - 1);
            let (y, u, v) = COLOR_BARS[bar_idx];
            y_row[x] = y;
            y_row[width + x] = y;
            if x % 2 == 0 {
                uv_row[x] = u;
                uv_row[x + 1] = v;
                uv_row[width + x] = u;
                uv_row[width + x + 1] = v;
            }
        }
        Self { y_row, uv_row }
    }
}

struct Nv12Surface<'a> {
    y_plane: &'a mut [u8],
    y_stride: usize,
    uv_plane: &'a mut [u8],
    uv_stride: usize,
    width: usize,
    height: usize,
}

/// Renders one synthetic NV12 frame: scrolling color bars, a moving high-contrast marker,
/// and a large bitmap frame counter (`FFFFF SS.SS`).
fn draw_nv12_frame(surface: &mut Nv12Surface<'_>, frame_idx: u32, templates: &PatternTemplates) {
    let width = surface.width;
    let height = surface.height;
    // Keep horizontal shifts even so interleaved UV byte pairs stay aligned.
    let top_shift = ((frame_idx as usize * 6) % width) & !1;
    let bot_shift = (width - (((frame_idx as usize * 10) % width) & !1)) % width;
    let split_y = (height * 3) / 4;

    for row in 0..height {
        let shift = if row < split_y { top_shift } else { bot_shift };
        let dst = &mut surface.y_plane[row * surface.y_stride..row * surface.y_stride + width];
        dst.copy_from_slice(&templates.y_row[shift..shift + width]);
    }
    for row in 0..(height / 2) {
        let shift = if row * 2 < split_y {
            top_shift
        } else {
            bot_shift
        };
        let dst = &mut surface.uv_plane[row * surface.uv_stride..row * surface.uv_stride + width];
        dst.copy_from_slice(&templates.uv_row[shift..shift + width]);
    }

    // Moving white marker box sweeping horizontally across the middle band.
    let box_w = 96usize;
    let box_h = 96usize;
    let max_x = width - box_w;
    let period = max_x * 2;
    let phase = (frame_idx as usize * 16) % period;
    let box_x = (if phase < max_x { phase } else { period - phase }) & !1;
    let box_y = (height / 2 - box_h / 2) & !1;
    fill_nv12_rect(surface, box_x, box_y, box_w, box_h, (235, 128, 128));

    // Dark HUD box in the top-left corner for the frame counter and elapsed time.
    let hud_x = 48usize;
    let hud_y = 48usize;
    let hud_w = 640usize;
    let hud_h = 112usize;
    fill_nv12_rect(surface, hud_x, hud_y, hud_w, hud_h, (20, 128, 128));

    let secs_hundredths = (u64::from(frame_idx) * 100) / u64::from(FPS);
    let label = format!(
        "{frame_idx:05} {:02}.{:02}",
        secs_hundredths / 100,
        secs_hundredths % 100
    );
    draw_text_y(
        surface.y_plane,
        surface.y_stride,
        hud_x + 28,
        hud_y + 28,
        8,
        235,
        label.as_bytes(),
    );
}

fn fill_nv12_rect(
    surface: &mut Nv12Surface<'_>,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    yuv: (u8, u8, u8),
) {
    let (luma, u, v) = yuv;
    for row in y..(y + h) {
        surface.y_plane[row * surface.y_stride + x..row * surface.y_stride + x + w].fill(luma);
    }
    let uv_x = x & !1;
    let uv_w = w & !1;
    for row in (y / 2)..((y + h) / 2) {
        let slice = &mut surface.uv_plane
            [row * surface.uv_stride + uv_x..row * surface.uv_stride + uv_x + uv_w];
        for pair in slice.as_chunks_mut::<2>().0 {
            pair[0] = u;
            pair[1] = v;
        }
    }
}

fn draw_text_y(
    y_plane: &mut [u8],
    y_stride: usize,
    origin_x: usize,
    origin_y: usize,
    scale: usize,
    luma: u8,
    text: &[u8],
) {
    let advance = 6 * scale;
    for (idx, &ch) in text.iter().enumerate() {
        let glyph_idx = match ch {
            b'0'..=b'9' => usize::from(ch - b'0'),
            b'.' => 10,
            _ => 11,
        };
        let glyph = FONT_5X7[glyph_idx];
        let gx = origin_x + idx * advance;
        for (row_idx, &bits) in glyph.iter().enumerate() {
            for col_idx in 0..5usize {
                if (bits & (1 << (4 - col_idx))) != 0 {
                    let px = gx + col_idx * scale;
                    let py = origin_y + row_idx * scale;
                    for dy in 0..scale {
                        let start = (py + dy) * y_stride + px;
                        y_plane[start..start + scale].fill(luma);
                    }
                }
            }
        }
    }
}

fn encode_video(
    encoder_name: &CStr,
    bitrate: u32,
    total_frames: u32,
    start_time: Ticks,
) -> Result<(VideoStreamInfo, Vec<Arc<Packet>>), String> {
    // SAFETY: `encoder_name` is a valid NUL-terminated C string; returns a static descriptor.
    let codec = unsafe { ffi::avcodec_find_encoder_by_name(encoder_name.as_ptr()) };
    if codec.is_null() {
        return Err(format!("FFmpeg encoder {encoder_name:?} not found"));
    }

    // SAFETY: Allocates owned FFmpeg encoder context, frame, and packet; freed by `EncoderGuard`.
    let guard = unsafe {
        EncoderGuard {
            ctx: ffi::avcodec_alloc_context3(codec),
            frame: ffi::av_frame_alloc(),
            pkt: ffi::av_packet_alloc(),
        }
    };
    if guard.ctx.is_null() || guard.frame.is_null() || guard.pkt.is_null() {
        return Err("failed to allocate FFmpeg encoder objects".into());
    }

    // SAFETY: Configuring `guard.ctx` prior to `avcodec_open2`; `opts` is always freed.
    let open_ret = unsafe {
        let ctx = guard.ctx;
        (*ctx).width = WIDTH as i32;
        (*ctx).height = HEIGHT as i32;
        (*ctx).pix_fmt = ffi::AV_PIX_FMT_NV12;
        (*ctx).time_base = ffi::AVRational {
            num: 1,
            den: FPS as i32,
        };
        (*ctx).framerate = ffi::AVRational {
            num: FPS as i32,
            den: 1,
        };
        (*ctx).bit_rate = i64::from(bitrate);
        (*ctx).rc_max_rate = i64::from(bitrate);
        (*ctx).rc_buffer_size = bitrate as i32;
        (*ctx).gop_size = GOP_FRAMES as i32;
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
            ffi::av_dict_set(&raw mut opts, c"rc".as_ptr(), c"vbr".as_ptr(), 0);
            ffi::av_dict_set(&raw mut opts, c"profile".as_ptr(), c"high".as_ptr(), 0);
            ffi::av_dict_set(&raw mut opts, c"spatial-aq".as_ptr(), c"0".as_ptr(), 0);
            ffi::av_dict_set(&raw mut opts, c"temporal-aq".as_ptr(), c"0".as_ptr(), 0);
            ffi::av_dict_set(&raw mut opts, c"rc-lookahead".as_ptr(), c"0".as_ptr(), 0);
        }
        let ret = ffi::avcodec_open2(ctx, codec, &raw mut opts);
        ffi::av_dict_free(&raw mut opts);
        ret
    };
    if open_ret < 0 {
        return Err(format!(
            "avcodec_open2({encoder_name:?}) failed: {open_ret}"
        ));
    }

    // SAFETY: Allocates reusable NV12 plane buffers on `guard.frame`.
    let buf_ret = unsafe {
        (*guard.frame).format = ffi::AV_PIX_FMT_NV12;
        (*guard.frame).width = WIDTH as i32;
        (*guard.frame).height = HEIGHT as i32;
        (*guard.frame).color_range = ffi::AVCOL_RANGE_MPEG;
        (*guard.frame).color_primaries = ffi::AVCOL_PRI_BT709;
        (*guard.frame).color_trc = ffi::AVCOL_TRC_BT709;
        (*guard.frame).colorspace = ffi::AVCOL_SPC_BT709;
        ffi::av_frame_get_buffer(guard.frame, 32)
    };
    if buf_ret < 0 {
        return Err(format!("av_frame_get_buffer failed: {buf_ret}"));
    }

    let templates = PatternTemplates::new(WIDTH as usize);
    let mut raw_packets: Vec<(Bytes, bool)> = Vec::with_capacity(total_frames as usize);
    let eagain = ffi::AVERROR(ffi::EAGAIN);

    let drain = |out: &mut Vec<(Bytes, bool)>| -> Result<(), String> {
        loop {
            // SAFETY: `guard.ctx` and `guard.pkt` are valid and owned exclusively here.
            let r = unsafe { ffi::avcodec_receive_packet(guard.ctx, guard.pkt) };
            if r == eagain || r == ffi::AVERROR_EOF {
                return Ok(());
            }
            if r < 0 {
                return Err(format!("avcodec_receive_packet failed: {r}"));
            }
            // SAFETY: `guard.pkt` holds valid encoded bytes until `av_packet_unref`.
            unsafe {
                let slice =
                    std::slice::from_raw_parts((*guard.pkt).data, (*guard.pkt).size as usize);
                let is_key = ((*guard.pkt).flags & ffi::AV_PKT_FLAG_KEY as i32) != 0;
                out.push((Bytes::copy_from_slice(slice), is_key));
                ffi::av_packet_unref(guard.pkt);
            }
        }
    };

    for idx in 0..total_frames {
        // SAFETY: `av_frame_make_writable` grants exclusive write access to the NV12 planes
        // before drawing and sending the frame to the encoder.
        let send_ret = unsafe {
            let wr = ffi::av_frame_make_writable(guard.frame);
            if wr < 0 {
                return Err(format!("av_frame_make_writable failed at {idx}: {wr}"));
            }
            let y_stride = (*guard.frame).linesize[0] as usize;
            let uv_stride = (*guard.frame).linesize[1] as usize;
            let h = HEIGHT as usize;
            let y_plane = std::slice::from_raw_parts_mut((*guard.frame).data[0], y_stride * h);
            let uv_plane =
                std::slice::from_raw_parts_mut((*guard.frame).data[1], uv_stride * (h / 2));

            let mut surface = Nv12Surface {
                y_plane,
                y_stride,
                uv_plane,
                uv_stride,
                width: WIDTH as usize,
                height: h,
            };
            draw_nv12_frame(&mut surface, idx, &templates);

            (*guard.frame).pts = i64::from(idx);
            if idx % GOP_FRAMES == 0 {
                (*guard.frame).pict_type = ffi::AV_PICTURE_TYPE_I;
                (*guard.frame).flags = ffi::AV_FRAME_FLAG_KEY as i32;
            } else {
                (*guard.frame).pict_type = ffi::AV_PICTURE_TYPE_NONE;
                (*guard.frame).flags = 0;
            }
            ffi::avcodec_send_frame(guard.ctx, guard.frame)
        };
        if send_ret < 0 {
            return Err(format!("avcodec_send_frame failed at {idx}: {send_ret}"));
        }
        drain(&mut raw_packets)?;
    }

    // SAFETY: Passing NULL flushes remaining buffered frames from the encoder.
    let flush_ret = unsafe { ffi::avcodec_send_frame(guard.ctx, ptr::null()) };
    if flush_ret < 0 {
        return Err(format!("avcodec_send_frame(NULL) failed: {flush_ret}"));
    }
    drain(&mut raw_packets)?;

    // Read extradata after streaming (`h264_mf` populates extradata once encoding runs).
    // SAFETY: `guard.ctx` is valid and alive until `guard` drops.
    let extradata = unsafe {
        if !(*guard.ctx).extradata.is_null() && (*guard.ctx).extradata_size > 0 {
            let slice = std::slice::from_raw_parts(
                (*guard.ctx).extradata,
                (*guard.ctx).extradata_size as usize,
            );
            Bytes::copy_from_slice(slice)
        } else {
            Bytes::new()
        }
    };

    if raw_packets.len() != total_frames as usize {
        return Err(format!(
            "expected {total_frames} video packets, encoder produced {}",
            raw_packets.len()
        ));
    }
    if !raw_packets[0].1 {
        return Err("first encoded video packet is not a keyframe".into());
    }

    let packets: Vec<Arc<Packet>> = raw_packets
        .into_iter()
        .enumerate()
        .map(|(i, (data, keyframe))| {
            let offset_ticks = (i as i128 * i128::from(Ticks::PER_SECOND)) / i128::from(FPS);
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
        width: WIDTH,
        height: HEIGHT,
        fps: Rational::new(FPS as i32, 1),
        time_base: Rational::new(1, FPS as i32),
        extradata,
        bitrate,
    };
    Ok((info, packets))
}

fn encode_audio(
    seconds: u32,
    start_time: Ticks,
) -> Result<(fn8_types::media::AudioStreamInfo, Vec<Arc<Packet>>), String> {
    let mut encoder = AacEncoder::new(AUDIO_SAMPLE_RATE, AUDIO_CHANNELS, DEFAULT_AAC_BITRATE)
        .map_err(|e| format!("open AAC encoder: {e}"))?;
    let info = encoder.info();

    let total_samples = seconds as usize * AUDIO_SAMPLE_RATE as usize;
    let chunk_frames = 4_800usize; // 100 ms chunks
    let mut packets = Vec::new();

    for chunk_start in (0..total_samples).step_by(chunk_frames) {
        let count = (total_samples - chunk_start).min(chunk_frames);
        let mut samples = Vec::with_capacity(count * usize::from(AUDIO_CHANNELS));
        for i in 0..count {
            let sample_idx = chunk_start + i;
            let val = if sample_idx >= TONE_START_SAMPLES {
                let t = (sample_idx - TONE_START_SAMPLES) as f64 / f64::from(AUDIO_SAMPLE_RATE);
                TONE_AMPLITUDE * (TAU * TONE_FREQ_HZ * t).sin() as f32
            } else {
                0.0
            };
            samples.push(val);
            samples.push(val);
        }

        let offset_ticks = (chunk_start as i64 * Ticks::PER_SECOND) / i64::from(AUDIO_SAMPLE_RATE);
        let chunk = AudioChunk {
            time: start_time + Ticks(offset_ticks),
            sample_rate: AUDIO_SAMPLE_RATE,
            channels: AUDIO_CHANNELS,
            samples,
        };
        let encoded = encoder
            .encode(&chunk)
            .map_err(|e| format!("encode AAC audio: {e}"))?;
        packets.extend(encoded.into_iter().map(Arc::new));
    }

    let tail = encoder
        .flush()
        .map_err(|e| format!("flush AAC encoder: {e}"))?;
    packets.extend(tail.into_iter().map(Arc::new));

    Ok((info, packets))
}

fn run() -> Result<(), Failure> {
    let args = parse_args()?;
    let bitrate = video_bitrate(args.limit_bytes, args.seconds, DEFAULT_AAC_BITRATE)
        .ok_or_else(|| Failure::Usage("--limit-bytes leaves no budget for video".into()))?;
    let encoder_name = if args.use_nvenc {
        c"h264_nvenc"
    } else {
        c"h264_mf"
    };

    if let Some(parent) = args.out.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)
            .map_err(|e| Failure::Run(format!("create output directory: {e}")))?;
    }

    let start_time = Ticks::from_secs(10);
    let total_frames = args.seconds * FPS;
    let (video_info, video_packets) =
        encode_video(encoder_name, bitrate, total_frames, start_time).map_err(Failure::Run)?;
    let (audio_info, audio_packets) =
        encode_audio(args.seconds, start_time).map_err(Failure::Run)?;

    let clip = ClipPackets {
        info: StreamInfo {
            video: video_info,
            audio: Some(audio_info),
        },
        video: video_packets,
        audio: audio_packets,
    };

    let outcome = save_within_limit(clip, &args.out, args.limit_bytes)
        .map_err(|e| Failure::Run(format!("save_within_limit failed: {e}")))?;

    println!(
        "sample_clip: encoder={} {}x{}@{}fps bitrate={}bps bytes={} limit={} duration={:.3}s gops_dropped={} over_limit={} out={}",
        encoder_name.to_string_lossy(),
        WIDTH,
        HEIGHT,
        FPS,
        bitrate,
        outcome.bytes,
        args.limit_bytes,
        outcome.duration.as_secs_f64(),
        outcome.gops_dropped,
        outcome.over_limit,
        args.out.display(),
    );
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(Failure::Usage(msg)) => {
            eprintln!("sample_clip: {msg}");
            ExitCode::from(2)
        }
        Err(Failure::Run(msg)) => {
            eprintln!("sample_clip: {msg}");
            ExitCode::from(1)
        }
    }
}
