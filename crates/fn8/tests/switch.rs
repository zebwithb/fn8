//! GPU tests of the switch between two sources of the buffer (WP-G3, `docs/games.md`
//! section "Seamless switch"). The test pattern stands for the desktop and noise for a game.
//! They use NVENC, but no window, no screen capture and no audio device (synthetic video and
//! a test tone). Run them with `cargo test -p fn8 --test switch -- --ignored --test-threads=1`.
#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use fn8::buffer::{Previous, save_source};
use fn8::recorder::{AudioInput, Recorder, RecorderConfig, VideoInput, release_device};
use fn8::save::{SaveTarget, SavedClip, save_clip, save_stopped_clip};
use fn8::win::keep_mta_alive;
use fn8_capture::{SyntheticMode, qpc_now};
use fn8_library::Library;
use fn8_ring::PacketRing;
use fn8_types::config::{Config, EncodeProfile};
use windows::Win32::System::ProcessStatus::{
    GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
};
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessHandleCount};

/// Acceptance limit: the new source records within 1 s of the event.
const SWITCH_LIMIT: Duration = Duration::from_secs(1);
/// Acceptance limit of the 20 switches: ring memory and handles back to their start value
/// within 5 %.
const LEAK_TOLERANCE: f64 = 0.05;
const LIMIT_BYTES: u64 = 20_000_000;
const DESKTOP: &str = "Desktop";
const GAME: &str = "Game";

fn config(mode: SyntheticMode, seconds: u32) -> RecorderConfig {
    let mut config = Config::default();
    config.clip.limit_bytes = LIMIT_BYTES;
    RecorderConfig {
        video: VideoInput::synthetic(mode),
        audio: AudioInput::Synthetic,
        seconds,
        encode: config.clip_encode(),
        profile: EncodeProfile::Classic,
        fault_hooks: false,
        fault_no_av1: false,
        fault_vendor: None,
    }
}

/// The source of a name: the test pattern for the desktop, noise for the game.
fn mode(name: &str) -> SyntheticMode {
    if name == DESKTOP {
        SyntheticMode::Pattern
    } else {
        SyntheticMode::Noise
    }
}

/// Waits until `ring` holds its first video packet (a keyframe).
fn wait_first_frame(ring: &PacketRing) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while ring.stats().keyframes == 0 {
        assert!(Instant::now() < deadline, "no video packet within 5 s");
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// The buffer as `fn8.exe` runs it (`LiveController::start_recorder`, `request_save`).
#[derive(Default)]
struct Buffer {
    recorder: Option<Recorder>,
    name: String,
    previous: Option<Previous>,
    /// Each ring that a recorder of this buffer made.
    rings: Vec<Weak<PacketRing>>,
}

impl Buffer {
    /// Starts the recorder of `name`, then retires the old one. Returns the time from the
    /// event (the call) to the first encoded video packet of the new source.
    fn switch(&mut self, name: &str, seconds: u32) -> Duration {
        let event = Instant::now();
        let recorder = Recorder::start(config(mode(name), seconds)).unwrap();
        self.rings.push(Arc::downgrade(recorder.ring()));
        let old_name = std::mem::replace(&mut self.name, name.to_owned());
        if let Some(old) = self.recorder.replace(recorder) {
            let (previous, stats) = Previous::retire(old, old_name);
            stats.unwrap();
            self.previous = Some(previous);
        }
        wait_first_frame(self.recorder.as_ref().unwrap().ring());
        event.elapsed()
    }

    /// Drops the old ring when the new ring holds enough (the 500 ms check of `fn8.exe`).
    fn settle(&mut self) {
        if let (Some(previous), Some(recorder)) = (&self.previous, &self.recorder)
            && previous.done(recorder)
        {
            self.previous = None;
        }
    }

    /// A save key press now.
    fn save(&self, dir: &Path, library: &Library) -> SavedClip {
        let live = self.recorder.as_ref().map(|r| (r, self.name.as_str()));
        let source = save_source(live, self.previous.as_ref(), qpc_now()).expect("a buffer runs");
        let target = SaveTarget {
            out_dir: dir.to_path_buf(),
            game_name: source.name.clone(),
            seconds: source.seconds,
            limit_bytes: source.limit_bytes,
            normalize: false,
            balance: false,
            long: false,
        };
        let save = if source.wait {
            save_clip
        } else {
            save_stopped_clip
        };
        save(&source.ring, &source.tracks, library, &target, source.press).unwrap()
    }

    /// The bytes of each ring that is still alive: the running one, the old one, and any
    /// ring that leaked.
    fn ring_bytes(&self) -> usize {
        self.rings
            .iter()
            .filter_map(Weak::upgrade)
            .map(|ring| ring.stats().bytes)
            .sum()
    }

    fn stop(&mut self) {
        self.previous = None;
        if let Some(recorder) = self.recorder.take() {
            recorder.stop().unwrap();
        }
    }
}

/// The handles that this process holds.
fn handle_count() -> u32 {
    let mut count = 0;
    // SAFETY: the pseudo handle of this process is always valid; `count` is a valid out value.
    unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut count) }.unwrap();
    count
}

