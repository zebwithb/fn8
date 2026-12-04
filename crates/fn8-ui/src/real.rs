//! The backend of the release app: the clip library, the config file, the
//! clipboard, the Recycle Bin and the pipe to the recorder.
//!
//! The recorder (`fn8.exe`) can be absent. Then [`Backend::status`] gives
//! `None` ("not running") and the calls that need the recorder give
//! [`BackendError::RecorderNotRunning`]. The UI never starts `fn8.exe` by itself.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

use fn8_ipc::{Client, ClientReceiver, ClientSender, IpcError};
use fn8_library::{Library, LibraryError};
use fn8_types::clip::ClipMeta;
use fn8_types::config::Config;
use fn8_types::ipc::{Event, Request, Status};

use crate::backend::{Backend, EventSink, Recycler};
use crate::config_store::{read_config_file, write_config_file};
use crate::error::BackendError;
use crate::types::{
    ClipFilter, DeletedClip, ExportRequest, HotkeyTestResult, StorageUsage, UiEvent, vk_to_label,
};

/// How long a connect attempt waits for the pipe of the recorder.
const CONNECT_TIMEOUT: Duration = Duration::from_millis(150);
/// How long a request waits for the status answer of the recorder.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(1);
/// The recorder ends a hotkey test after 10 s. The UI waits a little longer.
const HOTKEY_TEST_TIMEOUT: Duration = Duration::from_millis(10_500);

/// The files and the pipe that [`RealBackend`] uses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RealPaths {
    /// `%APPDATA%\fn8\config.toml`.
    pub config: PathBuf,
    /// `%LOCALAPPDATA%\fn8\library.db`.
    pub library_db: PathBuf,
    /// `%USERPROFILE%\Videos\fn8`: the clip folder when the config has none.
    pub default_clip_folder: PathBuf,
    /// Name of the recorder pipe ([`fn8_ipc::pipe_name`]).
    pub pipe: String,
}

impl RealPaths {
    /// The paths of the current Windows user, the same paths as `fn8.exe` uses.
    pub fn from_env() -> Result<Self, BackendError> {
        let var = |name: &str| {
            std::env::var_os(name)
                .map(PathBuf::from)
                .ok_or_else(|| BackendError::Config(format!("{name} is not set")))
        };
        Ok(Self {
            config: var("APPDATA")?.join("fn8").join("config.toml"),
            library_db: var("LOCALAPPDATA")?.join("fn8").join("library.db"),
            default_clip_folder: var("USERPROFILE")?.join("Videos").join("fn8"),
            pipe: fn8_ipc::pipe_name(),
        })
    }
}

/// The library and whether this session scanned its folder.
struct LibraryState {
    library: Arc<Library>,
    scanned: bool,
}

/// [`Backend`] with the real data of the user.
pub struct RealBackend {
    paths: RealPaths,
    library: Mutex<LibraryState>,
    recycler: Arc<dyn Recycler>,
    deleted: Mutex<HashMap<PathBuf, ClipMeta>>,
    recorder: RecorderLink,
}

impl RealBackend {
    /// Open the library for the clip folder of the config at `paths.config`.
    /// The folder scan runs on the first clip list.
    pub fn new(paths: RealPaths, recycler: Arc<dyn Recycler>) -> Result<Self, BackendError> {
        let config = read_config_file(&paths.config)?;
        let folder = clip_folder(&config, &paths);
        let library = Library::open(&paths.library_db, &folder)?;
        let recorder = RecorderLink::new(paths.pipe.clone());
        Ok(Self {
            paths,
            library: Mutex::new(LibraryState {
                library: Arc::new(library),
                scanned: false,
            }),
            recycler,
            deleted: Mutex::new(HashMap::new()),
            recorder,
        })
    }

    /// The backend of the current Windows user, with the Recycle Bin.
    pub fn open_default() -> Result<Self, BackendError> {
        Self::new(RealPaths::from_env()?, Arc::new(RecycleBin))
    }

