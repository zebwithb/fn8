//! The export queue (WP-X4). The user adds exports and keeps working while they run.
//!
//! - One worker thread runs one export at a time, in the order of the queue, so the GPU
//!   encoder sessions and the FPS cost of a running game stay predictable. The thread starts
//!   with the first job and then waits for the next one.
//! - A job keeps the request and the config of the moment it joined the queue
//!   ([`ExportTask`]). A later change in Settings does not change a job in the queue.
//! - [`ExportQueue::cancel`]: a queued job never runs; a running job gets the cancel flag of
//!   `fn8_export::export`, which stops within 1 s and deletes its `.part` file. Then the next
//!   job starts.
//! - Each change sends [`UiEvent::Exports`] with the full list: a new job, a start, each
//!   whole percent of a running job (at most 101 events for one job), the end, a removal.
//! - The queue lives in memory only. [`ExportQueue::shutdown`] (the app exits) cancels every
//!   job and waits for the running one to stop.

use std::cell::Cell;
use std::panic::AssertUnwindSafe;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{SystemTime, UNIX_EPOCH};

use fn8_types::clip::ClipMeta;
use fn8_types::config::Config;

use crate::backend::{Backend, EventSink};
use crate::error::BackendError;
use crate::types::{ExportRequest, ExportState, QueuedExport, UiEvent};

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
    dyn Fn(&ExportTask, &dyn Fn(f32), &AtomicBool) -> Result<ClipMeta, BackendError> + Send + Sync,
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

struct Shared {
    runner: ExportRunner,
    state: Mutex<QueueState>,
    /// Wakes the worker for a new job or for the shutdown.
    wake: Condvar,
    sink: Mutex<Option<EventSink>>,
    /// Held while a list is taken and sent, so the window gets the lists in the order of
    /// the changes.
    order: Mutex<()>,
}

/// The export queue of the app: one worker, jobs with a settings snapshot, cancel, one event.
pub struct ExportQueue {
    backend: Arc<dyn Backend>,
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

    /// A queue that checks requests and reads the config through `backend`, and runs each job
    /// with `runner`.
    fn with_runner(backend: Arc<dyn Backend>, runner: ExportRunner) -> Self {
        Self {
            backend,
            shared: Arc::new(Shared {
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
        self.backend.check_export(&request)?;
        let settings = self.backend.read_config()?;
        let id = {
            let mut state = lock(&self.shared.state);
            if state.closed {
                return Err(BackendError::InvalidInput("the app exits".into()));
            }
            let id = state.next_id;
            state.next_id += 1;
            state.jobs.push(Entry {
                info: QueuedExport {
                    id,
                    clip_path: request.clip_path.clone(),
                    target: request.target,
                    keyframe_copy: request.keyframe_copy,
                    state: ExportState::Queued,
                    added_unix_ms: now_unix_ms(),
                },
                task: Arc::new(ExportTask { request, settings }),
                cancel: Arc::new(AtomicBool::new(false)),
            });
            id
        };
        self.start_worker()?;
        self.shared.wake.notify_all();
        self.shared.emit();
        Ok(id)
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

    /// The loop of the worker thread: take the oldest queued job, run it, store the result.
    fn work(&self) {
        loop {
            let (id, task, cancel, total_ms) = {
                let mut state = lock(&self.state);
                loop {
                    if state.closed {
                        return;
                    }
                    if let Some(entry) = state
                        .jobs
                        .iter_mut()
                        .find(|e| e.info.state == ExportState::Queued)
                    {
                        let total_ms = entry.task.request.edits.output_ms();
                        entry.info.state = ExportState::Running {
                            done_ms: 0,
                            total_ms,
                        };
                        break (
                            entry.info.id,
                            Arc::clone(&entry.task),
                            Arc::clone(&entry.cancel),
                            total_ms,
                        );
                    }
                    state = self
                        .wake
                        .wait(state)
                        .unwrap_or_else(PoisonError::into_inner);
                }
            };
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
                Ok(clip) => ExportState::Done { clip },
                Err(_) if cancel.load(Ordering::Relaxed) => ExportState::Cancelled,
                Err(BackendError::Cancelled) => ExportState::Cancelled,
                Err(err) => ExportState::Failed {
                    error: err.to_string(),
                },
            };
            self.set_state(id, end);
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
            let sample: Vec<ClipMeta> = backend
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
                let (ran, tasks, gate, most) = (
                    Arc::clone(&ran),
                    Arc::clone(&tasks),
                    Arc::clone(&gate),
                    Arc::clone(&most_at_once),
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
            self.queue
                .add(ExportRequest {
                    clip_path: self.clips[clip].clone(),
                    edits: ClipEdits::new(self.durations[clip]),
                    target: ExportTarget::Fit20Mb,
                    copy_to_clipboard: false,
                    keyframe_copy: false,
                })
                .unwrap()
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
    fn made(source: &std::path::Path) -> ClipMeta {
        let mut clip = MockBackend::new()
            .list_clips(&ClipFilter::default())
            .unwrap()
            .into_iter()
            .find(|c| c.path == source)
            .unwrap();
        clip.path = source.with_extension("export.mp4");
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
            assert_eq!(bench.state(*id), ExportState::Done { clip: made(clip) });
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
}
