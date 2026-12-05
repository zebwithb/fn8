//! Acceptance tests of WP-X1 on the GPU (NVDEC, NVENC). Each one is a short GPU run.
//!
//! Run: `cargo test -p fn8-export -- --ignored --nocapture`.
//!
//! Test input: synthetic clips that FFmpeg makes from its test sources (full-frame noise,
//! a white flash with a 1 kHz tone at the same time every 1.7 s), in `scratch/fn8-export/`.
//! The tests need `ffmpeg.exe` and `ffprobe.exe` of the pinned dev build in
//! `%LOCALAPPDATA%\fn8-dev`. Delete `scratch/fn8-export/` after the run.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use fn8_export::{
    ExportError, ExportJob, ExportMode, ExportResult, ExportTarget, Segment, export, kept_ms, plan,
};
use fn8_types::config::EncodeProfile;
use fn8_types::media::VideoCodec;

/// One GPU test at a time, so that the timings are not shared.
static GPU: Mutex<()> = Mutex::new(());

const FFMPEG_DIR: &str = "ffmpeg-8.1.3-lgpl-shared-20261130";
/// First flash at 0.5 s, then one each 1.7 s.
const FLASH_EXPR: &str = "lt(mod(t+1.2,1.7),0.05)";

fn tool(name: &str) -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").expect("LOCALAPPDATA is set");
    PathBuf::from(base)
        .join("fn8-dev")
        .join(FFMPEG_DIR)
        .join("bin")
        .join(format!("{name}.exe"))
}

fn scratch() -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scratch/fn8-export");
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn run(command: &mut Command) -> String {
    let output = command.output().expect("start the FFmpeg tool");
    assert!(
        output.status.success(),
        "{:?} failed: {}",
        command,
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// A clip like an fn8 clip: H.264 High, 1 s GOP, no B-frames, AAC 48 kHz stereo, 25 Mbps of
/// full-frame noise. Made once and kept in `scratch/fn8-export/`.
fn fixture(width: u32, height: u32, seconds: u32) -> PathBuf {
    let path = scratch().join(format!("noise_{width}x{height}_60fps_{seconds}s.mp4"));
    if path.exists() {
        return path;
    }
    let tmp = path.with_extension("tmp.mp4");
    let video = format!(
        "color=c=gray:s={width}x{height}:r=60:d={seconds},noise=alls=60:allf=t+u,\
         drawbox=x=0:y=0:w=iw:h=ih:color=white:t=fill:enable='{FLASH_EXPR}'"
    );
    let tone = "if(lt(mod(t+1.2\\,1.7)\\,0.05)\\,0.5*sin(2*PI*1000*t)\\,0)";
    let audio = format!("aevalsrc=exprs='{tone}|{tone}':s=48000:d={seconds}");
    run(Command::new(tool("ffmpeg"))
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            &video,
            "-f",
            "lavfi",
            "-i",
            &audio,
            "-c:v",
            "h264_nvenc",
            "-preset",
            "p4",
            "-rc",
            "vbr",
            "-b:v",
            "25M",
            "-maxrate",
            "25M",
            "-bufsize",
            "25M",
            "-g",
            "60",
            "-bf",
            "0",
            "-forced-idr",
            "1",
            "-profile:v",
            "high",
            "-pix_fmt",
            "yuv420p",
            "-color_primaries",
            "bt709",
            "-color_trc",
            "bt709",
            "-colorspace",
            "bt709",
            "-c:a",
            "aac",
            "-b:a",
            "128k",
            "-movflags",
            "+faststart",
        ])
        .arg(&tmp));
    std::fs::rename(&tmp, &path).unwrap();
    path
}

fn out_path(name: &str) -> PathBuf {
    let path = scratch().join(name);
    let _ = std::fs::remove_file(&path);
    path
}

/// A job with the `Classic` profile (H.264), the codec of the WP-X1 limits.
fn job(
    source: &Path,
    out: &Path,
    segments: &[Segment],
    target: ExportTarget,
    mode: ExportMode,
) -> ExportJob {
    ExportJob {
        source: source.to_path_buf(),
        out: out.to_path_buf(),
        segments: segments.to_vec(),
        target,
        mode,
        profile: EncodeProfile::Classic,
    }
}

