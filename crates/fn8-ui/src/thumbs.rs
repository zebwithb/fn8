//! The pictures of the clip cards (WP-U14): a cache of small JPEG files in `thumbs` next to
//! `library.db` (`%LOCALAPPDATA%\fn8\thumbs`).
//!
//! The card of a clip with a picture shows an `<img>`, so the library opens no video player for
//! it. [`Thumbs::attach`] runs in `list_clips`: a card gets [`LibraryClip::thumb`] when its
//! picture file exists, else its clip goes into the queue (one time). One background thread
//! makes 1 picture at a time with [`fn8_export::thumbnail`] (CPU only, 1 decoder thread), the
//! newest clip first, and sends [`UiEvent::ThumbReady`]. It runs in the background mode of
//! Windows, so a game does not feel it. A clip that failed is not tried again in the same run.
//!
//! The file name is a hash of the path, the size and the modified time of the file: a changed
//! file gets a new name by itself, and the name holds no clip or game name. Before its first
//! picture, the worker deletes each file of the folder that belongs to no clip and no edited
//! version of the library, and each temp file.

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use sha2::{Digest, Sha256};

use crate::backend::EventSink;
use crate::types::{LibraryClip, UiEvent};

/// The folder of the pictures, next to `library.db`.
pub(crate) const THUMB_FOLDER: &str = "thumbs";
/// The width of a picture (smaller videos keep their width).
const THUMB_WIDTH: u32 = 640;
/// The extension of a picture.
const PICTURE_EXTENSION: &str = ".jpg";
/// The extension of a picture that is written now.
const TEMP_EXTENSION: &str = ".tmp";

/// Makes the JPEG picture of a clip file.
pub(crate) type MakeThumb = Arc<dyn Fn(&Path) -> Result<Vec<u8>, String> + Send + Sync>;

/// The maker of the app: [`fn8_export::thumbnail`], 640 px wide.
pub(crate) fn real_maker() -> MakeThumb {
    Arc::new(|clip| {
        fn8_export::thumbnail(clip, THUMB_WIDTH)
            .map(|thumb| thumb.jpeg)
            .map_err(|err| err.to_string())
    })
}

/// The file name of the picture of the file at `path` with the size `bytes` and the modified
/// time `modified`: 32 hex digits of a SHA-256 hash, then `.jpg`.
pub(crate) fn thumb_name(path: &Path, bytes: u64, modified: SystemTime) -> String {
    let nanos = match modified.duration_since(UNIX_EPOCH) {
        Ok(after) => i128::try_from(after.as_nanos()).unwrap_or(i128::MAX),
        Err(before) => -i128::try_from(before.duration().as_nanos()).unwrap_or(i128::MAX),
    };
    let mut hash = Sha256::new();
    hash.update(path.as_os_str().as_encoded_bytes());
    hash.update([0]);
    hash.update(bytes.to_le_bytes());
    hash.update(nanos.to_le_bytes());
    let digest = hash.finalize();
    let mut name: String = digest[..16].iter().map(|b| format!("{b:02x}")).collect();
    name.push_str(PICTURE_EXTENSION);
    name
}

/// The size and the modified time of the files of the clip folders, from one listing of each
/// folder: on Windows a listing gives both without a system call for each file.
#[derive(Default)]
struct Listings(HashMap<PathBuf, HashMap<OsString, (u64, SystemTime)>>);

impl Listings {
    /// The picture name of the file at `path` now; `None` when the file is gone. A file that
    /// the listing of its folder does not have gets one `metadata` call.
    fn name_of(&mut self, path: &Path) -> Option<String> {
        let (folder, file) = (path.parent()?, path.file_name()?);
        if !self.0.contains_key(folder) {
            self.0.insert(folder.to_path_buf(), list_folder(folder));
        }
        let (bytes, modified) = match self.0.get(folder).and_then(|files| files.get(file)) {
            Some(&facts) => facts,
            None => {
                let meta = fs::metadata(path).ok()?;
                (meta.len(), meta.modified().ok()?)
            }
        };
        Some(thumb_name(path, bytes, modified))
    }
}

