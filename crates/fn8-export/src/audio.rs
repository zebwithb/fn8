//! The audio track of an export: the first audio track of the source, cut to the kept ranges.
//! Copied when every cut falls on an AAC frame border, else decoded and encoded again.

use std::ptr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use bytes::Bytes;
use fn8_media::AacEncoder;
use fn8_types::Ticks;
use fn8_types::media::{AudioChunk, AudioCodec, AudioStreamInfo, Packet, Rational, StreamKind};
use rsmpeg::ffi;

use crate::ExportError;
use crate::av::{AvPacket, CodecContext, Frame, Input, check, ffmpeg_error, open_codec, q2d};
use crate::probe::{AudioTrack, Source};

/// Samples of input that the AAC encoder receives per call.
const ENCODE_CHUNK_FRAMES: usize = 48_000;

/// The audio of an export.
pub(crate) struct AudioOut {
    pub(crate) info: AudioStreamInfo,
    pub(crate) packets: Vec<Arc<Packet>>,
    /// True if the packets are copies of the source packets.
    pub(crate) copied: bool,
}

/// One packet of the source audio track.
struct RawPacket {
    /// Start in samples from video time zero.
    position: i64,
    /// Length in samples.
    samples: i64,
    pts: i64,
    duration: i64,
    data: Bytes,
}

/// Audio encoder speed. A keyframe copy must be instant, so it uses the `fast` coder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Coder {
    Quality,
    Fast,
}

/// The audio for the source ranges `ranges` (seconds from video time zero, in order).
/// The ranges are joined without gaps. `None` if the source has no audio track.
pub(crate) fn build(
    source: &Source,
    ranges: &[(f64, f64)],
    coder: Coder,
    cancel: &AtomicBool,
) -> Result<Option<AudioOut>, ExportError> {
    let Some(track) = source.audio.as_ref() else {
        return Ok(None);
    };
    let sr = f64::from(track.sample_rate);
    let zero_seconds = source.video_zero as f64 * q2d(source.video_time_base);
    let zero_samples = (zero_seconds * sr).round() as i64;
    let input = Input::open(&source.path)?;
    input.keep_only(&[track.index]);
    let packets = read_packets(&input, track, zero_samples, cancel)?;
    let sample_ranges: Vec<(i64, i64)> = ranges
        .iter()
        .map(|&(start, end)| ((start * sr).round() as i64, (end * sr).round() as i64))
        .collect();

    if track.aac_lc && on_frame_borders(&packets, &sample_ranges) {
        return Ok(Some(copy_packets(track, &packets, &sample_ranges)));
    }
    let samples = decode_ranges(&input, track, &packets, &sample_ranges, cancel)?;
    encode(track, &samples, coder, cancel).map(Some)
}

fn read_packets(
    input: &Input,
    track: &AudioTrack,
    zero_samples: i64,
    cancel: &AtomicBool,
) -> Result<Vec<RawPacket>, ExportError> {
    let packet = AvPacket::new()?;
    let tb = q2d(track.time_base);
    let sr = f64::from(track.sample_rate);
    let mut packets = Vec::new();
    loop {
        if packets.len() % 256 == 0 && cancel.load(Ordering::Relaxed) {
            return Err(ExportError::Cancelled);
        }
        // SAFETY: `input.ctx` is open and `packet.0` is a valid, empty packet.
        let ret = unsafe { ffi::av_read_frame(input.ctx, packet.0) };
        if ret == ffi::AVERROR_EOF {
            break;
        }
        check("av_read_frame", ret)?;
        // SAFETY: `av_read_frame` filled the packet; it is unreferenced after the copy.
        unsafe {
            let p = packet.0;
            if (*p).stream_index as usize == track.index && (*p).size > 0 {
                let pts = if (*p).pts != ffi::AV_NOPTS_VALUE {
                    (*p).pts
                } else {
                    (*p).dts
                };
                let samples = if (*p).duration > 0 {
                    ((*p).duration as f64 * tb * sr).round() as i64
                } else {
                    1024
                };
                packets.push(RawPacket {
                    position: (pts as f64 * tb * sr).round() as i64 - zero_samples,
                    samples,
                    pts,
                    duration: (*p).duration,
                    data: Bytes::copy_from_slice(std::slice::from_raw_parts(
                        (*p).data,
                        (*p).size as usize,
                    )),
                });
            }
            ffi::av_packet_unref(p);
        }
    }
    Ok(packets)
}

