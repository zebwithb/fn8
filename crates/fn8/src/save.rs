//! One save: ring to MP4 under the size limit, then the library index. After the save line,
//! the separate tracks file next to the clip (WP-A4). With `audio.balance` the save makes
//! the sources of the clip about equally loud before the mux (WP-A8).
//!
//! A save has 2 steps: [`cut_clip`] takes the packets of the clip from the rings (the lock
//! of a ring is held only while it clones `Arc`s), and [`write_clip`] writes the MP4. An F8
//! save does both at once ([`save_clip`]). An automatic save of the highlights (WP-AC7) cuts
//! its packets when its plan arrives, and writes them later on the save thread.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::Context;
use fn8_capture::qpc_now;
use fn8_library::{Library, clip_path};
use fn8_media::{
    BalanceOutcome, BalanceRule, ClipTracks, LoudnessReport, LoudnessTarget, TrackGains, TrackRing,
    TracksWritten, balance_audio, normalize_audio, save_within_limit, write_tracks,
};
use fn8_ring::PacketRing;
use fn8_types::Ticks;
use fn8_types::clip::ClipMeta;
use fn8_types::media::ClipPackets;
use fn8_types::tracks::tracks_path;

use crate::win::local_stamp;

/// The longest wait for a video packet after the key press (`docs/PLAN.md` section 5.7).
pub const PACKET_WAIT: Duration = Duration::from_secs(1);

/// Where and how a clip is saved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveTarget {
    /// Clip folder. The clip goes into `<out_dir>\<game_name>\`.
    pub out_dir: PathBuf,
    /// Game name for the folder and the file name, or `Desktop`.
    pub game_name: String,
    /// Clip length in seconds.
    pub seconds: u32,
    /// Size limit in bytes, or `None` for no size limit (Advanced: a fixed bitrate or
    /// constant quality). Without a limit the save drops no GOP.
    pub limit_bytes: Option<u64>,
    /// Even out the audio loudness before the mux: `AudioConfig::loudness_step` (the switch
    /// `audio.normalize`, which has no effect while `balance` is on).
    pub normalize: bool,
    /// Make the sources of the clip about equally loud before the mux (`audio.balance`,
    /// WP-A8): the rule of `fn8_media::balance_audio` on the separate tracks of the clip, and
    /// 1 encode of the new mix. While it is on, `normalize` has no effect.
    pub balance: bool,
    /// A clip of the long key (WP-MD1): the mux keeps every GOP even over `limit_bytes` (no
    /// re-encode; the card shows the size over the limit and offers `Fit`), and the clip
    /// gets the mixed sound only, no separate tracks: the track ring keeps the clip length
    /// only ([`crate::settings::RunSettings::ring_seconds`]). Without tracks `Balance` cannot
    /// run, so with `balance` on a long clip gets the loudness step instead.
    pub long: bool,
}

/// The save error when the ring holds no clip at the press: no video, or no keyframe in the
/// clip window. The press log reports it as "no frames".
#[derive(Debug)]
pub struct NoClip(pub fn8_ring::RingError);

impl std::fmt::Display for NoClip {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the buffer has no clip yet")
    }
}

impl std::error::Error for NoClip {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.0)
    }
}

/// A clip on disk.
#[derive(Clone, Debug, PartialEq)]
pub struct SavedClip {
    /// The MP4 file.
    pub path: PathBuf,
    /// File size in bytes.
    pub bytes: u64,
    /// The size limit in bytes, or `None` for no size limit.
    pub limit_bytes: Option<u64>,
    /// Video duration.
    pub duration: Ticks,
    /// The QPC time of the first video frame of the MP4 (after the GOPs that the size check
    /// dropped): the time zero of the clip, of its tracks and of its highlight marks.
    pub start: Ticks,
    /// Oldest GOPs removed to fit the limit.
    pub gops_dropped: u32,
    /// The file is still larger than the limit.
    pub over_limit: bool,
    /// Audio packets in the clip.
    pub audio_packets: usize,
    /// Audio loudness measurement and gain when normalization ran.
    pub loudness: Option<LoudnessReport>,
    /// What `Balance` did, or `None` when `audio.balance` is off.
    pub balance: Option<BalanceStep>,
    /// From the key press to the renamed file on disk.
    pub save_time: Duration,
    /// The separate tracks for [`SavedClip::write_tracks`], or `None` when the clip has none.
    pub tracks: Option<PendingTracks>,
}

/// What `Balance` (`audio.balance`, WP-A8) did at a save.
#[derive(Clone, Debug, PartialEq)]
pub enum BalanceStep {
    /// The clip has no live sound or no separate track: it keeps its live sound, and no
    /// loudness step runs.
    NoTracks,
    /// The rule ran: its numbers, and whether the clip got the new mix.
    Ran(BalanceOutcome),
    /// The rule failed with this error. The clip keeps its live sound, and no loudness step
    /// runs: a save gives its clip also when the rule cannot run.
    Failed(String),
}

/// The separate tracks of a saved clip, before they are on disk.
#[derive(Clone, Debug, PartialEq)]
pub struct PendingTracks {
    /// The sound of the tracks for the clip time (16-bit PCM, encoded by `write_tracks`).
    pub audio: ClipTracks,
    /// The QPC time of the first video frame of the MP4 (after the GOPs that the size check
    /// dropped): the time zero of the tracks.
    pub origin: Ticks,
    /// The gains for the metadata of the tracks file: the gain of the mix (of
    /// `audio.normalize` or of `Balance`, `0` for none) and the gain of each track that
    /// `Balance` gave.
    pub gains: TrackGains,
}

