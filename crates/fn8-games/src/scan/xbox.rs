//! The Xbox app: `<drive>:\XboxGames` on each fixed drive, and the folders that the hidden file
//! `<drive>:\.GamingRoot` names, are library folders. A game is a folder in one of them with
//! `Content\MicrosoftGame.config`. Its name is the attribute `DefaultDisplayName` of the
//! element `ShellVisuals`, unless it is a resource reference (`ms-resource:...`).

use std::path::{Path, PathBuf};

use windows::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
use windows::core::PCWSTR;

use super::{Found, Source, new_game};
use crate::paths;
use crate::reg::to_wide;

/// `GetDriveTypeW` result for a fixed drive.
const DRIVE_FIXED: u32 = 3;
/// The largest `.GamingRoot` file that the scan reads.
const MAX_GAMING_ROOT_BYTES: u64 = 64 * 1024;
/// The largest `MicrosoftGame.config` that the scan reads.
const MAX_CONFIG_BYTES: u64 = 1024 * 1024;

/// The name of the game in a `MicrosoftGame.config`, or `None`.
pub(crate) fn display_name(config: &str) -> Option<String> {
    let text = strip_comments(config);
    let mut rest = text.as_str();
    while let Some(at) = rest.find("<ShellVisuals") {
        let after = &rest[at + "<ShellVisuals".len()..];
        if after.starts_with(|ch: char| ch.is_whitespace() || ch == '/' || ch == '>') {
            let name = attribute(after, "DefaultDisplayName")?;
            let name = name.trim();
            // `get`: a name can have a character that is not ASCII at this byte.
            let is_resource = name
                .get(..11)
                .is_some_and(|start| start.eq_ignore_ascii_case("ms-resource"));
            return (!name.is_empty() && !is_resource).then(|| name.to_owned());
        }
        rest = after;
    }
    None
}

/// `text` without `<!-- -->` comments.
fn strip_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("<!--") {
        out.push_str(&rest[..start]);
        match rest[start..].find("-->") {
            Some(end) => rest = &rest[start + end + 3..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

/// The value of attribute `wanted` in the tag that `tag` starts (the text after the element
/// name, up to and past the closing `>`).
fn attribute(tag: &str, wanted: &str) -> Option<String> {
    let mut chars = tag.char_indices().peekable();
    loop {
        while chars.next_if(|&(_, ch)| ch.is_whitespace()).is_some() {}
        let &(start, first) = chars.peek()?;
        if first == '>' || first == '/' {
            return None;
        }
        let mut end = start;
        while let Some(&(at, ch)) = chars.peek() {
            if ch == '=' || ch.is_whitespace() || ch == '>' {
                break;
            }
            end = at + ch.len_utf8();
            chars.next();
        }
        let name = &tag[start..end];
        while chars.next_if(|&(_, ch)| ch.is_whitespace()).is_some() {}
        chars.next_if(|&(_, ch)| ch == '=')?;
        while chars.next_if(|&(_, ch)| ch.is_whitespace()).is_some() {}
        let (_, quote) = chars.next().filter(|&(_, ch)| ch == '"' || ch == '\'')?;
        let mut value = String::new();
        loop {
            let (_, ch) = chars.next()?;
            if ch == quote {
                break;
            }
            value.push(ch);
        }
        if name == wanted {
            return Some(decode_entities(&value));
        }
    }
}

/// Replaces the XML entities `&amp;`, `&lt;`, `&gt;`, `&quot;`, `&apos;` and `&#...;`.
fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        let Some(end) = tail.find(';') else {
            out.push_str(tail);
            return out;
        };
        let entity = &tail[1..end];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => entity
                .strip_prefix("#x")
                .map(|hex| u32::from_str_radix(hex, 16))
                .or_else(|| entity.strip_prefix('#').map(str::parse::<u32>))
                .and_then(Result::ok)
                .and_then(char::from_u32),
        };
        match decoded {
            Some(ch) => out.push(ch),
            None => out.push_str(&tail[..=end]),
        }
        rest = &tail[end + 1..];
    }
    out.push_str(rest);
    out
}

