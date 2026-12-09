//! Re-encode: GPU decode, the output timeline of the speed parts, crop and scale on the GPU,
//! the text items and Smooth, and the encoder of the GPU vendor (`*_nvenc` or `*_amf`) with
//! the settings of `docs/PLAN.md` section 5.4. Exact cut points.
//!
//! Two threads: the decode thread reads, decodes, picks the frame of each output frame and
//! crops and scales it on the GPU; the calling thread draws the text items, runs Smooth and
//! encodes. The GPU decoder and encoder are separate engines, so they work at the same time.

use std::cell::Cell;
use std::path::Path;
use std::ptr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::sync_channel;

use bytes::Bytes;
use fn8_types::config::EncoderSpeed;
use fn8_types::edit::TextItem;
use fn8_types::media::{Packet, Rational, StreamKind, VideoCodec, VideoStreamInfo};
use rsmpeg::ffi;

use crate::av::{
    AvPacket, BufferRef, CodecContext, Frame, Input, UploadPool, check, cuda_device, download,
    ffmpeg_error, no_memory, open_codec,
};
use crate::copy::ticks;
use crate::d3d11::{self, Scaler};
use crate::gpu::{self, DeviceKind, Vendor};
use crate::graph::Graph;
use crate::probe::Source;
use crate::run::VideoOut;
use crate::smooth::Smoother;
use crate::text::{SubtitleOverlay, SubtitleSpec, TextOverlay};
use crate::timeline::{Span, total_frames};
use crate::{CropArea, ExportError};

/// Output frames that the decode thread may have ready before the encode thread takes them.
const QUEUE_FRAMES: usize = 8;
/// Decoder surfaces above the minimum of the codec (D3D11): the queue holds decoded frames,
/// and the decode thread holds the current and the next decoded frame.
const EXTRA_DECODER_FRAMES: i32 = QUEUE_FRAMES as i32 + 4;

/// The GPU of an export: the adapter, its vendor and its device.
pub(crate) struct Gpu {
    pub(crate) device: BufferRef,
    pub(crate) vendor: Vendor,
    /// The adapter description, for messages.
    pub(crate) name: String,
}

impl Gpu {
    /// The GPU of `wanted` (`ExportSettings::gpu`, see [`gpu::pick`]) with the device of its
    /// vendor ([`gpu::device_kind`]): on NVIDIA the CUDA device with the LUID of the adapter
    /// (the default CUDA device when no CUDA device has it), on AMD the `d3d11va` device of
    /// the adapter.
    pub(crate) fn open(wanted: Option<&str>) -> Result<Gpu, ExportError> {
        let adapters = gpu::adapters();
        let adapter = gpu::pick(&adapters, wanted);
        let (vendor, name) = adapter.map_or((Vendor::Other, String::new()), |a| {
            (a.vendor, a.name.clone())
        });
        let kind = match gpu::device_kind(vendor, &name)? {
            _ if forced_d3d11() => DeviceKind::D3d11,
            kind => kind,
        };
        let device = match kind {
            DeviceKind::Cuda => {
                let index = adapter.and_then(|a| gpu::cuda_index(a.luid));
                if index.is_none() {
                    tracing::warn!("no CUDA device has the LUID of {name}; the export uses CUDA 0");
                }
                cuda_device(index)?
            }
            DeviceKind::D3d11 => d3d11::device(adapter.map(|a| a.index))?,
        };
        Ok(Gpu {
            device,
            vendor,
            name,
        })
    }
}

/// Test hook of the D3D11 GPU tests on NVIDIA (`tests/gpu.rs`): `FN8_EXPORT_FORCE_D3D11=1`
/// takes the D3D11 path on any GPU. Debug builds only: the shipped program never reads it.
fn forced_d3d11() -> bool {
    cfg!(debug_assertions) && std::env::var_os("FN8_EXPORT_FORCE_D3D11").is_some_and(|v| v == "1")
}

/// How the encoder spends bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rate {
    /// Variable bitrate with this peak in bits per second.
    Bitrate(u32),
    /// Constant quality 1 to 100.
    Quality(u8),
}

/// The output of one encode.
#[derive(Clone, Copy, Debug)]
pub(crate) struct EncodeSettings {
    /// H.264 or AV1.
    pub(crate) codec: VideoCodec,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) fps: u32,
    pub(crate) rate: Rate,
    /// Use the budget guard: needed when the file must fit a size limit.
    pub(crate) guard: bool,
    /// The preset of the encoder.
    pub(crate) speed: EncoderSpeed,
}

impl EncodeSettings {
    /// The bitrate, or `0` for constant quality.
    pub(crate) const fn bitrate(&self) -> u32 {
        match self.rate {
            Rate::Bitrate(bitrate) => bitrate,
            Rate::Quality(_) => 0,
        }
    }
}

/// The NVENC preset of `speed` for an output `height` pixels high
/// (`docs/research/export-speed.md` section 4). `Balanced`: H.264 `p3` has the VMAF of `p5`
/// (92.70 against 92.73 at 1440p60) in 54% of the time. AV1 `p3` loses 0.14 VMAF at 1080p60
/// and 4.94 Mbps, but 0.81 at 1440p60; above 1080 lines AV1 takes `p4` (0.27 lower).
const fn nvenc_preset(codec: VideoCodec, speed: EncoderSpeed, height: u32) -> &'static str {
    match (speed, codec) {
        (EncoderSpeed::Fast, _) => "p1",
        (EncoderSpeed::Balanced, VideoCodec::H264) => "p3",
        (EncoderSpeed::Balanced, VideoCodec::Av1) if height <= 1080 => "p3",
        (EncoderSpeed::Balanced, VideoCodec::Av1) => "p4",
        (EncoderSpeed::Slow, _) => "p7",
    }
}

/// The AMF quality preset of `speed`.
const fn amf_quality(speed: EncoderSpeed) -> &'static str {
    match speed {
        EncoderSpeed::Fast => "speed",
        EncoderSpeed::Balanced => "balanced",
        EncoderSpeed::Slow => "quality",
    }
}

