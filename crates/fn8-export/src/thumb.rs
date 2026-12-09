//! The picture of a clip card (WP-U14): one small JPEG from one decoded key frame, on the CPU.
//!
//! The clip opens as a Rust [`File`] (it shares read, write and delete), and FFmpeg reads it
//! through a custom AVIO context: the owner can rename the clip, and the cap of `Highlights`
//! can delete it, while the picture is made. The decoders are the software decoders of the
//! pinned FFmpeg (`libdav1d` for AV1, the native `h264`) with 1 thread, then `swscale` and the
//! `mjpeg` encoder. No hardware device context and no GPU call.

use std::ffi::{c_int, c_void};
use std::fs::File;
use std::io::{ErrorKind, Read, Seek, SeekFrom};
use std::path::Path;
use std::ptr;

use rsmpeg::ffi;

use crate::ExportError;
use crate::av::{AvPacket, CodecContext, Frame, check, no_memory, open_codec};

/// The time of the picture: the key frame at 1 s, or the last key frame before it.
const PICTURE_AT_US: i64 = 1_000_000;
/// The size of the read buffer of the AVIO context.
const IO_BUFFER_BYTES: c_int = 64 * 1024;
/// The JPEG quality scale of the `mjpeg` encoder (2 is best, 31 is worst).
const JPEG_QSCALE: c_int = 5;

/// One picture of a clip: a JPEG of the key frame at 1 s ([`thumbnail`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thumbnail {
    /// The JPEG file (full-range BT.601, 4:2:0).
    pub jpeg: Vec<u8>,
    /// The picture width in pixels.
    pub width: u32,
    /// The picture height in pixels (even).
    pub height: u32,
    /// The count of the frames that the decoder gave: 1.
    pub decoded_frames: u32,
}

/// The picture of the clip at `clip`: its key frame at 1 s, or the last key frame before 1 s (a
/// clip shorter than 1 s gives its first frame). Exactly 1 packet goes into the decoder.
///
/// The picture is `max_width` pixels wide, or the width of the video when that is smaller (it
/// never scales up). The aspect of the video stays, and the height is even. The colors follow
/// the range and the matrix of the video (BT.709 limited, for example) into the full-range JPEG.
///
/// CPU only: software decoders with 1 thread, `swscale`, `mjpeg`. A clip that goes away during
/// the read, a file that is no video, or a cut file gives an error.
pub fn thumbnail(clip: &Path, max_width: u32) -> Result<Thumbnail, ExportError> {
    let input = ClipInput::open(clip)?;
    picture(&input, max_width)
}

/// The picture of an open clip.
fn picture(input: &ClipInput, max_width: u32) -> Result<Thumbnail, ExportError> {
    let (frame, decoded_frames, par) = decode_key_frame(input)?;
    // SAFETY: `frame.0` is a decoded frame of the video stream.
    let (width, height) = unsafe { ((*frame.0).width, (*frame.0).height) };
    let width = u32::try_from(width).unwrap_or(0);
    let height = u32::try_from(height).unwrap_or(0);
    if width == 0 || height == 0 {
        return Err(input.unsupported("the video frame has no size"));
    }
    let (out_width, out_height) = picture_size(width, height, max_width);
    let colors = SourceColors::of(&frame, &par, height);
    let rgb = scale_to_rgb(&frame, colors, out_width, out_height)?;
    let yuv = rgb_to_jpeg_yuv(&rgb, out_width, out_height)?;
    let jpeg = encode_jpeg(&yuv, out_width, out_height)?;
    Ok(Thumbnail {
        jpeg,
        width: out_width,
        height: out_height,
        decoded_frames,
    })
}

/// The size of the picture of a `width` x `height` video: `max_width` wide or less, never
/// larger than the video, with an even height.
fn picture_size(width: u32, height: u32, max_width: u32) -> (u32, u32) {
    let max_width = max_width.max(2);
    let even = |value: u32| (value & !1).max(2);
    if width <= max_width {
        return (width, even(height));
    }
    let scaled = f64::from(height) * f64::from(max_width) / f64::from(width);
    // The nearest even height.
    let out_height = ((scaled / 2.0).round() * 2.0) as u32;
    (max_width, out_height.clamp(2, even(height)))
}

/// The facts of the video stream that the decode needs from the header.
struct StreamFacts {
    color_space: ffi::AVColorSpace,
    color_range: ffi::AVColorRange,
}

