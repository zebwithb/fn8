//! Idle cost of `fn8.exe` while it waits for a game. WP-G1 acceptance 4: the game detection
//! is event-driven, so 30 s of waiting must cost less than 0.1 s of CPU time. WP-REC
//! acceptance 4: the IPC server adds at most 0.05 s of CPU time in 30 s without an app. The
//! setup that fn8 reports includes the first scan of the installed games (WP-G2), a one-time
//! cost on a thread with background priority: the index adds no work while fn8 waits.
//!
//! The tests start `fn8.exe` with its own `APPDATA` (a temp folder with `games.auto_arm =
//! false`) and a pipe name of their own, so no window arms, nothing is captured and the
//! owner's running fn8 is not touched. They start no tray icon, no sound, no clipboard and no
//! microphone. Run them with `cargo test -p fn8 --test idle -- --ignored --nocapture`.
#![cfg(windows)]

use std::process::{Command, Stdio};
use std::time::Duration;

/// Acceptance limit: CPU time of 30 s of waiting.
const MAX_IDLE_CPU: Duration = Duration::from_millis(100);
/// Acceptance limit: CPU time that the IPC server adds to 30 s of waiting without an app.
const MAX_IPC_IDLE_CPU: Duration = Duration::from_millis(50);

/// Runs `fn8.exe` for 30 s while it waits for a game. Returns its CPU time after the setup.
fn idle_cpu(tag: &str, extra: &[&str]) -> Duration {
    let dir = tempfile::tempdir().unwrap();
    let appdata = dir.path().join("appdata");
    std::fs::create_dir_all(appdata.join("fn8")).unwrap();
    std::fs::write(
        appdata.join("fn8").join("config.toml"),
        "[games]\nauto_arm = false\n",
    )
    .unwrap();

    let pipe = format!("fn8-idle-test-{tag}-{}", std::process::id());
    let output = Command::new(env!("CARGO_BIN_EXE_fn8"))
        .args([
            "--console",
            "--no-tray",
            "--mic",
            "off",
            "--no-sound",
            "--no-clipboard",
        ])
        .args(["--run-for", "30", "--pipe", &pipe])
        .args(extra)
        .arg("--out-dir")
        .arg(dir.path().join("clips"))
        .arg("--library-db")
        .arg(dir.path().join("library.db"))
        .env("APPDATA", &appdata)
        .stdin(Stdio::null())
        .output()
        .expect("fn8.exe starts");
    let stdout = String::from_utf8_lossy(&output.stdout);
    println!("{stdout}");
    assert!(output.status.success(), "{output:?}");
    assert!(stdout.contains("Waiting for a game"), "{stdout}");
    assert!(!stdout.contains("Buffer on"), "a buffer started: {stdout}");

    // "CPU time 0.109 s, of which 0.016 s after the setup."
    let line = stdout
        .lines()
        .find(|l| l.starts_with("CPU time "))
        .expect("CPU time line");
    let idle: f64 = line
        .split("of which ")
        .nth(1)
        .and_then(|rest| rest.split(' ').next())
        .and_then(|n| n.parse().ok())
        .expect("CPU seconds after the setup");
    Duration::from_secs_f64(idle)
}

#[test]
#[ignore = "live: game watcher and save key hooks for 30 s"]
fn live_waiting_for_a_game_costs_under_0_1_s_cpu_in_30_s() {
    let idle = idle_cpu("wait", &[]);
    println!("idle CPU over 30 s: {idle:?}");
    assert!(idle < MAX_IDLE_CPU, "idle CPU {idle:?} >= {MAX_IDLE_CPU:?}");
}

#[test]
#[ignore = "live: game watcher and save key hooks for 30 s, two copies at once"]
fn live_the_ipc_server_adds_at_most_0_05_s_cpu_in_30_s_without_an_app() {
    let without = std::thread::spawn(|| idle_cpu("no-ipc", &["--no-ipc"]));
    let with = idle_cpu("ipc", &[]);
    let without = without.join().unwrap();
    let added = with.saturating_sub(without);
    println!(
        "idle CPU over 30 s: with the IPC server {with:?}, without {without:?}, added {added:?}"
    );
    assert!(
        added <= MAX_IPC_IDLE_CPU,
        "the IPC server added {added:?} > {MAX_IPC_IDLE_CPU:?}"
    );
}
