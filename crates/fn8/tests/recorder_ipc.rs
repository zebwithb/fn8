//! End-to-end tests of `fn8.exe` for WP-REC: the IPC server for the fn8 app, the config
//! reload, the recovery from injected failures, and the one-copy lock.
//!
//! Each test starts its own `fn8.exe` with `--synthetic` (test pattern and test tone, nothing
//! from the screen or the audio devices), no tray, no sound, no clipboard, the microphone
//! off, a pipe name of its own (so it never meets the owner's running fn8), its own `APPDATA`
//! and its clips in a temp folder under `scratch/wp-rec`. The `gpu_` tests use NVENC; run them
//! with `cargo test -p fn8 --test recorder_ipc -- --ignored --test-threads=1`.
#![cfg(windows)]

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crossbeam_channel::Receiver;
use fn8_ipc::{Client, ClientSender};
use fn8_types::config::BufferMode;
use fn8_types::events::RecorderState;
use fn8_types::ipc::{Event, Request, Status};

/// Acceptance limit: the answer to `GetStatus`.
const STATUS_ANSWER: Duration = Duration::from_millis(200);
/// Acceptance limit: a reload shows the new clip length in the status.
const RELOAD_APPLIED: Duration = Duration::from_secs(1);
/// Acceptance limit (WP-G3): a reload of the buffer rules starts or stops the buffer, and the
/// new source records, within 1 s.
const SWITCH_LIMIT: Duration = Duration::from_secs(1);
/// Acceptance limit: the audio capture restarts after a device change or a stream failure.
const AUDIO_RESTART: Duration = Duration::from_secs(2);
/// No video for 2 s, plus one video check (0.5 s) and the restart (NVENC open).
const VIDEO_RESTART: Duration = Duration::from_secs(4);
/// Acceptance limit: a second copy of fn8 exits.
const SECOND_COPY_EXIT: Duration = Duration::from_secs(1);
/// A saved clip starts on the first keyframe inside the clip length, so it is up to one GOP
/// (1 s) shorter than the clip length (WP-C1: plus or minus 1 s).
const LENGTH_TOLERANCE: f64 = 1.05;

const LIMIT_BYTES: u64 = 20_000_000;

/// Output lines of one `fn8.exe` run, with the time they arrived.
type Lines = Arc<Mutex<Vec<(Instant, String)>>>;

/// One running `fn8.exe`. Dropping it ends the process and deletes its folder.
struct Run {
    child: Child,
    lines: Lines,
    pipe: String,
    config: PathBuf,
    _dir: tempfile::TempDir,
}

fn scratch() -> tempfile::TempDir {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scratch/wp-rec");
    std::fs::create_dir_all(&root).unwrap();
    tempfile::Builder::new()
        .prefix("run-")
        .tempdir_in(root)
        .unwrap()
}

