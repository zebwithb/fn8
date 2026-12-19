//! FFmpeg on the CPU: the facts of a clip, the video decoder and the scaler.
//!
//! The player decodes on the CPU on purpose: no Direct3D video code
//! (`docs/workplan/GPUI.md` section 4 rule 9), and no work for the video engine of the GPU
//! that the game uses.

use std::ffi::{CString, c_int};
use std::path::Path;
use std::ptr;

use rsmpeg::avcodec::{AVCodec, AVCodecContext, AVCodecRef};
use rsmpeg::avformat::AVFormatContextInput;
use rsmpeg::avutil::AVFrame;
use rsmpeg::error::RsmpegError;
use rsmpeg::ffi;

use crate::PlayerError;

/// The video codec of a clip. fn8 writes H.264 and AV1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VideoCodec {
    /// H.264, decoded by the `h264` decoder of FFmpeg.
    H264,
    /// AV1, decoded by `libdav1d` (the native `av1` decoder of FFmpeg needs a GPU).
    Av1,
    /// Another codec, decoded by the default software decoder of FFmpeg.
    Other,
}

/// The facts of a clip that the player needs.
#[derive(Clone, Debug, PartialEq)]
pub struct ClipInfo {
    /// The length in seconds.
    pub duration: f64,
    /// The frames for each second of the video stream.
    pub fps: f64,
    /// The width of the video in pixels.
    pub width: u32,
    /// The height of the video in pixels.
    pub height: u32,
    /// The video codec.
    pub codec: VideoCodec,
}

impl ClipInfo {
    /// The time of one frame in seconds.
    pub fn frame_seconds(&self) -> f64 {
        1.0 / self.fps
    }
}

/// The size of the decoded picture for a picture area of `area_width` x `area_height`
/// pixels: the largest size with the aspect ratio of the clip that fits the area, never
/// larger than the clip. Both sides are even and at least 2.
pub fn fit(width: u32, height: u32, area_width: u32, area_height: u32) -> (u32, u32) {
    let (w, h) = (f64::from(width.max(1)), f64::from(height.max(1)));
    let scale = (f64::from(area_width.max(1)) / w)
        .min(f64::from(area_height.max(1)) / h)
        .min(1.0);
    let even = |v: f64| ((v.round() as u32) & !1).max(2);
    (even(w * scale), even(h * scale))
}

/// Reads the facts of the clip at `path` without decoding a frame.
pub fn probe(path: &Path) -> Result<ClipInfo, PlayerError> {
    let input = open_input(path)?;
    let index = video_stream(&input)?;
    Ok(clip_info(&input, index))
}

fn open_input(path: &Path) -> Result<AVFormatContextInput, PlayerError> {
    let c = CString::new(path.to_string_lossy().as_bytes()).map_err(|_| PlayerError::Ffmpeg {
        what: "open the clip",
        detail: "the path contains a NUL byte".into(),
    })?;
    AVFormatContextInput::open(&c).map_err(PlayerError::ffmpeg("open the clip"))
}

fn video_stream(input: &AVFormatContextInput) -> Result<usize, PlayerError> {
    input
        .streams()
        .iter()
        .position(|s| {
            let par = s.codecpar();
            par.codec_type == ffi::AVMEDIA_TYPE_VIDEO
                && s.disposition & ffi::AV_DISPOSITION_ATTACHED_PIC as c_int == 0
        })
        .ok_or(PlayerError::NoVideo)
}

fn clip_info(input: &AVFormatContextInput, index: usize) -> ClipInfo {
    let stream = &input.streams()[index];
    let par = stream.codecpar();
    // MP4 files of fn8 set the average rate; other muxers may leave it empty.
    let rate = if stream.avg_frame_rate.num > 0 {
        stream.avg_frame_rate
    } else {
        stream.r_frame_rate
    };
    let fps = if rate.num > 0 && rate.den > 0 {
        f64::from(rate.num) / f64::from(rate.den)
    } else {
        60.0
    };
    let tb = stream.time_base;
    let duration = if stream.duration > 0 && tb.den > 0 {
        stream.duration as f64 * f64::from(tb.num) / f64::from(tb.den)
    } else {
        (input.duration.max(0) as f64) / f64::from(ffi::AV_TIME_BASE)
    };
    let codec = match par.codec_id {
        ffi::AV_CODEC_ID_H264 => VideoCodec::H264,
        ffi::AV_CODEC_ID_AV1 => VideoCodec::Av1,
        _ => VideoCodec::Other,
    };
    ClipInfo {
        duration,
        fps,
        width: par.width.max(0) as u32,
        height: par.height.max(0) as u32,
        codec,
    }
}

