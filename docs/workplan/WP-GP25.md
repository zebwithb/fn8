# WP-GP25: the cutover: the GPUI window is the fn8 app

Lane: Opus 5.5, thinking high (omp). Depends on: master with the 10 screen packages, the kit round and the public app 0.1.536 merged. It runs beside the second rounds of the screens and merges after them.

## Goal

The owner ordered the move of the fn8 window from the web page (Tauri, Svelte, folder `ui/`) to GPUI: "need to swarm a refactor to get rid of html to zed's rust ui framework which is fully in rust". On 2026-12-20 the owner chose the scope of the next public release: "The new GPUI window replaces the old window". All screens are built in `crates/fn8-app`. Until now that crate builds `fn8-app.exe` beside the installed app. You make it the installed app, and you remove the web page.

After your package:

1. `fn8-ui.exe` is the GPUI app. The name of the file stays, because the recorder (`fn8.exe`: the tray, `Event::ShowWindow`, `tray::APP_EXE`), the updater (`REQUIRED_FILES`), the shortcuts and the installed packages of each user know it under that name.
2. The crate `fn8-ui` is the backend only: a library with no window. Tauri, the feature `webview`, the Tauri commands, the Tauri build script, its config and its icons are gone from the workspace.
3. The folder `ui/` is gone, with the Bun checks.
4. A package built by the publish script holds the GPUI app, and the updater of the public version 0.1.536 installs it.

## Your files

Everything that the cutover needs: `Cargo.toml` (the workspace) and `Cargo.lock`, `crates/fn8-app/Cargo.toml`, `crates/fn8-app/src/main.rs`, `crates/fn8-app/build.rs`, a new file `crates/fn8-app/src/shell/smoke.rs` with at most 10 lines of hook in `shell/mod.rs`, the crate `crates/fn8-ui/` (remove the web view; keep each backend rule), `crates/fn8-update/` and `crates/fn8/` only where a text or a test names the web view, `scripts/`, `.github/workflows/ci.yml`, the folder `ui/` (delete), `README.md`, `docs/` (the plan, the license notes), and the third-party license files of the package.

Not your files: the screens, the kit, the model and the state of `crates/fn8-app/src/` (5 other agents change them now, each in its own files), `crates/fn8-view/`, `crates/fn8-player/`. A need there is a contract change request. `design/` stays: it is the truth for the look.

## What to build

