//! The save workers: F8 saves (`fn8-save`), automatic highlight saves (`fn8-auto-save`), and
//! separate track encodes (`fn8-tracks`).
//!
//! An F8 save never waits behind background work:
//!
//! 1. `fn8-save` runs at normal priority for F8 saves only, one at a time. A second F8 press
//!    while an F8 save runs or waits is busy (`None`), as before.
//! 2. `fn8-auto-save` runs in background mode (`THREAD_MODE_BACKGROUND_BEGIN`) for automatic
//!    highlight saves. An F8 press during a running highlight save starts at once on
//!    `fn8-save`. While an F8 save runs or waits, `fn8-auto-save` starts no new job.
//! 3. `fn8-tracks` runs in background mode (`THREAD_MODE_BACKGROUND_BEGIN`) for separate
//!    tracks files (`<clip>.tracks.m4a`). `SaveDone` and the next F8 press do not wait for it.
//!    While an F8 save runs or waits, `fn8-tracks` starts no new job.
//!
//! [`SaveQueue`] is the pure scheduling rule; [`Saver`] owns the three worker threads.

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::Context;
use windows::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN,
};

/// A job of the save workers: an F8 save (`P`) or an automatic save (`A`).
#[derive(Debug, PartialEq, Eq)]
pub enum SaveWork<P, A> {
    /// A save of the save key (also the tray, the app and `--save-after`).
    Press(P),
    /// An automatic save of the highlights.
    Auto(A),
}

/// When an accepted F8 save starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PressStart {
    /// At once: `fn8-save` is free (even if an automatic save or tracks job runs on its own
    /// background thread).
    Now,
    /// Legacy variant kept for API compatibility; F8 saves now start on their own thread at
    /// once.
    AfterAuto,
}

/// The pure scheduling state for F8 saves, automatic highlight saves, and separate-tracks
/// jobs.
#[derive(Debug)]
pub struct SaveQueue<P, A, T = ()> {
    press_running: bool,
    auto_running: bool,
    tracks_running: bool,
    press: Option<P>,
    auto: VecDeque<A>,
    tracks: VecDeque<T>,
}

impl<P, A, T> Default for SaveQueue<P, A, T> {
    fn default() -> Self {
        SaveQueue {
            press_running: false,
            auto_running: false,
            tracks_running: false,
            press: None,
            auto: VecDeque::new(),
            tracks: VecDeque::new(),
        }
    }
}

impl<P, A, T> SaveQueue<P, A, T> {
    /// Queues an F8 save. Returns `Err(job)` while an F8 save runs or waits.
    pub fn request(&mut self, job: P) -> Result<PressStart, P> {
        if self.press_running || self.press.is_some() {
            return Err(job);
        }
        self.press = Some(job);
        Ok(PressStart::Now)
    }

    /// Queues an automatic highlight save.
    pub fn push_auto(&mut self, job: A) {
        self.auto.push_back(job);
    }

    /// Queues a separate-tracks job for `fn8-tracks`.
    pub fn push_tracks(&mut self, job: T) {
        self.tracks.push_back(job);
    }

    /// Takes the next F8 save to start on `fn8-save`.
    pub fn start_next_press(&mut self) -> Option<P> {
        if self.press_running {
            return None;
        }
        let job = self.press.take()?;
        self.press_running = true;
        Some(job)
    }

    /// Marks the running F8 save as finished.
    pub fn done_press(&mut self) {
        self.press_running = false;
    }

    /// Takes the next automatic highlight save to start on `fn8-auto-save`, pausing new jobs
    /// while an F8 save is running or waiting.
    pub fn start_next_auto(&mut self) -> Option<A> {
        if self.auto_running || self.press_busy() {
            return None;
        }
        let job = self.auto.pop_front()?;
        self.auto_running = true;
        Some(job)
    }

    /// Marks the running automatic highlight save as finished.
    pub fn done_auto(&mut self) {
        self.auto_running = false;
    }

    /// Takes the next tracks job to start on `fn8-tracks`, pausing new jobs while an F8 save
    /// is running or waiting.
    pub fn start_next_tracks(&mut self) -> Option<T> {
        if self.tracks_running || self.press_busy() {
            return None;
        }
        let job = self.tracks.pop_front()?;
        self.tracks_running = true;
        Some(job)
    }

    /// Marks the running tracks job as finished.
    pub fn done_tracks(&mut self) {
        self.tracks_running = false;
    }