/// The files of `folder` with their size and modified time.
fn list_folder(folder: &Path) -> HashMap<OsString, (u64, SystemTime)> {
    let Ok(entries) = fs::read_dir(folder) else {
        return HashMap::new();
    };
    entries
        .filter_map(|entry| {
            let entry = entry.ok()?;
            // On Windows, the metadata of a listing entry needs no further system call.
            let meta = entry.metadata().ok()?;
            if !meta.is_file() {
                return None;
            }
            Some((entry.file_name(), (meta.len(), meta.modified().ok()?)))
        })
        .collect()
}

/// One picture to make.
struct Job {
    /// The clip of the card (its original).
    clip: PathBuf,
    /// The file that the card shows: the edited version when the clip has one.
    file: PathBuf,
    /// The picture name of `file`.
    name: String,
    created_unix_ms: i64,
}

/// What the worker knows and has to do.
#[derive(Default)]
struct State {
    /// The pictures to make.
    queue: Vec<Job>,
    /// The names that were queued in this run: waiting, made or failed. None is queued again.
    known: HashSet<String>,
    /// The names to keep for the clean-up, until the worker runs it.
    keep: Option<HashSet<String>>,
    /// The first complete list gave the names to keep.
    cleanup_planned: bool,
    /// The worker makes a picture or cleans the folder now.
    busy: bool,
    stop: bool,
}

/// The parts that the worker thread shares.
struct Shared {
    folder: PathBuf,
    sink: Arc<Mutex<Option<EventSink>>>,
    make: MakeThumb,
    state: Mutex<State>,
    wake: Condvar,
}

/// The cache of the pictures and its worker thread. The thread stops when this value drops.
pub(crate) struct Thumbs {
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
}

impl Thumbs {
    /// Starts the worker for the folder `folder`. It sends its events to the sink in `sink`
    /// (none while it is empty) and logs to the log of the calling thread.
    pub(crate) fn start(
        folder: PathBuf,
        sink: Arc<Mutex<Option<EventSink>>>,
        make: MakeThumb,
    ) -> Self {
        let shared = Arc::new(Shared {
            folder,
            sink,
            make,
            state: Mutex::new(State::default()),
            wake: Condvar::new(),
        });
        let dispatch = tracing::dispatcher::get_default(Clone::clone);
        let worker_shared = Arc::clone(&shared);
        let worker = std::thread::Builder::new()
            .name("fn8-ui-thumbs".into())
            .spawn(move || {
                let _log = tracing::dispatcher::set_default(&dispatch);
                run(&worker_shared);
            })
            .map_err(|err| tracing::warn!("cannot start the thumbnail worker: {err}"))
            .ok();
        Self { shared, worker }
    }

    /// The folder of the pictures.
    pub(crate) fn folder(&self) -> &Path {
        &self.shared.folder
    }

    /// Gives each card of `cards` the picture of the file that it shows when the picture file
    /// exists, and queues the others (each name one time). One listing of each clip folder and
    /// of the picture folder; no clip file opens. `complete`: `cards` is every clip of the
    /// library (both lists) with its edited version; the first complete list plans the
    /// clean-up.
    pub(crate) fn attach(&self, cards: &mut [LibraryClip], complete: bool) {
        let plan_cleanup = complete && !lock(&self.shared.state).cleanup_planned;
        let present = self.pictures();
        let mut listings = Listings::default();
        let mut keep = HashSet::new();
        let mut jobs = Vec::new();
        for card in cards.iter_mut() {
            let file = card.current_file().to_path_buf();
            let Some(name) = listings.name_of(&file) else {
                continue;
            };
            if plan_cleanup {
                keep.insert(name.clone());
                if card.edited.is_some()
                    && let Some(original) = listings.name_of(&card.meta.path)
                {
                    keep.insert(original);
                }
            }
            if present.contains(&name) {
                card.thumb = Some(self.shared.folder.join(&name));
            } else {
                jobs.push(Job {
                    clip: card.meta.path.clone(),
                    file,
                    name,
                    created_unix_ms: card.created_unix_ms,
                });
            }
        }
        let mut state = lock(&self.shared.state);
        if plan_cleanup && !state.cleanup_planned {
            state.cleanup_planned = true;
            state.keep = Some(keep);
        }
        for job in jobs {
            if state.known.insert(job.name.clone()) {
                state.queue.push(job);
            }
        }
        drop(state);
        self.shared.wake.notify_one();
    }

