//! The backend of the release app: the clip library, the config file, the
//! clipboard, the Recycle Bin and the pipe to the recorder.
//!
//! The recorder (`fn8.exe`) can be absent. Then [`Backend::status`] gives
//! `None` ("not running") and the calls that need the recorder give
//! [`BackendError::RecorderNotRunning`]. An installed app starts `fn8.exe` again once when
//! the running recorder has another version than the app (WP-R3); else the UI never starts
//! `fn8.exe` by itself.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use fn8_export::{ExportJob, ExportMode, ExportSettings};
use fn8_ipc::{Client, ClientReceiver, ClientSender, IpcError};
use fn8_library::{ClipRecord, Library, LibraryError, Render, staged_edited_path};
use fn8_subtitles::{
    ClipVoices, Engine, Exclusion, JobProgress, ModelManager, ModelState, ModelStore, VOICES_FILE,
    VoiceCandidate, VoiceEngine, VoiceSplitter, VoiceStore,
};
use fn8_types::clip::ClipMeta;
use fn8_types::config::Config;
use fn8_types::edit::{ClipEdits, SubtitleLine, Transcript, VoiceSplit};
use fn8_types::ipc::{Event, Request, Status};
use fn8_types::time::Ticks;
use fn8_types::tracks::{TrackId, tracks_path};

use crate::backend::{Backend, EventSink, Recycler};
use crate::config_store::{read_config_file, write_config_file};
use crate::error::BackendError;
use crate::export_queue::{ExportTask, SubtitlesTask};
use crate::highlights::{
    ClipHighlight, ClipHolds, HighlightGame, HighlightsUsage, detector_games, expires_room,
};
use crate::thumbs::{THUMB_FOLDER, Thumbs, real_maker};
use crate::types::{
    ClipFilter, DeletedClip, ExportOutput, ExportRequest, ExportTarget, GpuInfo, HotkeyTestResult,
    InputDevice, LibraryClip, StorageUsage, TestKey, TrackAudio, UiEvent,
};

/// The most waveform columns that [`Backend::track_levels`] gives: one for each 3 px of a lane
/// on a screen of about 12,000 px.
const MAX_LEVEL_COLUMNS: usize = 4096;

/// The waveforms that this session computed: (clip, track, columns).
type LevelCache = HashMap<(PathBuf, TrackId, usize), Vec<(f32, f32)>>;
/// The mixed-audio waveforms that this session computed: (clip, columns).
type MixLevelCache = HashMap<(PathBuf, usize), Vec<(f32, f32)>>;

/// File metadata snapshot used to detect external edits to `config.toml`.
#[derive(Clone, Debug, PartialEq, Eq)]
struct FileStamp {
    exists: bool,
    len: u64,
    modified: Option<SystemTime>,
}

/// Cached parsed config paired with the file stamp it was read from.
struct ConfigCache {
    stamp: FileStamp,
    config: Config,
}

fn file_stamp(path: &Path) -> Option<FileStamp> {
    match std::fs::metadata(path) {
        Ok(meta) => Some(FileStamp {
            exists: true,
            len: meta.len(),
            modified: meta.modified().ok(),
        }),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Some(FileStamp {
            exists: false,
            len: 0,
            modified: None,
        }),
        Err(_) => None,
    }
}

/// Busy timeout for the read-only storage count connection (matches `fn8_library`).
const STORAGE_BUSY_TIMEOUT: Duration = Duration::from_millis(2_000);

/// How long a connect attempt waits for the pipe of the recorder.
const CONNECT_TIMEOUT: Duration = Duration::from_millis(150);
/// How long a request waits for the status answer of the recorder.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(1);
/// The recorder ends a hotkey test after 10 s. The UI waits a little longer.
const HOTKEY_TEST_TIMEOUT: Duration = Duration::from_millis(10_500);
/// The longest wait for a recorder of another version to stop after `Quit` (it finishes a
/// running save first: at most 15 s).
const RECORDER_QUIT_WAIT: Duration = Duration::from_secs(20);

/// The app started a recorder of another version again (once for each start of the app).
static RECORDER_RESTARTED: AtomicBool = AtomicBool::new(false);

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

/// [`Backend`] with the real data of the user.
pub struct RealBackend {
    paths: RealPaths,
    library: Mutex<Arc<Library>>,
    /// Dedicated read-only SQLite connection for 1-query [`Backend::storage_usage`] counts.
    storage_conn: Mutex<rusqlite::Connection>,
    /// Cached parsed `config.toml` checked against file time and size.
    config_cache: Mutex<Option<ConfigCache>>,
    #[cfg(test)]
    config_reads: std::sync::atomic::AtomicUsize,
    recycler: Arc<dyn Recycler>,
    /// The clips that this session deleted, with their edits and edited versions, for Undo.
    deleted: Mutex<HashMap<PathBuf, ClipRecord>>,
    recorder: RecorderLink,
    levels: Mutex<LevelCache>,
    mix_levels_cache: Mutex<MixLevelCache>,
    /// The transcripts of the clips that this session deleted, for Undo.
    deleted_transcripts: Mutex<HashMap<PathBuf, Transcript>>,
    /// The speech model in `models` next to the library (`%LOCALAPPDATA%\fn8\models`).
    models: Arc<ModelManager>,
    /// The loaded speech model while subtitles jobs run (about 0.9 GB of RAM).
    engine: Mutex<Option<Arc<Engine>>>,
    /// The voice model in the same folder (WP-SB4).
    voice_models: Arc<ModelManager>,
    /// The loaded voice model while subtitles jobs run.
    voice_engine: Mutex<Option<Arc<VoiceEngine>>>,
    /// The voices that fn8 remembers: `voices.json` next to the library database.
    voices: VoiceStore,
    /// The clip files that the editor and the jobs read now: "In use" (WP-AC8).
    holds: ClipHolds,
    /// Puts files on the clipboard: [`crate::clipboard::copy_files`]. The tests of this
    /// module put a function here that leaves the clipboard of the PC alone.
    copy_files: fn(&[PathBuf]) -> Result<(), BackendError>,
    /// The cached pictures of the clip cards and their worker thread (WP-U14).
    thumbs: Thumbs,
}

impl RealBackend {
    /// Open the library for the clip folder of the config at `paths.config`.
    /// The folder scan runs asynchronously via [`Backend::scan_library_in_background`].
    pub fn new(paths: RealPaths, recycler: Arc<dyn Recycler>) -> Result<Self, BackendError> {
        let config = read_config_file(&paths.config)?;
        let initial_cache = file_stamp(&paths.config).map(|stamp| ConfigCache {
            stamp,
            config: config.clone(),
        });
        let folder = clip_folder(&config, &paths);
        let library = Library::open(&paths.library_db, &folder)?;
        let storage_conn = rusqlite::Connection::open_with_flags(
            &paths.library_db,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .map_err(|err| BackendError::Library(LibraryError::Db(err)))?;
        storage_conn
            .busy_timeout(STORAGE_BUSY_TIMEOUT)
            .map_err(|err| BackendError::Library(LibraryError::Db(err)))?;
        let recorder = RecorderLink::new(paths.pipe.clone());
        let data_dir = paths
            .library_db
            .parent()
            .unwrap_or(Path::new("."))
            .to_path_buf();
        let models_dir = data_dir.join("models");
        let thumbs = Thumbs::start(
            data_dir.join(THUMB_FOLDER),
            Arc::clone(&recorder.sink),
            real_maker(),
        );
        Ok(Self {
            paths,
            library: Mutex::new(Arc::new(library)),
            storage_conn: Mutex::new(storage_conn),
            config_cache: Mutex::new(initial_cache),
            #[cfg(test)]
            config_reads: std::sync::atomic::AtomicUsize::new(1),
            recycler,
            deleted: Mutex::new(HashMap::new()),
            recorder,
            levels: Mutex::new(HashMap::new()),
            mix_levels_cache: Mutex::new(HashMap::new()),
            deleted_transcripts: Mutex::new(HashMap::new()),
            models: Arc::new(ModelManager::new(ModelStore::new(models_dir.clone()))),
            engine: Mutex::new(None),
            voice_models: Arc::new(ModelManager::new(ModelStore::voice(models_dir))),
            voice_engine: Mutex::new(None),
            voices: VoiceStore::open(data_dir.join(VOICES_FILE)),
            holds: ClipHolds::default(),
            copy_files: crate::clipboard::copy_files,
            thumbs,
        })
    }

    /// The backend of the current Windows user, with the Recycle Bin.
    pub fn open_default() -> Result<Self, BackendError> {
        Self::new(RealPaths::from_env()?, Arc::new(RecycleBin))
    }

    /// Run a folder scan now and emit [`UiEvent::LibraryChanged`] if clips were added or removed.
    /// Returns true when the scan added or removed at least one clip.
    pub fn scan_library(&self) -> Result<bool, BackendError> {
        let library = self.library()?;
        scan_library_inner(&library, &self.recorder.sink)
    }

    /// The library handle, without triggering a synchronous folder scan.
    fn library(&self) -> Result<Arc<Library>, BackendError> {
        Ok(Arc::clone(&lock(&self.library)))
    }

    fn clip(&self, library: &Library, path: &Path) -> Result<ClipMeta, BackendError> {
        library
            .get(path)?
            .ok_or_else(|| BackendError::NotFound(path.display().to_string()))
    }

    fn record(&self, library: &Library, path: &Path) -> Result<ClipRecord, BackendError> {
        library
            .record(path)?
            .ok_or_else(|| BackendError::NotFound(path.display().to_string()))
    }

    /// The card of the clip at `path`, with its highlight data.
    fn card(&self, library: &Library, path: &Path) -> Result<LibraryClip, BackendError> {
        let card = LibraryClip::from_record(&self.record(library, path)?);
        Ok(card.with_highlight(highlight_of(library.highlights(path)?)))
    }

    /// Touch each clip of `paths` before the app reads its file (spec 20.3, rule 7): a clip
    /// that the recorder deleted at the same moment gives `NotFound`.
    fn touch_all(&self, library: &Library, paths: &[PathBuf]) -> Result<(), BackendError> {
        paths
            .iter()
            .try_for_each(|path| library.touch(path).map_err(not_found))
    }

    /// The current version file of each clip of `paths` (copy, drag-out).
    fn current_files(&self, paths: &[PathBuf]) -> Result<Vec<PathBuf>, BackendError> {
        if paths.is_empty() {
            return Err(BackendError::InvalidInput("no clip given".into()));
        }
        let library = self.library()?;
        paths
            .iter()
            .map(|path| Ok(self.card(&library, path)?.current_file().to_path_buf()))
            .collect()
    }

    /// The tracks file of the clip at `path` when the clip has the track `track`.
    fn tracks_file(&self, path: &Path, track: TrackId) -> Result<PathBuf, BackendError> {
        let library = self.library()?;
        let clip = self.clip(&library, path)?;
        if !clip.tracks.iter().any(|t| t.id == track) {
            return Err(BackendError::NotFound(format!(
                "{} has no {} track",
                path.display(),
                track.title()
            )));
        }
        Ok(tracks_path(path))
    }

    /// The library and the source clip of an export request: the clip is in the library, the
    /// edits fit its length, and a keyframe copy has only cuts.
    fn export_source(
        &self,
        request: &ExportRequest,
    ) -> Result<(Arc<Library>, ClipMeta), BackendError> {
        let library = self.library()?;
        let source = self.clip(&library, &request.clip_path)?;
        request
            .edits
            .validate(source.duration_ms)
            .map_err(|err| BackendError::InvalidInput(err.to_string()))?;
        if request.keyframe_copy && !request.edits.is_cuts_only() {
            return Err(BackendError::CopyNeedsReencode);
        }
        Ok((library, source))
    }
}

/// Reconcile `library` with MP4 files on disk and emit [`UiEvent::LibraryChanged`] only when
/// clips were added or removed.
fn scan_library_inner(
    library: &Library,
    sink: &Mutex<Option<EventSink>>,
) -> Result<bool, BackendError> {
    let report = library.scan()?;
    for failure in &report.failed {
        tracing::warn!(
            "library scan skipped {}: {}",
            failure.path.display(),
            failure.reason
        );
    }
    let changed = !report.added.is_empty() || !report.removed.is_empty();
    if changed && let Some(sink) = lock(sink).clone() {
        sink(UiEvent::LibraryChanged);
    }
    Ok(changed)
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

/// `<stem> (<what>).mp4` next to the source: `trim` for a keyframe copy, `original`, the
/// limit (`20 MB`), the bitrate (`20 Mbps`) or the quality (`quality 80`). A number follows
/// when the name is taken.
fn export_path(source: &Path, request: &ExportRequest) -> PathBuf {
    let what = match (request.keyframe_copy, request.target) {
        (true, _) => "trim".to_string(),
        (false, ExportTarget::Bitrate { video_bitrate, .. }) => {
            format!("{} Mbps", format_number(f64::from(video_bitrate) / 1e6))
        }
        (false, ExportTarget::Quality { quality, .. }) => format!("quality {quality}"),
        (false, target) => match target.limit_bytes() {
            None => "original".to_string(),
            Some(limit) => format!("{} MB", format_number(limit as f64 / 1e6)),
        },
    };
    let stem = source
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("clip");
    let folder = source.parent().unwrap_or(Path::new("."));
    let taken = |path: &Path| {
        let mut part = path.as_os_str().to_os_string();
        part.push(".part");
        path.exists() || Path::new(&part).exists()
    };
    let mut path = folder.join(format!("{stem} ({what}).mp4"));
    let mut number = 2;
    while taken(&path) {
        path = folder.join(format!("{stem} ({what} {number}).mp4"));
        number += 1;
    }
    path
}

/// `20` for a whole number, else one decimal: `12.5`.
fn format_number(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{value:.0}")
    } else {
        format!("{value:.1}")
    }
}

fn now_unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// `fn8_library` takes its own recycler trait. This passes the calls on.
struct LibraryRecycler<'a>(&'a dyn Recycler);

