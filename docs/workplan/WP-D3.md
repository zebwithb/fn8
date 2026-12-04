# WP-D3: UI design v2, black and white terminal style

Lane: Fable 5.2, thinking high (omp). Wave 2. Depends on: WP-D1 (merged; its behavior spec stays).

## Goal

The owner asked for a new look: "a sleek black and white, modern terminal like vibes (clean sharp edges -> no rounded edges) to have a clipping library like medal, editor etc."

What the owner wants, in order:

1. **Black and white only.** A monochrome palette: black, white and grays. No brand colors and no accent hue.
2. **Modern terminal style.** Monospace type, a grid, sharp lines, text-first controls, keyboard hints. Modern and clean, not retro: no scanlines, no green phosphor, no CRT effects.
3. **Sharp edges.** No rounded corners anywhere: radius 0 on every element (cards, buttons, inputs, badges, thumbnails, menus, tooltips, scrollbars, focus rings).
4. **A clip library like Medal**, with an editor.

5. **Minimal and concise.** The owner, after the first brief: "Make it more minimalist (for the wp-d3) it's way too verboses, and also explanation can be solved with little symbols or helps symbols or whatever :) -> need to make it much more concise". Labels of 1 to 3 words, no explanatory sentences on screen, explanations in a small help glyph with a tooltip (hover and keyboard focus), state shown by monochrome symbols, buttons of 1 or 2 words or an icon with an `aria-label` and a key hint, secondary actions in a `...` menu, settings as one row (label, control, help glyph). `check.py` fails on a visible non-data text node of more than 6 words, a help glyph without a hidden, focus-reachable tooltip, or an icon-only button without `aria-label`.

What the owner rejected or did not ask for: the WP-D1 look (dark with a blue accent and rounded cards). The WP-D1 behavior spec (`design/spec.md`: states, flows, keyboard shortcuts, focus order, UI text, the 6 approved decisions) stays valid unless this brief changes it.

Product facts the design must show (unchanged): fn8 saves the last 30 s on F8; clips must fit Discord (20 MB free, 50 MB Nitro Basic); the size badge and Copy are the most important controls on a clip; the recorder is invisible during play; game-window capture with automatic game detection is the default; the clip sound is game + Discord voice + mic, with loudness evened out on save.

## Your files

- `design/v2/**` (tokens, components, screens, screenshots, spec, check scripts)
- `assets/tray/*.ico` and `design/v2/icons/**`: only if you make monochrome tray icons that pass the icon checks below. Keep the 4 file names.

Read-only: everything else, also `design/` outside `design/v2/` (WP-D1, kept for history).

## Read first

1. `design/spec.md`, `design/references.md`, `design/screens/index.html` (WP-D1: what to keep in behavior).
2. `docs/PLAN.md` sections 3 (UI/UX) and 5.6 (size budget).
3. `crates/fn8-types/src/{config,clip,ipc,budget}.rs` (the data the screens show and edit).

## Deliver

1. `design/v2/references.md`: look at real references before you design (web search and read the pages; open images). At least: the Medal library and clip editor, a modern terminal app (for example Warp, Ghostty or Windows Terminal), and 2 or 3 monochrome interfaces with square corners that you find. For each: URL, what you took, what you rejected. Copy no assets.
2. `design/v2/tokens.css` and `design/v2/components.css`: grayscale only, `border-radius: 0` everywhere, a monospace font stack. If you bundle a font, it must have the SIL Open Font License; name it and its source. Otherwise use fonts that ship with Windows 11 and say which.
3. Static, offline HTML mockups in `design/v2/screens/` at 1280 x 800 (no CDN, no framework), with realistic sample data and one clip over its limit:
   - **Library** (Medal-like): a grid of clips with thumbnails, game filter, search, sort, favorites, multi-select, empty state, storage bar.
   - **Clip editor**: player, timeline with thumbnails, start and end handles, Save copy (instant, whole seconds), export targets Original / Fit 20 MB / Fit 50 MB / Custom with the predicted size, Export and copy.
   - **Settings**: all `Config` fields, including capture mode (window or monitor), game detection, Discord voice, microphone, loudness.
   - **First run** (3 steps) and the **error states** (encoder error, over-limit clip, save failed).
   - Both a dark (black) and a light (white) theme, or one theme with a stated reason.
4. The size states must work without color: "fits" and "over the limit" differ by symbol, fill or inversion, not by hue.
5. `design/v2/spec.md`: only what changes against `design/spec.md` (layout, components, any new behavior such as multi-select).
6. `design/v2/screenshots/`: PNG renders of each screen (headless browser, no visible window). Show the 4 most important ones in your final report as Markdown images with absolute paths.

## Acceptance (fail when a limit is exceeded)

`python design/v2/check.py` runs these checks and exits 1 on any failure:

1. **No rounded corners:** in every screen, each element's computed `border-radius` (all 4 corners) is `0px`. The check also fails on a `rx`/`ry` other than 0 in inline SVG.
2. **Grayscale only:** every computed color (text, background, border, outline, SVG fill and stroke) has R = G = B. Images of game footage in thumbnails are allowed (they are content, not UI).
3. **Contrast:** each text and background token pair is 4.5:1 or more.
4. **Mockups:** every page renders headless with no console error, no missing file and no horizontal overflow at 1280 x 800.
5. If you replace the tray icons: each ICO has 16, 20, 24 and 32 px, and at 16 px the 4 states differ without color on a dark and a light taskbar (reuse the WP-D1 icon check).
Show that each check fails on a bad input once (for example a 2 px radius, a blue text color), and report it.

## Rules

COMMON.md applies: nothing visible or audible on the owner's desktop (headless browser only), start no sub-agents, commit only on your branch.
