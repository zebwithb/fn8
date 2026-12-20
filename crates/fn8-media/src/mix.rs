//! The mixed sound of a clip file itself (WP-GP24): the default audio stream of the MP4, for
//! the editor of a clip with no tracks file (a clip of an old fn8 version, a clip whose
//! tracks file is gone, an MP4 of another program).
//!
//! The decode reuses the packet reader and the AAC decoder of the tracks file
//! ([`crate::tracks`]). It opens the clip with a handle that lets another program rename or
//! delete the clip while the decode runs, as the player does (`docs/workplan/WP-GP16.md`).

use std::ffi::{CStr, CString, c_int};
use std::fs::File;
use std::io::{ErrorKind, Read, Seek, SeekFrom};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::Arc;

use fn8_types::Ticks;
use rsmpeg::avformat::{
    AVFormatContextInput, AVIOContextContainer, AVIOContextCustom, ReadPacketCallback, SeekCallback,
};
use rsmpeg::avutil::AVMem;
use rsmpeg::ffi;

use crate::error::{MediaError, ffmpeg_err};
use crate::tracks::{aac_stream_info, decode_stream, rescale_to_ticks, stream};

/// The decoded mixed sound of a clip file, from [`decode_mix`].
#[derive(Clone, Debug, PartialEq)]
pub struct DecodedMix {
    /// Samples per second: the rate of the audio stream.
    pub sample_rate: u32,
    /// The channels of the samples: 1 or 2.
    pub channels: u16,
    /// The time of the first sample after the clip time zero (the start of the video stream).
    /// Never below zero: sound before the time zero is cut.
    pub start: Ticks,
    /// Interleaved float samples with [`DecodedMix::channels`] channels, full level 1.0.
    pub samples: Vec<f32>,
}

/// The longest sound that [`decode_mix`] decodes: 3 times the longest clip that fn8 saves. A
/// longer file (a recording of hours that lies in the clip folder) would hold gigabytes.
pub const MAX_MIX_SECONDS: i64 = 15 * 60;

/// Decodes the first audio stream of the clip file `path` in one pass, in the form of
/// [`crate::decode_track`]: the rate of the stream, interleaved float samples, the start after
/// the clip time zero. It is the stream that the waveform and the export of the clip use. A
/// stream with more than 2 channels gives its first 2 (front left and right). A clip with no
/// audio stream gives [`MediaError::NoAudio`]; an audio stream that is not AAC, or that is
/// longer than [`MAX_MIX_SECONDS`], gives [`MediaError::InvalidConfig`].
///
/// The clip stays open only during the call, with a handle that lets other programs rename
/// and delete it. For a clip of 5 minutes at 48 kHz stereo the result holds 115.2 MB of
/// samples.
pub fn decode_mix(path: &Path) -> Result<DecodedMix, MediaError> {
    let mut input = open_shared_input(path)?;
    decode_input(&mut input, path, MAX_MIX_SECONDS)
}

