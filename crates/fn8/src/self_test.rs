//! `fn8.exe --self-test`: a test of the video encoder for a PC without a developer, for
//! example a friend with an AMD card (WP-H1).
//!
//! It prints the GPUs, then on the default GPU (the one that fn8 records with) it encodes 3 s
//! of the 1080p60 test pattern with each codec that the GPU offers, at `Fast` and `Balanced`.
//! Each encode goes through the real video pipeline (pacer, video processor, encoder). The
//! first GOP (1 s, the start of the encoder) is left out, as a saved clip starts on a later
//! keyframe; the next 3 s go into an MP4 in a temp folder (`fn8_media::mux_clip`). fn8 reads
//! each file back with libavformat and checks the codec, the frame count, the duration and a
//! constant frame rate, then deletes it. The report has one row per encode: encoder, speed,
//! encode call time per frame, bytes, pass or fail.
//!
//! Console only: no window, no tray, no sound, no screen capture (synthetic source), no
//! microphone, no network. It takes no one-copy lock, so it also runs while fn8 runs.

use std::ffi::CString;
use std::path::Path;
use std::process::ExitCode;
use std::ptr;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use fn8_capture::{GpuDevice, SyntheticMode, adapters};
use fn8_encode::{EncodeError, EncoderFamily, EncoderSettings, RateControl, VideoPipeline};
use fn8_media::mux_clip;
use fn8_types::budget::{
    DEFAULT_AUDIO_BITRATE, DISCORD_NITRO_BASIC_LIMIT_BYTES, OutputFormat, video_bitrate,
};
use fn8_types::config::EncoderSpeed;
use fn8_types::media::{ClipPackets, Packet, PacketSink, StreamInfo, VideoCodec};
use rsmpeg::ffi;

/// Length of each test encode.
const SECONDS: u64 = 3;
/// The test output: 1080p60 from a 1080p pattern.
const OUTPUT: OutputFormat = OutputFormat {
    width: 1920,
    height: 1080,
    fps: 60,
    below_quality_floor: false,
};
/// The pipeline must deliver at least this part of the frames of [`SECONDS`] (the first tick
/// and the stop cost a few).
const MIN_FRAME_SHARE: f64 = 0.9;

/// Collects the packets of one encode.
#[derive(Default)]
struct VecSink(Mutex<Vec<Arc<Packet>>>);

impl PacketSink for VecSink {
    fn push(&self, packet: Packet) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Arc::new(packet));
    }
}

/// Why one encode failed.
enum Failure {
    /// The encoder did not open: for AV1 the GPU does not offer the codec.
    Open(String),
    /// The encode or a check of the file failed.
    Check(String),
}

/// A passed encode.
struct Pass {
    ms_per_frame: f64,
    bytes: u64,
    frames: u64,
}

/// One row of the report.
struct Row {
    encoder: &'static str,
    speed: EncoderSpeed,
    /// `None`: the GPU does not offer the codec (not a failure).
    result: Option<Result<Pass, String>>,
}

/// Runs the self-test and prints the report. Exit code 0 only when every encode passes.
pub fn run() -> ExitCode {
    // FFmpeg messages go to `tracing`, which has no subscriber here: the report stays short.
    crate::ffmpeg_log::route_to_tracing();
    println!("fn8 self-test {}", env!("CARGO_PKG_VERSION"));
    println!("GPUs:");
    for adapter in adapters() {
        println!(
            "  {} | vendor 0x{:04X} | {} MB video memory",
            adapter.description,
            adapter.vendor_id,
            adapter.dedicated_video_memory / 1_000_000
        );
    }
    let device = match GpuDevice::new_high_performance() {
        Ok(device) => device,
        Err(e) => {
            println!("FAIL: no D3D11 GPU device ({e}).");
            return ExitCode::FAILURE;
        }
    };
    println!(
        "Default GPU: {} (vendor 0x{:04X}).",
        device.adapter_name(),
        device.vendor_id()
    );
    let Some(family) = EncoderFamily::for_vendor(device.vendor_id()) else {
        println!("FAIL: No video encoder on this GPU. fn8 records with NVIDIA NVENC or AMD AMF.");
        return ExitCode::FAILURE;
    };
    let dir = std::env::temp_dir().join(format!("fn8-self-test-{}", std::process::id()));
    if let Err(e) = std::fs::create_dir_all(&dir) {
        println!("FAIL: cannot make the temp folder {} ({e}).", dir.display());
        return ExitCode::FAILURE;
    }
    let rows = encode_all(&device, family, &dir);
    let _ = std::fs::remove_dir_all(&dir);
    print_report(&device, family, &rows)
}