    /// The library. The first call of the session scans the clip folder, so
    /// files that were added or removed outside fn8 show correctly.
    fn library(&self) -> Result<Arc<Library>, BackendError> {
        let mut state = lock(&self.library);
        if !state.scanned {
            let report = state.library.scan()?;
            for failure in &report.failed {
                tracing::warn!(
                    "library scan skipped {}: {}",
                    failure.path.display(),
                    failure.reason
                );
            }
            state.scanned = true;
        }
        Ok(Arc::clone(&state.library))
    }

    fn clip(&self, library: &Library, path: &Path) -> Result<ClipMeta, BackendError> {
        library
            .get(path)?
            .ok_or_else(|| BackendError::NotFound(path.display().to_string()))
    }

    fn check_clips(&self, paths: &[PathBuf]) -> Result<(), BackendError> {
        if paths.is_empty() {
            return Err(BackendError::InvalidInput("no clip given".into()));
        }
        let library = self.library()?;
        for path in paths {
            self.clip(&library, path)?;
        }
        Ok(())
    }
}

/// The clip folder of `config`, or the default folder.
fn clip_folder(config: &Config, paths: &RealPaths) -> PathBuf {
    config
        .storage
        .folder
        .clone()
        .unwrap_or_else(|| paths.default_clip_folder.clone())
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poison| poison.into_inner())
}

/// `fn8_library` takes its own recycler trait. This passes the calls on.
struct LibraryRecycler<'a>(&'a dyn Recycler);

impl fn8_library::Recycler for LibraryRecycler<'_> {
    fn recycle(&self, path: &Path) -> io::Result<()> {
        self.0.recycle(path)
    }
}

impl Backend for RealBackend {
    fn status(&self) -> Result<Option<Status>, BackendError> {
        self.recorder.status()
    }

    fn set_buffer(&self, on: bool) -> Result<Status, BackendError> {
        self.recorder.request_status(&Request::SetBuffer { on })
    }

    fn save_now(&self) -> Result<(), BackendError> {
        self.recorder.send(&Request::SaveNow)
    }

    fn test_hotkey(&self) -> Result<HotkeyTestResult, BackendError> {
        let vk = self.read_config()?.hotkey.save_vk;
        let pressed = self.recorder.test_hotkey()?;
        Ok(HotkeyTestResult {
            pressed,
            vk,
            key_name: vk_to_label(vk),
        })
    }

    fn is_first_run(&self) -> Result<bool, BackendError> {
        Ok(!self.paths.config.exists())
    }

    fn complete_first_run(&self, limit_bytes: u64) -> Result<Config, BackendError> {
        if limit_bytes == 0 {
            return Err(BackendError::InvalidInput(
                "limit_bytes must be greater than zero".into(),
            ));
        }
        let mut config = self.read_config()?;
        config.clip.limit_bytes = limit_bytes;
        self.write_config(&config)
    }

    fn list_clips(&self, filter: &ClipFilter) -> Result<Vec<ClipMeta>, BackendError> {
        let all = self.library()?.list(&fn8_library::ClipFilter::default())?;
        Ok(filter.apply(all))
    }

    fn storage_usage(&self) -> Result<StorageUsage, BackendError> {
        let config = self.read_config()?;
        let library = self.library()?;
        Ok(StorageUsage {
            used_bytes: library.total_bytes()?,
            cap_bytes: config.storage.cap_bytes,
            clip_count: library.list(&fn8_library::ClipFilter::default())?.len(),
            clip_folder: library.clip_root().to_path_buf(),
        })
    }

    fn set_favorite(&self, path: &Path, favorite: bool) -> Result<ClipMeta, BackendError> {
        let library = self.library()?;
        library.set_favorite(path, favorite)?;
        self.clip(&library, path)
    }

