# WP-REC: recorder IPC server, config reload, recovery

Lane: Opus 5.5, thinking high (omp). Wave 2. Depends on: WP-C1, WP-P1, WP-S2, WP-G1 (merged).

## Goal

`fn8.exe` already records, detects games, shows the tray and saves clips. The clip library app `fn8-ui.exe` (WP-U2, merged) connects to the recorder over the named pipe, but the recorder does not host the pipe yet, so the app always shows "Not running". This package makes the recorder a complete background program:

1. It hosts the IPC server, so the app shows the live recorder state and can turn the buffer on and off, save, reload the config and test the save key.
2. It applies a changed config without a restart.
3. It recovers from the errors in `docs/PLAN.md` section 5.10, and from an audio device change (known gap: the audio capture does not restart when the default device changes, for example a headset that is plugged in).

The owner's direction that applies: the FPS cost is the main goal (target 2 to 3%, the ShadowPlay level). The recorder is invisible during play: the only signals are the tray icon and the two sounds. Game detection and game-window capture are the default (owner: "if overwatch is on only capture overwatch video").

## Your files

- `crates/fn8/**`
- `crates/fn8-audio/**` (device-change restart only)
- `docs/clip-test.md`

Read-only: everything else, also `crates/fn8-ui`, `crates/fn8-ipc`, `crates/fn8-types`. If one needs a change, write a contract change request.

## Read first

1. `docs/PLAN.md` sections 5.1, 5.9, 5.10.
2. `crates/fn8-types/src/ipc.rs` (`Request`, `Event`, `Status`, `RecorderState`) and the API doc at the top of `crates/fn8-ipc/src/lib.rs`.
3. `crates/fn8-ui/src/real.rs`: how the app calls the recorder (what it expects from each request).
4. `crates/fn8/src/{app,recorder,save,settings,tray,game}.rs`, `crates/fn8-audio/src/capture.rs`.
5. `docs/workplan/wave1-review.md`, the WP-P1 and WP-S2 entries.

## Deliver

1. **IPC server** in `fn8.exe` on its own thread (`fn8_ipc::Server`), one client at a time is enough, a new client replaces a stale one. Answers every `Request`:
   - `GetStatus` gives `Status` with the real state, game, clip length, limit, encoder line and error.
   - `SetBuffer { on }` does what the tray "Buffer on" item does (the same state machine).
   - `SaveNow` saves like F8. `Event::ClipSaved { path, bytes }` follows every save, also F8 saves.
   - `ReloadConfig` reads `config.toml` again and applies it (item 2).
   - `TestHotkey` and `CancelHotkeyTest` as documented in `ipc.rs`.
   - The server pushes `Event::Status` on every state change (Off, Buffering, Saving, Error, game change) and `Event::Error` on errors.
2. **Config reload:** apply the changed values. Clip length, limit, codec or capture changes rebuild the pipeline, but never during a save (wait for the save to end). Audio switches (`microphone`, `discord_voice`, `normalize`, `source`) apply to the next audio start without losing the video ring. The save key changes at once. An invalid file keeps the old config and sends `Event::Error`.
3. **Recovery** (`docs/PLAN.md` section 5.10): GPU device lost, display resolution change, no video packet for 2 s (restart once, then the error state and the error sound), F8 while the buffer is off (error sound, tooltip). Audio: when the default output or input device changes, or a capture stream fails, restart the audio capture within 2 s and keep the video ring.
4. **Single instance:** a second `fn8.exe` (same user) exits at once with a clear line and code 2, and the first keeps running.

## Rules

- COMMON.md applies. Every fn8 run of yours uses `--synthetic` or `--no-tray --mic off --no-sound --no-clipboard` with `--out-dir` and `--library-db` in `scratch/` of your worktree. Never simulate keys, never change the focus, never open a microphone.
- Inject failures through test hooks in your own code (for example a fake capture source that stops, a fake device-change notification). Do not unplug or switch real devices.
- The owner runs `fn8.exe` from the main checkout. Never touch the main checkout's `scratch` folder. Your pipe tests must use a pipe name of their own, so they never connect to the owner's running recorder.

## Acceptance (fail when a limit is exceeded)

1. An integration test runs the recorder with the synthetic source and a test pipe name, connects with `fn8_ipc::Client`, and checks: `GetStatus` within 200 ms; `SetBuffer` off and on changes the state and pushes `Event::Status`; `SaveNow` gives `ClipSaved` with an existing file that passes `scripts/check_clip_playback.py`; `ReloadConfig` with a new clip length changes `Status.clip_seconds` and the next clip length (within 1 s); an invalid config keeps the old values and sends `Event::Error`.
2. Recovery tests with injected failures: no video for 2 s restarts the pipeline once (the next save works); a second failure gives the Error state; a fake audio device change restarts the audio within 2 s and the next clip has audio from after the change.
3. Single instance test: the second process exits with code 2 within 1 s.
4. Idle cost: the IPC thread adds no measurable CPU while no client is connected (report CPU time over 30 s, limit 0.05 s more than without the server).
5. `cargo clippy -p fn8 -p fn8-audio --all-targets -- -D warnings` and `cargo test -p fn8 -p fn8-audio` pass.
6. Report the owner tests: open the library app while `fn8.exe` runs and see the live state; turn the buffer off and on in the app; change the clip length in Settings and see it apply.
