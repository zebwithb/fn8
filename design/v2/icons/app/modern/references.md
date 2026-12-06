# A more modern key cap: references

Checked 2026-12-05. "Picture" means that I opened the picture and looked at it. "Text" means that I read the file or the page, and I saw no picture of it. I copied no asset, no icon, no path data and no font into the repo. I started no app: the desktop of the owner must stay quiet.

The owner's words for this experiment:

- "icon B seems p good, but it looks like too much like 7zip"
- "B is nicest. wondering if we can make a more modern version just to experiment"
- "also the icon should be a clean looking F8"
- "a sleek black and white, modern terminal like vibes (clean sharp edges -> no rounded edges)"
- "Make it more minimalist"

The references of the first icon work (the Windows 11 size tables, Tabler "square-f8" as an outline, Kenney "Input Prompts") are in `../references.md`. This file adds what "modern" needs.

## 1. The icon that B must not look like: 7-Zip

- Program icon, 48 px (picture): https://commons.wikimedia.org/wiki/File:7-Zip_Icon.png
- Logo (picture): https://commons.wikimedia.org/wiki/File:7ziplogo.svg (the page gives the source https://www.7-zip.org/logos.html and the date 2007)
- What it is: a white box with a black outline. In it is a solid black tile with a white "7", and a black "z" next to the tile. The letters are heavy blocks with square corners. They fill the tile from edge to edge.

What makes it look old:

1. The letters are blocks on the pixel grid. Each corner of a letter is square.
2. The letters fill their tile. The space around a letter is 1 or 2 pixels.
3. A frame is in a frame: the outline, the white box, the black tile.
4. The logo has a bevel (a raised edge with a soft shadow), the style of 2007.

| Took | Where |
|---|---|
| Nothing. This icon is the limit, not a model. | |

| Rejected | What the variants do |
|---|---|
| Block letters | B1 to B7 use the letters of the app: Cascadia Mono Bold, with round bowls in the 8 |
| Letters that fill the tile | In B, the letters are 57% of the height of the key. In B1, they are 39% (256 px). |
| A thick frame in a frame | In B1, the white frame is 8 of 256 units (B: 16) |
| A bevel | No variant has a bevel |

## 2. The key of the fn8 app

- Picture: `design/v2/screenshots/library-empty-dark.png` and `library-empty-light.png` (the owner approved this screen)
- CSS (text): `.keycap--hero` in `ui/src/styles/components.css`, `--font-display` in `ui/src/styles/tokens.css`
- What it is: a key of 128 x 96 px with a frame of 2 px and a bottom edge of 8 px. "F8" is in Cascadia Mono, weight 700, 40 px. The capital letters of that font are 0.69 of the font size high (my measurement of the F: 693 of 1000 units). Thus the letters are 28 px high: 29% of the height of the key.

What makes it look modern: smooth letters in the typeface of the app, a thin frame, and much free space around the letters.

| Took | Where |
|---|---|
| The typeface and the weight | B1 to B7: `CascadiaMono.ttf`, weight 700, for 48 and 256 px. The 16, 24 and 32 px letters are drawn by hand after this typeface. |
| The bottom edge is 4 times as thick as the frame | B1 at 256 px: frame 8, bottom edge 32 |
| Free space around the letters | B1: the letters are 39% of the height of the key |
| A key that is less high than wide | B5 only (second sheet) |

| Rejected | Reason |
|---|---|
| Letters at 29% of the height of the key | At 16 px that is 4 px. "F8" is then not readable. An icon needs larger letters than a screen of the app. |
| The wide key for the main variants | A square key uses all pixels of the icon area. See B5 for the wide key. |

## 3. Windows Terminal: a current Microsoft icon in gray tones

