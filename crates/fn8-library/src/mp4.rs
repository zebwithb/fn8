//! Pure-Rust, safe ISO BMFF (MP4) box reader for extracting clip duration and video dimensions.
//!
//! Reads `moov/mvhd` (duration and timescale) and the video `trak/tkhd` (display width and height),
//! plus optional `mdia/mdhd` and `mdia/minf/stbl/stts` for frame rate estimation.
//! All reads are bounds-checked and stream over `Read + Seek` so large `mdat` payloads are skipped
//! without loading them into memory.

use std::fs::File;
use std::io::{self, BufReader, Cursor, Read, Seek, SeekFrom};
use std::path::Path;

use fn8_types::tracks::{TrackId, TrackInfo as ClipTrack};

/// Maximum nesting depth permitted when traversing container boxes.
const MAX_BOX_DEPTH: u8 = 8;

/// Errors returned by the MP4 box reader.
#[derive(Debug, thiserror::Error)]
pub enum Mp4Error {
    /// Underlying I/O failure while reading or seeking.
    #[error("MP4 I/O error: {0}")]
    Io(#[from] io::Error),
    /// A box extends past the end of its enclosing container or the file.
    #[error(
        "truncated MP4 box '{box_type}': expected end at {expected_end}, available {available}"
    )]
    TruncatedBox {
        /// Four-character box type, formatted lossily as ASCII.
        box_type: String,
        /// Byte offset where the box claimed to end.
        expected_end: u64,
        /// Maximum valid end offset within the enclosing container.
        available: u64,
    },
    /// A box declared an invalid size (for example, less than its own header size).
    #[error("invalid MP4 box size {size} for '{box_type}'")]
    InvalidBoxSize {
        /// Four-character box type, formatted lossily as ASCII.
        box_type: String,
        /// Declared box size in bytes.
        size: u64,
    },
    /// A full box used a version that this reader does not support.
    #[error("unsupported version {version} in MP4 box '{box_type}'")]
    UnsupportedBoxVersion {
        /// Four-character box type, formatted lossily as ASCII.
        box_type: String,
        /// Unsupported box version number.
        version: u8,
    },
    /// The file contains no `moov` box.
    #[error("MP4 file is missing a 'moov' box")]
    MissingMoov,
    /// The `moov` box contains no `mvhd` box.
    #[error("MP4 'moov' box is missing an 'mvhd' box")]
    MissingMvhd,
    /// The `moov` box contains no video track with valid dimensions.
    #[error("MP4 'moov' box is missing a video track")]
    MissingVideoTrack,
    /// A box contains semantically invalid metadata (for example a zero timescale).
    #[error("invalid MP4 metadata: {0}")]
    InvalidData(&'static str),
    /// Container nesting exceeded the safety limit.
    #[error("MP4 box nesting exceeds maximum depth")]
    NestingTooDeep,
}

/// Metadata extracted from an MP4 file's `moov` container.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mp4Info {
    /// Movie duration in milliseconds (derived from `moov/mvhd`).
    pub duration_ms: u32,
    /// Movie timescale in units per second (from `moov/mvhd`).
    pub timescale: u32,
    /// Movie duration in `timescale` units (from `moov/mvhd`).
    pub duration_units: u64,
    /// Display width of the video track in pixels (from `trak/tkhd`).
    pub width: u32,
    /// Display height of the video track in pixels (from `trak/tkhd`).
    pub height: u32,
    /// Estimated frame rate in frames per second (from `mdhd` + `stts`), or `0` if unavailable.
    pub fps: u32,
}

/// Parsed box header with validated byte boundaries.
#[derive(Clone, Copy, Debug)]
struct BoxHeader {
    box_type: [u8; 4],
    payload_start: u64,
    box_end: u64,
}

/// Parsed movie header (`mvhd`) fields.
#[derive(Clone, Copy, Debug)]
struct MvhdInfo {
    timescale: u32,
    duration_units: u64,
    duration_ms: u32,
}

/// Parsed fields for a single `trak` container.
#[derive(Clone, Copy, Debug, Default)]
struct TrackInfo {
    handler_type: Option<[u8; 4]>,
    /// The track whose title is the `hdlr` name (the tracks file of WP-A4).
    track_id: Option<TrackId>,
    /// The channel count of the first audio sample entry (`stsd`).
    channels: Option<u16>,
    width: Option<u32>,
    height: Option<u32>,
    mdhd_timescale: Option<u32>,
    stts_samples: u128,
    stts_delta: u128,
}

