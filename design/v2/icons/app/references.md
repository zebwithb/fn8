# fn8 app icon: references

Checked 2026-12-05. I read each page below. "Picture" means that I also opened the picture and looked at it. I copied no asset, no icon, no path data and no font. Each shape of the fn8 icon is a rectangle that `make_app_icon.py` draws.

Not examined: an installed copy of an app. The owner's desktop must stay quiet, so I started no app. For the brand marks in section 2, I opened the one-color redrawings in the Simple Icons collection, not files from the brand owners.

The owner's direction, in the owner's words:

- "also the icon should be a clean looking F8"
- "I always press the f8 key to clip"
- "a sleek black and white, modern terminal like vibes (clean sharp edges -> no rounded edges)"
- "Make it more minimalist"

## 1. Windows 11 icon guidelines

### 1.1 Design guidelines for Windows app icons

- Page: https://learn.microsoft.com/en-us/windows/apps/design/style/iconography/app-icon-design
- Picture, icon grid: https://learn.microsoft.com/en-us/windows/apps/design/iconography/images/icon-design-grid.png
- Picture, high contrast: https://learn.microsoft.com/en-us/windows/apps/design/iconography/images/high-contrast-light-dark.png
- What it is: the rules for the shape, the color and the contrast of an app icon. The grid is 48 x 48. In the grid picture, the square shape is 42 of the 48 units wide (my measurement in the picture). The page says: "Make sure at least half of your icon passes a 3.0:1 contrast ratio on light and dark theme." It says about high contrast icons: "black and white", "a solid fill and line", "Avoid gradients".

| Took | Where in the fn8 icon |
|---|---|
| A view from the front, flat layers, few shapes | Each variant has 2 or 3 flat layers |
| A square shape that is smaller than the icon area (42 of 48) | From 24 px up, the square of A and B has an empty margin of 1/16 of the icon width at each side |
| Contrast on a light and on a dark theme with one file | Each variant has white parts and black parts. Black on white is 21:1. |
| Black and white, solid fill and line, no gradient | The full design |

| Rejected | Reason |
|---|---|
| "use soft or rounded corners" (a 2 px radius at 48 px) | The owner wants square corners. |
| "Icons should not include typography" | The owner asked for "F8". The key is the name of the app. |
| Color palettes, gradients, drop shadows | The owner wants black and white, and no glow. |
| An abstract metaphor (a camera, a film strip) | The owner asked for the 2 characters. |

### 1.2 Construct your Windows app's icon

- Page: https://learn.microsoft.com/en-us/windows/apps/design/style/iconography/app-icon-construction
- Picture, icon locations: https://learn.microsoft.com/en-us/windows/apps/design/iconography/images/win-11-icon-locations.png
- What it is: the sizes that Windows 11 shows. Title bar and system tray: 16, 20, 24 and 32 px at 100%, 125%, 150% and 200% scale. Taskbar: 24, 30, 36 and 48 px. Start pins: 32, 40, 48 and 64 px. The page says: "it will look for an exact size match first. If there is no exact match it will look for the next size above and scale down." The minimum set is 16, 24, 32, 48 and 256 px.
- Measured on 2026-12-06: the taskbar shows these sizes, but it does not take the picture of that size from the ICO. It takes the large icon (32 px at 100% scale) and resizes it. See README.md, "Where Windows shows which picture".

| Took | Where in the fn8 icon |
|---|---|
| Windows uses an image with the exact size if the file has it | The ICO has 8 images. Each image has its own drawing in whole pixels. |
| The small sizes are the title bar and the taskbar | 16, 20, 24 and 32 px are drawn by hand |
| A 256 px image, so that Windows scales down only | The ICO has a 256 px image |

| Rejected | Reason |
|---|---|
| "Icons look best with a transparent background" | Variants A and B are a square on purpose: the 4 tray icons are squares. Variant C has a transparent background. |
| Separate files for the light and the dark theme (MSIX) | fn8 has no package. The owner said: "let's worry about official stuff later." One file works on the 2 themes. |
| Images for 30 and 36 px | The work package fixes the 8 sizes. See "Limits" in README.md. |

### 1.3 Icons (Win32 design basics)

- Page: https://learn.microsoft.com/en-us/windows/win32/uxguide/vis-icons
- What it is: the Windows 7 guide for ICO files. It is old, but the notes about small sizes are still correct. Quotes: "Simply scaling down from the 256x256 size does not work." "the smaller the icon the more you need to exaggerate the defining details." "Only a 32-bit copy of the 256x256 pixel image should be included, and only the 256x256 pixel image should be compressed". "for a more crisp version, add a 40x40 to .ico file."

| Took | Where in the fn8 icon |
|---|---|
| A separate drawing for each small size | `pixels/*.txt`, 4 sizes for each variant |
| Larger details at small sizes | At 16 and 20 px the square fills the full icon. At 16 px the letters fill 10 of the 14 rows of the square. |
| The 256 px image is a PNG, the other images are bitmaps | `ico_file()` |
| A 40 px image | The ICO has it |