fn unique_pipe(tag: &str) -> String {
    use std::sync::atomic::{AtomicU32, Ordering};
    static NEXT: AtomicU32 = AtomicU32::new(0);
    format!(
        "fn8-rec-test-{tag}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )
}

fn collect(stream: impl Read + Send + 'static, lines: &Lines) {
    let lines = Arc::clone(lines);
    std::thread::spawn(move || {
        for line in BufReader::new(stream).lines() {
            let Ok(line) = line else { break };
            println!("fn8> {line}");
            lines.lock().unwrap().push((Instant::now(), line));
        }
    });
}

impl Run {
    /// Starts `fn8.exe --synthetic` with `config` as its `config.toml` and `extra` flags.
    fn start(tag: &str, config: &str, extra: &[&str]) -> Run {
        let dir = scratch();
        Self::start_in(dir, &unique_pipe(tag), config, extra, true)
    }

    fn start_in(
        dir: tempfile::TempDir,
        pipe: &str,
        config: &str,
        extra: &[&str],
        synthetic: bool,
    ) -> Run {
        let appdata = dir.path().join("appdata");
        std::fs::create_dir_all(appdata.join("fn8")).unwrap();
        let config_path = appdata.join("fn8").join("config.toml");
        std::fs::write(&config_path, config).unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_fn8"));
        if synthetic {
            command.arg("--synthetic");
        }
        let mut child = command
            .args([
                "--console",
                "--no-tray",
                "--mic",
                "off",
                "--no-sound",
                "--no-clipboard",
            ])
            .args(["--normalize", "off", "--run-for", "60", "--pipe", pipe])
            .arg("--out-dir")
            .arg(dir.path().join("clips"))
            .arg("--library-db")
            .arg(dir.path().join("library.db"))
            .args(extra)
            .env("APPDATA", &appdata)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("fn8.exe starts");
        let lines = Lines::default();
        collect(child.stdout.take().unwrap(), &lines);
        collect(child.stderr.take().unwrap(), &lines);
        Run {
            child,
            lines,
            pipe: pipe.to_owned(),
            config: config_path,
            _dir: dir,
        }
    }

    /// Waits for a line that contains `needle`. Returns its arrival time.
    fn wait_line(&self, needle: &str, timeout: Duration) -> Instant {
        self.wait_nth_line(needle, 1, timeout)
    }

    /// Waits for the `n`-th line that contains `needle`. Returns its arrival time.
    fn wait_nth_line(&self, needle: &str, n: usize, timeout: Duration) -> Instant {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some((at, _)) = self
                .lines
                .lock()
                .unwrap()
                .iter()
                .filter(|(_, line)| line.contains(needle))
                .nth(n - 1)
            {
                return *at;
            }
            assert!(
                Instant::now() < deadline,
                "no line {n} with {needle:?} within {timeout:?}"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn count_lines(&self, needle: &str) -> usize {
        self.lines
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, line)| line.contains(needle))
            .count()
    }

    fn write_config(&self, text: &str) {
        std::fs::write(&self.config, text).unwrap();
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        if matches!(self.child.try_wait(), Ok(None)) {
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
    }
}

/// The test side of the pipe: sends requests, a thread receives the events.
struct App {
    sender: ClientSender,
    events: Receiver<Event>,
}

impl App {
    fn connect(pipe: &str) -> App {
        let (sender, mut receiver) = Client::connect_to(pipe, Duration::from_secs(20))
            .expect("the recorder pipe accepts the test app")
            .split();
        let (tx, events) = crossbeam_channel::unbounded();
        std::thread::spawn(move || {
            while let Ok(Some(event)) = receiver.recv() {
                if tx.send(event).is_err() {
                    break;
                }
            }
        });
        App { sender, events }
    }

    fn send(&mut self, request: &Request) {
        self.sender.send(request).unwrap();
    }

    fn drain(&self) {
        while self.events.try_recv().is_ok() {}
    }

    /// Waits for an event that `want` accepts; other events are skipped.
    fn wait<T>(&self, timeout: Duration, mut want: impl FnMut(&Event) -> Option<T>) -> T {
        let deadline = Instant::now() + timeout;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            match self.events.recv_timeout(left) {
                Ok(event) => {
                    if let Some(found) = want(&event) {
                        return found;
                    }
                }
                Err(_) => panic!("no matching event within {timeout:?}"),
            }
        }
    }

    fn wait_status(&self, timeout: Duration, want: impl Fn(&Status) -> bool) -> Status {
        self.wait(timeout, |event| match event {
            Event::Status(status) if want(status) => Some(status.clone()),
            _ => None,
        })
    }

    fn status(&mut self) -> Status {
        self.drain();
        self.send(&Request::GetStatus);
        self.wait_status(Duration::from_secs(2), |_| true)
    }

    /// `SaveNow`, then the `ClipSaved` path and size. Checks that a `Saving` status came first.
    fn save(&mut self) -> (PathBuf, u64) {
        self.drain();
        self.send(&Request::SaveNow);
        let mut saving = false;
        let clip = self.wait(Duration::from_secs(10), |event| match event {
            Event::Status(status) => {
                saving |= status.state == RecorderState::Saving;
                None
            }
            Event::ClipSaved { path, bytes } => Some((path.clone(), *bytes)),
            Event::Error { message } => panic!("save error: {message}"),
            _ => None,
        });
        assert!(saving, "no Saving status before ClipSaved");
        clip
    }
}

fn ffmpeg_tool(name: &str) -> PathBuf {
    let local = std::env::var_os("LOCALAPPDATA").expect("LOCALAPPDATA");
    Path::new(&local)
        .join("fn8-dev")
        .join("ffmpeg-8.1.3-lgpl-shared-20261130")
        .join("bin")
        .join(name)
}

/// The duration of the clip in seconds (ffprobe).
fn clip_seconds(path: &Path) -> f64 {
    let output = Command::new(ffmpeg_tool("ffprobe.exe"))
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "csv=p=0",
        ])
        .arg(path)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    String::from_utf8_lossy(&output.stdout)
        .trim()
        .parse()
        .unwrap()
}