/// The software decoder for `id`: `libdav1d` for AV1, else the default decoder when it is
/// not a hardware decoder.
fn software_decoder(id: ffi::AVCodecID) -> Option<AVCodecRef<'static>> {
    let codec = if id == ffi::AV_CODEC_ID_AV1 {
        AVCodec::find_decoder_by_name(c"libdav1d")
    } else {
        AVCodec::find_decoder(id)
    }?;
    (codec.capabilities & ffi::AV_CODEC_CAP_HARDWARE as c_int == 0).then_some(codec)
}

/// Decoder threads: H.264 frame threads add 1 frame of delay for each thread, so 2 keep a
/// seek short. dav1d needs more threads for 1440p60.
fn decoder_threads(codec: VideoCodec) -> c_int {
    match codec {
        VideoCodec::Av1 => 4,
        VideoCodec::H264 | VideoCodec::Other => 2,
    }
}

/// The video decoder of one clip. Times are in ticks of the stream time base, counted from
/// the first frame of the clip.
pub(crate) struct VideoDecoder {
    input: AVFormatContextInput,
    ctx: AVCodecContext,
    index: usize,
    /// Seconds for each tick.
    time_base: f64,
    /// The time stamp of the start of the stream.
    start: i64,
    drained: bool,
    /// The facts of the clip.
    pub(crate) info: ClipInfo,
}

impl VideoDecoder {
    /// Opens the clip at `path` and its video decoder.
    pub(crate) fn open(path: &Path) -> Result<Self, PlayerError> {
        let input = open_input(path)?;
        let index = video_stream(&input)?;
        let info = clip_info(&input, index);
        let (ctx, tb, start) = {
            let stream = &input.streams()[index];
            let par = stream.codecpar();
            let codec = software_decoder(par.codec_id).ok_or_else(|| {
                PlayerError::NoDecoder(format!("{:?} ({})", info.codec, par.codec_id))
            })?;
            let mut ctx = AVCodecContext::new(&codec);
            ctx.apply_codecpar(&par)
                .map_err(PlayerError::ffmpeg("codec parameters"))?;
            // SAFETY: plain field writes on a context that is not open yet.
            unsafe {
                (*ctx.as_mut_ptr()).thread_count = decoder_threads(info.codec);
                (*ctx.as_mut_ptr()).pkt_timebase = stream.time_base;
            }
            ctx.open(None)
                .map_err(PlayerError::ffmpeg("open the decoder"))?;
            let start = if stream.start_time == ffi::AV_NOPTS_VALUE {
                0
            } else {
                stream.start_time
            };
            (ctx, stream.time_base, start)
        };
        Ok(Self {
            time_base: f64::from(tb.num) / f64::from(tb.den),
            start,
            input,
            ctx,
            index,
            drained: false,
            info,
        })
    }

    /// The time of `frame` in ticks.
    pub(crate) fn pts(&self, frame: &AVFrame) -> i64 {
        let pts = if frame.pts == ffi::AV_NOPTS_VALUE {
            frame.best_effort_timestamp
        } else {
            frame.pts
        };
        pts - self.start
    }

    /// `ticks` in seconds.
    pub(crate) fn seconds(&self, ticks: i64) -> f64 {
        ticks as f64 * self.time_base
    }

    /// `seconds` in ticks, rounded to the nearest tick.
    pub(crate) fn ticks(&self, seconds: f64) -> i64 {
        (seconds / self.time_base).round() as i64
    }