    fn set_title(&self, path: &Path, title: Option<String>) -> Result<ClipMeta, BackendError> {
        let title = title
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty());
        let library = self.library()?;
        library.set_title(path, title.as_deref())?;
        self.clip(&library, path)
    }

    fn rename_clip(&self, path: &Path, new_stem: &str) -> Result<ClipMeta, BackendError> {
        let library = self.library()?;
        let new_path = library
            .rename_file(path, new_stem)
            .map_err(|err| match err {
                LibraryError::InvalidName(text) => BackendError::InvalidInput(text),
                other => other.into(),
            })?;
        self.clip(&library, &new_path)
    }

    fn delete_clip(&self, path: &Path) -> Result<DeletedClip, BackendError> {
        let library = self.library()?;
        let clip = self.clip(&library, path)?;
        library
            .remove(path, &LibraryRecycler(self.recycler.as_ref()))
            .map_err(|err| match err {
                LibraryError::Io(io) => BackendError::Recycle(io.to_string()),
                other => other.into(),
            })?;
        lock(&self.deleted).insert(path.to_path_buf(), clip.clone());
        Ok(DeletedClip {
            clip,
            can_undo: true,
        })
    }

    fn undo_delete(&self, path: &Path) -> Result<ClipMeta, BackendError> {
        let clip = lock(&self.deleted)
            .remove(path)
            .ok_or_else(|| BackendError::NotFound(path.display().to_string()))?;
        if let Err(err) = self.recycler.restore(path) {
            lock(&self.deleted).insert(path.to_path_buf(), clip);
            return Err(BackendError::Recycle(err.to_string()));
        }
        self.library()?.add(&clip)?;
        Ok(clip)
    }

    fn copy_to_clipboard(&self, paths: &[PathBuf]) -> Result<(), BackendError> {
        self.check_clips(paths)?;
        crate::clipboard::copy_files(paths)
    }

    fn start_drag(&self, paths: &[PathBuf]) -> Result<Vec<PathBuf>, BackendError> {
        self.check_clips(paths)?;
        Ok(paths.to_vec())
    }

    fn open_folder(&self, path: &Path) -> Result<(), BackendError> {
        crate::system::show_in_explorer(path)
    }

    fn read_config(&self) -> Result<Config, BackendError> {
        read_config_file(&self.paths.config)
    }

    fn write_config(&self, config: &Config) -> Result<Config, BackendError> {
        write_config_file(&self.paths.config, config)?;
        let folder = clip_folder(config, &self.paths);
        {
            let mut state = lock(&self.library);
            if state.library.clip_root() != folder {
                state.library = Arc::new(Library::open(&self.paths.library_db, &folder)?);
                state.scanned = false;
            }
        }
        match self.recorder.send_if_connected(&Request::ReloadConfig) {
            Ok(()) | Err(BackendError::RecorderNotRunning) => {}
            Err(err) => tracing::warn!("the recorder did not get ReloadConfig: {err}"),
        }
        Ok(config.clone())
    }

    fn export_clip(&self, _request: &ExportRequest) -> Result<ClipMeta, BackendError> {
        Err(BackendError::ExportUnavailable)
    }

    fn cancel_export(&self) -> Result<(), BackendError> {
        // `export_clip` starts no export in this build, so none runs.
        Ok(())
    }

    fn config_path(&self) -> Option<PathBuf> {
        Some(self.paths.config.clone())
    }

    fn subscribe(&self, sink: EventSink) {
        *lock(&self.recorder.sink) = Some(sink);
    }
}

/// The Windows Recycle Bin. Undo takes the newest item of the bin that came
/// from the same path.
#[derive(Clone, Copy, Debug, Default)]
pub struct RecycleBin;

impl Recycler for RecycleBin {
    fn recycle(&self, path: &Path) -> io::Result<()> {
        fn8_library::Recycler::recycle(&fn8_library::TrashRecycler, path)
    }

    fn restore(&self, path: &Path) -> io::Result<()> {
        let wanted = path.to_string_lossy();
        let item = trash::os_limited::list()
            .map_err(io::Error::other)?
            .into_iter()
            .filter(|item| {
                item.original_path()
                    .to_string_lossy()
                    .eq_ignore_ascii_case(&wanted)
            })
            .max_by_key(|item| item.time_deleted)
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::NotFound,
                    format!("{} is not in the Recycle Bin", path.display()),
                )
            })?;
        trash::os_limited::restore_all([item]).map_err(io::Error::other)
    }
}