/// `scripts/check_clip_playback.py`: Discord format rules and playback in headless Edge.
fn check_playback(path: &Path) {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/check_clip_playback.py");
    let output = Command::new("python")
        .arg(script)
        .arg(path)
        .args(["--limit-bytes", &LIMIT_BYTES.to_string()])
        .output()
        .expect("python starts");
    let text = String::from_utf8_lossy(&output.stdout);
    println!("{text}");
    assert!(output.status.success(), "playback check failed: {text}");
}

/// Checks a clip from `ClipSaved`: the file exists with that size, has the clip length and
/// passes the playback check.
fn check_clip(path: &Path, bytes: u64, seconds: u32) {
    assert_eq!(std::fs::metadata(path).unwrap().len(), bytes, "{path:?}");
    let length = clip_seconds(path);
    assert!(
        (length - f64::from(seconds)).abs() <= LENGTH_TOLERANCE,
        "clip {path:?} is {length:.2} s, not {seconds} s"
    );
    check_playback(path);
}

#[test]
#[ignore = "GPU: NVENC for about 25 s, and headless Edge"]
fn gpu_the_app_reads_the_state_turns_the_buffer_off_and_on_saves_and_reloads() {
    let run = Run::start("ipc", "[clip]\nseconds = 8\n", &[]);
    run.wait_line("Buffer on:", Duration::from_secs(20));
    let mut app = App::connect(&run.pipe);

    // GetStatus answers within 200 ms (the slowest of five).
    let mut slowest = Duration::ZERO;
    let mut status = Status::default();
    for _ in 0..5 {
        app.drain();
        let sent = Instant::now();
        app.send(&Request::GetStatus);
        status = app.wait_status(Duration::from_secs(2), |_| true);
        slowest = slowest.max(sent.elapsed());
    }
    println!("GetStatus answer: slowest of 5 {slowest:?}; {status:?}");
    assert!(slowest <= STATUS_ANSWER, "GetStatus took {slowest:?}");
    assert_eq!(status.state, RecorderState::Buffering);
    assert_eq!((status.clip_seconds, status.limit_bytes), (8, LIMIT_BYTES));
    // The default profile is Fluid: AV1, or H.264 with the no-AV1 mark on a GPU without AV1.
    assert!(
        status.encoder.starts_with("av1_nvenc ")
            || status.encoder.starts_with("h264_nvenc (no AV1) "),
        "{status:?}"
    );
    assert_eq!((status.game, status.error), (None, None));

    // SetBuffer off and on: the state changes and a Status event comes.
    app.drain();
    app.send(&Request::SetBuffer { on: false });
    app.wait_status(Duration::from_secs(2), |s| s.state == RecorderState::Off);
    app.send(&Request::SetBuffer { on: true });
    app.wait_status(Duration::from_secs(5), |s| {
        s.state == RecorderState::Buffering
    });

    // SaveNow gives ClipSaved with a clip that plays.
    std::thread::sleep(Duration::from_secs(9));
    let (path, bytes) = app.save();
    check_clip(&path, bytes, 8);

    // ReloadConfig with a new clip length: the status within 1 s, and the next clip.
    run.write_config("[clip]\nseconds = 4\n");
    app.drain();
    let sent = Instant::now();
    app.send(&Request::ReloadConfig);
    app.wait_status(Duration::from_secs(5), |s| s.clip_seconds == 4);
    let applied = sent.elapsed();
    println!("reload: clip_seconds 4 after {applied:?}");
    assert!(applied <= RELOAD_APPLIED, "reload took {applied:?}");
    std::thread::sleep(Duration::from_secs(5));
    let (path, bytes) = app.save();
    check_clip(&path, bytes, 4);

    // An invalid config keeps the old values and sends Event::Error.
    run.write_config("[clip]\nseconds = \"long\"\n");
    app.drain();
    let sent = Instant::now();
    app.send(&Request::ReloadConfig);
    let message = app.wait(Duration::from_secs(2), |event| match event {
        Event::Error { message } => Some(message.clone()),
        _ => None,
    });
    println!(
        "invalid config: error after {:?}: {message}",
        sent.elapsed()
    );
    let status = app.status();
    assert_eq!(status.clip_seconds, 4);
    assert_eq!(status.state, RecorderState::Buffering);
}