fn fit(limit_bytes: u64) -> ExportTarget {
    ExportTarget::Fit {
        limit_bytes,
        max_height: None,
        max_fps: None,
    }
}

fn seg(start_ms: u32, end_ms: u32) -> Segment {
    Segment { start_ms, end_ms }
}

fn timed_export(job: &ExportJob) -> (ExportResult, Duration) {
    let started = Instant::now();
    let result = export(job, &|_| {}, &AtomicBool::new(false)).expect("export");
    (result, started.elapsed())
}

/// `(pts_time, value)` pairs of one metadata key that `ametadata`/`metadata` print.
fn metadata_series(stdout: &str, key: &str) -> Vec<(f64, f64)> {
    let mut series = Vec::new();
    let mut time = None;
    for line in stdout.lines() {
        if let Some(rest) = line.split("pts_time:").nth(1) {
            time = rest.split_whitespace().next().and_then(|t| t.parse().ok());
        } else if let Some(value) = line.strip_prefix(&format!("{key}="))
            && let (Some(t), Ok(v)) = (time, value.trim().parse::<f64>())
        {
            series.push((t, v));
        }
    }
    series
}

/// Start times of the white flashes in the video track.
fn video_flashes(path: &Path) -> Vec<f64> {
    let key = "lavfi.signalstats.YAVG";
    let stdout = run(Command::new(tool("ffmpeg"))
        .args(["-hide_banner", "-loglevel", "error", "-i"])
        .arg(path)
        .args([
            "-an",
            "-vf",
            &format!("signalstats,metadata=mode=print:key={key}:file=-"),
            "-f",
            "null",
            "-",
        ]));
    onsets(&metadata_series(&stdout, key), 200.0)
}

/// Start times of the tone bursts in the audio track (5 ms windows).
fn audio_tones(path: &Path) -> Vec<f64> {
    let key = "lavfi.astats.Overall.RMS_level";
    let stdout = run(Command::new(tool("ffmpeg"))
        .args(["-hide_banner", "-loglevel", "error", "-i"])
        .arg(path)
        .args([
            "-vn",
            "-af",
            &format!(
                "asetnsamples=n=240,astats=metadata=1:reset=1,ametadata=mode=print:key={key}:file=-"
            ),
            "-f",
            "null",
            "-",
        ]));
    onsets(&metadata_series(&stdout, key), -20.0)
}

/// Rising edges over `threshold`. An edge within 0.2 s of the last onset is the same event
/// (the AAC tail of a tone burst rings around the threshold for a few milliseconds).
fn onsets(series: &[(f64, f64)], threshold: f64) -> Vec<f64> {
    let mut found: Vec<f64> = Vec::new();
    let mut above = false;
    for &(t, v) in series {
        let now = v > threshold;
        if now && !above && found.last().is_none_or(|&last| t - last >= 0.2) {
            found.push(t);
        }
        above = now;
    }
    found
}

/// Each flash has a tone within 1 output frame (plus the 5 ms audio window), and the counts match.
fn assert_in_sync(path: &Path, fps: u32) -> f64 {
    let flashes = video_flashes(path);
    let tones = audio_tones(path);
    assert!(flashes.len() >= 5, "too few flashes: {flashes:?}");
    assert_eq!(
        flashes.len(),
        tones.len(),
        "flashes {flashes:?}, tones {tones:?}"
    );
    let limit = 1.0 / f64::from(fps) + 0.005;
    let mut worst: f64 = 0.0;
    for (v, a) in flashes.iter().zip(&tones) {
        let error = (a - v).abs();
        worst = worst.max(error);
        assert!(
            error <= limit,
            "flash at {v:.4} s, tone at {a:.4} s, limit {limit:.4} s"
        );
    }
    worst
}

/// Video packet durations of the output: one value means a constant frame rate, no gaps.
fn video_packet_durations(path: &Path) -> Vec<i64> {
    let stdout = run(Command::new(tool("ffprobe"))
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "packet=duration",
            "-of",
            "csv=p=0",
        ])
        .arg(path));
    let mut durations: Vec<i64> = stdout
        .lines()
        .filter_map(|l| l.trim().parse().ok())
        .collect();
    durations.sort_unstable();
    durations.dedup();
    durations
}