    /// True while an F8 save runs or waits: `Status.state` is `saving` then, never for an
    /// automatic save or a tracks job.
    pub fn press_busy(&self) -> bool {
        self.press_running || self.press.is_some()
    }

    /// True when no save or tracks job runs and none waits.
    pub fn idle(&self) -> bool {
        !self.press_running
            && !self.auto_running
            && !self.tracks_running
            && self.press.is_none()
            && self.auto.is_empty()
            && self.tracks.is_empty()
    }
}

struct Shared<P, A, T> {
    queue: Mutex<(SaveQueue<P, A, T>, bool)>,
    ready: Condvar,
}

impl<P, A, T> Shared<P, A, T> {
    fn lock(&self) -> MutexGuard<'_, (SaveQueue<P, A, T>, bool)> {
        self.queue.lock().unwrap_or_else(|p| p.into_inner())
    }
}

/// Handle for queuing separate-tracks jobs onto the background `fn8-tracks` worker thread.
pub struct TracksSender<T> {
    push: Arc<dyn Fn(T) + Send + Sync>,
}

impl<T> Clone for TracksSender<T> {
    fn clone(&self) -> Self {
        TracksSender {
            push: Arc::clone(&self.push),
        }
    }
}

impl<T> TracksSender<T> {
    /// Creates a sender backed by a custom callback (used in tests).
    #[cfg(test)]
    pub(crate) fn from_fn(push: impl Fn(T) + Send + Sync + 'static) -> Self {
        TracksSender {
            push: Arc::new(push),
        }
    }

    /// Queues `job` onto `fn8-tracks`. It runs in background mode after any active F8 save
    /// completes.
    pub fn push(&self, job: T) {
        (self.push)(job);
    }
}

/// Enters Windows background processing mode (low CPU and I/O priority) on the current thread.
fn enter_background_mode() {
    // SAFETY: changes the CPU and I/O priority of the calling thread only; the pseudo handle
    // from `GetCurrentThread` is valid.
    if let Err(e) = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN) } {
        tracing::warn!("background worker keeps its thread priority: {e}");
    }
}

/// The three save workers: `fn8-save` (F8), `fn8-auto-save` (highlights), and `fn8-tracks`
/// (separate audio tracks).
pub struct Saver<P, A, T = ()> {
    shared: Arc<Shared<P, A, T>>,
    press_thread: Option<JoinHandle<()>>,
    auto_thread: Option<JoinHandle<()>>,
    tracks_thread: Option<JoinHandle<()>>,
}

