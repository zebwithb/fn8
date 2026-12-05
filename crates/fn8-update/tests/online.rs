//! End-to-end tests of the online channel (WP-UP3 acceptance 2, 3 and 4) against a fake
//! GitHub release on 127.0.0.1 (see `common`). GitHub is never contacted.
//!
//! The `gpu_` test runs the real `fn8.exe --synthetic` (NVENC). Build it first, then run
//! `cargo build -p fn8 && cargo test -p fn8-update -- --ignored --test-threads=1`.

mod common;

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use common::{Env, FakeRelease, UPDATER, answers, built_recorder, text, wait_limited};
use fn8_update::Manifest;
use fn8_update::shortcut::read_target;
use fn8_update::update::{CheckResult, DownloadLine};

const SETUP: &str = env!("CARGO_BIN_EXE_fn8-setup");

/// Version A and version B differ in exactly 2 files: `bin/marker.txt` (the version) and
/// `bin/data.txt`. `bin/same.txt` and the programs are the same.
fn publish_a_and_b(env: &Env, recorder: &Path) -> (PathBuf, PathBuf) {
    let a = env.publish_with(
        "0.1.1",
        recorder,
        &[
            ("bin/data.txt", "data of A"),
            ("bin/same.txt", "same in A and B"),
        ],
    );
    let b = env.publish_with(
        "0.1.2",
        recorder,
        &[
            ("bin/data.txt", "data of B"),
            ("bin/same.txt", "same in A and B"),
        ],
    );
    // B is only online: the local update folder must not offer it.
    let online_b = env.path("release-b");
    std::fs::rename(&b, &online_b).unwrap();
    (a, online_b)
}

/// The file requests (named by SHA-256) among `requests`.
fn file_requests(requests: &[String]) -> Vec<String> {
    let mut files: Vec<String> = requests
        .iter()
        .filter(|path| !path.ends_with("manifest.json") && !path.ends_with("manifest.sig"))
        .cloned()
        .collect();
    files.sort();
    files
}

/// The SHA-256 assets of the files that differ between the manifests `a` and `b`.
fn changed_assets(a: &Manifest, b: &Manifest) -> Vec<String> {
    let mut changed: Vec<String> = b
        .files
        .iter()
        .filter(|file| {
            !a.files
                .iter()
                .any(|old| old.path == file.path && old.sha256 == file.sha256)
        })
        .map(|file| format!("download/v{}/{}", b.version, file.sha256))
        .collect();
    changed.sort();
    changed
}

fn check(env: &Env, online: bool) -> CheckResult {
    let mut command = env.updater();
    command.arg("--check");
    if online {
        command.arg("--online");
    }
    let output = command.output().unwrap();
    assert!(output.status.success(), "check: {}", text(&output));
    serde_json::from_slice(&output.stdout).unwrap()
}

/// Runs `fn8-update --download`. `cancel_after`: send `cancel` after this many progress
/// lines. Returns the exit code and the JSON lines.
fn download(env: &Env, cancel_after: Option<usize>) -> (Option<i32>, Vec<DownloadLine>) {
    let mut child = env
        .updater()
        .arg("--download")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut lines = Vec::new();
    for line in BufReader::new(child.stdout.take().unwrap()).lines() {
        let line: DownloadLine = serde_json::from_str(&line.unwrap()).unwrap();
        let progress_lines = lines
            .iter()
            .filter(|l| matches!(l, DownloadLine::Progress { .. }))
            .count();
        lines.push(line);
        if cancel_after.is_some_and(|n| progress_lines + 1 == n) {
            writeln!(stdin, "cancel").unwrap();
            stdin.flush().unwrap();
        }
    }
    let status = wait_limited(&mut child, Duration::from_secs(60));
    (status.code(), lines)
}