/// Deletes a checked output. With `FN8_EXPORT_KEEP=1` the file stays in `scratch/fn8-export/`
/// for `scripts/check_clip_playback.py`.
fn finish(path: &Path) {
    if std::env::var_os("FN8_EXPORT_KEEP").is_none_or(|v| v != "1") {
        std::fs::remove_file(path).unwrap();
    }
}

fn file_size(path: &Path) -> u64 {
    std::fs::metadata(path).unwrap().len()
}

/// Fit `limit` with `profile`: the file is at or under the limit, its format and codec match
/// the plan, and the predicted size is within 10%. Returns the result.
fn check_fit(
    source: &Path,
    name: &str,
    limit: u64,
    profile: EncodeProfile,
    time_limit: Option<Duration>,
) -> ExportResult {
    let out = out_path(name);
    let source_ms = probe_duration_ms(source);
    let job = ExportJob {
        profile,
        ..job(
            source,
            &out,
            &[seg(0, source_ms)],
            fit(limit),
            ExportMode::Reencode,
        )
    };
    let planned = plan(&job).unwrap();
    let (result, took) = timed_export(&job);
    let bytes = file_size(&out);
    let error = (planned.predicted_bytes as f64 - bytes as f64).abs() / bytes as f64;
    println!(
        "{name}: {profile:?} {:?}, {bytes} bytes (limit {limit}), predicted {}, error {:.1}%, \
         retries {}, frames held {}, {}x{}@{}, {:.2} s",
        result.codec,
        planned.predicted_bytes,
        error * 100.0,
        result.retries,
        result.frames_held,
        result.width,
        result.height,
        result.fps,
        took.as_secs_f64()
    );
    assert_eq!(bytes, result.bytes);
    assert_eq!(result.codec, profile.codec(), "{profile:?}");
    assert!(bytes <= limit, "{bytes} > {limit}");
    assert!(error <= 0.10, "prediction error {:.1}%", error * 100.0);
    assert_eq!(
        (result.width, result.height, result.fps),
        (planned.width, planned.height, planned.fps)
    );
    if let Some(time_limit) = time_limit {
        assert!(took < time_limit, "took {took:?}, limit {time_limit:?}");
    }
    assert_eq!(
        video_packet_durations(&out).len(),
        1,
        "not a constant frame rate"
    );
    finish(&out);
    result
}

fn probe_duration_ms(path: &Path) -> u32 {
    let stdout = run(Command::new(tool("ffprobe"))
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=duration",
            "-of",
            "csv=p=0",
        ])
        .arg(path));
    (stdout.trim().parse::<f64>().unwrap() * 1000.0).round() as u32
}

#[test]
#[ignore = "GPU: NVDEC and NVENC"]
fn gpu_fit_20_and_50_mb_for_30_s_900p60_noise() {
    let _gpu = GPU.lock().unwrap_or_else(|p| p.into_inner());
    let source = fixture(1600, 900, 30);
    check_fit(
        &source,
        "fit20_30s.mp4",
        20_000_000,
        EncodeProfile::Classic,
        Some(Duration::from_secs(15)),
    );
    check_fit(
        &source,
        "fit50_30s.mp4",
        50_000_000,
        EncodeProfile::Classic,
        None,
    );
}

/// WP-E1 acceptance 4: Fit 20 MB of a 30 s 1440p clip with `Fluid` is AV1 1080p60.
#[test]
#[ignore = "GPU: NVDEC and NVENC"]
fn gpu_fit_20_mb_for_30_s_1440p60_with_fluid_is_av1_1080p60() {
    let _gpu = GPU.lock().unwrap_or_else(|p| p.into_inner());
    let source = fixture(2560, 1440, 30);
    let result = check_fit(
        &source,
        "fit20_fluid_1440p.mp4",
        20_000_000,
        EncodeProfile::Fluid,
        None,
    );
    assert_eq!(result.codec, VideoCodec::Av1);
    assert_eq!((result.width, result.height, result.fps), (1920, 1080, 60));
    assert!(result.bytes <= 20_000_000, "{result:?}");
}

