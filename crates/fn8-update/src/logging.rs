//! The log of `fn8-update.exe` and `fn8-setup.exe`.

use std::path::Path;

/// The log file name.
pub const LOG_FILE: &str = "fn8-update.log";
/// A log larger than this moves to `fn8-update.1.log` at the start.
pub const LOG_LIMIT: u64 = 1_000_000;

/// Starts the log: stderr with `console`, else `fn8-update.log` in `dir` (appended; a log
/// over [`LOG_LIMIT`] moves to `fn8-update.1.log` first). Without a log folder the log is
/// lost.
pub fn init(console: bool, dir: &Path) {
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
