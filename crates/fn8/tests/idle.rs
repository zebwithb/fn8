//! Idle cost of `fn8.exe` while it waits for a game (WP-G1 acceptance 4): the game detection
//! is event-driven, so 30 s of waiting must cost less than 0.1 s of CPU time.
//!
//! The test starts `fn8.exe` with its own `APPDATA` (a temp folder with `games.auto_arm =
//! false`), so no window arms and nothing is captured. It starts no tray icon, no sound, no
//! clipboard and no microphone. Run it with
//! `cargo test -p fn8 --test idle -- --ignored --nocapture`.
#![cfg(windows)]

use std::process::{Command, Stdio};
use std::time::Duration;

/// Acceptance limit: CPU time of 30 s of waiting.
const MAX_IDLE_CPU: Duration = Duration::from_millis(100);

#[test]
#[ignore = "live: game watcher and save key hooks for 30 s"]
fn live_waiting_for_a_game_costs_under_0_1_s_cpu_in_30_s() {
    let dir = tempfile::tempdir().unwrap();
    let appdata = dir.path().join("appdata");
    std::fs::create_dir_all(appdata.join("fn8")).unwrap();
    std::fs::write(
        appdata.join("fn8").join("config.toml"),
        "[games]\nauto_arm = false\n",
    )
    .unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_fn8"))
        .args(["--no-tray", "--mic", "off", "--no-sound", "--no-clipboard"])
        .args(["--run-for", "30"])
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
    let idle = Duration::from_secs_f64(idle);
    println!("idle CPU over 30 s: {idle:?}");
    assert!(idle < MAX_IDLE_CPU, "idle CPU {idle:?} >= {MAX_IDLE_CPU:?}");
}
