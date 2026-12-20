//! The separate tracks of WP-A4 (`fn8_types::tracks`): the ring of the track sound during the
//! recording, the writer of `<clip name>.tracks.m4a`, and the read API of the editor.
//!
//! The ring keeps 16-bit PCM, not AAC: the recording does no extra encoding, which keeps the
//! FPS cost of fn8 low (WP-A4 measured AAC for 3 tracks at 2.5 % of one core, over the 2 %
//! limit). [`write_tracks`] encodes the tracks after the save line.

use std::collections::{BTreeMap, VecDeque};
use std::ffi::{CStr, CString};
use std::path::Path;
use std::ptr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use bytes::Bytes;
use fn8_types::Ticks;
use fn8_types::media::{AudioChunk, AudioCodec, AudioStreamInfo, Packet, Rational, StreamKind};
use fn8_types::tracks::{GAIN_METADATA_KEY, LEVEL_FLOOR_DB, TrackId, TrackInfo};
use rsmpeg::ffi;

use crate::aac::AacEncoder;
use crate::balance::{PcmPart, PcmSamples, SourcePcm, frames_at};
use crate::error::{MediaError, ffmpeg_err};
use crate::loudness::decode_aac_packets;
use crate::mux::{
    FormatGuard, part_path, rename_part, set_codecpar_extradata, to_av_rational, with_part_cleanup,
};

/// QPC ticks per second as an FFmpeg time base.
const TICKS_TB: ffi::AVRational = ffi::AVRational {
    num: 1,
    den: Ticks::PER_SECOND as i32,
};

/// The longest block of the ring in seconds. The ring drops whole blocks.
const BLOCK_SECONDS: usize = 1;

/// The time of frame `frame` after `start`.
fn frame_time(start: Ticks, frame: usize, sample_rate: u32) -> Ticks {
    start + Ticks((frame as i128 * i128::from(Ticks::PER_SECOND) / i128::from(sample_rate)) as i64)
}

/// The number of whole frames from `from` to `to` (0 when `to` is earlier).
fn frames_between(from: Ticks, to: Ticks, sample_rate: u32) -> usize {
    let ticks = i128::from((to - from).0.max(0));
    (ticks * i128::from(sample_rate) / i128::from(Ticks::PER_SECOND)) as usize
}

/// The sample storage of one block of a track.
#[derive(Debug, PartialEq, Eq)]
enum BlockSamples {
    /// Contiguous interleaved 16-bit samples.
    Pcm(Vec<i16>),
    /// Digital silence: `frames` frames of zero samples, stored without allocating sample memory.
    Silence { frames: usize },
}

/// Contiguous interleaved 16-bit samples (or digital silence) from `time` on.
#[derive(Debug, PartialEq, Eq)]
struct PcmBlock {
    time: Ticks,
    samples: BlockSamples,
}

impl PcmBlock {
    fn frames(&self, channels: usize) -> usize {
        match &self.samples {
            BlockSamples::Pcm(samples) => samples.len() / channels,
            BlockSamples::Silence { frames } => *frames,
        }
    }

    fn bytes(&self) -> usize {
        match &self.samples {
            BlockSamples::Pcm(samples) => samples.len() * size_of::<i16>(),
            BlockSamples::Silence { .. } => 0,
        }
    }
}

/// The sound of the separate tracks during the recording, as 16-bit PCM in blocks of up to
/// 1 s. For each track, the ring keeps the last `keep` (the clip length and a margin), next
/// to the packet ring of the clip.
#[derive(Debug)]
pub struct TrackRing {
    keep: Ticks,
    tracks: Mutex<BTreeMap<TrackId, PcmTrack>>,
}

#[derive(Debug)]
struct PcmTrack {
    sample_rate: u32,
    channels: u16,
    blocks: VecDeque<Arc<PcmBlock>>,
}

impl PcmTrack {
    /// The time after the last sample.
    fn end(&self) -> Option<Ticks> {
        let last = self.blocks.back()?;
        let frames = last.frames(usize::from(self.channels));
        Some(frame_time(last.time, frames, self.sample_rate))
    }
}

impl TrackRing {
    /// An empty ring that keeps the last `keep` of each track.
    pub fn new(keep: Ticks) -> TrackRing {
        TrackRing {
            keep,
            tracks: Mutex::new(BTreeMap::new()),
        }
    }

