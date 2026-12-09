use std::collections::VecDeque;
use std::ffi::{CStr, CString, c_char, c_void};
use std::ptr;
use std::time::{Duration, Instant};

use bytes::Bytes;
use fn8_capture::GpuDevice;
use fn8_types::Ticks;
use fn8_types::media::{Packet, PacketSink, Rational, StreamKind, VideoStreamInfo};
use rsmpeg::ffi;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, ID3D11Multithread, ID3D11Texture2D,
};
use windows::core::Interface;

use crate::budget::BudgetGuard;
use crate::{EncodeError, EncoderSettings};

/// `AVD3D11VADeviceContext` from `libavutil/hwcontext_d3d11va.h` (FFmpeg 8.1).
/// The rsmpeg bindings do not include this header.
#[repr(C)]
struct D3d11vaDeviceContext {
    device: *mut c_void,
    device_context: *mut c_void,
    video_device: *mut c_void,
    video_context: *mut c_void,
    lock: Option<unsafe extern "C" fn(*mut c_void)>,
    unlock: Option<unsafe extern "C" fn(*mut c_void)>,
    lock_ctx: *mut c_void,
    bind_flags: u32,
    misc_flags: u32,
}

/// `AVD3D11VAFramesContext` from `libavutil/hwcontext_d3d11va.h` (FFmpeg 8.1).
#[repr(C)]
struct D3d11vaFramesContext {
    texture: *mut c_void,
    bind_flags: u32,
    misc_flags: u32,
    texture_infos: *mut c_void,
}

/// FFmpeg's D3D11 lock: `ID3D11Multithread::Enter`, so FFmpeg and fn8 share one lock.
unsafe extern "C" fn d3d11_lock(lock_ctx: *mut c_void) {
    // SAFETY: `lock_ctx` is the ID3D11Multithread reference stored in `open`, released only in
    // `release_lock_ctx` after FFmpeg stops using the device.
    if let Some(mt) = unsafe { ID3D11Multithread::from_raw_borrowed(&lock_ctx) } {
        // SAFETY: paired with `d3d11_unlock` by FFmpeg.
        unsafe { mt.Enter() };
    }
}

/// FFmpeg's D3D11 unlock: `ID3D11Multithread::Leave`.
unsafe extern "C" fn d3d11_unlock(lock_ctx: *mut c_void) {
    // SAFETY: as in `d3d11_lock`.
    if let Some(mt) = unsafe { ID3D11Multithread::from_raw_borrowed(&lock_ctx) } {
        // SAFETY: pairs an earlier `d3d11_lock`.
        unsafe { mt.Leave() };
    }
}

/// `AVHWDeviceContext::free`: releases the ID3D11Multithread reference in `lock_ctx`.
unsafe extern "C" fn release_lock_ctx(ctx: *mut ffi::AVHWDeviceContext) {
    // SAFETY: FFmpeg calls this once with the device context that `open` set up.
    unsafe {
        let hw = (*ctx).hwctx as *mut D3d11vaDeviceContext;
        let lock_ctx = std::mem::replace(&mut (*hw).lock_ctx, ptr::null_mut());
        if !lock_ctx.is_null() {
            drop(ID3D11Multithread::from_raw(lock_ctx));
        }
    }
}

fn ffmpeg_error(call: &'static str, code: i32) -> EncodeError {
    let mut buf = [0 as c_char; 256];
    // SAFETY: `buf` is writable for its length; av_strerror always terminates the string.
    let message = unsafe {
        ffi::av_strerror(code, buf.as_mut_ptr(), buf.len());
        CStr::from_ptr(buf.as_ptr()).to_string_lossy().into_owned()
    };
    EncodeError::Ffmpeg {
        call,
        code,
        message,
    }
}

fn check(call: &'static str, code: i32) -> Result<i32, EncodeError> {
    if code < 0 {
        Err(ffmpeg_error(call, code))
    } else {
        Ok(code)
    }
}

/// An `AVBufferRef` that is unreferenced on drop.
struct BufferRef(*mut ffi::AVBufferRef);

impl Drop for BufferRef {
    fn drop(&mut self) {
        // SAFETY: the pointer is null or a reference that this value owns.
        unsafe { ffi::av_buffer_unref(&mut self.0) };
    }
}

/// An `AVCodecContext` that is freed on drop.
struct CodecContext(*mut ffi::AVCodecContext);

