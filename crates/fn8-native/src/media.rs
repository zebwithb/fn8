//! FFmpeg decode on the CPU: one thumbnail per clip, the video frames of the player as RGBA,
//! and the audio of a clip as waveform peaks (and as PCM when audio output is allowed).
//!
//! CPU decode is a choice: it adds no work to the GPU that the game uses.

use std::ffi::CString;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError};
use std::time::Instant;

use rsmpeg::avcodec::{AVCodec, AVCodecContext, AVPacket};
use rsmpeg::avformat::AVFormatContextInput;
use rsmpeg::avutil::AVFrame;
use rsmpeg::error::RsmpegError;
use rsmpeg::ffi;
use rsmpeg::swscale::SwsContext;

/// Why a clip cannot be decoded.
#[derive(Debug, thiserror::Error)]
pub enum MediaError {
    /// An FFmpeg call failed.
    #[error("{0}: {1}")]
    Ffmpeg(&'static str, String),
    /// The file has no stream of the needed kind.
    #[error("no {0} stream")]
    NoStream(&'static str),
}

fn ff(what: &'static str) -> impl FnOnce(RsmpegError) -> MediaError {
    move |e| MediaError::Ffmpeg(what, e.to_string())
}

fn open_input(path: &Path) -> Result<AVFormatContextInput, MediaError> {
    let c = CString::new(path.to_string_lossy().as_bytes())
        .map_err(|_| MediaError::Ffmpeg("path", "contains a NUL byte".into()))?;
    AVFormatContextInput::open(&c).map_err(ff("open input"))
}

/// An RGBA image in an FFmpeg frame whose rows have no padding.
pub struct Rgba {
    frame: AVFrame,
}

impl Rgba {
    /// Allocates an RGBA image of `width` × `height` with tight rows.
    fn new(width: u32, height: u32) -> Result<Rgba, MediaError> {
        let mut frame = AVFrame::new();
        frame.set_format(ffi::AV_PIX_FMT_RGBA);
        frame.set_width(width as i32);
        frame.set_height(height as i32);
        // Alignment 1 keeps the rows tight, so the pixels are one slice.
        frame.get_buffer(1).map_err(ff("frame buffer"))?;
        Ok(Rgba { frame })
    }

    /// Width in pixels.
    pub fn width(&self) -> u32 {
        self.frame.width as u32
    }

    /// Height in pixels.
    pub fn height(&self) -> u32 {
        self.frame.height as u32
    }

    /// The pixels, 4 bytes each, row after row.
    pub fn pixels(&self) -> &[u8] {
        let len = self.width() as usize * self.height() as usize * 4;
        // SAFETY: `get_buffer(1)` allocated one plane of `linesize * height` bytes with
        // `linesize == width * 4` (alignment 1), and the frame owns it while `self` lives.
        unsafe { std::slice::from_raw_parts(self.frame.data[0], len) }
    }
}

/// The largest size with the aspect of `width` × `height` that fits `max_w` × `max_h`.
/// The width is even so that 4:2:0 sources scale cleanly.
pub fn fit(width: u32, height: u32, max_w: u32, max_h: u32) -> (u32, u32) {
    let scale = (max_w as f64 / width as f64).min(max_h as f64 / height as f64);
    let w = ((width as f64 * scale) as u32 & !1).max(2);
    let h = ((height as f64 * scale).round() as u32).max(1);
    (w, h)
}

/// Converts decoded frames to RGBA of one output size.
struct Scaler {
    sws: Option<SwsContext>,
    out: (u32, u32),
}

impl Scaler {
    fn new(out: (u32, u32)) -> Scaler {
        Scaler { sws: None, out }
    }

    fn scale(&mut self, src: &AVFrame, dst: &mut Rgba) -> Result<(), MediaError> {
        let (w, h) = self.out;
        let args = (src.width, src.height, src.format);
        let sws = match self.sws.take() {
            Some(sws) => sws.get_cached_context(
                args.0,
                args.1,
                args.2,
                w as i32,
                h as i32,
                ffi::AV_PIX_FMT_RGBA,
                ffi::SWS_BILINEAR,
                None,
                None,
                None,
            ),
            None => SwsContext::get_context(
                args.0,
                args.1,
                args.2,
                w as i32,
                h as i32,
                ffi::AV_PIX_FMT_RGBA,
                ffi::SWS_BILINEAR,
                None,
                None,
                None,
            ),
        };
        let sws = self.sws.insert(sws.ok_or(MediaError::Ffmpeg(
            "sws_getContext",
            "unsupported conversion".into(),
        ))?);
        sws.scale_frame(src, 0, src.height, &mut dst.frame)
            .map_err(ff("sws_scale"))
    }
}

/// The video decoder of one clip.
struct VideoDecoder {
    input: AVFormatContextInput,
    ctx: AVCodecContext,
    index: usize,
    time_base: f64,
    start: i64,
    drained: bool,
}

impl VideoDecoder {
    fn open(path: &Path) -> Result<VideoDecoder, MediaError> {
        let input = open_input(path)?;
        let (index, codec) = input
            .find_best_stream(ffi::AVMEDIA_TYPE_VIDEO)
            .map_err(ff("find video stream"))?
            .ok_or(MediaError::NoStream("video"))?;
        let stream = &input.streams()[index];
        let mut ctx = AVCodecContext::new(&codec);
        ctx.apply_codecpar(&stream.codecpar())
            .map_err(ff("codec parameters"))?;
        // SAFETY: plain field writes on a context that is not open yet.
        unsafe {
            // Two threads: enough for 1080p60 H.264, and few frames held in memory.
            (*ctx.as_mut_ptr()).thread_count = 2;
            (*ctx.as_mut_ptr()).pkt_timebase = stream.time_base;
        }
        ctx.open(None).map_err(ff("open decoder"))?;
        let tb = stream.time_base;
        let start = if stream.start_time == ffi::AV_NOPTS_VALUE {
            0
        } else {
            stream.start_time
        };
        Ok(VideoDecoder {
            time_base: f64::from(tb.num) / f64::from(tb.den),
            start,
            input,
            ctx,
            index,
            drained: false,
        })
    }

    fn seconds(&self, frame: &AVFrame) -> f64 {
        let pts = if frame.pts == ffi::AV_NOPTS_VALUE {
            frame.best_effort_timestamp
        } else {
            frame.pts
        };
        (pts - self.start) as f64 * self.time_base
    }

    /// The next frame, or `None` at the end of the stream.
    fn next(&mut self) -> Result<Option<AVFrame>, MediaError> {
        loop {
            match self.ctx.receive_frame() {
                Ok(frame) => return Ok(Some(frame)),
                Err(RsmpegError::DecoderDrainError) => {}
                Err(RsmpegError::DecoderFlushedError) => return Ok(None),
                Err(e) => return Err(ff("decode")(e)),
            }
            if self.drained {
                return Ok(None);
            }
            match self.input.read_packet().map_err(ff("read packet"))? {
                Some(packet) if packet.stream_index as usize == self.index => {
                    self.send(Some(&packet))?;
                }
                Some(_) => {}
                None => {
                    self.send(None)?;
                    self.drained = true;
                }
            }
        }
    }

    fn send(&mut self, packet: Option<&AVPacket>) -> Result<(), MediaError> {
        match self.ctx.send_packet(packet) {
            Ok(()) | Err(RsmpegError::DecoderFlushedError) => Ok(()),
            Err(e) => Err(ff("send packet")(e)),
        }
    }

    /// Moves to the keyframe at or before `seconds` and empties the decoder.
    fn seek(&mut self, seconds: f64) -> Result<(), MediaError> {
        let ts = self.start + (seconds.max(0.0) / self.time_base) as i64;
        self.input
            .seek(self.index as i32, ts, ffi::AVSEEK_FLAG_BACKWARD as i32)
            .map_err(ff("seek"))?;
        self.ctx.flush_buffers();
        self.drained = false;
        Ok(())
    }
}

/// Decodes one frame near `at` seconds (or the first frame) as RGBA that fits
/// `max_w` × `max_h`.
pub fn thumbnail(path: &Path, at: f64, max_w: u32, max_h: u32) -> Result<Rgba, MediaError> {
    let mut dec = VideoDecoder::open(path)?;
    if at > 0.0 {
        dec.seek(at)?;
    }
    let frame = dec.next()?.ok_or(MediaError::NoStream("video frame"))?;
    let size = fit(frame.width as u32, frame.height as u32, max_w, max_h);
    let mut out = Rgba::new(size.0, size.1)?;
    Scaler::new(size).scale(&frame, &mut out)?;
    Ok(out)
}

/// Encodes an RGBA image as PNG with FFmpeg's PNG encoder.
pub fn encode_png(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, MediaError> {
    let codec = AVCodec::find_encoder(ffi::AV_CODEC_ID_PNG)
        .ok_or(MediaError::Ffmpeg("png", "no PNG encoder".into()))?;
    let mut ctx = AVCodecContext::new(&codec);
    ctx.set_width(width as i32);
    ctx.set_height(height as i32);
    ctx.set_pix_fmt(ffi::AV_PIX_FMT_RGBA);
    ctx.set_time_base(ffi::AVRational { num: 1, den: 1 });
    ctx.open(None).map_err(ff("open png encoder"))?;
    let image = Rgba::new(width, height)?;
    let len = width as usize * height as usize * 4;
    if rgba.len() != len {
        return Err(MediaError::Ffmpeg(
            "png",
            "pixel count does not match the size".into(),
        ));
    }
    // SAFETY: `image` owns one tight plane of `len` bytes (see `Rgba::new`), and `rgba` has
    // `len` bytes; the two do not overlap.
    unsafe { std::ptr::copy_nonoverlapping(rgba.as_ptr(), image.frame.data[0], len) };
    ctx.send_frame(Some(&image.frame))
        .map_err(ff("encode png"))?;
    ctx.send_frame(None).map_err(ff("flush png"))?;
    let packet = ctx.receive_packet().map_err(ff("png packet"))?;
    // SAFETY: the packet owns `size` bytes at `data` while it lives.
    let bytes = unsafe { std::slice::from_raw_parts(packet.data, packet.size as usize) };
    Ok(bytes.to_vec())
}

/// Facts about a clip that the player needs.
#[derive(Clone, Debug, PartialEq)]
pub struct ClipInfo {
    /// Length in seconds.
    pub duration: f64,
    /// Frames per second of the video stream.
    pub fps: f64,
    /// Video width in pixels.
    pub width: u32,
    /// Video height in pixels.
    pub height: u32,
}

/// Reads the length, frame rate and size of a clip.
pub fn probe(path: &Path) -> Result<ClipInfo, MediaError> {
    let input = open_input(path)?;
    let (index, _) = input
        .find_best_stream(ffi::AVMEDIA_TYPE_VIDEO)
        .map_err(ff("find video stream"))?
        .ok_or(MediaError::NoStream("video"))?;
    let stream = &input.streams()[index];
    let par = stream.codecpar();
    // MP4 files from fn8 set the average rate; other muxers may leave it empty.
    let rate = if stream.avg_frame_rate.num > 0 {
        stream.avg_frame_rate
    } else {
        stream.r_frame_rate
    };
    let fps = if rate.den > 0 && rate.num > 0 {
        f64::from(rate.num) / f64::from(rate.den)
    } else {
        60.0
    };
    let duration = if input.duration > 0 {
        input.duration as f64 / f64::from(ffi::AV_TIME_BASE)
    } else {
        stream.duration as f64 * f64::from(stream.time_base.num) / f64::from(stream.time_base.den)
    };
    Ok(ClipInfo {
        duration,
        fps,
        width: par.width as u32,
        height: par.height as u32,
    })
}

/// One RGBA frame of the player with its time.
pub struct VideoFrame {
    /// Time in seconds from the clip start.
    pub time: f64,
    /// The seek generation that made this frame. Older generations are stale.
    pub generation: u64,
    /// The image.
    pub image: Rgba,
}

/// A command to the decoder thread.
pub enum DecoderCommand {
    /// Decode from `seconds` on; frames get `generation`.
    Seek {
        /// Target time.
        seconds: f64,
        /// The new generation.
        generation: u64,
    },
}

/// Decoder thread counters, read by the bench.
#[derive(Debug, Default)]
pub struct DecodeStats {
    /// Frames decoded and converted to RGBA.
    pub frames: AtomicU64,
    /// Nanoseconds spent in decode and conversion.
    pub busy_ns: AtomicU64,
}

/// Runs the video decoder of `path` until `commands` closes. Each RGBA frame of `out` size
/// goes to `ready`; images come back through `recycled` and are reused.
pub fn run_decoder(
    path: &Path,
    out: (u32, u32),
    commands: Receiver<DecoderCommand>,
    ready: SyncSender<VideoFrame>,
    recycled: Receiver<Rgba>,
    stats: Arc<DecodeStats>,
) -> Result<(), MediaError> {
    let mut dec = VideoDecoder::open(path)?;
    let mut scaler = Scaler::new(out);
    let mut generation = 0;
    let mut skip_before = f64::NEG_INFINITY;
    loop {
        match commands.try_recv() {
            Ok(DecoderCommand::Seek {
                seconds,
                generation: g,
            }) => {
                dec.seek(seconds)?;
                generation = g;
                skip_before = seconds - 0.5 / 120.0;
                continue;
            }
            Err(TryRecvError::Disconnected) => return Ok(()),
            Err(TryRecvError::Empty) => {}
        }
        let started = Instant::now();
        let Some(frame) = dec.next()? else {
            // End of the clip: wait for a seek, or for the player to close.
            match commands.recv() {
                Ok(DecoderCommand::Seek {
                    seconds,
                    generation: g,
                }) => {
                    dec.seek(seconds)?;
                    generation = g;
                    skip_before = seconds - 0.5 / 120.0;
                    continue;
                }
                Err(_) => return Ok(()),
            }
        };
        let time = dec.seconds(&frame);
        if time < skip_before {
            continue;
        }
        let mut image = match recycled.try_recv() {
            Ok(image) => image,
            Err(_) => Rgba::new(out.0, out.1)?,
        };
        scaler.scale(&frame, &mut image)?;
        stats.frames.fetch_add(1, Ordering::Relaxed);
        stats
            .busy_ns
            .fetch_add(started.elapsed().as_nanos() as u64, Ordering::Relaxed);
        if ready
            .send(VideoFrame {
                time,
                generation,
                image,
            })
            .is_err()
        {
            return Ok(());
        }
    }
}

/// The audio of a clip.
pub struct ClipAudio {
    /// Per bucket: the lowest and the highest sample of all channels.
    pub peaks: Vec<(f32, f32)>,
    /// Interleaved samples, kept only when asked for.
    pub pcm: Option<Vec<f32>>,
    /// Sample rate in Hz.
    pub sample_rate: u32,
    /// Channels.
    pub channels: u16,
}

/// Decodes the first audio track of `path` into `buckets` peaks over `duration` seconds.
/// With `keep_pcm`, also returns the interleaved samples for playback.
pub fn decode_audio(
    path: &Path,
    duration: f64,
    buckets: usize,
    keep_pcm: bool,
) -> Result<ClipAudio, MediaError> {
    let mut input = open_input(path)?;
    let (index, codec) = input
        .find_best_stream(ffi::AVMEDIA_TYPE_AUDIO)
        .map_err(ff("find audio stream"))?
        .ok_or(MediaError::NoStream("audio"))?;
    let (tb, start) = {
        let stream = &input.streams()[index];
        let start = if stream.start_time == ffi::AV_NOPTS_VALUE {
            0
        } else {
            stream.start_time
        };
        (stream.time_base, start)
    };
    let mut ctx = AVCodecContext::new(&codec);
    ctx.apply_codecpar(&input.streams()[index].codecpar())
        .map_err(ff("codec parameters"))?;
    ctx.open(None).map_err(ff("open audio decoder"))?;
    let sample_rate = ctx.sample_rate as u32;
    let channels = ctx.ch_layout.nb_channels.max(1) as usize;
    let total = (duration * f64::from(sample_rate)).max(1.0);
    let mut peaks = vec![(0.0f32, 0.0f32); buckets.max(1)];
    let mut pcm = keep_pcm.then(|| Vec::with_capacity(total as usize * channels));
    let mut eof = false;
    let tb = f64::from(tb.num) / f64::from(tb.den);
    loop {
        match ctx.receive_frame() {
            Ok(frame) => {
                let first = ((frame.pts - start) as f64 * tb * f64::from(sample_rate)) as i64;
                let n = frame.nb_samples as usize;
                let planar = frame.format == ffi::AV_SAMPLE_FMT_FLTP;
                if !planar && frame.format != ffi::AV_SAMPLE_FMT_FLT {
                    return Err(MediaError::Ffmpeg(
                        "audio",
                        format!("sample format {} is not float", frame.format),
                    ));
                }
                for i in 0..n {
                    let bucket =
                        ((first + i as i64).max(0) as f64 / total * peaks.len() as f64) as usize;
                    let bucket = bucket.min(peaks.len() - 1);
                    for c in 0..channels {
                        // SAFETY: a float frame holds `nb_samples` samples per channel, in
                        // one plane per channel (planar) or interleaved in plane 0.
                        let v = unsafe {
                            if planar {
                                *(frame.data[c] as *const f32).add(i)
                            } else {
                                *(frame.data[0] as *const f32).add(i * channels + c)
                            }
                        };
                        let p = &mut peaks[bucket];
                        p.0 = p.0.min(v);
                        p.1 = p.1.max(v);
                        if let Some(pcm) = pcm.as_mut() {
                            pcm.push(v);
                        }
                    }
                }
                continue;
            }
            Err(RsmpegError::DecoderDrainError) => {}
            Err(RsmpegError::DecoderFlushedError) => break,
            Err(e) => return Err(ff("decode audio")(e)),
        }
        if eof {
            break;
        }
        match input.read_packet().map_err(ff("read packet"))? {
            Some(packet) if packet.stream_index as usize == index => {
                match ctx.send_packet(Some(&packet)) {
                    Ok(()) | Err(RsmpegError::DecoderFlushedError) => {}
                    Err(e) => return Err(ff("send audio packet")(e)),
                }
            }
            Some(_) => {}
            None => {
                let _ = ctx.send_packet(None);
                eof = true;
            }
        }
    }
    Ok(ClipAudio {
        peaks,
        pcm,
        sample_rate,
        channels: channels as u16,
    })
}