/// The decode of [`decode_mix`] on the open clip `input`, for a sound of at most
/// `max_seconds`.
fn decode_input(
    input: &mut AVFormatContextInput,
    path: &Path,
    max_seconds: i64,
) -> Result<DecodedMix, MediaError> {
    // SAFETY: `input` is open and owned by the caller; nothing else uses it during the call.
    let ctx = unsafe { &mut *input.as_mut_ptr() };
    let index = first_stream(ctx, ffi::AVMEDIA_TYPE_AUDIO).ok_or_else(|| MediaError::NoAudio {
        path: path.to_path_buf(),
    })?;
    let st = stream(ctx, index);
    // SAFETY: `st` is a stream of the open input; its codec parameters are valid.
    let (codec_id, channels) = unsafe {
        let par = &*st.codecpar;
        (par.codec_id, par.ch_layout.nb_channels)
    };
    if codec_id != ffi::AV_CODEC_ID_AAC {
        // SAFETY: `avcodec_get_name` returns a static C string for any codec id.
        let name = unsafe { CStr::from_ptr(ffi::avcodec_get_name(codec_id)) };
        return Err(MediaError::InvalidConfig(format!(
            "the audio stream of {} is {}: only AAC decodes",
            path.display(),
            name.to_string_lossy()
        )));
    }
    let channels = u16::try_from(channels)
        .ok()
        .filter(|&c| c > 0)
        .ok_or_else(|| {
            MediaError::InvalidConfig(format!(
                "the audio stream of {} has {channels} channels",
                path.display()
            ))
        })?;
    let (time_base, info) = aac_stream_info(st, channels, || {
        format!("the audio stream of {}", path.display())
    })?;
    // The decode holds the whole sound. The count of the AAC frames comes from the index of
    // the file (1,024 samples each), so a wrong duration field does not pass the limit.
    let max_packets = max_seconds.saturating_mul(i64::from(info.sample_rate)) / 1024 + 64;
    let max_duration = max_seconds.saturating_mul(i64::from(ffi::AV_TIME_BASE));
    if st.nb_frames > max_packets || ctx.duration > max_duration {
        return Err(MediaError::InvalidConfig(format!(
            "the sound of {} is longer than {} minutes",
            path.display(),
            max_seconds / 60
        )));
    }
    let start_of = |st: &ffi::AVStream| {
        if st.start_time == ffi::AV_NOPTS_VALUE {
            0
        } else {
            st.start_time
        }
    };
    // The end of the sound by the edit list of the file: the encoder pads the last frame.
    let stream_end = (st.duration > 0)
        .then(|| rescale_to_ticks(start_of(st).saturating_add(st.duration), st.time_base));
    let video_zero = first_stream(ctx, ffi::AVMEDIA_TYPE_VIDEO).map_or(0, |video| {
        let st = stream(ctx, video);
        rescale_to_ticks(start_of(st), st.time_base)
    });
    // Only the audio stream is read: the demuxer skips the bytes of each other stream (the
    // video of a clip is most of the file).
    for other in (0..ctx.nb_streams as usize).filter(|&other| other != index) {
        // SAFETY: `streams` holds `nb_streams` valid stream pointers of the open input, and
        // no reference to a stream is alive here.
        unsafe { (**ctx.streams.add(other)).discard = ffi::AVDISCARD_ALL };
    }
    let decoded = decode_stream(ctx, index, time_base, &info)?;

    let ch = usize::from(channels);
    let rate = u128::from(info.sample_rate);
    // The frames in `ticks`, rounded up (0 for a negative time).
    let frames_in = |ticks: i64| {
        let ticks = u128::try_from(ticks).unwrap_or(0);
        let frames = (ticks * rate).div_ceil(Ticks::PER_SECOND as u128);
        usize::try_from(frames).unwrap_or(usize::MAX)
    };
    let mut samples = decoded.samples;
    let mut start = decoded.start.0;
    if start < video_zero {
        // The sound before the time zero: the priming frame of the AAC encoder, or sound
        // before the first video frame.
        let cut = frames_in(video_zero.saturating_sub(start))
            .saturating_mul(ch)
            .min(samples.len());
        samples.drain(..cut);
        start = video_zero;
    }
    // A damaged time (an overflow of the rescale) gives an end before the start: no cut then.
    if let Some(end) = stream_end.filter(|&end| end > start) {
        samples.truncate(frames_in(end.saturating_sub(start)).saturating_mul(ch));
    }
    let start = start.saturating_sub(video_zero).max(0);
    let channels = if ch > 2 {
        front_pair(&mut samples, ch);
        2
    } else {
        channels
    };
    Ok(DecodedMix {
        sample_rate: info.sample_rate,
        channels,
        start: Ticks(start),
        samples,
    })
}

