# WP-U2: build the UI from design v2, with the real backend

Lane: Opus 5.5, thinking high (omp). Wave 2. Depends on: WP-D3 (design v2, approved), WP-U1 (skeleton), WP-L1 (library), WP-P1 (IPC), WP-S1 (shell). All merged.

## Goal

Make `fn8-ui.exe` look and behave like the approved design in `design/v2/`, and connect it to the real data: the clip library, the config file, the clipboard, the Recycle Bin and the recorder status.

The owner's words for the look:

- "a sleek black and white, modern terminal like vibes (clean sharp edges -> no rounded edges) to have a clipping library like medal, editor etc."
- "Make it more minimalist (for the wp-d3) it's way too verboses, and also explanation can be solved with little symbols or helps symbols or whatever :) -> need to make it much more concise"
- On the finished design: "looks good, merge". The owner accepted the size badge `18.4/20 MB` and the editor button `Export` (not `Export and copy`).

What follows:

1. Grayscale only, no hue in any UI color. Game thumbnails and video are content, not UI.
2. `border-radius: 0` on every element, also the window: Windows 11 rounds window corners unless you set `DWMWA_WINDOW_CORNER_PREFERENCE` to `DWMWCP_DONOTROUND`.
3. Few words: a label has 1 to 3 words. An explanation is the tooltip of a `?` glyph. A state is a symbol (check, cross, triangle, square marks), never a color.
4. The owner rejected the first design (dark with a blue accent and rounded cards). Do not bring back any part of it.

## Your files

- `ui/**`
- `crates/fn8-ui/**`

Read-only: `design/**`, every other crate. If a shared crate needs a change (for example a sort order in a library query), write a contract change request in your report, and do the work in your own files until then (for example, sort in the UI).

## Read first

1. `design/v2/spec.md` (the whole file: layout, components, every UI text and tooltip in section 10), then `design/spec.md` for the behavior that v2 keeps.
2. `design/v2/screens/index.html` and `design/v2/screenshots/*.png`: the target for each screen and state, dark and light.
3. `design/v2/tokens.css`, `design/v2/components.css`, `design/v2/check.py`.
4. `docs/workplan/WP-U1.md` and the current code in `ui/src` and `crates/fn8-ui/src`.
5. The API docs at the top of `crates/fn8-ipc/src/lib.rs`, `crates/fn8-library/src/lib.rs` and `crates/fn8-shell/src/lib.rs`.

## Deliver

1. **Look:** port `design/v2/tokens.css` and `components.css` into `ui/` (one source of tokens). Rebuild each screen and state of the mockups as Svelte components: library (game list, search, sort, favorites, multi-select, empty state, storage, errors), editor (player, timeline with thumbnails, handles, targets, predicted size, Export, Save copy), settings (one section at a time, every `Config` field, help glyphs), first run (3 steps, encoder error), info bars, snackbars, menus, keyboard map. Dark and light theme from `ui.theme` (`System` follows Windows).
2. **Keyboard:** every shortcut in `design/v2/spec.md` works, and every control is reachable by keyboard with a visible square focus ring.
3. **Window:** set `DWMWCP_DONOTROUND` on the `fn8-ui.exe` window when it is made (Rust side, with a `SAFETY` comment on any `unsafe`).
4. **Real backend:** a `RealBackend` next to `MockBackend`, used by the release app:
   - clips, favorites, titles, rename, storage: `fn8-library` with the library database and clip folder from the config;
   - delete and undo: through the `fn8-library` `Recycler` (Recycle Bin), never a permanent delete;
   - copy: `fn8_shell::copy_file_to_clipboard`; drag-out and open folder as in WP-U1;
   - config: read and write the real config file with `toml_edit` (keep comments and unknown keys);
   - recorder status, buffer on/off, save now, hotkey test: `fn8_ipc::Client`. The recorder does not host the IPC server yet (WP-REC adds it). When the pipe is absent, the UI shows the recorder state "not running" of the design, and the buffer, save and hotkey controls are disabled. Never start `fn8.exe` from a test;
   - predicted export size: `fn8_types::budget`. `export_clip` stays on the `Backend` trait; WP-X1 implements the real export. Until then the real backend returns a typed error that the UI shows as the design's `Export failed` info bar.
5. **Sort:** Newest, Oldest, Largest, Smallest, as in the design.
6. **Fixtures:** keep the Rust to TypeScript contract test working; update the fixtures with `FN8_UPDATE_FIXTURES=1` when a type changes.

## Rules

- COMMON.md applies. Do not start the Tauri window (it is visible). Check the screens in `bun run dev:mock` with a headless browser only.
- No clipboard writes, no Recycle Bin moves and no sounds in your test runs, except the live tests that COMMON.md already allows. Use temporary folders and databases under `scratch/` in your worktree.
- The owner may run `fn8.exe` from the main checkout. Never touch the main checkout's `scratch` folder.

## Acceptance (fail when a limit is exceeded)

1. `bun install`, `bun run check`, `bun run build` and `bun test` pass. `cargo clippy -p fn8-ui --all-targets -- -D warnings` and `cargo test -p fn8-ui` pass.
2. A design-rule script in `ui/scripts/` renders every screen and state of the app in mock mode, dark and light, at 1280 x 800, and fails on any of these: a computed `border-radius` above 0 px; a UI color with R, G and B not equal (content images excluded); a visible non-data text node of more than 6 words (data fields carry `data-content`); a help glyph whose tooltip is visible by default or not reachable by keyboard focus; an icon-only button with no `aria-label`; horizontal overflow; a console error. Show that each rule fails once on a bad input.
3. Side-by-side sheets in `scratch/u2/`: for each mockup in `design/v2/screens/`, the app screen next to the mockup, dark and light. Show the 4 main ones (library, editor, settings, first run) in your final report as Markdown images with absolute paths.
4. `RealBackend` tests with a temporary library database and clip folder: list with game filter, search and each sort; favorite; title; rename; storage; config write keeps comments and unknown keys; recorder absent gives the "not running" status, not an error. Delete is tested with a fake `Recycler`.
5. Report what the owner must check by hand: the real window (square corners, dark and light), one real copy and paste into Discord, and delete with undo.
