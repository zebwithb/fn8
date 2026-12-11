//! End-to-end tests of the highlights in `fn8.exe` (WP-AC7, tests 7 and 8; WP-AC19, tests 16
//! and 24: Overwatch 2).
//!
//! Each test starts its own `fn8.exe` with `--synthetic --kill-feed` (the synthetic video
//! shows the kill feed of `fn8_capture::SyntheticMode::KillFeed`, and the buffer counts as the
//! game `VALORANT`) or `--synthetic --overwatch` (the 2 parts of
//! `fn8_capture::SyntheticMode::Overwatch`, the game `Overwatch`), drawn with `ClearView`
//! only. The region tap reads the parts from the GPU; nothing is injected. No tray, no sound,
//! no clipboard, the microphone off, a pipe name of its own, its own `APPDATA`, and its clips
//! in a temp folder under `scratch/wp-ac7`. The tests use NVENC: run them one at a time,
//! `scripts\low.cmd cargo test -p fn8 --test highlights -- --ignored --test-threads=1`.
#![cfg(windows)]

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crossbeam_channel::Receiver;
use fn8_capture::SyntheticSource;
use fn8_ipc::{Client, ClientSender};
use fn8_library::Library;
use fn8_types::highlight::{DetectionState, HighlightKind, HighlightLabel, LostReason};
use fn8_types::ipc::{Event, Request, Status};

/// Acceptance limit: each mark is within this time of the time of its row in the script.
const MARK_TOLERANCE: f64 = 0.6;

/// Output lines of one `fn8.exe` run, with the time they arrived.
type Lines = Arc<Mutex<Vec<(Instant, String)>>>;

/// One running `fn8.exe`. Dropping it ends the process and deletes its folder.
struct Run {
    child: Child,
    lines: Lines,
    pipe: String,
    dir: tempfile::TempDir,
}

fn scratch() -> tempfile::TempDir {
    // Absolute with no `..`: fn8 gives the paths of its clips in this form.
    let root =
        std::path::absolute(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scratch/wp-ac7"))
            .unwrap();
    std::fs::create_dir_all(&root).unwrap();
    tempfile::Builder::new()
        .prefix("run-")
        .tempdir_in(root)
        .unwrap()
}

fn unique_pipe(tag: &str) -> String {
    format!("fn8-ac7-test-{tag}-{}", std::process::id())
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
    /// Starts `fn8.exe --synthetic --kill-feed` with `config` as its `config.toml`.
    fn start(tag: &str, config: &str, run_for: u32, extra: &[&str]) -> Run {
        Run::start_game("--kill-feed", tag, config, run_for, extra)
    }

    /// Starts `fn8.exe --synthetic <game>` (`--kill-feed` or `--overwatch`) with `config` as
    /// its `config.toml`.
    fn start_game(game: &str, tag: &str, config: &str, run_for: u32, extra: &[&str]) -> Run {
        let dir = scratch();
        let appdata = dir.path().join("appdata");
        std::fs::create_dir_all(appdata.join("fn8")).unwrap();
        std::fs::write(appdata.join("fn8").join("config.toml"), config).unwrap();
        let pipe = unique_pipe(tag);
        let mut child = Command::new(env!("CARGO_BIN_EXE_fn8"))
            .args(["--synthetic", game, "--console", "--no-tray"])
            .args([
                "--mic",
                "off",
                "--no-sound",
                "--no-clipboard",
                "--normalize",
                "off",
            ])
            .args(["--run-for", &run_for.to_string(), "--pipe", &pipe])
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
            pipe,
            dir,
        }
    }

    /// Waits for a line that contains `needle`. Returns its arrival time.
    fn wait_line(&self, needle: &str, timeout: Duration) -> Instant {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some((at, _)) = self
                .lines
                .lock()
                .unwrap()
                .iter()
                .find(|(_, line)| line.contains(needle))
            {
                return *at;
            }
            assert!(
                Instant::now() < deadline,
                "no line with {needle:?} within {timeout:?}"
            );
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn line_with(&self, needle: &str) -> Option<String> {
        self.lines
            .lock()
            .unwrap()
            .iter()
            .find(|(_, line)| line.contains(needle))
            .map(|(_, line)| line.clone())
    }

    fn lines_with(&self, needle: &str) -> Vec<String> {
        self.lines
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, line)| line.contains(needle))
            .map(|(_, line)| line.clone())
            .collect()
    }

    /// Waits until the process ends (at most `timeout`) and returns its exit code.
    fn wait_exit(&mut self, timeout: Duration) -> Option<i32> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                // The last lines of the pipes.
                std::thread::sleep(Duration::from_millis(200));
                return status.code();
            }
            assert!(Instant::now() < deadline, "fn8 did not end in {timeout:?}");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn clips(&self) -> PathBuf {
        self.dir.path().join("clips")
    }

    fn library(&self) -> Library {
        Library::open(&self.dir.path().join("library.db"), &self.clips()).unwrap()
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

    /// Waits for an event that `want` accepts; other events go to `seen`.
    fn wait<T>(
        &self,
        timeout: Duration,
        seen: &mut Vec<Event>,
        mut want: impl FnMut(&Event) -> Option<T>,
    ) -> T {
        let deadline = Instant::now() + timeout;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            match self.events.recv_timeout(left) {
                Ok(event) => {
                    if let Some(found) = want(&event) {
                        return found;
                    }
                    seen.push(event);
                }
                Err(_) => panic!("no matching event within {timeout:?}; seen {seen:?}"),
            }
        }
    }
}

