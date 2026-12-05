# WP-N1: spike, a native fn8 app with CPUI

Lane: Opus 5.5, thinking high (omp). Wave 3. Depends on: nothing. Decision package: the result decides whether fn8 moves its app from Tauri + WebView2 to CPUI.

## Goal

The owner said (2026-12-05): "there's a github repo cpui we could use". The repo is https://github.com/DEEIX-AI/cpui (crate `cpui` 0.1.3, Apache-2.0, Rust 1.89+): "Native desktop apps in Rust, rendered on the CPU", no browser runtime, "an 800×600 window uses only 27 MB of memory", immediate mode, 40+ widgets (tables, virtual lists, tooltips, `Kbd`, toggle groups, sliders, dialogs, toasts, canvas), AccessKit, a theme with `with_radius(0.0)` for square corners and 5 gray scales, and a `Context` that can be driven without a window "in tests, for screenshots".

Why it matters for fn8:

- The FPS cost is fn8's main goal (target 2 to 3%, the ShadowPlay level). The current app (`fn8-ui.exe`, Tauri 2 + WebView2) measured on the owner's PC with the library open: **8 processes, 339 MB private memory, 475 MB working set**, and WebView2 composites on the GPU that the game uses. A CPU-rendered native window could cut that a lot.
- Risks the integrator sees: CPUI is new (the repo was created on 2026-11-28, version 0.1.x, 45 open issues); it has no video player, so the editor needs its own player (FFmpeg decode, which fn8 already has, and WASAPI audio output); a move rewrites the library, editor, settings and first run that exist in Svelte; the design checks run in a browser today.

Answer with measurements whether CPUI can carry fn8's app, and what a move costs.

The look is design v2, approved by the owner: "a sleek black and white, modern terminal like vibes (clean sharp edges -> no rounded edges)", "Make it more minimalist ... explanation can be solved with little symbols or helps symbols". Black, white and grays only, square corners, monospace type, labels of 1 to 3 words, explanations in a `?` tooltip. The spec is `design/v2/spec.md`; the mockups and screenshots are in `design/v2/screens/` and `design/v2/screenshots/`.

## Your files

- `crates/fn8-native/**` (new crate, a prototype binary `fn8-native`; `cpui` is in the workspace dependencies: `cpui.workspace = true`)
- `docs/research/cpui-spike.md` (new)

Read-only: everything else. Use the existing crates (`fn8-library`, `fn8-shell`, `fn8-types`, `fn8-media`, `fn8-ipc`) as libraries.

## Deliver

1. **Theme:** a design v2 theme in CPUI: dark and light, radius 0 everywhere, grays only (the `accent` is white in dark and black in light), Cascadia Mono (ships with Windows 11) or another OFL monospace font, motion 0. List each design v2 token and its CPUI mapping, and what CPUI cannot express.
2. **Library screen** (the mockup `design/v2/screens/library.html`) with the owner's real clip library read-only (`fn8-library`, the real database and clip folder from the config; never write, rename or delete): the game list, the clip grid with thumbnails (decode one frame per clip with FFmpeg, cached in memory), title, game and time, the size badge (check or cross, `18.4/20 MB`), and `Copy` (do not run it in tests: no clipboard writes), a `?` tooltip, the top bar with the recorder state over the pipe (`fn8-ipc`, read-only `GetStatus`).
3. **Player:** open one clip and play it in the window: FFmpeg decode (GPU decode if easy, else CPU) to RGBA frames drawn by CPUI at the clip frame rate, with play, pause, seek on a timeline, and a waveform of the audio drawn on a canvas. Audio output through WASAPI only when `FN8_ALLOW_AUDIO_RENDER=1`; otherwise the player is muted and says so in your report.
4. **Measurements** against the current Tauri app, same PC, release builds:
   - memory (private and working set, all processes) with the library open and idle, and while the player plays a 30 s 1600x900 60 fps clip;
   - CPU time per second while idle and while playing; dropped frames while playing;
   - GPU use: does the CPUI window add GPU work (it should not)?
   - start time to the first frame, exe size.
   For the Tauri side, use the numbers above for the idle library, and measure the player in `fn8-ui.exe` only if you can do it without a visible window; otherwise say so.
5. **Gaps:** for each feature the real app needs, say if CPUI has it, if fn8 must build it, or if it is blocked: drag a clip out to Discord (OLE drag source), file-drop, tray (fn8.exe has its own), multi-select grid, virtual scrolling of 500 clips, text input in a search box, keyboard shortcuts, tooltips on focus, screen reader names, window icon, square window corners (`DWMWCP_DONOTROUND`), DPI scaling, the editor timeline with thumbnails and 3 waveform lanes, the crop frame and text overlay of design v2.1.
6. `docs/research/cpui-spike.md`: the measurements table, the gaps table, the risks (maturity, API churn, open issues that matter, license), and one recommendation: move now, move later, or stay on Tauri, with the counted work of a move (screens, crates, checks to rebuild).

## Rules

COMMON.md applies: **no visible window**. Render screenshots offscreen through a driven `cpui::Context` (see the CPUI theming guide section 5.5) or a hidden window. Never open a microphone, no sound unless `FN8_ALLOW_AUDIO_RENDER=1`, no clipboard writes, never write to the owner's library or config. Commit only your files on your branch.

## Acceptance (fail when a limit is exceeded)

1. `cargo clippy -p fn8-native --all-targets -- -D warnings` and `cargo test -p fn8-native` pass. Tests render the library and the player offscreen and check: every rendered pixel of UI chrome is gray (R = G = B; thumbnails and video excluded), no rounded corner (sample the corners of each control), no console error.
2. Offscreen screenshots in `scratch/n1/` of the library (dark and light) and the player with a frame and a waveform. Show them in your final report as Markdown images with absolute paths, next to the matching design v2 mockup screenshot.
3. The measurements table is filled with measured numbers, or each empty cell says why.
