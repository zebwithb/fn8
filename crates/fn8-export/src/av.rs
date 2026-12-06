//! Small owners for FFmpeg objects, and error conversion.

use std::ffi::{CStr, CString};
use std::path::{Path, PathBuf};
use std::ptr;

use rsmpeg::ffi;

use crate::ExportError;

/// Converts a negative `AVERROR` into [`ExportError::Ffmpeg`].
pub(crate) fn ffmpeg_error(op: &'static str, code: i32) -> ExportError {
    let mut buf = [0u8; 256];
    // SAFETY: `buf` is a writable buffer of `buf.len()` bytes; `av_strerror` writes a
    // NUL-terminated string into it for any code.
    unsafe {
        ffi::av_strerror(code, buf.as_mut_ptr().cast(), buf.len());
    }
    let message = CStr::from_bytes_until_nul(&buf)
        .map(|c| c.to_string_lossy().into_owned())
        .unwrap_or_else(|_| format!("unknown error {code}"));
    ExportError::Ffmpeg { op, code, message }
}

/// Returns `code` if it is not negative, else the error.
pub(crate) fn check(op: &'static str, code: i32) -> Result<i32, ExportError> {
    if code < 0 {
        Err(ffmpeg_error(op, code))
    } else {
        Ok(code)
    }
}

/// `AVERROR(ENOMEM)` as an error for a failed allocation.
pub(crate) fn no_memory(op: &'static str) -> ExportError {
    ffmpeg_error(op, ffi::AVERROR(ffi::ENOMEM))
}

/// `AVRational` as a float.
pub(crate) fn q2d(q: ffi::AVRational) -> f64 {
    if q.den == 0 {
        0.0
    } else {
        f64::from(q.num) / f64::from(q.den)
    }
}

/// An open input file (`AVFormatContext`), closed on drop.
pub(crate) struct Input {
    pub(crate) ctx: *mut ffi::AVFormatContext,
    pub(crate) path: PathBuf,
}

impl Input {
    /// Opens `path` and reads the stream parameters, with an analysis of the first packets
    /// (`avformat_find_stream_info`).
    pub(crate) fn open(path: &Path) -> Result<Input, ExportError> {
        let input = Input::open_header(path)?;
        // SAFETY: `input.ctx` is an open input context.
        check("avformat_find_stream_info", unsafe {
            ffi::avformat_find_stream_info(input.ctx, ptr::null_mut())
        })?;
        Ok(input)
    }

    /// Opens `path` with the stream parameters of the MP4 header only, without the analysis
    /// of [`Input::open`] (about 25 ms for an H.264 clip). For the video decoder, which gets
    /// everything it needs from the header (size, codec, global header).
    pub(crate) fn open_header(path: &Path) -> Result<Input, ExportError> {
        let text = path.to_str().ok_or_else(|| {
            ExportError::InvalidJob(format!("path is not valid Unicode: {}", path.display()))
        })?;
        let c_path = CString::new(text)
            .map_err(|_| ExportError::InvalidJob(format!("path has a NUL: {}", path.display())))?;
        let mut ctx: *mut ffi::AVFormatContext = ptr::null_mut();
        // SAFETY: `ctx` is null, so FFmpeg allocates the context; `c_path` is a valid C
        // string. On failure FFmpeg frees the context and leaves `ctx` null.
        let ret = unsafe {
            ffi::avformat_open_input(&raw mut ctx, c_path.as_ptr(), ptr::null(), ptr::null_mut())
        };
        check("avformat_open_input", ret)?;
        Ok(Input {
            ctx,
            path: path.to_path_buf(),
        })
    }

    /// The stream at `index`.
    pub(crate) fn stream(&self, index: usize) -> *mut ffi::AVStream {
        // SAFETY: callers pass an index below `nb_streams`, found from this context.
        unsafe { *(*self.ctx).streams.add(index) }
    }

    /// Number of streams.
    pub(crate) fn stream_count(&self) -> usize {
        // SAFETY: `ctx` is an open input context.
        unsafe { (*self.ctx).nb_streams as usize }
    }

    /// Reads only the streams in `keep`: the demuxer skips the data of the others.
    pub(crate) fn keep_only(&self, keep: &[usize]) {
        for index in 0..self.stream_count() {
            let discard = if keep.contains(&index) {
                ffi::AVDISCARD_DEFAULT
            } else {
                ffi::AVDISCARD_ALL
            };
            // SAFETY: `index < nb_streams`; `discard` is a plain field of the stream.
            unsafe { (*self.stream(index)).discard = discard };
        }
    }
}

impl Drop for Input {
    fn drop(&mut self) {
        // SAFETY: `ctx` was opened by `avformat_open_input` and is owned by this value;
        // `avformat_close_input` frees it and sets the pointer to null.
        unsafe { ffi::avformat_close_input(&raw mut self.ctx) };
    }
}

/// An `AVPacket`, freed on drop.
pub(crate) struct AvPacket(pub(crate) *mut ffi::AVPacket);

