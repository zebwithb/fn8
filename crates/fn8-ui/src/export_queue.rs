//! The export queue (WP-X4, WP-U6). The user adds exports and keeps working while they run.
//!
//! - One worker thread runs one export at a time, in the order of the queue, so the GPU
//!   encoder sessions and the FPS cost of a running game stay predictable. The thread starts
//!   with the first job and then waits for the next one.
//! - A job keeps the request and the config of the moment it joined the queue
//!   ([`ExportTask`]). A later change in Settings does not change a job in the queue.
//! - [`ExportQueue::cancel`]: a queued job never runs; a running job gets the cancel flag of
//!   `fn8_export::export`, which stops within 1 s and deletes its `.part` file. Then the next
//!   job starts.
//! - [`ExportQueue::retry`]: a failed or cancelled job joins the end of the queue again with
//!   the request and the config of its first add. The old row goes away.
//! - `Wait for game` (`ui.wait_for_game`, owner yes 2026-12-06): while it is on and the
//!   recorder records a game (the state is buffering or saving, and the status names a game),
//!   no new job starts; a running job finishes. The worker looks again each second and at each
//!   [`ExportQueue::wake`]. [`ExportQueue::run_now`] lets the jobs that wait at that moment
//!   start, also while the game records.
//! - The copy rule (`design/v2/spec.md` section 15.7): at the end of a job, fn8 copies the new
//!   clip only if the request asks for it and no later job with a copy runs or waits. Thus
//!   3 exports change the clipboard once, at the end. A copy takes the current version of the
//!   clip: for a `Save`, its new edited version.
//! - The clipboard swap (WP-L2): at the end of a `Save` that did not copy, the new edited
//!   version replaces the original of the same clip on the clipboard, and only that
//!   ([`Backend::swap_clipboard`]).
//! - [`ExportQueue::copy_clip`] (Ctrl+C in the editor): the clip in its current state goes to
//!   the clipboard at once, or, when its edits are not rendered yet, a `Save` with a copy
//!   joins the queue.
//! - Each change sends [`UiEvent::Exports`] with the full list: a new job, a start, each
//!   whole percent of a running job (at most 101 events for one job), the end, a removal.
//! - The queue lives in memory only. [`ExportQueue::shutdown`] (the app exits) cancels every
//!   job and waits for the running one to stop.

use std::cell::Cell;
use std::panic::AssertUnwindSafe;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use fn8_types::config::Config;
use fn8_types::edit::ClipEdits;
use fn8_types::events::RecorderState;

use crate::backend::{Backend, EventSink};
use crate::error::BackendError;
use crate::types::{
    ClipCopy, ExportOutput, ExportRequest, ExportState, ExportTarget, LibraryClip, QueuedExport,
    UiEvent, has_edits,
};

/// While each queued job waits for the game, the worker looks at the recorder again after
/// this time.
const GAME_CHECK: Duration = Duration::from_secs(1);

/// The longest time that [`ExportQueue::revert_to_original`] waits for a running `Save` of the
/// clip to stop. A cancelled export stops within 1 s.
pub const SAVE_STOP: Duration = Duration::from_secs(5);

/// The fixed inputs of one job: the request, and the config when the job joined the queue.
#[derive(Clone, Debug, PartialEq)]
pub struct ExportTask {
    /// The request of the editor or the library.
    pub request: ExportRequest,
    /// The config at the time of the add. The export takes its encode settings from here,
    /// never from the config file of the moment it runs.
    pub settings: Config,
}

/// Runs one export on the worker thread: `progress` gets 0.0 to 1.0, and the export stops
/// soon after `cancel` becomes true.
type ExportRunner = Arc<
    dyn Fn(&ExportTask, &dyn Fn(f32), &AtomicBool) -> Result<LibraryClip, BackendError>
        + Send
        + Sync,
>;

/// One job and what the worker needs for it.
struct Entry {
    info: QueuedExport,
    task: Arc<ExportTask>,
    cancel: Arc<AtomicBool>,
}

struct QueueState {
    jobs: Vec<Entry>,
    next_id: u64,
    /// True after [`ExportQueue::shutdown`]: no new job, and the worker ends.
    closed: bool,
}

impl QueueState {
    /// Add a queued job for `task` at the end and return its ID. A `Save` replaces the older
    /// `Save` jobs of its clip: a queued one leaves the list, a running one gets the cancel
    /// flag (it stops within 1 s, then this job runs).
    fn push(&mut self, request: &ExportRequest, task: Arc<ExportTask>) -> u64 {
        if request.output == ExportOutput::Save {
            self.stop_saves(&request.clip_path, false);
        }
        let id = self.next_id;
        self.next_id += 1;
        self.jobs.push(Entry {
            info: QueuedExport {
                id,
                clip_path: request.clip_path.clone(),
                target: request.target,
                keyframe_copy: request.keyframe_copy,
                output: request.output,
                state: ExportState::Queued,
                added_unix_ms: now_unix_ms(),
                run_now: false,
            },
            task,
            cancel: Arc::new(AtomicBool::new(false)),
        });
        id
    }

    /// Stop the unfinished `Save` jobs of the clip at `clip`: a running one gets the cancel
    /// flag; a queued one becomes cancelled (`keep_queued`) or leaves the list. Its `Save as
    /// new` jobs go on.
    fn stop_saves(&mut self, clip: &Path, keep_queued: bool) {
        self.jobs.retain_mut(|entry| {
            if !entry.is_save_of(clip) {
                return true;
            }
            match entry.info.state {
                ExportState::Queued if keep_queued => {
                    entry.info.state = ExportState::Cancelled;
                    true
                }
                ExportState::Queued => false,
                ExportState::Running { .. } => {
                    entry.cancel.store(true, Ordering::Relaxed);
                    true
                }
                _ => true,
            }
        });
    }
}

impl Entry {
    /// True for an unfinished `Save` of the clip at `clip`.
    fn is_save_of(&self, clip: &Path) -> bool {
        let request = &self.task.request;
        request.output == ExportOutput::Save
            && request.clip_path == clip
            && !self.info.state.is_finished()
    }
}

struct Shared {
    backend: Arc<dyn Backend>,
    runner: ExportRunner,
    state: Mutex<QueueState>,
    /// Wakes the worker for a new job, a new recorder status or the shutdown, and
    /// [`ExportQueue::revert_to_original`] at the end of each job.
    wake: Condvar,
    sink: Mutex<Option<EventSink>>,
    /// Held while a list is taken and sent, so the window gets the lists in the order of
    /// the changes.
    order: Mutex<()>,
}

/// The export queue of the app: one worker, jobs with a settings snapshot, cancel, retry,
/// `Wait for game` and the copy rule, one event.
pub struct ExportQueue {
    shared: Arc<Shared>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn now_unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

impl ExportQueue {
    /// A queue whose jobs run [`Backend::run_export`] of `backend`.
    pub fn new(backend: Arc<dyn Backend>) -> Self {
        let runner = Arc::clone(&backend);
        Self::with_runner(
            backend,
            Arc::new(move |task, progress, cancel| runner.run_export(task, progress, cancel)),
        )
    }

