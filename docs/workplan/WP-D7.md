# WP-D7: app icon experiment, a more modern key cap (variant B)

Lane: Fable 5.2, thinking high (omp). Depends on: WP-D5 (merged; fn8 ships variant B).

## Goal

This is an experiment. It makes pictures for the owner to look at. It changes nothing that ships.

The history, in the owner's words:

1. WP-D5 drew 3 app icons. The owner said: "icon B seems p good, but it looks like too much like 7zip, how about we have a more modern terminal esque spinoff?" (B is a black key cap with a white frame, a thick bottom edge and a white "F8".)
2. WP-D6 drew 4 terminal spin-offs: D (a window frame with a title bar), E (a prompt, `>F8`), F (a cursor band, `F8_`) and G (brackets, `[F8]`).
3. The owner compared B, D, E, F and G and said (2026-12-05): "B is nicest. wondering if we can make a more modern version just to experiment".

What follows from it:

- Keep the key cap: a compact, bold, dark key with a light "F8". The owner chose it 2 times.
- Add no terminal signs. The owner did not choose the prompt, the cursor, the window frame or the brackets.
- Make it look more modern. The letters of B are square blocks that fill the key. That is the old look, and it is the part that looks like the 7-Zip icon (a solid black tile with bold block letters).

The owner's words that still apply:

- "also the icon should be a clean looking F8". The name fn8 comes from "I always press the f8 key to clip".
- The approved look of the app: "a sleek black and white, modern terminal like vibes (clean sharp edges -> no rounded edges)" and "Make it more minimalist". Modern, not retro: no scanlines, no CRT glow.
- No hue. The owner rejected the first design (blue and pink accents, rounded cards). Grays are allowed, because the app uses grays.

The reading of "modern" for this package (a decision of the integrator; improve it if your references show a better one):

The app already shows a modern F8 key. It is the large key on the empty library screen: `design/v2/screenshots/library-empty-dark.png`, CSS `.keycap--hero` in `ui/src/styles/components.css`. That key has smooth letters in the typeface of the app (Cascadia Mono Bold, `--font-display`), a frame of 2 px and a bottom edge of 8 px. The owner approved that screen. Icon B is a drawing of this key with block letters. So the first step to "modern" is the real key of the app with its real letters.

## The variants

Draw 4 new variants. Each variant changes one thing, so that the owner can say what works.

| Name | Idea | Rules |
|---|---|---|
| B1, app key | Variant B with the letters of the app: "F8" in Cascadia Mono Bold, smooth edges, more space around the letters, a thinner frame. The key, the frame and the thick bottom edge stay. | Square corners. Black and white. Gray pixels only where a curve of a letter needs them. |
| B2, depth | B1, and the key has flat depth: a top face and a visible front side in 2 or 3 gray tones. The light comes from above. No gradient, no blur. | Square corners. Grays allowed. |
| B3, shadow | B1, and a hard shadow at an offset (no blur), so that the outline of the icon is not a plain square. | Square corners. Black and white. |
| B4, soft | B1 in the Windows 11 style: a small corner radius (2 px at 48 px, the Microsoft guideline in `references.md` 1.1) and a slight gradient on the key. | Grayscale. This variant breaks the square-corner rule on purpose. It shows the owner where the limit is. Label it `B4 soft (round)`. |

You may replace B3 by a stronger idea from your references. Say why. Keep B1, B2 and B4, and keep 4 new variants on the main sheet. Other ideas (at most 4) go on a second sheet.

The icon area is a square. The key may be less high than wide, like the key of the app, if that reads better. Say which you chose.

## Small sizes decide

This PC shows the 16 px picture in the title bar and the 24 px picture on the taskbar (100% scale). A large picture that is scaled down is soft, and it gives the owner a wrong idea of the result.

For 16, 24 and 32 px, fit each variant to the pixel grid: the frame and the edges are on whole pixels, each upright line of a letter is at least 1 full pixel wide, and a detail that does not fit is removed (WP-D5 did the same). Smooth letters may use gray pixels on curves only. Decide for each size what stays, so that "F8" stays readable.

## Your files

- `design/v2/icons/app/modern/**` (a new folder)

Read-only: everything else. Do not change the shipped icon (`crates/fn8-ui/icons/**`, `assets/app/fn8.svg`), `make_app_icon.py`, `check.py`, `preview.py`, `RECOMMENDED`, the tray icons or any code.