/// The quantizer of constant quality `quality` (1 to 100, 100 = best): H.264 51 to 16 (80
/// gives 23), AV1 63 to 21 on the NVENC scale (80 gives 29). Lower is better.
pub(crate) fn quantizer(codec: VideoCodec, quality: u8) -> u32 {
    let q = f64::from(quality.clamp(1, 100));
    match codec {
        VideoCodec::H264 => (51.0 - (q * 0.35).round()) as u32,
        VideoCodec::Av1 => (63.0 - (q * 0.42).round()) as u32,
    }
}

/// The encoder options of `vendor` for `settings`.
fn encoder_options(vendor: Vendor, settings: &EncodeSettings) -> Vec<(&'static str, String)> {
    let codec = settings.codec;
    match vendor {
        Vendor::Amd => {
            let mut options = vec![
                ("usage", "transcoding".to_string()),
                ("quality", amf_quality(settings.speed).to_string()),
                ("forced_idr", "1".to_string()),
                ("max_b_frames", "0".to_string()),
            ];
            if codec == VideoCodec::H264 {
                options.push(("profile", "high".to_string()));
            }
            match settings.rate {
                Rate::Bitrate(_) => options.push(("rc", "vbr_peak".to_string())),
                Rate::Quality(quality) => {
                    // AMF AV1 takes quantizers 0 to 255: 4 steps for each NVENC step.
                    let qp = match codec {
                        VideoCodec::H264 => quantizer(codec, quality),
                        VideoCodec::Av1 => quantizer(codec, quality) * 4,
                    };
                    options.push(("rc", "cqp".to_string()));
                    options.push(("qp_i", qp.to_string()));
                    options.push(("qp_p", qp.to_string()));
                }
            }
            options
        }
        Vendor::Nvidia | Vendor::Other => {
            let mut options = vec![
                (
                    "preset",
                    nvenc_preset(codec, settings.speed, settings.height).to_string(),
                ),
                ("tune", "hq".to_string()),
                ("rc", "vbr".to_string()),
                ("forced-idr", "1".to_string()),
                ("spatial-aq", "0".to_string()),
                ("temporal-aq", "0".to_string()),
                ("rc-lookahead", "0".to_string()),
                ("multipass", "disabled".to_string()),
            ];
            if codec == VideoCodec::H264 {
                options.push(("profile", "high".to_string()));
            }
            if let Rate::Quality(quality) = settings.rate {
                options.push(("cq", quantizer(codec, quality).to_string()));
            }
            options
        }
    }
}

/// A hard cap on the encoder output, the same rule as the recorder (`fn8-encode`): a token
/// bucket of 0.75 s at the target bitrate, in units of bits x fps. While it is empty, the
/// next output frame repeats the last frame. A repeat costs almost no bits, so every window
/// of N seconds carries at most the bits of N + 0.75 seconds plus the frames in flight.
#[derive(Clone, Debug)]
struct BudgetGuard {
    fps: i64,
    per_frame: i64,
    capacity: i64,
    tokens: i64,
}

impl BudgetGuard {
    fn new(bitrate: u32, fps: u32) -> BudgetGuard {
        let per_frame = i64::from(bitrate);
        let capacity = per_frame * i64::from(fps) * 3 / 4;
        BudgetGuard {
            fps: i64::from(fps),
            per_frame,
            capacity,
            tokens: capacity,
        }
    }

    fn over(&self) -> bool {
        self.tokens < 0
    }

    fn frame_sent(&mut self) {
        self.tokens = (self.tokens + self.per_frame).min(self.capacity);
    }

    fn packet(&mut self, bytes: usize) {
        self.tokens -= bytes as i64 * 8 * self.fps;
    }
}

/// `AVCodecContext::get_format` that selects D3D11 frames (`d3d11va`). Without them, the
/// decoder open fails: the export never falls back to a CPU decode.
unsafe extern "C" fn d3d11_format(
    _ctx: *mut ffi::AVCodecContext,
    formats: *const ffi::AVPixelFormat,
) -> ffi::AVPixelFormat {
    // SAFETY: FFmpeg passes a list that ends with `AV_PIX_FMT_NONE`.
    unsafe { find_format(formats, ffi::AV_PIX_FMT_D3D11) }
}

/// `AVCodecContext::get_format` that selects CUDA frames (NVDEC).
unsafe extern "C" fn cuda_format(
    _ctx: *mut ffi::AVCodecContext,
    formats: *const ffi::AVPixelFormat,
) -> ffi::AVPixelFormat {
    // SAFETY: FFmpeg passes a list that ends with `AV_PIX_FMT_NONE`.
    unsafe { find_format(formats, ffi::AV_PIX_FMT_CUDA) }
}

/// `wanted` if the list `formats` has it, else `AV_PIX_FMT_NONE`.
///
/// # Safety
/// `formats` must be a list that ends with `AV_PIX_FMT_NONE`.
unsafe fn find_format(
    formats: *const ffi::AVPixelFormat,
    wanted: ffi::AVPixelFormat,
) -> ffi::AVPixelFormat {
    // SAFETY: the caller guarantees the end marker.
    unsafe {
        let mut p = formats;
        while *p != ffi::AV_PIX_FMT_NONE {
            if *p == wanted {
                return wanted;
            }
            p = p.add(1);
        }
    }
    ffi::AV_PIX_FMT_NONE
}

/// The GPU video decoder of the source, with its own input for seeks.
struct Decoder {
    input: Input,
    ctx: CodecContext,
    packet: AvPacket,
    video_index: usize,
    /// The end of the file was reached and the decoder drains.
    draining: bool,
}

/// The options of a `*_cuvid` decoder that crop `crop` (full height) of a `width` wide source
/// in the decoder of the GPU. The decoder crops exactly; its scaler is not used, because it
/// lowered VMAF by 0.3 to 0.4 against `scale_cuda` (`docs/research/export-speed.md`
/// section 4).
fn cuvid_options(width: u32, crop: Option<CropArea>) -> Vec<(&'static str, String)> {
    crop.map(|c| {
        let right = width.saturating_sub(c.x + c.width);
        ("crop", format!("0x0x{}x{right}", c.x))
    })
    .into_iter()
    .collect()
}