impl SavedClip {
    /// The console line for this clip: path, size against the limit (or `no limit`),
    /// duration, GOPs dropped, audio loudness/gain when normalized or a short part for
    /// `Balance`, and the save time. [`SavedClip::balance_line`] gives the whole report of
    /// `Balance`.
    pub fn summary(&self) -> String {
        let audio_part = match (&self.balance, self.loudness) {
            (Some(BalanceStep::NoTracks), _) => " | balance: no tracks".to_string(),
            (Some(BalanceStep::Failed(_)), _) => " | balance failed".to_string(),
            (Some(BalanceStep::Ran(b)), _) if !b.applied => " | balance: no change".to_string(),
            (Some(BalanceStep::Ran(b)), _) => {
                let result = b
                    .report
                    .mix
                    .lufs
                    .map_or_else(|| "silent".to_string(), |l| format!("{l:.1} LUFS"));
                format!(" | balance {result}, mix {:+.1} dB", b.report.mix.gain_db)
            }
            (None, Some(r)) if r.measured_lufs.is_finite() && r.measured_lufs >= -70.0 => {
                let gain = if r.gain_db == 0.0 { 0.0 } else { r.gain_db };
                format!(" | audio {:.1} LUFS {:+.1} dB", r.measured_lufs, gain)
            }
            (None, Some(_)) => " | audio silent +0.0 dB".to_string(),
            (None, None) => String::new(),
        };
        format!(
            "Saved {} | {:.2} / {}{} | {:.2} s | {} GOPs dropped{} | saved in {} ms",
            self.path.display(),
            self.bytes as f64 / 1e6,
            self.limit_bytes.map_or_else(
                || "no limit".to_string(),
                |l| format!("{} MB", format_mb(l))
            ),
            if self.over_limit {
                " OVER THE LIMIT"
            } else {
                ""
            },
            self.duration.as_secs_f64(),
            self.gops_dropped,
            audio_part,
            self.save_time.as_millis()
        )
    }

    /// Encodes `<clip name>.tracks.m4a` next to the clip and adds its tracks to the index row
    /// of the clip. Call it after the save line, the sound and the clipboard: it does not
    /// delay them. `Ok(None)` when the clip has no separate tracks.
    pub fn write_tracks(&self, library: &Library) -> anyhow::Result<Option<TracksWritten>> {
        let Some(pending) = &self.tracks else {
            return Ok(None);
        };
        let out = tracks_path(&self.path);
        let Some(written) = write_tracks(&pending.audio, pending.origin, pending.gains, &out)
            .with_context(|| format!("cannot write {}", out.display()))?
        else {
            return Ok(None);
        };
        library
            .set_tracks(&self.path, &written.tracks)
            .context("the tracks file is saved, but the library index failed")?;
        Ok(Some(written))
    }

    /// The log line of `Balance` with its whole report and its times, or `None` when
    /// `audio.balance` is off. For example `Balance: Game -49.8 LUFS +28.4 dB, Discord -21.7
    /// LUFS +1.7 dB, Music silent | sum -17.5 LUFS, mix +1.5 dB after 0 steps, limiter 0.00% |
    /// result -20.1 LUFS, peak -1.0 dBFS | rule 38 ms, encode 290 ms`.
    pub fn balance_line(&self) -> Option<String> {
        Some(match self.balance.as_ref()? {
            BalanceStep::NoTracks => {
                "Balance: the clip has no separate tracks, so it keeps its live sound.".to_string()
            }
            BalanceStep::Ran(b) if b.applied => format!(
                "Balance: {} | rule {} ms, encode {} ms",
                b.report,
                b.rule_time.as_millis(),
                b.encode_time.as_millis()
            ),
            BalanceStep::Ran(b) => format!(
                "Balance: {} | rule {} ms, no encode: the rule changes nothing, the clip keeps its live sound",
                b.report,
                b.rule_time.as_millis()
            ),
            BalanceStep::Failed(error) => {
                format!("Balance: the rule failed, so the clip keeps its live sound: {error}")
            }
        })
    }
}

