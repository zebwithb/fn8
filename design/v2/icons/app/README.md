# fn8 app icon

The owner asked: "also the icon should be a clean looking F8".

## The icon that ships: variant B2 (key cap with depth)

Look at `b2-sheet.png` first. Then look at `b2-zoom.png`: it shows the pixels that the title bar gets (16 px), and the picture that the taskbar shows (the 32 px picture, resized to 24 px by Windows).

B2 is a black key face with a white rim, a gray front side and a white "F8". The 8 has round bowls.

How the owner chose it:

1. On the 3 variants A, B and C: "icon B seems p good, but it looks like too much like 7zip". fn8 shipped B from then on.
2. On B and 4 other ideas: "B is nicest. wondering if we can make a more modern version just to experiment".
3. On the sheet of that experiment (`modern/sheet.png`, 2026-12-06), about the line "B2 depth: B1 with a flat gray front side": "this one".

The owner chose pictures: `modern/out/B2-<size>.png`. B2 is these pictures. `check.py` compares them (the rule `chosen`).

| Variant | What it is | Letters at 16 px |
|---|---|---|
| B2, key cap with depth (ships) | A black key face with a white rim, a gray front side and a white "F8" with round bowls | 7 px high, lines 1 px wide |
| A, tile | A solid white square with a black "F8" | 10 px high, upright lines 2 px wide |
| B, key cap (before) | A black key with a white frame, a thick bottom edge and a white "F8" in block letters | 9 px high, lines 1 px wide |
| C, letters | A white "F8" with a black edge, no square | 12 px high, lines 2 px wide |

## What stays at each size (B2)

All numbers are pixels.

| Part | 16 | 20 | 24 | 32 | 40 | 48 |
|---|---|---|---|---|---|---|
| Empty margin | 0 | 1 | 1 | 2 | 3 | 3 |
| Black edge | 1 | 1 | 1 | 1 | 1 | 1 |
| White rim | 1 | 1 | 1 | 1 | 1 | 2 |
| Front side, gray 140 | 3 | 3 | 4 | 5 | 5 | 6 |
| Face, width x height | 12 x 9 | 14 x 11 | 18 x 14 | 24 x 19 | 30 x 25 | 36 x 30 |
| Letters, height | 7 | 9 | 10 | 13 | 14 | 16 |
| Upright line of a letter | 1 | 2 | 2 | 2 | 3 | 3 |
| Lines across of the F | 1 | 2 | 2 | 2 | 2 | 3 |
| Gray pixels on the curves of the 8 | 6 | 6 | 16 | 20 | 80 | 96 |
| Source | by hand | by hand | by hand | by hand | master | master |

1. 16, 24 and 32 px are the pictures that the owner chose, pixel for pixel.
2. The 20 px drawing is new. It is between the 16 px and the 24 px drawing: the key of the 24 px drawing (margin 1), the front side of the 16 px drawing (3 rows), and letters with lines of 2 px as at 24 px. The middle line of the 8 is 1 px, so that each hole of the 8 is 2 x 2 px.
3. Do not make the letters at 16 px taller. They are 7 px high, with 1 empty row above and below. Taller letters need a thinner front side, and the front side is what the owner chose.
4. 40 px and more come from the vector master. Each edge of the key and each edge of the F is on a whole pixel. Only the 8 has gray pixels.

## Where Windows shows which picture

Measured on 2026-12-06 on a PC with Windows 11 at 100% display scale.

| Place | Picture | How it is known |
|---|---|---|
| Title bar | The 16 px picture | The window gives Windows the picture of the small icon size from the icon file (`crates/fn8-ui/src/window_icon.rs`). Its live test compares the pixels at 96, 120 and 144 DPI: 16, 20 and 24 px. |
| Taskbar | The 32 px picture, resized to 24 px by Windows | A capture of the real taskbar button with variant B, compared with each picture of the icon file. The 24 px picture fits 33% of its pixels. The 32 px picture, resized to 24 px with a bicubic filter, fits with a mean error of 10 of 255 levels. |

1. The cause for the taskbar, from https://github.com/tringi/papers/blob/main/windows-state-of-icons.md: when a program has a shortcut in the Start menu, the taskbar of Windows 11 does not ask the window for an icon. It takes the icon of the shortcut at the large size (32 px at 100% scale) and resizes it to 3/4. fn8 has such a shortcut, so fn8 cannot give the taskbar a different picture.
2. So the taskbar picture has soft edges for each variant, also for B before.
3. Not measured, from the same source: at 125% scale the taskbar resizes the 40 px picture to 30 px, at 150% 48 px to 36 px, at 200% 64 px to 48 px. The list of the Start menu shows the 24 px picture.
4. Before fn8 had `window_icon.rs`, the title bar showed the 32 px picture at 16 px. "F8" was not readable there (a capture of the real window).
5. `b2-zoom.png` and `preview.png` draw the taskbar picture with the bicubic filter of Pillow (`taskbar_icon` in `preview.py`). The filter of Windows is not known, so the real taskbar differs a little.
6. An update replaces the program at the same path, and Windows Explorer keeps the old pictures of its icon. Measured after the update from 0.1.178 (B) to 0.1.188 (B2): the title bar showed B2, and the taskbar and the Desktop shortcut showed B. So fn8 asks Explorer to load each icon again at its first start after an update (`crates/fn8-ui/src/shell_icons.rs`).

## Change the variant

1. Run `python design/v2/icons/app/make_app_icon.py --variant B` (or `A`, `C`, `B2`).
2. Run `python design/v2/icons/app/check.py`. It must print `PASS` for each check.
3. Run `python design/v2/icons/app/preview.py` if a drawing changed. Run `python design/v2/icons/app/b2_sheet.py` if a drawing of B or B2 changed.

