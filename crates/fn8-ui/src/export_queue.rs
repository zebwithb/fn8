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
//! - `Wait for game` (`ui.wait_for_game`, owner yes 2026-12-06, on by default since 2026-12-09):
//!   while it is on and the recorder records a game (the state is buffering or saving, and the
//!   status names a game),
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
//! - Subtitles jobs (WP-SB2, `design/v2/spec.md` sections 18.5 and 18.12) are jobs of the
//!   same queue ([`JobKind`]): [`ExportQueue::start_subtitles`] (`Start`, U) and
//!   [`ExportQueue::clip_saved`] (`Auto subtitles` after a save with F8).
//!   Cancel, `Retry`, `Wait for game` and `Run now` work for a job from the editor as for an
//!   export. An automatic job starts only while no game records and no other job runs or
//!   waits (whatever `Wait for game` says), `Run now` does not start it, and it does not keep
//!   the app open ([`ExportQueue::has_unfinished`]). The end of a job stores the transcript
//!   with the clip and writes the subtitles into the stored edits when the clip has none;
//!   nothing else of the clip changes. When no subtitles job runs or
//!   waits, the speech model and the voice model leave the RAM
//!   ([`Backend::release_subtitle_model`]).
//! - The voice split (WP-SB4, `design/v2/spec.md` section 22.11): with the voice model on
//!   the disk, a subtitles job splits the voices after the speech part, 1 percent for both
//!   parts (`Running::step`). A failed split keeps the lines with the speaker of their track
//!   and fails the job. [`ExportQueue::split_voices`] (`Split voices`, kind `split_voices`)
//!   splits the lines of the edits again: the owner, the words and the times stay.
//! - The disk check (WP-MD2): before an export starts, the queue reads the free space of the
//!   drive of the clip. An export that would not fit (`fn8_types::ipc::DiskState::of`: the
//!   size limit of the target, else the size of the source, plus 500 MB) does not start: it
//!   fails with [`BackendError::DiskFull`] and stays in the list, so `Retry` can run it later.

use std::cell::Cell;
use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use fn8_subtitles::{JobProgress, JobStep, ModelState, VoiceStore};
use fn8_types::config::Config;
use fn8_types::edit::{ClipEdits, SubtitleLine, SubtitleStyle, Transcript, VoiceSplit, VoiceTrack};
use fn8_types::events::RecorderState;
use fn8_types::ipc::DiskState;

use crate::backend::{Backend, EventSink};
use crate::error::BackendError;
use crate::speakers::store_edits;
use crate::types::{
    ClipCopy, ExportOutput, ExportRequest, ExportState, ExportTarget, JobKind, LibraryClip,
    QueuedExport, SplitSummary, SubtitlesRequest, SubtitlesStart, SubtitlesStep, UiEvent,
    has_edits,
};

/// Slow fallback interval when a job waits and the recorder pipe is not connected.
/// While connected, the worker wakes only on [`ExportQueue::wake`].
const DISCONNECTED_GAME_CHECK: Duration = Duration::from_secs(15);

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

/// The fixed inputs of one subtitles job, from the moment it joined the queue.
#[derive(Clone, Debug, PartialEq)]
pub struct SubtitlesTask {
    /// The clip.
    pub clip_path: PathBuf,
    /// The length of the clip.
    pub duration_ms: u32,
    /// True for a job of `Auto subtitles`.
    pub auto: bool,
    /// True for `Split voices` (WP-SB4): the voice split alone, on the lines of the edits,
    /// with no speech model run.
    pub split_only: bool,
    /// The style of new subtitles: `ui.subtitle_style`, else the default style.
    pub style: SubtitleStyle,
}

/// Runs one export on the worker thread: `progress` gets 0.0 to 1.0, and the export stops
/// soon after `cancel` becomes true.
type ExportRunner = Arc<
    dyn Fn(&ExportTask, &dyn Fn(f32), &AtomicBool) -> Result<LibraryClip, BackendError>
        + Send
        + Sync,
>;

/// The bytes free on the drive of a folder, or `None` when Windows cannot tell (the export
/// then starts).
type FreeSpace = Arc<dyn Fn(&Path) -> Option<u64> + Send + Sync>;

/// What a job does, with its fixed inputs.
#[derive(Clone)]
enum Work {
    Export(Arc<ExportTask>),
    Subtitles(Arc<SubtitlesTask>),
}

/// One job and what the worker needs for it.
struct Entry {
    info: QueuedExport,
    work: Work,
    cancel: Arc<AtomicBool>,
}

struct QueueState {
    jobs: Vec<Entry>,
    next_id: u64,
    /// True after [`ExportQueue::shutdown`]: no new job, and the worker ends.
    closed: bool,
    /// Incremented on every wake so a wake that arrives while `game_state()` runs without the
    /// lock is never lost before `wake.wait(...)`.
    wake_seq: u64,
}

impl QueueState {
    /// Add a queued job for `work` at the end and return its ID. A `Save` replaces the older
    /// `Save` jobs of its clip: a queued one leaves the list, a running one gets the cancel
    /// flag (it stops within 1 s, then this job runs).
    fn push(&mut self, work: Work) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        let info = match &work {
            Work::Export(task) => {
                let request = &task.request;
                if request.output == ExportOutput::Save {
                    self.stop_saves(&request.clip_path, false);
                }
                QueuedExport {
                    id,
                    clip_path: request.clip_path.clone(),
                    target: request.target,
                    keyframe_copy: request.keyframe_copy,
                    output: request.output,
                    state: ExportState::Queued,
                    added_unix_ms: now_unix_ms(),
                    run_now: false,
                    kind: JobKind::Export,
                }
            }
            Work::Subtitles(task) => QueuedExport {
                id,
                clip_path: task.clip_path.clone(),
                target: ExportTarget::Fit20Mb,
                keyframe_copy: false,
                output: ExportOutput::Save,
                state: ExportState::Queued,
                added_unix_ms: now_unix_ms(),
                run_now: false,
                kind: if task.split_only {
                    JobKind::SplitVoices
                } else if task.auto {
                    JobKind::AutoSubtitles
                } else {
                    JobKind::Subtitles
                },
            },
        };
        self.jobs.push(Entry {
            info,
            work,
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
    /// The export task of an export job.
    fn export(&self) -> Option<&ExportTask> {
        match &self.work {
            Work::Export(task) => Some(task),
            Work::Subtitles(_) => None,
        }
    }

    /// True for an unfinished `Save` of the clip at `clip`.
    fn is_save_of(&self, clip: &Path) -> bool {
        self.export().is_some_and(|task| {
            task.request.output == ExportOutput::Save
                && task.request.clip_path == clip
                && !self.info.state.is_finished()
        })
    }

    /// True for an unfinished subtitles job of any kind.
    fn is_unfinished_subtitles(&self) -> bool {
        matches!(self.work, Work::Subtitles(_)) && !self.info.state.is_finished()
    }

    fn is_auto(&self) -> bool {
        self.info.kind == JobKind::AutoSubtitles
    }
}

struct Shared {
    backend: Arc<dyn Backend>,
    runner: ExportRunner,
    /// The free space of a drive, for the disk check before each export.
    free_space: FreeSpace,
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
            Arc::new(crate::system::free_bytes),
        )
    }