/// Seeks to the key frame at 1 s (or the last one before), sends its 1 packet to a software
/// decoder with 1 thread, and drains the decoder. Returns the first frame and the count of the
/// frames that the decoder gave.
fn decode_key_frame(input: &ClipInput) -> Result<(Frame, u32, StreamFacts), ExportError> {
    let ctx = input.ctx;
    // SAFETY: `ctx` is an open input context; no decoder is asked for.
    let index = unsafe {
        ffi::av_find_best_stream(ctx, ffi::AVMEDIA_TYPE_VIDEO, -1, -1, ptr::null_mut(), 0)
    };
    if index < 0 {
        return Err(input.unsupported("no video track"));
    }
    // SAFETY: `av_find_best_stream` returned a valid stream index of `ctx`.
    let stream = unsafe { *(*ctx).streams.add(index as usize) };
    // SAFETY: `stream` is a stream of the open context; its parameters live as long as `ctx`.
    let (par, time_base, start) = unsafe {
        (
            (*stream).codecpar,
            (*stream).time_base,
            (*stream).start_time,
        )
    };
    // SAFETY: `par` is valid codec parameters of the stream.
    let codec_id = unsafe { (*par).codec_id };
    let decoder = software_decoder(codec_id)
        .ok_or_else(|| input.unsupported("no software decoder for the video codec of the clip"))?;
    let dec = CodecContext::new(decoder)?;
    // SAFETY: `dec.0` is a fresh context for `decoder`; `par` is valid.
    check("avcodec_parameters_to_context", unsafe {
        ffi::avcodec_parameters_to_context(dec.0, par)
    })?;
    // SAFETY: plain fields of the context before the open.
    unsafe {
        (*dec.0).thread_count = 1;
        (*dec.0).pkt_timebase = time_base;
    }
    // SAFETY: `dec.0` is a valid context for `decoder` that is not open yet.
    unsafe { open_codec(dec.0, decoder, &[]) }?;
    // SAFETY: `par` is valid; plain reads.
    let facts = unsafe {
        StreamFacts {
            color_space: (*par).color_space,
            color_range: (*par).color_range,
        }
    };

    // Only the video stream is read.
    // SAFETY: `ctx` is open; each index is below `nb_streams`.
    unsafe {
        for other in 0..(*ctx).nb_streams as usize {
            if other != index as usize {
                (**(*ctx).streams.add(other)).discard = ffi::AVDISCARD_ALL;
            }
        }
    }

    let zero = if start == ffi::AV_NOPTS_VALUE {
        0
    } else {
        start
    };
    // SAFETY: plain arithmetic of FFmpeg.
    let offset = unsafe {
        ffi::av_rescale_q(
            PICTURE_AT_US,
            ffi::AVRational {
                num: 1,
                den: 1_000_000,
            },
            time_base,
        )
    };
    // SAFETY: `ctx` is open and `index` is its video stream.
    check("av_seek_frame", unsafe {
        ffi::av_seek_frame(
            ctx,
            index,
            zero.saturating_add(offset),
            ffi::AVSEEK_FLAG_BACKWARD as c_int,
        )
    })?;

    let packet = AvPacket::new()?;
    loop {
        // SAFETY: `ctx` is open; `packet.0` is an owned, empty packet.
        let ret = unsafe { ffi::av_read_frame(ctx, packet.0) };
        if ret == ffi::AVERROR_EOF {
            return Err(input.unsupported("no video frame after the seek"));
        }
        check("av_read_frame", ret)?;
        // SAFETY: `packet.0` holds the packet that was just read.
        if unsafe { (*packet.0).stream_index } == index {
            break;
        }
        // SAFETY: frees the data of a packet of another stream.
        unsafe { ffi::av_packet_unref(packet.0) };
    }
    // SAFETY: `dec.0` is an open decoder and `packet.0` a packet of its stream.
    check("avcodec_send_packet", unsafe {
        ffi::avcodec_send_packet(dec.0, packet.0)
    })?;
    // SAFETY: a null packet starts the drain of the decoder.
    check("avcodec_send_packet", unsafe {
        ffi::avcodec_send_packet(dec.0, ptr::null())
    })?;

    let mut first: Option<Frame> = None;
    let mut decoded = 0u32;
    loop {
        let frame = Frame::new()?;
        // SAFETY: `dec.0` is an open decoder; `frame.0` is an owned, empty frame.
        let ret = unsafe { ffi::avcodec_receive_frame(dec.0, frame.0) };
        if ret == ffi::AVERROR_EOF {
            break;
        }
        check("avcodec_receive_frame", ret)?;
        decoded += 1;
        if first.is_none() {
            first = Some(frame);
        }
    }
    let frame = first.ok_or_else(|| input.unsupported("the key frame did not decode"))?;
    Ok((frame, decoded, facts))
}

/// The software decoder of `id`: `libdav1d` for AV1 (the native `av1` decoder needs a GPU),
/// else the default decoder when it is not a hardware decoder.
fn software_decoder(id: ffi::AVCodecID) -> Option<*const ffi::AVCodec> {
    // SAFETY: lookups in the static codec tables of FFmpeg.
    let codec = unsafe {
        if id == ffi::AV_CODEC_ID_AV1 {
            ffi::avcodec_find_decoder_by_name(c"libdav1d".as_ptr())
        } else {
            ffi::avcodec_find_decoder(id)
        }
    };
    // SAFETY: a non-null codec is a static descriptor.
    let hardware = !codec.is_null()
        && unsafe { (*codec).capabilities } & ffi::AV_CODEC_CAP_HARDWARE as c_int != 0;
    (!codec.is_null() && !hardware).then_some(codec)
}