impl AvPacket {
    pub(crate) fn new() -> Result<AvPacket, ExportError> {
        // SAFETY: returns an owned packet or null.
        let packet = unsafe { ffi::av_packet_alloc() };
        if packet.is_null() {
            return Err(no_memory("av_packet_alloc"));
        }
        Ok(AvPacket(packet))
    }
}

impl Drop for AvPacket {
    fn drop(&mut self) {
        // SAFETY: the packet is owned by this value.
        unsafe { ffi::av_packet_free(&raw mut self.0) };
    }
}

/// An `AVFrame`, freed on drop.
pub(crate) struct Frame(pub(crate) *mut ffi::AVFrame);

// SAFETY: a `Frame` owns its `AVFrame`. The buffers of a frame are reference counted with
// atomic counts, so the owner can move to another thread (the decode thread sends frames to
// the encode thread).
unsafe impl Send for Frame {}

impl Frame {
    pub(crate) fn new() -> Result<Frame, ExportError> {
        // SAFETY: returns an owned frame or null.
        let frame = unsafe { ffi::av_frame_alloc() };
        if frame.is_null() {
            return Err(no_memory("av_frame_alloc"));
        }
        Ok(Frame(frame))
    }

    /// A new frame that refers to the same data.
    pub(crate) fn clone_ref(&self) -> Result<Frame, ExportError> {
        // SAFETY: `self.0` is a valid frame; `av_frame_clone` returns a new owned frame or null.
        let frame = unsafe { ffi::av_frame_clone(self.0) };
        if frame.is_null() {
            return Err(no_memory("av_frame_clone"));
        }
        Ok(Frame(frame))
    }
}

impl Drop for Frame {
    fn drop(&mut self) {
        // SAFETY: the frame is owned by this value.
        unsafe { ffi::av_frame_free(&raw mut self.0) };
    }
}

/// An `AVCodecContext`, freed on drop.
pub(crate) struct CodecContext(pub(crate) *mut ffi::AVCodecContext);

impl CodecContext {
    pub(crate) fn new(codec: *const ffi::AVCodec) -> Result<CodecContext, ExportError> {
        // SAFETY: `codec` is a codec from the FFmpeg tables; returns an owned context or null.
        let ctx = unsafe { ffi::avcodec_alloc_context3(codec) };
        if ctx.is_null() {
            return Err(no_memory("avcodec_alloc_context3"));
        }
        Ok(CodecContext(ctx))
    }
}

impl Drop for CodecContext {
    fn drop(&mut self) {
        // SAFETY: the context is owned by this value.
        unsafe { ffi::avcodec_free_context(&raw mut self.0) };
    }
}

/// An `AVBufferRef`, unreferenced on drop.
pub(crate) struct BufferRef(pub(crate) *mut ffi::AVBufferRef);

// SAFETY: the export keeps only hardware device and frames contexts in a `BufferRef`. Their
// reference counts are atomic, and FFmpeg serializes each use of the device (the CUDA context
// push and pop, the D3D11 device lock), so a reference can move to and be read from the
// decode thread.
unsafe impl Send for BufferRef {}
// SAFETY: see `Send`: shared use only reads the pointer or takes a new reference.
unsafe impl Sync for BufferRef {}

impl BufferRef {
    /// A new reference to the same buffer.
    pub(crate) fn clone_ref(&self) -> Result<BufferRef, ExportError> {
        // SAFETY: `self.0` is a valid reference; `av_buffer_ref` gives a new one or null.
        let new = unsafe { ffi::av_buffer_ref(self.0) };
        if new.is_null() {
            return Err(no_memory("av_buffer_ref"));
        }
        Ok(BufferRef(new))
    }

    /// The type of the hardware device context in this buffer.
    pub(crate) fn device_type(&self) -> ffi::AVHWDeviceType {
        // SAFETY: the buffer holds an `AVHWDeviceContext` (callers pass device references).
        unsafe { (*(*self.0).data.cast::<ffi::AVHWDeviceContext>()).type_ }
    }
}

impl Drop for BufferRef {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: the reference is owned by this value.
            unsafe { ffi::av_buffer_unref(&raw mut self.0) };
        }
    }
}

/// A CUDA device context on the CUDA device `index` (`None`: device 0): the device of the
/// decoder, the filters and the encoder.
pub(crate) fn cuda_device(index: Option<u32>) -> Result<BufferRef, ExportError> {
    let name = index.map(|i| CString::new(i.to_string()).expect("digits have no NUL"));
    let mut device: *mut ffi::AVBufferRef = ptr::null_mut();
    // SAFETY: creates a new CUDA device context; on success `device` owns one reference. The
    // device name is a valid C string or null.
    let ret = unsafe {
        ffi::av_hwdevice_ctx_create(
            &raw mut device,
            ffi::AV_HWDEVICE_TYPE_CUDA,
            name.as_ref().map_or(ptr::null(), |n| n.as_ptr()),
            ptr::null_mut(),
            0,
        )
    };
    check("av_hwdevice_ctx_create(cuda)", ret)?;
    Ok(BufferRef(device))
}