/// WP-UP3 acceptance 4 at the updater: without `--online` (the app at its start and each
/// hour when `check_online` is false) no request reaches the release; with `--online`
/// exactly 2 (the manifest and its signature).
#[test]
fn check_contacts_the_release_only_with_online() {
    let mut env = Env::new("check");
    let server = env.serve();
    let (a, b) = publish_a_and_b(&env, Path::new(UPDATER));
    env.install(&a);
    server.publish(&b);

    // The start and two hourly checks.
    for _ in 0..3 {
        let result = check(&env, false);
        assert_eq!(result.installed.unwrap().version, "0.1.1");
        assert_eq!(result.update, None);
        assert_eq!(result.error, None);
    }
    assert_eq!(
        server.requests(),
        Vec::<String>::new(),
        "requests without --online"
    );

    let result = check(&env, true);
    let update = result.update.expect("B is offered");
    assert_eq!((update.version.as_str(), update.package), ("0.1.2", None));
    assert_eq!(update.notes, ["Merge WP-T0.1.2: a change"]);
    assert_eq!(
        server.requests(),
        [
            "latest/download/manifest.json",
            "download/v0.1.2/manifest.sig"
        ]
    );

    // No connection: the check reports the error and no update.
    let mut offline = Env::new("check-offline");
    offline.release_url = Some("http://127.0.0.1:9/zebwithb/fn8/releases".into());
    let result = check(&offline, true);
    assert_eq!(result.update, None);
    assert!(
        result
            .error
            .as_deref()
            .is_some_and(|e| e.contains("no internet connection")),
        "{result:?}"
    );

    // A bad signature online: no update, the error says why.
    server.set("download/v0.1.2/manifest.sig", vec![b'0'; 128]);
    let result = check(&env, true);
    assert_eq!(result.update, None);
    assert!(
        result
            .error
            .as_deref()
            .is_some_and(|e| e.contains("signature is invalid")),
        "{result:?}"
    );
}

