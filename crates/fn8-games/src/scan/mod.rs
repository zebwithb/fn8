//! The scan of the installed games (`docs/games.md`, section "Sources").
//!
//! Each source has a thin reader of the disk or the registry and a parser that takes plain
//! data (a text, or a list of key names and values), so that fixtures test the parsers. A
//! source that fails gives no games and one log line. It never removes the games of another
//! source.

mod epic;
mod folder;
mod gog;
mod steam;
mod ubisoft;
mod uninstall;
mod xbox;

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use fn8_types::config::GamesConfig;
use serde::{Deserialize, Serialize};

use crate::folders::PcFolders;
use crate::index_file::IndexFile;
use crate::names::safe_name;
use crate::paths;
use crate::reg::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_WOW64_32KEY, KEY_WOW64_64KEY, Key};

/// One installed game.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Game {
    /// Stable between scans, and one ID names one game of a scan: `steam:730`,
    /// `riot:valorant.live`, `folder:d:\games\celeste`.
    pub id: String,
    /// The name from the launcher, safe for a Windows folder.
    pub name: String,
    /// Where the scan found the game.
    pub source: Source,
    /// The install folder of the game.
    pub folder: PathBuf,
}

/// Where the scan found a game. The order is the order of the scan: when 2 sources name one
/// folder, the first source wins.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// Steam.
    Steam,
    /// The Epic Games Launcher.
    Epic,
    /// The Riot Client.
    Riot,
    /// Battle.net.
    BattleNet,
    /// Ubisoft Connect.
    Ubisoft,
    /// The EA app.
    Ea,
    /// GOG Galaxy.
    Gog,
    /// The Xbox app.
    Xbox,
    /// A folder of `games.folders`.
    Folder,
}

impl Source {
    /// Each source in the order of the scan.
    pub const ALL: [Source; 9] = [
        Source::Steam,
        Source::Epic,
        Source::Riot,
        Source::BattleNet,
        Source::Ubisoft,
        Source::Ea,
        Source::Gog,
        Source::Xbox,
        Source::Folder,
    ];

    /// The name for the log and the UI: `Steam`, `Battle.net`, `EA`, ...
    pub fn label(self) -> &'static str {
        match self {
            Source::Steam => "Steam",
            Source::Epic => "Epic",
            Source::Riot => "Riot",
            Source::BattleNet => "Battle.net",
            Source::Ubisoft => "Ubisoft",
            Source::Ea => "EA",
            Source::Gog => "GOG",
            Source::Xbox => "Xbox",
            Source::Folder => "Folder",
        }
    }
}

/// The result of one scan.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scan {
    /// The games, sorted by name. One folder gives one game.
    pub games: Vec<Game>,
    /// The library folders: each folder in them is a game (`steamapps\common`, `XboxGames`,
    /// the folders of `games.folders`).
    pub libraries: Vec<PathBuf>,
    /// Folders of programs that are known as not a game (Steam tools).
    pub not_game_folders: Vec<PathBuf>,
}

impl Scan {
    /// The number of games from `source`.
    pub fn count(&self, source: Source) -> usize {
        self.games
            .iter()
            .filter(|game| game.source == source)
            .count()
    }

    /// One log line with counts only, for example
    /// `Games: 41 found (Steam 30, Epic 6, Riot 2, Folder 3).` No game names: users paste
    /// logs into public issues.
    pub fn summary(&self) -> String {
        let parts: Vec<String> = Source::ALL
            .iter()
            .map(|&source| (source, self.count(source)))
            .filter(|&(_, count)| count > 0)
            .map(|(source, count)| format!("{} {count}", source.label()))
            .collect();
        if parts.is_empty() {
            format!("Games: {} found.", self.games.len())
        } else {
            format!("Games: {} found ({}).", self.games.len(), parts.join(", "))
        }
    }
}

/// Reads the disk and the registry and returns the installed games. Takes less than 1 s on a
/// PC with some dozens of games. Never panics, never writes.
pub fn scan(config: &GamesConfig) -> Scan {
    let file = IndexFile::builtin();
    let exists = |path: &Path| path.is_dir();
    let uninstall = uninstall_entries();
    let pc = PcFolders::of_this_pc();
    let parts = Source::ALL.map(|source| {
        guarded(source, || match source {
            Source::Steam => steam::read(file, &exists),
            Source::Epic => epic::read(&exists),
            Source::Riot => Ok(uninstall::riot(&uninstall, &exists)),
            Source::BattleNet => Ok(uninstall::battle_net(&uninstall, &exists)),
            Source::Ubisoft => ubisoft::read(&uninstall, &exists),
            Source::Ea => Ok(uninstall::ea(&uninstall, &exists)),
            Source::Gog => gog::read(&exists),
            Source::Xbox => Ok(xbox::read()),
            Source::Folder => Ok(folder::read(&config.folders, &pc)),
        })
    });
    merge(parts)
}

