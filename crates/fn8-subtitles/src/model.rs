//! The files of the 2 models of the subtitles: where they live, the download with resume and
//! SHA-256 check, the unpack, and the removal (`design/v2/spec.md` sections 18.10 and 22.11).
//!
//! - The speech model ([`ModelStore::new`]) is Parakeet TDT 0.6B v3 int8 (sherpa-onnx export)
//!   and the Silero VAD of sherpa-onnx, from the `asr-models` release of k2-fsa/sherpa-onnx on
//!   GitHub. The SHA-256 values of the 2 downloads are in `docs/research/subtitles-asr.md`
//!   (WP-SB1). The SHA-256 values of the 4 files in the archive were measured on the files of
//!   that archive.
//! - The voice model ([`ModelStore::voice`], WP-SB4) is the pyannote segmentation 3.0 model
//!   (fp32, from the `speaker-segmentation-models` release) and the CAM++ speaker embedding
//!   model (from the `speaker-recongition-models` release, spelled so by sherpa-onnx). The
//!   SHA-256 values of the 2 downloads are in `docs/research/subtitles-diarization.md`
//!   (WP-SB3); the value of `model.onnx` was measured on the file of that archive.
//! - The download writes `<name>.part`, continues a `.part` with an HTTP range request after a
//!   network error, and checks the SHA-256 value of each complete file. A file that fails the
//!   check is deleted. Then the archive is unpacked: only the model files, each checked
//!   again, then the archive is deleted.
//! - [`ModelStore::installed`] checks that each file is there with its size. The SHA-256 check
//!   runs once, at the install.

use std::fs::{self, File, OpenOptions};
use std::io::{self, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use sha2::{Digest, Sha256};

use crate::error::{DownloadError, DownloadFailure};

/// The folder of the speech model files below the models folder.
pub const MODEL_FOLDER: &str = "parakeet-tdt-0.6b-v3-int8";
/// The folder of the segmentation model of the voice model below the models folder.
pub const VOICE_MODEL_FOLDER: &str = "sherpa-onnx-pyannote-segmentation-3-0";
/// The name and license of the speech model, for the `title` of its size (section 18.10 rule
/// 9).
pub const MODEL_CREDIT: &str = "Parakeet TDT 0.6B v3 by NVIDIA, CC-BY-4.0 \
    (https://creativecommons.org/licenses/by/4.0/), int8 ONNX export by k2-fsa";
/// The names and licenses of the voice model, for the `title` of its size.
pub const VOICE_MODEL_CREDIT: &str = "pyannote segmentation 3.0, MIT, Copyright (c) 2022 \
    CNRS; CAM++ (3D-Speaker, VoxCeleb), Apache-2.0, ONNX export by k2-fsa";
/// The releases of sherpa-onnx on GitHub.
const RELEASES_URL: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download";
/// Bytes read and written at a time.
const CHUNK: usize = 256 * 1024;

/// One file with its size and SHA-256 value (lowercase hex).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Asset {
    /// The release folder of the download below the base URL. Empty: the base URL itself.
    pub(crate) release: String,
    pub(crate) name: String,
    pub(crate) sha256: String,
    pub(crate) bytes: u64,
}

impl Asset {
    /// A file of the base URL, or a file in an archive.
    pub(crate) fn new(name: &str, sha256: &str, bytes: u64) -> Self {
        Self::released("", name, sha256, bytes)
    }

    /// A file of the release `release`.
    fn released(release: &str, name: &str, sha256: &str, bytes: u64) -> Self {
        Asset {
            release: release.into(),
            name: name.into(),
            sha256: sha256.into(),
            bytes,
        }
    }
}

/// What the download gets and what the install keeps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Manifest {
    /// The URL of the releases, without the last `/`.
    pub(crate) base_url: String,
    /// The `.tar.bz2` archive of the model.
    pub(crate) archive: Asset,
    /// The folder in the archive that holds the model files.
    pub(crate) archive_folder: String,
    /// The folder of the model files below the models folder.
    pub(crate) folder: String,
    /// The model files in that folder: encoder, decoder, joiner, tokens (speech), or
    /// `model.onnx` (voice).
    pub(crate) files: Vec<Asset>,
    /// The file that is a download of its own, next to the folder: the Silero VAD model
    /// (speech) or the CAM++ model (voice).
    pub(crate) single: Asset,
}