impl TrackInfo {
    fn estimated_fps(&self) -> u32 {
        let Some(timescale) = self.mdhd_timescale else {
            return 0;
        };
        if timescale == 0 || self.stts_samples == 0 || self.stts_delta == 0 {
            return 0;
        }
        let Some(num) = self.stts_samples.checked_mul(u128::from(timescale)) else {
            return 0;
        };
        let rounded = (num.saturating_add(self.stts_delta / 2)) / self.stts_delta;
        u32::try_from(rounded).unwrap_or(u32::MAX)
    }
}

/// Reads and parses MP4 metadata from a file on disk.
pub fn read_mp4_info(path: &Path) -> Result<Mp4Info, Mp4Error> {
    let file = File::open(path)?;
    let total_len = file.metadata()?.len();
    let mut reader = BufReader::new(file);
    parse_mp4_reader(&mut reader, total_len)
}

/// Parses MP4 metadata directly from an in-memory byte slice.
pub fn parse_mp4_bytes(bytes: &[u8]) -> Result<Mp4Info, Mp4Error> {
    let total_len = bytes.len() as u64;
    let mut cursor = Cursor::new(bytes);
    parse_mp4_reader(&mut cursor, total_len)
}

/// Parses MP4 metadata from any seekable reader whose total byte length is `total_len`.
pub fn parse_mp4_reader<R: Read + Seek>(
    reader: &mut R,
    total_len: u64,
) -> Result<Mp4Info, Mp4Error> {
    if total_len == 0 {
        return Err(Mp4Error::MissingMoov);
    }

    let mut parsed_moov: Option<Mp4Info> = None;
    let mut offset: u64 = 0;

    while offset < total_len {
        let header = read_box_header(reader, offset, total_len)?;
        if header.box_type == *b"moov" && parsed_moov.is_none() {
            parsed_moov = Some(parse_moov(reader, header.payload_start, header.box_end, 1)?);
        }
        offset = header.box_end;
    }

    parsed_moov.ok_or(Mp4Error::MissingMoov)
}

/// Reads the tracks of a tracks file (`fn8_types::tracks`): each sound track whose `hdlr`
/// name is a [`TrackId::title`], with the channel count of its sample entry, in file order.
pub fn read_track_list(path: &Path) -> Result<Vec<ClipTrack>, Mp4Error> {
    let file = File::open(path)?;
    let total_len = file.metadata()?.len();
    let mut reader = BufReader::new(file);
    let mut offset: u64 = 0;
    while offset < total_len {
        let header = read_box_header(&mut reader, offset, total_len)?;
        if header.box_type == *b"moov" {
            return parse_moov_tracks(&mut reader, header.payload_start, header.box_end);
        }
        offset = header.box_end;
    }
    Err(Mp4Error::MissingMoov)
}

fn parse_moov_tracks<R: Read + Seek>(
    reader: &mut R,
    start: u64,
    end: u64,
) -> Result<Vec<ClipTrack>, Mp4Error> {
    let mut tracks = Vec::new();
    let mut offset = start;
    while offset < end {
        let header = read_box_header(reader, offset, end)?;
        if header.box_type == *b"trak" {
            let track = parse_trak(reader, header.payload_start, header.box_end, 2)?;
            if let (Some(b"soun"), Some(id), Some(channels)) =
                (track.handler_type.as_ref(), track.track_id, track.channels)
            {
                tracks.push(ClipTrack::new(id, channels));
            }
        }
        offset = header.box_end;
    }
    Ok(tracks)
}

fn format_fourcc(fourcc: [u8; 4]) -> String {
    fourcc
        .iter()
        .map(|&b| {
            if b.is_ascii_graphic() || b == b' ' {
                char::from(b)
            } else {
                '?'
            }
        })
        .collect()
}

fn read_exact_at<R: Read + Seek>(
    reader: &mut R,
    offset: u64,
    buf: &mut [u8],
    box_type: [u8; 4],
    available: u64,
) -> Result<(), Mp4Error> {
    let expected_end = offset
        .checked_add(buf.len() as u64)
        .ok_or(Mp4Error::InvalidBoxSize {
            box_type: format_fourcc(box_type),
            size: u64::MAX,
        })?;
    if expected_end > available {
        return Err(Mp4Error::TruncatedBox {
            box_type: format_fourcc(box_type),
            expected_end,
            available,
        });
    }
    reader.seek(SeekFrom::Start(offset))?;
    match reader.read_exact(buf) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::UnexpectedEof => Err(Mp4Error::TruncatedBox {
            box_type: format_fourcc(box_type),
            expected_end,
            available,
        }),
        Err(err) => Err(Mp4Error::Io(err)),
    }
}