impl Decoder {
    /// The decoder of `source` on `device`. On CUDA it is the `*_cuvid` decoder of the codec
    /// (NVDEC with its own parser: 15% faster than the `cuda` hwaccel on AV1), which also
    /// applies `crop`. On D3D11 it is the native decoder with `d3d11va`, and the frames keep
    /// the source size.
    fn open(
        source: &Source,
        device: &BufferRef,
        crop: Option<CropArea>,
    ) -> Result<Decoder, ExportError> {
        let input = Input::open_header(&source.path)?;
        input.keep_only(&[source.video_index]);
        let d3d11 = device.device_type() == ffi::AV_HWDEVICE_TYPE_D3D11VA;
        // SAFETY: the stream belongs to `input`; its parameters stay valid with it.
        let par = unsafe { (*input.stream(source.video_index)).codecpar };
        // SAFETY: plain field read of valid parameters.
        let codec_id = unsafe { (*par).codec_id };
        let name = match (d3d11, codec_id) {
            (false, ffi::AV_CODEC_ID_H264) => c"h264_cuvid",
            (false, ffi::AV_CODEC_ID_AV1) => c"av1_cuvid",
            (false, ffi::AV_CODEC_ID_HEVC) => c"hevc_cuvid",
            // For AV1 the first registered decoder is `libdav1d`, which has no GPU path: the
            // native `av1` decoder decodes on the GPU.
            (true, ffi::AV_CODEC_ID_AV1) => c"av1",
            (true, ffi::AV_CODEC_ID_H264) => c"h264",
            (true, ffi::AV_CODEC_ID_HEVC) => c"hevc",
            _ => {
                return Err(ExportError::UnsupportedSource {
                    path: source.path.clone(),
                    reason: "the export decodes H.264, HEVC and AV1 video".into(),
                });
            }
        };
        // SAFETY: valid C string; the lookup reads static codec tables.
        let decoder = unsafe { ffi::avcodec_find_decoder_by_name(name.as_ptr()) };
        if decoder.is_null() {
            return Err(ExportError::ComponentNotFound(
                "video decoder of the source",
            ));
        }
        let options = if d3d11 {
            Vec::new()
        } else {
            cuvid_options(source.info.width, crop)
        };
        let ctx = CodecContext::new(decoder)?;
        // SAFETY: `ctx.0` is a new context for `decoder`; the device reference is copied.
        unsafe {
            check(
                "avcodec_parameters_to_context",
                ffi::avcodec_parameters_to_context(ctx.0, par),
            )?;
            (*ctx.0).pkt_timebase = source.video_time_base;
            (*ctx.0).hw_device_ctx = ffi::av_buffer_ref(device.0);
            if (*ctx.0).hw_device_ctx.is_null() {
                return Err(no_memory("av_buffer_ref"));
            }
            if d3d11 {
                (*ctx.0).get_format = Some(d3d11_format);
                (*ctx.0).extra_hw_frames = EXTRA_DECODER_FRAMES;
            } else {
                (*ctx.0).get_format = Some(cuda_format);
            }
            open_codec(ctx.0, decoder, &options)?;
        }
        Ok(Decoder {
            input,
            ctx,
            packet: AvPacket::new()?,
            video_index: source.video_index,
            draining: false,
        })
    }

    /// Moves to the keyframe at or before `pts` and empties the decoder.
    fn seek(&mut self, pts: i64) -> Result<(), ExportError> {
        // SAFETY: open input and decoder.
        unsafe {
            check(
                "av_seek_frame",
                ffi::av_seek_frame(
                    self.input.ctx,
                    self.video_index as i32,
                    pts,
                    ffi::AVSEEK_FLAG_BACKWARD as i32,
                ),
            )?;
            ffi::avcodec_flush_buffers(self.ctx.0);
        }
        self.draining = false;
        Ok(())
    }

    /// The next decoded frame, or `None` at the end of the file.
    fn next(&mut self) -> Result<Option<Frame>, ExportError> {
        let frame = Frame::new()?;
        loop {
            // SAFETY: open decoder and valid frame.
            let ret = unsafe { ffi::avcodec_receive_frame(self.ctx.0, frame.0) };
            if ret >= 0 {
                return Ok(Some(frame));
            }
            if ret == ffi::AVERROR_EOF {
                return Ok(None);
            }
            if ret != ffi::AVERROR(ffi::EAGAIN) {
                return Err(ffmpeg_error("avcodec_receive_frame", ret));
            }
            if self.draining {
                return Ok(None);
            }
            self.feed()?;
        }
    }

    /// Sends the next video packet, or the drain request at the end of the file.
    fn feed(&mut self) -> Result<(), ExportError> {
        loop {
            // SAFETY: open input and valid, empty packet.
            let ret = unsafe { ffi::av_read_frame(self.input.ctx, self.packet.0) };
            if ret == ffi::AVERROR_EOF {
                // SAFETY: a null packet starts the drain.
                let ret = unsafe { ffi::avcodec_send_packet(self.ctx.0, ptr::null()) };
                if ret < 0 && ret != ffi::AVERROR_EOF {
                    return Err(ffmpeg_error("avcodec_send_packet", ret));
                }
                self.draining = true;
                return Ok(());
            }
            check("av_read_frame", ret)?;
            // SAFETY: the packet was filled by `av_read_frame`; the decoder takes its own
            // reference, then the packet is unreferenced.
            let ret = unsafe {
                let ret = if (*self.packet.0).stream_index as usize == self.video_index {
                    Some(ffi::avcodec_send_packet(self.ctx.0, self.packet.0))
                } else {
                    None
                };
                ffi::av_packet_unref(self.packet.0);
                ret
            };
            match ret {
                None => continue,
                Some(r) if r < 0 && r != ffi::AVERROR_INVALIDDATA => {
                    return Err(ffmpeg_error("avcodec_send_packet", r));
                }
                Some(_) => return Ok(()),
            }
        }
    }
}

