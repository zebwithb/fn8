# WP-U8: build the buffer that follows the games (Auto, Desktop, Follow games)

Lane: Opus 5.5, thinking high (omp). Depends on: WP-D12 (design, merged with the owner's yes), WP-G3 (engine; launch after its merge).

## Goal

The owner said (2026-12-06): "upon game detection it would be nice if the buffer turns on or off automatically (this being an option in the settings too, by default should be on)". Then: "the switch always follows game, manual on/off allow for desktop -> could be another option to turn on/off to allow for desktop capture. should switch seamlessly between games and desktop though."

WP-G3 built the engine (`capture.auto_buffer`, `capture.desktop`, the `Status` field for "watching for a game"). WP-D12 designed the screens. You build them.

The look (the owner's words, binding): "a sleek black and white, modern terminal like vibes (clean sharp edges -> no rounded edges)" and "Make it more minimalist ... explanation can be solved with little symbols or helps symbols".

## The spec (binding)

`design/v2/spec.md` section 17 and its mockups (`buffer-*.html`, `settings-capture*.html`, `settings-games-auto-off.html`, `components-buffer.html`) with their screenshots.

## The owner's answers (2026-12-06, form, binding)

1. The 5 new words of section 17.1: yes (`Auto`, the `Desktop` tag, `Follow games`, `Desktop`, the 4-corner symbol).
2. The top bar `Buffer` switch has 2 cells: the first reads `Auto` (waiting for a game) or `Off`, the second is `On`.
3. Tray: `Auto` gets its own icon, the 4 corners (square, monochrome, the family of the tray icons of today). It ships: add it to the tray icon set of the recorder and to its state machine.
4. The 2 rows (`Follow games` = `capture.auto_buffer`, `Desktop` = `capture.desktop`) live in Settings > Capture.

## Your files

- `ui/**`
- `crates/fn8-ui/**`: wiring only
- `crates/fn8/src/tray.rs` and the tray icon assets/generator of the recorder: the `Auto` icon and state only
- `design/v2/**` (section 17 if a detail changes while building)
- `Cargo.lock`

Read-only: everything else.

## Acceptance (each check fails when its limit is exceeded)

1. The mock has each state of the section 17 mockups; `bun run design-check` renders each next to its mockup, dark and light, 0 problems.
2. A headless check `bun run buffer-check`: the switch shows `Auto` while the mock status watches, `Off` after a manual Off with `Follow games` off, `On` with the `Desktop` tag while the desktop records, `On` with the game name for a game; the 2 Settings rows write `capture.auto_buffer` and `capture.desktop`.
3. A tray test: the `Auto` state picks the 4-corner icon; the icon passes the tray icon checks of today (sizes, monochrome, square).
4. `queue-check`, `settings-check`, `timeline-check`, `games-check` and the WP-U7 `versions-check` (if merged) still pass.
5. Through `scripts/low.cmd`: `cargo fmt --all --check`; `cargo clippy -p fn8-ui -p fn8 --all-targets -- -D warnings`; `cargo test -p fn8-ui -p fn8`; in `ui/`: `bun run check`, `bun test`; `python design/v2/check.py`.
6. In your report: 4 pictures of the BUILT screens (top bar `Auto`, top bar `Desktop`, top bar with a game, Settings > Capture) and the tray icon sheet, as Markdown images with absolute paths; and what only the owner can test (real game start and exit, the tray in the taskbar).

## Rules

1. COMMON.md applies, in full (2.9, 2.10, 3.7).
2. Never start, stop or change the installed `fn8.exe` or `fn8-ui.exe`. Open no window, show no tray icon on the desktop (render the icons to files only).
3. Give counts in your report, not time estimates.
