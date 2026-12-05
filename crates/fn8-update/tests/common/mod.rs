//! Test folders, test packages and a fake GitHub release for the end-to-end tests of
//! `fn8-update.exe` and `fn8-setup.exe`.
//!
//! Each test gets its own folders under `scratch/fn8-update-tests`: the install root, the
//! update and download folders, the shortcut folders, the log folder and `APPDATA`
//! (`FN8_INSTALL_ROOT`, `FN8_UPDATES_DIR`, `FN8_DOWNLOADS_DIR`, `FN8_SHORTCUT_DIRS`,
//! `FN8_LOG_DIR`), its own release key (`--keygen`, trusted through `FN8_TEST_TRUSTED_KEY`,
//! which only debug builds read) and its own recorder pipe. The fake release is a local
//! HTTP server on 127.0.0.1 (`FN8_RELEASE_URL`). The real install folder, update folder,
//! shortcuts, GitHub and the owner's running fn8 are never touched.
//!
//! Each test binary uses a part of these helpers.
#![allow(dead_code)]

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use fn8_ipc::Client;
use fn8_types::ipc::{Event, Request};
use fn8_update::layout::Layout;
use fn8_update::process::wait_until_none_in;
use fn8_update::{Manifest, VersionInfo, sign};

/// The updater under test.
pub const UPDATER: &str = env!("CARGO_BIN_EXE_fn8-update");

/// The test folders of one test.
pub struct Env {
    pub dir: tempfile::TempDir,
    pub pipe: String,
    /// The private release key of this test.
    pub key: PathBuf,
    /// Its public key, 64 hex digits.
    pub public: String,
    /// The fake release URL, once [`Env::serve`] ran.
    pub release_url: Option<String>,
}

impl Env {
    pub fn new(tag: &str) -> Env {
        let root = std::path::absolute(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scratch/fn8-update-tests"),
        )
        .unwrap();
        std::fs::create_dir_all(&root).unwrap();
        let dir = tempfile::Builder::new()
            .prefix(&format!("{tag}-"))
            .tempdir_in(root)
            .unwrap();
        for sub in [
            "root",
            "updates",
            "downloads",
            "desktop",
            "start",
            "logs",
            "appdata/fn8",
            "clips",
        ] {
            std::fs::create_dir_all(dir.path().join(sub)).unwrap();
        }
        let pipe = format!("fn8-update-test-{tag}-{}", std::process::id());
        let key = dir.path().join("keys").join("release.key");
        let mut env = Env {
            dir,
            pipe,
            key: key.clone(),
            public: String::new(),
            release_url: None,
        };
        let output = env.updater().arg("--keygen").arg(&key).output().unwrap();
        assert!(output.status.success(), "keygen: {}", text(&output));
        env.public = sign::public_key_hex(&sign::read_key(&key).unwrap());
        assert!(
            text(&output).contains(&env.public),
            "keygen prints the public key: {}",
            text(&output)
        );
        env
    }

    pub fn path(&self, sub: &str) -> PathBuf {
        self.dir.path().join(sub)
    }

    pub fn layout(&self) -> Layout {
        Layout::new(self.path("root"))
    }

    pub fn shortcut_dirs(&self) -> [PathBuf; 2] {
        [self.path("desktop"), self.path("start")]
    }

    /// The test environment of `fn8-update` and `fn8-setup`.
    pub fn apply(&self, command: &mut Command) {
        command
            .env("FN8_INSTALL_ROOT", self.path("root"))
            .env("FN8_UPDATES_DIR", self.path("updates"))
            .env("FN8_DOWNLOADS_DIR", self.path("downloads"))
            .env("FN8_LOG_DIR", self.path("logs"))
            .env(
                "FN8_SHORTCUT_DIRS",
                std::env::join_paths(self.shortcut_dirs()).unwrap(),
            )
            .env("FN8_TEST_TRUSTED_KEY", &self.public)
            .env("APPDATA", self.path("appdata"))
            .env(
                "FN8_RELEASE_URL",
                self.release_url
                    .as_deref()
                    .unwrap_or("http://127.0.0.1:9/no-server"),
            );
    }

    /// `fn8-update --console` with the test folders.
    pub fn updater(&self) -> Command {
        let mut command = Command::new(UPDATER);
        command.arg("--console").stdin(Stdio::null());
        self.apply(&mut command);
        command
    }

