//! GPU tests of the whole recorder at the worst case for memory and save time: 30 s clips of
//! full-frame noise (the encoder output stays at the bitrate cap, so the ring is full and the
//! clip is as large as the limit allows). They use NVENC and the video processor, but no
//! window, no screen capture and no audio device (synthetic video and a test tone).
//! Run them with `cargo test -p fn8 -- --ignored --test-threads=1`.
//!
//! The window fallback test also captures the primary monitor in memory, so it runs only when
//! `FN8_ALLOW_LIVE_CAPTURE=1` is set (`docs/workplan/COMMON.md` section 2).
#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use fn8::recorder::{AudioInput, Health, Recorder, RecorderConfig, VideoInput, WindowFallback};
use fn8::save::{SaveTarget, save_clip};
use fn8::win::{MemoryUse, keep_mta_alive, memory_use, trim_working_set};
use fn8_capture::CaptureTarget;
use fn8_capture::{SyntheticMode, qpc_now};
use fn8_library::{ClipFilter, Library};
use fn8_types::budget::{DEFAULT_AUDIO_BITRATE, NO_AV1_MARK, video_bitrate};
use fn8_types::config::{ClipEncode, Config, EncodeProfile};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAK, DwmSetWindowAttribute};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, SW_SHOWNOACTIVATE, ShowWindow, WINDOW_EX_STYLE,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::{BOOL, w};

const SECONDS: u32 = 30;
/// Acceptance limit of WP-C1: working set at or below 150 MB at 50 MB / 30 s.
const MAX_WORKING_SET: u64 = 150_000_000;

/// The encode settings of the default config with a size limit of `limit_bytes`.
fn limit_encode(limit_bytes: u64) -> ClipEncode {
    let mut config = Config::default();
    config.clip.limit_bytes = limit_bytes;
    config.clip_encode()
}

/// Fills the ring with 31.5 s of noise, saves one clip and checks it. Returns the working set
/// with the full ring (the larger of the values before and after the save).
fn record_and_save(limit_bytes: u64) -> MemoryUse {
    let dir = tempfile::tempdir().unwrap();
    let library = Library::open(&dir.path().join("lib.db"), dir.path()).unwrap();
    let mut recorder = Recorder::start(RecorderConfig {
        video: VideoInput::synthetic(SyntheticMode::Noise),
        audio: AudioInput::Synthetic,
        seconds: SECONDS,
        encode: limit_encode(limit_bytes),
        profile: EncodeProfile::Classic,
        fault_hooks: false,
        fault_no_av1: false,
        fault_vendor: None,
    })
    .unwrap();
    // As `fn8.exe` does after the start.
    trim_working_set();
    std::thread::sleep(Duration::from_millis(31_500));
    assert_eq!(recorder.check_video(false), Health::Running);

    let ring = recorder.ring().stats();
    let before_save = memory_use();
    let target = SaveTarget {
        out_dir: dir.path().to_path_buf(),
        game_name: "Noise".into(),
        seconds: SECONDS,
        limit_bytes: Some(limit_bytes),
        normalize: true,
        balance: false,
        long: false,
    };
    let clip = save_clip(
        recorder.ring(),
        recorder.tracks(),
        &library,
        &target,
        qpc_now(),
    )
    .unwrap();
    let after_save = memory_use();
    let stats = recorder.stop().unwrap();
    let full_ring = before_save.working_set.max(after_save.working_set);
    println!(
        "limit {limit_bytes}: ring {:.1} MB over {:.1} s; clip {} bytes, {:.2} s, {} GOPs \
         dropped, saved in {} ms; working set {:.1} MB before the save, {:.1} MB after, peak \
         {:.1} MB; {stats:?}",
        ring.bytes as f64 / 1e6,
        ring.video_span.as_secs_f64(),
        clip.bytes,
        clip.duration.as_secs_f64(),
        clip.gops_dropped,
        clip.save_time.as_millis(),
        before_save.working_set as f64 / 1e6,
        after_save.working_set as f64 / 1e6,
        after_save.peak_working_set as f64 / 1e6,
    );

    assert!(!clip.over_limit && clip.bytes <= limit_bytes, "{clip:?}");
    let seconds = clip.duration.as_secs_f64();
    assert!((29.0..=31.0).contains(&seconds), "clip is {seconds} s");
    assert!(clip.audio_packets > 0, "the clip has no audio");
    // The ring holds real content, so the memory check covers a full buffer: at least 80 %
    // of the video bitrate over 30 s.
    let bitrate = video_bitrate(limit_bytes, SECONDS, DEFAULT_AUDIO_BITRATE).unwrap();
    assert!(
        ring.bytes as f64 >= 0.8 * f64::from(bitrate) / 8.0 * f64::from(SECONDS),
        "{ring:?}"
    );

    let rows = library.list(&ClipFilter::default()).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].path, clip.path);
    assert_eq!(rows[0].bytes, clip.bytes);
    assert_eq!(rows[0].limit_bytes, Some(limit_bytes));
    MemoryUse {
        working_set: full_ring,
        peak_working_set: after_save.peak_working_set,
    }
}