impl Drop for CodecContext {
    fn drop(&mut self) {
        // SAFETY: the pointer is null or a context that this value owns.
        unsafe { ffi::avcodec_free_context(&mut self.0) };
    }
}

/// One NV12 frame of the encoder's D3D11 frame pool.
///
/// The texture is a render target for [`fn8_capture::Nv12Converter`]. The pool does not give
/// the texture out again while this frame or the encoder still holds it.
pub struct HwFrame {
    frame: *mut ffi::AVFrame,
}

// SAFETY: the AVFrame is owned by this value alone. Its texture lives on a multithread-protected
// D3D11 device, which any thread may use.
unsafe impl Send for HwFrame {}

impl HwFrame {
    /// The NV12 texture (`AVFrame::data[0]`).
    pub fn texture(&self) -> &ID3D11Texture2D {
        // SAFETY: `frame` is a valid D3D11 hardware frame, so data[0] is an ID3D11Texture2D that
        // the frame keeps alive. The pointer field lives as long as `self`.
        unsafe {
            let raw = &*(&(*self.frame).data[0] as *const *mut u8 as *const *mut c_void);
            ID3D11Texture2D::from_raw_borrowed(raw).expect("D3D11 frame has a texture")
        }
    }

    /// The array slice of the texture (`AVFrame::data[1]`). 0 for single textures.
    pub fn index(&self) -> u32 {
        // SAFETY: `frame` is a valid D3D11 hardware frame; data[1] holds the index as intptr_t.
        unsafe { (*self.frame).data[1] as usize as u32 }
    }
}

impl Drop for HwFrame {
    fn drop(&mut self) {
        // SAFETY: the frame is owned by this value.
        unsafe { ffi::av_frame_free(&mut self.frame) };
    }
}

/// A hardware video encoder through FFmpeg, fed with D3D11 frames on the GPU: `h264_nvenc` or
/// `av1_nvenc` on NVIDIA, `h264_amf` or `av1_amf` on AMD ([`EncoderSettings::family`]).
///
/// Both families take `AV_PIX_FMT_D3D11` frames of the same NV12 pool. FFmpeg 8.1 `amfenc`
/// derives an AMF device from the `d3d11va` device of the pool and wraps each texture with
/// `CreateSurfaceFromDX11Native` (no copy); it keeps a reference to the frame until its
/// packet comes out, so the pool does not give the texture out again before that.
pub struct VideoEncoder {
    device: GpuDevice,
    // Field order is drop order: the packets, the last frame and the context go before the
    // frame pool.
    output: Output,
    /// A reference to the last frame sent, for repeats when the output is over budget.
    last_sent: HwFrame,
    has_last: bool,
    frames_held: u64,
    context: CodecContext,
    frames: BufferRef,
    info: VideoStreamInfo,
    open_time: Duration,
}

// SAFETY: the FFmpeg objects are owned by this value alone and have no thread affinity. D3D11
// calls go through the multithread-protected device and its lock.
unsafe impl Send for VideoEncoder {}