fn ffmpeg() -> PathBuf {
    let local = std::env::var_os("LOCALAPPDATA").expect("LOCALAPPDATA");
    Path::new(&local)
        .join("fn8-dev")
        .join("ffmpeg-8.1.3-lgpl-shared-20261130")
        .join("bin")
        .join("ffmpeg.exe")
}

/// The frame number of the first video frame of `clip`: the frame counter of the synthetic
/// video (16 white blocks at the bottom of the frame, bit 0 at the left), read from the
/// decoded frame scaled to 640x360 in gray.
fn first_frame_number(clip: &Path) -> u64 {
    let output = Command::new(ffmpeg())
        .args(["-v", "error", "-i"])
        .arg(clip)
        .args([
            "-frames:v",
            "1",
            "-vf",
            "scale=640:360",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "gray",
            "-",
        ])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let gray = output.stdout;
    assert_eq!(gray.len(), 640 * 360);
    let (block, y) = (640 / 32, 360 - 360 / 40);
    (0..16).fold(0u64, |number, bit| {
        let x = bit * block * 2 + block / 2;
        let on = gray[y * 640 + x] > 184;
        number | (u64::from(on) << bit)
    })
}

/// The time of the first frame of row `index` of the script in period `period`, in seconds
/// from the first frame of the source.
fn row_seconds(index: usize, period: u64) -> f64 {
    let frame =
        SyntheticSource::KILL_FEED_SCRIPT[index].0 + period * SyntheticSource::KILL_FEED_PERIOD;
    frame as f64 / f64::from(SyntheticSource::KILL_FEED_FPS)
}

