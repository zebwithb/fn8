//! Where the lines of `fn8.exe` go.
//!
//! With `--console` (the integrator service and the tests), each line goes to stdout and the
//! `tracing` messages go to stderr, as in the console test build. Without it (the release
//! build has no console window), both go to the log file `%LOCALAPPDATA%\fn8\logs\fn8.log`.
//! Each start moves the older logs one place: fn8 keeps [`KEEP_LOGS`] files.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// The number of log files that fn8 keeps: `fn8.log` and `fn8.1.log` to `fn8.4.log`.
pub const KEEP_LOGS: usize = 5;
/// The file name of the current log.
pub const LOG_FILE: &str = "fn8.log";
/// Environment variable with another log folder (tests).
pub const LOG_DIR_ENV: &str = "FN8_LOG_DIR";

/// True while the lines go to stdout. Library tests and `--help` print to stdout.
static CONSOLE: AtomicBool = AtomicBool::new(true);

/// Writes one program line: to stdout with `--console`, else to the log file.
pub fn line(args: fmt::Arguments<'_>) {
    if CONSOLE.load(Ordering::Relaxed) {
        println!("{args}");
    } else {
        tracing::info!("{args}");
    }
}

/// Writes one program line through [`line`], with the arguments of `println!`.
macro_rules! say {
    ($($arg:tt)*) => {
        $crate::out::line(format_args!($($arg)*))
    };
}
pub(crate) use say;

/// Sends the program lines and the `tracing` messages to the console (`console` true) or to
/// the log file in `log_dir`. Call it once, after the one-copy lock: a second copy must not
/// move the log of the running copy.
///
/// When the log folder cannot be made, the messages are lost: fn8 runs on without a log.
pub fn init(console: bool, log_dir: Option<&Path>) {
    let builder = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .with_target(false);
    if console {
        CONSOLE.store(true, Ordering::Relaxed);
        builder.with_writer(io::stderr).init();
        return;
    }
    CONSOLE.store(false, Ordering::Relaxed);
    match log_dir.map(open_log) {
        Some(Ok(appender)) => builder.with_ansi(false).with_writer(appender).init(),
        _ => builder.with_writer(io::sink).init(),
    }
}

/// The log folder: [`LOG_DIR_ENV`], else `%LOCALAPPDATA%\fn8\logs`.
pub fn log_dir(env: impl Fn(&str) -> Option<PathBuf>) -> Option<PathBuf> {
    env(LOG_DIR_ENV).or_else(|| env("LOCALAPPDATA").map(|dir| dir.join("fn8").join("logs")))
}

/// Makes the folder, moves the older logs and opens a new `fn8.log`.
fn open_log(dir: &Path) -> io::Result<tracing_appender::rolling::RollingFileAppender> {
    std::fs::create_dir_all(dir)?;
    rotate_logs(dir, KEEP_LOGS)?;
    Ok(tracing_appender::rolling::never(dir, LOG_FILE))
}

/// The name of log number `index`: 0 is `fn8.log`, 1 is `fn8.1.log`.
fn log_name(index: usize) -> String {
    match index {
        0 => LOG_FILE.to_owned(),
        n => format!("fn8.{n}.log"),
    }
}

/// Deletes the oldest log and renames each other log to the next number, so `fn8.log` is
/// free and at most `keep - 1` older logs stay.
pub fn rotate_logs(dir: &Path, keep: usize) -> io::Result<()> {
    let oldest = dir.join(log_name(keep.saturating_sub(1)));
    match std::fs::remove_file(&oldest) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    for index in (0..keep.saturating_sub(1)).rev() {
        let from = dir.join(log_name(index));
        if from.is_file() {
            std::fs::rename(&from, dir.join(log_name(index + 1)))?;
        }
    }
    Ok(())
}

/// With a program that has no console window: joins the console of the program that
/// started fn8 (a terminal), so `--console` and `--help` print there. Does nothing when
/// stdout already goes somewhere (a pipe, a file or a console).
#[cfg(windows)]
pub fn attach_parent_console() {
    use windows::Win32::System::Console::{
        ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_OUTPUT_HANDLE,
    };
    // SAFETY: reads a handle of this process; no memory is passed.
    let stdout = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
    if stdout.is_ok_and(|handle| !handle.is_invalid() && !handle.0.is_null()) {
        return;
    }
    // SAFETY: joins the console of the parent process, if it has one. A failure (no parent
    // console) leaves the process without a console, which is the normal case.
    let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn each_start_keeps_the_last_five_logs() {
        let dir = tempfile::tempdir().unwrap();
        for start in 0..8 {
            rotate_logs(dir.path(), KEEP_LOGS).unwrap();
            std::fs::write(dir.path().join(LOG_FILE), format!("start {start}")).unwrap();
        }
        assert_eq!(
            names(dir.path()),
            [
                "fn8.1.log",
                "fn8.2.log",
                "fn8.3.log",
                "fn8.4.log",
                "fn8.log"
            ]
        );
        assert_eq!(
            std::fs::read_to_string(dir.path().join("fn8.log")).unwrap(),
            "start 7"
        );
        assert_eq!(
            std::fs::read_to_string(dir.path().join("fn8.4.log")).unwrap(),
            "start 3"
        );
    }

    #[test]
    fn the_log_folder_is_under_localappdata_unless_overridden() {
        let env = |name: &str| (name == "LOCALAPPDATA").then(|| PathBuf::from(r"C:\L"));
        assert_eq!(log_dir(env), Some(PathBuf::from(r"C:\L\fn8\logs")));
        let env = |name: &str| match name {
            LOG_DIR_ENV => Some(PathBuf::from(r"C:\T")),
            _ => Some(PathBuf::from(r"C:\L")),
        };
        assert_eq!(log_dir(env), Some(PathBuf::from(r"C:\T")));
    }
}