/// The private bytes (commit charge) of this process.
fn private_bytes() -> u64 {
    let mut counters = PROCESS_MEMORY_COUNTERS_EX {
        cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
        ..Default::default()
    };
    // SAFETY: the pseudo handle of this process is always valid; `counters` is a valid out
    // buffer of the size given in `cb`, and the EX layout starts with the basic layout.
    unsafe {
        GetProcessMemoryInfo(
            GetCurrentProcess(),
            (&raw mut counters).cast::<PROCESS_MEMORY_COUNTERS>(),
            counters.cb,
        )
    }
    .unwrap();
    counters.PrivateUsage as u64
}

/// Runs `scripts/check_clip_playback.py` (ffprobe format checks and headless, muted Edge) and
/// fails when one check fails.
fn check_playback(path: &Path) {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/check_clip_playback.py");
    let output = Command::new("python")
        .arg(script)
        .arg(path)
        .args(["--limit-bytes", &LIMIT_BYTES.to_string()])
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

/// Checks that `clip` comes from `name` and has at least `min` seconds.
fn check_clip(clip: &SavedClip, name: &str, min: f64) -> PathBuf {
    let folder = clip.path.parent().and_then(Path::file_name);
    assert_eq!(folder.and_then(|f| f.to_str()), Some(name), "{clip:?}");
    let seconds = clip.duration.as_secs_f64();
    assert!(seconds >= min, "{name} clip is {seconds:.2} s: {clip:?}");
    assert!(!clip.over_limit, "{clip:?}");
    clip.path.clone()
}

/// Desktop -> game -> desktop: each switch within 1 s, and the save key right after each
/// switch saves a valid clip of the old source. After the keep span, a save comes from the
/// new source. The old way (stop, then start) is measured for the report.
#[test]
#[ignore = "GPU: NVENC for about 20 s, then headless Edge"]
fn gpu_desktop_game_desktop_switches_within_1_s_and_a_save_after_each_switch_works() {
    keep_mta_alive();
    let dir = tempfile::tempdir().unwrap();
    let library = Library::open(&dir.path().join("lib.db"), dir.path()).unwrap();
    let seconds = 4;

    // Today's switch (before WP-G3): stop the old recorder (and free its GPU device), then
    // start the new one on a new device.
    let old = Recorder::start(config(SyntheticMode::Pattern, seconds)).unwrap();
    std::thread::sleep(Duration::from_secs(1));
    let event = Instant::now();
    old.stop().unwrap();
    release_device();
    let stopped = event.elapsed();
    let new = Recorder::start(config(SyntheticMode::Noise, seconds)).unwrap();
    wait_first_frame(new.ring());
    println!(
        "stop, then start: stop {} ms, first frame of the new source after {} ms",
        stopped.as_millis(),
        event.elapsed().as_millis()
    );
    new.stop().unwrap();
    release_device();

    let mut buffer = Buffer::default();
    let first = buffer.switch(DESKTOP, seconds);
    println!("first start: first frame after {} ms", first.as_millis());
    std::thread::sleep(Duration::from_secs(3));

    let mut clips = Vec::new();
    for (to, from) in [(GAME, DESKTOP), (DESKTOP, GAME)] {
        let took = buffer.switch(to, seconds);
        let clip = buffer.save(dir.path(), &library);
        println!(
            "{from} -> {to}: first frame after {} ms; save right after: {} ({:.2} s, {} bytes)",
            took.as_millis(),
            clip.path.display(),
            clip.duration.as_secs_f64(),
            clip.bytes
        );
        assert!(took <= SWITCH_LIMIT, "{from} -> {to} took {took:?}");
        clips.push(check_clip(&clip, from, 2.0));
        std::thread::sleep(Duration::from_secs(3));
    }

    // After the keep span (the clip length, 4 s here) the old ring goes, and a save comes
    // from the new source.
    std::thread::sleep(Duration::from_millis(1_500));
    buffer.settle();
    assert!(buffer.previous.is_none(), "the old ring stays too long");
    let clip = buffer.save(dir.path(), &library);
    clips.push(check_clip(&clip, DESKTOP, 3.0));
    buffer.stop();

    for path in &clips {
        check_playback(path);
    }
}

/// The mean bytes of all rings that are still alive, over 1 s (one GOP, so the mean does not
/// depend on the time of the GOP evictions), sampled every 50 ms.
fn mean_ring_bytes(buffer: &Buffer) -> f64 {
    let samples = 20;
    let mut sum = 0.0;
    for _ in 0..samples {
        sum += buffer.ring_bytes() as f64;
        std::thread::sleep(Duration::from_millis(50));
    }
    sum / f64::from(samples)
}

/// Game -> desktop -> game 20 times: the memory of all rings that are still alive and the
/// handles of the process come back to their start value within 5 %. Both values are taken
/// on the desktop source with a full ring and no old ring.
#[test]
#[ignore = "GPU: NVENC for about 20 s"]
fn gpu_twenty_switches_leave_no_ring_memory_and_no_handles_behind() {
    keep_mta_alive();
    let seconds = 2;
    // The ring is full after the clip length and one GOP; the keep span is the clip length.
    let full_after = Duration::from_secs(3);

    let mut buffer = Buffer::default();
    buffer.switch(DESKTOP, seconds);
    std::thread::sleep(full_after);
    let start_bytes = mean_ring_bytes(&buffer);
    let start_handles = handle_count();
    let start_private = private_bytes();

    let mut slowest = Duration::ZERO;
    for i in 0..20 {
        let to = if i % 2 == 0 { GAME } else { DESKTOP };
        slowest = slowest.max(buffer.switch(to, seconds));
        std::thread::sleep(Duration::from_millis(300));
        println!(
            "switch {:2} to {to}: handles {}, private {:.1} MB",
            i + 1,
            handle_count(),
            private_bytes() as f64 / 1e6
        );
    }
    assert_eq!(buffer.name, DESKTOP);
    std::thread::sleep(full_after);
    buffer.settle();
    assert!(buffer.previous.is_none(), "the old ring stays too long");
    let end_bytes = mean_ring_bytes(&buffer);
    let end_handles = handle_count();
    let end_private = private_bytes();
    let alive = buffer.rings.iter().filter(|r| r.strong_count() > 0).count();
    println!(
        "20 switches, slowest first frame {} ms; ring memory {start_bytes:.0} -> \
         {end_bytes:.0} bytes; handles {start_handles} -> {end_handles}; private {:.1} -> \
         {:.1} MB; rings alive {alive} of {}",
        slowest.as_millis(),
        start_private as f64 / 1e6,
        end_private as f64 / 1e6,
        buffer.rings.len()
    );
    buffer.stop();

    assert!(slowest <= SWITCH_LIMIT, "slowest switch {slowest:?}");
    assert_eq!(alive, 1, "only the running ring stays alive");
    let within = |start: f64, end: f64| (end - start).abs() <= start * LEAK_TOLERANCE;
    assert!(
        within(start_bytes, end_bytes),
        "ring memory {start_bytes:.0} -> {end_bytes:.0}"
    );
    assert!(
        within(f64::from(start_handles), f64::from(end_handles)),
        "handles {start_handles} -> {end_handles}"
    );
}
