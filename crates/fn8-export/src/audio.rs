//! The audio track of an export.
//!
//! Without level or speed edits: the first audio track of the source, cut to the kept ranges,
//! copied when every cut falls on an AAC frame border, else decoded and encoded again.
//!
//! With edits: the sound of each kept range (the track mix of the tracks file, or the clip
//! sound with its `Mix` lane), then `atempo` for a range with a speed (the pitch stays) and
//! the exact length of the range in the export, then a limiter at -1 dBFS, then AAC.

use std::path::Path;
use std::ptr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use bytes::Bytes;
use fn8_media::{AacEncoder, LIMIT_CEILING, decode_track, limit, read_tracks};
use fn8_types::Ticks;
use fn8_types::edit::{ClipEdits, Speed};
use fn8_types::media::{AudioChunk, AudioCodec, AudioStreamInfo, Packet, Rational, StreamKind};
use fn8_types::tracks::{LEVEL_FLOOR_DB, tracks_path};
use rsmpeg::ffi;

use crate::ExportError;
use crate::av::{AvPacket, CodecContext, Frame, Input, check, ffmpeg_error, open_codec, q2d};
use crate::graph::Graph;
use crate::probe::{AudioTrack, Source, probe};
use crate::timeline::Span;

/// Samples of input that the AAC encoder receives per call.
const ENCODE_CHUNK_FRAMES: usize = 48_000;
/// Samples per channel of each frame into `atempo`.
const TEMPO_CHUNK_FRAMES: usize = 4096;
/// Encodes after the first one when the decoded AAC peak is above the ceiling.
const LIMIT_ATTEMPTS: u32 = 2;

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

/// True if `edits` keep the sound as recorded: every kept range at 1x, no gain and no mute.
/// Then the export can copy the AAC packets of the clip.
pub(crate) fn sound_unchanged(edits: &ClipEdits) -> bool {
    edits
        .kept_segments()
        .iter()
        .all(|s| s.speed == Speed::Normal)
        && levels_unchanged(edits)
}

fn levels_unchanged(edits: &ClipEdits) -> bool {
    edits.mix_gain_db == 0
        && !edits.mix_muted
        && edits.tracks.iter().all(|t| t.gain_db == 0 && !t.muted)
}

/// The source ranges of `ranges` (seconds from video time zero) in samples at `sr`.
fn sample_ranges(ranges: &[(f64, f64)], sr: u32) -> Vec<(i64, i64)> {
    let sr = f64::from(sr);
    ranges
        .iter()
        .map(|&(start, end)| ((start * sr).round() as i64, (end * sr).round() as i64))
        .collect()
}

/// The waveform of the mixed audio track inside `path` in `columns` equal parts of the clip
/// length (from video time zero), for the `Mix` lane of an older clip without a tracks file.
/// Each entry is `(peak_db, rms_db)`, in dB below full level and not below [`LEVEL_FLOOR_DB`].
pub fn mix_levels(path: &Path, columns: usize) -> Result<Vec<(f32, f32)>, ExportError> {
    if columns == 0 {
        return Ok(Vec::new());
    }
    let source = probe(path)?;
    let cancel = AtomicBool::new(false);
    let Some((track, input, packets)) = open_clip_audio(&source, &cancel)? else {
        return Ok(vec![(LEVEL_FLOOR_DB, LEVEL_FLOOR_DB); columns]);
    };
    let span_frames = ms_to_samples(u64::from(source.info.duration_ms), track.sample_rate).max(1);
    let samples = decode_ranges(&input, track, &packets, &[(0, span_frames)], &cancel)?;
    Ok(levels_from_samples(
        &samples,
        usize::from(track.channels.max(1)),
        span_frames as usize,
        columns,
    ))
}

