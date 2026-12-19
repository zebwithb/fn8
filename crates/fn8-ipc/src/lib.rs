//! Named-pipe transport for `fn8_types::ipc::{Request, Event}`.
//!
//! Work package WP-P1 (`docs/workplan/WP-P1.md`). Platform-neutral: on Windows a
//! named pipe, elsewhere a local socket (so tests run on Linux too).
//!
//! # API to deliver
//!
//! - `pipe_name() -> String`: `fn8_types::ipc::PIPE_BASE_NAME` plus the user name.
//! - `Server::bind() -> Result<Server, IpcError>`. `Server::accept(&self) -> Result<ServerConn, IpcError>`.
//!   The recorder runs `accept` on its own thread. One UI client at a time is enough,
//!   but a second client must get a clear error, not a hang.
//! - `ServerConn`: `recv(&mut self) -> Result<Option<Request>, IpcError>` (`None` = client left)
//!   and a cloneable sender half that other threads use to `send(&Event)`.
//! - `Client::connect(timeout: Duration) -> Result<Client, IpcError>`.
//!   `Client::split(self) -> (ClientSender, ClientReceiver)`, so the UI can wait for
//!   events while it sends requests.
//!
//! Additions: `Server::bind_to(name)` and `Client::connect_to(name, timeout)` take an
//! explicit pipe name, so tests use a unique name and parallel runs do not collide.
//!
//! # Rules
//!
//! - One JSON object per line, UTF-8. Maximum line 64 KiB. A bad line gives an error
//!   for that line only; the connection stays open.
//! - Only the current Windows user can open the pipe.
//!
//! # Handshake
//!
//! A background thread in [`Server`] accepts every client at once and writes one
//! transport line: [`HELLO_OK`] or [`HELLO_BUSY`]. A busy client gets
//! [`IpcError::Busy`] from [`Client::connect`] at once, so it never hangs. After
//! `HELLO_OK`, every line is a `Request` (client to server) or an `Event` (server to client).
//!
//! # Blocking
//!
//! All calls block on the calling thread. [`EventSender::send`] blocks while the pipe
//! buffer is full, so send events from a thread that may wait (not the capture thread).

mod codec;
#[cfg(windows)]
mod win;