impl fn8_library::Recycler for LibraryRecycler<'_> {
    fn recycle(&self, path: &Path) -> io::Result<()> {
        self.0.recycle(path)
    }
}

/// The highlight data of a card: only for a clip of the list, a kept clip, or a clip with a
/// label or marks (an F8 clip with no label has the default values).
fn highlight_of(data: Option<fn8_library::ClipHighlights>) -> Option<ClipHighlight> {
    data.filter(|h| h.listed || h.kept || h.label.is_some() || !h.marks.is_empty())
        .map(ClipHighlight::from)
}

/// A clip that is gone gives [`BackendError::NotFound`]: the window then removes its card.
fn not_found(err: LibraryError) -> BackendError {
    match err {
        LibraryError::NotFound(path) => BackendError::NotFound(path.display().to_string()),
        other => other.into(),
    }
}

impl Backend for RealBackend {
    fn status(&self) -> Result<Option<Status>, BackendError> {
        self.recorder.status()
    }

    fn set_buffer(&self, on: bool) -> Result<Status, BackendError> {
        self.recorder.request_status(&Request::SetBuffer { on })
    }

    fn set_buffer_mode(&self, mode: fn8_types::config::BufferMode) -> Result<Status, BackendError> {
        self.recorder
            .request_status(&Request::SetBufferMode { mode })
    }

    fn save_now(&self) -> Result<(), BackendError> {
        self.recorder.send(&Request::SaveNow)
    }