    /// Adds `chunk` (in time order) to track `id` as 16-bit samples, and drops the blocks of
    /// `id` that end more than `keep` before it. A chunk that does not follow the last sample
    /// within one frame starts a new block (the gap becomes silence in the tracks file). A
    /// new format starts the track again.
    pub fn push(&self, id: TrackId, chunk: &AudioChunk) {
        if chunk.channels == 0 || chunk.sample_rate == 0 || chunk.samples.is_empty() {
            return;
        }
        let mut tracks = self.lock();
        let track = tracks.entry(id).or_insert_with(|| PcmTrack {
            sample_rate: chunk.sample_rate,
            channels: chunk.channels,
            blocks: VecDeque::new(),
        });
        if track.sample_rate != chunk.sample_rate || track.channels != chunk.channels {
            *track = PcmTrack {
                sample_rate: chunk.sample_rate,
                channels: chunk.channels,
                blocks: VecDeque::new(),
            };
        }
        let ch = usize::from(chunk.channels);
        let block_frames = BLOCK_SECONDS * chunk.sample_rate as usize;
        let block_len = block_frames * ch;
        let one_frame = frame_time(Ticks::ZERO, 1, chunk.sample_rate);
        let follows = track
            .end()
            .is_some_and(|end| (chunk.time - end).0.abs() < one_frame.0);
        let is_silent =
            chunk.samples.len().is_multiple_of(ch) && chunk.samples.iter().all(|&s| s == 0.0);
        if is_silent {
            let mut rest_frames = chunk.samples.len() / ch;
            let mut time = chunk.time;
            while rest_frames > 0 {
                let appended = match track.blocks.back_mut().and_then(Arc::get_mut) {
                    Some(block) if follows => match &mut block.samples {
                        BlockSamples::Silence { frames } if *frames < block_frames => {
                            let take = (block_frames - *frames).min(rest_frames);
                            *frames += take;
                            Some(take)
                        }
                        BlockSamples::Pcm(samples) if samples.len() < block_len => {
                            let take = ((block_len - samples.len()) / ch).min(rest_frames);
                            if take > 0 {
                                samples.resize(samples.len() + take * ch, 0);
                                Some(take)
                            } else {
                                None
                            }
                        }
                        _ => None,
                    },
                    _ => None,
                };
                let taken = match appended {
                    Some(taken) => taken,
                    None => {
                        let take = block_frames.min(rest_frames);
                        track.blocks.push_back(Arc::new(PcmBlock {
                            time,
                            samples: BlockSamples::Silence { frames: take },
                        }));
                        take
                    }
                };
                rest_frames -= taken;
                time = frame_time(time, taken, chunk.sample_rate);
            }
        } else {
            let mut rest = chunk.samples.as_slice();
            let mut time = chunk.time;
            while !rest.is_empty() {
                let open = match track.blocks.back_mut().and_then(Arc::get_mut) {
                    Some(block) if follows => match &mut block.samples {
                        BlockSamples::Pcm(samples) if samples.len() < block_len => Some(samples),
                        _ => None,
                    },
                    _ => None,
                };
                let samples = match open {
                    Some(samples) => samples,
                    None => {
                        track.blocks.push_back(Arc::new(PcmBlock {
                            time,
                            samples: BlockSamples::Pcm(Vec::with_capacity(block_len)),
                        }));
                        match &mut Arc::get_mut(track.blocks.back_mut().expect("just pushed"))
                            .expect("a new block is not shared")
                            .samples
                        {
                            BlockSamples::Pcm(samples) => samples,
                            BlockSamples::Silence { .. } => unreachable!(),
                        }
                    }
                };
                let take = (block_len - samples.len()).min(rest.len());
                samples.extend(
                    rest[..take]
                        .iter()
                        .map(|&s| (s.clamp(-1.0, 1.0) * f32::from(i16::MAX)).round() as i16),
                );
                rest = &rest[take..];
                time = frame_time(time, take / ch, chunk.sample_rate);
            }
        }
        let cutoff = chunk.time - self.keep;
        while track.blocks.len() > 1 {
            let front = &track.blocks[0];
            let frames = front.frames(ch);
            if frame_time(front.time, frames, track.sample_rate) < cutoff {
                track.blocks.pop_front();
            } else {
                break;
            }
        }
    }

    /// Removes all tracks and their sound.
    pub fn clear(&self) {
        self.lock().clear();
    }

    /// The bytes of all samples in the ring.
    pub fn bytes(&self) -> usize {
        self.lock()
            .values()
            .flat_map(|t| t.blocks.iter())
            .map(|b| b.bytes())
            .sum()
    }