/// The video encoder of the GPU on GPU frames, with the packets it made.
struct Encoder {
    ctx: CodecContext,
    packet: AvPacket,
    info: VideoStreamInfo,
    guard: Option<BudgetGuard>,
    packets: Vec<Arc<Packet>>,
}

impl Encoder {
    /// Opens the encoder of `vendor` for `settings.codec` on frames of the pool `frames`. An
    /// AV1 encoder that is missing or does not open gives [`ExportError::NoAv1Encoder`].
    fn open(
        frames: *mut ffi::AVBufferRef,
        settings: &EncodeSettings,
        vendor: Vendor,
        gpu_name: &str,
    ) -> Result<Encoder, ExportError> {
        let name = gpu::encoder(vendor, gpu_name, settings.codec)?;
        let no_av1 = |err: ExportError| match settings.codec {
            VideoCodec::Av1 => ExportError::NoAv1Encoder(err.to_string()),
            VideoCodec::H264 => err,
        };
        // SAFETY: valid C string; the lookup reads static codec tables.
        let codec = unsafe { ffi::avcodec_find_encoder_by_name(name.as_ptr()) };
        if codec.is_null() {
            return Err(no_av1(ExportError::ComponentNotFound(
                match name.to_bytes() {
                    b"h264_nvenc" => "encoder 'h264_nvenc'",
                    b"av1_nvenc" => "encoder 'av1_nvenc'",
                    b"h264_amf" => "encoder 'h264_amf'",
                    _ => "encoder 'av1_amf'",
                },
            )));
        }
        let ctx = CodecContext::new(codec)?;
        let fps = settings.fps as i32;
        let bitrate = settings.bitrate();
        let options = encoder_options(vendor, settings);
        // SAFETY: `ctx.0` is a new context for `codec`; `frames` is a valid GPU frame pool,
        // of which the context takes its own reference.
        unsafe {
            let c = ctx.0;
            (*c).width = settings.width as i32;
            (*c).height = settings.height as i32;
            (*c).pix_fmt = (*(*frames).data.cast::<ffi::AVHWFramesContext>()).format;
            (*c).sw_pix_fmt = ffi::AV_PIX_FMT_NV12;
            (*c).time_base = ffi::AVRational { num: 1, den: fps };
            (*c).framerate = ffi::AVRational { num: fps, den: 1 };
            (*c).sample_aspect_ratio = ffi::AVRational { num: 1, den: 1 };
            if bitrate > 0 {
                (*c).bit_rate = i64::from(bitrate);
                (*c).rc_max_rate = i64::from(bitrate);
                (*c).rc_buffer_size = bitrate.min(i32::MAX as u32) as i32;
            }
            (*c).gop_size = fps;
            (*c).max_b_frames = 0;
            (*c).color_range = ffi::AVCOL_RANGE_MPEG;
            (*c).color_primaries = ffi::AVCOL_PRI_BT709;
            (*c).color_trc = ffi::AVCOL_TRC_BT709;
            (*c).colorspace = ffi::AVCOL_SPC_BT709;
            (*c).flags |= ffi::AV_CODEC_FLAG_GLOBAL_HEADER as i32;
            (*c).hw_frames_ctx = ffi::av_buffer_ref(frames);
            if (*c).hw_frames_ctx.is_null() {
                return Err(no_memory("av_buffer_ref"));
            }
            open_codec(c, codec, &options).map_err(no_av1)?;
        }
        // SAFETY: the open encoder keeps `extradata_size` bytes at `extradata`.
        let extradata = unsafe {
            let c = ctx.0;
            if (*c).extradata.is_null() || (*c).extradata_size <= 0 {
                Bytes::new()
            } else {
                Bytes::copy_from_slice(std::slice::from_raw_parts(
                    (*c).extradata,
                    (*c).extradata_size as usize,
                ))
            }
        };
        Ok(Encoder {
            ctx,
            packet: AvPacket::new()?,
            info: VideoStreamInfo {
                codec: settings.codec,
                width: settings.width,
                height: settings.height,
                fps: Rational::new(fps, 1),
                time_base: Rational::new(1, fps),
                extradata,
                bitrate,
            },
            guard: (settings.guard && bitrate > 0).then(|| BudgetGuard::new(bitrate, settings.fps)),
            packets: Vec::new(),
        })
    }

    /// Sends `frame` (`None`: the drain request) and takes the packets that are ready.
    fn send(&mut self, frame: Option<&Frame>) -> Result<(), ExportError> {
        let raw = frame.map_or(ptr::null_mut(), |f| f.0);
        // SAFETY: open encoder; the frame is valid or null. The encoder takes its own reference.
        let ret = unsafe { ffi::avcodec_send_frame(self.ctx.0, raw) };
        if ret < 0 && !(frame.is_none() && ret == ffi::AVERROR_EOF) {
            return Err(ffmpeg_error("avcodec_send_frame", ret));
        }
        if frame.is_some()
            && let Some(guard) = self.guard.as_mut()
        {
            guard.frame_sent();
        }
        loop {
            // SAFETY: open encoder and valid, empty packet.
            let ret = unsafe { ffi::avcodec_receive_packet(self.ctx.0, self.packet.0) };
            if ret == ffi::AVERROR(ffi::EAGAIN) || ret == ffi::AVERROR_EOF {
                return Ok(());
            }
            check("avcodec_receive_packet", ret)?;
            // SAFETY: the packet holds `size` bytes of encoder output; it is unreferenced
            // after the copy.
            let packet = unsafe {
                let p = self.packet.0;
                let data = Bytes::copy_from_slice(std::slice::from_raw_parts(
                    (*p).data,
                    (*p).size as usize,
                ));
                let packet = Packet {
                    stream: StreamKind::Video,
                    data,
                    pts: (*p).pts,
                    dts: (*p).dts,
                    duration: (*p).duration.max(1),
                    keyframe: (*p).flags & ffi::AV_PKT_FLAG_KEY as i32 != 0,
                    time: ticks((*p).pts, self.info.time_base),
                };
                ffi::av_packet_unref(p);
                packet
            };
            if let Some(guard) = self.guard.as_mut() {
                guard.packet(packet.data.len());
            }
            self.packets.push(Arc::new(packet));
        }
    }