fn levels_from_samples(
    samples: &[f32],
    channels: usize,
    span_frames: usize,
    columns: usize,
) -> Vec<(f32, f32)> {
    let span = span_frames.max(1) as u128;
    let mut peak = vec![0f32; columns];
    let mut sum_sq = vec![0f64; columns];
    let mut count = vec![0u64; columns];
    for (frame_idx, frame) in samples.chunks_exact(channels).enumerate() {
        let column =
            ((frame_idx as u128 * columns as u128) / span).min(columns as u128 - 1) as usize;
        for &s in frame {
            let a = s.abs();
            if a > peak[column] {
                peak[column] = a;
            }
            sum_sq[column] += f64::from(s) * f64::from(s);
        }
        count[column] += channels as u64;
    }
    let to_db = |linear: f64| {
        if linear > 0.0 {
            ((20.0 * linear.log10()) as f32).max(LEVEL_FLOOR_DB)
        } else {
            LEVEL_FLOOR_DB
        }
    };
    (0..columns)
        .map(|c| {
            let rms = if count[c] == 0 {
                0.0
            } else {
                (sum_sq[c] / count[c] as f64).sqrt()
            };
            (to_db(f64::from(peak[c])), to_db(rms))
        })
        .collect()
}

/// The first audio track of a source, its open input and its packets.
type ClipAudio<'a> = (&'a AudioTrack, Input, Vec<RawPacket>);

/// The source track, its open input and its packets, for the sample ranges.
fn open_clip_audio<'a>(
    source: &'a Source,
    cancel: &AtomicBool,
) -> Result<Option<ClipAudio<'a>>, ExportError> {
    let Some(track) = source.audio.as_ref() else {
        return Ok(None);
    };
    let sr = f64::from(track.sample_rate);
    let zero_seconds = source.video_zero as f64 * q2d(source.video_time_base);
    let zero_samples = (zero_seconds * sr).round() as i64;
    let input = Input::open(&source.path)?;
    input.keep_only(&[track.index]);
    let packets = read_packets(&input, track, zero_samples, cancel)?;
    Ok(Some((track, input, packets)))
}

/// The audio for the source ranges `ranges` (seconds from video time zero, in order), as
/// recorded. The ranges are joined without gaps. The packets are copied when the ranges fall
/// on AAC frame borders and `bitrate` is at least the source bitrate; else the sound is
/// encoded again at `bitrate`. `None` if the source has no audio track.
pub(crate) fn build(
    source: &Source,
    ranges: &[(f64, f64)],
    coder: Coder,
    bitrate: u32,
    cancel: &AtomicBool,
) -> Result<Option<AudioOut>, ExportError> {
    let Some((track, input, packets)) = open_clip_audio(source, cancel)? else {
        return Ok(None);
    };
    let sample_ranges = sample_ranges(ranges, track.sample_rate);
    if track.aac_lc && bitrate >= track.bitrate && on_frame_borders(&packets, &sample_ranges) {
        return Ok(Some(copy_packets(track, &packets, &sample_ranges)));
    }
    let samples = decode_ranges(&input, track, &packets, &sample_ranges, cancel)?;
    encode(
        track.sample_rate,
        track.channels,
        bitrate.min(track.bitrate),
        &samples,
        coder,
        cancel,
    )
    .map(Some)
}

