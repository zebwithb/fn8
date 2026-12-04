//! Reads the facts of a source clip: streams, format, length, keyframes.

use std::path::{Path, PathBuf};

use bytes::Bytes;
use fn8_types::budget::DEFAULT_AUDIO_BITRATE;
use fn8_types::media::VideoCodec;
use rsmpeg::ffi;

use crate::av::{Input, q2d};
use crate::{ExportError, SourceInfo};

/// The lowest audio bitrate that an export plans with and encodes at.
const MIN_AUDIO_BITRATE: u32 = 64_000;

/// The first audio track of a source.
#[derive(Clone, Debug)]
pub(crate) struct AudioTrack {
    pub(crate) index: usize,
    pub(crate) time_base: ffi::AVRational,
    pub(crate) sample_rate: u32,
    pub(crate) channels: u16,
    /// True for AAC-LC, the only codec that a copy keeps.
    pub(crate) aac_lc: bool,
    pub(crate) extradata: Bytes,
    pub(crate) bitrate: u32,
}

/// A probed source clip.
#[derive(Clone, Debug)]
pub(crate) struct Source {
    /// The source file.
    pub(crate) path: PathBuf,
    pub(crate) info: SourceInfo,
    pub(crate) video_index: usize,
    pub(crate) video_time_base: ffi::AVRational,
    /// The frame rate as a fraction, for frame durations.
    pub(crate) video_rate: ffi::AVRational,
    /// Timestamp of the first video frame in `video_time_base`: time zero of the segments.
    pub(crate) video_zero: i64,
    /// The codec of the video track, if the MP4 mux of a copy can keep it.
    pub(crate) video_codec: Option<VideoCodec>,
    pub(crate) video_extradata: Bytes,
    pub(crate) audio: Option<AudioTrack>,
}

impl Source {
    /// Seconds from time zero of a video timestamp.
    pub(crate) fn video_seconds(&self, pts: i64) -> f64 {
        (pts - self.video_zero) as f64 * q2d(self.video_time_base)
    }

    /// The video timestamp of `seconds` from time zero.
    pub(crate) fn video_pts(&self, seconds: f64) -> i64 {
        self.video_zero + (seconds / q2d(self.video_time_base)).round() as i64
    }
}

fn unsupported(path: &Path, reason: &str) -> ExportError {
    ExportError::UnsupportedSource {
        path: path.to_path_buf(),
        reason: reason.into(),
    }
}

/// Copies the codec global header of a stream.
///
/// # Safety
/// `par` must be valid codec parameters.
unsafe fn extradata(par: *const ffi::AVCodecParameters) -> Bytes {
    // SAFETY: the caller guarantees `par`; FFmpeg keeps `extradata_size` bytes at `extradata`.
    unsafe {
        if (*par).extradata.is_null() || (*par).extradata_size <= 0 {
            Bytes::new()
        } else {
            Bytes::copy_from_slice(std::slice::from_raw_parts(
                (*par).extradata,
                (*par).extradata_size as usize,
            ))
        }
    }
}