    fn over_budget(&self) -> bool {
        self.guard.as_ref().is_some_and(BudgetGuard::over)
    }
}

/// A decoded frame and its time in seconds from time zero.
struct Timed {
    seconds: f64,
    frame: Frame,
}

/// The edits that change the picture of a re-encode.
pub(crate) struct VideoEdits<'a> {
    /// The kept ranges in the export.
    pub(crate) spans: &'a [Span],
    /// The 9:16 crop of the source picture.
    pub(crate) crop: Option<CropArea>,
    /// The text items, in clip times.
    pub(crate) texts: &'a [TextItem],
    /// The subtitles that the picture shows, in clip times (`None`: no subtitles).
    pub(crate) subtitles: Option<SubtitleSpec<'a>>,
    /// The folder of the RIFE helper when Smooth is on.
    pub(crate) smooth: Option<&'a Path>,
}

/// One encoder of the output with its budget guard state.
struct Slot {
    settings: EncodeSettings,
    encoder: Option<Encoder>,
    last_sent: Option<Frame>,
    frames_held: u64,
}

impl Slot {
    /// Encodes `frame` as output frame `k`, or the last frame again while the encoder output
    /// is above the budget.
    fn send(&mut self, frame: &Frame, k: u64, gpu: &Gpu) -> Result<(), ExportError> {
        let over = self.encoder.as_ref().is_some_and(Encoder::over_budget);
        let send = match self.last_sent.as_ref().filter(|_| over) {
            Some(last) => {
                self.frames_held += 1;
                last.clone_ref()?
            }
            None => {
                self.last_sent = Some(frame.clone_ref()?);
                frame.clone_ref()?
            }
        };
        // SAFETY: `send` is a frame owned here. The picture type of the source must not
        // force keyframes in the output, so it is cleared.
        unsafe {
            (*send.0).pts = k as i64;
            (*send.0).duration = 1;
            (*send.0).pict_type = ffi::AV_PICTURE_TYPE_NONE;
        }
        if self.encoder.is_none() {
            // SAFETY: plain field read; the frame keeps its pool alive.
            let frames = unsafe { (*send.0).hw_frames_ctx };
            if frames.is_null() {
                return Err(ExportError::InvalidJob(
                    "the encoder got a frame that is not on the GPU".into(),
                ));
            }
            self.encoder = Some(Encoder::open(
                frames,
                &self.settings,
                gpu.vendor,
                &gpu.name,
            )?);
        }
        self.encoder
            .as_mut()
            .expect("opened above")
            .send(Some(&send))
    }

    fn finish(self, source: &Source) -> Result<VideoOut, ExportError> {
        let mut encoder = self.encoder.ok_or_else(|| ExportError::UnsupportedSource {
            path: source.path.clone(),
            reason: "no frame to encode".into(),
        })?;
        encoder.send(None)?;
        if encoder.packets.first().is_none_or(|p| !p.keyframe) {
            return Err(ExportError::InvalidJob(
                "the encoder output does not start with a keyframe".into(),
            ));
        }
        Ok(VideoOut {
            info: encoder.info.clone(),
            packets: std::mem::take(&mut encoder.packets),
            frames_held: self.frames_held,
        })
    }
}

/// The last stage of the re-encode: text items and subtitles, then one encoder for each of the
/// settings (each with its budget guard). Takes output frames in order.
pub(crate) struct Output<'a> {
    width: u32,
    height: u32,
    gpu: &'a Gpu,
    texts: Vec<TextOverlay>,
    subtitles: Option<SubtitleOverlay>,
    upload: Option<UploadPool>,
    slots: Vec<Slot>,
    /// The next output frame.
    k: u64,
    total: u64,
    progress: &'a dyn Fn(f32),
    /// The highest part reported: the progress never goes back within one encode.
    reported: Cell<f32>,
}

impl<'a> Output<'a> {
    fn new(
        settings: &[EncodeSettings],
        gpu: &'a Gpu,
        texts: &[TextItem],
        subtitles: Option<&SubtitleSpec<'_>>,
        total: u64,
        progress: &'a dyn Fn(f32),
    ) -> Result<Self, ExportError> {
        let first = settings
            .first()
            .ok_or_else(|| ExportError::InvalidJob("no encoder settings".into()))?;
        let (width, height) = (first.width, first.height);
        let texts = texts
            .iter()
            .map(|t| TextOverlay::new(t, width, height))
            .collect::<Result<Vec<_>, _>>()?;
        let subtitles = subtitles
            .map(|spec| SubtitleOverlay::new(spec, width, height))
            .transpose()?;
        Ok(Output {
            width,
            height,
            gpu,
            texts,
            subtitles,
            upload: None,
            slots: settings
                .iter()
                .map(|&settings| Slot {
                    settings,
                    encoder: None,
                    last_sent: None,
                    frames_held: 0,
                })
                .collect(),
            k: 0,
            total: total.max(1),
            progress,
            reported: Cell::new(0.0),
        })
    }

    /// Reports the part that is done, with `extra` frames of the work in progress.
    pub(crate) fn report(&self, extra: f64) {
        let part = ((self.k as f64 + extra) / self.total as f64).min(1.0) as f32;
        if part > self.reported.get() {
            self.reported.set(part);
            (self.progress)(part);
        }
    }

    fn text_at(&self, source_ms: f64) -> Option<&TextOverlay> {
        self.texts.iter().find(|t| t.shows(source_ms))
    }