/// The audio of a re-encode with `edits` over `spans`. `None` if the source has no audio
/// track.
///
/// - A lane with a gain or a mute: the sum of the tracks of the tracks file, each with its
///   stored gain (`TrackGains::total_db`: the gain of the track of `Balance` plus the gain of
///   the mix) and its lane gain; a muted lane adds nothing. A mono track goes to each channel,
///   as in the recorder mix. Without the tracks file: [`ExportError::InvalidJob`].
/// - Else the clip sound with `mix_gain_db`, or silence with `mix_muted`.
/// - Then each span with a speed goes through `atempo`, each span gets its exact length in
///   the export, and the result is limited at -1 dBFS, then encoded at `bitrate` (at most
///   the source bitrate).
pub(crate) fn build_edited(
    source: &Source,
    spans: &[Span],
    edits: &ClipEdits,
    bitrate: u32,
    cancel: &AtomicBool,
) -> Result<Option<AudioOut>, ExportError> {
    let Some((track, input, packets)) = open_clip_audio(source, cancel)? else {
        return Ok(None);
    };
    let sr = track.sample_rate;
    let channels = usize::from(track.channels);
    let lengths: Vec<usize> = spans
        .iter()
        .map(|s| {
            (ms_to_samples(s.end_ms.into(), sr) - ms_to_samples(s.start_ms.into(), sr)) as usize
        })
        .collect();
    let lanes = !edits.tracks.is_empty() && !levels_unchanged(edits);
    let mut parts: Vec<Vec<f32>> = if lanes {
        mix_tracks(source, spans, edits, sr, channels, cancel)?
    } else if edits.mix_muted {
        lengths.iter().map(|&n| vec![0.0; n * channels]).collect()
    } else {
        let ranges: Vec<(i64, i64)> = spans
            .iter()
            .map(|s| {
                (
                    ms_to_samples(s.start_ms.into(), sr),
                    ms_to_samples(s.end_ms.into(), sr),
                )
            })
            .collect();
        let joined = decode_ranges(&input, track, &packets, &ranges, cancel)?;
        let gain = db_to_gain(f64::from(edits.mix_gain_db));
        let mut at = 0;
        lengths
            .iter()
            .map(|&n| {
                let part: Vec<f32> = joined[at..at + n * channels]
                    .iter()
                    .map(|v| v * gain)
                    .collect();
                at += n * channels;
                part
            })
            .collect()
    };
    drop(input);

    let mut samples = Vec::new();
    for (span, part) in spans.iter().zip(parts.iter_mut()) {
        if cancel.load(Ordering::Relaxed) {
            return Err(ExportError::Cancelled);
        }
        let mut out = if span.speed == Speed::Normal {
            std::mem::take(part)
        } else {
            atempo(part, sr, track.channels, span.speed.factor())?
        };
        let wanted = (ms_to_samples(span.out_end_ms, sr) - ms_to_samples(span.out_start_ms, sr))
            as usize
            * channels;
        out.resize(wanted, 0.0);
        samples.extend_from_slice(&out);
    }
    // AAC adds a little to the peaks. When the decoded export is above the ceiling, limit the
    // sound again to a ceiling that is lower by the overshoot (and 0.05 dB), then encode
    // again.
    let mut ceiling = LIMIT_CEILING;
    let mut attempt = 0;
    loop {
        let mut limited = samples.clone();
        limit(&mut limited, channels, sr, ceiling);
        let out = encode(
            sr,
            track.channels,
            bitrate.min(track.bitrate),
            &limited,
            Coder::Quality,
            cancel,
        )?;
        let peak = decoded_peak(&out)?;
        if peak <= LIMIT_CEILING || attempt == LIMIT_ATTEMPTS {
            if peak > LIMIT_CEILING {
                tracing::warn!(peak, "the export peak is over -1 dBFS after the last limit");
            }
            return Ok(Some(out));
        }
        ceiling *= LIMIT_CEILING / peak * 0.994;
        attempt += 1;
    }
}

