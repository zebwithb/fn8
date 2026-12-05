//! Package folders in the update channel: `%LOCALAPPDATA%\fn8\updates\<version>+<sha>\` with
//! the program files and `manifest.json`.

use std::io;
use std::path::{Path, PathBuf};

use crate::manifest::{FileEntry, MANIFEST_FILE, Manifest, VersionInfo, relative_path};
use crate::sha256;

/// Why a package cannot be used.
#[derive(Debug, thiserror::Error)]
pub enum PackageError {
    /// The package has no `manifest.json` (it is still being written, or it is no package).
    #[error("{0} has no manifest.json")]
    NoManifest(PathBuf),
    /// `manifest.json` is not valid.
    #[error("manifest.json is not valid: {0}")]
    BadManifest(String),
    /// A file of the manifest is missing.
    #[error("{0} is missing")]
    Missing(String),
    /// A file has another size or SHA-256 than the manifest says.
    #[error("{0} is not the file of the manifest")]
    Changed(String),
    /// A file could not be read.
    #[error("{path}: {source}")]
    Io {
        /// The file.
        path: PathBuf,
        /// The error.
        source: io::Error,
    },
}

/// A complete package: all files match its manifest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Package {
    /// The package folder.
    pub dir: PathBuf,
    /// Its manifest.
    pub manifest: Manifest,
}

fn io_error(path: &Path) -> impl FnOnce(io::Error) -> PackageError + '_ {
    move |source| PackageError::Io {
        path: path.to_owned(),
        source,
    }
}

/// Reads the manifest of `dir` without checking the files.
pub fn read_manifest(dir: &Path) -> Result<Manifest, PackageError> {
    let path = dir.join(MANIFEST_FILE);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Err(PackageError::NoManifest(dir.to_owned()));
        }
        Err(e) => return Err(io_error(&path)(e)),
    };
    Manifest::parse(&text).map_err(PackageError::BadManifest)
}

/// Checks that each file of the manifest of `dir` exists with its size and SHA-256.
pub fn verify(dir: &Path) -> Result<Package, PackageError> {
    let manifest = read_manifest(dir)?;
    for file in &manifest.files {
        let path = dir.join(relative_path(&file.path).map_err(PackageError::BadManifest)?);
        let size = match std::fs::metadata(&path) {
            Ok(meta) if meta.is_file() => meta.len(),
            Ok(_) => return Err(PackageError::Missing(file.path.clone())),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Err(PackageError::Missing(file.path.clone()));
            }
            Err(e) => return Err(io_error(&path)(e)),
        };
        if size != file.size {
            return Err(PackageError::Changed(file.path.clone()));
        }
        let (hash, _) = sha256::hex_of_file(&path).map_err(io_error(&path))?;
        if !hash.eq_ignore_ascii_case(&file.sha256) {
            return Err(PackageError::Changed(file.path.clone()));
        }
    }
    Ok(Package {
        dir: dir.to_owned(),
        manifest,
    })
}

/// Writes `manifest.json` for the files in `dir` (all files in all subfolders). The
/// manifest is written last and in one rename, so a package without a manifest is never
/// complete.
pub fn write_manifest(
    dir: &Path,
    info: &VersionInfo,
    notes: Vec<String>,
) -> Result<Manifest, PackageError> {
    info.validate().map_err(PackageError::BadManifest)?;
    let mut paths = Vec::new();
    collect_files(dir, dir, &mut paths).map_err(io_error(dir))?;
    paths.sort();
    let mut files = Vec::with_capacity(paths.len());
    for relative in paths {
        let path = dir.join(&relative);
        let (sha256, size) = sha256::hex_of_file(&path).map_err(io_error(&path))?;
        files.push(FileEntry {
            path: relative,
            sha256,
            size,
        });
    }
    let manifest = Manifest {
        version: info.version.clone(),
        sha: info.sha.clone(),
        built_at: info.built_at.clone(),
        notes,
        files,
    };
    let text = serde_json::to_string_pretty(&manifest)
        .map_err(|e| PackageError::BadManifest(e.to_string()))?;
    // The written manifest must pass the same checks as a read one (the required files).
    Manifest::parse(&text).map_err(PackageError::BadManifest)?;
    let path = dir.join(MANIFEST_FILE);
    let part = dir.join(format!("{MANIFEST_FILE}.part"));
    std::fs::write(&part, text).map_err(io_error(&part))?;
    std::fs::rename(&part, &path).map_err(io_error(&path))?;
    Ok(manifest)
}

/// Adds the paths of the files below `dir`, relative to `root` with `/`, to `out`.
/// `manifest.json` of the root is left out.
fn collect_files(root: &Path, dir: &Path, out: &mut Vec<String>) -> io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            collect_files(root, &path, out)?;
            continue;
        }
        let relative = path
            .strip_prefix(root)
            .map_err(io::Error::other)?
            .to_string_lossy()
            .replace('\\', "/");
        if relative != MANIFEST_FILE && !relative.ends_with(".part") {
            out.push(relative);
        }
    }
    Ok(())
}