impl Manifest {
    /// Parakeet TDT 0.6B v3 int8 and Silero VAD, as WP-SB1 measured them.
    pub(crate) fn parakeet() -> Manifest {
        Manifest {
            base_url: RELEASES_URL.into(),
            folder: MODEL_FOLDER.into(),
            archive: Asset::new(
                "sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2",
                "1495e91b59d7fc53ddca91f3431758ec99f8fa253fdb0e1e851be0f72b14b0f9",
                487_211_443,
            ),
            archive_folder: "sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8".into(),
            files: vec![
                Asset::new(
                    "encoder.int8.onnx",
                    "1afbe69c1ffdabee94755f42e4daf1d93549131a3da11356bda84fcef0f2c479",
                    652_282_294,
                ),
                Asset::new(
                    "decoder.int8.onnx",
                    "0222a86147299d4dee90edf95b6d13827edb42ad8b7c9cf0b2582f030937c0b5",
                    11_845_274,
                ),
                Asset::new(
                    "joiner.int8.onnx",
                    "cbd02f3696e9944970111fb439d9c3fd365a80374565f13f2b9c7007d253fc98",
                    6_355_277,
                ),
                Asset::new(
                    "tokens.txt",
                    "d58544679ea4bc6ac563d1f545eb7d474bd6cfa467f0a6e2c1dc1c7d37e3c35d",
                    93_939,
                ),
            ],
            single: Asset::new(
                "silero_vad.onnx",
                "9e2449e1087496d8d4caba907f23e0bd3f78d91fa552479bb9c23ac09cbb1fd6",
                643_854,
            ),
        }
        .in_release("asr-models")
    }

    /// The pyannote segmentation 3.0 model (fp32) and CAM++, as WP-SB3 measured them.
    pub(crate) fn voice() -> Manifest {
        Manifest {
            base_url: RELEASES_URL.into(),
            archive: Asset::released(
                "speaker-segmentation-models",
                "sherpa-onnx-pyannote-segmentation-3-0.tar.bz2",
                "24615ee884c897d9d2ba09bb4d30da6bb1b15e685065962db5b02e76e4996488",
                6_958_444,
            ),
            archive_folder: VOICE_MODEL_FOLDER.into(),
            folder: VOICE_MODEL_FOLDER.into(),
            files: vec![Asset::new(
                "model.onnx",
                "220ad67ca923bef2fa91f2390c786097bf305bceb5e261d4af67b38e938e1079",
                5_992_913,
            )],
            single: Asset::released(
                "speaker-recongition-models",
                "3dspeaker_speech_campplus_sv_en_voxceleb_16k.onnx",
                "98daf9bcf1c8abf3db374fec4c27a5eda7c58705bb3f180d057b085a72a88bb5",
                29_596_979,
            ),
        }
    }

    /// The same manifest with both downloads in the release `release`.
    fn in_release(mut self, release: &str) -> Manifest {
        self.archive.release = release.into();
        self.single.release = release.into();
        self
    }

    /// The URL of the download `asset`.
    fn url(&self, asset: &Asset) -> String {
        if asset.release.is_empty() {
            format!("{}/{}", self.base_url, asset.name)
        } else {
            format!("{}/{}/{}", self.base_url, asset.release, asset.name)
        }
    }
}

/// The paths of the installed model files, for [`crate::Engine::load`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelPaths {
    /// `encoder.int8.onnx`.
    pub encoder: PathBuf,
    /// `decoder.int8.onnx`.
    pub decoder: PathBuf,
    /// `joiner.int8.onnx`.
    pub joiner: PathBuf,
    /// `tokens.txt`.
    pub tokens: PathBuf,
    /// `silero_vad.onnx`.
    pub vad: PathBuf,
}

/// The paths of the installed voice model files, for [`crate::VoiceEngine::load`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VoiceModelPaths {
    /// The pyannote segmentation 3.0 `model.onnx` (fp32).
    pub segmentation: PathBuf,
    /// `3dspeaker_speech_campplus_sv_en_voxceleb_16k.onnx`.
    pub embedding: PathBuf,
}

/// The files of one model in one folder (`%LOCALAPPDATA%\fn8\models` in the app).
#[derive(Clone, Debug)]
pub struct ModelStore {
    dir: PathBuf,
    manifest: Manifest,
}

impl ModelStore {
    /// The speech model (Parakeet and Silero VAD) in `dir`.
    pub fn new(dir: PathBuf) -> Self {
        Self::with_manifest(dir, Manifest::parakeet())
    }

    /// The voice model (pyannote segmentation 3.0 and CAM++) in `dir`.
    pub fn voice(dir: PathBuf) -> Self {
        Self::with_manifest(dir, Manifest::voice())
    }

    pub(crate) fn with_manifest(dir: PathBuf, manifest: Manifest) -> Self {
        ModelStore { dir, manifest }
    }

