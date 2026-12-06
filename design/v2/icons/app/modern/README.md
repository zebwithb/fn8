# App icon experiment: a more modern key cap

This is an experiment (WP-D7). It makes pictures for the owner. It changed no file that ships: fn8 kept variant B during the experiment.

Result (2026-12-06): the owner chose B2 with the words "this one". B2 is the icon that ships now. It is a variant of `../make_app_icon.py` (WP-D9): see `../README.md`. This folder stays as the record of the experiment. Its text below is the state of 2026-12-05: "B (now)" is the icon that shipped then.

Do not change `out/B2-<size>.png`. These are the pictures that the owner chose, and `../check.py` compares the icon with them (the rule `chosen`).

The label `24 px, taskbar` on `sheet-zoom.png` is wrong. The taskbar of Windows 11 shows the 32 px picture, resized to 24 px: see `../README.md`, "Where Windows shows which picture".

The owner said (2026-12-05): "B is nicest. wondering if we can make a more modern version just to experiment".

Look at `sheet.png` first. Then look at `sheet-zoom.png`: it shows the pixels that the title bar (16 px) and the taskbar (24 px) get. `sheet-more.png` has 3 other ideas.

## The variants

Each variant changes one thing, so that the owner can say what works.

| Name | What changed |
|---|---|
| B, key cap (now) | Nothing. This is the icon that ships: block letters that fill the key. |
| B1, app key | From B: the letters of the app (Cascadia Mono Bold, smooth, with round bowls in the 8), smaller letters with more space, and a thinner frame (8 of 256 units, B has 16). Black and white. |
| B2, depth | From B1: the white frame is the rim of the top face. The thick bottom edge is the front side of the key, in one gray tone (140 of 255). |
| B3, shadow | From B1: a hard shadow to the right and down, with no blur. The shadow is black with a white line, so that it shows on a dark and on a light background. At 16 px the key is 2 px smaller. |
| B4, soft (round) | From B1: round outer corners (2 px at 48 px) and a slight gradient on the face. This variant breaks the square-corner rule on purpose. It shows where the limit is. |

On the second sheet:

| Name | What changed |
|---|---|
| B5, wide key | From B1: the key is less high than wide, like the key of the app. Empty rows are above and below it. |
| B6, tonal | From B1: no white frame. The face is dark gray (46 of 255) and the front side is gray (128). |
| B7, slab | From B3: the shadow is a solid white slab with a black edge. |

Decisions:

1. The key is a square in B1 to B4. A square key uses all pixels of the icon area, and that counts at 16 px. B5 shows the wide key.
2. B3 is the shadow of the brief. The references gave no stronger idea (`references.md` 7).
3. The letters at 48 and 256 px come from the font. The letters at 16, 24 and 32 px are drawn by hand on the pixel grid.

## Recommendation: B1, app key

1. It removes what looks like 7-Zip: the block letters that fill the tile. It keeps what the owner chose 2 times: the compact dark key with a light "F8".
2. It is the key of the app. The icon and the empty library then show the same key with the same letters.
3. It is black and white with square corners. Gray pixels are on the curves of the 8 only.
4. It stays readable at 16 px. See `sheet-zoom.png`.

Second choice: B2. The gray side makes the key an object, and B2 is as readable as B1. Choose B2 if B1 looks too flat.

What the small sizes cost:

| Size | B, letters | B1, letters |
|---|---|---|
| 16 px | 9 px high, lines 1 px | 7 px high, lines 1 px, 1 empty column between F and 8 |
| 24 px | 12 px high, lines 2 px | 10 px high, lines 2 px |
| 32 px | 16 px high, lines 2 px | 13 px high, lines 2 px |

The letters of B1 are smaller than the letters of B, because they have space around them. At 16 px that is the price of the modern look.

Notes on the other variants:

- B3 has the most different outline, but it is the busiest picture at 16 px: the key loses 2 columns and 2 rows, and the F is 3 px wide.
- B4 has soft pixels at each corner and on the face. On this PC the square corners of B1 are sharper at 16 and 24 px.
- B6 is dim on a dark taskbar: its black edge does not show there, and its face is almost as dark as the taskbar.

## What stays at each small size

| Part | 16 px | 24 px | 32 px | 48 px |
|---|---|---|---|---|
| Empty margin | 0 | 1 | 2 | 3 |
| Black edge | 1 | 1 | 1 | 1 |
| White frame | 1 | 1 | 1 | 2 |
| Thick bottom edge | 2 | 3 | 4 | 6 |
| Letters, height | 7 | 10 | 13 | 16 |
| Gray pixels of the 8 (B1) | 6, one at each corner of a bowl | 16 | 20 | from the font |

