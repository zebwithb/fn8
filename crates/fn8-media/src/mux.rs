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

pub(crate) struct FormatGuard {
    pub(crate) fmt_ctx: *mut ffi::AVFormatContext,
    pub(crate) pkt: *mut ffi::AVPacket,
}

impl FormatGuard {
    pub(crate) fn close_io(&mut self) -> Result<(), MediaError> {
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

/// Muxes `clip` into a fast-start MP4 (`moov` before `mdat`) at `out`.
///
/// Writes `<out>.part` first and renames it to `out` when it is complete. Uses
/// `clip.video[0].time` as time zero for both streams and drops audio packets with
/// `time < clip.video[0].time`. On an error, no `<out>.part` remains and `out` is not
/// written.
pub fn mux_clip(clip: &ClipPackets, out: &Path) -> Result<MuxStats, MediaError> {
    let part = part_path(out)?;
    with_part_cleanup(&part, || {
        let stats = write_part(clip, &part)?;
        rename_part(&part, out)?;
        Ok(stats)
    })
}

/// Muxes `clip` to `out` and makes the file fit `limit_bytes` if it can.
///
/// Before writing to disk, removes leading GOPs in memory while a strict lower bound of the
/// MP4 file size already exceeds `limit_bytes` (at most [`MAX_GOPS_DROPPED`] times). Then
/// muxes to `<out>.part` and, if the actual file is still larger than `limit_bytes`, drops
/// additional oldest GOPs and re-muxes up to [`MAX_GOPS_DROPPED`] total drops. Only the last
/// attempt is renamed to `out`. If the file is still too large after the last attempt, or no
/// GOP is left to remove, `out` holds the last attempt and `over_limit` is `true`. On an
/// error, no `<out>.part` remains and `out` is not written.
pub fn save_within_limit(
    mut clip: ClipPackets,
    out: &Path,
    limit_bytes: u64,
) -> Result<SaveOutcome, MediaError> {
    validate_clip(&clip)?;
    let part = part_path(out)?;
    with_part_cleanup(&part, || {
        let mut gops_dropped = 0u32;
        while gops_dropped < MAX_GOPS_DROPPED && strict_min_mp4_bytes(&clip) > limit_bytes {
            let Some(next_key) = clip.video.iter().skip(1).position(|p| p.keyframe) else {
                break;
            };
            clip.video.drain(..=next_key);
            gops_dropped += 1;
        }
        let mut stats = write_part(&clip, &part)?;
        while stats.bytes > limit_bytes && gops_dropped < MAX_GOPS_DROPPED {
            let Some(next_key) = clip.video.iter().skip(1).position(|p| p.keyframe) else {
                break;
            };
            clip.video.drain(..=next_key);
            gops_dropped += 1;
            stats = write_part(&clip, &part)?;
        }
        rename_part(&part, out)?;
        Ok(SaveOutcome {
            bytes: stats.bytes,
            duration: stats.duration,
            gops_dropped,
            over_limit: stats.bytes > limit_bytes,
        })
    })
}

/// Strict lower bound on the final MP4 file size for `clip` in bytes.
///
/// Never overestimates the real MP4 size: every kept video packet contributes its payload
/// (minus 2 bytes for a possible stripped AV1 temporal delimiter OBU) plus 4 bytes in `stsz`,
/// and every kept audio packet (`time >= clip.video[0].time`) contributes its payload plus
/// 4 bytes in `stsz`. Fixed MP4 container headers (`ftyp`, `mdat`, `moov`/`trak`/`stsd`) are
/// omitted so this bound stays strictly below the actual written file size.
fn strict_min_mp4_bytes(clip: &ClipPackets) -> u64 {
    let Some(first_video) = clip.video.first() else {
        return 0;
    };
    let origin = first_video.time;
    let video_per_pkt_net: u64 = match clip.info.video.codec {
        VideoCodec::H264 => 4, // 4-byte stsz entry
        VideoCodec::Av1 => 2,  // 4-byte stsz entry minus up to 2-byte stripped temporal delimiter
    };
    let video_bytes: u64 = clip
        .video
        .iter()
        .map(|p| p.data.len() as u64 + video_per_pkt_net)
        .sum();
    let audio_bytes: u64 = if clip.info.audio.is_some() {
        clip.audio
            .iter()
            .filter(|p| p.time >= origin)
            .map(|p| p.data.len() as u64 + 4)
            .sum()
    } else {
        0
    };
    video_bytes.saturating_add(audio_bytes)
}

/// Runs `work`. If it fails, removes `part` so that no partial file remains.
pub(crate) fn with_part_cleanup<T>(
    part: &Path,
    work: impl FnOnce() -> Result<T, MediaError>,
) -> Result<T, MediaError> {
    let result = work();
    if result.is_err() {
        // The file may not exist (for example when the folder does not exist).
        let _ = std::fs::remove_file(part);
    }
    result
}

/// Validates `clip`, muxes it to `part` and measures the closed file.
fn write_part(clip: &ClipPackets, part: &Path) -> Result<MuxStats, MediaError> {
    validate_clip(clip)?;
    let mut stats = mux_to_part(clip, part)?;
    stats.bytes = std::fs::metadata(part)
        .map_err(|source| MediaError::Io {
            path: part.to_path_buf(),
            source,
        })?
        .len();
    Ok(stats)
}

pub(crate) fn rename_part(part: &Path, out: &Path) -> Result<(), MediaError> {
    std::fs::rename(part, out).map_err(|source| MediaError::Io {
        path: out.to_path_buf(),
        source,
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

pub(crate) fn to_av_rational(r: Rational) -> ffi::AVRational {
    ffi::AVRational {
        num: r.num,
        den: r.den,
    }
}

pub(crate) fn part_path(out: &Path) -> Result<PathBuf, MediaError> {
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

/// Fast-start layout strategy for [`mux_to_part_with_mode`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FastStartMode {
    /// Reserve exact estimated `moov` space at the front so `av_write_trailer` writes `moov`
    /// in place with zero file copy.
    ReservedMoov(usize),
    /// Classic two-pass `+faststart` fallback when the reserved space was too small.
    TwoPassFaststart,
}

/// Builds and sorts rebased video and audio packets in decode order across streams, with
/// monotonic per-stream decode timestamps (`dts_in`) verified.
fn prepare_packets<'a>(
    clip: &'a ClipPackets,
    kept_audio: &[&'a Packet],
    v_in_tb: ffi::AVRational,
    default_v_dur: i64,
    has_audio: bool,
    a_in_tb: ffi::AVRational,
    default_a_dur: i64,
) -> (Vec<PreparedPacket<'a>>, i64) {
    let origin = clip.video[0].time;
    let ticks_tb = ffi::AVRational {
        num: 1,
        den: Ticks::PER_SECOND as i32,
    };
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

    if has_audio && !kept_audio.is_empty() {
        let a0 = kept_audio[0];
        let a0_offset_ticks = (a0.time - origin).0.max(0);
        // SAFETY: Pure rational rescale from QPC ticks (`1/10_000_000`) to `a_in_tb`.
        let a0_start_in_tb = unsafe { ffi::av_rescale_q(a0_offset_ticks, ticks_tb, a_in_tb) };

        for ap in kept_audio {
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

    prepared.sort_by_key(|item| (item.sort_ticks, item.stream_index, item.dts_in));
    (prepared, max_video_end_pts)
}

/// Estimates the `moov` atom size for `prepared` plus a 4 KB safety cushion (keeping unused
/// `free` padding well below 16 KB while preventing `ENOSPC` during `av_write_trailer`).
fn estimate_reserved_moov_size(
    prepared: &[PreparedPacket<'_>],
    video_extradata_len: usize,
    audio_extradata_len: usize,
    has_audio: bool,
) -> usize {
    let mut pkt_count = [0usize; 2];
    let mut keyframes = 0usize;
    let mut stts_runs = [0usize; 2];
    let mut last_dur: [Option<i64>; 2] = [None, None];
    let mut ctts_runs = 0usize;
    let mut has_ctts = false;
    let mut last_ctts: Option<i64> = None;
    let mut chunks = [0usize; 2];
    let mut stsc_entries = [0usize; 2];
    let mut last_chunk_len: [Option<usize>; 2] = [None, None];
    let mut cur_stream: Option<usize> = None;
    let mut cur_run_len = 0usize;
    let mut payload_bytes = 0u64;

    let flush_run = |stream: usize,
                     run_len: usize,
                     chunks: &mut [usize; 2],
                     stsc_entries: &mut [usize; 2],
                     last_chunk_len: &mut [Option<usize>; 2]| {
        chunks[stream] += 1;
        if last_chunk_len[stream] != Some(run_len) {
            stsc_entries[stream] += 1;
            last_chunk_len[stream] = Some(run_len);
        }
    };

    for item in prepared {
        let s = item.stream_index;
        pkt_count[s] += 1;
        payload_bytes = payload_bytes.saturating_add(item.packet.data.len() as u64);
        if s == 0 {
            if item.packet.keyframe {
                keyframes += 1;
            }
            let offset = item.pts_in - item.dts_in;
            if offset != 0 {
                has_ctts = true;
            }
            if last_ctts != Some(offset) {
                ctts_runs += 1;
                last_ctts = Some(offset);
            }
        }
        if last_dur[s] != Some(item.dur_in) {
            stts_runs[s] += 1;
            last_dur[s] = Some(item.dur_in);
        }
        if cur_stream == Some(s) {
            cur_run_len += 1;
        } else {
            if let Some(prev_s) = cur_stream {
                flush_run(
                    prev_s,
                    cur_run_len,
                    &mut chunks,
                    &mut stsc_entries,
                    &mut last_chunk_len,
                );
            }
            cur_stream = Some(s);
            cur_run_len = 1;
        }
    }
    if let Some(prev_s) = cur_stream {
        flush_run(
            prev_s,
            cur_run_len,
            &mut chunks,
            &mut stsc_entries,
            &mut last_chunk_len,
        );
    }

    // Use 8-byte `co64` entries only if payload nears the 32-bit MP4 offset limit.
    let co_entry = if payload_bytes >= 3_500_000_000 { 8 } else { 4 };
    let fixed_boxes = 1_536usize + video_extradata_len + audio_extradata_len;
    let video_tables = 4 * pkt_count[0]
        + 4 * keyframes
        + 8 * stts_runs[0]
        + if has_ctts { 8 * ctts_runs } else { 0 }
        + 12 * stsc_entries[0]
        + co_entry * chunks[0];
    let audio_tables = if has_audio {
        4 * pkt_count[1] + 8 * stts_runs[1] + 12 * stsc_entries[1] + co_entry * chunks[1]
    } else {
        0
    };
    // 4 KB cushion: guarantees `reserved - actual >= 8` (for the `free` box header) while
    // keeping unused padding well under 16 KB.
    let margin = 4_096usize;
    fixed_boxes + video_tables + audio_tables + margin
}

fn mux_to_part(clip: &ClipPackets, part: &Path) -> Result<MuxStats, MediaError> {
    let origin = clip.video[0].time;
    let v_info = &clip.info.video;
    let v_in_tb = to_av_rational(v_info.time_base);
    let v_fps = to_av_rational(v_info.fps);
    let v_inv_fps = ffi::AVRational {
        num: v_fps.den,
        den: v_fps.num,
    };
    // SAFETY: `av_rescale_q` is a pure arithmetic function on `AVRational` values.
    let default_v_dur = unsafe { ffi::av_rescale_q(1, v_inv_fps, v_in_tb) }.max(1);

    let kept_audio: Vec<&Packet> = clip
        .audio
        .iter()
        .map(std::sync::Arc::as_ref)
        .filter(|p| p.time >= origin)
        .collect();
    let has_audio = clip.info.audio.is_some() && !kept_audio.is_empty();
    let (a_in_tb, default_a_dur, a_extradata_len) = match (&clip.info.audio, has_audio) {
        (Some(a_info), true) => {
            let tb = to_av_rational(a_info.time_base);
            let sample_tb = ffi::AVRational {
                num: 1,
                den: a_info.sample_rate as i32,
            };
            // SAFETY: Pure rational rescale.
            let dur = unsafe { ffi::av_rescale_q(1024, sample_tb, tb) }.max(1);
            (tb, dur, a_info.extradata.len())
        }
        _ => (
            ffi::AVRational {
                num: 1,
                den: 48_000,
            },
            1024,
            0,
        ),
    };

    let (prepared, max_video_end_pts) = prepare_packets(
        clip,
        &kept_audio,
        v_in_tb,
        default_v_dur,
        has_audio,
        a_in_tb,
        default_a_dur,
    );
    let reserved = estimate_reserved_moov_size(
        &prepared,
        v_info.extradata.len(),
        a_extradata_len,
        has_audio,
    );

    match mux_prepared_to_part(
        clip,
        &prepared,
        max_video_end_pts,
        v_in_tb,
        has_audio,
        a_in_tb,
        kept_audio.len(),
        part,
        FastStartMode::ReservedMoov(reserved),
    ) {
        Ok(stats) => Ok(stats),
        Err(err) => {
            tracing::warn!(
                "reserved_moov_size ({reserved} B) failed ({err}); falling back to +faststart"
            );
            mux_prepared_to_part(
                clip,
                &prepared,
                max_video_end_pts,
                v_in_tb,
                has_audio,
                a_in_tb,
                kept_audio.len(),
                part,
                FastStartMode::TwoPassFaststart,
            )
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn mux_prepared_to_part(
    clip: &ClipPackets,
    prepared: &[PreparedPacket<'_>],
    max_video_end_pts: i64,
    v_in_tb: ffi::AVRational,
    has_audio: bool,
    a_in_tb: ffi::AVRational,
    kept_audio_len: usize,
    part: &Path,
    mode: FastStartMode,
) -> Result<MuxStats, MediaError> {
    let part_str = part
        .to_str()
        .ok_or_else(|| MediaError::InvalidOutputPath(part.to_path_buf()))?;
    let c_url =
        CString::new(part_str).map_err(|_| MediaError::InvalidOutputPath(part.to_path_buf()))?;

    let mut fmt_ctx: *mut ffi::AVFormatContext = ptr::null_mut();
    // SAFETY: `c_url` and `c"mp4"` are valid NUL-terminated C strings; passing `c_url`
    // populates `(*fmt_ctx).url`, which `movenc`'s `+faststart` fallback requires.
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
        return Err(MediaError::InvalidConfig(
            "av_packet_alloc returned null".into(),
        ));
    }

    let ticks_tb = ffi::AVRational {
        num: 1,
        den: Ticks::PER_SECOND as i32,
    };

    // Configure video stream (stream index 0).
    let v_info = &clip.info.video;
    let v_fps = to_av_rational(v_info.fps);

    // SAFETY: `guard.fmt_ctx` is a valid output context; `avformat_new_stream` appends stream 0.
    let video_stream = unsafe { ffi::avformat_new_stream(guard.fmt_ctx, ptr::null()) };
    if video_stream.is_null() {
        return Err(MediaError::InvalidConfig(
            "avformat_new_stream(video) returned null".into(),
        ));
    }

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
        set_codecpar_extradata(par, &v_info.extradata)?;
    }

    let mut audio_stream: *mut ffi::AVStream = ptr::null_mut();
    if let (Some(a_info), true) = (&clip.info.audio, has_audio) {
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

    // Write MP4 header with either single-pass `reserved_moov_size` or `+faststart` fallback.
    let mut opts: *mut ffi::AVDictionary = ptr::null_mut();
    let reserved_cstr = match mode {
        FastStartMode::ReservedMoov(bytes) => Some(
            CString::new(bytes.to_string())
                .map_err(|_| MediaError::InvalidConfig("invalid reserved_moov_size".into()))?,
        ),
        FastStartMode::TwoPassFaststart => None,
    };
    // SAFETY: Setting dictionary key and calling `avformat_write_header`, then freeing any
    // remaining dictionary entries regardless of outcome.
    let hdr_ret = unsafe {
        let dict_ret = match &reserved_cstr {
            Some(val) => ffi::av_dict_set(&raw mut opts, c"moov_size".as_ptr(), val.as_ptr(), 0),
            None => ffi::av_dict_set(
                &raw mut opts,
                c"movflags".as_ptr(),
                c"+faststart".as_ptr(),
                0,
            ),
        };
        if dict_ret < 0 {
            ffi::av_dict_free(&raw mut opts);
            return Err(ffmpeg_err("av_dict_set", dict_ret));
        }
        let ret = ffi::avformat_write_header(guard.fmt_ctx, &raw mut opts);
        let unconsumed = !opts.is_null();
        ffi::av_dict_free(&raw mut opts);
        if ret >= 0 && unconsumed && reserved_cstr.is_some() {
            return Err(MediaError::InvalidConfig(
                "mp4 muxer did not recognize option 'moov_size'".into(),
            ));
        }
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

    let in_tbs = [v_in_tb, a_in_tb];
    let out_tbs = [v_out_tb, a_out_tb];
    let mut last_dts: [Option<i64>; 2] = [None, None];

    for item in prepared {
        let s = item.stream_index;
        let payload = &item.packet.data;

        // SAFETY: `av_new_packet` allocates a refcounted buffer with FFmpeg input padding.
        // `prepared` is already sorted in decode order across streams and `last_dts` enforces
        // strictly increasing per-stream DTS, so `av_write_frame` avoids internal interleaver
        // buffering; `av_packet_unref` releases the packet buffer after every call.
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

            let ret = ffi::av_write_frame(guard.fmt_ctx, guard.pkt);
            ffi::av_packet_unref(guard.pkt);
            ret
        };
        if write_ret < 0 {
            return Err(ffmpeg_err("av_write_frame", write_ret));
        }
    }

    // Write trailer (writes `moov` directly into the reserved front space, or runs the
    // `+faststart` second pass when in fallback mode).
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
            kept_audio_len
        },
    })
}

/// Copies `data` into `(*par).extradata` with `AV_INPUT_BUFFER_PADDING_SIZE` zero padding.
///
/// # Safety
/// `par` must be a valid, uniquely owned `*mut AVCodecParameters`.
pub(crate) unsafe fn set_codecpar_extradata(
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

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use bytes::Bytes;
    use fn8_types::media::{AudioStreamInfo, StreamInfo, StreamKind, VideoStreamInfo};

    use super::*;

    fn synthetic_packet(
        stream: StreamKind,
        pts: i64,
        dts: i64,
        duration: i64,
        keyframe: bool,
        time: Ticks,
        payload_len: usize,
    ) -> Arc<Packet> {
        Arc::new(Packet {
            stream,
            data: Bytes::from(vec![0xAAu8; payload_len]),
            pts,
            dts,
            duration,
            keyframe,
            time,
        })
    }

    /// Decision 4.3: `prepare_packets` always produces packets in non-decreasing decode order
    /// for each stream (even when input packets share the same rounded QPC tick or arrive with
    /// interleaved audio), so `av_write_frame` with per-stream strict DTS clamping is safe.
    #[test]
    fn prepared_packets_are_in_decode_order_per_stream() {
        let t0 = Ticks::from_secs(100);
        let v_tb = Rational::new(1, 60);
        let a_tb = Rational::new(1, 48_000);

        // Video packets including a pair that shares the same rounded tick, plus interleaved audio.
        let video = vec![
            synthetic_packet(StreamKind::Video, 0, 0, 1, true, t0, 100),
            synthetic_packet(StreamKind::Video, 2, 2, 1, false, t0 + Ticks(333_333), 50),
            synthetic_packet(StreamKind::Video, 1, 1, 1, false, t0 + Ticks(166_666), 50),
            synthetic_packet(StreamKind::Video, 3, 3, 1, false, t0 + Ticks(500_000), 50),
        ];
        let audio = vec![
            synthetic_packet(StreamKind::Audio, 0, 0, 1024, true, t0 + Ticks(100_000), 40),
            synthetic_packet(
                StreamKind::Audio,
                2048,
                2048,
                1024,
                true,
                t0 + Ticks(526_666),
                40,
            ),
            synthetic_packet(
                StreamKind::Audio,
                1024,
                1024,
                1024,
                true,
                t0 + Ticks(313_333),
                40,
            ),
        ];
        let clip = ClipPackets {
            info: StreamInfo {
                video: VideoStreamInfo {
                    codec: VideoCodec::H264,
                    width: 1920,
                    height: 1080,
                    fps: Rational::new(60, 1),
                    time_base: v_tb,
                    extradata: Bytes::new(),
                    bitrate: 5_000_000,
                },
                audio: Some(AudioStreamInfo {
                    codec: AudioCodec::AacLc,
                    sample_rate: 48_000,
                    channels: 2,
                    time_base: a_tb,
                    extradata: Bytes::new(),
                    bitrate: 128_000,
                }),
            },
            video,
            audio,
        };
        let kept_audio: Vec<&Packet> = clip.audio.iter().map(Arc::as_ref).collect();
        let (prepared, max_end) = prepare_packets(
            &clip,
            &kept_audio,
            to_av_rational(v_tb),
            1,
            true,
            to_av_rational(a_tb),
            1024,
        );
        assert_eq!(prepared.len(), 7);
        assert_eq!(max_end, 4);

        let mut prev_global_ticks = i64::MIN;
        let mut prev_stream_dts = [i64::MIN; 2];
        for item in &prepared {
            assert!(
                item.sort_ticks >= prev_global_ticks,
                "global sort order broken: {} < {}",
                item.sort_ticks,
                prev_global_ticks
            );
            prev_global_ticks = item.sort_ticks;
            assert!(
                item.dts_in >= prev_stream_dts[item.stream_index],
                "stream {} decode order broken: {} < {}",
                item.stream_index,
                item.dts_in,
                prev_stream_dts[item.stream_index]
            );
            prev_stream_dts[item.stream_index] = item.dts_in;
        }
    }

    /// Decision 4.1: `strict_min_mp4_bytes` accounts for both video and kept audio payloads
    /// and strictly drops as leading GOPs are removed.
    #[test]
    fn strict_min_mp4_bytes_tracks_kept_payloads() {
        let t0 = Ticks::from_secs(10);
        let mut clip = ClipPackets {
            info: StreamInfo {
                video: VideoStreamInfo {
                    codec: VideoCodec::H264,
                    width: 1920,
                    height: 1080,
                    fps: Rational::new(60, 1),
                    time_base: Rational::new(1, 60),
                    extradata: Bytes::new(),
                    bitrate: 5_000_000,
                },
                audio: Some(AudioStreamInfo {
                    codec: AudioCodec::AacLc,
                    sample_rate: 48_000,
                    channels: 2,
                    time_base: Rational::new(1, 48_000),
                    extradata: Bytes::new(),
                    bitrate: 128_000,
                }),
            },
            video: vec![
                synthetic_packet(StreamKind::Video, 0, 0, 1, true, t0, 1_000),
                synthetic_packet(StreamKind::Video, 1, 1, 1, false, t0 + Ticks(166_666), 500),
                synthetic_packet(
                    StreamKind::Video,
                    60,
                    60,
                    1,
                    true,
                    t0 + Ticks::from_secs(1),
                    800,
                ),
            ],
            audio: vec![
                synthetic_packet(StreamKind::Audio, 0, 0, 1024, true, t0 - Ticks(100), 200),
                synthetic_packet(StreamKind::Audio, 1024, 1024, 1024, true, t0, 300),
                synthetic_packet(
                    StreamKind::Audio,
                    48_000,
                    48_000,
                    1024,
                    true,
                    t0 + Ticks::from_secs(1),
                    400,
                ),
            ],
        };
        // Audio packet before t0 is ignored; video (1000+500+800 + 3*4) + audio (300+400 + 2*4).
        assert_eq!(strict_min_mp4_bytes(&clip), 2312 + 708);
        // After dropping first GOP (origin becomes t0 + 1 s), only the last video & audio remain.
        clip.video.drain(..2);
        assert_eq!(strict_min_mp4_bytes(&clip), 804 + 404);
    }
}