    /// `%LOCALAPPDATA%\fn8\models`, or `None` without `LOCALAPPDATA`.
    pub fn default_dir() -> Option<PathBuf> {
        std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("fn8").join("models"))
    }

    /// The models folder.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The bytes that the download gets: the archive and the single file (speech model
    /// 487.9 MB, voice model 36.6 MB).
    pub fn download_bytes(&self) -> u64 {
        self.manifest.archive.bytes + self.manifest.single.bytes
    }

    /// The bytes of the installed model on the disk (speech model 671.2 MB, voice model
    /// 35.6 MB).
    pub fn disk_bytes(&self) -> u64 {
        self.manifest.files.iter().map(|f| f.bytes).sum::<u64>() + self.manifest.single.bytes
    }

    fn folder(&self) -> PathBuf {
        self.dir.join(&self.manifest.folder)
    }

    fn part(&self, asset: &Asset) -> PathBuf {
        self.dir.join(format!("{}.part", asset.name))
    }

    /// The bytes on the disk when each model file is there with its size, else `None`.
    pub fn installed(&self) -> Option<u64> {
        let folder = self.folder();
        let files = self
            .manifest
            .files
            .iter()
            .map(|f| (folder.join(&f.name), f.bytes));
        let single = (
            self.dir.join(&self.manifest.single.name),
            self.manifest.single.bytes,
        );
        files
            .chain(std::iter::once(single))
            .map(|(path, bytes)| {
                fs::metadata(path)
                    .ok()
                    .filter(|m| m.is_file() && m.len() == bytes)
                    .map(|m| m.len())
            })
            .sum()
    }

    /// The paths of the speech model files, or `None` when the model is not installed (or
    /// this store has the voice model).
    pub fn paths(&self) -> Option<ModelPaths> {
        self.installed()?;
        Some(ModelPaths {
            encoder: self.file("encoder.int8.onnx")?,
            decoder: self.file("decoder.int8.onnx")?,
            joiner: self.file("joiner.int8.onnx")?,
            tokens: self.file("tokens.txt")?,
            vad: self.dir.join(&self.manifest.single.name),
        })
    }

    /// The paths of the voice model files, or `None` when the model is not installed (or
    /// this store has the speech model).
    pub fn voice_paths(&self) -> Option<VoiceModelPaths> {
        self.installed()?;
        Some(VoiceModelPaths {
            segmentation: self.file("model.onnx")?,
            embedding: self.dir.join(&self.manifest.single.name),
        })
    }

    /// The path of the model file `name` of the folder.
    fn file(&self, name: &str) -> Option<PathBuf> {
        self.manifest
            .files
            .iter()
            .find(|f| f.name == name)
            .map(|f| self.folder().join(&f.name))
    }

    /// The bytes of the `.part` files on the disk: the part of the download that a `Retry`
    /// does not get again.
    pub fn partial_bytes(&self) -> u64 {
        [&self.manifest.single, &self.manifest.archive]
            .iter()
            .map(|a| fs::metadata(self.part(a)).map_or(0, |m| m.len().min(a.bytes)))
            .sum()
    }

    /// Downloads, checks and unpacks the model. `progress(done, total)` gets the downloaded
    /// bytes of [`ModelStore::download_bytes`]. A `.part` file of an earlier try continues.
    /// Returns the bytes on the disk. On `cancel` the `.part` files are deleted and the result
    /// is [`DownloadError::Cancelled`]. Runs in the calling thread.
    pub fn download(
        &self,
        progress: &dyn Fn(u64, u64),
        cancel: &AtomicBool,
    ) -> Result<u64, DownloadError> {
        let result = self.download_inner(progress, cancel);
        if matches!(result, Err(DownloadError::Cancelled)) {
            self.discard_partial();
        }
        result
    }

    fn download_inner(
        &self,
        progress: &dyn Fn(u64, u64),
        cancel: &AtomicBool,
    ) -> Result<u64, DownloadError> {
        if let Some(bytes) = self.installed() {
            return Ok(bytes);
        }
        fs::create_dir_all(&self.dir).map_err(|e| DownloadError::io(&e, &self.dir))?;
        let total = self.download_bytes();
        let need = total - self.partial_bytes() + self.disk_bytes();
        if let Some(free) = free_bytes(&self.dir)
            && free < need
        {
            return Err(DownloadError::Failed {
                failure: DownloadFailure::DiskFull,
                detail: format!("{free} bytes free, {need} bytes needed"),
            });
        }
        let agent = agent();
        let single = &self.manifest.single;
        let single_path = self.dir.join(&single.name);
        if fs::metadata(&single_path).map_or(true, |m| m.len() != single.bytes) {
            let part = self.fetch(&agent, single, 0, total, progress, cancel)?;
            fs::rename(&part, &single_path).map_err(|e| DownloadError::io(&e, &single_path))?;
        }
        let archive = self.fetch(
            &agent,
            &self.manifest.archive,
            single.bytes,
            total,
            progress,
            cancel,
        )?;
        self.unpack(&archive, cancel)?;
        fs::remove_file(&archive).map_err(|e| DownloadError::io(&e, &archive))?;
        self.installed()
            .ok_or_else(|| DownloadError::check("a model file is missing after the unpack"))
    }

    /// Gets `asset` into its `.part` file (continuing it) and checks it. `before`: the bytes
    /// of the earlier downloads, for the progress.
    pub(crate) fn fetch(
        &self,
        agent: &ureq::Agent,
        asset: &Asset,
        before: u64,
        total: u64,
        progress: &dyn Fn(u64, u64),
        cancel: &AtomicBool,
    ) -> Result<PathBuf, DownloadError> {
        let part = self.part(asset);
        let mut have = fs::metadata(&part).map_or(0, |m| m.len());
        if have > asset.bytes {
            remove_quietly(&part);
            have = 0;
        }
        progress(before + have, total);
        if have < asset.bytes {
            let url = self.manifest.url(asset);
            let mut request = agent.get(&url);
            if have > 0 {
                request = request.header("Range", format!("bytes={have}-"));
            }
            let response = request.call().map_err(DownloadError::network)?;
            let status = response.status().as_u16();
            let append = match status {
                206 => {
                    let range = response
                        .headers()
                        .get("content-range")
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or_default();
                    if !range.starts_with(&format!("bytes {have}-")) {
                        remove_quietly(&part);
                        return Err(DownloadError::network(format!(
                            "the server sent the range '{range}' for byte {have}"
                        )));
                    }
                    true
                }
                200 => false,
                status => {
                    return Err(DownloadError::network(format!("HTTP {status} for {url}")));
                }
            };
            if !append {
                have = 0;
            }
            let mut file = OpenOptions::new()
                .create(true)
                .write(true)
                .append(append)
                .truncate(!append)
                .open(&part)
                .map_err(|e| DownloadError::io(&e, &part))?;
            let mut reader = response.into_body().into_reader();
            let mut buffer = vec![0u8; CHUNK];
            loop {
                if cancel.load(Ordering::Relaxed) {
                    return Err(DownloadError::Cancelled);
                }
                let read = reader.read(&mut buffer).map_err(DownloadError::network)?;
                if read == 0 {
                    break;
                }
                have += read as u64;
                if have > asset.bytes {
                    drop(file);
                    remove_quietly(&part);
                    return Err(DownloadError::check(format!(
                        "{} is larger than {} bytes",
                        asset.name, asset.bytes
                    )));
                }
                file.write_all(&buffer[..read])
                    .map_err(|e| DownloadError::io(&e, &part))?;
                progress(before + have, total);
            }
            file.flush().map_err(|e| DownloadError::io(&e, &part))?;
            if have < asset.bytes {
                return Err(DownloadError::network(format!(
                    "the transfer of {} ended at byte {have} of {}",
                    asset.name, asset.bytes
                )));
            }
        }
        let hash = sha256_file(&part, cancel)?;
        if hash != asset.sha256 {
            remove_quietly(&part);
            return Err(DownloadError::check(format!(
                "{} has the SHA-256 value {hash}",
                asset.name
            )));
        }
        Ok(part)
    }

    /// Writes the model files of `archive` into the model folder, each through a `.part`
    /// file with its size and SHA-256 check.
    fn unpack(&self, archive: &Path, cancel: &AtomicBool) -> Result<(), DownloadError> {
        let folder = self.folder();
        fs::create_dir_all(&folder).map_err(|e| DownloadError::io(&e, &folder))?;
        let file = File::open(archive).map_err(|e| DownloadError::io(&e, archive))?;
        let decoder = bzip2::read::BzDecoder::new(BufReader::with_capacity(CHUNK, file));
        let mut tar = tar::Archive::new(decoder);
        let bad = |e: io::Error| DownloadError::check(format!("the archive does not unpack: {e}"));
        let mut found = 0;
        for entry in tar.entries().map_err(bad)? {
            let mut entry = entry.map_err(bad)?;
            let path = entry.path().map_err(bad)?.into_owned();
            let in_folder =
                path.parent().and_then(Path::to_str) == Some(self.manifest.archive_folder.as_str());
            let Some(asset) =
                self.manifest.files.iter().find(|a| {
                    in_folder && path.file_name().and_then(|n| n.to_str()) == Some(&a.name)
                })
            else {
                continue;
            };
            let target = folder.join(&asset.name);
            let part = folder.join(format!("{}.part", asset.name));
            let mut out = File::create(&part).map_err(|e| DownloadError::io(&e, &part))?;
            let mut hasher = Sha256::new();
            let mut size = 0u64;
            let mut buffer = vec![0u8; CHUNK];
            loop {
                if cancel.load(Ordering::Relaxed) {
                    drop(out);
                    remove_quietly(&part);
                    return Err(DownloadError::Cancelled);
                }
                let read = entry.read(&mut buffer).map_err(bad)?;
                if read == 0 {
                    break;
                }
                size += read as u64;
                hasher.update(&buffer[..read]);
                out.write_all(&buffer[..read])
                    .map_err(|e| DownloadError::io(&e, &part))?;
            }
            drop(out);
            let hash = hex(&hasher.finalize());
            if size != asset.bytes || hash != asset.sha256 {
                remove_quietly(&part);
                return Err(DownloadError::check(format!(
                    "{} in the archive has {size} bytes and the SHA-256 value {hash}",
                    asset.name
                )));
            }
            fs::rename(&part, &target).map_err(|e| DownloadError::io(&e, &target))?;
            found += 1;
        }
        if found != self.manifest.files.len() {
            remove_quietly(archive);
            return Err(DownloadError::check("the archive lacks a model file"));
        }
        Ok(())
    }

    /// Deletes the `.part` files (`Cancel` of the download).
    pub fn discard_partial(&self) {
        for asset in [&self.manifest.single, &self.manifest.archive] {
            remove_quietly(&self.part(asset));
        }
        for asset in &self.manifest.files {
            remove_quietly(&self.folder().join(format!("{}.part", asset.name)));
        }
    }

    /// Deletes the model and its `.part` files. Returns the bytes that the disk got back.
    pub fn remove(&self) -> io::Result<u64> {
        let mut freed = 0;
        let mut delete = |path: PathBuf| -> io::Result<()> {
            match fs::metadata(&path) {
                Ok(meta) => {
                    fs::remove_file(&path)?;
                    freed += meta.len();
                    Ok(())
                }
                Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
                Err(err) => Err(err),
            }
        };
        for asset in &self.manifest.files {
            delete(self.folder().join(&asset.name))?;
            delete(self.folder().join(format!("{}.part", asset.name)))?;
        }
        delete(self.dir.join(&self.manifest.single.name))?;
        for asset in [&self.manifest.single, &self.manifest.archive] {
            delete(self.part(asset))?;
        }
        match fs::remove_dir(self.folder()) {
            Ok(()) => {}
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(err) => return Err(err),
        }
        Ok(freed)
    }

    /// Moves the installed files into `to` (the first step of `Remove`, which `Undo` can take
    /// back with [`ModelStore::restore_from`]).
    pub(crate) fn move_to(&self, to: &ModelStore) -> io::Result<()> {
        fs::create_dir_all(to.folder())?;
        for asset in &self.manifest.files {
            fs::rename(
                self.folder().join(&asset.name),
                to.folder().join(&asset.name),
            )?;
        }
        fs::rename(
            self.dir.join(&self.manifest.single.name),
            to.dir.join(&self.manifest.single.name),
        )?;
        let _ = fs::remove_dir(self.folder());
        Ok(())
    }

    /// The same model files in another folder.
    pub(crate) fn sibling(&self, dir: PathBuf) -> ModelStore {
        ModelStore::with_manifest(dir, self.manifest.clone())
    }
}

