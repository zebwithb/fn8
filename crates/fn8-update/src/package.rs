//! Package folders in the update channel: `%LOCALAPPDATA%\fn8\updates\<version>+<sha>\` with
//! the program files, `manifest.json` and its signature `manifest.sig`.
//!
//! Each check of a package verifies the signature first ([`crate::sign`]), then the size and
//! the SHA-256 of each file.

use std::io;
use std::path::{Path, PathBuf};

use ed25519_dalek::SigningKey;

use crate::manifest::{FileEntry, MANIFEST_FILE, Manifest, VersionInfo, relative_path};
use crate::sha256;
use crate::sign::{self, SIGNATURE_FILE, SignError};

/// The end of the name of a package folder that is still being written (a download).
pub const PART_SUFFIX: &str = ".part";

/// Why a package cannot be used.
#[derive(Debug, thiserror::Error)]
pub enum PackageError {
    /// The package has no `manifest.json` (it is still being written, or it is no package).
    #[error("{0} has no manifest.json")]
    NoManifest(PathBuf),
    /// The package has no `manifest.sig`.
    #[error("{0} has no manifest.sig: the package is not signed")]
    NoSignature(PathBuf),
    /// `manifest.sig` is not a valid signature of `manifest.json` by a trusted key.
    #[error(transparent)]
    BadSignature(#[from] SignError),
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

/// A complete package: a signed manifest, and all files match it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Package {
    /// The package folder.
    pub dir: PathBuf,
    /// Its manifest.
    pub manifest: Manifest,
}

pub(crate) fn io_error(path: &Path) -> impl FnOnce(io::Error) -> PackageError + '_ {
    move |source| PackageError::Io {
        path: path.to_owned(),
        source,
    }
}

/// Verifies the signature of the exact `manifest` bytes, then parses them.
pub fn parse_signed(manifest: &[u8], signature: &[u8]) -> Result<Manifest, PackageError> {
    sign::verify(manifest, signature)?;
    let text = std::str::from_utf8(manifest)
        .map_err(|_| PackageError::BadManifest("manifest.json is not UTF-8".into()))?;
    Manifest::parse(text).map_err(PackageError::BadManifest)
}

/// Reads the manifest of `dir` and verifies its signature, without checking the files.
pub fn read_manifest(dir: &Path) -> Result<Manifest, PackageError> {
    let path = dir.join(MANIFEST_FILE);
    let manifest = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Err(PackageError::NoManifest(dir.to_owned()));
        }
        Err(e) => return Err(io_error(&path)(e)),
    };
    let path = dir.join(SIGNATURE_FILE);
    let signature = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Err(PackageError::NoSignature(dir.to_owned()));
        }
        Err(e) => return Err(io_error(&path)(e)),
    };
    parse_signed(&manifest, &signature)
}

/// Checks the signature of the manifest of `dir`, then that each of its files exists with
/// its size and SHA-256.
pub fn verify(dir: &Path) -> Result<Package, PackageError> {
    let manifest = read_manifest(dir)?;
    for file in &manifest.files {
        let path = dir.join(relative_path(&file.path).map_err(PackageError::BadManifest)?);
        if !file_matches(&path, file)? {
            return Err(match std::fs::metadata(&path) {
                Ok(meta) if meta.is_file() => PackageError::Changed(file.path.clone()),
                _ => PackageError::Missing(file.path.clone()),
            });
        }
    }
    Ok(Package {
        dir: dir.to_owned(),
        manifest,
    })
}

/// True if `path` is a file with the size and the SHA-256 of `entry`. A missing file is
/// `false`; the hash runs only when the size matches.
pub fn file_matches(path: &Path, entry: &FileEntry) -> Result<bool, PackageError> {
    match std::fs::metadata(path) {
        Ok(meta) if meta.is_file() && meta.len() == entry.size => {}
        Ok(_) => return Ok(false),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(io_error(path)(e)),
    }
    let (hash, _) = sha256::hex_of_file(path).map_err(io_error(path))?;
    Ok(hash.eq_ignore_ascii_case(&entry.sha256))
}

/// Writes `manifest.json` for the files in `dir` (all files in all subfolders). With `key`,
/// it writes `manifest.sig` first; without, it deletes an old `manifest.sig` (such a package
/// does not install). The manifest is written last and in one rename, so a package without
/// a manifest is never complete.
pub fn write_manifest(
    dir: &Path,
    info: &VersionInfo,
    notes: Vec<String>,
    key: Option<&SigningKey>,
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
    let signature_path = dir.join(SIGNATURE_FILE);
    match key {
        Some(key) => write_atomic(&signature_path, sign::sign(key, text.as_bytes()).as_bytes())?,
        None => match std::fs::remove_file(&signature_path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => {
                return Err(io_error(&signature_path)(e));
            }
            _ => {}
        },
    }
    write_atomic(&dir.join(MANIFEST_FILE), text.as_bytes())?;
    Ok(manifest)
}