    /// The next decoded frame, or `None` at the end of the stream.
    pub(crate) fn next(&mut self) -> Result<Option<AVFrame>, PlayerError> {
        loop {
            match self.ctx.receive_frame() {
                Ok(frame) => return Ok(Some(frame)),
                Err(RsmpegError::DecoderDrainError) => {}
                Err(RsmpegError::DecoderFlushedError) => return Ok(None),
                Err(e) => return Err(PlayerError::ffmpeg("decode")(e)),
            }
            if self.drained {
                return Ok(None);
            }
            match self
                .input
                .read_packet()
                .map_err(PlayerError::ffmpeg("read a packet"))?
            {
                Some(packet) if packet.stream_index as usize == self.index => {
                    match self.ctx.send_packet(Some(&packet)) {
                        Ok(()) | Err(RsmpegError::DecoderFlushedError) => {}
                        Err(e) => return Err(PlayerError::ffmpeg("send a packet")(e)),
                    }
                }
                Some(_) => {}
                None => {
                    match self.ctx.send_packet(None) {
                        Ok(()) | Err(RsmpegError::DecoderFlushedError) => {}
                        Err(e) => return Err(PlayerError::ffmpeg("drain the decoder")(e)),
                    }
                    self.drained = true;
                }
            }
        }
    }

    /// Moves to the key frame at or before `ticks` and empties the decoder.
    pub(crate) fn seek(&mut self, ticks: i64) -> Result<(), PlayerError> {
        self.input
            .seek(
                self.index as i32,
                self.start + ticks.max(0),
                ffi::AVSEEK_FLAG_BACKWARD as i32,
            )
            .map_err(PlayerError::ffmpeg("seek"))?;
        self.ctx.flush_buffers();
        self.drained = false;
        Ok(())
    }

    /// The time of the key frame at or before `ticks`, from the index of the file.
    pub(crate) fn key_frame_before(&self, ticks: i64) -> Option<i64> {
        // SAFETY: `index` is a valid stream index of the open input; the index entry belongs
        // to the stream and is read at once.
        unsafe {
            let stream = *(*self.input.as_ptr()).streams.add(self.index);
            let i = ffi::av_index_search_timestamp(
                stream,
                self.start + ticks,
                ffi::AVSEEK_FLAG_BACKWARD as c_int,
            );
            if i < 0 {
                return None;
            }
            let entry = ffi::avformat_index_get_entry(stream, i);
            (!entry.is_null()).then(|| (*entry).timestamp - self.start)
        }
    }
}

/// Fills the colors that `frame` leaves open: BT.709 for HD (720 lines or more) and BT.601
/// below, limited range. A JPEG pixel format keeps its full range.
fn fill_colors(frame: &mut AVFrame) {
    let height = frame.height;
    // SAFETY: plain field writes on a decoded frame that this thread owns.
    unsafe {
        let f = frame.as_mut_ptr();
        if (*f).colorspace == ffi::AVCOL_SPC_UNSPECIFIED {
            (*f).colorspace = if height >= 720 {
                ffi::AVCOL_SPC_BT709
            } else {
                ffi::AVCOL_SPC_SMPTE170M
            };
        }
        if (*f).color_range == ffi::AVCOL_RANGE_UNSPECIFIED {
            let jpeg_format = [
                ffi::AV_PIX_FMT_YUVJ420P,
                ffi::AV_PIX_FMT_YUVJ422P,
                ffi::AV_PIX_FMT_YUVJ444P,
            ]
            .contains(&(*f).format);
            (*f).color_range = if jpeg_format {
                ffi::AVCOL_RANGE_JPEG
            } else {
                ffi::AVCOL_RANGE_MPEG
            };
        }
    }
}

/// Slice threads of the scaler for an output of `width` x `height`: one for each started
/// million pixels, at most 3. A 1110 x 624 picture uses 1, a 2200 x 1238 picture 3.
fn scale_threads(width: u32, height: u32) -> c_int {
    (u64::from(width) * u64::from(height))
        .div_ceil(1_000_000)
        .clamp(1, 3) as c_int
}

