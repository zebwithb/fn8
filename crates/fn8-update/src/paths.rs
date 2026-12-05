//! The folders and the release URL of the updater, with environment overrides for tests.

use std::path::PathBuf;

use crate::online::RELEASE_URL;

/// Environment variable with another install root (tests).
pub const INSTALL_ROOT_ENV: &str = "FN8_INSTALL_ROOT";
/// Environment variable with another update folder (tests).
pub const UPDATES_DIR_ENV: &str = "FN8_UPDATES_DIR";
/// Environment variable with another download folder (tests).
pub const DOWNLOADS_DIR_ENV: &str = "FN8_DOWNLOADS_DIR";
/// Environment variable with other shortcut folders, separated by `;` (tests).
pub const SHORTCUT_DIRS_ENV: &str = "FN8_SHORTCUT_DIRS";
/// Environment variable with another log folder (tests).
pub const LOG_DIR_ENV: &str = "FN8_LOG_DIR";
/// Environment variable with another release URL (tests: a local server). The signature
/// check stays the same.
pub const RELEASE_URL_ENV: &str = "FN8_RELEASE_URL";

/// The folders and the release URL that the updater uses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paths {
    /// The install root: `%LOCALAPPDATA%\Programs\fn8`.
    pub install_root: PathBuf,
    /// The local update channel: `%LOCALAPPDATA%\fn8\updates`.
    pub updates: PathBuf,
    /// The downloads of the online channel: `%LOCALAPPDATA%\fn8\downloads`.
    pub downloads: PathBuf,
    /// The log folder: `%LOCALAPPDATA%\fn8\logs`.
    pub logs: PathBuf,
    /// The shortcut folders from [`SHORTCUT_DIRS_ENV`]. `None`: the Desktop and the Start
    /// menu.
    pub shortcut_dirs: Option<Vec<PathBuf>>,
    /// The releases: [`RELEASE_URL`].
    pub release_url: String,
}

impl Paths {
    /// The folders from the environment (`env` reads one variable). `None` without
    /// `LOCALAPPDATA` and without the overrides.
    pub fn from_env(env: impl Fn(&str) -> Option<PathBuf>) -> Option<Paths> {
        let local = env("LOCALAPPDATA");
        let under_local = |parts: &[&str]| {
            local
                .as_ref()
                .map(|dir| parts.iter().fold(dir.clone(), |path, part| path.join(part)))
        };
        Some(Paths {
            install_root: env(INSTALL_ROOT_ENV).or_else(|| under_local(&["Programs", "fn8"]))?,
            updates: env(UPDATES_DIR_ENV).or_else(|| under_local(&["fn8", "updates"]))?,
            downloads: env(DOWNLOADS_DIR_ENV).or_else(|| under_local(&["fn8", "downloads"]))?,
            logs: env(LOG_DIR_ENV).or_else(|| under_local(&["fn8", "logs"]))?,
            shortcut_dirs: env(SHORTCUT_DIRS_ENV)
                .map(|dirs| std::env::split_paths(&dirs).collect()),
            release_url: env(RELEASE_URL_ENV)
                .map_or_else(|| RELEASE_URL.to_owned(), |url| url.display().to_string()),
        })
    }

    /// The folders of the environment of this process.
    pub fn from_process() -> Option<Paths> {
        Paths::from_env(|name| std::env::var_os(name).map(PathBuf::from))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_under_localappdata_and_overrides_win() {
        let env = |name: &str| (name == "LOCALAPPDATA").then(|| PathBuf::from(r"C:\L"));
        assert_eq!(
            Paths::from_env(env),
            Some(Paths {
                install_root: PathBuf::from(r"C:\L\Programs\fn8"),
                updates: PathBuf::from(r"C:\L\fn8\updates"),
                downloads: PathBuf::from(r"C:\L\fn8\downloads"),
                logs: PathBuf::from(r"C:\L\fn8\logs"),
                shortcut_dirs: None,
                release_url: "https://github.com/zebwithb/fn8/releases".into(),
            })
        );
        let env = |name: &str| match name {
            INSTALL_ROOT_ENV => Some(PathBuf::from(r"D:\root")),
            UPDATES_DIR_ENV => Some(PathBuf::from(r"D:\updates")),
            DOWNLOADS_DIR_ENV => Some(PathBuf::from(r"D:\downloads")),
            LOG_DIR_ENV => Some(PathBuf::from(r"D:\logs")),
            SHORTCUT_DIRS_ENV => Some(PathBuf::from(r"D:\desk;D:\start")),
            RELEASE_URL_ENV => Some(PathBuf::from("http://127.0.0.1:9/r")),
            _ => None,
        };
        let paths = Paths::from_env(env).unwrap();
        assert_eq!(paths.install_root, PathBuf::from(r"D:\root"));
        assert_eq!(paths.downloads, PathBuf::from(r"D:\downloads"));
        assert_eq!(
            paths.shortcut_dirs,
            Some(vec![PathBuf::from(r"D:\desk"), PathBuf::from(r"D:\start")])
        );
        assert_eq!(paths.release_url, "http://127.0.0.1:9/r");
        assert_eq!(Paths::from_env(|_| None), None);
    }
}