/// The newest complete package in `updates` that is newer than `installed`. Packages
/// without a valid manifest are skipped; a newer package with a wrong file is skipped for
/// the next older one.
pub fn find_update(updates: &Path, installed: Option<&VersionInfo>) -> Option<Package> {
    let mut candidates: Vec<(PathBuf, Manifest)> = std::fs::read_dir(updates)
        .ok()?
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|entry| {
            let dir = entry.path();
            read_manifest(&dir).ok().map(|manifest| (dir, manifest))
        })
        .filter(|(_, manifest)| manifest.info().is_newer_than(installed))
        .collect();
    candidates.sort_by(|a, b| b.1.info().order(&a.1.info()));
    candidates
        .into_iter()
        .find_map(|(dir, _)| match verify(&dir) {
            Ok(package) => Some(package),
            Err(e) => {
                tracing::warn!("package {} skipped: {e}", dir.display());
                None
            }
        })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::manifest::REQUIRED_FILES;

    /// Writes a package `<version>+<sha>` in `updates` whose files hold `content`.
    pub(crate) fn make_package(
        updates: &Path,
        version: &str,
        built_at: &str,
        content: &str,
    ) -> Package {
        let info = VersionInfo {
            version: version.into(),
            sha: "abc1234".into(),
            built_at: built_at.into(),
        };
        let dir = updates.join(info.package_name());
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        for name in REQUIRED_FILES {
            std::fs::write(dir.join(name), format!("{name} {content}")).unwrap();
        }
        std::fs::write(dir.join("bin").join("avutil.dll"), format!("dll {content}")).unwrap();
        let manifest = write_manifest(&dir, &info, vec![format!("Merge {content}")]).unwrap();
        Package { dir, manifest }
    }

    #[test]
    fn a_written_package_verifies() {
        let updates = tempfile::tempdir().unwrap();
        let package = make_package(updates.path(), "0.1.5", "2026-12-05T10:00:00Z", "A");
        assert_eq!(verify(&package.dir).unwrap(), package);
        let paths: Vec<&str> = package
            .manifest
            .files
            .iter()
            .map(|f| f.path.as_str())
            .collect();
        assert_eq!(
            paths,
            ["bin/avutil.dll", "fn8-ui.exe", "fn8-update.exe", "fn8.exe"]
        );
    }

    #[test]
    fn a_wrong_hash_or_a_missing_file_refuses_the_package() {
        let updates = tempfile::tempdir().unwrap();
        let package = make_package(updates.path(), "0.1.5", "2026-12-05T10:00:00Z", "A");
        // Same size, other bytes: only the SHA-256 differs.
        std::fs::write(package.dir.join("fn8.exe"), "fn8.exe B").unwrap();
        assert!(matches!(
            verify(&package.dir),
            Err(PackageError::Changed(path)) if path == "fn8.exe"
        ));
        std::fs::write(package.dir.join("fn8.exe"), "fn8.exe A").unwrap();
        verify(&package.dir).unwrap();
        std::fs::remove_file(package.dir.join("bin").join("avutil.dll")).unwrap();
        assert!(matches!(
            verify(&package.dir),
            Err(PackageError::Missing(path)) if path == "bin/avutil.dll"
        ));
        std::fs::remove_file(package.dir.join(MANIFEST_FILE)).unwrap();
        assert!(matches!(
            verify(&package.dir),
            Err(PackageError::NoManifest(_))
        ));
    }

    #[test]
    fn the_newest_complete_package_is_the_update() {
        let updates = tempfile::tempdir().unwrap();
        let a = make_package(updates.path(), "0.1.9", "2026-12-05T10:00:00Z", "A");
        let b = make_package(updates.path(), "0.1.10", "2026-12-05T11:00:00Z", "B");
        let c = make_package(updates.path(), "0.1.11", "2026-12-05T12:00:00Z", "C");
        // A folder that is still being copied: no manifest yet.
        std::fs::create_dir_all(updates.path().join("0.1.12+abc1234")).unwrap();

        assert_eq!(find_update(updates.path(), None).unwrap().dir, c.dir);
        assert_eq!(
            find_update(updates.path(), Some(&a.manifest.info()))
                .unwrap()
                .dir,
            c.dir
        );
        // C is broken: B is the newest complete package.
        std::fs::write(c.dir.join("fn8-ui.exe"), "broken").unwrap();
        assert_eq!(
            find_update(updates.path(), Some(&a.manifest.info()))
                .unwrap()
                .dir,
            b.dir
        );
        // Nothing newer than B is complete.
        assert_eq!(find_update(updates.path(), Some(&b.manifest.info())), None);
        assert_eq!(find_update(&updates.path().join("absent"), None), None);
    }
}
