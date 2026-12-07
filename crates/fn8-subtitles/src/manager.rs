//! The state of a model for the app (`design/v2/spec.md` sections 18.5, 18.10 and 22.18 need
//! 8): one value for the tab `Subtitles` and Settings > Subtitles, one download at a time on
//! its own thread, and `Remove` with 8 s for `Undo`. The app has 2 managers: the speech model
//! and the voice model ([`ModelStore::voice`]), each with its own download and state.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::error::{DownloadError, DownloadFailure};
use crate::model::{ModelPaths, ModelStore, VoiceModelPaths};

/// The time that `Undo` of `Remove` has before fn8 deletes the files (section 18.10 rule 7).
pub const REMOVE_UNDO: Duration = Duration::from_secs(8);
/// The folder below the models folder that holds a removed model during [`REMOVE_UNDO`].
const REMOVED_FOLDER: &str = "removed";

/// The state of a model: 1 value for each screen (section 18.18 need 6, section 22.18 need
/// 8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ModelState {
    /// Not on the disk (`Not downloaded`).
    None {
        /// The bytes of the download.
        download_bytes: u64,
        /// The bytes on the disk after the install.
        disk_bytes: u64,
    },
    /// The download runs (`Downloading`). At `done_bytes == total_bytes` fn8 checks and
    /// unpacks the files.
    Downloading {
        /// Bytes downloaded, with the `.part` files of earlier tries.
        done_bytes: u64,
        /// Bytes of the whole download.
        total_bytes: u64,
    },
    /// The last download failed (`Download failed`). `Retry` continues from the `.part` files
    /// after a network error.
    Failed {
        /// The reason that the tooltip gives.
        reason: DownloadFailure,
        /// The bytes of the download.
        download_bytes: u64,
        /// The bytes on the disk after the install.
        disk_bytes: u64,
    },
    /// On the disk and checked (`602 MB`, `Remove`).
    Ready {
        /// The bytes of the model files on the disk.
        disk_bytes: u64,
    },
}

/// Gets each new [`ModelState`].
pub type ModelListener = Arc<dyn Fn(ModelState) + Send + Sync>;

struct Inner {
    /// The running download: its cancel flag and thread.
    download: Option<(Arc<AtomicBool>, JoinHandle<()>)>,
    failed: Option<DownloadFailure>,
    /// A `Remove` that `Undo` can take back: its number. A newer remove or an undo changes it.
    removing: Option<u64>,
    next_remove: u64,
}