## Start

1. Read `design/v2/icons/app/README.md`, `references.md`, `make_app_icon.py`, `check.py` and `preview.py`. Look at `preview.png`, and at `library-empty-dark.png` and `library-empty-light.png` in `design/v2/screenshots/`.
2. Tools: `python` is Python 3.12 with Pillow 10.4.0 and numpy 1.26.4 (measured on this PC). Install nothing. You need no Rust build: do not run `scripts/dev-setup.ps1`, and run no `cargo` command. COMMON.md section 4.2 does not apply, because you change no crate.
3. Font: `C:\Windows\Fonts\CascadiaMono.ttf` (a variable font, weight 200 to 700). Its license is the SIL Open Font License 1.1 (https://github.com/microsoft/cascadia-code/blob/main/LICENSE). A picture that is made with the font is not under that license. Do not commit the font file, and do not copy glyph outline data into the repo: your script reads the installed font. Write in your report which file and which weight you used.

## Deliver

1. References first, in `design/v2/icons/app/modern/references.md`: at least 4 real, current icons or marks that you looked at (key-cap icons, and app icons that look modern on the Windows 11 taskbar), and the 7-Zip icon. For each: the URL, what makes it look modern (or old), what you took and what you rejected. Copy no asset.
2. `design/v2/icons/app/modern/make_modern.py`: one command without arguments draws everything. It writes `out/<name>-<size>.png` for B, B1, B2, B3 and B4 at 16, 24, 32, 48 and 256 px (transparent background), and the sheets. B comes from the shipped drawings (use `make_app_icon.py` as a module), unchanged.
3. The main sheet `sheet.png`, in the layout that the owner already knows. 5 columns in this order: `B key cap (now)`, `B1 app key`, `B2 depth`, `B3 shadow`, `B4 soft (round)`. The top half has a dark background (#1c1c1c), the bottom half a light background (#f3f3f3). Each column has a large picture (224 px, from the 256 px picture) and below it one row with the true pixels at 16, 24, 32 and 48 px (no scaling), with the size below each picture. The sheet is about 1500 px wide.
4. A zoom sheet `sheet-zoom.png`: the 16 px and the 24 px pictures of the 5 variants at 8 times the size with hard pixel edges (nearest neighbor), on the 2 backgrounds. It shows what the title bar and the taskbar get.
5. Optional: `sheet-more.png` with at most 4 other ideas, in the same layout.
6. `README.md` in the folder: one line for each variant on what changed from B, your recommendation, and what a shipping version needs (hand-drawn 16 to 32 px in `pixels/`, a vector master, the 8 ICO sizes, the rules of `check.py`).

## Acceptance (each check fails when its limit is exceeded)

`python design/v2/icons/app/modern/check_modern.py` exits 0, and it exits 1 on any failure. Give each rule a bad input, as `check.py` does, to prove that the rule can fail.

1. Grayscale: R = G = B in each pixel of each picture in `out/` and of each sheet.
2. Sizes: each of the 5 names has a picture at 16, 24, 32, 48 and 256 px with exactly that width and height.
3. Letters: at 16 px and at 24 px, on the dark and on the light background, with a threshold at half brightness, the "F" and the "8" are 2 separate shapes (the rule of `check.py`, used on the new pictures).
4. Sharp small sizes: at 16, 24 and 32 px, the key without its letters has only the flat tones of its variant (at most 4 gray values, no soft edge). B4 is exempt.
5. Same bytes: a second run of `make_modern.py` writes the same bytes to each file.
6. Nothing that ships changed: `python design/v2/icons/app/check.py` exits 0. After your last commit, with a clean working tree, `git diff --stat master...HEAD -- . ":(exclude)design/v2/icons/app/modern"` prints nothing.

In your final report: show `sheet.png` and `sheet-zoom.png` as Markdown images with absolute paths, give one line for each variant, and name your recommendation.

## Rules

1. COMMON.md applies: nothing visible or audible (draw with Pillow; open no window and no browser), start no sub-agents, commit only on your branch.
2. The repo is public. Commit no personal data: no Windows user name, no absolute path of a home folder, no email address. Use paths relative to the repo in files. Absolute paths belong only in your final chat message.
3. Give counts in your report (files, variants, checks), not time estimates.
