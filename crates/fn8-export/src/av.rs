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
    /// Opens `path` and reads the stream parameters.
    pub(crate) fn open(path: &Path) -> Result<Input, ExportError> {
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
        let input = Input {
            ctx,
            path: path.to_path_buf(),
        };
        // SAFETY: `input.ctx` is an open input context.
        check("avformat_find_stream_info", unsafe {
            ffi::avformat_find_stream_info(input.ctx, ptr::null_mut())
        })?;
        Ok(input)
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

impl Drop for BufferRef {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: the reference is owned by this value.
            unsafe { ffi::av_buffer_unref(&raw mut self.0) };
        }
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