    /// A queue that checks requests, reads the config and the recorder status, and copies
    /// through `backend`, runs each job with `runner`, and reads the free space of a drive
    /// with `free_space`.
    fn with_runner(backend: Arc<dyn Backend>, runner: ExportRunner, free_space: FreeSpace) -> Self {
        Self {
            shared: Arc::new(Shared {
                backend,
                runner,
                free_space,
                state: Mutex::new(QueueState {
                    jobs: Vec::new(),
                    next_id: 1,
                    closed: false,
                    wake_seq: 0,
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
            state.push(Work::Export(Arc::new(ExportTask { request, settings })))
        };
        self.started()?;
        Ok(id)
    }

    /// `Start` of the tab `Subtitles` (also U).
    ///
    /// - A subtitles job of the clip that waits or runs: its ID.
    /// - A clip with a transcript with lines: the lines come back at once with no model run,
    ///   written into the stored edits when the clip has no subtitles
    ///   ([`SubtitlesStart::Transcript`]).
    /// - Else a subtitles job joins the end of the queue ([`SubtitlesStart::Queued`]). It
    ///   needs the model ([`BackendError::NoModel`]) and a voice track
    ///   ([`BackendError::NoVoiceTrack`]).
    pub fn start_subtitles(
        &self,
        request: SubtitlesRequest,
    ) -> Result<SubtitlesStart, BackendError> {
        let backend = &self.shared.backend;
        let path = request.clip_path.as_path();
        let config = backend.read_config()?;
        let clip = backend.clip(path)?;
        if let Some(id) = self.shared.pending_subtitles(path) {
            return Ok(SubtitlesStart::Queued { id });
        }
        let style = style_of(&config);
        if let Some(transcript) = backend.transcript(path)?
            && !transcript.lines.is_empty()
        {
            let duration_ms = clip.original().duration_ms;
            let mut edits = backend
                .clip_edits(path)?
                .unwrap_or_else(|| ClipEdits::new(duration_ms));
            if edits.subtitles.is_none() {
                edits.subtitles = transcript.subtitles(style);
                store_edits(backend.as_ref(), path, Some(&edits))?;
            }
            return Ok(SubtitlesStart::Transcript {
                edits: Box::new(edits),
            });
        }
        let id = self.push_subtitles(&clip, false, style)?;
        Ok(SubtitlesStart::Queued { id })
    }

    /// A job for `clip` at the end of the queue, after the checks of the model and the voice
    /// tracks.
    fn push_subtitles(
        &self,
        clip: &LibraryClip,
        auto: bool,
        style: SubtitleStyle,
    ) -> Result<u64, BackendError> {
        if !matches!(
            self.shared.backend.subtitle_model(),
            ModelState::Ready { .. }
        ) {
            return Err(BackendError::NoModel);
        }
        let tracks: Vec<_> = clip.meta.tracks.iter().map(|t| t.id).collect();
        fn8_subtitles::voice_sources(&clip.meta.path, &tracks)?;
        self.push_task(SubtitlesTask {
            clip_path: clip.meta.path.clone(),
            duration_ms: clip.original().duration_ms,
            auto,
            split_only: false,
            style,
        })
    }

    fn push_task(&self, task: SubtitlesTask) -> Result<u64, BackendError> {
        let id = {
            let mut state = lock(&self.shared.state);
            if state.closed {
                return Err(BackendError::InvalidInput("the app exits".into()));
            }
            state.push(Work::Subtitles(Arc::new(task)))
        };
        self.started()?;
        Ok(id)
    }

    /// `Split voices` (WP-SB4, `design/v2/spec.md` section 22.11 rule 3): the voice split of
    /// the clip again, as a job of the queue, on the lines of its edits. Returns the job ID
    /// (the subtitles job of the clip that waits or runs, if there is one). It needs the voice
    /// model ([`BackendError::NoVoiceModel`]), subtitles (a transcript with lines), and a
    /// `Discord` or `Mix` track ([`BackendError::NoVoiceTrack`]). Also the second step after
    /// the download of the voice model (section 22.11, `No voice model`).
    pub fn split_voices(&self, request: SubtitlesRequest) -> Result<u64, BackendError> {
        let backend = &self.shared.backend;
        let path = request.clip_path.as_path();
        let clip = backend.clip(path)?;
        if let Some(id) = self.shared.pending_subtitles(path) {
            return Ok(id);
        }
        if !matches!(backend.voice_model(), ModelState::Ready { .. }) {
            return Err(BackendError::NoVoiceModel);
        }
        let ids: Vec<_> = clip.meta.tracks.iter().map(|t| t.id).collect();
        let tracks: Vec<VoiceTrack> = fn8_subtitles::voice_sources(&clip.meta.path, &ids)?
            .into_iter()
            .map(|v| v.track)
            .collect();
        if fn8_subtitles::split_track(&tracks).is_none() {
            return Err(BackendError::NoVoiceTrack);
        }
        if backend.transcript(path)?.is_none_or(|t| t.lines.is_empty()) {
            return Err(BackendError::InvalidInput(
                "the clip has no subtitles".into(),
            ));
        }
        let config = backend.read_config()?;
        self.push_task(SubtitlesTask {
            clip_path: clip.meta.path.clone(),
            duration_ms: clip.original().duration_ms,
            auto: false,
            split_only: true,
            style: style_of(&config),
        })
    }

    /// The recorder saved the clip at `path` with F8: with `Auto subtitles` on and the model
    /// on the disk, the clip gets the mark of an automatic job and an automatic subtitles job
    /// joins the queue (section 18.12 rule 1). Returns its ID, or `None` (the switch is off,
    /// no model, no voice track).
    pub fn clip_saved(&self, path: &Path) -> Result<Option<u64>, BackendError> {
        let backend = &self.shared.backend;
        let config = backend.read_config()?;
        if !config.subtitles.auto || !matches!(backend.subtitle_model(), ModelState::Ready { .. }) {
            return Ok(None);
        }
        let clip = backend.clip(path)?;
        backend.mark_auto_subtitles(path)?;
        match self.push_subtitles(&clip, true, style_of(&config)) {
            Ok(id) => Ok(Some(id)),
            Err(BackendError::NoVoiceTrack) => Ok(None),
            Err(err) => Err(err),
        }
    }

    /// The start of the app: with `Auto subtitles` on and the model on the disk, an automatic
    /// job for each clip that F8 saved while the switch was on and that has no transcript
    /// (section 18.12 rule 9). Returns the count of new jobs.
    pub fn resume_auto_subtitles(&self) -> Result<usize, BackendError> {
        let backend = &self.shared.backend;
        let config = backend.read_config()?;
        if !config.subtitles.auto || !matches!(backend.subtitle_model(), ModelState::Ready { .. }) {
            return Ok(0);
        }
        let mut added = 0;
        for path in backend.pending_auto_subtitles()? {
            if self.shared.pending_subtitles(&path).is_some() {
                continue;
            }
            let Ok(clip) = backend.clip(&path) else {
                continue;
            };
            match self.push_subtitles(&clip, true, style_of(&config)) {
                Ok(_) => added += 1,
                Err(BackendError::NoVoiceTrack) => {}
                Err(err) => return Err(err),
            }
        }
        Ok(added)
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
            state.push(old.work)
        };
        self.started()?;
        Ok(new_id)
    }

    /// `Run now`: each job that waits now starts in its turn, also while a game records with
    /// `Wait for game` on. A later job waits again. An automatic subtitles job keeps waiting
    /// (section 18.12 rule 3).
    pub fn run_now(&self) {
        for entry in &mut lock(&self.shared.state).jobs {
            if entry.info.state == ExportState::Queued && !entry.is_auto() {
                entry.info.run_now = true;
            }
        }
        self.wake();
        self.shared.emit();
    }

    /// Let the worker look at the config and the recorder status again: the status or the
    /// config changed.
    pub fn wake(&self) {
        {
            let mut state = lock(&self.shared.state);
            state.wake_seq = state.wake_seq.wrapping_add(1);
        }
        self.shared.wake.notify_all();
    }

    /// True while a job that keeps the app open runs or waits: each job but an automatic
    /// subtitles job (section 18.12 rule 9).
    pub fn has_unfinished(&self) -> bool {
        lock(&self.shared.state)
            .jobs
            .iter()
            .any(|e| !e.info.state.is_finished() && !e.is_auto())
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
            state.wake_seq = state.wake_seq.wrapping_add(1);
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
        self.wake();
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
                    .spawn(move || {
                        crate::system::set_below_normal("fn8-export-queue");
                        shared.work();
                    })?,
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

    /// (A game records now, `Wait for game` is on, recorder pipe is connected). A game records
    /// while the recorder is buffering or saving and its status names a game. An error of the
    /// config or the pipe counts as no game, off, and not connected.
    fn game_state(&self) -> (bool, bool, bool) {
        let waits = self
            .backend
            .read_config()
            .is_ok_and(|config| config.ui.wait_for_game);
        let status = self.backend.status().ok().flatten();
        let connected = status.is_some();
        let records = status.is_some_and(|status| {
            matches!(
                status.state,
                RecorderState::Buffering | RecorderState::Saving
            ) && status.game.is_some()
        });
        (records, waits, connected)
    }

    /// The next job to run: the oldest queued job that may start. An export or a subtitles
    /// job from the editor waits for the game while `Wait for game` is on, unless `Run now`
    /// let it go. An automatic subtitles job waits while a game records or another job runs or
    /// waits. Waits on [`Shared::wake`] while the recorder pipe is connected (or falls back to
    /// [`DISCONNECTED_GAME_CHECK`] when disconnected), and releases any loaded subtitle model
    /// before waiting for a game. `None`: the app exits.
    fn next_job(&self) -> Option<(u64, Work, Arc<AtomicBool>, u32)> {
        let mut state = lock(&self.state);
        // The answer of `game_state` for this pass: read without the lock of the list.
        let mut game: Option<((bool, bool, bool), u64)> = None;
        let mut released_for_game = false;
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
                released_for_game = false;
                continue;
            }
            let Some(((records, waits, connected), seq)) = game else {
                let seq = state.wake_seq;
                drop(state);
                let checked = self.game_state();
                state = lock(&self.state);
                if state.wake_seq != seq {
                    continue;
                }
                game = Some((checked, seq));
                continue;
            };
            if state.wake_seq != seq {
                game = None;
                continue;
            }
            let blocked = records && waits;
            let busy = state
                .jobs
                .iter()
                .any(|e| !e.is_auto() && !e.info.state.is_finished());
            if let Some(entry) = state.jobs.iter_mut().find(|e| {
                e.info.state == ExportState::Queued
                    && if e.is_auto() {
                        !busy && !records
                    } else {
                        e.info.run_now || !blocked
                    }
            }) {
                let total_ms = match &entry.work {
                    Work::Export(task) => task.request.edits.output_ms(),
                    Work::Subtitles(task) => task.duration_ms,
                };
                entry.info.state = ExportState::Running {
                    done_ms: 0,
                    total_ms,
                    step: None,
                };
                return Some((
                    entry.info.id,
                    entry.work.clone(),
                    Arc::clone(&entry.cancel),
                    total_ms,
                ));
            }
            // Finding 8: drop loaded ONNX models (~1.05 GB RAM) before waiting for a game.
            if records && !released_for_game {
                drop(state);
                self.backend.release_subtitle_model();
                released_for_game = true;
                state = lock(&self.state);
                if state.wake_seq != seq {
                    game = None;
                }
                continue;
            }
            state = if connected {
                self.wake
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner)
            } else {
                self.wake
                    .wait_timeout(state, DISCONNECTED_GAME_CHECK)
                    .unwrap_or_else(PoisonError::into_inner)
                    .0
            };
            game = None;
            released_for_game = false;
        }
    }

    /// The copy rule: true when no job after `id` has a copy and runs or waits.
    fn last_copy(&self, id: u64) -> bool {
        !lock(&self.state).jobs.iter().any(|e| {
            e.info.id > id
                && e.export().is_some_and(|t| t.request.copy_to_clipboard)
                && !e.info.state.is_finished()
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
                e.is_save_of(clip)
                    && e.export().is_some_and(|task| {
                        task.request.copy_to_clipboard
                            && task.request.edits == *edits
                            && task.request.target == target
                    })
            })
            .map(|e| e.info.id)
    }

    /// The subtitles job of the clip at `clip` that runs or waits.
    fn pending_subtitles(&self, clip: &Path) -> Option<u64> {
        lock(&self.state)
            .jobs
            .iter()
            .find(|e| e.is_unfinished_subtitles() && e.info.clip_path == clip)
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

    /// Stores the result of a subtitles job (section 18.12 rule 4): the transcript always,
    /// and the subtitles in the stored edits when the clip has none (with the voices,
    /// [`store_edits`]). Each other edit stays. True when it wrote the edits.
    fn store_subtitles(
        &self,
        task: &SubtitlesTask,
        transcript: &Transcript,
    ) -> Result<bool, BackendError> {
        let path = task.clip_path.as_path();
        self.backend.set_transcript(path, Some(transcript))?;
        if transcript.lines.is_empty() {
            return Ok(false);
        }
        let mut edits = self
            .backend
            .clip_edits(path)?
            .unwrap_or_else(|| ClipEdits::new(task.duration_ms));
        if edits.subtitles.is_some() {
            return Ok(false);
        }
        edits.subtitles = transcript.subtitles(task.style.clone());
        store_edits(self.backend.as_ref(), path, Some(&edits))?;
        Ok(true)
    }

    /// Stores the result of `Split voices` (section 22.11 rule 3): the new split in the
    /// transcript (its lines get the speakers of the new segments), and the stored lines of the
    /// edits at the end of the run, each with the speaker of the line of the run with the same
    /// start, end and track: a line edit of the user during the run stays. The owner of the
    /// `Mic` track keeps its name, color and hidden state; each other edit stays.
    fn store_split(
        &self,
        task: &SubtitlesTask,
        mut transcript: Transcript,
        lines: Vec<SubtitleLine>,
        split: VoiceSplit,
    ) -> Result<(), BackendError> {
        let path = task.clip_path.as_path();
        if let Some(track) = fn8_subtitles::split_track(&transcript.tracks) {
            fn8_subtitles::assign_found(&mut transcript.lines, &split, track);
        }
        transcript.split = Some(split);
        self.backend.set_transcript(path, Some(&transcript))?;
        let mut edits = self
            .backend
            .clip_edits(path)?
            .unwrap_or_else(|| ClipEdits::new(task.duration_ms));
        match edits.subtitles.as_mut() {
            Some(subtitles) => {
                let lines = fn8_subtitles::speakers::split_speakers(&subtitles.lines, &lines);
                fn8_subtitles::speakers::apply_split(subtitles, lines, transcript.speakers());
            }
            None => edits.subtitles = transcript.subtitles(task.style.clone()),
        }
        store_edits(self.backend.as_ref(), path, Some(&edits))
    }

    /// The loop of the worker thread: take the next job, run it, store the result.
    fn work(&self) {
        while let Some((id, work, cancel, total_ms)) = self.next_job() {
            self.emit();
            let end = match work {
                Work::Export(task) => self.run_export(id, &task, &cancel, total_ms),
                Work::Subtitles(task) => self.run_subtitles(id, &task, &cancel),
            };
            self.set_state(id, end);
            if !lock(&self.state)
                .jobs
                .iter()
                .any(Entry::is_unfinished_subtitles)
            {
                self.backend.release_subtitle_model();
            }
            // `revert_to_original` waits for the end of a running Save.
            self.wake.notify_all();
            self.emit();
        }
    }

    /// Sends `Running` for each further whole percent of the job `id`.
    fn reporter(&self, id: u64) -> impl Fn(u32, u32) + '_ {
        // The start sent 0%. Then one event for each further whole percent.
        let sent_percent = Cell::new(0u32);
        move |done_ms: u32, total_ms: u32| {
            let done_ms = done_ms.min(total_ms);
            let percent = (u64::from(done_ms) * 100 / u64::from(total_ms.max(1))) as u32;
            if percent <= sent_percent.get() {
                return;
            }
            sent_percent.set(percent);
            self.set_state(
                id,
                ExportState::Running {
                    done_ms,
                    total_ms,
                    step: None,
                },
            );
            self.emit();
        }
    }

    /// Sends `Running` with the step of a subtitles job (section 22.11 rule 8) for each
    /// further whole percent of the whole job and for each new step or track. The split
    /// takes `split_share` of the job, after the speech part; the percent never goes back.
    fn subtitles_reporter(
        &self,
        id: u64,
        duration_ms: u32,
        split_share: f64,
    ) -> impl Fn(JobProgress) + '_ {
        let sent: Cell<(u32, Option<(JobStep, VoiceTrack)>)> = Cell::new((0, None));
        move |p: JobProgress| {
            let part = p.part.clamp(0.0, 1.0);
            let whole = match p.step {
                JobStep::Transcribing => part * (1.0 - split_share),
                JobStep::Splitting => (1.0 - split_share) + part * split_share,
            };
            let done_ms = ((whole * f64::from(duration_ms)).round() as u32).min(duration_ms);
            let percent = (u64::from(done_ms) * 100 / u64::from(duration_ms.max(1))) as u32;
            let key = Some((p.step, p.track));
            let (sent_percent, sent_key) = sent.get();
            if percent <= sent_percent && key == sent_key {
                return;
            }
            sent.set((percent.max(sent_percent), key));
            self.set_state(
                id,
                ExportState::Running {
                    done_ms,
                    total_ms: duration_ms,
                    step: Some(SubtitlesStep {
                        step: p.step,
                        track: p.track,
                        done_ms: p.done_ms.min(p.total_ms),
                        total_ms: p.total_ms,
                    }),
                },
            );
            self.emit();
        }
    }

