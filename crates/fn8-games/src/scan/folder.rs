//! The folders of `games.folders`: each one is a library folder, and each folder directly in
//! it is one game with the name of its folder.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

use super::{Found, Source, new_game};
use crate::folders::{PcFolders, can_be_library};
use crate::paths;

/// The games below the entries of `games.folders`. An entry that cannot be a library
/// ([`can_be_library`]) is ignored and logged once.
pub(crate) fn read(entries: &[PathBuf], pc: &PcFolders) -> Found {
    static LOGGED: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Mutex::default);
    let mut found = Found::default();
    for entry in entries {
        let text = entry.to_string_lossy();
        if !can_be_library(&text, pc) {
            let mut logged = LOGGED.lock().unwrap_or_else(|poison| poison.into_inner());
            if logged.insert(paths::normalize(&text)) {
                tracing::info!(
                    "Games: a folder in the settings is a folder of Windows or of the user, not a game folder: fn8 ignores it."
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
            PathBuf::from(r"C:\Users\Sam"),
        ];
        let pc = PcFolders {
            windows: Some(r"C:\Windows".into()),
            system: vec![r"C:\Users\Sam".into()],
            user: Vec::new(),
        };
        let found = read(&entries, &pc);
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
    }
}