impl VideoEncoder {
    /// Opens the encoder on `device`. This is slow the first time in a process (hundreds of
    /// milliseconds), so do it once at start, not when the user saves a clip.
    pub fn open(
        device: &GpuDevice,
        settings: &EncoderSettings,
    ) -> Result<VideoEncoder, EncodeError> {
        settings.validate()?;
        let started = Instant::now();
        let out = settings.output;
        let fps = out.fps as i32;
        let options = settings.options();

        // SAFETY: every pointer below comes from the FFmpeg allocator and is checked for null
        // before use. The D3D11 references handed to FFmpeg are AddRef'ed copies.
        unsafe {
            let device_ref = BufferRef(ffi::av_hwdevice_ctx_alloc(ffi::AV_HWDEVICE_TYPE_D3D11VA));
            if device_ref.0.is_null() {
                return Err(ffmpeg_error(
                    "av_hwdevice_ctx_alloc",
                    ffi::AVERROR(ffi::ENOMEM),
                ));
            }
            let device_ctx = (*device_ref.0).data as *mut ffi::AVHWDeviceContext;
            let hw = (*device_ctx).hwctx as *mut D3d11vaDeviceContext;
            (*hw).device = device.device().clone().into_raw();
            (*hw).lock = Some(d3d11_lock);
            (*hw).unlock = Some(d3d11_unlock);
            (*hw).lock_ctx = device.multithread().clone().into_raw();
            (*device_ctx).free = Some(release_lock_ctx);
            check(
                "av_hwdevice_ctx_init",
                ffi::av_hwdevice_ctx_init(device_ref.0),
            )?;

            let frames = BufferRef(ffi::av_hwframe_ctx_alloc(device_ref.0));
            if frames.0.is_null() {
                return Err(ffmpeg_error(
                    "av_hwframe_ctx_alloc",
                    ffi::AVERROR(ffi::ENOMEM),
                ));
            }
            let frames_ctx = (*frames.0).data as *mut ffi::AVHWFramesContext;
            (*frames_ctx).format = ffi::AV_PIX_FMT_D3D11;
            (*frames_ctx).sw_format = ffi::AV_PIX_FMT_NV12;
            (*frames_ctx).width = out.width as i32;
            (*frames_ctx).height = out.height as i32;
            // One texture per frame. The driver rejects NV12 texture arrays with more than
            // 2 slices that lack D3D11_BIND_DECODER.
            (*frames_ctx).initial_pool_size = 0;
            let frames_hw = (*frames_ctx).hwctx as *mut D3d11vaFramesContext;
            (*frames_hw).bind_flags = D3D11_BIND_RENDER_TARGET.0 as u32;
            check("av_hwframe_ctx_init", ffi::av_hwframe_ctx_init(frames.0))?;

            let encoder_name = options.encoder;
            let c_name = CString::new(encoder_name).expect("no NUL in encoder name");
            let codec = ffi::avcodec_find_encoder_by_name(c_name.as_ptr());
            if codec.is_null() {
                return Err(EncodeError::EncoderNotFound(encoder_name));
            }
            let context = CodecContext(ffi::avcodec_alloc_context3(codec));
            if context.0.is_null() {
                return Err(ffmpeg_error(
                    "avcodec_alloc_context3",
                    ffi::AVERROR(ffi::ENOMEM),
                ));
            }
            let c = context.0;
            (*c).width = out.width as i32;
            (*c).height = out.height as i32;
            (*c).pix_fmt = ffi::AV_PIX_FMT_D3D11;
            (*c).sw_pix_fmt = ffi::AV_PIX_FMT_NV12;
            (*c).time_base = ffi::AVRational { num: 1, den: fps };
            (*c).framerate = ffi::AVRational { num: fps, den: 1 };
            (*c).bit_rate = options.bit_rate;
            (*c).rc_max_rate = options.max_rate;
            (*c).rc_buffer_size = options.buffer_size;
            (*c).gop_size = settings.gop_frames as i32;
            (*c).max_b_frames = settings.b_frames as i32;
            (*c).color_range = ffi::AVCOL_RANGE_MPEG;
            (*c).color_primaries = ffi::AVCOL_PRI_BT709;
            (*c).color_trc = ffi::AVCOL_TRC_BT709;
            (*c).colorspace = ffi::AVCOL_SPC_BT709;
            (*c).flags |= ffi::AV_CODEC_FLAG_GLOBAL_HEADER as i32;
            (*c).hw_frames_ctx = ffi::av_buffer_ref(frames.0);
            if (*c).hw_frames_ctx.is_null() {
                return Err(ffmpeg_error("av_buffer_ref", ffi::AVERROR(ffi::ENOMEM)));
            }

            let mut dict: *mut ffi::AVDictionary = ptr::null_mut();
            for (key, value) in &options.private {
                let k = CString::new(*key).expect("no NUL in option key");
                let v = CString::new(value.as_str()).expect("no NUL in option value");
                check(
                    "av_dict_set",
                    ffi::av_dict_set(&mut dict, k.as_ptr(), v.as_ptr(), 0),
                )?;
            }
            // Call avcodec_open2 directly: rsmpeg 0.18 `AVCodecContext::open(Some(dict))` frees
            // the options twice when the open fails.
            let ret = ffi::avcodec_open2(c, codec, &mut dict);
            let mut ignored = Vec::new();
            let mut entry = ffi::av_dict_iterate(dict, ptr::null());
            while !entry.is_null() {
                ignored.push(CStr::from_ptr((*entry).key).to_string_lossy().into_owned());
                entry = ffi::av_dict_iterate(dict, entry);
            }
            ffi::av_dict_free(&mut dict);
            check("avcodec_open2", ret)?;
            if !ignored.is_empty() {
                return Err(EncodeError::OptionsNotAccepted(ignored.join(", ")));
            }

            let extradata = if (*c).extradata.is_null() || (*c).extradata_size <= 0 {
                Bytes::new()
            } else {
                Bytes::copy_from_slice(std::slice::from_raw_parts(
                    (*c).extradata,
                    (*c).extradata_size as usize,
                ))
            };
            let output = Output {
                packet: ffi::av_packet_alloc(),
                frame_times: VecDeque::new(),
                ready: Vec::new(),
                guard: BudgetGuard::new(settings.guard_bitrate(), out.fps),
            };
            if output.packet.is_null() {
                return Err(ffmpeg_error("av_packet_alloc", ffi::AVERROR(ffi::ENOMEM)));
            }
            let last_sent = HwFrame {
                frame: ffi::av_frame_alloc(),
            };
            if last_sent.frame.is_null() {
                return Err(ffmpeg_error("av_frame_alloc", ffi::AVERROR(ffi::ENOMEM)));
            }
            let info = VideoStreamInfo {
                codec: settings.codec,
                width: out.width,
                height: out.height,
                fps: Rational::new(fps, 1),
                time_base: Rational::new(1, fps),
                extradata,
                bitrate: options.bit_rate as u32,
            };
            let open_time = started.elapsed();
            tracing::info!(
                encoder = encoder_name,
                ?open_time,
                width = out.width,
                height = out.height,
                fps,
                "encoder open"
            );
            Ok(VideoEncoder {
                device: device.clone(),
                output,
                last_sent,
                has_last: false,
                frames_held: 0,
                context,
                frames,
                info,
                open_time,
            })
        }
    }