use std::{
    io::{self, Write},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use fn8_types::ipc::{Event, PIPE_BASE_NAME, Request};
use interprocess::{
    ConnectWaitMode,
    local_socket::{
        ConnectOptions, GenericNamespaced, Listener, ListenerOptions, Name, Stream, prelude::*,
    },
};

use codec::LineReader;

/// Maximum length of one line in bytes, `\n` included. Longer lines are rejected.
pub const MAX_LINE_BYTES: usize = 64 * 1024;

/// Handshake line for an accepted client.
const HELLO_OK: &[u8] = b"{\"fn8_ipc\":\"ok\"}\n";
/// Handshake line for a client that is rejected because another client is connected.
const HELLO_BUSY: &[u8] = b"{\"fn8_ipc\":\"busy\"}\n";
/// Wait between connect attempts while the server does not exist yet.
const CONNECT_RETRY: Duration = Duration::from_millis(20);

/// Errors of the IPC transport.
#[derive(Debug, thiserror::Error)]
pub enum IpcError {
    /// The operating system reported an I/O error.
    #[error("pipe I/O error: {0}")]
    Io(#[from] io::Error),
    /// A line is not a valid message. The connection stays open.
    #[error("invalid message: {0}")]
    InvalidMessage(String),
    /// A line is longer than the limit. The connection stays open.
    #[error("line longer than {max} bytes")]
    LineTooLong {
        /// The limit in bytes.
        max: usize,
    },
    /// Another fn8 window is already connected to the recorder.
    #[error("another fn8 window is already connected to the recorder")]
    Busy,
    /// No server answered within the timeout.
    #[error("the fn8 recorder did not answer within {0:?}")]
    Timeout(Duration),
    /// The server stopped.
    #[error("the IPC server stopped")]
    Closed,
}

/// Returns the pipe name for the current user: `fn8-<user name>`.
///
/// Characters other than ASCII letters, digits, `-` and `_` become `_`.
pub fn pipe_name() -> String {
    let user = std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_else(|_| "unknown".to_owned());
    let user: String = user
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("{PIPE_BASE_NAME}-{user}")
}

fn to_name(name: &str) -> Result<Name<'_>, IpcError> {
    Ok(name.to_ns_name::<GenericNamespaced>()?)
}

/// State that the server and its connections share.
struct Shared {
    /// `true` while a client holds the connection.
    busy: AtomicBool,
    /// `true` after the [`Server`] is dropped.
    stop: AtomicBool,
}

/// The recorder side. Accepts one UI client at a time.
pub struct Server {
    name: String,
    shared: Arc<Shared>,
    conns: Mutex<mpsc::Receiver<Result<ServerConn, IpcError>>>,
}

impl Server {
    /// Creates the pipe with the name from [`pipe_name`].
    pub fn bind() -> Result<Server, IpcError> {
        Self::bind_to(&pipe_name())
    }

    /// Creates the pipe with the given name. Fails if a pipe with this name exists.
    pub fn bind_to(name: &str) -> Result<Server, IpcError> {
        let options = ListenerOptions::new()
            .name(to_name(name)?)
            .try_overwrite(false);
        #[cfg(windows)]
        let options = {
            use interprocess::os::windows::local_socket::ListenerOptionsExt;
            options.security_descriptor(win::current_user_only_sd()?)
        };
        let listener = options.create_sync()?;
        let shared = Arc::new(Shared {
            busy: AtomicBool::new(false),
            stop: AtomicBool::new(false),
        });
        let (tx, rx) = mpsc::channel();
        let thread_shared = Arc::clone(&shared);
        thread::Builder::new()
            .name("fn8-ipc-accept".to_owned())
            .spawn(move || accept_loop(&listener, &thread_shared, &tx))?;
        Ok(Server {
            name: name.to_owned(),
            shared,
            conns: Mutex::new(rx),
        })
    }

    /// Waits for the next UI client.
    pub fn accept(&self) -> Result<ServerConn, IpcError> {
        let conns = self.conns.lock().unwrap_or_else(|e| e.into_inner());
        conns.recv().map_err(|_| IpcError::Closed)?
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        // Wake the accept thread, so it sees `stop`, releases the pipe and ends.
        if let Ok(name) = to_name(&self.name) {
            let _ = ConnectOptions::new()
                .name(name)
                .wait_mode(ConnectWaitMode::Timeout(Duration::from_millis(200)))
                .connect_sync();
        }
    }
}

fn accept_loop(
    listener: &Listener,
    shared: &Arc<Shared>,
    tx: &mpsc::Sender<Result<ServerConn, IpcError>>,
) {
    loop {
        let accepted = listener.accept();
        if shared.stop.load(Ordering::SeqCst) {
            return;
        }
        let mut stream = match accepted {
            Ok(stream) => stream,
            Err(e) => {
                if tx.send(Err(e.into())).is_err() {
                    return;
                }
                continue;
            }
        };
        if shared.busy.swap(true, Ordering::SeqCst) {
            // The pipe keeps the line readable after the drop (interprocess lingers).
            let _ = stream.write_all(HELLO_BUSY);
            continue;
        }
        let guard = BusyGuard(Arc::clone(shared));
        if stream.write_all(HELLO_OK).is_err() {
            continue;
        }
        let stream = PipeHalf(Arc::new(stream));
        let conn = ServerConn {
            reader: LineReader::new(stream.clone()),
            sender: EventSender(Arc::new(Mutex::new(stream))),
            guard: Some(guard),
        };
        if tx.send(Ok(conn)).is_err() {
            return;
        }
    }
}

/// Clears [`Shared::busy`] when the connection ends.
struct BusyGuard(Arc<Shared>);

impl Drop for BusyGuard {
    fn drop(&mut self) {
        self.0.busy.store(false, Ordering::SeqCst);
    }
}

/// One connected UI client, on the recorder side.
pub struct ServerConn {
    reader: LineReader<PipeHalf>,
    sender: EventSender,
    guard: Option<BusyGuard>,
}

impl ServerConn {
    /// Waits for the next request. `Ok(None)`: the client left, and a new client can connect.
    ///
    /// A bad or too long line gives an error for that line only. Call `recv` again for the next line.
    pub fn recv(&mut self) -> Result<Option<Request>, IpcError> {
        if self.guard.is_none() {
            return Ok(None);
        }
        match self.reader.read_line() {
            Ok(Some(line)) => codec::decode(&line).map(Some),
            Ok(None) => {
                self.guard = None;
                Ok(None)
            }
            Err(IpcError::Io(e)) => {
                self.guard = None;
                Err(IpcError::Io(e))
            }
            Err(e) => Err(e),
        }
    }

    /// Returns a sender that other threads use to send events to this client.
    pub fn sender(&self) -> EventSender {
        self.sender.clone()
    }
}

/// Sends events to one UI client. Clones share the same pipe.
#[derive(Clone)]
pub struct EventSender(Arc<Mutex<PipeHalf>>);

impl EventSender {
    /// Sends one event. Fails with [`IpcError::Io`] after the client left.
    pub fn send(&self, event: &Event) -> Result<(), IpcError> {
        let line = codec::encode(event)?;
        let mut half = self.0.lock().unwrap_or_else(|e| e.into_inner());
        half.write_all(&line)?;
        Ok(())
    }
}

/// One side (reads or writes) of a shared stream. `&Stream` implements `Read` and `Write`, so
/// one thread can read while another writes. The pipe closes when the last half is dropped.
#[derive(Clone)]
struct PipeHalf(Arc<Stream>);

impl io::Read for PipeHalf {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        (&*self.0).read(buf)
    }
}