1. An inventory first, as a table in your report: each thing that the Tauri app does at its start, while it runs and at its end (`crates/fn8-ui/src/lib.rs`, `main.rs`, `commands.rs`, the Tauri config, the capabilities), and for each: where the GPUI app does it (`crates/fn8-app/src/main.rs`, `shell/`), or that it is missing. At least: the flags (`--screen`, `--updated`, a hidden start), the single instance and the bring-to-front of a second start, `Event::ShowWindow` from the recorder, the log file and its rotation, the window icon and the taskbar name, the size and the place of the window and how they are stored, the least size, a close of the window (does the app end or hide), the update notice, the first run, a start with no recorder running, a start while the recorder runs an older version, a panic (what does the user see, what goes to the log), the DPI and a second monitor. Build what is missing in `main.rs`, `build.rs` or as a contract change request where it belongs to the shell of another agent.
2. The binary. `crates/fn8-app` builds the binary `fn8-ui` (the file `fn8-ui.exe`), with the icon, the version info and the manifest (DPI awareness, the common controls, the long paths) that the Tauri binary has. The crate `fn8-ui` loses its binary, the feature `webview`, `tauri`, `tauri-build`, `commands.rs`, each `#[tauri::command]`, each Tauri type, and the test `window_icon` moves to the crate that now builds the icon. Each backend rule and each backend test stays. `cargo tree` shows no `tauri`, no `wry`, no `webview2` crate.
3. The contract tests. `crates/fn8-ui/tests/contract.rs` writes JSON fixtures into `ui/src/lib/fixtures/` for the Bun tests. The Bun tests go. Keep each check of the Rust side that still guards a stored format (the config file, the library database, the edits, the IPC with the recorder, the update manifest): move its fixtures into the crate. Delete only what checked the page. Say for each fixture file what you did and why.
4. The scripts: `scripts/publish.ps1`, `scripts/make-test-build.ps1`, `scripts/dev-setup.ps1`, `scripts/release.ps1`, `scripts/perf-ab.ps1` and each other script that builds or names the web app, Bun, Vite or WebView2. A package has the same file names as before for the 3 programs, with no file that only the web view needed. `scratch/` scripts are not in the repository: name each one that the integrator must change, with the line.
5. The CI (`.github/workflows/ci.yml`): no Bun, no `ui/` step, no `--no-default-features` pair for `fn8-ui`; `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` stay and pass. The CI runner has no GPU that the app may use: prove that no test of the workspace that runs by default opens a window or a Direct3D device (the tests that do are `#[ignore]`).
6. A smoke run for the release check: `fn8-ui.exe --smoke`. It builds the real app with the real backend, opens its window HIDDEN (never shown, never activated, no taskbar button, no focus change, no sound, no tray change), reads the Library and Settings as a normal start does, draws at least 10 frames of each of the 3 screens (Library, the editor on the newest clip if there is one, Settings), writes 1 line for each screen to the log (the count of clips, the frames, the CPU time, the private memory, each error), and ends by itself with exit code 0, or with a code above 0 and the reason in the log. It starts no recorder, changes no setting, writes no clip file, opens no microphone and no sound output, and claims no single instance (a running app of the user stays as it is). It must end within 30 s. The integrator runs it on the owner's PC before the release: it is the only run of the real app with real data before the owner uses it, so make its log line say clearly what worked. Put its code in `shell/smoke.rs`.
7. The numbers of the cutover, from the smoke run with `--stats` on this PC in a hidden window (1 run under 30 s, the driver log check after it): the count of processes of the app, the private memory idle, the frames of an idle screen in 10 s. The Tauri app has 8 processes and 339 MB (`docs/research/cpui-spike.md` section 3).
8. The docs: `README.md` (what fn8 is built with, how to build it), `docs/PLAN.md` and `docs/workplan/GPUI.md` (the cutover is done), the license notes of the package (Tauri and its crates go; GPUI and its crates come: generate the list the way the repository does it today). Write no CHANGELOG section: the integrator writes the release notes.
9. The old updater. The public version 0.1.536 has an updater that installs the next package. Read `crates/fn8-update` and prove from the code, with a test where one is possible, that a 0.1.536 install takes a package with the new file set: a file of the old set that the new set does not have is removed, a new file is added, and `fn8-ui.exe` is replaced while no app runs. Name each file of the old package that the new one drops.

## Rules

1. You start nothing that the owner can see or hear. Never start the real `fn8-ui.exe` or `fn8.exe` visibly. The smoke run is the only start of the app, hidden, at most 3 times, each under 30 s, with the driver log check after each.
2. The repository is public: no personal data in a file, a commit or a fixture. A fixture path uses the sample name `Sam`.
3. Delete with `git rm`. Put nothing into the Recycle Bin.
4. The disk has little room. 1 release build at the end for the package and the smoke run; before it, work with debug builds.
5. Commit as you go, 1 commit for each step above, so that a review can read them one by one and the integrator can merge a part.

## Acceptance

1. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass, with the counts of each test program in your report.
2. `scripts/publish.ps1` (through `scripts/low.cmd`, into a staging folder inside your worktree, never into the update folder of the user) builds a package; your report lists its files with their sizes, next to the files of the 0.1.536 package.
3. `fn8-ui.exe --smoke` of that package ends with exit code 0 on this PC, and your report shows its log lines and the numbers of step 7.
4. No file of the repository names Tauri, Svelte, Bun, Vite or WebView2 as a part of fn8, except the CHANGELOG, the research notes of the past and the workplan files of the move.
5. The inventory table of step 1 has no row "missing" that is not a contract change request with its reason.
