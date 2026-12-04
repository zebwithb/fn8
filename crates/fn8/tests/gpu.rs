//! GPU tests of the whole recorder at the worst case for memory and save time: 30 s clips of
//! full-frame noise (the encoder output stays at the bitrate cap, so the ring is full and the
//! clip is as large as the limit allows). They use NVENC and the video processor, but no
//! window, no screen capture and no audio device (synthetic video and a test tone).
//! Run them with `cargo test -p fn8 -- --ignored --test-threads=1`.
#![cfg(windows)]

use std::time::Duration;

use fn8::recorder::{AudioInput, Health, Recorder, RecorderConfig, VideoInput};
use fn8::save::{SaveTarget, save_clip};
use fn8::win::{MemoryUse, memory_use, trim_working_set};
use fn8_capture::{SyntheticMode, qpc_now};
use fn8_library::{ClipFilter, Library};
use fn8_types::budget::{DEFAULT_AUDIO_BITRATE, video_bitrate};

const SECONDS: u32 = 30;
/// Acceptance limit of WP-C1: working set at or below 150 MB at 50 MB / 30 s.
const MAX_WORKING_SET: u64 = 150_000_000;

/// Fills the ring with 31.5 s of noise, saves one clip and checks it. Returns the working set
/// with the full ring (the larger of the values before and after the save).
fn record_and_save(limit_bytes: u64) -> MemoryUse {
    let dir = tempfile::tempdir().unwrap();
    let library = Library::open(&dir.path().join("lib.db"), dir.path()).unwrap();
    let mut recorder = Recorder::start(RecorderConfig {
        video: VideoInput::Synthetic(SyntheticMode::Noise),
        audio: AudioInput::Synthetic,
        seconds: SECONDS,
        limit_bytes,
        max_fps: 60,
    })
    .unwrap();
    // As `fn8.exe` does after the start.
    trim_working_set();
    std::thread::sleep(Duration::from_millis(31_500));
    assert_eq!(recorder.check_video(), Health::Running);

    let ring = recorder.ring().stats();
    let before_save = memory_use();
    let target = SaveTarget {
        out_dir: dir.path().to_path_buf(),
        game_name: "Noise".into(),
        seconds: SECONDS,
        limit_bytes,
        normalize: true,
    };
    let clip = save_clip(recorder.ring(), &library, &target, qpc_now()).unwrap();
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
