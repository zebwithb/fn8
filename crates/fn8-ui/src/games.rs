//! Settings > Games (WP-U4): the scan for the index, the programs of the menu `Add game` and
//! the folder rule. The rules are in `fn8_games`; this module only asks them. The list logic of
//! the screen is in `ui/src/lib/games.ts`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use fn8_games::{GameIndex, PcFolders, Scan, can_be_library, paths};
use fn8_types::config::GamesConfig;

use crate::types::{GameProgram, GameScan};

/// The file names of the programs of fn8. The menu of `Add game` never lists them.
const FN8_PROGRAMS: [&str; 3] = ["fn8.exe", "fn8-ui.exe", "fn8-update.exe"];

/// The scan of the installed games with the settings `config` (`fn8_games::scan`), and the
/// folders of `games.folders` that are missing on `pc`.
pub fn scan_games(config: &GamesConfig, pc: &PcFolders) -> (Scan, GameScan) {
    let scan = fn8_games::scan(config);
    let view = GameScan {
        games: scan.games.clone(),
        missing_folders: missing_folders(config, pc, |path| path.is_dir()),
    };
    (scan, view)
}

/// The entries of `games.folders` that can be a library but that `exists` does not find: a
/// drive that is not connected, or a folder that is gone. A folder that the rule refuses is
/// not missing: fn8 ignores it.
pub fn missing_folders(
    config: &GamesConfig,
    pc: &PcFolders,
    exists: impl Fn(&Path) -> bool,
) -> Vec<PathBuf> {
    config
        .folders
        .iter()
        .filter(|folder| {
            let text = folder.to_string_lossy();
            can_be_library(&text, pc) && !exists(&paths::clean(&text))
        })
        .cloned()
        .collect()
}

/// The items of the menu `Add game` (`design/v2/spec.md` section 14.6): each program of
/// `running` that the index offers ([`GameIndex::offers_to_add`]), without the programs of fn8
/// and of the folder `own_folder` (the folder of `fn8-ui.exe`). One item for each path, in
/// the order of the file name.
pub fn add_menu(
    config: &GamesConfig,
    scan: Scan,
    pc: PcFolders,
    running: Vec<GameProgram>,
    own_folder: Option<&Path>,
) -> Vec<GameProgram> {
    let mut index = GameIndex::with_parts(config.clone(), fn8_games::IndexFile::builtin(), pc);
    index.set_scan(scan);
    let own = own_folder.map(|folder| paths::normalize(&folder.to_string_lossy()));
    let mut items: BTreeMap<(String, String), GameProgram> = BTreeMap::new();
    for program in running {
        let path = program.path.to_string_lossy().into_owned();
        let normalized = paths::normalize(&path);
        let exe = program.exe.to_lowercase();
        if FN8_PROGRAMS.contains(&exe.as_str())
            || own
                .as_deref()
                .is_some_and(|folder| paths::is_within(&normalized, folder))
            || !index.offers_to_add(&program.exe, &path)
        {
            continue;
        }
        items.entry((exe, normalized)).or_insert(program);
    }
    items.into_values().collect()
}

#[cfg(test)]
mod tests {
    use fn8_games::{Game, Source};

    use super::*;

    fn program(path: &str) -> GameProgram {
        GameProgram {
            exe: paths::last_part(path).to_owned(),
            path: PathBuf::from(path),
        }
    }

    fn sam() -> PcFolders {
        PcFolders {
            windows: Some(r"C:\Windows".into()),
            system: vec![r"C:\Program Files".into(), r"C:\Users\Sam".into()],
            user: vec![r"C:\Users\Sam\Documents".into()],
        }
    }

