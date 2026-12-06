//! The sound of one voice track as 16 kHz mono float samples, the input of the speech model.
//!
//! A track of the tracks file (`<clip>.tracks.m4a`) has the clip time zero as its time zero.
//! The sound of an old clip is the first audio track of the clip file; its time zero is the
//! start of the video stream.

use std::ffi::{CStr, CString};
use std::path::Path;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};

use fn8_types::tracks::TrackId;
use rsmpeg::avcodec::AVCodecContext;
use rsmpeg::avformat::AVFormatContextInput;
use rsmpeg::avutil::AVChannelLayout;
use rsmpeg::error::RsmpegError;
use rsmpeg::ffi;
use rsmpeg::swresample::SwrContext;

use crate::error::SubtitleError;

/// The sample rate of the speech model.
pub const SAMPLE_RATE: u32 = 16_000;

/// One voice track, decoded.
#[derive(Clone, Debug, PartialEq)]
pub struct VoiceAudio {
    /// Mono samples at [`SAMPLE_RATE`], from -1.0 to 1.0.
    pub samples: Vec<f32>,
    /// The clip time of the first sample, in milliseconds.
    pub start_ms: f64,
}

impl VoiceAudio {
    /// The length in milliseconds.
    pub fn duration_ms(&self) -> f64 {
        self.samples.len() as f64 * 1000.0 / f64::from(SAMPLE_RATE)
    }
}

fn audio_error(path: &Path, reason: impl ToString) -> SubtitleError {
    SubtitleError::Audio {
        path: path.to_path_buf(),
        reason: reason.to_string(),
    }
}

/// The value of `key` in the metadata of the stream `st`.
fn stream_tag(st: *const ffi::AVStream, key: &CStr) -> Option<String> {
    // SAFETY: `st` is a valid stream of an open input; the entry lives as long as it.
    unsafe {
        let entry = ffi::av_dict_get((*st).metadata, key.as_ptr(), ptr::null(), 0);
        if entry.is_null() || (*entry).value.is_null() {
            None
        } else {
            Some(
                CStr::from_ptr((*entry).value)
                    .to_string_lossy()
                    .into_owned(),
            )
        }
    }
}