/// WP-AC7, test 7: the kill feed of the synthetic video, 2 own kills 9 s apart. fn8 saves
/// the clip `KILL`, then the clip `2 KILLS` that replaces it: a file in `Highlights\` of the
/// clip folder, its row has the label `2 KILLS` and 2 marks within 0.6 s of the times of the
/// rows of the script, the first clip is gone, and `Event::HighlightSaved` names it. An F8
/// press during the automatic save starts at once on its own thread and gives its clip too.
#[test]
#[ignore = "GPU: NVENC and the region tap for about 30 s"]
fn gpu_two_kills_9_s_apart_give_kill_then_2_kills_that_replaces_it_and_f8_waits() {
    let config = "[highlights]\nenabled = true\nkill = true\n";
    let mut run = Run::start("kills", config, 50, &[]);
    run.wait_line("Buffer on:", Duration::from_secs(20));
    let mut app = App::connect(&run.pipe);
    let mut seen = Vec::new();
    app.send(&Request::GetStatus);
    let status = app.wait(Duration::from_secs(5), &mut seen, |e| match e {
        Event::Status(s) => Some(s.clone()),
        _ => None,
    });
    assert_eq!(
        status.highlights.state,
        DetectionState::Watching,
        "{status:?}"
    );
    assert_eq!(status.game.as_deref(), Some("VALORANT"));

    // The clip `KILL` of the first kill.
    let (first, first_bytes) = app.wait(Duration::from_secs(25), &mut seen, |e| match e {
        Event::HighlightSaved { path, bytes, .. } => Some((path.clone(), *bytes)),
        _ => None,
    });
    assert!(
        first.starts_with(run.clips().join("Highlights")),
        "{first:?}"
    );
    assert!(first_bytes > 0);

    // The plan of the second kill: F8 at once, while its automatic save runs.
    run.wait_line("Highlight clip 2 kills", Duration::from_secs(20));
    app.send(&Request::SaveNow);
    let (path, bytes, replaced) = app.wait(Duration::from_secs(20), &mut seen, |e| match e {
        Event::HighlightSaved {
            path,
            bytes,
            replaced,
            ..
        } => Some((path.clone(), *bytes, replaced.clone())),
        _ => None,
    });
    let (f8, f8_bytes) = match seen.iter().find_map(|e| match e {
        Event::ClipSaved { path, bytes } => Some((path.clone(), *bytes)),
        _ => None,
    }) {
        Some(found) => found,
        None => app.wait(Duration::from_secs(20), &mut seen, |e| match e {
            Event::ClipSaved { path, bytes } => Some((path.clone(), *bytes)),
            _ => None,
        }),
    };
    assert!(
        run.line_with("An automatic save runs: the F8 save starts when it ends")
            .is_none(),
        "F8 must start at once rather than waiting behind an automatic save"
    );
    assert!(f8_bytes > 0 && f8.exists() && !f8.starts_with(run.clips().join("Highlights")));
    // No `saving` status and no `ClipSaved` for an automatic save.
    let clip_saved = seen
        .iter()
        .filter(|e| matches!(e, Event::ClipSaved { .. }))
        .count();
    assert!(clip_saved <= 1, "{seen:?}");

    assert_eq!(replaced, vec![first.clone()]);
    assert!(!first.exists(), "the clip KILL is replaced");
    assert!(path.exists() && bytes == std::fs::metadata(&path).unwrap().len());
    app.send(&Request::Quit);
    assert_eq!(run.wait_exit(Duration::from_secs(20)), Some(0));

    let library = run.library();
    let row = library.highlights(&path).unwrap().unwrap();
    assert!(row.listed);
    assert_eq!(row.label, Some(HighlightLabel::Kills { count: 2 }));
    assert_eq!(row.marks.len(), 2, "{row:?}");
    assert!(library.highlights(&first).unwrap().is_none());
    // The marks against the script: the frame counter of the first frame of the file.
    let first_frame = first_frame_number(&path);
    let start = first_frame as f64 / f64::from(SyntheticSource::KILL_FEED_FPS);
    let kills: Vec<usize> = SyntheticSource::KILL_FEED_SCRIPT
        .iter()
        .enumerate()
        .filter(|(_, row)| row.3 == Some(HighlightKind::Kill))
        .map(|(i, _)| i)
        .collect();
    for (mark, &index) in row.marks.iter().zip(&kills) {
        let want = row_seconds(index, 0) - start;
        let got = f64::from(mark.at_ms) / 1000.0;
        println!("mark {:?} at {got:.3} s, the row at {want:.3} s", mark.kind);
        assert_eq!(mark.kind, HighlightKind::Kill);
        assert!(
            (got - want).abs() <= MARK_TOLERANCE,
            "mark at {got:.3} s, row at {want:.3} s"
        );
    }
    for line in run.lines_with("Highlight") {
        println!("log: {line}");
    }
}