/// The HTTP agent of the download: no status as an error (the code reads it), at most 1 hour
/// for one body (a slower transfer fails as a network error, and `Retry` continues it).
pub(crate) fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .user_agent(concat!("fn8-ui/", env!("CARGO_PKG_VERSION")))
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .timeout_recv_body(Some(Duration::from_secs(3600)))
        .build()
        .into()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The SHA-256 value of the file at `path`, lowercase hex.
fn sha256_file(path: &Path, cancel: &AtomicBool) -> Result<String, DownloadError> {
    let mut file = File::open(path).map_err(|e| DownloadError::io(&e, path))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; CHUNK];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(DownloadError::Cancelled);
        }
        let read = file
            .read(&mut buffer)
            .map_err(|e| DownloadError::io(&e, path))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex(&hasher.finalize()))
}

fn remove_quietly(path: &Path) {
    if let Err(err) = fs::remove_file(path)
        && err.kind() != io::ErrorKind::NotFound
    {
        tracing::warn!("cannot delete {}: {err}", path.display());
    }
}

/// The free bytes for this user on the disk of `dir`, or `None` when Windows cannot tell.
fn free_bytes(dir: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    use windows::core::PCWSTR;

    let wide: Vec<u16> = dir.as_os_str().encode_wide().chain([0]).collect();
    let mut free = 0u64;
    // SAFETY: `wide` is a NUL-terminated path that lives for the call; `free` is a valid
    // output location, and the 2 other outputs are optional.
    unsafe { GetDiskFreeSpaceExW(PCWSTR(wide.as_ptr()), Some(&mut free), None, None) }
        .ok()
        .map(|()| free)
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufWriter};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    use super::*;

    /// A small model: 2 files in an archive folder, and a VAD file.
    struct Fixture {
        archive: Vec<u8>,
        vad: Vec<u8>,
        manifest: Manifest,
    }

    fn sha(bytes: &[u8]) -> String {
        hex(&Sha256::digest(bytes))
    }

    fn fixture() -> Fixture {
        let files: Vec<(&str, Vec<u8>)> = vec![
            (
                "encoder.int8.onnx",
                (0..200_000u32).map(|i| (i % 251) as u8).collect(),
            ),
            ("tokens.txt", b"<blk> 0\n\xe2\x96\x81the 1\n".to_vec()),
        ];
        let mut tar = tar::Builder::new(Vec::new());
        for (name, data) in &files {
            let mut header = tar::Header::new_gnu();
            header.set_size(data.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            tar.append_data(&mut header, format!("model-folder/{name}"), data.as_slice())
                .unwrap();
        }
        // A file outside the model list: the unpack skips it.
        let mut header = tar::Header::new_gnu();
        header.set_size(3);
        header.set_cksum();
        tar.append_data(&mut header, "model-folder/README.md", &b"hi\n"[..])
            .unwrap();
        let tar = tar.into_inner().unwrap();
        let mut bz = bzip2::write::BzEncoder::new(Vec::new(), bzip2::Compression::fast());
        bz.write_all(&tar).unwrap();
        let archive = bz.finish().unwrap();
        let vad: Vec<u8> = (0..5_000u32).map(|i| (i * 7 % 256) as u8).collect();
        let manifest = Manifest {
            base_url: String::new(),
            archive: Asset::new("model.tar.bz2", &sha(&archive), archive.len() as u64),
            archive_folder: "model-folder".into(),
            files: files
                .iter()
                .map(|(name, data)| Asset::new(name, &sha(data), data.len() as u64))
                .collect(),
            folder: MODEL_FOLDER.into(),
            single: Asset::new("vad.onnx", &sha(&vad), vad.len() as u64),
        };
        Fixture {
            archive,
            vad,
            manifest,
        }
    }

    /// What the test server does with a request.
    #[derive(Clone, Copy, PartialEq)]
    enum Serve {
        /// The whole file, or the asked range (206).
        Normal,
        /// Close the connection after this many bytes of the body.
        CutAfter(usize),
    }

    /// A local HTTP/1.1 server for `files` on 127.0.0.1. Each request takes the next mode of
    /// `plan` (then `Normal`). Returns the base URL and the Range headers that it got.
    fn serve(
        files: Vec<(String, Vec<u8>)>,
        plan: Vec<Serve>,
    ) -> (String, Arc<Mutex<Vec<Option<String>>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let ranges = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&ranges);
        std::thread::spawn(move || {
            let mut plan = plan.into_iter();
            for stream in listener.incoming() {
                let Ok(stream) = stream else { return };
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut request_line = String::new();
                reader.read_line(&mut request_line).unwrap();
                let mut range = None;
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if line.trim().is_empty() {
                        break;
                    }
                    if let Some(value) = line.to_ascii_lowercase().strip_prefix("range:") {
                        range = Some(value.trim().to_string());
                    }
                }
                seen.lock().unwrap().push(range.clone());
                let name = request_line.split_whitespace().nth(1).unwrap_or("/")[1..].to_string();
                let mut out = BufWriter::new(stream);
                let Some((_, data)) = files.iter().find(|(n, _)| *n == name) else {
                    write!(out, "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n").unwrap();
                    continue;
                };
                let from = range
                    .as_deref()
                    .and_then(|r| r.strip_prefix("bytes="))
                    .and_then(|r| r.trim_end_matches('-').parse::<usize>().ok())
                    .unwrap_or(0);
                let body = &data[from..];
                if from > 0 {
                    write!(
                        out,
                        "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {from}-{}/{}\r\n",
                        data.len() - 1,
                        data.len()
                    )
                    .unwrap();
                } else {
                    write!(out, "HTTP/1.1 200 OK\r\n").unwrap();
                }
                write!(
                    out,
                    "Content-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                )
                .unwrap();
                match plan.next().unwrap_or(Serve::Normal) {
                    Serve::Normal => out.write_all(body).unwrap(),
                    Serve::CutAfter(n) => out.write_all(&body[..n.min(body.len())]).unwrap(),
                }
                out.flush().unwrap();
            }
        });
        (url, ranges)
    }

    fn store(fixture: &Fixture, base_url: String, dir: &Path) -> ModelStore {
        let mut manifest = fixture.manifest.clone();
        manifest.base_url = base_url;
        ModelStore::with_manifest(dir.to_path_buf(), manifest)
    }

    fn files(fixture: &Fixture, archive: &[u8]) -> Vec<(String, Vec<u8>)> {
        vec![
            ("model.tar.bz2".into(), archive.to_vec()),
            ("vad.onnx".into(), fixture.vad.clone()),
        ]
    }

    #[test]
    fn download_checks_unpacks_and_reports_the_bytes() {
        let fixture = fixture();
        let (url, _) = serve(files(&fixture, &fixture.archive), Vec::new());
        let dir = tempfile::tempdir().unwrap();
        let store = store(&fixture, url, dir.path());
        assert_eq!(store.installed(), None);
        let last = Mutex::new((0, 0));
        let bytes = store
            .download(
                &|done, total| *last.lock().unwrap() = (done, total),
                &AtomicBool::new(false),
            )
            .unwrap();
        assert_eq!(bytes, store.disk_bytes());
        assert_eq!(store.installed(), Some(store.disk_bytes()));
        let total = store.download_bytes();
        assert_eq!(*last.lock().unwrap(), (total, total));
        // Only the model files stay: no archive, no `.part`, no README.
        let mut names: Vec<String> = fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, vec![MODEL_FOLDER.to_string(), "vad.onnx".into()]);
        let tokens = dir.path().join(MODEL_FOLDER).join("tokens.txt");
        assert_eq!(fs::read(tokens).unwrap(), b"<blk> 0\n\xe2\x96\x81the 1\n");
    }

    /// Acceptance 4: a wrong SHA-256 is refused and the file is deleted.
    #[test]
    fn a_wrong_sha256_is_refused_and_the_file_is_deleted() {
        let fixture = fixture();
        let mut bad = fixture.archive.clone();
        let last = bad.len() - 1;
        bad[last] ^= 0xFF;
        let (url, _) = serve(files(&fixture, &bad), Vec::new());
        let dir = tempfile::tempdir().unwrap();
        let store = store(&fixture, url, dir.path());
        let err = store
            .download(&|_, _| {}, &AtomicBool::new(false))
            .unwrap_err();
        assert!(
            matches!(
                err,
                DownloadError::Failed {
                    failure: DownloadFailure::Check,
                    ..
                }
            ),
            "{err}"
        );
        assert!(!dir.path().join("model.tar.bz2.part").exists());
        assert_eq!(store.installed(), None);
    }

    /// Acceptance 4: an interrupted download continues from the `.part` file with a range
    /// request, and the result passes the check.
    #[test]
    fn an_interrupted_download_continues_from_the_part_file() {
        let fixture = fixture();
        let cut = fixture.archive.len() / 3;
        // Request 1: the VAD file. Request 2: the archive, cut after a third.
        let (url, ranges) = serve(
            files(&fixture, &fixture.archive),
            vec![Serve::Normal, Serve::CutAfter(cut)],
        );
        let dir = tempfile::tempdir().unwrap();
        let store = store(&fixture, url, dir.path());
        let err = store
            .download(&|_, _| {}, &AtomicBool::new(false))
            .unwrap_err();
        assert!(
            matches!(
                err,
                DownloadError::Failed {
                    failure: DownloadFailure::Network,
                    ..
                }
            ),
            "{err}"
        );
        let part = dir.path().join("model.tar.bz2.part");
        assert_eq!(fs::metadata(&part).unwrap().len(), cut as u64);
        assert_eq!(store.partial_bytes(), cut as u64);

        let first = Mutex::new(None);
        store
            .download(
                &|done, _| {
                    first.lock().unwrap().get_or_insert(done);
                },
                &AtomicBool::new(false),
            )
            .unwrap();
        assert_eq!(store.installed(), Some(store.disk_bytes()));
        // The retry started at the bytes on the disk, and asked only for the rest.
        assert_eq!(
            first.lock().unwrap().unwrap(),
            fixture.vad.len() as u64 + cut as u64
        );
        let ranges = ranges.lock().unwrap();
        assert_eq!(
            ranges.last().unwrap().as_deref(),
            Some(&*format!("bytes={cut}-"))
        );
        assert_eq!(
            ranges.len(),
            3,
            "the VAD file is not fetched again: {ranges:?}"
        );
    }

    #[test]
    fn cancel_deletes_the_part_files() {
        let fixture = fixture();
        let (url, _) = serve(files(&fixture, &fixture.archive), Vec::new());
        let dir = tempfile::tempdir().unwrap();
        let store = store(&fixture, url, dir.path());
        let cancel = AtomicBool::new(false);
        let err = store
            .download(
                &|done, _| {
                    if done > 0 {
                        cancel.store(true, Ordering::Relaxed);
                    }
                },
                &cancel,
            )
            .unwrap_err();
        assert!(matches!(err, DownloadError::Cancelled), "{err}");
        assert_eq!(store.partial_bytes(), 0);
        assert_eq!(store.installed(), None);
    }

    /// Acceptance 4: `Remove` gives back the bytes of the model.
    #[test]
    fn remove_gives_back_the_bytes() {
        let fixture = fixture();
        let (url, _) = serve(files(&fixture, &fixture.archive), Vec::new());
        let dir = tempfile::tempdir().unwrap();
        let store = store(&fixture, url, dir.path());
        store.download(&|_, _| {}, &AtomicBool::new(false)).unwrap();
        let used: u64 = walk_bytes(dir.path());
        assert_eq!(used, store.disk_bytes());
        assert_eq!(store.remove().unwrap(), used);
        assert_eq!(walk_bytes(dir.path()), 0);
        assert_eq!(store.installed(), None);
        assert!(!dir.path().join(MODEL_FOLDER).exists());
    }

    fn walk_bytes(dir: &Path) -> u64 {
        fs::read_dir(dir)
            .unwrap()
            .map(|e| {
                let e = e.unwrap();
                if e.file_type().unwrap().is_dir() {
                    walk_bytes(&e.path())
                } else {
                    e.metadata().unwrap().len()
                }
            })
            .sum()
    }

    #[test]
    fn the_real_manifest_sizes() {
        let store = ModelStore::new(PathBuf::from("models"));
        assert_eq!(store.download_bytes(), 487_855_297);
        assert_eq!(store.disk_bytes(), 671_220_638);
        let voice = ModelStore::voice(PathBuf::from("models"));
        assert_eq!(voice.download_bytes(), 36_555_423);
        assert_eq!(voice.disk_bytes(), 35_589_892);
        let urls = (
            voice.manifest.url(&voice.manifest.archive),
            voice.manifest.url(&voice.manifest.single),
        );
        assert_eq!(
            urls.0,
            "https://github.com/k2-fsa/sherpa-onnx/releases/download/\
             speaker-segmentation-models/sherpa-onnx-pyannote-segmentation-3-0.tar.bz2"
        );
        assert_eq!(
            urls.1,
            "https://github.com/k2-fsa/sherpa-onnx/releases/download/\
             speaker-recongition-models/3dspeaker_speech_campplus_sv_en_voxceleb_16k.onnx"
        );
        assert!(
            store
                .manifest
                .url(&store.manifest.archive)
                .ends_with("/asr-models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2")
        );
    }

    /// A small voice model: `model.onnx` and a license in the archive folder of pyannote, and
    /// a CAM++ file, each in its own release folder as on GitHub.
    fn voice_fixture() -> (Manifest, Vec<(String, Vec<u8>)>) {
        let model: Vec<u8> = (0..120_000u32).map(|i| (i % 241) as u8).collect();
        let mut tar = tar::Builder::new(Vec::new());
        for (name, data) in [("model.onnx", &model[..]), ("LICENSE", &b"MIT\n"[..])] {
            let mut header = tar::Header::new_gnu();
            header.set_size(data.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            tar.append_data(&mut header, format!("{VOICE_MODEL_FOLDER}/{name}"), data)
                .unwrap();
        }
        let mut bz = bzip2::write::BzEncoder::new(Vec::new(), bzip2::Compression::fast());
        bz.write_all(&tar.into_inner().unwrap()).unwrap();
        let archive = bz.finish().unwrap();
        let campplus: Vec<u8> = (0..300_000u32).map(|i| (i * 13 % 256) as u8).collect();
        let mut manifest = Manifest::voice();
        manifest.archive.sha256 = sha(&archive);
        manifest.archive.bytes = archive.len() as u64;
        manifest.files[0].sha256 = sha(&model);
        manifest.files[0].bytes = model.len() as u64;
        manifest.single.sha256 = sha(&campplus);
        manifest.single.bytes = campplus.len() as u64;
        let at = |asset: &Asset| format!("{}/{}", asset.release, asset.name);
        let files = vec![
            (at(&manifest.archive), archive),
            (at(&manifest.single), campplus),
        ];
        (manifest, files)
    }

    /// Acceptance 6 of WP-SB4, on the voice model: a wrong SHA-256 is refused and its file
    /// deleted, a cut transfer continues from its `.part` file, and `Remove` gives back the
    /// bytes. The downloads come from their own release folders.
    #[test]
    fn the_voice_model_downloads_resumes_checks_and_removes() {
        let (manifest, files) = voice_fixture();
        let with_url = |url: String| {
            let mut m = manifest.clone();
            m.base_url = url;
            m
        };
        // A wrong CAM++ file: refused and deleted.
        let mut bad = files.clone();
        let last = bad[1].1.len() - 1;
        bad[1].1[last] ^= 0x55;
        let (url, _) = serve(bad, Vec::new());
        let dir = tempfile::tempdir().unwrap();
        let store = ModelStore::with_manifest(dir.path().to_path_buf(), with_url(url));
        let err = store
            .download(&|_, _| {}, &AtomicBool::new(false))
            .unwrap_err();
        assert!(
            matches!(
                err,
                DownloadError::Failed {
                    failure: DownloadFailure::Check,
                    ..
                }
            ),
            "{err}"
        );
        assert_eq!(store.partial_bytes(), 0, "the bad file is deleted");
        assert_eq!(walk_bytes(dir.path()), 0);
        assert_eq!(store.voice_paths(), None);

        // The CAM++ transfer breaks after 100,000 bytes, then a retry continues it.
        let (url, ranges) = serve(files.clone(), vec![Serve::CutAfter(100_000)]);
        let dir = tempfile::tempdir().unwrap();
        let store = ModelStore::with_manifest(dir.path().to_path_buf(), with_url(url));
        assert!(store.download(&|_, _| {}, &AtomicBool::new(false)).is_err());
        assert_eq!(store.partial_bytes(), 100_000);
        store.download(&|_, _| {}, &AtomicBool::new(false)).unwrap();
        assert_eq!(
            ranges.lock().unwrap()[1].as_deref(),
            Some("bytes=100000-"),
            "the retry asked for the rest only"
        );
        let paths = store.voice_paths().unwrap();
        assert_eq!(
            paths.segmentation,
            dir.path().join(VOICE_MODEL_FOLDER).join("model.onnx")
        );
        assert_eq!(fs::read(&paths.embedding).unwrap(), files[1].1);
        assert_eq!(store.paths(), None, "a voice store has no speech model");
        let used = walk_bytes(dir.path());
        assert_eq!(used, store.disk_bytes());
        assert_eq!(store.remove().unwrap(), used);
        assert_eq!(walk_bytes(dir.path()), 0);
        assert_eq!(store.installed(), None);
    }
}