/// The range and the matrix of the decoded video.
#[derive(Clone, Copy, Debug)]
struct SourceColors {
    /// The `SWS_CS_*` matrix of the video.
    matrix: c_int,
    /// True for full range (JPEG range).
    full_range: bool,
}

impl SourceColors {
    /// The colors of `frame`: the values of the bitstream, else of the container, else BT.709
    /// for HD (720 lines or more) and BT.601 below, limited range.
    fn of(frame: &Frame, stream: &StreamFacts, height: u32) -> Self {
        // SAFETY: `frame.0` is a decoded frame; plain reads.
        let (space, range, format) = unsafe {
            (
                (*frame.0).colorspace,
                (*frame.0).color_range,
                (*frame.0).format,
            )
        };
        let space = [space, stream.color_space]
            .into_iter()
            .find(|&s| s != ffi::AVCOL_SPC_UNSPECIFIED && s != ffi::AVCOL_SPC_RGB)
            .unwrap_or(if height >= 720 {
                ffi::AVCOL_SPC_BT709
            } else {
                ffi::AVCOL_SPC_SMPTE170M
            });
        let range = [range, stream.color_range]
            .into_iter()
            .find(|&r| r != ffi::AVCOL_RANGE_UNSPECIFIED)
            .unwrap_or(ffi::AVCOL_RANGE_MPEG);
        let jpeg_format = [
            ffi::AV_PIX_FMT_YUVJ420P,
            ffi::AV_PIX_FMT_YUVJ422P,
            ffi::AV_PIX_FMT_YUVJ444P,
        ]
        .contains(&format);
        Self {
            matrix: space as c_int,
            full_range: range == ffi::AVCOL_RANGE_JPEG || jpeg_format,
        }
    }
}

/// A `SwsContext`, freed on drop.
struct Scaler(*mut ffi::SwsContext);

impl Scaler {
    /// A scaler from `src` to `dst` with `flags`.
    fn new(
        src: (u32, u32, ffi::AVPixelFormat),
        dst: (u32, u32, ffi::AVPixelFormat),
        flags: ffi::SwsFlags,
    ) -> Result<Self, ExportError> {
        // SAFETY: plain sizes and formats; no filters and no parameters.
        let ctx = unsafe {
            ffi::sws_getContext(
                src.0 as c_int,
                src.1 as c_int,
                src.2,
                dst.0 as c_int,
                dst.1 as c_int,
                dst.2,
                flags,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null(),
            )
        };
        if ctx.is_null() {
            return Err(ExportError::ComponentNotFound("swscale conversion"));
        }
        Ok(Self(ctx))
    }

    /// Sets the matrix and the range of both sides (`SWS_CS_*`, full range).
    fn colors(&self, src: SourceColors, dst: SourceColors) -> Result<(), ExportError> {
        // SAFETY: `self.0` is a valid context; `sws_getCoefficients` returns static tables of
        // 4 values for any matrix value.
        check("sws_setColorspaceDetails", unsafe {
            ffi::sws_setColorspaceDetails(
                self.0,
                ffi::sws_getCoefficients(src.matrix),
                c_int::from(src.full_range),
                ffi::sws_getCoefficients(dst.matrix),
                c_int::from(dst.full_range),
                0,
                1 << 16,
                1 << 16,
            )
        })?;
        Ok(())
    }

    /// Converts the whole picture of `src` into `dst`.
    fn run(&self, src: &Frame, src_height: c_int, dst: &Frame) -> Result<(), ExportError> {
        // SAFETY: both frames have planes for the sizes and formats of this context.
        check("sws_scale", unsafe {
            ffi::sws_scale(
                self.0,
                (*src.0).data.as_ptr().cast(),
                (*src.0).linesize.as_ptr(),
                0,
                src_height,
                (*dst.0).data.as_ptr(),
                (*dst.0).linesize.as_ptr(),
            )
        })?;
        Ok(())
    }
}

impl Drop for Scaler {
    fn drop(&mut self) {
        // SAFETY: the context is owned by this value.
        unsafe { ffi::sws_freeContext(self.0) };
    }
}

/// A frame with its own buffers.
fn new_frame(width: u32, height: u32, format: ffi::AVPixelFormat) -> Result<Frame, ExportError> {
    let frame = Frame::new()?;
    // SAFETY: `frame.0` is an owned, empty frame.
    unsafe {
        (*frame.0).width = width as c_int;
        (*frame.0).height = height as c_int;
        (*frame.0).format = format;
        check("av_frame_get_buffer", ffi::av_frame_get_buffer(frame.0, 0))?;
    }
    Ok(frame)
}

