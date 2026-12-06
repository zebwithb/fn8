//! GOG Galaxy: `HKLM\SOFTWARE\WOW6432Node\GOG.com\Games\<id>`, values `gameName`, `path` and
//! `dependsOn` (extra content names its game there).

use std::path::Path;

use super::{Found, RegEntry, Source, SourceError, new_game, read_entries};
use crate::reg::{HKEY_LOCAL_MACHINE, Key};

/// The games of the `Games` keys. An entry with a `dependsOn` value is extra content.
pub(crate) fn collect(entries: &[RegEntry], exists: &dyn Fn(&Path) -> bool) -> Found {
    let games = entries.iter().filter_map(|entry| {
        if !entry.get("dependsOn").trim().is_empty() {
            return None;
        }
        new_game(
            format!("gog:{}", entry.key.trim()),
            entry.get("gameName"),
            entry.get("path"),
            Source::Gog,
            exists,
        )
    });
    Found {
        games: games.collect(),
        ..Found::default()
    }
}

/// Reads the `Games` keys.
pub(crate) fn read(exists: &dyn Fn(&Path) -> bool) -> Result<Found, SourceError> {
    let games = Key::open(
        HKEY_LOCAL_MACHINE,
        r"SOFTWARE\WOW6432Node\GOG.com\Games",
        Default::default(),
    )
    .ok_or_else(|| SourceError::Missing("no GOG.com Games key".into()))?;
    let entries = read_entries(
        &games,
        Default::default(),
        &["gameName", "path", "dependsOn"],
    );
    Ok(collect(&entries, exists))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::super::tests::entry;
    use super::*;

    #[test]
    fn games_are_found_and_extra_content_is_left_out() {
        let entries = [
            entry(
                "1207664663",
                &[
                    ("gameName", "The Witcher 3: Wild Hunt"),
                    ("path", r"C:\GOG Games\The Witcher 3 Wild Hunt"),
                    ("dependsOn", ""),
                ],
            ),
            entry(
                "1640424747",
                &[
                    ("gameName", "Blood and Wine"),
                    ("path", r"C:\GOG Games\The Witcher 3 Wild Hunt"),
                    ("dependsOn", "1207664663"),
                ],
            ),
        ];
        let found = collect(&entries, &|_: &Path| true);
        assert_eq!(found.games.len(), 1);
        assert_eq!(found.games[0].id, "gog:1207664663");
        assert_eq!(found.games[0].name, "The Witcher 3 Wild Hunt");
        assert_eq!(
            found.games[0].folder,
            PathBuf::from(r"C:\GOG Games\The Witcher 3 Wild Hunt")
        );
    }
}
