//! The online channel: the signed release on GitHub Releases.
//!
//! A release has the assets `manifest.json`, `manifest.sig`, `fn8-setup.exe`, the full zip,
//! and each package file as an asset named by its SHA-256 (`scripts/release.ps1`). The
//! updater reads `<base>/latest/download/manifest.json`, then the signature of that version
//! from `<base>/download/v<version>/manifest.sig`, and each file from
//! `<base>/download/v<version>/<sha256>`. These download links have no API rate limit.
//!
//! Only the updater (`fn8-update.exe`, `fn8-setup.exe`) makes these requests, only for
//! updates, and sends no user data: a plain GET with the user agent `fn8-update/<version>`.

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::layout::Layout;
use crate::manifest::{FileEntry, MANIFEST_FILE, Manifest, relative_path};
use crate::package::{self, PART_SUFFIX, Package, PackageError, file_matches, io_error};
use crate::sha256::Hasher;
use crate::sign::SIGNATURE_FILE;

/// The releases of fn8 on GitHub.
pub const RELEASE_URL: &str = "https://github.com/zebwithb/fn8/releases";
/// The largest `manifest.json` that the updater reads.
const MANIFEST_LIMIT: u64 = 1_000_000;
/// The largest `manifest.sig` that the updater reads.
const SIGNATURE_LIMIT: u64 = 1_000;
/// Read size of a download step.
const CHUNK: usize = 64 * 1024;

/// Why the online channel failed.
#[derive(Debug, thiserror::Error)]
pub enum OnlineError {
    /// No connection, a time-out or a broken transfer.
    #[error("no internet connection ({0})")]
    Network(String),
    /// The server answered with an error status.
    #[error("GitHub answered HTTP {status} for {url}")]
    Http {
        /// The status code.
        status: u16,
        /// The URL.
        url: String,
    },
    /// The signature or the manifest is not valid.
    #[error(transparent)]
    Package(#[from] PackageError),
    /// A downloaded file is not the file of the signed manifest.
    #[error("the download of {0} is not the file of the signed manifest")]
    Changed(String),
    /// The user cancelled the download.
    #[error("cancelled")]
    Cancelled,
}

/// The newest release: its signed manifest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    /// The release URL that it came from (see [`RELEASE_URL`]).
    pub base: String,
    /// The verified manifest.
    pub manifest: Manifest,
    /// The exact bytes of `manifest.json`.
    pub manifest_bytes: Vec<u8>,
    /// The exact bytes of `manifest.sig`.
    pub signature: Vec<u8>,
}

impl Release {
    /// The URL of one asset of this release.
    pub fn asset_url(&self, name: &str) -> String {
        format!(
            "{}/download/v{}/{name}",
            self.base.trim_end_matches('/'),
            self.manifest.version
        )
    }
}

/// The progress of a download, in bytes to download (files copied from the installed app
/// are not counted).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    /// Bytes downloaded.
    pub done: u64,
    /// Bytes to download in all.
    pub total: u64,
}

fn agent(body_timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .user_agent(concat!("fn8-update/", env!("CARGO_PKG_VERSION")))
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .timeout_recv_body(Some(body_timeout))
        .build()
        .into()
}

/// GET `url`. `Ok(None)` for HTTP 404.
fn get(agent: &ureq::Agent, url: &str) -> Result<Option<ureq::Body>, OnlineError> {
    let response = agent
        .get(url)
        .call()
        .map_err(|e| OnlineError::Network(e.to_string()))?;
    match response.status().as_u16() {
        200 => Ok(Some(response.into_body())),
        404 => Ok(None),
        status => Err(OnlineError::Http {
            status,
            url: url.to_owned(),
        }),
    }
}

fn read_small(agent: &ureq::Agent, url: &str, limit: u64) -> Result<Option<Vec<u8>>, OnlineError> {
    let Some(mut body) = get(agent, url)? else {
        return Ok(None);
    };
    body.with_config()
        .limit(limit)
        .read_to_vec()
        .map(Some)
        .map_err(|e| OnlineError::Network(e.to_string()))
}

/// Reads the newest release below `base` and verifies its signature. `Ok(None)`: the
/// repository has no release yet. Two requests.
pub fn fetch_latest(base: &str) -> Result<Option<Release>, OnlineError> {
    let base = base.trim_end_matches('/');
    let agent = agent(Duration::from_secs(30));
    let Some(manifest_bytes) = read_small(
        &agent,
        &format!("{base}/latest/download/{MANIFEST_FILE}"),
        MANIFEST_LIMIT,
    )?
    else {
        return Ok(None);
    };
    // The version only names the release of the signature; nothing else is used before the
    // signature is verified.
    let unverified = std::str::from_utf8(&manifest_bytes)
        .ok()
        .and_then(|text| Manifest::parse(text).ok())
        .ok_or_else(|| PackageError::BadManifest("the release manifest is not valid".into()))?;
    let signature_url = format!("{base}/download/v{}/{SIGNATURE_FILE}", unverified.version);
    let signature = read_small(&agent, &signature_url, SIGNATURE_LIMIT)?
        .ok_or_else(|| PackageError::NoSignature(PathBuf::from(&signature_url)))?;
    let manifest = package::parse_signed(&manifest_bytes, &signature)?;
    Ok(Some(Release {
        base: base.to_owned(),
        manifest,
        manifest_bytes,
        signature,
    }))
}