    #[test]
    fn the_menu_leaves_out_fn8_games_that_record_and_programs_that_are_not_games() {
        let scan = Scan {
            games: vec![Game {
                id: "steam:504230".into(),
                name: "Celeste".into(),
                source: Source::Steam,
                folder: PathBuf::from(r"D:\SteamLibrary\steamapps\common\Celeste"),
            }],
            ..Scan::default()
        };
        let running = vec![
            program(r"C:\Program Files\Grinding Gear Games\Path of Exile\PathOfExile.exe"),
            program(r"C:\Program Files\Blender Foundation\Blender 4.2\blender.exe"),
            program(r"C:\Program Files\Blender Foundation\Blender 4.2\blender.exe"),
            program(r"D:\SteamLibrary\steamapps\common\Celeste\Celeste.exe"),
            program(r"C:\Program Files\ShareX\ShareX.exe"),
            program(r"C:\Program Files\fn8\app\fn8.exe"),
            program(r"D:\fn8 dev\helper.exe"),
            program(r"C:\Tools\Code.exe"),
            program(r"C:\Tools\Tetris\Tetris.exe"),
        ];
        let names = |config: &GamesConfig| -> Vec<String> {
            add_menu(
                config,
                scan.clone(),
                sam(),
                running.clone(),
                Some(Path::new(r"D:\fn8 dev")),
            )
            .into_iter()
            .map(|p| p.exe)
            .collect()
        };
        let base = GamesConfig::default();
        // `code.exe` is in `not_games` of the index file.
        assert_eq!(
            names(&base),
            ["blender.exe", "PathOfExile.exe", "Tetris.exe"]
        );
        // A game that is off is in the menu, so that the user gets the fix in one place.
        let off = GamesConfig {
            deny: vec![r"D:\SteamLibrary\steamapps\common\Celeste".into()],
            ..base.clone()
        };
        assert_eq!(
            names(&off),
            [
                "blender.exe",
                "Celeste.exe",
                "PathOfExile.exe",
                "Tetris.exe"
            ]
        );
        // A program in `games.allow` records already.
        let allowed = GamesConfig {
            allow: vec!["tetris.exe".into()],
            ..base
        };
        assert_eq!(names(&allowed), ["blender.exe", "PathOfExile.exe"]);
    }

    #[test]
    fn a_folder_is_missing_when_it_can_be_a_library_and_is_not_there() {
        let config = GamesConfig {
            folders: vec![
                PathBuf::from(r"D:\Games"),
                PathBuf::from(r"E:\Itch"),
                PathBuf::from(r"C:\Windows"),
                PathBuf::from(r"F:\"),
            ],
            ..GamesConfig::default()
        };
        let missing = missing_folders(&config, &sam(), |path| path == Path::new(r"D:\Games"));
        assert_eq!(missing, [PathBuf::from(r"E:\Itch")]);
    }

    /// Live: the programs that have a window on this PC, through the rule of the menu. It
    /// opens no window and prints no name of a program.
    #[test]
    #[ignore = "live: reads the programs that have a window on this PC"]
    fn live_the_menu_of_this_pc_has_full_paths_one_time_each() {
        let running = crate::system::window_programs().unwrap();
        assert!(!running.is_empty(), "a desktop has a program with a window");
        for program in &running {
            assert!(program.path.is_absolute(), "a path that is not full");
            let name = program.path.file_name().map(|name| name.to_string_lossy());
            assert_eq!(name.as_deref(), Some(program.exe.as_str()));
        }
        let config = GamesConfig::default();
        let pc = PcFolders::of_this_pc();
        let (scan, _) = scan_games(&config, &pc);
        let with_window = running.len();
        let menu = add_menu(&config, scan, pc, running, None);
        assert!(menu.len() <= with_window);
        let keys: Vec<(String, String)> = menu
            .iter()
            .map(|p| {
                (
                    p.exe.to_lowercase(),
                    paths::normalize(&p.path.to_string_lossy()),
                )
            })
            .collect();
        assert!(
            keys.windows(2).all(|pair| pair[0] < pair[1]),
            "the menu is not in the order of the file name, or has a program 2 times"
        );
        assert!(
            keys.iter()
                .all(|(exe, _)| !FN8_PROGRAMS.contains(&exe.as_str())),
            "the menu lists a program of fn8"
        );
        println!(
            "live menu: {with_window} programs with a window, {} items in the menu",
            menu.len()
        );
    }
}
