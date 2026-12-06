//! Launchers that the scan finds in the uninstall keys: Riot, Battle.net and the EA app.

use std::path::Path;

use super::{Found, RegEntry, Source, new_game};

/// The prefix of the Riot keys: `Riot Game <product>.<patchline>`.
const RIOT_PREFIX: &str = "riot game ";
/// The prefix of the Ubisoft keys: `Uplay Install <id>`.
const UPLAY_PREFIX: &str = "uplay install ";
/// The uninstaller of Battle.net games, in lowercase.
const BLIZZARD_MARKER: &str = "blizzard uninstaller.exe";
/// The folder of the uninstallers of the EA app, in lowercase.
const EA_MARKER: &str = r"\eainstaller\";

/// True if the uninstall key `key` with the value `uninstall_string` can name a game of Riot,
/// Ubisoft, Battle.net or the EA app. The reader reads the other values only for these keys.
pub(crate) fn may_name_a_game(key: &str, uninstall_string: &str) -> bool {
    let key = key.to_lowercase();
    let uninstall = uninstall_string.to_lowercase().replace('/', "\\");
    key.starts_with(RIOT_PREFIX)
        || key.starts_with(UPLAY_PREFIX)
        || uninstall.contains(BLIZZARD_MARKER)
        || uninstall.contains(EA_MARKER)
}

/// Riot: keys `Riot Game <product>.<patchline>`, without the Riot Client.
pub(crate) fn riot(entries: &[RegEntry], exists: &dyn Fn(&Path) -> bool) -> Found {
    let games = entries.iter().filter_map(|entry| {
        let key = entry.key.to_lowercase();
        let rest = key.strip_prefix(RIOT_PREFIX)?.trim();
        let (product, _patchline) = rest.split_once('.')?;
        if product.is_empty() || product == "riot_client" {
            return None;
        }
        new_game(
            format!("riot:{rest}"),
            entry.get("DisplayName"),
            entry.get("InstallLocation"),
            Source::Riot,
            exists,
        )
    });
    Found {
        games: games.collect(),
        ..Found::default()
    }
}

/// Battle.net: keys whose uninstaller is `Blizzard Uninstaller.exe`, without the launcher
/// (key `Battle.net`).
pub(crate) fn battle_net(entries: &[RegEntry], exists: &dyn Fn(&Path) -> bool) -> Found {
    by_uninstaller(
        entries,
        BLIZZARD_MARKER,
        "battle_net",
        Source::BattleNet,
        exists,
        |key| key.eq_ignore_ascii_case("Battle.net"),
    )
}

/// The EA app: keys whose uninstaller is in a folder `EAInstaller`.
pub(crate) fn ea(entries: &[RegEntry], exists: &dyn Fn(&Path) -> bool) -> Found {
    by_uninstaller(entries, EA_MARKER, "ea", Source::Ea, exists, |_| false)
}

/// The keys whose `UninstallString` holds `marker` (lowercase, `\` separators).
fn by_uninstaller(
    entries: &[RegEntry],
    marker: &str,
    prefix: &str,
    source: Source,
    exists: &dyn Fn(&Path) -> bool,
    skip: impl Fn(&str) -> bool,
) -> Found {
    let games = entries.iter().filter_map(|entry| {
        let uninstall = entry
            .get("UninstallString")
            .to_lowercase()
            .replace('/', "\\");
        if !uninstall.contains(marker) || skip(&entry.key) {
            return None;
        }
        new_game(
            format!("{prefix}:{}", entry.key.to_lowercase()),
            entry.get("DisplayName"),
            entry.get("InstallLocation"),
            source,
            exists,
        )
    });
    Found {
        games: games.collect(),
        ..Found::default()
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::super::tests::entry;
    use super::*;

    fn yes(_: &Path) -> bool {
        true
    }

    #[test]
    fn riot_finds_games_with_both_slash_kinds_and_leaves_out_the_client() {
        let entries = [
            entry(
                "Riot Game valorant.live",
                &[
                    ("DisplayName", "VALORANT"),
                    ("InstallLocation", "C:/Riot Games/VALORANT/live"),
                ],
            ),
            entry(
                "Riot Game league_of_legends.live",
                &[
                    ("DisplayName", "League of Legends"),
                    ("InstallLocation", r"C:\Riot Games\League of Legends"),
                ],
            ),
            entry(
                "Riot Game Riot_Client.",
                &[
                    ("DisplayName", "Riot Client"),
                    ("InstallLocation", r"C:\Riot Games\Riot Client"),
                ],
            ),
            entry(
                "Riot Vanguard",
                &[
                    ("DisplayName", "Riot Vanguard"),
                    ("InstallLocation", r"C:\Program Files\Riot Vanguard"),
                ],
            ),
        ];
        let found = riot(&entries, &yes);
        let games: Vec<(&str, &str, PathBuf)> = found
            .games
            .iter()
            .map(|g| (g.id.as_str(), g.name.as_str(), g.folder.clone()))
            .collect();
        assert_eq!(
            games,
            [
                (
                    "riot:valorant.live",
                    "VALORANT",
                    PathBuf::from(r"C:\Riot Games\VALORANT\live")
                ),
                (
                    "riot:league_of_legends.live",
                    "League of Legends",
                    PathBuf::from(r"C:\Riot Games\League of Legends")
                ),
            ]
        );
    }

    #[test]
    fn battle_net_finds_blizzard_games_and_leaves_out_the_launcher() {
        let uninstaller = r#""C:\ProgramData\Battle.net\Agent\Blizzard Uninstaller.exe" --lang=enUS --uid=prometheus"#;
        let entries = [
            entry(
                "Overwatch",
                &[
                    ("DisplayName", "Overwatch"),
                    ("InstallLocation", r"C:\Program Files (x86)\Overwatch"),
                    ("UninstallString", uninstaller),
                ],
            ),
            entry(
                "Battle.net",
                &[
                    ("DisplayName", "Battle.net"),
                    ("InstallLocation", r"C:\Program Files (x86)\Battle.net"),
                    ("UninstallString", uninstaller),
                ],
            ),
            entry(
                "Other",
                &[
                    ("DisplayName", "Other"),
                    ("InstallLocation", r"C:\Other"),
                    ("UninstallString", r"C:\Other\uninstall.exe"),
                ],
            ),
        ];
        let found = battle_net(&entries, &yes);
        assert_eq!(found.games.len(), 1);
        assert_eq!(found.games[0].id, "battle_net:overwatch");
        assert_eq!(found.games[0].name, "Overwatch");
    }

    #[test]
    fn ea_finds_games_by_their_uninstaller() {
        let entries = [
            entry(
                "{1A2B}",
                &[
                    ("DisplayName", "Apex Legends"),
                    ("InstallLocation", r"C:\Program Files\EA Games\Apex"),
                    (
                        "UninstallString",
                        r"C:\Program Files\Common Files\EAInstaller\Apex\Cleanup.exe uninstall_game -autologging",
                    ),
                ],
            ),
            entry(
                "EA app",
                &[
                    ("DisplayName", "EA app"),
                    (
                        "InstallLocation",
                        r"C:\Program Files\Electronic Arts\EA Desktop",
                    ),
                    (
                        "UninstallString",
                        r"C:\Program Files\Electronic Arts\EA Desktop\uninstall.exe",
                    ),
                ],
            ),
        ];
        let found = ea(&entries, &yes);
        assert_eq!(found.games.len(), 1);
        assert_eq!(found.games[0].name, "Apex Legends");
        assert_eq!(
            found.games[0].folder,
            PathBuf::from(r"C:\Program Files\EA Games\Apex")
        );
    }
}