/// The highest absolute sample of the decoded AAC track `out`.
fn decoded_peak(out: &AudioOut) -> Result<f32, ExportError> {
    // SAFETY: the lookup reads static codec tables.
    let decoder = unsafe { ffi::avcodec_find_decoder(ffi::AV_CODEC_ID_AAC) };
    if decoder.is_null() {
        return Err(ExportError::ComponentNotFound("decoder 'aac'"));
    }
    let ctx = CodecContext::new(decoder)?;
    let extradata = &out.info.extradata;
    // SAFETY: `ctx.0` is a new context for `decoder`. The extradata buffer comes from
    // `av_mallocz` with padding, holds a copy of the global header, and the context owns it.
    unsafe {
        let c = ctx.0;
        (*c).sample_rate = out.info.sample_rate as i32;
        ffi::av_channel_layout_default(&raw mut (*c).ch_layout, i32::from(out.info.channels));
        if !extradata.is_empty() {
            let size = extradata.len() + ffi::AV_INPUT_BUFFER_PADDING_SIZE as usize;
            let buffer = ffi::av_mallocz(size).cast::<u8>();
            if buffer.is_null() {
                return Err(crate::av::no_memory("av_mallocz"));
            }
            ptr::copy_nonoverlapping(extradata.as_ptr(), buffer, extradata.len());
            (*c).extradata = buffer;
            (*c).extradata_size = extradata.len() as i32;
        }
        open_codec(c, decoder, &[])?;
    }
    let packet = AvPacket::new()?;
    let frame = Frame::new()?;
    let mut peak = 0f32;
    let receive = |peak: &mut f32| -> Result<(), ExportError> {
        loop {
            // SAFETY: open decoder and valid frame.
            let ret = unsafe { ffi::avcodec_receive_frame(ctx.0, frame.0) };
            if ret == ffi::AVERROR(ffi::EAGAIN) || ret == ffi::AVERROR_EOF {
                return Ok(());
            }
            check("avcodec_receive_frame(aac)", ret)?;
            // SAFETY: the AAC decoder gives planar float frames: one plane of `nb_samples`
            // samples for each channel. The frame is unreferenced after the read.
            unsafe {
                let f = frame.0;
                let n = (*f).nb_samples.max(0) as usize;
                let planes = (*f).ch_layout.nb_channels.max(0) as usize;
                if (*f).format == ffi::AV_SAMPLE_FMT_FLTP {
                    for c in 0..planes {
                        let data =
                            std::slice::from_raw_parts(*(*f).extended_data.add(c) as *const f32, n);
                        *peak = data.iter().fold(*peak, |m, s| m.max(s.abs()));
                    }
                }
                ffi::av_frame_unref(f);
            }
        }
    };
    for p in &out.packets {
        // SAFETY: `av_new_packet` gives `size` bytes with padding, which the copy fills; the
        // decoder takes its own reference, then the packet is unreferenced.
        let ret = unsafe {
            check(
                "av_new_packet",
                ffi::av_new_packet(packet.0, p.data.len() as i32),
            )?;
            ptr::copy_nonoverlapping(p.data.as_ptr(), (*packet.0).data, p.data.len());
            (*packet.0).pts = p.pts;
            let ret = ffi::avcodec_send_packet(ctx.0, packet.0);
            ffi::av_packet_unref(packet.0);
            ret
        };
        if ret < 0 && ret != ffi::AVERROR_INVALIDDATA {
            return Err(ffmpeg_error("avcodec_send_packet(aac)", ret));
        }
        receive(&mut peak)?;
    }
    // SAFETY: a null packet starts the drain.
    unsafe { ffi::avcodec_send_packet(ctx.0, ptr::null()) };
    receive(&mut peak)?;
    Ok(peak)
}

/// `ms` milliseconds in samples at `sr` (exact for rates that are whole kHz).
fn ms_to_samples(ms: u64, sr: u32) -> i64 {
    ((ms * u64::from(sr) + 500) / 1000) as i64
}

fn db_to_gain(db: f64) -> f32 {
    10f64.powf(db / 20.0) as f32
}

/// The track mix of the tracks file of `source` for each span, at `sr` with `channels`: each
/// track with its stored gain (the gain of the track and of the mix) and its lane gain.
fn mix_tracks(
    source: &Source,
    spans: &[Span],
    edits: &ClipEdits,
    sr: u32,
    channels: usize,
    cancel: &AtomicBool,
) -> Result<Vec<Vec<f32>>, ExportError> {
    let path = tracks_path(&source.path);
    if !path.is_file() {
        return Err(ExportError::InvalidJob(format!(
            "the edits set track volumes, but the tracks file {} is missing",
            path.display()
        )));
    }
    let file = read_tracks(&path)?;
    let ranges: Vec<(i64, i64)> = spans
        .iter()
        .map(|s| {
            (
                ms_to_samples(s.start_ms.into(), sr),
                ms_to_samples(s.end_ms.into(), sr),
            )
        })
        .collect();
    let mut parts: Vec<Vec<f32>> = ranges
        .iter()
        .map(|&(start, end)| vec![0.0; (end - start) as usize * channels])
        .collect();
    for info in &file.tracks {
        if cancel.load(Ordering::Relaxed) {
            return Err(ExportError::Cancelled);
        }
        let lane = edits.tracks.iter().find(|t| t.id == info.id);
        if lane.is_some_and(|l| l.muted) {
            continue;
        }
        let lane_db = lane.map_or(0, |l| l.gain_db);
        let track = decode_track(&path, info.id)?;
        if track.sample_rate != sr {
            return Err(ExportError::UnsupportedSource {
                path: path.clone(),
                reason: format!(
                    "track {} has {} Hz, the clip sound has {sr} Hz",
                    info.id.title(),
                    track.sample_rate
                ),
            });
        }
        let gain = db_to_gain(file.gains.total_db(info.id) + f64::from(lane_db));
        let track_channels = usize::from(track.info.channels.max(1));
        let frames = (track.samples.len() / track_channels) as i64;
        let offset =
            (i128::from(track.start.0) * i128::from(sr) / i128::from(Ticks::PER_SECOND)) as i64;
        for (part, &(start, end)) in parts.iter_mut().zip(&ranges) {
            let from = (start - offset).clamp(0, frames);
            let to = (end - offset).clamp(0, frames);
            for index in from..to {
                let dst = (index + offset - start) as usize * channels;
                let src = index as usize * track_channels;
                for c in 0..channels {
                    part[dst + c] += gain * track.samples[src + c.min(track_channels - 1)];
                }
            }
        }
    }
    Ok(parts)
}