/// Encodes with each codec at `Fast` and `Balanced`. An AV1 encoder that does not open at
/// the first speed means the GPU has no AV1 encoder: one row, not a failure.
fn encode_all(device: &GpuDevice, family: EncoderFamily, dir: &Path) -> Vec<Row> {
    let bitrate = video_bitrate(DISCORD_NITRO_BASIC_LIMIT_BYTES, 30, DEFAULT_AUDIO_BITRATE)
        .expect("the 50 MB / 30 s budget has room for video");
    let mut rows = Vec::new();
    for codec in [VideoCodec::H264, VideoCodec::Av1] {
        for speed in [EncoderSpeed::Fast, EncoderSpeed::Balanced] {
            let settings = EncoderSettings {
                codec,
                speed,
                ..EncoderSettings::new(family, OUTPUT, RateControl::Bitrate(bitrate))
            };
            let encoder = settings.encoder_name();
            match encode_and_check(device, &settings, dir) {
                Err(Failure::Open(_))
                    if codec == VideoCodec::Av1 && speed == EncoderSpeed::Fast =>
                {
                    rows.push(Row {
                        encoder,
                        speed,
                        result: None,
                    });
                    break;
                }
                Err(Failure::Open(e) | Failure::Check(e)) => rows.push(Row {
                    encoder,
                    speed,
                    result: Some(Err(e)),
                }),
                Ok(pass) => rows.push(Row {
                    encoder,
                    speed,
                    result: Some(Ok(pass)),
                }),
            }
        }
    }
    rows
}

fn print_report(device: &GpuDevice, family: EncoderFamily, rows: &[Row]) -> ExitCode {
    println!();
    println!(
        "Report: {} ({}), {}x{} at {} fps, {} s each",
        device.adapter_name(),
        family.label(),
        OUTPUT.width,
        OUTPUT.height,
        OUTPUT.fps,
        SECONDS
    );
    let mut failed = 0;
    for row in rows {
        let speed = format!("{:?}", row.speed);
        match &row.result {
            None => println!("  {:<11} | not offered by this GPU", row.encoder),
            Some(Ok(pass)) => println!(
                "  {:<11} | {speed:<8} | {:.2} ms per frame | {} bytes | {} frames | pass",
                row.encoder, pass.ms_per_frame, pass.bytes, pass.frames
            ),
            Some(Err(reason)) => {
                failed += 1;
                println!("  {:<11} | {speed:<8} | FAIL: {reason}", row.encoder);
            }
        }
    }
    if failed == 0 {
        println!("Result: pass.");
        ExitCode::SUCCESS
    } else {
        println!("Result: {failed} failed. Send this report to the developer.");
        ExitCode::FAILURE
    }
}