/// The picture in RGB at its size: the matrix and the range of the video apply here.
fn scale_to_rgb(
    frame: &Frame,
    colors: SourceColors,
    width: u32,
    height: u32,
) -> Result<Frame, ExportError> {
    // SAFETY: `frame.0` is a decoded frame; plain reads.
    let (src_width, src_height, format) =
        unsafe { ((*frame.0).width, (*frame.0).height, (*frame.0).format) };
    let scaler = Scaler::new(
        (src_width as u32, src_height as u32, format),
        (width, height, ffi::AV_PIX_FMT_RGB24),
        ffi::SWS_AREA | ffi::SWS_ACCURATE_RND | ffi::SWS_FULL_CHR_H_INT,
    )?;
    scaler.colors(
        colors,
        SourceColors {
            matrix: ffi::SWS_CS_DEFAULT as c_int,
            full_range: true,
        },
    )?;
    let rgb = new_frame(width, height, ffi::AV_PIX_FMT_RGB24)?;
    scaler.run(frame, src_height, &rgb)?;
    Ok(rgb)
}

/// The RGB picture as full-range BT.601 YUV 4:2:0, the colors of a JPEG file (JFIF).
fn rgb_to_jpeg_yuv(rgb: &Frame, width: u32, height: u32) -> Result<Frame, ExportError> {
    let scaler = Scaler::new(
        (width, height, ffi::AV_PIX_FMT_RGB24),
        (width, height, ffi::AV_PIX_FMT_YUV420P),
        ffi::SWS_AREA | ffi::SWS_ACCURATE_RND,
    )?;
    let jpeg = SourceColors {
        matrix: ffi::SWS_CS_ITU601 as c_int,
        full_range: true,
    };
    scaler.colors(jpeg, jpeg)?;
    let yuv = new_frame(width, height, ffi::AV_PIX_FMT_YUV420P)?;
    scaler.run(rgb, height as c_int, &yuv)?;
    // SAFETY: plain fields of an owned frame.
    unsafe {
        (*yuv.0).color_range = ffi::AVCOL_RANGE_JPEG;
        (*yuv.0).colorspace = ffi::AVCOL_SPC_BT470BG;
        (*yuv.0).pts = 0;
    }
    Ok(yuv)
}

/// Encodes `yuv` with the `mjpeg` encoder, 1 thread.
fn encode_jpeg(yuv: &Frame, width: u32, height: u32) -> Result<Vec<u8>, ExportError> {
    // SAFETY: a lookup in the static codec tables.
    let codec = unsafe { ffi::avcodec_find_encoder(ffi::AV_CODEC_ID_MJPEG) };
    if codec.is_null() {
        return Err(ExportError::ComponentNotFound("mjpeg"));
    }
    let enc = CodecContext::new(codec)?;
    let quality = JPEG_QSCALE * ffi::FF_QP2LAMBDA as c_int;
    // SAFETY: plain fields of a context that is not open yet.
    unsafe {
        let ctx = enc.0;
        (*ctx).width = width as c_int;
        (*ctx).height = height as c_int;
        (*ctx).pix_fmt = ffi::AV_PIX_FMT_YUV420P;
        (*ctx).color_range = ffi::AVCOL_RANGE_JPEG;
        (*ctx).colorspace = ffi::AVCOL_SPC_BT470BG;
        (*ctx).time_base = ffi::AVRational { num: 1, den: 25 };
        (*ctx).thread_count = 1;
        (*ctx).flags |= ffi::AV_CODEC_FLAG_QSCALE as c_int;
        (*ctx).global_quality = quality;
        (*yuv.0).quality = quality;
    }
    // SAFETY: `enc.0` is a valid context for `codec` that is not open yet.
    unsafe { open_codec(enc.0, codec, &[]) }?;
    // SAFETY: `enc.0` is open; `yuv.0` is a frame of its size and format. A null frame
    // starts the drain.
    unsafe {
        check("avcodec_send_frame", ffi::avcodec_send_frame(enc.0, yuv.0))?;
        check(
            "avcodec_send_frame",
            ffi::avcodec_send_frame(enc.0, ptr::null()),
        )?;
    }
    let packet = AvPacket::new()?;
    // SAFETY: `enc.0` is open; `packet.0` is an owned, empty packet.
    check("avcodec_receive_packet", unsafe {
        ffi::avcodec_receive_packet(enc.0, packet.0)
    })?;
    // SAFETY: the packet holds `size` bytes at `data` until it is freed.
    let jpeg =
        unsafe { std::slice::from_raw_parts((*packet.0).data, (*packet.0).size as usize).to_vec() };
    Ok(jpeg)
}

/// An input context that reads a clip through a Rust [`File`] (custom AVIO): FFmpeg never
/// opens the path itself, so the clip can be renamed and deleted while it is open.
struct ClipInput {
    ctx: *mut ffi::AVFormatContext,
    io: *mut ffi::AVIOContext,
    file: *mut File,
    path: std::path::PathBuf,
}

