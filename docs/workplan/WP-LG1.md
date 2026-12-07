# WP-LG1: log export engine (app log, F8 press log, one zip with a summary)

Lane: Opus 5.5, thinking medium (omp). Depends on: nothing. WP-D14 designs the screens at the same time. WP-U10 builds them after the owner's yes.

## Goal

The owner asked (2026-12-07): "another thing is a log export in case clipping doesn't work despite the buffering being on."

Facts found by the integrator:

1. The recorder `fn8.exe` writes `%LOCALAPPDATA%\fn8\logs\fn8.log` and keeps 5 files (`crates/fn8/src/out.rs`, `KEEP_LOGS`).
2. The app `fn8-ui.exe` saves no log: `crates/fn8-ui/src/main.rs` calls `tracing_subscriber::fmt::init()`, which writes to stderr, and the release build has no console. Errors of the export queue, the updater UI and the subtitles are lost.
3. An F8 press is not logged unless it saves a clip (`crates/fn8/src/app.rs`, `MainEvent::SaveKey`). When the game never gives the key to fn8 (for example a game that runs as admin), the log shows nothing.
4. The logs hold the Windows user name in paths, and app names (Discord, browsers, Spotify).

## The owner's choices (form, 2026-12-07, binding)

1. Where: Settings > App, row `Logs` with `Export`. The owner also asked "where is the log file location": the row also shows the log folder and opens it. No tray item, no button in the error message.
2. Content of the zip: the recorder, app and updater logs; the settings file; PC facts (Windows version, GPU and driver version, monitors with size and refresh rate, fn8 version); the live state at the export (buffer state, game, ring length, the last F8 press); a short readable summary on top, for example "Last F8: 21:30, buffer on, no clip saved".
3. Privacy: replace the Windows user name and the PC name with `<user>` and `<pc>` in every file of the zip. Keep game and app names.
4. Output: the zip goes to the Downloads folder AND onto the clipboard as a file (Ctrl+V in Discord attaches it). Use the clipboard code of `fn8_shell` that the clips use.
5. Log each F8 press: the key was seen, the buffer state, the result (saved, buffer off, save failed with the reason, no frames).

## What to build

1. **App log:** `fn8-ui.exe` writes `fn8-ui.log` in the same folder with the same rotation as the recorder (reuse `rotate_logs`; move it to a shared place if needed, for example `fn8-types` or a small module, without a second copy). The app keeps logging to stderr when it has a console.
2. **F8 press log:** one line for each press in the recorder, also when the buffer is off or the hotkey test runs. The result line follows when the save ends. Do not log at 60 Hz: one line per press.
3. **Last press in the status:** the recorder gives the app the time and the result of the last press (`fn8_types::ipc::Status`), so the summary and a later screen can show it. Add the field to the `Status` literals in `crates/fn8-ui/src/backend.rs` and `real.rs`, and to the fixtures `status.json` and `events.json`.
4. **Export:** a Tauri command that builds `fn8-logs-<YYYY-MM-DD-HHMMSS>.zip` in the Downloads folder (`FOLDERID_Downloads`, `KF_FLAG_DONT_VERIFY`), puts it on the clipboard, and returns its path and size. Content: `summary.txt` first, then `logs/` (every `fn8*.log` and `fn8-update.log`), `config.toml`, `system.txt`, `status.json`. The summary is plain text in Simplified Technical English: version, buffer state, game, last F8 press and its result, the last save, the last 5 warning or error lines, and known signs (for example "no `Game:` line since the start: no game was detected"; see skill knowledge in `docs/clip-test.md` and `docs/games.md` if useful).
5. **Log folder:** a command that returns the folder path (with `<user>` NOT replaced: it is for the owner's own screen) and a command that opens it in Explorer.
6. **Scrub:** replace the user name (from `%USERNAME%` and the profile path), the PC name (`%COMPUTERNAME%`) and the full profile path in every text file of the zip. Case-insensitive, also in forward-slash paths and in JSON escapes (`C:\\Users\\<name>`).

## Your files

- `crates/fn8/src/**` (press log, status field), `crates/fn8-ui/src/**`, `crates/fn8-ui/tests/**` and its fixtures, `crates/fn8-types/src/ipc.rs` (the new `Status` field, with a serde default so an old recorder still talks to a new app), `crates/fn8-shell/**` only if the clipboard needs a change.
- `ui/src/lib/types.ts` and `ui/src/lib/fixtures/**` only for the new `Status` field and the fixtures, so `bun test` stays green. No screens.
- Root `Cargo.toml` and `Cargo.lock` if you need a crate for the zip (add it to `[workspace.dependencies]`; prefer a small maintained crate, for example `zip` with deflate only).
- `docs/clip-test.md`: one paragraph on the log export, if it fits there.

Read-only: everything else.

## Acceptance (each item is a test that fails when the limit is exceeded)

1. The scrub: a test zip from fixture logs that hold a fake user name in 4 forms (`C:\Users\Sam\`, `C:/Users/Sam/`, `C:\\Users\\Sam\\`, `SAM`) and a fake PC name holds 0 matches of either after the export, and every other byte is unchanged.
2. The zip opens with a standard reader, holds `summary.txt` as the first entry, and holds every log file of the folder.
3. The summary names the last F8 press and its result for each result kind (fixture states).
4. The app log rotates: after 6 starts, 5 files remain.
5. The F8 press: a test of the recorder event loop (the controller, not a live key) logs one line for a press with the buffer on, one for a press with the buffer off.
6. An old app with a new recorder and a new app with an old recorder still parse `Status` (serde default; a fixture test).
7. Run `cargo fmt`, `cargo clippy -p fn8 -p fn8-ui -p fn8-types --all-targets -- -D warnings`, `cargo test` on those crates, and `cd ui && bun run check && bun test`.

## Rules

1. COMMON.md applies. No window, no sound, no clipboard write in a test (COMMON 2.1): test the zip builder and the scrub without the clipboard, and say in your report that the clipboard step is unverified. Never open Explorer in a test.
2. Never start or stop the owner's fn8. Run each build and test through `scripts/low.cmd`.
3. The repository is public: fixtures use the user `Sam` and the PC `SAM-PC`. Never commit a real log.
4. After a fresh checkout run `scripts/dev-setup.ps1` once.
5. Give counts in your report, not time estimates. Put the final command names, arguments and the new `Status` field in your report: WP-U10 is briefed from it.
