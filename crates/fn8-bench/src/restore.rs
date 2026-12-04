//! A guard that undoes a change on every exit path of a scope.
//!
//! `fn8-bench` holds the display mode in a [`RestoreGuard`] while it runs in exclusive
//! fullscreen. The guard runs [`Restore::restore`] exactly once: on a normal end, on an early
//! return with an error, and while a panic unwinds. Ctrl+C, the watchdog and the panic hook
//! use a process-wide emergency reset in addition (see the Windows `display` module).

/// Undoes one change. [`RestoreGuard`] calls it at most once.
pub trait Restore {
    /// Undoes the change. Must not panic: it can run during a panic unwind.
    fn restore(&mut self);
}

/// Calls [`Restore::restore`] once, at [`RestoreGuard::restore_now`] or at drop.
pub struct RestoreGuard<R: Restore> {
    inner: Option<R>,
}

impl<R: Restore> RestoreGuard<R> {
    /// Guards `inner`. The change must already be in effect.
    pub fn new(inner: R) -> RestoreGuard<R> {
        RestoreGuard { inner: Some(inner) }
    }

    /// Restores now. Later calls and the drop do nothing.
    pub fn restore_now(&mut self) {
        if let Some(mut inner) = self.inner.take() {
            inner.restore();
        }
    }
}

impl<R: Restore> Drop for RestoreGuard<R> {
    fn drop(&mut self) {
        self.restore_now();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// Counts restores, and the restores that ran while the thread panicked.
    struct FakeDisplay {
        restores: Arc<AtomicU32>,
        during_panic: Arc<AtomicU32>,
    }

    impl Restore for FakeDisplay {
        fn restore(&mut self) {
            self.restores.fetch_add(1, Ordering::SeqCst);
            if std::thread::panicking() {
                self.during_panic.fetch_add(1, Ordering::SeqCst);
            }
        }
    }

    fn fake() -> (FakeDisplay, Arc<AtomicU32>, Arc<AtomicU32>) {
        let restores = Arc::new(AtomicU32::new(0));
        let during_panic = Arc::new(AtomicU32::new(0));
        (
            FakeDisplay {
                restores: Arc::clone(&restores),
                during_panic: Arc::clone(&during_panic),
            },
            restores,
            during_panic,
        )
    }

    #[test]
    fn restores_on_the_panic_path() {
        let (display, restores, during_panic) = fake();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            let _guard = RestoreGuard::new(display);
            panic!("render loop failed");
        }));
        assert!(result.is_err());
        assert_eq!(restores.load(Ordering::SeqCst), 1);
        assert_eq!(during_panic.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn restores_on_an_error_return() {
        fn run(display: FakeDisplay) -> Result<(), &'static str> {
            let _guard = RestoreGuard::new(display);
            Err("present failed")?;
            Ok(())
        }
        let (display, restores, during_panic) = fake();
        assert!(run(display).is_err());
        assert_eq!(restores.load(Ordering::SeqCst), 1);
        assert_eq!(during_panic.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn restores_once_when_called_early() {
        let (display, restores, _) = fake();
        let mut guard = RestoreGuard::new(display);
        guard.restore_now();
        guard.restore_now();
        drop(guard);
        assert_eq!(restores.load(Ordering::SeqCst), 1);
    }
}
