//! Ubisoft Connect: `HKLM\SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs\<id>`, value
//! `InstallDir`. The name comes from the uninstall key `Uplay Install <id>`, else from the
//! folder.

use std::path::Path;

use super::{Found, RegEntry, Source, SourceError, new_game, read_entries};
use crate::reg::{HKEY_LOCAL_MACHINE, Key};

/// The games of the `Installs` keys (`key` = the id, value `InstallDir`).
pub(crate) fn collect(
    installs: &[RegEntry],
    uninstall: &[RegEntry],
    exists: &dyn Fn(&Path) -> bool,
) -> Found {
    let games = installs.iter().filter_map(|install| {
        let id = install.key.trim();
        let wanted = format!("Uplay Install {id}");
        let name = uninstall
            .iter()
            .find(|entry| entry.key.eq_ignore_ascii_case(&wanted))
            .map_or("", |entry| entry.get("DisplayName"));
        new_game(
            format!("ubisoft:{id}"),
            name,
            install.get("InstallDir"),
            Source::Ubisoft,
            exists,
        )
    });
    Found {
        games: games.collect(),
        ..Found::default()
    }
}

/// Reads the `Installs` keys.
pub(crate) fn read(
    uninstall: &[RegEntry],
    exists: &dyn Fn(&Path) -> bool,
) -> Result<Found, SourceError> {
    let installs = Key::open(
        HKEY_LOCAL_MACHINE,
        r"SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs",
        Default::default(),
    )
    .ok_or_else(|| SourceError::Missing("no Ubisoft Installs key".into()))?;
    let entries = read_entries(&installs, Default::default(), &["InstallDir"]);
    Ok(collect(&entries, uninstall, exists))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::super::tests::entry;
    use super::*;

    #[test]
    fn folder_from_installs_and_name_from_the_uninstall_key_else_the_folder() {
        let installs = [
            entry(
                "635",
                &[(
                    "InstallDir",
                    "C:/Program Files (x86)/Ubisoft/Ubisoft Game Launcher/games/Tom Clancy's Rainbow Six Siege/",
                )],
            ),
            entry("720", &[("InstallDir", r"D:\Ubisoft\Far Cry 6")]),
            entry("999", &[("InstallDir", "")]),
        ];
        let uninstall = [entry(
            "Uplay Install 635",
            &[
                ("DisplayName", "Tom Clancy's Rainbow Six® Siege"),
                ("InstallLocation", r"C:\Wrong\Folder"),
            ],
        )];
        let found = collect(&installs, &uninstall, &|_: &Path| true);
        let games: Vec<(&str, &str, PathBuf)> = found
            .games
            .iter()
            .map(|g| (g.id.as_str(), g.name.as_str(), g.folder.clone()))
            .collect();
        assert_eq!(
            games,
            [
                (
                    "ubisoft:635",
                    "Tom Clancy's Rainbow Six Siege",
                    PathBuf::from(
                        r"C:\Program Files (x86)\Ubisoft\Ubisoft Game Launcher\games\Tom Clancy's Rainbow Six Siege"
                    )
                ),
                (
                    "ubisoft:720",
                    "Far Cry 6",
                    PathBuf::from(r"D:\Ubisoft\Far Cry 6")
                ),
            ]
        );
    }
}
