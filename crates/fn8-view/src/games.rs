//! The list logic of Settings > Games (`design/v2/spec.md` sections 14.4 to 14.6,
//! `ui/src/lib/games.ts`).
//!
//! Builds the rows of the index from settings and scan results, and returns updated
//! [`GamesConfig`] values for each control. Path normalization, folder containment, entry
//! matching and source labels come directly from [`fn8_games`].

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use fn8_games::{Entry, Game, paths};
use fn8_types::config::{GameOverride, GamesConfig};
use fn8_ui::GameScan;

/// The source label of a row that comes from `games.allow` or `games.deny`.
pub const ADDED: &str = "Added";

/// The compare form of a path of the game index (`fn8_games::paths::normalize`, re-exported
/// for `fn8-app`, which does not depend on `fn8-games`): no case, `\` for `/`, no `\\?\`, no
/// quotes, no repeated and no trailing separator; a drive root is `c:`.
pub use fn8_games::paths::normalize;

/// True if an entry of `games.allow` or `games.deny` fits the program at `program` (delegates to
/// [`fn8_games::Entry`] and [`fn8_games::paths`]).
pub fn entry_fits(entry: &str, program: &str) -> bool {
    let Some(parsed) = Entry::new(entry) else {
        return false;
    };
    let path = paths::normalize(program);
    let exe = paths::last_part(&path);
    parsed.fits(exe, &path)
}

/// One row of the Settings > Games index (spec section 14.4).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// `"game:<id>"` for a scan game, `"entry:<normalized entry>"` for an added program.
    pub key: String,
    /// Display name of the game or added program.
    pub name: String,
    /// `"Steam"`, `"Folder"`, `"Added"`, etc.
    pub source: &'static str,
    /// The folder of a scan game, or the entry text as stored in config.
    pub title: String,
    /// True when the game starts the buffer (spec 14.4 "Switch is on").
    pub on: bool,
    /// Entry text of an added program, or `None` for a scan game.
    pub entry: Option<String>,
    /// Scan game metadata, or `None` for an added program.
    pub game: Option<Game>,
    /// True when the switch is disabled (a scan game while `Auto start` is off).
    pub locked: bool,
}

/// Snapshot of the 3 lists and per-game overrides for `Undo` (Ctrl+Z).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lists {
    /// Copy of `games.allow`.
    pub allow: Vec<String>,
    /// Copy of `games.deny`.
    pub deny: Vec<String>,
    /// Copy of `games.folders`.
    pub folders: Vec<PathBuf>,
    /// Copy of `games.overrides`.
    pub overrides: BTreeMap<String, GameOverride>,
}

/// Result of an `Add game` or `Ignore` edit: the updated config and the row to highlight.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    /// Updated games configuration.
    pub games: GamesConfig,
    /// Row key that receives the highlight frame.
    pub row: String,
    /// Display name of that row.
    pub name: String,
}

fn same_entry(a: &str, b: &str) -> bool {
    paths::normalize(a) == paths::normalize(b)
}

fn without(list: &[String], text: &str) -> Vec<String> {
    list.iter()
        .filter(|entry| !same_entry(entry, text))
        .cloned()
        .collect()
}

fn append(list: &[String], text: &str) -> Vec<String> {
    let mut out = list.to_vec();
    if !out.iter().any(|entry| same_entry(entry, text)) {
        out.push(text.to_owned());
    }
    out
}

/// Row key of an added entry.
pub fn entry_key(entry: &str) -> String {
    format!("entry:{}", paths::normalize(entry))
}

/// Row key of a scan game.
pub fn game_key(game: &Game) -> String {
    format!("game:{}", game.id)
}

/// Build the rows of the index sorted by case-insensitive name (spec section 14.4).
pub fn index_rows(games: &GamesConfig, scan: &GameScan) -> Vec<Row> {
    let deny: HashSet<String> = games.deny.iter().map(|s| paths::normalize(s)).collect();
    let allow: HashSet<String> = games.allow.iter().map(|s| paths::normalize(s)).collect();
    let game_folders: HashSet<String> = scan
        .games
        .iter()
        .map(|g| paths::normalize(&g.folder.to_string_lossy()))
        .collect();
    let missing: Vec<String> = scan
        .missing_folders
        .iter()
        .map(|p| paths::normalize(&p.to_string_lossy()))
        .collect();

    let mut rows: Vec<Row> = scan
        .games
        .iter()
        .map(|game| {
            let folder = game.folder.to_string_lossy().into_owned();
            let norm = paths::normalize(&folder);
            Row {
                key: game_key(game),
                name: game.name.clone(),
                source: game.source.label(),
                title: folder,
                on: !deny.contains(&norm),
                entry: None,
                game: Some(game.clone()),
                locked: !games.auto_arm,
            }
        })
        .collect();

    let mut seen: HashSet<String> = HashSet::new();
    let mut push_added = |entry: &str| {
        let key = paths::normalize(entry);
        if key.is_empty() || !seen.insert(key.clone()) {
            return;
        }
        rows.push(Row {
            key: entry_key(entry),
            name: paths::last_part(entry).to_owned(),
            source: ADDED,
            title: entry.to_owned(),
            on: allow.contains(&key) && !deny.contains(&key),
            entry: Some(entry.to_owned()),
            game: None,
            locked: false,
        });
    };

    for entry in &games.allow {
        push_added(entry);
    }
    for entry in &games.deny {
        let key = paths::normalize(entry);
        if game_folders.contains(&key)
            || missing.iter().any(|folder| paths::is_within(&key, folder))
        {
            continue;
        }
        push_added(entry);
    }

    rows.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.key.cmp(&b.key))
    });
    rows
}