#[test]
#[ignore = "GPU: NVENC for about 20 s, and headless Edge"]
fn gpu_no_video_restarts_the_pipeline_once_then_shows_the_error_state() {
    let run = Run::start(
        "stall",
        "[clip]\nseconds = 4\n",
        &[
            "--test-fault",
            "video-stall@4",
            "--test-fault",
            "video-stall@15",
        ],
    );
    run.wait_line("Buffer on:", Duration::from_secs(20));
    let mut app = App::connect(&run.pipe);

    let fault = run.wait_line("Test fault: video-stall.", Duration::from_secs(10));
    let restarted = run.wait_line(
        "fn8 restarted the buffer",
        VIDEO_RESTART + Duration::from_secs(2),
    );
    let took = restarted - fault;
    println!("first stall: restart after {took:?}");
    assert!(took <= VIDEO_RESTART, "restart took {took:?}");
    assert_eq!(app.status().state, RecorderState::Buffering);

    // The next save after the restart works.
    std::thread::sleep(Duration::from_secs(5));
    let (path, bytes) = app.save();
    check_clip(&path, bytes, 4);

    // The second stall: the error state, an error event, and no second restart.
    let status = app.wait_status(Duration::from_secs(15), |s| s.state == RecorderState::Error);
    println!("second stall: {status:?}");
    let error = status.error.expect("an error text");
    assert!(error.contains("no video packet"), "{error}");
    let message = app.wait(Duration::from_secs(1), |event| match event {
        Event::Error { message } => Some(message.clone()),
        _ => None,
    });
    assert_eq!(message, error);
    run.wait_line("Video stopped again", Duration::from_secs(1));
    assert_eq!(run.count_lines("fn8 restarted the buffer"), 1);
}

/// WP-G3, WP-U11: `Status.watching` in each mode, and a reload of `capture.desktop` applies at
/// once. With `--synthetic` the test pattern stands for the desktop; no game runs.
#[test]
#[ignore = "GPU: NVENC for about 10 s"]
fn gpu_watching_follows_the_buffer_rules_and_a_reload_applies_them_at_once() {
    const CLIP: &str = "[clip]\nseconds = 4\n";
    let run = Run::start("watch", CLIP, &[]);
    run.wait_line("Buffer on:", Duration::from_secs(20));
    let mut app = App::connect(&run.pipe);
    let state = |s: &Status| (s.state, s.watching, s.game.clone());

    // The start (a manual On) records the desktop.
    let status = app.status();
    assert_eq!(state(&status), (RecorderState::Buffering, false, None));

    // `Auto` (desktop off, the default): fn8 watches for games.
    app.drain();
    app.send(&Request::SetBufferMode {
        mode: BufferMode::Auto,
    });
    let status = app.wait_status(Duration::from_secs(2), |s| s.state == RecorderState::Off);
    assert!(status.watching, "{status:?}");

    // `desktop` on: the desktop records at once, without a click. Off again: it stops.
    let mut reload = |config: &str, want: RecorderState| {
        run.write_config(&format!("{CLIP}[capture]\n{config}"));
        app.drain();
        let sent = Instant::now();
        app.send(&Request::ReloadConfig);
        let status = app.wait_status(Duration::from_secs(5), |s| s.state == want);
        let applied = sent.elapsed();
        println!("reload {config:?}: {status:?} after {applied:?}");
        assert!(applied <= SWITCH_LIMIT, "{config:?} took {applied:?}");
        status
    };
    let status = reload("desktop = true\n", RecorderState::Buffering);
    assert_eq!(state(&status), (RecorderState::Buffering, false, None));
    let status = reload("desktop = false\n", RecorderState::Off);
    assert!(status.watching, "{status:?}");

    // The Off of `SetBuffer` (an older app) is the mode `Off`: a real Off.
    app.send(&Request::SetBuffer { on: true });
    app.wait_status(Duration::from_secs(5), |s| {
        s.state == RecorderState::Buffering
    });
    app.send(&Request::SetBuffer { on: false });
    let status = app.wait_status(Duration::from_secs(2), |s| s.state == RecorderState::Off);
    assert!(!status.watching, "{status:?}");
    assert_eq!(status.buffer_mode, BufferMode::Off);

    // WP-R3: a reload keeps the mode. `SetBufferMode` selects `Auto`: fn8 watches for games
    // at once; a second `Auto` changes nothing and answers with the same status.
    run.write_config(&format!("{CLIP}[capture]\n"));
    app.drain();
    app.send(&Request::ReloadConfig);
    let status = app.status();
    assert_eq!(
        (status.state, status.buffer_mode),
        (RecorderState::Off, BufferMode::Off)
    );
    app.send(&Request::SetBufferMode {
        mode: BufferMode::Auto,
    });
    let status = app.wait_status(Duration::from_secs(1), |s| s.watching);
    assert_eq!(
        (status.state, status.buffer_mode),
        (RecorderState::Off, BufferMode::Auto)
    );
    app.drain();
    app.send(&Request::SetBufferMode {
        mode: BufferMode::Auto,
    });
    let again = app.wait_status(Duration::from_secs(1), |_| true);
    assert_eq!(again, status);
    assert_eq!(
        run.count_lines("no change, the buffer follows the games already"),
        1
    );
}

