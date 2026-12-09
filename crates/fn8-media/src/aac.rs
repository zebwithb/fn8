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

/// Default AAC-LC target bitrate in bits per second ([`DEFAULT_AUDIO_BITRATE`]: 256 kbps).
pub const DEFAULT_AAC_BITRATE: u32 = DEFAULT_AUDIO_BITRATE;

/// AAC-LC frame size in samples per channel.
const AAC_FRAME_SAMPLES: usize = 1024;

/// Encodes interleaved `f32` [`AudioChunk`]s into AAC-LC [`Packet`]s with FFmpeg's
/// native `aac` encoder (1024 samples per packet, global header).
///
/// Timing: packet `pts` counts input samples, so the packet with `pts = P` decodes to
/// input samples `P..P + 1024`. Its `time` is the QPC time of input sample `P`, taken
/// from the [`AudioChunk::time`] of the chunk that holds sample `P`. The encoder delay
/// (1024 priming samples) gives one extra packet with `pts = -1024` before the first
/// input sample. The encoder drops that packet, so the first packet starts at the
/// first input sample and audio lines up with video on the QPC clock.
pub struct AacEncoder {
    ctx: *mut ffi::AVCodecContext,
    frame: *mut ffi::AVFrame,
    pkt: *mut ffi::AVPacket,
    sample_rate: u32,
    channels: u16,
    bitrate: u32,
    extradata: Bytes,
    /// Interleaved samples of an incomplete frame. Shorter than one frame between calls.
    carry: Vec<f32>,
    /// Sample index of the next sample that `encode` receives.
    next_sample: i64,
    /// Sample index of the next frame sent to FFmpeg (its `pts`).
    next_frame_pts: i64,
    /// `(sample index, QPC time)` of the first sample of each chunk that later packets may need.
    anchors: VecDeque<(i64, Ticks)>,
    flushed: bool,
}

// SAFETY: `AacEncoder` owns its `AVCodecContext`, `AVFrame` and `AVPacket` exclusively.
// FFmpeg encoder state has no thread affinity, and every use goes through `&mut self`.
unsafe impl Send for AacEncoder {}

impl Drop for AacEncoder {
    fn drop(&mut self) {
        // SAFETY: The pointers are null or were allocated by FFmpeg and are owned by
        // `self`. The `*_free` functions accept null and set the pointer to null.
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
            .field("next_sample", &self.next_sample)
            .finish_non_exhaustive()
    }
}

impl AacEncoder {
    /// Opens FFmpeg's native `aac` (AAC-LC) encoder for interleaved float input, with its
    /// default `twoloop` coder (best quality, for the live stream).
    ///
    /// A `bitrate` of `0` selects [`DEFAULT_AAC_BITRATE`].
    pub fn new(sample_rate: u32, channels: u16, bitrate: u32) -> Result<Self, MediaError> {
        Self::open(sample_rate, channels, bitrate, c"twoloop", &[])
    }

    /// Like [`AacEncoder::new`], but with the `fast` coder: about half the CPU time. The save
    /// path uses it to re-encode a whole clip within the save-time limit (PLAN section 7).
    pub fn new_fast(sample_rate: u32, channels: u16, bitrate: u32) -> Result<Self, MediaError> {
        Self::open(sample_rate, channels, bitrate, c"fast", &[])
    }

    /// The encoder of the new mix of `Balance` at a save (WP-A8): the `fast` coder with
    /// intensity stereo off (`aac_is` 0) and each other switch at its default. Intensity
    /// stereo of the `fast` coder costs the most on a loud mix: the integrator measured a
    /// waveform SNR of 48.0 / 34.5 / 34.5 dB for 3 sounds at 256 kbps with this encoder,
    /// against 34.5 / 26.0 / 26.4 dB with [`AacEncoder::new_fast`] and 46.3 / 29.8 / 34.3 dB
    /// with `twoloop`, in 341 to 354 ms for 29 s of sound
    /// (`docs/research/clip-sound-balance.md` section 11, point 2.4).
    pub fn new_mix(sample_rate: u32, channels: u16, bitrate: u32) -> Result<Self, MediaError> {
        Self::open(
            sample_rate,
            channels,
            bitrate,
            c"fast",
            &[(c"aac_is", c"0")],
        )
    }

    /// The encoder of the separate tracks (WP-A4), which runs on the save thread after the
    /// save line: the `fast` coder without PNS, TNS, intensity stereo and mid/side stereo, for
    /// the shortest CPU burst (about 6 ms of CPU for each second of 96 kbps stereo sound).
    pub fn new_track(sample_rate: u32, channels: u16, bitrate: u32) -> Result<Self, MediaError> {
        Self::open(
            sample_rate,
            channels,
            bitrate,
            c"fast",
            &[
                (c"aac_pns", c"0"),
                (c"aac_tns", c"0"),
                (c"aac_is", c"0"),
                (c"aac_ms", c"0"),
            ],
        )
    }