    fn test_hotkey(&self, key: TestKey) -> Result<HotkeyTestResult, BackendError> {
        let chord = crate::backend::key_to_test(&self.read_config()?, key)?;
        let pressed = self.recorder.test_hotkey(key)?;
        Ok(HotkeyTestResult::new(chord, pressed))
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

    fn list_clips(&self, filter: &ClipFilter) -> Result<Vec<LibraryClip>, BackendError> {
        let library = self.library()?;
        let (all, complete): (Vec<LibraryClip>, bool) = match library.records() {
            Ok(records) => (records.iter().map(LibraryClip::from_record).collect(), true),
            // Stored edits that this build cannot read must not hide the library.
            Err(LibraryError::Edits(err)) => {
                tracing::warn!("stored edits do not read, the list shows no versions: {err}");
                let cards = library
                    .list(&fn8_library::ClipFilter::default())?
                    .into_iter()
                    .map(LibraryClip::from)
                    .collect();
                (cards, false)
            }
            Err(err) => return Err(err.into()),
        };
        let mut highlights: HashMap<PathBuf, fn8_library::ClipHighlights> =
            library.all_highlights()?.into_iter().collect();
        let mut all: Vec<LibraryClip> = all
            .into_iter()
            .map(|card| {
                let data = highlights.remove(&card.meta.path);
                card.with_highlight(highlight_of(data))
            })
            .collect();
        // The pictures of the cards; the cards without one queue their clip (WP-U14).
        self.thumbs.attach(&mut all, complete);
        Ok(filter.apply(all))
    }

    fn clip(&self, path: &Path) -> Result<LibraryClip, BackendError> {
        let library = self.library()?;
        self.card(&library, path)
    }

    /// The storage of the list `Clips`: the list `Highlights` has its own cap
    /// ([`Backend::highlights_usage`]). Counts clips and bytes in 1 SQLite query.
    fn storage_usage(&self) -> Result<StorageUsage, BackendError> {
        let config = self.read_config()?;
        let (clip_count, used_bytes): (usize, u64) = {
            let conn = lock(&self.storage_conn);
            let (count, sum): (i64, i64) = conn
                .query_row(
                    "SELECT COUNT(*), COALESCE(SUM(bytes + tracks_bytes + edited_bytes), 0) \
                     FROM clips WHERE listed = 0",
                    [],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .map_err(|err| BackendError::Library(LibraryError::Db(err)))?;
            (
                usize::try_from(count).unwrap_or(0),
                u64::try_from(sum).unwrap_or(0),
            )
        };
        Ok(StorageUsage {
            used_bytes,
            cap_bytes: config.storage.cap_bytes,
            clip_count,
            clip_folder: self.clip_folder(),
        })
    }

    fn clip_folder(&self) -> PathBuf {
        lock(&self.library).clip_root().to_path_buf()
    }

    fn scan_library_in_background(&self) {
        let library = Arc::clone(&lock(&self.library));
        let sink = Arc::clone(&self.recorder.sink);
        let spawned = std::thread::Builder::new()
            .name("fn8-ui-library-scan".into())
            .spawn(move || {
                crate::system::set_below_normal("fn8-ui-library-scan");
                if let Err(err) = scan_library_inner(&library, &sink) {
                    tracing::warn!("background library scan failed: {err}");
                }
            });
        if let Err(err) = spawned {
            tracing::warn!("cannot start the background library scan: {err}");
        }
    }

    fn set_favorite(&self, path: &Path, favorite: bool) -> Result<LibraryClip, BackendError> {
        let library = self.library()?;
        library.set_favorite(path, favorite)?;
        self.card(&library, path)
    }

    fn set_title(&self, path: &Path, title: Option<String>) -> Result<LibraryClip, BackendError> {
        let title = title
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty());
        let library = self.library()?;
        library.set_title(path, title.as_deref())?;
        self.card(&library, path)
    }

    fn rename_clip(&self, path: &Path, new_stem: &str) -> Result<LibraryClip, BackendError> {
        let library = self.library()?;
        // The rename touches the clip in the index (spec 20.3, rule 7); the editor may hold it.
        let suspended = self.holds.suspend(path);
        let renamed = library.rename_file(path, new_stem);
        self.holds
            .resume(renamed.as_deref().unwrap_or(path), suspended);
        let new_path = renamed.map_err(|err| match err {
            LibraryError::InvalidName(text) => BackendError::InvalidInput(text),
            other => not_found(other),
        })?;
        self.card(&library, &new_path)
    }

    fn delete_clip(&self, path: &Path) -> Result<DeletedClip, BackendError> {
        let library = self.library()?;
        let record = match library.record(path) {
            Ok(Some(record)) => record,
            Ok(None) => return Err(BackendError::NotFound(path.display().to_string())),
            Err(LibraryError::Edits(err)) => {
                tracing::warn!("the edits of {} do not read: {err}", path.display());
                ClipRecord {
                    meta: self.clip(&library, path)?,
                    edits: None,
                    edited: None,
                    export_target: None,
                }
            }
            Err(err) => return Err(err.into()),
        };
        // The transcript stays with the clip through Undo (it is not in the record).
        let transcript = library.transcript(path).ok().flatten();
        let suspended = self.holds.suspend(path);
        let removed = library.remove(path, &LibraryRecycler(self.recycler.as_ref()));
        // A clip that did not go keeps its hold; a clip in the Recycle Bin has no file here.
        self.holds.resume(path, suspended);
        removed.map_err(|err| match err {
            LibraryError::Io(io) => BackendError::Recycle(io.to_string()),
            other => other.into(),
        })?;
        let clip = LibraryClip::from_record(&record);
        lock(&self.deleted).insert(path.to_path_buf(), record);
        if let Some(transcript) = transcript {
            lock(&self.deleted_transcripts).insert(path.to_path_buf(), transcript);
        }
        Ok(DeletedClip {
            clip,
            can_undo: true,
        })
    }

    fn undo_delete(&self, path: &Path) -> Result<LibraryClip, BackendError> {
        let record = lock(&self.deleted)
            .remove(path)
            .ok_or_else(|| BackendError::NotFound(path.display().to_string()))?;
        if let Err(err) = self.recycler.restore(path) {
            lock(&self.deleted).insert(path.to_path_buf(), record);
            return Err(BackendError::Recycle(err.to_string()));
        }
        // The tracks file went to the bin with its clip. Without it, the clip keeps its mix.
        if !record.meta.tracks.is_empty()
            && let Err(err) = self.recycler.restore(&tracks_path(path))
        {
            tracing::warn!(
                "the tracks file of {} did not come back: {err}",
                path.display()
            );
        }
        // The edited version went to the bin too. Without it, the clip shows its original.
        let edited = record.edited.as_ref().filter(|version| {
            self.recycler
                .restore(&version.path)
                .inspect_err(|err| {
                    tracing::warn!(
                        "the edited version of {} did not come back: {err}",
                        path.display()
                    );
                })
                .is_ok()
        });
        let library = self.library()?;
        library.add(&record.meta)?;
        library.set_edits(path, record.edits.as_ref())?;
        library.set_edited(path, edited.map(|version| &version.render))?;
        library.set_export_target(path, record.export_target.as_deref())?;
        if let Some(transcript) = lock(&self.deleted_transcripts).remove(path) {
            library.set_transcript(path, Some(&transcript))?;
        }
        self.card(&library, path)
    }

    /// Touches each clip first (spec 20.3, rule 7), so a replace cannot delete it.
    fn copy_to_clipboard(&self, paths: &[PathBuf]) -> Result<(), BackendError> {
        let library = self.library()?;
        self.touch_all(&library, paths)?;
        (self.copy_files)(&self.current_files(paths)?)
    }

    /// A drag-out copies the files too: it touches each clip first.
    fn start_drag(&self, paths: &[PathBuf]) -> Result<Vec<PathBuf>, BackendError> {
        let library = self.library()?;
        self.touch_all(&library, paths)?;
        self.current_files(paths)
    }

    fn open_folder(&self, path: &Path) -> Result<(), BackendError> {
        crate::system::show_in_explorer(path)
    }

    fn highlights_usage(&self) -> Result<HighlightsUsage, BackendError> {
        let config = self.read_config()?;
        let library = self.library()?;
        let listed: Vec<PathBuf> = library
            .all_highlights()?
            .into_iter()
            .filter(|(_, data)| data.listed)
            .map(|(path, _)| path)
            .collect();
        // `all_highlights` is newest first: the first clip of the list is the newest.
        let newest_bytes = match listed.first() {
            Some(path) => library.get(path)?.map_or(0, |meta| meta.bytes),
            None => 0,
        };
        let cap_bytes = config.highlights.cap();
        // The clips over the cap now: the next save moves them to the Recycle Bin.
        let over = library.expiring_highlights(cap_bytes, 0)?;
        let mut over_bytes = 0;
        for path in &over {
            over_bytes += library.get(path)?.map_or(0, |meta| meta.bytes);
        }
        Ok(HighlightsUsage {
            used_bytes: library.highlights_bytes()?,
            cap_bytes,
            clip_count: listed.len(),
            expiring: library
                .expiring_highlights(cap_bytes, expires_room(&config, newest_bytes))?,
            over_count: over.len(),
            over_bytes,
            folder: library.highlights_folder(),
        })
    }

    fn keep_clip(&self, path: &Path) -> Result<LibraryClip, BackendError> {
        let library = self.library()?;
        let suspended = self.holds.suspend(path);
        let kept = library.keep(path);
        self.holds
            .resume(kept.as_deref().unwrap_or(path), suspended);
        let new_path = kept.map_err(not_found)?;
        self.card(&library, &new_path)
    }

    fn unkeep_clip(&self, path: &Path) -> Result<LibraryClip, BackendError> {
        let library = self.library()?;
        let suspended = self.holds.suspend(path);
        let back = library.unkeep(path);
        self.holds
            .resume(back.as_deref().unwrap_or(path), suspended);
        let new_path = back.map_err(not_found)?;
        self.card(&library, &new_path)
    }

    fn touch_clip(&self, path: &Path) -> Result<(), BackendError> {
        self.library()?.touch(path).map_err(not_found)
    }

    fn hold_clip(&self, path: &Path) -> Result<(), BackendError> {
        self.touch_clip(path)?;
        self.holds.hold(path).map_err(|err| match err.kind() {
            io::ErrorKind::NotFound => BackendError::NotFound(path.display().to_string()),
            _ => BackendError::Io(err),
        })
    }

    fn release_clip(&self, path: &Path) {
        self.holds.release(path);
    }

    fn highlight_games(&self) -> Vec<HighlightGame> {
        detector_games()
    }

    fn read_config(&self) -> Result<Config, BackendError> {
        let stamp = file_stamp(&self.paths.config);
        if let Some(ref stamp) = stamp {
            let cache = lock(&self.config_cache);
            if let Some(cached) = cache.as_ref()
                && cached.stamp == *stamp
            {
                return Ok(cached.config.clone());
            }
        }
        let config = read_config_file(&self.paths.config)?;
        #[cfg(test)]
        self.config_reads.fetch_add(1, Ordering::Relaxed);
        if let Some(stamp) = file_stamp(&self.paths.config) {
            *lock(&self.config_cache) = Some(ConfigCache {
                stamp,
                config: config.clone(),
            });
        }
        Ok(config)
    }

    fn write_config(&self, config: &Config) -> Result<Config, BackendError> {
        write_config_file(&self.paths.config, config)?;
        if let Some(stamp) = file_stamp(&self.paths.config) {
            *lock(&self.config_cache) = Some(ConfigCache {
                stamp,
                config: config.clone(),
            });
        } else {
            *lock(&self.config_cache) = None;
        }
        let folder = clip_folder(config, &self.paths);
        let moved = {
            let mut state = lock(&self.library);
            if state.clip_root() != folder {
                *state = Arc::new(Library::open(&self.paths.library_db, &folder)?);
                true
            } else {
                false
            }
        };
        if moved {
            self.scan_library_in_background();
        }
        match self.recorder.send_if_connected(&Request::ReloadConfig) {
            Ok(()) | Err(BackendError::RecorderNotRunning) => {}
            Err(err) => tracing::warn!("the recorder did not get ReloadConfig: {err}"),
        }
        Ok(config.clone())
    }

    fn check_export(&self, request: &ExportRequest) -> Result<(), BackendError> {
        self.export_source(request).map(|_| ())
    }

    fn run_export(
        &self,
        task: &ExportTask,
        progress: &dyn Fn(f32),
        cancel: &AtomicBool,
    ) -> Result<LibraryClip, BackendError> {
        let request = &task.request;
        // The clip can be gone since the add: check again.
        let (library, source) = self.export_source(request)?;
        // "In use" (spec 20.5, the cap, rule 9): touched and held while the job reads it.
        library.touch(&source.path).map_err(not_found)?;
        let _held = self.holds.guard(&source.path)?;
        let (target, settings) = request
            .target
            .to_export(&ExportSettings::from(&task.settings.clip_encode()));
        let job = ExportJob {
            source: source.path.clone(),
            out: match request.output {
                // The render replaces the edited version only when it is complete.
                ExportOutput::Save => staged_edited_path(&source.path),
                ExportOutput::SaveAsNew => export_path(&source.path, request),
            },
            edits: request.edits.clone(),
            target,
            mode: if request.keyframe_copy {
                ExportMode::KeyframeCopy
            } else {
                ExportMode::Reencode
            },
            // The profile and the encode settings of the config when the job joined the queue,
            // with the fields of a `Custom` target.
            profile: task.settings.clip.profile,
            settings,
        };
        let result = fn8_export::export(&job, progress, cancel)?;
        let limit_bytes = request.target.clip_limit(source.limit_bytes);
        let target = serde_json::to_string(&request.target)
            .map_err(|err| BackendError::Export(err.to_string()))?;
        let made = match request.output {
            ExportOutput::Save => {
                let render = Render {
                    duration_ms: result.duration_ms,
                    width: result.width,
                    height: result.height,
                    fps: result.fps,
                    limit_bytes,
                    edits: request.edits.clone(),
                    target: Some(target.clone()),
                };
                library.save_edited(
                    &source.path,
                    &result.path,
                    &render,
                    &LibraryRecycler(self.recycler.as_ref()),
                )?;
                source.path.clone()
            }
            ExportOutput::SaveAsNew => {
                let clip = ClipMeta {
                    path: result.path,
                    game: source.game.clone(),
                    created_unix_ms: now_unix_ms(),
                    duration_ms: result.duration_ms,
                    bytes: result.bytes,
                    limit_bytes,
                    width: result.width,
                    height: result.height,
                    fps: result.fps,
                    favorite: false,
                    title: source.title.clone(),
                    // An export has one mixed track and no tracks file (spec section 6.14).
                    tracks: Vec::new(),
                    // The marks of the source count from its start, not from the export.
                    bookmarks: Vec::new(),
                };
                library.add(&clip)?;
                clip.path
            }
        };
        // The last export target; a Save as new never changes the target of the edited version.
        library.set_export_target(&source.path, Some(&target))?;
        self.card(&library, &made)
    }

    fn revert_to_original(&self, path: &Path) -> Result<LibraryClip, BackendError> {
        let library = self.library()?;
        let removed = library
            .remove_edited(path, &LibraryRecycler(self.recycler.as_ref()))
            .map_err(|err| match err {
                LibraryError::Io(io) => BackendError::Recycle(io.to_string()),
                other => other.into(),
            })?;
        // The clipboard follows its clip: its edited version there becomes the original.
        if removed
            && let Err(err) =
                crate::clipboard::swap_on_clipboard(&fn8_library::edited_path(path), path)
        {
            tracing::warn!("cannot look at the clipboard after Original: {err}");
        }
        self.card(&library, path)
    }

    fn swap_clipboard(&self, clip: &Path) -> Result<bool, BackendError> {
        let library = self.library()?;
        let card = self.card(&library, clip)?;
        match &card.edited {
            Some(version) => crate::clipboard::swap_on_clipboard(clip, &version.path),
            None => Ok(false),
        }
    }

    fn smooth_available(&self) -> bool {
        fn8_export::smooth_available()
    }

    fn clip_edits(&self, path: &Path) -> Result<Option<ClipEdits>, BackendError> {
        Ok(self.library()?.edits(path)?)
    }

    fn set_clip_edits(&self, path: &Path, edits: Option<&ClipEdits>) -> Result<(), BackendError> {
        let library = self.library()?;
        let clip = self.clip(&library, path)?;
        if let Some(edits) = edits {
            edits
                .validate(clip.duration_ms)
                .map_err(|err| BackendError::InvalidInput(err.to_string()))?;
        }
        library.set_edits(path, edits)?;
        Ok(())
    }

    fn track_levels(
        &self,
        path: &Path,
        track: TrackId,
        columns: usize,
    ) -> Result<Vec<(f32, f32)>, BackendError> {
        if columns == 0 || columns > MAX_LEVEL_COLUMNS {
            return Err(BackendError::InvalidInput(format!(
                "{columns} waveform columns: use 1 to {MAX_LEVEL_COLUMNS}"
            )));
        }
        let key = (path.to_path_buf(), track, columns);
        if let Some(levels) = lock(&self.levels).get(&key) {
            return Ok(levels.clone());
        }
        let file = self.tracks_file(path, track)?;
        // The total gain of the track: its gain of `Balance` (if any) and the gain of the mix.
        let gain_db = fn8_media::read_tracks(&file)?.gains.total_db(track) as f32;
        let levels: Vec<(f32, f32)> = fn8_media::track_levels(&file, track, columns)?
            .into_iter()
            .map(|(peak, rms)| (peak + gain_db, rms + gain_db))
            .collect();
        lock(&self.levels).insert(key, levels.clone());
        Ok(levels)
    }

    fn mix_levels(&self, path: &Path, columns: usize) -> Result<Vec<(f32, f32)>, BackendError> {
        if columns == 0 || columns > MAX_LEVEL_COLUMNS {
            return Err(BackendError::InvalidInput(format!(
                "{columns} waveform columns: use 1 to {MAX_LEVEL_COLUMNS}"
            )));
        }
        let key = (path.to_path_buf(), columns);
        if let Some(levels) = lock(&self.mix_levels_cache).get(&key) {
            return Ok(levels.clone());
        }
        let library = self.library()?;
        self.clip(&library, path)?;
        let levels = fn8_export::mix_levels(path, columns)?;
        lock(&self.mix_levels_cache).insert(key, levels.clone());
        Ok(levels)
    }

    fn decode_track(&self, path: &Path, track: TrackId) -> Result<TrackAudio, BackendError> {
        let file = self.tracks_file(path, track)?;
        let gain_db = fn8_media::read_tracks(&file)?.gains.total_db(track);
        let decoded = fn8_media::decode_track(&file, track)?;
        Ok(TrackAudio {
            sample_rate: decoded.sample_rate,
            channels: decoded.info.channels,
            start_ms: decoded.start.0 as f64 * 1000.0 / Ticks::PER_SECOND as f64,
            gain_db,
            samples: decoded.samples,
        })
    }

    fn decode_mix(&self, path: &Path) -> Result<TrackAudio, BackendError> {
        let library = self.library()?;
        self.clip(&library, path)?;
        let decoded = fn8_media::decode_mix(path)?;
        Ok(TrackAudio {
            sample_rate: decoded.sample_rate,
            channels: decoded.channels,
            start_ms: decoded.start.0 as f64 * 1000.0 / Ticks::PER_SECOND as f64,
            gain_db: 0.0,
            samples: decoded.samples,
        })
    }

    fn config_path(&self) -> Option<PathBuf> {
        Some(self.paths.config.clone())
    }

    fn list_input_devices(&self) -> Result<Vec<InputDevice>, BackendError> {
        Ok(fn8_audio::list_input_devices()?
            .into_iter()
            .map(InputDevice::from)
            .collect())
    }

    fn list_gpus(&self) -> Result<Vec<GpuInfo>, BackendError> {
        let adapters: Vec<(String, u32)> = fn8_capture::adapters()
            .into_iter()
            .map(|adapter| (adapter.description, adapter.vendor_id))
            .collect();
        let config = self.read_config()?;
        let status = self.status()?;
        Ok(crate::gpus::gpu_list(
            &adapters,
            config.clip_encode().gpu.as_deref(),
            status.as_ref(),
        ))
    }

    fn transcript(&self, path: &Path) -> Result<Option<Transcript>, BackendError> {
        Ok(self.library()?.transcript(path)?)
    }

    fn set_transcript(
        &self,
        path: &Path,
        transcript: Option<&Transcript>,
    ) -> Result<(), BackendError> {
        Ok(self.library()?.set_transcript(path, transcript)?)
    }

    fn mark_auto_subtitles(&self, path: &Path) -> Result<(), BackendError> {
        Ok(self.library()?.set_auto_subtitles(path, true)?)
    }

    fn pending_auto_subtitles(&self) -> Result<Vec<PathBuf>, BackendError> {
        Ok(self.library()?.pending_auto_subtitles()?)
    }

    fn subtitle_model(&self) -> ModelState {
        self.models.state()
    }

    fn download_subtitle_model(&self) -> ModelState {
        self.models.start_download()
    }

    fn cancel_subtitle_model_download(&self) {
        self.models.cancel_download();
    }

    fn remove_subtitle_model(&self) -> Result<ModelState, BackendError> {
        // The loaded model keeps its files open.
        self.release_subtitle_model();
        self.models.remove()?;
        Ok(self.models.state())
    }

    fn undo_remove_subtitle_model(&self) -> Result<ModelState, BackendError> {
        Ok(self.models.undo_remove()?)
    }

    fn run_subtitles(
        &self,
        task: &SubtitlesTask,
        progress: &dyn Fn(JobProgress),
        cancel: &AtomicBool,
    ) -> Result<Transcript, BackendError> {
        let clip = Backend::clip(self, &task.clip_path)?;
        // "In use" (spec 20.5, the cap, rule 9): touched and held while the job reads it.
        self.touch_clip(&clip.meta.path)?;
        let _held = self.holds.guard(&clip.meta.path)?;
        let engine = {
            let mut engine = lock(&self.engine);
            match engine.as_ref() {
                Some(loaded) => Arc::clone(loaded),
                None => {
                    let paths = self.models.paths().ok_or(BackendError::NoModel)?;
                    let loaded = Arc::new(Engine::load(&paths)?);
                    *engine = Some(Arc::clone(&loaded));
                    loaded
                }
            }
        };
        let voices = ClipVoices {
            clip: clip.meta.path.clone(),
            duration_ms: clip.original().duration_ms,
            tracks: clip.meta.tracks.iter().map(|t| t.id).collect(),
        };
        Ok(fn8_subtitles::transcribe_clip(
            &engine, &voices, progress, cancel,
        )?)
    }

    fn voice_model(&self) -> ModelState {
        self.voice_models.state()
    }

    fn download_voice_model(&self) -> ModelState {
        self.voice_models.start_download()
    }

    fn cancel_voice_model_download(&self) {
        self.voice_models.cancel_download();
    }

    fn remove_voice_model(&self) -> Result<ModelState, BackendError> {
        // The loaded model keeps its files open.
        lock(&self.voice_engine).take();
        self.voice_models.remove()?;
        Ok(self.voice_models.state())
    }

    fn undo_remove_voice_model(&self) -> Result<ModelState, BackendError> {
        Ok(self.voice_models.undo_remove()?)
    }

    fn run_split(
        &self,
        task: &SubtitlesTask,
        lines: &mut [SubtitleLine],
        known: &[VoiceCandidate],
        exclusions: &[Exclusion],
        progress: &dyn Fn(JobProgress),
        cancel: &AtomicBool,
    ) -> Result<VoiceSplit, BackendError> {
        let clip = Backend::clip(self, &task.clip_path)?;
        self.touch_clip(&clip.meta.path)?;
        let _held = self.holds.guard(&clip.meta.path)?;
        let engine = {
            let mut engine = lock(&self.voice_engine);
            match engine.as_ref() {
                Some(loaded) => Arc::clone(loaded),
                None => {
                    let paths = self
                        .voice_models
                        .voice_paths()
                        .ok_or(BackendError::NoVoiceModel)?;
                    let loaded = Arc::new(VoiceEngine::load(&paths)?);
                    *engine = Some(Arc::clone(&loaded));
                    loaded
                }
            }
        };
        let voices = ClipVoices {
            clip: clip.meta.path.clone(),
            duration_ms: clip.original().duration_ms,
            tracks: clip.meta.tracks.iter().map(|t| t.id).collect(),
        };
        let splitter = VoiceSplitter {
            engine: &engine,
            voices: known,
            exclusions,
        };
        Ok(fn8_subtitles::split_clip(
            &splitter, &voices, lines, progress, cancel,
        )?)
    }

    fn voices(&self) -> &VoiceStore {
        &self.voices
    }

    fn release_subtitle_model(&self) {
        lock(&self.engine).take();
        lock(&self.voice_engine).take();
    }

    fn shutdown_subtitle_model(&self) {
        self.release_subtitle_model();
        self.models.shutdown();
        self.voice_models.shutdown();
    }

    fn subscribe(&self, sink: EventSink) {
        let model_sink = Arc::clone(&sink);
        self.models.subscribe(Arc::new(move |model| {
            model_sink(UiEvent::SubtitleModel { model });
        }));
        let voice_sink = Arc::clone(&sink);
        self.voice_models.subscribe(Arc::new(move |model| {
            voice_sink(UiEvent::VoiceModel { model });
        }));
        *lock(&self.recorder.sink) = Some(sink);
    }

    fn thumb_folder(&self) -> Option<PathBuf> {
        Some(self.thumbs.folder().to_path_buf())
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
        let pipe = self.pipe.clone();
        std::thread::Builder::new()
            .name("fn8-ui-recorder".into())
            .spawn(move || read_events(receiver, id, &shared, &sink, &pipe))?;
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

    /// Ask the recorder for one press of `key` (for the push-to-talk key: its next key-down).
    /// `true`: it came.
    fn test_hotkey(&self, key: TestKey) -> Result<bool, BackendError> {
        let presses = lock(&self.shared.0).hotkey_presses;
        self.send(&Request::TestHotkey { key })?;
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
    pipe: &str,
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
                check_recorder_version(&status.version, mutex, pipe);
                emit(UiEvent::Status {
                    status: Some(status),
                });
            }
            Ok(Some(Event::ClipSaved { path, bytes })) => emit(UiEvent::ClipSaved { path, bytes }),
            Ok(Some(Event::HighlightSaved {
                path,
                bytes,
                replaced,
                expired,
            })) => emit(UiEvent::HighlightSaved {
                path,
                bytes,
                replaced,
                expired,
            }),
            Ok(Some(Event::HotkeyPressed)) => {
                lock(mutex).hotkey_presses += 1;
                changed.notify_all();
            }
            Ok(Some(Event::Error { message })) => emit(UiEvent::RecorderError { message }),
            Ok(Some(Event::ShowWindow { screen })) => emit(UiEvent::ShowWindow { screen }),
            Ok(Some(Event::Exit)) => emit(UiEvent::Exit),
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

/// True when an app of version `own` must start a recorder of version `recorder` again:
/// another version, or a recorder before `Status.version` (an empty version).
fn recorder_needs_restart(own: &str, recorder: &str) -> bool {
    own != recorder
}

/// The version of an installed app (`version.json` in `<root>\app\`), else `None`: a
/// development build checks no version. Read once.
static APP_VERSION: std::sync::LazyLock<Option<String>> = std::sync::LazyLock::new(|| {
    crate::system::install_root()?;
    crate::system::installed_version().map(|(version, _)| version)
});

/// After an update, the window and the recorder must run the same version (WP-R3, item 8:
/// "not fully restarting all the components"). When the recorder of the pipe `pipe` runs
/// `recorder` and the installed app another version, the app sends `Quit` on the open
/// connection, waits until the old recorder ended, and starts `fn8.exe` from its own folder.
/// Once for each start of the app; each step writes a line to the log of the app.
fn check_recorder_version(recorder: &str, state: &Mutex<LinkState>, pipe: &str) {
    let Some(own) = APP_VERSION.as_deref() else {
        return;
    };
    if !recorder_needs_restart(own, recorder) || RECORDER_RESTARTED.swap(true, Ordering::AcqRel) {
        return;
    }
    tracing::info!(
        "the recorder runs version {recorder:?} and the app {own}: the app starts the recorder again"
    );
    if let Some(sender) = lock(state).sender.as_mut()
        && let Err(err) = sender.send(&Request::Quit)
    {
        tracing::warn!("Quit to the old recorder failed: {err}");
    }
    let pipe = pipe.to_owned();
    let spawned = std::thread::Builder::new()
        .name("fn8-ui-recorder-restart".into())
        .spawn(move || {
            let deadline = Instant::now() + RECORDER_QUIT_WAIT;
            while crate::system::recorder_pipe_exists(&pipe) && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(100));
            }
            if crate::system::recorder_pipe_exists(&pipe) {
                tracing::warn!("the old recorder did not stop: the app starts no new recorder");
                return;
            }
            match crate::system::start_recorder() {
                Ok(()) => tracing::info!("the app started the recorder {own} again"),
                Err(err) => tracing::warn!("cannot start the recorder: {err}"),
            }
        });
    if let Err(err) = spawned {
        tracing::warn!("cannot start the recorder restart: {err}");
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::mpsc;
    use std::time::Instant;

    use fn8_ipc::Server;
    use fn8_types::events::RecorderState;

    use super::*;
    use crate::export_queue::ExportQueue;
    use crate::highlights::ClipList;
    use crate::thumbs::{MakeThumb, thumb_name};
    use crate::types::{ClipSort, ExportState, ExportTarget, QueuedExport};
    use fn8_types::highlight::{HighlightKind, HighlightLabel, HighlightMark};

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
                tracks: Vec::new(),
                bookmarks: Vec::new(),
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

    fn names(clips: &[LibraryClip]) -> Vec<String> {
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
            list: None,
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
    fn the_tracks_file_follows_delete_undo_and_rename() {
        use fn8_types::tracks::{TrackId, TrackInfo};

        let fixture = Fixture::new();
        let folder = &fixture.paths.default_clip_folder;
        let clip = sample(folder)[0].path.clone();
        let tracks_file = tracks_path(&clip);
        fs::write(&tracks_file, b"three tracks").unwrap();
        let tracks = vec![
            TrackInfo::new(TrackId::Game, 2),
            TrackInfo::new(TrackId::Mic, 1),
        ];
        Library::open(&fixture.paths.library_db, folder)
            .unwrap()
            .set_tracks(&clip, &tracks)
            .unwrap();
        let backend = fixture.backend();
        let listed = backend.list_clips(&ClipFilter::default()).unwrap();
        assert_eq!(listed.len(), 4, "the tracks file is not a clip");
        assert_eq!(
            listed.iter().find(|c| c.path == clip).unwrap().tracks,
            tracks
        );
        assert_eq!(backend.storage_usage().unwrap().used_bytes, 98_800_000 + 12);

        backend.delete_clip(&clip).unwrap();
        assert!(!tracks_file.exists());
        assert!(fixture.recycler.binned(&tracks_file).is_file());
        let restored = backend.undo_delete(&clip).unwrap();
        assert_eq!(restored.tracks, tracks);
        assert!(clip.is_file() && tracks_file.is_file());

        let renamed = backend.rename_clip(&clip, "Ace").unwrap();
        assert_eq!(renamed.tracks, tracks);
        assert!(tracks_path(&renamed.path).is_file() && !tracks_file.exists());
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
            backend.test_hotkey(TestKey::Save),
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
                game_path: None,
                watching: false,
                clip_seconds: 30,
                limit_bytes: 20_000_000,
                encoder: "h264_nvenc".into(),
                error: None,
                last_press: None,
                health: fn8_types::ipc::BufferHealth::Idle,
                buffer_restarts: 0,
                buffer_mode: fn8_types::config::BufferMode::Auto,
                version: String::new(),
                highlights: fn8_types::highlight::HighlightsStatus::default(),
                disk: fn8_types::ipc::DiskStatus::default(),
                mic_held: false,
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
                    Request::TestHotkey { .. } => {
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
        assert!(backend.test_hotkey(TestKey::Save).unwrap().pressed);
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

    /// Writes a 2 s tracks file next to `clip` with fn8-media: Game is a 1 kHz tone at half
    /// level in the first second and silent after it, Mic is silent and then a tone at a
    /// quarter level. The file holds `gains`.
    fn write_synthetic_tracks(
        clip: &Path,
        gains: fn8_media::TrackGains,
    ) -> Vec<fn8_types::tracks::TrackInfo> {
        use fn8_types::media::AudioChunk;

        let ring = fn8_media::TrackRing::new(Ticks::from_secs(10));
        for i in 0..200i64 {
            let chunk = |channels: u16, level: f32| {
                let mut samples = Vec::with_capacity(480 * usize::from(channels));
                for frame in 0..480 {
                    let t = (i * 480 + frame) as f32 / 48_000.0;
                    let value = level * (std::f32::consts::TAU * 1_000.0 * t).sin();
                    samples.extend(std::iter::repeat_n(value, usize::from(channels)));
                }
                AudioChunk {
                    time: Ticks::from_millis(i * 10),
                    sample_rate: 48_000,
                    channels,
                    samples,
                }
            };
            let first = i < 100;
            ring.push(TrackId::Game, &chunk(2, if first { 0.5 } else { 0.0 }));
            ring.push(TrackId::Mic, &chunk(1, if first { 0.0 } else { 0.25 }));
        }
        let tracks = ring.clip(Ticks::ZERO, Ticks::from_secs(2));
        fn8_media::write_tracks(&tracks, Ticks::ZERO, gains, &tracks_path(clip))
            .unwrap()
            .expect("both tracks have sound")
            .tracks
    }

    /// The levels and the sound of a track carry the total gain of the track: the gain of the
    /// mix (+2 dB here), and with `Balance` the gain of the track too (WP-A8 test 17). A file
    /// without the key of a track gives the values of before WP-A8.
    #[test]
    fn track_levels_and_sound_come_from_the_tracks_file() {
        let fixture = Fixture::new();
        let folder = &fixture.paths.default_clip_folder;
        let clip = sample(folder)[0].path.clone();
        let mix_only = fn8_media::TrackGains::mix_only(2.0);
        let tracks = write_synthetic_tracks(&clip, mix_only);
        Library::open(&fixture.paths.library_db, folder)
            .unwrap()
            .set_tracks(&clip, &tracks)
            .unwrap();
        let backend = fixture.backend();

        let game = backend.track_levels(&clip, TrackId::Game, 4).unwrap();
        let mic = backend.track_levels(&clip, TrackId::Mic, 4).unwrap();
        // A sine at half level: peak -6.0 dB and RMS -9.0 dB, plus the gain of +2 dB.
        let near = |value: f32, want: f32| (value - want).abs() < 1.0;
        assert!(near(game[0].0, -4.0) && near(game[0].1, -7.0), "{game:?}");
        assert!(game[3].0 < -40.0, "{game:?}");
        assert!(mic[0].0 < -40.0, "{mic:?}");
        assert!(near(mic[3].0, -10.0) && near(mic[3].1, -13.0), "{mic:?}");
        // Computed once: the cache gives the same columns after the file is gone.
        fs::remove_file(tracks_path(&clip)).unwrap();
        assert_eq!(backend.track_levels(&clip, TrackId::Game, 4).unwrap(), game);
        assert!(matches!(
            backend.track_levels(&clip, TrackId::Game, 0),
            Err(BackendError::InvalidInput(_))
        ));
        assert!(matches!(
            backend.track_levels(&clip, TrackId::Discord, 4),
            Err(BackendError::NotFound(_))
        ));

        write_synthetic_tracks(&clip, mix_only);
        let sound = backend.decode_track(&clip, TrackId::Game).unwrap();
        assert_eq!((sound.sample_rate, sound.channels), (48_000, 2));
        assert!((sound.gain_db - 2.0).abs() < 1e-9);
        assert!(sound.start_ms.abs() < 50.0, "{} ms", sound.start_ms);
        let frames = sound.samples.len() / 2;
        assert!(frames.abs_diff(96_000) < 4_800, "{frames} frames");
        let bytes = sound.to_bytes();
        assert_eq!(
            bytes.len(),
            TrackAudio::HEADER_BYTES + sound.samples.len() * 4
        );
        assert_eq!(bytes[..4], 48_000u32.to_le_bytes());

        // A clip saved with `Balance`: Game +6 dB and Mic -3 dB, the mix +2 dB.
        let balanced = mix_only
            .with_track(TrackId::Game, 6.0)
            .with_track(TrackId::Mic, -3.0);
        write_synthetic_tracks(&clip, balanced);
        let backend = fixture.backend();
        let game = backend.track_levels(&clip, TrackId::Game, 4).unwrap();
        let mic = backend.track_levels(&clip, TrackId::Mic, 4).unwrap();
        assert!(near(game[0].0, 2.0) && near(game[0].1, -1.0), "{game:?}");
        assert!(near(mic[3].0, -13.0) && near(mic[3].1, -16.0), "{mic:?}");
        let game = backend.decode_track(&clip, TrackId::Game).unwrap();
        let mic = backend.decode_track(&clip, TrackId::Mic).unwrap();
        assert!((game.gain_db - 8.0).abs() < 1e-9, "{}", game.gain_db);
        assert!((mic.gain_db - (-1.0)).abs() < 1e-9, "{}", mic.gain_db);
    }

    /// WP-GP24: a library clip with no tracks file plays the sound of the clip file itself,
    /// at the rate of its audio stream and with no gain; a path outside the library is not
    /// found.
    #[test]
    fn the_mixed_sound_of_a_clip_with_no_tracks_file_comes_from_the_clip() {
        let fixture = Fixture::new();
        let folder = fixture.paths.default_clip_folder.join("Synthetic");
        fs::create_dir_all(&folder).unwrap();
        let clip = folder.join("Synthetic 2.mp4");
        let status = std::process::Command::new(dev_ffmpeg())
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=s=64x36:r=30:d=2",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:sample_rate=48000:duration=2",
                "-c:v",
                "mpeg4",
                "-c:a",
                "aac",
                "-ac",
                "2",
            ])
            .arg(&clip)
            .status()
            .unwrap();
        assert!(status.success());
        let backend = fixture.backend();
        let card = scanned(&backend, &clip);
        assert!(card.tracks.is_empty());
        let sound = backend.decode_mix(&clip).unwrap();
        assert_eq!((sound.sample_rate, sound.channels), (48_000, 2));
        assert_eq!((sound.start_ms, sound.gain_db), (0.0, 0.0));
        assert!((sound.samples.len() / 2).abs_diff(96_000) <= 1_600);
        assert!(matches!(
            backend.decode_mix(&folder.join("Synthetic 3.mp4")),
            Err(BackendError::NotFound(_))
        ));
    }

    #[test]
    fn edits_round_trip_through_the_backend_and_survive_delete_and_undo() {
        let fixture = Fixture::new();
        let backend = fixture.backend();
        let clip = sample(&fixture.paths.default_clip_folder)[1].path.clone();
        assert_eq!(backend.clip_edits(&clip).unwrap(), None);
        let mut edits = ClipEdits::new(30_000);
        edits.start_ms = 2_000;
        edits.mix_gain_db = -6;
        backend.set_clip_edits(&clip, Some(&edits)).unwrap();
        assert_eq!(
            fixture.backend().clip_edits(&clip).unwrap(),
            Some(edits.clone())
        );

        let mut too_long = edits.clone();
        too_long.end_ms = 30_001;
        assert!(matches!(
            backend.set_clip_edits(&clip, Some(&too_long)),
            Err(BackendError::InvalidInput(_))
        ));

        backend.delete_clip(&clip).unwrap();
        backend.undo_delete(&clip).unwrap();
        assert_eq!(backend.clip_edits(&clip).unwrap(), Some(edits));
        backend.set_clip_edits(&clip, None).unwrap();
        assert_eq!(backend.clip_edits(&clip).unwrap(), None);
    }

    fn export_request(
        path: PathBuf,
        duration_ms: u32,
        end_ms: u32,
        target: ExportTarget,
    ) -> ExportRequest {
        let mut edits = ClipEdits::new(duration_ms);
        edits.end_ms = end_ms;
        ExportRequest {
            clip_path: path,
            edits,
            target,
            copy_to_clipboard: false,
            keyframe_copy: false,
            output: ExportOutput::SaveAsNew,
        }
    }

    /// Export `requests` through an export queue on `backend` and wait up to 50 s until each
    /// job ended. Returns the final jobs and every list that the queue sent.
    fn run_queue(
        backend: &Arc<RealBackend>,
        requests: Vec<ExportRequest>,
    ) -> (Vec<QueuedExport>, Vec<Vec<QueuedExport>>) {
        let queue = ExportQueue::new(Arc::clone(backend) as Arc<dyn Backend>);
        let events = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&events);
        queue.subscribe(Arc::new(move |event| {
            if let UiEvent::Exports { jobs } = event {
                seen.lock().unwrap().push(jobs);
            }
        }));
        for request in requests {
            queue.add(request).unwrap();
        }
        let deadline = Instant::now() + Duration::from_secs(50);
        while !queue.list().iter().all(|j| j.state.is_finished()) {
            assert!(Instant::now() < deadline, "timeout: {:?}", queue.list());
            std::thread::sleep(Duration::from_millis(10));
        }
        let jobs = queue.list();
        queue.shutdown();
        let events = events.lock().unwrap().clone();
        (jobs, events)
    }

    /// The new clip of a finished job.
    fn made(job: &QueuedExport) -> LibraryClip {
        match &job.state {
            ExportState::Done { clip, .. } => LibraryClip::clone(clip),
            other => panic!("job {} ended {other:?}", job.id),
        }
    }

    #[test]
    fn export_of_a_broken_clip_fails_its_job_and_adds_nothing() {
        let fixture = Fixture::new();
        let backend = Arc::new(fixture.backend());
        let path = sample(&fixture.paths.default_clip_folder)[0].path.clone();
        let before = backend.list_clips(&ClipFilter::default()).unwrap();
        let request = export_request(path.clone(), 30_000, 10_000, ExportTarget::Fit20Mb);
        // Two jobs: the failed first job does not stop the second.
        let (jobs, _) = run_queue(&backend, vec![request.clone(), request]);
        assert_eq!(jobs.len(), 2);
        for job in &jobs {
            assert!(
                matches!(&job.state, ExportState::Failed { error } if error.starts_with("export error:")),
                "{job:?}"
            );
        }
        assert_eq!(backend.list_clips(&ClipFilter::default()).unwrap(), before);
        let folder = fs::read_dir(path.parent().unwrap()).unwrap().count();
        assert_eq!(folder, 2, "no output and no .part file next to the source");
    }

    #[test]
    fn export_names_never_replace_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("Valorant 1.mp4");
        let request = export_request(source.clone(), 1_000, 1_000, ExportTarget::Fit20Mb);
        let first = export_path(&source, &request);
        assert_eq!(first, dir.path().join("Valorant 1 (20 MB).mp4"));
        fs::write(&first, b"x").unwrap();
        assert_eq!(
            export_path(&source, &request),
            dir.path().join("Valorant 1 (20 MB 2).mp4")
        );
        let custom = ExportRequest {
            target: ExportTarget::Custom {
                limit_bytes: 12_500_000,
                max_height: None,
                max_fps: None,
            },
            ..request.clone()
        };
        assert_eq!(
            export_path(&source, &custom),
            dir.path().join("Valorant 1 (12.5 MB).mp4")
        );
        let trim = ExportRequest {
            keyframe_copy: true,
            target: ExportTarget::Original,
            ..request
        };
        assert_eq!(
            export_path(&source, &trim),
            dir.path().join("Valorant 1 (trim).mp4")
        );
    }

    /// The dev FFmpeg of `scripts/dev-setup.ps1`, for the test clips and frames.
    fn dev_ffmpeg() -> PathBuf {
        PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap())
            .join(r"fn8-dev\ffmpeg-8.1.3-lgpl-shared-20261130\bin\ffmpeg.exe")
    }

