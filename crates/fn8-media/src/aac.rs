//! FFmpeg native AAC-LC encoder (`aac`) and [`AudioSink`] adapter.

use std::collections::VecDeque;
use std::ptr;
use std::sync::{Arc, Mutex};

use bytes::Bytes;
use fn8_types::Ticks;
use fn8_types::budget::DEFAULT_AUDIO_BITRATE;
use fn8_types::media::{
    AudioChunk, AudioCodec, AudioSink, AudioStreamInfo, Packet, PacketSink, Rational, StreamKind,
};
use rsmpeg::ffi;

use crate::error::{MediaError, ffmpeg_err};

/// Default AAC-LC target bitrate in bits per second (128 kbps).
pub const DEFAULT_AAC_BITRATE: u32 = DEFAULT_AUDIO_BITRATE;

/// Expected AAC-LC frame size in samples per channel.
const AAC_FRAME_SAMPLES: usize = 1024;

/// Contiguous slice of unread interleaved `f32` audio frames from one [`AudioChunk`].
struct PendingChunk {
    /// QPC timestamp of sample frame 0 of the original [`AudioChunk`].
    base_time: Ticks,
    /// Interleaved samples (`total_frames * channels`).
    samples: Vec<f32>,
    /// Number of sample frames already consumed from `samples`.
    consumed_frames: usize,
}

impl PendingChunk {
    fn remaining_frames(&self, channels: usize) -> usize {
        (self.samples.len() / channels).saturating_sub(self.consumed_frames)
    }

    fn head_time(&self, sample_rate: u32) -> Ticks {
        self.base_time + frames_to_ticks(self.consumed_frames as u64, sample_rate)
    }
}

fn frames_to_ticks(frames: u64, sample_rate: u32) -> Ticks {
    let ticks = (u128::from(frames) * u128::from(Ticks::PER_SECOND as u64)) / u128::from(sample_rate);
    Ticks(ticks as i64)
}

/// Encodes interleaved `f32` [`AudioChunk`]s into AAC-LC [`Packet`]s using
/// FFmpeg's native `aac` encoder (1024 samples per frame, global header).
///
/// Priming packets (`pts < 0`) emitted due to the encoder's MDCT lookahead delay
/// are stripped so that output packet timestamps start at sample zero and line up
/// directly with video timestamps.
pub struct AacEncoder {
    ctx: *mut ffi::AVCodecContext,
    frame: *mut ffi::AVFrame,
    pkt: *mut ffi::AVPacket,
    sample_rate: u32,
    channels: u16,
    bitrate: u32,
    frame_size: usize,
    extradata: Bytes,
    pending: VecDeque<PendingChunk>,
    pending_frames: usize,
    /// Mapping from input `frame.pts` (in `1 / sample_rate` units) to QPC [`Ticks`].
    pts_times: VecDeque<(i64, Ticks)>,
    next_input_pts: i64,
    scratch_interleaved: Vec<f32>,
    flushed: bool,
}

// SAFETY: `AacEncoder` owns its `AVCodecContext`, `AVFrame`, and `AVPacket`
// exclusively and never shares them across threads without `&mut self` (or a `Mutex`).
unsafe impl Send for AacEncoder {}

impl Drop for AacEncoder {
    fn drop(&mut self) {
        // SAFETY: `pkt`, `frame`, and `ctx` were allocated by FFmpeg constructors
        // and owned exclusively by `self`; the `*_free` functions accept `&mut ptr`
        // and null them out safely even if already null.
        unsafe {
            ffi::av_packet_free(&raw mut self.pkt);
            ffi::av_frame_free(&raw mut self.frame);
            ffi::avcodec_free_context(&raw mut self.ctx);
        }
    }
}

impl std::fmt::Debug for AacEncoder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AacEncoder")
            .field("sample_rate", &self.sample_rate)
            .field("channels", &self.channels)
            .field("bitrate", &self.bitrate)
            .field("frame_size", &self.frame_size)
            .field("pending_frames", &self.pending_frames)
            .finish()
    }
}