fn read_box_header<R: Read + Seek>(
    reader: &mut R,
    offset: u64,
    container_end: u64,
) -> Result<BoxHeader, Mp4Error> {
    let remaining = container_end
        .checked_sub(offset)
        .ok_or(Mp4Error::TruncatedBox {
            box_type: "????".to_owned(),
            expected_end: offset,
            available: container_end,
        })?;
    if remaining < 8 {
        return Err(Mp4Error::TruncatedBox {
            box_type: "????".to_owned(),
            expected_end: offset.saturating_add(8),
            available: container_end,
        });
    }

    let mut head = [0u8; 8];
    read_exact_at(reader, offset, &mut head, *b"????", container_end)?;

    let size32 = u32::from_be_bytes([head[0], head[1], head[2], head[3]]);
    let box_type = [head[4], head[5], head[6], head[7]];

    let (header_len, box_end) = match size32 {
        0 => (8u64, container_end),
        1 => {
            if remaining < 16 {
                return Err(Mp4Error::TruncatedBox {
                    box_type: format_fourcc(box_type),
                    expected_end: offset.saturating_add(16),
                    available: container_end,
                });
            }
            let mut large = [0u8; 8];
            read_exact_at(reader, offset + 8, &mut large, box_type, container_end)?;
            let size64 = u64::from_be_bytes(large);
            if size64 < 16 {
                return Err(Mp4Error::InvalidBoxSize {
                    box_type: format_fourcc(box_type),
                    size: size64,
                });
            }
            let end = offset.checked_add(size64).ok_or(Mp4Error::InvalidBoxSize {
                box_type: format_fourcc(box_type),
                size: size64,
            })?;
            if end > container_end {
                return Err(Mp4Error::TruncatedBox {
                    box_type: format_fourcc(box_type),
                    expected_end: end,
                    available: container_end,
                });
            }
            (16u64, end)
        }
        2..=7 => {
            return Err(Mp4Error::InvalidBoxSize {
                box_type: format_fourcc(box_type),
                size: u64::from(size32),
            });
        }
        n => {
            let end = offset
                .checked_add(u64::from(n))
                .ok_or(Mp4Error::InvalidBoxSize {
                    box_type: format_fourcc(box_type),
                    size: u64::from(n),
                })?;
            if end > container_end {
                return Err(Mp4Error::TruncatedBox {
                    box_type: format_fourcc(box_type),
                    expected_end: end,
                    available: container_end,
                });
            }
            (8u64, end)
        }
    };

    Ok(BoxHeader {
        box_type,
        payload_start: offset + header_len,
        box_end,
    })
}

fn parse_moov<R: Read + Seek>(
    reader: &mut R,
    start: u64,
    end: u64,
    depth: u8,
) -> Result<Mp4Info, Mp4Error> {
    if depth > MAX_BOX_DEPTH {
        return Err(Mp4Error::NestingTooDeep);
    }

    let mut mvhd: Option<MvhdInfo> = None;
    let mut tracks: Vec<TrackInfo> = Vec::new();

    let mut offset = start;
    while offset < end {
        let header = read_box_header(reader, offset, end)?;
        match &header.box_type {
            b"mvhd" => {
                mvhd = Some(parse_mvhd(reader, header.payload_start, header.box_end)?);
            }
            b"trak" => {
                let track = parse_trak(reader, header.payload_start, header.box_end, depth + 1)?;
                tracks.push(track);
            }
            _ => {}
        }
        offset = header.box_end;
    }

    let mvhd = mvhd.ok_or(Mp4Error::MissingMvhd)?;

    // Prefer an explicit video track (`hdlr` == "vide"). If no track has an `hdlr` box at all,
    // fall back to the first track with non-zero dimensions in `tkhd`.
    let any_handler = tracks.iter().any(|t| t.handler_type.is_some());
    let video_track = tracks
        .iter()
        .find(|t| t.handler_type == Some(*b"vide") && t.width.is_some() && t.height.is_some())
        .or_else(|| {
            if any_handler {
                None
            } else {
                tracks
                    .iter()
                    .find(|t| matches!((t.width, t.height), (Some(w), Some(h)) if w > 0 && h > 0))
            }
        })
        .ok_or(Mp4Error::MissingVideoTrack)?;

    let width = video_track.width.ok_or(Mp4Error::MissingVideoTrack)?;
    let height = video_track.height.ok_or(Mp4Error::MissingVideoTrack)?;
    if width == 0 || height == 0 {
        return Err(Mp4Error::InvalidData(
            "video track has zero width or height",
        ));
    }

    Ok(Mp4Info {
        duration_ms: mvhd.duration_ms,
        timescale: mvhd.timescale,
        duration_units: mvhd.duration_units,
        width,
        height,
        fps: video_track.estimated_fps(),
    })
}