impl Write for PipeHalf {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        (&*self.0).write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        (&*self.0).flush()
    }
}

/// The UI side of the connection.
pub struct Client {
    sender: ClientSender,
    receiver: ClientReceiver,
}

impl Client {
    /// Connects to the pipe with the name from [`pipe_name`].
    pub fn connect(timeout: Duration) -> Result<Client, IpcError> {
        Self::connect_to(&pipe_name(), timeout)
    }

    /// Connects to the pipe with the given name.
    ///
    /// Retries until `timeout` while the pipe does not exist (the recorder is starting).
    /// Returns [`IpcError::Busy`] if another client is connected.
    pub fn connect_to(name: &str, timeout: Duration) -> Result<Client, IpcError> {
        let deadline = Instant::now() + timeout;
        let stream = loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            match ConnectOptions::new()
                .name(to_name(name)?)
                .wait_mode(ConnectWaitMode::Timeout(remaining))
                .connect_sync()
            {
                Ok(stream) => break stream,
                Err(e) if is_retryable(&e) && !remaining.is_zero() => {
                    thread::sleep(CONNECT_RETRY.min(remaining));
                }
                Err(e) if is_retryable(&e) || e.kind() == io::ErrorKind::TimedOut => {
                    return Err(IpcError::Timeout(timeout));
                }
                Err(e) => return Err(e.into()),
            }
        };
        let stream = PipeHalf(Arc::new(stream));
        let send = stream.clone();
        let mut reader = LineReader::new(stream);
        // Read the handshake on a helper thread, so a stuck server cannot exceed `timeout`.
        // If the server never answers, the helper ends when the server closes the pipe.
        let (tx, rx) = mpsc::channel();
        thread::Builder::new()
            .name("fn8-ipc-hello".to_owned())
            .spawn(move || {
                let hello = reader.read_line();
                let _ = tx.send((hello, reader));
            })?;
        let remaining = deadline.saturating_duration_since(Instant::now());
        let (hello, reader) = rx
            .recv_timeout(remaining)
            .map_err(|_| IpcError::Timeout(timeout))?;
        match hello?.as_deref() {
            Some(line) if strip_nl(HELLO_OK) == line => Ok(Client {
                sender: ClientSender(send),
                receiver: ClientReceiver(reader),
            }),
            Some(line) if strip_nl(HELLO_BUSY) == line => Err(IpcError::Busy),
            Some(_) => Err(IpcError::InvalidMessage(
                "unexpected handshake from server".to_owned(),
            )),
            None => Err(IpcError::Closed),
        }
    }

    /// Splits the client, so one thread waits for events while another sends requests.
    pub fn split(self) -> (ClientSender, ClientReceiver) {
        (self.sender, self.receiver)
    }
}