impl AacEncoder {
    /// Opens FFmpeg's native `aac` (AAC-LC) encoder.
    ///
    /// If `bitrate` is `0`, [`DEFAULT_AAC_BITRATE`] (128 kbps) is used.
    pub fn new(sample_rate: u32, channels: u16, bitrate: u32) -> Result<Self, MediaError> {
        if sample_rate == 0 || sample_rate > i32::MAX as u32 {
            return Err(MediaError::InvalidConfig(format!(
                "invalid AAC sample_rate {sample_rate}"
            )));
        }
        if channels == 0 || channels > 8 {
            return Err(MediaError::InvalidConfig(format!(
                "invalid AAC channel count {channels} (expected 1..=8)"
            )));
        }
        let bitrate = if bitrate == 0 {
            DEFAULT_AAC_BITRATE
        } else {
            bitrate
        };

        // SAFETY: `"aac\0"` is a valid static C string; `avcodec_find_encoder_by_name`
        // reads global static codec tables and is thread-safe.
        let codec = unsafe { ffi::avcodec_find_encoder_by_name(c"aac".as_ptr()) };
        if codec.is_null() {
            return Err(MediaError::ComponentNotFound("encoder 'aac'"));
        }

        // SAFETY: `codec` was checked non-null above.
        let mut ctx = unsafe { ffi::avcodec_alloc_context3(codec) };
        if ctx.is_null() {
            return Err(MediaError::InvalidConfig(
                "avcodec_alloc_context3 returned null".into(),
            ));
        }

        // Allocate `frame` and `pkt` up front; clean up `ctx` on any error via a guard
        // by constructing `Self` before fallible steps where convenient.
        // SAFETY: `av_frame_alloc` and `av_packet_alloc` take no arguments and return
        // owned pointers or null on OOM.
        let mut frame = unsafe { ffi::av_frame_alloc() };
        // SAFETY: See above.
        let mut pkt = unsafe { ffi::av_packet_alloc() };
        if frame.is_null() || pkt.is_null() {
            // SAFETY: Freeing any non-null FFmpeg allocations before returning OOM error.
            unsafe {
                ffi::av_packet_free(&raw mut pkt);
                ffi::av_frame_free(&raw mut frame);
                ffi::avcodec_free_context(&raw mut ctx);
            }
            return Err(MediaError::InvalidConfig(
                "failed to allocate AVFrame or AVPacket".into(),
            ));
        }

        // Configure `AVCodecContext` for AAC-LC planar float with global header.
        // SAFETY: `ctx` is a valid, uniquely owned `AVCodecContext` prior to `avcodec_open2`.
        let open_ret = unsafe {
            (*ctx).sample_fmt = ffi::AV_SAMPLE_FMT_FLTP;
            (*ctx).sample_rate = sample_rate as i32;
            ffi::av_channel_layout_default(&raw mut (*ctx).ch_layout, i32::from(channels));
            (*ctx).bit_rate = i64::from(bitrate);
            (*ctx).profile = ffi::AV_PROFILE_AAC_LOW as i32;
            (*ctx).time_base = ffi::AVRational {
                num: 1,
                den: sample_rate as i32,
            };
            (*ctx).flags |= ffi::AV_CODEC_FLAG_GLOBAL_HEADER as i32;

            // Call `avcodec_open2` directly (avoids rsmpeg wrapper option double-free).
            ffi::avcodec_open2(ctx, codec, ptr::null_mut())
        };
        if open_ret < 0 {
            // SAFETY: Cleaning up owned allocations after failed `avcodec_open2`.
            unsafe {
                ffi::av_packet_free(&raw mut pkt);
                ffi::av_frame_free(&raw mut frame);
                ffi::avcodec_free_context(&raw mut ctx);
            }
            return Err(ffmpeg_err("avcodec_open2(aac)", open_ret));
        }

        // SAFETY: `ctx` was opened successfully; reading `frame_size` and `extradata`.
        let (frame_size, extradata) = unsafe {
            let fs = if (*ctx).frame_size > 0 {
                (*ctx).frame_size as usize
            } else {
                AAC_FRAME_SAMPLES
            };
            let extra = if !(*ctx).extradata.is_null() && (*ctx).extradata_size > 0 {
                let slice =
                    std::slice::from_raw_parts((*ctx).extradata, (*ctx).extradata_size as usize);
                Bytes::copy_from_slice(slice)
            } else {
                Bytes::new()
            };
            (fs, extra)
        };

        // Configure the reusable input `AVFrame` buffer once.
        // SAFETY: `frame` and `ctx` are valid and uniquely owned; `av_channel_layout_copy`
        // and `av_frame_get_buffer` allocate planar float buffers for `frame_size` samples.
        let buf_ret = unsafe {
            (*frame).nb_samples = frame_size as i32;
            (*frame).format = ffi::AV_SAMPLE_FMT_FLTP;
            (*frame).sample_rate = sample_rate as i32;
            let layout_ret =
                ffi::av_channel_layout_copy(&raw mut (*frame).ch_layout, &raw const (*ctx).ch_layout);
            if layout_ret < 0 {
                layout_ret
            } else {
                ffi::av_frame_get_buffer(frame, 0)
            }
        };
        if buf_ret < 0 {
            // SAFETY: Cleaning up owned allocations after failed buffer init.
            unsafe {
                ffi::av_packet_free(&raw mut pkt);
                ffi::av_frame_free(&raw mut frame);
                ffi::avcodec_free_context(&raw mut ctx);
            }
            return Err(ffmpeg_err("av_frame_get_buffer(aac)", buf_ret));
        }

        Ok(Self {
            ctx,
            frame,
            pkt,
            sample_rate,
            channels,
            bitrate,
            frame_size,
            extradata,
            pending: VecDeque::new(),
            pending_frames: 0,
            pts_times: VecDeque::new(),
            next_input_pts: 0,
            scratch_interleaved: Vec::with_capacity(frame_size * usize::from(channels)),
            flushed: false,
        })
    }