impl ClipInput {
    /// Opens `path` and reads the header of the container.
    fn open(path: &Path) -> Result<Self, ExportError> {
        // `File::open` shares read, write and delete on Windows.
        let file = File::open(path).map_err(|source| ExportError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        let mut input = ClipInput {
            ctx: ptr::null_mut(),
            io: ptr::null_mut(),
            file: Box::into_raw(Box::new(file)),
            path: path.to_path_buf(),
        };
        // SAFETY: returns an owned buffer or null.
        let buffer = unsafe { ffi::av_malloc(IO_BUFFER_BYTES as usize) }.cast::<u8>();
        if buffer.is_null() {
            return Err(no_memory("av_malloc"));
        }
        // SAFETY: `buffer` has `IO_BUFFER_BYTES` bytes; `input.file` stays valid until `drop`,
        // which frees the AVIO context first. The context owns `buffer` from here on.
        input.io = unsafe {
            ffi::avio_alloc_context(
                buffer,
                IO_BUFFER_BYTES,
                0,
                input.file.cast(),
                Some(read_packet),
                None,
                Some(seek),
            )
        };
        if input.io.is_null() {
            // SAFETY: the buffer was not taken by a context.
            unsafe { ffi::av_free(buffer.cast()) };
            return Err(no_memory("avio_alloc_context"));
        }
        // SAFETY: returns an owned context or null.
        let mut ctx = unsafe { ffi::avformat_alloc_context() };
        if ctx.is_null() {
            return Err(no_memory("avformat_alloc_context"));
        }
        // SAFETY: `ctx` is a fresh context; with `AVFMT_FLAG_CUSTOM_IO`, FFmpeg never closes
        // `io`. On failure, `avformat_open_input` frees `ctx` and sets it to null.
        let ret = unsafe {
            (*ctx).pb = input.io;
            (*ctx).flags |= ffi::AVFMT_FLAG_CUSTOM_IO as c_int;
            ffi::avformat_open_input(&raw mut ctx, ptr::null(), ptr::null(), ptr::null_mut())
        };
        check("avformat_open_input", ret)?;
        input.ctx = ctx;
        Ok(input)
    }

    /// The error of a clip that fn8 cannot make a picture of.
    fn unsupported(&self, reason: &str) -> ExportError {
        ExportError::UnsupportedSource {
            path: self.path.clone(),
            reason: reason.to_string(),
        }
    }
}

impl Drop for ClipInput {
    fn drop(&mut self) {
        // SAFETY: each pointer is owned by this value, or null. The format context closes
        // first, then the AVIO context with its (possibly reallocated) buffer, then the file.
        unsafe {
            if !self.ctx.is_null() {
                ffi::avformat_close_input(&raw mut self.ctx);
            }
            if !self.io.is_null() {
                ffi::av_freep((&raw mut (*self.io).buffer).cast::<c_void>());
                ffi::avio_context_free(&raw mut self.io);
            }
            drop(Box::from_raw(self.file));
        }
    }
}

/// The read callback of the AVIO context.
///
/// # Safety
/// `opaque` is the `File` of a [`ClipInput`]; `buf` has `size` writable bytes.
unsafe extern "C" fn read_packet(opaque: *mut c_void, buf: *mut u8, size: c_int) -> c_int {
    // SAFETY: the caller passes the `File` of the input, used by one thread at a time.
    let file = unsafe { &mut *opaque.cast::<File>() };
    let Ok(len) = usize::try_from(size) else {
        return ffi::AVERROR(ffi::EINVAL);
    };
    // SAFETY: FFmpeg gives `size` writable bytes at `buf`.
    let buf = unsafe { std::slice::from_raw_parts_mut(buf, len) };
    loop {
        match file.read(buf) {
            Ok(0) => return ffi::AVERROR_EOF,
            Ok(n) => return n as c_int,
            Err(err) if err.kind() == ErrorKind::Interrupted => {}
            Err(_) => return ffi::AVERROR(ffi::EIO),
        }
    }
}

/// The seek callback of the AVIO context (`AVSEEK_SIZE` gives the file size).
///
/// # Safety
/// `opaque` is the `File` of a [`ClipInput`].
unsafe extern "C" fn seek(opaque: *mut c_void, offset: i64, whence: c_int) -> i64 {
    // SAFETY: the caller passes the `File` of the input, used by one thread at a time.
    let file = unsafe { &mut *opaque.cast::<File>() };
    let whence = whence & !(ffi::AVSEEK_FORCE as c_int);
    if whence == ffi::AVSEEK_SIZE as c_int {
        return file
            .metadata()
            .ok()
            .and_then(|m| i64::try_from(m.len()).ok())
            .unwrap_or(-1);
    }
    let target = match whence {
        0 => match u64::try_from(offset) {
            Ok(start) => SeekFrom::Start(start),
            Err(_) => return i64::from(ffi::AVERROR(ffi::EINVAL)),
        },
        1 => SeekFrom::Current(offset),
        2 => SeekFrom::End(offset),
        _ => return i64::from(ffi::AVERROR(ffi::EINVAL)),
    };
    match file.seek(target) {
        Ok(position) => i64::try_from(position).unwrap_or(i64::MAX),
        Err(_) => i64::from(ffi::AVERROR(ffi::EIO)),
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::CString;
    use std::fs;
    use std::os::windows::fs::OpenOptionsExt;
    use std::path::PathBuf;

    use super::*;

    /// The plain color of each second of a test clip (8-bit RGB).
    const COLORS: [[u8; 3]; 4] = [[200, 40, 40], [40, 160, 220], [60, 200, 60], [230, 200, 50]];
    /// The most that a channel of the picture may differ from the color of its second.
    const TOLERANCE: i32 = 6;
    /// The frame rate of the test clips.
    const FPS: u32 = 10;

    #[derive(Clone, Copy, Debug)]
    enum Codec {
        Av1,
        H264,
    }

    /// A test clip: each second has its own plain color of [`COLORS`].
    struct Spec {
        codec: Codec,
        width: u32,
        height: u32,
        frames: u32,
        /// The key frame distance in frames.
        gop: u32,
        /// `moov` at the start (the clips of the recorder), else at the end.
        faststart: bool,
    }

    impl Spec {
        fn new(codec: Codec, seconds_x10: u32) -> Self {
            Self {
                codec,
                width: 320,
                height: 180,
                frames: seconds_x10 * FPS / 10,
                gop: FPS,
                faststart: true,
            }
        }
    }

    fn temp_dir() -> tempfile::TempDir {
        let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scratch/u14-tests");
        fs::create_dir_all(&scratch).unwrap();
        tempfile::Builder::new()
            .prefix("thumb-")
            .tempdir_in(scratch)
            .unwrap()
    }

    /// `rgb` as BT.709 limited-range Y, Cb, Cr.
    fn bt709_limited(rgb: [u8; 3]) -> [u8; 3] {
        let [r, g, b] = rgb.map(|c| f64::from(c) / 255.0);
        let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        let cb = (b - y) / 1.8556;
        let cr = (r - y) / 1.5748;
        [16.0 + 219.0 * y, 128.0 + 224.0 * cb, 128.0 + 224.0 * cr].map(|v| v.round() as u8)
    }

    /// Fills the planes of the YUV 4:2:0 `frame` with one value each.
    ///
    /// # Safety
    /// `frame` is a writable YUV 4:2:0 frame.
    unsafe fn fill(frame: *mut ffi::AVFrame, yuv: [u8; 3]) {
        // SAFETY: the planes of a 4:2:0 frame have `linesize` bytes for each row.
        unsafe {
            let (w, h) = ((*frame).width as usize, (*frame).height as usize);
            for (plane, value) in yuv.into_iter().enumerate() {
                let (pw, ph) = if plane == 0 {
                    (w, h)
                } else {
                    (w.div_ceil(2), h.div_ceil(2))
                };
                let stride = (*frame).linesize[plane] as usize;
                for row in 0..ph {
                    std::slice::from_raw_parts_mut((*frame).data[plane].add(row * stride), pw)
                        .fill(value);
                }
            }
        }
    }

    /// Writes the test clip `spec` to `path` with a software encoder of the pinned FFmpeg
    /// (`libaom-av1`, `libopenh264`). Returns the key flag of each packet in order.
    fn make_clip(path: &Path, spec: &Spec) -> Vec<bool> {
        let name = match spec.codec {
            Codec::Av1 => c"libaom-av1",
            Codec::H264 => c"libopenh264",
        };
        let c_path = CString::new(path.to_str().unwrap()).unwrap();
        // SAFETY: test code; every pointer comes from FFmpeg and is checked before use.
        unsafe {
            let codec = ffi::avcodec_find_encoder_by_name(name.as_ptr());
            assert!(!codec.is_null(), "the pinned FFmpeg has no {name:?}");
            let enc = CodecContext::new(codec).unwrap();
            let c = enc.0;
            (*c).width = spec.width as c_int;
            (*c).height = spec.height as c_int;
            (*c).pix_fmt = ffi::AV_PIX_FMT_YUV420P;
            (*c).time_base = ffi::AVRational {
                num: 1,
                den: FPS as c_int,
            };
            (*c).framerate = ffi::AVRational {
                num: FPS as c_int,
                den: 1,
            };
            (*c).gop_size = spec.gop as c_int;
            (*c).keyint_min = spec.gop as c_int;
            (*c).max_b_frames = 0;
            (*c).bit_rate = 2_000_000;
            (*c).color_range = ffi::AVCOL_RANGE_MPEG;
            (*c).colorspace = ffi::AVCOL_SPC_BT709;
            (*c).color_primaries = ffi::AVCOL_PRI_BT709;
            (*c).color_trc = ffi::AVCOL_TRC_BT709;
            (*c).flags |= ffi::AV_CODEC_FLAG_GLOBAL_HEADER as c_int;
            let options: Vec<(&str, String)> = match spec.codec {
                Codec::Av1 => vec![("cpu-used", "8".into()), ("usage", "realtime".into())],
                Codec::H264 => Vec::new(),
            };
            open_codec(c, codec, &options).unwrap();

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
            assert!(
                ffi::avio_open(
                    &raw mut (*oc).pb,
                    c_path.as_ptr(),
                    ffi::AVIO_FLAG_WRITE as c_int
                ) >= 0
            );
            let mut opts: *mut ffi::AVDictionary = ptr::null_mut();
            if spec.faststart {
                ffi::av_dict_set(
                    &raw mut opts,
                    c"movflags".as_ptr(),
                    c"+faststart".as_ptr(),
                    0,
                );
            }
            assert!(ffi::avformat_write_header(oc, &raw mut opts) >= 0);
            ffi::av_dict_free(&raw mut opts);

            let frame = new_frame(spec.width, spec.height, ffi::AV_PIX_FMT_YUV420P).unwrap();
            let packet = AvPacket::new().unwrap();
            let mut keys = Vec::new();
            let drain = |keys: &mut Vec<bool>| {
                loop {
                    let ret = ffi::avcodec_receive_packet(c, packet.0);
                    if ret == ffi::AVERROR(ffi::EAGAIN) || ret == ffi::AVERROR_EOF {
                        return;
                    }
                    assert!(ret >= 0, "avcodec_receive_packet: {ret}");
                    keys.push((*packet.0).flags & ffi::AV_PKT_FLAG_KEY as c_int != 0);
                    ffi::av_packet_rescale_ts(packet.0, (*c).time_base, (*st).time_base);
                    (*packet.0).stream_index = 0;
                    assert!(ffi::av_interleaved_write_frame(oc, packet.0) >= 0);
                }
            };
            for index in 0..spec.frames {
                assert!(ffi::av_frame_make_writable(frame.0) >= 0);
                let second = (index / FPS) as usize % COLORS.len();
                fill(frame.0, bt709_limited(COLORS[second]));
                let f = frame.0;
                (*f).pts = i64::from(index);
                (*f).color_range = ffi::AVCOL_RANGE_MPEG;
                (*f).colorspace = ffi::AVCOL_SPC_BT709;
                if index % spec.gop == 0 {
                    (*f).pict_type = ffi::AV_PICTURE_TYPE_I;
                    (*f).flags |= ffi::AV_FRAME_FLAG_KEY as c_int;
                } else {
                    (*f).pict_type = ffi::AV_PICTURE_TYPE_NONE;
                    (*f).flags &= !(ffi::AV_FRAME_FLAG_KEY as c_int);
                }
                assert!(ffi::avcodec_send_frame(c, f) >= 0);
                drain(&mut keys);
            }
            assert!(ffi::avcodec_send_frame(c, ptr::null()) >= 0);
            drain(&mut keys);
            assert!(ffi::av_write_trailer(oc) >= 0);
            ffi::avio_closep(&raw mut (*oc).pb);
            ffi::avformat_free_context(oc);
            keys
        }
    }

    /// The expected key flags: a key frame each `gop` frames.
    fn expected_keys(frames: u32, gop: u32) -> Vec<bool> {
        (0..frames).map(|i| i % gop == 0).collect()
    }

    /// Decodes `jpeg` with the `mjpeg` decoder of FFmpeg and converts its center pixel with the
    /// JFIF formulas (full-range BT.601), independent of `swscale`.
    fn center_rgb(jpeg: &[u8]) -> [u8; 3] {
        // SAFETY: test code; every pointer comes from FFmpeg and is checked before use.
        unsafe {
            let codec = ffi::avcodec_find_decoder(ffi::AV_CODEC_ID_MJPEG);
            assert!(!codec.is_null());
            let dec = CodecContext::new(codec).unwrap();
            open_codec(dec.0, codec, &[]).unwrap();
            let packet = AvPacket::new().unwrap();
            assert!(ffi::av_new_packet(packet.0, jpeg.len() as c_int) >= 0);
            ptr::copy_nonoverlapping(jpeg.as_ptr(), (*packet.0).data, jpeg.len());
            assert!(
                ffi::avcodec_send_packet(dec.0, packet.0) >= 0,
                "the JPEG decodes"
            );
            let frame = Frame::new().unwrap();
            assert!(
                ffi::avcodec_receive_frame(dec.0, frame.0) >= 0,
                "the JPEG decodes"
            );
            let f = frame.0;
            let format = (*f).format;
            assert!(
                [ffi::AV_PIX_FMT_YUVJ420P, ffi::AV_PIX_FMT_YUV420P].contains(&format),
                "a 4:2:0 JPEG, not format {format}"
            );
            let (x, y) = ((*f).width as usize / 2, (*f).height as usize / 2);
            let at = |plane: usize, x: usize, y: usize| {
                f64::from(*(*f).data[plane].add(y * (*f).linesize[plane] as usize + x))
            };
            let luma = at(0, x, y);
            let cb = at(1, x / 2, y / 2) - 128.0;
            let cr = at(2, x / 2, y / 2) - 128.0;
            [
                luma + 1.402 * cr,
                luma - 0.344_136 * cb - 0.714_136 * cr,
                luma + 1.772 * cb,
            ]
            .map(|v| v.round().clamp(0.0, 255.0) as u8)
        }
    }

    fn assert_color(thumb: &Thumbnail, expected: [u8; 3], what: &str) {
        let got = center_rgb(&thumb.jpeg);
        let off = got
            .iter()
            .zip(expected)
            .map(|(&g, e)| (i32::from(g) - i32::from(e)).abs())
            .max()
            .unwrap();
        assert!(
            off <= TOLERANCE,
            "{what}: the picture is {got:?}, expected {expected:?} (off by {off})"
        );
    }

    fn clip(dir: &Path, name: &str, spec: &Spec) -> PathBuf {
        let path = dir.join(name);
        let keys = make_clip(&path, spec);
        assert_eq!(
            keys,
            expected_keys(spec.frames, spec.gop),
            "the encoder made the key frames of the test clip {name}"
        );
        path
    }

    #[test]
    fn key_frame_each_second_gives_the_frame_at_1_s() {
        let dir = temp_dir();
        for codec in [Codec::Av1, Codec::H264] {
            let path = clip(dir.path(), &format!("{codec:?}.mp4"), &Spec::new(codec, 30));
            let thumb = thumbnail(&path, 640).unwrap();
            assert_eq!(thumb.decoded_frames, 1, "{codec:?}: exactly 1 frame");
            assert_eq!((thumb.width, thumb.height), (320, 180), "{codec:?}");
            assert_color(&thumb, COLORS[1], &format!("{codec:?} at 1 s"));
        }
    }

    /// AV1 only: `libopenh264` adds key frames at the color changes by itself (scene detection),
    /// so it cannot make a clip with 5 s between its key frames.
    #[test]
    fn key_frame_distance_of_5_s_gives_the_first_frame() {
        let dir = temp_dir();
        let spec = Spec {
            gop: 5 * FPS,
            ..Spec::new(Codec::Av1, 30)
        };
        let path = clip(dir.path(), "av1-gop5.mp4", &spec);
        let thumb = thumbnail(&path, 640).unwrap();
        assert_eq!(thumb.decoded_frames, 1, "exactly 1 frame");
        assert_color(&thumb, COLORS[0], "key frames 5 s apart");
    }

    #[test]
    fn a_clip_of_half_a_second_gives_its_first_frame() {
        let dir = temp_dir();
        let path = clip(dir.path(), "short.mp4", &Spec::new(Codec::H264, 5));
        let thumb = thumbnail(&path, 640).unwrap();
        assert_eq!(thumb.decoded_frames, 1);
        assert_color(&thumb, COLORS[0], "a clip of 0.5 s");
    }

    #[test]
    fn sizes_keep_the_aspect_with_an_even_height_and_never_scale_up() {
        let dir = temp_dir();
        for ((width, height), expected) in [
            ((1920, 1080), (640, 360)),
            ((1922, 1112), (640, 370)),
            ((320, 180), (320, 180)),
        ] {
            let spec = Spec {
                width,
                height,
                ..Spec::new(Codec::H264, 2)
            };
            let path = clip(dir.path(), &format!("{width}x{height}.mp4"), &spec);
            let thumb = thumbnail(&path, 640).unwrap();
            assert_eq!((thumb.width, thumb.height), expected, "{width}x{height}");
            assert_eq!(thumb.height % 2, 0);
            assert_color(&thumb, COLORS[0], &format!("{width}x{height}"));
        }
        assert_eq!(picture_size(1922, 1112, 640), (640, 370));
        assert_eq!(picture_size(641, 361, 640), (640, 360));
    }

    #[test]
    fn rename_and_delete_succeed_while_the_reader_holds_the_clip() {
        let dir = temp_dir();
        let path = clip(dir.path(), "held.mp4", &Spec::new(Codec::H264, 30));
        let input = ClipInput::open(&path).unwrap();
        let moved = dir.path().join("renamed.mp4");
        fs::rename(&path, &moved).expect("a rename while the reader holds the clip");
        fs::remove_file(&moved).expect("a delete while the reader holds the clip");
        // An error or a picture: both are fine, a panic is not.
        if let Ok(thumb) = picture(&input, 640) {
            assert_eq!(thumb.decoded_frames, 1);
        }
        drop(input);
        assert!(!moved.exists() && !path.exists());
    }

    /// True when no handle of `path` is open: an open without sharing succeeds.
    fn closed(path: &Path) -> bool {
        fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(path)
            .is_ok()
    }

    #[test]
    fn a_file_that_is_no_video_and_a_cut_video_give_an_error() {
        let dir = temp_dir();
        let text = dir.path().join("notes.mp4");
        fs::write(&text, b"not a video, only some text").unwrap();
        assert!(thumbnail(&text, 640).is_err());
        assert!(closed(&text), "no handle of the text file stays open");

        // A clip with `moov` at the end, cut in the middle (an interrupted write).
        let spec = Spec {
            faststart: false,
            ..Spec::new(Codec::H264, 30)
        };
        let cut = clip(dir.path(), "cut.mp4", &spec);
        let bytes = fs::read(&cut).unwrap();
        fs::write(&cut, &bytes[..bytes.len() / 2]).unwrap();
        assert!(thumbnail(&cut, 640).is_err());
        assert!(closed(&cut), "no handle of the cut clip stays open");

        assert!(thumbnail(&dir.path().join("missing.mp4"), 640).is_err());
    }
}