/// The folders that a `.GamingRoot` file names, relative to its drive root. The format: the
/// bytes `RGBX`, a 32-bit count, then UTF-16 paths that each end with a null. A path that is
/// absolute or goes up (`..`) is left out. Another format gives no folders.
pub(crate) fn gaming_root_folders(data: &[u8]) -> Vec<String> {
    if data.len() < 10 || &data[..4] != b"RGBX" {
        return Vec::new();
    }
    let mut folders: Vec<String> = Vec::new();
    for part in utf16_le(&data[8..]).split('\0') {
        let folder = part.trim().replace('/', "\\").trim_matches('\\').to_owned();
        let bad = folder.is_empty()
            || folder.contains(':')
            || folder.split('\\').any(|step| step == "..")
            || folder
                .chars()
                .any(|ch| ch.is_control() || matches!(ch, '<' | '>' | '"' | '|' | '?' | '*'));
        if !bad
            && !folders
                .iter()
                .any(|known| known.eq_ignore_ascii_case(&folder))
        {
            folders.push(folder);
        }
    }
    folders
}

/// The games of one library folder. The library folder itself goes into the result.
pub(crate) fn library(folder: &Path) -> Found {
    let mut found = Found {
        libraries: vec![folder.to_path_buf()],
        ..Found::default()
    };
    let Ok(entries) = std::fs::read_dir(folder) else {
        return found;
    };
    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.path())
        .collect();
    dirs.sort();
    for dir in dirs {
        let config = dir.join("Content").join("MicrosoftGame.config");
        let Some(text) = read_config(&config) else {
            continue;
        };
        let name = display_name(&text).unwrap_or_default();
        let folder_text = dir.to_string_lossy();
        found.games.extend(new_game(
            format!("xbox:{}", paths::normalize(&folder_text)),
            &name,
            &folder_text,
            Source::Xbox,
            &|path: &Path| path.is_dir(),
        ));
    }
    found
}

/// Reads a `MicrosoftGame.config` as text (UTF-8, or UTF-16 with a byte order mark).
fn read_config(path: &Path) -> Option<String> {
    let size = std::fs::metadata(path)
        .ok()
        .filter(|meta| meta.is_file())?
        .len();
    if size > MAX_CONFIG_BYTES {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    Some(match bytes.as_slice() {
        [0xFF, 0xFE, rest @ ..] => utf16_le(rest),
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        all => String::from_utf8_lossy(all).into_owned(),
    })
}

/// Decodes UTF-16 little-endian bytes. An odd last byte is ignored.
fn utf16_le(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&pair| u16::from_le_bytes(pair))
        .collect();
    String::from_utf16_lossy(&units)
}

/// The library folders of each fixed drive, then their games.
pub(crate) fn read() -> Found {
    let mut found = Found::default();
    let mut seen: Vec<String> = Vec::new();
    for root in fixed_drives() {
        let mut candidates = vec![root.join("XboxGames")];
        let marker = root.join(".GamingRoot");
        let small = std::fs::metadata(&marker)
            .is_ok_and(|meta| meta.is_file() && meta.len() <= MAX_GAMING_ROOT_BYTES);
        if small && let Ok(data) = std::fs::read(&marker) {
            candidates.extend(
                gaming_root_folders(&data)
                    .iter()
                    .map(|folder| root.join(folder)),
            );
        }
        for folder in candidates {
            let key = paths::normalize(&folder.to_string_lossy());
            if folder.is_dir() && !seen.contains(&key) {
                seen.push(key);
                let part = library(&folder);
                found.games.extend(part.games);
                found.libraries.extend(part.libraries);
            }
        }
    }
    found
}