fn parse_mvhd<R: Read + Seek>(reader: &mut R, start: u64, end: u64) -> Result<MvhdInfo, Mp4Error> {
    let payload_len = end.saturating_sub(start);
    if payload_len < 4 {
        return Err(Mp4Error::TruncatedBox {
            box_type: "mvhd".to_owned(),
            expected_end: start.saturating_add(4),
            available: end,
        });
    }

    let mut vf = [0u8; 4];
    read_exact_at(reader, start, &mut vf, *b"mvhd", end)?;
    let version = vf[0];

    let (timescale, duration_units) = match version {
        0 => {
            if payload_len < 20 {
                return Err(Mp4Error::TruncatedBox {
                    box_type: "mvhd".to_owned(),
                    expected_end: start.saturating_add(20),
                    available: end,
                });
            }
            let mut buf = [0u8; 16];
            read_exact_at(reader, start + 4, &mut buf, *b"mvhd", end)?;
            let timescale = u32::from_be_bytes([buf[8], buf[9], buf[10], buf[11]]);
            let duration = u32::from_be_bytes([buf[12], buf[13], buf[14], buf[15]]);
            (timescale, u64::from(duration))
        }
        1 => {
            if payload_len < 32 {
                return Err(Mp4Error::TruncatedBox {
                    box_type: "mvhd".to_owned(),
                    expected_end: start.saturating_add(32),
                    available: end,
                });
            }
            let mut buf = [0u8; 28];
            read_exact_at(reader, start + 4, &mut buf, *b"mvhd", end)?;
            let timescale = u32::from_be_bytes([buf[16], buf[17], buf[18], buf[19]]);
            let duration = u64::from_be_bytes([
                buf[20], buf[21], buf[22], buf[23], buf[24], buf[25], buf[26], buf[27],
            ]);
            (timescale, duration)
        }
        other => {
            return Err(Mp4Error::UnsupportedBoxVersion {
                box_type: "mvhd".to_owned(),
                version: other,
            });
        }
    };

    if timescale == 0 {
        return Err(Mp4Error::InvalidData("mvhd timescale is zero"));
    }

    let ts = u128::from(timescale);
    let dur_ms_u128 = (u128::from(duration_units) * 1_000 + ts / 2) / ts;
    let duration_ms = u32::try_from(dur_ms_u128).unwrap_or(u32::MAX);

    Ok(MvhdInfo {
        timescale,
        duration_units,
        duration_ms,
    })
}

fn parse_trak<R: Read + Seek>(
    reader: &mut R,
    start: u64,
    end: u64,
    depth: u8,
) -> Result<TrackInfo, Mp4Error> {
    if depth > MAX_BOX_DEPTH {
        return Err(Mp4Error::NestingTooDeep);
    }

    let mut info = TrackInfo::default();
    let mut offset = start;
    while offset < end {
        let header = read_box_header(reader, offset, end)?;
        match &header.box_type {
            b"tkhd" => {
                let (w, h) = parse_tkhd(reader, header.payload_start, header.box_end)?;
                info.width = Some(w);
                info.height = Some(h);
            }
            b"mdia" => {
                parse_mdia(
                    reader,
                    header.payload_start,
                    header.box_end,
                    depth + 1,
                    &mut info,
                )?;
            }
            _ => {}
        }
        offset = header.box_end;
    }

    Ok(info)
}