/// Probes `path`.
pub(crate) fn probe(path: &Path) -> Result<Source, ExportError> {
    let bytes = std::fs::metadata(path)
        .map_err(|source| ExportError::Io {
            path: path.to_path_buf(),
            source,
        })?
        .len();
    let input = Input::open(path)?;
    let mut video = None;
    let mut audio = None;
    for index in 0..input.stream_count() {
        // SAFETY: `index < nb_streams`; the stream and its parameters live with `input`.
        let kind = unsafe { (*(*input.stream(index)).codecpar).codec_type };
        if kind == ffi::AVMEDIA_TYPE_VIDEO && video.is_none() {
            video = Some(index);
        } else if kind == ffi::AVMEDIA_TYPE_AUDIO && audio.is_none() {
            audio = Some(index);
        }
    }
    let video_index = video.ok_or_else(|| unsupported(path, "no video track"))?;
    let st = input.stream(video_index);

    // SAFETY: `st` is a stream of the open input; its fields and index entries live with it.
    let source = unsafe {
        let par = (*st).codecpar;
        let width = (*par).width.max(0) as u32;
        let height = (*par).height.max(0) as u32;
        let time_base = (*st).time_base;
        let rate = if (*st).avg_frame_rate.num > 0 && (*st).avg_frame_rate.den > 0 {
            (*st).avg_frame_rate
        } else {
            (*st).r_frame_rate
        };
        let fps = q2d(rate).round().max(0.0) as u32;
        if width == 0 || height == 0 || fps == 0 || time_base.den == 0 {
            return Err(unsupported(
                path,
                "the video track has no size or frame rate",
            ));
        }

        let entries = ffi::avformat_index_get_entries_count(st).max(0);
        let mut first_ts = None;
        let mut keyframe_ts = Vec::new();
        for i in 0..entries {
            let entry = ffi::avformat_index_get_entry(st, i);
            if entry.is_null() {
                continue;
            }
            let ts = (*entry).timestamp;
            first_ts.get_or_insert(ts);
            if (*entry).flags() as u32 & ffi::AVINDEX_KEYFRAME != 0 {
                keyframe_ts.push(ts);
            }
        }
        let zero = if (*st).start_time != ffi::AV_NOPTS_VALUE {
            (*st).start_time
        } else {
            first_ts.unwrap_or(0)
        };
        let tb = q2d(time_base);
        let index_zero = first_ts.unwrap_or(zero);
        let keyframes_ms: Vec<u32> = keyframe_ts
            .iter()
            .map(|&ts| ((ts - index_zero) as f64 * tb * 1000.0).round().max(0.0) as u32)
            .collect();

        let duration_ms = if (*st).duration > 0 {
            ((*st).duration as f64 * tb * 1000.0).round() as u32
        } else if (*input.ctx).duration > 0 {
            ((*input.ctx).duration as f64 * 1000.0 / f64::from(ffi::AV_TIME_BASE)).round() as u32
        } else {
            0
        };
        if duration_ms == 0 {
            return Err(unsupported(path, "the video track has no length"));
        }

        let audio = audio.map(|index| {
            let ast = input.stream(index);
            let apar = (*ast).codecpar;
            // The container gives the average rate of the packets, which is very low for a
            // silent track. A re-encode uses this rate too, so keep it at a sane floor.
            let bitrate = match (*apar).bit_rate {
                b if b > 0 => b.clamp(i64::from(MIN_AUDIO_BITRATE), i64::from(u32::MAX)) as u32,
                _ => DEFAULT_AUDIO_BITRATE,
            };
            AudioTrack {
                index,
                time_base: (*ast).time_base,
                sample_rate: (*apar).sample_rate.max(0) as u32,
                channels: (*apar).ch_layout.nb_channels.clamp(0, i32::from(u16::MAX)) as u16,
                aac_lc: (*apar).codec_id == ffi::AV_CODEC_ID_AAC
                    && ((*apar).profile == ffi::AV_PROFILE_AAC_LOW as i32
                        || (*apar).profile == ffi::AV_PROFILE_UNKNOWN),
                extradata: extradata(apar),
                bitrate,
            }
        });
        let audio = audio.filter(|a| a.sample_rate > 0 && a.channels > 0);

        Source {
            path: path.to_path_buf(),
            info: SourceInfo {
                width,
                height,
                fps,
                duration_ms,
                bytes,
                audio_bitrate: audio.as_ref().map_or(0, |a| a.bitrate),
                keyframes_ms,
            },
            video_index,
            video_time_base: time_base,
            video_rate: rate,
            video_zero: zero,
            video_codec: match (*par).codec_id {
                ffi::AV_CODEC_ID_H264 => Some(VideoCodec::H264),
                ffi::AV_CODEC_ID_AV1 => Some(VideoCodec::Av1),
                _ => None,
            },
            video_extradata: extradata(par),
            audio,
        }
    };
    Ok(source)
}
