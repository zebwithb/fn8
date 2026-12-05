//! Re-encode: NVDEC decode into CUDA frames, the output timeline of the speed parts, `crop`
//! and `scale_cuda` on the GPU, the text items and Smooth, and `h264_nvenc` or `av1_nvenc`
//! with the settings of `docs/PLAN.md` section 5.4. Exact cut points.

use std::cell::Cell;
use std::path::Path;
use std::ptr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use bytes::Bytes;
use fn8_types::edit::TextItem;
use fn8_types::media::{Packet, Rational, StreamKind, VideoCodec, VideoStreamInfo};
use rsmpeg::ffi;

use crate::av::{
    AvPacket, BufferRef, CodecContext, Frame, Input, UploadPool, check, cuda_device, download,
    ffmpeg_error, no_memory, open_codec,
};
use crate::copy::ticks;
use crate::graph::Graph;
use crate::probe::Source;
use crate::run::VideoOut;
use crate::smooth::Smoother;
use crate::text::TextOverlay;
use crate::timeline::{Span, total_frames};
use crate::{CropArea, ExportError};

/// NVENC preset (`docs/PLAN.md` section 5.4).
const PRESET: &str = "p5";

/// The output of one encode.
#[derive(Clone, Copy, Debug)]
pub(crate) struct EncodeSettings {
    /// H.264 or AV1.
    pub(crate) codec: VideoCodec,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) fps: u32,
    pub(crate) bitrate: u32,
    /// Use the budget guard: needed when the file must fit a size limit.
    pub(crate) guard: bool,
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

/// `AVCodecContext::get_format` that selects CUDA frames (NVDEC). Without CUDA, the
/// decoder open fails: the export never falls back to a CPU decode.
unsafe extern "C" fn cuda_format(
    _ctx: *mut ffi::AVCodecContext,
    formats: *const ffi::AVPixelFormat,
) -> ffi::AVPixelFormat {
    // SAFETY: FFmpeg passes a list that ends with `AV_PIX_FMT_NONE`.
    unsafe {
        let mut p = formats;
        while *p != ffi::AV_PIX_FMT_NONE {
            if *p == ffi::AV_PIX_FMT_CUDA {
                return ffi::AV_PIX_FMT_CUDA;
            }
            p = p.add(1);
        }
    }
    ffi::AV_PIX_FMT_NONE
}

/// The NVDEC video decoder of the source, with its own input for seeks.
struct Decoder {
    input: Input,
    ctx: CodecContext,
    packet: AvPacket,
    video_index: usize,
    /// The end of the file was reached and the decoder drains.
    draining: bool,
}