/// WP-AC7, test 7, with the shape of WP-AC21: a synthetic video of a shape that Valorant has
/// no place for (2560x1080, 21:9) gives the state `lost` with the reason `picture_shape`, and
/// no clip, also when its kill feed shows 2 own kills.
#[test]
#[ignore = "GPU: NVENC for about 25 s"]
fn gpu_a_21_by_9_picture_gives_lost_picture_shape_and_no_clip() {
    let config = "[highlights]\nenabled = true\nkill = true\ndeath = true\n";
    let mut run = Run::start("shape", config, 25, &["--synthetic-size", "2560x1080"]);
    run.wait_line("Buffer on:", Duration::from_secs(20));
    let app = App::connect(&run.pipe);
    let mut seen = Vec::new();
    let status: Status = app.wait(Duration::from_secs(10), &mut seen, |e| match e {
        Event::Status(s) if s.highlights.state == DetectionState::Lost => Some(s.clone()),
        _ => None,
    });
    let lost = status.highlights.lost.clone().unwrap();
    assert_eq!(lost.reason, LostReason::PictureShape);
    assert_eq!(lost.game, "VALORANT");
    assert_eq!(run.wait_exit(Duration::from_secs(40)), Some(0));
    while let Ok(event) = app.events.try_recv() {
        seen.push(event);
    }
    assert!(
        !seen
            .iter()
            .any(|e| matches!(e, Event::HighlightSaved { .. })),
        "{seen:?}"
    );
    assert!(!run.clips().join("Highlights").exists());
    assert!(
        run.line_with("the frames are 2560x1080 (2.370), not 16:9, 4:3 or 16:10")
            .is_some()
    );
    assert!(run.line_with("Highlight:").is_none(), "no detector work");
    assert!(run.line_with("Highlights: picture").is_none(), "no place");
}

