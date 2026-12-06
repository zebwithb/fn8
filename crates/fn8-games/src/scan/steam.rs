//! Steam: the libraries of `steamapps\libraryfolders.vdf` and the `appmanifest_<id>.acf`
//! files in them.

use std::path::{Path, PathBuf};

use super::{Found, SourceError, new_game};
use crate::index_file::IndexFile;
use crate::paths;
use crate::reg::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, Key};
use crate::scan::Source;
use crate::vdf::{self, Node};

/// The largest manifest or library file that the scan reads.
const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;

/// One app manifest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Manifest {
    pub app_id: u32,
    pub name: String,
    pub install_dir: String,
}

/// The library paths of `libraryfolders.vdf`, in the format since 2021 (`"0" { "path" ... }`)
/// and the older one (`"1" "D:\\SteamLibrary"`).
pub(crate) fn library_paths(text: &str) -> Result<Vec<String>, String> {
    let root = vdf::parse(text)?;
    let folders = root
        .get("libraryfolders")
        .and_then(Node::entries)
        .ok_or("no libraryfolders block")?;
    Ok(folders
        .iter()
        .filter(|(key, _)| key.parse::<u32>().is_ok())
        .filter_map(|(_, node)| match node {
            Node::Text(path) => Some(path.clone()),
            Node::Block(_) => node.get("path").and_then(Node::text).map(str::to_owned),
        })
        .filter(|path| !path.trim().is_empty())
        .collect())
}

/// Reads one `appmanifest_<id>.acf`.
pub(crate) fn parse_manifest(text: &str) -> Result<Manifest, String> {
    let root = vdf::parse(text)?;
    let state = root.get("AppState").ok_or("no AppState block")?;
    let field = |key: &str| {
        state
            .get(key)
            .and_then(Node::text)
            .unwrap_or("")
            .trim()
            .to_owned()
    };
    let app_id = field("appid")
        .parse()
        .map_err(|_| "appid is not a number".to_owned())?;
    let install_dir = field("installdir");
    if install_dir.is_empty() {
        return Err("no installdir".into());
    }
    Ok(Manifest {
        app_id,
        name: field("name"),
        install_dir,
    })
}

/// Turns the manifests of each library into games. An app in `steam_not_games` gives a
/// folder that is not a game. Each `steamapps\common` is a library folder.
pub(crate) fn collect(
    libraries: &[(String, Vec<Manifest>)],
    file: &IndexFile,
    exists: &dyn Fn(&Path) -> bool,
) -> Found {
    let mut found = Found::default();
    for (library, manifests) in libraries {
        let common = paths::clean(library).join("steamapps").join("common");
        for manifest in manifests {
            let folder = common.join(&manifest.install_dir);
            if file.is_steam_tool(manifest.app_id) {
                found.not_game_folders.push(folder);
                continue;
            }
            found.games.extend(new_game(
                format!("steam:{}", manifest.app_id),
                &manifest.name,
                &folder.to_string_lossy(),
                Source::Steam,
                exists,
            ));
        }
        found.libraries.push(common);
    }
    found
}

/// The Steam folder from the registry, then the games of its libraries.
pub(crate) fn read(file: &IndexFile, exists: &dyn Fn(&Path) -> bool) -> Result<Found, SourceError> {
    let root = Key::open(
        HKEY_CURRENT_USER,
        r"Software\Valve\Steam",
        Default::default(),
    )
    .and_then(|key| key.text("SteamPath"))
    .filter(|path| !path.trim().is_empty())
    .or_else(|| {
        Key::open(
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\WOW6432Node\Valve\Steam",
            Default::default(),
        )
        .and_then(|key| key.text("InstallPath"))
    })
    .filter(|path| !path.trim().is_empty())
    .ok_or_else(|| SourceError::Missing("no Steam folder in the registry".into()))?;
    read_root(&paths::clean(&root), file, exists)
}

/// The games of the Steam folder `root`.
pub(crate) fn read_root(
    root: &Path,
    file: &IndexFile,
    exists: &dyn Fn(&Path) -> bool,
) -> Result<Found, SourceError> {
    let vdf_path = root.join("steamapps").join("libraryfolders.vdf");
    let mut libraries = match read_text(&vdf_path) {
        Ok(text) => library_paths(&text)
            .map_err(|err| SourceError::Broken(format!("libraryfolders.vdf: {err}")))?,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(err) => return Err(SourceError::Broken(format!("libraryfolders.vdf: {err}"))),
    };
    let root_text = root.to_string_lossy().into_owned();
    if !libraries
        .iter()
        .any(|lib| paths::normalize(lib) == paths::normalize(&root_text))
    {
        libraries.insert(0, root_text);
    }
    let with_manifests: Vec<(String, Vec<Manifest>)> = libraries
        .into_iter()
        .map(|library| {
            let manifests = read_manifests(&paths::clean(&library).join("steamapps"));
            (library, manifests)
        })
        .collect();
    Ok(collect(&with_manifests, file, exists))
}

/// The app manifests in one `steamapps` folder. A broken manifest is skipped.
fn read_manifests(steamapps: &Path) -> Vec<Manifest> {
    let Ok(dir) = std::fs::read_dir(steamapps) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = dir
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| {
                    let lower = name.to_ascii_lowercase();
                    lower.starts_with("appmanifest_") && lower.ends_with(".acf")
                })
        })
        .collect();
    paths.sort();
    paths
        .iter()
        .filter_map(|path| {
            let parsed = read_text(path)
                .map_err(|err| err.to_string())
                .and_then(|text| parse_manifest(&text));
            match parsed {
                Ok(manifest) => Some(manifest),
                Err(err) => {
                    tracing::debug!("games: Steam skips a manifest: {err}");
                    None
                }
            }
        })
        .collect()
}

