//! Path compares of `docs/games.md`: no case, `/` equal to `\`, no `\\?\` prefix, and a match
//! only at a folder border (`d:\games\ab` is not below `d:\games\a`).

use std::path::PathBuf;

/// The compare form of a Windows path: lowercase, `\` separators, no `\\?\` prefix, no quotes,
/// no repeated and no trailing `\`. A drive root becomes `c:`. An empty or blank path gives an
/// empty string.
pub fn normalize(path: &str) -> String {
    let plain = strip_verbatim(&path.trim().trim_matches('"').replace('/', "\\"));
    let unc = plain.starts_with(r"\\");
    let mut out = String::with_capacity(plain.len());
    let mut after_separator = unc;
    if unc {
        out.push_str(r"\\");
    }
    for ch in plain.chars().skip(if unc { 2 } else { 0 }) {
        if ch == '\\' {
            if !after_separator {
                out.push('\\');
            }
            after_separator = true;
        } else {
            out.extend(ch.to_lowercase());
            after_separator = false;
        }
    }
    let keep = if unc { 2 } else { 0 };
    while out.len() > keep && out.ends_with('\\') {
        out.pop();
    }
    if out == r"\\" { String::new() } else { out }
}

/// The display form of a path: `\` separators, no `\\?\` prefix, no quotes and no trailing `\`
/// (a drive root keeps its `\`). The case stays.
pub fn clean(path: &str) -> PathBuf {
    let plain = strip_verbatim(&path.trim().trim_matches('"').replace('/', "\\"));
    let mut text = plain.trim_end_matches('\\').to_owned();
    if text.len() == 2 && text.ends_with(':') {
        text.push('\\');
    }
    PathBuf::from(text)
}

/// Removes a `\\?\` or `\\?\UNC\` prefix. The input has `\` separators.
fn strip_verbatim(path: &str) -> String {
    if let Some(rest) = path.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = path.strip_prefix(r"\\?\") {
        rest.to_owned()
    } else {
        path.to_owned()
    }
}

/// True if the normalized `path` is equal to the normalized `folder` or below it, at a folder
/// border.
pub fn is_within(path: &str, folder: &str) -> bool {
    !folder.is_empty()
        && path.starts_with(folder)
        && (path.len() == folder.len() || path.as_bytes()[folder.len()] == b'\\')
}

/// The folders above the normalized `path`, the deepest first: `c:\a\b.exe` gives `c:\a`, `c:`.
pub fn ancestors(path: &str) -> impl Iterator<Item = &str> {
    path.rmatch_indices('\\')
        .map(move |(at, _)| &path[..at])
        .filter(|folder| !folder.is_empty() && !folder.ends_with('\\'))
}

/// True for an absolute path: `C:\...`, `C:/...` or a network path `\\server\...`.
pub fn is_absolute(path: &str) -> bool {
    let plain = strip_verbatim(&path.trim().replace('/', "\\"));
    let bytes = plain.as_bytes();
    plain.starts_with(r"\\")
        || (bytes.len() >= 3
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && bytes[2] == b'\\')
}

/// True for a normalized drive root (`c:`) or an empty path.
pub fn is_drive_root(normalized: &str) -> bool {
    let bytes = normalized.as_bytes();
    normalized.is_empty()
        || (bytes.len() == 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':')
}

/// The last part of a path (`C:\Games\Celeste` gives `Celeste`), with `\` or `/` separators.
pub fn last_part(path: &str) -> &str {
    path.trim()
        .trim_end_matches(['\\', '/'])
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or("")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_ignores_case_slashes_prefix_and_trailing_separators() {
        assert_eq!(
            normalize("C:/Riot Games/VALORANT/live"),
            r"c:\riot games\valorant\live"
        );
        assert_eq!(normalize(r"\\?\D:\Games\Celeste\"), r"d:\games\celeste");
        assert_eq!(normalize(r"D:\\Games\\\Celeste"), r"d:\games\celeste");
        assert_eq!(normalize("\"E:\\Games\""), r"e:\games");
        assert_eq!(normalize(r"C:\"), "c:");
        assert_eq!(
            normalize(r"\\?\UNC\server\share\Games"),
            r"\\server\share\games"
        );
        assert_eq!(normalize("  "), "");
    }

    #[test]
    fn is_within_matches_only_at_a_folder_border() {
        assert!(is_within(r"d:\games\a\a.exe", r"d:\games\a"));
        assert!(is_within(r"d:\games\a", r"d:\games\a"));
        assert!(!is_within(r"d:\games\ab\ab.exe", r"d:\games\a"));
        assert!(!is_within(r"d:\games", r"d:\games\a"));
        assert!(!is_within(r"d:\games\a", ""));
    }

    #[test]
    fn ancestors_go_from_the_deepest_folder_to_the_drive() {
        let all: Vec<&str> = ancestors(r"c:\games\celeste\celeste.exe").collect();
        assert_eq!(all, [r"c:\games\celeste", r"c:\games", "c:"]);
        assert_eq!(ancestors("celeste.exe").count(), 0);
    }

    #[test]
    fn absolute_and_root_and_last_part() {
        assert!(is_absolute(r"D:\Games\Celeste"));
        assert!(is_absolute("D:/Games"));
        assert!(is_absolute(r"\\server\share"));
        assert!(!is_absolute("cs2.exe"));
        assert!(!is_absolute(r"Games\cs2.exe"));
        assert!(is_drive_root("d:"));
        assert!(!is_drive_root(r"d:\games"));
        assert_eq!(last_part(r"D:\Games\Celeste\"), "Celeste");
        assert_eq!(last_part("C:/Riot Games/VALORANT/live"), "live");
        assert_eq!(
            clean("C:/Riot Games/VALORANT/live/"),
            PathBuf::from(r"C:\Riot Games\VALORANT\live")
        );
        assert_eq!(clean("D:/"), PathBuf::from(r"D:\"));
    }
}