fn parse_tkhd<R: Read + Seek>(
    reader: &mut R,
    start: u64,
    end: u64,
) -> Result<(u32, u32), Mp4Error> {
    let payload_len = end.saturating_sub(start);
    if payload_len < 4 {
        return Err(Mp4Error::TruncatedBox {
            box_type: "tkhd".to_owned(),
            expected_end: start.saturating_add(4),
            available: end,
        });
    }

    let mut vf = [0u8; 4];
    read_exact_at(reader, start, &mut vf, *b"tkhd", end)?;
    let version = vf[0];

    let width_offset = match version {
        0 => 76u64,
        1 => 88u64,
        other => {
            return Err(Mp4Error::UnsupportedBoxVersion {
                box_type: "tkhd".to_owned(),
                version: other,
            });
        }
    };

    let needed = width_offset + 8;
    if payload_len < needed {
        return Err(Mp4Error::TruncatedBox {
            box_type: "tkhd".to_owned(),
            expected_end: start.saturating_add(needed),
            available: end,
        });
    }

    let mut dims = [0u8; 8];
    read_exact_at(reader, start + width_offset, &mut dims, *b"tkhd", end)?;
    // tkhd stores width and height as unsigned 16.16 fixed-point numbers.
    let width = u32::from_be_bytes([dims[0], dims[1], dims[2], dims[3]]) >> 16;
    let height = u32::from_be_bytes([dims[4], dims[5], dims[6], dims[7]]) >> 16;

    Ok((width, height))
}

fn parse_mdia<R: Read + Seek>(
    reader: &mut R,
    start: u64,
    end: u64,
    depth: u8,
    info: &mut TrackInfo,
) -> Result<(), Mp4Error> {
    if depth > MAX_BOX_DEPTH {
        return Err(Mp4Error::NestingTooDeep);
    }

    let mut offset = start;
    while offset < end {
        let header = read_box_header(reader, offset, end)?;
        match &header.box_type {
            b"hdlr" => {
                let (handler, track_id) = parse_hdlr(reader, header.payload_start, header.box_end)?;
                info.handler_type = Some(handler);
                info.track_id = track_id;
            }
            b"mdhd" => {
                info.mdhd_timescale = Some(parse_mdhd_timescale(
                    reader,
                    header.payload_start,
                    header.box_end,
                )?);
            }
            b"minf" => {
                parse_minf(
                    reader,
                    header.payload_start,
                    header.box_end,
                    depth + 1,
                    info,
                )?;
            }
            _ => {}
        }
        offset = header.box_end;
    }

    Ok(())
}

/// The handler type and the track whose title is the handler name, if any.
fn parse_hdlr<R: Read + Seek>(
    reader: &mut R,
    start: u64,
    end: u64,
) -> Result<([u8; 4], Option<TrackId>), Mp4Error> {
    /// Longer names are not a track title.
    const MAX_NAME: u64 = 64;
    let payload_len = end.saturating_sub(start);
    if payload_len < 12 {
        return Err(Mp4Error::TruncatedBox {
            box_type: "hdlr".to_owned(),
            expected_end: start.saturating_add(12),
            available: end,
        });
    }

    let mut handler = [0u8; 4];
    read_exact_at(reader, start + 8, &mut handler, *b"hdlr", end)?;
    // version and flags (4), pre_defined (4), handler_type (4), reserved (12), then the name:
    // a C string in MP4, a Pascal string in QuickTime files.
    let name_len = payload_len.saturating_sub(24);
    if name_len == 0 || name_len > MAX_NAME {
        return Ok((handler, None));
    }
    let mut name = vec![0u8; name_len as usize];
    read_exact_at(reader, start + 24, &mut name, *b"hdlr", end)?;
    let mut text: &[u8] = &name;
    while let [rest @ .., 0] = text {
        text = rest;
    }
    if let [len, rest @ ..] = text
        && usize::from(*len) == rest.len()
    {
        text = rest;
    }
    let id = std::str::from_utf8(text).ok().and_then(TrackId::from_title);
    Ok((handler, id))
}

/// The channel count of the first sample entry of an `stsd` box, if it is an audio entry.
fn parse_stsd_channels<R: Read + Seek>(
    reader: &mut R,
    start: u64,
    end: u64,
) -> Result<Option<u16>, Mp4Error> {
    // version and flags (4), entry_count (4), then the first entry.
    if end.saturating_sub(start) < 16 {
        return Ok(None);
    }
    let entry = read_box_header(reader, start + 8, end)?;
    // reserved (6), data_reference_index (2), version (2), revision (2), vendor (4), then
    // channelcount (2) of an AudioSampleEntry.
    if entry.box_end.saturating_sub(entry.payload_start) < 18 {
        return Ok(None);
    }
    let mut channels = [0u8; 2];
    read_exact_at(
        reader,
        entry.payload_start + 16,
        &mut channels,
        entry.box_type,
        entry.box_end,
    )?;
    Ok(Some(u16::from_be_bytes(channels)).filter(|&c| c > 0))
}