fn strip_nl(line: &[u8]) -> &[u8] {
    line.strip_suffix(b"\n").unwrap_or(line)
}

/// `true` if the pipe does not exist yet (or all instances are in use for a moment).
fn is_retryable(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused | io::ErrorKind::WouldBlock
    )
}

/// Sends requests to the recorder.
pub struct ClientSender(PipeHalf);

impl ClientSender {
    /// Sends one request.
    pub fn send(&mut self, request: &Request) -> Result<(), IpcError> {
        let line = codec::encode(request)?;
        self.0.write_all(&line)?;
        Ok(())
    }

    #[cfg(test)]
    fn send_raw(&mut self, bytes: &[u8]) -> Result<(), IpcError> {
        self.0.write_all(bytes)?;
        Ok(())
    }
}

/// Receives events from the recorder.
pub struct ClientReceiver(LineReader<PipeHalf>);

impl ClientReceiver {
    /// Waits for the next event. `Ok(None)`: the recorder closed the connection.
    ///
    /// A bad or too long line gives an error for that line only. Call `recv` again for the next line.
    pub fn recv(&mut self) -> Result<Option<Event>, IpcError> {
        match self.0.read_line()? {
            Some(line) => codec::decode(&line).map(Some),
            None => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicU32;

    use fn8_types::ipc::Status;

    use super::*;

    const WATCHDOG: Duration = Duration::from_secs(10);
    const CONNECT: Duration = Duration::from_secs(5);

    /// A unique pipe name per test and per process.
    fn test_name() -> String {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        format!(
            "{}-test-{}-{}",
            pipe_name(),
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        )
    }

    /// Runs `body` on a thread and fails the test if it does not finish within [`WATCHDOG`].
    fn with_watchdog(body: impl FnOnce() + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        let handle = thread::spawn(move || {
            body();
            let _ = tx.send(());
        });
        match rx.recv_timeout(WATCHDOG) {
            Ok(()) => handle.join().unwrap(),
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                std::panic::resume_unwind(handle.join().unwrap_err())
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                panic!("deadlock: test did not end in {WATCHDOG:?}")
            }
        }
    }

    fn status() -> Event {
        Event::Status(Status {
            game: Some("cs2.exe".to_owned()),
            clip_seconds: 30,
            limit_bytes: 20_000_000,
            ..Status::default()
        })
    }

    #[test]
    fn request_and_event_round_trip() {
        with_watchdog(|| {
            let name = test_name();
            let server = Server::bind_to(&name).unwrap();
            let (mut tx, mut rx) = Client::connect_to(&name, CONNECT).unwrap().split();
            let mut conn = server.accept().unwrap();
            tx.send(&Request::SetBuffer { on: true }).unwrap();
            assert_eq!(conn.recv().unwrap(), Some(Request::SetBuffer { on: true }));
            conn.sender().send(&status()).unwrap();
            assert_eq!(rx.recv().unwrap(), Some(status()));
        });
    }

    #[test]
    fn split_client_waits_for_events_while_sending() {
        with_watchdog(|| {
            let name = test_name();
            let server = Server::bind_to(&name).unwrap();
            let (mut tx, mut rx) = Client::connect_to(&name, CONNECT).unwrap().split();
            let mut conn = server.accept().unwrap();
            // The UI thread waits for events before any event exists.
            let waiter = thread::spawn(move || {
                let mut got = Vec::new();
                for _ in 0..3 {
                    got.push(rx.recv().unwrap().unwrap());
                }
                got
            });
            thread::sleep(Duration::from_millis(50));
            // While that read is pending, another thread sends requests.
            for _ in 0..3 {
                tx.send(&Request::GetStatus).unwrap();
            }
            let sender = conn.sender();
            for _ in 0..3 {
                assert_eq!(conn.recv().unwrap(), Some(Request::GetStatus));
                sender.send(&Event::HotkeyPressed).unwrap();
            }
            assert_eq!(waiter.join().unwrap(), vec![Event::HotkeyPressed; 3]);
        });
    }

    #[test]
    fn bad_json_line_fails_alone() {
        with_watchdog(|| {
            let name = test_name();
            let server = Server::bind_to(&name).unwrap();
            let (mut tx, _rx) = Client::connect_to(&name, CONNECT).unwrap().split();
            let mut conn = server.accept().unwrap();
            tx.send_raw(b"{not json\n").unwrap();
            tx.send_raw(b"{\"type\":\"no_such_request\"}\n").unwrap();
            tx.send(&Request::SaveNow).unwrap();
            assert!(matches!(conn.recv(), Err(IpcError::InvalidMessage(_))));
            assert!(matches!(conn.recv(), Err(IpcError::InvalidMessage(_))));
            assert_eq!(conn.recv().unwrap(), Some(Request::SaveNow));
        });
    }

    #[test]
    fn line_over_64_kib_is_rejected() {
        with_watchdog(|| {
            let name = test_name();
            let server = Server::bind_to(&name).unwrap();
            let (mut tx, _rx) = Client::connect_to(&name, CONNECT).unwrap().split();
            let mut conn = server.accept().unwrap();
            let writer = thread::spawn(move || {
                let mut huge = vec![b' '; 4 * 1024 * 1024];
                huge.push(b'\n');
                tx.send_raw(&huge).unwrap();
                tx.send(&Request::ReloadConfig).unwrap();
                tx
            });
            assert!(matches!(
                conn.recv(),
                Err(IpcError::LineTooLong {
                    max: MAX_LINE_BYTES
                })
            ));
            assert_eq!(conn.recv().unwrap(), Some(Request::ReloadConfig));
            let _tx = writer.join().unwrap();
            // The sender also refuses to send a line over the limit.
            let message = "x".repeat(MAX_LINE_BYTES);
            assert!(matches!(
                conn.sender().send(&Event::Error { message }),
                Err(IpcError::LineTooLong { .. })
            ));
        });
    }

    #[test]
    fn disconnect_gives_none_and_new_client_connects() {
        with_watchdog(|| {
            let name = test_name();
            let server = Server::bind_to(&name).unwrap();
            let client = Client::connect_to(&name, CONNECT).unwrap();
            let mut conn = server.accept().unwrap();
            drop(client);
            assert_eq!(conn.recv().unwrap(), None);
            assert_eq!(conn.recv().unwrap(), None);

            let (mut tx, mut rx) = Client::connect_to(&name, CONNECT).unwrap().split();
            let mut conn = server.accept().unwrap();
            let test = Request::TestHotkey {
                long: true,
                bookmark: false,
            };
            tx.send(&test).unwrap();
            assert_eq!(conn.recv().unwrap(), Some(test));
            conn.sender().send(&Event::HotkeyPressed).unwrap();
            assert_eq!(rx.recv().unwrap(), Some(Event::HotkeyPressed));
        });
    }

    #[test]
    fn second_client_gets_busy_within_one_second() {
        with_watchdog(|| {
            let name = test_name();
            let server = Server::bind_to(&name).unwrap();
            let _first = Client::connect_to(&name, CONNECT).unwrap();
            let _conn = server.accept().unwrap();
            let start = Instant::now();
            let second = Client::connect_to(&name, Duration::from_secs(5));
            let elapsed = start.elapsed();
            assert!(
                matches!(second, Err(IpcError::Busy)),
                "got {:?}",
                second.err()
            );
            assert!(
                elapsed < Duration::from_secs(1),
                "busy error took {elapsed:?}"
            );
        });
    }

    #[test]
    fn connect_without_server_times_out() {
        with_watchdog(|| {
            let start = Instant::now();
            let result = Client::connect_to(&test_name(), Duration::from_millis(200));
            assert!(matches!(result, Err(IpcError::Timeout(_))));
            assert!(start.elapsed() < Duration::from_secs(2));
        });
    }

    #[test]
    fn second_server_with_same_name_fails() {
        let name = test_name();
        let _server = Server::bind_to(&name).unwrap();
        assert!(Server::bind_to(&name).is_err());
    }

    #[test]
    fn pipe_name_contains_user_name() {
        let user = std::env::var("USERNAME")
            .or_else(|_| std::env::var("USER"))
            .unwrap();
        let name = pipe_name();
        assert!(name.starts_with(PIPE_BASE_NAME));
        if user
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            assert!(name.ends_with(&user), "{name} lacks {user}");
        }
        assert_ne!(test_name(), test_name());
    }
}
