//! `fn8-update.exe`: see the `fn8_update` library crate and `docs/install.md`.
//!
//! No console window in the release build. The log goes to
//! `%LOCALAPPDATA%\fn8\logs\fn8-update.log`, or to stderr with `--console`.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use fn8_update::cli::{Job, USAGE, parse_args};
use fn8_update::layout::Layout;
use fn8_update::manifest::{VersionInfo, utc_now};
use fn8_update::paths::Paths;
use fn8_update::update::{self, UpdateOutcome, UpdatePlan};
use fn8_update::{package, shortcut};

/// The log file name.
const LOG_FILE: &str = "fn8-update.log";
/// A log larger than this moves to `fn8-update.1.log` at the start.
const LOG_LIMIT: u64 = 1_000_000;
/// Exit code: the new version failed and the old one runs again.
const EXIT_ROLLED_BACK: u8 = 3;
/// Exit code: fn8 did not exit, nothing changed.
const EXIT_NOT_REPLACED: u8 = 4;

fn main() -> ExitCode {
    let args = match parse_args(std::env::args().skip(1)) {
        Ok(args) => args,
        Err(message) => {
            attach_parent_console();
            eprintln!("fn8-update: {message}");
            return ExitCode::from(2);
        }
    };
    if args.console || args.job == Job::Help {
        attach_parent_console();
    }
    if args.job == Job::Help {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let Some(paths) = Paths::from_env(|name| std::env::var_os(name).map(PathBuf::from)) else {
        eprintln!("fn8-update: LOCALAPPDATA is not set");
        return ExitCode::FAILURE;
    };
    init_log(args.console, &paths.logs);
    match run(args.job, &paths) {
        Ok(code) => code,
        Err(message) => {
            tracing::error!("{message}");
            ExitCode::FAILURE
        }
    }
}

fn run(job: Job, paths: &Paths) -> Result<ExitCode, String> {
    let layout = Layout::new(&paths.install_root);
    match job {
        Job::Help => unreachable!("--help returns before the log starts"),
        Job::Check => {
            let result = update::check(&layout, &paths.updates);
            println!(
                "{}",
                serde_json::to_string(&result).map_err(|e| e.to_string())?
            );
        }
        Job::Pack {
            dir,
            version,
            sha,
            notes_file,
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
            let info = VersionInfo {
                version,
                sha,
                built_at: utc_now(),
            };
            let manifest =
                package::write_manifest(&dir, &info, notes).map_err(|e| e.to_string())?;
            tracing::info!(
                "manifest of {} with {} files written in {}",
                info.package_name(),
                manifest.files.len(),
                dir.display()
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

/// The log: stderr with `--console`, else `fn8-update.log` in `dir` (appended; a log over
/// [`LOG_LIMIT`] moves to `fn8-update.1.log` first). Without a log folder the log is lost.
fn init_log(console: bool, dir: &Path) {
    let builder = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .with_target(false);
    if console {
        builder.with_writer(std::io::stderr).init();
        return;
    }
    if std::fs::create_dir_all(dir).is_err() {
        builder.with_writer(std::io::sink).init();
        return;
    }
    let log = dir.join(LOG_FILE);
    if std::fs::metadata(&log).is_ok_and(|m| m.len() > LOG_LIMIT) {
        let _ = std::fs::rename(&log, dir.join("fn8-update.1.log"));
    }
    builder
        .with_ansi(false)
        .with_writer(tracing_appender::rolling::never(dir, LOG_FILE))
        .init();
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