To make a different variant the default, change `RECOMMENDED` in `make_app_icon.py`. A run without `--variant` then writes that variant.

The Rust build puts `crates/fn8-ui/icons/icon.ico` into the 3 programs. A new icon shows after a new build.

## Files

| File | Content |
|---|---|
| `pixels/<variant>-<size>.txt` | The drawings for 16, 20, 24 and 32 px, made by hand. Edit these files to change a small size. |
| `MASTER` in `make_app_icon.py` | The vector master of A, B and C for all other sizes. The unit is 1/64 of the icon width. |
| `KEY` and `LETTERS` in `make_app_icon.py` | The vector master of B2 for all other sizes. The key has the unit of `MASTER`. The letters have their own unit: 1/512 of the icon width. |
| `masters/<variant>.svg` | The vector master as SVG (output) |
| `variants/<variant>.ico` | Each variant as an ICO file with the 8 sizes (output) |
| `preview.png` | The preview sheet of the 4 variants, B2 first (output of `preview.py`) |
| `b2-sheet.png`, `b2-zoom.png` | The 2 sheets for the owner: B (before), B2 (chosen) and B2 (ships) (output of `b2_sheet.py`) |
| `modern/` | The experiment in which the owner chose B2. `modern/out/B2-<size>.png` are the chosen pictures. |
| `references.md` | The references, with what the design took and rejected |
| `crates/fn8-ui/icons/*` | The app icon files (output): `icon.ico`, `icon.png`, `icon.icns` and the other PNG files |
| `assets/app/fn8.svg` | The vector master of the app icon (output). It names its variant in `data-variant`. It needs no font. |

### The characters of `pixels/*.txt`

Each file has one row of characters for each row of pixels.

| Character | Pixel | Used by |
|---|---|---|
| `.` | Empty (transparent) | all variants |
| `#` | Black (0) | all variants |
| `o` | White (255) | all variants |
| `=` | The tone of the front side (140) | B2 |
| `1` to `9` | A pixel on a curve of the 8: white on that many tenths of a black pixel. `5` is the gray level 128. | B2 |

`check.py` (the rule `sharp`) permits `=` on the front side only, and a digit in the box of the 8 only.

### The letters of B2 at 40 px and more

The experiment drew these letters with the font Cascadia Mono of Windows. `make_app_icon.py` reads no font. It has its own shapes, drawn after the letters of `modern/out/B2-256.png`:

1. The F is 3 rectangles.
2. The 8 is 2 bowls. The outline and the hole of each bowl are rectangles with 4 round corners. Each corner is a quarter of an ellipse.
3. The script computes each curve with whole numbers: 16 x 16 sample points for each pixel. Thus each PC writes the same bytes.

The repo has no outline data of a font.

## Rules of the design

1. No hue: R = G = B in each pixel.
2. The corners of each square and of each key are square. The edges of a square, of a key and of the F are horizontal or vertical, on whole pixels.
3. A, B and C have black (0) and white (255) only, and rectangles only.
4. B2 has gray pixels in 2 places only: the front side (1 flat tone, 140) and the curves of the 8. It has no gradient and no blur.
5. The white parts show on a dark background. The black parts show on a light background.
6. The "F" and the "8" are 2 separate shapes. The middle line of the "F" is at the height of the middle of the "8".

`check.py` has 8 rules and a self-test:

| Rule | What it checks |
|---|---|
| `gray` | R = G = B in each picture |
| `sizes` | The 8 sizes of each ICO file, 32-bit |
| `corners` | No rounded corner and no curve in an SVG file. Only a path of a letter (the attribute `data-letter`) can have arcs. Such a path must be inside the face of the key, and it must be less than half of the icon wide. |
| `letters` | 2 separate letters at each ICO size, on a dark and on a light taskbar. The F has no hole. The 8 has 2 holes. |
| `repeat` | The same bytes on each run |
| `sharp` | Black, white and empty pixels only in an ICO image. B2 can have the tone 140 on the front side, and gray pixels in the box of the 8. |
| `current` | The files are equal to a new run |
| `chosen` | B2 is the picture that the owner chose. 16, 24 and 32 px: 0 pixels differ. 48 and 256 px: 0 pixels differ outside the box of the letters, and in the box 1% or less of the pixels differ by more than half of the range. |
| `self-test` | Each rule gets bad inputs and must report them. |

Measured values of the rule `chosen` (2026-12-06): 0.00% at 48 px (0 of 468 pixels) and 0.01% at 256 px (1 of 13818 pixels). The limit is 1%. Letters that are 10% larger give 16.67% and 18.76%. Letters that are 2/64 of the width to the right give 25.43% and 25.05%. The block letters of B give 36.97% and 35.96%.

## Limits

1. Do not use `tauri icon` for these files. It scales one picture to each size, so the small sizes get soft edges.
2. The taskbar shows no picture of the ICO at its true size, at each display scale: see "Where Windows shows which picture". Its edges are soft. The title bar shows the picture of its size: 16, 20, 24 and 32 px at 100%, 125%, 150% and 200% scale.
3. The sheets are drawings on plain backgrounds. The title bar, the taskbar and the desktop in `preview.png` are drawings too. They are not captures of the real Windows desktop.
4. At 48 and 256 px, B2 is not equal to the chosen pictures pixel for pixel. The key is equal. The letters have the same place and the same size, but their gray pixels differ, because they do not come from the font. The F has no gray pixel now: in the chosen 48 px picture, 3 of its edges were gray.
5. `b2_sheet.py` and `preview.py` write the same bytes on each run on one PC. They use fonts of Windows for the text, so a different PC can write different bytes. `make_app_icon.py` writes the same bytes on each PC.