/// A new audio frame of interleaved float samples.
fn audio_frame(samples: &[f32], sr: u32, channels: u16, pts: i64) -> Result<Frame, ExportError> {
    let frame = Frame::new()?;
    let count = samples.len() / usize::from(channels);
    // SAFETY: a new frame gets its own buffer for `count` packed float samples of `channels`
    // channels, which the copy fills.
    unsafe {
        let f = frame.0;
        (*f).format = ffi::AV_SAMPLE_FMT_FLT;
        (*f).nb_samples = count as i32;
        (*f).sample_rate = sr as i32;
        (*f).pts = pts;
        ffi::av_channel_layout_default(&raw mut (*f).ch_layout, i32::from(channels));
        check("av_frame_get_buffer", ffi::av_frame_get_buffer(f, 0))?;
        ptr::copy_nonoverlapping(samples.as_ptr(), (*f).data[0].cast::<f32>(), samples.len());
    }
    Ok(frame)
}

/// `samples` played `factor` times as fast with the same pitch (FFmpeg `atempo`).
fn atempo(samples: &[f32], sr: u32, channels: u16, factor: f64) -> Result<Vec<f32>, ExportError> {
    let layout = match channels {
        1 => "mono".to_string(),
        2 => "stereo".to_string(),
        n => format!("{n}c"),
    };
    let mut graph = Graph::new(
        true,
        &format!("time_base=1/{sr}:sample_rate={sr}:sample_fmt=flt:channel_layout={layout}"),
        ptr::null_mut(),
        &format!("atempo=tempo={factor},aformat=sample_fmts=flt"),
    )?;
    let mut out = Vec::with_capacity((samples.len() as f64 / factor) as usize + 8192);
    let mut collect = |graph: &mut Graph| -> Result<(), ExportError> {
        while let Some(frame) = graph.pull()? {
            // SAFETY: the sink gives packed float frames (`aformat`) of `nb_samples` samples
            // of `channels` channels.
            unsafe {
                let f = frame.0;
                let n = (*f).nb_samples.max(0) as usize * usize::from(channels);
                out.extend_from_slice(std::slice::from_raw_parts((*f).data[0].cast::<f32>(), n));
            }
        }
        Ok(())
    };
    let step = TEMPO_CHUNK_FRAMES * usize::from(channels);
    for (i, chunk) in samples.chunks(step).enumerate() {
        let pts = (i * TEMPO_CHUNK_FRAMES) as i64;
        graph.push(Some(audio_frame(chunk, sr, channels, pts)?))?;
        collect(&mut graph)?;
    }
    graph.push(None)?;
    collect(&mut graph)?;
    Ok(out)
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

/// Encodes interleaved float `samples` to AAC-LC.
fn encode(
    sample_rate: u32,
    channels: u16,
    bitrate: u32,
    samples: &[f32],
    coder: Coder,
    cancel: &AtomicBool,
) -> Result<AudioOut, ExportError> {
    let mut encoder = match coder {
        Coder::Quality => AacEncoder::new(sample_rate, channels, bitrate)?,
        Coder::Fast => AacEncoder::new_fast(sample_rate, channels, bitrate)?,
    };
    let sr = i64::from(sample_rate);
    let mut packets = Vec::new();
    for (i, chunk) in samples
        .chunks(ENCODE_CHUNK_FRAMES * usize::from(channels))
        .enumerate()
    {
        if cancel.load(Ordering::Relaxed) {
            return Err(ExportError::Cancelled);
        }
        let first = (i * ENCODE_CHUNK_FRAMES) as i64;
        let chunk = AudioChunk {
            time: Ticks(first * Ticks::PER_SECOND / sr),
            sample_rate,
            channels,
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

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::process::Command;

    use fn8_media::{TrackGains, TrackRing, write_tracks};
    use fn8_types::edit::TrackMix;
    use fn8_types::tracks::TrackId;

    use super::*;
    use crate::probe::probe;
    use crate::timeline::spans;

    /// The gains of the tracks file of [`balanced_clip`], as `Balance` stores them.
    const GAME_DB: f64 = 12.0;
    const MIC_DB: f64 = -4.0;
    const MIX_DB: f64 = -2.0;

    /// The pinned FFmpeg program of `scripts/dev-setup.ps1`.
    fn ffmpeg() -> PathBuf {
        let base = std::env::var_os("LOCALAPPDATA").expect("LOCALAPPDATA is set");
        PathBuf::from(base)
            .join("fn8-dev")
            .join("ffmpeg-8.1.3-lgpl-shared-20261130")
            .join("bin")
            .join("ffmpeg.exe")
    }

    /// A clip of 3 s as fn8 saves it with `Balance`: H.264 (the software encoder OpenH264, no
    /// GPU), AAC at 256 kbps, and its tracks file with a gain for each track and for the mix.
    /// The tracks: `Game` loud noise (stereo), `Mic` a 1 kHz tone (mono).
    fn balanced_clip(dir: &Path) -> PathBuf {
        let clip = dir.join("Clip.mp4");
        let out = Command::new(ffmpeg())
            .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-y"])
            .args(["-f", "lavfi", "-i", "color=c=gray:s=320x240:r=30:d=3"])
            .args([
                "-f",
                "lavfi",
                "-i",
                "anoisesrc=d=3:c=pink:r=48000:a=0.05,aformat=channel_layouts=stereo",
            ])
            .args([
                "-c:v",
                "libopenh264",
                "-g",
                "30",
                "-c:a",
                "aac",
                "-b:a",
                "256k",
            ])
            .args(["-shortest"])
            .arg(&clip)
            .output()
            .expect("start FFmpeg");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let ring = TrackRing::new(Ticks::from_secs(10));
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        for chunk in 0..300i64 {
            let mut game = Vec::with_capacity(960);
            let mut mic = Vec::with_capacity(480);
            for n in 0..480 {
                for _ in 0..2 {
                    seed = seed
                        .wrapping_mul(6_364_136_223_846_793_005)
                        .wrapping_add(1_442_695_040_888_963_407);
                    game.push(0.5 * ((seed >> 40) as f32 / (1u64 << 23) as f32 - 1.0));
                }
                let t = (chunk * 480 + n) as f32 / 48_000.0;
                mic.push(0.5 * (std::f32::consts::TAU * 1_000.0 * t).sin());
            }
            let time = Ticks::from_millis(chunk * 10);
            for (id, channels, samples) in [(TrackId::Game, 2, game), (TrackId::Mic, 1, mic)] {
                ring.push(
                    id,
                    &AudioChunk {
                        time,
                        sample_rate: 48_000,
                        channels,
                        samples,
                    },
                );
            }
        }
        let gains = TrackGains::mix_only(MIX_DB)
            .with_track(TrackId::Game, GAME_DB)
            .with_track(TrackId::Mic, MIC_DB);
        write_tracks(
            &ring.clip(Ticks::ZERO, Ticks::from_secs(3)),
            Ticks::ZERO,
            gains,
            &tracks_path(&clip),
        )
        .unwrap()
        .expect("the tracks have sound");
        clip
    }

    fn lane(id: TrackId, gain_db: i8) -> TrackMix {
        TrackMix {
            id,
            gain_db,
            muted: false,
        }
    }

    /// WP-A8 test 15: the export of a clip saved with `Balance`, with the `Game` lane at
    /// -6 dB, sums the tracks with their stored gains and the lane volume, then limits the sum.
    /// The sum fails when `mix_tracks` drops the gain of a track (12 dB on `Game`).
    #[test]
    fn an_edited_export_applies_the_stored_gain_of_each_track() {
        let dir = tempfile::tempdir().unwrap();
        let clip = balanced_clip(dir.path());
        let source = probe(&clip).unwrap();
        let mut edits = ClipEdits::new(3_000);
        edits.tracks = vec![lane(TrackId::Game, -6), lane(TrackId::Mic, 0)];
        let spans = spans(&edits.kept_segments(), 30);
        let cancel = AtomicBool::new(false);
        let parts = mix_tracks(&source, &spans, &edits, 48_000, 2, &cancel).unwrap();
        let path = tracks_path(&clip);
        let game = decode_track(&path, TrackId::Game).unwrap();
        let mic = decode_track(&path, TrackId::Mic).unwrap();
        assert_eq!((game.start, mic.start), (Ticks::ZERO, Ticks::ZERO));
        let g = db_to_gain(GAME_DB + MIX_DB - 6.0);
        let m = db_to_gain(MIC_DB + MIX_DB);
        let sum = &parts[0];
        let frames = sum.len() / 2;
        assert!(frames >= 143_000, "{frames} frames");
        let mut worst = 0f32;
        for i in 0..frames.min(mic.samples.len()) {
            for c in 0..2 {
                let want = g * game.samples[i * 2 + c] + m * mic.samples[i];
                worst = worst.max((sum[i * 2 + c] - want).abs());
            }
        }
        assert!(worst < 1e-6, "the sum differs by {worst}");

        // The export: the limited sum, encoded. Its peak is the peak of the limited sum.
        let mut limited = sum.clone();
        limit(&mut limited, 2, 48_000, LIMIT_CEILING);
        assert_ne!(&limited, sum, "the sum is loud enough for the limiter");
        let out = build_edited(&source, &spans, &edits, 256_000, &cancel)
            .unwrap()
            .unwrap();
        assert!(!out.copied);
        let peak = decoded_peak(&out).unwrap();
        let want = limited.iter().fold(0f32, |p, s| p.max(s.abs()));
        let db = 20.0 * (peak / want).log10();
        println!("export peak {peak}, limited sum peak {want}: {db:+.2} dB");
        assert!(db.abs() < 1.0, "{db} dB");
    }

    /// WP-A8 test 16: the export of that clip with no level change copies the sound packets
    /// of the clip (the saved mix of `Balance`).
    #[test]
    fn an_export_without_a_level_change_copies_the_saved_mix() {
        let dir = tempfile::tempdir().unwrap();
        let clip = balanced_clip(dir.path());
        let source = probe(&clip).unwrap();
        let mut edits = ClipEdits::new(3_000);
        edits.tracks = vec![lane(TrackId::Game, 0), lane(TrackId::Mic, 0)];
        assert!(sound_unchanged(&edits));
        let cancel = AtomicBool::new(false);
        let out = build(&source, &[(0.0, 3.0)], Coder::Quality, 256_000, &cancel)
            .unwrap()
            .unwrap();
        assert!(out.copied);
        // The copy starts at the first packet of the clip time (the source has a priming
        // packet before time zero).
        let (_, _, packets) = open_clip_audio(&source, &cancel).unwrap().unwrap();
        let clip_packets: Vec<&RawPacket> = packets.iter().filter(|p| p.position >= 0).collect();
        assert!(out.packets.len() + 1 >= clip_packets.len() && out.packets.len() > 100);
        for (copy, original) in out.packets.iter().zip(clip_packets) {
            assert_eq!(copy.data, original.data);
        }
    }

    #[test]
    fn mix_levels_measures_the_clip_audio_without_tracks_file() {
        let dir = tempfile::tempdir().unwrap();
        let clip = balanced_clip(dir.path());
        // Remove the companion tracks file to verify mix_levels reads directly from the MP4.
        let _ = std::fs::remove_file(tracks_path(&clip));
        let cols = mix_levels(&clip, 24).unwrap();
        assert_eq!(cols.len(), 24);
        assert!(
            cols.iter()
                .all(|&(peak, rms)| peak >= rms && rms >= LEVEL_FLOOR_DB && peak <= 1.0),
            "{cols:?}"
        );
        // `balanced_clip` uses a=0.05 pink noise (~-32 dB peak, ~-43 dB RMS).
        assert!(
            cols.iter()
                .all(|&(peak, rms)| peak > -40.0 && rms > LEVEL_FLOOR_DB + 5.0),
            "expected audible signal in balanced clip: {cols:?}"
        );
        assert!(mix_levels(&clip, 0).unwrap().is_empty());
    }
}