/// The model of the app: its files, its download and its state.
pub struct ModelManager {
    store: Arc<ModelStore>,
    removed: Arc<ModelStore>,
    inner: Arc<Mutex<Inner>>,
    /// The downloaded bytes of the running download.
    done: Arc<AtomicU64>,
    listener: Mutex<Option<ModelListener>>,
    undo_time: Duration,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl ModelManager {
    /// The model in `store`. A model that a `Remove` left in the models folder (the app closed
    /// before its time ended) is deleted now.
    pub fn new(store: ModelStore) -> Self {
        Self::with_undo_time(store, REMOVE_UNDO)
    }

    pub(crate) fn with_undo_time(store: ModelStore, undo_time: Duration) -> Self {
        let removed = store.sibling(store.dir().join(REMOVED_FOLDER));
        if let Err(err) = removed.remove() {
            tracing::warn!("cannot delete the removed speech model: {err}");
        }
        let _ = std::fs::remove_dir(removed.dir());
        ModelManager {
            store: Arc::new(store),
            removed: Arc::new(removed),
            inner: Arc::new(Mutex::new(Inner {
                download: None,
                failed: None,
                removing: None,
                next_remove: 0,
            })),
            done: Arc::new(AtomicU64::new(0)),
            listener: Mutex::new(None),
            undo_time,
        }
    }

    /// Send each later state change to `listener`.
    pub fn subscribe(&self, listener: ModelListener) {
        *lock(&self.listener) = Some(listener);
    }

    /// The models folder.
    pub fn dir(&self) -> PathBuf {
        self.store.dir().to_path_buf()
    }

    /// The paths of the speech model files, or `None` when the model is not ready.
    pub fn paths(&self) -> Option<ModelPaths> {
        if lock(&self.inner).download.is_some() {
            return None;
        }
        self.store.paths()
    }

    /// The paths of the voice model files, or `None` when the model is not ready.
    pub fn voice_paths(&self) -> Option<VoiceModelPaths> {
        if lock(&self.inner).download.is_some() {
            return None;
        }
        self.store.voice_paths()
    }

    /// The state now.
    pub fn state(&self) -> ModelState {
        let inner = lock(&self.inner);
        self.state_of(&inner)
    }

    fn state_of(&self, inner: &Inner) -> ModelState {
        if inner.download.is_some() {
            return ModelState::Downloading {
                done_bytes: self.done.load(Ordering::Relaxed),
                total_bytes: self.store.download_bytes(),
            };
        }
        if let Some(disk_bytes) = self.store.installed() {
            return ModelState::Ready { disk_bytes };
        }
        let download_bytes = self.store.download_bytes();
        let disk_bytes = self.store.disk_bytes();
        match inner.failed {
            Some(reason) => ModelState::Failed {
                reason,
                download_bytes,
                disk_bytes,
            },
            None => ModelState::None {
                download_bytes,
                disk_bytes,
            },
        }
    }

    fn emit(&self) {
        let state = self.state();
        if let Some(listener) = lock(&self.listener).clone() {
            listener(state);
        }
    }

    /// `Download` or `Retry`: starts the download on its own thread, unless it runs or the
    /// model is ready. Each whole percent and the end send a state. Returns the state.
    pub fn start_download(self: &Arc<Self>) -> ModelState {
        {
            let mut inner = lock(&self.inner);
            if inner.download.is_some() || self.store.installed().is_some() {
                return self.state_of(&inner);
            }
            self.finish_remove(&mut inner);
            inner.failed = None;
            let cancel = Arc::new(AtomicBool::new(false));
            self.done
                .store(self.store.partial_bytes(), Ordering::Relaxed);
            let this = Arc::clone(self);
            let flag = Arc::clone(&cancel);
            let thread = std::thread::Builder::new()
                .name("fn8-model-download".into())
                .spawn(move || this.run_download(&flag));
            match thread {
                Ok(handle) => inner.download = Some((cancel, handle)),
                Err(err) => {
                    tracing::warn!("cannot start the model download: {err}");
                    inner.failed = Some(DownloadFailure::Network);
                }
            }
        }
        self.emit();
        self.state()
    }

    fn run_download(&self, cancel: &AtomicBool) {
        let total = self.store.download_bytes().max(1);
        let progress = |done: u64, _total: u64| {
            let before = self.done.swap(done, Ordering::Relaxed);
            let percent = |b: u64| b * 100 / total;
            if percent(before) != percent(done) {
                self.emit();
            }
        };
        // A panic in the download (a bug in a dependency) must still end the state
        // `downloading`, else the tab shows a download that never ends.
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            self.store.download(&progress, cancel)
        }))
        .unwrap_or_else(|_| {
            Err(DownloadError::Failed {
                failure: DownloadFailure::Network,
                detail: "the download thread panicked".into(),
            })
        });
        {
            let mut inner = lock(&self.inner);
            inner.download = None;
            inner.failed = match result {
                Ok(_) | Err(DownloadError::Cancelled) => None,
                Err(DownloadError::Failed { failure, detail }) => {
                    tracing::warn!("the speech model download failed: {detail}");
                    Some(failure)
                }
            };
        }
        self.emit();
    }

    /// `Cancel` of the download: it stops and its `.part` files are deleted. Waits for the
    /// thread.
    pub fn cancel_download(&self) {
        let download = lock(&self.inner).download.take();
        if let Some((cancel, handle)) = download {
            cancel.store(true, Ordering::Relaxed);
            if handle.join().is_err() {
                tracing::error!("the model download thread panicked");
            }
        }
        self.store.discard_partial();
        lock(&self.inner).failed = None;
        self.emit();
    }

    /// `Remove` (Settings > Subtitles): the model goes away now, and fn8 deletes its files
    /// after [`REMOVE_UNDO`] unless [`ModelManager::undo_remove`] runs first. Returns the bytes
    /// that the disk gets back.
    pub fn remove(self: &Arc<Self>) -> std::io::Result<u64> {
        let (bytes, number) = {
            let mut inner = lock(&self.inner);
            if inner.download.is_some() {
                return Err(std::io::Error::other("the model download runs"));
            }
            let Some(bytes) = self.store.installed() else {
                return Ok(0);
            };
            self.finish_remove(&mut inner);
            self.store.move_to(&self.removed)?;
            let number = inner.next_remove;
            inner.next_remove += 1;
            inner.removing = Some(number);
            (bytes, number)
        };
        let this = Arc::clone(self);
        let wait = self.undo_time;
        std::thread::Builder::new()
            .name("fn8-model-remove".into())
            .spawn(move || {
                std::thread::sleep(wait);
                let mut inner = lock(&this.inner);
                if inner.removing == Some(number) {
                    this.finish_remove(&mut inner);
                }
            })?;
        self.emit();
        Ok(bytes)
    }

    /// `Undo` of `Remove` within [`REMOVE_UNDO`]: the model is ready again. Returns the state.
    pub fn undo_remove(&self) -> std::io::Result<ModelState> {
        {
            let mut inner = lock(&self.inner);
            if inner.removing.take().is_some() && self.store.installed().is_none() {
                self.removed.move_to(&self.store)?;
            }
        }
        self.emit();
        Ok(self.state())
    }

    /// Deletes the files of a pending `Remove`.
    fn finish_remove(&self, inner: &mut Inner) {
        if inner.removing.take().is_some() {
            if let Err(err) = self.removed.remove() {
                tracing::warn!("cannot delete the removed speech model: {err}");
            }
            let _ = std::fs::remove_dir(self.removed.dir());
        }
    }

    /// The app exits: the download stops (its `.part` files stay for the next `Download`), and
    /// a pending `Remove` deletes its files.
    pub fn shutdown(&self) {
        let download = lock(&self.inner).download.take();
        if let Some((cancel, handle)) = download {
            cancel.store(true, Ordering::Relaxed);
            let _ = handle.join();
        }
        let mut inner = lock(&self.inner);
        self.finish_remove(&mut inner);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Asset, Manifest};

    /// A store with 1 tiny model file and a VAD file, installed by hand.
    fn installed_store(dir: &std::path::Path) -> ModelStore {
        let manifest = Manifest {
            base_url: "http://127.0.0.1:9".into(),
            archive: Asset::new("a.tar.bz2", "", 10),
            archive_folder: "a".into(),
            folder: crate::model::MODEL_FOLDER.into(),
            files: vec![Asset::new("encoder.int8.onnx", "", 4)],
            single: Asset::new("vad.onnx", "", 2),
        };
        let folder = dir.join(crate::model::MODEL_FOLDER);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("encoder.int8.onnx"), b"abcd").unwrap();
        std::fs::write(dir.join("vad.onnx"), b"vv").unwrap();
        ModelStore::with_manifest(dir.to_path_buf(), manifest)
    }

    #[test]
    fn remove_waits_for_undo_then_deletes() {
        let dir = tempfile::tempdir().unwrap();
        let manager = Arc::new(ModelManager::with_undo_time(
            installed_store(dir.path()),
            Duration::from_millis(300),
        ));
        assert_eq!(manager.state(), ModelState::Ready { disk_bytes: 6 });
        let states = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&states);
        manager.subscribe(Arc::new(move |s| seen.lock().unwrap().push(s)));

        assert_eq!(manager.remove().unwrap(), 6);
        assert!(matches!(manager.state(), ModelState::None { .. }));
        assert_eq!(
            manager.undo_remove().unwrap(),
            ModelState::Ready { disk_bytes: 6 }
        );
        std::thread::sleep(Duration::from_millis(500));
        // The undo kept the files after the time ended.
        assert_eq!(manager.state(), ModelState::Ready { disk_bytes: 6 });

        manager.remove().unwrap();
        std::thread::sleep(Duration::from_millis(600));
        assert!(matches!(manager.state(), ModelState::None { .. }));
        assert!(!dir.path().join(REMOVED_FOLDER).exists());
        assert_eq!(manager.undo_remove().unwrap(), manager.state());
        assert!(matches!(manager.state(), ModelState::None { .. }));
        let states = states.lock().unwrap();
        assert!(states.len() >= 3, "{states:?}");
    }

    #[test]
    fn a_failed_download_reports_its_reason() {
        let dir = tempfile::tempdir().unwrap();
        let store = installed_store(dir.path());
        store.remove().unwrap();
        // Port 9 (discard) on the loopback refuses the connection: a network error.
        let manager = Arc::new(ModelManager::new(store));
        let state = manager.start_download();
        assert!(matches!(state, ModelState::Downloading { .. }), "{state:?}");
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        while matches!(manager.state(), ModelState::Downloading { .. }) {
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(
            matches!(
                manager.state(),
                ModelState::Failed {
                    reason: DownloadFailure::Network,
                    ..
                }
            ),
            "{:?}",
            manager.state()
        );
        let json = serde_json::to_value(manager.state()).unwrap();
        assert_eq!(json["state"], "failed");
        assert_eq!(json["reason"], "network");
    }
}