/// A `Fluid` clip is AV1: its re-encode decodes with NVDEC (the native `av1` decoder, not
/// `libdav1d`) and keeps the length and the audio sync.
#[test]
#[ignore = "GPU: NVDEC and NVENC"]
fn gpu_reencode_of_an_av1_clip_keeps_length_and_sync() {
    let _gpu = GPU.lock().unwrap_or_else(|p| p.into_inner());
    let fixture = fixture(1600, 900, 30);
    let av1 = out_path("av1_source.mp4");
    let made = export(
        &ExportJob {
            profile: EncodeProfile::Fluid,
            ..job(
                &fixture,
                &av1,
                &[seg(0, 30_000)],
                fit(50_000_000),
                ExportMode::Reencode,
            )
        },
        &|_| {},
        &AtomicBool::new(false),
    )
    .unwrap();
    assert_eq!(made.codec, VideoCodec::Av1);

    let out = out_path("from_av1.mp4");
    let job = job(
        &av1,
        &out,
        &[seg(2_000, 12_000), seg(18_000, 28_000)],
        fit(20_000_000),
        ExportMode::Reencode,
    );
    let (result, took) = timed_export(&job);
    let worst = assert_in_sync(&out, result.fps);
    println!(
        "AV1 source to {:?}: {} bytes, {} ms, sync worst {:.1} ms, {:.2} s",
        result.codec,
        result.bytes,
        result.duration_ms,
        worst * 1000.0,
        took.as_secs_f64()
    );
    assert_eq!(result.codec, VideoCodec::H264);
    assert!(result.bytes <= 20_000_000, "{result:?}");
    assert!(result.duration_ms.abs_diff(20_000) <= 17, "{result:?}");
    finish(&out);
    finish(&av1);
}

#[test]
#[ignore = "GPU: NVDEC and NVENC"]
fn gpu_fit_20_and_50_mb_for_60_s_1080p60_noise() {
    let _gpu = GPU.lock().unwrap_or_else(|p| p.into_inner());
    let source = fixture(1920, 1080, 60);
    check_fit(
        &source,
        "fit20_60s.mp4",
        20_000_000,
        EncodeProfile::Classic,
        None,
    );
    check_fit(
        &source,
        "fit50_60s.mp4",
        50_000_000,
        EncodeProfile::Classic,
        None,
    );
}

/// A 30 s clip with 2 removed parts (11.1 s kept out of 30 s is removed in 2 places).
const CUTS: [Segment; 3] = [
    Segment {
        start_ms: 0,
        end_ms: 7_300,
    },
    Segment {
        start_ms: 11_150,
        end_ms: 19_620,
    },
    Segment {
        start_ms: 24_050,
        end_ms: 30_000,
    },
];

#[test]
#[ignore = "GPU: NVDEC and NVENC"]
fn gpu_cuts_reencode_keep_length_within_1_frame_and_sync() {
    let _gpu = GPU.lock().unwrap_or_else(|p| p.into_inner());
    let source = fixture(1600, 900, 30);
    let out = out_path("cuts_reencode.mp4");
    // Original: no size limit, so no budget guard. On full-frame noise the guard of a Fit
    // target repeats frames by design, and a repeat can hide a 3-frame flash.
    let job = job(
        &source,
        &out,
        &CUTS,
        ExportTarget::Original,
        ExportMode::Reencode,
    );
    let (result, took) = timed_export(&job);
    let kept = f64::from(kept_ms(&CUTS));
    let frame_ms = 1000.0 / f64::from(result.fps);
    let length = f64::from(probe_duration_ms(&out));
    let worst = assert_in_sync(&out, result.fps);
    println!(
        "cuts re-encode: kept {kept} ms, output {length} ms, sync worst {:.1} ms, {} bytes, \
         audio copied {}, {:.2} s",
        worst * 1000.0,
        result.bytes,
        result.audio_copied,
        took.as_secs_f64()
    );
    assert!(
        (length - kept).abs() <= frame_ms,
        "{length} ms vs {kept} ms"
    );
    assert_eq!(
        video_packet_durations(&out).len(),
        1,
        "not a constant frame rate"
    );
    finish(&out);
}