#[test]
#[ignore = "GPU: NVENC for about 33 s"]
fn gpu_noise_50mb_30s_clip_fits_and_working_set_stays_under_150mb() {
    let memory = record_and_save(50_000_000);
    assert!(
        memory.working_set <= MAX_WORKING_SET,
        "working set {} bytes > {MAX_WORKING_SET}",
        memory.working_set
    );
}

#[test]
#[ignore = "GPU: NVENC for about 33 s"]
fn gpu_noise_20mb_30s_clip_fits() {
    record_and_save(20_000_000);
}

/// Length of the profile clips (WP-E1 acceptance 2 and 3).
const PROFILE_SECONDS: u32 = 10;
const PROFILE_LIMIT: u64 = 20_000_000;

/// `ffprobe.exe` of the pinned dev build.
fn ffprobe() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").expect("LOCALAPPDATA is set");
    PathBuf::from(base)
        .join("fn8-dev")
        .join("ffmpeg-8.1.3-lgpl-shared-20261130")
        .join("bin")
        .join("ffprobe.exe")
}

/// The codec name of the first video stream, for example `av1`.
fn video_codec(path: &Path) -> String {
    let output = Command::new(ffprobe())
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=codec_name",
            "-of",
            "csv=p=0",
        ])
        .arg(path)
        .output()
        .expect("start ffprobe");
    assert!(output.status.success(), "ffprobe failed on {path:?}");
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

