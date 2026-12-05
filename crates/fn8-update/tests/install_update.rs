//! End-to-end tests of `fn8-update.exe` (WP-UP1 acceptance 3 and 4) in temp folders under
//! `scratch/wp-up1`: the install root, the update folder, the shortcut folders, the log
//! folder and `APPDATA` are all test folders (`FN8_INSTALL_ROOT`, `FN8_UPDATES_DIR`,
//! `FN8_SHORTCUT_DIRS`, `FN8_LOG_DIR`), and each recorder uses a pipe of its own. The real
//! install folder, update folder, shortcuts and the owner's running fn8 are never touched.
//!
//! "Publish" here is `fn8-update --pack` on a staged folder, the step of
//! `scripts/publish.ps1` after its release build.
//!
//! The `gpu_` tests run the real `fn8.exe --synthetic` (NVENC). Build it first, then run
//! `cargo build -p fn8 && cargo test -p fn8-update -- --ignored --test-threads=1`.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use fn8_ipc::Client;
use fn8_types::ipc::{Event, Request};
use fn8_update::VersionInfo;
use fn8_update::layout::Layout;
use fn8_update::process::wait_until_none_in;
use fn8_update::shortcut::{read_target, write_shortcut};

/// Acceptance limit: from the start of a new recorder that does not answer to the end of
/// the rollback.
const ROLLBACK_LIMIT: Duration = Duration::from_secs(15);

const UPDATER: &str = env!("CARGO_BIN_EXE_fn8-update");

/// The test folders of one test.
struct Env {
    dir: tempfile::TempDir,
    pipe: String,
}