/// The root folders of the fixed drives (`C:\`, `D:\`, ...).
fn fixed_drives() -> Vec<PathBuf> {
    // SAFETY: `GetLogicalDrives` takes no input and only reads a bit mask.
    let mask = unsafe { GetLogicalDrives() };
    (0u8..26)
        .filter(|bit| mask & (1 << bit) != 0)
        .map(|bit| format!("{}:\\", char::from(b'A' + bit)))
        .filter(|root| {
            let wide = to_wide(root);
            // SAFETY: `wide` is a null-terminated UTF-16 string that outlives the call.
            unsafe { GetDriveTypeW(PCWSTR(wide.as_ptr())) == DRIVE_FIXED }
        })
        .map(PathBuf::from)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONFIG: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<Game configVersion="1">
  <!-- <ShellVisuals DefaultDisplayName="In a comment"/> -->
  <Identity Name="Contoso.Game" Publisher="CN=Contoso" Version="1.0.0.0"/>
  <ShellVisualsExtra DefaultDisplayName="Not this one"/>
  <ShellVisuals DefaultDisplayName="Halo: The Master Chief Collection &amp; More"
                PublisherDisplayName='Contoso' Square150x150Logo="Logo.png"/>
</Game>"#;

    #[test]
    fn display_name_reads_shell_visuals_and_refuses_resource_names() {
        assert_eq!(
            display_name(CONFIG).as_deref(),
            Some("Halo: The Master Chief Collection & More")
        );
        let resource = r#"<Game><ShellVisuals DefaultDisplayName="ms-resource:ApplicationDisplayName" /></Game>"#;
        assert_eq!(display_name(resource), None);
        assert_eq!(display_name("<Game></Game>"), None);
        assert_eq!(
            display_name("<Game><ShellVisuals Other=\"x\"/></Game>"),
            None
        );
        // A character of 2 bytes at byte 10 and 11: no cut inside it.
        assert_eq!(
            display_name("<Game><ShellVisuals DefaultDisplayName=\"Dishonored® 2\"/></Game>")
                .as_deref(),
            Some("Dishonored® 2")
        );
        assert_eq!(decode_entities("a&#38;b&#x26;c&bad;"), "a&b&c&bad;");
    }

    #[test]
    fn gaming_root_names_relative_folders_only() {
        let mut data = b"RGBX".to_vec();
        data.extend(3u32.to_le_bytes());
        for folder in ["XboxGames", "Games\\Xbox", "..\\Windows", "C:\\Other"] {
            data.extend(folder.encode_utf16().flat_map(u16::to_le_bytes));
            data.extend([0, 0]);
        }
        assert_eq!(gaming_root_folders(&data), ["XboxGames", r"Games\Xbox"]);
        assert!(gaming_root_folders(b"NOPE1234abcd").is_empty());
        assert!(gaming_root_folders(b"RGB").is_empty());
    }

    #[test]
    fn library_finds_folders_with_a_game_config_only() {
        let dir = tempfile::tempdir().unwrap();
        let lib = dir.path().join("XboxGames");
        let halo = lib.join("Halo MCC").join("Content");
        std::fs::create_dir_all(&halo).unwrap();
        std::fs::write(halo.join("MicrosoftGame.config"), CONFIG).unwrap();
        let named_by_folder = lib.join("Forza").join("Content");
        std::fs::create_dir_all(&named_by_folder).unwrap();
        let mut utf16 = vec![0xFF, 0xFE];
        utf16.extend(
            r#"<Game><ShellVisuals DefaultDisplayName="ms-resource:Name"/></Game>"#
                .encode_utf16()
                .flat_map(u16::to_le_bytes),
        );
        std::fs::write(named_by_folder.join("MicrosoftGame.config"), utf16).unwrap();
        std::fs::create_dir_all(lib.join("GameSave")).unwrap();

        let found = library(&lib);
        let names: Vec<&str> = found.games.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(names, ["Forza", "Halo The Master Chief Collection & More"]);
        assert_eq!(found.games[1].folder, lib.join("Halo MCC"));
        assert_eq!(found.libraries, [lib]);
    }
}