/// WP-H1: a GPU of a vendor without a video encoder in fn8 (simulated with
/// `--test-vendor 0x8086`, Intel). The buffer does not start, the status shows one short
/// error, and fn8 runs on: it answers the app and stops on `Quit`.
#[test]
#[ignore = "GPU: a D3D11 device for about 3 s, no encoder"]
fn gpu_a_gpu_without_a_video_encoder_shows_the_error_and_fn8_runs_on() {
    const ERROR: &str = "No video encoder on this GPU";
    let mut run = Run::start("novendor", "", &["--test-vendor", "0x8086"]);
    run.wait_line(
        &format!("Cannot start the buffer: {ERROR}"),
        Duration::from_secs(20),
    );
    let mut app = App::connect(&run.pipe);
    let status = app.status();
    println!("{status:?}");
    assert_eq!(status.state, RecorderState::Error);
    let error = status.error.expect("an error text");
    assert!(error.starts_with(ERROR), "{error}");
    assert!(!error.contains('\n') && error.len() <= 120, "{error}");
    assert!(status.encoder.is_empty(), "{}", status.encoder);

    // fn8 runs on: it still answers after 2 s and stops on Quit.
    std::thread::sleep(Duration::from_secs(2));
    assert!(matches!(run.child.try_wait(), Ok(None)), "fn8 stopped");
    assert_eq!(app.status().state, RecorderState::Error);
    app.send(&Request::Quit);
    let (_, code) = wait_exit(&mut run.child, Duration::from_secs(10));
    println!("exit code {code:?}");
    assert!(code.is_some(), "fn8 did not stop on Quit");
}

#[test]
#[ignore = "GPU: NVENC for about 25 s, and headless Edge"]
fn gpu_a_lost_gpu_device_gets_a_new_device_and_keeps_the_one_restart() {
    let run = Run::start(
        "gpulost",
        "[clip]\nseconds = 4\n",
        &[
            "--test-fault",
            "gpu-lost@4",
            "--test-fault",
            "video-stall@13",
        ],
    );
    run.wait_line("Buffer on:", Duration::from_secs(20));
    let mut app = App::connect(&run.pipe);

    let fault = run.wait_line("Test fault: gpu-lost.", Duration::from_secs(10));
    let restarted = run.wait_line("GPU device lost", VIDEO_RESTART + Duration::from_secs(2));
    println!("GPU lost: new device after {:?}", restarted - fault);
    assert!(restarted - fault <= VIDEO_RESTART);

    // A stall after the lost device still gets its one restart.
    let fault = run.wait_line("Test fault: video-stall.", Duration::from_secs(15));
    let restarted = run.wait_nth_line(
        "fn8 restarted the buffer",
        2,
        VIDEO_RESTART + Duration::from_secs(2),
    );
    assert!(restarted - fault <= VIDEO_RESTART);
    assert_eq!(run.count_lines("Video stopped again"), 0);

    std::thread::sleep(Duration::from_secs(5));
    assert_eq!(app.status().state, RecorderState::Buffering);
    let (path, bytes) = app.save();
    check_clip(&path, bytes, 4);
}