/// Converts decoded frames to 4-byte pixels with `swscale` (the dynamic `sws_scale_frame`
/// API of FFmpeg 8, with slice threads for large pictures).
pub(crate) struct Scaler {
    ctx: *mut ffi::SwsContext,
    threads: c_int,
    /// The output frame; its plane points into the buffer of each call.
    dst: AVFrame,
}

impl Scaler {
    /// A scaler with no context yet.
    pub(crate) fn new() -> Self {
        Self {
            ctx: ptr::null_mut(),
            threads: 0,
            dst: AVFrame::new(),
        }
    }

    /// Scales `src` into `dst`: `width` x `height` pixels of [`crate::picture::PIXEL_FORMAT`],
    /// rows of `width * 4` bytes. Fills the colors that `src` leaves open.
    pub(crate) fn scale(
        &mut self,
        src: &mut AVFrame,
        width: u32,
        height: u32,
        dst: &mut [u8],
    ) -> Result<(), PlayerError> {
        assert_eq!(dst.len(), width as usize * height as usize * 4);
        let threads = scale_threads(width, height);
        if self.ctx.is_null() || self.threads != threads {
            // SAFETY: `self.ctx` is null or a context that only this scaler owns.
            unsafe { ffi::sws_free_context(&raw mut self.ctx) };
            // SAFETY: a plain allocation.
            let ctx = unsafe { ffi::sws_alloc_context() };
            if ctx.is_null() {
                return Err(PlayerError::Ffmpeg {
                    what: "scale",
                    detail: "no memory for the scaler".into(),
                });
            }
            // SAFETY: field writes on a new context before its first use.
            unsafe {
                (*ctx).flags = ffi::SWS_BILINEAR as _;
                (*ctx).threads = threads;
            }
            self.ctx = ctx;
            self.threads = threads;
        }
        fill_colors(src);
        let d = self.dst.as_mut_ptr();
        // SAFETY: `d` is the frame of this scaler. Its plane points into `dst`, which holds
        // `height` rows of `width * 4` bytes (asserted above); it has no buffer reference, so
        // swscale writes into `dst` and frees nothing. `src` is a decoded frame. The plane
        // pointer is cleared before `dst` goes out of scope.
        let ret = unsafe {
            (*d).format = crate::picture::PIXEL_FORMAT;
            (*d).width = width as c_int;
            (*d).height = height as c_int;
            (*d).data[0] = dst.as_mut_ptr();
            (*d).linesize[0] = (width * 4) as c_int;
            (*d).color_range = ffi::AVCOL_RANGE_JPEG;
            (*d).colorspace = ffi::AVCOL_SPC_RGB;
            // The same primaries and transfer: swscale converts only the matrix and range.
            (*d).color_primaries = src.color_primaries;
            (*d).color_trc = src.color_trc;
            let ret = ffi::sws_scale_frame(self.ctx, d, src.as_ptr());
            (*d).data[0] = ptr::null_mut();
            (*d).linesize[0] = 0;
            ret
        };
        if ret < 0 {
            return Err(PlayerError::Ffmpeg {
                what: "scale",
                detail: format!(
                    "swscale error {ret} for pixel format {} at {width}x{height}",
                    src.format
                ),
            });
        }
        Ok(())
    }
}

impl Drop for Scaler {
    fn drop(&mut self) {
        // SAFETY: `self.ctx` is null or a context that only this scaler owns.
        unsafe { ffi::sws_free_context(&raw mut self.ctx) };
    }
}

#[cfg(test)]
mod tests {
    use super::fit;

    #[test]
    fn fit_keeps_the_aspect_and_never_grows() {
        assert_eq!(fit(1600, 900, 1110, 625), (1110, 624));
        assert_eq!(fit(1600, 900, 2200, 1238), (1600, 900));
        assert_eq!(fit(2560, 1440, 2200, 1238), (2200, 1238));
        assert_eq!(fit(1920, 1080, 400, 1000), (400, 224));
        assert_eq!(fit(1920, 1080, 0, 0), (2, 2));
    }
}