The F has full pixels only at 16, 24 and 32 px. At 16 px the corner pixels of the 8 are at 60%: with empty corners, the 8 is 7 parts that do not touch (`check_modern.py` has this case).

## Run

1. Run `python design/v2/icons/app/modern/make_modern.py`. It writes `out/<name>-<size>.png` (8 names, 5 sizes) and the 3 sheets.
2. Run `python design/v2/icons/app/modern/check_modern.py`. It must print `PASS` for each check.

To change a small size, edit `FIT` (the key) or `PIXEL_LETTERS` (the letters) in `make_modern.py`.

## Files

| File | Content |
|---|---|
| `make_modern.py` | Draws all pictures and sheets. B comes from `../make_app_icon.py`, not changed. |
| `check_modern.py` | The checks. It also gives each check a bad input. |
| `out/<name>-<size>.png` | Each variant at 16, 24, 32, 48 and 256 px, with a transparent background (output) |
| `sheet.png` | B, B1, B2, B3, B4: a large picture (224 px) and the true pixels (output) |
| `sheet-zoom.png` | The 16 px and the 24 px pictures, 8 times larger with hard pixel edges (output) |
| `sheet-more.png` | B1, B5, B6, B7 in the layout of `sheet.png` (output) |
| `references.md` | The references, with what the design took and rejected |

Font: `CascadiaMono.ttf` from the Fonts folder of Windows, weight 700 (Bold) for "F8", weight 400 for the labels of the sheets. The repo has no copy of the font. See `references.md` 9.

`check_modern.py` enforces: R = G = B in each picture and each sheet, the 5 sizes of each name, 2 separate letters at 16, 24, 32 and 48 px on the 2 backgrounds (the rule of `../check.py`), flat tones only at 16, 24 and 32 px (4 or fewer, B4 is exempt), the same bytes on each run, files that are equal to a new run, pictures of B that are equal to variant B of `../make_app_icon.py`, and exit code 0 of `../check.py`.

## What a version that ships needs

WP-D9 did this work for B2 (2026-12-06): see `../README.md`. The list below is the plan of 2026-12-05.

This folder is not that version. If the owner chooses a variant, the work is:

1. Drawings by hand for 16, 20, 24 and 32 px in `../pixels/`. The 16, 24 and 32 px drawings are in `FIT` and `PIXEL_LETTERS`. A 20 px drawing does not exist. The format of `../pixels/*.txt` has 3 characters (empty, black, white), so it needs a character for each gray tone.
2. A vector master in `MASTER` of `../make_app_icon.py`, and `masters/<variant>.svg`. Decide first how the master holds the letters:
   - An outline of the font in the SVG. The font license (SIL Open Font License 1.1) permits it, but then the license text must be in the repo, and this work package kept outline data out of the repo.
   - Letters that are drawn for fn8 from rectangles and arcs, after the font. No license text is necessary.
3. The 8 ICO sizes: 16, 20, 24, 32, 40, 48, 64 and 256 px. This folder has no picture at 20, 40 and 64 px.
4. The PNG and ICNS files of `crates/fn8-ui/icons/` and `assets/app/fn8.svg`, from `make_app_icon.py`.
5. Changes to the rules of `../check.py`. The variants break 2 of them:
   - `sharp` permits black, white and empty pixels only. The curves of the 8 have gray pixels, and B2 and B6 have gray tones. The rule must permit the tones of the variant, as rule 4 of `check_modern.py` does.
   - `corners` permits no curve in an SVG. The 8 has curves. The rule must permit curves in the letters and still forbid a rounded corner of the key.
   - `gray`, `sizes`, `letters`, `repeat` and `current` stay as they are. Each variant passes the `letters` rule now.
6. `RECOMMENDED` in `make_app_icon.py`, and the first install, which waits for the final icon.

## Limits

1. The same bytes on each run are true on one PC. A different version of Pillow, of FreeType or of the font can change the 48 px pictures, the 256 px pictures and the sheets. Measured here: Python 3.12, Pillow 10.4.0, numpy 1.26.4. The 16, 24 and 32 px pictures do not use the font.
2. The sheets are drawings on 2 plain backgrounds (#1c1c1c and #f3f3f3). They are not captures of the real taskbar.
3. At 125% and 150% display scale, Windows asks for 20, 30 and 36 px. This experiment has no picture at these sizes.