    /// Stages a package `version` with `recorder` as its `fn8.exe`, `bin\marker.txt` with
    /// the version and `files` (path, content), then publishes it with `fn8-update --pack
    /// --key`. The app is a stand-in that exits at once (a copy of the updater, which refuses
    /// the flag `--updated`): no window opens.
    pub fn publish_with(&self, version: &str, recorder: &Path, files: &[(&str, &str)]) -> PathBuf {
        let package = self.path("updates").join(format!("{version}+abc1234"));
        std::fs::create_dir_all(package.join("bin")).unwrap();
        std::fs::copy(recorder, package.join("fn8.exe")).unwrap();
        std::fs::copy(UPDATER, package.join("fn8-ui.exe")).unwrap();
        std::fs::copy(UPDATER, package.join("fn8-update.exe")).unwrap();
        std::fs::write(package.join("bin").join("marker.txt"), version).unwrap();
        for (path, content) in files {
            let to = package.join(path);
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::write(to, content).unwrap();
        }
        let notes = self.path(&format!("notes-{version}.txt"));
        std::fs::write(&notes, format!("Merge WP-T{version}: a change\n")).unwrap();
        let output = self
            .updater()
            .arg("--pack")
            .arg(&package)
            .args(["--version", version, "--sha", "abc1234", "--notes-file"])
            .arg(&notes)
            .arg("--key")
            .arg(&self.key)
            .output()
            .unwrap();
        assert!(output.status.success(), "pack: {}", text(&output));
        assert!(package.join("manifest.sig").is_file());
        package
    }

    /// [`Env::publish_with`] without extra files.
    pub fn publish(&self, version: &str, recorder: &Path) -> PathBuf {
        self.publish_with(version, recorder, &[])
    }

    /// `fn8-update --install <package>`.
    pub fn try_install(&self, package: &Path) -> Output {
        self.updater()
            .arg("--install")
            .arg(package)
            .output()
            .unwrap()
    }

    pub fn install(&self, package: &Path) {
        let output = self.try_install(package);
        assert!(output.status.success(), "install: {}", text(&output));
    }

    /// Starts the fake release server for this test.
    pub fn serve(&mut self) -> FakeRelease {
        let server = FakeRelease::start();
        self.release_url = Some(server.base.clone());
        server
    }

    /// The flags of a synthetic test recorder on the test pipe.
    pub fn recorder_args(&self, run_for: &str) -> Vec<String> {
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
    pub fn start_installed_recorder(&self) -> Child {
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
    pub fn quit_recorder(&self) {
        if let Ok(client) = Client::connect_to(&self.pipe, Duration::from_secs(1)) {
            let (mut sender, _) = client.split();
            let _ = sender.send(&Request::Quit);
        }
        let left = wait_until_none_in(&self.path("root"), Instant::now() + Duration::from_secs(25))
            .unwrap();
        assert_eq!(left, [], "programs of the test install still run");
    }

    pub fn installed(&self) -> VersionInfo {
        self.layout().installed().expect("app\\version.json")
    }

    /// Each file of the install root with its content, to prove that nothing changed.
    pub fn snapshot_root(&self) -> Vec<(String, Vec<u8>)> {
        let mut files = Vec::new();
        walk(&self.path("root"), &mut files);
        files.sort();
        let root = self.path("root");
        files
            .into_iter()
            .map(|path| {
                let name = path.strip_prefix(&root).unwrap().display().to_string();
                (name, std::fs::read(&path).unwrap())
            })
            .collect()
    }

    /// The entries of a test folder, sorted.
    pub fn entries(&self, sub: &str) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.path(sub))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            walk(&path, out);
        } else {
            out.push(path);
        }
    }
}