fn parse_mdhd_timescale<R: Read + Seek>(
    reader: &mut R,
    start: u64,
    end: u64,
) -> Result<u32, Mp4Error> {
    let payload_len = end.saturating_sub(start);
    if payload_len < 4 {
        return Err(Mp4Error::TruncatedBox {
            box_type: "mdhd".to_owned(),
            expected_end: start.saturating_add(4),
            available: end,
        });
    }

    let mut vf = [0u8; 4];
    read_exact_at(reader, start, &mut vf, *b"mdhd", end)?;
    let ts_offset = match vf[0] {
        0 => 12u64,
        1 => 20u64,
        other => {
            return Err(Mp4Error::UnsupportedBoxVersion {
                box_type: "mdhd".to_owned(),
                version: other,
            });
        }
    };

    if payload_len < ts_offset + 4 {
        return Err(Mp4Error::TruncatedBox {
            box_type: "mdhd".to_owned(),
            expected_end: start.saturating_add(ts_offset + 4),
            available: end,
        });
    }

    let mut ts = [0u8; 4];
    read_exact_at(reader, start + ts_offset, &mut ts, *b"mdhd", end)?;
    Ok(u32::from_be_bytes(ts))
}

fn parse_minf<R: Read + Seek>(
    reader: &mut R,
    start: u64,
    end: u64,
    depth: u8,
    info: &mut TrackInfo,
) -> Result<(), Mp4Error> {
    if depth > MAX_BOX_DEPTH {
        return Err(Mp4Error::NestingTooDeep);
    }

    let mut offset = start;
    while offset < end {
        let header = read_box_header(reader, offset, end)?;
        if &header.box_type == b"stbl" {
            parse_stbl(
                reader,
                header.payload_start,
                header.box_end,
                depth + 1,
                info,
            )?;
        }
        offset = header.box_end;
    }
    Ok(())
}

fn parse_stbl<R: Read + Seek>(
    reader: &mut R,
    start: u64,
    end: u64,
    depth: u8,
    info: &mut TrackInfo,
) -> Result<(), Mp4Error> {
    if depth > MAX_BOX_DEPTH {
        return Err(Mp4Error::NestingTooDeep);
    }

    let mut offset = start;
    while offset < end {
        let header = read_box_header(reader, offset, end)?;
        if &header.box_type == b"stts" {
            let (samples, delta) = parse_stts(reader, header.payload_start, header.box_end)?;
            info.stts_samples = samples;
            info.stts_delta = delta;
        } else if &header.box_type == b"stsd" {
            info.channels = parse_stsd_channels(reader, header.payload_start, header.box_end)?;
        }
        offset = header.box_end;
    }
    Ok(())
}

fn parse_stts<R: Read + Seek>(
    reader: &mut R,
    start: u64,
    end: u64,
) -> Result<(u128, u128), Mp4Error> {
    let payload_len = end.saturating_sub(start);
    if payload_len < 8 {
        return Err(Mp4Error::TruncatedBox {
            box_type: "stts".to_owned(),
            expected_end: start.saturating_add(8),
            available: end,
        });
    }

    let mut head = [0u8; 8];
    read_exact_at(reader, start, &mut head, *b"stts", end)?;
    let entry_count = u64::from(u32::from_be_bytes([head[4], head[5], head[6], head[7]]));

    let entries_bytes = entry_count.checked_mul(8).ok_or(Mp4Error::InvalidBoxSize {
        box_type: "stts".to_owned(),
        size: u64::MAX,
    })?;
    let expected_end = start
        .checked_add(8)
        .and_then(|v| v.checked_add(entries_bytes))
        .ok_or(Mp4Error::InvalidBoxSize {
            box_type: "stts".to_owned(),
            size: u64::MAX,
        })?;
    if expected_end > end {
        return Err(Mp4Error::TruncatedBox {
            box_type: "stts".to_owned(),
            expected_end,
            available: end,
        });
    }

    reader.seek(SeekFrom::Start(start + 8))?;
    let mut total_samples: u128 = 0;
    let mut total_delta: u128 = 0;
    let mut entry = [0u8; 8];
    for _ in 0..entry_count {
        reader.read_exact(&mut entry)?;
        let count = u128::from(u32::from_be_bytes([entry[0], entry[1], entry[2], entry[3]]));
        let delta = u128::from(u32::from_be_bytes([entry[4], entry[5], entry[6], entry[7]]));
        total_samples = total_samples.saturating_add(count);
        total_delta = total_delta.saturating_add(count.saturating_mul(delta));
    }

    Ok((total_samples, total_delta))
}