impl<P: Send + 'static, A: Send + 'static, T: Send + 'static> Saver<P, A, T> {
    /// Starts `fn8-save`, `fn8-auto-save` (background mode), and `fn8-tracks` (background
    /// mode).
    ///
    /// `run` executes F8 and automatic saves on their respective threads and receives a
    /// [`TracksSender`] to hand off separate-tracks work without blocking `SaveDone`.
    /// `report` receives each save result after the save leaves the queue, so a reader of
    /// [`Saver::press_busy`] after `report` sees the save as ended. `run_tracks` encodes each
    /// queued tracks job on `fn8-tracks`.
    pub fn start_with_tracks<R: 'static>(
        run: impl Fn(SaveWork<P, A>, &TracksSender<T>) -> R + Send + Sync + 'static,
        report: impl Fn(R) + Send + Sync + 'static,
        mut run_tracks: impl FnMut(T) + Send + 'static,
    ) -> anyhow::Result<Self> {
        let shared = Arc::new(Shared {
            queue: Mutex::new((SaveQueue::default(), true)),
            ready: Condvar::new(),
        });
        let run = Arc::new(run);
        let report = Arc::new(report);
        let push_shared = Arc::clone(&shared);
        let tracks_sender = TracksSender {
            push: Arc::new(move |job: T| {
                push_shared.lock().0.push_tracks(job);
                push_shared.ready.notify_all();
            }),
        };

        let press_shared = Arc::clone(&shared);
        let press_run = Arc::clone(&run);
        let press_report = Arc::clone(&report);
        let press_tracks = tracks_sender.clone();
        let press_thread = std::thread::Builder::new()
            .name("fn8-save".into())
            .spawn(move || {
                let mut guard = press_shared.lock();
                loop {
                    if let Some(job) = guard.0.start_next_press() {
                        drop(guard);
                        let result = press_run(SaveWork::Press(job), &press_tracks);
                        guard = press_shared.lock();
                        guard.0.done_press();
                        drop(guard);
                        press_shared.ready.notify_all();
                        press_report(result);
                        guard = press_shared.lock();
                    } else if !guard.1 {
                        return;
                    } else {
                        guard = press_shared
                            .ready
                            .wait(guard)
                            .unwrap_or_else(|p| p.into_inner());
                    }
                }
            })
            .context("cannot start the save thread")?;

        let auto_shared = Arc::clone(&shared);
        let auto_run = Arc::clone(&run);
        let auto_report = Arc::clone(&report);
        let auto_tracks = tracks_sender;
        let auto_thread = std::thread::Builder::new()
            .name("fn8-auto-save".into())
            .spawn(move || {
                enter_background_mode();
                let mut guard = auto_shared.lock();
                loop {
                    if !guard.1 {
                        return;
                    }
                    if let Some(job) = guard.0.start_next_auto() {
                        drop(guard);
                        let result = auto_run(SaveWork::Auto(job), &auto_tracks);
                        guard = auto_shared.lock();
                        guard.0.done_auto();
                        drop(guard);
                        auto_shared.ready.notify_all();
                        auto_report(result);
                        guard = auto_shared.lock();
                    } else {
                        guard = auto_shared
                            .ready
                            .wait(guard)
                            .unwrap_or_else(|p| p.into_inner());
                    }
                }
            })
            .context("cannot start the automatic save thread")?;

        let tracks_shared = Arc::clone(&shared);
        let tracks_thread = std::thread::Builder::new()
            .name("fn8-tracks".into())
            .spawn(move || {
                enter_background_mode();
                let mut guard = tracks_shared.lock();
                loop {
                    if !guard.1 {
                        return;
                    }
                    if let Some(job) = guard.0.start_next_tracks() {
                        drop(guard);
                        run_tracks(job);
                        guard = tracks_shared.lock();
                        guard.0.done_tracks();
                        drop(guard);
                        tracks_shared.ready.notify_all();
                        guard = tracks_shared.lock();
                    } else {
                        guard = tracks_shared
                            .ready
                            .wait(guard)
                            .unwrap_or_else(|p| p.into_inner());
                    }
                }
            })
            .context("cannot start the tracks thread")?;

        Ok(Saver {
            shared,
            press_thread: Some(press_thread),
            auto_thread: Some(auto_thread),
            tracks_thread: Some(tracks_thread),
        })
    }

    /// Queues an F8 save. Returns `None` while an F8 save runs or waits: the request does
    /// nothing.
    pub fn request(&self, job: P) -> Option<PressStart> {
        let start = self.shared.lock().0.request(job).ok()?;
        self.shared.ready.notify_all();
        Some(start)
    }

    /// Queues an automatic save onto `fn8-auto-save`.
    pub fn push_auto(&self, job: A) {
        self.shared.lock().0.push_auto(job);
        self.shared.ready.notify_all();
    }

    /// Queues a separate-tracks job onto `fn8-tracks`.
    pub fn push_tracks(&self, job: T) {
        self.shared.lock().0.push_tracks(job);
        self.shared.ready.notify_all();
    }

    /// True while an F8 save runs or waits.
    pub fn press_busy(&self) -> bool {
        self.shared.lock().0.press_busy()
    }

    /// True while any save or tracks job runs or waits.
    pub fn busy(&self) -> bool {
        !self.shared.lock().0.idle()
    }

    /// Waits for all running and waiting saves and tracks jobs (at most `limit`), then stops
    /// all three threads. Returns `false` when work was still left at the limit.
    pub fn finish(mut self, limit: Duration) -> bool {
        let deadline = Instant::now() + limit;
        let mut guard = self.shared.lock();
        while !guard.0.idle() {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            guard = self
                .shared
                .ready
                .wait_timeout(guard, left)
                .unwrap_or_else(|p| p.into_inner())
                .0;
        }
        let idle = guard.0.idle();
        guard.1 = false;
        drop(guard);
        self.shared.ready.notify_all();
        if idle {
            for handle in [
                self.press_thread.take(),
                self.auto_thread.take(),
                self.tracks_thread.take(),
            ]
            .into_iter()
            .flatten()
            {
                let _ = handle.join();
            }
        }
        idle
    }
}

impl<P: Send + 'static, A: Send + 'static> Saver<P, A, ()> {
    /// Starts `fn8-save` and `fn8-auto-save` without a separate-tracks job payload.
    pub fn start<R: 'static>(
        run: impl Fn(SaveWork<P, A>) -> R + Send + Sync + 'static,
        report: impl Fn(R) + Send + Sync + 'static,
    ) -> anyhow::Result<Self> {
        Self::start_with_tracks(move |work, _| run(work), report, |_| {})
    }
}