/// True if each range start, and each range end before the last range, is the start of a
/// packet (or lies outside the audio track). Then a copy keeps whole frames at every join.
fn on_frame_borders(packets: &[RawPacket], ranges: &[(i64, i64)]) -> bool {
    let (Some(first), Some(last)) = (packets.first(), packets.last()) else {
        return true;
    };
    let track_end = last.position + last.samples;
    let is_border = |sample: i64| {
        sample <= first.position
            || sample >= track_end
            || packets
                .binary_search_by_key(&sample, |p| p.position)
                .is_ok()
    };
    ranges
        .iter()
        .enumerate()
        .all(|(i, &(start, end))| is_border(start) && (i + 1 == ranges.len() || is_border(end)))
}

fn stream_info(track: &AudioTrack, extradata: Bytes, bitrate: u32) -> AudioStreamInfo {
    AudioStreamInfo {
        codec: AudioCodec::AacLc,
        sample_rate: track.sample_rate,
        channels: track.channels,
        time_base: Rational::new(1, track.sample_rate as i32),
        extradata,
        bitrate,
    }
}

fn copy_packets(track: &AudioTrack, packets: &[RawPacket], ranges: &[(i64, i64)]) -> AudioOut {
    let sr = i64::from(track.sample_rate);
    let mut out = Vec::new();
    let mut offset = 0i64;
    for &(start, end) in ranges {
        let from = packets.partition_point(|p| p.position < start);
        for p in packets[from..].iter().take_while(|p| p.position < end) {
            let position = p.position - start + offset;
            out.push(Arc::new(Packet {
                stream: StreamKind::Audio,
                data: p.data.clone(),
                pts: position,
                dts: position,
                duration: p.samples,
                keyframe: true,
                time: Ticks(position * Ticks::PER_SECOND / sr),
            }));
        }
        offset += end - start;
    }
    AudioOut {
        info: stream_info(track, track.extradata.clone(), track.bitrate),
        packets: out,
        copied: true,
    }
}

