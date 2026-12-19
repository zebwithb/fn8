//! The decision for the window that gets focus (`docs/games.md`, section "How fn8 decides").

use std::collections::{HashMap, HashSet};

use fn8_types::config::GamesConfig;
use fn8_types::events::ForegroundWindow;

use crate::folders::{PcFolders, can_be_library};
use crate::index_file::IndexFile;
use crate::names::{exe_stem, safe_name};
use crate::paths;
use crate::scan::{Game, Scan};

/// Why the index decided as it did. The first rule that fits decides.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Reason {
    /// Rule 1: Windows gave no path for the program. No buffer.
    NoPath,
    /// Rule 2: the program fits an entry of `games.deny`. No buffer.
    Denied,
    /// Rule 3: the program fits an entry of `games.allow`. Buffer.
    Allowed,
    /// Rule 4: `games.auto_arm` is off. No buffer.
    AutoArmOff,
    /// Rule 5: the file name is in `not_games` of the index file. No buffer.
    NotAGame,
    /// Rule 5: the program is below the folder of a Steam tool. No buffer.
    SteamTool,
    /// Rule 6: the program is below the folder of a game that the scan found. Buffer.
    GameFolder,
    /// Rule 6: the file name is in `games` of the index file. Buffer.
    KnownExe,
    /// Rule 6: the program is below a library folder. Buffer.
    LibraryFolder,
    /// Rule 7: an unknown program with a fullscreen window. Buffer.
    Fullscreen,
    /// Rule 8: an unknown program with a window that is not fullscreen. No buffer.
    NotFullscreen,
}

impl Reason {
    /// True if the buffer starts.
    pub fn records(self) -> bool {
        matches!(
            self,
            Reason::Allowed
                | Reason::GameFolder
                | Reason::KnownExe
                | Reason::LibraryFolder
                | Reason::Fullscreen
        )
    }

    /// True if a new scan can give the program a better name: the index does not know it,
    /// it is not in `not_games`, and it is fullscreen or below a library folder.
    pub fn wants_scan(self) -> bool {
        matches!(self, Reason::LibraryFolder | Reason::Fullscreen)
    }
}

/// The decision for one window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decision {
    /// Start the buffer.
    pub record: bool,
    /// The name of the game for the clip folder, the clip file, the tray and `Status.game`.
    pub name: String,
    /// The rule that decided.
    pub reason: Reason,
}

/// One entry of `games.allow` or `games.deny` (also a key of `games.overrides`), in the form
/// that the rules compare (`docs/games.md`, section 4).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Entry {
    /// A file name in lowercase: fits the program with that file name.
    Exe(String),
    /// A normalized absolute path ([`paths::normalize`]): fits the program or each program
    /// below that folder.
    Path(String),
}

impl Entry {
    /// The entry of the config text `raw`: a file name, or an absolute path. A blank text or a
    /// relative path is no entry (`None`).
    pub fn new(raw: &str) -> Option<Entry> {
        let raw = raw.trim();
        if raw.is_empty() {
            None
        } else if !raw.contains(['\\', '/']) {
            Some(Entry::Exe(raw.to_lowercase()))
        } else if paths::is_absolute(raw) {
            Some(Entry::Path(paths::normalize(raw)))
        } else {
            None
        }
    }

    /// True if the entry fits the program with the lowercase file name `exe` at the
    /// normalized path `path` ([`paths::normalize`]).
    pub fn fits(&self, exe: &str, path: &str) -> bool {
        match self {
            Entry::Exe(name) => name == exe,
            Entry::Path(folder) => paths::is_within(path, folder),
        }
    }
}