/// Encodes 1 s plus [`SECONDS`] of the pattern with `settings`, muxes the packets from the
/// second keyframe on, checks and deletes the file.
fn encode_and_check(
    device: &GpuDevice,
    settings: &EncoderSettings,
    dir: &Path,
) -> Result<Pass, Failure> {
    let sink = Arc::new(VecSink::default());
    let pipeline = VideoPipeline::start_synthetic(
        device,
        OUTPUT.width,
        OUTPUT.height,
        SyntheticMode::Pattern,
        settings,
        sink.clone(),
    )
    .map_err(|e| match e {
        EncodeError::Ffmpeg { .. }
        | EncodeError::EncoderNotFound(_)
        | EncodeError::OptionsNotAccepted(_) => Failure::Open(e.to_string()),
        other => Failure::Check(other.to_string()),
    })?;
    let info = pipeline.stream_info().clone();
    std::thread::sleep(Duration::from_secs(SECONDS + 1));
    let stats = pipeline
        .stop()
        .map_err(|e| Failure::Check(format!("the encode stopped: {e}")))?;
    let mut video = std::mem::take(&mut *sink.0.lock().unwrap_or_else(PoisonError::into_inner));
    let Some(second_key) = video.iter().skip(1).position(|p| p.keyframe) else {
        return Err(Failure::Check(format!(
            "{} packets and no second keyframe",
            video.len()
        )));
    };
    video.drain(..=second_key);
    let frames = video.len() as u64;
    let least = (SECONDS * u64::from(OUTPUT.fps)) as f64 * MIN_FRAME_SHARE;
    if (frames as f64) < least {
        return Err(Failure::Check(format!(
            "{frames} frames in {SECONDS} s, expected at least {least:.0}"
        )));
    }
    let clip = ClipPackets {
        info: StreamInfo {
            video: info,
            audio: None,
        },
        video,
        audio: Vec::new(),
    };
    let path = dir.join(format!(
        "{}-{}.mp4",
        settings.encoder_name(),
        format!("{:?}", settings.speed).to_ascii_lowercase()
    ));
    let muxed = mux_clip(&clip, &path).map_err(|e| Failure::Check(format!("mux: {e}")));
    let probed = muxed.and_then(|_| probe(&path).map_err(Failure::Check));
    let _ = std::fs::remove_file(&path);
    let file = probed?;
    check_file(&file, settings.codec, frames)?;
    Ok(Pass {
        ms_per_frame: stats.encode_time_mean.as_secs_f64() * 1000.0,
        bytes: file.bytes,
        frames,
    })
}

/// What libavformat reads from a test file.
struct FileInfo {
    bytes: u64,
    codec: Option<VideoCodec>,
    frames: u64,
    /// `avg_frame_rate` of the stream.
    fps: (i32, i32),
    /// Presentation span: last pts minus first pts plus one frame, in seconds.
    seconds: f64,
    /// Every pts step is the same.
    constant: bool,
}

/// The checks of one file: codec, frame count, duration and a constant frame rate of 60 fps.
fn check_file(file: &FileInfo, codec: VideoCodec, frames: u64) -> Result<(), Failure> {
    let fail = |text: String| Err(Failure::Check(text));
    if file.codec != Some(codec) {
        return fail(format!("codec {:?}, expected {codec:?}", file.codec));
    }
    if file.frames != frames {
        return fail(format!(
            "{} frames in the file, {frames} encoded",
            file.frames
        ));
    }
    if file.fps != (OUTPUT.fps as i32, 1) {
        return fail(format!("frame rate {}/{}", file.fps.0, file.fps.1));
    }
    if !file.constant {
        return fail("the frame rate is not constant".into());
    }
    let expected = frames as f64 / f64::from(OUTPUT.fps);
    if (file.seconds - expected).abs() > 1.5 / f64::from(OUTPUT.fps) {
        return fail(format!(
            "duration {:.3} s, expected {expected:.3} s",
            file.seconds
        ));
    }
    Ok(())
}

/// Closes the input on drop.
struct Input(*mut ffi::AVFormatContext);

impl Drop for Input {
    fn drop(&mut self) {
        // SAFETY: null or a context that `avformat_open_input` opened and this value owns.
        unsafe { ffi::avformat_close_input(&raw mut self.0) };
    }
}

