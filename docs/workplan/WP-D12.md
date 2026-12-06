# WP-D12: design of the buffer that follows the games (Auto state, Settings rows)

Lane: Fable 5.2, thinking high (omp). Depends on: design v2 with sections 15 and 16 (approved, on master).

## Goal

The owner said (2026-12-06): "upon game detection it would be nice if the buffer turns on or off automatically (this being an option in the settings too, by default should be on)".

Asked how it should work, the owner answered: "the switch always follows game, manual on/off allow for desktop -> could be another option to turn on/off to allow for desktop capture. should switch seamlessly between games and desktop though." While fn8 waits for a game, the top bar shows a third state, `Auto`. When a game closes and the user had the desktop on before, fn8 goes back to the desktop.

WP-G3 builds the engine at the same time (brief `docs/workplan/WP-G3.md`: read its rules, they are binding for you too). You design the screens. The owner sees them before WP-U8 builds them.

## The look (the owner's words, binding)

- "a sleek black and white, modern terminal like vibes (clean sharp edges -> no rounded edges)" and "Make it more minimalist ... explanation can be solved with little symbols or helps symbols".
- Grayscale only, monospace, `border-radius: 0`, labels of 1 to 3 words, no visible non-data text over 6 words, explanations in help-glyph tooltips, settings row = label + control + help glyph. Each action is a button with words.

## What to design

1. **Top bar `Buffer`:** 3 states: `Off`, `Auto` (fn8 watches for games, nothing records), `On` (a game or the desktop records). What the switch does on a click in each state, with `auto_buffer` on and off. How the user tells "records the desktop" from "records a game" (the game name area of today shows the game).
2. **Settings rows:** `capture.auto_buffer` (default on) and `capture.desktop` (default off). Choose the section (Capture or Games), the labels (1 to 3 words) and the tooltips.
3. **Tray:** the tray icon states (Off / Buffering / Saving / Error today, square monochrome): does `Auto` need its own icon? Propose; the owner decides.
4. **The moment of a switch** (desktop -> game, game -> desktop): any visible sign, or none. Keep it quiet.

## Deliver

- Mockups in `design/v2/screens/` (new files, dark and light, with screenshots).
- A new section 17 in `design/v2/spec.md`: each control, the config field or request it uses, each text, `aria` names, keys, states, and a table of new words for the owner.
- `python design/v2/check.py` passes with the new pages.
- In your report: 4 screenshots as Markdown images with absolute paths (top bar in `Auto`, top bar recording the desktop, top bar recording a game, the Settings rows).

## Your files

- New files in `design/v2/screens/` and their screenshots, `design/v2/spec.md` (section 17 and the lines it changes), `design/v2/components.css`, `design/v2/build.py`, `design/v2/check.py` only if your pages need it, `design/v2/icons/tray/**` only for a proposed `Auto` tray icon on a sheet (not shipped).

Read-only: everything else.

## Rules

1. COMMON.md applies. Section 3.7: synthetic data only (the user `Sam`, invented clips, games that everybody knows).
2. Open no window: browsers run headless. Run long jobs through `scripts/low.cmd`.
3. Give counts in your report, not time estimates.

## Not in this package

Code in `ui/` or `crates/`.