/// What the recorder told the UI so far.
#[derive(Default)]
struct LinkState {
    sender: Option<ClientSender>,
    status: Option<Status>,
    /// Counts the status events, so a request can wait for the next one.
    status_seq: u64,
    /// Counts the `HotkeyPressed` events.
    hotkey_presses: u64,
    /// Counts the connections. A reader thread of an old connection must
    /// not mark a newer one as closed.
    connection: u64,
}

/// The connection to the recorder pipe. It connects on demand and keeps the
/// connection open. A reader thread takes the events of the recorder.
struct RecorderLink {
    pipe: String,
    shared: Arc<(Mutex<LinkState>, Condvar)>,
    /// One connect attempt at a time.
    connecting: Mutex<()>,
    sink: Arc<Mutex<Option<EventSink>>>,
}

impl RecorderLink {
    fn new(pipe: String) -> Self {
        Self {
            pipe,
            shared: Arc::new((Mutex::new(LinkState::default()), Condvar::new())),
            connecting: Mutex::new(()),
            sink: Arc::new(Mutex::new(None)),
        }
    }

    /// Connect if no connection is open. `false`: the recorder does not run.
    fn ensure_connected(&self) -> Result<bool, BackendError> {
        let _one = lock(&self.connecting);
        if lock(&self.shared.0).sender.is_some() {
            return Ok(true);
        }
        let client = match Client::connect_to(&self.pipe, CONNECT_TIMEOUT) {
            Ok(client) => client,
            Err(IpcError::Timeout(_) | IpcError::Closed) => return Ok(false),
            Err(IpcError::Busy) => {
                tracing::warn!("another program holds the recorder pipe");
                return Ok(false);
            }
            Err(IpcError::Io(err)) if err.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(err) => return Err(err.into()),
        };
        let (mut sender, receiver) = client.split();
        sender.send(&Request::GetStatus)?;
        let id = {
            let mut state = lock(&self.shared.0);
            state.connection += 1;
            state.sender = Some(sender);
            state.status = None;
            state.connection
        };
        let shared = Arc::clone(&self.shared);
        let sink = Arc::clone(&self.sink);
        std::thread::Builder::new()
            .name("fn8-ui-recorder".into())
            .spawn(move || read_events(receiver, id, &shared, &sink))?;
        Ok(true)
    }

    fn status(&self) -> Result<Option<Status>, BackendError> {
        if !self.ensure_connected()? {
            return Ok(None);
        }
        let (mutex, answer) = &*self.shared;
        let (state, _) = answer
            .wait_timeout_while(lock(mutex), ANSWER_TIMEOUT, |s| {
                s.sender.is_some() && s.status.is_none()
            })
            .unwrap_or_else(|poison| poison.into_inner());
        Ok(match (&state.sender, &state.status) {
            (Some(_), Some(status)) => Some(status.clone()),
            // Connected, but no status yet: the recorder starts up.
            (Some(_), None) => Some(Status::default()),
            (None, _) => None,
        })
    }

    /// Send `request` on the open connection. Connects first if needed.
    fn send(&self, request: &Request) -> Result<(), BackendError> {
        if !self.ensure_connected()? {
            return Err(BackendError::RecorderNotRunning);
        }
        self.send_if_connected(request)
    }

    /// Send `request` only if a connection is open.
    fn send_if_connected(&self, request: &Request) -> Result<(), BackendError> {
        let mut state = lock(&self.shared.0);
        let sender = state
            .sender
            .as_mut()
            .ok_or(BackendError::RecorderNotRunning)?;
        if let Err(err) = sender.send(request) {
            state.sender = None;
            state.status = None;
            return Err(err.into());
        }
        Ok(())
    }

    /// Send `request` and return the next status of the recorder.
    fn request_status(&self, request: &Request) -> Result<Status, BackendError> {
        let seq = lock(&self.shared.0).status_seq;
        self.send(request)?;
        let (mutex, answer) = &*self.shared;
        let (state, _) = answer
            .wait_timeout_while(lock(mutex), ANSWER_TIMEOUT, |s| {
                s.sender.is_some() && s.status_seq == seq
            })
            .unwrap_or_else(|poison| poison.into_inner());
        match (&state.sender, &state.status) {
            (Some(_), Some(status)) => Ok(status.clone()),
            (Some(_), None) => Ok(Status::default()),
            (None, _) => Err(BackendError::RecorderNotRunning),
        }
    }