impl Env {
    fn new(tag: &str) -> Env {
        let root =
            std::path::absolute(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scratch/wp-up1"))
                .unwrap();
        std::fs::create_dir_all(&root).unwrap();
        let dir = tempfile::Builder::new()
            .prefix(&format!("{tag}-"))
            .tempdir_in(root)
            .unwrap();
        for sub in [
            "root",
            "updates",
            "desktop",
            "start",
            "logs",
            "appdata/fn8",
            "clips",
        ] {
            std::fs::create_dir_all(dir.path().join(sub)).unwrap();
        }
        let pipe = format!("fn8-up1-test-{tag}-{}", std::process::id());
        Env { dir, pipe }
    }

    fn path(&self, sub: &str) -> PathBuf {
        self.dir.path().join(sub)
    }

    fn layout(&self) -> Layout {
        Layout::new(self.path("root"))
    }

    fn shortcut_dirs(&self) -> [PathBuf; 2] {
        [self.path("desktop"), self.path("start")]
    }

    /// `fn8-update` with the test folders.
    fn updater(&self) -> Command {
        let mut command = Command::new(UPDATER);
        command
            .arg("--console")
            .env("FN8_INSTALL_ROOT", self.path("root"))
            .env("FN8_UPDATES_DIR", self.path("updates"))
            .env("FN8_LOG_DIR", self.path("logs"))
            .env(
                "FN8_SHORTCUT_DIRS",
                std::env::join_paths(self.shortcut_dirs()).unwrap(),
            )
            .env("APPDATA", self.path("appdata"))
            .stdin(Stdio::null());
        command
    }

    /// Stages a package `version` with `recorder` as its `fn8.exe` and publishes it with
    /// `fn8-update --pack`. The app is a stand-in that exits at once (a copy of the
    /// updater, which refuses the flag `--updated`): no window opens.
    fn publish(&self, version: &str, recorder: &Path) -> PathBuf {
        let package = self.path("updates").join(format!("{version}+abc1234"));
        std::fs::create_dir_all(package.join("bin")).unwrap();
        std::fs::copy(recorder, package.join("fn8.exe")).unwrap();
        std::fs::copy(UPDATER, package.join("fn8-ui.exe")).unwrap();
        std::fs::copy(UPDATER, package.join("fn8-update.exe")).unwrap();
        std::fs::write(package.join("bin").join("marker.txt"), version).unwrap();
        let notes = self.path(&format!("notes-{version}.txt"));
        std::fs::write(&notes, format!("Merge WP-T{version}: a change\n")).unwrap();
        let output = self
            .updater()
            .arg("--pack")
            .arg(&package)
            .args(["--version", version, "--sha", "abc1234", "--notes-file"])
            .arg(&notes)
            .output()
            .unwrap();
        assert!(output.status.success(), "pack: {}", text(&output));
        package
    }

    fn install(&self, package: &Path) {
        let output = self
            .updater()
            .arg("--install")
            .arg(package)
            .output()
            .unwrap();
        assert!(output.status.success(), "install: {}", text(&output));
    }

    /// The flags of a synthetic test recorder on the test pipe.
    fn recorder_args(&self, run_for: &str) -> Vec<String> {
        let mut args: Vec<String> = [
            "--console",
            "--synthetic",
            "--no-tray",
            "--no-sound",
            "--no-clipboard",
            "--mic",
            "off",
            "--normalize",
            "off",
            "--seconds",
            "5",
            "--run-for",
            run_for,
            "--pipe",
        ]
        .map(String::from)
        .to_vec();
        args.push(self.pipe.clone());
        args.push("--out-dir".into());
        args.push(self.path("clips").display().to_string());
        args.push("--library-db".into());
        args.push(self.path("library.db").display().to_string());
        args
    }

    /// Starts the installed recorder as the app would, and waits until it answers.
    fn start_installed_recorder(&self) -> Child {
        let mut child = Command::new(self.layout().app().join("fn8.exe"))
            .args(self.recorder_args("60"))
            .env("APPDATA", self.path("appdata"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        assert!(
            answers(&self.pipe, Duration::from_secs(20)),
            "the installed recorder does not answer"
        );
        assert!(child.try_wait().unwrap().is_none());
        child
    }

    /// Ends the test recorder on the pipe with `Quit` and waits until no program of the
    /// install root runs.
    fn quit_recorder(&self) {
        if let Ok(client) = Client::connect_to(&self.pipe, Duration::from_secs(1)) {
            let (mut sender, _) = client.split();
            let _ = sender.send(&Request::Quit);
        }
        let left = wait_until_none_in(&self.path("root"), Instant::now() + Duration::from_secs(25))
            .unwrap();
        assert_eq!(left, [], "programs of the test install still run");
    }
}

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// True if the recorder on `pipe` answers `GetStatus` within `limit`.
fn answers(pipe: &str, limit: Duration) -> bool {
    let deadline = Instant::now() + limit;
    while Instant::now() < deadline {
        if let Ok(client) = Client::connect_to(pipe, Duration::from_millis(500)) {
            let (mut sender, mut receiver) = client.split();
            if sender.send(&Request::GetStatus).is_ok()
                && let Ok(Some(Event::Status(_))) = receiver.recv()
            {
                return true;
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}

/// `target/debug/fn8.exe`, next to the updater.
fn built_recorder() -> PathBuf {
    let exe = Path::new(UPDATER).with_file_name("fn8.exe");
    assert!(
        exe.is_file(),
        "{} is missing: run `cargo build -p fn8` first",
        exe.display()
    );
    exe
}

/// Runs `fn8-update --update` and collects its log lines with their arrival times.
fn run_update(
    env: &Env,
    package: &Path,
    recorder_args: &[String],
) -> (Option<i32>, Vec<(Instant, String)>) {
    let mut command = env.updater();
    command
        .arg("--update")
        .arg(package)
        .args(["--pipe", &env.pipe]);
    for arg in recorder_args {
        command.arg("--recorder-arg").arg(arg);
    }
    let mut child = command
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let lines = Arc::new(Mutex::new(Vec::new()));
    // The started recorder inherits the pipe handle, so the stream ends only when it ends:
    // the reader thread is not joined.
    {
        let lines = Arc::clone(&lines);
        let stderr = child.stderr.take().unwrap();
        std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines() {
                let Ok(line) = line else { break };
                println!("fn8-update> {line}");
                lines.lock().unwrap().push((Instant::now(), line));
            }
        });
    }
    let deadline = Instant::now() + Duration::from_secs(60);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        assert!(
            Instant::now() < deadline,
            "fn8-update did not end within 60 s"
        );
        std::thread::sleep(Duration::from_millis(20));
    };
    let exited = Instant::now();
    // The last lines were written before the exit: give the reader a moment.
    std::thread::sleep(Duration::from_millis(300));
    let mut lines = lines.lock().unwrap().clone();
    lines.push((exited, "<exit>".into()));
    (status.code(), lines)
}

fn line_time(lines: &[(Instant, String)], needle: &str) -> Instant {
    lines
        .iter()
        .find(|(_, line)| line.contains(needle))
        .unwrap_or_else(|| panic!("no log line with {needle:?}"))
        .0
}

fn installed(env: &Env) -> VersionInfo {
    env.layout().installed().expect("app\\version.json")
}

#[test]
fn first_install_makes_one_fn8_shortcut_and_removes_only_the_test_build_shortcuts() {
    let env = Env::new("shortcut");
    // Old shortcuts: two into the old test build, two others that must stay.
    let test_build = env.path("repo/scratch/fn8-test");
    let next_build = env.path("repo/scratch/fn8-test-next");
    let other = env.path("other");
    for dir in [&test_build, &next_build, &other] {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::copy(UPDATER, dir.join("fn8.exe")).unwrap();
        std::fs::copy(UPDATER, dir.join("fn8-ui.exe")).unwrap();
    }
    for links in env.shortcut_dirs() {
        write_shortcut(
            &links.join("fn8.lnk"),
            &test_build.join("fn8.exe"),
            &test_build,
        )
        .unwrap();
        write_shortcut(
            &links.join("fn8 Library.lnk"),
            &test_build.join("fn8-ui.exe"),
            &test_build,
        )
        .unwrap();
        write_shortcut(
            &links.join("Next.lnk"),
            &next_build.join("fn8.exe"),
            &next_build,
        )
        .unwrap();
        write_shortcut(&links.join("Other.lnk"), &other.join("fn8-ui.exe"), &other).unwrap();
    }

    let package = env.publish("0.1.1", Path::new(UPDATER));
    env.install(&package);

    assert_eq!(installed(&env).version, "0.1.1");
    assert!(env.layout().app().join("bin").join("marker.txt").is_file());
    let app_exe = env.layout().app().join("fn8-ui.exe");
    for links in env.shortcut_dirs() {
        let mut names: Vec<String> = std::fs::read_dir(&links)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(
            names,
            ["Next.lnk", "Other.lnk", "fn8.lnk"],
            "{}",
            links.display()
        );
        assert_eq!(read_target(&links.join("fn8.lnk")).unwrap(), app_exe);
        assert_eq!(
            read_target(&links.join("Next.lnk")).unwrap(),
            next_build.join("fn8.exe")
        );
        assert_eq!(
            read_target(&links.join("Other.lnk")).unwrap(),
            other.join("fn8-ui.exe")
        );
    }
}

#[test]
fn a_new_recorder_that_ends_at_once_is_rolled_back_and_a_broken_package_changes_nothing() {
    let env = Env::new("crash");
    // Stand-in recorders: copies of the updater, which end at once on the recorder flags.
    let a = env.publish("0.1.1", Path::new(UPDATER));
    env.install(&a);
    let b = env.publish("0.1.2", Path::new(UPDATER));

    // A package with a changed file is refused: version A stays.
    std::fs::write(b.join("bin").join("marker.txt"), "0.1.9").unwrap();
    let (code, _) = run_update(&env, &b, &env.recorder_args("5"));
    assert_eq!(code, Some(1));
    assert_eq!(installed(&env).version, "0.1.1");
    std::fs::write(b.join("bin").join("marker.txt"), "0.1.2").unwrap();

    let (code, lines) = run_update(&env, &b, &env.recorder_args("5"));
    assert_eq!(code, Some(3), "exit code of a rollback");
    let took = line_time(&lines, "<exit>") - line_time(&lines, "starting the new recorder");
    println!("rollback {took:?} after the start of the new recorder");
    assert!(took <= ROLLBACK_LIMIT, "rollback took {took:?}");
    assert_eq!(installed(&env).version, "0.1.1");
    assert_eq!(
        std::fs::read_to_string(env.layout().app().join("bin").join("marker.txt")).unwrap(),
        "0.1.1"
    );
    assert!(!env.layout().app_old().exists());
    env.quit_recorder();
}

#[test]
#[ignore = "GPU: NVENC of two synthetic recorders for about 10 s"]
fn gpu_update_from_a_to_b_replaces_the_files_and_the_new_recorder_answers() {
    let env = Env::new("update");
    let recorder = built_recorder();
    let a = env.publish("0.1.1", &recorder);
    env.install(&a);
    let b = env.publish("0.1.2", &recorder);
    let mut old = env.start_installed_recorder();

    let started = Instant::now();
    let (code, lines) = run_update(&env, &b, &env.recorder_args("60"));
    println!("update took {:?}", started.elapsed());
    assert_eq!(code, Some(0), "exit code of an update");
    // A ended by itself after Quit (the updater never ends a process by force).
    assert!(old.wait().unwrap().success(), "recorder A after Quit");
    let info = installed(&env);
    assert_eq!(
        (info.version.as_str(), info.sha.as_str()),
        ("0.1.2", "abc1234")
    );
    assert_eq!(
        std::fs::read_to_string(env.layout().app().join("bin").join("marker.txt")).unwrap(),
        "0.1.2"
    );
    assert!(!env.layout().app_old().exists(), "app.old is not deleted");
    assert!(!env.layout().app_new().exists());
    assert!(
        lines
            .iter()
            .any(|(_, l)| l.contains("quit request to the recorder: Sent"))
    );
    assert!(
        answers(&env.pipe, Duration::from_secs(2)),
        "the new recorder does not answer"
    );
    env.quit_recorder();
}

#[test]
#[ignore = "GPU: NVENC of two synthetic recorders for about 25 s"]
fn gpu_a_new_recorder_that_never_answers_is_rolled_back_within_15_s() {
    let env = Env::new("rollback");
    let recorder = built_recorder();
    let a = env.publish("0.1.1", &recorder);
    env.install(&a);
    let b = env.publish("0.1.2", &recorder);
    let mut old = env.start_installed_recorder();

    // B runs, but without its pipe: it never answers GetStatus. It ends by itself after 20 s.
    let mut args = env.recorder_args("20");
    args.push("--no-ipc".into());
    let (code, lines) = run_update(&env, &b, &args);
    assert_eq!(code, Some(3), "exit code of a rollback");
    assert!(old.wait().unwrap().success(), "recorder A after Quit");
    let took = line_time(&lines, "<exit>") - line_time(&lines, "starting the new recorder");
    println!("rollback {took:?} after the start of the new recorder");
    assert!(
        took <= ROLLBACK_LIMIT,
        "rollback took {took:?}, limit {ROLLBACK_LIMIT:?}"
    );
    let info = installed(&env);
    assert_eq!(info.version, "0.1.1");
    assert_eq!(
        std::fs::read_to_string(env.layout().app().join("bin").join("marker.txt")).unwrap(),
        "0.1.1"
    );
    assert!(!env.layout().app_old().exists());
    // The updater ended no process: B still runs from app.failed until its --run-for.
    let left =
        wait_until_none_in(&env.path("root"), Instant::now() + Duration::from_secs(30)).unwrap();
    assert_eq!(left, [], "B did not end after its --run-for");
}