    /// The stream description for the muxer, with the codec global header.
    pub fn stream_info(&self) -> VideoStreamInfo {
        self.info.clone()
    }

    /// How long [`VideoEncoder::open`] took.
    pub fn open_time(&self) -> Duration {
        self.open_time
    }

    /// Takes a free frame from the pool. Write it with `Nv12Converter::blit`, then encode it.
    pub fn get_frame(&self) -> Result<HwFrame, EncodeError> {
        // SAFETY: the frame is new and owned by the returned value; the pool is valid.
        unsafe {
            let frame = HwFrame {
                frame: ffi::av_frame_alloc(),
            };
            if frame.frame.is_null() {
                return Err(ffmpeg_error("av_frame_alloc", ffi::AVERROR(ffi::ENOMEM)));
            }
            check(
                "av_hwframe_get_buffer",
                ffi::av_hwframe_get_buffer(self.frames.0, frame.frame, 0),
            )?;
            Ok(frame)
        }
    }

    /// Encodes `frame` with presentation timestamp `pts` (time base 1/fps) and pushes the
    /// packets that are ready into `sink`. Packets come out some frames later.
    ///
    /// `time` is the QPC time of the frame; the packet of this frame carries it.
    /// The same frame may be encoded again with a later `pts` to repeat it.
    ///
    /// If the output is above the bitrate budget (content that the encoder cannot compress
    /// enough; for constant quality the ceiling), the encoder repeats the last frame instead
    /// of `frame`. See [`VideoEncoder::frames_held`].
    pub fn encode(
        &mut self,
        frame: &mut HwFrame,
        pts: i64,
        time: Ticks,
        sink: &dyn PacketSink,
    ) -> Result<(), EncodeError> {
        let hold = self.output.guard.over() && self.has_last;
        let send = if hold {
            self.frames_held += 1;
            self.last_sent.frame
        } else {
            // SAFETY: both frames are valid; `last_sent` takes its own reference to the pool frame.
            unsafe {
                ffi::av_frame_unref(self.last_sent.frame);
                check(
                    "av_frame_ref",
                    ffi::av_frame_ref(self.last_sent.frame, frame.frame),
                )?;
            }
            self.has_last = true;
            frame.frame
        };
        // SAFETY: `send` is a valid pool frame; the encoder takes its own reference.
        unsafe {
            (*send).pts = pts;
            (*send).duration = 1;
        }
        self.output.frame_times.push_back((pts, time));
        {
            let _lock = self.device.lock();
            // SAFETY: valid open context and frame. FFmpeg 8.1 nvenc does not take the D3D11
            // lock itself, so the device lock is held around the call.
            let mut ret = unsafe { ffi::avcodec_send_frame(self.context.0, send) };
            if ret == ffi::AVERROR(ffi::EAGAIN) {
                // The encoder holds a frame that it did not take yet (an encoder with its own
                // receive loop, such as amfenc): take its packets, then send again.
                self.output.receive(self.context.0)?;
                // SAFETY: as above.
                ret = unsafe { ffi::avcodec_send_frame(self.context.0, send) };
            }
            check("avcodec_send_frame", ret)?;
            self.output.guard.frame_sent();
            self.output.receive(self.context.0)?;
        }
        self.output.push_ready(sink);
        Ok(())
    }