/// Writes `bytes` to `<path>.part`, then renames it to `path`.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), PackageError> {
    let mut part = path.as_os_str().to_owned();
    part.push(PART_SUFFIX);
    let part = PathBuf::from(part);
    std::fs::write(&part, bytes).map_err(io_error(&part))?;
    std::fs::rename(&part, path).map_err(io_error(path))
}

/// Adds the paths of the files below `dir`, relative to `root` with `/`, to `out`.
/// `manifest.json` and `manifest.sig` of the root are left out.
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
        if relative != MANIFEST_FILE
            && relative != SIGNATURE_FILE
            && !relative.ends_with(PART_SUFFIX)
        {
            out.push(relative);
        }
    }
    Ok(())
}

/// The newest complete package in `updates` that is newer than `installed`. Folders that are
/// still being written (`.part`), packages without a validly signed manifest, and packages
/// with a wrong file are skipped for the next older one.
pub fn find_update(updates: &Path, installed: Option<&VersionInfo>) -> Option<Package> {
    let mut candidates: Vec<(PathBuf, Manifest)> = std::fs::read_dir(updates)
        .ok()?
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|t| t.is_dir()))
        .filter(|entry| !entry.file_name().to_string_lossy().ends_with(PART_SUFFIX))
        .filter_map(|entry| {
            let dir = entry.path();
            match read_manifest(&dir) {
                Ok(manifest) => Some((dir, manifest)),
                Err(e @ (PackageError::NoSignature(_) | PackageError::BadSignature(_))) => {
                    tracing::warn!("package {} skipped: {e}", dir.display());
                    None
                }
                Err(_) => None,
            }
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
    use crate::sign::tests::test_key;

    /// Writes a package `<version>+<sha>` in `updates` whose files hold `content`, signed with
    /// the test key.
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
        let manifest = write_manifest(
            &dir,
            &info,
            vec![format!("Merge {content}")],
            Some(&test_key()),
        )
        .unwrap();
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
        // A second pack of the same folder leaves the signature out of the file list.
        let again = write_manifest(
            &package.dir,
            &package.manifest.info(),
            vec![],
            Some(&test_key()),
        )
        .unwrap();
        assert_eq!(again.files, package.manifest.files);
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
    fn a_changed_manifest_a_wrong_key_or_no_signature_refuses_the_package() {
        let updates = tempfile::tempdir().unwrap();
        let package = make_package(updates.path(), "0.1.5", "2026-12-05T10:00:00Z", "A");
        let manifest_path = package.dir.join(MANIFEST_FILE);
        let original = std::fs::read(&manifest_path).unwrap();

        // A changed note: the files still match, the signature does not.
        let changed = String::from_utf8(original.clone())
            .unwrap()
            .replace("Merge A", "Merge X");
        std::fs::write(&manifest_path, changed).unwrap();
        assert!(matches!(
            verify(&package.dir),
            Err(PackageError::BadSignature(SignError::Invalid))
        ));
        std::fs::write(&manifest_path, &original).unwrap();
        verify(&package.dir).unwrap();

        // Signed with a key that this build does not trust.
        let other = SigningKey::from_bytes(&[9u8; 32]);
        write_manifest(
            &package.dir,
            &package.manifest.info(),
            package.manifest.notes.clone(),
            Some(&other),
        )
        .unwrap();
        assert!(matches!(
            verify(&package.dir),
            Err(PackageError::BadSignature(SignError::Invalid))
        ));

        // No signature at all.
        write_manifest(&package.dir, &package.manifest.info(), vec![], None).unwrap();
        assert!(!package.dir.join(SIGNATURE_FILE).exists());
        assert!(matches!(
            verify(&package.dir),
            Err(PackageError::NoSignature(_))
        ));
        assert_eq!(find_update(updates.path(), None), None);
    }

    #[test]
    fn the_newest_complete_package_is_the_update() {
        let updates = tempfile::tempdir().unwrap();
        let a = make_package(updates.path(), "0.1.9", "2026-12-05T10:00:00Z", "A");
        let b = make_package(updates.path(), "0.1.10", "2026-12-05T11:00:00Z", "B");
        let c = make_package(updates.path(), "0.1.11", "2026-12-05T12:00:00Z", "C");
        // A folder that is still being copied: no manifest yet.
        std::fs::create_dir_all(updates.path().join("0.1.12+abc1234")).unwrap();
        // A complete download that is not renamed yet.
        let part = make_package(updates.path(), "0.1.13", "2026-12-05T13:00:00Z", "D");
        std::fs::rename(&part.dir, updates.path().join("0.1.13+abc1234.part")).unwrap();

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