/// Runs `scripts/check_clip_playback.py` (ffprobe format checks and headless, muted Edge) and
/// fails when one check fails.
fn check_playback(path: &Path, limit_bytes: u64) {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/check_clip_playback.py");
    let output = Command::new("python")
        .arg(script)
        .arg(path)
        .args(["--limit-bytes", &limit_bytes.to_string()])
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

/// Records a 10 s clip of full-frame noise with `profile` (synthetic video, test tone) and
/// saves it. Returns the clip and the encoder line of the status.
fn record_profile_clip(
    profile: EncodeProfile,
    fault_no_av1: bool,
    dir: &Path,
) -> (fn8::save::SavedClip, String) {
    let library = Library::open(&dir.join("lib.db"), dir).unwrap();
    let mut recorder = Recorder::start(RecorderConfig {
        video: VideoInput::synthetic(SyntheticMode::Noise),
        audio: AudioInput::Synthetic,
        seconds: PROFILE_SECONDS,
        encode: limit_encode(PROFILE_LIMIT),
        profile,
        fault_hooks: false,
        fault_no_av1,
        fault_vendor: None,
    })
    .unwrap();
    std::thread::sleep(Duration::from_millis(
        u64::from(PROFILE_SECONDS) * 1000 + 700,
    ));
    assert_eq!(recorder.check_video(false), Health::Running);
    let encoder = recorder.encoder_line();
    let target = SaveTarget {
        out_dir: dir.to_path_buf(),
        game_name: format!("{profile:?}"),
        seconds: PROFILE_SECONDS,
        limit_bytes: Some(PROFILE_LIMIT),
        normalize: true,
        balance: false,
        long: false,
    };
    let clip = save_clip(
        recorder.ring(),
        recorder.tracks(),
        &library,
        &target,
        qpc_now(),
    )
    .unwrap();
    recorder.stop().unwrap();
    (clip, encoder)
}

#[test]
#[ignore = "GPU: NVENC for about 35 s, then headless Edge"]
fn gpu_profiles_save_av1_and_h264_clips_under_the_limit_that_play() {
    let dir = tempfile::tempdir().unwrap();
    let rows = [
        (EncodeProfile::Fluid, "av1", "av1_nvenc"),
        (EncodeProfile::Sharp, "av1", "av1_nvenc"),
        (EncodeProfile::Classic, "h264", "h264_nvenc"),
    ];
    let mut clips = Vec::new();
    for (profile, codec, encoder_name) in rows {
        let (clip, encoder) = record_profile_clip(profile, false, dir.path());
        println!(
            "{profile:?}: {} bytes of {PROFILE_LIMIT}, {:.2} s, {} GOPs dropped, encoder {encoder}",
            clip.bytes,
            clip.duration.as_secs_f64(),
            clip.gops_dropped
        );
        assert!(
            encoder.starts_with(&format!("{encoder_name} ")),
            "{encoder}"
        );
        assert!(!encoder.contains(NO_AV1_MARK), "{encoder}");
        assert!(!clip.over_limit && clip.bytes <= PROFILE_LIMIT, "{clip:?}");
        let seconds = clip.duration.as_secs_f64();
        assert!((9.0..=11.0).contains(&seconds), "clip is {seconds} s");
        assert_eq!(video_codec(&clip.path), codec, "{profile:?}");
        clips.push(clip);
    }
    for clip in &clips {
        // Decision 4.2: single-pass `moov_size` leaves `free` padding strictly under 16 KB.
        let free_bytes = free_box_bytes(&clip.path);
        println!("{} free box: {free_bytes} bytes", clip.path.display());
        assert!(
            free_bytes < 16_384,
            "unused free space {free_bytes} B >= 16 KB in {}",
            clip.path.display()
        );
        check_playback(&clip.path, PROFILE_LIMIT);
    }
}

/// Sum of top-level `free` box sizes in an MP4 file.
fn free_box_bytes(path: &Path) -> u64 {
    use std::io::{Read, Seek, SeekFrom};

    let mut fh = std::fs::File::open(path).unwrap();
    let len = fh.metadata().unwrap().len();
    let mut offset = 0u64;
    let mut free = 0u64;
    let mut hdr = [0u8; 8];
    while offset + 8 <= len {
        fh.seek(SeekFrom::Start(offset)).unwrap();
        fh.read_exact(&mut hdr).unwrap();
        let size32 = u32::from_be_bytes(hdr[0..4].try_into().unwrap()) as u64;
        let box_size = if size32 == 1 {
            let mut ext = [0u8; 8];
            fh.read_exact(&mut ext).unwrap();
            u64::from_be_bytes(ext)
        } else if size32 == 0 {
            len - offset
        } else {
            size32
        };
        if &hdr[4..8] == b"free" {
            free += box_size;
        }
        offset += box_size;
    }
    assert_eq!(offset, len);
    free
}

#[test]
#[ignore = "GPU: NVENC for about 11 s"]
fn gpu_av1_open_failure_records_h264_and_reports_no_av1() {
    let dir = tempfile::tempdir().unwrap();
    let (clip, encoder) = record_profile_clip(EncodeProfile::Fluid, true, dir.path());
    println!("forced no AV1: {} bytes, encoder {encoder}", clip.bytes);
    assert!(
        encoder.starts_with(&format!("h264_nvenc {NO_AV1_MARK} ")),
        "{encoder}"
    );
    assert!(!clip.over_limit && clip.bytes <= PROFILE_LIMIT, "{clip:?}");
    assert_eq!(video_codec(&clip.path), "h264");
}

/// The longest time from the start of a window capture without frames to the monitor capture
/// (WP-G1 acceptance 3).
const FALLBACK_LIMIT: Duration = Duration::from_secs(4);

/// A test window outside every monitor: no taskbar button (tool window), never activated.
/// `shown` false keeps it hidden. `shown` true shows it without activation at -32000, -32000,
/// where no monitor shows it.
struct TestWindow(windows::Win32::Foundation::HWND);

impl TestWindow {
    fn new(shown: bool) -> TestWindow {
        // SAFETY: the system class STATIC needs no registration; without WS_VISIBLE and
        // without a ShowWindow call the window stays hidden. `Drop` destroys it.
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0),
                w!("STATIC"),
                w!("fn8 fallback test"),
                WS_POPUP,
                -32000,
                -32000,
                320,
                240,
                None,
                None,
                None,
                None,
            )
        }
        .expect("CreateWindowExW");
        if shown {
            let cloak = BOOL::from(true);
            // SAFETY: `hwnd` is a window of this thread; `cloak` is a BOOL of the given size.
            // A cloaked window is never drawn on the screen.
            unsafe {
                DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_CLOAK,
                    (&cloak as *const BOOL).cast(),
                    size_of::<BOOL>() as u32,
                )
            }
            .expect("DWMWA_CLOAK");
            // SAFETY: `hwnd` is a window of this thread. SW_SHOWNOACTIVATE does not change the
            // focus or the foreground window.
            let _ = unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
        }
        TestWindow(hwnd)
    }
}

