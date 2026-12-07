//! Where the lines of `fn8.exe` go.
//!
//! With `--console` (the integrator service and the tests), each line goes to stdout and the
//! `tracing` messages go to stderr, as in the console test build. Without it (the release
//! build has no console window), both go to the log file `%LOCALAPPDATA%\fn8\logs\fn8.log`
//! (`fn8_types::logs::log_dir`). Each start moves the older logs one place: fn8 keeps
//! `fn8_types::logs::KEEP_LOGS` files.

use std::fmt;
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use fn8_types::logs::{KEEP_LOGS, rotate_logs};

/// The base name of the logs of `fn8.exe`: `fn8.log`, `fn8.1.log` and so on.
pub const LOG_BASE: &str = "fn8";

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

/// Makes the folder, moves the older logs and opens a new `fn8.log`.
fn open_log(dir: &Path) -> io::Result<tracing_appender::rolling::RollingFileAppender> {
    std::fs::create_dir_all(dir)?;
    rotate_logs(dir, LOG_BASE, KEEP_LOGS)?;
    Ok(tracing_appender::rolling::never(
        dir,
        fn8_types::logs::log_name(LOG_BASE, 0),
    ))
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
