//! Fast-start MP4 muxing (`mux_clip`) and GOP-dropping size enforcement (`save_within_limit`).

use std::ffi::CString;
use std::path::{Path, PathBuf};
use std::ptr;

use fn8_types::Ticks;
use fn8_types::media::{AudioCodec, ClipPackets, Packet, Rational, VideoCodec};
use rsmpeg::ffi;

use crate::error::{MediaError, ffmpeg_err};

/// Maximum number of oldest GOPs that [`save_within_limit`] removes before giving up.
pub const MAX_GOPS_DROPPED: u32 = 3;

/// Summary of one completed [`mux_clip`] write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MuxStats {
    /// Final size of the MP4 file on disk in bytes.
    pub bytes: u64,
    /// Presentation span of the video track in [`Ticks`].
    pub duration: Ticks,
    /// Number of video packets written.
    pub video_packets: usize,
    /// Number of audio packets written (after dropping audio before video time zero).
    pub audio_packets: usize,
}

/// Result of [`save_within_limit`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SaveOutcome {
    /// Final size of the saved MP4 file on disk in bytes.
    pub bytes: u64,
    /// Presentation span of the saved video track in [`Ticks`].
    pub duration: Ticks,
    /// Number of leading GOPs removed to fit `limit_bytes` (`0..=3`).
    pub gops_dropped: u32,
    /// `true` if the file still exceeds `limit_bytes` after removing up to 3 GOPs.
    pub over_limit: bool,
}

struct PreparedPacket<'a> {
    stream_index: usize,
    packet: &'a Packet,
    pts_in: i64,
    dts_in: i64,
    dur_in: i64,
    sort_ticks: i64,
}

struct FormatGuard {
    fmt_ctx: *mut ffi::AVFormatContext,
    pkt: *mut ffi::AVPacket,
}

impl FormatGuard {
    fn close_io(&mut self) -> Result<(), MediaError> {
        if !self.fmt_ctx.is_null() {
            // SAFETY: `self.fmt_ctx` is valid and owned by `self`; `avio_closep` flushes,
            // closes `pb` if non-null, and sets `(*self.fmt_ctx).pb` to null.
            let ret = unsafe {
                if !(*self.fmt_ctx).pb.is_null() {
                    ffi::avio_closep(&raw mut (*self.fmt_ctx).pb)
                } else {
                    0
                }
            };
            if ret < 0 {
                return Err(ffmpeg_err("avio_closep", ret));
            }
        }
        Ok(())
    }
}

impl Drop for FormatGuard {
    fn drop(&mut self) {
        // SAFETY: `pkt` and `fmt_ctx` are owned exclusively by `self`. Any still-open
        // `AVIOContext` is closed before freeing the format context.
        unsafe {
            if !self.pkt.is_null() {
                ffi::av_packet_free(&raw mut self.pkt);
            }
            if !self.fmt_ctx.is_null() {
                if !(*self.fmt_ctx).pb.is_null() {
                    let _ = ffi::avio_closep(&raw mut (*self.fmt_ctx).pb);
                }
                ffi::avformat_free_context(self.fmt_ctx);
                self.fmt_ctx = ptr::null_mut();
            }
        }
    }
}

/// Muxes `clip` into a progressive fast-start MP4 (`moov` before `mdat`) at `out`.
///
/// Writes to `<out>.part` first and atomically renames to `out` on completion.
/// Uses `clip.video[0].time` as time zero for both streams and drops audio packets
/// with `time < clip.video[0].time`. On any error, removes `<out>.part` and leaves
/// no partial output.
pub fn mux_clip(clip: &ClipPackets, out: &Path) -> Result<MuxStats, MediaError> {
    validate_clip(clip)?;
    let part = part_path(out)?;

    if part.exists() {
        let _ = std::fs::remove_file(&part);
    }

    let mux_result = mux_to_part(clip, &part).and_then(|mut stats| {
        std::fs::rename(&part, out).map_err(|source| MediaError::Io {
            path: out.to_path_buf(),
            source,
        })?;
        let meta = std::fs::metadata(out).map_err(|source| MediaError::Io {
            path: out.to_path_buf(),
            source,
        })?;
        stats.bytes = meta.len();
        Ok(stats)
    });

    if mux_result.is_err() {
        let _ = std::fs::remove_file(&part);
    }

    mux_result
}