    /// True when the next [`VideoEncoder::encode`] call will repeat the last sent frame
    /// because the bitrate guard is over budget. Callers can skip allocating a pool frame and
    /// converting the new picture on that tick.
    pub fn will_hold(&self) -> bool {
        self.output.guard.over() && self.has_last
    }

    /// Frames that the bitrate budget replaced with a repeat of the last frame, so far.
    pub fn frames_held(&self) -> u64 {
        self.frames_held
    }

    /// Ends the stream and pushes the remaining packets. The encoder accepts no frames after this.
    pub fn flush(&mut self, sink: &dyn PacketSink) -> Result<(), EncodeError> {
        {
            let _lock = self.device.lock();
            // SAFETY: a null frame starts the drain; the context is valid.
            let ret = unsafe { ffi::avcodec_send_frame(self.context.0, ptr::null()) };
            if ret != ffi::AVERROR_EOF {
                check("avcodec_send_frame", ret)?;
            }
            self.output.receive(self.context.0)?;
        }
        self.output.push_ready(sink);
        Ok(())
    }
}

/// Packets on their way out of the encoder.
struct Output {
    packet: *mut ffi::AVPacket,
    /// QPC time per sent `pts`, until its packet comes out.
    frame_times: VecDeque<(i64, Ticks)>,
    /// Packets received under the device lock, pushed to the sink after it.
    ready: Vec<Packet>,
    guard: BudgetGuard,
}

impl Output {
    /// Moves all available packets of `context` into `ready`. The caller holds the device lock.
    fn receive(&mut self, context: *mut ffi::AVCodecContext) -> Result<(), EncodeError> {
        loop {
            // SAFETY: valid open context and packet.
            let ret = unsafe { ffi::avcodec_receive_packet(context, self.packet) };
            if ret == ffi::AVERROR(ffi::EAGAIN) || ret == ffi::AVERROR_EOF {
                return Ok(());
            }
            check("avcodec_receive_packet", ret)?;
            // SAFETY: the packet holds data from the encoder until av_packet_unref.
            let packet = unsafe {
                let p = &*self.packet;
                let data = if p.data.is_null() || p.size <= 0 {
                    Bytes::new()
                } else {
                    Bytes::copy_from_slice(std::slice::from_raw_parts(p.data, p.size as usize))
                };
                let packet = Packet {
                    stream: StreamKind::Video,
                    data,
                    pts: p.pts,
                    dts: p.dts,
                    duration: if p.duration > 0 { p.duration } else { 1 },
                    keyframe: p.flags & ffi::AV_PKT_FLAG_KEY as i32 != 0,
                    time: self.take_frame_time(p.pts),
                };
                ffi::av_packet_unref(self.packet);
                packet
            };
            self.guard.packet(packet.data.len());
            self.ready.push(packet);
        }
    }

    fn take_frame_time(&mut self, pts: i64) -> Ticks {
        // Without B-frames the match is always the first entry.
        match self.frame_times.iter().position(|&(p, _)| p == pts) {
            Some(i) => self.frame_times.remove(i).map_or(Ticks::ZERO, |(_, t)| t),
            None => {
                tracing::warn!(pts, "packet without a frame time");
                self.frame_times.front().map_or(Ticks::ZERO, |&(_, t)| t)
            }
        }
    }

    fn push_ready(&mut self, sink: &dyn PacketSink) {
        for packet in self.ready.drain(..) {
            sink.push(packet);
        }
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        // SAFETY: the packet is owned by this value.
        unsafe { ffi::av_packet_free(&mut self.packet) };
    }
}

impl Drop for VideoEncoder {
    fn drop(&mut self) {
        let _lock = self.device.lock();
        // SAFETY: the context is owned by this value. The encoder releases D3D11 resources when
        // it closes, so this runs under the device lock. The frame pool drops after this.
        unsafe { ffi::avcodec_free_context(&mut self.context.0) };
    }
}
