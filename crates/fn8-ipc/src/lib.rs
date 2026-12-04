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
//! # Rules
//!
//! - One JSON object per line, UTF-8. Maximum line 64 KiB. A bad line gives an error
//!   for that line only; the connection stays open.
//! - Only the current Windows user can open the pipe.
