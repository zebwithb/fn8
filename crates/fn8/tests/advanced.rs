//! WP-H1: the resolution and the advanced settings in the recorder, end to end on the GPU.
//!
//! The recorder records the synthetic source and a test tone: nothing from the screen, no
//! audio device, no microphone. Each `gpu_` test uses the encoder for less than 60 s; run them
//! with `cargo test -p fn8 --test advanced -- --ignored --nocapture --test-threads=1`. The
//! playback check runs `scripts/check_clip_playback.py` (ffprobe and headless, muted Edge).
#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use fn8::recorder::{AudioInput, Health, Recorder, RecorderConfig, VideoInput};
use fn8::save::{SaveTarget, SavedClip, save_clip};
use fn8_capture::{SyntheticMode, adapters, qpc_now};
use fn8_encode::{RateControl, quality_ceiling};
use fn8_library::Library;
use fn8_types::Ticks;
use fn8_types::budget::{DEFAULT_AUDIO_BITRATE, Resolution, capped_bitrate, video_bitrate};
use fn8_types::config::{ClipEncode, Config, EncodeProfile, SizeMode};
use fn8_types::media::ClipPackets;

/// The encode settings of the default config with Advanced on and `change` applied.
fn advanced(change: impl FnOnce(&mut Config)) -> ClipEncode {
    let mut config = Config::default();
    config.advanced.enabled = true;
    change(&mut config);
    config.clip_encode()
}

fn start(video: VideoInput, seconds: u32, encode: ClipEncode) -> Recorder {
    Recorder::start(RecorderConfig {
        video,
        audio: AudioInput::Synthetic,
        seconds,
        encode,
        profile: EncodeProfile::Classic,
        fault_hooks: false,
        fault_no_av1: false,
        fault_vendor: None,
    })
    .unwrap()
}

/// Lets the recorder run for `seconds` plus 0.7 s and checks that the video runs.
fn fill(recorder: &mut Recorder, seconds: u32) {
    std::thread::sleep(Duration::from_millis(u64::from(seconds) * 1000 + 700));
    assert_eq!(recorder.check_video(false), Health::Running);
}

/// The clip of the last `seconds` in the ring.
fn ring_clip(recorder: &Recorder, seconds: u32) -> ClipPackets {
    recorder
        .ring()
        .clip(qpc_now(), Ticks::from_secs(i64::from(seconds)))
        .unwrap()
}

fn video_bytes(clip: &ClipPackets) -> u64 {
    clip.video.iter().map(|p| p.data.len() as u64).sum()
}

/// The time from the first to the last video packet plus one frame, in seconds.
fn video_seconds(clip: &ClipPackets) -> f64 {
    let fps = f64::from(clip.info.video.fps.num) / f64::from(clip.info.video.fps.den);
    let first = clip.video.first().unwrap().time;
    let last = clip.video.last().unwrap().time;
    (last - first).as_secs_f64() + 1.0 / fps
}

/// Saves the last `seconds` of `recorder` into `dir` with `limit_bytes`.
fn save(recorder: &Recorder, dir: &Path, seconds: u32, limit_bytes: Option<u64>) -> SavedClip {
    let library = Library::open(&dir.join("lib.db"), dir).unwrap();
    let target = SaveTarget {
        out_dir: dir.to_path_buf(),
        game_name: "Advanced".into(),
        seconds,
        limit_bytes,
        normalize: false,
        balance: false,
        long: false,
    };
    save_clip(
        recorder.ring(),
        recorder.tracks(),
        &library,
        &target,
        qpc_now(),
    )
    .unwrap()
}

/// `ffprobe.exe` of the pinned dev build.
fn ffprobe() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").expect("LOCALAPPDATA is set");
    PathBuf::from(base)
        .join("fn8-dev")
        .join("ffmpeg-8.1.3-lgpl-shared-20261130")
        .join("bin")
        .join("ffprobe.exe")
}

