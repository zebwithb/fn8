//! The log of `fn8-ui.exe`: `fn8-ui.log` in the log folder of the recorder
//! (`fn8_types::logs::log_dir`), with the same rotation: each start keeps the last
//! `fn8_types::logs::KEEP_LOGS` files. The release build has no console, so before this log
//! the errors of the export queue, the updater screen and the subtitles were lost. With a
//! console (the debug build, or a start from a terminal with stderr), the messages also go to
//! stderr.

use std::io;
use std::path::{Path, PathBuf};

use fn8_types::logs::{KEEP_LOGS, log_dir, log_name, rotate_logs};
use tracing_appender::rolling::RollingFileAppender;
use tracing_subscriber::fmt::writer::{BoxMakeWriter, MakeWriterExt};

/// The base name of the logs of the app: `fn8-ui.log`, `fn8-ui.1.log` and so on.
pub const LOG_BASE: &str = "fn8-ui";

/// The log folder of fn8 for this user: `FN8_LOG_DIR`, else `%LOCALAPPDATA%\fn8\logs`.
pub fn folder() -> Option<PathBuf> {
    log_dir(|name| std::env::var_os(name).map(PathBuf::from))
}

/// Makes `dir`, moves the older logs of the app one place and opens a new `fn8-ui.log`.
pub fn open(dir: &Path) -> io::Result<RollingFileAppender> {
    std::fs::create_dir_all(dir)?;
    rotate_logs(dir, LOG_BASE, KEEP_LOGS)?;
    Ok(tracing_appender::rolling::never(dir, log_name(LOG_BASE, 0)))
}

/// Starts the log of the app: the file `fn8-ui.log`, and stderr when the process has one.
/// Call it once, after the one-copy guard: a second copy must not move the log of the running
/// copy (it calls [`init_stderr`]). Without a log folder, only stderr gets the messages.
pub fn init() {
    let file = folder().map(|dir| open(&dir));
    let stderr = has_stderr();
    let writer = match file {
        Some(Ok(file)) if stderr => BoxMakeWriter::new(file.and(io::stderr)),
        Some(Ok(file)) => BoxMakeWriter::new(file),
        _ => BoxMakeWriter::new(io::stderr),
    };
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .with_ansi(false)
        .with_writer(writer)
        .init();
}

/// Starts a log on stderr only: for a second copy of the app, which exits at once.
pub fn init_stderr() {
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .with_writer(io::stderr)
        .init();
}

/// True when the process has a stderr handle (a console, a pipe or a file).
fn has_stderr() -> bool {
    use windows::Win32::System::Console::{GetStdHandle, STD_ERROR_HANDLE};
    // SAFETY: reads a handle of this process; no memory is passed.
    let handle = unsafe { GetStdHandle(STD_ERROR_HANDLE) };
    handle.is_ok_and(|handle| !handle.is_invalid() && !handle.0.is_null())
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    #[test]
    fn after_six_starts_five_app_logs_remain() {
        let dir = tempfile::tempdir().unwrap();
        // A log of the recorder in the same folder stays as it is.
        std::fs::write(dir.path().join("fn8.log"), "recorder").unwrap();
        for start in 0..6 {
            let mut log = open(dir.path()).unwrap();
            writeln!(log, "start {start}").unwrap();
            log.flush().unwrap();
        }
        let mut names: Vec<String> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        let app_logs = names.iter().filter(|n| n.starts_with("fn8-ui")).count();
        assert_eq!(app_logs, 5, "{names:?}");
        assert_eq!(
            names,
            [
                "fn8-ui.1.log",
                "fn8-ui.2.log",
                "fn8-ui.3.log",
                "fn8-ui.4.log",
                "fn8-ui.log",
                "fn8.log"
            ]
        );
        let read = |name: &str| std::fs::read_to_string(dir.path().join(name)).unwrap();
        assert_eq!(read("fn8-ui.log"), "start 5\n");
        assert_eq!(read("fn8-ui.4.log"), "start 1\n");
        assert_eq!(read("fn8.log"), "recorder");
    }
}