/// Reads a small text file. A file over [`MAX_FILE_BYTES`] is an error.
pub(crate) fn read_text(path: &Path) -> std::io::Result<String> {
    let size = std::fs::metadata(path)?.len();
    if size > MAX_FILE_BYTES {
        return Err(std::io::Error::other("the file is too large"));
    }
    let bytes = std::fs::read(path)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIBRARIES: &str = r#""libraryfolders"
{
	"0"
	{
		"path"		"C:\\Program Files (x86)\\Steam"
		"label"		""
		"apps"
		{
			"730"		"36000000000"
			"228980"		"400000"
		}
	}
	"1"
	{
		"path"		"D:\\SteamLibrary"
		"apps"
		{
			"1091500"		"70000000000"
		}
	}
}
"#;

    fn acf(id: u32, name: &str, dir: &str) -> String {
        format!(
            "\"AppState\"\n{{\n\t\"appid\"\t\t\"{id}\"\n\t\"name\"\t\t\"{name}\"\n\t\"installdir\"\t\t\"{dir}\"\n\t\"StateFlags\"\t\t\"4\"\n}}\n"
        )
    }

    #[test]
    fn two_libraries_with_escaped_backslashes_give_games_tools_and_library_folders() {
        let libraries = library_paths(LIBRARIES).unwrap();
        assert_eq!(
            libraries,
            [r"C:\Program Files (x86)\Steam", r"D:\SteamLibrary"]
        );
        let old = "\"LibraryFolders\"\n{\n\"TimeNextStatsReport\" \"1\"\n\"1\" \"E:\\\\Games\\\\Steam\"\n}\n";
        assert_eq!(library_paths(old).unwrap(), [r"E:\Games\Steam"]);

        let missing = r"d:\steamlibrary\steamapps\common\gone";
        let exists = |path: &Path| paths::normalize(&path.to_string_lossy()) != missing;
        let manifests = vec![
            (
                libraries[0].clone(),
                vec![
                    parse_manifest(&acf(
                        730,
                        "Counter-Strike 2",
                        "Counter-Strike Global Offensive",
                    ))
                    .unwrap(),
                    parse_manifest(&acf(
                        228980,
                        "Steamworks Common Redistributables",
                        "Steamworks Shared",
                    ))
                    .unwrap(),
                ],
            ),
            (
                libraries[1].clone(),
                vec![
                    parse_manifest(&acf(1091500, "Cyberpunk 2077", "Cyberpunk 2077")).unwrap(),
                    parse_manifest(&acf(9, "Gone", "Gone")).unwrap(),
                ],
            ),
        ];
        let found = collect(&manifests, IndexFile::builtin(), &exists);
        let games: Vec<(&str, &str, PathBuf)> = found
            .games
            .iter()
            .map(|g| (g.id.as_str(), g.name.as_str(), g.folder.clone()))
            .collect();
        assert_eq!(
            games,
            [
                (
                    "steam:730",
                    "Counter-Strike 2",
                    PathBuf::from(
                        r"C:\Program Files (x86)\Steam\steamapps\common\Counter-Strike Global Offensive"
                    )
                ),
                (
                    "steam:1091500",
                    "Cyberpunk 2077",
                    PathBuf::from(r"D:\SteamLibrary\steamapps\common\Cyberpunk 2077")
                ),
            ]
        );
        assert_eq!(
            found.not_game_folders,
            [PathBuf::from(
                r"C:\Program Files (x86)\Steam\steamapps\common\Steamworks Shared"
            )]
        );
        assert_eq!(
            found.libraries,
            [
                PathBuf::from(r"C:\Program Files (x86)\Steam\steamapps\common"),
                PathBuf::from(r"D:\SteamLibrary\steamapps\common"),
            ]
        );
    }

    #[test]
    fn broken_files_are_errors() {
        assert!(library_paths("\"libraryfolders\" {").is_err());
        assert!(library_paths("\"other\" { }").is_err());
        assert!(parse_manifest("\"AppState\" { \"appid\" \"x\" \"installdir\" \"a\" }").is_err());
        assert!(parse_manifest("\"AppState\" { \"appid\" \"1\" }").is_err());
    }

    #[test]
    fn read_root_reads_the_disk_and_skips_a_broken_manifest() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Steam");
        let apps = root.join("steamapps");
        std::fs::create_dir_all(apps.join("common").join("Celeste")).unwrap();
        std::fs::write(
            apps.join("appmanifest_504230.acf"),
            acf(504230, "Celeste", "Celeste"),
        )
        .unwrap();
        std::fs::write(apps.join("appmanifest_1.acf"), "\"AppState\" {").unwrap();
        // No libraryfolders.vdf: the Steam folder is the only library.
        let found = read_root(&root, IndexFile::builtin(), &|p: &Path| p.is_dir()).unwrap();
        assert_eq!(found.games.len(), 1);
        assert_eq!(found.games[0].name, "Celeste");

        std::fs::write(apps.join("libraryfolders.vdf"), "\"libraryfolders\" {").unwrap();
        assert!(matches!(
            read_root(&root, IndexFile::builtin(), &|p: &Path| p.is_dir()),
            Err(SourceError::Broken(_))
        ));
    }
}