    /// A synthetic 10 s clip of 1600 x 900 at 60 fps with a 440 Hz tone, in the folder of the
    /// game `Synthetic` of the fixture library.
    fn synthetic_clip(fixture: &Fixture) -> PathBuf {
        let folder = fixture.paths.default_clip_folder.join("Synthetic");
        fs::create_dir_all(&folder).unwrap();
        let source = folder.join("Synthetic 1.mp4");
        let status = std::process::Command::new(dev_ffmpeg())
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=s=1600x900:r=60:d=10",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:sample_rate=48000:duration=10",
                "-c:v",
                "h264_nvenc",
                "-g",
                "60",
                "-bf",
                "0",
                "-b:v",
                "20M",
                "-pix_fmt",
                "yuv420p",
                "-c:a",
                "aac",
                "-b:a",
                "128k",
                "-ac",
                "2",
                "-movflags",
                "+faststart",
            ])
            .arg(&source)
            .status()
            .unwrap();
        assert!(status.success());
        source
    }

    /// The library entry of `path`, after the scan.
    fn scanned(backend: &RealBackend, path: &Path) -> LibraryClip {
        backend.scan_library().unwrap();
        backend
            .list_clips(&ClipFilter::default())
            .unwrap()
            .into_iter()
            .find(|c| c.path == path)
            .expect("the scan finds the test clip")
    }

    /// Real exports through the export queue: 2 jobs on one clip give 2 new files next to the
    /// source and 2 new library rows, with their sizes, and the progress reaches the window.
    #[test]
    #[ignore = "GPU: NVDEC and NVENC, and FFmpeg of fn8-dev for the test clip"]
    fn gpu_two_queued_exports_of_one_clip_add_two_clips() {
        let fixture = Fixture::new();
        let source = synthetic_clip(&fixture);
        let folder = source.parent().unwrap().to_path_buf();
        let backend = Arc::new(fixture.backend());
        let original = scanned(&backend, &source);

        let request = export_request(
            source.clone(),
            original.duration_ms,
            original.duration_ms,
            ExportTarget::Fit20Mb,
        );
        let (jobs, events) = run_queue(&backend, vec![request.clone(), request]);
        let made: Vec<LibraryClip> = jobs.iter().map(made).collect();
        assert!(source.exists());
        assert_eq!(
            made.iter().map(|c| c.path.clone()).collect::<Vec<_>>(),
            vec![
                folder.join("Synthetic 1 (20 MB).mp4"),
                folder.join("Synthetic 1 (20 MB 2).mp4")
            ]
        );
        // Without the pictures of the cache: the worker can make one between 2 lists.
        let listed: Vec<LibraryClip> = backend
            .list_clips(&ClipFilter::default())
            .unwrap()
            .into_iter()
            .map(|card| LibraryClip {
                thumb: None,
                ..card
            })
            .collect();
        // The source card is unchanged, with the target of its last export.
        assert!(listed.contains(&LibraryClip {
            last_target: Some(ExportTarget::Fit20Mb),
            thumb: None,
            ..original.clone()
        }));
        for clip in &made {
            assert_eq!(clip.bytes, fs::metadata(&clip.path).unwrap().len());
            assert!(clip.bytes <= 20_000_000);
            assert_eq!(clip.limit_bytes, Some(20_000_000));
            assert_eq!(
                (clip.game.as_str(), clip.duration_ms),
                ("Synthetic", 10_000)
            );
            assert!(listed.contains(&LibraryClip {
                thumb: None,
                ..clip.clone()
            }));
        }
        for job in &jobs {
            // The progress of the job: its running states, without the repeats of the events
            // of other changes (the add of the second job while the first runs).
            let mut progress: Vec<(u32, u32)> = events
                .iter()
                .filter_map(|list| match list.iter().find(|j| j.id == job.id)?.state {
                    ExportState::Running {
                        done_ms, total_ms, ..
                    } => Some((done_ms, total_ms)),
                    _ => None,
                })
                .collect();
            progress.dedup();
            assert!(
                (10..=101).contains(&progress.len()),
                "{} progress events",
                progress.len()
            );
            assert_eq!(progress.last(), Some(&(10_000, 10_000)));
        }
    }

    /// A real `Save` through the export queue (WP-L2): the render becomes the edited version
    /// of the clip (one card, no staged file left); a second Save replaces it and sends the
    /// old file to the recycler; `Original` sends it to the recycler and keeps the edits;
    /// delete and undo take both files.
    #[test]
    #[ignore = "GPU: NVDEC and NVENC, and FFmpeg of fn8-dev for the test clip"]
    fn gpu_save_replaces_the_edited_version_and_original_reverts() {
        let fixture = Fixture::new();
        let source = synthetic_clip(&fixture);
        let backend = Arc::new(fixture.backend());
        let original = scanned(&backend, &source);
        let cards = backend.list_clips(&ClipFilter::default()).unwrap().len();
        let save = |end_ms| ExportRequest {
            output: ExportOutput::Save,
            ..export_request(
                source.clone(),
                original.duration_ms,
                end_ms,
                ExportTarget::Fit20Mb,
            )
        };
        let edited = fn8_library::edited_path(&source);
        let near = |ms: u32, want: u32| ms.abs_diff(want) <= 100;

        let first = save(6_000);
        backend.set_clip_edits(&source, Some(&first.edits)).unwrap();
        let (jobs, _) = run_queue(&backend, vec![first]);
        let card = made(&jobs[0]);
        assert_eq!(card.path, source, "a Save keeps the card of the clip");
        let version = card.edited.clone().expect("an edited version");
        assert_eq!(version.path, edited);
        assert!(version.up_to_date);
        assert_eq!(version.original, crate::types::FileFacts::of(&original));
        let first_bytes = fs::metadata(&edited).unwrap().len();
        assert_eq!(card.bytes, first_bytes);
        assert!(card.bytes <= 20_000_000, "{} B", card.bytes);
        assert!(near(card.duration_ms, 6_000), "{} ms", card.duration_ms);
        assert_eq!(
            backend.list_clips(&ClipFilter::default()).unwrap().len(),
            cards
        );
        assert!(!fn8_library::staged_edited_path(&source).exists());
        assert_eq!(card.last_target, Some(ExportTarget::Fit20Mb));

        // A second Save replaces the edited version; the old file is in the recycler.
        let (jobs, _) = run_queue(&backend, vec![save(4_000)]);
        let card = made(&jobs[0]);
        assert!(near(card.duration_ms, 4_000), "{} ms", card.duration_ms);
        assert!(
            !card.edited.as_ref().unwrap().up_to_date,
            "the stored edits are those of the first Save"
        );
        let binned = fixture.recycler.binned(&edited);
        assert_eq!(fs::metadata(&binned).unwrap().len(), first_bytes);
        assert!(edited.is_file() && source.is_file());

        // Original: the edited version goes to the recycler, the edits stay.
        let reverted = backend.revert_to_original(&source).unwrap();
        assert_eq!(reverted.edited, None);
        assert_eq!(reverted.bytes, original.bytes);
        assert!(!edited.exists());
        assert!(backend.clip_edits(&source).unwrap().is_some());

        // Delete and undo take both files.
        run_queue(&backend, vec![save(5_000)]);
        backend.delete_clip(&source).unwrap();
        assert!(!source.exists() && !edited.exists());
        let back = backend.undo_delete(&source).unwrap();
        assert!(source.is_file() && edited.is_file());
        assert!(near(back.duration_ms, 5_000), "{} ms", back.duration_ms);
    }

    /// The edits of the editor reach the file through the export queue: a 2x part, the 9:16 crop
    /// and a text item give the planned length (within 1 frame), a 506 x 900 picture from the
    /// 1600 x 900 source, and a file under the target. With `FN8_EXPORT_FRAME=<png>`, the
    /// frame at 4.5 s (the text item) goes to that file for a side by side with the editor.
    #[test]
    #[ignore = "GPU: NVDEC and NVENC, and FFmpeg of fn8-dev for the test clip"]
    fn gpu_export_applies_speed_crop_and_text() {
        use fn8_types::edit::{Part, Speed, TextItem, TextSize};

        use crate::types::ExportPredictionRequest;

        let fixture = Fixture::new();
        let source = synthetic_clip(&fixture);
        let backend = Arc::new(fixture.backend());
        let original = scanned(&backend, &source);
        let mut edits = ClipEdits::new(original.duration_ms);
        edits.parts = vec![
            Part {
                start_ms: 0,
                end_ms: 4_000,
                removed: false,
                speed: Speed::Double,
            },
            Part {
                start_ms: 4_000,
                end_ms: original.duration_ms,
                removed: false,
                speed: Speed::Normal,
            },
        ];
        edits.crop_9x16 = Some(0.5);
        // Source 5 to 8 s: export 3 to 6 s, after the 2 s of the 2x part.
        edits.texts.push(TextItem {
            start_ms: 5_000,
            end_ms: 8_000,
            text: "FINALLY".into(),
            x: 0.5,
            y: 0.7,
            size: TextSize::M,
        });
        let target = ExportTarget::Fit20Mb;
        let planned = backend
            .predict_export(&ExportPredictionRequest {
                source_width: original.width,
                source_height: original.height,
                source_fps: original.fps,
                source_bytes: original.bytes,
                source_duration_ms: original.duration_ms,
                edits: edits.clone(),
                target,
                audio_bitrate: 128_000,
                keyframe_copy: false,
            })
            .unwrap();
        assert_eq!(planned.output_ms, 8_000);
        assert_eq!((planned.output.width, planned.output.height), (506, 900));

        let (jobs, _) = run_queue(
            &backend,
            vec![ExportRequest {
                clip_path: source.clone(),
                edits,
                target,
                copy_to_clipboard: false,
                keyframe_copy: false,
                output: ExportOutput::SaveAsNew,
            }],
        );
        let made = made(&jobs[0]);
        let frame_ms = 1000.0 / f64::from(original.fps);
        assert!(
            f64::from(made.duration_ms.abs_diff(planned.output_ms)) <= frame_ms,
            "{} ms against the planned {} ms",
            made.duration_ms,
            planned.output_ms
        );
        assert_eq!((made.width, made.height), (506, 900));
        assert_eq!(made.bytes, fs::metadata(&made.path).unwrap().len());
        assert!(made.bytes <= 20_000_000, "{} B", made.bytes);
        eprintln!(
            "export: {} ms (planned {} ms), {} x {}, {} B (predicted {} B)",
            made.duration_ms,
            planned.output_ms,
            made.width,
            made.height,
            made.bytes,
            planned.predicted_bytes
        );

        if let Some(png) = std::env::var_os("FN8_EXPORT_FRAME") {
            let status = std::process::Command::new(dev_ffmpeg())
                .args([
                    "-hide_banner",
                    "-loglevel",
                    "error",
                    "-y",
                    "-ss",
                    "4.5",
                    "-i",
                ])
                .arg(&made.path)
                .args(["-frames:v", "1"])
                .arg(png)
                .status()
                .unwrap();
            assert!(status.success());
        }
    }

    /// WP-R3 item 8: the app starts the recorder again for another version, and for a
    /// recorder that sends no version (older than the field). The same version stays.
    #[test]
    fn a_recorder_of_another_version_is_started_again() {
        assert!(!recorder_needs_restart("0.1.240", "0.1.240"));
        assert!(recorder_needs_restart("0.1.240", "0.1.238"));
        assert!(recorder_needs_restart("0.1.240", ""));
        // A test binary is no installed app: it never starts a recorder.
        assert_eq!(*APP_VERSION, None);
    }

    /// The recorder side of the list `Highlights` (WP-AC7 is not merged yet): a clip that fn8
    /// saved by itself into `<clip folder>\Highlights`, `bytes` long, through the library of
    /// the recorder process.
    fn save_highlight(
        fixture: &Fixture,
        name: &str,
        minute: i64,
        label: HighlightLabel,
        marks: &[HighlightMark],
    ) -> PathBuf {
        const BYTES: u64 = 1_000;
        let library = recorder_library(fixture);
        let folder = library.highlights_folder();
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join(format!("{name}.mp4"));
        fs::write(&path, vec![0u8; BYTES as usize]).unwrap();
        let meta = ClipMeta {
            path: path.clone(),
            game: "Valorant".into(),
            created_unix_ms: 1_796_500_000_000 + minute * 60_000,
            duration_ms: 30_000,
            bytes: BYTES,
            limit_bytes: Some(20_000_000),
            width: 1600,
            height: 900,
            fps: 60,
            favorite: false,
            title: None,
            tracks: Vec::new(),
            bookmarks: Vec::new(),
        };
        library.add_highlight(&meta, label, marks).unwrap();
        path
    }

    /// The library as the recorder (`fn8.exe`, another process) opens it: the same index.
    fn recorder_library(fixture: &Fixture) -> Library {
        Library::open(
            &fixture.paths.library_db,
            &fixture.paths.default_clip_folder,
        )
        .unwrap()
    }

    fn kill_at(at_ms: u32) -> HighlightMark {
        HighlightMark {
            kind: HighlightKind::Kill,
            at_ms,
        }
    }

    fn listed(backend: &RealBackend) -> Vec<String> {
        names(
            &backend
                .list_clips(&ClipFilter {
                    list: Some(ClipList::Highlights),
                    ..ClipFilter::default()
                })
                .unwrap(),
        )
    }

    /// Acceptance 4 of WP-AC8: `Keep` and its `Undo` move the files, change the counts of the
    /// 2 lists, and keep the label and the marks.
    #[test]
    fn keep_and_undo_move_the_file_and_change_the_counts_of_the_2_lists() {
        let fixture = Fixture::new();
        let marks = [kill_at(19_000), kill_at(22_400), kill_at(26_000)];
        let three = save_highlight(
            &fixture,
            "Valorant 3 kills",
            2,
            HighlightLabel::Kills { count: 3 },
            &marks,
        );
        save_highlight(
            &fixture,
            "Valorant death",
            1,
            HighlightLabel::Death,
            &[HighlightMark {
                kind: HighlightKind::Death,
                at_ms: 26_000,
            }],
        );
        let backend = fixture.backend();
        let counts = |backend: &RealBackend| {
            (
                backend.storage_usage().unwrap().clip_count,
                backend.highlights_usage().unwrap().clip_count,
            )
        };
        assert_eq!(counts(&backend), (4, 2));
        assert_eq!(listed(&backend), ["Valorant 3 kills", "Valorant death"]);
        assert_eq!(
            backend.highlights_usage().unwrap().used_bytes,
            2_000,
            "the meter counts the list"
        );
        assert_eq!(backend.storage_usage().unwrap().used_bytes, 98_800_000);

        let kept = backend.keep_clip(&three).unwrap();
        let clips = fixture.paths.default_clip_folder.join("Valorant");
        assert_eq!(kept.path, clips.join("Valorant 3 kills.mp4"));
        assert!(kept.path.is_file() && !three.exists(), "the file moved");
        let expected = ClipHighlight {
            label: Some(HighlightLabel::Kills { count: 3 }),
            marks: marks.to_vec(),
            listed: false,
            kept: true,
        };
        assert_eq!(kept.highlight.as_ref(), Some(&expected));
        assert_eq!(counts(&backend), (5, 1));
        assert_eq!(listed(&backend), ["Valorant death"]);
        // The search finds the label in the list `Clips`.
        let found = backend
            .list_clips(&ClipFilter {
                query: Some("3 KILLS".into()),
                list: Some(ClipList::Clips),
                ..ClipFilter::default()
            })
            .unwrap();
        assert_eq!(names(&found), ["Valorant 3 kills"]);

        let back = backend.unkeep_clip(&kept.path).unwrap();
        assert_eq!(back.path, three);
        assert!(
            three.is_file() && !kept.path.exists(),
            "the file moved back"
        );
        assert_eq!(
            back.highlight,
            Some(ClipHighlight {
                listed: true,
                kept: false,
                ..expected
            })
        );
        assert_eq!(counts(&backend), (4, 2));
        assert_eq!(listed(&backend), ["Valorant 3 kills", "Valorant death"]);
    }

    /// Acceptance 4 of WP-AC8: each of the 4 actions of "Touched" (spec 20.3, rule 7) sets the
    /// flag in the index: open in the editor, copy, rename, select. A listed clip that the user
    /// did not use stays untouched.
    #[test]
    fn open_copy_rename_and_select_each_touch_the_clip() {
        let fixture = Fixture::new();
        let [opened, copied, renamed, selected, unused] =
            ["opened", "copied", "renamed", "selected", "unused"].map(|name| {
                save_highlight(&fixture, name, 1, HighlightLabel::Kill, &[kill_at(26_000)])
            });
        let mut backend = fixture.backend();
        // No write to the clipboard of the PC.
        backend.copy_files = |_| Ok(());
        backend.hold_clip(&opened).unwrap();
        backend.release_clip(&opened);
        backend
            .copy_to_clipboard(std::slice::from_ref(&copied))
            .unwrap();
        let renamed = backend.rename_clip(&renamed, "my kill").unwrap().meta.path;
        backend.touch_clip(&selected).unwrap();

        let recorder = recorder_library(&fixture);
        let touched = |path: &Path| recorder.highlights(path).unwrap().unwrap().touched;
        for path in [&opened, &copied, &renamed, &selected] {
            assert!(touched(path), "{} is touched", path.display());
        }
        assert!(!touched(&unused));
        // A newer clip of the recorder replaces the clip that the user did not use, and the
        // user selects that card at the same moment: the card goes away.
        let newer = save_highlight(
            &fixture,
            "newer",
            2,
            HighlightLabel::Kill,
            &[kill_at(20_000)],
        );
        let deleted = recorder
            .replace_highlights(&newer, std::slice::from_ref(&unused))
            .unwrap();
        assert_eq!(deleted, std::slice::from_ref(&unused));
        assert!(matches!(
            backend.touch_clip(&unused),
            Err(BackendError::NotFound(_))
        ));
        // A touched clip is never replaced.
        let kept = recorder
            .replace_highlights(&newer, std::slice::from_ref(&selected))
            .unwrap();
        assert!(kept.is_empty() && selected.is_file());
    }

    /// Acceptance 4 of WP-AC8, "In use" (spec 20.5, the cap, rule 9): while the editor holds a
    /// clip, the cap of the recorder (a recycler that moves the file) skips it and takes the
    /// next oldest clip. After the editor closes, the clip can go. `Keep` works while the
    /// editor shows the clip.
    #[test]
    fn the_cap_skips_the_clip_of_the_editor_and_keep_still_works() {
        let fixture = Fixture::new();
        let [oldest, second, newest] =
            [("oldest", 1), ("second", 2), ("newest", 3)].map(|(name, minute)| {
                save_highlight(
                    &fixture,
                    name,
                    minute,
                    HighlightLabel::Kill,
                    &[kill_at(26_000)],
                )
            });
        let backend = fixture.backend();
        let recorder = recorder_library(&fixture);
        let bin = LibraryRecycler(fixture.recycler.as_ref());

        backend.hold_clip(&oldest).unwrap();
        let gone = recorder.enforce_highlights_cap(2_000, &bin).unwrap();
        assert_eq!(
            gone,
            std::slice::from_ref(&second),
            "the next oldest clip went"
        );
        assert!(oldest.is_file());
        assert!(fixture.recycler.binned(&second).is_file());
        assert_eq!(listed(&backend), ["newest", "oldest"]);

        backend.release_clip(&oldest);
        let gone = recorder.enforce_highlights_cap(1_000, &bin).unwrap();
        assert_eq!(
            gone,
            std::slice::from_ref(&oldest),
            "after the editor closed, the clip can go"
        );
        assert_eq!(listed(&backend), ["newest"]);

        backend.hold_clip(&newest).unwrap();
        let kept = backend.keep_clip(&newest).unwrap().meta.path;
        assert!(kept.is_file() && !newest.exists());
        assert!(
            fs::rename(&kept, fixture.dir.path().join("moved.mp4")).is_err(),
            "the editor still holds the kept clip"
        );
        backend.release_clip(&newest);
        fs::rename(&kept, fixture.dir.path().join("moved.mp4")).unwrap();
    }

    /// The folder of the cached pictures of `fixture`.
    fn thumb_folder(fixture: &Fixture) -> PathBuf {
        fixture
            .paths
            .library_db
            .parent()
            .unwrap()
            .join(THUMB_FOLDER)
    }

    /// The backend of `fixture` with the thumbnail maker `make` instead of FFmpeg.
    fn with_maker(fixture: &Fixture, make: MakeThumb) -> RealBackend {
        let mut backend = fixture.backend();
        backend.thumbs = Thumbs::start(
            thumb_folder(fixture),
            Arc::clone(&backend.recorder.sink),
            make,
        );
        backend
    }

    /// The picture name of the file at `path` now.
    fn picture_name(path: &Path) -> String {
        let meta = fs::metadata(path).unwrap();
        thumb_name(path, meta.len(), meta.modified().unwrap())
    }

    /// The `ThumbReady` events of `backend`: (clip, picture).
    fn thumb_events(backend: &RealBackend) -> mpsc::Receiver<(PathBuf, PathBuf)> {
        let (sender, events) = mpsc::channel();
        backend.subscribe(Arc::new(move |event| {
            if let UiEvent::ThumbReady { path, thumb } = event {
                let _ = sender.send((path, thumb));
            }
        }));
        events
    }

    const THUMB_LIMIT: Duration = Duration::from_secs(10);

    #[test]
    fn list_gives_the_picture_of_the_version_that_the_card_shows() {
        let fixture = Fixture::new();
        let clips = sample(&fixture.paths.default_clip_folder);
        let folder = thumb_folder(&fixture);
        fs::create_dir_all(&folder).unwrap();
        // Valorant 2 has an edited version.
        let edited_clip = &clips[1].path;
        let edited_file = fn8_library::edited_path(edited_clip);
        fs::write(&edited_file, b"edited render").unwrap();
        Library::open(
            &fixture.paths.library_db,
            &fixture.paths.default_clip_folder,
        )
        .unwrap()
        .set_edited(
            edited_clip,
            Some(&Render {
                duration_ms: 20_000,
                width: 1280,
                height: 720,
                fps: 60,
                limit_bytes: Some(20_000_000),
                edits: ClipEdits::new(20_000),
                target: None,
            }),
        )
        .unwrap();
        // The pictures of Valorant 1, and of both files of Valorant 2.
        for file in [&clips[0].path, edited_clip, &edited_file] {
            fs::write(folder.join(picture_name(file)), b"jpeg").unwrap();
        }
        let backend = with_maker(&fixture, Arc::new(|_| Err("no picture".into())));

        let list = backend.list_clips(&ClipFilter::default()).unwrap();
        let thumb = |path: &Path| list.iter().find(|c| c.path == path).unwrap().thumb.clone();
        assert_eq!(
            thumb(&clips[0].path),
            Some(folder.join(picture_name(&clips[0].path)))
        );
        assert_eq!(
            thumb(edited_clip),
            Some(folder.join(picture_name(&edited_file))),
            "the card shows the edited version"
        );
        assert_eq!(thumb(&clips[2].path), None);
        assert_eq!(thumb(&clips[3].path), None);
        backend.thumbs.wait_idle(THUMB_LIMIT);
    }

    #[test]
    fn list_queues_each_clip_without_a_picture_once_newest_first() {
        let fixture = Fixture::new();
        let clips = sample(&fixture.paths.default_clip_folder);
        let folder = thumb_folder(&fixture);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(picture_name(&clips[0].path)), b"jpeg").unwrap();
        // The maker tells when it starts and waits for a go for each picture.
        let (started, starts) = mpsc::channel::<PathBuf>();
        let (go, gate) = mpsc::channel::<()>();
        let gate = Mutex::new(gate);
        let calls = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&calls);
        let backend = with_maker(
            &fixture,
            Arc::new(move |file| {
                seen.lock().unwrap().push(file.to_path_buf());
                let _ = started.send(file.to_path_buf());
                let _ = lock(&gate).recv_timeout(THUMB_LIMIT);
                Ok(b"jpeg".to_vec())
            }),
        );
        let events = thumb_events(&backend);

        backend.list_clips(&ClipFilter::default()).unwrap();
        let first = starts.recv_timeout(THUMB_LIMIT).unwrap();
        // A second list while the worker runs queues nothing twice.
        backend.list_clips(&ClipFilter::default()).unwrap();
        for _ in 0..3 {
            go.send(()).unwrap();
        }
        let made: Vec<(PathBuf, PathBuf)> = (0..3)
            .map(|_| events.recv_timeout(THUMB_LIMIT).unwrap())
            .collect();
        backend.thumbs.wait_idle(THUMB_LIMIT);

        let newest_first = vec![
            clips[3].path.clone(),
            clips[1].path.clone(),
            clips[2].path.clone(),
        ];
        assert_eq!(first, newest_first[0]);
        assert_eq!(
            made.iter()
                .map(|(clip, _)| clip.clone())
                .collect::<Vec<_>>(),
            newest_first
        );
        assert_eq!(*calls.lock().unwrap(), newest_first, "each clip once");
        for (clip, thumb) in &made {
            assert_eq!(*thumb, folder.join(picture_name(clip)));
            assert!(thumb.is_file());
        }
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 4);
        let list = backend.list_clips(&ClipFilter::default()).unwrap();
        assert!(list.iter().all(|card| card.thumb.is_some()));
        assert!(events.try_recv().is_err(), "no more events");
    }

    /// A log writer into memory.
    #[derive(Clone)]
    struct LogWriter(Arc<Mutex<Vec<u8>>>);

    impl io::Write for LogWriter {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_clip_that_fails_warns_once_and_the_next_clip_gets_its_picture() {
        let fixture = Fixture::new();
        let clips = sample(&fixture.paths.default_clip_folder);
        let broken = clips[1].path.clone();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&calls);
        let failing = broken.clone();
        let maker: MakeThumb = Arc::new(move |file| {
            seen.lock().unwrap().push(file.to_path_buf());
            if file == failing {
                Err("the decoder gave no frame".into())
            } else {
                Ok(b"jpeg".to_vec())
            }
        });
        // `tracing` caches for all threads whether a log line is on. With 1 live dispatcher it
        // asks only the dispatcher of the thread that reaches the line first: the worker of
        // another test (no log) would turn the line off. With 2, the cache asks each of them.
        let _second = tracing::Dispatch::new(tracing::subscriber::NoSubscriber::default());
        let log = LogWriter(Arc::default());
        let writer = log.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_writer(move || writer.clone())
            .finish();
        let backend = tracing::subscriber::with_default(subscriber, || with_maker(&fixture, maker));
        let events = thumb_events(&backend);

        backend.list_clips(&ClipFilter::default()).unwrap();
        let made: Vec<PathBuf> = (0..3)
            .map(|_| events.recv_timeout(THUMB_LIMIT).unwrap().0)
            .collect();
        backend.thumbs.wait_idle(THUMB_LIMIT);
        // The next list does not try the failed clip again.
        backend.list_clips(&ClipFilter::default()).unwrap();
        backend.thumbs.wait_idle(THUMB_LIMIT);

        assert_eq!(
            made,
            [&clips[3], &clips[2], &clips[0]].map(|c| c.path.clone())
        );
        assert_eq!(
            calls
                .lock()
                .unwrap()
                .iter()
                .filter(|p| **p == broken)
                .count(),
            1,
            "no second try in the same run"
        );
        assert!(events.try_recv().is_err(), "no event for the failed clip");
        let text = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
        let warnings: Vec<&str> = text.lines().filter(|l| l.contains("WARN")).collect();
        assert_eq!(warnings.len(), 1, "{text}");
        assert!(warnings[0].contains("the decoder gave no frame"), "{text}");
        let info: Vec<&str> = text
            .lines()
            .filter(|l| l.contains("INFO") && l.contains("thumbnails:"))
            .collect();
        assert_eq!(info.len(), 1, "{text}");
        assert!(
            info[0].contains("3 made") && info[0].contains("1 failed"),
            "{text}"
        );
        for name in ["Valorant", "Rocket League", "Elden Ring"] {
            assert!(!info[0].contains(name), "no clip name at info: {}", info[0]);
        }
    }

    #[test]
    fn clip_folder_and_storage_usage_scale_without_scanning_and_scan_emits_only_on_change() {
        let fixture = Fixture::new();
        let library = Library::open(
            &fixture.paths.library_db,
            &fixture.paths.default_clip_folder,
        )
        .unwrap();
        // Add 496 more regular clips (500 total) plus 10 listed highlights.
        for i in 0..496 {
            let clip = ClipMeta {
                path: fixture
                    .paths
                    .default_clip_folder
                    .join("Valorant")
                    .join(format!("Clip {i:04}.mp4")),
                game: "Valorant".into(),
                created_unix_ms: 1_796_400_000_000 + i64::from(i) * 1000,
                duration_ms: 30_000,
                bytes: 1_000_000,
                limit_bytes: Some(20_000_000),
                width: 1600,
                height: 900,
                fps: 60,
                favorite: false,
                title: None,
                tracks: Vec::new(),
                bookmarks: Vec::new(),
            };
            library.add(&clip).unwrap();
        }
        let hl_dir = fixture.paths.default_clip_folder.join("Highlights");
        fs::create_dir_all(&hl_dir).unwrap();
        for i in 0..10 {
            let path = hl_dir.join(format!("Valorant {i:02}.mp4"));
            fs::write(&path, b"not a real mp4").unwrap();
            let clip = ClipMeta {
                path,
                game: "Valorant".into(),
                created_unix_ms: 1_796_500_000_000 + i64::from(i) * 1000,
                duration_ms: 30_000,
                bytes: 2_000_000,
                limit_bytes: Some(20_000_000),
                width: 1600,
                height: 900,
                fps: 60,
                favorite: false,
                title: None,
                tracks: Vec::new(),
                bookmarks: Vec::new(),
            };
            library
                .add_highlight(&clip, HighlightLabel::Kill, &[])
                .unwrap();
        }

        let backend = fixture.backend();
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink_events = Arc::clone(&events);
        backend.subscribe(Arc::new(move |event| {
            sink_events.lock().unwrap().push(event);
        }));

        let start = Instant::now();
        let folder = backend.clip_folder();
        let folder_elapsed = start.elapsed();
        assert_eq!(folder, fixture.paths.default_clip_folder);
        assert!(
            folder_elapsed < Duration::from_millis(5),
            "clip_folder took {folder_elapsed:?}"
        );

        let usage = backend.storage_usage().unwrap();
        assert_eq!(usage.clip_count, 500, "counts only non-listed clips");
        assert_eq!(usage.used_bytes, 98_800_000 + 496 * 1_000_000);
        assert!(
            events.lock().unwrap().is_empty(),
            "clip_folder and storage_usage must not trigger a scan"
        );

        // Scan removes the 496 virtual rows without files on disk -> emits LibraryChanged.
        assert!(backend.scan_library().unwrap());
        assert!(
            events
                .lock()
                .unwrap()
                .iter()
                .any(|e| matches!(e, UiEvent::LibraryChanged))
        );
        events.lock().unwrap().clear();

        // Second scan finds no changes -> emits nothing.
        assert!(!backend.scan_library().unwrap());
        assert!(
            events.lock().unwrap().is_empty(),
            "unchanged scan must not emit LibraryChanged"
        );
    }

    #[test]
    fn read_config_uses_cache_and_picks_up_writes_and_hand_edits() {
        let fixture = Fixture::new();
        let backend = fixture.backend();
        let reads_after_new = backend.config_reads.load(Ordering::Relaxed);
        assert_eq!(reads_after_new, 1);

        // Repeated reads when config.toml is unchanged hit the cache (0 disk reads).
        let first = backend.read_config().unwrap();
        let second = backend.read_config().unwrap();
        assert_eq!(first, second);
        assert_eq!(backend.config_reads.load(Ordering::Relaxed), 1);

        // write_config updates the cache directly (0 extra disk reads, new value returned at once).
        let mut updated = first.clone();
        updated.clip.seconds = 45;
        backend.write_config(&updated).unwrap();
        assert_eq!(backend.read_config().unwrap().clip.seconds, 45);
        assert_eq!(backend.config_reads.load(Ordering::Relaxed), 1);

        // External hand edit (changes file size and/or mtime) shows immediately on next read.
        let mut text = fs::read_to_string(&fixture.paths.config).unwrap();
        text = text.replace("seconds = 45", "seconds = 120 # edited by hand");
        fs::write(&fixture.paths.config, text).unwrap();
        assert_eq!(backend.read_config().unwrap().clip.seconds, 120);
        assert_eq!(backend.config_reads.load(Ordering::Relaxed), 2);
        // Subsequent read hits cache again.
        assert_eq!(backend.read_config().unwrap().clip.seconds, 120);
        assert_eq!(backend.config_reads.load(Ordering::Relaxed), 2);
    }
}