    /// The sound from `start` to `end` of each track that has some, in the order of
    /// [`TrackId::ALL`]. Holds the lock only while it copies the block references.
    pub fn clip(&self, start: Ticks, end: Ticks) -> ClipTracks {
        let tracks = self.lock();
        ClipTracks {
            end,
            tracks: tracks
                .iter()
                .filter_map(|(&id, track)| {
                    let ch = usize::from(track.channels);
                    let blocks: Vec<Arc<PcmBlock>> = track
                        .blocks
                        .iter()
                        .filter(|b| {
                            let frames = b.frames(ch);
                            b.time <= end && frame_time(b.time, frames, track.sample_rate) > start
                        })
                        .cloned()
                        .collect();
                    (!blocks.is_empty()).then_some(TrackPcm {
                        id,
                        sample_rate: track.sample_rate,
                        channels: track.channels,
                        blocks,
                    })
                })
                .collect(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, BTreeMap<TrackId, PcmTrack>> {
        self.tracks.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The sound of the separate tracks for one clip, from [`TrackRing::clip`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClipTracks {
    /// The tracks with sound, in the order of [`TrackId::ALL`].
    pub tracks: Vec<TrackPcm>,
    /// The end of the clip (the key press). Later samples are not written.
    pub end: Ticks,
}

impl ClipTracks {
    /// The sound of each track for [`crate::balance`]: each block of the ring is a part with
    /// its 16-bit samples (no copy). A block starts at its frame after `start` (rounded to
    /// the nearest frame). A block that starts less than 1 frame from the end of the block
    /// before it follows that block with no gap, as [`TrackRing::push`] defines it and as the
    /// tracks file has it: the ring starts a new block each second, and 2 blocks that each
    /// round to their own nearest frame can leave a hole of 1 frame between them.
    pub fn sources(&self, start: Ticks) -> Vec<SourcePcm<'_>> {
        self.tracks
            .iter()
            .map(|track| {
                let ch = usize::from(track.channels);
                let sr = track.sample_rate;
                let one_frame = frame_time(Ticks::ZERO, 1, sr);
                // The frame and the time after the last sample of the block before.
                let mut end: Option<(i64, Ticks)> = None;
                let parts = track
                    .blocks
                    .iter()
                    .filter_map(|block| {
                        let at = match end {
                            Some((at, time)) if (block.time - time).0.abs() < one_frame.0 => at,
                            _ => frames_at(block.time - start, sr),
                        };
                        let frames = block.frames(ch);
                        end = Some((at + frames as i64, frame_time(block.time, frames, sr)));
                        match &block.samples {
                            BlockSamples::Pcm(samples) => Some(PcmPart {
                                at,
                                samples: PcmSamples::I16(samples),
                            }),
                            BlockSamples::Silence { .. } => None,
                        }
                    })
                    .collect();
                SourcePcm {
                    id: track.id,
                    sample_rate: sr,
                    channels: track.channels,
                    parts,
                }
            })
            .collect()
    }
}

/// The sound of one track.
#[derive(Clone, Debug, PartialEq)]
pub struct TrackPcm {
    /// The source.
    pub id: TrackId,
    /// Samples per second.
    pub sample_rate: u32,
    /// The channels of the samples.
    pub channels: u16,
    blocks: Vec<Arc<PcmBlock>>,
}

impl TrackPcm {
    /// Encodes the samples from `origin` to `end` into AAC packets, with silence for the gaps
    /// between blocks. `None` when the track has no sample in that time.
    fn encode(&self, origin: Ticks, end: Ticks) -> Result<Option<EncodedTrack>, MediaError> {
        let ch = usize::from(self.channels);
        let sr = self.sample_rate;
        let scale = 1.0 / f32::from(i16::MAX);
        // The encoder and the time after the last sample sent to it.
        let mut state: Option<(AacEncoder, Ticks)> = None;
        let mut packets = Vec::new();
        for block in &self.blocks {
            let frames = block.frames(ch);
            let skip = frames_between(block.time, origin, sr).min(frames);
            let stop = frames_between(block.time, end, sr).min(frames);
            if skip >= stop {
                continue;
            }
            let time = frame_time(block.time, skip, sr);
            let (encoder, next) = match &mut state {
                Some((encoder, next)) => {
                    let gap = frames_between(*next, time, sr);
                    if gap > 0 {
                        packets.extend(encoder.encode(&AudioChunk {
                            time: *next,
                            sample_rate: sr,
                            channels: self.channels,
                            samples: vec![0.0; gap * ch],
                        })?);
                    }
                    (encoder, next)
                }
                None => {
                    let encoder = AacEncoder::new_track(sr, self.channels, self.id.bitrate())?;
                    let (encoder, next) = state.insert((encoder, time));
                    (encoder, next)
                }
            };
            let samples = match &block.samples {
                BlockSamples::Pcm(pcm) => pcm[skip * ch..stop * ch]
                    .iter()
                    .map(|&s| f32::from(s) * scale)
                    .collect(),
                BlockSamples::Silence { .. } => vec![0.0; (stop - skip) * ch],
            };
            packets.extend(encoder.encode(&AudioChunk {
                time,
                sample_rate: sr,
                channels: self.channels,
                samples,
            })?);
            *next = frame_time(block.time, stop, sr);
        }
        let Some((mut encoder, _)) = state else {
            return Ok(None);
        };
        packets.extend(encoder.flush()?);
        Ok(Some(EncodedTrack {
            id: self.id,
            info: encoder.info(),
            packets,
        }))
    }
}

/// The AAC packets of one track.
struct EncodedTrack {
    id: TrackId,
    info: AudioStreamInfo,
    packets: Vec<Packet>,
}

/// What [`write_tracks`] wrote.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TracksWritten {
    /// The size of the file in bytes.
    pub bytes: u64,
    /// The tracks in the file, in file order.
    pub tracks: Vec<TrackInfo>,
}

/// The gains of a tracks file (`fn8_types::tracks`): the gain of the whole mix
/// ([`GAIN_METADATA_KEY`]) and the gain of each track that `audio.balance` applied
/// ([`TrackId::gain_key`]). A reader applies [`TrackGains::total_db`] to a track: the gain of
/// the mix alone is not the gain of a track.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TrackGains {
    mix_db: f64,
    tracks: [Option<f64>; 4],
}

impl TrackGains {
    /// The gains of a clip without `audio.balance`: `mix_db` for the mix (the gain of
    /// `audio.normalize`, or 0), no gain of a track. The file gets no key of a track.
    pub const fn mix_only(mix_db: f64) -> TrackGains {
        TrackGains {
            mix_db,
            tracks: [None; 4],
        }
    }

    /// These gains with `db` for track `id` (the file gets its key).
    pub const fn with_track(mut self, id: TrackId, db: f64) -> TrackGains {
        self.tracks[id.index()] = Some(db);
        self
    }

    /// The gain in dB that a reader applies to track `id` before its lane volume: the gain of
    /// the track plus the gain of the mix. The sum of the tracks, each with this gain, gives
    /// the mix of the clip.
    pub fn total_db(&self, id: TrackId) -> f64 {
        self.mix_db + self.track_db(id).unwrap_or(0.0)
    }

    /// The gain in dB of the whole mix (`fn8_gain_db`). It is part of each
    /// [`TrackGains::total_db`]; use it alone only to show or check the mix gain.
    pub const fn mix_db(&self) -> f64 {
        self.mix_db
    }

    /// The gain in dB of track `id` alone, or `None` when the file has no key for it (a file
    /// from before `audio.balance`, or a clip saved with it off: the gain is 0).
    pub const fn track_db(&self, id: TrackId) -> Option<f64> {
        self.tracks[id.index()]
    }
}

/// Writes the tracks file `out` (`fn8_types::tracks::tracks_path` of the clip): one AAC track
/// for each track of `tracks` that has sound from `origin`, the QPC time of the first video
/// frame of the clip (its time zero), to `tracks.end`. Each track has the title of its
/// [`TrackId`]. The file metadata holds `gains`: `fn8_gain_db` the gain of the mix, and
/// [`TrackId::gain_key`] the gain of each track that has one (a number such as `+3.50`).
///
/// Encodes the tracks ([`AacEncoder::new_track`]), writes `<out>.part` and renames it to
/// `out`. Returns `None` and writes nothing when no track has sound in that time. On an
/// error, no `<out>.part` remains.
pub fn write_tracks(
    tracks: &ClipTracks,
    origin: Ticks,
    gains: TrackGains,
    out: &Path,
) -> Result<Option<TracksWritten>, MediaError> {
    let mut encoded = Vec::with_capacity(tracks.tracks.len());
    for track in &tracks.tracks {
        if let Some(e) = track.encode(origin, tracks.end)? {
            encoded.push(e);
        }
    }
    let kept: Vec<(&EncodedTrack, Vec<&Packet>)> = encoded
        .iter()
        .map(|t| (t, t.packets.iter().collect::<Vec<_>>()))
        .filter(|(_, packets)| !packets.is_empty())
        .collect();
    if kept.is_empty() {
        return Ok(None);
    }
    let part = part_path(out)?;
    with_part_cleanup(&part, || {
        mux_tracks(&kept, origin, gains, &part)?;
        let bytes = std::fs::metadata(&part)
            .map_err(|source| MediaError::Io {
                path: part.clone(),
                source,
            })?
            .len();
        rename_part(&part, out)?;
        Ok(Some(TracksWritten {
            bytes,
            tracks: kept
                .iter()
                .map(|(t, _)| TrackInfo::new(t.id, t.info.channels))
                .collect(),
        }))
    })
}

/// Sets `key` to `value` in the FFmpeg dictionary `dict`.
///
/// # Safety
/// `dict` must point to a valid (possibly null) `AVDictionary` pointer owned by FFmpeg.
unsafe fn dict_set(
    dict: *mut *mut ffi::AVDictionary,
    key: &CStr,
    value: &str,
) -> Result<(), MediaError> {
    let value = CString::new(value)
        .map_err(|_| MediaError::InvalidConfig(format!("metadata {value:?} has a NUL")))?;
    // SAFETY: The caller guarantees `dict`. FFmpeg copies both strings.
    let ret = unsafe { ffi::av_dict_set(dict, key.as_ptr(), value.as_ptr(), 0) };
    if ret < 0 {
        return Err(ffmpeg_err("av_dict_set", ret));
    }
    Ok(())
}

struct PreparedTrackPacket<'a> {
    stream_index: usize,
    packet: &'a Packet,
    pts: i64,
    sort_ticks: i64,
}

fn mux_tracks(
    kept: &[(&EncodedTrack, Vec<&Packet>)],
    origin: Ticks,
    gains: TrackGains,
    part: &Path,
) -> Result<(), MediaError> {
    let part_str = part
        .to_str()
        .ok_or_else(|| MediaError::InvalidOutputPath(part.to_path_buf()))?;
    let c_url =
        CString::new(part_str).map_err(|_| MediaError::InvalidOutputPath(part.to_path_buf()))?;

    let mut fmt_ctx: *mut ffi::AVFormatContext = ptr::null_mut();
    // SAFETY: `c_url` and `c"mp4"` are valid C strings. The URL is needed by `+faststart`.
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
    // SAFETY: Allocates an empty reusable packet.
    let pkt = unsafe { ffi::av_packet_alloc() };
    let mut guard = FormatGuard { fmt_ctx, pkt };
    if guard.pkt.is_null() {
        return Err(MediaError::InvalidConfig(
            "av_packet_alloc returned null".into(),
        ));
    }

    // SAFETY: `guard.fmt_ctx` is a valid output context; its `metadata` is FFmpeg-owned.
    unsafe {
        let metadata = &raw mut (*guard.fmt_ctx).metadata;
        let gain_key = CString::new(GAIN_METADATA_KEY).expect("the key has no NUL");
        dict_set(metadata, &gain_key, &format!("{:+.2}", gains.mix_db))?;
        for id in TrackId::ALL {
            if let Some(db) = gains.track_db(id) {
                let key = CString::new(id.gain_key()).expect("the key has no NUL");
                dict_set(metadata, &key, &format!("{db:+.2}"))?;
            }
        }
    }

    let mut streams = Vec::with_capacity(kept.len());
    for (index, (track, _)) in kept.iter().enumerate() {
        let info = &track.info;
        // SAFETY: `guard.fmt_ctx` is valid; the call appends stream `index`.
        let stream = unsafe { ffi::avformat_new_stream(guard.fmt_ctx, ptr::null()) };
        if stream.is_null() {
            return Err(MediaError::InvalidConfig(
                "avformat_new_stream(track) returned null".into(),
            ));
        }
        // SAFETY: `stream` and its `codecpar` were allocated by `avformat_new_stream`.
        unsafe {
            (*stream).id = index as i32;
            (*stream).time_base = to_av_rational(info.time_base);
            let par = (*stream).codecpar;
            (*par).codec_type = ffi::AVMEDIA_TYPE_AUDIO;
            (*par).codec_id = match info.codec {
                AudioCodec::AacLc => ffi::AV_CODEC_ID_AAC,
            };
            (*par).codec_tag = 0;
            (*par).format = ffi::AV_SAMPLE_FMT_FLTP;
            (*par).sample_rate = info.sample_rate as i32;
            ffi::av_channel_layout_default(&raw mut (*par).ch_layout, i32::from(info.channels));
            (*par).bit_rate = i64::from(info.bitrate);
            (*par).frame_size = 1024;
            (*par).initial_padding = 0;
            (*par).profile = ffi::AV_PROFILE_AAC_LOW as i32;
            set_codecpar_extradata(par, &info.extradata)?;
            dict_set(
                &raw mut (*stream).metadata,
                c"handler_name",
                track.id.title(),
            )?;
        }
        streams.push(stream);
    }

    // SAFETY: `guard.fmt_ctx` and `c_url` are valid; opens `<out>.part` for writing.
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

    // `movie_timescale` 48000 gives the edit list of a track that starts after time zero a
    // precision of one sample (the default of 1000 rounds it to 1 ms).
    let movie_timescale = kept[0].0.info.sample_rate.to_string();
    let mut opts: *mut ffi::AVDictionary = ptr::null_mut();
    // SAFETY: `opts` is a local dictionary, freed after `avformat_write_header` on every path.
    let hdr_ret = unsafe {
        let set = dict_set(&raw mut opts, c"movflags", "+faststart+use_metadata_tags")
            .and_then(|()| dict_set(&raw mut opts, c"movie_timescale", &movie_timescale));
        if let Err(e) = set {
            ffi::av_dict_free(&raw mut opts);
            return Err(e);
        }
        let ret = ffi::avformat_write_header(guard.fmt_ctx, &raw mut opts);
        ffi::av_dict_free(&raw mut opts);
        ret
    };
    if hdr_ret < 0 {
        return Err(ffmpeg_err("avformat_write_header", hdr_ret));
    }

    let mut prepared = Vec::with_capacity(kept.iter().map(|(_, p)| p.len()).sum());
    for (index, (track, packets)) in kept.iter().enumerate() {
        let in_tb = to_av_rational(track.info.time_base);
        let first = packets[0];
        let offset_ticks = (first.time - origin).0.max(0);
        // SAFETY: Pure rational rescale from QPC ticks to the track time base.
        let start = unsafe { ffi::av_rescale_q(offset_ticks, TICKS_TB, in_tb) };
        for &packet in packets {
            let pts = start + (packet.pts - first.pts);
            // SAFETY: Pure rational rescale.
            let sort_ticks = unsafe { ffi::av_rescale_q(pts, in_tb, TICKS_TB) };
            prepared.push(PreparedTrackPacket {
                stream_index: index,
                packet,
                pts,
                sort_ticks,
            });
        }
    }
    prepared.sort_by_key(|p| (p.sort_ticks, p.stream_index));

    let mut last_dts: Vec<Option<i64>> = vec![None; kept.len()];
    for item in &prepared {
        let s = item.stream_index;
        let payload = &item.packet.data;
        let in_tb = to_av_rational(kept[s].0.info.time_base);
        // SAFETY: `streams[s]` stays valid for the life of `guard.fmt_ctx`.
        let out_tb = unsafe { (*streams[s]).time_base };
        let duration = if item.packet.duration > 0 {
            item.packet.duration
        } else {
            // SAFETY: Pure rational rescale of one AAC frame.
            unsafe {
                ffi::av_rescale_q(
                    1024,
                    ffi::AVRational {
                        num: 1,
                        den: kept[s].0.info.sample_rate as i32,
                    },
                    in_tb,
                )
            }
        };
        // SAFETY: `av_new_packet` allocates a padded buffer; `av_interleaved_write_frame`
        // takes and resets `guard.pkt` on every call.
        let write_ret = unsafe {
            let alloc_ret = ffi::av_new_packet(guard.pkt, payload.len() as i32);
            if alloc_ret < 0 {
                return Err(ffmpeg_err("av_new_packet", alloc_ret));
            }
            if !payload.is_empty() {
                ptr::copy_nonoverlapping(payload.as_ptr(), (*guard.pkt).data, payload.len());
            }
            (*guard.pkt).stream_index = s as i32;
            (*guard.pkt).pts = item.pts;
            (*guard.pkt).dts = item.pts;
            (*guard.pkt).duration = duration;
            (*guard.pkt).pos = -1;
            (*guard.pkt).flags = ffi::AV_PKT_FLAG_KEY as i32;
            ffi::av_packet_rescale_ts(guard.pkt, in_tb, out_tb);
            if let Some(prev) = last_dts[s]
                && (*guard.pkt).dts <= prev
            {
                (*guard.pkt).dts = prev + 1;
                (*guard.pkt).pts = (*guard.pkt).pts.max((*guard.pkt).dts);
            }
            last_dts[s] = Some((*guard.pkt).dts);
            ffi::av_interleaved_write_frame(guard.fmt_ctx, guard.pkt)
        };
        if write_ret < 0 {
            return Err(ffmpeg_err("av_interleaved_write_frame", write_ret));
        }
    }

    // SAFETY: The header was written, so the trailer is valid (it runs the `+faststart` pass).
    let trailer_ret = unsafe { ffi::av_write_trailer(guard.fmt_ctx) };
    if trailer_ret < 0 {
        return Err(ffmpeg_err("av_write_trailer", trailer_ret));
    }
    guard.close_io()
}

/// The facts of a tracks file, from [`read_tracks`].
#[derive(Clone, Debug, PartialEq)]
pub struct TracksFileInfo {
    /// The tracks in file order.
    pub tracks: Vec<TrackInfo>,
    /// The gains: the gain of the mix and of each track ([`TrackGains::total_db`]).
    pub gains: TrackGains,
    /// The length of the file from the clip time zero.
    pub duration: Ticks,
}

/// One decoded track of a tracks file, from [`decode_track`].
#[derive(Clone, Debug, PartialEq)]
pub struct DecodedTrack {
    /// The track.
    pub info: TrackInfo,
    /// Samples per second.
    pub sample_rate: u32,
    /// The time of the first sample after the clip time zero (the first video frame).
    pub start: Ticks,
    /// Interleaved float samples with `info.channels` channels.
    pub samples: Vec<f32>,
}

/// An open input file. Closes it on drop.
struct InputFile {
    ctx: *mut ffi::AVFormatContext,
}

impl Drop for InputFile {
    fn drop(&mut self) {
        // SAFETY: `ctx` is null or was opened by `avformat_open_input` and is owned by `self`.
        unsafe { ffi::avformat_close_input(&raw mut self.ctx) };
    }
}

impl InputFile {
    fn open(path: &Path) -> Result<InputFile, MediaError> {
        let c_path = path
            .to_str()
            .and_then(|p| CString::new(p).ok())
            .ok_or_else(|| MediaError::InvalidOutputPath(path.to_path_buf()))?;
        let mut file = InputFile {
            ctx: ptr::null_mut(),
        };
        // SAFETY: `c_path` is a valid C string; on failure FFmpeg frees the context and
        // leaves `file.ctx` null.
        let ret = unsafe {
            ffi::avformat_open_input(
                &raw mut file.ctx,
                c_path.as_ptr(),
                ptr::null(),
                ptr::null_mut(),
            )
        };
        if ret < 0 {
            return Err(ffmpeg_err("avformat_open_input", ret));
        }
        // SAFETY: `file.ctx` is open. The call reads the stream facts and the file length.
        let ret = unsafe { ffi::avformat_find_stream_info(file.ctx, ptr::null_mut()) };
        if ret < 0 {
            return Err(ffmpeg_err("avformat_find_stream_info", ret));
        }
        Ok(file)
    }

    fn streams(&self) -> &[*mut ffi::AVStream] {
        // SAFETY: `ctx` is open; `streams` holds `nb_streams` valid stream pointers.
        unsafe {
            let ctx = &*self.ctx;
            if ctx.streams.is_null() {
                &[]
            } else {
                std::slice::from_raw_parts(ctx.streams, ctx.nb_streams as usize)
            }
        }
    }

    /// The tracks of the file: (stream index, track, channels) for each audio stream with a
    /// known title.
    fn tracks(&self) -> Vec<(usize, TrackInfo)> {
        self.streams()
            .iter()
            .enumerate()
            .filter_map(|(index, &st)| {
                // SAFETY: `st` is a valid stream of the open file.
                let (par, metadata) = unsafe { ((*st).codecpar, (*st).metadata) };
                // SAFETY: `par` is the valid codec parameters of `st`.
                let (kind, channels) = unsafe { ((*par).codec_type, (*par).ch_layout.nb_channels) };
                if kind != ffi::AVMEDIA_TYPE_AUDIO {
                    return None;
                }
                let title =
                    dict_get(metadata, c"handler_name").or_else(|| dict_get(metadata, c"title"))?;
                let id = TrackId::from_title(&title)?;
                Some((index, TrackInfo::new(id, u16::try_from(channels).ok()?)))
            })
            .collect()
    }
}

/// The value of `key` in `dict`, or `None`.
fn dict_get(dict: *const ffi::AVDictionary, key: &CStr) -> Option<String> {
    // SAFETY: `dict` is null or a valid FFmpeg dictionary; the entry lives as long as it.
    unsafe {
        let entry = ffi::av_dict_get(dict, key.as_ptr(), ptr::null(), 0);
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

/// Reads the tracks, the gains and the length of the tracks file `path`. A file without the
/// key of a track has no gain for that track (0 dB).
pub fn read_tracks(path: &Path) -> Result<TracksFileInfo, MediaError> {
    let file = InputFile::open(path)?;
    let number = |key: &str| -> Option<f64> {
        let key = CString::new(key).expect("the key has no NUL");
        // SAFETY: `file.ctx` is open.
        let metadata = unsafe { (*file.ctx).metadata };
        dict_get(metadata, &key).and_then(|v| v.trim().parse::<f64>().ok())
    };
    let mix_db = number(GAIN_METADATA_KEY).ok_or_else(|| {
        MediaError::InvalidConfig(format!(
            "{} has no {GAIN_METADATA_KEY} metadata",
            path.display()
        ))
    })?;
    let gains =
        TrackId::ALL
            .into_iter()
            .fold(TrackGains::mix_only(mix_db), |gains, id| {
                match number(id.gain_key()) {
                    Some(db) => gains.with_track(id, db),
                    None => gains,
                }
            });
    // SAFETY: `file.ctx` is open.
    let duration = unsafe { (*file.ctx).duration };
    // SAFETY: Pure rational rescale from `AV_TIME_BASE` units.
    let duration = unsafe {
        ffi::av_rescale_q(
            duration.max(0),
            ffi::AVRational {
                num: 1,
                den: ffi::AV_TIME_BASE as i32,
            },
            TICKS_TB,
        )
    };
    Ok(TracksFileInfo {
        tracks: file.tracks().into_iter().map(|(_, info)| info).collect(),
        gains,
        duration: Ticks(duration),
    })
}

/// Decodes track `id` of the tracks file `path` in one pass.
pub fn decode_track(path: &Path, id: TrackId) -> Result<DecodedTrack, MediaError> {
    let file = InputFile::open(path)?;
    let (index, info) = file
        .tracks()
        .into_iter()
        .find(|(_, info)| info.id == id)
        .ok_or_else(|| MediaError::TrackNotFound {
            path: path.to_path_buf(),
            track: id,
        })?;
    // SAFETY: `file.ctx` is open and owned by `file`; nothing else uses it during the call.
    let ctx = unsafe { &mut *file.ctx };
    let (time_base, stream_info) = aac_stream_info(stream(ctx, index), info.channels, || {
        format!("track {} of {}", id.title(), path.display())
    })?;
    let decoded = decode_stream(ctx, index, time_base, &stream_info)?;
    Ok(DecodedTrack {
        info,
        sample_rate: stream_info.sample_rate,
        start: Ticks(decoded.start.0.max(0)),
        samples: decoded.samples,
    })
}

/// Stream `index` of the open input `ctx`. Panics on an index that is not a stream.
pub(crate) fn stream(ctx: &ffi::AVFormatContext, index: usize) -> &ffi::AVStream {
    assert!(!ctx.streams.is_null() && index < ctx.nb_streams as usize);
    // SAFETY: `ctx` is open; `streams` holds `nb_streams` valid stream pointers, and the
    // index is below `nb_streams`.
    unsafe { &**ctx.streams.add(index) }
}

/// The facts of the AAC stream `st` with `channels` channels for [`decode_aac_packets`], and
/// its time base. `what` names the stream in the error of a stream with no sample rate or
/// time base.
pub(crate) fn aac_stream_info(
    st: &ffi::AVStream,
    channels: u16,
    what: impl FnOnce() -> String,
) -> Result<(ffi::AVRational, AudioStreamInfo), MediaError> {
    // SAFETY: `st` is a valid stream of an open input; its codec parameters are valid.
    let par = unsafe { &*st.codecpar };
    let extradata = if par.extradata.is_null() || par.extradata_size <= 0 {
        Bytes::new()
    } else {
        // SAFETY: `extradata` holds `extradata_size` bytes.
        Bytes::copy_from_slice(unsafe {
            std::slice::from_raw_parts(par.extradata, par.extradata_size as usize)
        })
    };
    let tb = st.time_base;
    let info = AudioStreamInfo {
        codec: AudioCodec::AacLc,
        sample_rate: par.sample_rate.max(0) as u32,
        channels,
        time_base: Rational::new(tb.num, tb.den),
        extradata,
        bitrate: par.bit_rate.clamp(0, i64::from(u32::MAX)) as u32,
    };
    if info.sample_rate == 0 || tb.num <= 0 || tb.den <= 0 {
        return Err(MediaError::InvalidConfig(format!(
            "{} has no sample rate or time base",
            what()
        )));
    }
    Ok((tb, info))
}

/// The decoded sound of one AAC stream, from [`decode_stream`].
pub(crate) struct DecodedStream {
    /// The stream time of the first packet in ticks: below zero for sound before the time
    /// zero of the file (an AAC priming frame of an edit list).
    pub(crate) start: Ticks,
    /// Interleaved float samples with the channels of the stream.
    pub(crate) samples: Vec<f32>,
}

/// Reads every packet of the AAC stream `index` of the open input `ctx` in one pass and
/// decodes them. `time_base` and `info` come from [`aac_stream_info`].
pub(crate) fn decode_stream(
    ctx: &mut ffi::AVFormatContext,
    index: usize,
    time_base: ffi::AVRational,
    info: &AudioStreamInfo,
) -> Result<DecodedStream, MediaError> {
    // SAFETY: Allocates an empty packet, freed below on every path.
    let mut pkt = unsafe { ffi::av_packet_alloc() };
    if pkt.is_null() {
        return Err(MediaError::InvalidConfig(
            "av_packet_alloc returned null".into(),
        ));
    }
    let mut packets = Vec::new();
    let mut first_pts = None;
    let read_result = loop {
        // SAFETY: `ctx` is open and `pkt` is a valid packet.
        let ret = unsafe { ffi::av_read_frame(ctx, pkt) };
        if ret == ffi::AVERROR_EOF {
            break Ok(());
        }
        if ret < 0 {
            break Err(ffmpeg_err("av_read_frame", ret));
        }
        // SAFETY: `av_read_frame` returned a packet; it is copied and then unreferenced.
        unsafe {
            if (*pkt).stream_index as usize == index {
                let pts = if (*pkt).pts == ffi::AV_NOPTS_VALUE {
                    (*pkt).dts
                } else {
                    (*pkt).pts
                };
                first_pts.get_or_insert(pts);
                let data = if (*pkt).data.is_null() || (*pkt).size <= 0 {
                    Bytes::new()
                } else {
                    Bytes::copy_from_slice(std::slice::from_raw_parts(
                        (*pkt).data,
                        (*pkt).size as usize,
                    ))
                };
                packets.push(Arc::new(Packet {
                    stream: StreamKind::Audio,
                    data,
                    pts,
                    dts: pts,
                    duration: (*pkt).duration,
                    keyframe: true,
                    time: Ticks(ffi::av_rescale_q(pts, time_base, TICKS_TB)),
                }));
            }
            ffi::av_packet_unref(pkt);
        }
    };
    // SAFETY: `pkt` was allocated above and is not used after this.
    unsafe { ffi::av_packet_free(&raw mut pkt) };
    read_result?;

    let samples = if packets.is_empty() {
        Vec::new()
    } else {
        decode_aac_packets(info, &packets)?.samples
    };
    Ok(DecodedStream {
        start: Ticks(rescale_to_ticks(first_pts.unwrap_or(0), time_base)),
        samples,
    })
}

/// `value` in units of `time_base` as ticks.
pub(crate) fn rescale_to_ticks(value: i64, time_base: ffi::AVRational) -> i64 {
    // SAFETY: Pure rational rescale.
    unsafe { ffi::av_rescale_q(value, time_base, TICKS_TB) }
}

/// The level of track `id` of the tracks file `path` in `columns` equal parts of the file
/// length (from the clip time zero), for the waveform lanes of the editor
/// (`design/v2/spec.md` section 13.4 rule 7). Each entry is `(peak_db, rms_db)`: the highest
/// sample and the average level (RMS over all channels) of the part, in dB below full level
/// and not below [`LEVEL_FLOOR_DB`]. One decode pass.
pub fn track_levels(
    path: &Path,
    id: TrackId,
    columns: usize,
) -> Result<Vec<(f32, f32)>, MediaError> {
    if columns == 0 {
        return Ok(Vec::new());
    }
    let span = read_tracks(path)?.duration;
    let track = decode_track(path, id)?;
    Ok(levels(&track, span, columns))
}

/// The column levels of `track` over `span` from the clip time zero.
fn levels(track: &DecodedTrack, span: Ticks, columns: usize) -> Vec<(f32, f32)> {
    let ch = usize::from(track.info.channels.max(1));
    let sr = i128::from(track.sample_rate.max(1));
    let span_frames = (i128::from(span.0.max(1)) * sr / i128::from(Ticks::PER_SECOND)).max(1);
    let start_frame = i128::from(track.start.0) * sr / i128::from(Ticks::PER_SECOND);
    let mut peak = vec![0f32; columns];
    let mut sum_sq = vec![0f64; columns];
    let mut count = vec![0u64; columns];
    for (f, frame) in track.samples.chunks_exact(ch).enumerate() {
        let at = start_frame + f as i128;
        if at < 0 {
            continue;
        }
        let column = ((at * columns as i128) / span_frames).min(columns as i128 - 1) as usize;
        for &s in frame {
            let a = s.abs();
            if a > peak[column] {
                peak[column] = a;
            }
            sum_sq[column] += f64::from(s) * f64::from(s);
        }
        count[column] += ch as u64;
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

#[cfg(test)]
mod tests {
    use super::*;

    /// 10 ms of a constant `value` at `time_ms`.
    fn chunk(time_ms: i64, channels: u16, value: f32) -> AudioChunk {
        AudioChunk {
            time: Ticks::from_millis(time_ms),
            sample_rate: 48_000,
            channels,
            samples: vec![value; 480 * usize::from(channels)],
        }
    }

    #[test]
    fn the_ring_keeps_the_last_seconds_of_each_track_in_blocks() {
        let ring = TrackRing::new(Ticks::from_secs(2));
        for i in 0..500i64 {
            ring.push(TrackId::Mic, &chunk(i * 10, 1, 0.5));
            ring.push(TrackId::Game, &chunk(i * 10, 2, -0.25));
        }
        // 5 s pushed in 1 s blocks, 2 s kept: the blocks from 2 s on (3 s of sound).
        assert_eq!(ring.bytes(), 3 * 48_000 * 3 * 2);
        let clip = ring.clip(Ticks::from_millis(3_000), Ticks::from_millis(4_000));
        let ids: Vec<TrackId> = clip.tracks.iter().map(|t| t.id).collect();
        assert_eq!(ids, [TrackId::Game, TrackId::Mic]);
        assert_eq!(clip.end, Ticks::from_millis(4_000));
        let game = &clip.tracks[0];
        assert_eq!((game.sample_rate, game.channels), (48_000, 2));
        let times: Vec<Ticks> = game.blocks.iter().map(|b| b.time).collect();
        assert_eq!(times, [Ticks::from_secs(3), Ticks::from_secs(4)]);
        assert!(matches!(
            &game.blocks[0].samples,
            BlockSamples::Pcm(samples) if samples[0] == -8192
        ));
        assert!(matches!(
            &clip.tracks[1].blocks[0].samples,
            BlockSamples::Pcm(samples) if samples[0] == 16384
        ));

        // A block that a clip holds stays as it is: the next chunk starts a new block.
        ring.push(TrackId::Game, &chunk(5_000, 2, 0.0));
        let held = ring.clip(Ticks::from_millis(5_000), Ticks::from_secs(10));
        ring.push(TrackId::Game, &chunk(5_010, 2, 0.0));
        assert_eq!(held.tracks[0].blocks[0].frames(2), 480);
        assert_eq!(held.tracks[0].blocks[0].bytes(), 0);
        let after = ring.clip(Ticks::from_millis(5_000), Ticks::from_secs(10));
        let times: Vec<Ticks> = after.tracks[0].blocks.iter().map(|b| b.time).collect();
        assert_eq!(times, [Ticks::from_secs(5), Ticks::from_millis(5_010)]);
        // A gap starts a new block too.
        ring.push(TrackId::Game, &chunk(6_000, 2, 0.0));
        let after = ring.clip(Ticks::from_millis(5_500), Ticks::from_secs(10));
        assert_eq!(after.tracks[0].blocks[0].time, Ticks::from_secs(6));

        // A new format starts the track again.
        ring.push(TrackId::Mic, &chunk(6_000, 2, 0.0));
        let all = ring.clip(Ticks::ZERO, Ticks::from_secs(10));
        assert_eq!(all.tracks[1].channels, 2);
        assert_eq!(all.tracks[1].blocks.len(), 1);
        ring.clear();
        assert_eq!(ring.bytes(), 0);
        assert!(
            ring.clip(Ticks::ZERO, Ticks::from_secs(10))
                .tracks
                .is_empty()
        );
    }

    #[test]
    fn levels_split_the_span_into_columns_from_time_zero() {
        // 1 s mono track that starts 0.5 s after time zero, in a 2 s span: half at 0.5,
        // half silent.
        let mut samples = vec![0.5f32; 24_000];
        samples.extend(vec![0.0f32; 24_000]);
        let track = DecodedTrack {
            info: TrackInfo::new(TrackId::Mic, 1),
            sample_rate: 48_000,
            start: Ticks::from_millis(500),
            samples,
        };
        let cols = levels(&track, Ticks::from_secs(2), 4);
        let half = 20.0 * 0.5f32.log10();
        assert_eq!(cols[0], (LEVEL_FLOOR_DB, LEVEL_FLOOR_DB));
        assert!((cols[1].0 - half).abs() < 1e-4 && (cols[1].1 - half).abs() < 1e-4);
        assert_eq!(cols[2], (LEVEL_FLOOR_DB, LEVEL_FLOOR_DB));
        assert_eq!(cols[3], (LEVEL_FLOOR_DB, LEVEL_FLOOR_DB));
    }
}