/// The index of the first stream of `kind`: the stream that the probe of the export takes
/// (`fn8_export::probe`), so the editor plays the sound that it draws and exports.
fn first_stream(ctx: &ffi::AVFormatContext, kind: ffi::AVMediaType) -> Option<usize> {
    (0..ctx.nb_streams as usize).find(|&index| {
        // SAFETY: `index` is below `nb_streams`; the codec parameters of a stream of an open
        // input are valid.
        unsafe { (*stream(ctx, index).codecpar).codec_type == kind }
    })
}

/// Keeps the first 2 channels of the interleaved `samples` with `channels` channels, in place.
fn front_pair(samples: &mut Vec<f32>, channels: usize) {
    let frames = samples.len() / channels;
    for frame in 0..frames {
        // Frame `frame` reads from `frame * channels` and writes to `frame * 2`, never ahead
        // of a value that a later frame still reads.
        samples[frame * 2] = samples[frame * channels];
        samples[frame * 2 + 1] = samples[frame * channels + 1];
    }
    samples.truncate(frames * 2);
}

/// Opens the clip at `path` for FFmpeg, with a file handle that lets the clip go.
///
/// The `file` protocol of FFmpeg opens a file on Windows with read and write sharing but no
/// delete sharing, so a rename or a delete of the clip (`Keep` and `Del` of the editor, the
/// storage cap of the recorder) fails while the decode runs. So the decode opens the file
/// itself, with read, write and delete sharing, and gives FFmpeg its own read and seek
/// functions, as the player does.
fn open_shared_input(path: &Path) -> Result<AVFormatContextInput, MediaError> {
    let url = CString::new(path.to_string_lossy().as_bytes())
        .map_err(|_| MediaError::InvalidOutputPath(path.to_path_buf()))?;
    let file = Arc::new(open_shared(path).map_err(|source| MediaError::Io {
        path: path.to_path_buf(),
        source,
    })?);
    let reader = Arc::clone(&file);
    let read: ReadPacketCallback = Box::new(move |_, buf| read_file(&reader, buf));
    let seek: SeekCallback = Box::new(move |_, offset, whence| seek_file(&file, offset, whence));
    // The buffer and the context belong to `io`: FFmpeg never frees an I/O context that the
    // caller gives it. When the open fails, `io` drops in the open; after the open, the input
    // owns `io` and frees it after the close.
    let io = AVIOContextCustom::alloc_context(
        AVMem::new(IO_BUFFER),
        false,
        Vec::new(),
        Some(read),
        None,
        Some(seek),
    );
    AVFormatContextInput::builder()
        .url(&url)
        .io_context(AVIOContextContainer::Custom(io))
        .open()
        .map_err(|e| match e.raw_error() {
            Some(code) => ffmpeg_err("avformat_open_input", code),
            None => MediaError::InvalidConfig(format!("open {}: {e}", path.display())),
        })
}

/// The size of the read buffer of FFmpeg: `IO_BUFFER_SIZE` of FFmpeg, as its `file`
/// protocol uses.
const IO_BUFFER: usize = 32 * 1024;

/// Opens `path` to read, and lets other handles read, write, rename and delete it.
#[cfg(windows)]
fn open_shared(path: &Path) -> std::io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt as _;
    // `FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE` of `CreateFileW`.
    const SHARE_ALL: u32 = 0x1 | 0x2 | 0x4;
    std::fs::OpenOptions::new()
        .read(true)
        .share_mode(SHARE_ALL)
        .open(path)
}

/// Opens `path` to read. Other systems do not lock an open file.
#[cfg(not(windows))]
fn open_shared(path: &Path) -> std::io::Result<File> {
    File::open(path)
}