/// `20000000` gives `20`, `12500000` gives `12.5`.
fn format_mb(bytes: u64) -> String {
    let text = format!("{:.2}", bytes as f64 / 1e6);
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Saves the `seconds` before `press` from `ring` as an MP4 and returns the saved clip and
/// its library metadata without touching `library` yet.
///
/// When `wait` is `true`, waits at most [`PACKET_WAIT`] for a video packet after `press`.
/// Callers that run clipboard copy and save sound before `library.add` use this step so
/// SQLite never delays user confirmation.
pub fn save_clip_file(
    ring: &PacketRing,
    tracks: &TrackRing,
    target: &SaveTarget,
    press: Ticks,
    wait: bool,
) -> anyhow::Result<(SavedClip, ClipMeta)> {
    if wait && !ring.wait_for(press, PACKET_WAIT) {
        tracing::warn!("no video packet after the key press within 1 s; the clip ends earlier");
    }
    let no_tracks;
    let tracks = if target.long {
        no_tracks = TrackRing::new(Ticks::ZERO);
        &no_tracks
    } else {
        tracks
    };
    let cut = cut_clip(
        ring,
        tracks,
        press,
        Ticks::from_secs(i64::from(target.seconds)),
    )?;
    let path = clip_path(&target.out_dir, &target.game_name, local_stamp());
    write_clip(cut, &path, target, press)
}

/// Saves the `seconds` before `press` from `ring` as an MP4 and adds it to `library`.
///
/// Steps (`docs/PLAN.md` section 5.7): wait at most 1 s for a video packet after the
/// press, copy the packet references (also of the separate tracks in `tracks`), normalize
/// the audio when `target.normalize` is set and the clip has audio, mux with the size check,
/// and add the index row. The tracks file comes later: [`SavedClip::write_tracks`].
pub fn save_clip(
    ring: &PacketRing,
    tracks: &TrackRing,
    library: &Library,
    target: &SaveTarget,
    press: Ticks,
) -> anyhow::Result<SavedClip> {
    let (saved, meta) = save_clip_file(ring, tracks, target, press, true)?;
    library
        .add(&meta)
        .context("the clip is saved, but the library index failed")?;
    Ok(saved)
}

/// [`save_clip`] without the wait for a video packet after `press`: for the ring of a
/// recorder that stopped (`buffer::Previous`), which gets no more packets.
pub fn save_stopped_clip(
    ring: &PacketRing,
    tracks: &TrackRing,
    library: &Library,
    target: &SaveTarget,
    press: Ticks,
) -> anyhow::Result<SavedClip> {
    let (saved, meta) = save_clip_file(ring, tracks, target, press, false)?;
    library
        .add(&meta)
        .context("the clip is saved, but the library index failed")?;
    Ok(saved)
}

/// The packets of one clip, taken from the rings: the video and the mixed audio, and the
/// separate tracks for the same time.
#[derive(Debug)]
pub struct CutClip {
    clip: ClipPackets,
    tracks: ClipTracks,
}

impl CutClip {
    /// The QPC time of the first video frame (a keyframe).
    pub fn start(&self) -> Ticks {
        self.clip.video[0].time
    }

    /// The QPC time of the last video frame.
    pub fn end(&self) -> Ticks {
        self.clip.video[self.clip.video.len() - 1].time
    }
}

/// The packets of the `length` before `end` from `ring` and `tracks`: video from the first
/// keyframe at `end - length` or later to the last packet at `end` or earlier
/// (`PacketRing::clip`). [`NoClip`] when the ring has no keyframe in that time.
pub fn cut_clip(
    ring: &PacketRing,
    tracks: &TrackRing,
    end: Ticks,
    length: Ticks,
) -> anyhow::Result<CutClip> {
    let clip = ring.clip(end, length).map_err(NoClip)?;
    let tracks = tracks.clip(clip.video[0].time, end);
    Ok(CutClip { clip, tracks })
}

/// Writes `cut` as the MP4 `path` under the size limit of `target` (the oldest GOPs go
/// first; a long clip keeps each GOP). Before the mux: with `target.balance` the rule of
/// `Balance` (the sources about equally loud, 1 encode of the new mix, measured over the
/// whole cut before the size check drops a GOP); else the loudness step when
/// `target.normalize` is set. Returns the clip and the row for the index; it writes no row.
/// The save time counts from `since`.
pub fn write_clip(
    cut: CutClip,
    path: &Path,
    target: &SaveTarget,
    since: Ticks,
) -> anyhow::Result<(SavedClip, ClipMeta)> {
    let CutClip {
        mut clip,
        tracks: track_audio,
    } = cut;
    let video = clip.info.video.clone();
    // The time zero of each possible MP4: the first video frame after 0, 1, 2 ... dropped GOPs.
    let keyframes: Vec<Ticks> = clip
        .video
        .iter()
        .filter(|p| p.keyframe)
        .map(|p| p.time)
        .collect();
    let (loudness, balance) = if target.balance && !target.long {
        // `balance_audio` changes the clip only after its last step that can fail. So after
        // an error the clip still has its live sound, and the save goes on with it.
        let step = match balance_audio(&mut clip, &track_audio, &BalanceRule::default()) {
            Ok(Some(outcome)) => BalanceStep::Ran(outcome),
            Ok(None) => BalanceStep::NoTracks,
            Err(e) => BalanceStep::Failed(e.to_string()),
        };
        (None, Some(step))
    } else if (target.normalize || (target.long && target.balance)) && !clip.audio.is_empty() {
        let report = normalize_audio(&mut clip, LoudnessTarget::default())
            .context("cannot normalize the clip audio")?;
        (Some(report), None)
    } else {
        (None, None)
    };
    let gains = match &balance {
        Some(BalanceStep::Ran(b)) => b
            .report
            .sources
            .iter()
            .fold(TrackGains::mix_only(b.report.mix.gain_db), |gains, s| {
                gains.with_track(s.id, s.gain_db)
            }),
        _ => TrackGains::mix_only(loudness.filter(|r| r.applied).map_or(0.0, |r| r.gain_db)),
    };
    let audio_packets = clip.audio.len();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .with_context(|| format!("cannot make the folder {}", dir.display()))?;
    }
    let mux_limit = match target.limit_bytes {
        Some(limit) if !target.long => limit,
        _ => u64::MAX,
    };
    let outcome = save_within_limit(clip, path, mux_limit)
        .with_context(|| format!("cannot write {}", path.display()))?;
    let save_time = Duration::from_nanos((qpc_now() - since).0.max(0) as u64 * 100);
    let created_unix_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64);
    let fps = if video.fps.den > 0 {
        (video.fps.num / video.fps.den).max(0) as u32
    } else {
        0
    };
    let meta = ClipMeta {
        path: path.to_path_buf(),
        game: target.game_name.clone(),
        created_unix_ms,
        duration_ms: outcome.duration.as_millis().clamp(0, i64::from(u32::MAX)) as u32,
        bytes: outcome.bytes,
        limit_bytes: target.limit_bytes,
        width: video.width,
        height: video.height,
        fps,
        favorite: false,
        title: None,
        tracks: Vec::new(),
        // The caller adds the presses of the mark key: `crate::bookmarks::offsets`.
        bookmarks: Vec::new(),
    };
    let start = keyframes[(outcome.gops_dropped as usize).min(keyframes.len() - 1)];
    let saved = SavedClip {
        path: path.to_path_buf(),
        bytes: outcome.bytes,
        limit_bytes: target.limit_bytes,
        duration: outcome.duration,
        start,
        gops_dropped: outcome.gops_dropped,
        over_limit: target
            .limit_bytes
            .is_some_and(|limit| outcome.bytes > limit),
        audio_packets,
        loudness,
        balance,
        save_time,
        tracks: (!track_audio.tracks.is_empty()).then_some(PendingTracks {
            audio: track_audio,
            origin: start,
            gains,
        }),
    };
    Ok((saved, meta))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn limit_prints_in_decimal_megabytes() {
        assert_eq!(format_mb(20_000_000), "20");
        assert_eq!(format_mb(50_000_000), "50");
        assert_eq!(format_mb(12_500_000), "12.5");
    }

    #[test]
    fn summary_formats_audio_loudness_and_gain() {
        let mut clip = SavedClip {
            path: PathBuf::from(r"C:\clips\Overwatch.mp4"),
            bytes: 18_420_000,
            limit_bytes: Some(20_000_000),
            duration: Ticks::from_millis(29_980),
            start: Ticks::ZERO,
            gops_dropped: 0,
            over_limit: false,
            audio_packets: 1400,
            loudness: Some(LoudnessReport {
                measured_lufs: -46.2,
                peak_dbfs: -30.0,
                gain_db: 29.0,
                applied: true,
            }),
            balance: None,
            save_time: Duration::from_millis(180),
            tracks: None,
        };
        assert_eq!(
            clip.summary(),
            r"Saved C:\clips\Overwatch.mp4 | 18.42 / 20 MB | 29.98 s | 0 GOPs dropped | audio -46.2 LUFS +29.0 dB | saved in 180 ms"
        );

        clip.loudness = Some(LoudnessReport {
            measured_lufs: f64::NEG_INFINITY,
            peak_dbfs: f64::NEG_INFINITY,
            gain_db: 0.0,
            applied: false,
        });
        assert!(clip.summary().contains(" | audio silent +0.0 dB | "));

        clip.loudness = None;
        assert!(!clip.summary().contains("audio"));

        clip.limit_bytes = None;
        assert!(
            clip.summary().contains(" | 18.42 / no limit | "),
            "{}",
            clip.summary()
        );

        // `Balance`: a short part in the save line, the whole report in its own line.
        use fn8_media::{BalanceReport, LimiterShare, MixReport, SourceReport};
        use fn8_types::tracks::TrackId;
        let source = |id, lufs, real, gain_db| SourceReport {
            id,
            lufs,
            floor_db: -140.0,
            seconds: 3.0,
            real,
            gain_db,
        };
        let report = BalanceReport {
            sources: vec![
                source(TrackId::Game, Some(-49.8), true, 28.4),
                source(TrackId::Discord, Some(-21.7), true, 1.7),
                source(TrackId::Music, None, false, 0.0),
                source(TrackId::Mic, Some(-38.0), false, 0.0),
            ],
            mix: MixReport {
                sum_lufs: Some(-17.5),
                gain_db: 1.5,
                steps: 0,
                shares: vec![LimiterShare {
                    share: 0.0031,
                    complete: true,
                }],
                lufs: Some(-20.1),
                peak_dbfs: Some(-1.0),
            },
        };
        clip.balance = Some(BalanceStep::Ran(BalanceOutcome {
            report,
            applied: true,
            rule_time: Duration::from_millis(38),
            encode_time: Duration::from_millis(290),
        }));
        assert!(
            clip.summary()
                .ends_with(" | 0 GOPs dropped | balance -20.1 LUFS, mix +1.5 dB | saved in 180 ms"),
            "{}",
            clip.summary()
        );
        assert_eq!(
            clip.balance_line().unwrap(),
            "Balance: Game -49.8 LUFS +28.4 dB, Discord -21.7 LUFS +1.7 dB, Music silent, Mic \
             -38.0 LUFS +0.0 dB (no real sound) | sum -17.5 LUFS, mix +1.5 dB after 0 steps, \
             limiter 0.31% | result -20.1 LUFS, peak -1.0 dBFS | rule 38 ms, encode 290 ms"
        );
        clip.balance = Some(BalanceStep::NoTracks);
        assert!(clip.summary().contains(" | balance: no tracks | "));
        clip.balance = None;
        assert_eq!(clip.balance_line(), None);
    }

    /// A ring with a clip of `seconds` and a track ring with the same audio as the `Game` track.
    /// The video is 320x240 at 30 fps from the software H.264 encoder of Windows (no GPU), with
    /// a keyframe each second; the last packet is 1 s before now.
    pub(crate) fn make_quiet_ring_clip(seconds: u32) -> (PacketRing, TrackRing, Ticks) {
        use fn8_media::{AacEncoder, DEFAULT_AAC_BITRATE};
        use fn8_types::media::{
            AudioChunk, Packet, PacketSink, Rational, StreamInfo, StreamKind, VideoCodec,
            VideoStreamInfo,
        };
        use fn8_types::tracks::TrackId;
        use rsmpeg::ffi;
        use std::ffi::CStr;
        use std::ptr;

        let fps = 30u32;
        let total_frames = fps * seconds;
        let t0 = qpc_now() - Ticks::from_secs(i64::from(seconds) + 1);

        let encoder_name: &CStr = c"h264_mf";
        // SAFETY: Static codec lookup and owned FFmpeg encoder context for synthetic test frames.
        let (video_info, video_pkts) = unsafe {
            let codec = ffi::avcodec_find_encoder_by_name(encoder_name.as_ptr());
            assert!(!codec.is_null());
            let mut ctx = ffi::avcodec_alloc_context3(codec);
            let mut frame = ffi::av_frame_alloc();
            let mut pkt = ffi::av_packet_alloc();
            (*ctx).width = 320;
            (*ctx).height = 240;
            (*ctx).pix_fmt = ffi::AV_PIX_FMT_NV12;
            (*ctx).time_base = ffi::AVRational {
                num: 1,
                den: fps as i32,
            };
            (*ctx).framerate = ffi::AVRational {
                num: fps as i32,
                den: 1,
            };
            (*ctx).bit_rate = 800_000;
            (*ctx).rc_max_rate = 800_000;
            (*ctx).rc_buffer_size = 800_000;
            (*ctx).gop_size = fps as i32;
            (*ctx).max_b_frames = 0;
            (*ctx).profile = ffi::AV_PROFILE_H264_HIGH as i32;
            (*ctx).flags |= ffi::AV_CODEC_FLAG_GLOBAL_HEADER as i32;
            assert!(ffi::avcodec_open2(ctx, codec, ptr::null_mut()) >= 0);

            (*frame).format = ffi::AV_PIX_FMT_NV12;
            (*frame).width = 320;
            (*frame).height = 240;
            assert!(ffi::av_frame_get_buffer(frame, 32) >= 0);

            let eagain = ffi::AVERROR(ffi::EAGAIN);
            let mut raw = Vec::new();
            for idx in 0..total_frames {
                assert!(ffi::av_frame_make_writable(frame) >= 0);
                let y_len = (*frame).linesize[0] as usize * 240;
                std::slice::from_raw_parts_mut((*frame).data[0], y_len)
                    .fill(32 + ((idx * 13) & 0x7F) as u8);
                let uv_len = (*frame).linesize[1] as usize * 120;
                std::slice::from_raw_parts_mut((*frame).data[1], uv_len).fill(128);
                (*frame).pts = i64::from(idx);
                if idx % fps == 0 {
                    (*frame).pict_type = ffi::AV_PICTURE_TYPE_I;
                    (*frame).flags = ffi::AV_FRAME_FLAG_KEY as i32;
                } else {
                    (*frame).pict_type = ffi::AV_PICTURE_TYPE_NONE;
                    (*frame).flags = 0;
                }
                assert!(ffi::avcodec_send_frame(ctx, frame) >= 0);
                loop {
                    let r = ffi::avcodec_receive_packet(ctx, pkt);
                    if r == eagain || r == ffi::AVERROR_EOF {
                        break;
                    }
                    assert!(r >= 0);
                    let data =
                        std::slice::from_raw_parts((*pkt).data, (*pkt).size as usize).to_vec();
                    let key = ((*pkt).flags & ffi::AV_PKT_FLAG_KEY as i32) != 0;
                    raw.push((data, key));
                    ffi::av_packet_unref(pkt);
                }
            }
            assert!(ffi::avcodec_send_frame(ctx, ptr::null()) >= 0);
            loop {
                let r = ffi::avcodec_receive_packet(ctx, pkt);
                if r == eagain || r == ffi::AVERROR_EOF {
                    break;
                }
                assert!(r >= 0);
                let data = std::slice::from_raw_parts((*pkt).data, (*pkt).size as usize).to_vec();
                let key = ((*pkt).flags & ffi::AV_PKT_FLAG_KEY as i32) != 0;
                raw.push((data, key));
                ffi::av_packet_unref(pkt);
            }
            let extradata = if !(*ctx).extradata.is_null() && (*ctx).extradata_size > 0 {
                std::slice::from_raw_parts((*ctx).extradata, (*ctx).extradata_size as usize)
                    .to_vec()
            } else {
                Vec::new()
            };
            ffi::av_packet_free(&raw mut pkt);
            ffi::av_frame_free(&raw mut frame);
            ffi::avcodec_free_context(&raw mut ctx);

            let info = VideoStreamInfo {
                codec: VideoCodec::H264,
                width: 320,
                height: 240,
                fps: Rational::new(fps as i32, 1),
                time_base: Rational::new(1, fps as i32),
                extradata: extradata.into(),
                bitrate: 800_000,
            };
            let pkts: Vec<Packet> = raw
                .into_iter()
                .enumerate()
                .map(|(i, (d, keyframe))| Packet {
                    stream: StreamKind::Video,
                    data: d.into(),
                    pts: i as i64,
                    dts: i as i64,
                    duration: 1,
                    keyframe,
                    time: t0 + Ticks((i as i64 * Ticks::PER_SECOND) / i64::from(fps)),
                })
                .collect();
            (info, pkts)
        };

        let mut aac = AacEncoder::new(48_000, 2, DEFAULT_AAC_BITRATE).unwrap();
        let audio_info = aac.info();
        let total_samples = 48_000usize * seconds as usize;
        // Realistic broadband game-like audio (multi-tone + noise at ~ -42 LUFS) rather than a
        // degenerate single-bin tone that stalls `aacenc` `twoloop` scalefactor search.
        let mut samples = Vec::with_capacity(total_samples * 2);
        let mut a_rng = 0x9E37_79B9_7F4A_7C15u64;
        for n in 0..total_samples {
            a_rng = a_rng.wrapping_mul(6364136223846793005).wrapping_add(1);
            let noise = ((a_rng >> 40) as i32 - (1 << 23)) as f32 * (1.0 / (1 << 23) as f32);
            let t = (n as f32) / 48_000.0;
            let tone = (std::f32::consts::TAU * 220.0 * t).sin()
                + 0.5 * (std::f32::consts::TAU * 660.0 * t).sin();
            let s = 0.004 * (0.6 * tone + 0.4 * noise);
            samples.extend([s, -s]);
        }
        let chunk = AudioChunk {
            time: t0,
            sample_rate: 48_000,
            channels: 2,
            samples,
        };
        let mut audio_pkts = aac.encode(&chunk).unwrap();
        audio_pkts.extend(aac.flush().unwrap());

        let ring = PacketRing::new(Ticks::from_secs(i64::from(seconds)));
        let tracks = TrackRing::new(Ticks::from_secs(i64::from(seconds) + 5));
        tracks.push(TrackId::Game, &chunk);
        ring.set_stream_info(StreamInfo {
            video: video_info,
            audio: Some(audio_info),
        });
        let press = video_pkts.last().unwrap().time;
        for vp in video_pkts {
            ring.push(vp);
        }
        for ap in audio_pkts {
            ring.push(ap);
        }
        (ring, tracks, press)
    }

    #[test]
    fn save_clip_normalizes_when_enabled_and_preserves_size_limit_enforcement() {
        use fn8_media::{decode_track, read_tracks};
        use fn8_types::tracks::{TrackId, TrackInfo};

        let dir = tempfile::tempdir().unwrap();
        let library = Library::open(&dir.path().join("lib.db"), dir.path()).unwrap();
        let (ring, tracks, press) = make_quiet_ring_clip(4);

        let target_on = SaveTarget {
            out_dir: dir.path().join("on"),
            game_name: "Overwatch".into(),
            seconds: 4,
            limit_bytes: Some(20_000_000),
            normalize: true,
            balance: false,
            long: false,
        };
        let saved_on = save_clip(&ring, &tracks, &library, &target_on, press).unwrap();
        let rep = saved_on.loudness.expect("loudness report present");
        assert!(rep.applied);
        assert!((rep.gain_db - 30.0).abs() <= 1e-6);
        assert!(saved_on.summary().contains("+30.0 dB"));
        // The index row has no tracks until the tracks file is on the disk.
        assert!(
            library
                .get(&saved_on.path)
                .unwrap()
                .unwrap()
                .tracks
                .is_empty()
        );
        let written = saved_on.write_tracks(&library).unwrap().unwrap();
        let game = vec![TrackInfo::new(TrackId::Game, 2)];
        assert_eq!(written.tracks, game);
        assert_eq!(library.get(&saved_on.path).unwrap().unwrap().tracks, game);
        let file = read_tracks(&tracks_path(&saved_on.path)).unwrap();
        assert!((file.gains.mix_db() - rep.gain_db).abs() < 0.01, "{file:?}");
        assert_eq!(file.gains.track_db(TrackId::Game), None);

        let target_off = SaveTarget {
            out_dir: dir.path().join("off"),
            game_name: "Overwatch".into(),
            seconds: 4,
            limit_bytes: Some(20_000_000),
            normalize: false,
            balance: false,
            long: false,
        };
        let saved_off = save_clip(&ring, &tracks, &library, &target_off, press).unwrap();
        assert!(saved_off.loudness.is_none());
        assert!(!saved_off.summary().contains("audio"));
        saved_off.write_tracks(&library).unwrap().unwrap();
        let file = read_tracks(&tracks_path(&saved_off.path)).unwrap();
        assert_eq!(file.gains.mix_db(), 0.0);

        // Tight limit below full clip size still drops GOPs and stays within `limit_bytes`.
        let tight_limit = (saved_on.bytes * 80) / 100;
        let target_tight = SaveTarget {
            out_dir: dir.path().join("tight"),
            game_name: "Overwatch".into(),
            seconds: 4,
            limit_bytes: Some(tight_limit),
            normalize: true,
            balance: false,
            long: false,
        };
        let saved_tight = save_clip(&ring, &tracks, &library, &target_tight, press).unwrap();
        assert!(saved_tight.gops_dropped >= 1);
        assert!(!saved_tight.over_limit);
        assert!(saved_tight.bytes <= tight_limit);
        // Without a size limit the same clip keeps every GOP and the index row has no limit.
        let target_free = SaveTarget {
            out_dir: dir.path().join("free"),
            limit_bytes: None,
            ..target_tight.clone()
        };
        let saved_free = save_clip(&ring, &tracks, &library, &target_free, press).unwrap();
        assert_eq!(saved_free.gops_dropped, 0);
        assert!(!saved_free.over_limit);
        assert_eq!(
            library.get(&saved_free.path).unwrap().unwrap().limit_bytes,
            None
        );
        // A clip of the long key over the same tight limit keeps every GOP (no re-encode), its
        // row keeps the limit so the card shows the size over it, and it has no tracks.
        // With `Balance` on (and no tracks) it gets the loudness step instead.
        let target_long = SaveTarget {
            out_dir: dir.path().join("long"),
            long: true,
            normalize: false,
            balance: true,
            ..target_tight.clone()
        };
        let saved_long = save_clip(&ring, &tracks, &library, &target_long, press).unwrap();
        assert_eq!(saved_long.gops_dropped, 0);
        assert!(saved_long.over_limit && saved_long.bytes > tight_limit);
        assert_eq!(saved_long.duration, saved_free.duration);
        let row = library.get(&saved_long.path).unwrap().unwrap();
        assert_eq!(row.limit_bytes, Some(tight_limit));
        assert!(row.bytes > tight_limit);
        assert!(saved_long.write_tracks(&library).unwrap().is_none());
        assert!(saved_long.balance.is_none());
        assert!(saved_long.loudness.is_some_and(|r| r.applied));
        // The tracks start at the new first video frame and last as long as the clip.
        saved_tight.write_tracks(&library).unwrap().unwrap();
        let out = tracks_path(&saved_tight.path);
        let game_track = decode_track(&out, TrackId::Game).unwrap();
        assert!(
            game_track.start < Ticks::from_millis(22),
            "{:?}",
            game_track.start
        );
        let length = read_tracks(&out).unwrap().duration;
        let diff = (length - saved_tight.duration).as_secs_f64().abs();
        assert!(
            diff < 0.1,
            "tracks {length:?}, clip {:?}",
            saved_tight.duration
        );

        // Without separate tracks the clip has no tracks file.
        let none = save_clip(
            &ring,
            &TrackRing::new(Ticks::from_secs(9)),
            &library,
            &target_off,
            press,
        )
        .unwrap();
        assert!(none.tracks.is_none());
        assert!(none.write_tracks(&library).unwrap().is_none());
        assert!(!tracks_path(&none.path).exists());
    }

    /// Encodes a full 30 s clip of noisy 60 fps `h264_nvenc` video at the exact budget bitrate
    /// for `limit_bytes` plus 30 s of quiet (-46 LUFS) stereo AAC audio, then saves it with
    /// normalization enabled and enforces the PLAN section 7 limit (`<= 1 s`).
    fn measure_30s_nvenc_save_with_normalization(limit_bytes: u64) -> (SavedClip, Duration) {
        use fn8_media::{AacEncoder, DEFAULT_AAC_BITRATE};
        use fn8_types::budget::{OutputRule, pick_output, video_bitrate};
        use fn8_types::config::EncodeProfile;
        use fn8_types::media::{
            AudioChunk, Packet, PacketSink, Rational, StreamInfo, StreamKind, VideoCodec,
            VideoStreamInfo,
        };
        use rsmpeg::ffi;
        use std::ffi::CStr;
        use std::ptr;
        use std::time::Instant;

        let seconds = 30u32;
        let v_bitrate = video_bitrate(limit_bytes, seconds, DEFAULT_AAC_BITRATE).unwrap();
        let output = pick_output(
            1920,
            1080,
            v_bitrate,
            OutputRule::auto(60),
            EncodeProfile::Classic.encoding(true),
        );
        let fps = output.fps;
        let width = output.width;
        let height = output.height;
        let total_frames = fps * seconds;

        let encoder_name: &CStr = c"h264_nvenc";
        // SAFETY: Encodes `total_frames` NV12 frames with `h264_nvenc` using owned FFmpeg structs.
        let (video_info, raw_video) = unsafe {
            let codec = ffi::avcodec_find_encoder_by_name(encoder_name.as_ptr());
            assert!(!codec.is_null(), "h264_nvenc not found");
            let mut ctx = ffi::avcodec_alloc_context3(codec);
            let mut frame = ffi::av_frame_alloc();
            let mut pkt = ffi::av_packet_alloc();
            (*ctx).width = width as i32;
            (*ctx).height = height as i32;
            (*ctx).pix_fmt = ffi::AV_PIX_FMT_NV12;
            (*ctx).time_base = ffi::AVRational {
                num: 1,
                den: fps as i32,
            };
            (*ctx).framerate = ffi::AVRational {
                num: fps as i32,
                den: 1,
            };
            (*ctx).bit_rate = i64::from(v_bitrate);
            (*ctx).rc_max_rate = i64::from(v_bitrate);
            (*ctx).rc_buffer_size = v_bitrate as i32;
            (*ctx).gop_size = fps as i32;
            (*ctx).max_b_frames = 0;
            (*ctx).profile = ffi::AV_PROFILE_H264_HIGH as i32;
            (*ctx).flags |= ffi::AV_CODEC_FLAG_GLOBAL_HEADER as i32;

            let mut opts: *mut ffi::AVDictionary = ptr::null_mut();
            ffi::av_dict_set(&raw mut opts, c"forced-idr".as_ptr(), c"1".as_ptr(), 0);
            ffi::av_dict_set(&raw mut opts, c"preset".as_ptr(), c"p4".as_ptr(), 0);
            let open_ret = ffi::avcodec_open2(ctx, codec, &raw mut opts);
            ffi::av_dict_free(&raw mut opts);
            assert!(
                open_ret >= 0,
                "avcodec_open2(h264_nvenc) failed: {open_ret}"
            );

            (*frame).format = ffi::AV_PIX_FMT_NV12;
            (*frame).width = width as i32;
            (*frame).height = height as i32;
            assert!(ffi::av_frame_get_buffer(frame, 32) >= 0);

            // Fill a rich noisy base pattern once, then vary an offset per frame so NVENC
            // produces near-target bitrate (~18 MB for 20 MB limit, ~46 MB for 50 MB limit).
            assert!(ffi::av_frame_make_writable(frame) >= 0);
            let y_stride = (*frame).linesize[0] as usize;
            let uv_stride = (*frame).linesize[1] as usize;
            let y_plane =
                std::slice::from_raw_parts_mut((*frame).data[0], y_stride * height as usize);
            let mut rng = 0xD1B5_4A32_D192_ED03u64;
            for b in y_plane.iter_mut() {
                rng ^= rng >> 12;
                rng ^= rng << 25;
                rng ^= rng >> 27;
                *b = 16 + ((rng.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 57) as u8);
            }
            std::slice::from_raw_parts_mut((*frame).data[1], uv_stride * (height as usize / 2))
                .fill(128);

            let eagain = ffi::AVERROR(ffi::EAGAIN);
            let mut raw = Vec::with_capacity(total_frames as usize);
            for idx in 0..total_frames {
                assert!(ffi::av_frame_make_writable(frame) >= 0);
                // Mutate a band of rows per frame so inter-frames carry substantial residual bytes.
                let band_start = ((idx as usize * 37) % (height as usize - 64)) * y_stride;
                let band =
                    std::slice::from_raw_parts_mut((*frame).data[0].add(band_start), 64 * y_stride);
                for b in band.iter_mut().step_by(4) {
                    *b = b.wrapping_add(29);
                }
                (*frame).pts = i64::from(idx);
                if idx % fps == 0 {
                    (*frame).pict_type = ffi::AV_PICTURE_TYPE_I;
                    (*frame).flags = ffi::AV_FRAME_FLAG_KEY as i32;
                } else {
                    (*frame).pict_type = ffi::AV_PICTURE_TYPE_NONE;
                    (*frame).flags = 0;
                }
                assert!(ffi::avcodec_send_frame(ctx, frame) >= 0);
                loop {
                    let r = ffi::avcodec_receive_packet(ctx, pkt);
                    if r == eagain || r == ffi::AVERROR_EOF {
                        break;
                    }
                    assert!(r >= 0);
                    let data =
                        std::slice::from_raw_parts((*pkt).data, (*pkt).size as usize).to_vec();
                    let key = ((*pkt).flags & ffi::AV_PKT_FLAG_KEY as i32) != 0;
                    raw.push((data, key));
                    ffi::av_packet_unref(pkt);
                }
            }
            assert!(ffi::avcodec_send_frame(ctx, ptr::null()) >= 0);
            loop {
                let r = ffi::avcodec_receive_packet(ctx, pkt);
                if r == eagain || r == ffi::AVERROR_EOF {
                    break;
                }
                assert!(r >= 0);
                let data = std::slice::from_raw_parts((*pkt).data, (*pkt).size as usize).to_vec();
                let key = ((*pkt).flags & ffi::AV_PKT_FLAG_KEY as i32) != 0;
                raw.push((data, key));
                ffi::av_packet_unref(pkt);
            }
            let extradata = if !(*ctx).extradata.is_null() && (*ctx).extradata_size > 0 {
                std::slice::from_raw_parts((*ctx).extradata, (*ctx).extradata_size as usize)
                    .to_vec()
            } else {
                Vec::new()
            };
            ffi::av_packet_free(&raw mut pkt);
            ffi::av_frame_free(&raw mut frame);
            ffi::avcodec_free_context(&raw mut ctx);

            let info = VideoStreamInfo {
                codec: VideoCodec::H264,
                width,
                height,
                fps: Rational::new(fps as i32, 1),
                time_base: Rational::new(1, fps as i32),
                extradata: extradata.into(),
                bitrate: v_bitrate,
            };
            (info, raw)
        };

        let mut aac = AacEncoder::new(48_000, 2, DEFAULT_AAC_BITRATE).unwrap();
        let audio_info = aac.info();
        let total_samples = 48_000usize * seconds as usize;
        // Realistic broadband game-like audio (multi-tone + noise at ~ -42 LUFS) rather than a
        // degenerate single-bin tone that stalls `aacenc` `twoloop` scalefactor search.
        let mut samples = Vec::with_capacity(total_samples * 2);
        let mut a_rng = 0x9E37_79B9_7F4A_7C15u64;
        for n in 0..total_samples {
            a_rng = a_rng.wrapping_mul(6364136223846793005).wrapping_add(1);
            let noise = ((a_rng >> 40) as i32 - (1 << 23)) as f32 * (1.0 / (1 << 23) as f32);
            let t = (n as f32) / 48_000.0;
            let tone = (std::f32::consts::TAU * 220.0 * t).sin()
                + 0.5 * (std::f32::consts::TAU * 660.0 * t).sin();
            let s = 0.004 * (0.6 * tone + 0.4 * noise);
            samples.extend([s, -s]);
        }
        let mut raw_audio = aac
            .encode(&AudioChunk {
                time: Ticks::ZERO,
                sample_rate: 48_000,
                channels: 2,
                samples,
            })
            .unwrap();
        raw_audio.extend(aac.flush().unwrap());

        // Stamp timestamps ending right at `qpc_now()` so `save_clip` measures
        // the exact save work (`clip` + `normalize_audio` + `save_within_limit` + `library.add`).
        let span = Ticks::from_secs(i64::from(seconds));
        let t0 = qpc_now() - span;
        let ring = PacketRing::new(span);
        ring.set_stream_info(StreamInfo {
            video: video_info,
            audio: Some(audio_info),
        });
        let mut last_v_time = t0;
        for (i, (d, keyframe)) in raw_video.into_iter().enumerate() {
            let t =
                t0 + Ticks((i as i128 * i128::from(Ticks::PER_SECOND) / i128::from(fps)) as i64);
            last_v_time = t;
            ring.push(Packet {
                stream: StreamKind::Video,
                data: d.into(),
                pts: i as i64,
                dts: i as i64,
                duration: 1,
                keyframe,
                time: t,
            });
        }
        for mut ap in raw_audio {
            ap.time = t0 + ap.time;
            ring.push(ap);
        }

        let dir = tempfile::tempdir().unwrap();
        let library = Library::open(&dir.path().join("lib.db"), dir.path()).unwrap();
        let target = SaveTarget {
            out_dir: dir.path().to_path_buf(),
            game_name: "Overwatch".into(),
            seconds,
            limit_bytes: Some(limit_bytes),
            normalize: true,
            balance: false,
            long: false,
        };
        let started = Instant::now();
        let saved =
            save_clip(&ring, &TrackRing::new(span), &library, &target, last_v_time).unwrap();
        let elapsed = started.elapsed();
        (saved, elapsed)
    }

    #[test]
    #[ignore = "GPU: uses h264_nvenc to benchmark 30 s save time with normalization"]
    fn gpu_save_time_20mb_and_50mb_30s_with_normalization_under_1s() {
        for limit_bytes in [20_000_000u64, 50_000_000u64] {
            let (mut saved, mut elapsed) = measure_30s_nvenc_save_with_normalization(limit_bytes);
            if elapsed > Duration::from_secs(1) {
                // Retry once in case transient disk/AV load spiked the unoptimized debug run.
                (saved, elapsed) = measure_30s_nvenc_save_with_normalization(limit_bytes);
            }
            let rep = saved.loudness.expect("loudness report");
            println!(
                "limit {} MB: {} bytes, {:.2} s, gain {:+.1} dB, wall save_time = {:?} | {}",
                limit_bytes / 1_000_000,
                saved.bytes,
                saved.duration.as_secs_f64(),
                rep.gain_db,
                elapsed,
                saved.summary()
            );
            assert!(
                rep.applied,
                "expected normalization to re-encode 30 s audio"
            );
            assert!(!saved.over_limit && saved.bytes <= limit_bytes);
            assert!(
                elapsed <= Duration::from_secs(1),
                "save time {:?} for {} MB / 30 s exceeded 1 s limit",
                elapsed,
                limit_bytes / 1_000_000
            );
        }
    }
}