    /// True when the frame of `source_ms` gets a text item or a subtitle.
    fn draws_at(&self, source_ms: f64) -> bool {
        self.text_at(source_ms).is_some()
            || self.subtitles.as_ref().is_some_and(|s| s.shows(source_ms))
    }

    /// Blends the text item and the subtitle of `source_ms` into the frame in memory `sw`:
    /// the subtitles last (section 18.13 rule 2).
    fn draw(&mut self, sw: &Frame, source_ms: f64) -> Result<(), ExportError> {
        if let Some(text) = self.text_at(source_ms) {
            text.blend(sw)?;
        }
        if let Some(subtitles) = self.subtitles.as_mut() {
            subtitles.blend(sw, source_ms)?;
        }
        Ok(())
    }

    fn upload(&mut self, sw: &Frame) -> Result<Frame, ExportError> {
        if self.upload.is_none() {
            self.upload = Some(UploadPool::new(&self.gpu.device, self.width, self.height)?);
        }
        self.upload.as_ref().expect("made above").upload(sw)
    }

    /// Sends the GPU frame `frame`, the picture at the source time `source_ms`.
    fn send(&mut self, frame: Frame, source_ms: f64) -> Result<(), ExportError> {
        let frame = if self.draws_at(source_ms) {
            let sw = download(&frame)?;
            self.draw(&sw, source_ms)?;
            self.upload(&sw)?
        } else {
            frame
        };
        self.encode(&frame)
    }

    /// Sends the NV12 frame in memory `sw`, the picture at the source time `source_ms`.
    pub(crate) fn send_memory(&mut self, sw: Frame, source_ms: f64) -> Result<(), ExportError> {
        self.draw(&sw, source_ms)?;
        let frame = self.upload(&sw)?;
        self.encode(&frame)
    }

    /// Encodes `frame` as the next output frame in each slot.
    fn encode(&mut self, frame: &Frame) -> Result<(), ExportError> {
        for slot in &mut self.slots {
            slot.send(frame, self.k, self.gpu)?;
        }
        self.k += 1;
        self.report(0.0);
        Ok(())
    }

    fn finish(self, source: &Source) -> Result<Vec<VideoOut>, ExportError> {
        self.slots.into_iter().map(|s| s.finish(source)).collect()
    }
}

/// One step of the pictures of a re-encode.
enum Message {
    /// The picture of the next output frame (on the GPU) and the source time it shows, in
    /// milliseconds.
    Frame(Frame, f64),
    /// The end of a span: Smooth runs on the frames of the span.
    SpanEnd,
}

/// The pictures of the output frames, in order: the decode of the kept ranges, the pick of the
/// frame of each output frame, and the crop and scale on the GPU (CUDA: the crop in the
/// `*_cuvid` decoder, then `scale_cuda`; D3D11: both on the video processor).
///
/// Output frame `k` is at `k / fps` seconds. It shows the last source frame at or before the
/// source time of `k` in its span (half a source frame of tolerance), so a lower frame rate or
/// a speed above 1x drops frames, a speed below 1x repeats frames, and nothing drifts across
/// spans.
struct Pictures<'a> {
    source: &'a Source,
    spans: &'a [Span],
    crop: Option<CropArea>,
    picture: EncodeSettings,
    device: &'a BufferRef,
    decoder: Decoder,
    /// The scale stage, from the first decoded frame.
    stage: Option<Stage>,
    tolerance: f64,
    /// The span of the next output frame, and true once the decoder is at its start.
    span: usize,
    started: bool,
    /// The next output frame.
    k: u64,
    current: Option<Timed>,
    pending: Option<Timed>,
    /// The picture of `current`, for the next output frame that shows it again.
    current_out: Option<Frame>,
}

impl<'a> Pictures<'a> {
    fn open(
        source: &'a Source,
        spans: &'a [Span],
        crop: Option<CropArea>,
        picture: EncodeSettings,
        device: &'a BufferRef,
    ) -> Result<Self, ExportError> {
        let decoder = Decoder::open(source, device, crop)?;
        Ok(Pictures {
            source,
            spans,
            crop,
            picture,
            device,
            decoder,
            stage: None,
            tolerance: 0.5 / f64::from(source.info.fps),
            span: 0,
            started: false,
            k: 0,
            current: None,
            pending: None,
            current_out: None,
        })
    }

    /// Seconds from time zero of a decoded frame.
    fn seconds_of(&self, frame: &Frame) -> Option<f64> {
        // SAFETY: a decoded frame; plain field reads.
        let ts = unsafe {
            if (*frame.0).best_effort_timestamp != ffi::AV_NOPTS_VALUE {
                (*frame.0).best_effort_timestamp
            } else {
                (*frame.0).pts
            }
        };
        (ts != ffi::AV_NOPTS_VALUE).then(|| self.source.video_seconds(ts))
    }

    /// The next step, or `None` after the last span.
    fn next(&mut self, cancel: &AtomicBool) -> Result<Option<Message>, ExportError> {
        if cancel.load(Ordering::Relaxed) {
            return Err(ExportError::Cancelled);
        }
        let Some(&span) = self.spans.get(self.span) else {
            return Ok(None);
        };
        if !self.started {
            let start = self.source.video_pts(f64::from(span.start_ms) / 1000.0);
            self.decoder.seek(start)?;
            self.started = true;
            self.k = span.k_start;
            self.current = None;
            self.pending = None;
            self.current_out = None;
        }
        if self.k >= span.k_end {
            self.span += 1;
            self.started = false;
            return Ok(Some(Message::SpanEnd));
        }
        let target = span.source_seconds(self.k, self.picture.fps);
        self.k += 1;
        loop {
            if self.pending.is_none() {
                let next = self.decoder.next()?;
                self.pending = next.map(|frame| Timed {
                    seconds: self.seconds_of(&frame).unwrap_or(target),
                    frame,
                });
            }
            let take = match (&self.pending, &self.current) {
                (Some(next), Some(_)) => next.seconds <= target + self.tolerance,
                (Some(_), None) => true,
                (None, _) => false,
            };
            if !take {
                break;
            }
            self.current = self.pending.take();
            self.current_out = None;
        }
        let shown = match self.current.as_ref() {
            Some(shown) => shown.frame.clone_ref()?,
            None => {
                return Err(ExportError::UnsupportedSource {
                    path: self.source.path.clone(),
                    reason: "the decoder gave no frame for a segment".into(),
                });
            }
        };
        let out = match self.current_out.as_ref() {
            Some(out) => out.clone_ref()?,
            None => {
                let out = self.picture_of(&shown)?;
                self.current_out = Some(out.clone_ref()?);
                out
            }
        };
        Ok(Some(Message::Frame(out, target * 1000.0)))
    }

