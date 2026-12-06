# WP-D9: app icon B2, the key cap with depth (the icon that ships)

Lane: Fable 5.2, thinking high (omp). Depends on: WP-D5 (merged; fn8 ships variant B), WP-D7 (merged; the experiment in `design/v2/icons/app/modern/`).

## Goal

The owner chose variant B2 of the experiment. Make B2 the app icon that fn8 ships: a real variant of the generator, each picture that Windows needs, and checks that can fail.

The history, in the owner's words:

1. "also the icon should be a clean looking F8". The name fn8 comes from "I always press the f8 key to clip".
2. On the 3 icons of WP-D5: "icon B seems p good, but it looks like too much like 7zip". fn8 ships B since then.
3. On B and 4 terminal spin-offs: "B is nicest. wondering if we can make a more modern version just to experiment".
4. On the sheets of WP-D7 (2026-12-06), about the line "B2 depth: B1 with a flat gray front side": "this one".

What follows from it:

- The owner chose pictures, not an idea. The pictures in `modern/out/B2-*.png` are the result. Do not restyle the icon, and add nothing.
- The approved look of the app still applies: "a sleek black and white, modern terminal like vibes (clean sharp edges -> no rounded edges)". Square corners. No hue. The front side has 1 flat gray tone (140 of 255). No gradient and no blur.
- The owner compared the true pixels. This PC shows 16 px in the title bar and 24 px on the taskbar (100% scale). These 2 sizes decide.

## Decisions of the integrator (binding)

### 1. A real variant

1. Add the variant `B2` to `make_app_icon.py` next to A, B and C. Set `RECOMMENDED = "B2"`, with the owner's words of 2026-12-06 as a comment.
2. The drawings of A, B and C do not change. Their files in `pixels/`, `masters/` and `variants/` keep their bytes.
3. The generator stays as it is today: Python with the standard library only, and the same bytes on each run and on each PC. It reads no font file, and it uses no Pillow and no numpy. `check.py` and the scripts that draw sheets may use Pillow and numpy, as today.

### 2. Small sizes: the pixels that the owner chose

1. The pictures at 16, 24 and 32 px are the pictures of the experiment, pixel for pixel: `modern/out/B2-16.png`, `B2-24.png` and `B2-32.png`. Move their drawings (`FIT` and `PIXEL_LETTERS` in `modern/make_modern.py`) to `pixels/B2-<size>.txt`.
2. A drawing of 20 px does not exist. Draw it by hand, between the 16 px and the 24 px drawing: the same parts, each edge of the key on a whole pixel, each upright line of a letter at least 1 full pixel wide, the "F" and the "8" as 2 separate shapes.
3. The format of `pixels/*.txt` has 3 characters today (`.` empty, `#` black, `o` white). Add characters for the tone of the front side and for the gray pixels on the curves of the 8. The files of A, B and C stay valid.
4. Do not make the letters at 16 px taller. They are 7 px high (B has 9 px), with 1 empty row above and below, and the front side is 3 rows high. Taller letters need a thinner front side, and the front side is what the owner chose.
5. Gray pixels are allowed in 2 places only: the front side (its 1 tone), and the curves of the letters.

### 3. Large sizes: letters without the font

The experiment draws the letters at 48 and 256 px with the font Cascadia Mono of Windows. So its bytes depend on the PC. A generator that ships cannot do that.

1. Draw the "F" and the "8" for fn8 from your own shapes: rectangles, and arcs or ellipses for the bowls of the 8. Draw them after the letters of `modern/out/B2-256.png`. Store the shapes in the generator and in the vector master.
2. Put no glyph outline data of the font into the repository. Then the repository needs no font license text.
3. Compute each curve with whole numbers (for example 16 x 16 samples for each pixel), so that each PC gives the same bytes.
4. The key at 48 and 256 px has the parts of the chosen pictures: the same margin, edge, frame, face and front side, in whole pixels.

### 4. Each picture that Windows needs

1. The ICO file has the 8 sizes of today: 16, 20, 24, 32, 40, 48, 64 and 256 px. 40 px and more come from the master, with each edge of the key on a whole pixel.
2. The default run writes each file that it writes today: `crates/fn8-ui/icons/**` (ICO, ICNS and the PNG files), `assets/app/fn8.svg`, `masters/B2.svg`, `variants/B2.ico`. `assets/app/fn8.svg` is the picture at the top of the README on GitHub: a plain SVG that needs no font.
3. `preview.py` writes `preview.png` with B2 as the variant that ships.

### 5. The rules of `check.py`

B2 breaks 2 rules of today. Change them so that B2 passes and so that each rule still fails on its bad input.

1. `sharp` permits black, white and empty pixels only. For B2 it must permit the tone of the front side on the front side, and gray pixels on the curves of the letters. It must still fail on a soft edge of the key, and on a gray pixel in each other place.
2. `corners` permits no curve in an SVG file. It must permit curves in the paths of the letters. It must still fail on a rounded corner of the key, and on a curve in each other path.
3. `gray`, `sizes`, `repeat` and `current` stay. `letters` (the "F" and the "8" are 2 separate shapes on a dark and on a light background) runs on 16, 20, 24 and 32 px.
4. A new rule `chosen` compares the icon with the pictures that the owner chose:
   - At 16, 24 and 32 px: 0 pixels differ from `modern/out/B2-<size>.png`.
   - At 48 and 256 px, outside the box of the letters: 0 pixels differ.
   - At 48 and 256 px, in the box of the letters: the share of the pixels that differ by more than half of the range. Set the limit from your measurement. The rule must pass your B2, and it must fail on each of these bad inputs: the letters 10% larger, the letters moved by 2/64 of the width, and the block letters of variant B.
