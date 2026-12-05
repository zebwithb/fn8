//! The pipe of the recorder: `Request::Quit` before the swap and `Request::GetStatus` after
//! the start of the new version.

use std::process::Child;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use fn8_ipc::{Client, IpcError};
use fn8_types::ipc::{Event, Request};

/// Wait between two connect tries while another client (the closing app) holds the pipe.
const RETRY: Duration = Duration::from_millis(100);
/// How long a missing pipe means: no recorder runs.
const ABSENT_AFTER: Duration = Duration::from_millis(500);

/// What [`send_quit`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuitSent {
    /// The recorder received `Quit`.
    Sent,
    /// No pipe: no recorder runs (or it runs without a pipe).
    NoRecorder,
    /// The pipe stayed busy or broken until the deadline.
    Failed,
}

/// Sends `Request::Quit` to the recorder on `pipe`. While another client holds the pipe
/// (the app that is closing), it tries again until `deadline`.
pub fn send_quit(pipe: &str, deadline: Instant) -> QuitSent {
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match Client::connect_to(pipe, ABSENT_AFTER.min(left)) {
            Ok(client) => {
                let (mut sender, _receiver) = client.split();
                return match sender.send(&Request::Quit) {
                    Ok(()) => QuitSent::Sent,
                    Err(e) => {
                        tracing::warn!("Quit not sent: {e}");
                        QuitSent::Failed
                    }
                };
            }
            Err(IpcError::Timeout(_)) => return QuitSent::NoRecorder,
            Err(e) => {
                if left.is_zero() {
                    tracing::warn!("the recorder pipe stayed unusable: {e}");
                    return QuitSent::Failed;
                }
                std::thread::sleep(RETRY.min(left));
            }
        }
    }
}

/// Waits until the recorder on `pipe` answers `GetStatus`, at most `limit`. Stops early
/// with `false` when `child` (the started recorder) ends.
pub fn answers_status(pipe: &str, child: &mut Child, limit: Duration) -> bool {
    let deadline = Instant::now() + limit;
    loop {
        if child.try_wait().ok().flatten().is_some() {
            return false;
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return false;
        }
        match Client::connect_to(pipe, ABSENT_AFTER.min(left)) {
            Ok(client) => {
                let (mut sender, mut receiver) = client.split();
                if sender.send(&Request::GetStatus).is_err() {
                    continue;
                }
                // The receiver blocks; a thread keeps the deadline. A recorder that never
                // answers leaves the thread waiting until this process ends.
                let (tx, rx) = mpsc::channel();
                std::thread::spawn(move || {
                    while let Ok(Some(event)) = receiver.recv() {
                        if matches!(event, Event::Status(_)) {
                            let _ = tx.send(());
                            return;
                        }
                    }
                });
                let left = deadline.saturating_duration_since(Instant::now());
                return rx.recv_timeout(left).is_ok();
            }
            Err(_) => std::thread::sleep(RETRY.min(left)),
        }
    }
}
