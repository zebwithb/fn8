# WP-GP2: the backend of the app with no web view (`fn8-ui` without Tauri)

Lane: Opus 5.5, thinking high (omp). Depends on: nothing. The screen packages of phase 1 depend on you.

## Goal

`docs/workplan/GPUI.md` has the owner's direction and the rules. The GPUI app (`fn8-app`) must do everything that the Tauri app does, through plain Rust calls. Today a part of that lives in the Tauri layer: `crates/fn8-ui/src/commands.rs` has 86 commands, `AppState`, and logic of its own (the update check and download, the game scan, the PC check, the mic level, the log export, the events to the window), and `lib.rs` has the start of the window, the close rule and the events of the tray.

You make `fn8-ui` a backend library that builds and works with no Tauri, and you keep the Tauri app exactly as it is on top of it. This is a refactor: no behavior changes.

## Change

1. A Cargo feature `webview`, in the default features of `fn8-ui`. Without it: no `tauri` and no `tauri-build` in `cargo tree -p fn8-ui --no-default-features -e normal,build`, and the binary `fn8-ui` is not built (`required-features`). With it: the Tauri app as today. `cargo build --release -p fn8-ui --features tauri/custom-protocol` (the command of `scripts/publish.ps1`) still builds the same program.
2. One API with no Tauri type for everything that the commands do: each of the 86 commands is 1 call of it. Move the logic out of `commands.rs`; leave there only the Tauri wrappers (arguments in, 1 call, result out). Keep the names of the commands and their JSON.
3. The events: one plain way to get each `UiEvent` (status, clip saved, highlight saved, recorder error, exports, update progress, the model events, the mic level, the PC check, show window, exit) with no Tauri `Emitter`. The Tauri layer forwards them to the page as today.
4. The app rules that are in `lib.rs` today and that the GPUI app needs too: the start of the recorder when the pipe is absent, the restart of a recorder of another version, the close rule with the export queue, `--updated` and `--screen`, the single instance. Make them callable with no Tauri.
5. The calls that need the window (the drag-out to Discord, the window icon, the focus of the running window): an API that takes a window handle (`HWND`), with no Tauri type.
6. The doc comment of `lib.rs`: say what the library is with and without `webview`, and list the API with no Tauri in 1 section.

Keep the change small: move code, do not rewrite it, and do not reformat lines that you do not move. Other work packages change `crates/fn8-ui` at the same time, and the integrator must merge them.

## Acceptance

1. `cargo check -p fn8-ui --no-default-features --all-targets` passes, and the `cargo tree` of change 1 has no crate whose name starts with `tauri`, `wry`, `tao` or `webview2`. A test or a script in your crate fails on that.
2. `cargo test -p fn8-ui` passes with the same count of tests as before your change, or more. The fixtures of the contract test do not change: `git diff --stat` of `ui/src/lib/fixtures` and of the fixtures of `crates/fn8-ui/tests` is empty.
3. `cargo test -p fn8-ui --no-default-features` passes: each test that needs no Tauri runs without it.
4. A new test with `MockBackend` and no Tauri: the API of change 2 runs 1 export job to its end, and the events of change 3 give the `Exports` events of that job.
5. The checks of `ui/` pass with no change in `ui/`: `bun run check` and `bun test` (in `ui/`, through `scripts/low.cmd`).

## Your files

- `crates/fn8-ui/**`

Read-only: everything else, also `ui/`, `scripts/` and the root `Cargo.toml` (the workspace entry `fn8-ui = { path = "crates/fn8-ui", default-features = false }` exists already, for the new crates).

## Checks

Through `scripts/low.cmd`: `cargo fmt -p fn8-ui --check`, `cargo clippy -p fn8-ui --all-targets -- -D warnings`, the same clippy with `--no-default-features`, and the tests of the acceptance.

## Rules

1. `COMMON.md` and `GPUI.md` apply. You never start `fn8-ui.exe`, open no window, open no microphone and play no sound.
2. Final message: the format of `COMMON.md` section 5, the list of the API with no Tauri (1 line for each group of calls), the count of commands that are now 1 call, the test counts before and after, and each place where a behavior could differ.