    /// A queue that checks requests, reads the config and the recorder status, and copies
    /// through `backend`, and runs each job with `runner`.
    fn with_runner(backend: Arc<dyn Backend>, runner: ExportRunner) -> Self {
        Self {
            shared: Arc::new(Shared {
                backend,
                runner,
                state: Mutex::new(QueueState {
                    jobs: Vec::new(),
                    next_id: 1,
                    closed: false,
                }),
                wake: Condvar::new(),
                sink: Mutex::new(None),
                order: Mutex::new(()),
            }),
            worker: Mutex::new(None),
        }
    }

    /// Send each later [`UiEvent::Exports`] to `sink`.
    pub fn subscribe(&self, sink: EventSink) {
        *lock(&self.shared.sink) = Some(sink);
    }

    /// Add a job at the end of the queue and return its ID at once. The request must pass
    /// [`Backend::check_export`] (the clip exists, the edits fit it, "Save copy" has only
    /// cuts); the job keeps the config of this moment.
    pub fn add(&self, request: ExportRequest) -> Result<u64, BackendError> {
        self.shared.backend.check_export(&request)?;
        let settings = self.shared.backend.read_config()?;
        let id = {
            let mut state = lock(&self.shared.state);
            if state.closed {
                return Err(BackendError::InvalidInput("the app exits".into()));
            }
            let task = Arc::new(ExportTask {
                request: request.clone(),
                settings,
            });
            state.push(&request, task)
        };
        self.started()?;
        Ok(id)
    }

    /// `Copy` of the editor (Ctrl+C): put the clip at `path` on the clipboard in its current
    /// state.
    ///
    /// - No stored edits, or an edited version that is the render of the stored edits: the
    ///   current version goes to the clipboard at once ([`ClipCopy::Copied`]). `target` does
    ///   not count here: the edits are rendered.
    /// - Edits that are not rendered yet: a `Save` of them with a copy joins the queue
    ///   ([`ClipCopy::Queued`]), with `target` (the target that the editor shows), else the
    ///   target of the last export of the clip, else the Fit target of its own limit, else
    ///   `Fit 20 MB`. A `Save` of the same edits and target with a copy that runs or waits
    ///   already: its ID, and no second job.
    pub fn copy_clip(
        &self,
        path: &Path,
        target: Option<ExportTarget>,
    ) -> Result<ClipCopy, BackendError> {
        let backend = &self.shared.backend;
        let clip = backend.clip(path)?;
        let original = clip.original();
        let edits = backend
            .clip_edits(path)?
            .filter(|edits| has_edits(edits, original.duration_ms));
        let rendered = clip.edited.as_ref().is_some_and(|v| v.up_to_date);
        let edits = match edits {
            Some(edits) if !rendered => edits,
            _ => {
                backend.copy_to_clipboard(&[path.to_path_buf()])?;
                return Ok(ClipCopy::Copied {
                    path: clip.current_file().to_path_buf(),
                });
            }
        };
        let target = target
            .or(clip.last_target)
            .unwrap_or_else(|| ExportTarget::for_limit(original.limit_bytes));
        if let Some(id) = self.shared.pending_save(path, &edits, target) {
            return Ok(ClipCopy::Queued { id });
        }
        let id = self.add(ExportRequest {
            clip_path: path.to_path_buf(),
            edits,
            target,
            copy_to_clipboard: true,
            keyframe_copy: false,
            output: ExportOutput::Save,
        })?;
        Ok(ClipCopy::Queued { id })
    }

    /// `Original` of the clip at `path`: its queued `Save` jobs become cancelled and a running
    /// one stops (its `Save as new` jobs go on); after the running one ended,
    /// [`Backend::revert_to_original`] sends the edited version to the recycler, so no `Save`
    /// writes it again. A running `Save` that does not end within [`SAVE_STOP`] is
    /// [`BackendError::Export`]: the edited version stays.
    pub fn revert_to_original(&self, path: &Path) -> Result<LibraryClip, BackendError> {
        lock(&self.shared.state).stop_saves(path, true);
        self.shared.emit();
        self.shared.wait_saves_ended(path)?;
        self.shared.backend.revert_to_original(path)
    }

    /// `Retry` of a failed or cancelled job: the same request with the same config joins the
    /// end of the queue as a new job, and the old job leaves the list. Returns the new ID.
    /// Another job, or an unknown ID, is [`BackendError::InvalidInput`].
    pub fn retry(&self, id: u64) -> Result<u64, BackendError> {
        let new_id = {
            let mut state = lock(&self.shared.state);
            if state.closed {
                return Err(BackendError::InvalidInput("the app exits".into()));
            }
            let index = state
                .jobs
                .iter()
                .position(|e| {
                    e.info.id == id
                        && matches!(
                            e.info.state,
                            ExportState::Failed { .. } | ExportState::Cancelled
                        )
                })
                .ok_or_else(|| {
                    BackendError::InvalidInput(format!("export {id} is not failed or cancelled"))
                })?;
            let old = state.jobs.remove(index);
            let request = old.task.request.clone();
            state.push(&request, old.task)
        };
        self.started()?;
        Ok(new_id)
    }

    /// `Run now`: each job that waits now starts in its turn, also while a game records with
    /// `Wait for game` on. A later job waits again.
    pub fn run_now(&self) {
        for entry in &mut lock(&self.shared.state).jobs {
            if entry.info.state == ExportState::Queued {
                entry.info.run_now = true;
            }
        }
        self.wake();
        self.shared.emit();
    }

    /// Let the worker look at the config and the recorder status again: the status or the
    /// config changed.
    pub fn wake(&self) {
        self.shared.wake.notify_all();
    }

    /// True while a job runs or waits.
    pub fn has_unfinished(&self) -> bool {
        lock(&self.shared.state)
            .jobs
            .iter()
            .any(|e| !e.info.state.is_finished())
    }

    /// Every job, oldest first.
    pub fn list(&self) -> Vec<QueuedExport> {
        self.shared.list()
    }

    /// Cancel the job `id`. A queued job never runs. A running job stops within 1 s and
    /// deletes its `.part` file; then the next job starts. A finished or unknown job: nothing
    /// happens.
    pub fn cancel(&self, id: u64) {
        let changed = {
            let mut state = lock(&self.shared.state);
            match state.jobs.iter_mut().find(|e| e.info.id == id) {
                Some(entry) if entry.info.state == ExportState::Queued => {
                    entry.info.state = ExportState::Cancelled;
                    true
                }
                Some(entry) => {
                    // The worker sets the state when the export returns.
                    entry.cancel.store(true, Ordering::Relaxed);
                    false
                }
                None => false,
            }
        };
        if changed {
            self.shared.emit();
        }
    }

    /// Remove the finished jobs (done, failed, cancelled). The running and the queued jobs
    /// stay.
    pub fn clear_finished(&self) {
        lock(&self.shared.state)
            .jobs
            .retain(|e| !e.info.state.is_finished());
        self.shared.emit();
    }