/// The scan game whose install folder holds `program` (deepest match), or `None`.
pub fn scan_game_of<'a>(scan: &'a GameScan, program: &str) -> Option<&'a Game> {
    let path = paths::normalize(program);
    let mut found: Option<(&'a Game, usize)> = None;
    for game in &scan.games {
        let folder = paths::normalize(&game.folder.to_string_lossy());
        if paths::is_within(&path, &folder) && found.is_none_or(|(_, len)| folder.len() > len) {
            found = Some((game, folder.len()));
        }
    }
    found.map(|(game, _)| game)
}

/// Toggle the switch of a scan game (spec section 14.5).
pub fn set_game(games: &GamesConfig, game: &Game, on: bool) -> GamesConfig {
    let folder = game.folder.to_string_lossy();
    let mut next = games.clone();
    next.deny = if on {
        without(&games.deny, &folder)
    } else {
        append(&games.deny, &folder)
    };
    next
}

/// Toggle the switch of an added program (spec section 14.5).
pub fn set_entry(games: &GamesConfig, entry: &str, on: bool) -> GamesConfig {
    let mut next = games.clone();
    if on {
        next.deny = without(&games.deny, entry);
        next.allow = append(&games.allow, entry);
    } else {
        next.allow = without(&games.allow, entry);
        next.deny = append(&games.deny, entry);
    }
    next
}

/// Remove an added program from `games.allow`, `games.deny`, and `games.overrides`.
pub fn remove_entry(games: &GamesConfig, entry: &str) -> GamesConfig {
    let mut next = games.clone();
    next.allow = without(&games.allow, entry);
    next.deny = without(&games.deny, entry);
    next.overrides.retain(|key, _| !same_entry(key, entry));
    next
}

/// `Add game` with `program` (spec section 14.5).
///
/// Step 1: remove every entry of `games.deny` that fits `program`.
/// Step 2: append `program` to `games.allow`, unless `program` is inside a scan game while
/// `auto_arm` is on, or an existing `games.allow` entry already fits `program`.
pub fn add_game(games: &GamesConfig, scan: &GameScan, program: &str) -> Change {
    let deny: Vec<String> = games
        .deny
        .iter()
        .filter(|entry| !entry_fits(entry, program))
        .cloned()
        .collect();
    let game = scan_game_of(scan, program);
    let fitting = games.allow.iter().find(|entry| entry_fits(entry, program));
    let mut next = games.clone();
    next.deny = deny;
    if let Some(game) = game
        && games.auto_arm
    {
        return Change {
            games: next,
            row: game_key(game),
            name: game.name.clone(),
        };
    }
    if let Some(fitting) = fitting {
        return Change {
            games: next,
            row: entry_key(fitting),
            name: paths::last_part(fitting).to_owned(),
        };
    }
    next.allow = append(&games.allow, program);
    Change {
        games: next,
        row: entry_key(program),
        name: paths::last_part(program).to_owned(),
    }
}

/// `Ignore` for `program`, which fn8 currently records (spec section 14.6).
///
/// 1. Inside a scan game's folder: turn that scan game off.
/// 2. Matches an entry of `games.allow`: turn that entry off.
/// 3. Otherwise: append `program` to `games.deny`.
pub fn ignore(games: &GamesConfig, scan: &GameScan, program: &str) -> Change {
    if let Some(game) = scan_game_of(scan, program) {
        return Change {
            games: set_game(games, game, false),
            row: game_key(game),
            name: game.name.clone(),
        };
    }
    if let Some(fitting) = games.allow.iter().find(|entry| entry_fits(entry, program)) {
        return Change {
            games: set_entry(games, fitting, false),
            row: entry_key(fitting),
            name: paths::last_part(fitting).to_owned(),
        };
    }
    let mut next = games.clone();
    next.deny = append(&games.deny, program);
    Change {
        games: next,
        row: entry_key(program),
        name: paths::last_part(program).to_owned(),
    }
}

/// `Add folder`: returns `None` when `games.folders` already contains `folder`.
pub fn add_folder(games: &GamesConfig, folder: impl Into<PathBuf>) -> Option<GamesConfig> {
    let folder = folder.into();
    let candidate = folder.to_string_lossy();
    if games
        .folders
        .iter()
        .any(|known| same_entry(&known.to_string_lossy(), &candidate))
    {
        return None;
    }
    let mut next = games.clone();
    next.folders.push(folder);
    Some(next)
}

