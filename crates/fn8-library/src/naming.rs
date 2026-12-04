//! Windows-safe clip file names and collision handling.

use std::path::{Path, PathBuf};

/// Fallback folder and prefix name used when a game name is empty after sanitization.
const FALLBACK_GAME_NAME: &str = "Unknown";

/// Maximum number of characters kept for a sanitized game or file stem.
const MAX_STEM_CHARS: usize = 120;

/// Local wall-clock timestamp used to build a clip file name.
///
/// The caller obtains the local time and populates these fields.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LocalStamp {
    /// Four-digit calendar year (for example `2026`).
    pub year: u16,
    /// Month of the year (`1..=12`).
    pub month: u8,
    /// Day of the month (`1..=31`).
    pub day: u8,
    /// Hour of the day (`0..=23`).
    pub hour: u8,
    /// Minute of the hour (`0..=59`).
    pub minute: u8,
    /// Second of the minute (`0..=59`).
    pub second: u8,
}

/// Returns `true` if `ch` is forbidden in a Windows file or directory name.
fn is_forbidden_char(ch: char) -> bool {
    ch.is_control() || matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
}

/// Returns `true` if `name` matches a reserved Windows DOS device name.
///
/// Windows reserves `CON`, `PRN`, `AUX`, `NUL`, `COM1`–`COM9`, and `LPT1`–`LPT9`
/// case-insensitively, including when followed by an extension (for example `CON.mp4`).
fn is_windows_reserved(name: &str) -> bool {
    let before_dot = name.split('.').next().unwrap_or("").trim_end_matches(' ');
    let upper = before_dot.to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

/// Sanitizes a single Windows file or directory name component.
///
/// Removes `<>:"/\|?*` and control characters, trims leading spaces and trailing dots/spaces,
/// caps length at a safe limit, and prefixes reserved Windows device names with `_`.
/// Returns an empty string if no valid characters remain.
pub fn sanitize_name(raw: &str) -> String {
    let filtered: String = raw.chars().filter(|&ch| !is_forbidden_char(ch)).collect();
    let trimmed = filtered
        .trim_start_matches(' ')
        .trim_end_matches(['.', ' ']);

    let truncated: String = trimmed.chars().take(MAX_STEM_CHARS).collect();
    let cleaned = truncated.trim_end_matches(['.', ' ']);

    if cleaned.is_empty() {
        return String::new();
    }

    if is_windows_reserved(cleaned) {
        format!("_{cleaned}")
    } else {
        cleaned.to_owned()
    }
}

/// Computes the target path for a new clip: `<root>\<Game>\<Game> YYYY-MM-DD HH-MM-SS.mp4`.
///
/// Characters forbidden by Windows (`<>:"/\|?*` and control characters) are removed,
/// trailing dots and spaces are trimmed, and reserved device names (`CON`, `PRN`, `AUX`,
/// `NUL`, `COM1`..`COM9`, `LPT1`..`LPT9`) are prefixed with `_`.
///
/// If a file already exists at the path, ` (2)`, ` (3)`, and so on are appended before `.mp4`.
pub fn clip_path(root: &Path, game: &str, stamp: LocalStamp) -> PathBuf {
    let sanitized = sanitize_name(game);
    let game_name = if sanitized.is_empty() {
        FALLBACK_GAME_NAME
    } else {
        sanitized.as_str()
    };

    let dir = root.join(game_name);
    let base_stem = format!(
        "{game_name} {:04}-{:02}-{:02} {:02}-{:02}-{:02}",
        stamp.year, stamp.month, stamp.day, stamp.hour, stamp.minute, stamp.second
    );

    let first = dir.join(format!("{base_stem}.mp4"));
    if !first.exists() {
        return first;
    }

    for suffix in 2u32.. {
        let candidate = dir.join(format!("{base_stem} ({suffix}).mp4"));
        if !candidate.exists() {
            return candidate;
        }
    }

    // `u32::MAX` collisions in one second is unreachable in practice.
    dir.join(format!("{base_stem} (overflow).mp4"))
}
