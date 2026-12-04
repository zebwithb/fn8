# fn8 UI v2: references

Checked 2026-12-04. I read each page below. "Picture" means that I also opened the picture and looked at it. I copied no asset, no icon, no text and no code. The game pictures in the mockups are CSS gradients.

Not examined: a running copy of Medal, Warp, Ghostty or Windows Terminal. The owner's desktop must stay quiet, so I started no app. The findings come from vendor pages and their pictures.

The owner's direction for this version, in the owner's words:

- "a sleek black and white, modern terminal like vibes (clean sharp edges -> no rounded edges) to have a clipping library like medal, editor etc."
- "Make it more minimalist [...] it's way too verboses, and also explanation can be solved with little symbols or helps symbols or whatever :) -> need to make it much more concise"

## 1. Medal: library, filters, multi-select

- Page: https://support.medal.tv/support/solutions/articles/48001164598-how-to-manage-clips-on-medal
- Picture, filter bar: https://s3.amazonaws.com/cdn.freshdesk.com/data/helpdesk/attachments/production/48391334549/original/3uwn-97YHGKclzMxboamXz4_s8E62dQSpw.png?1759844833
- Picture, selected clip and selection bar: https://s3.amazonaws.com/cdn.freshdesk.com/data/helpdesk/attachments/production/48391334593/original/q3GasiB5vS4MoZ8MgY_USjAgsvtQpcN8hw.png?1759844856
- What it is: a dark grid of large clip cards. A card has a thumbnail with the length at the bottom right ("1:00"), a title, and one line with game icon, "On Device", size ("99 MB") and age. A circle at the top left of the thumbnail selects the clip. A selected clip has a check in the circle and a light frame. When a clip is selected, the filter bar becomes an action bar (sync, link, album, montage, delete). Ctrl+A selects the last 50 clips. Shift+click selects a range. A search bar finds games, titles and hashtags. The top bar shows key caps next to actions ("F8 Clip 5m").

| Took | Where in fn8 |
|---|---|
| A grid of large thumbnails with the length on the picture | Clip card |
| A select mark at the top left of the thumbnail. It shows on hover. | Select box on the card |
| A frame around a selected clip | 2 px frame in the text color |
| The toolbar changes into an action bar while clips are selected | Selection toolbar |
| Ctrl+A and Shift+click | Multi-select keys |
| Search by title and game | Search field |
| The size is on the card | Size badge. fn8 adds the limit and the verdict: `18.4/20 MB` with a check mark. |

| Rejected | Reason |
|---|---|
| 6 filter menus with icons only | fn8 has one filter: the game list at the left, with text and counts. |
| Left rail with Home, Albums, Friends | fn8 has 2 destinations: Library and Settings. |
| "Create Link", cloud sync, albums, people, hashtags, Premium marks | No upload, no account, no upsell (COMMON.md). |
| Selection in yellow | fn8 has no hue. The selection is a white frame and an inverse select box. |
| Rounded cards | The owner wants square corners. |
| The size with no limit ("99 MB") | The user cannot see if Discord takes the clip. |

## 2. Medal: clip viewer and editor

- Page: https://support.medal.tv/support/solutions/articles/48001275437-medal-s-advanced-video-editor
- Picture, clip viewer: https://s3.amazonaws.com/cdn.freshdesk.com/data/helpdesk/attachments/production/48396449341/original/WSpUIBA8fdZXGWBurGL1nlQvDOtWDDW8Fg.png?1763755087
- Picture, editor: https://s3.amazonaws.com/cdn.freshdesk.com/data/helpdesk/attachments/production/48396278075/original/v4tEDl4hIruwXOurBPdeYWYJbKBPUe2gqg.png?1763652021
- What it is: the editor has the player at the top, a transport row ("00:00.0 / 00:24.6"), a ruler with a label each 2 s, and one filmstrip track with a white frame and 2 handles. A panel at the right has groups (Audio, Playback Speed, Freeze Frame). The render settings (resolution, FPS, bitrate target 10 to 25 Mbps) are behind a gear icon. One green button "Render video" is at the top right. The left rail has 8 tools (Text, Elements, VFX, Transitions and more). The clip viewer shows a line of key hints below the player ("Use arrows to navigate between clips. DEL to delete.").