    /// The app exits: cancel every job, then wait until the running export stopped and
    /// deleted its `.part` file. Later adds fail.
    pub fn shutdown(&self) {
        {
            let mut state = lock(&self.shared.state);
            state.closed = true;
            for entry in &mut state.jobs {
                entry.cancel.store(true, Ordering::Relaxed);
                if entry.info.state == ExportState::Queued {
                    entry.info.state = ExportState::Cancelled;
                }
            }
        }
        self.shared.wake.notify_all();
        self.shared.emit();
        if let Some(worker) = lock(&self.worker).take()
            && worker.join().is_err()
        {
            tracing::error!("the export worker panicked");
        }
    }

    /// A job joined: start the worker, wake it, send the list.
    fn started(&self) -> Result<(), BackendError> {
        self.start_worker()?;
        self.shared.wake.notify_all();
        self.shared.emit();
        Ok(())
    }

    /// Start the worker thread when it does not run yet.
    fn start_worker(&self) -> Result<(), BackendError> {
        let mut worker = lock(&self.worker);
        if worker.is_none() {
            let shared = Arc::clone(&self.shared);
            *worker = Some(
                std::thread::Builder::new()
                    .name("fn8-export-queue".into())
                    .spawn(move || shared.work())?,
            );
        }
        Ok(())
    }
}

impl Shared {
    fn list(&self) -> Vec<QueuedExport> {
        lock(&self.state)
            .jobs
            .iter()
            .map(|e| e.info.clone())
            .collect()
    }

    /// Send the full list to the window.
    fn emit(&self) {
        let _order = lock(&self.order);
        let Some(sink) = lock(&self.sink).clone() else {
            return;
        };
        sink(UiEvent::Exports { jobs: self.list() });
    }

    fn set_state(&self, id: u64, new: ExportState) {
        if let Some(entry) = lock(&self.state).jobs.iter_mut().find(|e| e.info.id == id) {
            entry.info.state = new;
        }
    }

    /// True while `Wait for game` is on and the recorder records a game. An error of the
    /// config or the pipe counts as no game.
    fn game_records(&self) -> bool {
        let waits = self
            .backend
            .read_config()
            .is_ok_and(|config| config.ui.wait_for_game);
        waits
            && self.backend.status().ok().flatten().is_some_and(|status| {
                matches!(
                    status.state,
                    RecorderState::Buffering | RecorderState::Saving
                ) && status.game.is_some()
            })
    }

    /// The next job to run: the oldest queued job that may start. Waits for a job, or, while
    /// each queued job waits for the game, looks again each [`GAME_CHECK`]. `None`: the app
    /// exits.
    fn next_job(&self) -> Option<(u64, Arc<ExportTask>, Arc<AtomicBool>, u32)> {
        let mut state = lock(&self.state);
        // The answer of `game_records` for this pass: read without the lock of the list.
        let mut game: Option<bool> = None;
        loop {
            if state.closed {
                return None;
            }
            let queued = |e: &Entry| e.info.state == ExportState::Queued;
            if !state.jobs.iter().any(queued) {
                state = self
                    .wake
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner);
                game = None;
                continue;
            }
            let blocked = match game {
                Some(blocked) => blocked,
                None if state.jobs.iter().any(|e| queued(e) && !e.info.run_now) => {
                    drop(state);
                    game = Some(self.game_records());
                    state = lock(&self.state);
                    continue;
                }
                None => false,
            };
            if let Some(entry) = state
                .jobs
                .iter_mut()
                .find(|e| e.info.state == ExportState::Queued && (e.info.run_now || !blocked))
            {
                let total_ms = entry.task.request.edits.output_ms();
                entry.info.state = ExportState::Running {
                    done_ms: 0,
                    total_ms,
                };
                return Some((
                    entry.info.id,
                    Arc::clone(&entry.task),
                    Arc::clone(&entry.cancel),
                    total_ms,
                ));
            }
            state = self
                .wake
                .wait_timeout(state, GAME_CHECK)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
            game = None;
        }
    }

    /// The copy rule: true when no job after `id` has a copy and runs or waits.
    fn last_copy(&self, id: u64) -> bool {
        !lock(&self.state).jobs.iter().any(|e| {
            e.info.id > id && e.task.request.copy_to_clipboard && !e.info.state.is_finished()
        })
    }

    /// The newest `Save` of `edits` with `target` for the clip at `clip` with a copy that runs
    /// or waits.
    fn pending_save(&self, clip: &Path, edits: &ClipEdits, target: ExportTarget) -> Option<u64> {
        lock(&self.state)
            .jobs
            .iter()
            .rev()
            .find(|e| {
                let request = &e.task.request;
                e.is_save_of(clip)
                    && request.copy_to_clipboard
                    && request.edits == *edits
                    && request.target == target
            })
            .map(|e| e.info.id)
    }