    /// The names of the picture files in the folder.
    fn pictures(&self) -> HashSet<String> {
        let Ok(entries) = fs::read_dir(&self.shared.folder) else {
            return HashSet::new();
        };
        entries
            .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
            .filter(|name| name.ends_with(PICTURE_EXTENSION))
            .collect()
    }

    /// Waits until the worker has nothing to do (tests).
    #[cfg(test)]
    pub(crate) fn wait_idle(&self, limit: std::time::Duration) {
        let deadline = Instant::now() + limit;
        while {
            let state = lock(&self.shared.state);
            state.busy || !state.queue.is_empty() || state.keep.is_some()
        } {
            assert!(
                Instant::now() < deadline,
                "the thumbnail worker did not end"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
}

impl Drop for Thumbs {
    fn drop(&mut self) {
        lock(&self.shared.state).stop = true;
        self.shared.wake.notify_all();
        if let Some(worker) = self.worker.take() {
            // The running picture ends first (less than 1 s); then the thread ends.
            let _ = worker.join();
        }
    }
}

/// What the worker does next.
enum Task {
    Clean(HashSet<String>),
    Make(Job),
}

/// The pictures of one run of the queue, for the log line at its end.
struct Batch {
    started: Instant,
    made: u32,
    failed: u32,
}

/// The loop of the worker thread.
fn run(shared: &Shared) {
    background_mode();
    let mut batch: Option<Batch> = None;
    loop {
        let task = {
            let mut state = lock(&shared.state);
            loop {
                if state.stop {
                    return;
                }
                if let Some(keep) = state.keep.take() {
                    state.busy = true;
                    break Task::Clean(keep);
                }
                if let Some(newest) =
                    (0..state.queue.len()).max_by_key(|&i| state.queue[i].created_unix_ms)
                {
                    state.busy = true;
                    break Task::Make(state.queue.swap_remove(newest));
                }
                state = shared
                    .wake
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner);
            }
        };
        match task {
            Task::Clean(keep) => clean(&shared.folder, &keep),
            Task::Make(job) => {
                let batch = batch.get_or_insert_with(|| Batch {
                    started: Instant::now(),
                    made: 0,
                    failed: 0,
                });
                match make_one(shared, &job) {
                    Ok(thumb) => {
                        batch.made += 1;
                        let sink = lock(&shared.sink).clone();
                        if let Some(sink) = sink {
                            sink(UiEvent::ThumbReady {
                                path: job.clip,
                                thumb,
                            });
                        }
                    }
                    Err(err) => {
                        batch.failed += 1;
                        tracing::warn!(
                            "cannot make the thumbnail of {}: {err}",
                            job.file.display()
                        );
                    }
                }
            }
        }
        // The log line of a run of the queue comes before the worker counts as idle.
        let queue_empty = lock(&shared.state).queue.is_empty();
        if queue_empty && let Some(done) = batch.take() {
            tracing::info!(
                "thumbnails: {} made in {} ms, {} failed",
                done.made,
                done.started.elapsed().as_millis(),
                done.failed
            );
        }
        lock(&shared.state).busy = false;
    }
}

/// Makes the picture of `job`: a temp file in the folder, then a rename. Returns its path.
fn make_one(shared: &Shared, job: &Job) -> Result<PathBuf, String> {
    let jpeg = (shared.make)(&job.file)?;
    fs::create_dir_all(&shared.folder).map_err(|err| err.to_string())?;
    let temp = shared.folder.join(format!("{}{TEMP_EXTENSION}", job.name));
    let picture = shared.folder.join(&job.name);
    let written = fs::write(&temp, &jpeg).and_then(|()| fs::rename(&temp, &picture));
    if let Err(err) = written {
        let _ = fs::remove_file(&temp);
        return Err(err.to_string());
    }
    Ok(picture)
}

/// Deletes each file of `folder` whose name is not in `keep`: the pictures of clips that are
/// gone and the temp files. Nothing outside the folder and no folder.
fn clean(folder: &Path, keep: &HashSet<String>) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let kept = entry
            .file_name()
            .to_str()
            .is_some_and(|name| keep.contains(name));
        if kept || !entry.file_type().is_ok_and(|kind| kind.is_file()) {
            continue;
        }
        if let Err(err) = fs::remove_file(entry.path()) {
            tracing::warn!("cannot delete an old thumbnail: {err}");
        }
    }
}

