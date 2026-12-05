//! `fn8-update.exe`: see the `fn8_update` library crate and `docs/install.md`.
//!
//! No console window in the release build. The log goes to
//! `%LOCALAPPDATA%\fn8\logs\fn8-update.log`, or to stderr with `--console`.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::io::{BufRead, Write};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use fn8_update::cli::{Job, USAGE, parse_args};
use fn8_update::layout::Layout;
use fn8_update::manifest::{VersionInfo, utc_now};
use fn8_update::online::{OnlineError, Progress};
use fn8_update::paths::Paths;
use fn8_update::update::{self, DownloadLine, UpdateError, UpdateOutcome, UpdatePlan};
use fn8_update::{logging, package, shortcut, sign};

/// Exit code: the new version failed and the old one runs again.
const EXIT_ROLLED_BACK: u8 = 3;
/// Exit code: fn8 did not exit, nothing changed.
const EXIT_NOT_REPLACED: u8 = 4;
/// Exit code: the download was cancelled, nothing changed.
const EXIT_CANCELLED: u8 = 5;
/// The shortest time between two progress lines of `--download`.
const PROGRESS_EVERY: Duration = Duration::from_millis(100);

fn main() -> ExitCode {
    let args = match parse_args(std::env::args().skip(1)) {
        Ok(args) => args,
        Err(message) => {
            attach_parent_console();
            eprintln!("fn8-update: {message}");
            return ExitCode::from(2);
        }
    };
    let prints = matches!(
        args.job,
        Job::Help | Job::Keygen { .. } | Job::Verify { .. }
    );
    if args.console || prints {
        attach_parent_console();
    }
    if args.job == Job::Help {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let Some(paths) = Paths::from_process() else {
        eprintln!("fn8-update: LOCALAPPDATA is not set");
        return ExitCode::FAILURE;
    };
    logging::init(args.console, &paths.logs);
    match run(args.job, &paths) {
        Ok(code) => code,
        Err(message) => {
            tracing::error!("{message}");
            if prints {
                eprintln!("fn8-update: {message}");
            }
            ExitCode::FAILURE
        }
    }
}

fn run(job: Job, paths: &Paths) -> Result<ExitCode, String> {
    let layout = Layout::new(&paths.install_root);
    match job {
        Job::Help => unreachable!("--help returns before the log starts"),
        Job::Check { online } => {
            let local = [paths.updates.as_path(), paths.downloads.as_path()];
            let url = online.then_some(paths.release_url.as_str());
            let result = update::check(&layout, &local, url);
            println!(
                "{}",
                serde_json::to_string(&result).map_err(|e| e.to_string())?
            );
        }
        Job::Download => return Ok(download(&layout, paths)),
        Job::Keygen { file } => {
            let public =
                sign::generate_key(&file).map_err(|e| format!("{}: {e}", file.display()))?;
            tracing::info!("new release key {public} in {}", file.display());
            println!(
                "Private key: {} (only this user can read it).",
                file.display()
            );
            println!("Public key:  {public}");
            println!("Add this line to TRUSTED_KEYS in crates/fn8-update/src/sign.rs:");
            println!("    \"{public}\",");
        }
        Job::Pack {
            dir,
            version,
            sha,
            notes_file,
            key,
        } => {
            let notes = match notes_file {
                Some(file) => std::fs::read_to_string(&file)
                    .map_err(|e| format!("{}: {e}", file.display()))?
                    .lines()
                    .map(str::trim)
                    .filter(|line| !line.is_empty())
                    .map(str::to_owned)
                    .collect(),
                None => Vec::new(),
            };
            let key = key.map(|file| sign::read_key(&file)).transpose()?;
            if let Some(key) = &key
                && !sign::is_trusted(&key.verifying_key())
            {
                return Err(format!(
                    "the key {} is not in TRUSTED_KEYS of this build: a package signed with it \
                     does not install. Add it to crates/fn8-update/src/sign.rs and build again",
                    sign::public_key_hex(key)
                ));
            }
            let info = VersionInfo {
                version,
                sha,
                built_at: utc_now(),
            };
            let manifest = package::write_manifest(&dir, &info, notes, key.as_ref())
                .map_err(|e| e.to_string())?;
            tracing::info!(
                "manifest of {} with {} files written in {}{}",
                info.package_name(),
                manifest.files.len(),
                dir.display(),
                if key.is_some() {
                    ", signed"
                } else {
                    ", not signed"
                }
            );
        }
        Job::Verify { package } => {
            let verified = package::verify(&package).map_err(|e| e.to_string())?;
            println!(
                "{} verified: signature and {} files.",
                verified.manifest.info().package_name(),
                verified.manifest.files.len()
            );
        }
        Job::Install { package } => {
            let dirs = match &paths.shortcut_dirs {
                Some(dirs) => dirs.clone(),
                None => shortcut::default_shortcut_dirs().map_err(|e| e.to_string())?,
            };
            let report = update::install(&layout, &package, &dirs).map_err(|e| e.to_string())?;
            for link in &report.shortcuts.removed {
                tracing::info!("removed the old shortcut {}", link.display());
            }
            for link in &report.shortcuts.made {
                tracing::info!("shortcut {}", link.display());
            }
        }
        Job::Update {
            package,
            pipe,
            recorder_args,
        } => {
            let plan = UpdatePlan {
                layout,
                package_dir: package,
                pipe: pipe.unwrap_or_else(fn8_ipc::pipe_name),
                recorder_args,
            };
            return match update::update(&plan).map_err(|e| e.to_string())? {
                UpdateOutcome::Updated { .. } => Ok(ExitCode::SUCCESS),
                UpdateOutcome::RolledBack { .. } => Ok(ExitCode::from(EXIT_ROLLED_BACK)),
                UpdateOutcome::NotReplaced { .. } => Ok(ExitCode::from(EXIT_NOT_REPLACED)),
            };
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// `--download`: JSON lines on stdout ([`DownloadLine`]). A line `cancel` on stdin sets the
/// cancel flag; the end of stdin does not.
fn download(layout: &Layout, paths: &Paths) -> ExitCode {
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let cancel = Arc::clone(&cancel);
        std::thread::spawn(move || {
            for line in std::io::stdin().lock().lines() {
                match line {
                    Ok(line) if line.trim() == "cancel" => {
                        tracing::info!("download cancelled by the app");
                        cancel.store(true, Ordering::Relaxed);
                        return;
                    }
                    Ok(_) => {}
                    Err(_) => return,
                }
            }
        });
    }
    let mut last: Option<Instant> = None;
    let progress = |p: Progress| {
        let due = last.is_none_or(|at| at.elapsed() >= PROGRESS_EVERY);
        if due || p.done == p.total {
            last = Some(Instant::now());
            emit(&DownloadLine::Progress {
                done_bytes: p.done,
                total_bytes: p.total,
            });
        }
    };
    match update::download(
        layout,
        &paths.downloads,
        &paths.release_url,
        progress,
        &cancel,
    ) {
        Ok(package) => {
            tracing::info!("downloaded and verified {}", package.dir.display());
            emit(&DownloadLine::Done {
                package: package.dir,
            });
            ExitCode::SUCCESS
        }
        Err(UpdateError::Online(OnlineError::Cancelled)) => {
            emit(&DownloadLine::Cancelled);
            ExitCode::from(EXIT_CANCELLED)
        }
        Err(e) => {
            tracing::error!("download failed: {e}");
            emit(&DownloadLine::Failed {
                error: e.to_string(),
            });
            ExitCode::FAILURE
        }
    }
}

/// Prints one JSON line on stdout and flushes it.
fn emit(line: &DownloadLine) {
    let mut out = std::io::stdout().lock();
    if let Ok(text) = serde_json::to_string(line) {
        let _ = writeln!(out, "{text}");
        let _ = out.flush();
    }
}

/// Joins the console of the program that started this one, when stdout goes nowhere (the
/// release build has no console of its own).
fn attach_parent_console() {
    use windows::Win32::System::Console::{
        ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_OUTPUT_HANDLE,
    };
    // SAFETY: reads a handle of this process; no memory is passed.
    let stdout = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
    if stdout.is_ok_and(|handle| !handle.is_invalid() && !handle.0.is_null()) {
        return;
    }
    // SAFETY: joins the console of the parent process, if it has one; a failure leaves the
    // process without a console.
    let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
}