    /// Stream metadata (codec, sample rate, channels, `1/sample_rate` time base,
    /// `AudioSpecificConfig` extradata, and bitrate) for [`fn8_types::media::StreamInfo`].
    pub fn info(&self) -> AudioStreamInfo {
        AudioStreamInfo {
            codec: AudioCodec::AacLc,
            sample_rate: self.sample_rate,
            channels: self.channels,
            time_base: Rational::new(1, self.sample_rate as i32),
            extradata: self.extradata.clone(),
            bitrate: self.bitrate,
        }
    }

    /// Feeds one interleaved float [`AudioChunk`] into the encoder and returns any
    /// complete 1024-sample AAC-LC [`Packet`]s produced so far.
    pub fn encode(&mut self, chunk: &AudioChunk) -> Result<Vec<Packet>, MediaError> {
        if self.flushed {
            return Err(MediaError::InvalidConfig(
                "cannot call AacEncoder::encode after flush".into(),
            ));
        }
        if chunk.sample_rate != self.sample_rate {
            return Err(MediaError::InvalidConfig(format!(
                "chunk sample_rate {} does not match encoder sample_rate {}",
                chunk.sample_rate, self.sample_rate
            )));
        }
        if chunk.channels != self.channels {
            return Err(MediaError::InvalidConfig(format!(
                "chunk channels {} does not match encoder channels {}",
                chunk.channels, self.channels
            )));
        }
        let ch = usize::from(self.channels);
        if !chunk.samples.len().is_multiple_of(ch) {
            return Err(MediaError::InvalidConfig(format!(
                "chunk sample len {} is not a multiple of channels {}",
                chunk.samples.len(),
                ch
            )));
        }
        let frames = chunk.samples.len() / ch;
        if frames == 0 {
            return Ok(Vec::new());
        }

        self.pending.push_back(PendingChunk {
            base_time: chunk.time,
            samples: chunk.samples.clone(),
            consumed_frames: 0,
        });
        self.pending_frames += frames;

        let mut out = Vec::new();
        while self.pending_frames >= self.frame_size {
            let frame_time = self.pop_interleaved_frames(self.frame_size);
            self.send_scratch_frame(frame_time, &mut out)?;
        }
        Ok(out)
    }