    /// The output picture of the decoded frame `frame`.
    fn picture_of(&mut self, frame: &Frame) -> Result<Frame, ExportError> {
        if self.stage.is_none() {
            self.stage = Some(Stage::new(frame, self.device, self.crop, &self.picture)?);
        }
        match self.stage.as_mut().expect("set above") {
            Stage::Scaler(scaler) => scaler.process(frame),
            Stage::Scale(graph) => {
                graph.push(Some(frame.clone_ref()?))?;
                graph
                    .pull()?
                    .ok_or_else(|| ExportError::InvalidJob("scale_cuda gave no frame".into()))
            }
            Stage::Same => frame.clone_ref(),
        }
    }
}

/// The scale of the decoded frames.
enum Stage {
    /// D3D11: the video processor crops and scales.
    Scaler(Scaler),
    /// CUDA: `scale_cuda` (its default filter, as before WP-X3) after the crop of the decoder.
    Scale(Graph),
    /// CUDA frames that already are the output picture.
    Same,
}

impl Stage {
    /// The stage for the decoded frame `frame` (CUDA frames come cropped from the decoder).
    fn new(
        frame: &Frame,
        device: &BufferRef,
        crop: Option<CropArea>,
        picture: &EncodeSettings,
    ) -> Result<Stage, ExportError> {
        // SAFETY: plain field reads of a decoded frame. The color names are static C strings
        // of FFmpeg, or null for an unknown value.
        let (w, h, frames, space, range) = unsafe {
            let f = frame.0;
            let name = |p: *const std::ffi::c_char| {
                (!p.is_null()).then(|| std::ffi::CStr::from_ptr(p).to_string_lossy())
            };
            (
                (*f).width,
                (*f).height,
                (*f).hw_frames_ctx,
                name(ffi::av_color_space_name((*f).colorspace)),
                name(ffi::av_color_range_name((*f).color_range)),
            )
        };
        if device.device_type() == ffi::AV_HWDEVICE_TYPE_D3D11VA {
            return Ok(Stage::Scaler(Scaler::new(
                device,
                w as u32,
                h as u32,
                crop,
                picture.width,
                picture.height,
                picture.fps,
            )?));
        }
        let (out_w, out_h) = (picture.width, picture.height);
        if (w as u32, h as u32) == (out_w, out_h) {
            return Ok(Stage::Same);
        }
        let mut args = format!("video_size={w}x{h}:pix_fmt=cuda:time_base=1/1000:pixel_aspect=1/1");
        if let Some(space) = space {
            args.push_str(&format!(":colorspace={space}"));
        }
        if let Some(range) = range {
            args.push_str(&format!(":range={range}"));
        }
        let filters = format!("scale_cuda=w={out_w}:h={out_h}");
        Ok(Stage::Scale(Graph::new(false, &args, frames, &filters)?))
    }
}

/// Sends one step to Smooth or to the output.
fn consume(
    message: Message,
    output: &mut Output<'_>,
    smoother: &mut Option<Smoother>,
    cancel: &AtomicBool,
) -> Result<(), ExportError> {
    match (message, smoother.as_mut()) {
        (Message::Frame(frame, source_ms), Some(smooth)) => {
            smooth.push(&frame, source_ms, output, cancel)
        }
        (Message::Frame(frame, source_ms), None) => output.send(frame, source_ms),
        (Message::SpanEnd, Some(smooth)) => smooth.flush(output, cancel),
        (Message::SpanEnd, None) => Ok(()),
    }
}