/// WP-AC21: the synthetic kill feed of Valorant at 1440x1080 (4:3), read at the place `fill`
/// (614x378 at (825, 75)), gives the highlights of 1920x1080: the clip `KILL`, then the clip
/// `2 KILLS` that replaces it, with 2 marks within 0.6 s of the rows of the script, 2 own kills
/// and 1 own death in the log, the log line of the place and its 2 strips, and no lost
/// detection (the strips of the synthetic video are not black). The synthetic video draws its
/// kill feed at the fractions of a 16:9 frame (460x378 at (979, 75)), inside the place: the
/// CPU twin `highlights::tests::the_synthetic_video_at_4_by_3_gives_the_rows_of_the_script_at_the_place_fill`
/// finds the rows of the script in the same pictures.
#[test]
#[ignore = "GPU: NVENC and the region tap for about 30 s"]
fn gpu_a_4_by_3_picture_gives_the_highlights_of_16_by_9_at_the_place_fill() {
    let config = "[highlights]\nenabled = true\nkill = true\n";
    let mut run = Run::start("fill", config, 30, &["--synthetic-size", "1440x1080"]);
    run.wait_line("Buffer on:", Duration::from_secs(20));
    let mut app = App::connect(&run.pipe);
    let mut seen = Vec::new();
    app.send(&Request::GetStatus);
    let status = app.wait(Duration::from_secs(5), &mut seen, |e| match e {
        Event::Status(s) => Some(s.clone()),
        _ => None,
    });
    assert_eq!(
        status.highlights.state,
        DetectionState::Watching,
        "{status:?}"
    );
    let first = app.wait(Duration::from_secs(25), &mut seen, |e| match e {
        Event::HighlightSaved { path, .. } => Some(path.clone()),
        _ => None,
    });
    let (path, replaced) = app.wait(Duration::from_secs(20), &mut seen, |e| match e {
        Event::HighlightSaved { path, replaced, .. } => Some((path.clone(), replaced.clone())),
        _ => None,
    });
    assert_eq!(replaced, vec![first.clone()]);
    assert_eq!(run.wait_exit(Duration::from_secs(40)), Some(0));
    while let Ok(event) = app.events.try_recv() {
        seen.push(event);
    }
    for line in run.lines_with("Highlight") {
        println!("log: {line}");
    }
    assert!(
        run.line_with(
            "Highlights: picture 1440x1080 (1.333), place fill (measured, proxy): fn8 reads 1 part, 2 times each second: 614x378 at (825, 75). The bar test above and below reads 2 strips: 1440x8 at (0, 63), 1440x8 at (0, 1008)."
        )
        .is_some()
    );
    assert_eq!(run.lines_with("Highlight: Kill").len(), 2);
    assert_eq!(run.lines_with("Highlight: Death").len(), 1);
    assert!(run.line_with("(black_bars)").is_none());
    assert!(run.line_with("(picture_shape)").is_none());

    let library = run.library();
    let row = library.highlights(&path).unwrap().unwrap();
    assert_eq!(row.label, Some(HighlightLabel::Kills { count: 2 }));
    assert_eq!(row.marks.len(), 2, "{row:?}");
    let start = first_frame_number(&path) as f64 / f64::from(SyntheticSource::KILL_FEED_FPS);
    let kills: Vec<usize> = SyntheticSource::KILL_FEED_SCRIPT
        .iter()
        .enumerate()
        .filter(|(_, row)| row.3 == Some(HighlightKind::Kill))
        .map(|(i, _)| i)
        .collect();
    for (mark, &index) in row.marks.iter().zip(&kills) {
        let want = row_seconds(index, 0) - start;
        let got = f64::from(mark.at_ms) / 1000.0;
        println!("mark {:?} at {got:.3} s, the row at {want:.3} s", mark.kind);
        assert_eq!(mark.kind, HighlightKind::Kill);
        assert!(
            (got - want).abs() <= MARK_TOLERANCE,
            "mark at {got:.3} s, row at {want:.3} s"
        );
    }
}

/// The time of the first frame of sign `index` of the script of Overwatch 2, in seconds from
/// the first frame of the source.
fn sign_seconds(index: usize) -> f64 {
    SyntheticSource::OVERWATCH_SCRIPT[index].0 as f64 / f64::from(SyntheticSource::KILL_FEED_FPS)
}

