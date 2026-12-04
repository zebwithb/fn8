# WP-P1: IPC transport

Lane: Gemini 4 Hydrogen, thought level high (agy). Wave 1. Depends on: nothing. Platform-neutral.

## Goal

Connect `fn8-ui.exe` and `fn8.exe`, so the UI shows the recorder state and sends commands. The UI process exists only while its window is open, so the transport must handle clients that come and go.

## Your files

- `crates/fn8-ipc/**`

## Read first

1. `docs/PLAN.md` section 5.9.
2. The API and rules in `crates/fn8-ipc/src/lib.rs` and the messages in `fn8_types::ipc`.

## Deliver

The API in `crates/fn8-ipc/src/lib.rs`, with the `interprocess` crate (local sockets: a named pipe on Windows, a Unix socket elsewhere). Blocking I/O on threads is fine. Do not add an async runtime.

## Acceptance (tests that fail when a limit is exceeded)

1. Request and event round trip between a server thread and a client in one test process.
2. Split client: one thread waits for events while another sends requests. No deadlock (a watchdog timeout fails the test).
3. A bad JSON line gives an error for that line, and the next good line still arrives.
4. A line longer than 64 KiB is rejected without a crash or unbounded memory use.
5. Client disconnect: `recv` returns `None`. A new client can connect afterwards.
6. A second client while one is connected gets a clear error within 1 s.
7. The pipe name contains the user name. Tests use a unique test name, so parallel test runs do not collide.
