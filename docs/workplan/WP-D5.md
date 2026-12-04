# WP-D5: app icon, a clean "F8"

Lane: Fable 5.2, thinking high (omp). Wave 2. Depends on: WP-D3 (design v2, approved).

## Goal

The owner asked (2026-12-05): "also the icon should be a clean looking F8". The name fn8 comes from the owner's habit: "I always press the f8 key to clip". Today the app icon (`crates/fn8-ui/icons/icon.ico`) is still the pink icon of the rejected first design, and the desktop shortcuts borrow 32 px tray icons, which look blurry.

The look is design v2, which the owner approved. The owner's words: "a sleek black and white, modern terminal like vibes (clean sharp edges -> no rounded edges)", and "Make it more minimalist". The owner rejected the first design (blue or pink accents, rounded cards). So: black, white and grays only, square corners, no gradients, no glow.

The icon appears on the desktop (48 to 256 px), in the Start menu, on the taskbar (24 to 32 px, at 100% to 150% scaling), in Alt+Tab, and in the window title bar (16 px). It must read as "F8" at every size and on a dark and a light background. It sits next to the 4 square tray icons (`assets/tray/*.ico`, `design/v2/icons/`), so it should look like the same family.

## Your files

- `design/v2/icons/app/**` (generator script, SVG masters, preview sheet, check)
- `assets/app/**`
- `crates/fn8-ui/icons/**` (the Tauri app icons: `icon.ico`, `icon.png`, `icon.icns`, and the other sizes that `tauri.conf.json` lists)

Read-only: everything else. Another package (WP-UP1) embeds `crates/fn8-ui/icons/icon.ico` into both `fn8.exe` and `fn8-ui.exe`, so keep that path and file name.

## Deliver

1. Look at real references first and write them in `design/v2/icons/app/references.md`. At least: the Windows 11 icon guidelines, 2 or 3 monochrome app icons with square shapes, and keyboard key-cap icons. For each: URL, what you took, what you rejected. Copy no assets.
2. Three variants, for example: A, "F8" in a solid square tile; B, a square key cap with "F8" (like the F8 key); C, the letters only. Each variant has hand-drawn pixel versions at 16, 20, 24 and 32 px (whole pixels, no blur), and a vector master for 40, 48, 64, 128 and 256 px. The letters may come from a font only if it has the SIL Open Font License (name it and its source); drawing the 2 glyphs yourself is better.
3. A recommendation, and the recommended variant written to the real files: `crates/fn8-ui/icons/icon.ico` (16, 20, 24, 32, 40, 48, 64, 256 px), `icon.png` (512 px), `icon.icns`, the other Tauri sizes, and `assets/app/fn8.svg`. The generator makes any variant with one flag (for example `python design/v2/icons/app/make_app_icon.py --variant B`), with the same bytes on each run.
4. A preview sheet (PNG, headless render) with all 3 variants at every size, on a dark and a light background, in context: a taskbar strip at 24 and 32 px next to the tray icons, a desktop tile at 48 and 256 px, and a title bar at 16 px.

## Acceptance (fail when a limit is exceeded)

`python design/v2/icons/app/check.py` exits 1 on any failure:

1. Grayscale only: every pixel of every ICO image and PNG has R = G = B.
2. The ICO has the 8 sizes above, each 32-bit.
3. No rounded corners in the SVG masters (`rx`/`ry` other than 0, or arcs).
4. At 16 px, the "F" and the "8" are separate shapes (at least one empty column between them) on both a dark and a light background.
5. The generator gives the same bytes on a second run.

Show that each rule fails once on a bad input. In your final report, show the preview sheet as a Markdown image with an absolute path, and name your recommended variant.

## Rules

COMMON.md applies: nothing visible or audible (headless renders only), start no sub-agents, commit only on your branch.