/// WP-UP3 acceptance 2 (without GPU): A installed, B released with 2 changed files: exactly
/// those 2 files are downloaded, the package verifies, and the update with a new recorder
/// that ends at once rolls back to A. A cancelled or a damaged download changes nothing.
#[test]
fn online_update_downloads_only_the_changed_files_and_rolls_back() {
    let mut env = Env::new("online");
    let server = env.serve();
    let (a, b) = publish_a_and_b(&env, Path::new(UPDATER));
    env.install(&a);
    let manifest_a = manifest_of(&a);
    let manifest_b = server.publish(&b);
    let expected = changed_assets(&manifest_a, &manifest_b);
    assert_eq!(expected.len(), 2, "{expected:?}");
    let before = env.snapshot_root();

    // A damaged asset (same size, other bytes): refused, nothing stays.
    let data = manifest_b
        .files
        .iter()
        .find(|f| f.path == "bin/data.txt")
        .unwrap();
    let asset = format!("download/v0.1.2/{}", data.sha256);
    server.set(&asset, b"data of X".to_vec());
    let (code, lines) = download(&env, None);
    assert_eq!(code, Some(1));
    assert!(
        matches!(lines.last(), Some(DownloadLine::Failed { error }) if error.contains("bin/data.txt")),
        "{lines:?}"
    );
    assert_eq!(env.entries("downloads"), Vec::<String>::new());
    assert_eq!(env.snapshot_root(), before);
    server.set(&asset, b"data of B".to_vec());

    // Cancel after the first progress line, on a slow line.
    server
        .slow
        .store(true, std::sync::atomic::Ordering::Relaxed);
    let big = vec![7u8; 2_000_000];
    std::fs::write(b.join("bin").join("data.txt"), &big).unwrap();
    let resigned = repack(&env, &b);
    let manifest_big = server.publish(&resigned);
    let (code, lines) = download(&env, Some(1));
    assert_eq!(code, Some(5), "{lines:?}");
    assert_eq!(lines.last(), Some(&DownloadLine::Cancelled));
    assert_eq!(env.entries("downloads"), Vec::<String>::new());
    assert_eq!(env.snapshot_root(), before);
    server
        .slow
        .store(false, std::sync::atomic::Ordering::Relaxed);

    // The download: exactly the 2 changed files.
    server.clear_requests();
    let (code, lines) = download(&env, None);
    assert_eq!(code, Some(0), "{lines:?}");
    let total = 2_000_000 + "0.1.2".len() as u64;
    assert_eq!(
        lines.iter().rev().nth(1),
        Some(&DownloadLine::Progress {
            done_bytes: total,
            total_bytes: total
        })
    );
    let Some(DownloadLine::Done { package }) = lines.last().cloned() else {
        panic!("{lines:?}")
    };
    let requests = server.requests();
    println!("download requests: {requests:?}");
    assert_eq!(
        file_requests(&requests),
        changed_assets(&manifest_a, &manifest_big),
        "only the changed files are downloaded"
    );
    assert_eq!(file_requests(&requests).len(), 2);
    assert_eq!(
        requests.len(),
        4,
        "manifest, signature and 2 files: {requests:?}"
    );
    assert_eq!(manifest_of(&package), manifest_big);
    let output = env
        .updater()
        .arg("--verify")
        .arg(&package)
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", text(&output));
    assert_eq!(
        env.snapshot_root(),
        before,
        "the download does not touch the install"
    );

    // The app now finds the download without the network.
    server.clear_requests();
    let local = check(&env, false)
        .update
        .expect("the download is a local package");
    assert_eq!(local.package.as_deref(), Some(package.as_path()));
    assert_eq!(server.requests(), Vec::<String>::new());

    // The update: the stand-in recorder of B ends at once, so A comes back.
    let output = env
        .updater()
        .arg("--update")
        .arg(&package)
        .args(["--pipe", &env.pipe])
        .args(["--recorder-arg", "--synthetic"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(3), "{}", text(&output));
    assert_eq!(env.installed().version, "0.1.1");
    env.quit_recorder();
}

/// The manifest of the package in `dir` (the signature is checked by the updater).
fn manifest_of(dir: &Path) -> Manifest {
    Manifest::parse(&std::fs::read_to_string(dir.join("manifest.json")).unwrap()).unwrap()
}

/// Writes the manifest of `dir` again with the test key (after a file changed).
fn repack(env: &Env, dir: &Path) -> PathBuf {
    let output = env
        .updater()
        .arg("--pack")
        .arg(dir)
        .args(["--version", "0.1.2", "--sha", "abc1234", "--key"])
        .arg(&env.key)
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", text(&output));
    dir.to_owned()
}

/// WP-UP3 acceptance 3: `fn8-setup.exe` installs the fake release into a test install root
/// with the shortcut in test shortcut folders. Clear one-line errors without a connection and
/// with an invalid signature, and then nothing is installed.
#[test]
fn setup_installs_the_release_and_makes_the_shortcut() {
    let mut env = Env::new("setup");
    let setup = |env: &Env| {
        let mut command = Command::new(SETUP);
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        env.apply(&mut command);
        command.output().unwrap()
    };

    // No connection.
    let output = setup(&env);
    assert_eq!(output.status.code(), Some(1));
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(
        error.contains("fn8 setup failed: no internet connection"),
        "{error}"
    );
    assert_eq!(error.trim().lines().count(), 1, "one line: {error}");
    assert!(!env.layout().app().exists());

    let server = env.serve();
    let b = env.publish_with("0.1.2", Path::new(UPDATER), &[("bin/data.txt", "data")]);
    let manifest = server.publish(&b);
    std::fs::remove_dir_all(&b).unwrap();

    // An invalid signature.
    let signature = server_signature(&server, &manifest);
    server.set("download/v0.1.2/manifest.sig", vec![b'0'; 128]);
    let output = setup(&env);
    assert_eq!(output.status.code(), Some(1));
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(
        error
            .contains("fn8 setup failed: the release signature is invalid. Nothing was installed."),
        "{error}"
    );
    assert!(!env.layout().app().exists());
    assert_eq!(env.entries("desktop"), Vec::<String>::new());
    server.set("download/v0.1.2/manifest.sig", signature);

    let output = setup(&env);
    assert!(output.status.success(), "{}", text(&output));
    assert!(text(&output).contains("fn8 0.1.2 is installed. Starting fn8."));
    assert_eq!(env.installed().version, "0.1.2");
    assert_eq!(
        std::fs::read_to_string(env.layout().app().join("bin").join("data.txt")).unwrap(),
        "data"
    );
    let app_exe = env.layout().app().join("fn8-ui.exe");
    for links in env.shortcut_dirs() {
        assert_eq!(read_target(&links.join("fn8.lnk")).unwrap(), app_exe);
    }
    assert_eq!(
        env.entries("downloads"),
        Vec::<String>::new(),
        "the download is deleted"
    );
    // The started app (a stand-in) ends at once.
    let left = fn8_update::process::wait_until_none_in(
        &env.path("root"),
        Instant::now() + Duration::from_secs(10),
    )
    .unwrap();
    assert_eq!(left, []);

    // Again: fn8 is current, only the shortcuts are written again.
    server.clear_requests();
    std::fs::remove_file(env.path("desktop").join("fn8.lnk")).unwrap();
    let output = setup(&env);
    assert!(output.status.success(), "{}", text(&output));
    assert!(text(&output).contains("is installed already"));
    assert!(env.path("desktop").join("fn8.lnk").is_file());
    assert_eq!(file_requests(&server.requests()), Vec::<String>::new());
    let left = fn8_update::process::wait_until_none_in(
        &env.path("root"),
        Instant::now() + Duration::from_secs(10),
    )
    .unwrap();
    assert_eq!(left, []);
}

/// The signature asset of the release of `manifest`, read back over HTTP.
fn server_signature(server: &FakeRelease, manifest: &Manifest) -> Vec<u8> {
    let url = format!(
        "{}/download/v{}/manifest.sig",
        server.base, manifest.version
    );
    ureq::get(&url)
        .call()
        .unwrap()
        .into_body()
        .read_to_vec()
        .unwrap()
}

/// WP-UP3 acceptance 2 with the real recorder: A runs, B is released with 2 changed files,
/// the app's download fetches exactly those 2, the update starts B and B answers. Then C,
/// whose recorder does not answer, is downloaded and rolled back to B.
#[test]
#[ignore = "GPU: NVENC of synthetic recorders for about 30 s"]
fn gpu_online_update_runs_b_and_rolls_back_c() {
    let mut env = Env::new("online-gpu");
    let server = env.serve();
    let recorder = built_recorder();
    let (a, b) = publish_a_and_b(&env, &recorder);
    env.install(&a);
    let manifest_a = manifest_of(&a);
    let manifest_b = server.publish(&b);
    let mut old = env.start_installed_recorder();

    server.clear_requests();
    let (code, lines) = download(&env, None);
    assert_eq!(code, Some(0), "{lines:?}");
    let Some(DownloadLine::Done { package }) = lines.last().cloned() else {
        panic!("{lines:?}")
    };
    assert_eq!(
        file_requests(&server.requests()),
        changed_assets(&manifest_a, &manifest_b)
    );
    assert_eq!(file_requests(&server.requests()).len(), 2);

    let mut args: Vec<String> = Vec::new();
    for arg in env.recorder_args("60") {
        args.push("--recorder-arg".into());
        args.push(arg);
    }
    let output = env
        .updater()
        .arg("--update")
        .arg(&package)
        .args(["--pipe", &env.pipe])
        .args(&args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap();
    assert_eq!(output.code(), Some(0), "exit code of an update");
    assert!(old.wait().unwrap().success(), "recorder A after Quit");
    assert_eq!(env.installed().version, "0.1.2");
    assert!(
        answers(&env.pipe, Duration::from_secs(5)),
        "B does not answer"
    );

    // C: the same files as B but a new marker; its recorder runs without a pipe.
    let c = env.publish_with(
        "0.1.3",
        &recorder,
        &[
            ("bin/data.txt", "data of B"),
            ("bin/same.txt", "same in A and B"),
        ],
    );
    server.publish(&c);
    server.clear_requests();
    let (code, lines) = download(&env, None);
    assert_eq!(code, Some(0), "{lines:?}");
    assert_eq!(
        file_requests(&server.requests()).len(),
        1,
        "only the marker changed"
    );
    let Some(DownloadLine::Done { package }) = lines.last().cloned() else {
        panic!("{lines:?}")
    };
    let mut args: Vec<String> = Vec::new();
    for arg in env
        .recorder_args("20")
        .into_iter()
        .chain(["--no-ipc".to_owned()])
    {
        args.push("--recorder-arg".into());
        args.push(arg);
    }
    let started = Instant::now();
    let output = env
        .updater()
        .arg("--update")
        .arg(&package)
        .args(["--pipe", &env.pipe])
        .args(&args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap();
    assert_eq!(output.code(), Some(3), "exit code of a rollback");
    assert!(started.elapsed() <= Duration::from_secs(30));
    assert_eq!(env.installed().version, "0.1.2");
    env.quit_recorder();
}