/// Remove a folder from `games.folders`. Any `games.deny` entries remain untouched.
pub fn remove_folder(games: &GamesConfig, folder: &Path) -> GamesConfig {
    let target = folder.to_string_lossy();
    let mut next = games.clone();
    next.folders
        .retain(|entry| !same_entry(&entry.to_string_lossy(), &target));
    next
}

/// Copy the 3 lists and per-game overrides for `Undo`.
pub fn lists_of(games: &GamesConfig) -> Lists {
    Lists {
        allow: games.allow.clone(),
        deny: games.deny.clone(),
        folders: games.folders.clone(),
        overrides: games.overrides.clone(),
    }
}

/// `Undo` / Ctrl+Z: restore the 3 lists and overrides from `lists` while keeping `auto_arm`.
pub fn restore(games: &GamesConfig, lists: &Lists) -> GamesConfig {
    GamesConfig {
        auto_arm: games.auto_arm,
        allow: lists.allow.clone(),
        deny: lists.deny.clone(),
        folders: lists.folders.clone(),
        overrides: lists.overrides.clone(),
    }
}

/// Search filter (spec section 14.9 rule 4): matches name, source, or added entry case-insensitively.
pub fn matches(row: &Row, query: &str) -> bool {
    let text = query.trim().to_lowercase();
    if text.is_empty() {
        return true;
    }
    row.name.to_lowercase().contains(&text)
        || row.source.to_lowercase().contains(&text)
        || row
            .entry
            .as_deref()
            .is_some_and(|e| e.to_lowercase().contains(&text))
}

/// Games in `after` below `folder` that were not present in `before` (count for `Folder added`).
pub fn new_games_in<'a>(before: &GameScan, after: &'a GameScan, folder: &Path) -> Vec<&'a Game> {
    let known: HashSet<&str> = before.games.iter().map(|g| g.id.as_str()).collect();
    let root = paths::normalize(&folder.to_string_lossy());
    after
        .games
        .iter()
        .filter(|game| {
            !known.contains(game.id.as_str())
                && paths::is_within(&paths::normalize(&game.folder.to_string_lossy()), &root)
        })
        .collect()
}

/// True when `own` overrides no setting (equals [`GameOverride::default`]).
pub fn is_empty_override(own: &GameOverride) -> bool {
    *own == GameOverride::default()
}

/// Per-game override matching `row` (`row.title`) by normalized path, or `None` if absent or
/// empty (WP-MD7).
pub fn override_of<'a>(games: &'a GamesConfig, row: &Row) -> Option<&'a GameOverride> {
    let key = paths::normalize(&row.title);
    games
        .overrides
        .iter()
        .find(|(entry, own)| paths::normalize(entry) == key && !is_empty_override(own))
        .map(|(_, own)| own)
}

/// Set or clear (`GameOverride::default()`) the per-game override for `row` (WP-MD7).
///
/// Replaces any existing key for `row` in another spelling/case, and removes the key altogether
/// when `own` is empty.
pub fn set_override(games: &GamesConfig, row: &Row, own: &GameOverride) -> GamesConfig {
    let key = paths::normalize(&row.title);
    let mut next = games.clone();
    next.overrides
        .retain(|entry, _| paths::normalize(entry) != key);
    if !is_empty_override(own) {
        next.overrides.insert(row.title.clone(), own.clone());
    }
    next
}

#[cfg(test)]
mod tests {
    use fn8_games::Source;
    use fn8_types::config::EncodeProfile;

    use super::*;

    const STEAM: &str = r"D:\SteamLibrary\steamapps\common";

    fn game(id: &str, name: &str, folder: &str, source: Source) -> Game {
        Game {
            id: id.into(),
            name: name.into(),
            source,
            folder: PathBuf::from(folder),
        }
    }

    fn hades() -> Game {
        game(
            "steam:1145350",
            "Hades II",
            &format!(r"{STEAM}\Hades II"),
            Source::Steam,
        )
    }

    fn celeste() -> Game {
        game(
            "folder:d:\\games\\celeste",
            "Celeste",
            r"D:\Games\Celeste",
            Source::Folder,
        )
    }

    fn valorant() -> Game {
        game(
            "riot:valorant.live",
            "Valorant",
            r"C:\Riot Games\Valorant",
            Source::Riot,
        )
    }

    fn scan() -> GameScan {
        GameScan {
            games: vec![celeste(), hades(), valorant()],
            missing_folders: Vec::new(),
        }
    }

    fn base() -> GamesConfig {
        GamesConfig {
            auto_arm: true,
            allow: vec!["osu!.exe".into()],
            deny: vec!["blender.exe".into()],
            folders: vec![PathBuf::from(r"D:\Games")],
            overrides: BTreeMap::new(),
        }
    }

