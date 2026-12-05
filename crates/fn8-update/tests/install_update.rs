//! End-to-end tests of `fn8-update.exe` with local packages (WP-UP1 acceptance 3 and 4,
//! WP-UP3 acceptance 1) in test folders (see `common`).
//!
//! "Publish" here is `fn8-update --pack --key` on a staged folder, the step of
//! `scripts/publish.ps1` after its release build.
//!
//! The `gpu_` tests run the real `fn8.exe --synthetic` (NVENC). Build it first, then run
//! `cargo build -p fn8 && cargo test -p fn8-update -- --ignored --test-threads=1`.

mod common;

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::{Env, UPDATER, answers, built_recorder, text};
use ed25519_dalek::SigningKey;
use fn8_update::package;
use fn8_update::process::wait_until_none_in;
use fn8_update::shortcut::{read_target, write_shortcut};

/// Acceptance limit: from the start of a new recorder that does not answer to the end of
/// the rollback.
const ROLLBACK_LIMIT: Duration = Duration::from_secs(15);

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
    let status = common::wait_limited(&mut child, Duration::from_secs(60));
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

    assert_eq!(env.installed().version, "0.1.1");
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

/// WP-UP3 acceptance 1: a valid package installs; a changed manifest, a wrong key, a
/// missing `.sig` or a file with a wrong SHA-256 is refused, and nothing changes.
#[test]
fn only_a_validly_signed_package_installs_and_a_refused_one_changes_nothing() {
    let env = Env::new("signed");
    let a = env.publish("0.1.1", Path::new(UPDATER));
    env.install(&a);
    let before = env.snapshot_root();
    let b = env.publish("0.1.2", Path::new(UPDATER));
    let manifest = std::fs::read(b.join("manifest.json")).unwrap();
    let signature = std::fs::read(b.join("manifest.sig")).unwrap();
    let verify = |package: &Path| env.updater().arg("--verify").arg(package).output().unwrap();
    assert!(verify(&b).status.success(), "{}", text(&verify(&b)));

    let refused = |case: &str, needle: &str| {
        let output = env.try_install(&b);
        assert_eq!(output.status.code(), Some(1), "{case}: {}", text(&output));
        assert!(
            text(&output).contains(needle),
            "{case}: no {needle:?} in {}",
            text(&output)
        );
        assert!(!verify(&b).status.success(), "{case}: --verify accepts it");
        assert_eq!(env.snapshot_root(), before, "{case}: the install changed");
    };

    // 1. A changed manifest: one note more, the files still match.
    let changed = String::from_utf8(manifest.clone())
        .unwrap()
        .replace("a change", "a change, and more");
    std::fs::write(b.join("manifest.json"), changed).unwrap();
    refused("changed manifest", "signature is invalid");
    std::fs::write(b.join("manifest.json"), &manifest).unwrap();

    // 2. Signed with a key that the updater does not trust.
    let info = fn8_update::Manifest::parse(std::str::from_utf8(&manifest).unwrap())
        .unwrap()
        .info();
    package::write_manifest(&b, &info, vec![], Some(&SigningKey::from_bytes(&[9u8; 32]))).unwrap();
    refused("wrong key", "signature is invalid");

    // 3. No signature.
    std::fs::write(b.join("manifest.json"), &manifest).unwrap();
    std::fs::remove_file(b.join("manifest.sig")).unwrap();
    refused("missing manifest.sig", "not signed");

    // 4. A file with a wrong SHA-256 (same size).
    std::fs::write(b.join("manifest.sig"), &signature).unwrap();
    std::fs::write(b.join("bin").join("marker.txt"), "0.1.9").unwrap();
    refused(
        "wrong SHA-256",
        "bin/marker.txt is not the file of the manifest",
    );

    // `--pack` refuses a key that this build does not trust.
    let other = env.path("keys").join("other.key");
    let output = env.updater().arg("--keygen").arg(&other).output().unwrap();
    assert!(output.status.success());
    let output = env
        .updater()
        .arg("--pack")
        .arg(&b)
        .args(["--version", "0.1.2", "--sha", "abc1234", "--key"])
        .arg(&other)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1), "{}", text(&output));
    assert!(text(&output).contains("is not in TRUSTED_KEYS"));

    // The valid package installs.
    std::fs::write(b.join("bin").join("marker.txt"), "0.1.2").unwrap();
    std::fs::write(b.join("manifest.json"), &manifest).unwrap();
    std::fs::write(b.join("manifest.sig"), &signature).unwrap();
    env.install(&b);
    assert_eq!(env.installed().version, "0.1.2");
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
    assert_eq!(env.installed().version, "0.1.1");
    std::fs::write(b.join("bin").join("marker.txt"), "0.1.2").unwrap();

    let (code, lines) = run_update(&env, &b, &env.recorder_args("5"));
    assert_eq!(code, Some(3), "exit code of a rollback");
    let took = line_time(&lines, "<exit>") - line_time(&lines, "starting the new recorder");
    println!("rollback {took:?} after the start of the new recorder");
    assert!(took <= ROLLBACK_LIMIT, "rollback took {took:?}");
    assert_eq!(env.installed().version, "0.1.1");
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
    let info = env.installed();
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
    let info = env.installed();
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
