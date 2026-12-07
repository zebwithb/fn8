//! The save thread `fn8-save`: one save at a time, and F8 comes first (WP-AC7, part 2.4).
//!
//! The owner: "I always press the f8 key to clip". Before WP-AC7 a save request during a
//! running save was lost (`SaveStart::Busy`). With automatic saves that rule would lose F8
//! presses, so:
//!
//! 1. An F8 press while an automatic save runs gives its clip: its save starts when the
//!    running save ends, with its own press time.
//! 2. A plan that comes while a save runs waits.
//! 3. An F8 save goes before each plan that waits.
//! 4. Two F8 presses keep the old rule: a press while an F8 save runs or waits is busy.
//!
//! [`SaveQueue`] is the pure rule; [`Saver`] runs it on the thread.

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::Context;

/// A job of the save thread: an F8 save (`P`) or an automatic save (`A`).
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
    /// At once: no save runs.
    Now,
    /// When the running automatic save ends.
    AfterAuto,
}

/// The kind of the running save.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Running {
    Press,
    Auto,
}

/// The order of the saves.
#[derive(Debug)]
pub struct SaveQueue<P, A> {
    running: Option<Running>,
    press: Option<P>,
    auto: VecDeque<A>,
}

impl<P, A> Default for SaveQueue<P, A> {
    fn default() -> Self {
        SaveQueue {
            running: None,
            press: None,
            auto: VecDeque::new(),
        }
    }
}

impl<P, A> SaveQueue<P, A> {
    /// An F8 save. `Err(job)` while an F8 save runs or waits (rule 4).
    pub fn request(&mut self, job: P) -> Result<PressStart, P> {
        if self.running == Some(Running::Press) || self.press.is_some() {
            return Err(job);
        }
        self.press = Some(job);
        Ok(match self.running {
            Some(Running::Auto) => PressStart::AfterAuto,
            _ => PressStart::Now,
        })
    }

    /// An automatic save. It waits while a save runs, and after each F8 save.
    pub fn push_auto(&mut self, job: A) {
        self.auto.push_back(job);
    }

    /// The save that starts now, when none runs: the F8 save first.
    pub fn start_next(&mut self) -> Option<SaveWork<P, A>> {
        if self.running.is_some() {
            return None;
        }
        if let Some(job) = self.press.take() {
            self.running = Some(Running::Press);
            return Some(SaveWork::Press(job));
        }
        let job = self.auto.pop_front()?;
        self.running = Some(Running::Auto);
        Some(SaveWork::Auto(job))
    }

    /// The running save ended.
    pub fn done(&mut self) {
        self.running = None;
    }

    /// True while an F8 save runs or waits: `Status.state` is `saving` then, never for an
    /// automatic save.
    pub fn press_busy(&self) -> bool {
        self.running == Some(Running::Press) || self.press.is_some()
    }

    /// True when no save runs and none waits.
    pub fn idle(&self) -> bool {
        self.running.is_none() && self.press.is_none() && self.auto.is_empty()
    }
}

struct Shared<P, A> {
    queue: Mutex<(SaveQueue<P, A>, bool)>,
    ready: Condvar,
}

impl<P, A> Shared<P, A> {
    fn lock(&self) -> MutexGuard<'_, (SaveQueue<P, A>, bool)> {
        self.queue.lock().unwrap_or_else(|p| p.into_inner())
    }
}

/// The save thread.
pub struct Saver<P, A> {
    shared: Arc<Shared<P, A>>,
    thread: Option<JoinHandle<()>>,
}

impl<P: Send + 'static, A: Send + 'static> Saver<P, A> {
    /// Starts the thread `fn8-save`. `run` runs each save on it, one at a time; `report`
    /// gets its result after the save left the queue, so a reader of
    /// [`Saver::press_busy`] after the report sees the save as ended.
    pub fn start<R: 'static>(
        mut run: impl FnMut(SaveWork<P, A>) -> R + Send + 'static,
        mut report: impl FnMut(R) + Send + 'static,
    ) -> anyhow::Result<Self> {
        let shared = Arc::new(Shared {
            queue: Mutex::new((SaveQueue::default(), true)),
            ready: Condvar::new(),
        });
        let thread_shared = Arc::clone(&shared);
        let thread = std::thread::Builder::new()
            .name("fn8-save".into())
            .spawn(move || {
                let shared = thread_shared;
                let mut guard = shared.lock();
                loop {
                    if let Some(work) = guard.0.start_next() {
                        drop(guard);
                        let result = run(work);
                        guard = shared.lock();
                        guard.0.done();
                        drop(guard);
                        shared.ready.notify_all();
                        report(result);
                        guard = shared.lock();
                    } else if !guard.1 {
                        return;
                    } else {
                        guard = shared.ready.wait(guard).unwrap_or_else(|p| p.into_inner());
                    }
                }
            })
            .context("cannot start the save thread")?;
        Ok(Saver {
            shared,
            thread: Some(thread),
        })
    }

    /// Queues an F8 save. `None` while an F8 save runs or waits: the request does nothing.
    pub fn request(&self, job: P) -> Option<PressStart> {
        let start = self.shared.lock().0.request(job).ok()?;
        self.shared.ready.notify_all();
        Some(start)
    }

    /// Queues an automatic save.
    pub fn push_auto(&self, job: A) {
        self.shared.lock().0.push_auto(job);
        self.shared.ready.notify_all();
    }

    /// True while an F8 save runs or waits.
    pub fn press_busy(&self) -> bool {
        self.shared.lock().0.press_busy()
    }

    /// True while a save runs or waits.
    pub fn busy(&self) -> bool {
        !self.shared.lock().0.idle()
    }

    /// Waits for the running and the waiting saves (at most `limit`), then stops the thread.
    /// Returns false when saves were still left at the limit.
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
        if idle && let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        idle
    }
}

