//! The install folder `%LOCALAPPDATA%\Programs\fn8\` and the swap of its `app` folder.
//!
//! - `app\`: the running version, with `version.json`.
//! - `app.new\`: the next version while it is copied.
//! - `app.old\`: the previous version, until the new recorder answers.
//! - `app.failed\`: a new version after a rollback, until its programs end.
//!
//! The swap is two folder renames, so `app` is always one complete version: the old one or
//! the new one, never a mix. [`Layout::recover`] repairs the folder after a crash between
//! the steps.

use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::manifest::{VERSION_FILE, VersionInfo, relative_path};
use crate::package::Package;

/// One step of [`Layout::install`]. The hook of `install` runs before each step, so a test
/// can make a step fail.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Copy the package files to `app.new`.
    CopyFiles,
    /// Write `app.new\version.json`.
    WriteVersion,
    /// Rename `app` to `app.old`.
    MoveOldAside,
    /// Rename `app.new` to `app`.
    MoveNewIn,
}

impl Step {
    /// The steps in their order.
    pub const ALL: [Step; 4] = [
        Step::CopyFiles,
        Step::WriteVersion,
        Step::MoveOldAside,
        Step::MoveNewIn,
    ];
}

/// The folders of one install root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    root: PathBuf,
}

impl Layout {
    /// The layout below `root` (for example `%LOCALAPPDATA%\Programs\fn8`), as an absolute
    /// path without `..`, so process paths and shortcut targets compare with it.
    pub fn new(root: impl Into<PathBuf>) -> Layout {
        let root = root.into();
        Layout {
            root: std::path::absolute(&root).unwrap_or(root),
        }
    }

    /// The install root.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The running version.
    pub fn app(&self) -> PathBuf {
        self.root.join("app")
    }

    /// The next version while it is copied.
    pub fn app_new(&self) -> PathBuf {
        self.root.join("app.new")
    }

    /// The previous version.
    pub fn app_old(&self) -> PathBuf {
        self.root.join("app.old")
    }

    /// A rolled-back version.
    pub fn app_failed(&self) -> PathBuf {
        self.root.join("app.failed")
    }

    /// `app\version.json`, or `None` when nothing (valid) is installed.
    pub fn installed(&self) -> Option<VersionInfo> {
        VersionInfo::read(&self.app().join(VERSION_FILE)).ok()
    }

    /// Repairs the folder after a crash: without `app`, `app.old` becomes `app` again. A left
    /// `app.new` is deleted, and so is `app.failed` when its programs have ended.
    pub fn recover(&self) -> io::Result<()> {
        if !self.app().exists() && self.app_old().exists() {
            rename_dir(&self.app_old(), &self.app())?;
            tracing::warn!("recovered {} from app.old", self.app().display());
        }
        remove_dir(&self.app_new())?;
        if let Err(e) = remove_dir(&self.app_failed()) {
            tracing::warn!("app.failed stays for now: {e}");
        }
        Ok(())
    }

    /// Copies `package` into `app.new`, writes its `version.json`, then renames `app` to
    /// `app.old` and `app.new` to `app`. `before(step)` runs before each step; its error
    /// stops the install there. After an error, call [`Layout::recover`]: `app` is the old
    /// version again.
    pub fn install(
        &self,
        package: &Package,
        mut before: impl FnMut(Step) -> io::Result<()>,
    ) -> io::Result<()> {
        let new = self.app_new();
        before(Step::CopyFiles)?;
        remove_dir(&new)?;
        std::fs::create_dir_all(&new)?;
        for file in &package.manifest.files {
            let relative = relative_path(&file.path).map_err(io::Error::other)?;
            let to = new.join(&relative);
            if let Some(parent) = to.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let copied = std::fs::copy(package.dir.join(&relative), &to)?;
            if copied != file.size {
                return Err(io::Error::other(format!(
                    "{}: copied {copied} of {} bytes",
                    file.path, file.size
                )));
            }
        }
        before(Step::WriteVersion)?;
        let info = serde_json::to_string_pretty(&package.manifest.info())?;
        std::fs::write(new.join(VERSION_FILE), info)?;
        before(Step::MoveOldAside)?;
        if self.app().exists() {
            remove_dir(&self.app_old())?;
            rename_dir(&self.app(), &self.app_old())?;
        }
        before(Step::MoveNewIn)?;
        rename_dir(&new, &self.app())
    }

    /// Deletes `app.old` after the new version works.
    pub fn finish(&self) -> io::Result<()> {
        remove_dir(&self.app_old())
    }