| Rejected | Reason |
|---|---|
| Perspective, light source, shadows, gradients (the Aero style) | Not black and white, not flat. |
| 8-bit and 4-bit copies of each image | The work package asks for 32-bit images only. |
| "Avoid using letters" | See 1.1. |

## 2. Monochrome marks with square shapes

### 2.1 Unsplash

- File: https://raw.githubusercontent.com/simple-icons/simple-icons/develop/icons/unsplash.svg (picture)
- What it is: one color, 2 shapes. The path has horizontal and vertical lines only.

| Took | Where in the fn8 icon |
|---|---|
| A mark that has only rectangles stays sharp at each size | Each letter is a group of rectangles: 3 for the F, 7 for the 8 |

| Rejected | Reason |
|---|---|
| A picture of an object (a camera) | The owner asked for "F8". |

### 2.2 npm

- File: https://raw.githubusercontent.com/simple-icons/simple-icons/develop/icons/npm.svg (picture)
- What it is: a solid square with a letter shape inside. The letter has straight lines of one width. The hole of the letter is a rectangle.

| Took | Where in the fn8 icon |
|---|---|
| Letters from straight lines of one width in a solid square | Variant A |
| A rectangle as the hole of a letter | The 2 holes of the 8 |

| Rejected | Reason |
|---|---|
| The red color of the brand | No hue. |
| The small radius at the corners of the square in this file | Square corners. |

### 2.3 Notion

- File: https://raw.githubusercontent.com/simple-icons/simple-icons/develop/icons/notion.svg (picture)
- What it is: a white box with a black outline and a black letter N.

| Took | Where in the fn8 icon |
|---|---|
| A white fill with a black outline shows on a dark and on a light background | Each variant: white parts with a black edge. The fn8 tray icons have the same construction. |

| Rejected | Reason |
|---|---|
| The box in perspective | A view from the front is sharper at 16 px. |
| A serif letter with slanted and curved lines | Straight lines only. |

## 3. Key cap icons

### 3.1 Tabler Icons, "square-f8"

- File: https://raw.githubusercontent.com/tabler/tabler-icons/main/icons/outline/square-f8.svg (picture). MIT license.
- What it is: an icon for the F8 key on a 24 x 24 grid. A square outline, with "F8" inside in lines that are 2 units wide. The F is narrower than the 8. The letters are 6 units high, a third of the square.

| Took | Where in the fn8 icon |
|---|---|
| "F8 in a square" is a known sign for the key | Variants A and B |
| An F that is narrower than the 8 | The F is 2 units narrower than the 8 in each master |

| Rejected | Reason |
|---|---|
| Round corners (the path has arcs), round line ends | Square corners. |
| An 8 from arcs | The fn8 8 is 2 square loops. A cut at each side of the middle keeps it different from a B and from a 0. |
| Thin letters (2 of 24 units) | At 16 px they are 1.3 px wide, thus soft. fn8 uses 2 px at 16 px in variants A and C. |

### 3.2 Kenney, "Input Prompts" and "Input Prompts Pixel 1-Bit"

- Page: https://kenney.nl/assets/input-prompts. CC0 license.
- Picture, keyboard and mouse: https://kenney.nl/media/pages/assets/input-prompts/f48afcd2a1-1777890401/preview-keyboard-mouse.png
- Page: https://kenney.nl/assets/input-prompts-pixel-1-bit (16 x 16 px icons)
- Picture: https://kenney.nl/media/pages/assets/input-prompts-pixel-1-bit/0f76a6644b-1707056476/preview.png
- What it is: key icons for games. Each key has 2 styles: a solid white cap with a dark character, and an outline cap with a white character. The keys F1 to F12 have 2 or 3 characters in one cap, also at 16 px.

| Took | Where in the fn8 icon |
|---|---|
| The 2 styles of one key: solid and outline | Variant A is the solid style. Variant B is the outline style. |
| 2 characters fit in a 16 px cap only with thin lines and no other detail | The 16 px drawings have letters and edges only |

| Rejected | Reason |
|---|---|
| Rounded caps | Square corners. |
| Caps in perspective with a visible side | Variant B shows the side of the key as a thick bottom edge only. |

### 3.3 The F8 key in the fn8 app

- Picture: `design/v2/screenshots/library-empty-dark.png` (the empty library of design v2, which the owner approved)
- What it is: a black key with a white frame, a thick bottom edge and a bold "F8".

| Took | Where in the fn8 icon |
|---|---|
| The same key as an icon | Variant B |

## 4. Letters

The icon uses no font. I drew the "F" and the "8" as rectangles. Thus there is no font license and each edge is on a whole pixel.

I read the page of one pixel font with the SIL Open Font License, Departure Mono (https://departuremono.com/). I read the description only and did not open its pictures. I did not use it. The 2 characters are 10 rectangles, and a font is not necessary for that.