/// The read function of the I/O context: fills `buf` from the file. Returns the bytes read,
/// `AVERROR_EOF` at the end, or `AVERROR(EIO)`. FFmpeg calls it through C, so it never
/// unwinds: a panic becomes an error.
fn read_file(file: &File, buf: &mut [u8]) -> c_int {
    catch_unwind(AssertUnwindSafe(|| {
        // `&File` reads at the position of the handle; only this input uses the handle.
        let mut handle = file;
        loop {
            match handle.read(buf) {
                Ok(0) => return ffi::AVERROR_EOF,
                // `buf` comes from a `c_int` length, so the count fits.
                Ok(n) => return c_int::try_from(n).unwrap_or(c_int::MAX),
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(_) => return ffi::AVERROR(ffi::EIO),
            }
        }
    }))
    .unwrap_or(ffi::AVERROR(ffi::EIO))
}

/// The seek function of the I/O context: `whence` is `SEEK_SET`, `SEEK_CUR` or `SEEK_END`
/// (with `AVSEEK_FORCE` or not), or `AVSEEK_SIZE`, the question for the size of the file.
/// Returns the new position or the size, or a negative error. It never unwinds.
fn seek_file(file: &File, offset: i64, whence: c_int) -> i64 {
    catch_unwind(AssertUnwindSafe(|| {
        let whence = whence & !(ffi::AVSEEK_FORCE as c_int);
        let io_error = i64::from(ffi::AVERROR(ffi::EIO));
        if whence == ffi::AVSEEK_SIZE as c_int {
            return file
                .metadata()
                .ok()
                .and_then(|m| i64::try_from(m.len()).ok())
                .unwrap_or(io_error);
        }
        let to = match u32::try_from(whence) {
            Ok(ffi::SEEK_SET) => match u64::try_from(offset) {
                Ok(offset) => SeekFrom::Start(offset),
                Err(_) => return i64::from(ffi::AVERROR(ffi::EINVAL)),
            },
            Ok(ffi::SEEK_CUR) => SeekFrom::Current(offset),
            Ok(ffi::SEEK_END) => SeekFrom::End(offset),
            _ => return i64::from(ffi::AVERROR(ffi::EINVAL)),
        };
        let mut handle = file;
        handle
            .seek(to)
            .ok()
            .and_then(|p| i64::try_from(p).ok())
            .unwrap_or(io_error)
    }))
    .unwrap_or(i64::from(ffi::AVERROR(ffi::EIO)))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::process::Command;
    use std::time::Instant;

    use super::*;

    /// Samples per second of the test clips.
    const RATE: usize = 48_000;
    /// The samples of one video frame of the test clips (30 fps).
    const VIDEO_FRAME: usize = RATE / 30;

    /// The FFmpeg of `scripts/dev-setup.ps1`.
    fn dev_ffmpeg() -> PathBuf {
        PathBuf::from(std::env::var_os("LOCALAPPDATA").expect("LOCALAPPDATA is set"))
            .join("fn8-dev")
            .join("ffmpeg-8.1.3-lgpl-shared-20261130")
            .join("bin")
            .join("ffmpeg.exe")
    }

    /// Makes a clip of `seconds` at `path`: a small MPEG-4 picture at 30 fps and, with `tone`,
    /// a 440 Hz sine (FFmpeg `sine`: peak 1/8, -3 dB in each channel of `-ac 2`) as stereo
    /// AAC at 48 kHz, as an MP4 of another program with the AAC priming frame in its edit list.
    fn make_clip(path: &Path, seconds: u32, tone: bool) {
        let mut command = Command::new(dev_ffmpeg());
        command.args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
        ]);
        command.arg(format!("testsrc2=s=64x36:r=30:d={seconds}"));
        if tone {
            command.args(["-f", "lavfi", "-i"]);
            command.arg(format!(
                "sine=frequency=440:sample_rate=48000:duration={seconds}"
            ));
            command.args(["-c:a", "aac", "-b:a", "128k", "-ac", "2"]);
        }
        command.args(["-c:v", "mpeg4", "-movflags", "+faststart"]);
        let status = command
            .arg(path)
            .status()
            .expect("start the FFmpeg of .dev");
        assert!(status.success(), "FFmpeg made no test clip");
    }

    /// The peak and the RMS of `samples`.
    fn peak_and_rms(samples: &[f32]) -> (f32, f32) {
        let peak = samples.iter().fold(0f32, |p, s| p.max(s.abs()));
        let sum: f64 = samples.iter().map(|&s| f64::from(s) * f64::from(s)).sum();
        (peak, (sum / samples.len().max(1) as f64).sqrt() as f32)
    }

    /// WP-GP24 tests 1 and 2: a clip with 1 audio stream gives its sound at the rate and the
    /// channels of the stream, with the length of the stream within 1 sample frame (the edit
    /// list cuts the padding of the last AAC frame), from the clip time zero; the first
    /// second of the tone is not silent.
    #[test]
    fn a_clip_with_1_audio_stream_gives_its_tone_at_the_clip_length() {
        let dir = tempfile::tempdir().unwrap();
        let clip = dir.path().join("Overwatch 2026-12-20 18-00-00.mp4");
        make_clip(&clip, 3, true);
        let mix = decode_mix(&clip).unwrap();
        assert_eq!((mix.sample_rate, mix.channels), (48_000, 2));
        assert_eq!(mix.start, Ticks::ZERO);
        let frames = mix.samples.len() / 2;
        assert!(frames.abs_diff(3 * RATE) <= 1, "{frames} frames for 3 s");
        let (peak, rms) = peak_and_rms(&mix.samples[..RATE * 2]);
        // The sine of FFmpeg in each channel: peak 0.088, RMS 0.0625. AAC keeps both within
        // 1 dB.
        assert!((0.078..0.1).contains(&peak), "first second: peak {peak}");
        assert!((0.055..0.07).contains(&rms), "first second: rms {rms}");
        // The first 10 ms already carry the tone: the priming frame is cut, not the tone.
        let (peak, _) = peak_and_rms(&mix.samples[..RATE / 100 * 2]);
        assert!(peak > 0.04, "first 10 ms: peak {peak}");
    }

    /// WP-GP24 test 3: a clip with no audio stream gives the error that says so.
    #[test]
    fn a_clip_with_no_audio_stream_gives_no_audio() {
        let dir = tempfile::tempdir().unwrap();
        let clip = dir.path().join("Minecraft 2026-12-20 18-00-00.mp4");
        make_clip(&clip, 1, false);
        let err = decode_mix(&clip).unwrap_err();
        assert!(
            matches!(&err, MediaError::NoAudio { path } if *path == clip),
            "{err}"
        );
        assert!(err.to_string().ends_with("has no audio stream"), "{err}");
    }

    /// WP-GP24 test 4: the clip can be renamed while the decode has it open, and the decode
    /// reads it on after the rename.
    #[test]
    fn the_clip_can_be_renamed_while_the_decode_has_it_open() {
        let dir = tempfile::tempdir().unwrap();
        let clip = dir.path().join("Valorant 2026-12-20 18-00-00.mp4");
        make_clip(&clip, 2, true);
        let mut input = open_shared_input(&clip).unwrap();
        let moved = dir.path().join("Valorant kept.mp4");
        std::fs::rename(&clip, &moved).expect("rename a clip that the decode has open");
        let mix = decode_input(&mut input, &clip, MAX_MIX_SECONDS).unwrap();
        drop(input);
        let frames = mix.samples.len() / 2;
        assert!(frames.abs_diff(2 * RATE) <= VIDEO_FRAME, "{frames} frames");
        std::fs::remove_file(&moved).expect("delete the clip after the decode");
    }

    /// A sound over the limit gives an error and no samples (a recording of hours in the clip
    /// folder is a library clip).
    #[test]
    fn a_sound_over_the_limit_gives_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let clip = dir.path().join("Overwatch 2026-12-20 20-00-00.mp4");
        make_clip(&clip, 3, true);
        let mut input = open_shared_input(&clip).unwrap();
        let err = decode_input(&mut input, &clip, 2).unwrap_err();
        assert!(
            matches!(&err, MediaError::InvalidConfig(text) if text.contains("is longer than")),
            "{err}"
        );
        let mut input = open_shared_input(&clip).unwrap();
        assert!(
            decode_input(&mut input, &clip, 4).is_ok(),
            "a sound under the limit"
        );
    }

    /// A clip with 2 audio streams gives its first one, as the waveform and the export do,
    /// also when the second has the higher bit rate (`av_find_best_stream` would take that).
    #[test]
    fn a_clip_with_2_audio_streams_gives_the_first() {
        let dir = tempfile::tempdir().unwrap();
        let clip = dir.path().join("Apex 2026-12-20 21-00-00.mp4");
        let status = Command::new(dev_ffmpeg())
            .args(["-hide_banner", "-loglevel", "error", "-y"])
            .args(["-f", "lavfi", "-i", "testsrc2=s=64x36:r=30:d=2"])
            .args(["-f", "lavfi", "-i"])
            .arg("sine=frequency=440:sample_rate=48000:duration=2")
            .args(["-f", "lavfi", "-i"])
            .arg("sine=frequency=1760:sample_rate=48000:duration=2")
            .args(["-map", "0:v", "-map", "1:a", "-map", "2:a"])
            .args(["-c:v", "mpeg4", "-c:a", "aac", "-ac", "2"])
            .args(["-b:a:0", "64k", "-b:a:1", "192k"])
            .args(["-disposition:a:0", "0", "-disposition:a:1", "default"])
            .arg(&clip)
            .status()
            .expect("start the FFmpeg of .dev");
        assert!(status.success(), "FFmpeg made no test clip");
        let mix = decode_mix(&clip).unwrap();
        // The sign changes of the left channel in the second half second: a 440 Hz tone has
        // 440 there, a 1,760 Hz tone 1,760.
        let left: Vec<f32> = mix.samples[RATE..RATE * 2]
            .iter()
            .step_by(2)
            .copied()
            .collect();
        let crossings = left
            .windows(2)
            .filter(|w| (w[0] < 0.0) != (w[1] < 0.0))
            .count();
        assert!(
            (400..480).contains(&crossings),
            "{crossings} sign changes: not the 440 Hz tone"
        );
    }

    /// WP-GP24 point 3: the memory and the decode time of the longest clip that fn8 saves
    /// (5 minutes). The samples are 300 s x 48,000 x 2 channels x 4 bytes = 115.2 MB. A
    /// measure, not a check of each run: `cargo test -p fn8-media --lib -- --ignored a_5_minute`.
    #[test]
    #[ignore = "a measure: it encodes a 5 minute clip"]
    fn a_5_minute_clip_decodes_to_115_mb_of_samples() {
        let dir = tempfile::tempdir().unwrap();
        let clip = dir.path().join("Overwatch 2026-12-20 19-00-00.mp4");
        make_clip(&clip, 300, true);
        let started = Instant::now();
        let mix = decode_mix(&clip).unwrap();
        let took = started.elapsed();
        let bytes = mix.samples.capacity() * size_of::<f32>();
        println!(
            "decode_mix of 5 min: {:.0} ms, {} samples, {bytes} bytes held",
            took.as_secs_f64() * 1e3,
            mix.samples.len()
        );
        assert!(
            (mix.samples.len() / 2).abs_diff(300 * RATE) <= 1,
            "{} frames",
            mix.samples.len() / 2
        );
        assert!(bytes <= 115_300_000, "{bytes} bytes held");
    }

    #[test]
    fn front_pair_keeps_the_first_2_channels_of_each_frame() {
        let mut samples = vec![
            1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0,
        ];
        front_pair(&mut samples, 6);
        assert_eq!(samples, vec![1.0, 2.0, 7.0, 8.0]);
    }
}