/// Muxes `clip` to `out`, dropping up to [`MAX_GOPS_DROPPED`] (3) oldest GOPs if
/// needed so the output file size is at or below `limit_bytes`.
///
/// If the file is still larger than `limit_bytes` after removing 3 GOPs (or when
/// only a single GOP remains), keeps the last written file and returns
/// `over_limit = true`.
pub fn save_within_limit(
    mut clip: ClipPackets,
    out: &Path,
    limit_bytes: u64,
) -> Result<SaveOutcome, MediaError> {
    let mut gops_dropped = 0u32;
    let mut stats = mux_clip(&clip, out)?;

    while stats.bytes > limit_bytes && gops_dropped < MAX_GOPS_DROPPED {
        let Some(next_keyframe_idx) = clip
            .video
            .iter()
            .enumerate()
            .skip(1)
            .find_map(|(idx, pkt)| pkt.keyframe.then_some(idx))
        else {
            break;
        };

        clip.video.drain(0..next_keyframe_idx);
        let new_origin = clip.video[0].time;
        clip.audio.retain(|pkt| pkt.time >= new_origin);
        gops_dropped += 1;

        stats = mux_clip(&clip, out)?;
    }

    let over_limit = stats.bytes > limit_bytes;
    Ok(SaveOutcome {
        bytes: stats.bytes,
        duration: stats.duration,
        gops_dropped,
        over_limit,
    })
}

fn validate_clip(clip: &ClipPackets) -> Result<(), MediaError> {
    if clip.video.is_empty() {
        return Err(MediaError::EmptyClip);
    }
    if !clip.video[0].keyframe {
        return Err(MediaError::MissingLeadingKeyframe);
    }
    let v = &clip.info.video;
    if v.width == 0 || v.height == 0 {
        return Err(MediaError::InvalidConfig(format!(
            "invalid video dimensions {}x{}",
            v.width, v.height
        )));
    }
    validate_rational("video.fps", v.fps)?;
    validate_rational("video.time_base", v.time_base)?;

    if !clip.audio.is_empty() && clip.info.audio.is_none() {
        return Err(MediaError::MissingAudioInfo);
    }
    if let Some(a) = &clip.info.audio {
        if a.sample_rate == 0 || a.channels == 0 {
            return Err(MediaError::InvalidConfig(format!(
                "invalid audio stream params: {} Hz, {} ch",
                a.sample_rate, a.channels
            )));
        }
        validate_rational("audio.time_base", a.time_base)?;
    }
    Ok(())
}

fn validate_rational(name: &str, r: Rational) -> Result<(), MediaError> {
    if r.num <= 0 || r.den <= 0 {
        return Err(MediaError::InvalidConfig(format!(
            "invalid rational {name}: {}/{}",
            r.num, r.den
        )));
    }
    Ok(())
}

fn to_av_rational(r: Rational) -> ffi::AVRational {
    ffi::AVRational {
        num: r.num,
        den: r.den,
    }
}

fn part_path(out: &Path) -> Result<PathBuf, MediaError> {
    let Some(file_name) = out.file_name() else {
        return Err(MediaError::InvalidOutputPath(out.to_path_buf()));
    };
    if file_name.is_empty() {
        return Err(MediaError::InvalidOutputPath(out.to_path_buf()));
    }
    let mut part_name = file_name.to_os_string();
    part_name.push(".part");
    Ok(out.with_file_name(part_name))
}