impl<P, A> Drop for Saver<P, A> {
    /// The thread ends after the saves of its queue; a saver that was not finished does not
    /// wait for them.
    fn drop(&mut self) {
        self.shared.lock().1 = false;
        self.shared.ready.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;

    /// The rule of the order (WP-AC7, test 3): F8 during an automatic save, a plan during an
    /// F8 save, F8 before a plan that waits, and 2 F8 presses.
    #[test]
    fn f8_comes_first() {
        let mut q: SaveQueue<&str, &str> = SaveQueue::default();
        // An automatic save runs; F8 waits for it and starts after it.
        q.push_auto("auto 1");
        assert_eq!(q.start_next(), Some(SaveWork::Auto("auto 1")));
        assert!(!q.press_busy(), "an automatic save is not `saving`");
        assert_eq!(q.request("f8 1"), Ok(PressStart::AfterAuto));
        assert!(q.press_busy());
        // A second F8 while the first waits: the old rule, busy.
        assert_eq!(q.request("f8 2"), Err("f8 2"));
        // A plan that comes now waits behind the F8 save.
        q.push_auto("auto 2");
        assert_eq!(q.start_next(), None, "one save at a time");
        q.done();
        assert_eq!(q.start_next(), Some(SaveWork::Press("f8 1")));
        // A plan during an F8 save waits; a second F8 is busy.
        q.push_auto("auto 3");
        assert_eq!(q.request("f8 3"), Err("f8 3"));
        q.done();
        assert!(!q.press_busy());
        // F8 goes before the plans that wait.
        assert_eq!(q.request("f8 4"), Ok(PressStart::Now));
        assert_eq!(q.start_next(), Some(SaveWork::Press("f8 4")));
        q.done();
        assert_eq!(q.start_next(), Some(SaveWork::Auto("auto 2")));
        q.done();
        assert_eq!(q.start_next(), Some(SaveWork::Auto("auto 3")));
        assert!(!q.idle());
        q.done();
        assert!(q.idle());
    }

    /// The thread runs the rule: an F8 press during a slow automatic save gives its clip
    /// right after it, before a plan that came earlier, and `press_busy` never shows an
    /// automatic save.
    #[test]
    fn the_thread_runs_f8_after_the_running_automatic_save_and_before_the_waiting_plans() {
        let (gate_tx, gate) = mpsc::channel::<()>();
        let gate = Mutex::new(gate);
        let (order_tx, order) = mpsc::channel();
        let saver: Saver<&'static str, &'static str> = Saver::start(
            move |work| {
                let name = match work {
                    SaveWork::Press(name) | SaveWork::Auto(name) => name,
                };
                if name == "auto slow" {
                    gate.lock().unwrap().recv().unwrap();
                }
                name
            },
            move |name| order_tx.send(name).unwrap(),
        )
        .unwrap();
        saver.push_auto("auto slow");
        // The slow automatic save runs (the thread took it).
        let deadline = Instant::now() + Duration::from_secs(5);
        while saver.shared.lock().0.running.is_none() {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(!saver.press_busy());
        saver.push_auto("auto waits");
        assert_eq!(saver.request("f8"), Some(PressStart::AfterAuto));
        assert_eq!(saver.request("f8 again"), None);
        assert!(saver.press_busy());
        gate_tx.send(()).unwrap();
        let got: Vec<&str> = (0..3)
            .map(|_| order.recv_timeout(Duration::from_secs(5)).unwrap())
            .collect();
        assert_eq!(got, ["auto slow", "f8", "auto waits"]);
        assert!(saver.finish(Duration::from_secs(5)));
    }
}
