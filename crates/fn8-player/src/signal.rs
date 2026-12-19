//! A wake-up from the decoder thread to a task of the window thread. Waiting uses no timer
//! and no CPU time.

use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll, Waker};

#[derive(Default)]
struct State {
    set: bool,
    waker: Option<Waker>,
}

/// A flag that one thread sets and one task waits for.
#[derive(Default)]
pub(crate) struct Signal(Mutex<State>);

impl Signal {
    /// Sets the flag and wakes the waiting task.
    pub(crate) fn notify(&self) {
        let waker = {
            let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            state.set = true;
            state.waker.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    }

    /// Waits until the flag is set, then clears it.
    pub(crate) fn wait(self: &Arc<Self>) -> Wait {
        Wait(Arc::clone(self))
    }
}

/// The future of [`Signal::wait`].
pub(crate) struct Wait(Arc<Signal>);

impl Future for Wait {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        let mut state = self.0.0.lock().unwrap_or_else(PoisonError::into_inner);
        if std::mem::take(&mut state.set) {
            Poll::Ready(())
        } else {
            state.waker = Some(cx.waker().clone());
            Poll::Pending
        }
    }
}
