//! The folders of the updater, with environment overrides for tests.

use std::path::PathBuf;

/// Environment variable with another install root (tests).
pub const INSTALL_ROOT_ENV: &str = "FN8_INSTALL_ROOT";
/// Environment variable with another update folder (tests).
pub const UPDATES_DIR_ENV: &str = "FN8_UPDATES_DIR";
/// Environment variable with other shortcut folders, separated by `;` (tests).
pub const SHORTCUT_DIRS_ENV: &str = "FN8_SHORTCUT_DIRS";
/// Environment variable with another log folder (tests).
pub const LOG_DIR_ENV: &str = "FN8_LOG_DIR";

/// The folders that the updater uses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paths {
    /// The install root: `%LOCALAPPDATA%\Programs\fn8`.
    pub install_root: PathBuf,
    /// The update channel: `%LOCALAPPDATA%\fn8\updates`.
    pub updates: PathBuf,
    /// The log folder: `%LOCALAPPDATA%\fn8\logs`.
    pub logs: PathBuf,
    /// The shortcut folders from [`SHORTCUT_DIRS_ENV`]. `None`: the Desktop and the Start
    /// menu.
    pub shortcut_dirs: Option<Vec<PathBuf>>,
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
            logs: env(LOG_DIR_ENV).or_else(|| under_local(&["fn8", "logs"]))?,
            shortcut_dirs: env(SHORTCUT_DIRS_ENV)
                .map(|dirs| std::env::split_paths(&dirs).collect()),
        })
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
                logs: PathBuf::from(r"C:\L\fn8\logs"),
                shortcut_dirs: None,
            })
        );
        let env = |name: &str| match name {
            INSTALL_ROOT_ENV => Some(PathBuf::from(r"D:\root")),
            UPDATES_DIR_ENV => Some(PathBuf::from(r"D:\updates")),
            LOG_DIR_ENV => Some(PathBuf::from(r"D:\logs")),
            SHORTCUT_DIRS_ENV => Some(PathBuf::from(r"D:\desk;D:\start")),
            _ => None,
        };
        let paths = Paths::from_env(env).unwrap();
        assert_eq!(paths.install_root, PathBuf::from(r"D:\root"));
        assert_eq!(
            paths.shortcut_dirs,
            Some(vec![PathBuf::from(r"D:\desk"), PathBuf::from(r"D:\start")])
        );
        assert_eq!(Paths::from_env(|_| None), None);
    }
}
