# WP-S2: tray icon in the clip test build

Lane: Gemini 4 Neon, thought level high (agy). Wave 2. Depends on: WP-C1, WP-S1, WP-D1 (merged).

## Goal

The owner said: "when its running i would actually want to see it in the system tray". Add the tray icon of `fn8-shell` to the running `fn8.exe`, so the owner sees the buffer state at a glance and can control fn8 without the PowerShell window. This is the first part of WP-REC. The console window stays for this test build, because the owner pastes its output back.

The owner's taste (PLAN section 3.1): the tray icon shows the buffer state at all times, never fails without a signal, and a tray click never stops the recording by accident (WP-D1 spec: a click opens the menu).

## Your files

- `crates/fn8/src/app.rs`, `crates/fn8/src/main.rs`, a new `crates/fn8/src/tray.rs`
- `crates/fn8/Cargo.toml` (dependencies as `workspace = true` only)
- In `crates/fn8/src/cli.rs`: only one new flag, `--no-tray`, and its usage line. WP-A3 edits `cli.rs`, `settings.rs` and `save.rs` at the same time: keep your change in `cli.rs` to those lines, and do not edit `settings.rs` or `save.rs`. The integrator merges both.
- `docs/clip-test.md`: a short "Tray icon" part.

## Read first

1. `docs/PLAN.md` sections 3.1, 3.5 and 5.10.
2. `crates/fn8-shell/src/tray.rs` (`Tray::new`, `set_state`, `flash`, `TrayCommand`; it needs a Win32 message loop on the thread that made it).
3. `design/spec.md` (tray menu and states) and `assets/tray/{off,buffering,saving,error}.ico`.
4. `crates/fn8/src/app.rs` (the main loop, the hotkey channel, the save thread, Ctrl+C).

## Deliver

1. The tray icon appears when `fn8.exe` starts, with these states:
   - Off: while fn8 waits for the game, and while the buffer is off.
   - Buffering: while the buffer runs.
   - Saving: `flash()` on each successful save.
   - Error: when a save fails or the video stops. The tooltip names the error.
2. Tooltip, for example: `fn8: buffering Overwatch | 30 s, 20 MB | game audio + Discord voice + microphone`. Keep it within the Windows tooltip length limit.
3. Menu (WP-S1 items): the status line, "Save clip (F8)" (the same save as the F8 key), "Buffer on" (check item: stops and starts the recorder; the ring is cleared when it stops), "Open library" (opens the clip folder in Explorer for now, because the UI is not wired yet), "Settings" (opens `%APPDATA%\fn8\config.toml` with the default editor; create the file with the defaults if it does not exist, through `toml` serialization of `Config::default()`), "Quit" (the same clean stop as Ctrl+C).
4. A Win32 message loop on the main thread that also serves the existing channels (hotkey, Ctrl+C, save results, status timer). No busy waiting: use `MsgWaitForMultipleObjects` or a message-only window that other threads post to.
5. `--no-tray`: no tray icon (for tests and agents).

## Rules

- COMMON.md applies. A tray icon, Explorer and the editor are visible: **never run fn8 without `--no-tray` yourself**, and never trigger "Open library" or "Settings". Test the tray logic through pure functions: the state machine (events in, state and tooltip out), the tooltip text and its length cut, the menu-command handling with a fake recorder.
- Every run of yours uses `--no-tray --mic off --no-sound --no-clipboard` with `--out-dir` and `--library-db` in `scratch/`.

## Acceptance (fail when a limit is exceeded)

1. State machine tests: start (off), game found (buffering), save ok (flash, then buffering), save error (error), video stopped (error), buffer toggled off and on, quit.
2. Tooltip tests: the text for each state, cut to the limit with "…" and never split inside a UTF-16 surrogate pair.
3. A synthetic run with `--no-tray --synthetic --seconds 10 --save-after 12 --run-for 14` still saves a clip that passes `scripts/check_clip_playback.py`, and the main loop CPU stays near 0 while idle (report the process CPU time for the run).
4. `cargo clippy -p fn8 --all-targets -- -D warnings` and `cargo test -p fn8` pass.
5. Report what the owner must check by eye: the icon in the tray, each state, the menu items, the flash on F8, and Quit.