/// Puts the calling thread into the background mode of Windows (low CPU, I/O and memory
/// priority), else at the lowest thread priority.
fn background_mode() {
    use windows::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN, THREAD_PRIORITY_IDLE,
    };
    // SAFETY: `GetCurrentThread` is the pseudo handle of this thread; the call changes only
    // the priority of this thread.
    let background = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN) };
    if background.is_err()
        // SAFETY: as above.
        && let Err(err) = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_IDLE) }
    {
        tracing::warn!("the thumbnail worker keeps its priority: {err}");
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use fn8_types::clip::ClipMeta;

    use super::*;
    use crate::highlights::ClipHighlight;
    use crate::types::{EditedVersion, FileFacts};

    const LIMIT: Duration = Duration::from_secs(10);

    /// The picture name of the file at `path` now, from one `metadata` call.
    fn name_of(path: &Path) -> Option<String> {
        let meta = fs::metadata(path).ok()?;
        Some(thumb_name(path, meta.len(), meta.modified().ok()?))
    }

    fn temp_dir() -> tempfile::TempDir {
        let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scratch/u14-tests");
        fs::create_dir_all(&scratch).unwrap();
        tempfile::Builder::new()
            .prefix("thumbs-")
            .tempdir_in(scratch)
            .unwrap()
    }

    /// A card of the clip file `path` (written with `content`), made at minute `minute`.
    fn card(path: &Path, minute: i64, content: &[u8]) -> LibraryClip {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
        LibraryClip::from(ClipMeta {
            path: path.to_path_buf(),
            game: "Valorant".into(),
            created_unix_ms: 1_796_400_000_000 + minute * 60_000,
            duration_ms: 30_000,
            bytes: content.len() as u64,
            limit_bytes: Some(20_000_000),
            width: 1600,
            height: 900,
            fps: 60,
            favorite: false,
            title: None,
            tracks: Vec::new(),
            bookmarks: Vec::new(),
        })
    }

    /// A maker that writes the bytes of the clip file as its picture.
    fn copy_maker() -> MakeThumb {
        Arc::new(|clip| fs::read(clip).map_err(|err| err.to_string()))
    }

    fn picture(folder: &Path, file: &Path) -> PathBuf {
        folder.join(name_of(file).unwrap())
    }

    #[test]
    fn the_name_follows_the_path_the_size_and_the_time() {
        let path = Path::new(r"C:\Users\Sam\Videos\fn8\Valorant\Valorant 2026-12-07 21-44-12.mp4");
        let time = UNIX_EPOCH + Duration::from_millis(1_796_400_000_123);
        let name = thumb_name(path, 18_400_000, time);
        assert_eq!(name, thumb_name(path, 18_400_000, time));
        assert_ne!(
            name,
            thumb_name(&path.with_file_name("Valorant 2.mp4"), 18_400_000, time)
        );
        assert_ne!(name, thumb_name(path, 18_400_001, time));
        assert_ne!(
            name,
            thumb_name(path, 18_400_000, time + Duration::from_nanos(100))
        );
        let stem = name.strip_suffix(".jpg").unwrap();
        assert_eq!(stem.len(), 32);
        assert!(stem.chars().all(|c| c.is_ascii_hexdigit()), "{name}");
        for part in ["Valorant", "2026", "Sam", "fn8", "mp4"] {
            assert!(!name.contains(part), "{name} holds {part}");
        }
    }

    #[test]
    fn the_cleanup_keeps_the_pictures_of_both_lists_and_deletes_the_rest() {
        let dir = temp_dir();
        let clips = dir.path().join("clips");
        let folder = dir.path().join(THUMB_FOLDER);
        fs::create_dir_all(&folder).unwrap();
        let listed = card(&clips.join("Highlights").join("Valorant 1.mp4"), 1, b"a")
            .with_highlight(Some(ClipHighlight {
                label: None,
                marks: Vec::new(),
                listed: true,
                kept: false,
            }));
        let mut edited = card(&clips.join("Valorant").join("Valorant 2.mp4"), 2, b"b");
        let edited_file = clips.join("Valorant").join("Valorant 2.edit.mp4");
        fs::write(&edited_file, b"edited").unwrap();
        edited.edited = Some(EditedVersion {
            path: edited_file.clone(),
            up_to_date: true,
            original: FileFacts::of(&edited.meta),
            target: None,
        });
        let gone = card(&clips.join("Valorant").join("Valorant 3.mp4"), 3, b"c");
        let kept = [
            picture(&folder, &listed.meta.path),
            picture(&folder, &edited_file),
            picture(&folder, &edited.meta.path),
        ];
        let deleted = [
            picture(&folder, &gone.meta.path),
            folder.join(format!("{}.tmp", name_of(&listed.meta.path).unwrap())),
        ];
        for file in kept.iter().chain(&deleted) {
            fs::write(file, b"jpeg").unwrap();
        }
        let outside = dir.path().join("library.db");
        fs::write(&outside, b"db").unwrap();
        fs::remove_file(&gone.meta.path).unwrap();

        let thumbs = Thumbs::start(folder.clone(), Arc::default(), copy_maker());
        let mut cards = vec![listed, edited];
        thumbs.attach(&mut cards, true);
        thumbs.wait_idle(LIMIT);

        for file in &kept {
            assert!(file.exists(), "{} stays", file.display());
        }
        for file in &deleted {
            assert!(!file.exists(), "{} goes away", file.display());
        }
        assert!(outside.exists(), "nothing outside the folder goes away");
        assert_eq!(cards[0].thumb.as_deref(), Some(kept[0].as_path()));
        assert_eq!(cards[1].thumb.as_deref(), Some(kept[1].as_path()));
    }

    #[test]
    fn a_temp_file_is_never_the_picture_of_a_clip() {
        let dir = temp_dir();
        let folder = dir.path().join(THUMB_FOLDER);
        fs::create_dir_all(&folder).unwrap();
        let clip = card(&dir.path().join("clips").join("Valorant 1.mp4"), 1, b"a");
        let name = name_of(&clip.meta.path).unwrap();
        fs::write(folder.join(format!("{name}.tmp")), b"half a jpeg").unwrap();

        let thumbs = Thumbs::start(folder.clone(), Arc::default(), copy_maker());
        let mut cards = vec![clip];
        thumbs.attach(&mut cards, false);
        assert_eq!(cards[0].thumb, None, "the temp file is no picture");
        thumbs.wait_idle(LIMIT);
        let mut again = vec![cards[0].clone()];
        thumbs.attach(&mut again, false);
        assert_eq!(again[0].thumb, Some(folder.join(name)));
    }

    /// "A game must not feel it": the thread that makes the pictures runs in the background
    /// mode of Windows, or at the lowest priority.
    #[test]
    fn the_worker_makes_its_pictures_below_the_normal_priority() {
        use windows::Win32::System::Threading::{
            GetCurrentThread, GetThreadPriority, THREAD_PRIORITY_NORMAL,
        };
        let dir = temp_dir();
        let (sender, priorities) = std::sync::mpsc::channel();
        let make: MakeThumb = Arc::new(move |_| {
            // SAFETY: the pseudo handle of this thread; a plain read.
            let priority = unsafe { GetThreadPriority(GetCurrentThread()) };
            let _ = sender.send(priority);
            Ok(b"jpeg".to_vec())
        });
        let thumbs = Thumbs::start(dir.path().join(THUMB_FOLDER), Arc::default(), make);
        let mut cards = vec![card(
            &dir.path().join("clips").join("Valorant 1.mp4"),
            1,
            b"a",
        )];
        thumbs.attach(&mut cards, false);
        let priority = priorities.recv_timeout(LIMIT).unwrap();
        assert!(
            priority < THREAD_PRIORITY_NORMAL.0,
            "the worker thread has the priority {priority}"
        );
    }
}