/// ffprobe `entries` of the first video stream, one value per line.
fn probe(path: &Path, entries: &str) -> Vec<String> {
    let output = Command::new(ffprobe())
        .args(["-v", "error", "-select_streams", "v:0", "-show_entries"])
        .arg(entries)
        .args(["-of", "csv=p=0"])
        .arg(path)
        .output()
        .expect("start ffprobe");
    assert!(output.status.success(), "ffprobe failed on {path:?}");
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|l| l.trim().trim_end_matches(',').to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

/// Runs `scripts/check_clip_playback.py` and fails when one check fails.
fn check_playback(path: &Path) {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/check_clip_playback.py");
    let output = Command::new("python")
        .arg(script)
        .arg(path)
        .args(["--limit-bytes", "1000000000000"])
        .output()
        .expect("start python");
    let text = String::from_utf8_lossy(&output.stdout);
    print!("{text}");
    assert!(
        output.status.success(),
        "playback check failed:\n{text}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// A 1 GB limit for 30 s gives about 253 Mbps of budget; the cap of 0.2 bits per pixel keeps
/// the video at 24.9 Mbps for 1080p60, also for noise.
#[test]
#[ignore = "GPU: the encoder for about 33 s"]
fn gpu_a_1_gb_limit_keeps_every_30_s_window_inside_the_capped_bitrate() {
    let encode = advanced(|c| c.clip.limit_bytes = 1_000_000_000);
    let mut recorder = start(VideoInput::synthetic(SyntheticMode::Noise), 30, encode);
    let output = recorder.output();
    let budget = video_bitrate(1_000_000_000, 30, DEFAULT_AUDIO_BITRATE).unwrap();
    let capped = capped_bitrate(budget, &output);
    assert!(
        capped < budget,
        "the cap does not apply: {capped} of {budget}"
    );
    assert_eq!(recorder.rate(), RateControl::Bitrate(capped));
    fill(&mut recorder, 31);
    let clip = ring_clip(&recorder, 30);
    let bytes = video_bytes(&clip);
    let limit = u64::from(capped) * 31 / 8;
    let stats = recorder.stop().unwrap();
    println!(
        "1 GB / 30 s: output {}x{}@{}, capped {capped} bps (budget {budget}), {bytes} video bytes \
         in {:.2} s, limit {limit} ({:.1} %), held {}",
        output.width,
        output.height,
        output.fps,
        video_seconds(&clip),
        bytes as f64 * 100.0 / limit as f64,
        stats.frames_held
    );
    assert!(bytes <= limit, "{bytes} video bytes > {limit}");
}

/// A fixed bitrate of 20 Mbps on content that needs all of it (noise): the measured video
/// bitrate of a 10 s window is within 10 % of the target.
#[test]
#[ignore = "GPU: the encoder for about 11 s"]
fn gpu_a_fixed_bitrate_of_20_mbps_is_within_10_percent() {
    let target = 20_000_000u32;
    let encode = advanced(|c| {
        c.advanced.size_mode = SizeMode::Bitrate;
        c.advanced.video_bitrate = target;
    });
    let mut recorder = start(VideoInput::synthetic(SyntheticMode::Noise), 10, encode);
    assert_eq!(recorder.rate(), RateControl::Bitrate(target));
    fill(&mut recorder, 10);
    let clip = ring_clip(&recorder, 10);
    let seconds = video_seconds(&clip);
    let measured = video_bytes(&clip) as f64 * 8.0 / seconds;
    let stats = recorder.stop().unwrap();
    let ratio = measured / f64::from(target);
    println!(
        "fixed 20 Mbps: {:.2} Mbps over {seconds:.2} s ({:.1} %), held {}",
        measured / 1e6,
        ratio * 100.0,
        stats.frames_held
    );
    assert!((0.9..=1.1).contains(&ratio), "{:.2} Mbps", measured / 1e6);
}

/// Constant quality 80 and 40 on detailed content (a still noise picture with motion): both
/// clips play, and quality 80 makes the larger file.
#[test]
#[ignore = "GPU: the encoder for about 14 s, then headless Edge"]
fn gpu_quality_80_and_40_both_play_and_80_is_larger() {
    let dir = tempfile::tempdir().unwrap();
    let mut clips = Vec::new();
    for q in [80u8, 40] {
        let encode = advanced(|c| {
            c.advanced.size_mode = SizeMode::Quality;
            c.advanced.quality = q;
        });
        let mut recorder = start(VideoInput::synthetic(SyntheticMode::Detail), 6, encode);
        assert_eq!(recorder.rate(), RateControl::Quality(q));
        assert!(
            recorder.encoder_line().ends_with(&format!("quality {q}")),
            "{}",
            recorder.encoder_line()
        );
        fill(&mut recorder, 6);
        let clip = save(&recorder, &dir.path().join(format!("q{q}")), 6, None);
        recorder.stop().unwrap();
        println!(
            "quality {q}: {} bytes, {:.2} s, {} GOPs dropped",
            clip.bytes,
            clip.duration.as_secs_f64(),
            clip.gops_dropped
        );
        assert_eq!(clip.gops_dropped, 0);
        assert!(!clip.over_limit);
        clips.push(clip);
    }
    for clip in &clips {
        check_playback(&clip.path);
    }
    assert!(
        clips[0].bytes > clips[1].bytes,
        "quality 80 gave {} bytes, quality 40 {} bytes",
        clips[0].bytes,
        clips[1].bytes
    );
}

/// Constant quality on noise: every 10 s window stays inside the ceiling (2 x 0.2 bits per
/// pixel) x 11 s, so the ring memory stays bounded.
#[test]
#[ignore = "GPU: the encoder for about 11 s"]
fn gpu_quality_on_noise_stays_inside_the_ceiling() {
    let encode = advanced(|c| {
        c.advanced.size_mode = SizeMode::Quality;
        c.advanced.quality = 100;
    });
    let mut recorder = start(VideoInput::synthetic(SyntheticMode::Noise), 10, encode);
    let ceiling = quality_ceiling(&recorder.output());
    fill(&mut recorder, 10);
    let clip = ring_clip(&recorder, 10);
    let bytes = video_bytes(&clip);
    let limit = u64::from(ceiling) * 11 / 8;
    let stats = recorder.stop().unwrap();
    println!(
        "quality 100 on noise: {:.2} Mbps over {:.2} s, ceiling {:.2} Mbps, {bytes} of {limit} bytes, held {}",
        bytes as f64 * 8.0 / video_seconds(&clip) / 1e6,
        video_seconds(&clip),
        f64::from(ceiling) / 1e6,
        stats.frames_held
    );
    assert!(bytes <= limit, "{bytes} video bytes > {limit}");
}

/// `1080p` scales a 2560x1440 source down to 1920x1080 at 60 fps. `1440p` keeps a 1920x1080
/// source at 1920x1080: fn8 never scales up.
#[test]
#[ignore = "GPU: the encoder for about 8 s"]
fn gpu_a_fixed_resolution_scales_down_and_never_up() {
    let rows = [
        (Resolution::P1080, (2560, 1440), (1920, 1080)),
        (Resolution::P1440, (1920, 1080), (1920, 1080)),
    ];
    for (resolution, size, expected) in rows {
        let mut config = Config::default();
        config.clip.resolution = resolution;
        let video = VideoInput::Synthetic {
            mode: SyntheticMode::Pattern,
            size,
        };
        let mut recorder = start(video, 3, config.clip_encode());
        fill(&mut recorder, 3);
        let clip = ring_clip(&recorder, 3);
        let stats = recorder.stop().unwrap();
        let info = &clip.info.video;
        let rate = (clip.video.len() - 1) as f64 / (video_seconds(&clip) - 1.0 / 60.0);
        println!(
            "{resolution:?} from {}x{}: stream {}x{} at {}/{} fps, {} packets, {rate:.2} fps measured, {} ticks missed",
            size.0,
            size.1,
            info.width,
            info.height,
            info.fps.num,
            info.fps.den,
            clip.video.len(),
            stats.ticks_missed
        );
        assert_eq!((info.width, info.height), expected, "{resolution:?}");
        assert_eq!((info.fps.num, info.fps.den), (60, 1), "{resolution:?}");
        assert!((rate - 60.0).abs() < 0.5, "{rate} fps");
    }
}

/// 120 and 144 fps: the saved clip has that constant frame rate and one packet per frame (no
/// gap in the timestamps).
#[test]
#[ignore = "GPU: the encoder for about 11 s"]
fn gpu_120_and_144_fps_give_constant_frame_rate_clips() {
    let dir = tempfile::tempdir().unwrap();
    for fps in [120u32, 144] {
        let encode = advanced(|c| {
            c.capture.max_fps = fps;
            c.clip.resolution = Resolution::P1080;
        });
        let mut recorder = start(VideoInput::synthetic(SyntheticMode::Pattern), 4, encode);
        assert_eq!(recorder.output().fps, fps);
        fill(&mut recorder, 4);
        let clip = save(&recorder, &dir.path().join(format!("fps{fps}")), 4, None);
        let stats = recorder.stop().unwrap();
        let rates = probe(&clip.path, "stream=avg_frame_rate,r_frame_rate");
        let pts: Vec<i64> = probe(&clip.path, "packet=pts")
            .iter()
            .map(|p| p.parse().unwrap())
            .collect();
        let steps: Vec<i64> = pts.windows(2).map(|w| w[1] - w[0]).collect();
        println!(
            "{fps} fps: {rates:?}, {} packets in {:.2} s, steps {:?}, {} ticks missed",
            pts.len(),
            clip.duration.as_secs_f64(),
            steps.iter().min().zip(steps.iter().max()),
            stats.ticks_missed
        );
        let wanted = format!("{fps}/1");
        assert_eq!(rates, vec![format!("{wanted},{wanted}")], "{fps} fps");
        assert!(steps.windows(2).all(|w| w[0] == w[1]), "pts steps vary");
        let expected = clip.duration.as_secs_f64() * f64::from(fps);
        assert!(
            (pts.len() as f64 - expected).abs() <= 2.0,
            "{} packets for {expected:.1} frames",
            pts.len()
        );
    }
}

/// `advanced.gpu` with the description of a present adapter records on it. A name that is
/// not present records on the default adapter and says why.
#[test]
#[ignore = "GPU: the encoder for about 6 s"]
fn gpu_a_named_gpu_and_a_missing_gpu_both_record() {
    let default = adapters().into_iter().next().expect("a hardware GPU");
    let rows = [
        (default.description.clone(), true),
        ("fn8 Test GPU 9000".to_string(), false),
    ];
    for (name, present) in rows {
        let encode = advanced(|c| c.advanced.gpu = Some(name.clone()));
        let mut recorder = start(VideoInput::synthetic(SyntheticMode::Pattern), 2, encode);
        fill(&mut recorder, 2);
        let clip = ring_clip(&recorder, 2);
        println!(
            "advanced.gpu {name:?}: recorded on {}, note {:?}, {} packets",
            recorder.adapter_name(),
            recorder.gpu_note(),
            clip.video.len()
        );
        assert_eq!(recorder.adapter_name(), default.description);
        assert!(clip.video.len() >= 60, "{} packets", clip.video.len());
        match present {
            true => assert_eq!(recorder.gpu_note(), None),
            false => assert!(
                recorder
                    .gpu_note()
                    .is_some_and(|n| n.contains("not present")),
                "{:?}",
                recorder.gpu_note()
            ),
        }
        recorder.stop().unwrap();
    }
}