/// Mono samples of the clip audio at 48 kHz (ffmpeg decodes to raw float).
fn decode_audio(path: &Path) -> Vec<f32> {
    let output = Command::new(ffmpeg_tool("ffmpeg.exe"))
        .args(["-v", "error", "-nostdin", "-i"])
        .arg(path)
        .args([
            "-map", "0:a:0", "-ac", "1", "-ar", "48000", "-f", "f32le", "-",
        ])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    output
        .stdout
        .as_chunks::<4>()
        .0
        .iter()
        .map(|bytes| f32::from_le_bytes(*bytes))
        .collect()
}

/// Silent stretches of the clip audio, as (start, length) in seconds. 10 ms windows; a
/// window is silent below an RMS of 0.01 (the test tone has 0.18).
fn silent_runs(samples: &[f32]) -> Vec<(f64, f64)> {
    const WINDOW: usize = 480;
    let mut runs = Vec::new();
    let mut start = None;
    for (index, window) in samples.chunks(WINDOW).enumerate() {
        let rms = (window.iter().map(|s| s * s).sum::<f32>() / window.len() as f32).sqrt();
        let at = index as f64 * 0.01;
        match (rms < 0.01, start) {
            (true, None) => start = Some(at),
            (false, Some(from)) => {
                runs.push((from, at - from));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(from) = start {
        runs.push((from, samples.len() as f64 / 48_000.0 - from));
    }
    runs
}

#[test]
#[ignore = "GPU: NVENC for about 16 s"]
fn gpu_an_audio_device_change_and_a_failed_stream_restart_the_audio_within_2_s() {
    let run = Run::start(
        "audio",
        "[clip]\nseconds = 12\n",
        &[
            "--test-fault",
            "audio-device-change@4",
            "--test-fault",
            "audio-stream-fail@8",
            "--save-after",
            "13",
        ],
    );
    run.wait_line("Buffer on:", Duration::from_secs(20));

    let fault = run.wait_line("Test fault: audio-device-change.", Duration::from_secs(10));
    let restarted = run.wait_line(
        "The default audio device changed. fn8 restarted the audio capture",
        AUDIO_RESTART + Duration::from_secs(1),
    );
    println!(
        "device change: audio restarted after {:?}",
        restarted - fault
    );
    assert!(restarted - fault <= AUDIO_RESTART);

    let fault = run.wait_line("Test fault: audio-stream-fail.", Duration::from_secs(10));
    let restarted = run.wait_line(
        "The audio capture stopped with an error. fn8 restarted the audio capture",
        AUDIO_RESTART + Duration::from_secs(1),
    );
    println!(
        "stream failure: audio restarted after {:?}",
        restarted - fault
    );
    assert!(restarted - fault <= AUDIO_RESTART);

    run.wait_line("Saved ", Duration::from_secs(15));
    let line = run
        .lines
        .lock()
        .unwrap()
        .iter()
        .find(|(_, l)| l.starts_with("Saved "))
        .map(|(_, l)| l.clone())
        .unwrap();
    let path = PathBuf::from(line["Saved ".len()..].split(" | ").next().unwrap());
    let samples = decode_audio(&path);
    let length = samples.len() as f64 / 48_000.0;
    let runs = silent_runs(&samples);
    println!("clip audio {length:.2} s, silent stretches (start, length): {runs:?}");
    // Both faults are inside the clip: two silent gaps between tone, each shorter than 2 s.
    let inner: Vec<_> = runs
        .iter()
        .filter(|(start, len)| *start > 0.5 && start + len < length - 0.5)
        .collect();
    assert_eq!(inner.len(), 2, "{runs:?}");
    for (_, gap) in &inner {
        assert!(*gap <= AUDIO_RESTART.as_secs_f64(), "{runs:?}");
    }
    // The tone runs after the second change until the end of the clip.
    let (last_start, last_len) = inner[1];
    assert!(length - (last_start + last_len) > 3.0, "{runs:?}");
}

/// WP-MD2: a drive with 400 MB free (`--test-free-mb 400`: under the 20 MB clip plus 500 MB).
/// The first check at the start of the buffer gives `Status.disk` `full`, and a save starts
/// nothing: one log line with the free bytes, and no file in the clip folder.
#[test]
#[ignore = "GPU: NVENC for about 8 s"]
fn gpu_a_full_disk_shows_in_the_status_and_a_save_writes_no_file() {
    let run = Run::start(
        "diskfull",
        "[clip]\nseconds = 5\n",
        &["--test-free-mb", "400"],
    );
    let mut app = App::connect(&run.pipe);
    run.wait_line("Buffer on:", Duration::from_secs(20));
    run.wait_line(
        "Disk full: 0.40 GB free on the drive of the clip folder",
        Duration::from_secs(5),
    );
    let status = app.status();
    assert_eq!(
        status.disk,
        fn8_types::ipc::DiskStatus {
            state: fn8_types::ipc::DiskState::Full,
            free_bytes: 400_000_000,
        }
    );

    // Frames in the ring, then a save.
    std::thread::sleep(Duration::from_secs(3));
    app.send(&Request::SaveNow);
    run.wait_nth_line("Disk full: 0.40 GB free", 2, Duration::from_secs(5));
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(run.count_lines("Saved "), 0);
    let clips = run._dir.path().join("clips");
    let files: Vec<_> = walk(&clips);
    assert!(files.is_empty(), "the save wrote {files:?}");
}

/// Each file under `dir` (none when `dir` does not exist).
fn walk(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            files.extend(walk(&path));
        } else {
            files.push(path);
        }
    }
    files
}

/// WP-A5: a reload that changes only `audio.microphone_device` restarts only the audio. The
/// audio source is the test tone (a fake device source: nothing opens a microphone). The
/// ring stays, so the next clip is longer than the time since the reload.
#[test]
#[ignore = "GPU: NVENC for about 12 s"]
fn gpu_a_new_microphone_device_restarts_only_the_audio_and_keeps_the_ring() {
    let run = Run::start("micdev", "[clip]\nseconds = 12\n", &[]);
    run.wait_line("Buffer on:", Duration::from_secs(20));
    let mut app = App::connect(&run.pipe);
    std::thread::sleep(Duration::from_secs(6));

    run.write_config(
        "[clip]\nseconds = 12\n\n[audio]\nmicrophone_device = \"{0.0.1.00000000}.{fn8-test-mic}\"\n",
    );
    app.drain();
    let reload = Instant::now();
    app.send(&Request::ReloadConfig);
    let restarted = run.wait_line("New audio settings.", AUDIO_RESTART);
    println!("audio restarted {:?} after the reload", restarted - reload);
    assert_eq!(
        run.count_lines("fn8 starts the buffer again"),
        0,
        "the reload started a new buffer"
    );

    std::thread::sleep(Duration::from_secs(1));
    let (path, bytes) = app.save();
    let since_reload = reload.elapsed().as_secs_f64();
    let length = clip_seconds(&path);
    println!("clip {length:.2} s, {bytes} bytes, {since_reload:.2} s after the reload");
    assert!(
        length > since_reload + 1.0,
        "the clip ({length:.2} s) is not longer than the time since the reload ({since_reload:.2} s): the ring was cleared"
    );
}

#[test]
#[ignore = "live: game watcher and save key hooks for about 3 s"]
fn live_a_second_copy_exits_with_code_2_within_1_s_and_the_first_runs_on() {
    let config = "[games]\nauto_arm = false\n";
    let pipe = unique_pipe("single");
    let first = Run::start_in(scratch(), &pipe, config, &[], false);
    first.wait_line("Waiting for a game", Duration::from_secs(20));

    let dir = scratch();
    let started = Instant::now();
    let second = Command::new(env!("CARGO_BIN_EXE_fn8"))
        .args([
            "--console",
            "--no-tray",
            "--mic",
            "off",
            "--no-sound",
            "--no-clipboard",
        ])
        .args(["--run-for", "10", "--pipe", &pipe])
        .arg("--out-dir")
        .arg(dir.path().join("clips"))
        .arg("--library-db")
        .arg(dir.path().join("library.db"))
        .env("APPDATA", dir.path())
        .stdin(Stdio::null())
        .output()
        .expect("the second fn8.exe starts");
    let took = started.elapsed();
    let stderr = String::from_utf8_lossy(&second.stderr);
    println!("second copy: {:?} after {took:?}: {stderr}", second.status);
    assert_eq!(second.status.code(), Some(2));
    assert!(took <= SECOND_COPY_EXIT, "the second copy took {took:?}");
    assert!(stderr.contains("fn8 already runs"), "{stderr}");

    let mut first = first;
    assert!(
        matches!(first.child.try_wait(), Ok(None)),
        "the first copy stopped"
    );
    let mut app = App::connect(&first.pipe);
    assert_eq!(app.status().state, RecorderState::Off);
}

/// Waits until `child` exits (at most `timeout`). Returns the time of the exit and its code.
fn wait_exit(child: &mut Child, timeout: Duration) -> (Instant, Option<i32>) {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return (Instant::now(), status.code());
        }
        assert!(
            Instant::now() < deadline,
            "fn8 did not exit within {timeout:?}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
#[ignore = "GPU: NVENC for about 10 s"]
fn gpu_quit_finishes_the_running_save_then_exits_within_2_s() {
    /// Acceptance limit (WP-UP1 2): the exit after the end of the running save.
    const EXIT_AFTER_SAVE: Duration = Duration::from_secs(2);

    let mut run = Run::start("quit", "[clip]\nseconds = 4\n", &[]);
    run.wait_line("Buffer on:", Duration::from_secs(20));
    let mut app = App::connect(&run.pipe);
    std::thread::sleep(Duration::from_secs(5));

    app.drain();
    app.send(&Request::SaveNow);
    app.wait_status(Duration::from_secs(5), |s| s.state == RecorderState::Saving);
    app.send(&Request::Quit);
    let quit_sent = Instant::now();

    let (exited, code) = wait_exit(&mut run.child, Duration::from_secs(20));
    let saved = run.wait_line("Saved ", Duration::from_secs(2));
    let took = exited.saturating_duration_since(saved);
    println!(
        "save ended {:?} after the Quit, exit {took:?} after the save, code {code:?}",
        saved.saturating_duration_since(quit_sent)
    );
    assert!(saved <= exited, "the save line came after the exit");
    assert!(
        took <= EXIT_AFTER_SAVE,
        "fn8 exited {took:?} after the save, limit {EXIT_AFTER_SAVE:?}"
    );
    assert_eq!(code, Some(0), "exit code after Quit");
    assert_eq!(run.count_lines("Save failed"), 0);

    let line = run
        .lines
        .lock()
        .unwrap()
        .iter()
        .find(|(_, line)| line.starts_with("Saved "))
        .map(|(_, line)| line.clone())
        .unwrap();
    let path = PathBuf::from(line["Saved ".len()..].split(" | ").next().unwrap());
    assert!(
        std::fs::metadata(&path).is_ok_and(|m| m.len() > 0),
        "the clip {path:?} of the running save is missing"
    );
}

#[test]
#[ignore = "live: game watcher and save key hooks for about 3 s"]
fn live_quit_without_a_save_exits_within_2_s() {
    /// Acceptance limit: the exit after `Quit` when no save runs.
    const EXIT_AFTER_QUIT: Duration = Duration::from_secs(2);

    let pipe = unique_pipe("quit-idle");
    let mut run = Run::start_in(scratch(), &pipe, "[games]\nauto_arm = false\n", &[], false);
    run.wait_line("Waiting for a game", Duration::from_secs(20));
    let mut app = App::connect(&run.pipe);
    app.send(&Request::Quit);
    let sent = Instant::now();
    let (exited, code) = wait_exit(&mut run.child, Duration::from_secs(10));
    let took = exited.saturating_duration_since(sent);
    println!("exit {took:?} after the Quit, code {code:?}");
    assert!(took <= EXIT_AFTER_QUIT, "fn8 took {took:?} to exit");
    assert_eq!(code, Some(0));
}