5. `modern/check_modern.py` still exits 0. If one of its rules does not fit the new state (for example a rule that takes B as the icon that ships), change that rule and say so in your report.

## Your files

- `design/v2/icons/app/**`
- `crates/fn8-ui/icons/**` and `assets/app/fn8.svg`, only as the output of the generator

Read-only: everything else. Change no code. The Rust build embeds `crates/fn8-ui/icons/icon.ico` in the 3 programs: you run no build, and the integrator builds and checks the programs. The tray icons do not change.

## Start

1. Read `design/v2/icons/app/README.md`, `make_app_icon.py`, `check.py` and `preview.py`. Read `modern/README.md` (its part "What a version that ships needs" lists this work), `modern/make_modern.py` and `modern/check_modern.py`.
2. Look at `modern/sheet.png`, `modern/sheet-zoom.png` and `modern/out/B2-*.png`.
3. Tools: `python` is Python 3.12 with Pillow 10.4.0 and numpy 1.26.4 (measured on this PC). Install nothing. You need no Rust build: do not run `scripts/dev-setup.ps1`, and run no `cargo` command. COMMON.md section 4.2 does not apply, because you change no crate.

## Deliver

1. The variant B2 in the generator, its 4 pixel files, its master, and the output files of a default run.
2. The changed rules and the new rule in `check.py`, each with a bad input in the self-test.
3. A sheet for the owner, `design/v2/icons/app/b2-sheet.png`, in the layout that the owner knows from `modern/sheet.png`. 3 columns: `B (before)`, `B2 (chosen)` from `modern/out/`, `B2 (ships)`. The top half has a dark background (#1c1c1c), the bottom half a light background (#f3f3f3). Each column has a large picture (224 px, from the 256 px picture) and one row with the true pixels (no scaling), with the size below each picture. `B2 (ships)` shows 16, 20, 24, 32, 40 and 48 px.
4. A zoom sheet, `design/v2/icons/app/b2-zoom.png`: the 16, 20 and 24 px pictures of `B (before)` and `B2 (ships)`, 8 times larger with hard pixel edges (nearest neighbor), on the 2 backgrounds.
5. `README.md` of the folder: B2 is the icon that ships and why (the owner's words), the new characters of the pixel format, the table "what stays at each size" for B2 (16 to 48 px), and how to change the variant.

A script draws the 2 sheets (a new file, or `preview.py`). A second run writes the same bytes on the same PC.

## Acceptance (each check fails when its limit is exceeded)

1. `python design/v2/icons/app/check.py` exits 0 and prints `PASS` for each section. It exits 1 on any failure. The self-test has a bad input for each changed rule and for the new rule.
2. `python design/v2/icons/app/modern/check_modern.py` exits 0.
3. In a clean checkout, `python design/v2/icons/app/make_app_icon.py` (no flags) changes no file: after the run, `git status --short` prints nothing.
4. `git diff --stat master...HEAD -- "design/v2/icons/app/pixels/[ABC]-*.txt" "design/v2/icons/app/masters/[ABC].svg" "design/v2/icons/app/variants/[ABC].ico"` prints nothing.
5. `make_app_icon.py` imports only modules of the standard library, and it opens no file outside the repository.
6. The rule `chosen` passes. Your report gives its measured values and its limit for 48 and 256 px.
7. The rule `letters` passes at 16, 20, 24 and 32 px.
8. After your last commit, with a clean working tree, `git diff --stat master...HEAD -- . ":(exclude)design/v2/icons/app" ":(exclude)crates/fn8-ui/icons" ":(exclude)assets/app"` prints nothing.

In your final report: show `b2-sheet.png` and `b2-zoom.png` as Markdown images with absolute paths, give the table of the sizes, and say what differs from the experiment and why.

## Rules

1. COMMON.md applies: nothing visible or audible (draw with Pillow, open no window and no browser), start no sub-agents, commit only on your branch. Note section 3.7: the repository is public.
2. Give counts in your report (files, sizes, checks), not time estimates.

## Not in this package

The key on the empty library screen of the app. The tray icons. How the window of fn8 loads its icon (WP-U5). A build or a release: the integrator merges, builds, checks and releases.

## Correction (2026-12-06, after the launch)

The line "This PC shows 16 px in the title bar and 24 px on the taskbar" is wrong for the taskbar. Measured on this PC at 100% scale: the taskbar button shows the 32 px picture, resized to 24 px by Windows. The method and the cause are in `docs/workplan/WP-U5.md` ("Correction after the merge").

1. The chosen pixels do not change.
2. Not measured, from the source that WP-U5.md names: at 125% scale the taskbar resizes 40 px to 30 px, at 150% 48 px to 36 px, at 200% 64 px to 48 px. The 24 px picture shows in the list of the Start menu.
3. The README of the icon folder must give the measured fact where it names the taskbar. The integrator checks it at the merge.