    /// Puts the previous version back: `app` becomes `app.failed` and `app.old` becomes
    /// `app`. A rename works while a program of the folder still runs, so a new recorder
    /// that does not end cannot block the rollback. `app.failed` is deleted when possible.
    pub fn rollback(&self) -> io::Result<()> {
        if !self.app_old().exists() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "there is no app.old to roll back to",
            ));
        }
        remove_dir(&self.app_failed())?;
        if self.app().exists() {
            rename_dir(&self.app(), &self.app_failed())?;
        }
        rename_dir(&self.app_old(), &self.app())?;
        if let Err(e) = remove_dir(&self.app_failed()) {
            tracing::warn!("app.failed stays until its programs end: {e}");
        }
        Ok(())
    }
}

/// Deletes `dir` and its content. A missing folder is no error.
fn remove_dir(dir: &Path) -> io::Result<()> {
    match std::fs::remove_dir_all(dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

/// How long [`rename_dir`] tries again while Windows refuses the rename.
const RENAME_RETRY: Duration = Duration::from_secs(5);

/// Renames the folder `from` to `to`. Windows refuses a folder rename while any handle in it
/// is open: a program that just ended can hold its exe for a moment, and an antivirus scans
/// new files. A refusal (access denied, sharing violation) is tried again for
/// [`RENAME_RETRY`]; other errors return at once.
fn rename_dir(from: &Path, to: &Path) -> io::Result<()> {
    let deadline = Instant::now() + RENAME_RETRY;
    loop {
        match std::fs::rename(from, to) {
            Err(e) if is_refusal(&e) && Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(100));
            }
            other => return other,
        }
    }
}

