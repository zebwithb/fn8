//! The IPC server of `fn8.exe` for the clip library app `fn8-ui.exe` (`docs/PLAN.md`
//! section 5.9), on top of `fn8_ipc::Server`.
//!
//! Two threads, both blocked while nothing happens, so the server costs no CPU while no app
//! is connected:
//!
//! - "fn8-ipc" accepts one app at a time and passes each request to a callback (the main loop).
//!   When the app leaves, the next app can connect.
//! - "fn8-ipc-send" writes the events of the main loop to the app. A full pipe blocks only
//!   this thread, never the main loop.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use anyhow::Context;
use crossbeam_channel::Sender;
use fn8_ipc::{EventSender, IpcError, Server};
use fn8_types::ipc::{Event, Request};

/// Wait after an accept error, so a broken pipe cannot spin the thread.
const ACCEPT_RETRY: Duration = Duration::from_millis(200);

/// What the server passes to the main loop.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IpcInput {
    /// The connected app sent a request.
    Request(Request),
    /// The app closed the connection. A running save-key test ends.
    ClientLeft,
}

/// The current app connection, shared by the two threads.
#[derive(Default)]
struct Link {
    sender: Mutex<Option<EventSender>>,
    connected: AtomicBool,
}

impl Link {
    fn set(&self, sender: Option<EventSender>) {
        self.connected.store(sender.is_some(), Ordering::Release);
        *self.sender.lock().unwrap_or_else(PoisonError::into_inner) = sender;
    }

    fn sender(&self) -> Option<EventSender> {
        self.sender
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// The running IPC server.
pub struct IpcHost {
    events: Option<Sender<Event>>,
    link: Arc<Link>,
    writer: Option<JoinHandle<()>>,
}

impl IpcHost {
    /// Creates the pipe `name` and starts the threads. `on_input` runs on the "fn8-ipc"
    /// thread for each request and when the app leaves.
    ///
    /// The accept thread ends with the process: it waits in the pipe, and only a new app
    /// would wake it.
    pub fn start(
        name: &str,
        on_input: impl Fn(IpcInput) + Send + 'static,
    ) -> anyhow::Result<IpcHost> {
        let server =
            Server::bind_to(name).with_context(|| format!("cannot create the pipe {name}"))?;
        let link = Arc::new(Link::default());
        let (events, event_rx) = crossbeam_channel::unbounded::<Event>();

        let reader_link = Arc::clone(&link);
        std::thread::Builder::new()
            .name("fn8-ipc".into())
            .spawn(move || serve(&server, &reader_link, &on_input))
            .context("cannot start the IPC thread")?;

        let writer_link = Arc::clone(&link);
        let writer = std::thread::Builder::new()
            .name("fn8-ipc-send".into())
            .spawn(move || {
                for event in event_rx {
                    // Without an app, the event is dropped. A write error means the app left;
                    // the reader thread sees that too and clears the link.
                    if let Some(sender) = writer_link.sender() {
                        let _ = sender.send(&event);
                    }
                }
            })
            .context("cannot start the IPC send thread")?;

        Ok(IpcHost {
            events: Some(events),
            link,
            writer: Some(writer),
        })
    }

    /// True while an app is connected.
    pub fn is_connected(&self) -> bool {
        self.link.connected.load(Ordering::Acquire)
    }

    /// Queues `event` for the connected app. Returns at once. Without an app, the event is
    /// dropped.
    pub fn send(&self, event: Event) {
        if let Some(events) = &self.events {
            let _ = events.send(event);
        }
    }

    /// Sends the queued events and stops the send thread.
    pub fn stop(mut self) {
        self.events = None;
        if let Some(writer) = self.writer.take() {
            let _ = writer.join();
        }
    }
}

/// The loop of the "fn8-ipc" thread: one app at a time.
fn serve(server: &Server, link: &Link, on_input: &impl Fn(IpcInput)) {
    loop {
        let mut conn = match server.accept() {
            Ok(conn) => conn,
            Err(IpcError::Closed) => return,
            Err(e) => {
                tracing::warn!("IPC accept failed: {e}");
                std::thread::sleep(ACCEPT_RETRY);
                continue;
            }
        };
        link.set(Some(conn.sender()));
        loop {
            match conn.recv() {
                Ok(Some(request)) => on_input(IpcInput::Request(request)),
                Err(e @ (IpcError::InvalidMessage(_) | IpcError::LineTooLong { .. })) => {
                    // This thread may wait for a full pipe; the main loop never does.
                    let _ = conn.sender().send(&Event::Error {
                        message: format!("fn8 did not understand a request: {e}"),
                    });
                }
                Ok(None) | Err(_) => break,
            }
        }
        link.set(None);
        on_input(IpcInput::ClientLeft);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use fn8_ipc::Client;

    use super::*;

    const WAIT: Duration = Duration::from_secs(5);

    fn unique_pipe(tag: &str) -> String {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        format!(
            "fn8-rec-unit-{tag}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        )
    }

    #[test]
    fn requests_reach_the_callback_and_events_reach_the_app() {
        let pipe = unique_pipe("roundtrip");
        let (tx, rx) = crossbeam_channel::unbounded();
        let host = IpcHost::start(&pipe, move |input| {
            let _ = tx.send(input);
        })
        .unwrap();
        assert!(!host.is_connected());

        let (mut sender, mut receiver) = Client::connect_to(&pipe, WAIT).unwrap().split();
        sender.send(&Request::SetBuffer { on: false }).unwrap();
        assert_eq!(
            rx.recv_timeout(WAIT).unwrap(),
            IpcInput::Request(Request::SetBuffer { on: false })
        );
        assert!(host.is_connected());

        host.send(Event::HotkeyPressed);
        assert_eq!(receiver.recv().unwrap(), Some(Event::HotkeyPressed));

        drop((sender, receiver));
        assert_eq!(rx.recv_timeout(WAIT).unwrap(), IpcInput::ClientLeft);
        assert!(!host.is_connected());
        host.stop();
    }

    #[test]
    fn a_new_app_connects_after_the_old_one_left() {
        let pipe = unique_pipe("replace");
        let (tx, rx) = crossbeam_channel::unbounded();
        let host = IpcHost::start(&pipe, move |input| {
            let _ = tx.send(input);
        })
        .unwrap();

        let first = Client::connect_to(&pipe, WAIT).unwrap();
        drop(first);
        assert_eq!(rx.recv_timeout(WAIT).unwrap(), IpcInput::ClientLeft);

        let start = Instant::now();
        let (mut sender, _receiver) = Client::connect_to(&pipe, WAIT).unwrap().split();
        assert!(start.elapsed() < Duration::from_secs(1));
        sender.send(&Request::GetStatus).unwrap();
        assert_eq!(
            rx.recv_timeout(WAIT).unwrap(),
            IpcInput::Request(Request::GetStatus)
        );
        host.stop();
    }

    #[test]
    fn a_second_server_on_the_same_pipe_fails_and_the_first_keeps_serving() {
        let pipe = unique_pipe("twice");
        let (tx, rx) = crossbeam_channel::unbounded();
        let host = IpcHost::start(&pipe, move |input| {
            let _ = tx.send(input);
        })
        .unwrap();
        assert!(IpcHost::start(&pipe, |_| {}).is_err());

        let (mut sender, _receiver) = Client::connect_to(&pipe, WAIT).unwrap().split();
        sender.send(&Request::GetStatus).unwrap();
        assert_eq!(
            rx.recv_timeout(WAIT).unwrap(),
            IpcInput::Request(Request::GetStatus)
        );
        host.stop();
    }
}