/// Decodes the voice in `path`: the track `track` of a tracks file (found by its title), or
/// with `None` the first audio track of a clip file. Stops at `cancel`.
pub fn decode_voice(
    path: &Path,
    track: Option<TrackId>,
    cancel: &AtomicBool,
) -> Result<VoiceAudio, SubtitleError> {
    let c_path = path
        .to_str()
        .and_then(|p| CString::new(p).ok())
        .ok_or_else(|| audio_error(path, "the path is not valid UTF-8"))?;
    let mut input = AVFormatContextInput::open(&c_path).map_err(|e| audio_error(path, e))?;
    let streams = input.streams();
    let is_audio = |st: *const ffi::AVStream| {
        // SAFETY: `st` is a valid stream with valid codec parameters.
        unsafe { (*(*st).codecpar).codec_type == ffi::AVMEDIA_TYPE_AUDIO }
    };
    let index = streams
        .iter()
        .position(|st| {
            let st = st.as_ptr();
            is_audio(st)
                && track.is_none_or(|id| {
                    stream_tag(st, c"handler_name")
                        .or_else(|| stream_tag(st, c"title"))
                        .and_then(|t| TrackId::from_title(&t))
                        == Some(id)
                })
        })
        .ok_or_else(|| audio_error(path, "the file has no such audio track"))?;
    // The video start is the clip time zero of a clip file. A tracks file has no video.
    let video_start_s = streams
        .iter()
        .map(|st| st.as_ptr())
        // SAFETY: valid streams of the open input.
        .find(|&st| unsafe { (*(*st).codecpar).codec_type == ffi::AVMEDIA_TYPE_VIDEO })
        .map_or(0.0, |st| {
            // SAFETY: plain field reads of a valid stream.
            let (start, tb) = unsafe { ((*st).start_time, (*st).time_base) };
            if start == ffi::AV_NOPTS_VALUE {
                0.0
            } else {
                start as f64 * f64::from(tb.num) / f64::from(tb.den)
            }
        });
    let stream = &streams[index];
    let time_base = stream.time_base;
    let decoder = rsmpeg::avcodec::AVCodec::find_decoder(stream.codecpar().codec_id)
        .ok_or_else(|| audio_error(path, "no decoder for the audio codec"))?;
    let mut ctx = AVCodecContext::new(&decoder);
    ctx.apply_codecpar(&stream.codecpar())
        .map_err(|e| audio_error(path, e))?;
    ctx.set_pkt_timebase(time_base);
    ctx.open(None).map_err(|e| audio_error(path, e))?;

    let mono = AVChannelLayout::from_nb_channels(1);
    let mut swr: Option<SwrContext> = None;
    let mut samples: Vec<f32> = Vec::new();
    let mut first_pts: Option<i64> = None;
    let mut convert = |swr: &mut SwrContext, data: *const *const u8, count: i32| {
        let room = swr.get_out_samples(count).max(0) as usize;
        samples.reserve(room);
        let at = samples.len();
        let mut out = samples.spare_capacity_mut().as_mut_ptr().cast::<u8>();
        // SAFETY: `out` points to `room` free f32 slots of `samples`; `data` is null (flush)
        // or the planes of a decoded frame with `count` samples. `swr_convert` writes at most
        // `room` samples and returns the count it wrote.
        let written = unsafe { swr.convert(&raw mut out, room as i32, data, count) }
            .map_err(|e| audio_error(path, e))?;
        // SAFETY: `swr_convert` initialized `written` samples after `at`.
        unsafe { samples.set_len(at + written.max(0) as usize) };
        Ok::<(), SubtitleError>(())
    };

    let mut receive = |ctx: &mut AVCodecContext,
                       swr: &mut Option<SwrContext>,
                       first_pts: &mut Option<i64>|
     -> Result<(), SubtitleError> {
        loop {
            let frame = match ctx.receive_frame() {
                Ok(frame) => frame,
                Err(RsmpegError::DecoderDrainError | RsmpegError::DecoderFlushedError) => {
                    return Ok(());
                }
                Err(e) => return Err(audio_error(path, e)),
            };
            if first_pts.is_none() && frame.pts != ffi::AV_NOPTS_VALUE {
                *first_pts = Some(frame.pts);
            }
            if swr.is_none() {
                let mut context = SwrContext::new(
                    &mono,
                    ffi::AV_SAMPLE_FMT_FLT,
                    SAMPLE_RATE as i32,
                    &frame.ch_layout,
                    frame.format,
                    frame.sample_rate,
                )
                .map_err(|e| audio_error(path, e))?;
                context.init().map_err(|e| audio_error(path, e))?;
                *swr = Some(context);
            }
            let context = swr.as_mut().expect("made above");
            convert(
                context,
                frame.extended_data as *const *const u8,
                frame.nb_samples,
            )?;
        }
    };

    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(SubtitleError::Cancelled);
        }
        let Some(packet) = input.read_packet().map_err(|e| audio_error(path, e))? else {
            break;
        };
        if packet.stream_index as usize != index {
            continue;
        }
        ctx.send_packet(Some(&packet))
            .map_err(|e| audio_error(path, e))?;
        receive(&mut ctx, &mut swr, &mut first_pts)?;
    }
    ctx.send_packet(None).map_err(|e| audio_error(path, e))?;
    receive(&mut ctx, &mut swr, &mut first_pts)?;
    if let Some(context) = swr.as_mut() {
        convert(context, ptr::null(), 0)?;
    }
    let start_s = first_pts.map_or(0.0, |pts| {
        pts as f64 * f64::from(time_base.num) / f64::from(time_base.den)
    });
    Ok(VoiceAudio {
        samples,
        start_ms: (start_s - video_start_s) * 1000.0,
    })
}