/// Encodes the kept ranges of `source` with `edits` on `gpu`, joined, at a constant frame rate,
/// once for each of `settings` (same picture and frame rate, other rates). Returns one video
/// track for each.
///
/// Two threads: the decode thread runs [`Pictures`] (decode, pick, crop and scale), this
/// thread draws the text items, runs Smooth and encodes. The decoder and the encoder of the
/// GPU are separate engines, so they work at the same time; `docs/research/export-speed.md`
/// section 3 has the measurements.
pub(crate) fn encode_video(
    source: &Source,
    edits: &VideoEdits<'_>,
    settings: &[EncodeSettings],
    gpu: &Gpu,
    progress: &dyn Fn(f32),
    cancel: &AtomicBool,
) -> Result<Vec<VideoOut>, ExportError> {
    let picture = *settings
        .first()
        .ok_or_else(|| ExportError::InvalidJob("no encoder settings".into()))?;
    let mut output = Output::new(
        settings,
        gpu,
        edits.texts,
        edits.subtitles.as_ref(),
        total_frames(edits.spans),
        progress,
    )?;
    let mut smoother = edits
        .smooth
        .map(|dir| Smoother::new(dir, picture.width, picture.height))
        .transpose()?;
    let device = gpu.device.clone_ref()?;
    let (encoded, decoded) = std::thread::scope(|scope| {
        let (tx, rx) = sync_channel(QUEUE_FRAMES);
        let decoder = std::thread::Builder::new()
            .name("fn8-export-decode".into())
            .spawn_scoped(scope, move || {
                crate::run::set_below_normal("fn8-export-decode");
                let mut pictures =
                    Pictures::open(source, edits.spans, edits.crop, picture, &device)?;
                while let Some(message) = pictures.next(cancel)? {
                    if tx.send(message).is_err() {
                        break;
                    }
                }
                Ok(())
            });
        let decoder = match decoder {
            Ok(decoder) => decoder,
            Err(err) => {
                let err = ExportError::InvalidJob(format!("cannot start the decode thread: {err}"));
                return (Err(err), Ok(()));
            }
        };
        let encoded = (|| {
            while let Ok(message) = rx.recv() {
                if cancel.load(Ordering::Relaxed) {
                    return Err(ExportError::Cancelled);
                }
                consume(message, &mut output, &mut smoother, cancel)?;
            }
            Ok(())
        })();
        // Without a receiver, the decode thread stops at its next send.
        drop(rx);
        let decoded = decoder
            .join()
            .unwrap_or_else(|_| Err(ExportError::InvalidJob("the decode thread panicked".into())));
        (encoded, decoded)
    });
    match (encoded, decoded) {
        (Err(ExportError::Cancelled), _) | (_, Err(ExportError::Cancelled)) => {
            return Err(ExportError::Cancelled);
        }
        // A decode error ends the pictures early: it is the cause of an encode error.
        (_, Err(err)) | (Err(err), Ok(())) => return Err(err),
        (Ok(()), Ok(())) => {}
    }
    if let Some(smooth) = smoother.as_mut() {
        smooth.finish(&mut output)?;
    }
    drop(smoother);
    output.finish(source)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(codec: VideoCodec, height: u32, rate: Rate, speed: EncoderSpeed) -> EncodeSettings {
        EncodeSettings {
            codec,
            width: height * 16 / 9,
            height,
            fps: 60,
            rate,
            guard: true,
            speed,
        }
    }

    fn option<'a>(options: &'a [(&str, String)], key: &str) -> Option<&'a str> {
        options
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| v.as_str())
    }

    /// The crop in the NVDEC decoder: `crop` is top x bottom x left x right.
    #[test]
    fn cuvid_crops_only_with_a_crop() {
        let crop = crate::crop_area(2560, 1440, 0.5);
        assert_eq!(
            cuvid_options(2560, Some(crop)),
            vec![("crop", "0x0x876x874".to_string())]
        );
        let left = crate::crop_area(1600, 900, 0.0);
        assert_eq!(
            cuvid_options(1600, Some(left)),
            vec![("crop", "0x0x0x1094".to_string())]
        );
        assert!(cuvid_options(2560, None).is_empty());
    }

    /// `Balanced` takes the presets of `docs/research/export-speed.md` section 4; the size
    /// rules map to the rate control of each vendor.
    #[test]
    fn encoder_options_follow_the_speed_and_the_size_rule() {
        use EncoderSpeed::{Balanced, Fast, Slow};
        let nv = |codec, height, speed| {
            let o = encoder_options(
                Vendor::Nvidia,
                &settings(codec, height, Rate::Bitrate(5_000_000), speed),
            );
            option(&o, "preset").unwrap().to_string()
        };
        assert_eq!(nv(VideoCodec::H264, 1440, Balanced), "p3");
        assert_eq!(nv(VideoCodec::Av1, 1080, Balanced), "p3");
        assert_eq!(nv(VideoCodec::Av1, 1440, Balanced), "p4");
        assert_eq!(nv(VideoCodec::Av1, 1080, Fast), "p1");
        assert_eq!(nv(VideoCodec::H264, 720, Slow), "p7");

        let cq = encoder_options(
            Vendor::Nvidia,
            &settings(VideoCodec::Av1, 1080, Rate::Quality(80), Balanced),
        );
        assert_eq!(option(&cq, "cq"), Some("29"));
        let amd = encoder_options(
            Vendor::Amd,
            &settings(VideoCodec::H264, 1080, Rate::Bitrate(5_000_000), Fast),
        );
        assert_eq!(option(&amd, "rc"), Some("vbr_peak"));
        assert_eq!(option(&amd, "quality"), Some("speed"));
        assert_eq!(option(&amd, "preset"), None);
        let amd_cq = encoder_options(
            Vendor::Amd,
            &settings(VideoCodec::Av1, 1080, Rate::Quality(80), Slow),
        );
        assert_eq!(option(&amd_cq, "rc"), Some("cqp"));
        assert_eq!(option(&amd_cq, "qp_p"), Some("116"));
        // Higher quality is a lower quantizer, inside the range of each codec.
        for codec in [VideoCodec::H264, VideoCodec::Av1] {
            assert!(quantizer(codec, 100) < quantizer(codec, 50));
            assert!(quantizer(codec, 1) <= 63 && quantizer(codec, 100) >= 16);
        }
        assert_eq!(quantizer(VideoCodec::H264, 80), 23);
    }

    /// Packet sizes of an encoder that always overshoots, with 3 frames in flight.
    #[test]
    fn guard_keeps_every_window_inside_the_budget() {
        let bitrate = 4_000_000u32;
        let fps = 60u32;
        let mut guard = BudgetGuard::new(bitrate, fps);
        let mut in_flight = std::collections::VecDeque::new();
        let mut sizes = Vec::new();
        for _ in 0..(fps * 30) {
            let repeat = guard.over();
            // A new frame costs twice the budget per frame; a repeat costs 200 bytes.
            in_flight.push_back(if repeat {
                200
            } else {
                (bitrate / fps / 4) as usize
            });
            guard.frame_sent();
            if in_flight.len() > 3 {
                let bytes = in_flight.pop_front().unwrap();
                guard.packet(bytes);
                sizes.push(bytes);
            }
        }
        let per_second_limit = u64::from(bitrate / 8) * 7 / 4 + 3 * u64::from(bitrate / fps / 4);
        for window in sizes.windows(fps as usize) {
            let bytes: u64 = window.iter().map(|&b| b as u64).sum();
            assert!(bytes <= per_second_limit, "{bytes} > {per_second_limit}");
        }
        let total: u64 = sizes.iter().map(|&b| b as u64).sum();
        let budget = u64::from(bitrate / 8) * 31;
        assert!(total <= budget, "{total} > {budget}");
    }
}
