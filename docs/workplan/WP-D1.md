# WP-D1: UI/UX design

Lane: Fable 5.2 (omp). Wave 1. Depends on: nothing.

## Goal

Design the look and the behavior of the fn8 UI, so that WP-U2 can build it in Svelte without new design decisions. The owner chose Fable 5.2 for this work.

The owner's taste, from the conversation:

1. Lean and fast. The opposite of Medal: no social feed, no ads, no account, no upsell.
2. Discord sharing is the main job. On each clip card, the size badge ("18.4 / 20 MB", green or red) and the Copy action are the most important controls.
3. The recorder is invisible during play. Feedback during a game is a short sound and a tray icon flash only.
4. Calm, gamer-friendly, native to Windows 11. Dark is the default theme. A light theme also exists.

## Your files

- `design/**`
- `assets/tray/off.ico`, `assets/tray/buffering.ico`, `assets/tray/saving.ico`, `assets/tray/error.ico`
- `assets/sounds/saved.wav`, `assets/sounds/error.wav`

## Read first

1. `docs/PLAN.md`, section 3 (UI/UX) and section 5.10 (errors).
2. `docs/research/ui-ux.md` (what users praise and hate in Medal, NVIDIA App, Steam, Outplayed, OBS).
3. `crates/fn8-types/src/{clip,config,ipc,budget}.rs`: the data that the screens show and edit.

## Deliver

1. `design/references.md`: real references that you examined before you designed. Use web search and read the pages: NVIDIA App overlay and gallery, Steam Game Recording timeline and its export dialog (Original / File Size / Custom), Medal library, Discord upload UI, Windows 11 tray menus and settings pages. For each: the URL, what you took, what you rejected. Copy no assets.
2. `design/tokens.css`: CSS custom properties for color (dark and light), type scale, spacing, radius, shadows, motion durations, and the semantic states `size-ok`, `size-over`, `buffering`, `error`.
3. `design/components.css` and `design/screens/*.html`: static, offline HTML mockups (no CDN, no JavaScript framework) of the 5 screens in `docs/PLAN.md` section 3.4, at a 1280 x 800 window. Use realistic sample data (games, dates, lengths, sizes, one clip over its limit). Show the main states: empty library, export in progress, export result, over-limit warning, encoder error, first-run steps.
4. `design/spec.md`: the interaction spec. Include the states of each screen, keyboard shortcuts, the trim handles (snap to 1 s for "Save copy", free for export), the predicted-size display, Copy and drag-out behavior, focus order, contrast (4.5:1 or more for text), and the UI text (plain English, short).
5. Tray icons: SVG sources in `design/icons/` and ICO files in `assets/tray/` with 16, 20, 24 and 32 px images (Windows scales the tray). The 4 states must be different at 16 px on dark and light taskbars, also for a color-blind user (shape or fill changes, not color only).
6. Sounds: `assets/sounds/saved.wav` (soft, positive) and `assets/sounds/error.wav` (clearly different). 200 ms or shorter, 48 kHz, 16-bit, mono, peak at -3 dBFS or lower. Make them with a script `design/sounds/make_sounds.py` that uses only the Python standard library. Never play them.
7. `design/screenshots/`: PNG renders of each mockup, dark and light, plus a 16 px tray icon sheet. Render them in a headless browser (no visible window).

## Acceptance

1. Each mockup renders with no console errors and no missing files (`design/check.py` or a headless browser script reports this).
2. A contrast check script computes the contrast of each text and background token pair and fails below 4.5:1.
3. `make_sounds.py` asserts the length and peak limits and fails if they are exceeded.
4. The ICO files contain the 4 required sizes (a script reads the ICO directory and fails if one is missing).

## Not in scope

Svelte or Rust code. WP-U1 builds the app skeleton at the same time, and WP-U2 applies your design to it later.