    /// Pads any buffered partial tail frame to 1024 samples, drains the encoder's
    /// lookahead buffer, and returns the remaining AAC-LC [`Packet`]s.
    pub fn flush(&mut self) -> Result<Vec<Packet>, MediaError> {
        if self.flushed {
            return Ok(Vec::new());
        }
        self.flushed = true;

        if self.next_input_pts == 0 && self.pending_frames == 0 {
            return Ok(Vec::new());
        }

        let mut out = Vec::new();
        if self.pending_frames > 0 {
            let remaining = self.pending_frames;
            let frame_time = self.pop_interleaved_frames(remaining);
            let ch = usize::from(self.channels);
            self.scratch_interleaved.resize(self.frame_size * ch, 0.0);
            self.send_scratch_frame(frame_time, &mut out)?;
        }

        // Send NULL frame to enter draining mode.
        // SAFETY: `self.ctx` is an open `AVCodecContext`; passing NULL flushes delayed packets.
        let ret = unsafe { ffi::avcodec_send_frame(self.ctx, ptr::null()) };
        if ret < 0 && ret != ffi::AVERROR_EOF {
            return Err(ffmpeg_err("avcodec_send_frame(flush)", ret));
        }
        self.receive_packets(&mut out)?;
        Ok(out)
    }

    /// Pops `count` sample frames (`<= self.pending_frames`) into `self.scratch_interleaved`
    /// and returns the QPC [`Ticks`] of the first popped sample frame.
    fn pop_interleaved_frames(&mut self, count: usize) -> Ticks {
        let ch = usize::from(self.channels);
        let first_time = self
            .pending
            .front()
            .expect("pending non-empty when pending_frames > 0")
            .head_time(self.sample_rate);

        self.scratch_interleaved.clear();
        self.scratch_interleaved.reserve(count * ch);

        let mut needed = count;
        while needed > 0 {
            let front = self
                .pending
                .front_mut()
                .expect("pending queue matches pending_frames");
            let avail = front.remaining_frames(ch);
            let take = needed.min(avail);
            let start = front.consumed_frames * ch;
            let end = start + take * ch;
            self.scratch_interleaved
                .extend_from_slice(&front.samples[start..end]);
            front.consumed_frames += take;
            needed -= take;
            if front.remaining_frames(ch) == 0 {
                self.pending.pop_front();
            }
        }
        self.pending_frames -= count;
        first_time
    }

    /// Deinterleaves `self.scratch_interleaved` (`frame_size * channels` floats) into
    /// `self.frame`, submits it to `avcodec_send_frame`, and drains ready packets.
    fn send_scratch_frame(
        &mut self,
        frame_time: Ticks,
        out: &mut Vec<Packet>,
    ) -> Result<(), MediaError> {
        let ch = usize::from(self.channels);
        let n = self.frame_size;
        debug_assert_eq!(self.scratch_interleaved.len(), n * ch);

        let pts = self.next_input_pts;
        self.next_input_pts += n as i64;
        self.pts_times.push_back((pts, frame_time));

        // SAFETY: `self.frame` has allocated planar `AV_SAMPLE_FMT_FLTP` buffers for `n`
        // samples across `ch` channels. `av_frame_make_writable` ensures unique ownership
        // before writing into `extended_data` planes `0..ch`.
        let send_ret = unsafe {
            let writable_ret = ffi::av_frame_make_writable(self.frame);
            if writable_ret < 0 {
                return Err(ffmpeg_err("av_frame_make_writable(aac)", writable_ret));
            }
            (*self.frame).nb_samples = n as i32;
            (*self.frame).pts = pts;

            let planes = std::slice::from_raw_parts((*self.frame).extended_data, ch);
            for (c, &plane_ptr) in planes.iter().enumerate() {
                let plane = std::slice::from_raw_parts_mut(plane_ptr.cast::<f32>(), n);
                for (i, dst) in plane.iter_mut().enumerate() {
                    // Clamp non-finite samples to silence so NaN cannot poison MDCT state.
                    let sample = self.scratch_interleaved[i * ch + c];
                    *dst = if sample.is_finite() { sample } else { 0.0 };
                }
            }

            ffi::avcodec_send_frame(self.ctx, self.frame)
        };
        if send_ret < 0 {
            return Err(ffmpeg_err("avcodec_send_frame(aac)", send_ret));
        }

        self.receive_packets(out)
    }

