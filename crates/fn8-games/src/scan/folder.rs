//! The folders of `games.folders`: each one is a library folder, and each folder directly in
//! it is one game with the name of its folder.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

use super::{Found, Source, new_game};
use crate::paths;

/// True if the normalized entry of `games.folders` can be a library folder: not a drive root,
/// and not a folder that holds the Windows folder (`system_root`, for example `C:\Windows`).
pub(crate) fn usable(normalized: &str, system_root: Option<&str>) -> bool {
    !paths::is_drive_root(normalized)
        && system_root.is_none_or(|root| !paths::is_within(&paths::normalize(root), normalized))
}

/// The games below the entries of `games.folders`. An entry that is not [`usable`] is ignored
/// and logged once.
pub(crate) fn read(entries: &[PathBuf], system_root: Option<&str>) -> Found {
    static LOGGED: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Mutex::default);
    let mut found = Found::default();
    for entry in entries {
        let text = entry.to_string_lossy();
        let normalized = paths::normalize(&text);
        if !usable(&normalized, system_root) {
            let mut logged = LOGGED.lock().unwrap_or_else(|poison| poison.into_inner());
            if logged.insert(normalized) {
                tracing::info!(
                    "Games: a game folder in the settings is a drive root or holds Windows: fn8 ignores it."
                );
            }
            continue;
        }
        let library = paths::clean(&text);
        found.games.extend(games_in(&library));
        found.libraries.push(library);
    }
    found
}

/// One game for each folder directly in `library`. Hidden folders (a name that starts with a
/// dot) are left out.
fn games_in(library: &Path) -> Vec<super::Game> {
    let Ok(entries) = std::fs::read_dir(library) else {
        return Vec::new();
    };
    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| !n.starts_with('.'))
        })
        .collect();
    dirs.sort();
    dirs.iter()
        .filter_map(|dir| {
            let text = dir.to_string_lossy();
            new_game(
                format!("folder:{}", paths::normalize(&text)),
                paths::last_part(&text),
                &text,
                Source::Folder,
                &|path: &Path| path.is_dir(),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_folder_in_a_library_is_a_game_and_roots_are_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let lib = dir.path().join("Games");
        std::fs::create_dir_all(lib.join("Celeste")).unwrap();
        std::fs::create_dir_all(lib.join("F.E.A.R.")).unwrap();
        std::fs::create_dir_all(lib.join(".cache")).unwrap();
        std::fs::write(lib.join("readme.txt"), "x").unwrap();

        let entries = vec![
            lib.clone(),
            PathBuf::from(r"C:\"),
            PathBuf::from(r"C:\Windows"),
        ];
        let found = read(&entries, Some(r"C:\Windows"));
        let names: Vec<&str> = found.games.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(names, ["Celeste", "F.E.A.R"]);
        assert_eq!(found.games[0].folder, lib.join("Celeste"));
        assert_eq!(
            found.games[0].id,
            format!(
                "folder:{}",
                paths::normalize(&lib.join("Celeste").to_string_lossy())
            )
        );
        assert_eq!(found.libraries, [lib]);

        assert!(!usable("d:", None));
        assert!(!usable("c:", Some(r"C:\Windows")));
        assert!(!usable(r"c:\windows", Some(r"C:\Windows")));
        assert!(usable(r"c:\games", Some(r"C:\Windows")));
        assert!(usable(r"c:\win", Some(r"C:\Windows")));
    }
}