fn mux_to_part(clip: &ClipPackets, part: &Path) -> Result<MuxStats, MediaError> {
    let part_str = part
        .to_str()
        .ok_or_else(|| MediaError::InvalidOutputPath(part.to_path_buf()))?;
    let c_url = CString::new(part_str)
        .map_err(|_| MediaError::InvalidOutputPath(part.to_path_buf()))?;

    let mut fmt_ctx: *mut ffi::AVFormatContext = ptr::null_mut();
    // SAFETY: `c_url` and `c"mp4"` are valid NUL-terminated C strings; passing `c_url`
    // populates `(*fmt_ctx).url`, which `movenc`'s `+faststart` second pass requires.
    let alloc_ret = unsafe {
        ffi::avformat_alloc_output_context2(
            &raw mut fmt_ctx,
            ptr::null(),
            c"mp4".as_ptr(),
            c_url.as_ptr(),
        )
    };
    if alloc_ret < 0 || fmt_ctx.is_null() {
        return Err(if alloc_ret < 0 {
            ffmpeg_err("avformat_alloc_output_context2(mp4)", alloc_ret)
        } else {
            MediaError::ComponentNotFound("muxer 'mp4'")
        });
    }

    // SAFETY: `av_packet_alloc` allocates an empty reusable `AVPacket`.
    let pkt = unsafe { ffi::av_packet_alloc() };
    let mut guard = FormatGuard { fmt_ctx, pkt };
    if guard.pkt.is_null() {
        return Err(MediaError::InvalidConfig("av_packet_alloc returned null".into()));
    }

    let origin = clip.video[0].time;
    let ticks_tb = ffi::AVRational {
        num: 1,
        den: Ticks::PER_SECOND as i32,
    };

    // Configure video stream (stream index 0).
    let v_info = &clip.info.video;
    let v_in_tb = to_av_rational(v_info.time_base);
    let v_fps = to_av_rational(v_info.fps);
    let v_inv_fps = ffi::AVRational {
        num: v_fps.den,
        den: v_fps.num,
    };
    // SAFETY: `av_rescale_q` is a pure arithmetic function on `AVRational` values.
    let default_v_dur = unsafe { ffi::av_rescale_q(1, v_inv_fps, v_in_tb) }.max(1);

    // SAFETY: `guard.fmt_ctx` is a valid output context; `avformat_new_stream` appends stream 0.
    let video_stream = unsafe { ffi::avformat_new_stream(guard.fmt_ctx, ptr::null()) };
    if video_stream.is_null() {
        return Err(MediaError::InvalidConfig(
            "avformat_new_stream(video) returned null".into(),
        ));
    }

    let fallback_sps_pps;
    let video_extradata: &[u8] = if !v_info.extradata.is_empty() {
        &v_info.extradata
    } else if v_info.codec == VideoCodec::H264 {
        fallback_sps_pps = extract_h264_annexb_sps_pps(&clip.video[0].data);
        &fallback_sps_pps
    } else {
        &[]
    };

    // SAFETY: `video_stream` and its `codecpar` were allocated by `avformat_new_stream`.
    unsafe {
        (*video_stream).id = 0;
        (*video_stream).time_base = v_in_tb;
        (*video_stream).avg_frame_rate = v_fps;
        (*video_stream).r_frame_rate = v_fps;

        let par = (*video_stream).codecpar;
        (*par).codec_type = ffi::AVMEDIA_TYPE_VIDEO;
        (*par).codec_id = match v_info.codec {
            VideoCodec::H264 => ffi::AV_CODEC_ID_H264,
            VideoCodec::Av1 => ffi::AV_CODEC_ID_AV1,
        };
        (*par).codec_tag = 0;
        (*par).width = v_info.width as i32;
        (*par).height = v_info.height as i32;
        (*par).bit_rate = i64::from(v_info.bitrate);
        (*par).format = ffi::AV_PIX_FMT_NV12;
        (*par).framerate = v_fps;
        (*par).sample_aspect_ratio = ffi::AVRational { num: 1, den: 1 };
        (*par).color_range = ffi::AVCOL_RANGE_MPEG;
        (*par).color_primaries = ffi::AVCOL_PRI_BT709;
        (*par).color_trc = ffi::AVCOL_TRC_BT709;
        (*par).color_space = ffi::AVCOL_SPC_BT709;
        set_codecpar_extradata(par, video_extradata)?;
    }

    // Filter audio packets to `time >= origin` (`clip.video[0].time`).
    let kept_audio: Vec<&Packet> = clip
        .audio
        .iter()
        .map(std::sync::Arc::as_ref)
        .filter(|p| p.time >= origin)
        .collect();

    let mut audio_stream: *mut ffi::AVStream = ptr::null_mut();
    let mut a_in_tb = ffi::AVRational { num: 1, den: 48_000 };
    let mut default_a_dur = 1024i64;

    if let (Some(a_info), false) = (&clip.info.audio, kept_audio.is_empty()) {
        a_in_tb = to_av_rational(a_info.time_base);
        let sample_tb = ffi::AVRational {
            num: 1,
            den: a_info.sample_rate as i32,
        };
        // SAFETY: Pure rational rescale.
        default_a_dur = unsafe { ffi::av_rescale_q(1024, sample_tb, a_in_tb) }.max(1);

        // SAFETY: `guard.fmt_ctx` is valid; creates stream 1 for AAC audio.
        audio_stream = unsafe { ffi::avformat_new_stream(guard.fmt_ctx, ptr::null()) };
        if audio_stream.is_null() {
            return Err(MediaError::InvalidConfig(
                "avformat_new_stream(audio) returned null".into(),
            ));
        }

        // SAFETY: `audio_stream` and its `codecpar` were allocated by `avformat_new_stream`.
        unsafe {
            (*audio_stream).id = 1;
            (*audio_stream).time_base = a_in_tb;

            let par = (*audio_stream).codecpar;
            (*par).codec_type = ffi::AVMEDIA_TYPE_AUDIO;
            (*par).codec_id = match a_info.codec {
                AudioCodec::AacLc => ffi::AV_CODEC_ID_AAC,
            };
            (*par).codec_tag = 0;
            (*par).format = ffi::AV_SAMPLE_FMT_FLTP;
            (*par).sample_rate = a_info.sample_rate as i32;
            ffi::av_channel_layout_default(&raw mut (*par).ch_layout, i32::from(a_info.channels));
            (*par).bit_rate = i64::from(a_info.bitrate);
            (*par).frame_size = 1024;
            (*par).initial_padding = 0;
            (*par).profile = ffi::AV_PROFILE_AAC_LOW as i32;
            set_codecpar_extradata(par, &a_info.extradata)?;
        }
    }

    // Open `<out>.part` for writing.
    // SAFETY: `guard.fmt_ctx` and `c_url` are valid; `AVIO_FLAG_WRITE` opens the file
    // or returns a negative `AVERROR` (e.g. when the parent folder does not exist).
    let io_ret = unsafe {
        ffi::avio_open(
            &raw mut (*guard.fmt_ctx).pb,
            c_url.as_ptr(),
            ffi::AVIO_FLAG_WRITE as i32,
        )
    };
    if io_ret < 0 {
        return Err(ffmpeg_err("avio_open", io_ret));
    }

    // Write MP4 header with `movflags=+faststart`.
    let mut opts: *mut ffi::AVDictionary = ptr::null_mut();
    // SAFETY: Setting dictionary key `movflags=+faststart` and calling `avformat_write_header`,
    // then freeing any remaining dictionary entries regardless of outcome.
    let hdr_ret = unsafe {
        let dict_ret = ffi::av_dict_set(&raw mut opts, c"movflags".as_ptr(), c"+faststart".as_ptr(), 0);
        if dict_ret < 0 {
            ffi::av_dict_free(&raw mut opts);
            return Err(ffmpeg_err("av_dict_set(movflags)", dict_ret));
        }
        let ret = ffi::avformat_write_header(guard.fmt_ctx, &raw mut opts);
        ffi::av_dict_free(&raw mut opts);
        ret
    };
    if hdr_ret < 0 {
        return Err(ffmpeg_err("avformat_write_header", hdr_ret));
    }

    // Read the actual output stream time bases chosen by `movenc`.
    // SAFETY: Streams remain valid for the lifetime of `guard.fmt_ctx`.
    let v_out_tb = unsafe { (*video_stream).time_base };
    let a_out_tb = if !audio_stream.is_null() {
        // SAFETY: `audio_stream` is non-null when audio packets are present.
        unsafe { (*audio_stream).time_base }
    } else {
        a_in_tb
    };

    // Prepare rebased video and audio packets and sort by decode time.
    let mut prepared = Vec::with_capacity(clip.video.len() + kept_audio.len());
    let v0_pts = clip.video[0].pts;
    let mut max_video_end_pts = 0i64;

    for vp in &clip.video {
        let pts_in = vp.pts - v0_pts;
        let dts_in = (vp.dts - v0_pts).min(pts_in);
        let dur_in = if vp.duration > 0 {
            vp.duration
        } else {
            default_v_dur
        };
        max_video_end_pts = max_video_end_pts.max(pts_in + dur_in);
        // SAFETY: Pure rational rescale.
        let sort_ticks = unsafe { ffi::av_rescale_q(dts_in, v_in_tb, ticks_tb) };
        prepared.push(PreparedPacket {
            stream_index: 0,
            packet: vp.as_ref(),
            pts_in,
            dts_in,
            dur_in,
            sort_ticks,
        });
    }

    if !audio_stream.is_null() && !kept_audio.is_empty() {
        let a0 = kept_audio[0];
        let a0_offset_ticks = (a0.time - origin).0.max(0);
        // SAFETY: Pure rational rescale from QPC ticks (`1/10_000_000`) to `a_in_tb`.
        let a0_start_in_tb = unsafe { ffi::av_rescale_q(a0_offset_ticks, ticks_tb, a_in_tb) };

        for ap in &kept_audio {
            let pts_in = a0_start_in_tb + (ap.pts - a0.pts);
            let dts_in = (a0_start_in_tb + (ap.dts - a0.dts)).min(pts_in);
            let dur_in = if ap.duration > 0 {
                ap.duration
            } else {
                default_a_dur
            };
            // SAFETY: Pure rational rescale.
            let sort_ticks = unsafe { ffi::av_rescale_q(dts_in, a_in_tb, ticks_tb) };
            prepared.push(PreparedPacket {
                stream_index: 1,
                packet: ap,
                pts_in,
                dts_in,
                dur_in,
                sort_ticks,
            });
        }
    }

    prepared.sort_by_key(|item| (item.sort_ticks, item.stream_index));

    let in_tbs = [v_in_tb, a_in_tb];
    let out_tbs = [v_out_tb, a_out_tb];
    let mut last_dts: [Option<i64>; 2] = [None, None];

    for item in &prepared {
        let s = item.stream_index;
        let payload = &item.packet.data;

        // SAFETY: `av_new_packet` allocates a refcounted buffer with FFmpeg input padding;
        // `av_interleaved_write_frame` consumes and resets `guard.pkt` on every call.
        let write_ret = unsafe {
            let alloc_pkt_ret = ffi::av_new_packet(guard.pkt, payload.len() as i32);
            if alloc_pkt_ret < 0 {
                return Err(ffmpeg_err("av_new_packet", alloc_pkt_ret));
            }
            if !payload.is_empty() {
                ptr::copy_nonoverlapping(payload.as_ptr(), (*guard.pkt).data, payload.len());
            }

            (*guard.pkt).stream_index = s as i32;
            (*guard.pkt).pts = item.pts_in;
            (*guard.pkt).dts = item.dts_in;
            (*guard.pkt).duration = item.dur_in;
            (*guard.pkt).pos = -1;
            (*guard.pkt).flags = if item.packet.keyframe {
                ffi::AV_PKT_FLAG_KEY as i32
            } else {
                0
            };

            ffi::av_packet_rescale_ts(guard.pkt, in_tbs[s], out_tbs[s]);

            if let Some(prev_dts) = last_dts[s]
                && (*guard.pkt).dts <= prev_dts
            {
                (*guard.pkt).dts = prev_dts + 1;
                if (*guard.pkt).pts < (*guard.pkt).dts {
                    (*guard.pkt).pts = (*guard.pkt).dts;
                }
            }
            last_dts[s] = Some((*guard.pkt).dts);

            ffi::av_interleaved_write_frame(guard.fmt_ctx, guard.pkt)
        };
        if write_ret < 0 {
            return Err(ffmpeg_err("av_interleaved_write_frame", write_ret));
        }
    }

    // Write trailer (executes `+faststart` second pass to move `moov` before `mdat`).
    // SAFETY: Header was written on `guard.fmt_ctx`, so `av_write_trailer` is valid.
    let trailer_ret = unsafe { ffi::av_write_trailer(guard.fmt_ctx) };
    if trailer_ret < 0 {
        return Err(ffmpeg_err("av_write_trailer", trailer_ret));
    }

    // Close the file handle before renaming on Windows.
    guard.close_io()?;

    // SAFETY: Pure rational rescale for clip duration in `Ticks`.
    let duration_ticks = unsafe { ffi::av_rescale_q(max_video_end_pts, v_in_tb, ticks_tb) };

    Ok(MuxStats {
        bytes: 0,
        duration: Ticks(duration_ticks.max(0)),
        video_packets: clip.video.len(),
        audio_packets: if audio_stream.is_null() {
            0
        } else {
            kept_audio.len()
        },
    })
}