    /// Drains all currently available `AVPacket`s from `self.ctx`.
    fn receive_packets(&mut self, out: &mut Vec<Packet>) -> Result<(), MediaError> {
        let eagain = ffi::AVERROR(ffi::EAGAIN);
        loop {
            // SAFETY: `self.ctx` and `self.pkt` are valid and owned exclusively by `self`.
            let ret = unsafe { ffi::avcodec_receive_packet(self.ctx, self.pkt) };
            if ret == eagain || ret == ffi::AVERROR_EOF {
                return Ok(());
            }
            if ret < 0 {
                return Err(ffmpeg_err("avcodec_receive_packet(aac)", ret));
            }

            // SAFETY: `avcodec_receive_packet` returned 0, populating `self.pkt`;
            // `av_packet_unref` releases the packet reference before the next iteration.
            let maybe_packet = unsafe {
                let pkt_pts = (*self.pkt).pts;
                let pkt_dts = (*self.pkt).dts;
                let data_slice = if (*self.pkt).data.is_null() || (*self.pkt).size <= 0 {
                    &[][..]
                } else {
                    std::slice::from_raw_parts((*self.pkt).data, (*self.pkt).size as usize)
                };
                let payload = Bytes::copy_from_slice(data_slice);
                ffi::av_packet_unref(self.pkt);

                if pkt_pts < 0 {
                    // Drop encoder-delay priming packet (`pts = -1024`) so packet `pts = 0`
                    // corresponds directly to the first input sample at `chunk.time`.
                    None
                } else {
                    let time = self.lookup_packet_time(pkt_pts);
                    Some(Packet {
                        stream: StreamKind::Audio,
                        data: payload,
                        pts: pkt_pts,
                        dts: if pkt_dts < 0 { pkt_pts } else { pkt_dts },
                        duration: self.frame_size as i64,
                        keyframe: true,
                        time,
                    })
                }
            };

            if let Some(packet) = maybe_packet {
                out.push(packet);
            }
        }
    }

    /// Resolves the QPC [`Ticks`] for an output packet with `pkt_pts >= 0`.
    fn lookup_packet_time(&mut self, pkt_pts: i64) -> Ticks {
        while let Some(&(front_pts, _)) = self.pts_times.front() {
            if front_pts < pkt_pts && self.pts_times.len() > 1 {
                self.pts_times.pop_front();
            } else {
                break;
            }
        }
        if let Some(&(front_pts, front_time)) = self.pts_times.front() {
            let delta = pkt_pts - front_pts;
            let result = if delta >= 0 {
                front_time + frames_to_ticks(delta as u64, self.sample_rate)
            } else {
                front_time - frames_to_ticks((-delta) as u64, self.sample_rate)
            };
            if front_pts == pkt_pts {
                self.pts_times.pop_front();
            }
            result
        } else {
            frames_to_ticks(pkt_pts.max(0) as u64, self.sample_rate)
        }
    }
}

/// Thread-safe [`AudioSink`] that encodes incoming [`AudioChunk`]s with an
/// [`AacEncoder`] and forwards each encoded [`Packet`] to a [`PacketSink`].
pub struct AacSink {
    info: AudioStreamInfo,
    encoder: Mutex<AacEncoder>,
    out: Arc<dyn PacketSink>,
}

impl std::fmt::Debug for AacSink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AacSink")
            .field("info", &self.info)
            .finish_non_exhaustive()
    }
}

impl AacSink {
    /// Wraps `encoder` and forwards encoded packets to `out`.
    pub fn new(encoder: AacEncoder, out: Arc<dyn PacketSink>) -> Self {
        let info = encoder.info();
        Self {
            info,
            encoder: Mutex::new(encoder),
            out,
        }
    }

    /// Returns the [`AudioStreamInfo`] of the underlying [`AacEncoder`].
    pub fn info(&self) -> AudioStreamInfo {
        self.info.clone()
    }

    /// Flushes the underlying [`AacEncoder`] and pushes any final packets to `out`.
    pub fn flush(&self) -> Result<(), MediaError> {
        let mut guard = self.encoder.lock().unwrap_or_else(|e| e.into_inner());
        let packets = guard.flush()?;
        drop(guard);
        for packet in packets {
            self.out.push(packet);
        }
        Ok(())
    }
}

impl AudioSink for AacSink {
    fn push(&self, chunk: AudioChunk) {
        let mut guard = self.encoder.lock().unwrap_or_else(|e| e.into_inner());
        match guard.encode(&chunk) {
            Ok(packets) => {
                drop(guard);
                for packet in packets {
                    self.out.push(packet);
                }
            }
            Err(err) => {
                tracing::error!(?err, "AAC encode failed in AacSink::push");
            }
        }
    }
}