impl<P, A, T> Drop for Saver<P, A, T> {
    /// Signals all worker threads to stop after their running job; a saver that was not
    /// finished does not wait for queued work.
    fn drop(&mut self) {
        self.shared.lock().1 = false;
        self.shared.ready.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc;

    use super::*;

    /// The pure queue rule: F8 starts at once while auto or tracks run, two F8 presses are
    /// busy, and new auto or tracks jobs pause while an F8 save is active.
    #[test]
    fn f8_comes_first() {
        let mut q: SaveQueue<&str, &str, &str> = SaveQueue::default();
        // An automatic save and a tracks job run; F8 still starts at once.
        q.push_auto("auto 1");
        q.push_tracks("tracks 1");
        assert_eq!(q.start_next_auto(), Some("auto 1"));
        assert_eq!(q.start_next_tracks(), Some("tracks 1"));
        assert!(!q.press_busy(), "background work is not `saving`");
        assert_eq!(q.request("f8 1"), Ok(PressStart::Now));
        assert!(q.press_busy());
        // A second F8 while the first waits is busy.
        assert_eq!(q.request("f8 2"), Err("f8 2"));
        assert_eq!(q.start_next_press(), Some("f8 1"));
        // A second F8 while the first runs is busy.
        assert_eq!(q.request("f8 3"), Err("f8 3"));
        // While F8 runs, auto and tracks finish their current jobs but start no new ones.
        q.push_auto("auto 2");
        q.push_tracks("tracks 2");
        q.done_auto();
        q.done_tracks();
        assert_eq!(q.start_next_auto(), None);
        assert_eq!(q.start_next_tracks(), None);
        // Once F8 finishes, new auto and tracks jobs can start.
        q.done_press();
        assert!(!q.press_busy());
        assert_eq!(q.start_next_auto(), Some("auto 2"));
        assert_eq!(q.start_next_tracks(), Some("tracks 2"));
        assert!(!q.idle());
        q.done_auto();
        q.done_tracks();
        assert!(q.idle());
    }

    /// WP-PF2 check 3: an F8 save starts within 50 ms while a highlight save is blocked in
    /// mid-save, and `SaveDone` arrives before the highlight save ends.
    #[test]
    fn f8_starts_within_50ms_during_running_highlight_save() {
        let (auto_started_tx, auto_started_rx) = mpsc::channel();
        let (auto_release_tx, auto_release_rx) = mpsc::channel::<()>();
        let auto_release = Mutex::new(auto_release_rx);
        let (f8_started_tx, f8_started_rx) = mpsc::channel();
        let (done_tx, done_rx) = mpsc::channel();

        let saver: Saver<&'static str, &'static str, ()> = Saver::start(
            move |work| match work {
                SaveWork::Auto(name) => {
                    auto_started_tx.send(()).unwrap();
                    auto_release.lock().unwrap().recv().unwrap();
                    name
                }
                SaveWork::Press(name) => {
                    f8_started_tx.send(Instant::now()).unwrap();
                    name
                }
            },
            move |name| {
                done_tx.send(name).unwrap();
            },
        )
        .unwrap();

        saver.push_auto("auto slow");
        auto_started_rx
            .recv_timeout(Duration::from_secs(5))
            .unwrap();
        assert!(!saver.press_busy());

        // Queue a second auto job too; it must not block F8 and must not start until F8 ends.
        saver.push_auto("auto waits");

        let requested = Instant::now();
        assert_eq!(saver.request("f8"), Some(PressStart::Now));
        let started = f8_started_rx.recv_timeout(Duration::from_secs(1)).unwrap();
        let latency = started.saturating_duration_since(requested);
        assert!(
            latency <= Duration::from_millis(50),
            "F8 waited {latency:?} behind a highlight save (limit 50 ms)"
        );
        // SaveDone arrives while the slow highlight save is still blocked.
        assert_eq!(done_rx.recv_timeout(Duration::from_secs(1)).unwrap(), "f8");

        auto_release_tx.send(()).unwrap();
        // Release the second auto job too (the same gate receives once per auto job).
        auto_release_tx.send(()).unwrap();
        let rest: Vec<&str> = (0..2)
            .map(|_| done_rx.recv_timeout(Duration::from_secs(5)).unwrap())
            .collect();
        assert_eq!(rest, ["auto slow", "auto waits"]);
        assert!(saver.finish(Duration::from_secs(5)));
    }

    /// WP-PF2 check 3 & Finding 1: an F8 save starts within 50 ms while a tracks job runs,
    /// `SaveDone` arrives before the tracks job finishes, and no new tracks job starts while
    /// an F8 save writes its clip.
    #[test]
    fn f8_starts_within_50ms_during_running_tracks_job_and_pauses_new_tracks() {
        let (tracks_started_tx, tracks_started_rx) = mpsc::channel();
        let (tracks_release_tx, tracks_release_rx) = mpsc::channel::<()>();
        let tracks_release = Mutex::new(tracks_release_rx);
        let (f8_started_tx, f8_started_rx) = mpsc::channel();
        let (f8_release_tx, f8_release_rx) = mpsc::channel::<()>();
        let f8_release = Mutex::new(f8_release_rx);
        let (done_tx, done_rx) = mpsc::channel();
        let f8_writing = Arc::new(AtomicBool::new(false));
        let f8_writing_tracks = Arc::clone(&f8_writing);
        let f8_writing_press = Arc::clone(&f8_writing);
        let started_during_f8 = Arc::new(AtomicBool::new(false));
        let started_during_f8_tracks = Arc::clone(&started_during_f8);

        let saver: Saver<&'static str, &'static str, &'static str> = Saver::start_with_tracks(
            move |work, tracks| match work {
                SaveWork::Press(name) => {
                    f8_started_tx.send((name, Instant::now())).unwrap();
                    if name == "f8-2" {
                        f8_writing_press.store(true, Ordering::SeqCst);
                        f8_release.lock().unwrap().recv().unwrap();
                        f8_writing_press.store(false, Ordering::SeqCst);
                    }
                    tracks.push(name);
                    name
                }
                SaveWork::Auto(name) => name,
            },
            move |name| {
                done_tx.send(name).unwrap();
            },
            move |name| {
                if name == "tracks-queued-during-f8" && f8_writing_tracks.load(Ordering::SeqCst) {
                    started_during_f8_tracks.store(true, Ordering::SeqCst);
                }
                tracks_started_tx.send(name).unwrap();
                tracks_release.lock().unwrap().recv().unwrap();
            },
        )
        .unwrap();

        // First F8 save: completes and delivers SaveDone immediately even while its tracks job
        // is blocked on `fn8-tracks`.
        assert_eq!(saver.request("f8-1"), Some(PressStart::Now));
        let _ = f8_started_rx.recv_timeout(Duration::from_secs(1)).unwrap();
        assert_eq!(
            done_rx.recv_timeout(Duration::from_secs(1)).unwrap(),
            "f8-1"
        );
        assert_eq!(
            tracks_started_rx
                .recv_timeout(Duration::from_secs(1))
                .unwrap(),
            "f8-1"
        );

        // Second F8 press while `f8-1`'s tracks job is still running: must start within 50 ms.
        let requested = Instant::now();
        assert_eq!(saver.request("f8-2"), Some(PressStart::Now));
        let (name, started) = f8_started_rx.recv_timeout(Duration::from_secs(1)).unwrap();
        assert_eq!(name, "f8-2");
        let latency = started.saturating_duration_since(requested);
        assert!(
            latency <= Duration::from_millis(50),
            "F8 waited {latency:?} behind a tracks job (limit 50 ms)"
        );

        // Queue another tracks job and finish `f8-1`'s tracks job while `f8-2` is still writing.
        // The queued tracks job must NOT start until `f8-2` finishes.
        saver.push_tracks("tracks-queued-during-f8");
        tracks_release_tx.send(()).unwrap();
        assert!(
            tracks_started_rx
                .recv_timeout(Duration::from_millis(40))
                .is_err(),
            "a new tracks job started while an F8 save was writing its clip"
        );

        // Finish `f8-2`; now queued tracks jobs may proceed.
        f8_release_tx.send(()).unwrap();
        assert_eq!(
            done_rx.recv_timeout(Duration::from_secs(1)).unwrap(),
            "f8-2"
        );
        assert_eq!(
            tracks_started_rx
                .recv_timeout(Duration::from_secs(1))
                .unwrap(),
            "tracks-queued-during-f8"
        );
        tracks_release_tx.send(()).unwrap();
        assert_eq!(
            tracks_started_rx
                .recv_timeout(Duration::from_secs(1))
                .unwrap(),
            "f8-2"
        );
        tracks_release_tx.send(()).unwrap();

        assert!(!started_during_f8.load(Ordering::SeqCst));
        assert!(saver.finish(Duration::from_secs(5)));
    }
}