/// Copies `data` into `(*par).extradata` with `AV_INPUT_BUFFER_PADDING_SIZE` zero padding.
///
/// # Safety
/// `par` must be a valid, uniquely owned `*mut AVCodecParameters`.
unsafe fn set_codecpar_extradata(
    par: *mut ffi::AVCodecParameters,
    data: &[u8],
) -> Result<(), MediaError> {
    if data.is_empty() {
        return Ok(());
    }
    let alloc_len = data.len() + ffi::AV_INPUT_BUFFER_PADDING_SIZE as usize;
    // SAFETY: `av_mallocz` allocates zero-initialized memory compatible with `av_free`.
    let buf = unsafe { ffi::av_mallocz(alloc_len) }.cast::<u8>();
    if buf.is_null() {
        return Err(MediaError::InvalidConfig(
            "av_mallocz failed for codecpar extradata".into(),
        ));
    }
    // SAFETY: Caller guarantees `par` is valid; `buf` has `data.len()` writable bytes.
    unsafe {
        if !(*par).extradata.is_null() {
            ffi::av_free((*par).extradata.cast());
        }
        ptr::copy_nonoverlapping(data.as_ptr(), buf, data.len());
        (*par).extradata = buf;
        (*par).extradata_size = data.len() as i32;
    }
    Ok(())
}

/// Scans an H.264 Annex B byte stream and extracts SPS (type 7) and PPS (type 8) NAL units.
fn extract_h264_annexb_sps_pps(data: &[u8]) -> Vec<u8> {
    let mut starts = Vec::new();
    let mut i = 0;
    while i + 3 <= data.len() {
        if data[i] == 0 && data[i + 1] == 0 {
            if i + 4 <= data.len() && data[i + 2] == 0 && data[i + 3] == 1 {
                starts.push((i, i + 4));
                i += 4;
                continue;
            }
            if data[i + 2] == 1 {
                starts.push((i, i + 3));
                i += 3;
                continue;
            }
        }
        i += 1;
    }

    let mut out = Vec::new();
    for (idx, &(_, payload_start)) in starts.iter().enumerate() {
        let payload_end = starts
            .get(idx + 1)
            .map_or(data.len(), |&(next_sc, _)| next_sc);
        if payload_start < payload_end {
            let nal_type = data[payload_start] & 0x1F;
            if nal_type == 7 || nal_type == 8 {
                out.extend_from_slice(&[0, 0, 0, 1]);
                out.extend_from_slice(&data[payload_start..payload_end]);
            }
        }
    }
    out
}