#[test]
#[ignore = "GPU: NVDEC and NVENC (fixture)"]
fn gpu_keyframe_copy_is_instant_keeps_gops_and_sync() {
    let _gpu = GPU.lock().unwrap_or_else(|p| p.into_inner());
    let source = fixture(1600, 900, 30);

    // The whole clip: every cut on an AAC frame border, so the audio is copied.
    let out = out_path("copy_whole.mp4");
    let job_whole = job(
        &source,
        &out,
        &[seg(0, 30_000)],
        ExportTarget::Original,
        ExportMode::KeyframeCopy,
    );
    let (result, took) = timed_export(&job_whole);
    println!(
        "copy whole: {} bytes, audio copied {}, {:.3} s",
        result.bytes,
        result.audio_copied,
        took.as_secs_f64()
    );
    assert!(result.audio_copied);
    assert!(took < Duration::from_secs(1), "took {took:?}");
    assert_in_sync(&out, 60);
    finish(&out);

    // 2 removed parts: the cuts snap to keyframes, the audio is encoded again.
    let out = out_path("cuts_copy.mp4");
    let job_cuts = job(
        &source,
        &out,
        &CUTS,
        ExportTarget::Original,
        ExportMode::KeyframeCopy,
    );
    let planned = plan(&job_cuts).unwrap();
    let (result, took) = timed_export(&job_cuts);
    let length = f64::from(probe_duration_ms(&out));
    let worst = assert_in_sync(&out, 60);
    println!(
        "cuts copy: snapped {:?}, kept {} ms, output {length} ms, sync worst {:.1} ms, \
         audio copied {}, {:.3} s",
        planned.segments,
        planned.kept_ms,
        worst * 1000.0,
        result.audio_copied,
        took.as_secs_f64()
    );
    assert!(took < Duration::from_secs(1), "took {took:?}");
    let gop_ms = 1000.0;
    let requested = f64::from(kept_ms(&CUTS));
    assert!(
        (length - requested).abs() <= gop_ms * CUTS.len() as f64,
        "{length} ms vs {requested} ms"
    );
    assert!((length - f64::from(planned.kept_ms)).abs() <= 1000.0 / 60.0);
    assert_eq!(
        video_packet_durations(&out).len(),
        1,
        "not a constant frame rate"
    );
    finish(&out);
}

#[test]
#[ignore = "GPU: NVDEC and NVENC"]
fn gpu_cancel_stops_within_500_ms_and_leaves_no_part() {
    let _gpu = GPU.lock().unwrap_or_else(|p| p.into_inner());
    let source = fixture(1920, 1080, 60);
    let out = out_path("cancel.mp4");
    let part = out.with_file_name("cancel.mp4.part");
    let job = job(
        &source,
        &out,
        &[seg(0, 60_000)],
        fit(20_000_000),
        ExportMode::Reencode,
    );
    let cancel = Arc::new(AtomicBool::new(false));
    let progressed = Arc::new(Mutex::new(0f32));
    let worker = {
        let cancel = Arc::clone(&cancel);
        let progressed = Arc::clone(&progressed);
        std::thread::spawn(move || {
            let result = export(&job, &|p| *progressed.lock().unwrap() = p, &cancel);
            (result, Instant::now())
        })
    };
    // Cancel in the middle of the video encode.
    let started = Instant::now();
    while *progressed.lock().unwrap() < 0.2 && started.elapsed() < Duration::from_secs(30) {
        std::thread::sleep(Duration::from_millis(10));
    }
    let at = Instant::now();
    cancel.store(true, Ordering::Relaxed);
    let (result, ended) = worker.join().unwrap();
    let stop = ended.duration_since(at);
    println!(
        "cancel at {:.0}%: stopped after {:.1} ms",
        *progressed.lock().unwrap() * 100.0,
        stop.as_secs_f64() * 1000.0
    );
    assert!(matches!(result, Err(ExportError::Cancelled)), "{result:?}");
    assert!(stop <= Duration::from_millis(500), "{stop:?}");
    assert!(!part.exists());
    assert!(!out.exists());
}