    /// Ask the recorder for one press of the save key. `true`: it came.
    fn test_hotkey(&self) -> Result<bool, BackendError> {
        let presses = lock(&self.shared.0).hotkey_presses;
        self.send(&Request::TestHotkey)?;
        let (mutex, answer) = &*self.shared;
        let pressed = {
            let (state, _) = answer
                .wait_timeout_while(lock(mutex), HOTKEY_TEST_TIMEOUT, |s| {
                    s.sender.is_some() && s.hotkey_presses == presses
                })
                .unwrap_or_else(|poison| poison.into_inner());
            state.hotkey_presses != presses
        };
        if !pressed {
            let _ = self.send_if_connected(&Request::CancelHotkeyTest);
        }
        Ok(pressed)
    }
}

/// The loop of the reader thread. It ends when the recorder closes the pipe.
fn read_events(
    mut receiver: ClientReceiver,
    id: u64,
    shared: &(Mutex<LinkState>, Condvar),
    sink: &Mutex<Option<EventSink>>,
) {
    let emit = |event: UiEvent| {
        let sink = lock(sink).clone();
        if let Some(sink) = sink {
            sink(event);
        }
    };
    let (mutex, changed) = shared;
    loop {
        match receiver.recv() {
            Ok(Some(Event::Status(status))) => {
                {
                    let mut state = lock(mutex);
                    state.status = Some(status.clone());
                    state.status_seq += 1;
                }
                changed.notify_all();
                emit(UiEvent::Status {
                    status: Some(status),
                });
            }
            Ok(Some(Event::ClipSaved { path, bytes })) => emit(UiEvent::ClipSaved { path, bytes }),
            Ok(Some(Event::HotkeyPressed)) => {
                lock(mutex).hotkey_presses += 1;
                changed.notify_all();
            }
            Ok(Some(Event::Error { message })) => emit(UiEvent::RecorderError { message }),
            Err(IpcError::InvalidMessage(text)) => {
                tracing::warn!("bad line from the recorder: {text}");
            }
            Err(IpcError::LineTooLong { max }) => {
                tracing::warn!("a line from the recorder is longer than {max} bytes");
            }
            Ok(None) | Err(_) => break,
        }
    }
    let closed = {
        let mut state = lock(mutex);
        let current = state.connection == id;
        if current {
            state.sender = None;
            state.status = None;
            state.status_seq += 1;
        }
        current
    };
    changed.notify_all();
    if closed {
        emit(UiEvent::Status { status: None });
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::Instant;

    use fn8_ipc::Server;
    use fn8_types::events::RecorderState;

    use super::*;
    use crate::types::ClipSort;

    /// A fake Recycle Bin: a folder in the test directory.
    struct FolderRecycler {
        bin: PathBuf,
    }

    impl FolderRecycler {
        fn binned(&self, path: &Path) -> PathBuf {
            self.bin.join(path.file_name().unwrap())
        }
    }

    impl Recycler for FolderRecycler {
        fn recycle(&self, path: &Path) -> io::Result<()> {
            fs::create_dir_all(&self.bin)?;
            fs::rename(path, self.binned(path))
        }

        fn restore(&self, path: &Path) -> io::Result<()> {
            fs::rename(self.binned(path), path)
        }
    }

    struct Fixture {
        dir: tempfile::TempDir,
        paths: RealPaths,
        recycler: Arc<FolderRecycler>,
    }

    impl Fixture {
        /// A clip folder with 4 clip files and their index rows, under `scratch/`.
        fn new() -> Self {
            let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scratch/u2-tests");
            fs::create_dir_all(&scratch).unwrap();
            let dir = tempfile::Builder::new()
                .prefix("real-")
                .tempdir_in(scratch)
                .unwrap();
            let paths = RealPaths {
                config: dir.path().join("appdata").join("config.toml"),
                library_db: dir.path().join("local").join("library.db"),
                default_clip_folder: dir.path().join("clips"),
                pipe: format!("fn8-ui-test-{}-{}", std::process::id(), unique()),
            };
            let library = Library::open(&paths.library_db, &paths.default_clip_folder).unwrap();
            for clip in sample(&paths.default_clip_folder) {
                fs::create_dir_all(clip.path.parent().unwrap()).unwrap();
                fs::write(&clip.path, b"not a real mp4").unwrap();
                library.add(&clip).unwrap();
            }
            let recycler = Arc::new(FolderRecycler {
                bin: dir.path().join("bin"),
            });
            Self {
                dir,
                paths,
                recycler,
            }
        }

        fn backend(&self) -> RealBackend {
            RealBackend::new(self.paths.clone(), self.recycler.clone()).unwrap()
        }
    }

    fn unique() -> u64 {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        NEXT.fetch_add(1, Ordering::Relaxed)
    }

    fn sample(root: &Path) -> Vec<ClipMeta> {
        let clip =
            |game: &str, file: &str, minute: i64, bytes: u64, title: Option<&str>| ClipMeta {
                path: root.join(game).join(file),
                game: game.into(),
                created_unix_ms: 1_796_400_000_000 + minute * 60_000,
                duration_ms: 30_000,
                bytes,
                limit_bytes: Some(20_000_000),
                width: 1600,
                height: 900,
                fps: 60,
                favorite: false,
                title: title.map(str::to_string),
            };
        vec![
            clip(
                "Valorant",
                "Valorant 1.mp4",
                1,
                18_400_000,
                Some("Ace on Ascent"),
            ),
            clip("Valorant", "Valorant 2.mp4", 3, 12_000_000, None),
            clip(
                "Rocket League",
                "Rocket League 1.mp4",
                2,
                21_300_000,
                Some("Ceiling shot"),
            ),
            clip("Elden Ring", "Elden Ring 1.mp4", 4, 47_100_000, None),
        ]
    }

    fn names(clips: &[ClipMeta]) -> Vec<String> {
        clips
            .iter()
            .map(|c| c.path.file_stem().unwrap().to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn list_filters_by_game_searches_and_sorts() {
        let fixture = Fixture::new();
        let backend = fixture.backend();
        let list = |filter: ClipFilter| names(&backend.list_clips(&filter).unwrap());

        assert_eq!(
            list(ClipFilter::default()),
            [
                "Elden Ring 1",
                "Valorant 2",
                "Rocket League 1",
                "Valorant 1"
            ]
        );
        let sorted = |sort| {
            list(ClipFilter {
                sort,
                ..ClipFilter::default()
            })
        };
        assert_eq!(
            sorted(ClipSort::Oldest),
            [
                "Valorant 1",
                "Rocket League 1",
                "Valorant 2",
                "Elden Ring 1"
            ]
        );
        assert_eq!(
            sorted(ClipSort::Largest),
            [
                "Elden Ring 1",
                "Rocket League 1",
                "Valorant 1",
                "Valorant 2"
            ]
        );
        assert_eq!(
            sorted(ClipSort::Smallest),
            [
                "Valorant 2",
                "Valorant 1",
                "Rocket League 1",
                "Elden Ring 1"
            ]
        );
        let game = list(ClipFilter {
            game: Some("valorant".into()),
            ..ClipFilter::default()
        });
        assert_eq!(game, ["Valorant 2", "Valorant 1"]);
        let search = |query: &str| {
            list(ClipFilter {
                query: Some(query.into()),
                ..ClipFilter::default()
            })
        };
        assert_eq!(search("SHOT"), ["Rocket League 1"], "title, any case");
        assert_eq!(search("elden"), ["Elden Ring 1"], "game");
        assert_eq!(search("valorant 2"), ["Valorant 2"], "file name");
        assert!(search("nothing like this").is_empty());
        let both = list(ClipFilter {
            game: Some("Valorant".into()),
            query: Some("ace".into()),
            sort: ClipSort::Smallest,
            favorites_only: false,
        });
        assert_eq!(both, ["Valorant 1"]);
    }

    #[test]
    fn favorite_title_rename_and_storage_persist() {
        let fixture = Fixture::new();
        let backend = fixture.backend();
        let clips = sample(&fixture.paths.default_clip_folder);

        assert!(backend.set_favorite(&clips[1].path, true).unwrap().favorite);
        let titled = backend
            .set_title(&clips[1].path, Some("  Flick  ".into()))
            .unwrap();
        assert_eq!(titled.title.as_deref(), Some("Flick"));
        let renamed = backend.rename_clip(&clips[3].path, "Malenia").unwrap();
        assert_eq!(renamed.path, clips[3].path.with_file_name("Malenia.mp4"));
        assert!(renamed.path.is_file() && !clips[3].path.exists());
        assert!(matches!(
            backend.rename_clip(&renamed.path, "<>"),
            Err(BackendError::InvalidInput(_))
        ));

        let mut config = backend.read_config().unwrap();
        config.storage.cap_bytes = Some(50_000_000_000);
        backend.write_config(&config).unwrap();

        let reopened = fixture.backend();
        let favorites = reopened
            .list_clips(&ClipFilter {
                favorites_only: true,
                ..ClipFilter::default()
            })
            .unwrap();
        assert_eq!(names(&favorites), ["Valorant 2"]);
        assert_eq!(favorites[0].title.as_deref(), Some("Flick"));
        let storage = reopened.storage_usage().unwrap();
        assert_eq!(storage.used_bytes, 98_800_000);
        assert_eq!(storage.clip_count, 4);
        assert_eq!(storage.cap_bytes, Some(50_000_000_000));
        assert_eq!(storage.clip_folder, fixture.paths.default_clip_folder);
    }

    #[test]
    fn delete_goes_to_the_recycler_and_undo_brings_it_back() {
        let fixture = Fixture::new();
        let backend = fixture.backend();
        let path = sample(&fixture.paths.default_clip_folder)[0].path.clone();
        backend.set_favorite(&path, true).unwrap();

        let deleted = backend.delete_clip(&path).unwrap();
        assert!(deleted.can_undo && deleted.clip.favorite);
        assert!(!path.exists(), "the file left the clip folder");
        assert!(
            fixture.recycler.binned(&path).is_file(),
            "the file is in the bin"
        );
        assert_eq!(backend.list_clips(&ClipFilter::default()).unwrap().len(), 3);

        let restored = backend.undo_delete(&path).unwrap();
        assert!(path.is_file() && restored.favorite);
        let again = backend.list_clips(&ClipFilter::default()).unwrap();
        assert!(again.iter().any(|c| c.path == path && c.favorite));
        assert!(matches!(
            backend.undo_delete(&path),
            Err(BackendError::NotFound(_))
        ));
        assert!(matches!(
            backend.delete_clip(&fixture.dir.path().join("unknown.mp4")),
            Err(BackendError::NotFound(_))
        ));
    }

    #[test]
    fn config_write_keeps_comments_and_unknown_keys() {
        let fixture = Fixture::new();
        fs::create_dir_all(fixture.paths.config.parent().unwrap()).unwrap();
        fs::write(
            &fixture.paths.config,
            "# my fn8 settings\n[clip]\nseconds = 45 # long\n[future]\nanswer = 42\n",
        )
        .unwrap();
        let backend = fixture.backend();
        assert!(!backend.is_first_run().unwrap());

        let mut config = backend.read_config().unwrap();
        assert_eq!(config.clip.seconds, 45);
        config.confirm.volume = 15;
        backend.write_config(&config).unwrap();

        let text = fs::read_to_string(&fixture.paths.config).unwrap();
        for kept in [
            "# my fn8 settings",
            "seconds = 45 # long",
            "[future]\nanswer = 42",
        ] {
            assert!(text.contains(kept), "lost {kept:?} in:\n{text}");
        }
        assert_eq!(backend.read_config().unwrap(), config);
    }

    #[test]
    fn a_new_clip_folder_moves_the_library() {
        let fixture = Fixture::new();
        let backend = fixture.backend();
        assert_eq!(backend.list_clips(&ClipFilter::default()).unwrap().len(), 4);
        let other = fixture.dir.path().join("other clips");
        fs::create_dir_all(&other).unwrap();
        let mut config = backend.read_config().unwrap();
        config.storage.folder = Some(other.clone());
        backend.write_config(&config).unwrap();
        assert_eq!(backend.storage_usage().unwrap().clip_folder, other);
    }

    #[test]
    fn first_run_until_the_config_exists() {
        let fixture = Fixture::new();
        let backend = fixture.backend();
        assert!(backend.is_first_run().unwrap());
        backend.complete_first_run(50_000_000).unwrap();
        assert!(!backend.is_first_run().unwrap());
        assert_eq!(backend.read_config().unwrap().clip.limit_bytes, 50_000_000);
    }

    #[test]
    fn an_absent_recorder_is_not_running_and_not_an_error() {
        let fixture = Fixture::new();
        let backend = fixture.backend();
        let start = Instant::now();
        assert_eq!(backend.status().unwrap(), None);
        assert!(
            start.elapsed() < Duration::from_secs(2),
            "{:?}",
            start.elapsed()
        );
        assert!(matches!(
            backend.set_buffer(true),
            Err(BackendError::RecorderNotRunning)
        ));
        assert!(matches!(
            backend.save_now(),
            Err(BackendError::RecorderNotRunning)
        ));
        assert!(matches!(
            backend.test_hotkey(),
            Err(BackendError::RecorderNotRunning)
        ));
    }

    #[test]
    fn status_and_buffer_go_over_the_pipe() {
        let fixture = Fixture::new();
        let server = Server::bind_to(&fixture.paths.pipe).unwrap();
        let recorder = std::thread::spawn(move || {
            let mut conn = server.accept().unwrap();
            let events = conn.sender();
            let mut status = Status {
                state: RecorderState::Off,
                game: None,
                clip_seconds: 30,
                limit_bytes: 20_000_000,
                encoder: "h264_nvenc".into(),
                error: None,
            };
            while let Some(request) = conn.recv().unwrap() {
                match request {
                    Request::GetStatus => events.send(&Event::Status(status.clone())).unwrap(),
                    Request::SetBuffer { on } => {
                        status.state = if on {
                            RecorderState::Buffering
                        } else {
                            RecorderState::Off
                        };
                        events.send(&Event::Status(status.clone())).unwrap();
                    }
                    Request::TestHotkey => {
                        events.send(&Event::HotkeyPressed).unwrap();
                        // Closing the pipe ends the reader thread of the backend.
                        break;
                    }
                    _ => {}
                }
            }
        });

        let backend = fixture.backend();
        let events = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&events);
        backend.subscribe(Arc::new(move |event| seen.lock().unwrap().push(event)));

        let status = backend.status().unwrap().expect("the recorder runs");
        assert_eq!(status.state, RecorderState::Off);
        let status = backend.set_buffer(true).unwrap();
        assert_eq!(status.state, RecorderState::Buffering);
        assert!(backend.test_hotkey().unwrap().pressed);
        assert!(events.lock().unwrap().iter().any(|e| matches!(
            e,
            UiEvent::Status {
                status: Some(Status {
                    state: RecorderState::Buffering,
                    ..
                })
            }
        )));
        drop(backend);
        recorder.join().unwrap();
    }

    #[test]
    fn export_is_a_typed_error_until_wp_x1() {
        let fixture = Fixture::new();
        let backend = fixture.backend();
        let path = sample(&fixture.paths.default_clip_folder)[0].path.clone();
        let request = ExportRequest {
            clip_path: path,
            start_ms: 0,
            end_ms: 10_000,
            target: crate::types::ExportTarget::Fit20Mb,
            copy_to_clipboard: true,
            keyframe_copy: false,
        };
        assert!(matches!(
            backend.export_clip(&request),
            Err(BackendError::ExportUnavailable)
        ));
    }
}