- Folder: https://github.com/microsoft/terminal/tree/main/res/terminal
- Vector master (text and picture): `Terminal.svg`
- Small sizes (pictures, also 8 times larger): `images/Square44x44Logo.targetsize-16.png`, `-24.png`, `-48.png`, `-256.png`, and `-16_contrast-black.png`
- What it is: a dark window with a prompt and a cursor. The title bar has 3 flat gray tones (#CCCCCC, #999999, #666666). The body has a slight gradient from the top to the bottom. The corners have a radius of 2 units on the 48-unit grid.

What makes it look modern:

1. Depth comes from 3 or 4 flat tones, not from a bevel.
2. The marks are few and large, with free space around them.
3. The 16 px picture is its own drawing. Its marks are on whole pixels, and the 3 tones of the title bar stay.
4. The high-contrast picture is black and white with no gradient.

| Took | Where |
|---|---|
| Depth from flat tones in steps | B2 (white rim, gray side), B6 (dark gray face, gray side) |
| A slight gradient on the dark face, from the top left | B4 only |
| A radius of 2 px at 48 px | B4 only |
| A separate drawing for each small size, tones kept | `FIT` and `PIXEL_LETTERS` in `make_modern.py`: 16, 24 and 32 px |

| Rejected | Reason |
|---|---|
| The prompt and the cursor | The owner compared D to G and did not choose a terminal sign |
| Soft shadows below the marks (a blur in the SVG) | "clean sharp edges". No variant has a blur. |
| Round corners and a gradient in B1, B2, B3 | The owner wants square corners. B4 shows the limit on purpose. |

The guideline that this icon follows (text, read again): https://learn.microsoft.com/en-us/windows/apps/design/style/iconography/app-icon-design. Quotes that I used: "use a 2px radius at 48x48", "Gradients should be subtle", "Icons are composed of flat objects sitting on top of the layers below it", "Icons should be drawn with a straight-on perspective", "Avoid gradients in high contrast icons".

## 4. Fluent Emoji, "Keycap 8": the key cap of Microsoft

- Folder: https://github.com/microsoft/fluentui-emoji/tree/main/assets/Keycap%208 (MIT license)
- Pictures: `Flat/keycap_8_flat.svg`, `High Contrast/keycap_8_high_contrast.svg`, `3D/keycap_8_3d.png`
- What it is: a key with one bold "8". The key is 28 of 32 units wide. The 8 is 16.4 units high (my measurement in the path): 59% of the key for one character. The 8 has 2 round bowls, and the top bowl is smaller than the bottom bowl.

What makes it look modern: one smooth bold character, free space on each side, no frame in the flat picture. The high-contrast picture is a black outline with a black 8: it works without a color.

| Took | Where |
|---|---|
| A smooth bold 8 with round bowls | B1 to B7 |
| Free space at each side of the characters | B1: about 30 of 192 units at each side of "F8" on the face (256 px) |
| Black and white is enough for a key | B1, B3, B5, B7 |

| Rejected | Reason |
|---|---|
| The large corner radius (4 of 32 units) | Square corners |
| The blue color, the gloss of the 3D picture | No hue, no gradient (B4 has a slight gradient on purpose) |

## 5. Xelu, "Free Controller and Key Prompts": the F8 key

- Repo: https://github.com/DJLink/Xelu_Free_Controller-Key_Prompts (CC0, from https://thoseawesomeguys.com/prompts/)
- Pictures: `Keyboard & Mouse/Dark/F8_Key_Dark.png`, `Keyboard & Mouse/Light/F8_Key_Light.png`
- What it is: a key from above. A top face is in a base. The dark key has 4 gray tones (my count of the largest areas: 29, 53, 89 and 105 of 255) and light letters (205). "F8" is a smooth bold sans-serif at about 30% of the height of the key.

What makes it look modern: the key is an object with a top face and sides, and the picture has flat tones only. No gloss.

| Took | Where |
|---|---|
| A top face and a visible side in a different tone | B2, B6 |
| The side is a flat band | B2, B6: one band below the face, 32 of 256 units |

| Rejected | Reason |
|---|---|
| A side at each of the 4 edges | It needs 4 more tones and 2 more pixels at each edge. At 16 px no room stays for "F8". The light comes from above, so only the front side shows. |
| Round corners, soft edges | Square corners, whole pixels |

## 6. Tabler Icons, "square-f8", the filled style

- File (picture): https://raw.githubusercontent.com/tabler/tabler-icons/main/icons/filled/square-f8.svg (MIT license)
- What it is: a solid dark tile, 20 of 24 units wide, with "F8" as a cut. The letters are 8 units high: 40% of the tile. The lines are 2 units wide with round ends.

What makes it look modern: small letters in the middle of a dark tile, and lines of one width.

| Took | Where |
|---|---|
| Letters at about 40% of the height of the tile | B1: 39% |

| Rejected | Reason |
|---|---|
| Round corners (the path has arcs), round line ends | Square corners |
| A tile without a frame | Without the white frame and the thick bottom edge, it is not the key of the app. B6 shows a key without the white frame. |

## 7. Neobrutalism components: the hard shadow

- Repo: https://github.com/ekmas/neobrutalism-components, site https://www.neobrutalism.dev/ (text: I read the style sheet and the page text. I saw no picture of the page.)
- Style sheet at commit `55a0e8d9`, `src/styling/globals.css`: `--box-shadow-x: 4px; --box-shadow-y: 4px;` and `--shadow: var(--box-shadow-x) var(--box-shadow-y) 0px 0px var(--border);` with `--border` black.
- What it is: a web style of the years 2023 to 2025. Each control has a black border and a black shadow at an offset of 4 px to the right and down. The blur of the shadow is 0.

What makes it look modern: the shadow is a second flat shape, not a soft glow. The outline of a control is then not a plain rectangle.

| Took | Where |
|---|---|
| A hard shadow to the right and down, blur 0 | B3 (a black shadow with a white line), B7 (a white slab with a black edge) |
| The offset is small: 4 px for a control of about 40 px | B3 and B7: 16 of 256 units, 2 px at 16 to 32 px |

| Rejected | Reason |
|---|---|
| `--border-radius: 5px` | Square corners |
| Color fills | No hue |

B3 stays as the brief describes it. This reference gave the same idea, and I found no stronger one. The second sheet has B7: the same offset with a solid white slab.

## 8. Also examined, nothing taken

One-color marks of current apps in the Simple Icons collection (pictures): Cursor, Ghostty, Raycast and Warp (`https://raw.githubusercontent.com/simple-icons/simple-icons/develop/icons/<name>.svg`). Each mark is an abstract shape or a terminal sign. The owner asked for "F8" and did not choose a terminal sign.

## 9. Letters and the font license

- Font: Cascadia Mono, the file `CascadiaMono.ttf` that Windows 11 installs (a variable font, weight 200 to 700). `make_modern.py` uses weight 700.
- License: SIL Open Font License 1.1, https://github.com/microsoft/cascadia-code/blob/main/LICENSE
- `make_modern.py` reads the installed font file and draws "F8" for 48 and 256 px. The repo has no copy of the font and no outline data. The pictures are not under the font license.
- The letters for 16, 24 and 32 px are drawn by hand in `PIXEL_LETTERS`. I looked at the font at 1000 px (the F: an upright line of 129 units, the middle line shorter than the top line; the 8: 2 round bowls) and drew the same construction on the pixel grid.