impl Drop for TestWindow {
    fn drop(&mut self) {
        // SAFETY: this thread created the window and destroys it once.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

#[test]
#[ignore = "GPU and live capture: NVENC and the primary monitor for about 3 s"]
fn gpu_hidden_window_switches_to_the_monitor_within_4_s() {
    window_without_frames_switches_to_the_monitor(false);
}

#[test]
#[ignore = "GPU and live capture: NVENC and the primary monitor for about 6 s"]
fn gpu_offscreen_window_without_new_frames_switches_to_the_monitor_within_4_s() {
    window_without_frames_switches_to_the_monitor(true);
}

fn window_without_frames_switches_to_the_monitor(shown: bool) {
    if std::env::var("FN8_ALLOW_LIVE_CAPTURE").as_deref() != Ok("1") {
        eprintln!("window fallback test: not run, FN8_ALLOW_LIVE_CAPTURE is not 1");
        return;
    }
    // Each test runs on its own thread; keep the apartment as `fn8.exe` does.
    keep_mta_alive();
    let window = TestWindow::new(shown);
    let mut started = Instant::now();
    let mut recorder = Recorder::start(RecorderConfig {
        video: VideoInput::Capture {
            target: CaptureTarget::Window(window.0.0 as isize),
            cursor: false,
        },
        audio: AudioInput::Synthetic,
        seconds: 10,
        encode: limit_encode(20_000_000),
        profile: EncodeProfile::Classic,
        fault_hooks: false,
        fault_no_av1: false,
        fault_vendor: None,
    })
    .unwrap();
    if recorder.fallback().is_none() {
        // The window capture runs: count from its start.
        started = Instant::now();
    }

    // The game has focus the whole time (the test cannot give a hidden window the focus).
    let how = loop {
        if let Some(WindowFallback::StartFailed(reason)) = recorder.fallback() {
            break format!("at the start: {reason}");
        }
        match recorder.check_video(true) {
            Health::Running => {}
            Health::SwitchedToMonitor(reason) => break format!("after no frames: {reason}"),
            other => panic!("unexpected health {other:?}"),
        }
        assert!(
            started.elapsed() <= FALLBACK_LIMIT,
            "no switch to the monitor after {:?}; {:?}",
            started.elapsed(),
            recorder.stats()
        );
        // The check interval of `fn8.exe` (`VIDEO_CHECK_EVERY`).
        std::thread::sleep(Duration::from_millis(500));
    };
    let elapsed = started.elapsed();
    println!(
        "switched to the monitor in {elapsed:?} ({how}); capture {}",
        recorder.capture_label()
    );
    assert!(elapsed <= FALLBACK_LIMIT, "switch took {elapsed:?}");
    assert!(
        matches!(
            recorder.video_input(),
            VideoInput::Capture {
                target: CaptureTarget::Monitor(_),
                ..
            }
        ),
        "{:?}",
        recorder.video_input()
    );

    // The monitor capture delivers video: packets reach the ring.
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(recorder.check_video(true), Health::Running);
    let ring = recorder.ring().stats();
    assert!(ring.video_span > fn8_types::Ticks::ZERO, "{ring:?}");
    let stats = recorder.stop().unwrap();
    assert!(stats.frames_encoded > 0, "{stats:?}");
}
