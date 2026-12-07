//! The index file that ships with fn8: `crates/fn8-games/index.toml`.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use serde::Deserialize;

use crate::names::safe_name;

/// The text of the index file, compiled into fn8.
const INDEX_TOML: &str = include_str!("../index.toml");

/// File names that are too common to name one game.
const GENERIC_EXES: &[&str] = &[
    "app.exe",
    "client.exe",
    "game.exe",
    "java.exe",
    "javaw.exe",
    "launcher.exe",
    "main.exe",
    "play.exe",
    "start.exe",
];

/// The 3 lists of the index file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexFile {
    not_games: HashSet<String>,
    steam_not_games: HashSet<u32>,
    games: HashMap<String, String>,
}

/// The file as TOML gives it, before the checks.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawIndex {
    not_games: Vec<String>,
    steam_not_games: Vec<u32>,
    games: Vec<(String, String)>,
}

impl IndexFile {
    /// The index file of this build. A test checks it, so the parse cannot fail.
    pub fn builtin() -> &'static IndexFile {
        static FILE: LazyLock<IndexFile> = LazyLock::new(|| {
            IndexFile::parse(INDEX_TOML).unwrap_or_else(|err| panic!("index.toml: {err}"))
        });
        &FILE
    }

    /// Reads and checks an index file. The error names the first broken rule: a file name not
    /// in lowercase or without `.exe`, a list not sorted, a duplicate, a file name in
    /// `not_games` and in `games`, a generic file name in `games`, a game name that is not safe
    /// for a folder, or an app ID that is not a number.
    pub fn parse(text: &str) -> Result<IndexFile, String> {
        let raw: RawIndex = toml::from_str(text).map_err(|err| err.to_string())?;
        check_exes("not_games", raw.not_games.iter().map(String::as_str))?;
        check_exes("games", raw.games.iter().map(|(exe, _)| exe.as_str()))?;
        if let Some(pair) = raw
            .steam_not_games
            .windows(2)
            .find(|pair| pair[0] >= pair[1])
        {
            return Err(format!(
                "steam_not_games: {} is not before {}",
                pair[0], pair[1]
            ));
        }
        let not_games: HashSet<String> = raw.not_games.into_iter().collect();
        for (exe, name) in &raw.games {
            if not_games.contains(exe) {
                return Err(format!("{exe} is in not_games and in games"));
            }
            if GENERIC_EXES.contains(&exe.as_str()) {
                return Err(format!("games: {exe} is too generic to name one game"));
            }
            if safe_name(name).as_deref() != Some(name.as_str()) {
                return Err(format!("games: the name {name:?} is not safe for a folder"));
            }
        }
        Ok(IndexFile {
            not_games,
            steam_not_games: raw.steam_not_games.into_iter().collect(),
            games: raw.games.into_iter().collect(),
        })
    }

    /// True if `exe` (a file name in lowercase) never starts the buffer.
    pub fn is_not_game(&self, exe: &str) -> bool {
        self.not_games.contains(exe)
    }

    /// True if the Steam app `app_id` is a tool, not a game.
    pub fn is_steam_tool(&self, app_id: u32) -> bool {
        self.steam_not_games.contains(&app_id)
    }

    /// The game name for `exe` (a file name in lowercase), if the file lists it.
    pub fn game_name(&self, exe: &str) -> Option<&str> {
        self.games.get(exe).map(String::as_str)
    }
}

