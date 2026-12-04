# fn8 app icon

The owner asked: "also the icon should be a clean looking F8".

Look at `preview.png` first. It shows the 3 variants at each size, on a dark and on a light background.

## Recommendation: variant A (tile)

| Variant | What it is | Letters at 16 px |
|---|---|---|
| A, tile | A solid white square with a black "F8" | 10 px high, upright lines 2 px wide |
| B, key cap | A black key with a white frame, a thick bottom edge and a white "F8" | 9 px high, lines 1 px wide |
| C, letters | A white "F8" with a black edge, no square | 12 px high, lines 2 px wide |

Reasons for A:

1. It reads best in the title bar and on the taskbar. At 16 px its letters have upright lines of 2 px. The edge and the frame of B take 4 of the 16 columns, so the letters of B have lines of 1 px.
2. It is the same family as the tray icons: a white square with a black edge and a black mark, like the "saving" tray icon.
3. It has the fewest parts: one square and 2 letters.

B is the second choice. It is the F8 key from the empty library of the app. It reads well from 24 px up.

C has the largest letters, but it is not a square, so it does not look like the tray icons. On a light background its letters look like outlines.

## Change the variant

1. Run `python design/v2/icons/app/make_app_icon.py --variant B` (or `A`, or `C`).
2. Run `python design/v2/icons/app/check.py`. It must print `PASS` for each check.
3. Run `python design/v2/icons/app/preview.py` if a drawing changed.

To make a different variant the default, change `RECOMMENDED` in `make_app_icon.py`.

## Files

| File | Content |
|---|---|
| `pixels/<variant>-<size>.txt` | The drawings for 16, 20, 24 and 32 px, made by hand. `.` is empty, `#` is black, `o` is white. Edit these files to change a small size. |
| `MASTER` in `make_app_icon.py` | The vector master of each variant for all other sizes. The unit is 1/64 of the icon width. |
| `masters/<variant>.svg` | The vector master as SVG (output) |
| `variants/<variant>.ico` | Each variant as an ICO file with the 8 sizes (output) |
| `preview.png` | The preview sheet (output of `preview.py`) |
| `references.md` | The references, with what the design took and rejected |
| `crates/fn8-ui/icons/*` | The app icon files (output): `icon.ico`, `icon.png`, `icon.icns` and the other PNG files |
| `assets/app/fn8.svg` | The vector master of the app icon (output). It names its variant in `data-variant`. |

## Rules of the design

1. Black (0, 0, 0) and white (255, 255, 255) only. No gray pixel, no hue.
2. Rectangles only. No curve, no slanted line, no rounded corner.
3. The white parts show on a dark background. The black parts show on a light background.
4. The "8" has a cut at each side of its middle. Without the cut it looks like a "B" or a "0".
5. The middle line of the "F" is at the height of the middle of the "8".

`check.py` enforces: R = G = B in each picture, the 8 ICO sizes, no rounded corner in an SVG, 2 separate letters at each ICO size on a dark and on a light taskbar, the same bytes on each run, no soft pixel in an ICO, and files that are equal to a new run. It also gives each check a bad input.

## Limits

1. Do not use `tauri icon` for these files. It scales one picture to each size, so the small sizes get soft edges.
2. At 125% and 150% display scale, the taskbar asks for 30 px and 36 px (source: the Microsoft size table, `references.md` 1.2). The ICO has no such image (the work package fixes the 8 sizes), so Windows scales the 32 px or the 40 px image down. The edges are then soft. This PC uses 100% scale (measured 2026-12-05: 96 DPI), so its taskbar uses the 24 px drawing and its title bar the 16 px drawing.
3. The title bar, the taskbar and the desktop in `preview.png` are drawings. They are not captures of the real Windows desktop.
