//! Keyframe copy ("Save copy"): the video packets of whole GOPs, without a re-encode.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use bytes::Bytes;
use fn8_types::Ticks;
use fn8_types::edit::KeptSegment;
use fn8_types::media::{Packet, Rational, StreamKind, VideoStreamInfo};
use rsmpeg::ffi;

use crate::ExportError;
use crate::av::{AvPacket, Input, check, q2d};
use crate::probe::Source;
use crate::run::VideoOut;

/// One video packet of the source.
struct RawPacket {
    pts: i64,
    dts: i64,
    duration: i64,
    keyframe: bool,
    data: Bytes,
}

/// `value` in `time_base` as [`Ticks`].
pub(crate) fn ticks(value: i64, time_base: Rational) -> Ticks {
    let t = i128::from(value) * i128::from(time_base.num) * i128::from(Ticks::PER_SECOND)
        / i128::from(time_base.den.max(1));
    Ticks(t as i64)
}

/// Copies the video packets of `segments`, which start and end on keyframes (see
/// [`crate::snap_segments`]), and joins them with continuous timestamps.
///
/// Returns the video and the source range of each segment in seconds from time zero, for
/// the audio.
pub(crate) fn copy_video(
    source: &Source,
    segments: &[KeptSegment],
    bitrate: u32,
    cancel: &AtomicBool,
) -> Result<(VideoOut, Vec<(f64, f64)>), ExportError> {
    let codec = source
        .info
        .codec
        .ok_or_else(|| ExportError::UnsupportedSource {
            path: source.path.clone(),
            reason: "a keyframe copy needs H.264 or AV1 video".into(),
        })?;
    let input = Input::open(&source.path)?;
    input.keep_only(&[source.video_index]);
    let packets = read_video(&input, source.video_index, cancel)?;
    if packets.is_empty() {
        return Err(ExportError::UnsupportedSource {
            path: source.path.clone(),
            reason: "the video track has no packets".into(),
        });
    }

    let time_base = Rational::new(source.video_time_base.num, source.video_time_base.den);
    let frame_duration = {
        let rate = q2d(source.video_rate);
        let tb = q2d(source.video_time_base);
        ((1.0 / rate) / tb).round().max(1.0) as i64
    };
    let half_frame_ms = 500.0 / f64::from(source.info.fps);
    let ms = |p: &RawPacket| source.video_seconds(p.pts) * 1000.0;
    let stream_end = packets
        .iter()
        .map(|p| {
            p.pts
                + if p.duration > 0 {
                    p.duration
                } else {
                    frame_duration
                }
        })
        .max()
        .unwrap_or(0);

    let mut out = Vec::new();
    let mut ranges = Vec::with_capacity(segments.len());
    let mut offset = 0i64;
    let mut from = 0usize;
    for segment in segments {
        let start_ms = f64::from(segment.start_ms) - half_frame_ms;
        let end_ms = f64::from(segment.end_ms) - half_frame_ms;
        let mut first = from + packets[from..].partition_point(|p| ms(p) < start_ms);
        if first >= packets.len() {
            break;
        }
        while first > 0 && !packets[first].keyframe {
            first -= 1;
        }
        let last = first + 1 + packets[first + 1..].partition_point(|p| ms(p) < end_ms);
        let range_start = packets[first].pts;
        let range_end = packets.get(last).map_or(stream_end, |p| p.pts);
        for p in &packets[first..last] {
            let pts = p.pts - range_start + offset;
            out.push(Arc::new(Packet {
                stream: StreamKind::Video,
                data: p.data.clone(),
                pts,
                dts: p.dts - range_start + offset,
                duration: if p.duration > 0 {
                    p.duration
                } else {
                    frame_duration
                },
                keyframe: p.keyframe,
                time: ticks(pts, time_base),
            }));
        }
        ranges.push((
            source.video_seconds(range_start),
            source.video_seconds(range_end),
        ));
        offset += range_end - range_start;
        from = last;
    }

    let info = VideoStreamInfo {
        codec,
        width: source.info.width,
        height: source.info.height,
        fps: Rational::new(source.video_rate.num, source.video_rate.den),
        time_base,
        extradata: source.video_extradata.clone(),
        bitrate,
    };
    Ok((
        VideoOut {
            info,
            packets: out,
            frames_held: 0,
        },
        ranges,
    ))
}

fn read_video(
    input: &Input,
    video_index: usize,
    cancel: &AtomicBool,
) -> Result<Vec<RawPacket>, ExportError> {
    let packet = AvPacket::new()?;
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
            if (*p).stream_index as usize == video_index && (*p).size > 0 {
                let pts = if (*p).pts != ffi::AV_NOPTS_VALUE {
                    (*p).pts
                } else {
                    (*p).dts
                };
                packets.push(RawPacket {
                    pts,
                    dts: if (*p).dts != ffi::AV_NOPTS_VALUE {
                        (*p).dts
                    } else {
                        pts
                    },
                    duration: (*p).duration,
                    keyframe: (*p).flags & ffi::AV_PKT_FLAG_KEY as i32 != 0,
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
