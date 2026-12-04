# WP-UP1: install folder, one shortcut, in-app update

Lane: Opus 5.5, thinking high (omp). Wave 2. Depends on: WP-REC, WP-U2, WP-A5 (merged).

## Goal

The owner asked (2026-12-05): "fix the shortcuts", then "would be nice to have an update system/pipeline from within the app".

Today the integrator builds fn8 into `scratch\fn8-test` in the repo, and 2 shortcuts point there (`fn8.lnk`, `fn8 Library.lnk`, on the Desktop and in the Start menu). Their problems: `fn8` opens a console window on the taskbar and closing it stops fn8; while fn8 already runs, a second start exits at once, so a click seems to do nothing; the icons are blurry 32 px tray icons; every update needs the integrator to stop programs and copy files by hand.

Build a real install folder, one `fn8` shortcut, a recorder without a console window, and an in-app update from a local update channel.

The owner's standing rules that apply:

- "let's worry about official stuff later": no code signing, no store, no MSI. A plain folder install is right.
- No network calls in the product (`docs/workplan/COMMON.md` section 1). So the update channel is a local folder that the integrator's publish script fills on this PC. Online updates are later, with the official work.
- The FPS cost is the main goal: the update check must cost nothing during play (only `fn8-ui.exe` checks, only while its window is open).
- The UI look is design v2: black and white, square corners, few words (labels of 1 to 3 words, explanations in a `?` tooltip), symbols for states. See `design/v2/spec.md`.

## Your files

- `crates/fn8/**` (including a new `build.rs`)
- `crates/fn8-update/**` (new crate: the updater binary `fn8-update.exe`)
- `crates/fn8-ui/**` except `crates/fn8-ui/icons/**`
- `ui/src/**`, `ui/scripts/**`
- `crates/fn8-types/src/ipc.rs`: only to add `Request::Quit` and its wire-name test
- `scripts/publish.ps1` (new), `docs/install.md` (new)

Read-only: everything else. WP-D5 runs at the same time and redraws the app icon in `crates/fn8-ui/icons/**`: use `crates/fn8-ui/icons/icon.ico` by path for both exes (Tauri does it for `fn8-ui.exe`; `embed-resource`, now in the workspace dependencies, for `fn8.exe` and `fn8-update.exe`), but do not edit the icon files.

## Deliver

1. **Install layout:** `%LOCALAPPDATA%\Programs\fn8\app\` holds `fn8.exe`, `fn8-ui.exe`, `fn8-update.exe`, the FFmpeg DLLs and `version.json` (`version`, git `sha`, `built_at`). User data stays where it is (`%APPDATA%\fn8\config.toml`, `%LOCALAPPDATA%\fn8\library.db`, the clip folder).
2. **Publish (integrator side):** `scripts/publish.ps1` builds the release (`bun run build`, `fn8`, `fn8-ui` with `tauri/custom-protocol`, `fn8-update`) and writes a package folder `%LOCALAPPDATA%\fn8\updates\<version>+<sha>\` with the files and `manifest.json`: version, sha, built_at, notes (the subjects of the merge commits since the previous package), and each file with its SHA-256 and size. It never touches the install folder. `-Install` also does the first install (or a direct install when nothing runs).
3. **First install and shortcuts:** `fn8-update.exe --install <package>` copies the package into the install folder and makes one shortcut, `fn8`, on the Desktop and in the Start menu, pointing to the installed `fn8-ui.exe`, with the icon from the exe. It removes only the old shortcuts whose target is inside a `scratch\fn8-test` folder.
4. **Recorder without a console:** the release `fn8.exe` uses `windows_subsystem = "windows"` and writes its log to `%LOCALAPPDATA%\fn8\logs\fn8.log` (`tracing-appender`, keep the last 5 files). `--console` keeps today's console output (the integrator runs fn8 as a service and reads those lines; tests too).
5. **One shortcut starts everything:** `fn8-ui.exe` starts `fn8.exe` from its own folder, hidden, when the recorder pipe is absent (`docs/PLAN.md` section 5.9). Closing the library window leaves the recorder running in the tray. Starting `fn8-ui.exe` again while it runs brings the open window to the front.
6. **In-app update:** while its window is open, `fn8-ui.exe` looks in the updates folder at start and every 10 minutes (local folder only). A newer, complete package (all SHA-256 values match) shows an info bar `Update ready` with `Install` and a `?` with the notes (5 lines or fewer). Settings > App shows `Version <version> · <sha>`.
   - `Install`: `fn8-ui.exe` starts `fn8-update.exe` and exits.
   - `fn8-update.exe` sends `Request::Quit` to the recorder. The recorder finishes a running save, then exits.
   - It waits for both programs to exit (at most 15 s), copies the new files to `app.new`, renames `app` to `app.old` and `app.new` to `app`, and starts `fn8.exe` and `fn8-ui.exe` again. The library opens on Settings > App with a snackbar `Updated · <version>`.
   - When the new recorder does not answer `GetStatus` within 10 s, it rolls back to `app.old` and starts the old version. On success it deletes `app.old`.
   - The updater never ends a process by force.
7. `docs/install.md`: how to publish, install, update and roll back, in short numbered steps (Simplified Technical English).

## Rules

- COMMON.md applies: nothing visible or audible, do not start the Tauri window, never open a microphone.
- Never touch the real install folder, the real updates folder, the real shortcuts or the owner's running `fn8.exe` in tests. Use environment overrides (for example `FN8_INSTALL_ROOT`, `FN8_UPDATES_DIR`, `FN8_SHORTCUT_DIRS`) that point into your worktree's `scratch/`.
- Your recorder tests use a test pipe name, as in `crates/fn8/tests/recorder_ipc.rs`.

## Acceptance (fail when a limit is exceeded)

1. Unit tests: manifest parse; a wrong SHA-256 or a missing file refuses the package; version and build order; the swap with a failure injected after each step leaves a working `app` (old or new, never mixed).
2. `Request::Quit` test: the synthetic recorder with a test pipe finishes a running save, then exits within 2 s of the save end.
3. End-to-end test in a temp root: publish package A, install it, publish package B, run the update. Then `app\version.json` is B, `app.old` is gone, the recorder (synthetic, test pipe) answers `GetStatus`. Second run with a B recorder that never answers: rollback to A within 15 s.
4. Shortcut test in a temp folder: one `fn8.lnk` to the installed `fn8-ui.exe`; an old shortcut into `scratch\fn8-test` is removed; any other shortcut stays.
5. `cargo clippy -p fn8 -p fn8-update -p fn8-ui -p fn8-types --all-targets -- -D warnings`, `cargo test` for those crates, `bun run check`, `bun test`, `bun run design-check` pass.
6. In the final report, show headless screenshots (mock mode, dark) of the `Update ready` info bar and of Settings > App.
7. Report the owner test, done with the integrator: the first install with `scripts/publish.ps1 -Install`, then one update through the app.
