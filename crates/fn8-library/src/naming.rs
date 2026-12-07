//! Windows-safe clip file names and collision handling.

use std::path::{Path, PathBuf};

/// Fallback folder and prefix name used when a game name is empty after sanitization.
const FALLBACK_GAME_NAME: &str = "Unknown";

/// Maximum number of characters kept for a sanitized game or file stem.
const MAX_STEM_CHARS: usize = 120;

/// The folder of the list `Highlights` in the clip folder: `<clip folder>\Highlights\`
/// (`design/v2/spec.md` section 20.5). It is never the folder of a game.
pub const HIGHLIGHTS_FOLDER: &str = "Highlights";

/// The end that the folder of a game gets when its name would be [`HIGHLIGHTS_FOLDER`]: the
/// game `Highlights` saves to `<clip folder>\Highlights (game)\`.
const GAME_FOLDER_MARK: &str = " (game)";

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
/// The folder [`HIGHLIGHTS_FOLDER`] belongs to the list `Highlights`. Thus a game whose name is
/// `Highlights` (any letter case), followed by ` (game)` 0 or more times, gets one more
/// ` (game)` in its folder name: the game `Highlights` saves to
/// `<root>\Highlights (game)\Highlights YYYY-MM-DD HH-MM-SS.mp4`. The scan reads the folder
/// back to the same game.
///
/// If a file already exists at the path, ` (2)`, ` (3)`, and so on are appended before `.mp4`.
pub fn clip_path(root: &Path, game: &str, stamp: LocalStamp) -> PathBuf {
    let game_name = game_name(game);
    stamped_path(&root.join(game_folder(&game_name)), &game_name, stamp)
}

/// Computes the path for a new clip of the list `Highlights`:
/// `<root>\Highlights\<Game> YYYY-MM-DD HH-MM-SS.mp4`, with the name rules and the collision
/// rule of [`clip_path`].
pub fn highlight_path(root: &Path, game: &str, stamp: LocalStamp) -> PathBuf {
    stamped_path(&root.join(HIGHLIGHTS_FOLDER), &game_name(game), stamp)
}

/// The sanitized game name, or `Unknown` when nothing is left of it.
fn game_name(game: &str) -> String {
    let sanitized = sanitize_name(game);
    if sanitized.is_empty() {
        FALLBACK_GAME_NAME.to_owned()
    } else {
        sanitized
    }
}

/// `<dir>\<game_name> YYYY-MM-DD HH-MM-SS.mp4`, with ` (2)`, ` (3)`, ... when the name is taken.
fn stamped_path(dir: &Path, game_name: &str, stamp: LocalStamp) -> PathBuf {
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

/// How many times `name` is `Highlights` followed by [`GAME_FOLDER_MARK`], or `None` when it
/// has another form. `Highlights` gives 0, `Highlights (game)` gives 1.
fn highlights_marks(name: &str) -> Option<usize> {
    let mut rest = name;
    let mut count = 0;
    while let Some(shorter) = rest.strip_suffix(GAME_FOLDER_MARK) {
        rest = shorter;
        count += 1;
    }
    rest.eq_ignore_ascii_case(HIGHLIGHTS_FOLDER)
        .then_some(count)
}

/// The folder name of the game with the sanitized name `game_name` (see [`clip_path`]).
pub(crate) fn game_folder(game_name: &str) -> String {
    match highlights_marks(game_name) {
        Some(_) => format!("{game_name}{GAME_FOLDER_MARK}"),
        None => game_name.to_owned(),
    }
}

/// The folder name for the game `game` as [`clip_path`] makes it: sanitized, `Unknown` when
/// empty, and with the mark of a game named `Highlights`.
pub(crate) fn game_folder_for(game: &str) -> String {
    game_folder(&game_name(game))
}

/// The game of a folder directly in the clip folder, or `None` for the folder of the list
/// `Highlights` (any letter case). The reverse of [`game_folder`].
pub(crate) fn game_of_folder(folder: &str) -> Option<String> {
    match highlights_marks(folder) {
        Some(0) => None,
        Some(_) => Some(folder[..folder.len() - GAME_FOLDER_MARK.len()].to_owned()),
        None => Some(folder.to_owned()),
    }
}

/// The game in the file name of a clip, `<Game> YYYY-MM-DD HH-MM-SS.mp4` with an optional
/// ` (N)` before `.mp4`, or `Unknown` when the name does not have this form.
pub(crate) fn game_of_file_name(path: &Path) -> String {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let stem = strip_counter(stem);
    // ` YYYY-MM-DD HH-MM-SS`: 20 ASCII characters.
    const PATTERN: &[u8; 20] = b" 0000-00-00 00-00-00";
    let Some(split) = stem.len().checked_sub(PATTERN.len()) else {
        return FALLBACK_GAME_NAME.to_owned();
    };
    let fits = stem.is_char_boundary(split)
        && stem.as_bytes()[split..]
            .iter()
            .zip(PATTERN)
            .all(|(&ch, &want)| match want {
                b'0' => ch.is_ascii_digit(),
                other => ch == other,
            });
    let game = stem[..if fits { split } else { 0 }].trim();
    if fits && !game.is_empty() {
        game.to_owned()
    } else {
        FALLBACK_GAME_NAME.to_owned()
    }
}

/// `stem` without an end ` (N)` (N: 1 or more digits).
fn strip_counter(stem: &str) -> &str {
    stem.strip_suffix(')')
        .and_then(|s| s.rsplit_once(" ("))
        .filter(|(_, n)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        .map_or(stem, |(head, _)| head)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_of_a_game_named_highlights_reads_back_to_the_same_game() {
        for game in ["Highlights", "highlights", "Highlights (game)", "Valorant"] {
            let folder = game_folder(game);
            assert_ne!(game_of_folder(&folder), None, "{game} is not the list");
            assert_eq!(game_of_folder(&folder).as_deref(), Some(game));
        }
        assert_eq!(game_folder("Highlights"), "Highlights (game)");
        assert_eq!(game_of_folder("Highlights"), None);
        assert_eq!(game_of_folder("HIGHLIGHTS"), None);
    }

    #[test]
    fn the_game_comes_from_the_file_name() {
        let game = |name: &str| game_of_file_name(Path::new(name));
        assert_eq!(game("Valorant 2026-12-07 21-30-05.mp4"), "Valorant");
        assert_eq!(
            game("Overwatch 2 2026-12-07 21-30-05 (2).mp4"),
            "Overwatch 2"
        );
        assert_eq!(game("Highlights 2026-12-07 21-30-05.mp4"), "Highlights");
        assert_eq!(game(" 2026-12-07 21-30-05.mp4"), "Unknown");
        assert_eq!(game("2026-12-07 21-30-05.mp4"), "Unknown");
        assert_eq!(game("my best ace.mp4"), "Unknown");
        assert_eq!(game("Valorant 2026-12-07 21-30.mp4"), "Unknown");
        assert_eq!(game("Valorant 2026-12-07 21-30-0x.mp4"), "Unknown");
        assert_eq!(game("Ünïcödé 2026-12-07 21-30-05.mp4"), "Ünïcödé");
    }
}