    fn open(
        sample_rate: u32,
        channels: u16,
        bitrate: u32,
        coder: &std::ffi::CStr,
        options: &[(&std::ffi::CStr, &std::ffi::CStr)],
    ) -> Result<Self, MediaError> {
        if sample_rate == 0 || sample_rate > i32::MAX as u32 {
            return Err(MediaError::InvalidConfig(format!(
                "invalid AAC sample rate {sample_rate}"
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

        // SAFETY: `c"aac"` is a valid C string. The lookup reads static codec tables.
        let codec = unsafe { ffi::avcodec_find_encoder_by_name(c"aac".as_ptr()) };
        if codec.is_null() {
            return Err(MediaError::ComponentNotFound("encoder 'aac'"));
        }

        // From here on, `Drop` frees whatever was allocated when a step fails.
        let mut enc = AacEncoder {
            // SAFETY: `codec` is non-null. The call returns an owned context or null.
            ctx: unsafe { ffi::avcodec_alloc_context3(codec) },
            // SAFETY: Returns an owned frame or null.
            frame: unsafe { ffi::av_frame_alloc() },
            // SAFETY: Returns an owned packet or null.
            pkt: unsafe { ffi::av_packet_alloc() },
            sample_rate,
            channels,
            bitrate,
            extradata: Bytes::new(),
            carry: Vec::with_capacity(AAC_FRAME_SAMPLES * usize::from(channels)),
            next_sample: 0,
            next_frame_pts: 0,
            anchors: VecDeque::new(),
            flushed: false,
        };
        if enc.ctx.is_null() || enc.frame.is_null() || enc.pkt.is_null() {
            return Err(MediaError::InvalidConfig(
                "FFmpeg allocation for the AAC encoder failed".into(),
            ));
        }

        // SAFETY: `enc.ctx` is a valid, unopened context owned by `enc`. Its `priv_data` is the
        // AAC encoder's private context, allocated by `avcodec_alloc_context3(codec)`.
        let open_ret = unsafe {
            let ctx = enc.ctx;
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
            let mut opt_ret =
                ffi::av_opt_set((*ctx).priv_data, c"aac_coder".as_ptr(), coder.as_ptr(), 0);
            for (key, value) in options {
                if opt_ret >= 0 {
                    opt_ret = ffi::av_opt_set((*ctx).priv_data, key.as_ptr(), value.as_ptr(), 0);
                }
            }
            if opt_ret < 0 {
                opt_ret
            } else {
                ffi::avcodec_open2(ctx, codec, ptr::null_mut())
            }
        };
        if open_ret < 0 {
            return Err(ffmpeg_err("avcodec_open2(aac)", open_ret));
        }

        // SAFETY: `enc.ctx` is open. `extradata` holds `extradata_size` bytes when non-null.
        let frame_size = unsafe {
            let ctx = enc.ctx;
            if !(*ctx).extradata.is_null() && (*ctx).extradata_size > 0 {
                enc.extradata = Bytes::copy_from_slice(std::slice::from_raw_parts(
                    (*ctx).extradata,
                    (*ctx).extradata_size as usize,
                ));
            }
            (*ctx).frame_size
        };
        if frame_size != AAC_FRAME_SAMPLES as i32 {
            return Err(MediaError::InvalidConfig(format!(
                "AAC encoder frame size is {frame_size}, expected {AAC_FRAME_SAMPLES}"
            )));
        }

        // SAFETY: `enc.frame` and `enc.ctx` are valid. The calls set up planar float
        // buffers for one frame of `AAC_FRAME_SAMPLES` samples.
        let buf_ret = unsafe {
            let frame = enc.frame;
            (*frame).nb_samples = AAC_FRAME_SAMPLES as i32;
            (*frame).format = ffi::AV_SAMPLE_FMT_FLTP;
            (*frame).sample_rate = sample_rate as i32;
            let layout_ret = ffi::av_channel_layout_copy(
                &raw mut (*frame).ch_layout,
                &raw const (*enc.ctx).ch_layout,
            );
            if layout_ret < 0 {
                layout_ret
            } else {
                ffi::av_frame_get_buffer(frame, 0)
            }
        };
        if buf_ret < 0 {
            return Err(ffmpeg_err("av_frame_get_buffer(aac)", buf_ret));
        }

        Ok(enc)
    }

    /// Stream facts for [`fn8_types::media::StreamInfo`]: AAC-LC, the sample rate, the
    /// channels, time base `1/sample_rate`, the AudioSpecificConfig and the bitrate.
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

    /// Adds one chunk of interleaved float samples and returns the packets that are
    /// complete. Samples of an incomplete frame stay in the encoder until the next call.
    pub fn encode(&mut self, chunk: &AudioChunk) -> Result<Vec<Packet>, MediaError> {
        if self.flushed {
            return Err(MediaError::InvalidConfig(
                "AacEncoder::encode called after flush".into(),
            ));
        }
        if chunk.sample_rate != self.sample_rate || chunk.channels != self.channels {
            return Err(MediaError::InvalidConfig(format!(
                "chunk format {} Hz, {} ch does not match encoder {} Hz, {} ch",
                chunk.sample_rate, chunk.channels, self.sample_rate, self.channels
            )));
        }
        let ch = usize::from(self.channels);
        if !chunk.samples.len().is_multiple_of(ch) {
            return Err(MediaError::InvalidConfig(format!(
                "chunk has {} samples, not a multiple of {ch} channels",
                chunk.samples.len()
            )));
        }
        let mut out = Vec::new();
        if chunk.samples.is_empty() {
            return Ok(out);
        }

        self.anchors.push_back((self.next_sample, chunk.time));
        self.next_sample += (chunk.samples.len() / ch) as i64;

        let frame_len = AAC_FRAME_SAMPLES * ch;
        let mut src = chunk.samples.as_slice();
        if !self.carry.is_empty() {
            let take = (frame_len - self.carry.len()).min(src.len());
            self.carry.extend_from_slice(&src[..take]);
            src = &src[take..];
            if self.carry.len() < frame_len {
                return Ok(out);
            }
            let carry = std::mem::take(&mut self.carry);
            let sent = self.send_frame(&carry, &mut out);
            self.carry = carry;
            self.carry.clear();
            sent?;
        }
        let mut frames = src.chunks_exact(frame_len);
        for frame in frames.by_ref() {
            self.send_frame(frame, &mut out)?;
        }
        self.carry.extend_from_slice(frames.remainder());
        Ok(out)
    }

    /// Pads the incomplete frame with silence, drains the encoder and returns the last
    /// packets. Later calls to `flush` return no packets, and `encode` returns an error.
    pub fn flush(&mut self) -> Result<Vec<Packet>, MediaError> {
        let mut out = Vec::new();
        if self.flushed {
            return Ok(out);
        }
        self.flushed = true;

        if !self.carry.is_empty() {
            let mut carry = std::mem::take(&mut self.carry);
            carry.resize(AAC_FRAME_SAMPLES * usize::from(self.channels), 0.0);
            self.send_frame(&carry, &mut out)?;
        }
        if self.next_frame_pts == 0 {
            return Ok(out);
        }

        // SAFETY: `self.ctx` is an open encoder. A null frame starts draining.
        let ret = unsafe { ffi::avcodec_send_frame(self.ctx, ptr::null()) };
        if ret < 0 {
            return Err(ffmpeg_err("avcodec_send_frame(aac, flush)", ret));
        }
        self.receive_packets(&mut out)?;
        Ok(out)
    }

    /// Sends one full frame (`AAC_FRAME_SAMPLES * channels` interleaved samples) and
    /// collects the packets that the encoder returns.
    fn send_frame(&mut self, interleaved: &[f32], out: &mut Vec<Packet>) -> Result<(), MediaError> {
        let ch = usize::from(self.channels);
        debug_assert_eq!(interleaved.len(), AAC_FRAME_SAMPLES * ch);

        // SAFETY: `self.frame` has `ch` planar float buffers of `AAC_FRAME_SAMPLES`
        // samples (set up in `new`). `av_frame_make_writable` makes them unshared
        // before the writes.
        let ret = unsafe {
            let writable = ffi::av_frame_make_writable(self.frame);
            if writable < 0 {
                return Err(ffmpeg_err("av_frame_make_writable(aac)", writable));
            }
            (*self.frame).pts = self.next_frame_pts;
            let planes = std::slice::from_raw_parts((*self.frame).extended_data, ch);
            if ch == 2 {
                let l_plane =
                    std::slice::from_raw_parts_mut(planes[0].cast::<f32>(), AAC_FRAME_SAMPLES);
                let r_plane =
                    std::slice::from_raw_parts_mut(planes[1].cast::<f32>(), AAC_FRAME_SAMPLES);
                let (pairs, _) = interleaved.as_chunks::<2>();
                for ((dl, dr), &[sl, sr]) in
                    l_plane.iter_mut().zip(r_plane.iter_mut()).zip(pairs.iter())
                {
                    *dl = if sl.is_finite() { sl } else { 0.0 };
                    *dr = if sr.is_finite() { sr } else { 0.0 };
                }
            } else {
                for (c, &plane) in planes.iter().enumerate() {
                    let plane =
                        std::slice::from_raw_parts_mut(plane.cast::<f32>(), AAC_FRAME_SAMPLES);
                    let mut i = 0;
                    while i < AAC_FRAME_SAMPLES {
                        let sample = interleaved[i * ch + c];
                        // A NaN or infinity would corrupt the encoder state. Use silence.
                        plane[i] = if sample.is_finite() { sample } else { 0.0 };
                        i += 1;
                    }
                }
            }
            ffi::avcodec_send_frame(self.ctx, self.frame)
        };
        if ret < 0 {
            return Err(ffmpeg_err("avcodec_send_frame(aac)", ret));
        }
        self.next_frame_pts += AAC_FRAME_SAMPLES as i64;
        self.receive_packets(out)
    }

    /// Moves every packet that the encoder has ready into `out`.
    fn receive_packets(&mut self, out: &mut Vec<Packet>) -> Result<(), MediaError> {
        let eagain = ffi::AVERROR(ffi::EAGAIN);
        loop {
            // SAFETY: `self.ctx` and `self.pkt` are valid and owned by `self`.
            let ret = unsafe { ffi::avcodec_receive_packet(self.ctx, self.pkt) };
            if ret == eagain || ret == ffi::AVERROR_EOF {
                return Ok(());
            }
            if ret < 0 {
                return Err(ffmpeg_err("avcodec_receive_packet(aac)", ret));
            }
            // SAFETY: The call above returned 0, so `self.pkt` holds `size` bytes at
            // `data`. `av_packet_unref` releases them after the copy.
            let (pts, data) = unsafe {
                let p = self.pkt;
                let data = if (*p).data.is_null() || (*p).size <= 0 {
                    Bytes::new()
                } else {
                    Bytes::copy_from_slice(std::slice::from_raw_parts(
                        (*p).data,
                        (*p).size as usize,
                    ))
                };
                let pts = (*p).pts;
                ffi::av_packet_unref(p);
                (pts, data)
            };
            // `pts < 0` is the priming packet of the encoder delay. See the type docs.
            if pts < 0 {
                continue;
            }
            out.push(Packet {
                stream: StreamKind::Audio,
                data,
                pts,
                dts: pts,
                duration: AAC_FRAME_SAMPLES as i64,
                keyframe: true,
                time: self.sample_time(pts),
            });
        }
    }

    /// QPC time of input sample `index`. Calls must use increasing indexes.
    fn sample_time(&mut self, index: i64) -> Ticks {
        while self.anchors.len() > 1 && self.anchors[1].0 <= index {
            self.anchors.pop_front();
        }
        let (start, time) = *self
            .anchors
            .front()
            .expect("every encoded sample came from a chunk with an anchor");
        let offset = i128::from(index - start) * i128::from(Ticks::PER_SECOND)
            / i128::from(self.sample_rate);
        time + Ticks(offset as i64)
    }
}

/// [`AudioSink`] that encodes each [`AudioChunk`] with an [`AacEncoder`] and pushes the
/// packets to a [`PacketSink`] (the ring buffer).
pub struct AacSink {
    encoder: Mutex<AacEncoder>,
    out: Arc<dyn PacketSink>,
}

impl std::fmt::Debug for AacSink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AacSink")
            .field("encoder", &self.encoder)
            .finish_non_exhaustive()
    }
}

impl AacSink {
    /// Wraps `encoder`. Encoded packets go to `out`.
    pub fn new(encoder: AacEncoder, out: Arc<dyn PacketSink>) -> Self {
        AacSink {
            encoder: Mutex::new(encoder),
            out,
        }
    }

    /// Flushes the encoder and pushes the last packets to `out`.
    pub fn flush(&self) -> Result<(), MediaError> {
        let packets = self
            .encoder
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .flush()?;
        for packet in packets {
            self.out.push(packet);
        }
        Ok(())
    }
}

impl AudioSink for AacSink {
    fn push(&self, chunk: AudioChunk) {
        let result = self
            .encoder
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .encode(&chunk);
        match result {
            Ok(packets) => {
                for packet in packets {
                    self.out.push(packet);
                }
            }
            Err(err) => tracing::error!(%err, "AAC encode failed"),
        }
    }
}