impl Decoder {
    fn open(source: &Source, device: &BufferRef) -> Result<Decoder, ExportError> {
        let input = Input::open(&source.path)?;
        input.keep_only(&[source.video_index]);
        // SAFETY: the stream belongs to `input`; its parameters stay valid with it.
        let par = unsafe { (*input.stream(source.video_index)).codecpar };
        // SAFETY: `par` is valid; the lookups read static codec tables. For AV1 the first
        // registered decoder is `libdav1d`, which has no NVDEC path: take the native `av1`
        // decoder, which decodes with NVDEC.
        let decoder = unsafe {
            if (*par).codec_id == ffi::AV_CODEC_ID_AV1 {
                ffi::avcodec_find_decoder_by_name(c"av1".as_ptr())
            } else {
                ffi::avcodec_find_decoder((*par).codec_id)
            }
        };
        if decoder.is_null() {
            return Err(ExportError::ComponentNotFound(
                "video decoder of the source",
            ));
        }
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
            (*ctx.0).get_format = Some(cuda_format);
            open_codec(ctx.0, decoder, &[])?;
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

/// `h264_nvenc` or `av1_nvenc` on CUDA frames, with the packets it made.
struct Encoder {
    ctx: CodecContext,
    packet: AvPacket,
    info: VideoStreamInfo,
    guard: Option<BudgetGuard>,
    packets: Vec<Arc<Packet>>,
}

impl Encoder {
    /// Opens the encoder of `settings.codec`. An AV1 encoder that is missing or does not
    /// open gives [`ExportError::NoAv1Encoder`].
    fn open(
        frames: *mut ffi::AVBufferRef,
        settings: &EncodeSettings,
    ) -> Result<Encoder, ExportError> {
        let (name, label) = match settings.codec {
            VideoCodec::H264 => (c"h264_nvenc", "encoder 'h264_nvenc'"),
            VideoCodec::Av1 => (c"av1_nvenc", "encoder 'av1_nvenc'"),
        };
        let no_av1 = |err: ExportError| match settings.codec {
            VideoCodec::Av1 => ExportError::NoAv1Encoder(err.to_string()),
            VideoCodec::H264 => err,
        };
        // SAFETY: valid C string; the lookup reads static codec tables.
        let codec = unsafe { ffi::avcodec_find_encoder_by_name(name.as_ptr()) };
        if codec.is_null() {
            return Err(no_av1(ExportError::ComponentNotFound(label)));
        }
        let ctx = CodecContext::new(codec)?;
        let fps = settings.fps as i32;
        let bitrate = settings.bitrate;
        let mut options = vec![
            ("preset", PRESET.to_string()),
            ("tune", "hq".to_string()),
            ("rc", "vbr".to_string()),
            ("forced-idr", "1".to_string()),
            ("spatial-aq", "0".to_string()),
            ("temporal-aq", "0".to_string()),
            ("rc-lookahead", "0".to_string()),
            ("multipass", "disabled".to_string()),
        ];
        if settings.codec == VideoCodec::H264 {
            options.push(("profile", "high".to_string()));
        }
        // SAFETY: `ctx.0` is a new context for `codec`; `frames` is a valid CUDA frame pool,
        // of which the context takes its own reference.
        unsafe {
            let c = ctx.0;
            (*c).width = settings.width as i32;
            (*c).height = settings.height as i32;
            (*c).pix_fmt = ffi::AV_PIX_FMT_CUDA;
            (*c).sw_pix_fmt = ffi::AV_PIX_FMT_NV12;
            (*c).time_base = ffi::AVRational { num: 1, den: fps };
            (*c).framerate = ffi::AVRational { num: fps, den: 1 };
            (*c).sample_aspect_ratio = ffi::AVRational { num: 1, den: 1 };
            (*c).bit_rate = i64::from(bitrate);
            (*c).rc_max_rate = i64::from(bitrate);
            (*c).rc_buffer_size = bitrate.min(i32::MAX as u32) as i32;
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
            guard: settings
                .guard
                .then(|| BudgetGuard::new(bitrate, settings.fps)),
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
    fn send(&mut self, frame: &Frame, k: u64) -> Result<(), ExportError> {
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
            self.encoder = Some(Encoder::open(frames, &self.settings)?);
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

/// The last stage of the re-encode: text items, then one encoder for each of the settings
/// (each with its budget guard). Takes output frames in order.
pub(crate) struct Output<'a> {
    width: u32,
    height: u32,
    device: &'a BufferRef,
    texts: Vec<TextOverlay>,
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
        device: &'a BufferRef,
        texts: &[TextItem],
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
        Ok(Output {
            width,
            height,
            device,
            texts,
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

    fn upload(&mut self, sw: &Frame) -> Result<Frame, ExportError> {
        if self.upload.is_none() {
            self.upload = Some(UploadPool::new(self.device, self.width, self.height)?);
        }
        self.upload.as_ref().expect("made above").upload(sw)
    }

    /// Sends the CUDA frame `frame`, the picture at the source time `source_ms`.
    fn send(&mut self, frame: Frame, source_ms: f64) -> Result<(), ExportError> {
        let frame = match self.text_at(source_ms) {
            Some(text) => {
                let sw = download(&frame)?;
                text.blend(&sw)?;
                self.upload(&sw)?
            }
            None => frame,
        };
        self.encode(&frame)
    }

    /// Sends the NV12 frame in memory `sw`, the picture at the source time `source_ms`.
    pub(crate) fn send_memory(&mut self, sw: Frame, source_ms: f64) -> Result<(), ExportError> {
        if let Some(text) = self.text_at(source_ms) {
            text.blend(&sw)?;
        }
        let frame = self.upload(&sw)?;
        self.encode(&frame)
    }

    /// Encodes `frame` as the next output frame in each slot.
    fn encode(&mut self, frame: &Frame) -> Result<(), ExportError> {
        for slot in &mut self.slots {
            slot.send(frame, self.k)?;
        }
        self.k += 1;
        self.report(0.0);
        Ok(())
    }

    fn finish(self, source: &Source) -> Result<Vec<VideoOut>, ExportError> {
        self.slots.into_iter().map(|s| s.finish(source)).collect()
    }
}

/// The `crop` and `scale_cuda` description that turns `width` x `height` CUDA frames into the
/// output picture, or `None` when the frames already are the output picture.
fn gpu_filters(
    width: i32,
    height: i32,
    crop: Option<CropArea>,
    settings: &EncodeSettings,
) -> Option<String> {
    let (out_w, out_h) = (settings.width, settings.height);
    match crop {
        Some(c) => Some(format!(
            "crop=w={}:h={height}:x={}:y=0,scale_cuda=w={out_w}:h={out_h}:passthrough=0",
            c.width, c.x
        )),
        None if (width, height) != (out_w as i32, out_h as i32) => {
            Some(format!("scale_cuda=w={out_w}:h={out_h}"))
        }
        None => None,
    }
}

/// Encodes the kept ranges of `source` with `edits`, joined, at a constant frame rate, once
/// for each of `settings` (same picture and frame rate, other bitrates). Returns one video
/// track for each.
///
/// Output frame `k` is at `k / fps` seconds. It shows the last source frame at or before the
/// source time of `k` in its span (half a source frame of tolerance), so a lower frame rate
/// or a speed above 1x drops frames, a speed below 1x repeats frames, and nothing drifts
/// across spans.
pub(crate) fn encode_video(
    source: &Source,
    edits: &VideoEdits<'_>,
    settings: &[EncodeSettings],
    progress: &dyn Fn(f32),
    cancel: &AtomicBool,
) -> Result<Vec<VideoOut>, ExportError> {
    let picture = *settings
        .first()
        .ok_or_else(|| ExportError::InvalidJob("no encoder settings".into()))?;
    let device = cuda_device()?;
    let fps = picture.fps;
    let tolerance = 0.5 / f64::from(source.info.fps);
    let mut decoder = Decoder::open(source, &device)?;
    let mut gpu: Option<Option<Graph>> = None;
    let mut output = Output::new(
        settings,
        &device,
        edits.texts,
        total_frames(edits.spans),
        progress,
    )?;
    let mut smoother = edits
        .smooth
        .map(|dir| Smoother::new(dir, picture.width, picture.height))
        .transpose()?;
    let seconds_of = |frame: &Frame| {
        // SAFETY: a decoded frame; plain field reads.
        let ts = unsafe {
            if (*frame.0).best_effort_timestamp != ffi::AV_NOPTS_VALUE {
                (*frame.0).best_effort_timestamp
            } else {
                (*frame.0).pts
            }
        };
        (ts != ffi::AV_NOPTS_VALUE).then(|| source.video_seconds(ts))
    };

    for span in edits.spans {
        decoder.seek(source.video_pts(f64::from(span.start_ms) / 1000.0))?;
        let mut current: Option<Timed> = None;
        let mut pending: Option<Timed> = None;
        let mut current_out: Option<Frame> = None;
        for k in span.k_start..span.k_end {
            if cancel.load(Ordering::Relaxed) {
                return Err(ExportError::Cancelled);
            }
            let target = span.source_seconds(k, fps);
            loop {
                if pending.is_none() {
                    pending = match decoder.next()? {
                        Some(frame) => {
                            let seconds = seconds_of(&frame).unwrap_or(target);
                            Some(Timed { seconds, frame })
                        }
                        None => None,
                    };
                }
                let take = match (&pending, &current) {
                    (Some(next), Some(_)) => next.seconds <= target + tolerance,
                    (Some(_), None) => true,
                    (None, _) => false,
                };
                if !take {
                    break;
                }
                current = pending.take();
                current_out = None;
            }
            let Some(shown) = current.as_ref() else {
                return Err(ExportError::UnsupportedSource {
                    path: source.path.clone(),
                    reason: "the decoder gave no frame for a segment".into(),
                });
            };
            let out = match current_out.as_ref() {
                Some(out) => out.clone_ref()?,
                None => {
                    if gpu.is_none() {
                        // SAFETY: plain field reads of a decoded frame. The color names are
                        // static C strings of FFmpeg, or null for an unknown value.
                        let (w, h, frames, space, range) = unsafe {
                            let f = shown.frame.0;
                            let name = |p: *const std::ffi::c_char| {
                                (!p.is_null())
                                    .then(|| std::ffi::CStr::from_ptr(p).to_string_lossy())
                            };
                            (
                                (*f).width,
                                (*f).height,
                                (*f).hw_frames_ctx,
                                name(ffi::av_color_space_name((*f).colorspace)),
                                name(ffi::av_color_range_name((*f).color_range)),
                            )
                        };
                        let mut args = format!(
                            "video_size={w}x{h}:pix_fmt=cuda:time_base=1/1000:pixel_aspect=1/1"
                        );
                        if let Some(space) = space {
                            args.push_str(&format!(":colorspace={space}"));
                        }
                        if let Some(range) = range {
                            args.push_str(&format!(":range={range}"));
                        }
                        gpu = Some(
                            gpu_filters(w, h, edits.crop, &picture)
                                .map(|filters| Graph::new(false, &args, frames, &filters))
                                .transpose()?,
                        );
                    }
                    let out = match gpu.as_mut().expect("set above") {
                        Some(graph) => {
                            graph.push(Some(shown.frame.clone_ref()?))?;
                            graph.pull()?.ok_or_else(|| {
                                ExportError::InvalidJob("the GPU filters gave no frame".into())
                            })?
                        }
                        None => shown.frame.clone_ref()?,
                    };
                    current_out = Some(out.clone_ref()?);
                    out
                }
            };
            let source_ms = target * 1000.0;
            match smoother.as_mut() {
                Some(smooth) => smooth.push(&out, source_ms, &mut output, cancel)?,
                None => output.send(out, source_ms)?,
            }
        }
        if let Some(smooth) = smoother.as_mut() {
            smooth.flush(&mut output, cancel)?;
        }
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