/// Decodes the packets and returns the interleaved float samples of the ranges, joined.
/// Samples that the track does not have are silence.
fn decode_ranges(
    input: &Input,
    track: &AudioTrack,
    packets: &[RawPacket],
    ranges: &[(i64, i64)],
    cancel: &AtomicBool,
) -> Result<Vec<f32>, ExportError> {
    let channels = usize::from(track.channels);
    let total: i64 = ranges.iter().map(|&(s, e)| e - s).sum();
    let mut out = vec![0f32; total.max(0) as usize * channels];
    let mut offsets = Vec::with_capacity(ranges.len());
    let mut offset = 0i64;
    for &(start, end) in ranges {
        offsets.push(offset);
        offset += end - start;
    }

    // SAFETY: the stream belongs to the open `input`; its parameters stay valid with it.
    let par = unsafe { (*input.stream(track.index)).codecpar };
    // SAFETY: `par` is valid; the lookup reads static codec tables.
    let decoder = unsafe { ffi::avcodec_find_decoder((*par).codec_id) };
    if decoder.is_null() {
        return Err(ExportError::ComponentNotFound(
            "audio decoder of the source",
        ));
    }
    let ctx = CodecContext::new(decoder)?;
    // SAFETY: `ctx.0` is a new context for `decoder`; `par` is valid.
    unsafe {
        check(
            "avcodec_parameters_to_context",
            ffi::avcodec_parameters_to_context(ctx.0, par),
        )?;
        (*ctx.0).pkt_timebase = track.time_base;
        open_codec(ctx.0, decoder, &[])?;
    }
    let packet = AvPacket::new()?;
    let frame = Frame::new()?;
    let sr = f64::from(track.sample_rate);
    let tb = q2d(track.time_base);
    // Sample position of the first packet: frames without a timestamp follow the last frame.
    let mut next_position = packets.first().map_or(0, |p| p.position);
    let zero_offset = packets
        .first()
        .map_or(0, |p| p.position - (p.pts as f64 * tb * sr).round() as i64);

    let mut place = |frame: &Frame, next_position: &mut i64| -> Result<(), ExportError> {
        // SAFETY: `frame.0` holds a decoded audio frame with `nb_samples` samples per
        // channel in `data` (planar: one plane per channel; packed: one plane).
        unsafe {
            let f = frame.0;
            let n = (*f).nb_samples.max(0) as i64;
            let ts = (*f).best_effort_timestamp;
            let position = if ts != ffi::AV_NOPTS_VALUE {
                (ts as f64 * tb * sr).round() as i64 + zero_offset
            } else {
                *next_position
            };
            *next_position = position + n;
            let frame_channels = ((*f).ch_layout.nb_channels.max(0) as usize).min(channels);
            let planar = match (*f).format {
                ffi::AV_SAMPLE_FMT_FLTP => true,
                ffi::AV_SAMPLE_FMT_FLT => false,
                _ => {
                    return Err(ExportError::UnsupportedSource {
                        path: input.path.clone(),
                        reason: "the audio decoder gives no float samples".into(),
                    });
                }
            };
            let stride = (*f).ch_layout.nb_channels.max(1) as usize;
            for (r, &(start, end)) in ranges.iter().enumerate() {
                let from = position.max(start);
                let to = (position + n).min(end);
                for s in from..to {
                    let src = (s - position) as usize;
                    let dst = (offsets[r] + s - start) as usize * channels;
                    for c in 0..frame_channels {
                        let value = if planar {
                            *((*f).data[c] as *const f32).add(src)
                        } else {
                            *((*f).data[0] as *const f32).add(src * stride + c)
                        };
                        out[dst + c] = value;
                    }
                }
            }
        }
        Ok(())
    };

    let mut receive = |next_position: &mut i64| -> Result<(), ExportError> {
        loop {
            // SAFETY: `ctx.0` is an open decoder and `frame.0` a valid frame.
            let ret = unsafe { ffi::avcodec_receive_frame(ctx.0, frame.0) };
            if ret == ffi::AVERROR(ffi::EAGAIN) || ret == ffi::AVERROR_EOF {
                return Ok(());
            }
            check("avcodec_receive_frame", ret)?;
            place(&frame, next_position)?;
            // SAFETY: the frame was used; unreference it for the next call.
            unsafe { ffi::av_frame_unref(frame.0) };
        }
    };

    for (i, raw) in packets.iter().enumerate() {
        if i % 256 == 0 && cancel.load(Ordering::Relaxed) {
            return Err(ExportError::Cancelled);
        }
        // SAFETY: `packet.0` is a valid packet; `av_new_packet` gives it `size` bytes with
        // padding, which the copy fills.
        unsafe {
            check(
                "av_new_packet",
                ffi::av_new_packet(packet.0, raw.data.len() as i32),
            )?;
            ptr::copy_nonoverlapping(raw.data.as_ptr(), (*packet.0).data, raw.data.len());
            (*packet.0).pts = raw.pts;
            (*packet.0).dts = raw.pts;
            (*packet.0).duration = raw.duration;
        }
        // SAFETY: open decoder and filled packet; the decoder takes its own reference.
        let ret = unsafe { ffi::avcodec_send_packet(ctx.0, packet.0) };
        // SAFETY: the packet is no longer needed.
        unsafe { ffi::av_packet_unref(packet.0) };
        if ret < 0 && ret != ffi::AVERROR_INVALIDDATA {
            return Err(ffmpeg_error("avcodec_send_packet", ret));
        }
        receive(&mut next_position)?;
    }
    // SAFETY: a null packet starts the drain.
    let ret = unsafe { ffi::avcodec_send_packet(ctx.0, ptr::null()) };
    if ret < 0 && ret != ffi::AVERROR_EOF {
        return Err(ffmpeg_error("avcodec_send_packet", ret));
    }
    receive(&mut next_position)?;
    Ok(out)
}

fn encode(
    track: &AudioTrack,
    samples: &[f32],
    coder: Coder,
    cancel: &AtomicBool,
) -> Result<AudioOut, ExportError> {
    let bitrate = track.bitrate;
    let mut encoder = match coder {
        Coder::Quality => AacEncoder::new(track.sample_rate, track.channels, bitrate)?,
        Coder::Fast => AacEncoder::new_fast(track.sample_rate, track.channels, bitrate)?,
    };
    let channels = usize::from(track.channels);
    let sr = i64::from(track.sample_rate);
    let mut packets = Vec::new();
    for (i, chunk) in samples.chunks(ENCODE_CHUNK_FRAMES * channels).enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err(ExportError::Cancelled);
        }
        let first = (i * ENCODE_CHUNK_FRAMES) as i64;
        let chunk = AudioChunk {
            time: Ticks(first * Ticks::PER_SECOND / sr),
            sample_rate: track.sample_rate,
            channels: track.channels,
            samples: chunk.to_vec(),
        };
        packets.extend(encoder.encode(&chunk)?.into_iter().map(Arc::new));
    }
    packets.extend(encoder.flush()?.into_iter().map(Arc::new));
    Ok(AudioOut {
        info: encoder.info(),
        packets,
        copied: false,
    })
}