/// Downloads `release` into `<downloads>\<version>+<sha>\` and returns the verified package.
///
/// The files go to a `.part` folder first. A file that the installed app (`layout`) has
/// with the same size and SHA-256 is copied from there; each other file is downloaded once
/// (files with the same SHA-256 share one asset). Each download is checked against its
/// SHA-256 while it arrives. Then the signed manifest is written and the whole package is
/// verified again; only then the `.part` folder gets its final name. On an error or a
/// cancel (`cancel` set), the `.part` folder is deleted: nothing else changes.
///
/// Other folders in `downloads` (older downloads) are deleted first.
pub fn download(
    release: &Release,
    layout: &Layout,
    downloads: &Path,
    mut progress: impl FnMut(Progress),
    cancel: &AtomicBool,
) -> Result<Package, OnlineError> {
    let name = release.manifest.info().package_name();
    let dir = downloads.join(&name);
    let part = downloads.join(format!("{name}{PART_SUFFIX}"));
    if let Ok(package) = package::verify(&dir)
        && package.manifest == release.manifest
    {
        return Ok(package);
    }
    clear_folder(downloads).map_err(io_error(downloads))?;
    std::fs::create_dir_all(&part).map_err(io_error(&part))?;
    let result = fill(release, layout, &part, &mut progress, cancel).and_then(|()| {
        let package = package::verify(&part)?;
        std::fs::rename(&part, &dir).map_err(io_error(&dir))?;
        Ok(Package {
            dir: dir.clone(),
            manifest: package.manifest,
        })
    });
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&part);
    }
    result
}

/// Deletes every entry of `dir` (a missing folder is no error).
fn clear_folder(dir: &Path) -> io::Result<()> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    for entry in entries {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            std::fs::remove_dir_all(entry.path())?;
        } else {
            std::fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

/// Copies or downloads each file of the manifest into `part`, then writes the manifest and
/// its signature.
fn fill(
    release: &Release,
    layout: &Layout,
    part: &Path,
    progress: &mut impl FnMut(Progress),
    cancel: &AtomicBool,
) -> Result<(), OnlineError> {
    let app = layout.app();
    // Each file: from the installed app, or from the download of its SHA-256.
    let mut downloads: Vec<(&FileEntry, PathBuf)> = Vec::new();
    let mut later: Vec<(&FileEntry, PathBuf, PathBuf)> = Vec::new();
    for file in &release.manifest.files {
        let relative = relative_path(&file.path).map_err(PackageError::BadManifest)?;
        let to = part.join(&relative);
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent).map_err(io_error(parent))?;
        }
        let installed = app.join(&relative);
        if file_matches(&installed, file)? {
            copy_exact(&installed, &to, file)?;
        } else if let Some((_, first)) = downloads
            .iter()
            .find(|(d, _)| d.sha256.eq_ignore_ascii_case(&file.sha256))
        {
            later.push((file, first.clone(), to));
        } else {
            downloads.push((file, to));
        }
    }
    let mut state = Progress {
        done: 0,
        total: downloads.iter().map(|(f, _)| f.size).sum(),
    };
    progress(state);
    let agent = agent(Duration::from_secs(600));
    for (file, to) in &downloads {
        fetch_file(&agent, release, file, to, &mut state, progress, cancel)?;
    }
    // Files with the SHA-256 of a downloaded file.
    for (file, from, to) in later {
        copy_exact(&from, &to, file)?;
    }
    package::write_atomic(&part.join(SIGNATURE_FILE), &release.signature)?;
    package::write_atomic(&part.join(MANIFEST_FILE), &release.manifest_bytes)?;
    Ok(())
}

/// Copies `from` to `to` and checks the size of the copy.
fn copy_exact(from: &Path, to: &Path, file: &FileEntry) -> Result<(), OnlineError> {
    let copied = std::fs::copy(from, to).map_err(io_error(to))?;
    if copied == file.size {
        Ok(())
    } else {
        Err(OnlineError::Changed(file.path.clone()))
    }
}

/// Downloads the asset of `file` to `to`. Refuses more bytes than the manifest says and a
/// wrong SHA-256.
fn fetch_file(
    agent: &ureq::Agent,
    release: &Release,
    file: &FileEntry,
    to: &Path,
    state: &mut Progress,
    progress: &mut impl FnMut(Progress),
    cancel: &AtomicBool,
) -> Result<(), OnlineError> {
    let url = release.asset_url(&file.sha256.to_ascii_lowercase());
    let body = get(agent, &url)?.ok_or_else(|| OnlineError::Http {
        status: 404,
        url: url.clone(),
    })?;
    let mut reader = body.into_reader();
    let mut out = std::fs::File::create(to).map_err(io_error(to))?;
    let mut hasher = Hasher::new().map_err(io_error(to))?;
    let mut buffer = vec![0u8; CHUNK];
    let mut size = 0u64;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(OnlineError::Cancelled);
        }
        let read = reader
            .read(&mut buffer)
            .map_err(|e| OnlineError::Network(e.to_string()))?;
        if read == 0 {
            break;
        }
        size += read as u64;
        if size > file.size {
            return Err(OnlineError::Changed(file.path.clone()));
        }
        hasher.update(&buffer[..read]).map_err(io_error(to))?;
        out.write_all(&buffer[..read]).map_err(io_error(to))?;
        state.done += read as u64;
        progress(*state);
    }
    out.sync_all().map_err(io_error(to))?;
    let hash = hasher.finish_hex().map_err(io_error(to))?;
    if size != file.size || !hash.eq_ignore_ascii_case(&file.sha256) {
        return Err(OnlineError::Changed(file.path.clone()));
    }
    Ok(())
}