pub fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// True if the recorder on `pipe` answers `GetStatus` within `limit`.
pub fn answers(pipe: &str, limit: Duration) -> bool {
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
pub fn built_recorder() -> PathBuf {
    let exe = Path::new(UPDATER).with_file_name("fn8.exe");
    assert!(
        exe.is_file(),
        "{} is missing: run `cargo build -p fn8` first",
        exe.display()
    );
    exe
}

/// Waits for `child`, at most `limit`.
pub fn wait_limited(child: &mut Child, limit: Duration) -> std::process::ExitStatus {
    let deadline = Instant::now() + limit;
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return status;
        }
        assert!(
            Instant::now() < deadline,
            "the program did not end within {limit:?}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// A fake GitHub release: a local HTTP/1.1 server on 127.0.0.1 with the release layout of
/// `scripts/release.ps1`. It counts each request.
pub struct FakeRelease {
    /// The release URL, as `FN8_RELEASE_URL` (like `https://github.com/zebwithb/fn8/releases`).
    pub base: String,
    assets: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    requests: Arc<Mutex<Vec<String>>>,
    /// Send each answer in 64 KB steps with 50 ms between them (a slow line).
    pub slow: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    port: u16,
}

/// The path of the release URL.
const RELEASES: &str = "/zebwithb/fn8/releases";

impl FakeRelease {
    pub fn start() -> FakeRelease {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = FakeRelease {
            base: format!("http://127.0.0.1:{port}{RELEASES}"),
            assets: Arc::default(),
            requests: Arc::default(),
            slow: Arc::default(),
            stop: Arc::default(),
            port,
        };
        let (assets, requests, slow, stop) = (
            Arc::clone(&server.assets),
            Arc::clone(&server.requests),
            Arc::clone(&server.slow),
            Arc::clone(&server.stop),
        );
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                let Ok(stream) = stream else { continue };
                let (assets, requests, slow) = (
                    Arc::clone(&assets),
                    Arc::clone(&requests),
                    Arc::clone(&slow),
                );
                std::thread::spawn(move || answer(stream, &assets, &requests, &slow));
            }
        });
        server
    }

    /// Puts the signed package in `dir` online as the newest release: `manifest.json`
    /// under `latest/download/` and under `download/v<version>/`, `manifest.sig`, and each
    /// file as an asset named by its SHA-256.
    pub fn publish(&self, dir: &Path) -> Manifest {
        let bytes = std::fs::read(dir.join("manifest.json")).unwrap();
        let manifest = Manifest::parse(std::str::from_utf8(&bytes).unwrap()).unwrap();
        let tag = format!("download/v{}", manifest.version);
        let mut assets = self.assets.lock().unwrap();
        assets.retain(|path, _| !path.starts_with("latest/"));
        assets.insert("latest/download/manifest.json".into(), bytes.clone());
        assets.insert(format!("{tag}/manifest.json"), bytes);
        assets.insert(
            format!("{tag}/manifest.sig"),
            std::fs::read(dir.join("manifest.sig")).unwrap(),
        );
        for file in &manifest.files {
            let content = std::fs::read(dir.join(&file.path)).unwrap();
            assets.insert(format!("{tag}/{}", file.sha256), content);
        }
        manifest
    }

    /// Replaces one asset of the release (`path` below the release URL).
    pub fn set(&self, path: &str, content: Vec<u8>) {
        self.assets.lock().unwrap().insert(path.into(), content);
    }

    /// The paths of all requests so far, below the release URL.
    pub fn requests(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }

    /// Forgets the requests so far.
    pub fn clear_requests(&self) {
        self.requests.lock().unwrap().clear();
    }
}

impl Drop for FakeRelease {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // Wakes the accept loop so that it sees the stop flag.
        let _ = TcpStream::connect(("127.0.0.1", self.port));
    }
}

fn answer(
    stream: TcpStream,
    assets: &Mutex<HashMap<String, Vec<u8>>>,
    requests: &Mutex<Vec<String>>,
    slow: &AtomicBool,
) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut line = String::new();
    if reader.read_line(&mut line).is_err() || line.is_empty() {
        return;
    }
    // The headers end with an empty line.
    loop {
        let mut header = String::new();
        match reader.read_line(&mut header) {
            Ok(0) | Err(_) => return,
            Ok(_) if header.trim().is_empty() => break,
            Ok(_) => {}
        }
    }
    let path = line.split_whitespace().nth(1).unwrap_or_default();
    let path = path
        .strip_prefix(RELEASES)
        .unwrap_or(path)
        .trim_start_matches('/')
        .to_owned();
    requests.lock().unwrap().push(path.clone());
    let body = assets.lock().unwrap().get(&path).cloned();
    let mut stream = stream;
    let Some(body) = body else {
        let _ = stream
            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        return;
    };
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    if stream.write_all(head.as_bytes()).is_err() {
        return;
    }
    for chunk in body.chunks(64 * 1024) {
        if slow.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(50));
        }
        if stream.write_all(chunk).is_err() {
            return;
        }
    }
    let _ = stream.flush();
}
