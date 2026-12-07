//! The log folder and the log rotation that `fn8.exe` and `fn8-ui.exe` share.
//!
//! Each program writes `<base>.log` in [`log_dir`]. Each start moves the older logs one place:
//! `<base>.log` becomes `<base>.1.log`, and so on. A program keeps [`KEEP_LOGS`] files.

use std::io;
use std::path::{Path, PathBuf};

/// The number of log files that each program keeps: `<base>.log` and `<base>.1.log` to
/// `<base>.4.log`.
pub const KEEP_LOGS: usize = 5;
/// Environment variable with another log folder (tests).
pub const LOG_DIR_ENV: &str = "FN8_LOG_DIR";

/// The log folder: [`LOG_DIR_ENV`], else `%LOCALAPPDATA%\fn8\logs`. `env` reads one
/// environment variable.
pub fn log_dir(env: impl Fn(&str) -> Option<PathBuf>) -> Option<PathBuf> {
    env(LOG_DIR_ENV).or_else(|| env("LOCALAPPDATA").map(|dir| dir.join("fn8").join("logs")))
}

/// The name of log number `index` of the program `base`: 0 is `fn8.log`, 1 is `fn8.1.log`.
pub fn log_name(base: &str, index: usize) -> String {
    match index {
        0 => format!("{base}.log"),
        n => format!("{base}.{n}.log"),
    }
}

/// Deletes the oldest log of `base` and renames each other log to the next number, so
/// `<base>.log` is free and at most `keep - 1` older logs stay.
pub fn rotate_logs(dir: &Path, base: &str, keep: usize) -> io::Result<()> {
    let oldest = dir.join(log_name(base, keep.saturating_sub(1)));
    match std::fs::remove_file(&oldest) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    for index in (0..keep.saturating_sub(1)).rev() {
        let from = dir.join(log_name(base, index));
        if from.is_file() {
            std::fs::rename(&from, dir.join(log_name(base, index + 1)))?;
        }
    }
    Ok(())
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
    fn each_start_keeps_the_last_five_logs_of_each_program() {
        let dir = std::env::temp_dir().join(format!("fn8-types-logs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for start in 0..8 {
            rotate_logs(&dir, "fn8", KEEP_LOGS).unwrap();
            std::fs::write(dir.join("fn8.log"), format!("start {start}")).unwrap();
        }
        // The logs of another program stay.
        std::fs::write(dir.join("fn8-ui.log"), "ui").unwrap();
        rotate_logs(&dir, "fn8", KEEP_LOGS).unwrap();
        std::fs::write(dir.join("fn8.log"), "start 8").unwrap();
        let found = names(&dir);
        let content = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap();
        let (newest, oldest, ui) = (
            content("fn8.log"),
            content("fn8.4.log"),
            content("fn8-ui.log"),
        );
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(
            found,
            [
                "fn8-ui.log",
                "fn8.1.log",
                "fn8.2.log",
                "fn8.3.log",
                "fn8.4.log",
                "fn8.log"
            ]
        );
        assert_eq!(newest, "start 8");
        assert_eq!(oldest, "start 4");
        assert_eq!(ui, "ui");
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