/// Copies the GPU frame `frame` (CUDA or D3D11) into memory as NV12, with its properties.
pub(crate) fn download(frame: &Frame) -> Result<Frame, ExportError> {
    let sw = Frame::new()?;
    // SAFETY: `frame.0` is a valid GPU frame; the transfer allocates the buffers of the
    // empty frame `sw.0` in the format set here.
    unsafe {
        (*sw.0).format = ffi::AV_PIX_FMT_NV12;
        check(
            "av_hwframe_transfer_data(download)",
            ffi::av_hwframe_transfer_data(sw.0, frame.0, 0),
        )?;
        check(
            "av_frame_copy_props",
            ffi::av_frame_copy_props(sw.0, frame.0),
        )?;
    }
    Ok(sw)
}

/// A pool of GPU NV12 frames of one size, for frames that come back from memory.
pub(crate) struct UploadPool(BufferRef);

impl UploadPool {
    /// A pool of `width` x `height` frames on `device` (CUDA or D3D11).
    pub(crate) fn new(device: &BufferRef, width: u32, height: u32) -> Result<Self, ExportError> {
        let d3d11 = device.device_type() == ffi::AV_HWDEVICE_TYPE_D3D11VA;
        // SAFETY: `device.0` is a valid device context; the frames context takes its own
        // reference. The fields are set before `av_hwframe_ctx_init`, as the API requires.
        unsafe {
            let ctx = ffi::av_hwframe_ctx_alloc(device.0);
            if ctx.is_null() {
                return Err(no_memory("av_hwframe_ctx_alloc"));
            }
            let pool = UploadPool(BufferRef(ctx));
            let frames = (*ctx).data.cast::<ffi::AVHWFramesContext>();
            (*frames).format = if d3d11 {
                ffi::AV_PIX_FMT_D3D11
            } else {
                ffi::AV_PIX_FMT_CUDA
            };
            (*frames).sw_format = ffi::AV_PIX_FMT_NV12;
            (*frames).width = width as i32;
            (*frames).height = height as i32;
            if d3d11 {
                crate::d3d11::set_frame_layout(frames);
            }
            check("av_hwframe_ctx_init", ffi::av_hwframe_ctx_init(ctx))?;
            Ok(pool)
        }
    }

    /// A GPU copy of the NV12 frame `sw`, with its properties.
    pub(crate) fn upload(&self, sw: &Frame) -> Result<Frame, ExportError> {
        let hw = Frame::new()?;
        // SAFETY: the pool is initialized; `hw.0` is empty and gets a pool frame, then the
        // data of the valid frame `sw.0`.
        unsafe {
            check(
                "av_hwframe_get_buffer",
                ffi::av_hwframe_get_buffer((self.0).0, hw.0, 0),
            )?;
            check(
                "av_hwframe_transfer_data(upload)",
                ffi::av_hwframe_transfer_data(hw.0, sw.0, 0),
            )?;
            check("av_frame_copy_props", ffi::av_frame_copy_props(hw.0, sw.0))?;
            // A D3D11 pool frame has the padded texture size: keep the picture size.
            (*hw.0).width = (*sw.0).width;
            (*hw.0).height = (*sw.0).height;
        }
        Ok(hw)
    }
}

/// Opens `codec` on `ctx` with `options`. Calls `avcodec_open2` directly, because the
/// `rsmpeg` 0.18 wrapper frees the options twice when the open fails. Returns an error that
/// names the options the codec did not use.
///
/// # Safety
/// `ctx` must be a valid, not yet opened context for `codec`.
pub(crate) unsafe fn open_codec(
    ctx: *mut ffi::AVCodecContext,
    codec: *const ffi::AVCodec,
    options: &[(&str, String)],
) -> Result<(), ExportError> {
    let mut dict: *mut ffi::AVDictionary = ptr::null_mut();
    for (key, value) in options {
        let k = CString::new(*key).expect("no NUL in option key");
        let v = CString::new(value.as_str()).expect("no NUL in option value");
        // SAFETY: valid C strings; FFmpeg copies them into the dictionary.
        let ret = unsafe { ffi::av_dict_set(&raw mut dict, k.as_ptr(), v.as_ptr(), 0) };
        if ret < 0 {
            // SAFETY: frees the entries set so far.
            unsafe { ffi::av_dict_free(&raw mut dict) };
            return Err(ffmpeg_error("av_dict_set", ret));
        }
    }
    // SAFETY: the caller guarantees `ctx` and `codec`; `dict` is owned here.
    let ret = unsafe { ffi::avcodec_open2(ctx, codec, &raw mut dict) };
    let mut ignored = Vec::new();
    // SAFETY: iterates the entries that the codec left in `dict`, then frees it.
    unsafe {
        let mut entry = ffi::av_dict_iterate(dict, ptr::null());
        while !entry.is_null() {
            ignored.push(CStr::from_ptr((*entry).key).to_string_lossy().into_owned());
            entry = ffi::av_dict_iterate(dict, entry);
        }
        ffi::av_dict_free(&raw mut dict);
    }
    check("avcodec_open2", ret)?;
    if !ignored.is_empty() {
        return Err(ExportError::OptionsNotAccepted(ignored.join(", ")));
    }
    Ok(())
}