/// Reads the first video stream of `path`.
fn probe(path: &Path) -> Result<FileInfo, String> {
    let bytes = std::fs::metadata(path)
        .map_err(|e| format!("cannot read the file: {e}"))?
        .len();
    let url = CString::new(path.to_string_lossy().as_bytes())
        .map_err(|_| "the temp path has a NUL".to_string())?;
    let mut input = Input(ptr::null_mut());
    // SAFETY: valid out pointer and URL; the context is owned by `input` after the call.
    if unsafe {
        ffi::avformat_open_input(&raw mut input.0, url.as_ptr(), ptr::null(), ptr::null_mut())
    } < 0
    {
        return Err("libavformat cannot open the file".into());
    }
    // SAFETY: the context is open.
    if unsafe { ffi::avformat_find_stream_info(input.0, ptr::null_mut()) } < 0 {
        return Err("libavformat finds no stream info".into());
    }
    // SAFETY: the context is open; `streams` holds `nb_streams` valid stream pointers.
    let (index, codec, fps, time_base) = unsafe {
        let streams =
            std::slice::from_raw_parts((*input.0).streams, (*input.0).nb_streams as usize);
        let Some((index, stream)) = streams
            .iter()
            .enumerate()
            .find(|(_, s)| (*(***s).codecpar).codec_type == ffi::AVMEDIA_TYPE_VIDEO)
        else {
            return Err("the file has no video stream".into());
        };
        let codec = match (*(**stream).codecpar).codec_id {
            ffi::AV_CODEC_ID_H264 => Some(VideoCodec::H264),
            ffi::AV_CODEC_ID_AV1 => Some(VideoCodec::Av1),
            _ => None,
        };
        let fps = (**stream).avg_frame_rate;
        (
            index as i32,
            codec,
            (fps.num, fps.den),
            (**stream).time_base,
        )
    };
    let mut pts = Vec::new();
    // SAFETY: the packet is allocated here, read into and unreferenced in the loop, freed at
    // the end.
    unsafe {
        let mut pkt = ffi::av_packet_alloc();
        if pkt.is_null() {
            return Err("out of memory".into());
        }
        while ffi::av_read_frame(input.0, pkt) >= 0 {
            if (*pkt).stream_index == index {
                pts.push((*pkt).pts);
            }
            ffi::av_packet_unref(pkt);
        }
        ffi::av_packet_free(&raw mut pkt);
    }
    pts.sort_unstable();
    let steps: Vec<i64> = pts.windows(2).map(|w| w[1] - w[0]).collect();
    let constant = steps.windows(2).all(|w| w[0] == w[1]) && steps.first().is_some_and(|&s| s > 0);
    let step = steps.first().copied().unwrap_or(0);
    let span = match (pts.first(), pts.last()) {
        (Some(first), Some(last)) => last - first + step,
        _ => 0,
    };
    Ok(FileInfo {
        bytes,
        codec,
        frames: pts.len() as u64,
        fps,
        seconds: span as f64 * f64::from(time_base.num) / f64::from(time_base.den.max(1)),
        constant,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn good() -> FileInfo {
        FileInfo {
            bytes: 1_000_000,
            codec: Some(VideoCodec::H264),
            frames: 180,
            fps: (60, 1),
            seconds: 3.0,
            constant: true,
        }
    }

    #[test]
    fn a_good_file_passes_and_each_wrong_value_fails() {
        assert!(check_file(&good(), VideoCodec::H264, 180).is_ok());
        let cases: [fn(&mut FileInfo); 5] = [
            |f| f.codec = Some(VideoCodec::Av1),
            |f| f.frames = 179,
            |f| f.fps = (30, 1),
            |f| f.constant = false,
            |f| f.seconds = 3.05,
        ];
        for case in cases {
            let mut file = good();
            case(&mut file);
            assert!(check_file(&file, VideoCodec::H264, 180).is_err());
        }
        // Half a frame of rounding is fine.
        let mut file = good();
        file.seconds = 3.0 + 0.5 / 60.0;
        assert!(check_file(&file, VideoCodec::H264, 180).is_ok());
    }
}