/// What `read` found for `source`. A source that fails gives no games and one log line, also
/// when its reader panics on launcher data that it does not expect: the scan thread must end
/// with the games of the other sources.
fn guarded(source: Source, read: impl FnOnce() -> Result<Found, SourceError>) -> Found {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(read))
        .unwrap_or_else(|_| Err(SourceError::Broken("its reader stopped".into())));
    match result {
        Ok(found) => found,
        Err(SourceError::Missing(why)) => {
            tracing::debug!("games: no {} ({why})", source.label());
            Found::default()
        }
        Err(SourceError::Broken(why)) => {
            tracing::warn!("Games: the scan of {} failed: {why}", source.label());
            Found::default()
        }
    }
}

/// What one source found.
#[derive(Debug, Default)]
pub(crate) struct Found {
    pub games: Vec<Game>,
    pub libraries: Vec<PathBuf>,
    pub not_game_folders: Vec<PathBuf>,
}

/// Why a source gave no games.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum SourceError {
    /// The launcher is not installed: its key or folder is missing.
    Missing(String),
    /// A file or a key of the launcher cannot be read.
    Broken(String),
}

/// One registry key with the text values that the scan reads.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct RegEntry {
    /// The name of the key.
    pub key: String,
    /// Value names and texts.
    pub values: Vec<(String, String)>,
}

impl RegEntry {
    /// The text of the value `name` (no case), or `""`.
    pub fn get(&self, name: &str) -> &str {
        self.values
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map_or("", |(_, value)| value.as_str())
    }
}

/// Makes a game from launcher data. `None` when the folder is empty or missing, or when
/// neither the name nor the folder gives a safe name.
pub(crate) fn new_game(
    id: String,
    raw_name: &str,
    folder: &str,
    source: Source,
    exists: &dyn Fn(&Path) -> bool,
) -> Option<Game> {
    if folder.trim().is_empty() {
        return None;
    }
    let folder = paths::clean(folder);
    if !exists(&folder) {
        return None;
    }
    let name =
        safe_name(raw_name).or_else(|| safe_name(paths::last_part(&folder.to_string_lossy())))?;
    Some(Game {
        id,
        name,
        source,
        folder,
    })
}

/// Joins the sources in the order of the scan: one folder gives one game, and one ID names
/// one game (the app keys the rows of its index by the ID). The first source wins. The games
/// are sorted by name.
pub(crate) fn merge(parts: impl IntoIterator<Item = Found>) -> Scan {
    let mut scan = Scan::default();
    let mut game_folders = HashSet::new();
    let mut ids = HashSet::new();
    let mut libraries = HashSet::new();
    let mut not_games = HashSet::new();
    for part in parts {
        for game in part.games {
            // A copy of a Steam library can have a second manifest with the same app ID.
            if !ids.contains(&game.id)
                && game_folders.insert(paths::normalize(&game.folder.to_string_lossy()))
            {
                ids.insert(game.id.clone());
                scan.games.push(game);
            }
        }
        for folder in part.libraries {
            if libraries.insert(paths::normalize(&folder.to_string_lossy())) {
                scan.libraries.push(folder);
            }
        }
        for folder in part.not_game_folders {
            if not_games.insert(paths::normalize(&folder.to_string_lossy())) {
                scan.not_game_folders.push(folder);
            }
        }
    }
    scan.games.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.id.cmp(&b.id))
    });
    scan
}

/// The uninstall keys of `HKLM` (64-bit and 32-bit view) and `HKCU` that can name a game
/// (`uninstall::may_name_a_game`). For the other keys the reader reads one value only.
fn uninstall_entries() -> Vec<RegEntry> {
    const PATH: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";
    let roots = [
        (HKEY_LOCAL_MACHINE, KEY_WOW64_64KEY),
        (HKEY_LOCAL_MACHINE, KEY_WOW64_32KEY),
        (HKEY_CURRENT_USER, Default::default()),
    ];
    let mut entries = Vec::new();
    for (root, view) in roots {
        let Some(key) = Key::open(root, PATH, view) else {
            continue;
        };
        for name in key.subkeys() {
            let Some(sub) = key.open_sub(&name, view) else {
                continue;
            };
            let uninstall = sub.text("UninstallString").unwrap_or_default();
            if !uninstall::may_name_a_game(&name, &uninstall) {
                continue;
            }
            let mut values = vec![("UninstallString".to_owned(), uninstall)];
            for value in ["DisplayName", "InstallLocation"] {
                if let Some(text) = sub.text(value) {
                    values.push((value.to_owned(), text));
                }
            }
            entries.push(RegEntry { key: name, values });
        }
    }
    entries
}