    fn assert_only_changed(before: &GamesConfig, after: &GamesConfig, changed: &[&str]) {
        if !changed.contains(&"auto_arm") {
            assert_eq!(after.auto_arm, before.auto_arm);
        }
        if !changed.contains(&"allow") {
            assert_eq!(after.allow, before.allow);
        }
        if !changed.contains(&"deny") {
            assert_eq!(after.deny, before.deny);
        }
        if !changed.contains(&"folders") {
            assert_eq!(after.folders, before.folders);
        }
        if !changed.contains(&"overrides") {
            assert_eq!(after.overrides, before.overrides);
        }
    }

    fn row_of(games: &GamesConfig, name: &str) -> Row {
        index_rows(games, &scan())
            .into_iter()
            .find(|r| r.name == name)
            .unwrap_or_else(|| panic!("no row {name}"))
    }

    #[test]
    fn path_rules_have_at_least_30_cases() {
        let normalize_cases = [
            (
                "C:/Riot Games/VALORANT/live",
                r"c:\riot games\valorant\live",
            ),
            (r"\\?\D:\Games\Celeste\", r"d:\games\celeste"),
            (r"D:\\Games\\\Celeste", r"d:\games\celeste"),
            ("\"E:\\Games\"", r"e:\games"),
            (r"C:\", "c:"),
            ("C:/", "c:"),
            ("D:", "d:"),
            (r"\\?\UNC\server\share\Games", r"\\server\share\games"),
            (r"\\server\share\", r"\\server\share"),
            ("  ", ""),
            (" D:\\Games\\Café ", "d:\\games\\café"),
        ];
        let within_cases = [
            (r"d:\games\a\a.exe", r"d:\games\a", true),
            (r"d:\games\a", r"d:\games\a", true),
            (r"d:\games\ab\ab.exe", r"d:\games\a", false),
            (r"d:\games", r"d:\games\a", false),
            (r"d:\games\a", "", false),
            (
                "C:/Riot Games/VALORANT/live/x.exe",
                r"c:\riot games\valorant",
                true,
            ),
            (r"E:\Games\Celeste\Celeste.exe", "E:/GAMES/", true),
            (r"\\?\D:\Games\x.exe", r"D:\Games", true),
        ];
        let fits_cases = [
            (
                "Celeste.exe",
                r"D:\SteamLibrary\steamapps\common\Celeste\Celeste.exe",
                true,
            ),
            (
                "D:/SteamLibrary/steamapps/common/Celeste/",
                r"D:\SteamLibrary\steamapps\common\Celeste\Celeste.exe",
                true,
            ),
            (
                r"D:\SteamLibrary\steamapps\common\Cel",
                r"D:\SteamLibrary\steamapps\common\Celeste\Celeste.exe",
                false,
            ),
            ("notepad2.exe", r"C:\Tools\notepad2.exe", true),
            (
                r"E:\Games\Celeste\Celeste.exe",
                r"E:\Games\Celeste\Celeste.exe",
                true,
            ),
            ("CHROME.EXE", r"C:\Apps\chrome.exe", true),
            (r"C:\Tools", r"C:\Tools\Sub\tool.exe", true),
            (r"C:\Tool", r"C:\Tools\tool.exe", false),
            (r"Tools\tool.exe", r"C:\Tools\tool.exe", false),
            ("   ", r"C:\Tools\tool.exe", false),
            (
                r"\\server\games",
                r"\\server\games\celeste\celeste.exe",
                true,
            ),
        ];
        assert!(normalize_cases.len() + within_cases.len() + fits_cases.len() >= 30);
    }

    #[test]
    fn normalize_gives_the_compare_form_of_fn8_games() {
        let cases = [
            (
                "C:/Riot Games/VALORANT/live",
                r"c:\riot games\valorant\live",
            ),
            (r"\\?\D:\Games\Celeste\", r"d:\games\celeste"),
            (r"D:\\Games\\\Celeste", r"d:\games\celeste"),
            ("\"E:\\Games\"", r"e:\games"),
            (r"C:\", "c:"),
            ("C:/", "c:"),
            ("D:", "d:"),
            (r"\\?\UNC\server\share\Games", r"\\server\share\games"),
            (r"\\server\share\", r"\\server\share"),
            ("  ", ""),
            (" D:\\Games\\Café ", "d:\\games\\café"),
        ];
        for (path, want) in cases {
            assert_eq!(paths::normalize(path), want, "{path}");
        }
    }

    #[test]
    fn is_within_matches_only_at_a_folder_border() {
        let cases = [
            (r"d:\games\a\a.exe", r"d:\games\a", true),
            (r"d:\games\a", r"d:\games\a", true),
            (r"d:\games\ab\ab.exe", r"d:\games\a", false),
            (r"d:\games", r"d:\games\a", false),
            (r"d:\games\a", "", false),
            (
                "C:/Riot Games/VALORANT/live/x.exe",
                r"c:\riot games\valorant",
                true,
            ),
            (r"E:\Games\Celeste\Celeste.exe", "E:/GAMES/", true),
            (r"\\?\D:\Games\x.exe", r"D:\Games", true),
        ];
        for (path, folder, want) in cases {
            assert_eq!(
                paths::is_within(&paths::normalize(path), &paths::normalize(folder)),
                want,
                "{path} in {folder}"
            );
        }
    }

    #[test]
    fn entry_fits_matches_fn8_games_entry_rule() {
        let cases = [
            (
                "Celeste.exe",
                r"D:\SteamLibrary\steamapps\common\Celeste\Celeste.exe",
                true,
            ),
            (
                "D:/SteamLibrary/steamapps/common/Celeste/",
                r"D:\SteamLibrary\steamapps\common\Celeste\Celeste.exe",
                true,
            ),
            (
                r"D:\SteamLibrary\steamapps\common\Cel",
                r"D:\SteamLibrary\steamapps\common\Celeste\Celeste.exe",
                false,
            ),
            ("notepad2.exe", r"C:\Tools\notepad2.exe", true),
            (
                r"E:\Games\Celeste\Celeste.exe",
                r"E:\Games\Celeste\Celeste.exe",
                true,
            ),
            ("CHROME.EXE", r"C:\Apps\chrome.exe", true),
            (r"C:\Tools", r"C:\Tools\Sub\tool.exe", true),
            (r"C:\Tool", r"C:\Tools\tool.exe", false),
            (r"Tools\tool.exe", r"C:\Tools\tool.exe", false),
            ("   ", r"C:\Tools\tool.exe", false),
            (
                r"\\server\games",
                r"\\server\games\celeste\celeste.exe",
                true,
            ),
        ];
        for (entry, program, want) in cases {
            assert_eq!(entry_fits(entry, program), want, "{entry} vs {program}");
        }
    }

    #[test]
    fn one_row_for_each_scan_game_allow_entry_and_non_game_deny_entry() {
        let mut cfg = base();
        cfg.deny = vec![
            "blender.exe".into(),
            hades().folder.to_string_lossy().into_owned(),
        ];
        let rows = index_rows(&cfg, &scan());
        let summary: Vec<(&str, &str, bool)> = rows
            .iter()
            .map(|r| (r.name.as_str(), r.source, r.on))
            .collect();
        assert_eq!(
            summary,
            [
                ("blender.exe", ADDED, false),
                ("Celeste", "Folder", true),
                ("Hades II", "Steam", false),
                ("osu!.exe", ADDED, true),
                ("Valorant", "Riot", true),
            ]
        );
    }

    #[test]
    fn title_is_folder_of_scan_game_and_entry_of_added_program() {
        let mut cfg = base();
        cfg.allow = vec!["D:/Games/osu!/osu!.exe".into()];
        let rows = index_rows(&cfg, &scan());
        assert_eq!(
            rows.iter().find(|r| r.name == "Hades II").unwrap().title,
            hades().folder.to_string_lossy()
        );
        assert_eq!(
            rows.iter().find(|r| r.name == "osu!.exe").unwrap().title,
            "D:/Games/osu!/osu!.exe"
        );
    }

    #[test]
    fn an_entry_in_allow_and_deny_is_one_row_that_is_off() {
        let mut cfg = base();
        cfg.allow = vec!["cs2.exe".into()];
        cfg.deny = vec!["CS2.EXE".into()];
        let rows = index_rows(&cfg, &scan());
        let cs2: Vec<&Row> = rows
            .iter()
            .filter(|r| r.name.eq_ignore_ascii_case("cs2.exe"))
            .collect();
        assert_eq!(cs2.len(), 1);
        assert!(!cs2[0].on);
    }

    #[test]
    fn deny_entry_with_other_case_or_separator_is_state_of_that_scan_game() {
        let mut cfg = base();
        cfg.deny = vec!["d:/steamlibrary/steamapps/common/hades ii/".into()];
        let rows = index_rows(&cfg, &scan());
        assert_eq!(rows.len(), 4);
        assert!(!rows.iter().find(|r| r.name == "Hades II").unwrap().on);
    }

    #[test]
    fn deny_entry_below_missing_folder_has_no_row_while_folder_is_missing() {
        let mut cfg = base();
        cfg.folders = vec![PathBuf::from(r"D:\Games"), PathBuf::from(r"E:\Itch")];
        cfg.deny = vec![r"E:\Itch\Among Us".into()];
        let missing_scan = GameScan {
            missing_folders: vec![PathBuf::from(r"E:\Itch")],
            ..scan()
        };
        assert!(
            !index_rows(&cfg, &missing_scan)
                .iter()
                .any(|r| r.name == "Among Us")
        );
        assert_eq!(
            index_rows(&cfg, &scan())
                .iter()
                .find(|r| r.name == "Among Us")
                .unwrap()
                .source,
            ADDED
        );
    }

    #[test]
    fn order_is_case_insensitive_name_and_remove_is_only_for_added_programs() {
        let mut cfg = base();
        cfg.allow = vec!["osu!.exe".into(), "Zeta.exe".into(), "alpha.exe".into()];
        let rows = index_rows(&cfg, &scan());
        let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "alpha.exe",
                "blender.exe",
                "Celeste",
                "Hades II",
                "osu!.exe",
                "Valorant",
                "Zeta.exe"
            ]
        );
        let added: Vec<&str> = rows
            .iter()
            .filter(|r| r.entry.is_some())
            .map(|r| r.name.as_str())
            .collect();
        assert_eq!(added, ["alpha.exe", "blender.exe", "osu!.exe", "Zeta.exe"]);
    }

    #[test]
    fn auto_start_off_locks_scan_games_and_keeps_added_programs_unlocked() {
        let mut cfg = base();
        cfg.auto_arm = false;
        let rows = index_rows(&cfg, &scan());
        let locked: Vec<&str> = rows
            .iter()
            .filter(|r| r.locked)
            .map(|r| r.name.as_str())
            .collect();
        assert_eq!(locked, ["Celeste", "Hades II", "Valorant"]);
    }

    #[test]
    fn scan_game_off_and_on_again_leaves_other_entries_unchanged() {
        let mut before = base();
        before.deny = vec!["blender.exe".into(), "obs64.exe".into()];
        let h = hades();
        let off = set_game(&before, &h, false);
        assert_eq!(
            off.deny,
            vec![
                "blender.exe".to_owned(),
                "obs64.exe".to_owned(),
                h.folder.to_string_lossy().into_owned(),
            ]
        );
        assert_only_changed(&before, &off, &["deny"]);
        let on = set_game(&off, &h, true);
        assert_eq!(on, before);
    }

    #[test]
    fn scan_game_switch_to_on_removes_every_deny_entry_equal_to_its_folder() {
        let h = hades();
        let folder = h.folder.to_string_lossy().into_owned();
        let mut cfg = base();
        cfg.deny = vec![
            folder.clone(),
            "blender.exe".into(),
            format!("{}\\", folder.to_uppercase()),
        ];
        assert_eq!(set_game(&cfg, &h, true).deny, vec!["blender.exe"]);
    }

    #[test]
    fn added_program_switch_moves_same_text_between_allow_and_deny() {
        let b = base();
        let off = set_entry(&b, "osu!.exe", false);
        assert_eq!(off.allow, Vec::<String>::new());
        assert_eq!(off.deny, vec!["blender.exe", "osu!.exe"]);
        let on = set_entry(&b, "blender.exe", true);
        assert_eq!(on.allow, vec!["osu!.exe", "blender.exe"]);
        assert_eq!(on.deny, Vec::<String>::new());
        assert_only_changed(&b, &on, &["allow", "deny"]);
    }

    #[test]
    fn remove_entry_takes_entry_out_of_both_lists() {
        let mut cfg = base();
        cfg.allow = vec!["osu!.exe".into(), "cs2.exe".into()];
        cfg.deny = vec!["cs2.exe".into(), "blender.exe".into()];
        let removed = remove_entry(&cfg, "CS2.exe");
        assert_eq!(removed.allow, vec!["osu!.exe"]);
        assert_eq!(removed.deny, vec!["blender.exe"]);
    }

    #[test]
    fn add_game_appends_full_path_to_allow() {
        let b = base();
        let poe = r"C:\Program Files (x86)\Grinding Gear Games\Path of Exile\PathOfExile.exe";
        let change = add_game(&b, &scan(), poe);
        assert_eq!(change.games.allow, vec!["osu!.exe", poe]);
        assert_eq!(change.row, format!("entry:{}", paths::normalize(poe)));
        assert_only_changed(&b, &change.games, &["allow"]);
    }

    #[test]
    fn add_game_below_denied_scan_game_removes_deny_and_adds_no_allow() {
        let h = hades();
        let cfg = set_game(&base(), &h, false);
        let exe = format!(r"{}\Hades2.exe", h.folder.to_string_lossy());
        let change = add_game(&cfg, &scan(), &exe);
        assert_eq!(change.games.deny, vec!["blender.exe"]);
        assert_eq!(change.games.allow, vec!["osu!.exe"]);
        assert_eq!(change.row, format!("game:{}", h.id));
    }

    #[test]
    fn add_game_removes_every_fitting_deny_entry() {
        let program = r"D:\Tools\Bench\bench.exe";
        let mut cfg = base();
        cfg.deny = vec![
            "bench.exe".into(),
            r"D:\Tools".into(),
            "blender.exe".into(),
            "d:/tools/bench/bench.exe".into(),
        ];
        let change = add_game(&cfg, &scan(), program);
        assert_eq!(change.games.deny, vec!["blender.exe"]);
        assert_eq!(change.games.allow, vec!["osu!.exe", program]);
    }

    #[test]
    fn add_game_while_auto_arm_off_adds_path_even_below_scan_game() {
        let h = hades();
        let program = format!(r"{}\Hades2.exe", h.folder.to_string_lossy());
        let mut cfg = base();
        cfg.auto_arm = false;
        let change = add_game(&cfg, &scan(), &program);
        assert_eq!(change.games.allow, vec!["osu!.exe", program.as_str()]);
        assert!(!change.games.auto_arm);
    }

    #[test]
    fn add_game_adds_nothing_when_an_allow_entry_fits() {
        let b = base();
        let change = add_game(&b, &scan(), r"C:\Games\osu!\osu!.exe");
        assert_eq!(change.games, b);
        assert_eq!(change.row, "entry:osu!.exe");
    }

    #[test]
    fn add_folder_appends_once_and_remove_folder_keeps_deny_entries() {
        let b = base();
        let added = add_folder(&b, r"E:\Itch").unwrap();
        assert_eq!(
            added.folders,
            vec![PathBuf::from(r"D:\Games"), PathBuf::from(r"E:\Itch")]
        );
        assert_eq!(add_folder(&b, "d:/games/"), None);

        let mut cfg = base();
        cfg.folders = vec![PathBuf::from(r"D:\Games"), PathBuf::from(r"E:\Itch")];
        cfg.deny = vec![r"E:\Itch\Among Us".into()];
        let removed = remove_folder(&cfg, Path::new(r"e:\itch\"));
        assert_eq!(removed.folders, vec![PathBuf::from(r"D:\Games")]);
        assert_eq!(removed.deny, vec![r"E:\Itch\Among Us"]);
    }

    #[test]
    fn new_games_in_counts_new_games_below_folder() {
        let itch = game(
            "folder:e:\\itch\\among us",
            "Among Us",
            r"E:\Itch\Among Us",
            Source::Folder,
        );
        let before = scan();
        let mut after = before.clone();
        after.games.push(itch.clone());
        assert_eq!(
            new_games_in(&before, &after, Path::new(r"E:\Itch")),
            vec![&itch]
        );
    }

    #[test]
    fn ignore_rule_1_turns_scan_game_off() {
        let b = base();
        let v = valorant();
        let change = ignore(
            &b,
            &scan(),
            r"C:\Riot Games\VALORANT\live\ShooterGame\Binaries\Win64\VALORANT-Win64-Shipping.exe",
        );
        assert_eq!(
            change.games.deny,
            vec![
                "blender.exe".to_owned(),
                v.folder.to_string_lossy().into_owned()
            ]
        );
        assert_eq!(change.row, format!("game:{}", v.id));
        assert_eq!(change.name, "Valorant");
        assert_only_changed(&b, &change.games, &["deny"]);
    }

    #[test]
    fn ignore_rule_2_moves_fitting_allow_entry_to_deny() {
        let change = ignore(&base(), &scan(), r"C:\Games\osu!\osu!.exe");
        assert_eq!(change.games.allow, Vec::<String>::new());
        assert_eq!(change.games.deny, vec!["blender.exe", "osu!.exe"]);
        assert_eq!(change.name, "osu!.exe");
    }

    #[test]
    fn ignore_rule_3_appends_full_path_to_deny() {
        let sharex = r"C:\Program Files\ShareX\ShareX.exe";
        let change = ignore(&base(), &scan(), sharex);
        assert_eq!(change.games.deny, vec!["blender.exe", sharex]);
        let rows = index_rows(&change.games, &scan());
        let row = rows.iter().find(|item| item.key == change.row).unwrap();
        assert_eq!(
            (row.name.as_str(), row.source, row.on),
            ("ShareX.exe", ADDED, false)
        );
    }

    #[test]
    fn undo_restores_lists_while_keeping_auto_arm() {
        let mut before = base();
        before.folders = vec![PathBuf::from(r"D:\Games"), PathBuf::from(r"E:\Itch")];
        let lists = lists_of(&before);
        let mut games = ignore(&before, &scan(), r"C:\Program Files\ShareX\ShareX.exe").games;
        games = set_entry(&games, "osu!.exe", false);
        games = remove_folder(&games, Path::new(r"E:\Itch"));
        games.auto_arm = false;
        let mut expected = before;
        expected.auto_arm = false;
        assert_eq!(restore(&games, &lists), expected);
    }

    #[test]
    fn search_matches_name_source_and_entry_case_insensitively() {
        let mut cfg = base();
        cfg.allow = vec![r"D:\Tools\Tetris\Tetris.exe".into()];
        let rows = index_rows(&cfg, &scan());
        let names = |q: &str| -> Vec<&str> {
            rows.iter()
                .filter(|row| matches(row, q))
                .map(|row| row.name.as_str())
                .collect()
        };
        assert_eq!(names("HA"), ["Hades II"]);
        assert_eq!(names("riot"), ["Valorant"]);
        assert_eq!(names("tools"), ["Tetris.exe"]);
        assert_eq!(names("added").len(), 2);
    }

    #[test]
    fn old_settings_steps_match_rust_contract_sequence() {
        let mut games = GamesConfig {
            auto_arm: true,
            allow: vec!["cs2.exe".into()],
            deny: vec!["blender.exe".into()],
            folders: vec![PathBuf::from(r"D:\Games"), PathBuf::from(r"E:\Itch")],
            overrides: BTreeMap::new(),
        };
        let s = GameScan {
            missing_folders: vec![PathBuf::from(r"E:\Itch")],
            ..scan()
        };

        // Step 1: switch Hades II off.
        let target = s.games.iter().find(|g| g.id == "steam:1145350").unwrap();
        games = set_game(&games, target, false);
        assert_eq!(
            games.deny,
            vec!["blender.exe", r"D:\SteamLibrary\steamapps\common\Hades II"]
        );

        // Step 2: add Path of Exile.
        let poe = r"C:\Program Files (x86)\Grinding Gear Games\Path of Exile\PathOfExile.exe";
        games = add_game(&games, &s, poe).games;
        assert_eq!(games.allow, vec!["cs2.exe", poe]);

        // Step 3: ignore cs2.exe.
        games = ignore(
            &games,
            &s,
            r"D:\SteamLibrary\steamapps\common\Counter-Strike Global Offensive\game\bin\win64\cs2.exe",
        )
        .games;
        assert_eq!(games.allow, vec![poe]);
        assert_eq!(
            games.deny,
            vec![
                "blender.exe",
                r"D:\SteamLibrary\steamapps\common\Hades II",
                "cs2.exe",
            ]
        );
    }

    #[test]
    fn row_finds_its_override_by_path_compare() {
        let mut cfg = base();
        cfg.overrides.insert(
            "d:/steamlibrary/steamapps/common/hades ii/".into(),
            GameOverride {
                clip_seconds: Some(90),
                ..GameOverride::default()
            },
        );
        cfg.overrides.insert(
            "OSU!.EXE".into(),
            GameOverride {
                microphone: Some(false),
                ..GameOverride::default()
            },
        );
        assert_eq!(
            override_of(&cfg, &row_of(&cfg, "Hades II")).and_then(|o| o.clip_seconds),
            Some(90)
        );
        assert_eq!(
            override_of(&cfg, &row_of(&cfg, "osu!.exe")).and_then(|o| o.microphone),
            Some(false)
        );
        assert_eq!(override_of(&cfg, &row_of(&cfg, "Celeste")), None);

        let mut empty = base();
        empty
            .overrides
            .insert(r"D:\Games\Celeste".into(), GameOverride::default());
        assert_eq!(override_of(&empty, &row_of(&empty, "Celeste")), None);
    }

    #[test]
    fn set_override_writes_only_overrides_and_replaces_key_in_another_form() {
        let hades_key = format!(r"{STEAM}\Hades II");
        let mut lower = base();
        lower.overrides.insert(
            r"D:\Games\Celeste".into(),
            GameOverride {
                profile: Some(EncodeProfile::Sharp),
                ..GameOverride::default()
            },
        );
        lower.overrides.insert(
            "hades ii".into(),
            GameOverride {
                clip_seconds: Some(15),
                ..GameOverride::default()
            },
        );
        lower.overrides.insert(
            hades_key.to_lowercase(),
            GameOverride {
                clip_seconds: Some(15),
                ..GameOverride::default()
            },
        );

        let after = set_override(
            &lower,
            &row_of(&lower, "Hades II"),
            &GameOverride {
                clip_seconds: Some(60),
                discord_voice: Some(false),
                ..GameOverride::default()
            },
        );
        assert_only_changed(&lower, &after, &["overrides"]);
        assert_eq!(after.overrides.len(), 3);
        assert_eq!(
            after.overrides.get(&hades_key),
            Some(&GameOverride {
                clip_seconds: Some(60),
                discord_voice: Some(false),
                ..GameOverride::default()
            })
        );
        assert!(!after.overrides.contains_key(&hades_key.to_lowercase()));
        assert_eq!(
            lower
                .overrides
                .get(&hades_key.to_lowercase())
                .and_then(|o| o.clip_seconds),
            Some(15)
        );
    }

    #[test]
    fn reset_override_removes_the_key() {
        let mut cfg = base();
        cfg.overrides.insert(
            "osu!.exe".into(),
            GameOverride {
                microphone: Some(false),
                ..GameOverride::default()
            },
        );
        let reset = set_override(&cfg, &row_of(&cfg, "osu!.exe"), &GameOverride::default());
        assert_only_changed(&cfg, &reset, &["overrides"]);
        assert!(reset.overrides.is_empty());
    }

    #[test]
    fn remove_entry_removes_its_override_and_undo_restores_it() {
        let mut cfg = base();
        cfg.overrides.insert(
            "OSU!.EXE".into(),
            GameOverride {
                microphone: Some(false),
                ..GameOverride::default()
            },
        );
        cfg.overrides.insert(
            r"D:\Games\Celeste".into(),
            GameOverride {
                clip_seconds: Some(90),
                ..GameOverride::default()
            },
        );
        let lists = lists_of(&cfg);
        let removed = remove_entry(&cfg, "osu!.exe");
        assert_eq!(removed.overrides.len(), 1);
        assert!(removed.overrides.contains_key(r"D:\Games\Celeste"));
        assert_eq!(restore(&removed, &lists), cfg);
    }

    /// The tests of `fn8_games::paths::normalize`, copied for the re-export that `fn8-app`
    /// uses for the missing folders of the index.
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
}