    /// The disk check of an export (WP-MD2): [`BackendError::DiskFull`] when the export would
    /// not fit on the drive of its clip. The expected size is the size limit of the target,
    /// else the size of the source file.
    fn disk_check(&self, task: &ExportTask) -> Result<(), BackendError> {
        let clip = task.request.clip_path.as_path();
        let Some(free_bytes) = clip.parent().and_then(|folder| (self.free_space)(folder)) else {
            return Ok(());
        };
        let needed_bytes = task
            .request
            .target
            .limit_bytes()
            .unwrap_or_else(|| std::fs::metadata(clip).map_or(0, |meta| meta.len()));
        if DiskState::of(free_bytes, needed_bytes) == DiskState::Full {
            tracing::warn!(
                "export of {} not started: {free_bytes} bytes free, the export needs {needed_bytes}",
                clip.display()
            );
            return Err(BackendError::DiskFull {
                free_bytes,
                needed_bytes,
            });
        }
        Ok(())
    }

    fn run_export(
        &self,
        id: u64,
        task: &ExportTask,
        cancel: &AtomicBool,
        total_ms: u32,
    ) -> ExportState {
        if let Err(err) = self.disk_check(task) {
            return ExportState::Failed {
                error: err.to_string(),
            };
        }
        let report = self.reporter(id);
        let progress = |part: f32| {
            let part = f64::from(part.clamp(0.0, 1.0));
            report((part * f64::from(total_ms)).round() as u32, total_ms);
        };
        // A panic in one export (FFmpeg glue, a bad clip) must not end the worker: the job
        // would stay `Running` and no later job would run.
        let result =
            std::panic::catch_unwind(AssertUnwindSafe(|| (self.runner)(task, &progress, cancel)))
                .unwrap_or_else(|_| {
                    Err(BackendError::Export(
                        "the export stopped unexpectedly".into(),
                    ))
                });
        match result {
            Ok(clip) => {
                // The copy rule, else the clipboard swap of a Save: both put the clip on
                // the clipboard.
                let copied =
                    (task.request.copy_to_clipboard && self.last_copy(id) && self.copy(&clip.path))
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
        }
    }

    fn run_subtitles(&self, id: u64, task: &SubtitlesTask, cancel: &AtomicBool) -> ExportState {
        let result =
            std::panic::catch_unwind(AssertUnwindSafe(|| self.subtitles_job(id, task, cancel)))
                .unwrap_or_else(|_| {
                    Err(BackendError::Subtitles(
                        "the speech model stopped unexpectedly".into(),
                    ))
                });
        match result {
            Ok(state) => state,
            Err(_) if cancel.load(Ordering::Relaxed) => ExportState::Cancelled,
            Err(BackendError::Cancelled) => ExportState::Cancelled,
            Err(err) => ExportState::Failed {
                error: err.to_string(),
            },
        }
    }

    /// One subtitles job (sections 18.12 and 22.11): the speech part (not for `Split
    /// voices`), then the voice split when the voice model is on the disk and the clip has a
    /// track to split (or a `Mic` track for the voice of the owner with `Remember voices` on),
    /// 1 percent for both parts. A failed split keeps the lines with the speaker of their
    /// track (`Not split`) and fails the job.
    fn subtitles_job(
        &self,
        id: u64,
        task: &SubtitlesTask,
        cancel: &AtomicBool,
    ) -> Result<ExportState, BackendError> {
        let backend = self.backend.as_ref();
        let path = task.clip_path.as_path();
        let config = backend.read_config()?;
        let clip = backend.clip(path)?;
        let ids: Vec<_> = clip.meta.tracks.iter().map(|t| t.id).collect();
        let tracks: Vec<VoiceTrack> = fn8_subtitles::voice_sources(&clip.meta.path, &ids)?
            .into_iter()
            .map(|v| v.track)
            .collect();
        let remember = config.subtitles.remember_voices;
        let splits = matches!(backend.voice_model(), ModelState::Ready { .. })
            && (fn8_subtitles::split_track(&tracks).is_some()
                || (remember && tracks.contains(&VoiceTrack::Mic)));
        let share = match (task.split_only, splits) {
            (true, _) => 1.0,
            (false, true) => fn8_subtitles::split_share(&tracks),
            (false, false) => 0.0,
        };
        let report = self.subtitles_reporter(id, task.duration_ms, share);
        let stored = backend.clip_edits(path)?;
        let (mut transcript, mut lines) = if task.split_only {
            let transcript = backend
                .transcript(path)?
                .ok_or_else(|| BackendError::InvalidInput("the clip has no subtitles".into()))?;
            let lines = stored
                .as_ref()
                .and_then(|e| e.subtitles.as_ref())
                .map_or_else(|| transcript.lines.clone(), |s| s.lines.clone());
            (transcript, lines)
        } else {
            let transcript = backend.run_subtitles(task, &report, cancel)?;
            let lines = transcript.lines.clone();
            (transcript, lines)
        };
        let count = |t: &Transcript| u32::try_from(t.lines.len()).unwrap_or(u32::MAX);
        if !splits || (!task.split_only && transcript.lines.is_empty()) {
            if task.split_only {
                return Err(BackendError::NoVoiceModel);
            }
            let written = self.store_subtitles(task, &transcript)?;
            return Ok(ExportState::Transcribed {
                lines: count(&transcript),
                written,
                split: None,
            });
        }
        let exclusions = stored
            .as_ref()
            .and_then(|e| e.subtitles.as_ref())
            .map(|s| VoiceStore::exclusions(s, &transcript))
            .unwrap_or_default();
        let known = if remember {
            backend.voices().candidates()
        } else {
            Vec::new()
        };
        let split = match backend.run_split(task, &mut lines, &known, &exclusions, &report, cancel)
        {
            Ok(split) => split,
            Err(_) if cancel.load(Ordering::Relaxed) => return Err(BackendError::Cancelled),
            Err(BackendError::Cancelled) => return Err(BackendError::Cancelled),
            Err(err) => {
                if !task.split_only {
                    self.store_subtitles(task, &transcript)?;
                }
                return Ok(ExportState::Failed {
                    error: BackendError::Split(err.to_string()).to_string(),
                });
            }
        };
        let recognized = split.speakers.iter().filter(|s| s.voice.is_some()).count() as u32;
        let voices_found = split.voices_found;
        let speakers = split.speakers.len() as u32;
        let written = if task.split_only {
            self.store_split(task, transcript.clone(), lines, split.clone())?;
            transcript.split = Some(split);
            true
        } else {
            transcript.lines = lines;
            transcript.split = Some(split);
            self.store_subtitles(task, &transcript)?
        };
        Ok(ExportState::Transcribed {
            lines: count(&transcript),
            written,
            split: Some(SplitSummary {
                speakers,
                voices_found,
                recognized,
            }),
        })
    }
}

/// The style of new subtitles: the last style that the user set, else the default style
/// (section 18.3 rule 7).
fn style_of(config: &Config) -> SubtitleStyle {
    config.ui.subtitle_style.clone().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, AtomicUsize};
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
        /// The free bytes of the drive of the clips (the disk check). Default: no limit.
        free: Arc<AtomicU64>,
    }

    impl Bench {
        /// A queue on the mock backend with a fake export: clip `i` of the sample clips does
        /// `fakes[i]`.
        fn new(fakes: &[Fake]) -> Self {
            let backend = Arc::new(MockBackend::new());
            // The sample status records a game. The bench tests the queue without `Wait for
            // game` (on by default); a test turns it on with [`Bench::wait_for_game`].
            let mut config = backend.read_config().unwrap();
            config.ui.wait_for_game = false;
            backend.write_config(&config).unwrap();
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
            let free = Arc::new(AtomicU64::new(u64::MAX));
            let drive = Arc::clone(&free);
            let queue = ExportQueue::with_runner(
                backend.clone(),
                runner,
                Arc::new(move |_: &Path| Some(drive.load(Ordering::SeqCst))),
            );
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
                free,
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
                ExportState::Running {
                    done_ms, total_ms, ..
                } => Some((done_ms, total_ms)),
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
        // Wait briefly: the jobs stay queued without polling.
        std::thread::sleep(Duration::from_millis(250));
        assert_eq!(bench.state(first), ExportState::Queued);
        assert_eq!(bench.state(second), ExportState::Queued);
        assert!(bench.ran().is_empty());

        bench.queue.run_now();
        bench.wait(|jobs| jobs.iter().take(2).all(|j| j.state.is_finished()));
        assert_eq!(bench.ran(), bench.clips[..2]);
        // A job after `Run now` waits for the game again.
        let third = bench.add(2);
        std::thread::sleep(Duration::from_millis(250));
        assert_eq!(bench.state(third), ExportState::Queued);

        // The game ends: the buffer is off, and the wake starts the queue at once.
        bench.backend.set_buffer(false).unwrap();
        let ended = Instant::now();
        bench.queue.wake();
        bench.wait_all_finished();
        assert!(ended.elapsed() <= Duration::from_secs(1));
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
        std::thread::sleep(Duration::from_millis(250));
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

    /// WP-MD2: an export that would not fit on the drive does not start, fails with
    /// `disk full`, and stays in the list; `Retry` runs it when the drive has room again.
    #[test]
    fn an_export_that_does_not_fit_on_the_disk_fails_and_can_retry() {
        let bench = Bench::new(&[Fake::Quick]);
        // Fit 20 MB needs 20 MB and 500 MB to spare.
        bench.free.store(519_999_999, Ordering::SeqCst);
        let id = bench.add(0);
        bench.wait_all_finished();
        let ExportState::Failed { error } = bench.state(id) else {
            panic!("{:?}", bench.state(id));
        };
        assert_eq!(
            error,
            "disk full: 0.52 GB free, the export needs 0.02 GB and 0.5 GB to spare"
        );
        assert!(bench.ran().is_empty(), "the export did not start");
        assert_eq!(bench.queue.list().len(), 1, "the job stays in the list");

        bench.free.store(520_000_000, Ordering::SeqCst);
        let retried = bench.queue.retry(id).unwrap();
        bench.wait_all_finished();
        assert!(matches!(bench.state(retried), ExportState::Done { .. }));
        assert_eq!(bench.ran(), [bench.clips[0].clone()]);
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

    fn auto_on(bench: &Bench) {
        let mut config = bench.backend.read_config().unwrap();
        config.subtitles.auto = true;
        bench.backend.write_config(&config).unwrap();
    }

    /// The edits of acceptance 6 of WP-SB2: cuts, a speed, the 9:16 crop, a text item and
    /// track volumes.
    fn rich_edits(duration_ms: u32) -> ClipEdits {
        use fn8_types::edit::{Part, Speed, TextItem, TextSize, TrackMix};
        use fn8_types::tracks::TrackId;
        let part = |start_ms, end_ms, removed, speed| Part {
            start_ms,
            end_ms,
            removed,
            speed,
        };
        let mut edits = ClipEdits::new(duration_ms);
        edits.start_ms = 500;
        edits.parts = vec![
            part(0, 8_000, false, Speed::Normal),
            part(8_000, 12_000, true, Speed::Normal),
            part(12_000, 20_000, false, Speed::Half),
            part(20_000, duration_ms, false, Speed::Normal),
        ];
        edits.crop_9x16 = Some(0.3);
        edits.texts.push(TextItem {
            start_ms: 1_000,
            end_ms: 3_000,
            text: "ACE".into(),
            x: 0.5,
            y: 0.2,
            size: TextSize::L,
        });
        edits.tracks = vec![
            TrackMix {
                id: TrackId::Game,
                gain_db: -6,
                muted: false,
            },
            TrackMix {
                id: TrackId::Discord,
                gain_db: 4,
                muted: false,
            },
        ];
        edits.validate(duration_ms).unwrap();
        edits
    }

    fn start(bench: &Bench, clip: usize) -> SubtitlesStart {
        bench
            .queue
            .start_subtitles(SubtitlesRequest {
                clip_path: bench.clips[clip].clone(),
            })
            .unwrap()
    }

    /// Acceptance 6 of WP-SB2: a subtitles job writes its lines and keeps each other edit;
    /// `Start` after `Remove subtitles` brings the lines back with no model run.
    #[test]
    fn a_subtitles_job_writes_its_lines_and_keeps_every_other_edit() {
        use fn8_types::edit::{SubtitleKind, SubtitleStyle};
        let bench = Bench::new(&[Fake::Quick]);
        let clip = bench.clips[0].clone();
        let duration = bench.durations[0];
        let old = rich_edits(duration);
        bench.backend.set_clip_edits(&clip, Some(&old)).unwrap();
        let SubtitlesStart::Queued { id } = start(&bench, 0) else {
            panic!("no job");
        };
        bench.wait_all_finished();
        let job = bench.queue.list().into_iter().find(|j| j.id == id).unwrap();
        assert_eq!(job.kind, JobKind::Subtitles);
        let ExportState::Transcribed { lines, written, .. } = job.state else {
            panic!("{:?}", job.state);
        };
        assert!(written && lines > 0);
        let stored = bench.backend.clip_edits(&clip).unwrap().unwrap();
        stored.validate(duration).unwrap();
        let subtitles = stored.subtitles.clone().unwrap();
        assert_eq!(subtitles.lines.len(), lines as usize);
        assert_eq!(subtitles.style, SubtitleStyle::default());
        let mut without = stored.clone();
        without.subtitles = None;
        assert_eq!(without, old, "every other edit is the same");
        assert!(bench.ran().is_empty(), "no export ran");

        // `Remove subtitles`, then `Start`: the lines come back at once, no job.
        bench.backend.set_clip_edits(&clip, Some(&old)).unwrap();
        let jobs = bench.queue.list().len();
        let SubtitlesStart::Transcript { edits } = start(&bench, 0) else {
            panic!("a job ran again");
        };
        assert_eq!(bench.queue.list().len(), jobs);
        assert_eq!(edits.subtitles.as_ref().unwrap().lines, subtitles.lines);
        assert_eq!(
            bench.backend.clip_edits(&clip).unwrap(),
            Some((*edits).clone())
        );

        // A second `Start` of a clip with subtitles changes nothing and runs no job.
        let mut pop = (*edits).clone();
        pop.subtitles.as_mut().unwrap().style.kind = SubtitleKind::Pop;
        bench.backend.set_clip_edits(&clip, Some(&pop)).unwrap();
        let SubtitlesStart::Transcript { edits } = start(&bench, 0) else {
            panic!("a job ran again");
        };
        assert_eq!(bench.queue.list().len(), jobs);
        assert_eq!(*edits, pop);
        assert_eq!(bench.backend.clip_edits(&clip).unwrap(), Some(pop));
    }

    /// The steps of the subtitles job `id` in the events: (whole percent, step).
    fn steps(bench: &Bench, id: u64) -> Vec<(u32, Option<JobStep>)> {
        lock(&bench.events)
            .iter()
            .filter_map(|jobs| match jobs.iter().find(|j| j.id == id)?.state {
                ExportState::Running {
                    done_ms,
                    total_ms,
                    step,
                } => Some((done_ms * 100 / total_ms.max(1), step.map(|s| s.step))),
                _ => None,
            })
            .collect()
    }

    /// WP-SB4 (section 22.11): with the voice model, a subtitles job splits the voices after
    /// the speech part, with 1 percent that never goes back; the lines of the `Discord` track
    /// get several speakers, the owner is speaker 1, and each other edit stays.
    #[test]
    fn a_subtitles_job_splits_the_voices_with_one_percent() {
        use fn8_types::edit::VoiceTrack;
        let bench = Bench::new(&[Fake::Quick]);
        let clip = bench.clips[0].clone();
        let duration = bench.durations[0];
        let old = rich_edits(duration);
        bench.backend.set_clip_edits(&clip, Some(&old)).unwrap();
        let SubtitlesStart::Queued { id } = start(&bench, 0) else {
            panic!("no job");
        };
        bench.wait_all_finished();
        let job = bench.queue.list().into_iter().find(|j| j.id == id).unwrap();
        let ExportState::Transcribed {
            written: true,
            split: Some(split),
            ..
        } = job.state
        else {
            panic!("{:?}", job.state);
        };
        assert!(split.speakers >= 3, "{split:?}");
        let steps = steps(&bench, id);
        let first_split = steps
            .iter()
            .position(|s| s.1 == Some(JobStep::Splitting))
            .expect("a splitting step");
        // The start of the job has no step; then the speech part, then the split.
        assert_eq!(steps[0], (0, None), "{steps:?}");
        assert!(first_split > 1, "the speech part comes first: {steps:?}");
        assert!(
            steps[1..first_split]
                .iter()
                .all(|s| s.1 == Some(JobStep::Transcribing)),
            "{steps:?}"
        );
        assert!(
            steps.windows(2).all(|w| w[0].0 <= w[1].0),
            "the percent never goes back: {steps:?}"
        );
        let transcript = bench.backend.transcript(&clip).unwrap().unwrap();
        assert!(transcript.tracks.contains(&VoiceTrack::Discord));
        assert!(transcript.split.is_some() && !transcript.needs_split());
        let stored = bench.backend.clip_edits(&clip).unwrap().unwrap();
        stored.validate(duration).unwrap();
        let subtitles = stored.subtitles.as_ref().unwrap();
        let discord: std::collections::BTreeSet<u8> = subtitles
            .lines
            .iter()
            .filter(|l| l.track == VoiceTrack::Discord)
            .map(|l| l.speaker)
            .collect();
        assert!(discord.len() >= 2, "{discord:?}");
        assert!(discord.iter().all(|&n| (2..=7).contains(&n)));
        assert!(subtitles.speaker(1).is_some_and(|s| s.is_owner()));
        let mut without = stored.clone();
        without.subtitles = None;
        assert_eq!(without, old, "every other edit is the same");
    }

    /// WP-SB4 (section 22.11 rule 3): `Split voices` gives each `Discord` line a speaker
    /// again, on the lines of the edits: the owner keeps its name, color and hidden state, the
    /// words and the times stay, and each other edit stays.
    #[test]
    fn split_voices_splits_the_edited_lines_again_and_keeps_the_owner() {
        use fn8_types::edit::VoiceTrack;
        let bench = Bench::new(&[Fake::Quick]);
        let clip = bench.clips[0].clone();
        let duration = bench.durations[0];
        bench
            .backend
            .set_clip_edits(&clip, Some(&rich_edits(duration)))
            .unwrap();
        start(&bench, 0);
        bench.wait_all_finished();
        let mut edits = bench.backend.clip_edits(&clip).unwrap().unwrap();
        let subtitles = edits.subtitles.as_mut().unwrap();
        let owner = subtitles.speaker_mut(1).unwrap();
        owner.color = "#FF5CCD".into();
        owner.hidden = true;
        // A wrong fix by hand: each Discord line to one speaker.
        let discord: Vec<usize> = (0..subtitles.lines.len())
            .filter(|&i| subtitles.lines[i].track == VoiceTrack::Discord)
            .collect();
        let first = subtitles.lines[discord[0]].speaker;
        for &i in &discord {
            subtitles.lines[i].speaker = first;
        }
        subtitles.lines[discord[0]].words[0].text = "edited".into();
        edits.validate(duration).unwrap();
        bench.backend.set_clip_edits(&clip, Some(&edits)).unwrap();
        let before = edits.clone();

        let id = bench
            .queue
            .split_voices(SubtitlesRequest {
                clip_path: clip.clone(),
            })
            .unwrap();
        bench.wait_all_finished();
        let job = bench.queue.list().into_iter().find(|j| j.id == id).unwrap();
        assert_eq!(job.kind, JobKind::SplitVoices);
        assert!(
            matches!(
                job.state,
                ExportState::Transcribed {
                    written: true,
                    split: Some(_),
                    ..
                }
            ),
            "{:?}",
            job.state
        );
        let after = bench.backend.clip_edits(&clip).unwrap().unwrap();
        after.validate(duration).unwrap();
        let subs = after.subtitles.as_ref().unwrap();
        let old_subs = before.subtitles.as_ref().unwrap();
        let owner = subs.speaker(1).unwrap();
        assert_eq!((owner.color.as_str(), owner.hidden), ("#FF5CCD", true));
        let speakers: std::collections::BTreeSet<u8> = subs
            .lines
            .iter()
            .filter(|l| l.track == VoiceTrack::Discord)
            .map(|l| l.speaker)
            .collect();
        assert!(speakers.len() >= 2, "the Discord lines are split again");
        let words = |s: &fn8_types::edit::Subtitles| -> Vec<(String, u32)> {
            let mut w: Vec<(String, u32)> = s
                .lines
                .iter()
                .flat_map(|l| l.words.iter().map(|w| (w.text.clone(), w.start_ms)))
                .collect();
            w.sort();
            w
        };
        assert_eq!(words(subs), words(old_subs), "the words and times stay");
        let mut a = after.clone();
        let mut b = before.clone();
        a.subtitles = None;
        b.subtitles = None;
        assert_eq!(a, b, "every other edit is the same");
    }

    /// WP-SB4 (section 22.11): with no voice model a job makes the lines with no split (the
    /// info bar `Not split`), and `Split voices` needs the voice model.
    #[test]
    fn without_the_voice_model_the_lines_are_not_split() {
        let bench = Bench::new(&[Fake::Quick]);
        let clip = bench.clips[0].clone();
        bench.backend.set_voice_model(ModelState::None {
            download_bytes: 1,
            disk_bytes: 1,
        });
        let SubtitlesStart::Queued { id } = start(&bench, 0) else {
            panic!("no job");
        };
        bench.wait_all_finished();
        let job = bench.queue.list().into_iter().find(|j| j.id == id).unwrap();
        assert!(
            matches!(job.state, ExportState::Transcribed { split: None, .. }),
            "{:?}",
            job.state
        );
        assert!(
            steps(&bench, id)
                .iter()
                .all(|s| s.1 != Some(JobStep::Splitting))
        );
        let transcript = bench.backend.transcript(&clip).unwrap().unwrap();
        assert!(transcript.needs_split());
        let stored = bench.backend.clip_edits(&clip).unwrap().unwrap();
        let speakers: Vec<u8> = stored
            .subtitles
            .unwrap()
            .speakers
            .iter()
            .map(|s| s.number)
            .collect();
        assert_eq!(speakers, vec![1, 2], "You and Speaker 2");
        assert!(matches!(
            bench
                .queue
                .split_voices(SubtitlesRequest { clip_path: clip }),
            Err(BackendError::NoVoiceModel)
        ));
    }

    /// WP-SB4 (section 22.10): a name that the user gives a speaker with a voice print stores
    /// a voice with this clip; `Undo` (the old edits written again) takes the print away and
    /// keeps the voice; `Remember voices` off stores nothing.
    #[test]
    fn a_name_stores_a_voice_and_undo_takes_the_print_back() {
        use crate::speakers::{edit_speakers, store_edits};
        use crate::types::SpeakerChange;
        let bench = Bench::new(&[Fake::Quick]);
        let clip = bench.clips[0].clone();
        start(&bench, 0);
        bench.wait_all_finished();
        let backend: &dyn Backend = bench.backend.as_ref();
        let edits = backend.clip_edits(&clip).unwrap().unwrap();
        let speaker = edits
            .subtitles
            .as_ref()
            .unwrap()
            .speakers
            .iter()
            .find(|s| s.number > 1)
            .unwrap()
            .number;
        let renamed = edit_speakers(
            backend,
            &clip,
            edits.clone(),
            SpeakerChange::Rename {
                speaker,
                name: "Mira".into(),
            },
        )
        .unwrap();
        store_edits(backend, &clip, Some(&renamed.edits)).unwrap();
        let mira = |b: &dyn Backend| b.voices().list().into_iter().find(|v| v.name == "Mira");
        assert_eq!(mira(backend).map(|v| v.clips), Some(1));
        assert!(
            backend.voices().list().iter().any(|v| v.own),
            "the voice of the owner from the Mic track"
        );
        // Undo: the old edits again.
        store_edits(backend, &clip, Some(&edits)).unwrap();
        assert_eq!(mira(backend).map(|v| v.clips), Some(0));
        // The owner's name is the config, the same in each clip.
        let own = edit_speakers(
            backend,
            &clip,
            edits.clone(),
            SpeakerChange::Rename {
                speaker: 1,
                name: "Sam".into(),
            },
        )
        .unwrap();
        assert_eq!(own.edits, edits, "the edits do not change");
        assert_eq!(backend.read_config().unwrap().subtitles.own_name, "Sam");
        // `Remember voices` off: a new name stores no voice.
        let mut config = backend.read_config().unwrap();
        config.subtitles.remember_voices = false;
        backend.write_config(&config).unwrap();
        let kai = edit_speakers(
            backend,
            &clip,
            edits,
            SpeakerChange::Rename {
                speaker,
                name: "Kai".into(),
            },
        )
        .unwrap();
        store_edits(backend, &clip, Some(&kai.edits)).unwrap();
        assert!(backend.voices().list().iter().all(|v| v.name != "Kai"));
    }

    #[test]
    fn subtitles_need_the_model_and_a_voice_track() {
        use fn8_types::edit::VoiceTrack;
        let bench = Bench::new(&[Fake::Quick, Fake::Quick, Fake::Quick, Fake::Quick]);
        // Clip 2 has only a `Game` track: no voice for subtitles.
        let request = |clip: usize| SubtitlesRequest {
            clip_path: bench.clips[clip].clone(),
        };
        assert!(matches!(
            bench.queue.start_subtitles(request(2)),
            Err(BackendError::NoVoiceTrack)
        ));
        // Clip 3 has no tracks file: its `Mix`.
        let SubtitlesStart::Queued { .. } = start(&bench, 3) else {
            panic!("no job");
        };
        bench.wait_all_finished();
        let transcript = bench.backend.transcript(&bench.clips[3]).unwrap().unwrap();
        assert_eq!(transcript.tracks, vec![VoiceTrack::Mix]);
        assert!(transcript.lines.iter().all(|l| l.track == VoiceTrack::Mix));
        bench.backend.set_subtitle_model(ModelState::None {
            download_bytes: 1,
            disk_bytes: 1,
        });
        assert!(matches!(
            bench.queue.start_subtitles(request(0)),
            Err(BackendError::NoModel)
        ));
    }

    /// Acceptance 7 of WP-SB2: with `Auto subtitles` on, a new clip gets a queued subtitles
    /// job. While a game records, it does not start (`Run now` and `Wait for game` off change
    /// nothing). The clip file, its edited version and the clipboard do not change.
    #[test]
    fn auto_subtitles_wait_for_an_idle_pc_and_change_no_clip_file() {
        let bench = Bench::new(&[Fake::Quick]);
        let clip = bench.clips[0].clone();
        assert_eq!(
            bench.queue.clip_saved(&clip).unwrap(),
            None,
            "off by default"
        );
        auto_on(&bench);
        bench.wait_for_game(false);
        let status = bench.backend.status().unwrap().unwrap();
        assert!(status.game.is_some(), "the sample status records a game");
        let before = bench.backend.clip(&clip).unwrap();

        let id = bench
            .queue
            .clip_saved(&clip)
            .unwrap()
            .expect("an automatic job");
        let job = bench.queue.list().into_iter().find(|j| j.id == id).unwrap();
        assert_eq!(job.kind, JobKind::AutoSubtitles);
        assert!(
            !bench.queue.has_unfinished(),
            "an automatic job does not keep the app open"
        );
        bench.queue.run_now();
        std::thread::sleep(Duration::from_millis(250));
        assert_eq!(
            bench.state(id),
            ExportState::Queued,
            "it ran while a game records"
        );
        assert_eq!(
            bench.backend.pending_auto_subtitles().unwrap(),
            vec![clip.clone()]
        );

        bench.backend.set_buffer(false).unwrap();
        bench.queue.wake();
        bench.wait_all_finished();
        assert!(matches!(
            bench.state(id),
            ExportState::Transcribed { written: true, .. }
        ));
        let after = bench.backend.clip(&clip).unwrap();
        assert_eq!(after.meta, before.meta, "the clip file and its card stay");
        assert_eq!(
            after.edited.as_ref().map(|v| (&v.path, &v.original)),
            before.edited.as_ref().map(|v| (&v.path, &v.original))
        );
        assert!(bench.backend.audit_log().copied_paths.is_empty());
        assert!(bench.ran().is_empty(), "no export ran");
        assert!(bench.backend.pending_auto_subtitles().unwrap().is_empty());
        assert!(
            bench
                .backend
                .clip_edits(&clip)
                .unwrap()
                .unwrap()
                .subtitles
                .is_some()
        );
    }

    /// An automatic job waits while an export runs, and a new queue (the next start of the
    /// app) adds the job of a marked clip without a transcript.
    #[test]
    fn an_auto_job_waits_for_the_exports_and_comes_back_after_a_restart() {
        let bench = Bench::new(&[Fake::Quick, Fake::Gated]);
        bench.backend.set_buffer(false).unwrap();
        auto_on(&bench);
        let export = bench.add(1);
        bench.wait(|jobs| matches!(jobs[0].state, ExportState::Running { .. }));
        let auto = bench.queue.clip_saved(&bench.clips[0]).unwrap().unwrap();
        std::thread::sleep(Duration::from_millis(250));
        assert_eq!(
            bench.state(auto),
            ExportState::Queued,
            "it ran during an export"
        );
        bench.gate.store(true, Ordering::Relaxed);
        bench.wait_all_finished();
        assert!(matches!(bench.state(export), ExportState::Done { .. }));
        assert!(matches!(bench.state(auto), ExportState::Transcribed { .. }));

        bench.backend.mark_auto_subtitles(&bench.clips[1]).unwrap();
        let restarted = ExportQueue::new(bench.backend.clone());
        assert_eq!(restarted.resume_auto_subtitles().unwrap(), 1);
        let jobs = restarted.list();
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].clip_path, bench.clips[1]);
        assert_eq!(jobs[0].kind, JobKind::AutoSubtitles);
        restarted.shutdown();
    }

    #[test]
    fn export_worker_runs_below_normal_priority() {
        use windows::Win32::System::Threading::THREAD_PRIORITY_BELOW_NORMAL;

        let backend = Arc::new(MockBackend::new());
        let mut config = backend.read_config().unwrap();
        config.ui.wait_for_game = false;
        backend.write_config(&config).unwrap();
        let clip = backend.list_clips(&ClipFilter::default()).unwrap()[0].clone();
        let priority = Arc::new(Mutex::new(None));
        let slot = Arc::clone(&priority);
        let queue = ExportQueue::with_runner(
            backend,
            Arc::new(move |task, _, _| {
                *lock(&slot) = Some(crate::system::current_thread_priority());
                Ok(made(&task.request.clip_path))
            }),
            Arc::new(|_: &Path| None),
        );
        queue
            .add(ExportRequest {
                clip_path: clip.path.clone(),
                edits: ClipEdits::new(clip.duration_ms),
                target: ExportTarget::Fit20Mb,
                copy_to_clipboard: false,
                keyframe_copy: false,
                output: ExportOutput::SaveAsNew,
            })
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while lock(&priority).is_none() {
            assert!(Instant::now() < deadline, "worker did not run");
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(*lock(&priority), Some(THREAD_PRIORITY_BELOW_NORMAL.0));
        queue.shutdown();
    }

    /// Counting wrapper over [`MockBackend`] for testing idle polling and subtitle model release.
    struct SpyBackend {
        inner: Arc<MockBackend>,
        config_reads: AtomicUsize,
        releases: AtomicUsize,
        recording_game: AtomicBool,
        sub_started: Mutex<Option<std::sync::mpsc::Sender<()>>>,
        sub_gate: AtomicBool,
        /// The voice split of a job started: a test edits the stored lines now.
        split_started: Mutex<Option<std::sync::mpsc::Sender<()>>>,
        /// The voice split waits while this is `false`.
        split_gate: AtomicBool,
    }

    impl SpyBackend {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                inner: Arc::new(MockBackend::new()),
                config_reads: AtomicUsize::new(0),
                releases: AtomicUsize::new(0),
                recording_game: AtomicBool::new(true),
                sub_started: Mutex::new(None),
                sub_gate: AtomicBool::new(true),
                split_started: Mutex::new(None),
                split_gate: AtomicBool::new(true),
            })
        }
    }

    impl Backend for SpyBackend {
        fn status(&self) -> Result<Option<fn8_types::ipc::Status>, BackendError> {
            let mut status = self.inner.status()?;
            if let Some(status) = status.as_mut() {
                if self.recording_game.load(Ordering::SeqCst) {
                    status.state = RecorderState::Buffering;
                    status.game = Some("Valorant".into());
                } else {
                    status.state = RecorderState::Off;
                    status.game = None;
                }
            }
            Ok(status)
        }
        fn set_buffer(&self, on: bool) -> Result<fn8_types::ipc::Status, BackendError> {
            self.inner.set_buffer(on)
        }
        fn set_buffer_mode(
            &self,
            mode: fn8_types::config::BufferMode,
        ) -> Result<fn8_types::ipc::Status, BackendError> {
            self.inner.set_buffer_mode(mode)
        }
        fn save_now(&self) -> Result<(), BackendError> {
            self.inner.save_now()
        }
        fn test_hotkey(
            &self,
            key: crate::TestKey,
        ) -> Result<crate::HotkeyTestResult, BackendError> {
            self.inner.test_hotkey(key)
        }
        fn is_first_run(&self) -> Result<bool, BackendError> {
            self.inner.is_first_run()
        }
        fn complete_first_run(&self, limit_bytes: u64) -> Result<Config, BackendError> {
            self.inner.complete_first_run(limit_bytes)
        }
        fn list_clips(&self, filter: &ClipFilter) -> Result<Vec<LibraryClip>, BackendError> {
            self.inner.list_clips(filter)
        }
        fn clip(&self, path: &Path) -> Result<LibraryClip, BackendError> {
            self.inner.clip(path)
        }
        fn storage_usage(&self) -> Result<crate::StorageUsage, BackendError> {
            self.inner.storage_usage()
        }
        fn set_favorite(&self, path: &Path, favorite: bool) -> Result<LibraryClip, BackendError> {
            self.inner.set_favorite(path, favorite)
        }
        fn set_title(
            &self,
            path: &Path,
            title: Option<String>,
        ) -> Result<LibraryClip, BackendError> {
            self.inner.set_title(path, title)
        }
        fn rename_clip(&self, path: &Path, new_stem: &str) -> Result<LibraryClip, BackendError> {
            self.inner.rename_clip(path, new_stem)
        }
        fn delete_clip(&self, path: &Path) -> Result<crate::DeletedClip, BackendError> {
            self.inner.delete_clip(path)
        }
        fn undo_delete(&self, path: &Path) -> Result<LibraryClip, BackendError> {
            self.inner.undo_delete(path)
        }
        fn copy_to_clipboard(&self, paths: &[PathBuf]) -> Result<(), BackendError> {
            self.inner.copy_to_clipboard(paths)
        }
        fn start_drag(&self, paths: &[PathBuf]) -> Result<Vec<PathBuf>, BackendError> {
            self.inner.start_drag(paths)
        }
        fn open_folder(&self, path: &Path) -> Result<(), BackendError> {
            self.inner.open_folder(path)
        }
        fn highlights_usage(&self) -> Result<crate::HighlightsUsage, BackendError> {
            self.inner.highlights_usage()
        }
        fn keep_clip(&self, path: &Path) -> Result<LibraryClip, BackendError> {
            self.inner.keep_clip(path)
        }
        fn unkeep_clip(&self, path: &Path) -> Result<LibraryClip, BackendError> {
            self.inner.unkeep_clip(path)
        }
        fn touch_clip(&self, path: &Path) -> Result<(), BackendError> {
            self.inner.touch_clip(path)
        }
        fn hold_clip(&self, path: &Path) -> Result<(), BackendError> {
            self.inner.hold_clip(path)
        }
        fn release_clip(&self, path: &Path) {
            self.inner.release_clip(path)
        }
        fn highlight_games(&self) -> Vec<crate::HighlightGame> {
            self.inner.highlight_games()
        }
        fn read_config(&self) -> Result<Config, BackendError> {
            self.config_reads.fetch_add(1, Ordering::SeqCst);
            self.inner.read_config()
        }
        fn write_config(&self, config: &Config) -> Result<Config, BackendError> {
            self.inner.write_config(config)
        }
        fn check_export(&self, request: &ExportRequest) -> Result<(), BackendError> {
            self.inner.check_export(request)
        }
        fn run_export(
            &self,
            task: &ExportTask,
            progress: &dyn Fn(f32),
            cancel: &AtomicBool,
        ) -> Result<LibraryClip, BackendError> {
            self.inner.run_export(task, progress, cancel)
        }
        fn revert_to_original(&self, path: &Path) -> Result<LibraryClip, BackendError> {
            self.inner.revert_to_original(path)
        }
        fn swap_clipboard(&self, clip: &Path) -> Result<bool, BackendError> {
            self.inner.swap_clipboard(clip)
        }
        fn smooth_available(&self) -> bool {
            self.inner.smooth_available()
        }
        fn clip_edits(&self, path: &Path) -> Result<Option<ClipEdits>, BackendError> {
            self.inner.clip_edits(path)
        }
        fn set_clip_edits(
            &self,
            path: &Path,
            edits: Option<&ClipEdits>,
        ) -> Result<(), BackendError> {
            self.inner.set_clip_edits(path, edits)
        }
        fn track_levels(
            &self,
            path: &Path,
            track: fn8_types::tracks::TrackId,
            columns: usize,
        ) -> Result<Vec<(f32, f32)>, BackendError> {
            self.inner.track_levels(path, track, columns)
        }
        fn decode_track(
            &self,
            path: &Path,
            track: fn8_types::tracks::TrackId,
        ) -> Result<crate::TrackAudio, BackendError> {
            self.inner.decode_track(path, track)
        }
        fn config_path(&self) -> Option<PathBuf> {
            self.inner.config_path()
        }
        fn list_input_devices(&self) -> Result<Vec<crate::InputDevice>, BackendError> {
            self.inner.list_input_devices()
        }
        fn list_gpus(&self) -> Result<Vec<crate::GpuInfo>, BackendError> {
            self.inner.list_gpus()
        }
        fn transcript(&self, path: &Path) -> Result<Option<Transcript>, BackendError> {
            self.inner.transcript(path)
        }
        fn set_transcript(
            &self,
            path: &Path,
            transcript: Option<&Transcript>,
        ) -> Result<(), BackendError> {
            self.inner.set_transcript(path, transcript)
        }
        fn mark_auto_subtitles(&self, path: &Path) -> Result<(), BackendError> {
            self.inner.mark_auto_subtitles(path)
        }
        fn pending_auto_subtitles(&self) -> Result<Vec<PathBuf>, BackendError> {
            self.inner.pending_auto_subtitles()
        }
        fn subtitle_model(&self) -> ModelState {
            self.inner.subtitle_model()
        }
        fn download_subtitle_model(&self) -> ModelState {
            self.inner.download_subtitle_model()
        }
        fn cancel_subtitle_model_download(&self) {
            self.inner.cancel_subtitle_model_download()
        }
        fn remove_subtitle_model(&self) -> Result<ModelState, BackendError> {
            self.inner.remove_subtitle_model()
        }
        fn undo_remove_subtitle_model(&self) -> Result<ModelState, BackendError> {
            self.inner.undo_remove_subtitle_model()
        }
        fn run_subtitles(
            &self,
            task: &SubtitlesTask,
            progress: &dyn Fn(JobProgress),
            cancel: &AtomicBool,
        ) -> Result<Transcript, BackendError> {
            if let Some(tx) = lock(&self.sub_started).take() {
                let _ = tx.send(());
            }
            while !self.sub_gate.load(Ordering::Relaxed) {
                if cancel.load(Ordering::Relaxed) {
                    return Err(BackendError::Cancelled);
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            self.inner.run_subtitles(task, progress, cancel)
        }
        fn voice_model(&self) -> ModelState {
            self.inner.voice_model()
        }
        fn download_voice_model(&self) -> ModelState {
            self.inner.download_voice_model()
        }
        fn cancel_voice_model_download(&self) {
            self.inner.cancel_voice_model_download()
        }
        fn remove_voice_model(&self) -> Result<ModelState, BackendError> {
            self.inner.remove_voice_model()
        }
        fn undo_remove_voice_model(&self) -> Result<ModelState, BackendError> {
            self.inner.undo_remove_voice_model()
        }
        fn run_split(
            &self,
            task: &SubtitlesTask,
            lines: &mut [SubtitleLine],
            known: &[fn8_subtitles::VoiceCandidate],
            exclusions: &[fn8_subtitles::Exclusion],
            progress: &dyn Fn(JobProgress),
            cancel: &AtomicBool,
        ) -> Result<VoiceSplit, BackendError> {
            if let Some(tx) = lock(&self.split_started).take() {
                let _ = tx.send(());
            }
            while !self.split_gate.load(Ordering::Relaxed) {
                if cancel.load(Ordering::Relaxed) {
                    return Err(BackendError::Cancelled);
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            self.inner
                .run_split(task, lines, known, exclusions, progress, cancel)
        }
        fn voices(&self) -> &VoiceStore {
            self.inner.voices()
        }
        fn release_subtitle_model(&self) {
            self.releases.fetch_add(1, Ordering::SeqCst);
            self.inner.release_subtitle_model();
        }
    }

    #[test]
    fn waiting_worker_does_not_poll_config_while_connected() {
        let spy = SpyBackend::new();
        let clip = spy.list_clips(&ClipFilter::default()).unwrap()[0].clone();
        // Default mock status records a game and `wait_for_game` is true by default.
        let queue = ExportQueue::with_runner(
            spy.clone(),
            Arc::new(|task, _, _| Ok(made(&task.request.clip_path))),
            Arc::new(|_: &Path| None),
        );
        queue
            .add(ExportRequest {
                clip_path: clip.path.clone(),
                edits: ClipEdits::new(clip.duration_ms),
                target: ExportTarget::Fit20Mb,
                copy_to_clipboard: false,
                keyframe_copy: false,
                output: ExportOutput::SaveAsNew,
            })
            .unwrap();
        // Let the worker enter the waiting state and check `game_state()` once.
        std::thread::sleep(Duration::from_millis(150));
        let before_idle = spy.config_reads.load(Ordering::SeqCst);
        // Idle for > 2 s: previously the 1 s poll read config twice; now it must read 0 times.
        std::thread::sleep(Duration::from_millis(2_200));
        let after_idle = spy.config_reads.load(Ordering::SeqCst);
        assert_eq!(
            after_idle,
            before_idle,
            "worker polled read_config {} extra times while waiting for a game",
            after_idle - before_idle
        );
        queue.shutdown();
    }

    #[test]
    fn subtitle_model_is_released_before_waiting_for_a_game() {
        let spy = SpyBackend::new();
        // Start with no game running so Job 1 begins immediately.
        spy.recording_game.store(false, Ordering::SeqCst);
        let clips = spy.list_clips(&ClipFilter::default()).unwrap();
        // Pick two clips that have voice tracks (clips[0] and clips[1]).
        let (tx, rx) = std::sync::mpsc::channel();
        *lock(&spy.sub_started) = Some(tx);
        spy.sub_gate.store(false, Ordering::Relaxed);
        let queue = ExportQueue::new(spy.clone());
        let first = match queue
            .start_subtitles(SubtitlesRequest {
                clip_path: clips[0].path.clone(),
            })
            .unwrap()
        {
            SubtitlesStart::Queued { id } => id,
            other => panic!("expected queued job, got {other:?}"),
        };
        let second = match queue
            .start_subtitles(SubtitlesRequest {
                clip_path: clips[1].path.clone(),
            })
            .unwrap()
        {
            SubtitlesStart::Queued { id } => id,
            other => panic!("expected queued job, got {other:?}"),
        };
        rx.recv_timeout(Duration::from_secs(5))
            .expect("job 1 started");
        // A game starts while Job 1 is running (`wait_for_game` is on by default).
        spy.recording_game.store(true, Ordering::SeqCst);
        assert_eq!(spy.releases.load(Ordering::SeqCst), 0);
        // Let Job 1 finish; Job 2 stays queued waiting for the game.
        spy.sub_gate.store(true, Ordering::Relaxed);
        let deadline = Instant::now() + Duration::from_secs(5);
        while !queue
            .list()
            .iter()
            .any(|j| j.id == first && j.state.is_finished())
        {
            assert!(Instant::now() < deadline, "job 1 did not finish");
            std::thread::sleep(Duration::from_millis(5));
        }
        // Wait for the worker to release the subtitle model before entering the game wait.
        let deadline = Instant::now() + Duration::from_secs(5);
        while spy.releases.load(Ordering::SeqCst) == 0 {
            assert!(
                Instant::now() < deadline,
                "subtitle model was not released before waiting for game"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        let second_job = queue.list().into_iter().find(|j| j.id == second).unwrap();
        assert_eq!(second_job.state, ExportState::Queued);
        queue.shutdown();
    }

    /// The second review of the subtitles, O2 (section 22.11 rule 3): `Split voices` keeps
    /// each line edit that the user made while the job ran, and each line takes the speaker of
    /// the line of the run with the same start, end and track.
    #[test]
    fn split_voices_keeps_the_line_edits_made_while_it_runs() {
        use fn8_types::edit::{Subtitles, VoiceTrack};

        /// The stored subtitles after a `Split voices` run; `edit` changes the stored lines
        /// while the split runs.
        fn run(edit: bool) -> Subtitles {
            let spy = SpyBackend::new();
            spy.recording_game.store(false, Ordering::SeqCst);
            let clip = spy.list_clips(&ClipFilter::default()).unwrap()[0]
                .path
                .clone();
            let queue = ExportQueue::new(spy.clone());
            let finished = |id: u64| {
                let deadline = Instant::now() + Duration::from_secs(10);
                while !queue
                    .list()
                    .iter()
                    .any(|j| j.id == id && j.state.is_finished())
                {
                    assert!(Instant::now() < deadline, "job {id} did not finish");
                    std::thread::sleep(Duration::from_millis(5));
                }
            };
            let SubtitlesStart::Queued { id } = queue
                .start_subtitles(SubtitlesRequest {
                    clip_path: clip.clone(),
                })
                .unwrap()
            else {
                panic!("no job");
            };
            finished(id);
            // A wrong fix by hand: each Discord line to one speaker.
            let mut edits = spy.clip_edits(&clip).unwrap().unwrap();
            let subtitles = edits.subtitles.as_mut().unwrap();
            let first = subtitles
                .lines
                .iter()
                .find(|l| l.track == VoiceTrack::Discord)
                .unwrap()
                .speaker;
            for line in &mut subtitles.lines {
                if line.track == VoiceTrack::Discord {
                    line.speaker = first;
                }
            }
            spy.set_clip_edits(&clip, Some(&edits)).unwrap();
            let (tx, rx) = std::sync::mpsc::channel();
            *lock(&spy.split_started) = Some(tx);
            spy.split_gate.store(false, Ordering::Relaxed);
            let id = queue
                .split_voices(SubtitlesRequest {
                    clip_path: clip.clone(),
                })
                .unwrap();
            rx.recv_timeout(Duration::from_secs(5))
                .expect("the split started");
            if edit {
                // The user types in each line while the split runs; the editor stores it.
                let mut edits = spy.clip_edits(&clip).unwrap().unwrap();
                for line in &mut edits.subtitles.as_mut().unwrap().lines {
                    line.words[0].text = "edited".into();
                }
                spy.set_clip_edits(&clip, Some(&edits)).unwrap();
            }
            spy.split_gate.store(true, Ordering::Relaxed);
            finished(id);
            queue.shutdown();
            spy.clip_edits(&clip).unwrap().unwrap().subtitles.unwrap()
        }

        let plain = run(false);
        let edited = run(true);
        let discord: std::collections::BTreeSet<u8> = edited
            .lines
            .iter()
            .filter(|l| l.track == VoiceTrack::Discord)
            .map(|l| l.speaker)
            .collect();
        assert!(discord.len() >= 2, "the split gave its speakers");
        assert_eq!(plain.lines.len(), edited.lines.len());
        for (a, b) in plain.lines.iter().zip(&edited.lines) {
            assert_eq!(b.words[0].text, "edited", "the edit of the user stays");
            assert_eq!(
                (a.start_ms, a.end_ms, a.track, a.speaker, a.unsure),
                (b.start_ms, b.end_ms, b.track, b.speaker, b.unsure),
                "the speaker of the split"
            );
        }
        assert_eq!(plain.speakers, edited.speakers);
    }
}