/// True for the errors of a file that another program holds open.
fn is_refusal(e: &io::Error) -> bool {
    // 32 = ERROR_SHARING_VIOLATION, 33 = ERROR_LOCK_VIOLATION.
    e.kind() == io::ErrorKind::PermissionDenied || matches!(e.raw_os_error(), Some(32 | 33))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::package::tests::make_package;

    /// The version in `app`, after a check that each file of `app` is exactly the file of
    /// that version's package (no mix of versions, no missing file).
    fn app_version(layout: &Layout, packages: &[&Package]) -> String {
        let info = layout.installed().expect("app has a valid version.json");
        let package = packages
            .iter()
            .find(|p| p.manifest.info() == info)
            .expect("version.json names a known package");
        let mut names = Vec::new();
        for file in &package.manifest.files {
            let path = layout.app().join(relative_path(&file.path).unwrap());
            let (hash, size) = crate::sha256::hex_of_file(&path).unwrap();
            assert_eq!(
                (hash.as_str(), size),
                (file.sha256.as_str(), file.size),
                "{}",
                file.path
            );
            names.push(file.path.clone());
        }
        // No file of another version in the folder.
        let mut found = Vec::new();
        for entry in walk(&layout.app()) {
            let relative = entry
                .strip_prefix(layout.app())
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if relative != VERSION_FILE {
                found.push(relative);
            }
        }
        names.sort();
        found.sort();
        assert_eq!(found, names);
        info.version
    }

    fn walk(dir: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                out.extend(walk(&path));
            } else {
                out.push(path);
            }
        }
        out
    }

    #[test]
    fn a_failure_before_each_step_leaves_the_old_version_and_after_the_last_the_new() {
        let dir = tempfile::tempdir().unwrap();
        let updates = dir.path().join("updates");
        let a = make_package(&updates, "0.1.1", "2026-12-05T10:00:00Z", "A");
        // B has an extra file, so a mix of versions would show.
        let b = {
            let p = make_package(&updates, "0.1.2", "2026-12-05T11:00:00Z", "BB");
            std::fs::write(p.dir.join("extra.dll"), "only in B").unwrap();
            let info = p.manifest.info();
            let key = crate::sign::tests::test_key();
            let manifest =
                crate::package::write_manifest(&p.dir, &info, vec![], Some(&key)).unwrap();
            Package {
                dir: p.dir,
                manifest,
            }
        };

        for fail_at in Step::ALL {
            let layout = Layout::new(dir.path().join(format!("root-{fail_at:?}")));
            layout.install(&a, |_| Ok(())).unwrap();
            layout.finish().unwrap();
            assert_eq!(app_version(&layout, &[&a, &b]), "0.1.1");

            let result = layout.install(&b, |step| {
                if step == fail_at {
                    Err(io::Error::other(format!("injected before {step:?}")))
                } else {
                    Ok(())
                }
            });
            assert!(result.is_err(), "{fail_at:?}");
            // The process may also have crashed here: recover runs at the next start.
            layout.recover().unwrap();
            assert_eq!(
                app_version(&layout, &[&a, &b]),
                "0.1.1",
                "failure before {fail_at:?}"
            );
            assert!(!layout.app_new().exists());
        }

        // A failure after the last step (before app.old is deleted) keeps the new version.
        let layout = Layout::new(dir.path().join("root-after"));
        layout.install(&a, |_| Ok(())).unwrap();
        layout.install(&b, |_| Ok(())).unwrap();
        layout.recover().unwrap();
        assert_eq!(app_version(&layout, &[&a, &b]), "0.1.2");
        assert!(layout.app_old().exists());
        layout.finish().unwrap();
        assert!(!layout.app_old().exists());
    }

    /// The cutover of the app to GPUI (WP-GP25): a package whose file set differs from the
    /// installed one. The install leaves exactly the files of the new package: a file that
    /// only the old set had goes, a new file comes, and `fn8-ui.exe` is the new program.
    #[test]
    fn a_package_with_another_file_set_leaves_only_its_own_files() {
        let dir = tempfile::tempdir().unwrap();
        let updates = dir.path().join("updates");
        let with = |package: Package, add: &str, remove: &str| {
            std::fs::write(package.dir.join(add), format!("only in {add}")).unwrap();
            if !remove.is_empty() {
                std::fs::remove_file(package.dir.join(remove)).unwrap();
            }
            let key = crate::sign::tests::test_key();
            let info = package.manifest.info();
            let manifest =
                crate::package::write_manifest(&package.dir, &info, vec![], Some(&key)).unwrap();
            Package {
                dir: package.dir,
                manifest,
            }
        };
        // The old app had a file of its web view; the new one has a file of its own and no
        // `bin/avutil.dll`.
        let old = with(
            make_package(&updates, "0.1.536", "2026-12-19T10:00:00Z", "web view"),
            "WebView2Loader.dll",
            "",
        );
        let new = with(
            make_package(&updates, "0.1.537", "2026-12-20T10:00:00Z", "GPUI"),
            "sherpa-onnx-c-api.dll",
            "bin/avutil.dll",
        );
        let layout = Layout::new(dir.path().join("root"));
        layout.install(&old, |_| Ok(())).unwrap();
        layout.finish().unwrap();
        assert_eq!(app_version(&layout, &[&old, &new]), "0.1.536");

        layout.install(&new, |_| Ok(())).unwrap();
        layout.finish().unwrap();
        // `app_version` fails on a missing file and on a file of another version.
        assert_eq!(app_version(&layout, &[&old, &new]), "0.1.537");
        assert!(!layout.app().join("WebView2Loader.dll").exists());
        assert!(!layout.app().join("bin").exists());
        assert!(layout.app().join("sherpa-onnx-c-api.dll").exists());
        assert_eq!(
            std::fs::read_to_string(layout.app().join("fn8-ui.exe")).unwrap(),
            "fn8-ui.exe GPUI"
        );
    }

    #[test]
    fn a_crash_between_the_two_renames_is_recovered() {
        let dir = tempfile::tempdir().unwrap();
        let updates = dir.path().join("updates");
        let a = make_package(&updates, "0.1.1", "2026-12-05T10:00:00Z", "A");
        let b = make_package(&updates, "0.1.2", "2026-12-05T11:00:00Z", "B");
        let layout = Layout::new(dir.path().join("root"));
        layout.install(&a, |_| Ok(())).unwrap();
        // The crash: app is renamed away, app.new is complete but not yet renamed.
        let _ = layout.install(&b, |step| {
            if step == Step::MoveNewIn {
                Err(io::Error::other("crash"))
            } else {
                Ok(())
            }
        });
        assert!(!layout.app().exists());
        layout.recover().unwrap();
        assert_eq!(app_version(&layout, &[&a, &b]), "0.1.1");
    }

    #[test]
    fn rollback_puts_the_old_version_back() {
        let dir = tempfile::tempdir().unwrap();
        let updates = dir.path().join("updates");
        let a = make_package(&updates, "0.1.1", "2026-12-05T10:00:00Z", "A");
        let b = make_package(&updates, "0.1.2", "2026-12-05T11:00:00Z", "B");
        let layout = Layout::new(dir.path().join("root"));
        assert!(layout.rollback().is_err(), "nothing to roll back to");
        layout.install(&a, |_| Ok(())).unwrap();
        layout.install(&b, |_| Ok(())).unwrap();
        layout.rollback().unwrap();
        assert_eq!(app_version(&layout, &[&a, &b]), "0.1.1");
        assert!(!layout.app_old().exists());
        assert!(!layout.app_failed().exists());
    }
}