    /// Wait up to [`SAVE_STOP`] until no `Save` of the clip at `clip` runs.
    fn wait_saves_ended(&self, clip: &Path) -> Result<(), BackendError> {
        let deadline = Instant::now() + SAVE_STOP;
        let mut state = lock(&self.state);
        while state
            .jobs
            .iter()
            .any(|e| e.is_save_of(clip) && matches!(e.info.state, ExportState::Running { .. }))
        {
            let left = deadline
                .checked_duration_since(Instant::now())
                .ok_or_else(|| BackendError::Export("the save of the clip did not stop".into()))?;
            state = self
                .wake
                .wait_timeout(state, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        Ok(())
    }

    /// Put the clip at `path` (its current version) on the clipboard. A failure keeps the
    /// clip and writes a warning.
    fn copy(&self, path: &Path) -> bool {
        match self.backend.copy_to_clipboard(&[path.to_path_buf()]) {
            Ok(()) => true,
            Err(err) => {
                tracing::warn!("cannot copy the export to the clipboard: {err}");
                false
            }
        }
    }

    /// The clipboard swap after a `Save` of the clip at `clip`: true when it wrote. A failure
    /// writes a warning.
    fn swap(&self, clip: &Path) -> bool {
        self.backend.swap_clipboard(clip).unwrap_or_else(|err| {
            tracing::warn!("cannot look at the clipboard after the save: {err}");
            false
        })
    }

    /// The loop of the worker thread: take the next job, run it, store the result.
    fn work(&self) {
        while let Some((id, task, cancel, total_ms)) = self.next_job() {
            self.emit();

            // The start sent 0%. Then one event for each further whole percent.
            let sent_percent = Cell::new(0u32);
            let progress = |part: f32| {
                let part = part.clamp(0.0, 1.0);
                let percent = (part * 100.0).floor() as u32;
                if percent <= sent_percent.get() {
                    return;
                }
                sent_percent.set(percent);
                let done_ms = (f64::from(part) * f64::from(total_ms)).round() as u32;
                self.set_state(id, ExportState::Running { done_ms, total_ms });
                self.emit();
            };
            // A panic in one export (FFmpeg glue, a bad clip) must not end the worker: the job
            // would stay `Running` and no later job would run.
            let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
                (self.runner)(&task, &progress, &cancel)
            }))
            .unwrap_or_else(|_| {
                Err(BackendError::Export(
                    "the export stopped unexpectedly".into(),
                ))
            });
            let end = match result {
                Ok(clip) => {
                    // The copy rule, else the clipboard swap of a Save: both put the clip on
                    // the clipboard.
                    let copied = (task.request.copy_to_clipboard
                        && self.last_copy(id)
                        && self.copy(&clip.path))
                        || (task.request.output == ExportOutput::Save && self.swap(&clip.path));
                    ExportState::Done {
                        clip: Box::new(clip),
                        copied,
                    }
                }
                Err(_) if cancel.load(Ordering::Relaxed) => ExportState::Cancelled,
                Err(BackendError::Cancelled) => ExportState::Cancelled,
                Err(err) => ExportState::Failed {
                    error: err.to_string(),
                },
            };
            self.set_state(id, end);
            // `revert_to_original` waits for the end of a running Save.
            self.wake.notify_all();
            self.emit();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::sync::atomic::AtomicUsize;
    use std::time::{Duration, Instant};

    use fn8_types::config::EncodeProfile;
    use fn8_types::edit::ClipEdits;

    use super::*;
    use crate::backend::MockBackend;
    use crate::types::{ClipFilter, ExportTarget};

    /// What the fake export does for a clip.
    #[derive(Clone, Copy)]
    enum Fake {
        /// Return a clip at once.
        Quick,
        /// Run until the gate opens or the cancel flag is set.
        Gated,
        /// Fail with an export error.
        Fail,
        /// Panic inside the export.
        Panic,
        /// Send 10,001 progress calls, then return a clip.
        Chatty,
        /// Wait for the gate (or stop at the cancel flag), then run the export of the mock
        /// backend: the result is in its library, so the copy of the queue can put it on the
        /// clipboard.
        Mock,
    }

    struct Bench {
        backend: Arc<MockBackend>,
        queue: ExportQueue,
        clips: Vec<PathBuf>,
        /// The length of each clip of `clips`.
        durations: Vec<u32>,
        /// The clips in the order that the fake export started them.
        ran: Arc<Mutex<Vec<PathBuf>>>,
        /// The task of each run, for the snapshot check.
        tasks: Arc<Mutex<Vec<ExportTask>>>,
        gate: Arc<AtomicBool>,
        /// The most exports that ran at the same time.
        most_at_once: Arc<AtomicUsize>,
        events: Arc<Mutex<Vec<Vec<QueuedExport>>>>,
    }

    impl Bench {
        /// A queue on the mock backend with a fake export: clip `i` of the sample clips does
        /// `fakes[i]`.
        fn new(fakes: &[Fake]) -> Self {
            let backend = Arc::new(MockBackend::new());
            let sample: Vec<LibraryClip> = backend
                .list_clips(&ClipFilter::default())
                .unwrap()
                .into_iter()
                .take(fakes.len())
                .collect();
            let clips: Vec<PathBuf> = sample.iter().map(|c| c.path.clone()).collect();
            let durations: Vec<u32> = sample.iter().map(|c| c.duration_ms).collect();
            let plan: HashMap<PathBuf, Fake> = clips.iter().cloned().zip(fakes.to_vec()).collect();
            let ran = Arc::new(Mutex::new(Vec::new()));
            let tasks = Arc::new(Mutex::new(Vec::new()));
            let gate = Arc::new(AtomicBool::new(false));
            let running = Arc::new(AtomicUsize::new(0));
            let most_at_once = Arc::new(AtomicUsize::new(0));
            let runner: ExportRunner = {
                let (ran, tasks, gate, most, mock) = (
                    Arc::clone(&ran),
                    Arc::clone(&tasks),
                    Arc::clone(&gate),
                    Arc::clone(&most_at_once),
                    Arc::clone(&backend),
                );
                Arc::new(
                    move |task: &ExportTask, progress: &dyn Fn(f32), cancel: &AtomicBool| {
                        let path = task.request.clip_path.clone();
                        let now = running.fetch_add(1, Ordering::SeqCst) + 1;
                        most.fetch_max(now, Ordering::SeqCst);
                        lock(&ran).push(path.clone());
                        lock(&tasks).push(task.clone());
                        let result = match plan[&path] {
                            Fake::Quick => Ok(made(&path)),
                            Fake::Fail => Err(BackendError::Export("encoder stopped".into())),
                            Fake::Panic => panic!("a bug in the export"),
                            Fake::Gated => loop {
                                if cancel.load(Ordering::Relaxed) {
                                    break Err(BackendError::Cancelled);
                                }
                                if gate.load(Ordering::Relaxed) {
                                    break Ok(made(&path));
                                }
                                std::thread::sleep(Duration::from_millis(2));
                            },
                            Fake::Chatty => {
                                for i in 0..=10_000 {
                                    progress(i as f32 / 10_000.0);
                                }
                                Ok(made(&path))
                            }
                            Fake::Mock => loop {
                                if gate.load(Ordering::Relaxed) {
                                    break mock.run_export(task, progress, cancel);
                                }
                                if cancel.load(Ordering::Relaxed) {
                                    break Err(BackendError::Cancelled);
                                }
                                std::thread::sleep(Duration::from_millis(2));
                            },
                        };
                        running.fetch_sub(1, Ordering::SeqCst);
                        result
                    },
                )
            };
            let queue = ExportQueue::with_runner(backend.clone(), runner);
            let events = Arc::new(Mutex::new(Vec::new()));
            let seen = Arc::clone(&events);
            queue.subscribe(Arc::new(move |event| {
                if let UiEvent::Exports { jobs } = event {
                    lock(&seen).push(jobs);
                }
            }));
            Self {
                backend,
                queue,
                clips,
                durations,
                ran,
                tasks,
                gate,
                most_at_once,
                events,
            }
        }

        fn add(&self, clip: usize) -> u64 {
            self.add_with(clip, false)
        }

        /// Add an export of clip `clip`; `copy`: the request asks for the clipboard.
        fn add_with(&self, clip: usize, copy: bool) -> u64 {
            self.queue
                .add(ExportRequest {
                    clip_path: self.clips[clip].clone(),
                    edits: ClipEdits::new(self.durations[clip]),
                    target: ExportTarget::Fit20Mb,
                    copy_to_clipboard: copy,
                    keyframe_copy: false,
                    output: ExportOutput::SaveAsNew,
                })
                .unwrap()
        }

        /// Turn `Wait for game` on or off in the config of the mock backend.
        fn wait_for_game(&self, on: bool) {
            let mut config = self.backend.read_config().unwrap();
            config.ui.wait_for_game = on;
            self.backend.write_config(&config).unwrap();
            self.queue.wake();
        }

        fn state(&self, id: u64) -> ExportState {
            self.queue
                .list()
                .into_iter()
                .find(|j| j.id == id)
                .expect("the job is in the list")
                .state
        }

        /// Wait up to 5 s until `done` holds for the list.
        fn wait(&self, done: impl Fn(&[QueuedExport]) -> bool) {
            let deadline = Instant::now() + Duration::from_secs(5);
            while !done(&self.queue.list()) {
                assert!(
                    Instant::now() < deadline,
                    "timeout: {:?}",
                    self.queue.list()
                );
                std::thread::sleep(Duration::from_millis(1));
            }
        }

        fn wait_all_finished(&self) {
            self.wait(|jobs| jobs.iter().all(|j| j.state.is_finished()));
        }

        fn ran(&self) -> Vec<PathBuf> {
            lock(&self.ran).clone()
        }
    }

    /// The clip that the fake export makes.
    fn made(source: &std::path::Path) -> LibraryClip {
        let mut clip = MockBackend::new()
            .list_clips(&ClipFilter::default())
            .unwrap()
            .into_iter()
            .find(|c| c.path == source)
            .unwrap();
        clip.meta.path = source.with_extension("export.mp4");
        clip
    }

    fn running(state: &ExportState) -> bool {
        matches!(state, ExportState::Running { .. })
    }

    #[test]
    fn three_jobs_run_one_at_a_time_in_order() {
        let bench = Bench::new(&[Fake::Gated, Fake::Quick, Fake::Quick]);
        let ids = [bench.add(0), bench.add(1), bench.add(2)];
        assert_eq!(ids, [1, 2, 3]);
        bench.wait(|jobs| running(&jobs[0].state));
        assert_eq!(bench.state(2), ExportState::Queued);
        assert_eq!(bench.state(3), ExportState::Queued);
        bench.gate.store(true, Ordering::Relaxed);
        bench.wait_all_finished();
        assert_eq!(bench.ran(), bench.clips);
        assert_eq!(bench.most_at_once.load(Ordering::SeqCst), 1);
        for (id, clip) in ids.iter().zip(&bench.clips) {
            assert_eq!(
                bench.state(*id),
                ExportState::Done {
                    clip: Box::new(made(clip)),
                    copied: false
                }
            );
        }
        let last = lock(&bench.events).last().cloned().unwrap();
        assert_eq!(
            last,
            bench.queue.list(),
            "the last event has the final list"
        );
    }

    #[test]
    fn a_cancelled_queued_job_never_runs() {
        let bench = Bench::new(&[Fake::Gated, Fake::Quick, Fake::Quick]);
        let first = bench.add(0);
        let second = bench.add(1);
        let third = bench.add(2);
        bench.wait(|jobs| running(&jobs[0].state));
        bench.queue.cancel(second);
        assert_eq!(bench.state(second), ExportState::Cancelled);
        bench.gate.store(true, Ordering::Relaxed);
        bench.wait_all_finished();
        assert_eq!(
            bench.ran(),
            vec![bench.clips[0].clone(), bench.clips[2].clone()]
        );
        assert!(matches!(bench.state(first), ExportState::Done { .. }));
        assert!(matches!(bench.state(third), ExportState::Done { .. }));
        // A cancel of a finished job changes nothing.
        bench.queue.cancel(first);
        bench.queue.cancel(99);
        assert!(matches!(bench.state(first), ExportState::Done { .. }));
    }

    #[test]
    fn a_cancelled_running_job_stops_within_1_s_and_the_next_starts() {
        let bench = Bench::new(&[Fake::Gated, Fake::Quick]);
        let first = bench.add(0);
        let second = bench.add(1);
        bench.wait(|jobs| running(&jobs[0].state));
        let asked = Instant::now();
        bench.queue.cancel(first);
        bench.wait(|jobs| jobs[1].state != ExportState::Queued);
        let elapsed = asked.elapsed();
        assert!(
            elapsed <= Duration::from_secs(1),
            "the next job started {elapsed:?} after the cancel"
        );
        assert_eq!(bench.state(first), ExportState::Cancelled);
        bench.wait_all_finished();
        assert!(matches!(bench.state(second), ExportState::Done { .. }));
    }

    #[test]
    fn a_failed_job_does_not_stop_the_queue() {
        let bench = Bench::new(&[Fake::Quick, Fake::Fail, Fake::Quick]);
        let ids = [bench.add(0), bench.add(1), bench.add(2)];
        bench.wait_all_finished();
        assert_eq!(
            bench.state(ids[1]),
            ExportState::Failed {
                error: "export error: encoder stopped".into()
            }
        );
        assert!(matches!(bench.state(ids[2]), ExportState::Done { .. }));
        assert_eq!(bench.ran(), bench.clips);
    }

    #[test]
    fn a_panicking_export_fails_its_job_and_the_queue_goes_on() {
        let bench = Bench::new(&[Fake::Panic, Fake::Quick]);
        let ids = [bench.add(0), bench.add(1)];
        bench.wait_all_finished();
        assert!(matches!(bench.state(ids[0]), ExportState::Failed { .. }));
        assert!(matches!(bench.state(ids[1]), ExportState::Done { .. }));
    }

    #[test]
    fn a_job_keeps_the_config_of_its_add() {
        let bench = Bench::new(&[Fake::Gated, Fake::Quick]);
        bench.add(0);
        let before = bench.backend.read_config().unwrap();
        assert_eq!(before.clip.profile, EncodeProfile::Fluid);
        bench.add(1);
        bench.wait(|jobs| running(&jobs[0].state));
        let mut changed = before.clone();
        changed.clip.profile = EncodeProfile::Classic;
        changed.audio.bitrate = 96_000;
        changed.advanced.enabled = true;
        bench.backend.write_config(&changed).unwrap();
        bench.gate.store(true, Ordering::Relaxed);
        bench.wait_all_finished();
        let tasks = lock(&bench.tasks).clone();
        assert_eq!(tasks.len(), 2);
        assert_eq!(tasks[1].request.clip_path, bench.clips[1]);
        assert_eq!(
            tasks[1].settings, before,
            "the job runs with the config of its add"
        );
        assert_eq!(tasks[1].settings.clip_encode(), before.clip_encode());
    }

    #[test]
    fn one_job_sends_at_most_101_progress_events() {
        let bench = Bench::new(&[Fake::Chatty]);
        let id = bench.add(0);
        bench.wait_all_finished();
        let progress: Vec<(u32, u32)> = lock(&bench.events)
            .iter()
            .filter_map(|jobs| match jobs.iter().find(|j| j.id == id)?.state {
                ExportState::Running { done_ms, total_ms } => Some((done_ms, total_ms)),
                _ => None,
            })
            .collect();
        assert!(
            progress.len() <= 101,
            "{} progress events for one job",
            progress.len()
        );
        assert!(progress.len() >= 100, "{} progress events", progress.len());
        assert!(
            progress.windows(2).all(|w| w[0].0 < w[1].0),
            "progress grows"
        );
        let total = bench.durations[0];
        assert_eq!(progress.first(), Some(&(0, total)));
        assert_eq!(progress.last(), Some(&(total, total)));
    }

    #[test]
    fn clear_finished_keeps_the_running_and_the_queued_jobs() {
        let bench = Bench::new(&[
            Fake::Quick,
            Fake::Fail,
            Fake::Quick,
            Fake::Gated,
            Fake::Quick,
        ]);
        bench.add(0);
        bench.add(1);
        bench.wait_all_finished();
        let cancelled = bench.add(2);
        let gated = bench.add(3);
        let queued = bench.add(4);
        bench.queue.cancel(cancelled);
        bench.wait(|jobs| jobs.iter().any(|j| j.id == gated && running(&j.state)));
        bench.queue.clear_finished();
        let left: Vec<u64> = bench.queue.list().iter().map(|j| j.id).collect();
        assert_eq!(left, vec![gated, queued]);
        assert_eq!(bench.state(queued), ExportState::Queued);
        bench.gate.store(true, Ordering::Relaxed);
        bench.wait_all_finished();
    }

    #[test]
    fn shutdown_cancels_every_job_and_refuses_new_ones() {
        let bench = Bench::new(&[Fake::Gated, Fake::Quick]);
        let first = bench.add(0);
        let second = bench.add(1);
        bench.wait(|jobs| running(&jobs[0].state));
        let asked = Instant::now();
        bench.queue.shutdown();
        assert!(asked.elapsed() <= Duration::from_secs(1));
        assert_eq!(bench.state(first), ExportState::Cancelled);
        assert_eq!(bench.state(second), ExportState::Cancelled);
        assert_eq!(bench.ran(), vec![bench.clips[0].clone()]);
        let request = lock(&bench.tasks)[0].request.clone();
        assert!(bench.queue.add(request).is_err());
    }

    #[test]
    fn a_request_that_fails_its_check_joins_no_queue() {
        let bench = Bench::new(&[Fake::Quick]);
        let mut request = ExportRequest {
            clip_path: bench.clips[0].clone(),
            edits: ClipEdits::new(bench.durations[0]),
            target: ExportTarget::Fit20Mb,
            copy_to_clipboard: false,
            keyframe_copy: true,
            output: ExportOutput::SaveAsNew,
        };
        assert!(bench.queue.add(request.clone()).is_err());
        request.keyframe_copy = false;
        request.clip_path = PathBuf::from(r"C:\Users\Sam\Videos\fn8\missing.mp4");
        assert!(matches!(
            bench.queue.add(request),
            Err(BackendError::NotFound(_))
        ));
        assert!(bench.queue.list().is_empty());
    }

    /// The mock status records `Valorant` (buffering, a game): with `Wait for game` on, no
    /// job starts. `Run now` starts the jobs that wait at that moment; the end of the game
    /// starts the rest.
    #[test]
    fn wait_for_game_holds_new_jobs_until_run_now_or_the_end_of_the_game() {
        let bench = Bench::new(&[Fake::Quick, Fake::Quick, Fake::Quick]);
        let status = bench.backend.status().unwrap().unwrap();
        assert_eq!(status.state, RecorderState::Buffering);
        assert!(status.game.is_some());
        bench.wait_for_game(true);
        let first = bench.add(0);
        let second = bench.add(1);
        // More than 2 looks of the worker (each second): the jobs still wait.
        std::thread::sleep(GAME_CHECK * 2 + Duration::from_millis(300));
        assert_eq!(bench.state(first), ExportState::Queued);
        assert_eq!(bench.state(second), ExportState::Queued);
        assert!(bench.ran().is_empty());

        bench.queue.run_now();
        bench.wait(|jobs| jobs.iter().take(2).all(|j| j.state.is_finished()));
        assert_eq!(bench.ran(), bench.clips[..2]);
        // A job after `Run now` waits for the game again.
        let third = bench.add(2);
        std::thread::sleep(GAME_CHECK + Duration::from_millis(300));
        assert_eq!(bench.state(third), ExportState::Queued);

        // The game ends: the buffer is off, and the queue goes on within one look.
        bench.backend.set_buffer(false).unwrap();
        let ended = Instant::now();
        bench.wait_all_finished();
        assert!(ended.elapsed() <= GAME_CHECK + Duration::from_millis(500));
        assert!(matches!(bench.state(third), ExportState::Done { .. }));
    }

    #[test]
    fn a_running_job_finishes_when_wait_for_game_turns_on() {
        let bench = Bench::new(&[Fake::Gated, Fake::Quick]);
        let first = bench.add(0);
        bench.wait(|jobs| running(&jobs[0].state));
        bench.wait_for_game(true);
        let second = bench.add(1);
        bench.gate.store(true, Ordering::Relaxed);
        bench.wait(|jobs| jobs[0].state.is_finished());
        assert!(matches!(bench.state(first), ExportState::Done { .. }));
        std::thread::sleep(GAME_CHECK + Duration::from_millis(300));
        assert_eq!(bench.state(second), ExportState::Queued);
        // Off again: the job starts at the next wake.
        bench.wait_for_game(false);
        bench.wait_all_finished();
        assert!(matches!(bench.state(second), ExportState::Done { .. }));
    }

    #[test]
    fn retry_adds_the_same_request_and_config_at_the_end() {
        let bench = Bench::new(&[Fake::Fail, Fake::Gated, Fake::Quick]);
        let failed = bench.add(0);
        bench.wait_all_finished();
        let config = bench.backend.read_config().unwrap();
        let running_id = bench.add(1);
        bench.wait(|jobs| jobs.iter().any(|j| j.id == running_id && running(&j.state)));
        let cancelled = bench.add(2);
        bench.queue.cancel(cancelled);
        // A later change of the settings does not change the retry.
        let mut changed = config.clone();
        changed.clip.profile = EncodeProfile::Classic;
        bench.backend.write_config(&changed).unwrap();

        // Only a failed or cancelled job can retry.
        assert!(bench.queue.retry(running_id).is_err());
        assert!(bench.queue.retry(99).is_err());
        let retried = bench.queue.retry(failed).unwrap();
        let again = bench.queue.retry(cancelled).unwrap();
        assert!(retried > cancelled && again > retried);
        let ids: Vec<u64> = bench.queue.list().iter().map(|j| j.id).collect();
        assert_eq!(
            ids,
            vec![running_id, retried, again],
            "the old rows go away"
        );
        bench.gate.store(true, Ordering::Relaxed);
        bench.wait_all_finished();
        let tasks = lock(&bench.tasks).clone();
        let retry_task = tasks.last().unwrap();
        assert_eq!(retry_task.request.clip_path, bench.clips[2]);
        assert_eq!(retry_task.settings, config, "the config of the first add");
        assert!(matches!(bench.state(retried), ExportState::Failed { .. }));
        assert!(matches!(bench.state(again), ExportState::Done { .. }));
        // A done job cannot retry.
        assert!(bench.queue.retry(again).is_err());
    }

    #[test]
    fn only_the_last_job_with_a_copy_copies() {
        let bench = Bench::new(&[Fake::Mock, Fake::Mock, Fake::Mock]);
        let first = bench.add_with(0, true);
        let second = bench.add_with(1, true);
        let third = bench.add_with(2, false);
        bench.gate.store(true, Ordering::Relaxed);
        bench.wait_all_finished();
        let done = |id| match bench.state(id) {
            ExportState::Done { clip, copied } => (clip.meta.path, copied),
            other => panic!("job {id}: {other:?}"),
        };
        let (_, first_copied) = done(first);
        let (second_path, second_copied) = done(second);
        let (_, third_copied) = done(third);
        assert!(!first_copied, "a later job with a copy waited");
        assert!(second_copied, "no later job with a copy");
        assert!(!third_copied, "the request asked for no copy");
        assert_eq!(bench.backend.audit_log().copied_paths, vec![second_path]);
    }

    #[test]
    fn a_single_export_with_a_copy_copies() {
        let bench = Bench::new(&[Fake::Mock]);
        let id = bench.add_with(0, true);
        bench.gate.store(true, Ordering::Relaxed);
        bench.wait_all_finished();
        assert!(matches!(
            bench.state(id),
            ExportState::Done { copied: true, .. }
        ));
        assert_eq!(bench.backend.audit_log().copied_paths.len(), 1);
    }

    /// The close rule on the events of a queue: a close with jobs hides, the app exits after
    /// the last job, and a close with no jobs exits at once.
    #[test]
    fn a_close_with_jobs_exits_after_the_last_job() {
        let bench = Bench::new(&[Fake::Gated, Fake::Quick]);
        let rule = Arc::new(crate::close_rule::CloseRule::default());
        let exits = Arc::new(AtomicUsize::new(0));
        {
            let (rule, exits) = (Arc::clone(&rule), Arc::clone(&exits));
            bench.queue.subscribe(Arc::new(move |event| {
                if let UiEvent::Exports { jobs } = event
                    && rule.on_queue_change(jobs.iter().any(|j| !j.state.is_finished()))
                {
                    exits.fetch_add(1, Ordering::SeqCst);
                }
            }));
        }
        bench.add(0);
        bench.add(1);
        bench.wait(|jobs| running(&jobs[0].state));
        assert_eq!(
            rule.on_close(bench.queue.has_unfinished()),
            crate::close_rule::CloseAction::Hide
        );
        assert_eq!(exits.load(Ordering::SeqCst), 0, "the jobs go on");
        bench.gate.store(true, Ordering::Relaxed);
        bench.wait_all_finished();
        let deadline = Instant::now() + Duration::from_secs(5);
        while exits.load(Ordering::SeqCst) == 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(
            exits.load(Ordering::SeqCst),
            1,
            "one exit after the last job"
        );
        assert_eq!(
            rule.on_close(bench.queue.has_unfinished()),
            crate::close_rule::CloseAction::Exit
        );
    }

    /// Edits that cut the end of a clip of `duration_ms` at `end_ms`.
    fn trimmed(duration_ms: u32, end_ms: u32) -> ClipEdits {
        let mut edits = ClipEdits::new(duration_ms);
        edits.end_ms = end_ms;
        edits
    }

    impl Bench {
        /// Add a `Save` of clip `clip` with `edits` and no copy.
        fn save(&self, clip: usize, edits: ClipEdits) -> u64 {
            self.queue
                .add(ExportRequest {
                    clip_path: self.clips[clip].clone(),
                    edits,
                    target: ExportTarget::Fit20Mb,
                    copy_to_clipboard: false,
                    keyframe_copy: false,
                    output: ExportOutput::Save,
                })
                .unwrap()
        }
    }

    /// The clipboard swap with the fake clipboard of the mock backend: a `Save` replaces the
    /// original of the same clip on the clipboard (the F8 copy) with its new edited version,
    /// also without a copy in the request. Any other content stays, and nothing is written.
    #[test]
    fn a_save_swaps_only_the_original_of_its_clip_on_the_clipboard() {
        let bench = Bench::new(&[Fake::Mock, Fake::Mock]);
        bench.gate.store(true, Ordering::Relaxed);
        let clip = bench.clips[0].clone();
        let edited = fn8_library::edited_path(&clip);
        let duration = bench.durations[0];

        bench.backend.set_clipboard(Some(vec![clip.clone()]));
        let id = bench.save(0, trimmed(duration, 20_000));
        bench.wait_all_finished();
        // The swap wrote: the job reports the copy.
        assert!(matches!(
            bench.state(id),
            ExportState::Done { copied: true, .. }
        ));
        assert_eq!(bench.backend.clipboard(), Some(vec![edited.clone()]));
        assert_eq!(bench.backend.audit_log().copied_paths, vec![edited.clone()]);

        // Anything else on the clipboard stays: another clip, two files, no file list.
        let other = bench.clips[1].clone();
        for content in [
            Some(vec![other.clone()]),
            Some(vec![clip.clone(), other.clone()]),
            None,
        ] {
            bench.backend.set_clipboard(content.clone());
            let id = bench.save(0, trimmed(duration, 15_000));
            bench.wait_all_finished();
            assert_eq!(bench.backend.clipboard(), content);
            assert!(matches!(
                bench.state(id),
                ExportState::Done { copied: false, .. }
            ));
        }
        // A Save as new of the clip makes a new clip: no swap.
        bench.backend.set_clipboard(Some(vec![other.clone()]));
        bench.add(1);
        bench.wait_all_finished();
        assert_eq!(bench.backend.clipboard(), Some(vec![other]));
        assert_eq!(
            bench.backend.audit_log().copied_paths,
            vec![edited],
            "one write in the whole test"
        );
    }

    /// Copy in flight (Ctrl+C in the editor), the 3 cases: no edits (at once), edits not
    /// rendered yet (one Save with a copy, also for a second Ctrl+C), edits rendered and
    /// unchanged (at once, the edited version).
    #[test]
    fn copy_clip_copies_at_once_or_adds_one_save_with_a_copy() {
        let bench = Bench::new(&[Fake::Mock, Fake::Mock, Fake::Mock, Fake::Mock, Fake::Mock]);
        let clip = bench.clips[0].clone();
        let duration = bench.durations[0];

        // With the target that the editor shows: Fit 50 MB.
        let shown = Some(ExportTarget::Fit50Mb);

        // 1. No edits: the original at once.
        assert_eq!(
            bench.queue.copy_clip(&clip, shown).unwrap(),
            ClipCopy::Copied { path: clip.clone() }
        );
        assert_eq!(bench.backend.clipboard(), Some(vec![clip.clone()]));
        assert!(bench.queue.list().is_empty());

        // 2. Edits that are not rendered: one Save with a copy and the shown target. A second
        // Ctrl+C follows it.
        let edits = trimmed(duration, 20_000);
        bench.backend.set_clip_edits(&clip, Some(&edits)).unwrap();
        let ClipCopy::Queued { id } = bench.queue.copy_clip(&clip, shown).unwrap() else {
            panic!("the edits are not rendered");
        };
        assert_eq!(
            bench.queue.copy_clip(&clip, shown).unwrap(),
            ClipCopy::Queued { id }
        );
        let jobs = bench.queue.list();
        assert_eq!(jobs.len(), 1, "one job for 2 presses");
        assert_eq!(jobs[0].output, ExportOutput::Save);
        assert_eq!(jobs[0].target, ExportTarget::Fit50Mb);
        bench.gate.store(true, Ordering::Relaxed);
        bench.wait_all_finished();
        let edited = fn8_library::edited_path(&clip);
        assert!(matches!(
            bench.state(id),
            ExportState::Done { copied: true, .. }
        ));
        assert_eq!(bench.backend.clipboard(), Some(vec![edited.clone()]));
        let tasks = lock(&bench.tasks).clone();
        assert_eq!(tasks.len(), 1);
        assert_eq!(tasks[0].request.edits, edits);
        assert!(tasks[0].request.copy_to_clipboard);

        // 3. Rendered and unchanged: the edited version at once, no new job.
        bench.backend.set_clipboard(None);
        assert_eq!(
            bench.queue.copy_clip(&clip, shown).unwrap(),
            ClipCopy::Copied {
                path: edited.clone()
            }
        );
        assert_eq!(bench.backend.clipboard(), Some(vec![edited]));
        assert_eq!(bench.queue.list().len(), 1);

        // Without a shown target, the default of decision 7: the last export of the clip,
        // else the Fit target of its own limit.
        let elden = bench.clips[4].clone();
        let elden_ms = bench.durations[4];
        bench
            .backend
            .set_clip_edits(&elden, Some(&trimmed(elden_ms, 40_000)))
            .unwrap();
        let target = |copy: ClipCopy| match copy {
            ClipCopy::Queued { id } => {
                bench.wait_all_finished();
                bench
                    .queue
                    .list()
                    .into_iter()
                    .find(|j| j.id == id)
                    .unwrap()
                    .target
            }
            other => panic!("{other:?}"),
        };
        assert_eq!(
            target(bench.queue.copy_clip(&elden, None).unwrap()),
            ExportTarget::Fit50Mb,
            "the limit of the clip is 50 MB"
        );
        let custom = ExportTarget::Custom {
            limit_bytes: 8_000_000,
            max_height: None,
            max_fps: None,
        };
        bench
            .queue
            .add(ExportRequest {
                clip_path: elden.clone(),
                edits: ClipEdits::new(elden_ms),
                target: custom,
                copy_to_clipboard: false,
                keyframe_copy: false,
                output: ExportOutput::SaveAsNew,
            })
            .unwrap();
        bench.wait_all_finished();
        bench
            .backend
            .set_clip_edits(&elden, Some(&trimmed(elden_ms, 30_000)))
            .unwrap();
        assert_eq!(target(bench.queue.copy_clip(&elden, None).unwrap()), custom);
    }

    /// `Original` cancels the queued and the running `Save` jobs of its clip, never its
    /// `Save as new` jobs, and reverts only after the running `Save` ended; the clipboard
    /// follows the clip.
    #[test]
    fn original_cancels_the_saves_of_its_clip_only() {
        let bench = Bench::new(&[Fake::Mock, Fake::Mock]);
        let clip = bench.clips[0].clone();
        let duration = bench.durations[0];
        let edited = fn8_library::edited_path(&clip);
        let save_as_new = |clip: usize| {
            bench
                .queue
                .add(ExportRequest {
                    clip_path: bench.clips[clip].clone(),
                    edits: ClipEdits::new(bench.durations[clip]),
                    target: ExportTarget::Fit20Mb,
                    copy_to_clipboard: false,
                    keyframe_copy: false,
                    output: ExportOutput::SaveAsNew,
                })
                .unwrap()
        };

        // An edited version on the clipboard, then a running Save and a waiting Save as new.
        bench.gate.store(true, Ordering::Relaxed);
        let edits = trimmed(duration, 20_000);
        bench.backend.set_clip_edits(&clip, Some(&edits)).unwrap();
        bench.save(0, edits.clone());
        bench.wait_all_finished();
        bench.backend.set_clipboard(Some(vec![edited.clone()]));
        bench.gate.store(false, Ordering::Relaxed);
        let saving = bench.save(0, trimmed(duration, 10_000));
        let new_clip = save_as_new(0);
        bench.wait(|jobs| jobs.iter().any(|j| j.id == saving && running(&j.state)));

        let card = bench.queue.revert_to_original(&clip).unwrap();
        assert_eq!(bench.state(saving), ExportState::Cancelled);
        // The Save as new of the clip goes on (it starts once the Save stopped).
        assert!(!bench.state(new_clip).is_finished());
        assert_eq!(card.edited, None, "no Save wrote it again");
        assert_eq!(bench.backend.clip_edits(&clip).unwrap(), Some(edits));
        assert_eq!(
            bench.backend.clipboard(),
            Some(vec![clip.clone()]),
            "the clipboard follows its clip"
        );

        // A queued Save becomes cancelled; the running Save as new of the clip runs on.
        bench.wait(|jobs| jobs.iter().any(|j| j.id == new_clip && running(&j.state)));
        let queued = bench.save(0, trimmed(duration, 12_000));
        bench.queue.revert_to_original(&clip).unwrap();
        assert_eq!(bench.state(queued), ExportState::Cancelled);
        assert!(running(&bench.state(new_clip)));
        bench.gate.store(true, Ordering::Relaxed);
        bench.wait_all_finished();
        assert!(matches!(bench.state(new_clip), ExportState::Done { .. }));
        assert_eq!(bench.backend.clip(&clip).unwrap().edited, None);
    }

    /// A new `Save` of a clip replaces its older `Save` job: a queued one leaves the queue, a
    /// running one is cancelled; then the new one runs. Other clips keep their jobs.
    #[test]
    fn a_new_save_replaces_the_older_save_of_its_clip() {
        let bench = Bench::new(&[Fake::Mock, Fake::Mock]);
        let (first, second) = (bench.durations[0], bench.durations[1]);
        let saving = bench.save(0, trimmed(first, 20_000));
        bench.wait(|jobs| running(&jobs[0].state));
        let queued = bench.save(1, trimmed(second, 20_000));
        let other_clip = bench.add(1);

        let replaces_queued = bench.save(1, trimmed(second, 10_000));
        let ids: Vec<u64> = bench.queue.list().iter().map(|j| j.id).collect();
        assert_eq!(
            ids,
            vec![saving, other_clip, replaces_queued],
            "the queued Save left the queue; the Save as new stays"
        );
        assert!(!ids.contains(&queued));

        let replaces_running = bench.save(0, trimmed(first, 5_000));
        bench.wait(|jobs| {
            jobs.iter()
                .any(|j| j.id == saving && j.state == ExportState::Cancelled)
        });
        bench.gate.store(true, Ordering::Relaxed);
        bench.wait_all_finished();
        for id in [other_clip, replaces_queued, replaces_running] {
            assert!(matches!(bench.state(id), ExportState::Done { .. }), "{id}");
        }
        let duration = |clip: usize| bench.backend.clip(&bench.clips[clip]).unwrap().duration_ms;
        assert_eq!(
            duration(0),
            5_000,
            "the newest Save of each clip is its edited version"
        );
        assert_eq!(duration(1), 10_000);
    }
}