/// Where a program is, as the index sees it.
enum Place<'a> {
    /// Below the folder of a game that the scan found.
    Game(&'a Game),
    /// Below a library folder. The name of the first folder below the library folder, if the
    /// program is not directly in the library folder.
    Library(Option<&'a str>),
    /// Somewhere else.
    Outside,
}

/// The settings, the last scan and the index file, with one decision function.
#[derive(Clone, Debug)]
pub struct GameIndex {
    config: GamesConfig,
    scan: Scan,
    file: &'static IndexFile,
    pc: PcFolders,
    allow: Vec<Entry>,
    deny: Vec<Entry>,
    game_folders: HashMap<String, usize>,
    libraries: HashSet<String>,
    not_game_folders: HashSet<String>,
}

impl GameIndex {
    /// An index with `config`, the index file of this build, the folders of this PC and no
    /// scan yet.
    pub fn new(config: GamesConfig) -> GameIndex {
        GameIndex::with_parts(config, IndexFile::builtin(), PcFolders::of_this_pc())
    }

    /// An index with an own index file and own folders of the PC (tests).
    pub fn with_parts(config: GamesConfig, file: &'static IndexFile, pc: PcFolders) -> GameIndex {
        let mut index = GameIndex {
            config,
            scan: Scan::default(),
            file,
            pc,
            allow: Vec::new(),
            deny: Vec::new(),
            game_folders: HashMap::new(),
            libraries: HashSet::new(),
            not_game_folders: HashSet::new(),
        };
        index.rebuild();
        index
    }

    /// The settings.
    pub fn config(&self) -> &GamesConfig {
        &self.config
    }

    /// The last scan (empty before the first scan ends).
    pub fn scan(&self) -> &Scan {
        &self.scan
    }

    /// Uses new settings from now on (config reload).
    pub fn set_config(&mut self, config: GamesConfig) {
        self.config = config;
        self.rebuild();
    }

    /// Uses the result of a new scan from now on.
    pub fn set_scan(&mut self, scan: Scan) {
        self.scan = scan;
        self.rebuild();
    }

    /// True if an entry of `games.deny` fits the program at `path` with the file name `exe`
    /// (rule 2). fn8 uses it after a config reload to stop the buffer of an armed game.
    pub fn is_denied(&self, exe: &str, path: &str) -> bool {
        let path = paths::normalize(path);
        let exe = if exe.trim().is_empty() {
            paths::last_part(&path).to_owned()
        } else {
            exe.trim().to_lowercase()
        };
        self.deny.iter().any(|entry| entry.fits(&exe, &path))
    }

    /// True if the menu of `Add game` (`design/v2/spec.md` section 14.6) lists the program at
    /// `path` with the file name `exe`: fn8 does not record it in a window that is not
    /// fullscreen, its file name is not in `not_games` of the index file, and it is not below
    /// the folder of a Steam tool. A scan game that is off, and each game while
    /// `games.auto_arm` is off, is listed.
    pub fn offers_to_add(&self, exe: &str, path: &str) -> bool {
        let decision = self.decide(&ForegroundWindow {
            hwnd: 0,
            pid: 0,
            exe: exe.to_owned(),
            path: path.to_owned(),
            fullscreen: false,
        });
        if decision.record || decision.reason == Reason::NoPath {
            return false;
        }
        let path = paths::normalize(path);
        let exe = if exe.trim().is_empty() {
            paths::last_part(&path).to_owned()
        } else {
            exe.trim().to_lowercase()
        };
        !self.file.is_not_game(&exe)
            && !paths::ancestors(&path).any(|folder| self.not_game_folders.contains(folder))
    }

    /// The decision for `window`: start the buffer or not, the name, and the rule.
    pub fn decide(&self, window: &ForegroundWindow) -> Decision {
        let path = paths::normalize(&window.path);
        let exe_text = if window.exe.trim().is_empty() {
            paths::last_part(&window.path)
        } else {
            window.exe.trim()
        };
        let exe = exe_text.to_lowercase();
        let place = self.place(&path, &window.path);
        let known = self.file.game_name(&exe);
        let name = match place {
            Place::Game(game) => safe_name(&game.name),
            _ => None,
        }
        .or_else(|| known.map(str::to_owned))
        .or_else(|| match place {
            Place::Library(Some(first)) => safe_name(first),
            _ => None,
        })
        .unwrap_or_else(|| exe_stem(exe_text));

        let reason = if path.is_empty() {
            Reason::NoPath
        } else if self.deny.iter().any(|entry| entry.fits(&exe, &path)) {
            Reason::Denied
        } else if self.allow.iter().any(|entry| entry.fits(&exe, &path)) {
            Reason::Allowed
        } else if !self.config.auto_arm {
            Reason::AutoArmOff
        } else if self.file.is_not_game(&exe) {
            Reason::NotAGame
        } else if paths::ancestors(&path).any(|folder| self.not_game_folders.contains(folder)) {
            Reason::SteamTool
        } else if matches!(place, Place::Game(_)) {
            Reason::GameFolder
        } else if known.is_some() {
            Reason::KnownExe
        } else if matches!(place, Place::Library(_)) {
            Reason::LibraryFolder
        } else if window.fullscreen {
            Reason::Fullscreen
        } else {
            Reason::NotFullscreen
        };
        Decision {
            record: reason.records(),
            name,
            reason,
        }
    }

    /// The game folder (the deepest) or else the library folder (the deepest) above the
    /// program. `path` is normalized, `raw` is the path as Windows gave it.
    fn place<'a>(&'a self, path: &str, raw: &'a str) -> Place<'a> {
        if let Some(&at) = paths::ancestors(path).find_map(|folder| self.game_folders.get(folder)) {
            return Place::Game(&self.scan.games[at]);
        }
        let Some(library) = paths::ancestors(path).find(|folder| self.libraries.contains(*folder))
        else {
            return Place::Outside;
        };
        let depth = parts(library).count();
        let all: Vec<&str> = parts(raw).collect();
        // The first folder below the library: not the program file itself.
        Place::Library((all.len() > depth + 1).then(|| all[depth]))
    }

    /// Builds the lookup tables from the settings and the scan.
    fn rebuild(&mut self) {
        self.allow = self
            .config
            .allow
            .iter()
            .filter_map(|raw| Entry::new(raw))
            .collect();
        self.deny = self
            .config
            .deny
            .iter()
            .filter_map(|raw| Entry::new(raw))
            .collect();
        self.game_folders = self
            .scan
            .games
            .iter()
            .enumerate()
            .map(|(at, game)| (paths::normalize(&game.folder.to_string_lossy()), at))
            .collect();
        let configured = self
            .config
            .folders
            .iter()
            .map(|folder| folder.to_string_lossy())
            .filter(|folder| can_be_library(folder, &self.pc))
            .map(|folder| paths::normalize(&folder));
        self.libraries = self
            .scan
            .libraries
            .iter()
            .map(|folder| paths::normalize(&folder.to_string_lossy()))
            .chain(configured)
            .filter(|folder| !paths::is_drive_root(folder))
            .collect();
        self.not_game_folders = self
            .scan
            .not_game_folders
            .iter()
            .map(|folder| paths::normalize(&folder.to_string_lossy()))
            .collect();
    }
}

/// The parts of a path between its separators (`\` or `/`), without a `\\?\` prefix.
fn parts(path: &str) -> impl Iterator<Item = &str> {
    let path = path.trim().trim_matches('"');
    let path = path.strip_prefix(r"\\?\").unwrap_or(path);
    path.split(['\\', '/']).filter(|part| !part.is_empty())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::scan::Source;

    fn window(path: &str, fullscreen: bool) -> ForegroundWindow {
        ForegroundWindow {
            hwnd: 1,
            pid: 2,
            exe: paths::last_part(path).to_owned(),
            path: path.to_owned(),
            fullscreen,
        }
    }

    fn scanned() -> Scan {
        Scan {
            games: vec![
                Game {
                    id: "riot:valorant.live".into(),
                    name: "VALORANT".into(),
                    source: Source::Riot,
                    folder: PathBuf::from("C:/Riot Games/VALORANT/live"),
                },
                Game {
                    id: "steam:504230".into(),
                    name: "Celeste".into(),
                    source: Source::Steam,
                    folder: PathBuf::from(r"D:\SteamLibrary\steamapps\common\Celeste"),
                },
            ],
            libraries: vec![PathBuf::from(r"D:\SteamLibrary\steamapps\common")],
            not_game_folders: vec![PathBuf::from(
                r"D:\SteamLibrary\steamapps\common\Lossless Scaling",
            )],
        }
    }

    /// The folders of an invented PC: Windows on drive C, the profile of Sam.
    fn sam_pc() -> PcFolders {
        PcFolders {
            windows: Some(r"C:\Windows".into()),
            system: vec![r"C:\Program Files".into(), r"C:\Users\Sam".into()],
            user: vec![r"C:\Users\Sam\Documents".into()],
        }
    }

    fn index(config: GamesConfig) -> GameIndex {
        let mut index = GameIndex::with_parts(config, IndexFile::builtin(), sam_pc());
        index.set_scan(scanned());
        index
    }

    const VALORANT: &str =
        r"C:\Riot Games\VALORANT\live\ShooterGame\Binaries\Win64\VALORANT-Win64-Shipping.exe";
    const CELESTE: &str = r"D:\SteamLibrary\steamapps\common\Celeste\Celeste.exe";

    /// One case or more for each row of the rules, and the order between the rows.
    #[test]
    fn each_rule_and_the_order_of_the_rules() {
        let base = GamesConfig {
            folders: vec![PathBuf::from(r"E:\Games")],
            ..GamesConfig::default()
        };
        let allow = |entries: &[&str]| GamesConfig {
            allow: entries.iter().map(|e| e.to_string()).collect(),
            ..base.clone()
        };
        let cases: Vec<(&str, GamesConfig, ForegroundWindow, Reason)> = vec![
            // 1. No path.
            ("no path", base.clone(), window("", true), Reason::NoPath),
            // 2. Deny, by file name, by program path and by folder. Deny wins over allow.
            (
                "deny name",
                GamesConfig {
                    deny: vec!["Celeste.exe".into()],
                    ..base.clone()
                },
                window(CELESTE, true),
                Reason::Denied,
            ),
            (
                "deny folder wins over allow",
                GamesConfig {
                    deny: vec![r"D:/SteamLibrary/steamapps/common/Celeste/".into()],
                    allow: vec!["celeste.exe".into()],
                    ..base.clone()
                },
                window(CELESTE, true),
                Reason::Denied,
            ),
            // 3. Allow: in a small window, with auto_arm off, and for a file in not_games.
            (
                "allow name small window",
                allow(&["notepad2.exe"]),
                window(r"C:\Tools\notepad2.exe", false),
                Reason::Allowed,
            ),
            (
                "allow wins when auto_arm is off",
                GamesConfig {
                    auto_arm: false,
                    ..allow(&[r"E:\Games\Celeste\Celeste.exe"])
                },
                window(r"E:\Games\Celeste\Celeste.exe", false),
                Reason::Allowed,
            ),
            (
                "allow wins over not_games",
                allow(&["CHROME.EXE"]),
                window(r"C:\Apps\chrome.exe", true),
                Reason::Allowed,
            ),
            (
                "allow folder",
                allow(&[r"C:\Tools"]),
                window(r"C:\Tools\Sub\tool.exe", false),
                Reason::Allowed,
            ),
            (
                "allow folder border",
                allow(&[r"C:\Tool"]),
                window(r"C:\Tools\tool.exe", false),
                Reason::NotFullscreen,
            ),
            (
                "relative allow entry fits nothing",
                allow(&[r"Tools\tool.exe"]),
                window(r"C:\Tools\tool.exe", false),
                Reason::NotFullscreen,
            ),
            // 4. auto_arm off.
            (
                "auto_arm off",
                GamesConfig {
                    auto_arm: false,
                    ..base.clone()
                },
                window(VALORANT, true),
                Reason::AutoArmOff,
            ),
            // 5. not_games wins over a game folder; a Steam tool folder.
            (
                "not_games",
                base.clone(),
                window(r"C:\Apps\ShareX\ShareX.exe", true),
                Reason::NotAGame,
            ),
            (
                "not_games wins over a game folder",
                base.clone(),
                window(
                    r"D:\SteamLibrary\steamapps\common\Celeste\UnityCrashHandler64.exe",
                    true,
                ),
                Reason::NotAGame,
            ),
            (
                "steam tool",
                base.clone(),
                window(
                    r"D:\SteamLibrary\steamapps\common\Lossless Scaling\LS.exe",
                    true,
                ),
                Reason::SteamTool,
            ),
            // 6. A game folder wins over a window that is not fullscreen. The index file. A
            // library folder.
            (
                "game folder small window",
                base.clone(),
                window(CELESTE, false),
                Reason::GameFolder,
            ),
            (
                "index file",
                base.clone(),
                window(r"C:\Games\osu!\osu!.exe", false),
                Reason::KnownExe,
            ),
            (
                "steam library, a folder the scan did not see",
                base.clone(),
                window(
                    r"D:\SteamLibrary\steamapps\common\New Game\bin\new.exe",
                    false,
                ),
                Reason::LibraryFolder,
            ),
            (
                "configured folder",
                base.clone(),
                window(r"e:\games\Cave Story\Doukutsu.exe", false),
                Reason::LibraryFolder,
            ),
            // 7 and 8. Fullscreen or not.
            (
                "unknown fullscreen",
                base.clone(),
                window(r"C:\Other\other.exe", true),
                Reason::Fullscreen,
            ),
            (
                "unknown window",
                base.clone(),
                window(r"C:\Other\other.exe", false),
                Reason::NotFullscreen,
            ),
        ];
        for (label, config, w, want) in cases {
            let decision = index(config).decide(&w);
            assert_eq!(decision.reason, want, "{label}");
            assert_eq!(decision.record, want.records(), "{label}");
        }
    }

    #[test]
    fn names_follow_the_first_rule_that_fits() {
        let config = GamesConfig {
            folders: vec![PathBuf::from(r"E:\Games")],
            ..GamesConfig::default()
        };
        let index = index(config);
        let name = |path: &str| index.decide(&window(path, false)).name;
        // 1. The game folder, also from a path with `/` and another case.
        assert_eq!(name(VALORANT), "VALORANT");
        assert_eq!(name("c:/riot games/valorant/live/x.exe"), "VALORANT");
        // 2. The index file.
        assert_eq!(
            name(r"C:\Program Files\Roblox\RobloxPlayerBeta.exe"),
            "Roblox"
        );
        // 3. The first folder below a library folder, in its own case, made safe.
        assert_eq!(name(r"E:\Games\F.E.A.R.\bin\fear.exe"), "F.E.A.R");
        assert_eq!(
            name(r"D:\SteamLibrary\steamapps\common\New Game\new.exe"),
            "New Game"
        );
        // 4. The file name without `.exe`.
        assert_eq!(name(r"E:\Games\loose.exe"), "loose");
        assert_eq!(name(r"C:\Other\Some-Game.exe"), "Some-Game");
        // The folder border: `Celeste2` is not below the folder of `Celeste`.
        assert_eq!(
            name(r"D:\SteamLibrary\steamapps\common\Celeste2\c2.exe"),
            "Celeste2"
        );
    }

    #[test]
    fn folders_before_the_first_scan_and_unusable_folders() {
        let config = GamesConfig {
            folders: vec![
                PathBuf::from(r"E:\Games"),
                PathBuf::from(r"F:\"),
                PathBuf::from(r"C:\"),
                PathBuf::from(r"C:\Users\Sam\Documents"),
            ],
            ..GamesConfig::default()
        };
        let index = GameIndex::with_parts(config, IndexFile::builtin(), sam_pc());
        assert_eq!(
            index
                .decide(&window(r"E:\Games\Celeste\Celeste.exe", false))
                .reason,
            Reason::LibraryFolder
        );
        assert_eq!(
            index
                .decide(&window(r"F:\Celeste\Celeste.exe", false))
                .reason,
            Reason::NotFullscreen
        );
        assert_eq!(
            index
                .decide(&window(r"C:\Celeste\Celeste.exe", false))
                .reason,
            Reason::NotFullscreen
        );
        assert_eq!(
            index
                .decide(&window(r"C:\Users\Sam\Documents\Tool\tool.exe", false))
                .reason,
            Reason::NotFullscreen
        );
        // Before the scan the index knows no launcher folder.
        assert_eq!(
            index.decide(&window(VALORANT, false)).reason,
            Reason::KnownExe
        );
    }

    /// The menu of `Add game` leaves out what fn8 records, `not_games` and Steam tools, and
    /// lists a scan game that is off and each game while `auto_arm` is off.
    #[test]
    fn the_add_menu_lists_programs_that_fn8_does_not_record() {
        let offers = |config: GamesConfig, path: &str| {
            index(config).offers_to_add(paths::last_part(path), path)
        };
        let base = GamesConfig::default();
        // fn8 records it already.
        assert!(!offers(base.clone(), CELESTE));
        assert!(!offers(base.clone(), r"C:\Games\osu!\osu!.exe"));
        let allowed = GamesConfig {
            allow: vec!["tool.exe".into()],
            ..base.clone()
        };
        assert!(!offers(allowed, r"C:\Tools\tool.exe"));
        // Not a game, a Steam tool, no path.
        assert!(!offers(base.clone(), r"C:\Apps\ShareX\ShareX.exe"));
        assert!(!offers(
            base.clone(),
            r"D:\SteamLibrary\steamapps\common\Lossless Scaling\LS.exe"
        ));
        assert!(!offers(base.clone(), ""));
        // A program in a window that fn8 does not know.
        assert!(offers(base.clone(), r"C:\Tools\tool.exe"));
        // A scan game that is off, and a game while auto_arm is off.
        let off = GamesConfig {
            deny: vec![r"D:\SteamLibrary\steamapps\common\Celeste".into()],
            ..base.clone()
        };
        assert!(offers(off, CELESTE));
        let auto_off = GamesConfig {
            auto_arm: false,
            ..base.clone()
        };
        assert!(offers(auto_off.clone(), CELESTE));
        // Also while auto_arm is off, a program of `not_games` is not listed.
        assert!(!offers(auto_off, r"C:\Apps\ShareX\ShareX.exe"));
    }
}
