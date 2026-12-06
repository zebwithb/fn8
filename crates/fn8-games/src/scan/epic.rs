//! The Epic Games Launcher: `%ProgramData%\Epic\EpicGamesLauncher\Data\Manifests\*.item`.

use std::path::{Path, PathBuf};

use serde_json::Value;

use super::steam::read_text;
use super::{Found, Source, SourceError, new_game};

/// One manifest that names a game: `None` for a manifest that the scan leaves out.
pub(crate) fn parse_item(
    text: &str,
    exists: &dyn Fn(&Path) -> bool,
) -> Result<Option<super::Game>, String> {
    let root: Value = serde_json::from_str(text).map_err(|err| err.to_string())?;
    let field = |key: &str| root.get(key).and_then(Value::as_str).unwrap_or("").trim();
    let is_game = root
        .get("AppCategories")
        .and_then(Value::as_array)
        .is_some_and(|list| {
            list.iter()
                .any(|c| c.as_str().is_some_and(|c| c.eq_ignore_ascii_case("games")))
        });
    let incomplete = root.get("bIsIncompleteInstall").and_then(Value::as_bool) == Some(true);
    let app = field("AppName");
    let main = field("MainGameAppName");
    let extra_content = !main.is_empty() && !app.is_empty() && !main.eq_ignore_ascii_case(app);
    if !is_game || incomplete || extra_content || app.is_empty() {
        return Ok(None);
    }
    Ok(new_game(
        format!("epic:{}", app.to_lowercase()),
        field("DisplayName"),
        field("InstallLocation"),
        Source::Epic,
        exists,
    ))
}

/// Reads each manifest file. A broken file is skipped.
pub(crate) fn read(exists: &dyn Fn(&Path) -> bool) -> Result<Found, SourceError> {
    let data = std::env::var_os("ProgramData")
        .map_or_else(|| PathBuf::from(r"C:\ProgramData"), PathBuf::from);
    read_dir(&data.join(r"Epic\EpicGamesLauncher\Data\Manifests"), exists)
}

/// The games of the manifest folder `dir`.
pub(crate) fn read_dir(dir: &Path, exists: &dyn Fn(&Path) -> bool) -> Result<Found, SourceError> {
    let entries = std::fs::read_dir(dir).map_err(|err| SourceError::Missing(err.to_string()))?;
    let mut items: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("item"))
        })
        .collect();
    items.sort();
    let mut found = Found::default();
    for item in items {
        let parsed = read_text(&item)
            .map_err(|err| err.to_string())
            .and_then(|text| parse_item(&text, exists));
        match parsed {
            Ok(game) => found.games.extend(game),
            Err(err) => tracing::warn!("Games: Epic skips a broken manifest: {err}"),
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(
        name: &str,
        app: &str,
        main: &str,
        categories: &str,
        location: &str,
        incomplete: bool,
    ) -> String {
        format!(
            r#"{{"FormatVersion": 0, "bIsIncompleteInstall": {incomplete}, "DisplayName": "{name}", "AppName": "{app}", "MainGameAppName": "{main}", "AppCategories": [{categories}], "InstallLocation": "{location}", "LaunchExecutable": "Game.exe"}}"#
        )
    }

    #[test]
    fn games_are_found_and_engines_extra_content_and_incomplete_installs_are_left_out() {
        let dir = tempfile::tempdir().unwrap();
        let yes = |_: &Path| true;
        let game = item(
            "Rocket League®",
            "Sugar",
            "Sugar",
            r#""public", "games", "applications""#,
            "D:\\\\Epic\\\\rocketleague",
            false,
        );
        let made = parse_item(&game, &yes).unwrap().unwrap();
        assert_eq!(made.id, "epic:sugar");
        assert_eq!(made.name, "Rocket League");
        assert_eq!(made.folder, PathBuf::from(r"D:\Epic\rocketleague"));

        for left_out in [
            item(
                "Unreal Engine",
                "UE_5.4",
                "UE_5.4",
                r#""engines""#,
                "C:\\\\UE_5.4",
                false,
            ),
            item(
                "A Plugin",
                "plugin",
                "plugin",
                r#""plugins", "engines""#,
                "C:\\\\Plugin",
                false,
            ),
            item(
                "Extra map",
                "SugarDLC",
                "Sugar",
                r#""games", "addons""#,
                "D:\\\\Epic\\\\rocketleague",
                false,
            ),
            item(
                "Half done",
                "Half",
                "Half",
                r#""games""#,
                "D:\\\\Epic\\\\Half",
                true,
            ),
            item("No folder", "Nofolder", "Nofolder", r#""games""#, "", false),
        ] {
            assert_eq!(parse_item(&left_out, &yes).unwrap(), None, "{left_out}");
        }

        std::fs::write(dir.path().join("A.item"), &game).unwrap();
        std::fs::write(dir.path().join("B.item"), "{ broken").unwrap();
        std::fs::write(dir.path().join("C.txt"), &game).unwrap();
        let found = read_dir(dir.path(), &yes).unwrap();
        assert_eq!(found.games.len(), 1);
        assert!(matches!(
            read_dir(&dir.path().join("none"), &yes),
            Err(SourceError::Missing(_))
        ));
    }
}
