# WP-U1: UI app skeleton (Tauri + Svelte)

Lane: Gemini 4 Neon, thought level high (agy). Wave 1. Depends on: nothing. WP-D1 designs the look at the same time.

## Goal

Build the working structure of `fn8-ui.exe`: a Tauri 2 window that starts on request and exits when closed, with the 5 screens, data flow and video playback, but without visual design. WP-U2 applies the WP-D1 design to it in wave 2. The UI process must cost nothing during play, so it never keeps a tray icon or a hidden window.

## Your files

- `crates/fn8-ui/**` (Tauri Rust side, `tauri.conf.json`, capabilities, icons)
- `ui/**` (Svelte 5 + Vite + TypeScript, package manager Bun)

## Read first

1. `docs/PLAN.md` sections 3.3, 3.4, 4.4 and 5.8 to 5.9.
2. `docs/research/ui-ux.md` questions 1, 4 and 5.
3. `fn8_types::{clip, config, ipc, budget}`: the data the UI shows.

## Deliver

1. Tauri 2.13 app in `crates/fn8-ui` (package name `fn8-ui`, window title "fn8"), frontend in `ui/`. Make the app icons with `bun tauri icon` from `assets/icon.svg`.
2. A Rust `Backend` trait with the operations the screens need: status, clip list, favorite, title, rename, delete (through a recycler), copy to clipboard, start drag, open folder, read config, write config (with `toml_edit`, keep comments and unknown keys), predicted export size (from `fn8_types::budget`). Implement `MockBackend` with sample clips. The real backend (IPC, library, clipboard) comes in wave 2, because those crates are in progress now.
3. Tauri commands that call the `Backend`. TypeScript types in `ui/src/lib/types.ts` that match the `fn8-types` JSON. A contract test: Rust writes sample values to JSON fixtures in `ui/src/lib/fixtures/`, and a TypeScript test parses them with the types.
4. Screens: library (grid, filter, size badge text, card actions), clip (`<video>` player through the Tauri asset protocol, scope limited to the clip folder; start and end handles; target buttons Original, Fit 20 MB, Fit 50 MB, Custom; predicted size), settings (all fields of `Config`), first run (3 steps). Use semantic HTML and plain class names. No visual design work.
5. `tauri-plugin-drag` for drag-out of a clip card. Single instance inside the UI only.
6. A browser dev mode with the mock backend (`bun run dev:mock`), so the screens open in a normal browser without Tauri.

**Desktop rules for this WP:** do not start the Tauri window (it is visible). Check the screens in dev mock mode in a headless browser only.

## Acceptance

1. `bun install`, `bun run check` (svelte-check and tsc), `bun run build` and `bun test` pass.
2. `cargo clippy -p fn8-ui --all-targets -- -D warnings` and `cargo test -p fn8-ui` pass (mock backend tests, config write keeps comments, fixture contract).
3. Headless browser screenshots of the 4 window screens in mock mode, saved in `scratch/u1/`, with no console errors. A script fails on a console error.