/// WP-AC19, test 16: the 2 parts of Overwatch 2 of the synthetic video with the default
/// switches (`Multi-kill` on). fn8 saves 1 clip `3 KILLS` with 3 marks within 0.6 s of the
/// line of level 2 (2 kills) and of level 3 (1 kill), and no clip for the line in the view.
/// The log has the line of the parts, the lines of the highlights with a `Death` (its switch
/// is off: no clip), 1 line of a sign that the rule stopped, and the totals.
#[test]
#[ignore = "GPU: NVENC and the region tap for about 26 s"]
fn gpu_overwatch_a_multi_kill_line_gives_1_clip_3_kills_and_the_view_none() {
    let config = "[highlights]\nenabled = true\n";
    let mut run = Run::start_game("--overwatch", "overwatch", config, 26, &[]);
    run.wait_line("Buffer on:", Duration::from_secs(20));
    let mut app = App::connect(&run.pipe);
    let mut seen = Vec::new();
    app.send(&Request::GetStatus);
    let status = app.wait(Duration::from_secs(5), &mut seen, |e| match e {
        Event::Status(s) => Some(s.clone()),
        _ => None,
    });
    assert_eq!(
        status.highlights.state,
        DetectionState::Watching,
        "{status:?}"
    );
    assert_eq!(status.game.as_deref(), Some("Overwatch"));
    let path = app.wait(Duration::from_secs(30), &mut seen, |e| match e {
        Event::HighlightSaved { path, .. } => Some(path.clone()),
        _ => None,
    });
    assert_eq!(run.wait_exit(Duration::from_secs(40)), Some(0));
    while let Ok(event) = app.events.try_recv() {
        seen.push(event);
    }
    for line in run.lines_with("Highlight") {
        println!("log: {line}");
    }
    let saved = seen
        .iter()
        .filter(|e| matches!(e, Event::HighlightSaved { .. }))
        .count();
    assert_eq!(saved, 0, "1 clip only: {seen:?}");
    assert!(
        run.line_with(
            "Highlights: picture 1920x1080 (1.778), place 16:9 (measured): fn8 reads 2 parts, 4 times each second: 422x198 at (749, 729), 540x49 at (1267, 108)."
        )
        .is_some()
    );
    assert_eq!(run.lines_with("Highlight: Kill").len(), 3);
    assert_eq!(run.lines_with("Highlight: Death").len(), 1);
    let stopped = run.lines_with("the rule stopped a sign");
    assert_eq!(stopped.len(), 1, "{stopped:?}");
    assert!(stopped[0].contains("M in a view: level 2"), "{stopped:?}");
    assert!(run.line_with("Highlights: detector totals:").is_some());

    let library = run.library();
    let row = library.highlights(&path).unwrap().unwrap();
    assert_eq!(row.label, Some(HighlightLabel::Kills { count: 3 }));
    assert_eq!(row.marks.len(), 3, "{row:?}");
    let start = first_frame_number(&path) as f64 / f64::from(SyntheticSource::KILL_FEED_FPS);
    // The script: level 2 from sign 0, level 3 from sign 1.
    for (mark, want) in row
        .marks
        .iter()
        .zip([sign_seconds(0), sign_seconds(0), sign_seconds(1)])
    {
        let got = f64::from(mark.at_ms) / 1000.0;
        let want = want - start;
        println!(
            "mark {:?} at {got:.3} s, the line at {want:.3} s",
            mark.kind
        );
        assert_eq!(mark.kind, HighlightKind::Kill);
        assert!(
            (got - want).abs() <= MARK_TOLERANCE,
            "mark at {got:.3} s, line at {want:.3} s"
        );
    }
}

/// The numbers of one proxy run.
#[derive(Debug)]
struct Proxy {
    /// CPU time after the setup, as a share of all cores over the run.
    cpu: f64,
    ticks_missed: u64,
    /// The largest working set of the status lines and the stop line, in MB.
    ram_mb: f64,
    encode_mean_ms: f64,
    saves: usize,
}

/// The number after `key` in `line`, up to the next space or comma.
fn number_after(line: &str, key: &str) -> f64 {
    let rest = &line[line.find(key).unwrap_or_else(|| panic!("{key} in {line}")) + key.len()..];
    rest.trim_start()
        .split([' ', ','])
        .next()
        .unwrap()
        .parse()
        .unwrap_or_else(|_| panic!("a number after {key} in {line}"))
}

/// One run of 60 s of the synthetic video of `game` (`--kill-feed` or `--overwatch`) at
/// 2560x1440, 60 frames each second.
fn proxy_run(game: &str, tag: &str, highlights: bool) -> Proxy {
    const SECONDS: u32 = 60;
    let config = format!("[highlights]\nenabled = {highlights}\nkill = true\n");
    let mut run = Run::start_game(
        game,
        tag,
        &config,
        SECONDS,
        &["--synthetic-size", "2560x1440", "--no-ipc"],
    );
    assert_eq!(run.wait_exit(Duration::from_secs(70)), Some(0));
    let cpu_line = run
        .lines_with("CPU time")
        .into_iter()
        .find(|line| line.starts_with("CPU time"))
        .unwrap();
    let after_setup = number_after(&cpu_line, "of which");
    let cores = std::thread::available_parallelism().unwrap().get() as f64;
    let stop = run.line_with("Stopped. Captured").unwrap();
    let mut ram_mb = number_after(&stop, "RAM at the stop");
    for line in run.lines_with("| RAM ") {
        ram_mb = ram_mb.max(number_after(&line, "| RAM"));
    }
    Proxy {
        cpu: after_setup / (f64::from(SECONDS) * cores),
        ticks_missed: number_after(&stop, "ticks missed") as u64,
        ram_mb,
        encode_mean_ms: number_after(&stop, "encode mean"),
        saves: run.lines_with("Highlight saved:").len(),
    }
}