/// Checks one list of file names: lowercase, `.exe`, no folder, sorted, no duplicate.
fn check_exes<'a>(list: &str, exes: impl Iterator<Item = &'a str>) -> Result<(), String> {
    let mut last: Option<&str> = None;
    for exe in exes {
        if exe != exe.to_lowercase() {
            return Err(format!("{list}: {exe} is not in lowercase"));
        }
        if exe.len() <= 4 || !exe.ends_with(".exe") || exe.contains(['\\', '/']) {
            return Err(format!("{list}: {exe} is not a file name with .exe"));
        }
        if let Some(before) = last {
            if before == exe {
                return Err(format!("{list}: {exe} is there 2 times"));
            }
            if before > exe {
                return Err(format!(
                    "{list}: {exe} is not sorted, it must come before {before}"
                ));
            }
        }
        last = Some(exe);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_index_file_is_valid_and_has_the_required_entries() {
        let file = IndexFile::parse(INDEX_TOML).unwrap();
        for exe in [
            "sharex.exe",
            "nvidia overlay.exe",
            "nvidia share.exe",
            "nvidia app.exe",
            "textinputhost.exe",
            "gamebar.exe",
            "losslessscaling.exe",
            "wallpaper32.exe",
            "wallpaper64.exe",
            "battle.net.exe",
            "epicgameslauncher.exe",
            "riot client.exe",
            "riotclientservices.exe",
            "riotclientux.exe",
            "leagueclient.exe",
            "leagueclientux.exe",
            "leagueclientuxrender.exe",
            "upc.exe",
            "ubisoftconnect.exe",
            "eadesktop.exe",
            "galaxyclient.exe",
            "unitycrashhandler64.exe",
            "unitycrashhandler32.exe",
            "crashreportclient.exe",
            "crashpad_handler.exe",
            "createdump.exe",
            "epicwebhelper.exe",
            "ueprereqsetup_x64.exe",
            "vc_redist.x64.exe",
            "vc_redist.x86.exe",
            "dxsetup.exe",
            // Entries of the old list in fn8-input.
            "explorer.exe",
            "chrome.exe",
            "stremio-shell-ng.exe",
            "fn8.exe",
            "fn8-ui.exe",
            // WP-R3: remote desktop clients and system windows. `msrdc.exe` once armed the
            // buffer.
            "msrdc.exe",
            "msrdcw.exe",
            "mstsc.exe",
            "vmconnect.exe",
            "anydesk.exe",
            "teamviewer.exe",
            "rustdesk.exe",
            "vncviewer.exe",
            "consent.exe",
            "logonui.exe",
            "werfault.exe",
        ] {
            assert!(file.is_not_game(exe), "{exe} must be in not_games");
        }
        for app_id in [228980, 250820, 993090, 431960] {
            assert!(
                file.is_steam_tool(app_id),
                "{app_id} must be in steam_not_games"
            );
        }
        for (exe, name) in [
            ("valorant-win64-shipping.exe", "VALORANT"),
            ("overwatch.exe", "Overwatch"),
            ("league of legends.exe", "League of Legends"),
            ("cs2.exe", "Counter-Strike 2"),
            ("robloxplayerbeta.exe", "Roblox"),
            ("osu!.exe", "osu!"),
            ("genshinimpact.exe", "Genshin Impact"),
            ("fortniteclient-win64-shipping.exe", "Fortnite"),
            ("escapefromtarkov.exe", "Escape from Tarkov"),
        ] {
            assert_eq!(file.game_name(exe), Some(name));
        }
        assert!(file.games.len() >= 25, "{} games", file.games.len());
    }

    #[test]
    fn each_rule_rejects_a_bad_file() {
        let good = "not_games = [\"a.exe\", \"b.exe\"]\nsteam_not_games = [1, 2]\ngames = [[\"c.exe\", \"Celeste\"], [\"d.exe\", \"Dota 2\"]]\n";
        assert!(IndexFile::parse(good).is_ok());
        let bad = [
            ("uppercase", good.replace("\"a.exe\"", "\"A.exe\"")),
            ("no .exe", good.replace("\"b.exe\"", "\"b.bat\"")),
            ("a folder", good.replace("\"b.exe\"", "\"x\\\\b.exe\"")),
            (
                "not sorted",
                good.replace("[\"a.exe\", \"b.exe\"]", "[\"b.exe\", \"a.exe\"]"),
            ),
            (
                "duplicate",
                good.replace("[\"a.exe\", \"b.exe\"]", "[\"a.exe\", \"a.exe\"]"),
            ),
            ("games not sorted", good.replace("\"c.exe\"", "\"e.exe\"")),
            ("in both lists", good.replace("\"c.exe\"", "\"b.exe\"")),
            (
                "app ID not a number",
                good.replace("[1, 2]", "[1, \"two\"]"),
            ),
            ("app IDs not sorted", good.replace("[1, 2]", "[2, 1]")),
            (
                "generic file name",
                good.replace("\"c.exe\"", "\"game.exe\""),
            ),
            ("unsafe name", good.replace("Celeste", "Celeste: Farewell")),
            ("unknown list", format!("{good}extra = []\n")),
        ];
        for (rule, text) in bad {
            assert!(
                IndexFile::parse(&text).is_err(),
                "{rule} must fail:\n{text}"
            );
        }
    }
}