| Took | Where in fn8 |
|---|---|
| Player above one filmstrip with a frame and 2 handles | Editor timeline |
| Ruler with time labels above the filmstrip | Ruler: a tick each second, a label each 10 s |
| Time as "current / total" with tenths | `0:23.4 / 1:00.0` |
| A panel at the right for the output | Export panel |
| One strong button for the main action | `Export` (inverse) |

| Rejected | Reason |
|---|---|
| The render settings behind a gear | The size is the main fact for Discord. fn8 shows the 4 targets and the predicted size at all times. |
| A bitrate in Mbps as the size control | The user must compute the size. fn8 has `Fit 20 MB` and `Fit 50 MB`. |
| Text, effects, transitions, music, speed, freeze frame | Outside the job "clip under 50 MB for Discord". The page also says that this editor needs much memory. |
| A sentence of key hints below the player | The owner wants no sentences. Keys are in the `Keys` list and next to the 2 main buttons. |

## 3. Medal: origin of the product

- Page (case study of Medal's first designer, 2017 to 2020): https://sadok.mx/projects/medal/
- I read the text. I did not open its pictures.
- Quote: "When something great happens, they press `F8`, and Medal saves the last 15 seconds, uploads it to the cloud, and creates a link".

| Took | Where in fn8 |
|---|---|
| One key, no editing, no configuration | F8 is the product. The empty library shows one large F8 key. |

| Rejected | Reason |
|---|---|
| Upload and a link | fn8 puts the file on the clipboard. |
| Feeds, profiles, badges, mascot | Not in the product. |

## 4. Warp: blocks

- Page: https://docs.warp.dev/terminal/blocks/
- Picture: https://docs.warp.dev/_astro/annotated_blocks-1.CLvjDB1C_bRTPh.webp?dpl=dpl_En2eNUQjuLPujspgKt6LQgrjCD9i
- What it is: a terminal that puts each command and its output into one block with square corners. The selected block has a thin frame. A menu with 3 dots at the top right of the block has Copy Command, Copy Output, Share. All text is monospace. The background is almost black.

| Took | Where in fn8 |
|---|---|
| One block for one item, a thin frame for the selected item | Clip card, selected target, selected choice |
| Secondary actions behind a 3-dot menu on the block | `More` on a card and in the editor header |
| Copy as the first action of a block | `Copy` is the one button on a card |
| Monospace for all text, almost black background | Type and color tokens |

| Rejected | Reason |
|---|---|
| The colored frame and the colored prompt | fn8 has no hue. |
| Rounded window and rounded menu | Square corners. |

## 5. Ghostty

- Page: https://ghostty.org/docs/features (text only)
- What it is: a terminal with the goal "look, feel, and behave like a purpose-built native application on each platform". It uses native tabs and splits "as opposed to custom-drawn text".

| Took | Where in fn8 |
|---|---|
| Modern and native, not retro | fn8 keeps the native Windows title bar. No scan lines, no green text, no CRT effects, no ASCII art frames. |
| Themes follow the system dark or light mode | Theme: Dark, Light, System |

| Rejected | Reason |
|---|---|
| Hundreds of themes | fn8 has 2: black and white. |

## 6. Windows Terminal and Cascadia Mono

- Page: https://learn.microsoft.com/en-us/windows/terminal/cascadia-code
- Facts: "Windows Terminal ships with Cascadia Code and Cascadia Mono in its package and uses Cascadia Mono by default." Cascadia Mono has no ligatures. The license is the SIL Open Font License.
- Found on this PC (Windows 11, build 26200): `C:\Windows\Fonts\CascadiaMono.ttf` and `consola.ttf`.

| Took | Where in fn8 |
|---|---|
| Cascadia Mono as the one font | `--font-mono: "Cascadia Mono", Consolas, monospace`. fn8 bundles no font file. |
| No ligatures | `font-variant-ligatures: none` |

| Rejected | Reason |
|---|---|
| Cascadia Code (ligatures) | A ligature can change how a path or a file name looks. |
| A bundled font | Two system fonts are enough. If a later version bundles Cascadia Mono, its license permits that. |

Measured in headless Chromium: Cascadia Mono contains the check mark and the arrows, but Consolas does not. Thus each symbol in the UI is an inline SVG path with straight lines, not a character. `check.py` permits only 2 characters outside ASCII: `·` and `…`.

## 7. shadcn "Mono" preset

- Page: https://www.shadcn.io/theme/mono
- Picture: https://www.shadcn.io/og/themes/mono.jpg?v=39639feb
- What it is: a preset with Geist Mono for all text, radius "None", and only neutral grays. The palette has background 0.145 and foreground 0.985 (dark), a primary that is the inverse of the background, and borders with low contrast. The page says: "A monospace font gives every letter the same width, which looks deliberate in labels, tables and code but makes long paragraphs read wider and slower." The picture shows a white button outline next to a black filled button.

| Took | Where in fn8 |
|---|---|
| The primary action is the inverse of the surface | `--inv` and `--on-inv`: white on black in dark, black on white in light |
| A decorative border with low contrast, a control border with more | `--stroke` and `--stroke-control` (3:1 or more) |
| Monospace is good for labels and data, bad for paragraphs | fn8 has no paragraph: labels of 1 to 3 words, and data |

| Rejected | Reason |
|---|---|
| Near-black `0.145` background and near-white `0.985` | The owner asked for black and white. `--bg` is `#000000` in dark and `#ffffff` in light. |
| A red "destructive" color | No hue. Delete has an undo, so it needs no alarm color. |
| The rounded frame in the promotion picture | Square corners on each element. |

## 8. Ballmac "Terminal" preset

- Page: https://ui.ballmac.com/presets/terminal (text only)
- What it is: "No colour at all: square corners, strong outlines and JetBrains Mono for everything." Its border setting "Strong" says "Outlines reach 3:1 contrast". Its motion preset is "Snappy: fast, tight, almost instant".

| Took | Where in fn8 |
|---|---|
| Strong outlines with 3:1 contrast | `--stroke-control`, checked in `check.py` |
| Almost instant motion | Hover, press, menus and screens change in 0 ms. Only a progress bar moves. |

| Rejected | Reason |
|---|---|
| JetBrains Mono | It is not on Windows. fn8 would have to bundle it. |

## 9. Berkeley Mono (U.S. Graphics Company)

- Page: https://usgraphics.com/products/berkeley-mono (text. The pictures are SVG files that my reader cannot show.)
- What it is: a monospace font "for professionals" that people use for a whole UI. The page says "It's boring. It's good." and shows data tables, a file list and box drawing characters.

| Took | Where in fn8 |
|---|---|
| A whole product UI in one monospace font, with tables of data | Settings rows, key list, export targets |
| Calm and plain as the goal | No decoration, no shadow, no gradient in the UI |

| Rejected | Reason |
|---|---|
| The font itself | It has a commercial license, and the page says that open-source apps cannot use it. |
| Box drawing characters for frames | CSS borders are sharp at each scale. Characters leave gaps between lines. |

## 10. Windows 11: square window corners

- Page: https://learn.microsoft.com/en-us/windows/win32/api/dwmapi/ne-dwmapi-dwm_window_corner_preference
- Page: https://learn.microsoft.com/en-us/windows/win32/api/dwmapi/ne-dwmapi-dwmwindowattribute
- Facts: Windows 11 rounds the corners of a window. `DWMWA_WINDOW_CORNER_PREFERENCE` (33) with `DWMWCP_DONOTROUND` (1) gives square corners, from build 22000. `DWMWA_USE_IMMERSIVE_DARK_MODE` (20) gives a dark title bar. `DWMWA_CAPTION_COLOR` and `DWMWA_BORDER_COLOR` set the colors.

| Took | Where in fn8 |
|---|---|
| `DWMWCP_DONOTROUND` | The fn8 window has square corners (spec section 3.1) |
| Caption color and dark mode | The title bar is black in the dark theme and white in the light theme |

## 11. Discord: limits (checked again)

- Page: https://support.discord.com/hc/en-us/articles/25444343291031-File-Attachments-FAQ (updated 2026-09-30)
- Facts: "For non-Nitro subscribers, the maximum file upload is 20MB." "Nitro Basic offers 50MB and Nitro offers up to 1GB." Discord checks the size before compression. Several files in one message show as a mosaic.

| Took | Where in fn8 |
|---|---|
| 20 MB and 50 MB stay correct | `Fit 20 MB`, `Fit 50 MB`, first run step 2 |
| Several files in one message | Multi-select `Copy` puts all selected files on the clipboard |

## 12. What stays from WP-D1

`design/references.md` (WP-D1) stays valid for behavior: Steam Game Recording (targets, predicted size before export), NVIDIA App (the state is always visible), Windows guidance for the tray and for menus. This version changes the look and the text, not those decisions.