/// The proxy runs of `game` in the order off, on, off, on, and their limits on the mean of
/// the 2 runs of each side: the CPU of the recorder at most 0.3% of all cores higher,
/// `ticks_missed` at most 2 higher, the working set at most 16 MB higher, and `min_saves` or
/// more automatic saves in each run with the highlights on.
fn proxy_pairs(game: &str, min_saves: usize) {
    let mut off = Vec::new();
    let mut on = Vec::new();
    for pair in 0..2 {
        off.push(proxy_run(game, &format!("proxy-off-{pair}"), false));
        on.push(proxy_run(game, &format!("proxy-on-{pair}"), true));
    }
    for (i, run) in off.iter().enumerate() {
        println!("PROXY {game} highlights off, run {i}: {run:?}");
    }
    for (i, run) in on.iter().enumerate() {
        println!("PROXY {game} highlights on, run {i}:  {run:?}");
    }
    let mean = |runs: &[Proxy], value: fn(&Proxy) -> f64| {
        runs.iter().map(value).sum::<f64>() / runs.len() as f64
    };
    let cpu_points = (mean(&on, |r| r.cpu) - mean(&off, |r| r.cpu)) * 100.0;
    let ticks = mean(&on, |r| r.ticks_missed as f64) - mean(&off, |r| r.ticks_missed as f64);
    let ram = mean(&on, |r| r.ram_mb) - mean(&off, |r| r.ram_mb);
    println!(
        "PROXY {game} difference of the means: CPU {cpu_points:+.3} points of all cores (limit 0.3), ticks missed {ticks:+.1} (limit 2), working set {ram:+.1} MB (limit 16), encode mean {:.3} ms off, {:.3} ms on, automatic saves {:.1}",
        mean(&off, |r| r.encode_mean_ms),
        mean(&on, |r| r.encode_mean_ms),
        mean(&on, |r| r.saves as f64)
    );
    assert!(off.iter().all(|r| r.saves == 0));
    assert!(
        on.iter().all(|r| r.saves >= min_saves),
        "the highlights saved too few clips: {on:?}"
    );
    assert!(cpu_points <= 0.3, "CPU {cpu_points:+.3} points");
    assert!(ticks <= 2.0, "ticks missed {ticks:+.1}");
    assert!(ram <= 16.0, "working set {ram:+.1} MB");
}

/// WP-AC7, test 8 (proxies, part 8.4): the synthetic kill feed at 2560x1440, 60 frames each
/// second, runs of 60 s with the highlights off and on (an automatic save about each 12 s),
/// in the order off, on, off, on. The limits of [`proxy_pairs`]. The CPU time of one run of the
/// recorder varies by about 2 s on this PC with no change (0.2% of 16 cores, measured at
/// WP-AC7), so a single pair can pass or fail by chance: the mean of 2 pairs has less of that
/// noise. These are proxies: no game, no screen capture.
#[test]
#[ignore = "GPU: NVENC for 4 runs of about 62 s"]
fn gpu_proxy_the_highlights_cost_little_cpu_no_ticks_and_little_memory() {
    proxy_pairs("--kill-feed", 3);
}

/// WP-AC19, test 24: the same proxy for the 2 parts of Overwatch 2 (2 rectangles, 4 samples
/// each second; a multi-kill line each 24 s), with the limits of the test of Valorant and 2
/// automatic saves or more in each run with the highlights on.
#[test]
#[ignore = "GPU: NVENC for 4 runs of about 62 s"]
fn gpu_proxy_overwatch_the_highlights_cost_little_cpu_no_ticks_and_little_memory() {
    proxy_pairs("--overwatch", 2);
}