/// The subkeys of `key` with the text values `names`.
pub(crate) fn read_entries(
    key: &Key,
    view: windows::Win32::System::Registry::REG_SAM_FLAGS,
    names: &[&str],
) -> Vec<RegEntry> {
    key.subkeys()
        .into_iter()
        .filter_map(|name| {
            let sub = key.open_sub(&name, view)?;
            let values = names
                .iter()
                .filter_map(|&value| sub.text(value).map(|text| (value.to_owned(), text)))
                .collect();
            Some(RegEntry { key: name, values })
        })
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A registry entry for fixtures.
    pub(crate) fn entry(key: &str, values: &[(&str, &str)]) -> RegEntry {
        RegEntry {
            key: key.into(),
            values: values.iter().map(|&(n, v)| (n.into(), v.into())).collect(),
        }
    }

    fn game(id: &str, name: &str, source: Source, folder: &str) -> Game {
        Game {
            id: id.into(),
            name: name.into(),
            source,
            folder: folder.into(),
        }
    }

    #[test]
    fn one_folder_from_two_sources_gives_one_game_and_games_sort_by_name() {
        let steam = Found {
            games: vec![game("steam:1", "Zeta", Source::Steam, r"D:\Games\Zeta")],
            libraries: vec![r"D:\Games".into()],
            ..Found::default()
        };
        let folder = Found {
            games: vec![
                game(
                    "folder:d:\\games\\zeta",
                    "Zeta",
                    Source::Folder,
                    "d:/games/zeta/",
                ),
                game(
                    "folder:d:\\games\\alpha",
                    "alpha",
                    Source::Folder,
                    r"D:\Games\alpha",
                ),
            ],
            libraries: vec!["d:/games".into()],
            ..Found::default()
        };
        let scan = merge([steam, folder]);
        let ids: Vec<&str> = scan.games.iter().map(|g| g.id.as_str()).collect();
        assert_eq!(ids, ["folder:d:\\games\\alpha", "steam:1"]);
        assert_eq!(scan.libraries.len(), 1);
        assert_eq!(scan.summary(), "Games: 2 found (Steam 1, Folder 1).");
        assert_eq!(Scan::default().summary(), "Games: 0 found.");
    }

    #[test]
    fn two_games_with_one_id_give_one_game() {
        let copies = Found {
            games: vec![
                game("steam:730", "Counter-Strike 2", Source::Steam, r"D:\A\CS2"),
                game("steam:730", "Counter-Strike 2", Source::Steam, r"E:\B\CS2"),
            ],
            ..Found::default()
        };
        let scan = merge([copies]);
        assert_eq!(scan.games.len(), 1);
        assert_eq!(scan.games[0].folder, PathBuf::from(r"D:\A\CS2"));
    }

    #[test]
    fn a_source_whose_reader_panics_gives_no_games_and_leaves_the_other_sources() {
        let steam = || {
            Ok(Found {
                games: vec![game("steam:1", "Zeta", Source::Steam, r"D:\Games\Zeta")],
                ..Found::default()
            })
        };
        let scan = merge([
            guarded(Source::Steam, steam),
            guarded(Source::Xbox, || panic!("a reader bug")),
            guarded(Source::Gog, || Err(SourceError::Broken("a bad key".into()))),
        ]);
        assert_eq!(scan.summary(), "Games: 1 found (Steam 1).");
    }

    #[test]
    fn new_game_needs_a_folder_that_exists_and_a_name() {
        let yes = |_: &Path| true;
        let no = |_: &Path| false;
        let made = new_game("x:1".into(), "Doom™", "C:/Games/Doom/", Source::Gog, &yes).unwrap();
        assert_eq!(made.name, "Doom");
        assert_eq!(made.folder, PathBuf::from(r"C:\Games\Doom"));
        assert!(new_game("x:1".into(), "Doom", "C:/Games/Doom", Source::Gog, &no).is_none());
        assert!(new_game("x:1".into(), "Doom", "  ", Source::Gog, &yes).is_none());
        // No name from the launcher: the name of the folder.
        let unnamed = new_game("x:2".into(), "", r"C:\Games\Quake", Source::Gog, &yes).unwrap();
        assert_eq!(unnamed.name, "Quake");
    }
}
