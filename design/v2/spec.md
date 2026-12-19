# fn8 UI v2: what changes against `design/spec.md`

Status: WP-D3 result, 2026-12-04. Reader: WP-U2 (builds the UI) and the owner.

`design/spec.md` (WP-D1) stays the behavior spec: states, flows, shortcuts, focus order, formats, the approved decisions. This document gives only the changes. If this document and `design/spec.md` disagree, this document is correct. All UI text of `design/spec.md` is replaced by the short text in section 10.

| File | Content |
|---|---|
| `design/v2/tokens.css` | Colors (black theme and white theme), type, sizes |
| `design/v2/components.css` | The styles of each component. Copy this file into the UI. |
| `design/v2/screens/*.html` | Static mockups at 1280 x 800. Open `design/v2/screens/index.html`. `build.py` writes them. |
| `design/v2/screens/components.html` | Each component state that the screen mockups do not show |
| `design/v2/screenshots/*.png` | Renders of each mockup, dark and light |
| `design/v2/icons/`, `assets/tray/*.ico` | Monochrome tray icons |
| `design/v2/icons/app/`, `assets/app/fn8.svg`, `crates/fn8-ui/icons/` | The F8 app icon (WP-D5): generator, variants, checks; `fn8.exe`, `fn8-update.exe` and `fn8-ui.exe` embed `crates/fn8-ui/icons/icon.ico` |
| `design/v2/references.md` | The references behind the decisions |
| `design/v2/check.py` | The checks (section 12) |

`screens/mock.css` and `screens/mock.js` are for the mockups only. Do not copy them into the product.

## 1. Rules of the look

1. Black and white only. Each color has R = G = B. There is no accent color.
2. Each corner is square. There is no radius token. An icon has straight lines only.
3. One font for all text: Cascadia Mono, then Consolas. Both come with Windows 11. fn8 bundles no font. Weights: 400 and 700.
4. Few words. A label has 1 to 3 words. A button has 1 or 2 words, or a symbol with an `aria-label`. A screen has no sentence.
5. An explanation is the tooltip of a help glyph (section 3.6). The tooltip is 1 sentence.
6. A state is a symbol, not a word (section 3.5).
7. Each screen shows its main action. Other actions are in a `More` menu or show on hover and on keyboard focus.
8. The style is a modern terminal: a grid, thin lines, text controls, key hints. It is not retro: no scan lines, no green text, no ASCII art.

The 4 signals that replace color:

| Signal | Meaning |
|---|---|
| Inverse fill (`--inv`, `--on-inv`) | The primary action. The active value of a switch or a segment. A clip that is over its limit. An error. |
| A frame in the text color | The selected item (card, target, choice) |
| A hatch | The part of a size that is over the limit. The range that `Save copy` uses. |
| A mark (a 20 px cell with a symbol) | A state: check, cross, triangle, exclamation mark, `i`, 3 squares |

## 2. Terms

| Term | Change |
|---|---|
| Editor | The new name of the Trim screen. `Edit` opens it. |
| Size badge | A rectangle, not a pill. Format `18.4/20 MB`, with no spaces around the slash. |
| Help glyph | The `?` cell next to a label. It holds the explanation. |
| Mark | The cell with a symbol that gives a state. |
| Keys list | The list of shortcuts of the screen. The `Keys` button opens it. |

## 3. Rules for all screens

### 3.1 Window

1. The window has square corners: set `DWMWA_WINDOW_CORNER_PREFERENCE` to `DWMWCP_DONOTROUND` on the window of `fn8-ui.exe`.
2. The native title bar stays. Set `DWMWA_USE_IMMERSIVE_DARK_MODE` to match the theme, and set `DWMWA_CAPTION_COLOR` to `--bg` (black or white).
3. Scroll bars are square, 10 px, gray on the background.

### 3.2 Top bar

Height 40 px. From left to right:

1. `fn8` in an inverse cell.
2. Two tabs: `Library` and `Settings`. The selected tab has bold text and a 2 px line below it. The key (Ctrl+1, Ctrl+,) is in the `title` and in the Keys list, not on the tab.
3. The recorder status: a symbol and data (section 3.3).
4. `Buffer` with a switch of 2 cells: `Off` and `On`. The cell of the current state is inverse. Section 17 adds the state `Auto`: the first cell reads `Auto` or `Off`.

The first run has `fn8` and `Setup` only.

### 3.3 Recorder status

The symbol has the same shape as the tray icon. The text on the screen is data only. The full text of `design/spec.md` section 3.3 is the `aria-label` and the `title` of the status.

| State | Symbol | Text on the screen | `aria-label` and `title` |
|---|---|---|---|
| Off | Empty square frame | `Off` | `Off. Starts when a game has focus.` |
| Buffering | Square frame with a solid square | `Valorant · 30 s · 20 MB` | `Buffering: Valorant, 30 s, 20 MB` |
| Saving | Solid square with a down arrow | `Saving` | `Saving clip` |
| Error | Solid triangle with an exclamation mark | `Status.error`, bold, for example `Encoder stopped` | `Error: Encoder stopped` |
| No pipe | Empty square frame | `Not running` and the button `Start` | `The recorder is not running` |

Section 17.4 adds the state `Auto` and the tag `Desktop`, and it changes the row `Off`.

### 3.4 Status bar

Each screen has a line of 28 px at the bottom:

1. The screen name in an inverse cell: `LIBRARY`, `SELECT`, `EDITOR`, `SETTINGS`, `SETUP`.
2. One data item. Library: the clip folder path. A click opens the folder (`aria-label="Open folder"`). Editor: the file name. Settings: `fn8` and the version. First run: `1/3`.
3. At the right: the button `Keys` with the hint `?`. It opens the Keys list of the screen (section 10.7). The key `?` also opens it. Esc closes it. The first run has no `Keys` button.

The footer of `design/spec.md` section 5.6 is gone. The clip count is in the game list. The storage is in the sidebar.

### 3.5 Symbols

fn8 uses no icon font. Each symbol is an inline SVG with one path on a 16 x 16 grid. A path has straight lines only (commands M, L, H, V, Z). The paths are in `build.py` (`ICONS`). A symbol takes the text color.

| Symbol | Use |
|---|---|
| Check | Fits. Done. Selected (in the select box). Copied. |
| Cross | Over the limit. Failed. Close. Remove a program. Clear the selection. |
| Triangle with exclamation mark | Recorder error. Error info bar. |
| Exclamation mark | Warning info bar (on a mid gray mark) |
| `i` | Info |
| 3 squares | `More` menu. Waiting (on a mark with a dashed frame). |
| Star, star outline | Favorite, not a favorite |
| Play triangle, speaker, left arrow, down triangle, plus, bin | Play, Mute, Back, Select, Add, Delete |

Only 2 characters outside ASCII are permitted in UI text: `·` and `…`. Both fonts contain them.

### 3.6 Help glyph

1. Markup: `<span class="help"><button class="help-glyph" type="button" aria-label="Help: Limit" aria-describedby="tip-1">?</button><span class="tip" role="tooltip" id="tip-1">…</span></span>`.
2. The tooltip is hidden. It shows while the pointer is on the glyph, and while the glyph has the focus (Tab, or a click). Esc hides it and keeps the focus.
3. The glyph is in the Tab order, after its label and before its control.
4. The tooltip opens below the glyph, left edges aligned. Use `help--end` near the right edge and `help--up` near the bottom edge. The product can use a popover that keeps the tooltip inside the window.
5. The tooltip has 1 sentence and 20 words or fewer.
6. A help glyph is not on a clip card and not in a menu.

### 3.7 Formats (changes to `design/spec.md` section 3.6)

| Value | Rule | Example |
|---|---|---|
| Size badge | Size, slash, limit, unit. No spaces around the slash. | `18.4/20 MB` |
| Storage | The same form | `3.2/50 GB` |
| Day header | The day in uppercase, then the clip count as a number | `TODAY 4`, `WED 2 DEC 4` |
| Card detail line | Game, middle dot, time of day | `Valorant · 21:30` |
| Over the limit by | Plus sign, amount, unit | `+1.3 MB` |

### 3.8 Size badge

1. Fits: a frame, a check mark, regular text. Hidden text for a screen reader: `Fits: `.
2. Over the limit: inverse fill, a cross, bold text. Hidden text: `Over the limit: `.
3. The 2 states differ by symbol, fill and weight. No hue is necessary.

### 3.9 Info bar

One line of 36 px: a mark, a title of 1 to 3 words, data (optional), a help glyph, and 1 or 2 buttons at the right. An error info bar has a frame in the text color. Section 10.5 gives each info bar.

### 3.10 Theme

1. Dark: black background (`#000000`), white inverse fill. Light: white background, black inverse fill.
2. The Theme setting keeps 3 values. The select shows `Dark`, `Light`, `System`. The field is `ui.theme`, which is in `fn8-types` now.

### 3.11 Motion

1. Hover, press, focus, selection, drag, initial load, scroll and the timeline (folds, workspace swap, panel tabs) have no animation (`--dur-instant: 0ms`).
2. Only the 7 state-change places of section 23.3 (places 1 to 6 and 8) move, using only compositor properties (`transform`, `opacity`, `clip-path`), the 8 `Quick` motion tokens of section 23.1, and zero idle loops.
3. Every animation is interruptible and never blocks input.
4. `prefers-reduced-motion: reduce` and `Motion: Off` (`ui.motion = false` in Settings > App) set all 5 animated duration tokens to `0ms`.
5. State lifetimes stay unchanged: 2 s for `Copied` and a new card (`--dur-confirm`), 4 s for a snackbar (`--dur-snackbar`), 8 s with `Undo` (`--dur-undo`), and 1 s for the tray flash (`--dur-tray-flash`).

## 4. Tray

The icons and the tooltips of `design/spec.md` section 4 stay. The menu and the clicks on the icon are those of section 21.8 (a proposal): they replace sections 4.2 and 4.3 of `design/spec.md`. The 4 icons are new. They keep the file names.

| State | File | Shape |
|---|---|---|
| Off | `assets/tray/off.ico` | An empty square frame |
| Buffering | `assets/tray/buffering.ico` | A square frame with a solid square in the center |
| Saving | `assets/tray/saving.ico` | A solid square with a down arrow |
| Error | `assets/tray/error.ico` | A solid triangle with an exclamation mark |

1. Each icon is white with a black edge. The white shape shows on a dark taskbar. The black edge and the black marks show on a light taskbar. No pixel has a hue.
2. Each ICO has 16, 20, 24 and 32 px images. Each size has its own drawing in whole pixels.
3. To make the icons again: `python design/v2/icons/make_icons.py` (tray) and `python design/v2/icons/app/make_app_icon.py [--variant A|B|C]` (app icon). Both give the same bytes on each run.
4. `design/icons/` (WP-D1) still has the old drawings. They are history.
5. Section 17.7 proposes a 5th icon, for the state `Auto`. It is a proposal: fn8 has no file for it.
6. Section 20.9 adds 1 line to the menu and 2 tooltips for the highlights. It adds no icon, and no state of the highlights changes the icon.
7. Section 21.8 gives the menu (9 items, no status text), the clicks on the icon, and 2 tooltips for a buffer that is on and gets no video. Section 21.9 gives the state that the tray and the window share. It adds no icon.

## 5. Library

Mockups: `library.html`, `library-select.html`, `library-search.html`, `library-empty.html`, `library-error.html`, `library-save-failed.html`, `library-over.html`.

Section 20.5 adds a second list, `Highlights`, with 2 tabs at the top of the sidebar, a label on the picture of a card, and `Keep`. With `Save highlights` off and no clip in that list, the library is as this section gives it.

### 5.1 Layout

1. Left: a sidebar of 208 px. It has the game list and the storage.
2. Right: a toolbar of 44 px, an info bar (only with an error or a warning), and the clip grid.
3. The grid uses `repeat(auto-fill, minmax(240px, 1fr))` with a 12 px gap. At 1280 px it has 4 columns.

### 5.2 Game list (replaces the filter chips)

1. The first row is `All games` with the total count. Then one row for each game, most clips first. The list scrolls. There is no `More` menu.
2. A click selects one game. The selected row has a 2 px bar at the left, a lighter fill and bold text.
3. Arrow keys move in the list. The list is one Tab stop.

### 5.3 Storage

1. With a cap: the label `STORAGE`, a help glyph, `3.2/50 GB` and a bar.
2. With no cap: the label, a help glyph and `0.0 GB`.

### 5.4 Toolbar

From left to right:

1. Search (new, section 5.7).
2. Sort (new): a select with `Newest`, `Oldest`, `Largest`, `Smallest`. `Newest` is selected when the window opens.
3. Favorites: a toggle button with a star and the count of favorites. `aria-label="Favorites only"`. It works together with the game and the search.
4. At the right, only while a search has text: found and total, for example `4/148`.

With the sort `Largest` or `Smallest`, the grid has no day headers.

### 5.5 Clip card

| Part | Content |
|---|---|
| Thumbnail | 16:9. The length is in a cell at the bottom right. |
| Select box | Top left. It shows on hover, on focus, and on each card while a clip is selected. |
| Star | Top right. A favorite shows it at all times. On hover and focus, each card shows it. A click changes the state. |
| `More` | Bottom left, on hover and focus. It opens the card menu. |
| Line 1 | The title. If the clip has no title: the game name. |
| Line 2 | With a title: `Valorant · 21:30`. With no title: `21:30`. |
| Size badge | Bottom left. Always visible. |
| Main button | Bottom right. Always visible. `Copy`, or `Fit` (inverse) for a clip over its limit. |

1. The buttons Rename and Delete are not on the card. They are in the `More` menu and on the keys F2 and Del.
2. `Fit` on a card has `aria-label="Fit 20 MB"` with the limit of the clip. It does the same as before (`design/spec.md` section 5.3).
3. Fit in progress: the card foot shows `62%`, a progress bar and `Cancel`.
4. A new clip has a 2 px frame in the text color for 2 s.
5. The card menu: `Copy`, `Edit`, `Select`, `Favorite` (or `Unfavorite`), `Rename`, `Folder`, separator, `Delete`. A clip over its limit has `Fit` as the first item. A clip with an edited version has also `Save as new` and `Original` (section 16.8). The item with the focus is inverse.

### 5.6 Multi-select (new)

`design/spec.md` section 11 said "not in version 1". It is in this version.

| Input | Result |
|---|---|
| Click on the select box, or Space | Selects the clip, or removes it from the selection |
| Ctrl+click on a card | The same |
| Shift+click, Shift+arrow | Selects the range from the last selected card |
| Ctrl+A | Selects each clip of the current filter |
| Esc, or the cross at the right of the toolbar | Clears the selection |
| Click on a card while a clip is selected | Changes the selection of that card. Enter still opens the editor. |

While 1 or more clips are selected:

1. A selected card has a 2 px frame, a lighter fill and an inverse select box with a check mark. It has `aria-selected="true"`.
2. The toolbar becomes the selection toolbar. The status bar shows `SELECT`.
3. The selection toolbar, from left to right: `3 selected` (inverse), the total size (`86.8 MB`), an over badge with the count of clips over their limit (only if there is one), `Copy`, Favorite (star), `Fit`, Delete (bin), and Clear (cross) at the right.

| Action | Key | Result |
|---|---|---|
| `Copy` | Ctrl+C | All selected files go to the clipboard in one `CF_HDROP`. Snackbar: `Copied` and the keys Ctrl+V. |
| Favorite | F | If a selected clip is not a favorite, all become favorites. If all are favorites, all are removed from the favorites. |
| `Fit` | | Exports each selected clip that is over its limit, one after the other, with the Fit target of its limit. Disabled if no selected clip is over its limit. It does not copy. |
| Delete | Del | All selected cards go away. One snackbar `Deleted` with `Undo` for 8 s. `Undo` and Ctrl+Z bring all of them back. |

A drag of a selected card drags all selected files.

### 5.7 Search (new)

`design/spec.md` section 11 said "not in version 1". It is in this version.

1. The field shows the key `/` and the placeholder `Search`. The keys `/` and Ctrl+F put the focus in the field.
2. The search looks in the title, the game name and the file name. It is not case-sensitive. The grid changes 150 ms after the last key.
3. The found text is inverse in line 1 and line 2 of the card.
4. Esc in the field removes the text. A second Esc moves the focus to the grid.
5. With no result: the mark `i`, the text `No match` and the button `Clear`.

### 5.8 Empty library

Centered: the large `F8` key, one line (`No clips yet` with a help glyph) and one button (`Test F8`). The sidebar shows `All games 0`. The 3 numbered steps of `design/spec.md` section 5.7 are gone.

### 5.9 Snackbar

Position and times stay. Content: a symbol, 1 or 2 words, keys or a badge, 1 button, and a cross to close it. Section 10.4 gives each snackbar.

## 6. Editor (the Trim screen)

Version 2.1 (WP-D4, 2026-12-04) adds 5 edits and the sound lanes. The owner asked: "in the editor is it possible to do more eidting, also seeing the spectograms like in fl studio to see the audio levels/activity through different audio tracks?" The owner then chose cuts, volume and mute for each track, speed, crop to 9:16, text, and waveforms (not spectrograms). Sections 6.1 to 6.3 and 6.5 to 6.7 changed. Sections 6.8 to 6.14 are new. The look of version 2 stays.

| Mockup | Content |
|---|---|
| `editor.html` | The 3 sound lanes. `Discord` is at -6 dB. `Mic` is muted. |
| `editor-cuts.html` | A split at the playhead, a removed part, the new length and the new predicted size |
| `editor-speed.html` | Cuts with speed: a part at 2x and a part at 0.5x |
| `editor-crop.html` | The 9:16 crop frame, the output format, and one text item with its bar in the text lane |
| `editor-mix.html` | An old clip: one `Mix` lane |
| `editor-over.html` | A clip that is over its limit, with no edit |
| `editor-edits-over.html` | Over the limit after an edit: a slow part makes the clip too long |
| `editor-exporting.html`, `editor-failed.html`, `editor-done.html` | The export states |
| `editor-keys.html` | The Keys list |

`components.html` shows the other states: the tools during an export, `Restore`, a lane at -12 dB and at +6 dB, a muted lane, a text item while the user types, and the crop frame at the left.

Section 18 adds the subtitles: the subtitle lane, the 2 tabs of the right panel (`Export` and `Subtitles`), and 16 editor mockups (section 18.2).

Section 22 adds the speakers: while the tab `Subtitles` shows a clip with subtitles, the timeline has one lane for each speaker, the video and the sound lanes are 1 thin row, and the tools row has the actions of the selected line (the workspace `Subtitles`, 17 editor mockups, section 22.2).

### 6.1 Layout

1. Header, 44 px: Back (arrow with the hint `Esc`), `Prev` with the hint `PgUp`, `Next` with the hint `PgDn`, the clip name as a button that starts an inline rename (section 24), one line of data (`Elden Ring · Thu 3 Dec, 23:05 · 1:00 · 1600 x 900 · 60 fps`), the size badge, `Copy` with the hint `Ctrl+C`, and `More`. The size badge and `Copy` show the version of the clip (section 16.5).
2. `More` opens: `Favorite` (or `Unfavorite`), `Rename`, `Folder`, `Quick cut` (section 16.7), `Reset edits`, separator, `Delete`. These actions are not buttons in the header.
3. Left, from top to bottom: the player, the transport row (28 px), the tools row (28 px), the timeline.
4. Right, 320 px: the export panel. Section 18.4 gives this panel 2 tabs: `Export` and `Subtitles`.
5. The timeline has a fixed height: 20 px for the ruler, 20 px for the text lane (only if the clip has a text item), 20 px for the subtitle lane (only if the clip has subtitles, section 18.6), 56 px for the video, 44 px for each sound lane, and 24 px for the times of the handles. The player gets the rest. In the workspace `Subtitles` (section 22.5), each speaker has a lane of 24 px in the place of the subtitle lane, and the video and the sound lanes are 1 row of 20 px.

The height of the player in a window of 1280 x 800 (measured in the mockups):

| Clip | Timeline | Player |
|---|---|---|
| 3 lanes | 232 px | 352 px |
| 3 lanes and a text lane | 252 px | 332 px |
| 1 lane (`Mix`) | 144 px | 440 px |
| 3 lanes and the subtitle lane | 252 px | 332 px |
| 1 lane (`Mix`) and the subtitle lane | 164 px | 420 px |
| Workspace `Subtitles`, 7 speakers | 232 px | 352 px |
| Workspace `Subtitles`, 2 speakers | 112 px | 472 px |
| Workspace `Subtitles`, 1 speaker | 88 px | 496 px |

### 6.2 Transport

From left to right: Play (symbol with the hint `Space`), the time (`0:23.4 / 1:00.0`), then at the right the length of the export (`34.0 s`), Mute (symbol with the hint `M`) and the volume slider.

1. The length of the export is the selection, less the removed parts, with the speed of each part. Its `title` gives the details, for example `Export: 41.0 s. Selection: 0:08.0 to 0:52.0. Removed: 6.0 s. Speed: 2 parts.`
2. Mute and the volume slider of this row change only what the user hears in the editor. They do not change the export. The lanes change the export (section 6.13).
3. The buttons `Set start` and `Set end` are gone. The keys I and O stay.

### 6.3 Timeline

The timeline is a stack of rows. Each row has a head at the left (176 px) and a body. All bodies have the same time axis, and the timeline always shows the whole clip. There is no zoom and no scroll bar.

| Row | Head | Body |
|---|---|---|
| Ruler | `TRACKS` and a help glyph | A tick for each second and a label for each 10 s |
| Text lane | `TEXT`, and the start and the length of the selected text item | One bar for each text item (section 6.12). The row shows only if the clip has a text item. |
| Subtitle lane | `SUBTITLES`, the tag `MIX` for an old clip, and the count of the lines | One bar for each line (section 18.6). The row shows only if the clip has subtitles. |
| Video | `VIDEO` | The filmstrip |
| Sound lane | The name, the peak level, the mute toggle, the volume | The waveform (section 6.13) |

The marks on the timeline:

1. The selection has 2 white handles of 12 px with a black grip line, at the video row. Each handle continues as a thin line through the lanes, because a trim also cuts the sound. The time of each handle is inverse, below the last lane.
2. A kept part has a white line above and below the video.
3. A range that the export drops is dark on the video and faded on the lanes. These ranges are: before the start handle, after the end handle, and each removed part.
4. The playhead crosses each row. It has a square at the top. The whole playhead (the square and the full line, a hit area of at least 9 px) can be grabbed and dragged (owner: "i want to be able to click on the whole pin", built in WP-U2F).
5. A split is a thin line through each row, with a short bar at the top (section 6.9). A split can be removed (owner: "'split' should be able to be removed", built in WP-U2F): a `✕` handle at its top on hover and focus; `Delete` or `Backspace` on a focused split; `S` on a split (the button reads `Join S`). A join keeps the part unless both parts were removed.
6. The range that `Quick cut` uses (section 16.7; before: `Save copy`) is a hatched bar of 5 px below the last lane. With cuts, each kept part has its own bar. The bar shows only while the item `Quick cut` has the pointer or the keyboard focus.
7. During an export the tools row and the timeline have 50% opacity, and their controls are disabled.

A click in a body moves the playhead. A drag of a handle changes the selection, as before.

Section 20.7 adds the highlights lane: the first lane below the ruler, with one diamond for each highlight of the clip. It shows only for a clip with a highlight.

Section 22.5 adds the speaker lanes of the workspace `Subtitles`, and the fold of a lane. In the tab `Export`, 2 lines that show at the same time have a bar of half the height in the subtitle lane (section 22.8, rule 10).

### 6.4 Targets

One row of 36 px for each target: the key (1 to 4), a square radio mark, the name, the size badge of the prediction. The detail lines (`Same quality`, the format) are gone: the format of the selected target is below the predicted size. The selected row has a frame and bold text. Target 1 has the name `Source` now (section 16.4), because `Original` is a button of the panel.

`Custom` selected: 3 fields show below the list: `Limit` (MB), `Height`, `FPS`.

`Smooth` (WP-U3, owner: "the smooth demo is nice"): one row below the targets (and below the custom fields): the label `SMOOTH`, a help glyph, and an Off/On switch. Off by default. On sets `smooth` in the edits of the clip: the export adds blended frames for fluid motion (`docs/research/smooth-motion.md`) and takes longer. Smooth is an edit, so `Save copy` is disabled while it is on (section 6.6), and `Copy` does not replace `Export`. The mockups do not show this row.

### 6.5 Predicted size

| Line | Fits | Over the limit |
|---|---|---|
| Label | `PREDICTED` | `PREDICTED` |
| Figure | `19.0` at 40 px, `/20 MB`, a check mark at the right | `21.3`, `/20 MB`, an inverse cross at the right |
| Bar | A solid fill up to the size. A tick at the limit. | A solid fill up to the limit, a tick, then a hatch up to the size. |
| Data | `1600 x 900 · 60 fps · 34.0 s` | `+1.3 MB` (inverse), the same data, and a help glyph |

The verdict sentence, the bitrate line and the warning info bar `Discord rejects files over 20 MB` are gone. The cross, the hatch and `+1.3 MB` say it. The help glyph gives the fix.

Each edit changes the prediction at once. The prediction uses the length of the export (section 6.2) and the size of the export picture (with a crop: `506 x 900`). Each target still gives a file that fits its limit. `Original` has no limit of its own, so it can go over the limit of the clip. Examples in the mockups:

| Mockup | Edits | Length | `Original` | `Fit 20 MB` |
|---|---|---|---|---|
| `editor.html` | Selection only | 34.0 s | `26.7/50 MB` | `19.0/20 MB`, `1600 x 900 · 60 fps` |
| `editor-cuts.html` | 6.0 s removed | 38.0 s | `29.8/50 MB` | `19.0/20 MB` |
| `editor-speed.html` | 6.0 s removed, 6.0 s at 2x, 6.0 s at 0.5x | 41.0 s | `32.2/50 MB` | `19.0/20 MB`, `1280 x 720 · 60 fps` |
| `editor-crop.html` | Crop 9:16 | 34.0 s | `8.8/50 MB`, `506 x 900 · 60 fps` | `8.8/20 MB` |
| `editor-edits-over.html` | The whole clip, 9.0 s at 0.5x | 69.0 s | `54.2/50 MB`, over by `+4.2 MB` | `19.0/20 MB` |

Over the limit after an edit looks the same as before: an inverse cross, the hatch, the amount. Only the tooltip changes: it names the edit and the fix (`Slow motion makes the clip longer, so use Fit 50 MB or remove 5.3 s.`).

Other notices of `design/spec.md` section 6.5 are info bars in the panel, between the predicted size and the buttons (section 10.5): `Low quality`, `30 fps`, `Already fits`, `Game running`, `Export failed`.

### 6.6 Actions

Section 16.4 replaces the first table: the buttons of the panel are `Save`, `Save as new` and `Original`. `Save copy` is the item `Quick cut` of the `More` menu, with the rules of the second table (section 16.7).

| Button | Rule |
|---|---|
| `Export` | The new name of `Export and copy`. Inverse, 36 px, hint `Ctrl+Enter`, and a help glyph. It still copies the new clip. It applies each edit. |
| `Copy` | Replaces `Export` when the target is `Original`, the selection is the whole clip, and the clip has no edit. Hint `Ctrl+C`. |
| `Save copy` | Hint `Ctrl+S` and a help glyph. On only for edits of cuts (`ClipEdits::is_cuts_only`). The tooltip has the computed range and size. |

`Save copy` does not encode the video. Thus:

| Edits of the clip | `Save copy` | Tooltip |
|---|---|---|
| None, and the selection is the whole clip | Disabled | `Move a handle first, because this is the whole clip.` |
| A selection | On | `Save copy is instant and keeps the quality, but cuts on whole seconds (0:12 to 0:46, 26.7 MB).` |
| Cuts | On. Each kept part starts on a whole second. | `Save copy is instant and keeps the quality, but each part starts on a whole second (29.8 MB).` |
| Speed, crop, text, subtitles, volume or mute of a track, or Smooth | Disabled | The edits of the clip that need a re-encode, for example `Speed, crop and text need Export, because Save copy does not encode the video.` The list uses the words `speed`, `crop`, `text`, `subtitles`, `track volume` and `Smooth`. |

### 6.7 Export states

| State | Panel content |
|---|---|
| Exporting | Targets at 50% opacity. Label `EXPORTING`, `62%` at 40 px, a progress bar, `21.1/34.0 s · 1600 x 900 · 60 fps`, and `Cancel`. The tools row and the timeline are locked (section 6.3). |
| Done | A check mark and `Copied` with a help glyph. The size badge of the new clip and the keys Ctrl+V. The file name. `Copy again` (has the focus) and `Folder`. At the bottom: `New export`. |
| Failed | The Ready content and the info bar `Export failed` with `Retry`. The edits stay. |

`Cancel` and a failed export change no edit and no file.

### 6.8 Edits: rules for all 5

Terms:

| Term | Meaning |
|---|---|
| Edit | A change that the export applies: the selection, a split, a removed part, a speed, the crop, a text item, the volume or mute of a track, the subtitles (section 18) |
| Split | A border between 2 parts |
| Part | The range between 2 splits, or between a split and a handle. With no split, the selection is 1 part. |
| Part at the playhead | The part that contains the playhead. If the playhead is on a split, it is the part at the right. |
| Lane | The row of one sound track |

Rules:

1. An edit never changes the clip file. fn8 stores the edits with the clip. When the user opens the clip again, the edits are there. The user loses no edit when the user leaves the editor, and there is no question. `Save` (section 16) is not necessary to keep the edits: it makes the edited version of the clip.
2. `Save as new` and `Quick cut` (before: `Export` and `Save copy`) make a new clip. The new clip has no edits. It has one sound track, so its editor shows one `Mix` lane.
3. `Reset edits` in the `More` menu removes all edits of the clip. `Undo` brings them back.
4. `Undo` (Ctrl+Z) takes back the last edit. Ctrl+Y does it again. The steps live until the user leaves the editor. `Undo` is disabled if there is no step.
5. The tools row, from left to right: `Split`, `Remove`, `SPEED` with 4 segments, `CROP` with 2 segments, `Text`, and `Undo` at the right. `Split`, `Remove` and `SPEED` apply to the part at the playhead. `SPEED` and `Remove` show the state of that part. In the workspace `Subtitles`, the row has the actions of the selected line and `Undo` (section 22.7). The keys of this rule work there too.
6. A tool is one action: a button or a key does the edit at once. There are no tool modes.
7. While the user types in a text item or in a field, a letter key types a letter. The edit keys are off.
8. The player shows the result of the edits: it skips a removed part, plays each part at its speed, shows the crop shades and the text items, and plays the mix of the lanes.

### 6.9 Cuts

1. `Split` (key S) makes a split at the playhead. The part at the playhead becomes 2 parts. Both parts keep its speed.
2. `Remove` (key X) removes the part at the playhead. The export drops this part and joins the parts around it.
3. On a removed part, the button is `Restore`. The key X brings the part back.
4. `Remove` is disabled when the clip has only 1 kept part. `Split` does nothing at less than 1 frame from a split or a handle.
5. To remove the middle of a clip: S at its start, S at its end, then X between them.
6. A removed part stays on the timeline and gets dark. A tag at its top left has a cross and its length (`6.0 s`). The timeline does not close the gap. Thus `Restore` is 1 key, and the lanes stay in line with the video.
7. A drag of a split moves it. A double-click on a split removes it: the 2 parts become 1 part with the speed and the state of the left part.
8. A cut applies to the video and to each track. A split line crosses each row.
9. The handles and the keys I and O work as before. A split outside the selection stays, and has no effect.

### 6.10 Speed

1. `SPEED` has 4 segments: `0.5x`, `1x`, `2x`, `4x`. A click sets the speed of the part at the playhead. The key `[` selects the next slower speed, and `]` the next faster speed.
2. For slow motion of one moment: S before it, S after it, then `[`.
3. A part with a speed other than 1x has a white band of 16 px along the top of its video, with the speed (`0.5x`). The `title` of the band gives the lengths: `0.5x: 6.0 s becomes 12.0 s`.
4. The timeline stays in clip time: the part keeps its width. The length of the export changes (section 6.2), and thus the predicted size.
5. The sound of the part follows the speed and keeps its pitch.
6. fn8 adds no pictures. A part at 0.5x from a clip of 60 fps shows 30 different pictures each second.
7. On a removed part, `SPEED` is disabled.
8. `0.25x` is not in this version: it gives 15 pictures each second. It can come with the result of WP-R2 (pictures between the frames).

### 6.11 Crop 9:16

1. `CROP` has 2 segments: `Full` (the whole picture) and `9:16` (the vertical format of TikTok and Shorts). The key C changes between them.
2. With `9:16`, the player shows the crop frame on the picture: a white frame with the full height of the picture. Its width is 9/16 of the height. The picture outside the frame is dark.
3. A new crop frame is in the center. A drag moves it left and right. With the focus on the frame, Left and Right move it by 1% of the free width, and Shift makes that 10%. The frame has a grip on its left and right edge.
4. The clip has one crop position. It does not change during the clip.
5. A cell at the top left of the frame gives the size of the export picture, for example `506 x 900` from a clip of 1600 x 900. The width is an even number. fn8 does not scale up. The same size is in the data line below the predicted size.
6. The export picture is smaller, so the predicted size is smaller (section 6.5).
7. A text item stays inside the crop frame. If the user turns the crop on, fn8 moves a text item that is outside to the nearest position inside.
8. Other formats (1:1, 4:5), a zoom, and a blurred background at the sides are not in this version.

### 6.12 Text

1. `Text` (key T) adds a text item at the playhead. It is 3.0 s long, or ends at the end handle. It is at the center, at 70% of the height, in size `M`. The caret is in it: the user types at once.
2. Enter, Esc or a click outside ends the typing. A text item with no text goes away.
3. A text item has one style: Cascadia Mono Bold (the UI font), white, with a black edge. It has one line. There is no font, color or animation setting.
4. The size is a part of the height of the export picture: `S` 5%, `M` 8%, `L` 12%. fn8 stops the typing when the text is as wide as the picture (or as the crop frame).
5. A click on a text item selects it. The selected text item has a thin white frame and, below it, a small bar: the segments `S`, `M`, `L`, and Remove (bin symbol with the hint `X`).
6. A drag moves the selected text item. With the focus on it, the arrow keys move it by 1%. Enter or a double-click starts the typing: the frame is dashed and has a caret.
7. While a text item is selected, the key X removes the text item, not the part at the playhead.
8. Esc has 3 steps: it ends the typing, then it clears the selection, then it goes back to the library.
9. The text lane shows one bar for each text item. The bar starts and ends with the text item, and shows its text. The bar of the selected text item has a frame, bold text and thick ends. A drag of an end changes the start or the end. A drag of the bar moves it in time. The shortest text item is 0.5 s.
10. The head of the text lane shows the start and the length of the selected text item (`0:36.0 · 8.0 s`).
11. Text items do not overlap in time: the picture shows one text item at a time. A drag stops at the next text item.
12. The times of a text item are clip times. A text item in a removed part does not show. A text item in a part at 0.5x shows for twice the time.

### 6.13 Sound lanes

The clip for Discord keeps one mixed sound track. The separate tracks are in a small file next to the clip. The editor shows them as lanes, below the video, in this order: `Game`, `Discord`, `Mic`. A track that was off when fn8 saved the clip has no lane.

The head of a lane has 2 rows:

| Row | Content |
|---|---|
| 1 | The name, the peak level (`-3.1 dB`), the mute toggle |
| 2 | The volume slider, the volume (`+0 dB`) |

1. Mute toggle: a button with the speaker symbol and `aria-pressed`. The keys Shift+1, Shift+2 and Shift+3 change the mute of lane 1, 2 and 3. The `title` gives the key (`Mute Game (Shift+1)`).
2. A muted lane has 4 signals: the toggle is inverse, its symbol is the crossed speaker, the waveform is an outline with no fill, and the peak level is gone. The export has no sound from a muted track.
3. Volume: from -24 dB to +12 dB in steps of 1 dB. A new clip has +0 dB. The slider has a mark at 0 dB. A double-click sets 0 dB. With the focus on the slider, Left and Right change it by 1 dB.
4. With each lane at +0 dB and not muted, the export sounds the same as the clip.
5. Peak level: the highest level of the track in the kept parts, after its volume, in dB below full level (0 dB), with a sign and 1 decimal. A peak level over 0 dB is inverse and bold (`+2.9 dB`): the export limits the sound, and the user can hear that.
6. The player plays the lanes with their volume and mute. What the user hears is what the export has.
7. Until fn8 has the levels of a track, its lane shows only the center line.

The waveform:

| Property | Rule |
|---|---|
| Shape | Steps with straight lines, mirrored around the center line of the lane. One column for each 3 px. |
| 2 shapes | The outer shape, in gray (`--stroke-control`), is the peak level of the column. The inner shape, solid in the text color, is the average level (RMS). |
| Height | The level in dB. The edge of the lane is 0 dB. The center is -48 dB or less. Thus quiet speech is still visible. |
| Loud and quiet | A loud part is high and mostly solid. A quiet part is low. A part with no sound is the center line only. A short loud sound is a gray spike. |
| Volume | The waveform shows the level after the volume of the lane. At -12 dB the shape is lower. |
| Muted | The outline of the peak shape, 1 px, no fill |
| Dropped ranges | Faded to the background (`--lane-dim`) |
| Color | None. The name in the head and the order give the track. |

### 6.14 Old clip: one `Mix` lane

A clip that fn8 saved before the separate tracks has only the mixed sound. A clip that an export made is the same (section 6.8).

1. The editor shows one lane with the name `Mix`. It has the same head: peak level, mute toggle (Shift+1), volume.
2. There are no controls for Game, Discord and Mic. The tooltip of `TRACKS` says why (section 10.3).
3. Each other edit works the same: cuts, speed, crop, text.
4. `Subtitles` uses the `Mix` track, with the game sound in it. The tag `MIX` marks these lines in the timeline and in the panel (section 18.5).

## 7. Settings

Mockups: `settings.html` (Clip), `settings-capture.html`, `settings-audio.html`, `settings-save.html`, `settings-storage.html`, `settings-games.html` and 11 more pages for Games (section 14.1), `settings-app.html`, 10 pages for `Resolution` and `Advanced` in the section Clip (section 15.2), 3 pages for the section Capture with its 2 new rows (section 17.2), 4 pages for the new section Subtitles (section 18.2), and 5 pages for the section App with its 2 new rows (section 19.2). `settings.html` shows the section Clip of version 2: the 10 new pages show it as it is now. `settings-capture.html` shows the section Capture of version 2. `settings-app.html` shows the section App of version 2: the 5 new pages show it as it is now, with the rows `Version` and `Online check`.

Section 21.2 adds 3 pages for the new section `PC check`.

### 7.1 Layout

1. Left: the list of 9 sections, 208 px (section 18.11 adds `Subtitles` between `Games` and `App`, and section 20.4 adds `Highlights` between `Games` and `Subtitles`). Section 21.4 proposes a 10th section, `PC check`, between `Subtitles` and `App`. A click shows that section. The pane shows one section at a time (it was one long page).
2. Right: the section name and its rows, 640 px wide at most.
3. One row of 44 px for each setting: the name (1 to 3 words), a help glyph, and the control at the right. There is no description line.
4. A switch has 2 cells, `Off` and `On`. The word next to the switch is gone.
5. The control has an `aria-label` with the name of the row.
6. Up and Down in the section list change the section.

### 7.2 Rows

Section 10.6 gives the tooltip of each row.

| Section | Row | Control | Config field |
|---|---|---|---|
| Clip | `Length` | Select: 15 s, 30 s, 45 s, 60 s, 90 s, 2 min, 3 min, 4 min, 5 min | `clip.seconds` |
| Clip | `Limit` | Segments: `20 MB`, `50 MB`, `Custom`. `Custom` shows a number field and `MB`. With `Advanced` on: also `100 MB`, `500 MB` and `1 GB`, or `No limit` (section 15.4). | `clip.limit_bytes` |
| Clip | `Resolution` | Segments: `Auto`, `720p`, `1080p`, `1440p`, `4K`. Then the output format as data: `1920 x 1080 · 60 fps` (section 15.3). | `clip.resolution` (new) |
| Clip | `Profile` | Segments `Fluid`, `Sharp`, `Classic`, each with a help glyph. When the recorder reports no AV1 (`Status.encoder` has `(no AV1)`): a warning mark, `No AV1` and a help glyph before the segments. The output format moved to the row `Resolution`. | `clip.profile` |
| Clip | `Auto copy` | Switch | `clip.copy_to_clipboard` |
| Clip | `Advanced` | The head of a group, with a switch at the right. On: 7 rows show below it (section 15.4). | `advanced.enabled` (new) |
| Capture | `Follow games` | Switch (section 17.5) | `capture.auto_buffer` (new) |
| Capture | `Desktop` | Switch (section 17.5) | `capture.desktop` (new) |
| Capture | `Source` | Segments: `Window`, `Monitor` | `capture.mode` (new) |
| Capture | `Max FPS` | Select: `60`, `30`. Only while `Advanced` is off; it shows 60 for a stored value above 60. With `Advanced` on, the row `Max FPS` of the group `Advanced` sets the same field (section 15.4). | `capture.max_fps` |
| Capture | `Pointer` | Switch | `capture.cursor` |
| Audio | `Source` | Segments: `Game`, `System`, `Off` | `audio.source` |
| Audio | `Discord voice` | Switch | `audio.discord_voice` (new) |
| Audio | `Microphone` | Switch | `audio.microphone` |
| Audio | `Mic device` | Select: `Default · <name>`, then each active input device by its full Windows name. Disabled while `Microphone` is off. A saved device that is not connected shows a warning mark and `Missing`. | `audio.microphone_device` (new, WP-A5) |
| Audio | `Noise filter` | Switch. Disabled while `Microphone` is off. | `audio.noise_suppression` (new, WP-MD4) |
| Audio | `Push to talk` | The key recorder of `Key` (WP-MD1): the key or `Off`, `Change`, then `Off` (only while a key is set) and `Test`. Disabled while `Microphone` is off. A key on the main key of the save key, the long key or the mark key shows the info bar `Same key`. While a key is set and up, the row `Mic level` shows `Held` (gray, no mark). | `audio.push_to_talk_vk`, `audio.push_to_talk_mods` (new, WP-MD5) |
| Audio | `Loudness` | Switch | `audio.normalize` (new) |
| Audio | `Balance` | Switch | `audio.balance` (new, WP-A8) |
| Save | `Key` | The key, `Change`, `Test` | `hotkey.save_vk` |
| Save | `Mark key` | After `Long length`. The key, `Change`, `Off` (only while a key is set), `Test` (section 26) | `hotkey.bookmark_vk`, `hotkey.bookmark_mods` (new, WP-MD6) |
| Save | `Sound` | Switch | `confirm.sound` |
| Save | `Volume` | Slider, the number, Play (symbol) | `confirm.volume` |
| Storage | `Folder` | The path, `Change`, `Open` | `storage.folder` |
| Storage | `Cap` | Number field with `GB`, and a switch | `storage.cap_bytes` |
| Games | `Auto start` | Switch | `games.auto_arm` |
| Games | `Now` | Data: the status symbol and the game that fn8 records, then `Ignore`. With no game: `None`. (Section 14.6) | `Status.game`, `games.deny` |
| Games | `Folders` | One cell for each folder, with a cross. Then `Add folder`. (Section 14.7) | `games.folders` |
| Games | `Index` | The count, `Off` (only if a game is off), Search, `Add game`. Below it: the list of the games, one row for each game, with a switch. (Sections 14.3 to 14.5) | `games.allow`, `games.deny` |
| Highlights | `Save highlights` | Switch. Off: the section shows only this row and `Reads` (section 20.4). | `highlights.enabled` (a proposal, section 20.15) |
| Highlights | `Reads` | Text: `Own recording only` | |
| Highlights | `Kill`, `Multi-kill`, `Ace`, `Clutch`, `Death` | 5 rows, each with a switch | `highlights.kill`, `highlights.multi_kill`, `highlights.ace`, `highlights.clutch`, `highlights.death` (a proposal) |
| Highlights | `Cap` | Number field with `GB`. No switch. | `highlights.cap_bytes` (a proposal) |
| Highlights | `Sound` | Switch | `highlights.sound` (a proposal) |
| Highlights | `Games` | The count. Below it: one row for each game with a detector, with the state of the detection and a switch. (Section 20.4) | `highlights.games_off` (a proposal) |
| Subtitles | `Auto subtitles` | Switch. Disabled until the speech model is on the disk (section 18.11). | `subtitles.auto` (new) |
| Subtitles | `Model` | Data: the size. Then `Download`, or a progress bar and `Cancel`, or a check mark and `Remove` (section 18.10). | The model file. No config field. |
| Subtitles | `Language` | Select: `Auto`, then each language of the model by name | `subtitles.language` (new) |
| PC check (proposal, section 21.4) | `Last run` | Data: the time of the last run. Then `Run`. During a run: `Running`. | `PcCheck.at_ms` (the command of WP-PC1). No config field. |
| PC check (proposal) | `Found` | The count of each level: `Blocks`, `May affect`, `Info`. Below it: one line for each finding, with the mark of its level, the name, the detail, a help glyph with the fix, and 1 button or none. With no finding: `Nothing found`. | `PcCheck.findings`. No config field. |
| App | `Startup` | Switch | `start_with_windows` |
| App | `Theme` | Select: `Dark`, `Light`, `System` | `ui.theme` |
| App | `Config` | The path of `config.toml`, and `Open` | |
| App | `Last F8` (proposal, section 19.7) | Data: the mark and the result of the last press of the save key, then its time. With no press: `None`. | `Status`: the last press (the field of WP-LG1) |
| App | `Logs` (proposal, section 19.4) | The path of the log folder, `Open`, `Export`. While the export runs: `Exporting`. | |
| App | `Version` | Data: `<version> · <sha>`, then `Check`. While a check runs: `Checking`, disabled. After a check: check mark and `Up to date`, or warning mark and `Check failed`. Development build: `Check` disabled. fn8 also checks at the start and once an hour. A click restarts the hour (WP-UP2). A click always looks on GitHub too (WP-UP3). | |
| App | `Online check` | Switch. On: the check at the start and once an hour also looks for a new release on GitHub. Off: no network at all; a click on `Check` still looks (WP-UP3). | `updates.check_online` |

More rules:

1. The section `Save` replaces the sections Hotkey and Confirmation. The section `App` replaces Startup, Appearance and About. The row `Tray icon` (information only) is gone. The version is in the status bar.
2. `Discord voice` is disabled when `Source` is `System` or `Off`. Its tooltip is then: `System audio already has the voice chat.`
3. `Loudness` is off by default (the owner, 2026-12-09. Before that it was on). It is disabled when `Source` is `Off` and `Microphone` is off. `Balance` is off by default (the owner, 2026-12-09). It is disabled when `Source` is `Off` and `Microphone` is off. While `Balance` is on, `Loudness` is disabled and keeps its stored value: the app does not change `audio.normalize`. Its tooltip is then: `Balance already sets the loudness of each clip.` The row `Bitrate` is gone: the row `Audio bitrate` of the group `Advanced` sets `audio.bitrate` (section 15.4).
4. The rows `Always` and `Never` are gone (WP-D8). The index replaces them: a program that the user adds is a row with the source `Added`, a switch and a cross. Section 14 gives each control and the config change that it makes.
5. `Key`, `Change`: the key has a dashed frame, and the buttons are replaced by `Cancel` with the hint `Esc`. The tooltip is: `Press the new key, or press Esc to cancel.`
6. The warnings of the save key and the results of `Test` are info bars below the row (section 10.5).
7. A change of `Length`, `Limit`, `Resolution`, `Profile`, `Advanced` or a row of `Advanced` while the recorder is buffering shows the info bar `Buffer restarts` for 4 s, if the settings in effect change.

## 8. First run

Mockups: `first-run-1.html`, `first-run-1-failed.html`, `first-run-2.html`, `first-run-3.html`, `first-run-3-done.html`. Section 21.2 adds `first-run-1-pc.html` and `first-run-1-pc-clear.html`.

1. The step list has 3 steps: `Encoder`, `Limit`, `Key`. A done step has a check mark. The current step has an inverse number, bold text and a help glyph. The help glyph holds the explanation of the step.
2. A step has no title and no text below the step list. The content is in the center, 480 px wide.
3. Bottom: `Skip` at the left. `Back` (from step 2) and `Next` or `Finish` with the hint `Enter` at the right.

| Step | Content |
|---|---|
| 1, check passed | 2 lines: a check mark and `Recorder`. A check mark, `Encoder` and `Status.encoder`. |
| 1, check runs | Each line has the waiting mark (3 squares, dashed frame). |
| 1, check failed | The `Encoder` line has an inverse cross, `Status.error`, a help glyph and `Retry`. `Next` is disabled. |
| 1, with the PC check (a proposal, section 21.5) | A third line: `PC check`. With findings it has the mark of the most severe finding, the count, a help glyph and `Run`, and the findings show below it. No finding turns `Next` off. |
| 2 | 2 choices. `20 MB`, `Discord free`, `1600 x 900 · 60 fps`. `50 MB`, `Nitro Basic`, `1920 x 1080 · 60 fps`. The selected choice has a frame. |
| 3, waiting | The large `F8` key with a dashed frame. Below: the waiting mark and `Press F8`. `Finish` is disabled. |
| 3, received | The large key is inverse. Below: a check mark and `Received`. Then one row: the volume slider, the number, Play (symbol), `Change key`. |

## 9. States with no color

| State | Signal |
|---|---|
| Clip fits | Check mark, frame, regular weight, hidden text `Fits:` |
| Clip is over its limit | Cross, inverse fill, bold, hidden text `Over the limit:`. The main button is `Fit` (inverse). |
| Predicted size over the limit | Inverse cross, hatch after the limit tick, `+1.3 MB` inverse |
| Selected tab | Bold, 2 px line below |
| Selected row in a list | 2 px bar at the left, lighter fill, bold |
| Selected card, target, choice | Frame in the text color, lighter fill, bold or filled radio mark |
| Selected clip (multi-select) | 2 px frame, inverse select box with a check mark |
| Switch, segment | The active cell is inverse and bold |
| Recorder state | Symbol shape (frame, frame with square, square with arrow, triangle) |
| Info bar kind | Mark: inverse triangle, mid gray exclamation mark, `i`, check mark |
| Focus | 2 px outline in `--focus` with a 2 px offset |
| Disabled | `--text-disabled` and a `--stroke` border. Never the only signal of a state. |

Contrast: `check.py` computes 51 token pairs for each theme. The lowest text contrast is 5.07:1 in dark and 5.12:1 in light (`--text-tertiary` on `--control-press`). Text on a picture is in a cell with the scrim `rgba(0, 0, 0, 0.78)`: white text has 4.5:1 or more on each picture.

## 10. UI text

This section replaces each UI text of `design/spec.md`. Data (titles, games, sizes, times, paths, error text of the recorder) is not in the tables.

### 10.1 Shell

| Place | Text |
|---|---|
| Tabs | `Library`, `Settings` |
| First run top bar | `Setup` |
| Switch | `Buffer`, `Off`, `On` |
| Status | `Off`, `Saving`, `Not running`, `Start` |
| Status bar | `LIBRARY`, `SELECT`, `EDITOR`, `SETTINGS`, `SETUP`, `Keys` |

### 10.2 Library

| Place | Text | Tooltip of the help glyph |
|---|---|---|
| Sidebar | `GAMES`, `All games` | |
| Sidebar, with a cap | `STORAGE` | `Over the cap, fn8 moves the oldest clips to the Recycle Bin, but favorites stay.` |
| Sidebar, no cap | `STORAGE` | `No storage cap is set, so fn8 never deletes clips.` |
| Search | `Search` | |
| Sort | `Newest`, `Oldest`, `Largest`, `Smallest` | |
| Day headers | `TODAY`, `YESTERDAY`, then the date | |
| Card | `Copy`, `Copied`, `Fit`, `Cancel` | |
| Card menu | `Fit`, `Copy`, `Edit`, `Select`, `Favorite`, `Unfavorite`, `Rename`, `Folder`, `Delete` | |
| Selection toolbar | `selected` (after the count), `Copy`, `Fit` | |
| Empty | `No clips yet`, `Test F8` | `Press F8 in a game to save the last 30 s here.` |
| No search result | `No match`, `Clear` | |

`aria-label` of the symbol buttons: `Favorite`, `Unfavorite`, `More`, `Select`, `Favorites only`, `Delete`, `Clear selection`, `Close`, `Open folder`.

Section 20.10 gives the text of the 2 lists `Clips` and `Highlights`: the tabs, `Keep`, the labels of the highlights, `Expires next`, `CAP` and `No highlights yet`.

### 10.3 Editor

| Place | Text | Tooltip of the help glyph |
|---|---|---|
| Header | `Copy` | |
| `More` menu | `Favorite`, `Unfavorite`, `Rename`, `Folder`, `Reset edits`, `Delete` | |
| Tools row | `Split`, `Remove`, `Restore`, `Text`, `Undo` | |
| Tools row, speed | `SPEED`, `0.5x`, `1x`, `2x`, `4x` | `The speed applies to the part at the playhead, and the sound keeps its pitch.` |
| Tools row, crop | `CROP`, `Full`, `9:16` | `9:16 is the vertical format for TikTok and Shorts, and a drag moves the frame.` |
| Timeline heads | `TRACKS`, `TEXT`, `VIDEO` | `Each lane shows one sound track, with its volume and its peak level in dB.` |
| Timeline heads, old clip | `TRACKS` | `This clip has only the mixed sound, because an older fn8 version saved it.` |
| Lane names | `Game`, `Discord`, `Mic`, `Mix` | |
| Text item | `S`, `M`, `L` | |
| Panel | `EXPORT`, `PREDICTED`, `EXPORTING` | |
| Targets | `Original`, `Fit 20 MB`, `Fit 50 MB`, `Custom` | |
| Custom fields | `Limit`, `Height`, `FPS` | |
| Smooth row | `SMOOTH`, `Off`, `On` | `Smooth blends extra frames for fluid motion, and the export takes longer.` |
| Over the limit | (data: `+1.3 MB`) | `Discord rejects this file, so use Fit 20 MB or a selection of 28 s or less.` |
| Over the limit after an edit | (data: `+4.2 MB`) | `Slow motion makes the clip longer, so use Fit 50 MB or remove 5.3 s.` |
| Main button | `Export` | `Export encodes the selection again for the target and copies the new clip.` |
| Second button | `Save copy` | `Save copy is instant and keeps the quality, but cuts on whole seconds (0:12 to 0:46, 26.7 MB).` |
| Second button, with cuts | `Save copy` | `Save copy is instant and keeps the quality, but each part starts on a whole second (29.8 MB).` |
| Second button, disabled | `Save copy` | `Move a handle first, because this is the whole clip.` |
| Second button, disabled by an edit | `Save copy` | `Speed, crop and text need Export, because Save copy does not encode the video.` |
| Exporting | `Cancel` | |
| Export failed | `Export failed`, `Retry` | `The encoder returned an error, and the original clip did not change.` |
| Done | `Copied`, `Copy again`, `Folder`, `New export` | `The new clip is on the clipboard and in the library, under Today.` |

The key hints in the tools row: `S`, `X`, `[ ]`, `C`, `T`, `Ctrl+Z`.

`aria-label` of the symbol buttons: `Library` (Back), `More`, `Play`, `Pause`, `Mute`, `Unmute`, `Mute Game`, `Mute Discord`, `Mute Mic`, `Mute Mix`, `Remove text`. A lane mute toggle keeps its label and changes `aria-pressed`.

Section 16.11 gives the new text of the header, the targets, the buttons of the panel and the `More` menu. Section 18.14 gives the text of the subtitles. Section 22.13 gives the text of the speakers and of the workspace `Subtitles`.

Other names for a screen reader:

| Element | Name |
|---|---|
| Tools row (`role="toolbar"`) | `Edit` |
| Speed segments, crop segments, size segments | `Speed of this part`, `Crop`, `Text size` |
| Lane (`role="group"`) | `Game track`, `Discord track`, `Mic track`, `Mix track` |
| Waveform (`role="img"`) | `Game waveform`, and the same for each track |
| Volume slider | `Game volume`, with the value text `+0 dB` |
| Handles, crop frame | `Clip start`, `Clip end`, `Crop position` |

The `title` of a control with no help glyph (1 line, with the key):

| Control | `title` |
|---|---|
| `Split` | `Split at the playhead (S)` |
| `Remove`, `Restore` | `Remove this part (X)`, `Restore this part (X)` |
| `Text` | `Add text at the playhead (T)` |
| Mute toggle | `Mute Game (Shift+1)` |
| Peak level | `Peak level of the kept parts`. Over 0 dB: `Peak level of the kept parts. Over 0 dB: the export limits it.` |
| Tag of a removed part | `Removed: 0:20.0 to 0:26.0` |
| Speed band | `0.5x: 6.0 s becomes 12.0 s` |
| Bar of a text item | `0:36.0 to 0:44.0` |
| Hatched bar | `Save copy uses this range` |

The numbers in a tooltip and in a `title` are computed (the limit, the range, the size, the seconds).

### 10.4 Snackbars

| Event | Symbol | Text | Then |
|---|---|---|---|
| Copy of 1 clip or of a selection | Check | `Copied` | The keys `Ctrl` + `V` |
| Copy of a clip over its limit | Cross | `Over 20 MB` | Button `Fit` |
| Delete of 1 clip or of a selection | | `Deleted` | Button `Undo` with the hint `Ctrl+Z` |
| Save copy (now `Quick cut`: section 16.9) | Check | `Saved` | The size badge and the button `Copy` |
| Fit from a card is complete | Check | `Copied` | The keys, the size badge and the button `Delete original` |
| New folder | `i` | `Folder changed` | |
| First start after an update (WP-UP1) | Check | `Updated · <version>` | The app opens on Settings (App) |

Section 16.9 adds the snackbars of `Save`, `Save as new`, `Copy` and `Original`. Section 18.14 adds `Subtitles ready` and `Model removed`. Section 19.5 adds the 2 snackbars of the log export.

Section 20.10 adds the snackbar `Kept`.

### 10.5 Info bars

| Mark | Title | Data | Tooltip | Buttons | Where |
|---|---|---|---|---|---|
| Error | `Status.error`, for example `Encoder stopped` | | `fn8 cannot save clips now, but your saved clips are safe.` | `Retry`, `Details` | Library |
| Error | `Save failed` | The reason and the folder | `fn8 cannot write to the clip folder, but the buffer is still on.` | `Change folder` | Library |
| Warning | `Over 20 MB` | Game, time, size of the new clip | `Discord rejects this clip, but Fit makes a smaller copy and keeps the original.` | `Fit` | Library, after a save over the limit |
| Warning | `No frames` | | `Set the game to borderless mode, because exclusive full screen can stop the capture.` | | Library |
| Error | `Export failed` | | `The encoder returned an error, and the original clip did not change.` | `Retry` | Editor panel, after an export error that the next rows do not name |
| Error | `Needs Export` | | `Speed, crop, text, volume and Smooth need Export, because Save copy does not encode the video.` | | Editor panel, after Save copy |
| Error | `Smooth missing` | | `The Smooth helper files are missing, so turn Smooth off for this export.` | | Editor panel |
| Error | `Smooth failed` | | `The Smooth helper stopped with an error, and the original clip did not change.` | `Retry` | Editor panel |
| Error | `Text failed` | | `fn8 cannot draw the text, because the font Cascadia Mono is missing.` | `Retry` | Editor panel |
| Warning | `Low quality` | | `120 s is long for 20 MB, so use a shorter selection or Fit 50 MB.` | | Editor panel, Settings (Clip) |
| Warning | `30 fps` | | `A selection of 52 s or less keeps 60 fps.` | | Editor panel |
| Warning | `Game running` | | `An export uses the graphics card and can lower the FPS of the game.` | | Editor panel |
| Info | `Already fits` | | `This clip already fits 20 MB, so Save copy or Copy is enough.` | | Editor panel |
| Error | `Settings not saved` | The path of `config.toml` | `fn8 cannot write the settings file.` | | Settings |
| Info | `Buffer restarts` | | `The buffer starts again with the new settings.` | | Settings (Clip) |
| Warning | `Game key` | The key | `Games and chat use this key, so a function key is safer.` | | Settings (Save) |
| Warning | `F8 clash` | The program, for example `Medal` | `Medal is running and also uses F8, so change the key in one program.` | | Settings (Save) |
| OK | `F8 works` | | `fn8 received the key and played the save sound.` | | Settings (Save), after `Test` |
| Warning | `No key` | The key | `If the game runs as administrator, fn8 cannot see the key.` | `Retry` | Settings (Save), 10 s after `Test` |
| Error | `Key not permitted` | The key | `Esc, Enter, Space and Tab control the UI, so fn8 cannot use them.` | | Settings (Save) |
| Info | `Update ready` | `<version> · <sha>` | The notes of the package, 5 lines or fewer | `Install` | Library, Settings (App), also after `Check` (WP-UP1, WP-UP2) |
| Waiting | `Downloading` | `<done>/<total> MB` | `fn8 downloads only the changed files, then checks the signature.` | `Cancel` | After `Install` of a release on GitHub. Cancel or a failed download changes nothing; a failed download shows the snackbar `Update failed` (WP-UP3) |

`Details` shows `Status.encoder` and the error text as data that the user can select.

Section 18.14 adds the info bars of the subtitles: `Download failed`, `Subtitles failed`, `No speech`, `No subtitles`, `No voice track`, and a second tooltip for `Game running`. Section 19.6 adds the 3 info bars of the log export: `Disk full`, `No access`, and `Export failed` below the row `Logs`.

Section 20.10 adds the info bars of the highlights: `No detection` and `Clips expire`.

Section 21.4 adds the info bar `PC check failed` of Settings > `PC check`. Section 21.7 adds the info bar of a buffer that gets no video: the title is `Status.error` (for example `No video`), with `Retry` and `PC check`.

### 10.6 Settings

| Section | Row | Other text | Tooltip |
|---|---|---|---|
| Clip | `Length` | | `fn8 keeps this much of the game in memory.` |
| Clip | `Limit` | `20 MB`, `50 MB`, `Custom`, `MB` | `Discord free is 20 MB and Nitro Basic is 50 MB, and each new clip fits this limit.` With `Advanced` on: section 15.9. |
| Clip | `Resolution` | `Auto`, `720p`, `1080p`, `1440p`, `4K` | `Auto picks the largest picture that stays sharp, and a fixed size always has 60 fps.` More text: section 15.9. |
| Clip | `Profile` | `Fluid`, `Sharp`, `Classic`, `No AV1` | Row: `How fn8 encodes each clip, now at video 4.94 Mbps and 20 MB of memory.` `Fluid`: `AV1 at 60 fps, and long clips get a smaller picture.` `Sharp`: `AV1 with the largest picture, and long clips drop to 30 fps.` `Classic`: `H.264 plays on every phone and PC.` `No AV1`: `This graphics card has no AV1 encoder, so fn8 uses H.264.` |
| Clip | `Auto copy` | | `After each save, press Ctrl+V in Discord.` |
| Clip | `Advanced` | `Off`, `On` | `Advanced adds larger limits, bitrate and quality modes, the encoder speed and the GPU choice.` The rows of `Advanced`: section 15.9. |
| Capture | `Follow games` | | On: `When you turn the buffer off, the next game starts it again.` Off: `When you turn the buffer off, it stays off until you turn it on.` |
| Capture | `Desktop` | | `fn8 records the desktop while no game runs, so the buffer and the microphone stay on.` |
| Capture | `Source` | `Window`, `Monitor` | `Window shows only the game, and fn8 uses the monitor if the window gives no frames for 3 s.` |
| Capture | `Max FPS` | | `fn8 uses 30 fps when a long clip needs it to stay sharp.` Only while `Advanced` is off. |
| Capture | `Pointer` | | `Shows the mouse pointer in the clip.` |
| Audio | `Source` | `Game`, `System`, `Off` | `Game keeps music players and browsers out of the clip.` |
| Audio | `Discord voice` | | `Adds the voice chat of Discord to each clip.` |
| Audio | `Microphone` | | `Adds the microphone, which fn8 opens only while the buffer is on.` |
| Audio | `Mic device` | `Default · <name>`, `Missing` | `The microphone that fn8 adds to each clip.` When missing: `This microphone is not connected, so fn8 records the default device.` |
| Audio | `Mic level` (proposal, section 25) | `Loud`, `Muted`, `Reconnecting`, `Cannot open`, `Buffer off`, `Off`, `Not running`, the level (data: `-9 dB`) | One tooltip for each state: section 25.6. |
| Audio | `Noise filter` | | `fn8 removes keyboard clicks, fans and room noise from the microphone.` |
| Audio | `Push to talk` | `Change`, `Off`, `Test`, `Cancel`, `Same key`, `Held` | `Clips get the microphone only while you hold this key, and the game also receives it.` While listening: `Press a key, Ctrl and a key, or a mouse side button.` With `Microphone` off: `Microphone is off, so clips have no voice.` `Mic level` in the state `Held`: `Push to talk is set, so clips get the microphone only while its key is held.` |
| Audio | `Loudness` | | `fn8 sets each saved clip to a common loudness.` While `Balance` is on: `Balance already sets the loudness of each clip.` |
| Audio | `Balance` | | `fn8 makes the game, the voices and the music about equally loud in each saved clip.` |
| Save | `Key` | `Change`, `Test`, `Cancel` | `The game also receives this key.` |
| Save | `Mark key` | `Change`, `Off`, `Test`, `Cancel`, `Same key` | `This key marks the moment, and the editor shows a mark there. The game also receives it.` |
| Save | `Sound` | | `fn8 plays a short sound when the clip is on the disk.` |
| Save | `Volume` | | `The volume of the save sound and the error sound.` |
| Storage | `Folder` | `Change`, `Open` | `New clips go here, and fn8 does not move old clips.` |
| Storage | `Cap` | `GB` | The 2 Storage tooltips of section 10.2 |
| Games | `Auto start` | | `The buffer starts when a game window has focus and stays on until the game closes.` |
| Games | `Now` | `Ignore` | `fn8 records this game now.` |
| Games | `Now`, no game | `None` | `fn8 records no game now, so use Add game if your game runs.` |
| Games | `Folders` | `Add folder` | `Folders with games that have no launcher: each folder inside is one game.` |
| Games | `Folders`, a folder is missing | | `fn8 cannot open E:\Itch, so its games are not in the index until the drive is back.` With 2 folders or more: `fn8 cannot open 2 folders, so their games are not in the index until the drives are back.` |
| Games | `Index` | `Add game`, `Off` (filter), `Search`, `Off`, `On` | `Games from your launchers, folders and programs: a game that is on starts the buffer in each window size.` |
| Games | `Index`, `Auto start` is off | | `Auto start is off, so only an added program that is on starts the buffer.` |
| Games | `Index`, the sources | `Steam`, `Epic`, `Riot`, `Battle.net`, `Ubisoft`, `EA`, `GOG`, `Xbox`, `Folder`, `Added` | |
| Games | `Index`, no game | `No games` | `fn8 found no launcher game, so add a folder or a program, and a fullscreen program still starts the buffer.` |
| Games | `Index`, no search result | `No match`, `Clear` | |
| Games | Menu of `Add game` | The file name and the folder name of each program (data), then `Browse…` | |
| App | `Startup` | | `fn8 starts in the tray with Windows and opens no window.` |
| App | `Theme` | `Dark`, `Light`, `System` | `Dark is black and light is white.` |
| App | `Config` | `Open` | `A change applies at once, and fn8 keeps the comments in the file.` |
| App | `Last F8` (proposal) | `None`, `Saving`, `Saved`, `Buffer off`, `Save failed`, `No frames`, `Test`, `Not running` | One tooltip for each result: section 19.7. |
| App | `Logs` (proposal) | `Open`, `Export`, `Exporting` | `fn8 replaces your user name and PC name in the zip, but game and app names stay.` |
| App | `Version` | `<version> · <sha>` | `The installed version and its git commit.` |
| App | `Version` | `Check` | `Look for a new version now.` |
| App | `Version` | `Check` (development build) | `Only the installed fn8 updates.` |
| App | `Version` | `Check failed` | The error of the check. |
| App | `Online check` | | `Looks for new fn8 releases on GitHub.` |

Section names: `Clip`, `Capture`, `Audio`, `Save`, `Storage`, `Games`, `Highlights`, `Subtitles`, `App`. Section 18.14 gives the text of the section `Subtitles`, and section 20.10 the text of the section `Highlights`. Section 21.10 gives the text of the proposed section `PC check`.

`aria-label` of the symbol buttons: `Play sound`, `Remove ` and the folder or the program name. Section 14.10 gives each other name of the section Games for a screen reader.

### 10.7 First run and Keys lists

| Place | Text | Tooltip |
|---|---|---|
| Step 1 | `Encoder`, `Recorder`, `Retry` | `fn8 records with the encoder of your graphics card, which keeps the FPS cost low.` |
| Step 1, failed line | | `fn8 needs an NVIDIA graphics card (GTX 900 series or newer) and a current driver.` |
| Step 1, the line `PC check` (a proposal, section 21.5) | `PC check`, `Run`, `3 found` | `These programs or settings can stop or slow clips, and Settings > PC check shows them again.` |
| Step 2 | `Limit`, `Discord free`, `Nitro Basic` | `fn8 makes each clip fit this limit, and you can change it in Settings.` |
| Step 3 | `Key`, `Press F8`, `Received`, `Change key` | `In a game, F8 saves the last 30 s, so press F8 now to test it.` |
| Buttons | `Skip`, `Back`, `Next`, `Finish` | |

Keys list of the library:

| Key | Text |
|---|---|
| Enter | `Edit` |
| Space | `Select` |
| Ctrl+C | `Copy` |
| F | `Favorite` |
| F2 | `Rename` |
| Del | `Delete` |
| Ctrl+Z | `Undo` |
| Ctrl+A | `Select all` |
| / | `Search` |
| Ctrl+, | `Settings` |

Keys list of the editor (version 2.1). The 8 rows from `S` to Ctrl+Y are new. The row of M has a new text, because there are 2 kinds of mute now.

| Key | Text | What it does |
|---|---|---|
| Space | `Play` | |
| Left/Right | `1 s` | |
| ,/. | `1 frame` | |
| I/O | `Start/End` | |
| S | `Split` | Split at the playhead |
| X | `Remove` | Remove or restore the part at the playhead. With a selected text item: remove the text item. |
| [/] | `Speed` | Slower and faster for the part at the playhead |
| C | `Crop` | `Full` or `9:16` |
| T | `Text` | Add a text item at the playhead |
| Shift+1-3 | `Mute track` | Mute or unmute lane 1, 2, 3 |
| M | `Mute player` | Was `Mute`. The key and the function did not change. |
| Ctrl+Z | `Undo` | |
| Ctrl+Y | `Redo` | |
| 1-4 | `Target` | |
| Ctrl+Enter | `Export` | |
| Ctrl+S | `Save copy` | |
| Ctrl+C | `Copy` | |
| PageUp/PageDown | `Prev/Next` | Previous or next clip in the list that opened the editor (section 24) |
| Esc | `Back` | With a text item: section 6.12 rule 8 |

No new key is a key of version 2. The keys of the `More` menu also stay free: F (`Favorite`), F2 (`Rename`), Del (`Delete`, which deletes the clip). Thus `Remove` uses X and not Del. S, C and X have no Ctrl, so they are different from Ctrl+S, Ctrl+C and the cut command of Windows (Ctrl+X, not used). Shift+1-3 are different from 1-4. The UI reads the position of a key (`KeyboardEvent.code`), so `[`, `]` and Shift+1 work on each keyboard layout.

The Keys list of the settings: Tab `Next`, Up/Down `Section`, Ctrl+1 `Library`.

Section 18.15 adds 5 rows to the Keys list of the editor: U `Subtitles`, Up/Down `Line`, Enter `Edit line`, Shift+Enter `Split line`, J `Join lines`.

Section 22.14 gives the Keys list of the workspace `Subtitles`: the row `1-7` `Speaker` replaces the row `1-4` `Target`, and the rows H `Hide speaker` and Shift+H `Show only` are new.

## 11. Decisions that the integrator must know

1. The UI needs no icon font and no font file. Symbols are inline SVG paths.
2. Multi-select and text search are in this version (sections 5.6 and 5.7). Sort is new (section 5.4). The library crate must give clips for a search text and a sort order, or the UI filters the list that it has.
3. Settings show one section at a time (section 7.1).
4. The size badge format is `18.4/20 MB` (section 3.7).
5. `Export and copy` is named `Export`. The behavior is the same.
6. The fn8 window needs `DWMWCP_DONOTROUND` (section 3.1). Without it, Windows 11 rounds the window corners.
7. Mark data in the UI with the attribute `data-content` (titles, games, sizes, times, paths, recorder text). The word check skips it.
8. The tray icons in `assets/tray/` are new. `crates/fn8/src/tray.rs` includes the files by name, so no code changes.
9. Nobody used the design with a real pointer or keyboard. The mockups are static. The owner must accept the look.

## 12. Checks

Run all checks: `python design/v2/check.py`. Add `--screenshots` to write the PNG files again. The exit code is 1 if a check fails. To write the mockups again: `python design/v2/build.py`.

| Check | Fails when |
|---|---|
| contrast | A text pair is below 4.5:1, a shape pair is below 3:1, or a text token is in no pair |
| css | A CSS file has a radius other than 0 or a radius token. `components.css` has a color literal. `tokens.css` or `mock.css` has a color with a hue (the fake game pictures are content). |
| build | A file in `screens/` is not equal to the output of `build.py` |
| icons | An ICO has no 16, 20, 24 or 32 px image. A state is hard to see at 16 px. Two states look alike without color. A pixel has a hue. |
| mockups: load | A page has a console message, a script error, a missing file or a network request |
| mockups: overflow | A page is wider than 1280 px, a screen is higher than 800 px, or a checked container cuts off its content |
| mockups: radius | An element or a style rule has a computed radius other than 0. An inline SVG has `rx`, `ry`, a circle, an ellipse, a curve or a round join. |
| mockups: color | A computed color or a style rule has R, G, B that are not equal. A screenshot has a pixel with a hue outside a game picture. A game picture is outside a thumbnail, the player or the filmstrip. |
| mockups: font | An element does not use the monospace stack, or the text has a character that one of the 2 fonts does not contain |
| mockups: words | The own text of an element on a screen has more than 6 words. A label has more than 3 words. A button has more than 2 words. `data-doc` is on a page that is not a sheet. |
| mockups: help | A help glyph has no `aria-label`, does not take the keyboard focus, or has no tooltip with `role="tooltip"`. A tooltip is visible by default, does not show on focus, is cut off, has more than 1 sentence or more than 20 words. |
| mockups: names | A button with no word has no `aria-label` |
| self-test | One of the checks above does not report its bad input (65 cases) |

Not counted by the word check: data (`data-content`), tooltips (`role="tooltip"`), key hints, hidden text for a screen reader, and on the 3 sheets (components, tray icons, index) the text about the design (`data-doc`).

The mockup checks need the Python packages `playwright` (with Chromium) and `Pillow`. The browser is headless: no window opens.

## 13. Editor version 2.1: signals, tokens, checks, decisions

### 13.1 States with no color (additions to section 9)

| State | Signal |
|---|---|
| Kept part | White line above and below the video |
| Removed part | Dark video, faded lanes, a tag with a cross and the length |
| Split | Thin line through each row with a short bar at the top. The playhead has a square at the top. |
| Part with a speed | White band along the top of the video with the speed as text |
| Active speed, active crop, active text size | Inverse segment (as each segment in version 2) |
| Loud sound | High and solid waveform |
| Quiet sound | Low waveform |
| No sound | Center line only |
| Muted lane | Inverse toggle, crossed speaker, waveform as an outline with no fill, no peak level |
| Peak level over 0 dB | Inverse cell, bold, plus sign |
| Crop | White frame with 2 grips, dark picture outside, a cell with the output size |
| Selected text item | Thin white frame on the picture. Frame, bold text and thick ends on its bar. |
| Text item while the user types | Dashed frame and a caret |
| Tools and timeline during an export | 50% opacity, controls disabled |

The hatch keeps its 2 meanings of version 2 (over the limit, the range of `Save copy`). A removed part is not hatched.

### 13.2 Symbol and tokens

1. One new symbol: the crossed speaker (`mute` in `build.py`), for a muted lane. It has straight lines only.
2. New tokens in `tokens.css` (no existing token changed): `--lane-dim` (dark and light), `--video-text`, `--video-text-edge`, `--lane-head-width`, `--lane-height`, `--lane-text-height`, `--handle-label-room`.
3. New pair in the contrast check: `--video-text` on `--video-text-edge` (21:1). The pair `--on-handle` on `--handle` has the text limit now, because the speed band has text.
4. `components.css` has the new parts under `Editor: crop and text on the picture`, `Editor: edit tools`, `Editor: timeline`, `Editor: sound lanes` and `Editor: marks on the timeline`. The class `.trim-dim` is gone (`.tl-drop` replaces it). The time of a handle (`.handle-label`) is a child of `.selection` now.
5. The muted look uses `.lane:has(.lane-mute[aria-pressed="true"])`. Thus `aria-pressed` is the only place for the mute state, and the look cannot disagree with it.

### 13.3 Checks (additions to section 12)

| Check | Fails when |
|---|---|
| mockups: lanes | A sound lane (`.lane`) is not a `role="group"` with a name. Its waveform (`svg.wave`) is not a `role="img"` with a name. A lane does not have exactly 1 mute toggle. A mute toggle (`.lane-mute`) is not a button, or has no `aria-pressed` of `true` or `false`. A muted lane does not show the outline look, or a lane with sound shows it. A waveform or a mute toggle is outside a lane. |
| mockups: overflow | Also for the tools row, each tool group, each head of the timeline, each lane row, the speed band, the tag of a removed part and the controls of a selected text item |
| mockups: words | `.lane-name` is a label (3 words or fewer) |

The self-test has 65 cases now (section 12 says 59). The 6 new cases are bad lanes: no name on the lane, no name on the waveform, no `aria-pressed`, a toggle that is not a button, no toggle, and a muted lane that looks like a lane with sound. Each case must make the lane check fail.

### 13.4 Decisions that the integrator must know

Packages: WP-X1 (export engine, cuts), WP-A4 (separate tracks), WP-U3 (builds this editor), WP-X2 (export of speed, crop, text, track mix).

1. The edits of a clip are one small record. A possible form: `start_ms`, `end_ms`, `splits: [ms]`, for each part `removed` and `speed`, `crop_x` (0 to 1, or none), `texts: [{start_ms, end_ms, text, x, y, size}]`, `tracks: [{id, gain_db, muted}]`. fn8 must store it with the clip (section 6.8 rule 1). The place is open.
2. `fn8-export` has kept segments and one target (`ExportJob`). Cuts fit that form. Speed, crop, text and the track mix need more fields (WP-X2).
3. `plan()` must give the predicted size for the edits: the length after the speed, and the picture size after the crop. The UI shows only what `plan()` returns.
4. `Save copy` with several kept parts is `ExportMode::KeyframeCopy` with several segments. [INFERENCE] `Save copy` with a changed track volume can copy the video and encode only the mixed sound. If WP-X2 cannot do that, disable `Save copy` for a volume or mute change, and add `track volume` to the tooltip of section 6.6.
5. The separate tracks hold the sound as recorded. fn8 stores the gain of the saved mix in the tracks file: the loudness gain of `audio.normalize`, or with `Balance` the mix gain and the gain of each track. The player and the export apply these gains below the volume of a lane. If not, rule 4 of section 6.13 is false.
6. The export does not apply the loudness rule again: the user set the levels. It limits the mix at -1 dBFS.
7. The UI needs the levels of each track: for each column, the peak and the average level (RMS). For example `levels(clip, track, columns) -> [(peak_db, rms_db)]`, computed one time and kept. At 728 px a lane has 243 columns.
8. [INFERENCE] Text needs no font code in the export: the UI can draw each text item to a transparent picture, and the export lays it on the video. The font is Cascadia Mono Bold, which Windows 11 has.
9. [INFERENCE] The sound of a part with a speed can use the FFmpeg filter `atempo`, which keeps the pitch.
10. The player must show the edits (section 6.8 rule 8). The video element can skip removed parts and set the play speed of a part. The mix of 3 tracks in the player needs the separate tracks as sound sources.
11. The product needs a box with the size of the video picture (without the letterbox) for the crop frame and the text items. In the mockups the fake picture is that box.
12. Nobody used this design with a real pointer, a real keyboard or real sound. The mockups are static, and the levels in the lanes are made by `build.py`. The owner must accept the look.

### 13.5 Not in this version

| Left out | Reason |
|---|---|
| Spectrograms | The owner chose waveforms. |
| Solo, fades, pan, effects for a track | 3 tracks with mute and volume do the job. |
| A zoom of the timeline | A clip is 15 to 120 s. The keys `,` and `.` move by 1 frame. |
| Parts in a new order, several clips in one export | fn8 edits one clip. |
| `0.25x`, speed curves, frame blending | Section 6.10 rule 8. WP-R2 examines this. |
| Crop formats other than 9:16, a crop that moves, a blurred background | One format and one position: 1 key. |
| Fonts, colors, animation and several lines for text | One style that is readable on each picture. |
| Transitions, music, stickers, freeze frame, subtitles | Not in the owner's 5 edits. |

## 14. Settings > Games: the index (WP-D8)

Status: design, 2026-12-06. WP-U4 builds it on the engine of WP-G2 (`docs/workplan/WP-G2.md`). The owner said: "need to work on game detection index, directory and adding executables".

What went wrong before, and the answer of this design:

| Before | Now |
|---|---|
| fn8 did not record a game in a window. The owner did not find the row `Always`, or the word did not say what the row does. | `Add game` is a button with words, 2 rows below `Now`. The game is in the index after 2 clicks. |
| A screen capture tool started the buffer as a game. | `Ignore` is next to the name in `Now`: 1 click. |
| The user did not see which games fn8 knows. | The index: one row for each game, with its source and a switch. |

### 14.1 Mockups

| Mockup | Content |
|---|---|
| `settings-games.html` | 8 games from 3 launchers, 1 folder with 2 games, 1 added program. fn8 records Valorant. |
| `settings-games-many.html` | 44 games: the index scrolls, the page does not |
| `settings-games-search.html` | Search with the text `ha`: 3 of 44 games |
| `settings-games-add.html` | No game now. The menu of `Add game` is open. |
| `settings-games-added.html` | The program is a new row of the index |
| `settings-games-folder.html` | A second folder, its 3 games, the snackbar `Folder added` |
| `settings-games-off.html` | One game is off. The keyboard focus is on its switch. |
| `settings-games-ignored.html` | After `Ignore`: the program is a row that is off, and the snackbar has `Undo` |
| `settings-games-missing.html` | A folder on a drive that is not connected |
| `settings-games-empty.html` | A PC with no game |
| `settings-games-auto-off.html` | `Auto start` is off |
| `settings-games-keys.html` | The Keys list of the section |

All games, programs and folders in the mockups are invented.

### 14.2 Terms

| Term | Meaning |
|---|---|
| Index | The list of the games that fn8 knows on this PC. The owner's word. |
| Game | One row of the index |
| Scan game | A game that the scan of WP-G2 found: from a launcher, or from a folder of `games.folders`. Its source is `Steam`, `Epic`, `Riot`, `Battle.net`, `Ubisoft`, `EA`, `GOG`, `Xbox` or `Folder`. |
| Added program | A row that comes from an entry of `games.allow` or `games.deny`. Its source is `Added`. |
| On, off | A game that is on starts the buffer. fn8 ignores a game that is off. |
| Fits | An entry fits a program by the rule of WP-G2 section 4: the file name, the full path, or a folder above the program. |

The words `Always` and `Never` are gone. One switch for each game says the same with the 2 words that each other setting has: `Off` and `On`.

### 14.3 Layout

From top to bottom, 640 px wide:

1. `Auto start`, `Now`, `Folders`: 3 rows of 44 px, as each settings row.
2. The head of the index, 44 px: `Index`, a help glyph and the count at the left. At the right: `Off` with a count (only if a game is off), Search, `Add game` with the hint `A`.
3. The index: one row of 32 px for each game. It takes the rest of the height.

Rules:

1. The index scrolls. The page and the pane do not scroll. In a window of 1280 x 800 the index is 500 px high and shows 15 rows (measured in `settings-games-many.html`).
2. The index is at least 160 px high (5 rows). Only in a window that is too low for that, the pane scrolls.
3. The index keeps the room of its scroll bar (10 px) at the right of the 640 px, at all times. Thus the switches do not move when the count of rows changes.
4. One row, from left to right: the name, the source (80 px), Remove (cross, 24 px, only for an added program), the switch.
5. The count is the count of the rows: `11`. With a search text or with `Off` pressed: found and total, `3/44`.
6. The scan takes less than 1 s, so there is no progress state. The UI reads the games when the section opens, and again after each change of `games.folders`.

### 14.4 The rows of the index

The index has:

1. One row for each scan game.
2. One row for each entry of `games.allow`.
3. One row for each entry of `games.deny` that is not the folder of a scan game. Paths are compared by the rule of WP-G2 section 3.4 (no case, `/` is equal to `\`).
4. An entry that is in both lists is one row. It is off, because `games.deny` wins.
5. An entry of `games.deny` below a folder of `games.folders` that is missing has no row while the folder is missing. The entry stays in the config.

| Part | Scan game | Added program |
|---|---|---|
| Name | The name from the scan | The last part of the entry: `osu!.exe`, or the folder name |
| Source | The source of the scan | `Added` |
| `title` of the row | The folder of the game | The entry as it is in the config |
| Switch is on | No entry of `games.deny` is equal to the folder of the game | The entry is in `games.allow` and not in `games.deny` |
| Remove | No | Yes |

The order is the name, with no case. There is one order and no sort menu.

fn8 gives no other name to an added program: the row shows the file name. The clips of the program get the name of WP-G2 section 5.

### 14.5 Controls and the config change of each

"Append" adds one entry at the end of the list, only if the list does not have it. Each change writes `config.toml` at once.

| Control | Config change |
|---|---|
| `Auto start` | `games.auto_arm` is `true` (on) or `false` (off) |
| Switch of a scan game, to off | Append the folder of the game to `games.deny` |
| Switch of a scan game, to on | Remove each entry of `games.deny` that is equal to the folder of the game |
| Switch of an added program, to off | Remove the entry from `games.allow`. Append the same text to `games.deny`. |
| Switch of an added program, to on | Remove the entry from `games.deny`. Append the same text to `games.allow`. |
| Remove (cross) of an added program | Remove the entry from `games.allow` and from `games.deny` |
| `Add game`, then a program | Step 1: remove each entry of `games.deny` that fits the program. Step 2: append the full path of the program to `games.allow`. Step 2 does not apply if an entry of `games.allow` fits the program, or if the program is below the folder of a scan game and `Auto start` is on. |
| `Add game`, then `Browse…` | The file picker opens (filter: `.exe`). Then the same 2 steps with that program. |
| `Add folder` | The folder picker opens. Append the folder to `games.folders`. |
| Remove (cross) of a folder | Remove the folder from `games.folders`. The entries of `games.deny` stay. |
| `Ignore` | Section 14.6 |
| Search, `Off` | None |

After a change:

1. `Add game`: the index scrolls to the row of the program (or of its scan game), and the row has a 2 px frame for 2 s. If nothing changed, because fn8 records the program already, the result is the same.
2. `Add folder`: the new cell shows, the new games have the frame, and a snackbar gives the count (section 14.9). fn8 refuses a folder that cannot hold games (section 14.7 rule 5, snackbar `Not a game folder`) and writes nothing. A folder that is in the list is not added again: its cell gets the focus.
3. Remove of an added program or of a folder: the row or the cell goes away, and a snackbar has `Undo` for 8 s.
4. A switch has no snackbar: the same switch takes the change back.
5. `Undo` and Ctrl+Z set `games.folders`, `games.allow` and `games.deny` to the values before the action.

`Add game` uses the full path, not the file name. Thus a second program with the same file name (`game.exe`, `launcher.exe`) does not start the buffer. The config file still accepts a file name, and the index shows it.

### 14.6 `Now`, `Ignore` and the menu of `Add game`

`Now`:

| State | Content |
|---|---|
| fn8 records a game | The status symbol of section 3.3, the name (`Status.game`), and the button `Ignore` |
| No game | The empty frame symbol and `None` |

`Ignore` is for a program that is not a game (a capture tool, a player), and for a game that the user does not want in clips. It applies to the program that fn8 records now. The first rule that fits:

1. The program is below the folder of a scan game: the same as the switch of that game, to off.
2. An entry of `games.allow` fits the program: the same as the switch of that row, to off.
3. Else: append the full path of the program to `games.deny`. The index gets a new row with the source `Added`, and it is off.

Then: fn8 stops the buffer for that program, `Now` shows `None`, the row has the frame for 2 s, and the snackbar `Ignored` has the name and `Undo`. The switch of the row turns the program on again at each later time.

The menu of `Add game`:

1. It lists each program that has a window now, in the order of the file name. One item: the file name, then the name of its folder in the hint color. The `title` is the full path.
2. It leaves out: fn8, each program of the built-in list of programs that are not games (browsers, players, capture tools, launchers), and each program that fn8 records already at its next focus in each window size. The engine decides: `fn8_games::GameIndex::offers_to_add` (WP-U4).
3. A scan game that is off, and each game while `Auto start` is off, is in the menu: the user gets the same fix in the same place.
4. After a separator: `Browse…`. With no program to list, the menu has only `Browse…`.
5. The first item is active when the menu opens. Up, Down and Enter select. Esc closes the menu and gives the focus back to `Add game`.

### 14.7 `Folders`

1. One cell for each entry of `games.folders`: the path and a cross. A path that is longer than 240 px is cut, and the `title` has the full path. The cells wrap to a second line.
2. `Add folder` is a button with the plus symbol and 2 words. WP-G2 builds this row with a plus symbol only: change it. The owner did not find the plus symbol of `Always`.
3. A missing folder (the drive is not connected, or the folder is gone): the cell has the warning mark (mid gray, exclamation mark) at its left, and its `title` is `E:\Itch is missing`. The tooltip of the row says what follows (section 10.6). The folder stays in the config, and its games come back with the drive.
4. The games of a folder are rows of the index with the source `Folder`. The `title` of the row gives the folder.
5. fn8 refuses a folder that cannot hold games (WP-U4, `fn8_games::can_be_library`): a drive root; the Windows folder, a folder that holds it, or a folder below it; a folder that is or holds a Program Files folder, `%ProgramData%` or the profile folder of the user; the folders Desktop, Documents, Downloads, Music, Pictures, Videos, `AppData\Local` and `AppData\Roaming` of the user (asked from the shell, because a user can move them). A folder below a folder of the last 2 groups can hold games: `C:\Program Files\Epic Games`, `Documents\Games`. The app asks the backend (no copy of the rule in the UI), and the scan and the recorder ignore such a folder in the settings file.

### 14.8 The shortest paths

The case of the brief: "my game runs and fn8 does not record it". Start: the section Games. End: fn8 records the game at its next focus.

| Step | Click | Key |
|---|---|---|
| 1 | `Add game` | A |
| 2 | The program in the menu | Down to the program, then Enter |

2 clicks. The target was 2 or fewer. `settings-games-add.html` shows the screen after click 1, and `settings-games-added.html` after click 2.

| Task | Clicks |
|---|---|
| My game runs and fn8 does not record it | 2 |
| The same, and the row of the game is visible and off | 1: its switch |
| The same, because `Auto start` is off | 1: `Auto start` (each game), or 2: `Add game` (this game only) |
| fn8 records a program that is not a game | 1: `Ignore` |
| Turn a game off, or on again | 1: its switch |
| Find the games that are off | 1: `Off` |
| Add a folder with games | 1, then the folder picker |
| Add a program that does not run | 2, then the file picker |
| Remove a folder or an added program | 1 |

A program of the built-in list of programs that are not games is not in the menu. `Browse…` adds it, and `games.allow` wins over that list.

### 14.9 States and text

States with no color (additions to section 9):

| State | Signal |
|---|---|
| Game is on | The cell `On` is inverse and bold. The name has the text color. |
| Game is off | The cell `Off` is inverse and bold. The name is gray (`--text-tertiary`). |
| Scan game while `Auto start` is off | The switch is disabled: no fill, and the bold cell still gives its state. The name is gray. |
| Row that is new | 2 px frame in the text color for 2 s |
| Folder is missing | Warning mark in its cell |
| `Off` filter is on | The button has the pressed look (`aria-pressed="true"`), and the count is `2/44` |
| Menu is open | `Add game` has the pressed look and `aria-expanded="true"` |

More states:

1. No game (`settings-games-empty.html`): the count is `0`. In the place of the index: the mark `i`, `No games` and a help glyph.
2. No search result: the mark `i`, `No match` and the button `Clear`, as in the library (section 5.7).
3. `Off` is a toggle button with the count of the rows that are off. It shows only if a row is off. Pressed, the index shows only those rows. It works together with the search. A row that the user turns on stays visible until the filter changes.
4. Search looks in the name, the source and the entry of an added program. It is not case-sensitive. The found text is inverse in the name. The field, its key `/` and its Esc rule are the same as in the library (section 5.7).
5. `Auto start` off (`settings-games-auto-off.html`): the switch of each scan game is disabled. An added program keeps its switch. The tooltip of `Index` changes (section 10.6).

Snackbars (additions to section 10.4):

| Event | Symbol | Text | Then |
|---|---|---|---|
| `Add folder` | Check | `Folder added` | The count of new games: `3 games` |
| `Add folder` with a folder that cannot hold games (section 14.7 rule 5) | Cross | `Not a game folder` | |
| `Ignore` | | `Ignored` | The name, and the button `Undo` with the hint `Ctrl+Z` |
| Remove of a folder or of an added program | | `Removed` | The path or the name, and the button `Undo` with the hint `Ctrl+Z` |

### 14.10 Names for a screen reader, and the markup of a row

| Element | Name |
|---|---|
| The index (`ul`) | `aria-label="Index"` |
| A row (`li.game`) | `aria-label="Hades II, Steam"`: the name and the source |
| The switch of a row (`button.game-toggle`, `role="switch"`) | `aria-label="Record Hades II"`, with `aria-checked="true"` or `"false"` |
| Remove of an added program | `aria-label="Remove osu!.exe"` |
| Remove of a folder | `aria-label="Remove D:\Games"` |
| Warning mark of a missing folder | `role="img"`, `aria-label="Missing"` |
| `Ignore` | `aria-label="Ignore Valorant"`, `title="Ignore Valorant: fn8 never records it"` |
| `Add game` | `aria-haspopup="menu"`, `aria-expanded`, `title="Add a program as a game (A)"`. The menu: `aria-label="Add game"`. |
| `Off` | `aria-label="Off only"`, `title="Off only"`, `aria-pressed` |
| Search | `aria-label="Search games"` |

1. `aria-checked` on the switch is the only place for the state of a game. The styles read it: the inverse cell (`.game-toggle[aria-checked="true"] .switch-cell--on`) and the gray name (`.game:has(.game-toggle[aria-checked="false"])`). Thus the look cannot disagree with the state.
2. The styles are in `components.css` under `Settings: Games (the index)`: `.settings-pane--fill`, `.settings-group--fill`, `.game-head`, `.game-list`, `.game`, `.game-toggle`, `.game-empty`, `.menu-anchor`, `.exe-path`. No token is new.

### 14.11 Keyboard

Each action of the section works with the keyboard.

1. Tab order: `Auto start`, `Now` (`Ignore`), `Folders` (each cross, `Add folder`), `Index` (`Off`, Search, `Add game`), the index, the status bar. Each help glyph is a stop before its control.
2. The index is one Tab stop, as the game list of the library (section 5.2). The focus is on the switch of one row. Up and Down move by one game. Home and End go to the first and the last game. Page Up and Page Down move by one page. The row with the focus scrolls into view.
3. Space or Enter changes the switch. Del removes an added program.
4. `A` opens the menu of `Add game`. `/` and Ctrl+F put the focus in Search. A letter key types a letter while a field has the focus.
5. Ctrl+Z is `Undo` while a snackbar with `Undo` shows.

The Keys list of the section Games (`settings-games-keys.html`). It replaces the list of section 10.7 while this section shows:

| Key | Text | What it does |
|---|---|---|
| Tab | `Next` | |
| Up/Down | `Move` | In the section list: the section, as before. In the index: one game. |
| Space | `On/Off` | The switch of the game with the focus |
| Del | `Remove` | An added program in the index |
| A | `Add game` | Opens the menu |
| / | `Search` | |
| Ctrl+Z | `Undo` | |
| Ctrl+1 | `Library` | |

No conflict: the settings used only Tab, Up/Down, Ctrl+1, Ctrl+, and `?` before. `/` and Ctrl+Z do the same as in the library. Up/Down act on the list that has the focus. `A` has no Ctrl, and it is off while a field has the focus and while `Key` waits for a new save key (a different section). The save key (F8) is not a key of the UI.

### 14.12 Checks (additions to section 12)

| Check | Fails when |
|---|---|
| mockups: games | A row of the index (`.game`) has no accessible name, or its name does not contain the name that it shows. A row does not have exactly 1 switch. The switch (`.game-toggle`) is not a button, does not name the game, or has no state (`aria-checked` or `aria-pressed`, `true` or `false`). The bold cell of the switch does not agree with that state. A switch is outside a row. |
| mockups: games, the list | The index (`.game-list`) has no name or does not scroll. The index ends below the window. The index makes a container or the page higher than its box (the list must scroll, not the page). No mockup has an index of 40 games or more. |
| mockups: overflow | Also for the head of the index, each row and each folder cell |
| mockups: words | The source of a row (`.game-source`) is a label (3 words or fewer) |

The self-test has 77 cases now (section 13.3 says 65). The 12 new cases: an index of 40 games that scrolls (must pass), the real mockups (must pass), and 10 bad inputs: no name on a row, a name that is not the name of the game, no state on a switch, a switch that does not name the game, a switch that is not a button, a row with no switch, a game that is off and looks on, an index of 40 games that does not scroll, an index of 40 games that makes the page higher, and mockups with 39 games in the longest index.

### 14.13 Decisions that the integrator must know

Contract change requests (the design works without each of them, with the limit that the row gives). WP-G2 made both changes in fn8 0.1.172, and WP-U4 uses them:

| # | File | Change | Without it |
|---|---|---|---|
| 1 | `crates/fn8/src/game.rs` (`GameController`, WP-G2) | After a config reload: if an entry of `games.deny` fits the game that is armed, fn8 disarms it. Today the doc comment says: "The armed game stays armed, also if the new rules would not arm it." | `Ignore` and a switch to off apply when the program ends. Until then fn8 records it, and `Now` shows its name. |
| 2 | `crates/fn8-types/src/ipc.rs` (`Status`) | A new field with the full path of the program of the armed game, for example `game_path: Option<PathBuf>`. | The UI takes the program that runs and that has the name `Status.game` by the name rule of WP-G2 section 5. If there is not exactly 1 such program, `Ignore` is disabled. (WP-U4: `Ignore` is disabled when `Status.game_path` is `null`.) |

More decisions:

1. No config field is new. `games.allow`, `games.deny` and `games.folders` hold all that the section shows.
2. The UI needs from `fn8-ui.exe` (WP-U4): the games of the scan (name, source, folder), which folders of `games.folders` are missing, and the programs that have a window with their full path. The filter of the menu (section 14.6 rule 2) needs the decision function of `fn8-games`. WP-U4 built them as the commands `scan_games`, `game_programs`, `check_game_folder` and `pick_program` (full path).
3. `Ignore` of a program that fn8 knows from the name list of its index file (WP-G2 section 2, `games`) writes the full path to `games.deny`. `games.deny` wins over that list.
4. The component sheet (`components.html`) shows the menu `Add game` of section 14.6 (WP-U4). The old menu `Add program` with the item `Other` is gone.
5. The switch of a scan game while `Auto start` is off has `aria-disabled="true"`, not `disabled` (WP-U4): it keeps the keyboard focus, so Up and Down still move through the index. The look is the same.
6. The menu of the mockups lists `Code.exe`. The real menu leaves it out, because `code.exe` is in `not_games` of the index file. The browser mock keeps the 3 programs of the mockup.
7. A headless browser hides scroll bars, so `settings-games-many.html` shows no scroll bar. The product shows the square scroll bar of section 3.1 in the 10 px at the right of the rows.
8. Nobody used this design with a real pointer or a real keyboard. The mockups are static. The owner must accept the look.

### 14.14 Not in this version

| Left out | Reason |
|---|---|
| A name that the user gives to an added program | It needs a config field. The file name is enough to find the row, and the clips get the name rule of WP-G2. |
| A menu to sort, a filter for each source | The search finds a name and a source (`steam`). 200 games need no more. |
| Cover art, icons, "last played", play time | The owner wants a minimal list of text. fn8 reads no such data. |
| A mark in the index for the game that fn8 records now | `Now` is 2 rows above the index, with the fix (`Ignore`). |
| Settings for one game: its own key or limit | The size limit and the Advanced settings decide the Discord fit, so they stay global. Section 14.15 gives the 4 settings that a game can change. |
| A drop of a program file on the window | `Add game` and `Browse…` do the same in 2 clicks. |
| A button to scan again | The scan runs when the section opens and takes less than 1 s. |

### 14.15 The settings of one game (WP-MD7)

Status: built by WP-MD7, 2026-12-19, from the Medal gap list (tier A+). Medal lets the user change the settings for one game, with a reset to the default. Use cases: a longer clip for a slow game, `Sharp` for a game where the picture matters, no microphone in a game for one player.

A row of the index gets 2 parts at its right end and in its name column:

| Part | Content |
|---|---|
| `More` | A button with the symbol `...`, 24 px, at the right of the switch. It opens a menu with one item: `Settings`. In the lower half of the index the menu opens upward, so the index does not cut it. |
| `Custom` | A tag in the look of `.kind-tag`, after the name, only for a game with its own settings (the owner's word, 2026-12-19). Its `title` lists them: `Custom settings: 60 s, Mic off`. |

`Settings` shows the panel of the game in the place of the head and of the index. The rows `Auto start`, `Now` and `Folders` stay. The panel has:

1. A head of 44 px: the button `Index` with the back symbol, the name of the game, a help glyph, and `Reset` at the right. `Reset` is disabled while each row is `Default`.
2. 4 settings rows, each with a label, a help glyph and a control. Each control has `Default` first, then the values of the global row: `Length` (a select with the lengths of Settings > Clip), `Profile` (`Fluid`, `Sharp`, `Classic`), `Microphone` and `Discord voice` (`Off`, `On`). The help glyph gives the global value that `Default` stands for: `Default is 30 s, the length in Clip.`
3. No row for the size limit or for Advanced: they decide the Discord fit, so they are the same for each game. The help glyph of the head says so.
4. A new length or profile of the game that fn8 records now (its row fits `Status.game_path`) starts the buffer again: the panel shows the info bar `Buffer restarts`, as the rows of Settings > Clip do.

Each change writes `games.overrides` at once, and nothing else. The key is the key of the row: the folder of a scan game, or the entry of an added program as it is in the config. A row whose controls are all `Default` (also after `Reset`) has no key, and a key with no value shows no tag. Remove of an added program removes its key too, and `Undo` gives it back.

The recorder fits each key to the program as an entry of `games.allow` fits it (section 14.2, `Fits`, `fn8_games::Entry`). When several keys fit one game, they merge field by field: each field comes from the most specific key that sets it, in this order: the full path of the program, its file name, then the folders, the deepest first. A key leaves its empty fields to the next key. Example: `D:\Games\Celeste` with `Length 90 s` and `celeste.exe` with `Microphone Off` give both.

The recorder takes the settings of the game when it arms: the log line of the arm ends with `Custom settings: clip 60 s, mic off.` A change of the settings of the armed game applies as the same change of the global setting: a new length or profile starts the buffer again (after a running save), a new microphone or Discord voice restarts the audio. A change for another game applies at its next arm.

Names and keys:

| Element | Name |
|---|---|
| `More` of a row | `aria-label="More for Hollow Knight"`, `aria-haspopup="menu"`, `aria-expanded`. The menu: `aria-label="More for Hollow Knight"`. |
| The panel (`section.game-panel`) | `aria-label="Settings of Hollow Knight"` |

1. `More` is not a Tab stop, as Remove. Shift+F10 or the context menu key on the switch of a row opens it. The Keys list gets `Shift+F10` `More`.
2. The panel takes the focus on its first control. Esc and `Index` close it and give the focus back to the switch of the row. While the panel shows, the keys `A`, `/` and Ctrl+Z of the index are off.

## 15. Resolution, Advanced, GPU and the export queue (WP-D10)

Status: built by WP-U6, 2026-12-06. The owner said yes to the screens and to the words (answer `yes, b, wait yes format no, 1`). The contract is `crates/fn8-types/src/config.rs` and `budget.rs`. WP-H1 (recorder), WP-X3 (export) and WP-X4 (queue engine) build the parts behind the screens.

The owner said: "First implement 1080p60 option resize option for higher resolution, also higher quality limits -> which should be flagged advanced mode, an export queue, optimize export speeds and add support to amd using the most cost optimized option there is."

If this section and sections 3 to 14 disagree, this section is correct.

The design in 5 lines:

1. Settings > Clip gets one row, `Resolution`, and one switch, `Advanced`. With `Advanced` off, nothing else is new.
2. `Advanced` is the head of a group. On: 7 rows show below it, and `Limit` gets the large limits.
3. The export panel keeps its 4 targets. With `Advanced` on, `Custom` has a size mode: `Limit`, `Bitrate` or `Quality`.
4. `Export` adds a job to the queue. The editor does not lock.
5. The queue is a `Queue` button in the status bar of each screen. A click opens the list above it.

### 15.1 New words (the owner said yes)

| # | Word | Where | Meaning |
|---|---|---|---|
| 1 | `Resolution` | Row of Settings > Clip. Field of the `Custom` target (it replaces `Height`). | The height of the picture of a clip |
| 2 | `Auto`, `720p`, `1080p`, `1440p`, `4K` | Values of `Resolution`. `Auto` is also a value of `Floor` and of `GPU`. | `Auto`: fn8 picks |
| 3 | `Advanced` | Group head and switch in Settings > Clip | The mode that shows the advanced rows |
| 4 | `100 MB`, `500 MB`, `1 GB` | Values of `Limit` with `Advanced` on | |
| 5 | `Size` | Row of `Advanced` | How fn8 sets the size of a clip |
| 6 | `Quality` | Value of `Size` | One picture quality, no size limit |
| 7 | `No limit` | The row `Limit` and the predicted size, while the size mode is `Bitrate` or `Quality` | |
| 8 | `Mbps` | Unit of the bitrate field (before: only in tooltips) | |
| 9 | `Floor`, `bpp` | Row of `Advanced` and its unit | The quality floor in bits per pixel |
| 10 | `Speed`, `Fast`, `Balanced`, `Slow` | Row of `Advanced` and its 3 values | The encoder speed against the quality |
| 11 | `Audio bitrate` | Row of `Advanced` (it replaces `Bitrate` of the section Audio) | |
| 12 | `GPU` | Row of `Advanced` | The graphics card that records and exports |
| 13 | `Queue` | Button of the status bar, name of the list | The export queue |
| 14 | `Queued` | A job that waits. The `Export` button for 2 s. | |
| 15 | `Cancelled` | A job that the user stopped | |
| 16 | `No exports` | The empty queue | |

Words of version 2 with a new place: `Limit` and `Bitrate` (values of `Size`), `Max FPS` (row of `Advanced`), `Encoder` (row of `Advanced`), `Custom`, `None`, `Missing`, `Off`, `Low quality`, `Clear`, `Retry`, `Copy`, `Folder`, `Cancel`, `Copied`, `Saved`, `Export failed`.

Words of `Wait for game` (section 15.8): `Wait for game`, `Waiting`, `Run now`.

The owner chose `b` for the 2 words with 2 meanings: the values of `Speed` are `Fast`, `Balanced`, `Slow` (`advanced.encoder_speed = "slow"`), so `Quality` means only the size mode. `Speed` stays the name of the row; the editor has `SPEED` for the play speed of a part, in a different screen.

### 15.2 Mockups

21 pages, each in dark and light (42 screenshots in `design/v2/screenshots/`). All graphics cards, clips and numbers are invented. The PC of the mockups has a screen of 2560 x 1440.

| Mockup | Content |
|---|---|
| `settings-advanced-off.html` | `Advanced` is off: the new row `Resolution` with `1080p`, and the switch. The tooltip of `Advanced` is open. |
| `settings-resolution-smaller.html` | `1440p` on a game picture of 1920 x 1080: fn8 records 1920 x 1080 |
| `settings-resolution-low.html` | `1440p` in 20 MB: the info bar `Low quality` |
| `settings-advanced.html` | `Advanced` is on: `Limit` with 6 values, and the 7 rows |
| `settings-advanced-bitrate.html` | `Size` is `Bitrate`. `Limit` shows `No limit`. |
| `settings-advanced-quality.html` | `Size` is `Quality`. `Floor` is disabled. |
| `settings-advanced-gpu.html` | The GPU list is open: `Auto`, 3 graphics cards with their encoders, 1 with none. `Limit` and `Floor` have a custom value. |
| `settings-advanced-amd.html` | AMD graphics card: `Encoder` shows `av1_amf 1920x1080 60 fps 4.94 Mbps` |
| `settings-advanced-no-av1.html` | A graphics card with no AV1 encoder: a warning mark at `Profile` and at `Encoder` |
| `settings-advanced-no-encoder.html` | A graphics card with no encoder: the error state |
| `editor-export-advanced.html` | The export panel with `Advanced` on: `Custom`, `Limit` 100 MB, `1080p` |
| `editor-export-bitrate.html` | `Custom` with a bitrate: `No limit` |
| `editor-export-quality.html` | `Custom` with a quality value: the predicted size is an estimate |
| `editor-export-queued.html` | A moment after `Export`: the button shows `Queued`, the editor is not locked |
| `editor-export-done.html` | The job is done: the snackbar `Copied` |
| `export-queue.html` | The queue in the library: 1 job runs, 2 wait, 2 are done |
| `export-queue-running.html` | The queue in the editor: 1 job runs |
| `export-queue-done.html` | 5 done jobs. The keyboard focus is on a job. |
| `export-queue-failed.html` | A failed job, a cancelled job, a done job |
| `export-queue-empty.html` | The queue in the settings: `No exports` |
| `export-queue-waiting.html` | `Wait for game` is on and a game records: 3 jobs wait, the info bar `Waiting` with `Run now` |

The older mockups do not show the `Queue` button. In the product, each screen with a status bar has it. `settings.html` shows the section Clip of version 2 (the rows `Output` and `Format`). `settings-advanced-off.html` shows the section as it is now.

### 15.3 Settings > Clip: `Resolution`

The rows of the section, in this order: `Length`, `Limit`, `Resolution`, `Profile`, `Auto copy`, then the group `Advanced`.

1. `Resolution` has 5 segments: `Auto`, `720p`, `1080p`, `1440p`, `4K`. It writes `clip.resolution`: `"auto"`, `"720p"`, `"1080p"`, `"1440p"`, `"2160p"`.
2. `Auto` is the behavior of version 2: the size budget picks the picture.
3. A fixed size always has the highest frame rate: the value of `Max FPS` (60 with `Advanced` off).
4. At the right of the segments: the output format as data, `1920 x 1080 · 60 fps`. This is the prediction that the row `Profile` had. It follows the length, the limit, the resolution, the profile and the source. The source is the picture that fn8 records now. With no game: the main screen.
5. All 5 segments are on at all times. The game or the screen can change, and the setting stays valid.
6. A fixed size above the source: fn8 records the size of the source, because fn8 never makes a picture larger. The output format shows that size, with the mark `i` before it and a help glyph after it (`settings-resolution-smaller.html`).
7. A fixed size under the quality floor (`OutputFormat.below_quality_floor`): the info bar `Low quality` shows below the row (`settings-resolution-low.html`). It has the warning mark, so the state needs no hue. Its tooltip gives the limit that the size needs: (floor x width x height x frame rate + audio bitrate) x length / 8 / 0.95, as whole MB, rounded up.
8. With `Auto`, the info bar `Low quality` and its tooltip are as in version 2.
9. A change while the recorder is buffering shows the info bar `Buffer restarts` (section 7.2 rule 7).
10. The row `Profile` has no output format now. Its tooltip gives the bitrate and the memory, as before.

Measured in the mockups at 1280 x 800: the longest state of the row (`1440p` above the source: 5 segments, mark, data, help glyph) is one line of the 640 px.

### 15.4 `Advanced`: the switch and its rows

The head of the group is one line: `ADVANCED`, a help glyph, the line of each group head, and the switch at the right. It writes `advanced.enabled`.

With `Advanced` off:

1. No row shows below the head.
2. The values of the advanced fields stay in the config file. They have no effect (`Config::clip_encode`).
3. `Limit` shows the limit in effect: a stored limit above 50 MB shows as `50 MB`. `Max FPS` (section Capture) shows 60 for a stored value above 60. The stored value stays until the user selects a value.
4. The custom field of `Limit` accepts 1 to 50 MB.

With `Advanced` on:

1. `Limit` has 6 segments: `20 MB`, `50 MB`, `100 MB`, `500 MB`, `1 GB`, `Custom`. The custom field accepts 1 to 10000 MB.
2. While `Size` is `Bitrate` or `Quality`, the control of `Limit` is the mark `i` and `No limit`. The row stays in its place, and its tooltip gives the reason.
3. 7 rows show below the head, in this order: `Size`, `Floor`, `Max FPS`, `Audio bitrate`, `Speed`, `GPU`, `Encoder`. The first 4 rows set the picture and the size. The last 3 rows are about the encoder.
4. The row `Max FPS` of the section Capture does not show. The row of `Advanced` is the control of the same field, with the same name and 5 values.

One more change, for `Advanced` on and off: the row `Bitrate` of the section Audio is gone. The contract uses 256 kbps while `Advanced` is off, so the row had no effect. With `Advanced` on, `Audio bitrate` is the control.

The section fits the pane: with `Advanced` on it is 624 px high in a pane of 732 px (window 1280 x 800), so the pane does not scroll.

### 15.5 Each control and the config field that it writes

Each change writes `config.toml` at once. "Remove the key" gives the default of the contract (`None`).

| Control | Kind | Values | Config field | Default |
|---|---|---|---|---|
| `Resolution` | Segments | `Auto`, `720p`, `1080p`, `1440p`, `4K` | `clip.resolution` = `"auto"`, `"720p"`, `"1080p"`, `"1440p"`, `"2160p"` | `Auto` |
| `Advanced` | Switch | `Off`, `On` | `advanced.enabled` | `Off` |
| `Limit` | Segments, and a field for `Custom` | `Advanced` off: `20 MB`, `50 MB`, 1 to 50 MB. On: also `100 MB`, `500 MB`, `1 GB`, 1 to 10000 MB. | `clip.limit_bytes` = MB x 1,000,000. `1 GB` = 1,000,000,000. | `20 MB` |
| `Size` | Segments | `Limit`, `Bitrate`, `Quality` | `advanced.size_mode` = `"limit"`, `"bitrate"`, `"quality"` | `Limit` |
| `Size`, with `Bitrate` | Number field and `Mbps` | 1 to 200 | `advanced.video_bitrate` = Mbps x 1,000,000 | 20 |
| `Size`, with `Quality` | Slider and the number | 1 to 100 | `advanced.quality` | 80 |
| `Floor` | Segments | `Auto`, `Custom` | `Auto` removes the key `advanced.min_bits_per_pixel` | `Auto` |
| `Floor`, with `Custom` | Number field and `bpp` | 0.005 to 0.200, step 0.005 | `advanced.min_bits_per_pixel` | The floor of the codec |
| `Max FPS` | Segments | 30, 60, 120, 144, 240 | `capture.max_fps` | 60 |
| `Audio bitrate` | Select | 96, 128, 160, 192, 256, 320 kbps | `audio.bitrate` = kbps x 1,000 | 256 kbps |
| `Speed` | Segments | `Fast`, `Balanced`, `Slow` | `advanced.encoder_speed` = `"fast"`, `"balanced"`, `"slow"` | `Balanced` |
| `GPU` | Select | `Auto`, then each graphics card | `Auto` removes the key `advanced.gpu`. A graphics card writes its name (the DXGI description). | `Auto` |
| `Encoder` | Data | `Status.encoder` | None | |

More rules:

1. `Floor` with `Auto` shows the floor of the codec as gray data at the right: `0.035 bpp` for AV1, `0.050 bpp` for H.264.
2. `Floor` is disabled while `Size` is `Quality`, because that mode has no bitrate. The bold cell still gives the value. The tooltip gives the reason.
3. The values 30 to 240 of `Max FPS` are on at all times. A value above the frame rate of the game adds no picture.
4. The recorder status of the top bar follows the size mode: `Valorant · 30 s · 100 MB`, `Valorant · 30 s · 20 Mbps`, `Valorant · 30 s · Quality 80`. The `aria-label` follows: `Buffering: Valorant, 30 s, Quality 80`.
5. A clip that fn8 saved with `Bitrate` or `Quality` has no limit. Its size badge is a frame with the size and no mark: `212 MB`. Hidden text for a screen reader: `Size: `. Such a clip is never over its limit, so its main button is `Copy`.
6. A large limit does not give a large file. In the mode `Limit`, fn8 uses 0.2 bits per pixel at most (`budget::MAX_BITS_PER_PIXEL`). The tooltip of `Limit` says this. The tooltip of `Profile` gives the bitrate in effect.

### 15.6 `GPU` and `Encoder`

The list of `GPU` (`settings-advanced-gpu.html`):

1. The first item is `Auto`. Then one item for each graphics card of the PC: its name at the left, its encoders at the right as data: `AV1 · H.264`, `H.264`, or `None`.
2. A graphics card with `None` is disabled: gray, `aria-disabled="true"`. The user cannot select it.
3. The selected item is bold (`aria-checked="true"`). The item with the keyboard focus is inverse, as in each menu.
4. The list opens below the select. With no room below, it opens above.
5. A saved graphics card that is not in the PC: a warning mark and `Missing` show before the select, as for `Mic device`. The select shows the saved name. fn8 uses `Auto` (the contract), and the config keeps the name.
6. A PC with one graphics card has 2 items: `Auto` and that card.

`Encoder` shows the text of `Status.encoder` as the recorder gives it. The user can select the text.

| State | Mark | Data | Tooltip |
|---|---|---|---|
| The encoder works | None | `av1_nvenc 2560x1440 60 fps 25.21 Mbps`. AMD: `av1_amf 1920x1080 60 fps 4.94 Mbps`. | `The encoder that the recorder uses now.` |
| No AV1 (the text has `(no AV1)`) | Warning (mid gray, exclamation mark) | `h264_amf (no AV1) 1600x900 60 fps 4.94 Mbps` | `This graphics card has no AV1 encoder, so fn8 uses H.264.` |
| No encoder (`Status.state` is the error state) | Failed (inverse cross) | `Status.error`, bold: `No video encoder on this GPU` | `This graphics card has no video encoder, so select a different GPU.` |
| The buffer is off, and the recorder gives no text | None | `Off`, gray | `The encoder that the recorder uses now.` |

The encoder status in the other places does not change its form. Only the data is new:

| Place | AMD with AV1 | No AV1 | No encoder |
|---|---|---|---|
| First run, step 1, line `Encoder` | Check mark, `av1_amf 1920x1080 60 fps 4.94 Mbps` | Check mark, `h264_amf (no AV1) 1600x900 60 fps 4.94 Mbps` | Inverse cross, `No video encoder on this GPU`, `Retry`. `Next` is disabled. |
| Row `Profile` | | Warning mark, `No AV1`, help glyph (as in version 2) | |
| Recorder status of the top bar | | | Error state: triangle, `No video encoder on this GPU`, bold |
| Library | | | The error info bar with `Retry` and `Details` (section 10.5) |

The tooltip of the failed line in the first run (section 10.7) changes to: `fn8 needs an NVIDIA or AMD graphics card with a video encoder and a current driver.`

### 15.7 The export panel of the editor

With `Advanced` off, the panel is as in section 6, with 3 changes:

1. `Export` adds a job to the queue (rules below).
2. The field `Height` of the `Custom` target has the name `Resolution`. Its values are `Auto` and each of `720p`, `1080p`, `1440p`, `4K` that is not above the clip. `Auto` replaces `Source`. The meaning is the meaning of the setting (section 15.3).
3. The field `Limit` of the `Custom` target accepts 1 to 50 MB.

With `Advanced` on (`editor-export-advanced.html`), the `Custom` target has these fields:

| Line | Control | Values |
|---|---|---|
| 1 | 3 segments as wide as the fields, with no label (`aria-label="Size"`) | `Limit`, `Bitrate`, `Quality` |
| 2 | The value of the mode. The label is the name of the mode. | `Limit`: 1 to 10000 `MB`. `Bitrate`: 1 to 200 `Mbps`. `Quality`: a slider and the number, 1 to 100. |
| 3 | `Resolution`, a select | As with `Advanced` off |
| 4 | `FPS`, a select | 30, 60, 120, 144, 240, and none above the frame rate of the clip |

1. The 4 targets and their keys (1 to 4) stay. There is no target for each large limit: `Custom` with `Limit` is that target.
2. A new `Custom` target starts with `Limit`. The values of `Bitrate` and `Quality` start with the values of Settings.
3. The targets `Original`, `Fit 20 MB` and `Fit 50 MB` use the settings in effect: the resolution, the floor, the speed, the GPU. The panel shows what `plan()` returns.
4. A large limit does not give a large file (section 15.5 rule 6). Example of the mockup: 100 MB for 20 s at 1920 x 1080 and 60 fps gives 62.5 MB. The predicted size shows `62.5/100 MB`.

The predicted size of a target with no limit (`Bitrate`, `Quality`):

| Part | With a limit | No limit |
|---|---|---|
| Figure | `62.5`, `/100 MB`, a check mark or an inverse cross | `50.3`, `MB`, no mark |
| Below the figure | The bar with the tick at the limit | One line: the mark `i`, `No limit`, a help glyph |
| Data | `1920 x 1080 · 60 fps · 20.0 s` | The same |
| Badge in the row of the target | `62.5/100 MB` with a mark | `50.3 MB`, a frame with no mark |

With `Quality`, the size depends on the picture, so the figure is an estimate: `~88`. The badge shows `~88 MB`.

`Export` (section 16.4 replaces the button by `Save` and `Save as new`; rules 1, 3, 4 and 5 apply to both, rule 2 applies to `Save as new`, and sections 16.4 to 16.7 replace rules 6 and 7 and the copy of a new clip):

1. A click (or Ctrl+Enter) adds one job to the queue. The job keeps the edits, the target and the settings of that moment. A later edit does not change it.
2. For 2 s the button shows a check mark and `Queued`, and it does nothing. Thus a double click makes one job. Then the button is `Export` again.
3. The panel, the tools row and the timeline do not lock. The user can edit, export again with a different target, or go back to the library.
4. The states `Exporting` and `Done` of section 6.7 are gone. The `Queue` button shows the progress. A snackbar shows the result (section 15.8).
5. The error info bars of the panel (`Export failed`, `Smooth missing`, `Smooth failed`, `Text failed`) are gone. The title of the error is in the row of the failed job. The info bars before an export stay: `Low quality`, `30 fps`, `Game running`, `Already fits`, `Needs Export`.
6. `Save copy` and `Copy` do not change. They are instant and make no job.
7. The tooltip of `Export` is: `Export adds the clip to the queue, and the last export copies the new clip.`

The copy rule: when a job is done, fn8 copies the new clip only if no later job with a copy runs or waits. Thus one export copies as before, and 3 exports change the clipboard one time, at the end. `Fit` of several selected clips does not copy (section 5.6).

The panel fits the window: with `Advanced` on, `Custom` selected and the `Smooth` row, the content is 596 px high in a panel of 688 px (measured in `editor-export-advanced.html`). An info bar of 36 px still fits.

### 15.8 The export queue

Where it lives: a `Queue` button in the status bar, and a list that opens above it. Reason: the status bar is on each screen, so the queue is 1 click or 1 key away in the library, the editor and the settings, and it takes no room while it is closed. A section of the library sidebar is not visible in the editor, where an export starts.

The `Queue` button is at the right of the status bar, at the left of `Keys`. It is the indicator on each screen:

| Jobs | Button | `aria-label` |
|---|---|---|
| None | `Queue` and the hint `Q` | `Queue: no exports` |
| A job runs | `Queue`, the count of the jobs that run or wait, a meter of 56 px for the job that runs, the percent | `Queue: 1 running, 2 queued, 62%` |
| No job runs, 1 or more failed | Inverse button: `Queue`, a cross, the count of the failed jobs | `Queue: 1 failed` |
| No job runs, none failed, 1 or more done | `Queue`, a check mark, the count of the done jobs | `Queue: 5 done` |
| `Wait for game` holds the jobs (no job runs) | `Queue`, the count of the jobs that wait, the waiting symbol | `Queue: 3 queued, waiting for the game` |

The button has `aria-haspopup="dialog"`, `aria-expanded` and `title="Queue (Q)"`. While the list is open, the button has the pressed look.

The list (`export-queue.html`):

1. It is 640 px wide (before section 16.10: 600 px). It is at the right, 8 px above the status bar, as the Keys list. It is 60% of the screen height at most, and then the list scrolls.
2. The head, 36 px: `QUEUE`, the count of the jobs in the list, then at the right `Wait for game` with a help glyph and a switch, and `Clear`.
3. One row of 32 px for each job: the mark of its state, the title of the clip (or the game and the time), the target, then the progress or the actions.
4. The target as data: `Original`, `Fit 20 MB`, `Fit 50 MB`. For `Custom`: its value, `100 MB`, `20 Mbps` or `Quality 80`.
5. Order: the job that runs, then the jobs that wait in the order of the queue, then the finished jobs, newest first. A stronger line is between the jobs that wait and the finished jobs.
6. A click on the `Queue` button or the key Q opens and closes the list. Esc and a click outside close it. The Keys list closes when the queue opens, and the queue closes when the Keys list opens.
7. An export does not open the list.
8. `Wait for game` writes `ui.wait_for_game` (default on since 2026-12-09; before: off). While it is on and the recorder records a game (`Status.state` is buffering or saving, and `Status.game` is set), the queue starts no new job; a job that runs finishes. Below the head, the info bar `Waiting` gives the game and the button `Run now`: a click starts the jobs that wait at that moment, also while the game records; a later job waits again. When the game closes, the queue starts again (`export-queue-waiting.html`).
9. A close of the window while a job runs or waits hides the window. The queue finishes, then the app exits. There is no question. With an empty queue, a close exits at once. A second start of `fn8-ui.exe` shows the hidden window again. Each other exit (the system, an update) cancels the jobs and deletes the `.part` file.

The states of a job:

| State | Mark | Name | End of the row |
|---|---|---|---|
| Runs | Play triangle | Text | A progress bar, the percent, Cancel (cross) |
| Waits | 3 squares, dashed frame | Text | `Queued`, Cancel (cross) |
| Done | Check mark | A button: a click opens the new clip in the editor | The size badge of the new clip, `Copy`, `Folder` |
| Failed | Inverse cross | Text | The title of the error in bold (`Export failed`, `Smooth missing`, `Smooth failed`, `Text failed`), `Retry`. The `title` of the error has the sentence of section 10.5. |
| Cancelled | Minus | Gray text | `Cancelled`, `Retry` |

The actions:

| Action | Where | Result |
|---|---|---|
| Cancel | A job that runs or waits | A job that runs stops in 1 s and leaves no file, and the next job starts. The row shows `Cancelled`. There is no question: `Retry` takes it back. |
| `Retry` | A failed or cancelled job | The same export is a new job at the end of the queue, with the edits and the settings of the first click. The old row goes away. |
| Open | A done job (the name, or Enter) | The new clip opens in the editor. The queue closes. |
| `Copy` | A done job | The new clip goes to the clipboard. The button shows `Copied` for 2 s. |
| `Folder` | A done job | Explorer shows the file |
| `Clear` | The head | Each done, failed and cancelled row goes away. The clips stay in the library. Disabled if no job is finished. |

The empty queue (`export-queue-empty.html`): the head with the count `0` and a disabled `Clear`, then the mark `i` and `No exports`.

Snackbars (additions to section 10.4). No snackbar shows for the queue while the list is open: the row shows the result.

| Event | Symbol | Text | Then |
|---|---|---|---|
| A job is done, and fn8 copied the clip | Check | `Copied` | The keys `Ctrl` + `V`, the size badge, the button `Folder` |
| A job is done, and fn8 did not copy | Check | `Saved` | The size badge and the button `Copy` |
| A job failed | Cross | The title of the error, for example `Export failed` | The title of the clip and the button `Retry` |

`Fit` on a card of the library:

1. `Fit` adds a job. The snackbar of version 2 with `Delete original` shows when it is done.
2. While the job runs, the foot of the card is as in version 2: the percent, a progress bar, `Cancel`.
3. While the job waits, the foot shows the waiting mark, `Queued` and `Cancel`.
4. `Fit` of several selected clips adds one job for each clip.

A job from the editor does not change a card.

### 15.9 Text, tooltips and names for a screen reader

Settings > Clip. Each tooltip is 1 sentence of 20 words or fewer. The numbers are computed.

| Row | Other text | Tooltip |
|---|---|---|
| `Limit`, `Advanced` on | `20 MB`, `50 MB`, `100 MB`, `500 MB`, `1 GB`, `Custom`, `MB` | `Each new clip fits this limit, but fn8 uses no more than 0.2 bits per pixel.` |
| `Limit`, no limit | `No limit` | `Size is Quality, so a clip has no size limit and can be too large for Discord.` (or `Size is Bitrate, …`) |
| `Resolution` | `Auto`, `720p`, `1080p`, `1440p`, `4K` | `Auto picks the largest picture that stays sharp, and a fixed size always has 60 fps.` |
| `Resolution`, above the source | (data: `1920 x 1080 · 60 fps`) | `The game picture is 1920 x 1080, and fn8 never makes a picture larger.` |
| Info bar `Low quality`, fixed size | | `1440p needs 31 MB for 30 s, so use Auto or a higher limit.` |
| `Profile` | | `How fn8 encodes each clip, now at video 4.94 Mbps and 20 MB of memory.` With `Quality`: `How fn8 encodes each clip, now with 332 MB of memory at most.` |
| `Advanced` | `Off`, `On` | `Advanced adds larger limits, bitrate and quality modes, the encoder speed and the GPU choice.` |
| `Size`, with `Limit` | `Limit`, `Bitrate`, `Quality` | `Limit fits each clip to a size, Bitrate sets the video bitrate, and Quality keeps one picture quality.` |
| `Size`, with `Bitrate` | `Mbps` | `Each clip of 30 s is 75.5 MB at this bitrate, and fn8 keeps that much in memory.` |
| `Size`, with `Quality` | | `100 is the best picture, and the size of a clip depends on the game.` |
| `Floor` | `Auto`, `Custom`, `bpp` | `The lowest quality in bits per pixel before fn8 uses a smaller picture or 30 fps.` |
| `Floor`, disabled | | `Quality has no bitrate, so the floor does not apply.` |
| `Max FPS` | `30`, `60`, `120`, `144`, `240` | `The highest frame rate of a clip, and a higher rate needs more bits for the same picture.` |
| `Audio bitrate` | `128 kbps` | `A higher value leaves less of the size limit for the picture.` |
| `Speed` | `Fast`, `Balanced`, `Slow` | `Fast uses the least of the graphics card, and Slow gives the best picture for each bit.` |
| `GPU` | `Auto`, the names (data), `AV1 · H.264`, `H.264`, `None` | `Auto uses the graphics card that shows the game, so no frame moves between cards.` |
| `GPU`, missing | `Missing` | `This graphics card is not connected, so fn8 uses Auto.` |
| `Encoder` | `Off` | Section 15.6 |

The export panel:

| Place | Text | Tooltip |
|---|---|---|
| Fields of `Custom` | `Limit`, `Bitrate`, `Quality`, `Resolution`, `FPS`, `MB`, `Mbps`, `Auto` | |
| Predicted size, `Bitrate` | `No limit` | `A bitrate sets no size limit, so compare the size with the limit of Discord.` |
| Predicted size, `Quality` | `No limit` | `Quality sets no size limit, and the size depends on the picture.` |
| Main button | `Export`, `Queued` | `Export adds the clip to the queue, and the last export copies the new clip.` |

The queue: `Queue`, `Clear`, `Queued`, `Cancelled`, `Copy`, `Copied`, `Folder`, `Retry`, `No exports`, and the titles of the errors. `Wait for game` with the tooltip `The queue waits while a game records, so an export never lowers the FPS.` `Waiting` with the tooltip `The queue starts again when the game closes.` `Run now`.

Names for a screen reader:

| Element | Name |
|---|---|
| Segments of a row (`role="radiogroup"`) | The name of the row: `Resolution`, `Limit`, `Size`, `Floor`, `Max FPS`, `Speed`. In the export panel: `Size`. |
| Mark and help glyph of the output format | `Info`, `Help: Output` |
| Switch of the group | `aria-label="Advanced"`, `role="switch"` |
| Fields | `Limit in MB`, `Bitrate in Mbps`, `Floor in bits per pixel` |
| Slider | `Quality`, with `aria-valuemin="1"` and `aria-valuemax="100"` |
| `Floor` while it is disabled | `aria-disabled="true"` on the group, and each segment is disabled |
| Selects | `Audio bitrate`, `GPU`, `Resolution`, `FPS` |
| `GPU` select and its list | `aria-haspopup="menu"`, `aria-expanded`. The list: `aria-label="GPU"`. An item: `role="menuitemradio"` with `aria-checked`. A card with no encoder: `aria-disabled="true"`. |
| Marks of `Encoder` | `Warning`, `Failed` |
| The queue | `role="dialog"`, `aria-label="Queue"`. The list of the jobs: `aria-label="Exports"`. |
| A job (`li.job`) | The clip, the target, the state: `Malenia, finally, Fit 20 MB, running, 62%`. The states: `running`, `queued`, `done`, `failed`, `cancelled`. `data-state` has the same word. |
| Mark of a job | `Running`, `Waiting`, `OK`, `Failed`, `Cancelled` |
| Progress bar of a job | `aria-label="Export progress"`, `aria-valuenow` |
| Cancel | `aria-label="Cancel Malenia, finally"`, `title="Cancel (Del)"` |
| Name of a done job, `Copy`, `Folder`, `Retry`, `Clear` | `title`: `Edit (Enter)`, `Copy (Ctrl+C)`, `Folder (O)`, `Retry (R)`, `Remove the finished exports (Shift+Del)` |

A queue row has no help glyph, as a clip card and a menu (section 3.6).

### 15.10 Keys

One new key on each screen: Q opens and closes the queue. Add the row `Q` `Queue` to the Keys list of the library, of the editor and of the settings. A letter key types a letter while a field or a text item has the focus, so Q is off there. Section 16.12 gives the keys of `Save`, `Save as new` and `Copy`.

When the queue opens, the keyboard focus goes to the first job (or to `Clear`, or to the list if it is empty). The list of the jobs is one Tab stop, as the index (section 14.11). Esc gives the focus back to the `Queue` button.

The Keys list while the queue is open:

| Key | Text | What it does |
|---|---|---|
| Up/Down | `Move` | One job |
| Enter | `Edit` | A done job: opens the new clip in the editor |
| Ctrl+C | `Copy` | A done job |
| O | `Folder` | A done job |
| R | `Retry` | A failed or cancelled job |
| Del | `Cancel` | A job that runs or waits |
| Shift+Del | `Clear` | Removes the finished jobs |
| Q, Esc | `Close` | |

No conflict: Q is free in the library (F, F2, Del, `/`), in the editor (S, X, C, T, I, O, M, `[`, `]`, `,`, `.`, 1 to 4) and in the settings (A, `/`). The keys of the list apply only while the queue has the focus. There, Del cancels a job and does not delete a clip, and O is not the end handle of the editor.

The settings need no new key: each new control is a Tab stop. Left and Right change a group of segments, as in version 2. In the GPU list, Up, Down and Enter select, and Esc closes.

### 15.11 States with no color (additions to section 9)

| State | Signal |
|---|---|
| Fixed size under the quality floor | Info bar `Low quality` with the warning mark (mid gray, exclamation mark) |
| Fixed size above the source | Mark `i` before the output format, help glyph after it |
| No size limit | Mark `i` and `No limit` in the place of the control or of the bar. A size badge with no mark. |
| `Advanced` is on | The cell `On` of the switch is inverse, and the 7 rows show |
| A row that does not apply (`Floor` with `Quality`) | Disabled segments: gray, no fill. The bold cell gives the value. |
| Graphics card with no encoder, in the list | Gray text and `None` |
| Encoder with no AV1 | Warning mark before the text |
| No encoder | Inverse cross and bold text in `Encoder`. Triangle and bold text in the top bar. |
| Job runs | Play triangle, progress bar |
| Job waits | 3 squares in a dashed frame, `Queued` |
| Job is done | Check mark, size badge |
| Job failed | Inverse cross, bold title. The `Queue` button is inverse. |
| Job is cancelled | Minus, gray name, `Cancelled` |
| Queue is open | The `Queue` button has the pressed look and `aria-expanded="true"` |
| `Export` took the click | Check mark and `Queued` in the button for 2 s |

### 15.12 Styles, symbol and checks

1. The styles are at the end of `design/v2/components.css` (section "Resolution, Advanced, the GPU list and the export queue"), with the rules of that file (tokens only, no radius, no color literal). The UI has the same rules at the end of `ui/src/styles/components.css`.
2. The classes: `.clip-output`, `.day-header--switch`, `.input--wide`, `.segment:disabled`, `.encoder-line`, `.btn-state`, `.menu-item[aria-disabled="true"]`, `.size-meter-none`, `.custom-fields > .segmented`, `.queue-btn`, `.queue-meter`, `.queue`, `.queue-head`, `.job-list`, `.job`, `.job-name`, `.job-target`, `.job-end`, `.job-state`, `.job-error`, `.queue-empty`. The file also has 2 groups of rules that the built UI has in other files: `.profile-options` and `.panel-row`.
3. `data-state` on a job is the only place for its state. The gray name of a cancelled job reads it.
4. No token is new. One symbol is new: the minus (`minus` in `build.py`), for a cancelled job. It has straight lines only.

Checks (additions to section 12):

| Check | Fails when |
|---|---|
| css | The rules of this section in `components.css` have a radius other than 0, a radius token or a color literal |
| mockups: overflow | Also for the output format, the `Smooth` row, the `No limit` line, the end of the status bar, the queue, its head and each job |
| mockups: queue | A job (`.job`) has no state (`data-state`), or its accessible name does not have its clip and its state. The mark is not the mark of the state. A job that runs does not have exactly 1 progress bar, or a different job has one. The fill of the bar is more than 2% away from `aria-valuenow`. A job that runs or waits does not have exactly 1 Cancel button that names the clip, or a finished job has one. The queue has no name or is not inside the window. The `Queue` button has no name, says closed while the queue is open (or the reverse), or shows a count that is not the count of the jobs that run or wait. |

The self-test has 89 cases (section 14.12 says 77). The 12 new cases: a color literal in the queue rules of `components.css`, a good queue (must pass), and 10 bad queues: no state, a name that is not the clip, the mark of a different state, no progress bar, a bar that shows 20% for a value of 62, a Cancel button that does not name the clip, a done job with a Cancel button, a `Queue` button that says closed, a count of 3 for 1 job, and a queue outside the window. `ui/scripts/design-check.ts` applies the same queue rule to the built screens, with 10 bad queues in its self-test.

### 15.13 Decisions that the integrator must know

What the screens need from the other packages. The design works without each of them, with the limit that the row gives.

| # | Need | Package | Without it |
|---|---|---|---|
| 1 | For each graphics card: its encoders (`AV1`, `H.264`, or none). `fn8_capture::adapters()` gives the name, the vendor, the LUID and the memory only. | WP-H1, WP-U6 | The GPU list shows the names only. `Encoder` shows the result after the choice. |
| 2 | `Retry` needs the request of a job: a command `retry(id)`, or the request in the list of the jobs. | WP-X4 | `Retry` shows only for a job that this window added. |
| 3 | The copy rule (section 15.7): at the end of a job, copy only if no later job with a copy runs or waits. | WP-X4 | Each job with a copy changes the clipboard when it is done. |
| 4 | A clip with no limit: the library must know it (for example `limit_bytes: null` in `ClipMeta`). | WP-H1, WP-U6 | The badge compares the size with the limit of the settings, and shows a cross for a large clip. |
| 5 | The predicted size of a `Quality` target: `plan()` must give an estimate. | WP-X3 | The panel shows `No limit` and no figure. |
| 6 | The text of `Status.encoder` in the mode `Quality`. The mockup shows `av1_nvenc 2560x1440 60 fps quality 80`. | WP-H1 | The row shows what the recorder gives. |
| 7 | The source size for the output format with no game: the main screen. | WP-U6 | As the prediction of today. |

More decisions:

1. The rows `Bitrate` (Audio) and `Max FPS` (Capture) change as section 15.4 says. Sections 7.2 and 10.6 say the same.
2. With `Advanced` off, the custom limit is 1 to 50 MB in Settings and in the `Custom` target. The owner chose: larger limits are a part of `Advanced`.
3. With a fixed size, `Fluid` and `Sharp` give the same clip, because the contract uses the order of a profile only for `Auto`. The design shows no notice for this.
4. The recorder status of the top bar reads the size mode from the config (`advanced.size_mode`), because `Status` has only `limit_bytes`.
5. The settings of `Advanced` apply to each game. A job of the queue keeps the settings of the moment of the click (WP-X4).
6. The queue lives in memory (WP-X4). A close of the window with jobs hides the window until the last job ends (section 15.8, rule 9; the owner's answer `1`).
7. A headless browser hides scroll bars. A queue with many jobs shows the square scroll bar of section 3.1 in the product.
8. Nobody used this design with a real pointer, a real keyboard, an AMD graphics card or a real export. The mockups are static, and each number in them is computed by hand from the contract. The owner must accept the look.

WP-U6 built each need of the table: the GPU list from `fn8_capture::adapters()` with the encoders of the vendor and the name (no encoder opens), the command `retry_export_job(id)`, the copy rule in the queue worker, `limit_bytes: null` for a clip of `Bitrate` or `Quality` (the recorder already wrote it), the estimate of `plan()` for `Quality`, the recorder status in the mode `Quality` as the recorder gives it, and the main screen as the source with no game (a fixed size above the game: the size in `Status.encoder`).

### 15.14 The 2 proposals: the answers of the owner

| # | Option | Answer | Result |
|---|---|---|---|
| 1 | `Format`: `AV1`, `H.264` in the `Custom` target | `format no` | Not built. Its mockup, its screenshots and its words are gone. |
| 2 | `Wait for game`: a switch in the head of the queue | `wait yes` | Built: section 15.8, rule 8, and `export-queue-waiting.html`. |

### 15.15 Not in this version

| Left out | Reason |
|---|---|
| A new order of the jobs, a pause for one job, 2 jobs at the same time | One worker and one order keep the cost of an export known (WP-X4). |
| A queue that stays after an exit | WP-X4: the queue lives in memory. |
| A resolution that the user types, or a size above the source | 5 values cover the screens of today. fn8 never makes a picture larger. |
| Settings for one game (its own limit or resolution) | Not in the owner's words. Each game uses the same settings. |
| HEVC, 10 bit, HDR | Discord plays AV1 and H.264. A third codec is a new profile, not a row. |
| Presets with a name, a key frame interval, 2 pass, a scaling filter | Premiere Pro has them. They do not fit a screen of 13 rows. |
| A target for each large limit in the export panel | `Custom` with `Limit` is 1 field. 3 more rows make the list long. |
| A help glyph in a queue row | The title of the error is 1 to 3 words, and its `title` has the sentence. |

## 16. Clip versions: Save, Save as new, Original, and Copy of the edited clip (WP-D11)

Status: built, 2026-12-06. The owner said yes to these screens with 4 answers (section 16.16). WP-L2 built the engine, and WP-U7 built the screens on it (section 16.18). Where this section and the brief of WP-U7 differed, the brief won, and this section now says what is built.

The owner said: "also another thing is when an exported clip is made it should overwrite the clipboard original clip with the exported clip. doing ctrl c on an in flight editing clip could be possible exporting it and putting it into your clipboard. would need some kind of 'original version' and save as new functions."

If this section and sections 3 to 15 disagree, this section is correct.

The design in 6 lines:

1. One clip is one card. The clip has its original and, after a `Save`, one edited version. The card, `Copy` and a drag use the edited version when it exists.
2. The export panel has 4 buttons with words: `Save` (Ctrl+S), `Save as new` (Ctrl+Shift+S), and `Original` and `Quick cut` in one row. Reason for buttons and no menu: the owner asked for the 3 versions functions by name, the owner kept `Quick cut` as a button ("keep"), the panel has the room, and the owner did not find a control with no words.
3. A pencil is the mark of an edited version. It is the first cell of the size badge, on the card and in the editor.
4. `Copy` (Ctrl+C) in the editor always gives the clip as the editor shows it. If the edits are not saved, it adds a Save job and copies when the job is done.
5. `Save` does not take the clipboard, but the clipboard follows its clip: if the clipboard holds this clip, it holds the new version after a `Save`.
6. Each key has one meaning: Ctrl+S is `Save`, Ctrl+Shift+S is `Save as new`, Ctrl+C is `Copy`. `Save copy` becomes the button `Quick cut`, with no key.

### 16.1 New words (the owner must say yes)

| # | Word | Where | Meaning |
|---|---|---|---|
| 1 | `Save` | Main button of the export panel, Ctrl+S. It replaces `Export`. | fn8 puts the edits into the clip: it makes the edited version. The original stays. |
| 2 | `Save as new` | Second button of the export panel, Ctrl+Shift+S. Menu of a card with an edited version. | fn8 makes a separate clip with its own card (what `Export` did). This clip does not change. |
| 3 | `Original` | Third button of the export panel. Menu of a card with an edited version. Text of its snackbar. | The clip is the original again: fn8 deletes the edited version, and the edits stay. |
| 4 | `Saved` | The main button while the edited version has each edit | Before: only the text of a snackbar |
| 5 | `Source` | Target 1 of the export panel and of the queue. It replaces the target name `Original`. | The picture size, the frame rate and the quality of the clip. Reason: `Original` is now a button in the same panel. |
| 6 | `Quick cut` | Button of the export panel, in the row of `Original`. It replaces `Save copy`. | The instant copy with no encode: a new clip, with cuts on whole seconds |
| 7 | `New` | A tag in the queue and in a snackbar | The job or the result of `Save as new`: a separate clip |
| 8 | `Copy queued` | Snackbar after Ctrl+C with edits that are not saved | The copy waits for its Save job |
| 9 | The pencil (no word on the screen, `Edited` for a screen reader) | First cell of a size badge. Symbol in the `Copy` button of the editor. | The file is the edited version of a clip |

Words that go away: the button `Export` (the word stays for a job: `Export failed`, `No exports`), `Save copy`, and the info bar `Needs Export`.

`Save as new` has 3 words, and rule 4 of section 1 permits 2 words for a button. These are the words of the owner, so this name is the only exception. `check.py` has the name in a list (`buttonNames`): each other button with 3 words still fails.

### 16.2 Mockups

14 pages, each in dark and light (28 screenshots in `design/v2/screenshots/`). The clips and the numbers are the mock data of section 15. The clip `Malenia, finally` has an original of 47.1 MB and 1:00, a selection of 0:12.0 to 0:46.0, the target `Fit 20 MB`, and an edited version of 18.7 MB and 0:34.

| Mockup | Content |
|---|---|
| `editor-save.html` | Edits that are not saved: `Save` is inverse, `Original` is off, `Copy` has the pencil |
| `editor-save-running.html` | A Save job runs: the main button shows `12%` and a meter. The editor is not locked. |
| `editor-saved.html` | Saved: the pencil on the size badge, `Saved`, `Original` is on. The snackbar `Copied`, because the clipboard had the original of this clip. |
| `editor-copy-waiting.html` | Ctrl+C with edits that are not saved: `Copy` and the main button show `Queued`, the snackbar `Copy queued` with `Cancel` |
| `editor-original.html` | After `Original`: the size badge of the original, the snackbar `Original`, and `Save` is on again |
| `editor-save-none.html` | A clip with no edit: `Save` and `Save as new` are disabled, `Copy` has no pencil |
| `editor-quick-cut.html` | `Quick cut` has the pointer: its tooltip, and the hatched bar of its range. It replaces `editor-save-menu.html` (the `More` menu with `Quick cut`). |
| `editor-save-keys.html` | The Keys list with Ctrl+S, Ctrl+Shift+S and Ctrl+C |
| `editor-save-advanced.html` | The highest panel: `Advanced` on, `Custom`, `Smooth`, an info bar and the 3 buttons. The clip has an older edited version, and the target is new. |
| `library-edited.html` | 2 cards with an edited version. A Save job is done: the snackbar `Saved`. |
| `library-edited-menu.html` | The menu of a card with an edited version: `Save as new` and `Original` |
| `library-original.html` | After `Original` from the card menu: the card shows the original, and the snackbar gives its size |
| `export-queue-save.html` | The queue with Save jobs and Save as new jobs: the tag `New`, and the pencil of a done Save |
| `components-versions.html` | A sheet with each state: the badge, the 5 states of `Save`, the 5 states of `Copy`, the 6 snackbars, the card, the menus, the jobs |

The older mockups keep the buttons `Export` and `Save copy` and the target name `Original`. `build.py` did not change their content.

### 16.3 Terms and the model

| Term | Meaning |
|---|---|
| Original | The file that F8 saved. fn8 never changes it. |
| Edited version | A render of the edits of the clip. It is a part of the clip. A clip has 1 at most. |
| Current version | The edited version if the clip has one. If not, the original. |
| Saved | The edited version has each edit of the clip, and its target is the selected target |

Rules:

1. The library shows 1 card for a clip. The card shows the current version: the thumbnail, the length and the size badge. `Copy`, Ctrl+C and a drag take the file of the current version.
2. The editor always shows the original with the edits of the clip. The timeline has the length of the original. The header data (`1:00 · 1600 x 900 · 60 fps`) and the file name in the status bar are those of the original.
3. fn8 stores each edit at once, as before (section 6.8, rule 1). `Save` is not a step to keep the edits.
4. `Save` renders the edits for the selected target. The result is the edited version. An older edited version goes away when the new one is complete.
5. `Save as new` renders the same edits into a separate clip. The new clip has no edits and its own card. The source clip does not change.
6. `Original` moves the edited version to the Recycle Bin. The edits stay, so `Save` makes the edited version again.
7. `Delete`, `Rename`, a new folder and the storage cap apply to both files of the clip (WP-L2).

### 16.4 The export panel: `Save`, `Save as new`, `Original`

The panel keeps its label `EXPORT`, the 4 targets, the fields of `Custom`, the row `Smooth` and the predicted size. Two things change: the name of target 1, and the buttons.

Target 1 has the name `Source`. It does what the target `Original` did. The queue shows `Source` as its target text. When the editor opens, the selected target is the first of these that exists: the target of the edited version, the target of the last export of the clip (`last_target`), the Fit target of the limit of the clip, `Fit 20 MB`.

The buttons are at the bottom of the panel, each with a help glyph at its right. `Original` and `Quick cut` share the third row, each with half of its width. Together the 3 rows are 108 px high (36, 28 and 28 px, with 2 gaps of 8 px). Before: 72 px. Thus `Quick cut` needs no height. Measured in the built app (WP-U7, the highest panel: `Advanced` on, `Custom`, `Smooth`, 1 info bar): a content of 656 px in a panel of 664 px. A fourth row of 36 px would need 692 px.

| Control | Key | Text | `aria` name | Command (names of WP-L2) |
|---|---|---|---|---|
| Main button (`.save-btn`), 36 px | Ctrl+S | `Save` (and the states below) | By state, see below | `queue_export` with `output: "save"`, the edits, the selected target, `copy_to_clipboard: false` |
| Second button, 28 px | Ctrl+Shift+S | `Save as new` | `Save as new` | `queue_export` with `output: "save_as_new"`, the edits, the selected target, `copy_to_clipboard: false` |
| Third button (`.original-btn`), 28 px, left half of the third row | None | `Original` | `Original` | `revert_to_original(path)` |
| Fourth button, 28 px, right half of the third row | None | `Quick cut` | `Quick cut` | `queue_export` with `keyframe_copy: true`, `output: "save_as_new"`, the target `Source` (section 16.7) |

Ctrl+Enter also does `Save`, because it was the key of `Export`. The screen and the Keys list show only Ctrl+S.

The 5 states of the main button (`data-state`):

| State | When | Look | Text | `aria-label` | A click |
|---|---|---|---|---|---|
| `save` | The clip has an edit or a target that its current version does not have | Inverse fill (the primary action) | `Save`, hint `Ctrl+S` | `Save` | Adds the Save job |
| `none` | No edit, no edited version, and the target gives the clip as it is (`copies_source` of the prediction) | Disabled: gray | `Save`, hint `Ctrl+S` | `Save` | Nothing |
| `queued` | A Save job with these edits and this target waits | Standard frame, the waiting symbol (3 squares) | `Queued` | `Save: queued` | Nothing |
| `running` | That job runs | Standard frame, a play triangle, the percent, a meter of 56 px at the right | `62%` | `Save: running, 62%` | Nothing |
| `saved` | Saved (section 16.3) | Standard frame, a check mark | `Saved` | `Saved` | Nothing |

Rules:

1. The main button has `aria-live="polite"`. In the states `queued`, `running` and `saved` it has `aria-disabled="true"` and keeps its text color, so the state is easy to read. In the state `none` it is `disabled`.
2. An edit or a new target during `queued`, `running` or `saved` gives the state `save` again. The older job keeps the edits of its click (section 15.7, rule 1).
3. The panel, the tools row and the timeline never lock (section 15.7, rule 3).
4. `Save as new` is disabled in the state `none`, because the new clip would be a copy of this clip. After a click it shows a check mark and `Queued` for 2 s (section 15.7, rule 2). A second click with a different target makes a second new clip.
5. `Original` is on only for a clip with an edited version. It asks no question, because the user loses no edit. A Save job of this clip that runs or waits stops.
6. If the render would be the original itself (no edit, and the target gives the clip as it is) and the clip has an edited version, `Save` does what `Original` does and adds no job.
7. A Save job that fails: the state is `save` again. The row of the job and a snackbar give the error (section 15.8). The older edited version stays.
8. The info bars between the predicted size and the buttons stay: `Low quality`, `30 fps`, `Game running`, `Already fits`. The tooltip of `Already fits` is now `This clip already fits 20 MB, so Copy is enough.` The info bar `Needs Export` is gone, because `Quick cut` is disabled when it cannot run.
9. The panel fits the window. The highest panel (`Advanced` on, `Custom`, `Smooth`, 1 info bar, the 3 buttons) has a content of 680 px in the panel of 688 px (measured in `editor-save-advanced.html`). Thus 1 info bar fits, as before. `check.py` fails if the content of the panel is higher than the panel.

### 16.5 The editor header: the size badge and `Copy`

The order of the header stays (section 6.1). Two parts show the version of the clip:

1. The size badge shows the current version. With an edited version, its first cell is the pencil, and its `title` is `Edited version. Original: 47.1 MB.`
2. `Copy` (`.copy-btn`) shows what it copies. The pencil in the button means: Ctrl+V gives the clip with its edits. No pencil means: Ctrl+V gives the original.

| State of the editor | Size badge | `Copy` | `data-copies` | `title` | Ctrl+C or a click | Command |
|---|---|---|---|---|---|---|
| No edits: main button `none` | Original | `Copy`, hint `Ctrl+C` | `original` | `Copy the original (Ctrl+C)` | Copies the original at once | `copy_to_clipboard([path])` |
| Saved: main button `saved` | Edited version (pencil) | Pencil, `Copy`, hint | `edited` | `Copy the edited version (Ctrl+C)` | Copies the edited version at once | `copy_to_clipboard([path])` |
| Edits not saved: main button `save`. Also after `Original`. | Current version | Pencil, `Copy`, hint | `save` | `Save, then copy (Ctrl+C)` | Adds a Save job with a copy | `queue_export` with `output: "save"` and `copy_to_clipboard: true` |
| The Save job of the copy waits | Current version | Waiting symbol, `Copy`, `Queued`. Pressed look. | `save` | `Copy waits for the Save` | Nothing | |
| The Save job of the copy runs | Current version | Play triangle, `Copy`, the percent. Pressed look. | `save` | `Copy waits for the Save` | Nothing | |

Rules:

1. `path` is the path of the original: it is the ID of the clip in each command. `copy_to_clipboard` takes the current version of the clip.
2. Ctrl+C with edits that are not saved makes one job that does both. The main button shows `Queued` or the percent. The snackbar `Copy queued` has `Cancel`: it cancels the job (`cancel_export_job`), so a Ctrl+C by accident changes no file.
3. Ctrl+C while a Save job with these edits and this target waits or runs adds no second job. `Copy` shows the wait state, and the window copies the clip when that job is done.
4. While `Copy` waits, the button has `aria-busy="true"` and the name `Copy: waits for the Save, queued` (or the percent). The wait state stays until that job ends, also if the user makes a new edit.
5. The job is done: the snackbar `Copied` (section 16.9), and `Copy` is as in the row `Saved`. The job fails or the user cancels it: `Copy` is as before Ctrl+C, and the clipboard does not change.
6. The copy rule of section 15.7 applies: if a later job with a copy runs or waits, only the last one copies.
7. While a text item or a field has the focus, Ctrl+C copies text, as before.
8. `Copy` on a card of the library copies the current version at once. It never adds a job: the card copies what the card shows.

### 16.6 The clipboard

1. Only `Copy` asks for the clipboard: the `Copy` buttons, Ctrl+C, and `Copy` in a snackbar or in a row of the queue.
2. The clipboard follows its clip. When `Save` or `Original` changes the current version of a clip, and the clipboard holds exactly a file of that clip, fn8 puts the new current version on the clipboard.
3. `Save as new` and `Quick cut` do not change the clipboard. The clip on the clipboard is still current, and the snackbar of the new clip has `Copy`.

| The clipboard holds | Event | The clipboard after it |
|---|---|---|
| The original of the clip (F8 put it there) | `Save` is done | The edited version |
| The edited version of the clip | A second `Save` is done | The new edited version |
| The edited version of the clip | `Original` | The original |
| Text, a picture, a different clip, 2 files or more | `Save`, `Original` | No change |

The 2 paths of the owner:

1. A new clip: F8, an edit, Ctrl+S, then Ctrl+V in Discord gives the edited clip. 1 key in fn8.
2. An older clip: an edit, Ctrl+C, then Ctrl+V gives the edited clip. 1 key in fn8, and the clip is saved too.

One difference from version 2: `Export` always copied the new clip. `Save` does not, because the word `Save` promises no change of the clipboard, and Ctrl+C is the key for it. The owner said yes to this rule (question 2 of section 16.16): `Save` does not copy.

### 16.7 `Quick cut` (before: `Save copy`)

`Save copy` had a button and Ctrl+S. Ctrl+S is `Save` now. The name `Save copy` is also not clear now: it reads as "save, then copy". The function stays, because it is instant and uses no encoder. The owner answered "keep": it stays a button of the export panel, as before.

1. The name is `Quick cut`: it is quick, and it works only for cuts.
2. It is a button of the export panel: the right half of the third row, next to `Original` (section 16.4). It has no key. The `More` menu of the editor is as before: `Favorite` (or `Unfavorite`), `Rename`, `Folder`, `Reset edits`, separator, `Delete`.
3. It does what `Save copy` did: a new clip at once, no encode, the same quality, each kept part starts on a whole second. Command: `queue_export` with `keyframe_copy: true`, `output: "save_as_new"` and the target `Source`. The editor shows its end, as before.
4. The rules of section 6.6 (second table) say when it is on. A disabled button is gray and no Tab stop. The tooltip of its help glyph has the reason of that table, with `Quick cut` for `Save copy` and `Save` for `Export`: `Speed, crop and text need Save, because Quick cut does not encode the video.`
5. Its tooltip when it is on: `Save as new with no encode: instant, same quality, cuts on whole seconds (0:12 to 0:46, 26.7 MB).` The numbers are computed.
6. The hatched bar below the last lane shows only while the button has the pointer or the keyboard focus. Its `title` is `Quick cut uses this range`.
7. The result is a snackbar: `Saved`, the tag `New`, the size badge, `Copy`.

`Reset edits` removes the edits and no file. On a clip with an edited version, the main button is then `Save`, and `Save` or `Original` gives the original (section 16.4, rule 6).

### 16.8 The library card

| Part | A clip with an edited version |
|---|---|
| Thumbnail, length | Those of the edited version: `0:34` |
| Size badge | The size and the limit of the edited version, with the pencil as its first cell: pencil, check mark, `18.7/20 MB`. Hidden text for a screen reader: `Edited, fits: ` or `Edited, over the limit: `. |
| Main button | `Copy` copies the edited version. `Fit` if the edited version is over its limit. |
| `title` of the card | `Elden Ring 2026-12-03 23-05-41.mp4 · 1600 x 900 · 60 fps · Edited, original 47.1 MB` |
| Accessible name | `Malenia, finally, Elden Ring, 34 seconds, 18.7 of 20 megabytes, edited` |
| Menu | `Copy`, `Edit`, `Select`, `Favorite` (or `Unfavorite`), `Rename`, `Folder`, separator, `Save as new`, `Original`, separator, `Delete` |

1. The pencil cell is 22 px wide, as the cell of the check mark. A badge over its limit is inverse, and so is its pencil cell. A badge with no limit (`212 MB`) has the pencil and no check mark.
2. The mark is a symbol with no hue and no word. The foot of the card still fits: the badge `18.7/20 MB` with the pencil and `Copy` use 185 px of the 229 px (measured in `library-edited.html`).
3. `Save as new` and `Original` show only in the menu of a card with an edited version. A card with no edited version has no version to go back to.
4. `Original` from the menu: `revert_to_original(path)`. The card shows the original at once, with the frame of a new clip for 2 s, and the snackbar `Original` gives the size.
5. `Save as new` from the menu: `queue_export` with `output: "save_as_new"`, the stored edits and the target of the edited version. The new card shows when the job is done, with the snackbar `Saved`. Use: keep this version as its own clip, then edit the clip again.
6. A Save job that is done while the library shows: the card changes to the edited version and gets the frame of a new clip for 2 s.
7. `Edit`, Enter and a double click open the editor with the original and the edits, as before.
8. Multi-select: `Copy` and a drag take the current version of each clip. The selection toolbar gets no new button.
9. A clip that an older fn8 made with `Export` (a file with `(20 MB)` in its name) is a separate clip with no pencil (WP-L2, decision 9).

### 16.9 Snackbars

Additions to section 10.4. They replace the 2 rows `A job is done` of section 15.8 for a job from the editor. No snackbar shows for the queue while its list is open.

| Event | Symbol | Text | Then |
|---|---|---|---|
| A Save job is done, and the clipboard has the edited version (the job had a copy, or the clipboard followed) | Check | `Copied` | The keys `Ctrl` + `V`, the size badge with the pencil, the button `Folder` |
| A Save job is done, and the clipboard did not change | Check | `Saved` | The size badge with the pencil, the button `Copy` |
| A Save as new job is done, or `Quick cut` | Check | `Saved` | The tag `New`, the size badge, the button `Copy` |
| Ctrl+C with edits that are not saved | The waiting symbol (3 squares) | `Copy queued` | The button `Cancel` |
| `Original` | Check | `Original` | The size badge of the original: the size that the clip has again. If the clipboard followed: first the keys `Ctrl` + `V`. |
| A Save job or a Save as new job failed | Cross | The title of the error | The title of the clip and the button `Retry` (section 15.8) |

1. `Copy` in a snackbar copies that clip. The button shows `Copied` for 2 s.
2. `Cancel` cancels the Save job of the copy. The snackbar goes away.
3. The size badge of `Original` shows if the original fits its limit: `47.1/50 MB` with a check mark, or inverse with a cross.
4. `Original` has no `Undo`: `Save` makes the edited version again, and Ctrl+Z in the editor stays the undo of an edit.

### 16.10 The queue

1. The queue is 640 px wide (before: 600 px). The columns of a job are: the mark (20 px), the name, the target (120 px, before 88 px), the end (272 px, before 248 px). Reason: the pencil cell of a done Save needs 22 px, and the tag `New` needs 40 px. Measured in `export-queue-save.html`: a done Save uses 251 px of the 272 px, and the name has 182 px, which is 21 characters.
2. A job has a kind: `data-kind="save"` or `data-kind="new"` on `li.job`.
3. A Save job shows its target only (`Fit 20 MB`), because `Save` is the usual job.
4. A Save as new job has the tag `New` after its target: `Quality 80` and `NEW` in a frame. The targets stay in one column.
5. A done Save job: the size badge has the pencil. The name opens the clip in the editor. `Copy` copies the current version of the clip.
6. A done Save as new job: the size badge has no pencil. The name opens the new clip.
7. The accessible name has the action: `Malenia, finally, Save, Fit 20 MB, running, 62%` and `Clutch 1v3 on Ascent, Save as new, Quality 80, queued`.
8. The list has 1 done Save row for a clip at most. A newer `Save` or `Original` removes the older done row of that clip, because its file is gone.
9. `Retry` of a Save job adds the same job again, with its copy if it had one (`retry_export_job`).
10. A job with a copy has no mark of its own in the list. The `Copy` button of the editor and the snackbar `Copy queued` show it.
11. `Fit` on a card does a `Save` with the Fit target of the limit of the card and the stored edits of the clip (question 4 of section 16.16: the owner said yes). The result stays 1 card, with the pencil. A Fit of several selected cards does one Save for each card. A Fit copies nothing: the clipboard follows its clip (section 16.6), so a Fit after a `Copy` of the original puts the edited version on the clipboard. The snackbar `Delete original` of section 15.8 is gone: `Original` goes back.

### 16.11 Text, tooltips and names for a screen reader

Each tooltip is 1 sentence of 20 words or fewer. The numbers are computed.

| Place | Text | Tooltip of the help glyph |
|---|---|---|
| Targets | `Source`, `Fit 20 MB`, `Fit 50 MB`, `Custom` | |
| Main button, state `save` | `Save` | `Save adds a job that makes the edited version of this clip, and the original stays.` |
| Main button, state `none` | `Save` | `This clip has no edit and fits the target, so there is nothing to save.` |
| Main button, states `queued` and `running` | `Queued`, or the percent | `This Save is in the queue, and a later edit needs a new Save.` |
| Main button, state `saved` | `Saved` | `The edited version has each edit, so change an edit or the target to save again.` |
| Second button | `Save as new`, `Queued` | `Save as new adds a job that makes a separate clip, and this clip does not change.` |
| Third button, on | `Original` | `Original deletes the edited version, so the clip is the original of 47.1 MB again, and the edits stay.` |
| Third button, off | `Original` | `This clip is the original, because it has no edited version.` |
| Info bar | `Already fits` | `This clip already fits 20 MB, so Copy is enough.` |
| Header | `Copy`, `Queued` | None: the `title` of section 16.5 |
| `More` menu of the editor | `Favorite`, `Unfavorite`, `Rename`, `Folder`, `Quick cut`, `Reset edits`, `Delete` | None: the `title` of section 16.7 |
| Card menu | `Save as new`, `Original` | |
| Snackbars | `Copied`, `Saved`, `Copy queued`, `Original`, `Copy`, `Folder`, `Cancel` | |
| Queue | `New` | |

Names for a screen reader:

| Element | Name |
|---|---|
| Help glyphs of the 3 buttons | `Help: Save`, `Help: Save as new`, `Help: Original` |
| Main button | `Save`, `Save: queued`, `Save: running, 62%`, `Saved` |
| `Copy` of the header | `Copy`, and while it waits `Copy: waits for the Save, queued` or `Copy: waits for the Save, 62%` |
| Size badge of an edited version | The hidden text `Edited, fits: `, `Edited, over the limit: ` or `Edited, size: ` before the numbers |
| Card with an edited version | The name of section 5.5 and `, edited` |
| `More` button while its menu is open | `aria-expanded="true"` |
| Disabled `Quick cut` | `aria-disabled="true"` |
| Job | The clip, `Save` or `Save as new`, the target, the state (section 16.10) |
| Tag `New` | The text `New`. The name of the job has `Save as new`. |

### 16.12 Keys

The Keys list of the editor:

| Key | Text | Change |
|---|---|---|
| Ctrl+S | `Save` | Before: `Save copy` |
| Ctrl+Shift+S | `Save as new` | New |
| Ctrl+C | `Copy` | The clip as the editor shows it (section 16.5) |
| Q | `Queue` | Section 15.10 |

1. The rows `Ctrl+Enter` `Export` and `Ctrl+S` `Save copy` go away. Ctrl+Enter still does `Save` (section 16.4).
2. `Original` and `Quick cut` have no key. `Original` deletes a file, and both are not frequent.
3. No conflict: Ctrl+Shift+S was free in the editor. While a text item or a field has the focus, Ctrl+S and Ctrl+Shift+S still work, because they are not text keys. Ctrl+C copies text there.
4. The library has no new key. Ctrl+C on a card copies the current version. In an open card menu, the arrow keys and Enter select `Save as new` and `Original`.
5. Tab order of the panel: the targets, the fields, `Smooth`, `Save`, its help glyph, `Save as new`, its help glyph, `Original`, its help glyph. A button that is off is no Tab stop.

### 16.13 States with no color (additions to section 9)

| State | Signal |
|---|---|
| The file is an edited version | The pencil cell before the size badge |
| Edits that are not saved | The main button is inverse and reads `Save` |
| Nothing to save | The main button is gray |
| The Save job waits | 3 squares and `Queued` in the main button |
| The Save job runs | A play triangle, the percent and a meter in the main button |
| Saved | A check mark and `Saved` in the main button, and the pencil on the size badge of the header |
| `Copy` gives the edited clip | The pencil in the `Copy` button |
| `Copy` waits for its Save | The pressed look, 3 squares or a play triangle, `Queued` or the percent |
| The clip has an edited version | `Original` is on. With no edited version it is gray. |
| The job makes a separate clip | The tag `NEW` in a frame after the target |
| `Quick cut` cannot run | A gray menu item |

### 16.14 Styles, symbol and checks

1. The styles are at the end of `design/v2/components.css` (section "Clip versions"), with the rules of that file: tokens only, no radius, no color literal. WP-U7 copies them to `ui/src/styles/components.css`.
2. The new classes: `.badge-edit`, `.save-btn`, `.original-btn`, `.copy-btn`, `.kind-tag`, and `.help--center` (WP-U7: the glyph of `Original` is in the middle of its row, so its tooltip is centered on it). Two rules of section 15 changed: `.queue` is 640 px wide, and `.job` has the columns `20px minmax(0, 1fr) 120px 272px`.
3. `data-state` on `.save-btn`, `data-copies` and `aria-busy` on `.copy-btn`, and `data-kind` on `.job` are the only places for these states.
4. No token is new. One symbol is new: the pencil (`edit` in `build.py`), 2 shapes with straight lines only.
5. `build.py`: `badge()` and `badge_plain()` have the parameter `edited`, `card()` reads the flag `edited` of a clip, `job()` has the parameter `kind`, `editor()` has the parameters `copy` and `more`, and `menu()` has the state `disabled` and a `title`. The output of each older page is the same as before.

Checks (additions to section 12):

| Check | Fails when |
|---|---|
| css | The rules of this section in `components.css` have a radius other than 0, a radius token or a color literal |
| mockups: words | A button has 3 words and is not `Save as new` |
| mockups: overflow | Also for the target of a job (`.job-target`). The panel, the header, each button, each badge, each snackbar and each job were in the check before. |
| mockups: versions | A size badge has the pencil cell and no hidden word `Edited`, or the reverse. A card says `edited` and its badge has no pencil, or the reverse. A Save button has no state. A Save button is the primary button in a state other than `save`, or is not in the state `save`. The meter of a Save job is more than 2% away from the percent of its name. `Original` is on for a clip with no edited version, or off for a clip with one. The button says `Saved` or has nothing to save, and the header badge does not agree. `Copy` does not say what the state of `Save` needs (`data-copies`), has the pencil for the original, or waits with no Save job. A job has a kind other than `save` or `new`, a Save as new job has no tag `New` (or a Save job has one), the name of a job does not say its action, or the size badge of a done job has the pencil for the wrong kind. |

The self-test has 107 cases (section 15.12 says 89). The 18 new cases: a color literal in the rules of this section, 2 good editors (must pass; the first has the button `Save as new`, an edited card, a Save as new job and a done Save job), and 15 bad inputs: a pencil with no word, a card that says `edited` with no pencil, a Save button with no state, a `Saved` button that is still primary, `Original` on with no edited version, `Original` off with one, `Saved` with no pencil in the header, nothing to save with an edited version, `Copy` that says `original` while edits are not saved, `Copy` with a pencil for the original, `Copy` that waits with no Save job, a meter that shows 20% for 62%, a Save as new job with no tag, a done Save with no pencil, and a Save job whose name says `Save as new`. `ui/scripts/design-check.ts` needs the same rule and the list `buttonNames` when WP-U7 builds the screens.

### 16.15 Decisions that the integrator must know

The commands in this section are the names in the branch of WP-L2 on 2026-12-06 (`queue_export` with `output`, `copy_clip`, `revert_to_original`, `LibraryClip` with `edited` and `last_target`). If WP-L2 changes a name, the name of WP-L2 is correct.

What the screens need from the engine. The design works without each of them, with the limit that the row gives.

| # | Need | Package | Without it |
|---|---|---|---|
| 1 | The target of the edited version (for example `edited.target`). `last_target` also changes with `Save as new`. | WP-L2 | After a `Save as new` with a different target, the main button shows `Save` and not `Saved`. One more Save gives the same file. |
| 2 | The clipboard follows its clip also for `Original` (the clipboard holds the edited version: put the original there). The swap of WP-L2 covers the original only. | WP-L2 | After `Original`, Ctrl+V of the deleted file fails in Discord. |
| 3 | `Original` stops the Save jobs of the clip that run or wait. | WP-L2 or WP-U7 | WP-U7 calls `cancel_export_job` for each of them before `revert_to_original`. |
| 4 | A new `Save` replaces an older Save job of the same clip that waits or runs. | WP-L2 | Both jobs run, and the last one wins. The result is correct, but one render is wasted. |
| 5 | `ExportState::Done.copied` is true also when the clipboard followed (the swap wrote). | WP-L2 | The snackbar reads `Saved` with `Copy`, and the clipboard has the edited version already. |
| 6 | `copy_clip` with the selected target as a parameter. It uses the last target now. | WP-L2 | The editor does not call `copy_clip`. It uses its own state and the 2 commands of the table in section 16.5. |

More decisions:

1. `Save` and `Save as new` ask for no copy (section 16.6). The owner said yes (question 2).
2. The target name `Source` is UI text only. `ExportTarget::Original` keeps its name in the code and in stored targets.
3. The state `saved` compares the edits and the target. `edited.up_to_date` of WP-L2 gives the edits part.
4. The editor reads the size of the original from `edited.original` for the tooltip of `Original` and for the snackbar.
5. A card never adds a job on `Copy`. `copy_clip` (it can add a Save job for stored edits) is for the editor only.
6. `Fit` on a card and `Fit` of a selection do a `Save` with the Fit target (question 4: the owner said yes). Section 16.10 rule 11.
7. The queue is 40 px wider, so the 12 older screenshots of the queue changed. Their pages did not.
8. The older editor mockups show version 2 and section 15. This section is correct for the header, the targets and the buttons.
9. The mockups are static, and each number in them is invented or computed by hand. WP-U7 built the screens and checked them headless with the mock backend (section 16.18). Nobody used them with a real pointer, a real keyboard, a real clipboard or a real export yet: only the owner can do that.

### 16.16 The answers of the owner (2026-12-06)

| # | Question | The answer |
|---|---|---|
| 1 | Are the 9 words of section 16.1 good? | Yes: `Save`, `Save as new`, `Original`, `Saved`, `Source`, `Quick cut`, `New`, `Copy queued`, the pencil, and the look |
| 2 | Does `Save` leave the clipboard alone (the clipboard only follows its clip), with Ctrl+C as the key to copy? | Yes: `Save` does not copy. The clipboard changes only by the swap rule or by Ctrl+C and `Copy`. |
| 3 | Is `Save copy` right as `Quick cut` in the `More` menu, with no key? | "keep": `Quick cut` stays a visible button in the export panel, with no key (section 16.7) |
| 4 | Proposal: `Fit` on a card does a `Save` with the Fit target. | Yes: the result stays 1 card (section 16.10 rule 11) |


### 16.17 Not in this version

| Left out | Reason |
|---|---|
| More than 1 edited version for a clip, a list of older versions | The model is 1 original and 1 edited version (WP-L2). `Save as new` keeps a version as its own clip. |
| A mark on the card for edits that are not saved | The card shows what `Copy` gives. A second mark is a second symbol to learn. `edited.up_to_date` makes it possible later. |
| `Undo` for `Original`, or a question before it | `Original` loses no edit, and `Save` makes the edited version again. |
| An instant `Save` with no encode (a `Quick cut` into the clip) | The engine has the copy with no encode only for a new clip. |
| `Save` for several selected clips | A clip gets its edits in the editor, one clip at a time. |
| A switch in the editor that plays the original, to compare | The player shows the edits. `Undo` and `Reset edits` show the original. |
| A mark in the queue for a job with a copy | The `Copy` button and the snackbar `Copy queued` show it. |
| `Original` or `Save as new` for a card with no edited version | There is no edited version to delete or to keep. |

### 16.18 The build (WP-U7)

1. The engine is WP-L2 as merged: `queue_export` with `output`, `copy_clip(path, target)`, `revert_to_original`, `LibraryClip` with `edited` (with `edited.target`) and `last_target`. Each need of section 16.15 is in the engine. The old `Export` flow of the editor is gone.
2. The editor keeps the render key (the edits and the target) of each Save job that it adds. The state `queued` or `running` needs a job with the key of the screen; `saved` needs the key of the edited version.
3. `Copy` of the header: in the states `saved` and `none` it calls `copy_clip` (the clip goes to the clipboard at once). In the state `save` it adds a Save job with a copy (`queue_export` with `copy_to_clipboard: true`), also when only the target is new: `copy_clip` would copy the older edited version then. In the states `queued` and `running` it adds no job, and the window copies the clip at the end of that job.
4. `revert_to_original` does not tell if the clipboard followed. The snackbar `Original` therefore never shows the keys `Ctrl` + `V` (the third snackbar of `Original` on the sheet of the components).
5. The queue hides a done Save row whose file is gone (rule 8 of section 16.10): an older done Save of the same clip, or a done Save before an `Original` in this window.
6. The highest panel (`Advanced` on, `Custom`, `Smooth`, 1 info bar, the buttons) fits: `bun run design-check` fails when the content of the panel is higher than the panel.
7. Checks: `bun run design-check` (each state of the mockups of this section next to its mockup, dark and light, with the versions rule and the button rule), `bun run versions-check` (Save, the swap, Copy queued, Original, Save as new, Quick cut, Fit), and `python design/v2/check.py`.

## 17. The buffer follows the games: `Off`, `Auto`, `On`, and `Desktop` in Settings (WP-D12, WP-U11)

Status: built, 2026-12-06 (WP-G3, WP-U8), and changed 2026-12-07 (WP-R3, WP-U11). The owner said yes to the words, the own tray icon of `Auto` (proposal A) and the row `Desktop` in Settings > Capture. On 2026-12-07 the owner chose answer `b` of question 4 of section 21.16: "the window gets the same 3 cells `Off`, `Auto`, `On` as the tray, and the row `Follow games` goes away". This section describes the build of that answer. The switch with 2 cells and the row `Follow games` are gone.

The owner said: "upon game detection it would be nice if the buffer turns on or off automatically (this being an option in the settings too, by default should be on)". Then: "the switch always follows game, manual on/off allow for desktop -> could be another option to turn on/off to allow for desktop capture. should switch seamlessly between games and desktop though." And on 2026-12-07: "Best would be to just have the tray icon open up the UI and that they're perfectly synced together".

If this section and sections 3 to 16 disagree, this section is correct. Section 21 is correct where it and this section disagree.

The design in 6 lines:

1. The top bar has the 3 cells `Off`, `Auto` and `On`: the same 3 lines as the group `Buffer` of the tray menu. The selected cell is the mode that the user selected (`Status.buffer_mode`), in the window and in the tray.
2. `Auto` follows the games with no click: a game with focus starts the buffer, its exit stops it. `Auto` stays selected while a game records.
3. The status at the left of the cells shows what records. A game shows its name. The desktop shows the tag `Desktop` in a frame.
4. `Auto` has its own symbol: the 4 corners of the frame of `Off`. An open frame means that fn8 waits, as in the other screens.
5. Settings > Capture has the switch `Desktop` (default off): in `Auto`, fn8 records the desktop while no game runs.
6. A change between the desktop and a game shows no sign other than the status text: no snackbar, no sound, no flash.

### 17.1 Words

| # | Word | Where | Meaning |
|---|---|---|---|
| 1 | `Off`, `Auto`, `On` | The 3 cells of the top bar. The 3 lines of the group `Buffer` of the tray menu. | `Off`: nothing records, and no game starts the buffer. `Auto`: a game with focus starts the buffer, and its exit stops it. `On`: fn8 records now, the game that runs, else the desktop. |
| 2 | `Auto` | Text of the status | fn8 waits for a game. Nothing records. |
| 3 | `Desktop` (a tag: uppercase, in a frame) | The status of the top bar, in the place of the name of the game. The row `Now` of Settings > Games. | The buffer records the desktop and no game |
| 4 | `Desktop` | Row of Settings > Capture, a switch | In `Auto`, fn8 records the desktop while no game runs |
| 5 | The symbol with 4 corners (no word on the screen, `Auto` for a screen reader) | The status of the top bar. The row `Now`. The tray icon. | fn8 waits for a game |

Words that went away (WP-U11): `Follow games`, the titles of the switch with 2 cells (`Start now`, `Stop for this game`, `Stop: back to Auto`, `Stop: the buffer stays off`), and the full text `Off. The next game starts the buffer.`

### 17.2 Mockups

8 pages, each in dark and light (16 screenshots in `design/v2/screenshots/`). Each game and each number is invented.

| Mockup | Content |
|---|---|
| `buffer-auto.html` | The library while fn8 waits for a game: the symbol with 4 corners, `Auto`, and the cell `Auto` is selected |
| `buffer-game.html` | A game records in `Auto`: its name, and `Auto` stays selected |
| `buffer-desktop.html` | `Desktop` is on: `Auto` records the desktop, and the tag `Desktop` is in the place of the name |
| `buffer-off.html` | The user selected `Off` while a game runs: `Off` |
| `buffer-on.html` | The user selected `On` and no game runs: the desktop records, and `On` is selected |
| `settings-capture-desktop.html` | `Desktop` is on: the top bar shows that the desktop records. The tooltip of `Desktop` is open. |
| `components-buffer.html` | A sheet: each state of the top bar, the table of the clicks, the row `Desktop`, the row `Now` in 3 states (a game, the desktop, `Auto`), and the 5 symbols |
| `tray-auto.html` | A sheet: the tray icon of `Auto` (the owner chose proposal A) with the 4 other icons that fn8 ships, on both taskbars |

`settings-capture-follow.html` and `settings-capture-follow-off.html` went away with the row `Follow games`. Each page of sections 17 to 21 that shows a top bar with a recorder state has the 3 cells (`build.py` `buffer_cells`). The older mockups keep the top bar of version 2.

### 17.3 Terms and states

| Term | Meaning |
|---|---|
| Mode | What the user selected: `Off`, `Auto` or `On` (`Status.buffer_mode`, kept in `capture.buffer_mode` by the recorder) |
| Records | The buffer runs: `Status.state` is `buffering` or `saving` |
| Source | What the buffer records: a game (`Status.game` has a value) or the desktop (`Status.game` is empty) |

The app computes the state from the `Status` of the recorder. It keeps no state of its own.

| `Status.state` | Other condition | State | Symbol (`build.py`) | Text on the screen | Selected cell |
|---|---|---|---|---|---|
| `off` | mode `auto` | `Auto` | 4 corners (`state-auto`) | `Auto` | `Auto` |
| `off` | mode `off` (or `on` for a moment before the buffer starts) | `Off` | Empty frame (`state-off`) | `Off` | The mode |
| `buffering` | `game` has a value | A game | Frame with a square (`state-buffering`) | `Valorant · 30 s · 20 MB` | `Auto` or `On` |
| `buffering` | `game` is empty | The desktop | Frame with a square | The tag `Desktop`, then `30 s · 20 MB` | `Auto` (with `Desktop`) or `On` |
| `saving` | | Saving | Square with an arrow | `Saving` (no change) | The mode |
| `buffering` | `health` is `restarting` | `Restarting` (section 21.7) | The waiting mark | `Restarting` | The mode |
| `error` | | Error (no change) | Triangle | `Status.error` (no change) | The mode |
| No pipe | | Not running (no change) | Empty frame | `Not running` and `Start` | None, the cells are disabled |

The data after the name (`30 s · 20 MB`, `20 Mbps`, `Quality 80`, `No limit`) is that of section 15.5, rule 4. A recorder of an older version sends no `buffer_mode`: the app reads it as `auto`, as the recorder does.

### 17.4 The top bar: the status and the 3 cells

The order of the top bar stays (section 3.2): the tabs, the status, then the label `Buffer` and the 3 cells `Off`, `Auto`, `On` in this order. The cells are the component `.segmented` of section 3: the selected cell is inverse.

**The status.** The symbol and the text of section 17.3. The full text is the `aria-label` and the `title`:

| State | `aria-label` and `title` |
|---|---|
| `Auto` | `Auto. The buffer starts when a game has focus.` |
| `Off` | `Off. The buffer stays off until you select Auto or On.` |
| A game | `Buffering: Valorant, 30 s, 20 MB` (no change) |
| The desktop | `Buffering: the desktop, 30 s, 20 MB` |

The tag `Desktop` is the component `.kind-tag` of section 16.10: uppercase, 16 px high, in a frame. A name of a game never has a frame, so the user sees the difference with no hue and with no knowledge of the names of the games.

**A click.** A click on a cell sends `Request::SetBufferMode { mode }` (the command `set_buffer_mode`), the request of the tray menu. The app shows the `Status` that the request returns. A click on the selected cell sends nothing.

| State | Cells | A click on `Off` | A click on `Auto` | A click on `On` |
|---|---|---|---|---|
| `Auto` | `Off [Auto] On` | `Off`: no game starts the buffer | Selected: no change | `On`: fn8 records the desktop now |
| A game in `Auto` | `Off [Auto] On` | `Off`: the game stops, and no game starts the buffer | Selected | `On`: the game records, and the desktop after it |
| The desktop in `On` | `Off Auto [On]` | `Off`: the recording stops | `Auto`: the recording stops, and the next game starts it | Selected |
| `Off` | `[Off] Auto On` | Selected | `Auto`: the game in front starts the buffer at once | `On`: fn8 records the game, else the desktop |

The brackets show the selected cell. `Auto` and `On` after `Off` record the game that `Off` stopped, also when the window of fn8 has the focus (WP-R3, item 1).

Rules:

1. The selected cell is `Status.buffer_mode`. It moves only when a `Status` says so: the app does not guess the next state after a click (section 21.9, rule 2).
2. A game that starts or ends in `Auto` changes only the status. `Auto` stays selected.
3. `Saving` and `Restarting`: the selected cell stays.
4. Error: the selected cell stays the mode that the user selected. `Retry` of the info bar asks for that mode again (section 21.7).
5. No pipe: the cells are disabled, and no cell is selected (section 3.3).
6. The title of each cell says what its mode does: `Off`: `No game starts the buffer until you select Auto or On`. `Auto`: `A game with focus starts the buffer, and its exit stops it`. `On`: `fn8 records now: the game, else the desktop`.
7. The arrow keys move the selection, as in each group of cells. Each move is a click on that cell.

**Markup.**

```html
<div class="status" id="buffer-status" data-state="auto" role="status"
     aria-label="Auto. The buffer starts when a game has focus." title="Auto. The buffer starts when a game has focus.">
  <svg class="ico">…</svg><span>Auto</span>
</div>
<div class="inline-control buffer-mode" data-mode="auto">
  <span>Buffer</span>
  <div class="segmented" role="radiogroup" aria-label="Buffer" aria-describedby="buffer-status">
    <button class="segment" type="button" role="radio" aria-checked="false" title="No game starts the buffer until you select Auto or On">Off</button>
    <button class="segment" type="button" role="radio" aria-checked="true" title="A game with focus starts the buffer, and its exit stops it">Auto</button>
    <button class="segment" type="button" role="radio" aria-checked="false" title="fn8 records now: the game, else the desktop">On</button>
  </div>
</div>
```

| Attribute | Values | Meaning |
|---|---|---|
| `data-state` on `.status` | `off`, `auto`, `buffering`, `saving`, `error` | The state of section 17.3 |
| `data-source` on `.status` | `game`, `desktop`. Only while the buffer records. | The source |
| `data-health` on `.status` | `restarting`, `stalled` (section 21.7) | The health of the buffer |
| `data-mode` on `.buffer-mode` | `off`, `auto`, `on`. None while no recorder runs. | The selected cell |
| `aria-describedby` on the group | The `id` of the status | A screen reader reads `Buffer, Auto, selected` and then the full text of the status |

### 17.5 Settings > Capture: `Desktop`

The section Capture has 4 rows, in this order: `Desktop`, `Source`, `Max FPS`, `Pointer`.

| Row | Control | `aria-label` | Config field | Default | Tooltip of the help glyph |
|---|---|---|---|---|---|
| `Desktop` | Switch | `Desktop` | `capture.desktop` | Off | `fn8 records the desktop while no game runs, so the buffer and the microphone stay on.` |

Rules:

1. A change applies at once (WP-G3, acceptance 5). The app writes the field and sends `Request::ReloadConfig`, as for each other row. No info bar shows. The mode does not change.
2. The top bar shows the result. `Desktop` on while fn8 waits in `Auto`: the desktop records at once, and `Auto` stays selected.
3. `On` records the desktop with each value of `Desktop`. `Off` records nothing with each value.
4. `Auto start` of the section Games (`games.auto_arm`) stays. It decides which programs start the buffer in `Auto` and `On`: each game of the index, or only an added program.
5. The tooltip of `Desktop` names the microphone, because fn8 opens the microphone while the buffer is on (tooltip of `Microphone`, section 10.6). With `Desktop` on, that is at all times in `Auto`.
6. The old key `capture.auto_buffer` of `Follow games`: an older `config.toml` with it loads, and the first write of the app removes it and keeps each other value and comment (`crates/fn8-ui/src/config_store.rs`, test `first_write_of_a_file_with_auto_buffer_keeps_each_value_and_drops_it`).

### 17.6 The moment of a change between the desktop and a game

The owner: "should switch seamlessly". The change is quiet.

1. The status text changes in its place, at once (0 ms, section 3.11): the tag `Desktop` becomes the name of the game, or the reverse.
2. The cells do not move.
3. No snackbar, no info bar, no sound, no notification, and no animation shows the change.
4. The tray icon stays the icon of Buffering during the change. It does not show `Off` or `Auto` between the 2 sources. Only the tooltip changes.
5. The status has `role="status"`, so a screen reader reads the new source one time.
6. A change from `Auto` to a game (a game starts) and from a game to `Auto` (the game closes) is the same: the symbol and the text change at once, with no other sign.
7. The top bar must not show `Auto` or `Off` for a moment during a change between 2 sources. WP-G3 meets need 4 of section 17.13 (the new recorder starts before the old one stops, and `Status.state` stays `buffering`), so the app shows each `Status` at once and holds no state. `bun run buffer-check` fails if the top bar shows another state or another selected cell during a change.

### 17.7 Tray

The tray belongs to `fn8.exe`. Section 21.8 gives the menu: the group `Buffer` has the lines `Off`, `Auto` and `On`, and the bullet is the selected cell of the window (section 21.9).

| Part | State | Text or behavior |
|---|---|---|
| Tooltip | `Auto` | `fn8: auto, waits for a game` |
| Tooltip | The desktop | `fn8: buffering the desktop, 30 s, 20 MB` |
| Tooltip | `Off`, a game, Saving, Error | No change |
| F8 | `Auto` with no game, `Off` | As now (`design/spec.md` section 4.1, rule 4): the error sound, the Error icon for 1 s, the tooltip `fn8: buffer is off` |

The owner chose proposal A (2026-12-06): `Auto` has its own icon. `tray-auto.html` shows both proposals.

1. The icon uses the 2 colors and the pixel sizes of the 4 other icons. `python design/v2/icons/make_icons.py` makes `assets/tray/auto.ico`, `design/v2/icons/auto.svg` and 4 PNG files in `design/v2/icons/preview/`.
2. Measured at 16 px with the limits of `design/icons/check_icons.py`: 64 visible pixels on the dark taskbar and 96 on the light taskbar (minimum 24). 32 pixels differ from `Off` on each taskbar (minimum 16), 60 or more from each other icon. The script fails below a limit.
3. `design/icons/check_icons.py` and `design/v2/check.py` check the 5 icons. `crates/fn8/src/tray.rs` embeds `auto.ico` (`TrayIcon::Auto`) and picks it while the buffer is off and fn8 waits for a game.
4. The icon does not change between a game and the desktop.

### 17.8 Settings > Games: the row `Now`

The row has 4 states (section 14.6 has 2):

| State | Content | Tooltip |
|---|---|---|
| A game records | The symbol of Buffering, the name, `Ignore` (no change) | `fn8 records this game now.` |
| The desktop records | The symbol of Buffering and the tag `Desktop`. No `Ignore`. | `fn8 records the desktop now, because no game runs.` |
| fn8 waits for a game (`Auto`) | The symbol of `Auto` and `None` | `fn8 waits for a game, so use Add game if your game runs.` |
| `Off` | The empty frame and `None` (no change) | `fn8 records no game now, so use Add game if your game runs.` |

`Wait for game` of the queue (section 15.8) does not change: the queue waits only while `Status.game` has a value. Thus the queue runs while the desktop records.

### 17.9 Text and names for a screen reader

| Place | Text |
|---|---|
| Top bar | `Buffer`, `Off`, `Auto`, `On` |
| Status | `Auto`, `Off`, the tag `Desktop` |
| Settings > Capture | `Desktop` |
| Row `Now` | `None`, the tag `Desktop` |

| Element | Name |
|---|---|
| The 3 cells | A radio group with the name `Buffer` and the status as its description. Each cell is a radio button with its word and its title. |
| Status | The full text of section 17.4 |
| Tag `Desktop` | The text `Desktop`. The full text of the status has `the desktop`. |
| Symbol of `Auto` | `aria-hidden`: the status has the word |
| Help glyph | `Help: Desktop` |

Each tooltip is 1 sentence of 20 words or fewer. Each label has 1 or 2 words.

### 17.10 Keys

1. No key is new. The cells have no key of their own, as before: a key that stops the recording by accident costs clips.
2. The group is one Tab stop after the tabs, on the selected cell. The arrow keys select the next or the previous cell.
3. In Settings > Capture the Tab order is: `Desktop` (help glyph, switch), then the 3 older rows.

### 17.11 States with no color (additions to section 9)

| State | Signal |
|---|---|
| fn8 waits for a game | The symbol with 4 corners, and the cell `Auto` is inverse |
| The buffer is off | The empty frame, and the cell `Off` is inverse |
| A game records | The frame with a square, the name of the game, and the cell of the mode is inverse |
| The desktop records | The frame with a square, the tag `DESKTOP` in a frame, and the cell of the mode is inverse |

### 17.12 Styles, symbol and checks

1. The cells are `.segmented` and `.segment` of section 3, in `.inline-control.buffer-mode`. The app gives `.topbar .buffer-mode` the right padding of the switch of version 2 (`ui/src/styles/components.css`); the mockups give it inline. The rule `.switch[data-rest]` of `design/v2/components.css` has no user now.
2. The tag `Desktop` is `.kind-tag` with the text color.
3. One symbol: `state-auto` in `build.py`, 4 shapes with straight lines only.
4. `build.py`: `buffer_cells(mode, status_id)` gives the 3 cells, and `buffer_topbar(active, view, mode)` the top bar of sections 17 to 21.

Checks (additions to section 12):

| Check | Fails when |
|---|---|
| mockups: buffer | In a top bar with a state (`data-state`) or a mode (`data-mode`): the status has no state. The group is not the 3 cells `Off`, `Auto`, `On` in this order. Not exactly 1 cell is selected, or the selected cell is not the mode of the group. The selected cell looks as each other cell. The status says `Auto` and `Auto` is not selected, the status says `Off` and `Auto` is selected, or the buffer records and `Off` is selected. The name of the status does not say `Auto`, `Off` or `desktop`. A status that records has no source, or a status that does not record has one. The tag `Desktop` shows for a game, or does not show for the desktop. The status has no symbol. The group does not point to the status (`aria-describedby`), or a cell has no `title`. |

The self-test of `check.py` has 16 cases for this check: 1 page with 2 good top bars (must pass) and 15 bad inputs, one for each sentence of the row above. `ui/scripts/design-check.ts` has the same rule with 13 bad inputs on the app.

### 17.13 Decisions that the integrator must know

What the screens need from the engine:

| # | Need | Package | Status |
|---|---|---|---|
| 1 | `Status.buffer_mode` is the mode that the user selected, in the window and in the tray | WP-R3 | Built |
| 2 | `Request::SetBufferMode { mode }` selects `Off`, `Auto` or `On`, and answers with the `Status` after it | WP-R3 | Built |
| 3 | `Off` holds until `Auto` or `On`, also when the stopped game closes and starts again | WP-R3, WP-U11 | Built (`crates/fn8/src/game.rs`, test `off_blocks_arming_until_auto_or_on`) |
| 4 | During a change between the desktop and a game, `Status.state` stays `buffering`. Only `Status.game` changes. | WP-G3 | Built |
| 5 | `Status.game` is empty while the desktop records | WP-G3 | Built |
| 6 | `Request::SetBuffer { on }` of an older app is the mode `On` or `Off` | WP-U11 | Built (`crates/fn8/src/control.rs` `mode_of_switch`) |

More decisions:

1. The app sends only `Request::SetBufferMode`. The command `set_buffer` stays for an app of an older version.
2. The field `capture.auto_buffer` is gone from `fn8_types::config`. The recorder and the app ignore the key in an older file.
3. The tooltip of `Desktop` says that the microphone stays on. This comes from the tooltip of `Microphone` ("fn8 opens it only while the buffer is on"). It was not measured with a recorder.
4. The tray icon of `Auto` is `assets/tray/auto.ico`.
5. Nobody used this build with a real recorder, a real game or a real tray. The owner must accept the look in a package.

### 17.14 Questions for the owner

The owner answered the questions of 2026-12-06 (the words, the tray icon A, the rows in Capture), and question 4 of section 21.16 on 2026-12-07 (`b`: the 3 cells). No question is open.

### 17.15 Not in this version

| Left out | Reason |
|---|---|
| A snackbar, a sound or a flash at a change of the source | The owner: "seamlessly". The status text is the only sign. |
| A mark on a clip that holds the desktop and a game | WP-G3 decides what a clip holds right after a change. The card has no place for a 2nd source. |
| The name of the game in the state `Off` (`Off · Valorant`) | `Status` has no game while the buffer is off |
| A key for the cells | A wrong key stops the recording |
| A question before `Desktop` turns on | The switch is easy to turn off, and its tooltip names the microphone |
| A tray icon for the desktop | The tray shows the state. The tooltip and the top bar show the source. |

## 18. Subtitles: speech to text on this PC, burned into the export (WP-D13)

Status: built, 2026-12-07 (WP-U9 on the engine of WP-SB2). Approved by the owner, 2026-12-06 (form: look and the 16 words yes, the answers of section 18.19). After WP-SB1, the owner picked the model: "i think parakeet might be the best". Then the owner removed the language: "Remove the Language select (editor and Settings)", because Parakeet finds the language by itself and cannot take or report one. Section 18.21 lists what the build changed.

Section 22 (several speakers, a design of 2026-12-07 that is not built) changes 8 parts of this section: rule 1 of section 18.3, the lane of section 18.6 while the tab `Subtitles` shows, the row `COLOR` of section 18.8, the place of the actions of a line (section 18.9), `Join`, the keys 1 to 4, need 3 of section 18.18, and 2 rows of section 18.20. Section 22.17 has the list. Until a package builds section 22, this section is what fn8 does.

The owner said: "asr speech transcription locally hosted customisable subtitles". The owner then chose in a form (2026-12-06):

1. Voices: the `Mic` and `Discord` tracks. No game voice lines. No speaker labels.
2. When: a `Subtitles` action in the editor, and a setting for automatic subtitles after each save (default off, only when idle, never while a game records).
3. Look: 2 styles, chosen for each clip. `Line`: 1 to 2 lines at the bottom. `Word pop`: 1 to 3 big words, the current word highlighted.
4. Controls: the words and the times, the size S/M/L, the position (drag), the text color and the highlight color, the font.
5. No `.srt` file.
6. The model comes with a download on the first use (about 0.6 GB, SHA-256 checked).

If this section and sections 1 to 17 disagree, this section is correct.

The design in 8 lines:

1. The right panel of the editor has 2 tabs: `Export` and `Subtitles`. The key U changes the tab, and it starts the subtitles of a clip that has none.
2. The tab `Subtitles` shows one state at a time: the model (download), the job (progress), or the style and the lines.
3. The subtitles are a lane of the timeline, with one bar for each line. The list in the panel has the words of each line.
4. The user changes the words in the list. Enter ends the typing. Shift+Enter splits the line at the caret, as a new line in Discord.
5. The style is for the whole clip: `Line` or `Word pop`, the size, the font, 2 colors, and a position that a drag on the picture sets.
6. The colors of the subtitles are content of the video. They show on the picture and in 12 small swatches. Each other part of fn8 stays gray.
7. A subtitles job is a job of the queue (section 15.8). Thus `Wait for game`, Cancel, `Retry` and the `Queue` button work for it with no new rule.
8. The subtitles are an edit of the clip. `Save` burns them into the picture. They do not change the predicted size.

### 18.1 New words (the owner must say yes)

| # | Word | Where | Meaning |
|---|---|---|---|
| 1 | `Subtitles` | Second tab of the right panel of the editor (key U). Name of the lane. Section of the settings. Target text of a job in the queue. | The words that people say, as text on the picture |
| 2 | `Start` | Main button of the tab `Subtitles` (hint `U`) | fn8 makes the subtitles of this clip now |
| 3 | `Line` | Segment of `STYLE` | The style that shows a whole line: 1 or 2 rows of text at the bottom |
| 4 | `Word pop` | Segment of `STYLE` | The style that shows 1 to 3 large words, with the current word in the highlight color |
| 5 | `Highlight` | Row of the style | The color of the current word in `Word pop` |
| 6 | `Lines`, `Line` | Label of the list, label of the actions of the selected line | A line is one subtitle: the words that show together |
| 7 | `Split`, `Join`, `Remove` | Buttons below the list | The words of section 6 for a part of the clip, now also for a line |
| 8 | `Model`, `Download`, `Not downloaded`, `Downloading`, `Download failed` | Tab `Subtitles`, and the row `Model` of the settings | The speech model: a file of about 0.6 GB that fn8 downloads 1 time |
| 9 | `Transcribing` | Label while the job of the clip runs | fn8 makes the lines from the voices |
| 10 | `No subtitles`, `No speech`, `No voice track`, `Subtitles failed` | Info bars of the tab `Subtitles` | The 4 results with no lines (section 18.5) |
| 11 | `Auto subtitles` | Row of Settings > Subtitles. Target text of an automatic job in the queue. | After each save, fn8 makes the subtitles when it is idle |
| 12 | The tag `Mix` | Head of the subtitle lane, and after the count of the list | The lines come from the mixed sound of an old clip, with the game sound in it |
| 13 | `Reset style`, `Remove subtitles` | `More` menu of the tab `Subtitles` | The default style again. No subtitles for this clip. |
| 14 | (removed) | | The owner removed `Language` and `Auto · EN`: "Remove the Language select (editor and Settings)". |
| 15 | `Subtitles ready`, `Model removed` | Snackbars | Section 18.14 |
| 16 | `Style`, `Size`, `Font`, `Color`, `Position`, `Missing` | Rows of the style | Section 18.8 |

No word of sections 1 to 17 goes away.

### 18.2 Mockups

22 pages, each in dark and light (44 screenshots in `design/v2/screenshots/`). Each word, each time and each number is invented: `build.py` reads no sound and runs no model. The clip `Flick` (Valorant, 30 s, 18.2 MB of 20 MB) has 10 lines from its `Discord` and `Mic` tracks. The playhead is at 0:10.1, in line 4 (`he is low, he is one shot`), and the current word is `one`.

| Mockup | Content |
|---|---|
| `editor-subtitles.html` | The style `Line`: the subtitle lane, the tab `Subtitles` with the style and the 10 lines, line 4 selected |
| `editor-subtitles-pop.html` | The style `Word pop`: 3 large words, `one` in yellow, the font Impact, the frame of the block that takes a drag |
| `editor-subtitles-crop.html` | `Word pop` with the 9:16 crop: 1 word fits the narrow picture |
| `editor-subtitles-edit.html` | The user types in line 4: a dashed frame, the caret between 2 words, and `Split` is on |
| `editor-subtitles-font.html` | The open font list. The pointer is on `Impact`, and the picture shows that font. |
| `editor-subtitles-menu.html` | The `More` menu of the tab: `Reset style`, `Remove subtitles` |
| `editor-subtitles-keys.html` | The Keys list with the 5 new rows |
| `editor-subtitles-export.html` | The tab `Export` of a clip with subtitles: `Save` is inverse, and the predicted size is the size of the target |
| `editor-subtitles-advanced.html` | The highest export panel of section 16.4 with the 2 tabs: it still fits |
| `editor-subtitles-empty.html` | The tab `Subtitles` of a clip with no subtitles: `No subtitles` and `Start` |
| `editor-subtitles-model.html` | The first use: `MODEL`, `0.6 GB`, `Not downloaded`, and `Download` |
| `editor-subtitles-download.html` | The download runs: `35%`, a progress bar, `212/602 MB`, `Cancel` |
| `editor-subtitles-failed.html` | The download failed: the info bar `Download failed` with `Retry` |
| `editor-subtitles-running.html` | The job of the clip runs: `TRANSCRIBING`, `62%`, `Cancel`, and the `Queue` button shows the same job |
| `editor-subtitles-none.html` | The model found no speech: the info bar `No speech` and `Start` |
| `editor-subtitles-mix.html` | An old clip with one `Mix` lane: the tag `MIX`, and a long line in 2 rows |
| `settings-subtitles.html` | Settings > Subtitles with no model: `Auto subtitles` is disabled, and its tooltip says why |
| `settings-subtitles-download.html` | The row `Model` while the download runs |
| `settings-subtitles-failed.html` | The info bar `Download failed` below the row `Model` |
| `settings-subtitles-ready.html` | The model is on the disk (`602 MB`, `Remove`), and `Auto subtitles` is on |
| `export-queue-subtitles.html` | The queue: a job from the editor runs, 2 automatic jobs wait behind an export, 2 automatic jobs are done (`7 lines`, `No speech`) |
| `components-subtitles.html` | A sheet with each state: the picture in both styles and 3 sizes, the lane, the tabs, the style, the list, the model and the job, the 7 info bars, the 4 states of the settings, the 8 rows of the queue, the 2 snackbars, the Keys list |

The older mockups have no tabs in the right panel. `build.py` did not change their content: only `index.html` changed.

### 18.3 Terms and the data

| Term | Meaning |
|---|---|
| Line | One subtitle: a group of words that show together. One bar of the lane and one row of the list. |
| Row | One row of text on the picture. A line shows as 1 or 2 rows. |
| Word | One word of a line, with its start and its end |
| Current word | The last word that started before the playhead. `Word pop` gives it the highlight color. |
| Voice tracks | `Mic` and `Discord`. An old clip has only `Mix`. |
| Transcript | What the model found for a clip: the lines, the words, the times, the voice tracks. fn8 keeps it with the clip. |
| Model | The speech model: Parakeet TDT 0.6B v3 (int8), the choice of the owner after WP-SB1. |
| Subtitles job | One run of the model for one clip. It is a job of the queue. |

The data that the controls change, with the names of WP-SB2 (`crates/fn8-types/src/edit.rs` and `config.rs`):

```text
ClipEdits.subtitles: Option<Subtitles>      None: the clip has no subtitles (no JSON key)
Subtitles      { style, lines }
SubtitleStyle  { kind: line | pop, size: s | m | l, font, color: "#RRGGBB", highlight: "#RRGGBB", position: Option<SubtitlePosition { x, y }> }
SubtitleLine   { start_ms, end_ms, words, track: mic | discord | mix }
SubtitleWord   { text, start_ms, end_ms }
Transcript     { lines, tracks }            kept with the clip, outside the edits; no lines: No speech

config.toml    subtitles.auto = false, ui.subtitle_style = the last style that the user set
```

Rules:

1. The lines are in the order of time, and they do not overlap. The picture shows 1 line at a time. When 2 people speak at the same time, the line that starts later waits for the end of the first line. Section 22.8 changes this rule: only the lines of one speaker do not overlap, and the picture shows 2 lines when 2 speakers speak at the same time.
2. The times are clip times, as for a text item (section 6.12, rule 12). A line in a removed part or outside the selection does not show. A line in a part at 0.5x shows for twice the time.
3. fn8 transcribes the whole clip, also outside the selection. A later change of a handle needs no new job.
4. fn8 keeps the transcript with the clip. `Reset edits` and `Remove subtitles` remove the subtitles from the edits, and the transcript stays. `Start` then brings the lines back at once, with no model run and with no edit of the words.
5. How fn8 makes lines from the words (default values, WP-SB2 can tune them): a new line starts after a pause of 0.6 s or more, after `.`, `?` or `!`, and after 12 words. A line ends 0.3 s after its last word, or at the start of the next line. The shortest line is 0.5 s.
6. A line knows its track. A line from a muted track does not show (section 18.6).
7. A new set of subtitles gets the style in `ui.subtitle_style`. With no stored style, it gets the default values of section 18.8.
8. Each change of a line or of the style is 1 step of `Undo` (section 6.8, rule 4).

### 18.4 Where `Subtitles` starts: the 2 tabs of the right panel

The tools row has no room for a button `Subtitles`: with it, the row needs 981 px and has 928 px (measured in a mockup). Thus the action is a tab of the right panel, and that tab is the one place for each subtitle control.

| Control | Key | Text | `aria` name | What it does |
|---|---|---|---|---|
| Tab 1 (`.panel-tab`) | U | `Export` | `Export` (`role="tab"`, `aria-selected`), `title` `Export (U)` | Shows the export panel of sections 15.7 and 16.4 |
| Tab 2 | U | `Subtitles` | `Subtitles`, `title` `Subtitles (U)` | Shows the tab `Subtitles` in its state (section 18.5) |

1. The tabs (`.panel-tabs`, `role="tablist"`) are at the top edge of the panel: 2 tabs of the same width, 28 px high. The selected tab is bold and has a 2 px line below it, as a tab of the top bar.
2. The tabs replace the label `EXPORT`. They take the room of that label and of the top padding, so the content of the panel has the same room as before. The highest panel of section 16.4 has 680 px in the panel of 688 px, with and with no tabs (measured in `editor-save-advanced.html` and `editor-subtitles-advanced.html`). `check.py` fails if the content is higher than the panel.
3. The key U changes the tab. From `Export` to `Subtitles`, U also does `Start`, if the clip has no subtitles, the model is on the disk, and no job of this clip waits or runs. Thus 1 key gives subtitles.
4. A click on the tab `Subtitles` starts no job. The tab then shows `No subtitles` and `Start`.
5. The panel (`aside.panel`) has the name of the selected tab as its `aria-label`.
6. A clip opens with the tab `Export`. The tab stays as it is while the editor shows the clip.
7. Ctrl+S, Ctrl+Shift+S and Ctrl+C work in both tabs. The subtitle lane and the picture show the subtitles in both tabs.

### 18.5 The states of the tab `Subtitles`

| State | When | Content | Main button (36 px, at the bottom) | Mockup |
|---|---|---|---|---|
| No model | The model is not on the disk | `MODEL` with a help glyph, `0.6` at 40 px and `GB`, the mark `i` and `Not downloaded` | `Download` (inverse), with a help glyph | `editor-subtitles-model.html` |
| Download runs | After `Download` | `DOWNLOADING`, the percent at 40 px, a progress bar, `212/602 MB` | `Cancel` | `editor-subtitles-download.html` |
| Download failed | The download stopped with an error | The content of `No model`, then the info bar `Download failed` with `Retry` | `Download` | `editor-subtitles-failed.html` |
| No subtitles | The model is on the disk, the clip has no subtitles and no job | The info bar `No subtitles` | `Start` (inverse, hint `U`), with a help glyph | `editor-subtitles-empty.html` |
| Queued | The job of this clip waits in the queue | `SUBTITLES`, the waiting mark and `Queued` | `Cancel` | `components-subtitles.html` |
| Transcribing | The job of this clip runs | `TRANSCRIBING`, the percent at 40 px, a progress bar, `18.6/30.0 s · Mic · Discord` | `Cancel` | `editor-subtitles-running.html` |
| Failed | The model stopped with an error | The info bar `Subtitles failed` with `Retry` | `Start` | `components-subtitles.html` |
| No speech | The model found no word | The info bar `No speech` | `Start` | `editor-subtitles-none.html` |
| Done | The clip has subtitles | The style (section 18.8), the lines, and the actions of the selected line (section 18.9) | None | `editor-subtitles.html` |
| Old clip | The clip has only the `Mix` track | As each other state. The job line reads `18.6/30.0 s · Mix`. In the state Done, the tag `MIX` is in the head of the lane and after the count of the list, and the tooltip of `LINES` says why. | | `editor-subtitles-mix.html` |
| No voice track | The clip has separate tracks, and no track is `Mic` or `Discord` | The info bar `No voice track` | `Start`, disabled | `components-subtitles.html` |

Rules:

1. The states `No model`, `Download runs` and `Download failed` are the states that the brief asks for: not downloaded, downloading with progress, failed. Ready is each state below them.
2. After a download that the user started in this tab, the job of the clip starts with no second click, if the editor still shows that clip.
3. Nothing locks: the tools row, the timeline and the tab `Export` work while a download or a job runs (section 15.7, rule 3).
4. The job is a job of the queue. It goes to the end of the queue, as an export. The `Queue` button of the status bar shows it, and `Cancel` of the tab is the Cancel of its row.
5. When the job is done and the editor shows the clip, the tab shows the state Done, and no line is selected. There is no snackbar. If the editor shows a different clip, or a different screen shows, the snackbar `Subtitles ready` gives the title of the clip and `Edit`.
6. `Cancel` stops the job in 1 s. The clip does not change.
7. While a game records and `Wait for game` is off, a job from the editor runs, and the info bar `Game running` shows in the tab. With `Wait for game` on, the job waits (the state Queued), and the queue has `Run now` (section 15.8).
8. The model is necessary only for a job. A clip with subtitles shows the state Done with no model on the disk.
9. `No speech`: the clip gets no subtitles. `Start` runs the job again.

### 18.6 The subtitle lane

1. The lane is a row of the timeline, between the text lane and the video. It is 20 px high. It shows only if the clip has subtitles. With section 22, this lane shows in the tab `Export` only: in the tab `Subtitles`, each speaker has a lane (section 22.5).
2. Head: `SUBTITLES`, the tag `MIX` for an old clip, and the count of the lines at the right.
3. Body: one bar for each line, from its start to its end. A bar has the look of the bar of a text item (section 6.12, rule 9).
4. A bar has no text. A line of 2 s is 24 px wide in a clip of 60 s: that is room for 2 characters. The list of the panel has the words. The `title` of a bar has the time and the words: `0:09.0 to 0:10.8 · he is low, he is one shot`.
5. What the lane is for: it shows when each line shows, in line with the speech in the `Discord` and `Mic` waveforms below it. It takes the selection and the 2 drags.
6. A click on a bar selects the line. The selected bar has a frame in the text color, a lighter fill and thick ends of 3 px. The playhead moves to the start of the line, if it is outside the line.
7. The 2 ends of the selected bar are sliders (`Line start`, `Line end`). A drag of an end changes that time. With the focus on an end, Left and Right change it by 0.1 s, and Shift makes that 1.0 s. An end stops at the next line, and at a length of 0.5 s.
8. A drag of the bar moves the line in time. It stops at the lines before and after it.
9. When the start or the end of a line moves, fn8 scales the times of its words to the new length.
10. A line of a muted track does not show on the picture and in the export. Its bar is dashed and has no fill. Its row in the list is gray with a line through the words. Its `title` ends with `Its track is muted.` When the user turns the mute off, the line shows again. For an old clip, the mute of `Mix` does this for each line.
11. The ranges that the export drops are not dark in this lane, as in the text lane. The picture shows no line there (section 18.3, rule 2).
12. A split of the clip crosses the lane as a thin line, as it crosses each row.

### 18.7 The subtitles on the picture: `Line` and `Word pop`

| | `Line` | `Word pop` |
|---|---|---|
| Shows | The whole line, in 1 or 2 rows | 1 to 3 words of the line: a group |
| Current word | No mark | The highlight color |
| Size `S`, `M`, `L`: the height of the text as a part of the height of the export picture | 4%, 5.5%, 7% | 8%, 11%, 14% |
| Default position: the center of the bottom edge of the block | `50% · 92%` | `50% · 72%` |
| Width limit | 90% of the width of the export picture (with the 9:16 crop: of the crop frame) | The same |
| More text than fits | 2 rows at a time: the next 2 rows show when their first word starts | Fewer words in the group |

1. Groups of `Word pop`: fn8 goes through the words of a line and takes 3 words for each group, or fewer if 3 words are wider than the limit. A group shows from the start of its first word to the start of the next group. The last group shows until the end of the line.
2. Between 2 words, the word before stays the current word. Thus 1 word of a group always has the highlight color.
3. The look: bold text with an edge of 6% of the text height, as a text item (section 6.12, rule 3). The edge is black. It is white when the text color is dark (a luma below 50%). There is no box, no shadow and no animation: a word changes its color at once (section 3.11).
4. The default values give the look of a text item: Cascadia Mono Bold, white, a black edge.
5. The player shows the subtitles as the export draws them. With the 9:16 crop, the subtitles are inside the crop frame: in `editor-subtitles-crop.html`, 1 word fits at the size `M`.
6. The block on the picture takes 3 actions. A click selects the line that shows. A double-click starts the typing in the list. A drag moves the position (section 18.8, rule 6).
7. A text item and the subtitles can be at the same place. fn8 does not move one of them.

### 18.8 The style

The style is for each line of the clip. There is no style for one line. The 6 rows are at the top of the tab, each 28 px high: a label at the left (88 px), its control at the right. With section 22, the row `COLOR` is a row of each speaker (section 22.9), and the style has the 5 other rows.

| Row | Control | Values and default | Key | `aria` name | Data |
|---|---|---|---|---|---|
| `STYLE`, with a help glyph | 2 segments | `Line` (default), `Word pop` | Left and Right in the group | Group `Style` | `style.kind` |
| `SIZE` | 3 segments | `S`, `M` (default), `L` | Left and Right in the group | Group `Size` | `style.size` |
| `FONT` | Select with a list | `Cascadia Mono` (default), then each font family of Windows by name, A to Z | Up and Down in the list, a letter to go to a name, Enter to select, Esc to keep the font | `Font` | `style.font` |
| `COLOR` | 6 swatches and a hex field | White `#FFFFFF` (default) | Left and Right in the group, or a typed value | Group `Color`. Each swatch has its name, for example `Yellow`. The field: `Color as a hex value`. | `style.color` |
| `HIGHLIGHT` | 6 swatches and a hex field | Yellow `#FFE600` (default). Off in the style `Line`. | The same | Group `Highlight`, with `aria-disabled` in the style `Line`. The field: `Highlight as a hex value`. | `style.highlight` |
| `POSITION`, with a help glyph | Data, and a drag on the picture | `50% · 92%` for `Line`, `50% · 72%` for `Word pop` | With the focus on the block: the arrow keys move it by 1%, and Shift makes that 10% | The block: `Subtitles on the picture` | `style.position` |

1. The palette has 6 colors: White `#FFFFFF`, Yellow `#FFE600`, Green `#5CFF5C`, Cyan `#33E0FF`, Pink `#FF5CCD`, Red `#FF4D4D`. A swatch is a radio button of 16 x 20 px. Its `title` is `Yellow · #FFE600`. The swatch of the color now has a 2 px frame in the text color. If the color is not 1 of the 6, no swatch has the frame.
2. The hex field takes each other color: 7 characters, `#RRGGBB`. A valid value applies at once. A value that is not a color does not apply, and the field shows the last color again when it loses the focus.
3. The fill of a swatch and the picture are the only places with a hue. The frame of a swatch, the hex text and each state are gray.
4. In the style `Line`, the row `HIGHLIGHT` is disabled and has 35% opacity. Its `title` is `The color of the current word in Word pop`. The `title` of `COLOR` is `The color of the text`.
5. The font list shows each name in the UI font (section 1, rule 3). While the pointer or the keyboard focus is on a name, the picture shows that font at once. The list is 264 px high at most, and it scrolls. fn8 uses the bold face of a family, if the family has one.
6. The position is the center of the bottom edge of the block, as 2 parts of the export picture. A second row grows up. A drag moves the block. A thin white frame shows on hover, with the keyboard focus and during the drag. The block goes to the center line (50%) when it is within 2% of it. It stays inside the picture, or inside the crop frame. The row `POSITION` shows the 2 values while the block moves.
7. A change of `STYLE` keeps a position that the user set. With no such position (`position` is `None`), the default position of the new style applies.
8. Each change shows on the picture at once. It also writes `ui.subtitle_style`, so the next clip starts with this style.
9. `Reset style` in the `More` menu sets the 6 default values for this clip.
10. A font that is not on this PC (the clip came from a different PC, or the user removed the font): a warning mark with the name `Missing` is before the select, and its `title` is `This font is not on this PC, so fn8 uses Cascadia Mono`. The picture and the export use Cascadia Mono.
11. Widths (measured in `editor-subtitles.html`): the label column is 88 px, the palette and the hex field use 188 px, and the row uses 284 px of the 287 px of the panel.

### 18.9 The lines: the list and the actions of a line

Below the style, from top to bottom:

1. The head of the list, 28 px: `LINES`, the count, the tag `MIX` for an old clip, a help glyph, then at the right `More`.
2. The list (`.sub-list`, `role="listbox"`, name `Lines`): one row for each line, with its start (`0:09.0`) and its words. A row is 24 px high. A long line uses 2 or 3 rows of text. The list scrolls, and the panel does not. With 10 lines the list has room for 13 rows (measured: 314 px).
3. The selected row has a 2 px bar at the left, a lighter fill and bold text (section 9).
4. The actions of the selected line (`.sub-tools`, a toolbar with the name `Line`), only while a line is selected. Row 1: `LINE`, the start and the length (`0:09.0 · 1.8 s`), and `Remove` with the hint `X`. Row 2: `Split` with the hint `Shift+Enter`, and `Join` with the hint `J`. With section 22, these actions are in the tools row of the workspace (section 22.7), and the list gets their room. `Join` then joins the line with the next line of the same speaker.

| Action | Pointer | Key | Result |
|---|---|---|---|
| Select a line | A click on its row, on its bar, or on the block on the picture | Up and Down: the line before and the line after (while a line is selected, or the list has the focus) | The row, the bar and the actions show the line. The playhead moves to its start, if it is outside the line. The list scrolls to the row. |
| Change the words | A double-click on the row, on the bar, or on the block on the picture | Enter starts the typing. Enter or Esc ends it. A click outside also ends it. | The row has a dashed frame and a caret, as a text item (section 6.12, rule 6). The picture shows each change at once. Data: `words` of the line. |
| Split the line | `Split` | Shift+Enter | While the user types: the words after the caret go to a new line, which starts when its first word starts. With no caret: the same at the playhead, if the playhead is between 2 words of the selected line. In each other case `Split` is disabled. |
| Join 2 lines | `Join` | J. While the user types: Backspace at the start of the words joins the line with the line before, and Delete at the end joins it with the line after. | 1 line, from the start of the first line to the end of the second line. `Join` is disabled for the last line. |
| Move the start or the end | A drag of an end of the bar (section 18.6, rule 7) | Tab to the end, then Left and Right (0.1 s), with Shift 1.0 s | `start_ms` or `end_ms` of the line. The row `LINE` shows the new values. |
| Move the line in time | A drag of the bar | None | Both times |
| Remove the line | `Remove` | X. While the user types: a line with no words goes away. | The line is gone. `Undo` brings it back. |

Rules:

1. While the user types, a letter key types a letter, and the edit keys are off (section 6.8, rule 7). Up and Down go to the line before and the line after, and the typing continues there.
2. Enter ends the typing, as for a text item and for `Rename`. Shift+Enter is the split, because it makes a new line in Discord. `Split` and `Join` do not end the typing.
3. A word that did not change keeps its times. A new word or a changed word gets a part of the time between the words around it, by its number of characters.
4. Only 1 thing is selected at a time: a line or a text item. Thus X removes the selected line, the selected text item, or else the part at the playhead (section 6.12, rule 7).
5. Esc has 3 steps, as for a text item: it ends the typing, then it clears the selection, then it goes back to the library.
6. There is no `Language` select. Parakeet finds the language of the speech by itself (the owner removed the select).
7. The `More` menu has 2 items: `Reset style`, a separator, `Remove subtitles`. `Remove subtitles` removes the lines and the lane. The tab then shows `No subtitles`. `Undo` brings the subtitles back, and so does `Start` (section 18.3, rule 4).
8. There is no action to add a line by hand. `Text` (key T) adds a text item for words that the model did not find.

### 18.10 The speech model: download, check, remove

1. fn8 uses 1 model. The owner picks it after WP-SB1. Its files have about 0.6 GB and are in `%LOCALAPPDATA%\fn8\models`. They are not in the installer and not in an update.
2. The download starts only after a click on `Download`, in the tab `Subtitles` or in Settings > Subtitles. fn8 never starts this download on its own. This is the 2nd use of the network in fn8: the 1st is the update.
3. Both places show the same state. Only 1 download runs. It continues when the user leaves the editor or the settings, and it stops when the app closes.
4. fn8 writes a `.part` file and checks the SHA-256 value of the complete file. fn8 uses the model only after the check passes.
5. `Cancel` stops the download and deletes the `.part` file.
6. A failed download shows the info bar `Download failed` with `Retry`. The tooltip gives 1 of 3 reasons (section 18.14): no network, a failed check, a full disk. After a failed check, fn8 deletes the file. After a network error, `Retry` continues from the part that is on the disk.
7. `Remove` (Settings > Subtitles) deletes the model and gives the disk space back. The snackbar `Model removed` has `Undo` for 8 s, and fn8 deletes the files after that time. `Auto subtitles` goes off. Each clip keeps its subtitles and its transcript.
8. The model runs in the app, not in the recorder: the recorder never loads it. It uses the processor only, with 4 threads at a low priority. A GPU path needs the yes of the owner first (`docs/workplan/COMMON.md`, rule 2.10).
9. The size: `0.6 GB` before the download (from the list of files that fn8 has), and the size on the disk after it (`602 MB`). The `title` of the size has the name and the license of the model.

### 18.11 Settings > Subtitles

The section `Subtitles` is new. It is between `Games` and `App` in the list of the sections. It has 2 rows.

| Row | Control | States | `aria` name | Data |
|---|---|---|---|---|
| `Auto subtitles` | Switch `Off`, `On` | Off by default. Disabled while the model is not on the disk: the tooltip then says `Download the model first, because automatic subtitles need it.` | `Auto subtitles` | `subtitles.auto` |
| `Model` | By state (`data-model`): `none`: `0.6 GB` and `Download`. `downloading`: a progress bar of 160 px, `212/602 MB`, `Cancel`. `failed`: as `none`, with the info bar `Download failed` and `Retry` below the row. `ready`: a check mark, `602 MB`, `Remove`. | 4 states | The progress bar: `Download progress` | The model files |

1. A change of a row applies at once. No row restarts the buffer.
2. The Tab order: `Auto subtitles` (help glyph, switch), `Model` (help glyph, button).

### 18.12 Automatic subtitles and the queue

With `Auto subtitles` on:

1. After each save with F8, fn8 adds a subtitles job for the new clip, at the end of the queue. Its target text is `Auto subtitles`.
2. An automatic job starts only while fn8 is idle: no game records (`Status.state` is not buffering or saving with a value in `Status.game`, the rule of `Wait for game`), and no export job runs or waits. This rule does not depend on the switch `Wait for game`.
3. `Run now` of the info bar `Waiting` starts the exports and the subtitles jobs from the editor. It does not start an automatic job.
4. The result goes into the stored edits of the clip, only if the clip has no subtitles then. The job writes `subtitles` and changes no other edit. The style is that of rule 7 in section 18.3.
5. The clip file, the card in the library and the clipboard do not change. The editor then opens with the subtitles on: `Save` is inverse, and `Save` or Ctrl+C burns them into the picture (section 18.13). Question 2 of section 18.19 asks about a `Save` by fn8.
6. With no speech, fn8 writes no subtitles. It keeps the result, so it does not run the job again.
7. An automatic job shows no snackbar.
8. Only a clip that F8 saved gets an automatic job. A clip from `Save as new` or `Quick cut` gets none: its picture can have subtitles already.
9. An automatic job does not keep the app open. When the window closes, the exports finish (section 15.8, rule 9), and the automatic jobs that wait are gone. At its next start, fn8 adds a job for each clip that F8 saved while the switch was on and that has no transcript.

A subtitles job in the queue (`li.job` with `data-kind="subtitles"`):

| State | Mark | Name | Target (text) | End of the row |
|---|---|---|---|---|
| Runs | Play triangle | Text | `Subtitles` or `Auto subtitles` | A progress bar, the percent, Cancel (cross) |
| Waits | 3 squares, dashed frame | Text | The same | `Queued`, Cancel (cross) |
| Done | Check mark | A button: a click opens the clip in the editor | The same | The count of the lines (`7 lines`), or `No speech` |
| Failed | Inverse cross | Text | The same | `Subtitles failed` in bold, `Retry` |
| Cancelled | Minus | Gray text | The same | `Cancelled`, `Retry` |

1. A subtitles job makes no clip. Thus its row has no size badge, no `Copy`, no `Folder` and no tag `New`.
2. The accessible name has the target: `Flick, Subtitles, running, 62%` and `Ceiling shot, Auto subtitles, queued`.
3. The order of the queue: the job that runs, the exports and the subtitles jobs from the editor in their order, then the automatic jobs, then the finished jobs.
4. `Clear` removes the finished rows. The subtitles of the clips stay.
5. The `Queue` button counts each job that runs or waits, also a subtitles job. The list keeps its name `Exports` for a screen reader, and the empty queue still reads `No exports`.

### 18.13 Export: `Save`, the predicted size and `Quick cut`

1. The subtitles are an edit (section 6.8). A clip with subtitles that the edited version does not have is in the state `save`: the main button is inverse and reads `Save`, and `Copy` has the pencil (sections 16.4 and 16.5). `editor-subtitles-export.html` shows this.
2. `Save` and `Save as new` burn the subtitles into the picture. The export draws them last, after the crop, the scale and Smooth, at the size of the export picture. Thus the text is sharp in each target.
3. The predicted size does not change: the figure, the bar and the data line are the same with and with no subtitles. Reason: a `Fit` target sets the size, and the subtitles change no length and no picture size. The panel gets no new row.
4. The queue shows an export of a clip with subtitles as each other export. The row gets no mark.
5. `Quick cut` is disabled for a clip with subtitles, because it does not encode the video. Its `title` uses the word `subtitles`: `Subtitles need Save, because Quick cut does not encode the video.`
6. `Original` deletes the edited version. The subtitles stay in the edits (section 16.3, rule 6).
7. A clip that `Save as new` made has the subtitles in its picture and no lines. fn8 does not know that the picture has text.
8. No `.srt` file: fn8 writes the subtitles only into the picture.

### 18.14 Text, tooltips and names for a screen reader

Each tooltip is 1 sentence of 20 words or fewer. The numbers are computed.

| Place | Text | Tooltip of the help glyph |
|---|---|---|
| Tabs | `Export`, `Subtitles` | |
| Main button, no subtitles | `Start` | `Start makes subtitles from the Mic and Discord tracks on this PC, and no sound leaves it.` |
| Main button, old clip | `Start` | `Start makes subtitles from the mixed sound of this clip on this PC, and no sound leaves it.` |
| No model | `MODEL`, `GB`, `Not downloaded` | `The speech model is a file of 0.6 GB that fn8 downloads once and then uses with no network.` |
| Main button, no model | `Download` | `Download gets the speech model, and then fn8 makes the subtitles of this clip.` |
| Download and job | `DOWNLOADING`, `TRANSCRIBING`, `SUBTITLES`, `Queued`, `Cancel` | |
| Style | `STYLE`, `Line`, `Word pop` | `Line shows 1 or 2 rows of text, and Word pop shows 1 to 3 large words.` |
| Style | `SIZE`, `S`, `M`, `L`, `FONT`, `COLOR`, `HIGHLIGHT` | |
| Style | `POSITION` | `Drag the subtitles on the picture, or use the arrow keys for steps of 1%.` |
| List | `LINES` | `Each line shows while its words sound, and a click on a line moves the playhead to it.` |
| List, old clip | `LINES`, `MIX` | `These lines come from the mixed sound, so game sound can give wrong words.` |
| Actions of a line | `LINE`, `Split`, `Join`, `Remove` | |
| `More` menu | `Reset style`, `Remove subtitles` | |
| Lane | `SUBTITLES`, `MIX` | |
| Queue | `Subtitles`, `Auto subtitles`, `No speech`, `Subtitles failed` | |
| Snackbars | `Subtitles ready`, `Edit`, `Model removed`, `Undo` | |

Info bars (additions to section 10.5):

| Mark | Title | Tooltip | Buttons | Where |
|---|---|---|---|---|
| Error | `Download failed` | `fn8 cannot get the speech model, so check the network and try again.` | `Retry` | Tab `Subtitles`, Settings > Subtitles |
| Error | `Download failed` | `The file did not pass its check, so fn8 deleted it.` | `Retry` | The same |
| Error | `Download failed` | `The disk has less than 0.6 GB free, so make room and try again.` | `Retry` | The same |
| Error | `Subtitles failed` | `The speech model stopped with an error, and the clip did not change.` | `Retry` | Tab `Subtitles`. The same sentence is the `title` of the error in the queue. |
| Info | `No speech` | `fn8 found no speech in the Mic and Discord tracks of this clip.` (old clip: `in the mixed sound of this clip`) | | Tab `Subtitles` |
| Info | `No subtitles` | None | | Tab `Subtitles` |
| Info | `No voice track` | `This clip has no Mic track and no Discord track, so fn8 has no voice for subtitles.` | | Tab `Subtitles` |
| Warning | `Game running` | `A subtitles job uses the processor and can lower the FPS of the game.` | | Tab `Subtitles`, while a job from the editor runs and a game records |

Settings > Subtitles (additions to section 10.6):

| Row | Other text | Tooltip |
|---|---|---|
| `Auto subtitles` | `Off`, `On` | With the model: `After each save, fn8 makes the subtitles when no game records and no export runs.` With no model: `Download the model first, because automatic subtitles need it.` |
| `Model` | `Download`, `Cancel`, `Remove` | With no model: `The speech model is a file of 0.6 GB, and fn8 downloads it only after a click.` With the model: `The speech model runs on this PC, and Remove gives the disk space back.` |

Snackbars (additions to section 10.4):

| Event | Symbol | Text | Then |
|---|---|---|---|
| A subtitles job from the editor is done, and the editor does not show that clip | Check | `Subtitles ready` | The title of the clip and the button `Edit` |
| `Remove` of the model | | `Model removed` | The button `Undo` with the hint `Ctrl+Z`, for 8 s |

The `title` of a control with no help glyph:

| Control | `title` |
|---|---|
| Tabs | `Export (U)`, `Subtitles (U)` |
| `Split` | `Split this line at the caret (Shift+Enter)` |
| `Join` | `Join with the next line (J)` |
| `Remove` | `Remove this line (X)` |
| Bar of a line | `0:09.0 to 0:10.8 · he is low, he is one shot`, and for a muted track `Its track is muted.` at the end |
| Row of the list | `0:09.0 to 0:10.8` |
| Tag `MIX` | `From the mixed sound` |
| Swatch | `Yellow · #FFE600` |
| Labels `COLOR`, `HIGHLIGHT` | `The color of the text`, `The color of the current word in Word pop` |
| Block on the picture | `Drag to move` |

Names for a screen reader:

| Element | Name |
|---|---|
| Tabs (`role="tablist"`) | `Panel`. Each tab has its word and `aria-selected`. The panel has the name of the selected tab. |
| Help glyphs | `Help: Style`, `Help: Position`, `Help: Lines`, `Help: Model`, `Help: Start`, `Help: Download`, `Help: Auto subtitles`, and `Help: ` with the title of an info bar |
| Style (`role="group"`) | `Style`. Its groups: `Style`, `Size`, `Color`, `Highlight`. Its select: `Font`. |
| Swatch (`role="radio"`) | The name of its color: `White`, `Yellow`, `Green`, `Cyan`, `Pink`, `Red` |
| Hex fields | `Color as a hex value`, `Highlight as a hex value` |
| Mark of a font that is not on the PC | `Missing` |
| List (`role="listbox"`) | `Lines`. A row is an option with `aria-selected`. |
| Words of a line while the user types (`role="textbox"`) | `Words of line 4` |
| `More` of the list | `More` |
| Actions of the line (`role="toolbar"`) | `Line` |
| Lane (`role="group"`) | `Subtitles` |
| Bar of a line | `Line 4: he is low, he is one shot` |
| Ends of the selected bar (`role="slider"`) | `Line start`, `Line end`, with the time as the value text |
| Block on the picture (`role="group"`) | `Subtitles on the picture` |
| Progress bars | `Download progress`, `Subtitles progress` |
| Job of the queue | The clip, `Subtitles` or `Auto subtitles`, the state, the percent |

### 18.15 Keys

The Keys list of the editor gets 5 rows, after the row of T (`editor-subtitles-keys.html`):

| Key | Text | What it does |
|---|---|---|
| U | `Subtitles` | Changes the tab of the right panel. On a clip with no subtitles it also does `Start` (section 18.4, rule 3). |
| Up/Down | `Line` | Selects the line before or after |
| Enter | `Edit line` | Starts the typing in the selected line, and ends it |
| Shift+Enter | `Split line` | Splits the line at the caret, or at the playhead |
| J | `Join lines` | Joins the selected line with the next line |

More keys, not in the list:

| Key | Where | What it does |
|---|---|---|
| X | A selected line | Removes the line (the row `X` `Remove` of the list) |
| Backspace, Delete | While the user types, at the start or at the end of the words | Joins with the line before, or with the line after |
| Left/Right, Shift+Left/Right | The focus is on an end of the selected bar | Moves that end by 0.1 s, or by 1.0 s |
| Arrow keys, Shift+arrow keys | The focus is on the block on the picture | Moves the position by 1%, or by 10% |
| Esc | | Ends the typing, then clears the selection, then goes back |

1. No conflict: U, J, Up and Down were free in the editor. Enter with no selected line still does nothing. Shift+Enter is different from Ctrl+Enter (`Save`). With section 22, the keys 1 to 7 move the selected line to a speaker while the tab `Subtitles` shows, and the keys 1 to 4 select a target only while the tab `Export` shows (section 22.14).
2. The keys S, I and O keep 1 meaning: the split and the handles of the clip. A line uses Shift+Enter and the ends of its bar.
3. While a field or a line has the caret, U, J and X type a letter.
4. The Tab order of the tab `Subtitles`: the 2 tabs, `STYLE` (help glyph, segments), `SIZE`, `FONT`, `COLOR` (swatches, field), `HIGHLIGHT`, the help glyph of `POSITION`, the help glyph of `LINES`, `More`, the list (1 Tab stop, then Up and Down), `Remove`, `Split`, `Join`. A control that is off is no Tab stop.

### 18.16 States with no color (additions to section 9)

| State | Signal |
|---|---|
| The tab that shows | Bold, 2 px line below |
| The selected line | Bar: a frame in the text color and thick ends. Row: a 2 px bar at the left, a lighter fill, bold. |
| The user types in a line | A dashed frame and a caret |
| A line of a muted track | Bar: dashed, no fill. Row: gray, with a line through the words. |
| The color now | A 2 px frame in the text color around its swatch |
| `HIGHLIGHT` does not apply | 35% opacity, disabled |
| The font is not on this PC | A mid gray warning mark before the select |
| The lines come from the mixed sound | The tag `MIX` in a frame |
| No model, download, job | The label of the block (`MODEL`, `DOWNLOADING`, `TRANSCRIBING`), a mark or a progress bar |
| An automatic job | The target text `Auto subtitles` |

The exception to rule 1 of section 1: the colors of the subtitles are content of the video, as a game picture is. A hue shows in 2 places only: on the picture, and in the fill of a color swatch. On the picture, the current word of `Word pop` differs by its color only: that is the style that the owner chose.

### 18.17 Styles, symbol and checks

1. The styles are at the end of `design/v2/components.css` (section "Subtitles"), with the rules of that file: tokens only, no radius, no color literal. The UI package copies them to `ui/src/styles/components.css`.
2. The new classes: `.panel-tabs`, `.panel-tab`, `.timeline--subs`, `.tl-row--subs`, `.sub-bar`, `.sub-end`, `.video-subs`, `.sub-style`, `.sub-name`, `.sub-control`, `.sub-colors`, `.sub-swatch`, `.sub-hex`, `.sub-head`, `.sub-count`, `.sub-head-end`, `.sub-list`, `.sub-row`, `.sub-time`, `.sub-text`, `.sub-edit`, `.caret`, `.sub-tools`, `.sub-range`, `.sub-remove`, `.sub-job`, `.model-progress`, `.menu--list`. A bar of the lane also has the class `.text-bar`.
3. No token and no symbol is new. `tokens.css` did not change.
4. The UI sets the colors of a clip as 2 custom properties on `.video-subs`: `--sub-color` and `--sub-highlight`. It sets `left`, `top`, `font-size` and `font-family` as inline styles. The fill of a swatch is the inline `background` of its `i` element. Thus `components.css` has no color literal for them.
5. `data-state` on `.sub-job`, `data-model` on the row `Model`, `data-style` and `data-size` on `.video-subs`, and `data-kind="subtitles"` on `.job` are the only places for these states.
6. `build.py`: `timeline()` has the parameters `subs` and `subs_tag`, `editor()` has `panel_label` and `top`, `settings()` has `sections`, and `save_advanced_panel()` gives the panel of `editor-save-advanced.html` to 2 pages. The output of each older page is the same as before.

Checks (additions to section 12):

| Check | Fails when |
|---|---|
| css | The rules of this section in `components.css` have a radius other than 0, a radius token or a color literal |
| mockups: color | The one exemption: the `background-color` of `.sub-colors > .sub-swatch > i` can have a hue, and the pixels of that box are not in the pixel check. Each other color of a swatch (frame, outline, text) still fails with a hue. A swatch outside a palette is not exempt. |
| mockups: overflow | Also for `.panel-tabs`, `.sub-style`, `.sub-control`, `.sub-head`, `.sub-row` and `.sub-tools`. The panel was in the check before. |
| mockups: subtitles | A palette has no name, has 2 checked swatches, or is off with a swatch that is not disabled. A swatch is not a radio button with a name and a state, is larger than 24 x 24 px, or is outside a palette. The subtitle lane has no name, its count is not the count of its bars, a bar has no name, 2 bars overlap in time, 2 bars are selected, or the ends do not belong to exactly 1 selected bar. The tabs have no selected tab or 2 of them, or the panel does not have the name of the selected tab. The list and the lane have a different count of lines or a different selected line. The style of the panel is not `Line` or `Word pop`, `Highlight` is on for `Line` (or off for `Word pop`), or the picture shows a different style or size. Subtitles are outside a picture, have no style, are not inside the picture (with a crop: the crop frame), `Word pop` does not show 1 to 3 words with exactly 1 current word, or `Line` shows more than 2 rows. A state of the model or of the job has no state, has a progress bar while it does not move (or none while it moves), or the bar, its value and the figure differ by more than 2%. The row `Model` does not have the 1 button of its state, has a progress bar in a wrong state, or `Auto subtitles` is on or not disabled while the model is not ready. A subtitles job has a target other than `Subtitles` or `Auto subtitles`, a name with no target, a size badge or a tag. |

The self-test has 149 cases (section 17.12 says 119). The 30 new cases: a color literal in the rules of this section, 1 good page (an editor with subtitles, a job state, the 2 rows of the settings and a subtitles job: it must pass with a yellow swatch), and 28 bad inputs: a swatch of 40 px, a swatch with a hue outside a palette, a swatch with a yellow frame, a swatch with no name, 2 checked swatches, a palette that is off with a swatch that takes a click, 2 lines that overlap, a wrong count in the head of the lane, a selected line with no ends, a lane with no name, `Word pop` with 4 words, `Word pop` with no current word, `Line` with more than 2 rows, subtitles below the picture, subtitles with no style, a Subtitles panel while the tab `Export` is selected, a different selected line in the list and in the lane, a list with 1 line for a lane with 2, a picture in the style `Line` while the panel says `Word pop`, `Highlight` on for `Line`, a bar that shows 20% for 62%, a figure that says 50% for 62%, a job that waits with a progress bar, `Auto subtitles` on with no model, `Remove` with no model, a subtitles job with a size badge, a subtitles job whose name does not say its target, and a job of an unknown kind. `ui/scripts/design-check.ts` needs the same rules when a package builds the screens.

`check.py` reports 110 pages, 220 renders, and 52 token pairs for each theme. `tokens.css` did not change.

### 18.18 Decisions that the integrator must know

The names in this section were a proposal before the engine existed. WP-SB2 built the engine with the names of section 18.3, and each need below is in it except need 9 (the owner removed the language).

What the screens need from the engine. The design works without each of them, with the limit that the row gives.

| # | Need | Without it |
|---|---|---|
| 1 | A start and an end for each word (WP-SB1 measures if each model gives them) | `Word pop` has no current word. Split at the caret puts the border at a part of the line by the number of characters. |
| 2 | The track of each line (`mic`, `discord`, `mix`) | A line of a muted track still shows |
| 3 | Lines that do not overlap, from the 2 voice tracks together | The picture needs a rule for 2 lines at the same time. This design has none. Section 22.8 has that rule, and section 22.18 changes this need: only the lines of one speaker do not overlap. |
| 4 | The transcript stays with the clip, outside the edits | `Start` after `Remove subtitles` or `Reset edits` runs the model again |
| 5 | A subtitles job is a job of the export queue, with the percent, Cancel and `Retry` | The tab `Subtitles` needs its own job list, and `Wait for game` does not apply |
| 6 | The state of the model as 1 value for the app (none, downloading with the bytes, failed with a reason, ready with the size), and the download in the app process | The tab and the settings can show different states |
| 7 | The export draws text in 2 colors of the user, in each font family of Windows, in 1 or 2 rows. `crates/fn8-export/src/text.rs` draws white text with a gray chroma and 1 row of Cascadia Mono now. | White subtitles in Cascadia Mono only |
| 8 | The list of the font families of Windows (DirectWrite), with the bold face of each | The select shows `Cascadia Mono` only |
| 9 | (removed) The language that the model found | Parakeet reports no language, and the owner removed the select |
| 10 | `subtitles.auto` and `ui.subtitle_style` in the config (`crates/fn8-types`) | No automatic jobs, and each clip starts with the default style |
| 11 | A download that continues from a `.part` file after a network error | `Retry` starts at 0 MB |

More decisions:

1. The entry is a tab, not a button of the tools row (section 18.4). The tools row of each older mockup did not change.
2. An automatic job writes into the stored edits of a clip. The package that builds it must prove that this write keeps each other edit: load a clip with stored cuts, a speed, a crop, a text item and track volumes, let the automatic job write, load the clip again, and compare each value. This check does not exist yet.
3. With `Auto subtitles` on, each new clip has an edit that is not saved. `Copy` on a card still copies the original at once, with no subtitles (section 16.5, rule 8). Question 2 asks the owner.
4. The download of the model does not wait for a game: it starts only after a click. Nobody measured if a download of 0.6 GB lowers the FPS or adds lag in a game. If it does, the download can use the rule of the update (no work while a game runs).
5. The numbers `0.6 GB`, `602 MB`, the percent values and the times of the mockups are invented. The screens compute the real sizes from the model state of WP-SB2 (a download of 487.9 MB, 671.2 MB on the disk) and show them.
6. Parakeet finds the language by itself, so no screen has a language (the owner, WP-U9 brief).
7. The sizes (4% to 14%), the default positions, the 90% width, the 6 colors, and the rules that make lines (0.6 s, 12 words, 0.3 s) are choices of this design. Nobody saw them on a real clip.
8. The mockups draw the fonts with the fonts of the PC that made the screenshots (Impact, Segoe UI). The screenshots are not a check of the export.
9. Nobody used this design with a real model, a real voice, a real pointer or a real keyboard. The mockups are static. The owner must accept the look.

### 18.19 Questions for the owner

The owner answered all 5 in a form (2026-12-06), each as in the mockups. 1: yes. 2: lines only (the owner chose "A: words wait, I press Save when I want them"). 3: the tab with U. 4: Enter ends the typing. 5: the lines of a muted track go away.

| # | Question | In the mockups | The other answer |
|---|---|---|---|
| 1 | Are the 16 words of section 18.1 good? | `Subtitles`, `Start`, `Line`, `Word pop`, `Highlight`, `Transcribing`, `Auto subtitles`, and the others | A different word for one of them |
| 2 | `Auto subtitles`: is it enough that the lines are ready when you open the editor, and that `Save` or Ctrl+C burns them in? | Yes. The clip file, the card and the clipboard do not change. | `auto save`: fn8 also does `Save` for each new clip when it is idle. The card and `Copy` then give the clip with subtitles, `Original` goes back, and each clip costs 1 encode. |
| 3 | Is the entry right as the tab `Subtitles` of the right panel, with the key U? | Yes | `tools button`: a button in the tools row. The row then needs 53 px, for example from shorter key hints. |
| 4 | Is Enter right to end the typing, with Shift+Enter for the split? | Yes | `enter splits`: Enter splits the line at the caret, and only Esc ends the typing |
| 5 | Does a line go away when you mute its track? | Yes | `always show`: the lines show for each voice, also for a muted track |

### 18.20 Not in this version

| Left out | Reason |
|---|---|
| Speaker labels, a color for each speaker | The owner (2026-12-06): no speaker labels. The owner changed this on 2026-12-07: section 22 adds the speakers and a color for each. A name before a line stays out. |
| A `.srt` file, soft subtitles | The owner: no `.srt` file. Discord shows no soft subtitles. |
| Subtitles from the `Game` track | The owner: no game voice lines |
| A style, a color or a position for one line | 1 style for the clip keeps the panel small. `Text` (T) makes one caption with its own place. |
| A box behind the text, a shadow, an edge color, an animation, an uppercase switch, emoji | The 6 controls of the owner are in. Each of these is 1 more row. |
| An action to add a line by hand | The edit list of the owner has none. `Text` (T) does it. |
| A zoom of the timeline, words in the bars | The timeline always shows the whole clip (section 6.3). The list has the words. |
| 2 lines at the same time | The picture shows 1 line (section 18.3, rule 1). Section 22.8 adds 2 lines at the same time. |
| A time for each word that the user sets | The times of a line are enough for both styles. fn8 keeps the word times of the model. |
| A translation | The request is a transcription |
| A search in the library for words that people said | It needs the transcript of each clip. It is possible later with `Auto subtitles`. |
| A mark on the card for a clip with subtitles that are not saved | The card shows what `Copy` gives (section 16.17) |
| The model on the graphics card | A new GPU path needs the yes of the owner first (`docs/workplan/COMMON.md`, rule 2.10) |
| A pause of the download while a game records | The download starts only after a click (section 18.18, decision 4) |
| A second model, or a choice of models in the settings | WP-SB1: the owner picks 1 model |
| A `Language` select, `Auto · EN` | The owner: "Remove the Language select (editor and Settings)". Parakeet finds the language by itself and cannot take or report one. |

### 18.21 The build (WP-U9)

1. The engine is WP-SB2 as merged, with the language removed: `start_subtitles(request: { clip_path })` (no `language`, and no `replace`: it served only a change of the language), no `subtitle_languages`, no `subtitles.language`, no `language` in `Subtitles` and `Transcript`. An old `config.toml` with `subtitles.language` loads, and the first write removes the key and keeps each other value. Old stored edits and transcripts with a `language` key load.
2. The tab `Subtitles` reads the state from `subtitle_model` (and the event `subtitle_model`), the last subtitles job of the clip in the queue (`QueuedExport.kind`), the stored transcript (`clip_transcript`) and the edits. A job of the editor shows `Subtitles ready` only when the editor does not show its clip. After `transcribed { written: true }` for the open clip, the editor reads the stored edits again before its next write.
3. The rules of the picture repeat the rules of the engine: a line of a muted track and a line in a removed part do not show, and the current word of `Word pop` is the last word that started. `bun test` checks them against the answers of the engine (`ui/src/lib/fixtures/subtitle_rules.json`, written by `crates/fn8-ui/tests/contract.rs`).
4. Delete with a selected line removes the line, as X does. It never deletes the clip while a line is selected.
5. A join of a `Mic` line and a `Discord` line keeps the track of the first line. With section 22, `Join` takes 2 lines of one speaker, so both lines have the same track.
6. Checks: `bun test` (the rules of the screens and the key table), `bun run design-check` (each state of the mockups of this section next to its mockup, dark and light, with the subtitles rule and its self-test cases), `bun run timeline-check` (the subtitle lane), and `python design/v2/check.py`.

## 19. Log export: the rows `Last F8` and `Logs` of Settings > App (WP-D14)

Status: approved by the owner, 2026-12-07 (form: look and the 6 words yes, the answers of section 19.15). WP-LG1 built the engine. WP-U10 built the screens on it (`ui/src/lib/logs.ts`, Settings > App).

The owner said: "another thing is a log export in case clipping doesn't work despite the buffering being on." The owner then chose in a form (2026-12-07):

1. Where: Settings > App, a row `Logs` with `Export`. The owner also asked "where is the log file location": the row shows the log folder, and a button opens it. No tray item. No button in an error message.
2. Content: the recorder, app and updater logs, the settings file, PC facts, the live state (buffer, game, last F8 press), and a short summary on top.
3. Privacy: fn8 replaces the Windows user name and the PC name with `<user>` and `<pc>` in the zip. Game and app names stay. A help tooltip says this. Visible text does not.
4. Output: the zip goes to the Downloads folder and onto the clipboard, so Ctrl+V in Discord attaches it.
5. fn8 logs each F8 press.

If this section and sections 1 to 18 disagree, this section is correct.

The design in 6 lines:

1. Settings > App gets the row `Logs`: the path of the log folder, `Open` and `Export`.
2. `Export` makes one zip in Downloads and puts it on the clipboard. A snackbar says `Copied`, with the file name, the size, the keys Ctrl+V and `Folder`.
3. While the export runs, the button reads `Exporting`. If the export fails, an info bar below the row gives the reason in 1 to 3 words and `Retry`.
4. The screen has no sentence. The help glyph of the row has the privacy rule.
5. A second row, `Last F8`, shows the last press of the save key and what fn8 did then. It answers "did fn8 see my key" with no zip.
6. No key, no symbol and no token is new. `components.css` gets 2 rules.

### 19.1 New words (the owner must say yes)

| # | Word | Where | Meaning |
|---|---|---|---|
| 1 | `Logs` | Row of Settings > App | The log files of fn8 and the folder that holds them |
| 2 | `Export` (a new place), `Exporting` | Button of the row `Logs` | fn8 makes one zip of the logs in Downloads and copies it. `Exporting` shows while fn8 makes the zip. |
| 3 | `Last F8` | Row of Settings > App. `F8` is the name of the save key. | The last press of the save key that fn8 saw, and what fn8 did then |
| 4 | `Buffer off` | A result in the row `Last F8` | fn8 saw the key, and the buffer was off |
| 5 | `Disk full`, `No access` | Titles of the info bar below the row `Logs` | The reason why fn8 did not make the zip |
| 6 | `kB` | The size of the zip in the snackbar | 1 kB = 1,000 bytes. Each other size in fn8 is in MB or GB. |

Words of sections 1 to 18 with a new place: `Open`, `Copied`, `Saved`, `Folder`, `Retry`, `Export failed`, `Saving`, `Save failed`, `No frames`, `Test`, `None`, `Not running`.

`Export` is also the word of the editor for a clip (section 6.6). The owner chose the word for this row in the form. The name `Export logs` for a screen reader and the `title` of the button give the difference.

### 19.2 Mockups

6 pages, each in dark and light (12 screenshots in `design/v2/screenshots/`). Each path, name, time and size is invented: `build.py` reads no log, no folder and no clock. The user is `Sam`. In each of the 5 pages of the settings, a game records (`Valorant · 30 s · 20 MB`, and the `Buffer` switch is on): that is the case of the owner.

| Mockup | Content |
|---|---|
| `settings-app-logs.html` | The section App as it is now, with the 2 new rows at rest. `Last F8` shows `Saved` and `21:28:41`. The tooltip of `Logs` is open: it has the privacy rule. |
| `settings-app-logs-running.html` | The export runs: the button reads `Exporting` |
| `settings-app-logs-done.html` | The export is done: the snackbar `Copied` with the zip, its size, Ctrl+V and `Folder` |
| `settings-app-logs-failed.html` | The export failed: the info bar `Disk full` with `Retry`, below the row `Logs` |
| `settings-app-logs-press.html` | The buffer is on, and fn8 saw no press: `Last F8` shows `None`, and its tooltip is open |
| `components-logs.html` | A sheet: the row `Logs` at rest, while the export runs, with a long path and with its tooltip. The 2 snackbars. The 3 info bars. The 8 states of the row `Last F8`, each with its tooltip. |

`settings-app.html` did not change: it shows the section App of version 2, with 3 rows.

### 19.3 Settings > App: the 7 rows

The order: `Startup`, `Theme`, `Config`, `Last F8`, `Logs`, `Version`, `Online check`.

1. `Logs` is below `Config`: both rows show a path and `Open`.
2. `Last F8` is above `Logs`: the user reads what fn8 did with the key, and then decides if an export is necessary.
3. The info bar of a failed export shows between `Logs` and `Version` (section 19.6). The info bar of an update stays below `Online check`.

### 19.4 The row `Logs`

From left to right:

| Part | Text | Name for a screen reader | `title` | Command (proposal) |
|---|---|---|---|---|
| Name | `Logs` | | | |
| Help glyph | `?` | `Help: Logs` | | |
| Path | The log folder, for example `C:\Users\Sam\AppData\Local\fn8\logs` (data) | The whole path | The whole path | `log_folder` gives it |
| Button | `Open` | `Open log folder` | `Open the log folder` | `open_log_folder`: Explorer shows the folder |
| Button | `Export` | `Export logs` | `Zip the logs to Downloads and copy the zip` | `export_logs` |

The tooltip of the help glyph: `fn8 replaces your user name and PC name in the zip, but game and app names stay.`

**The path.**

1. The path is the real log folder, with the real user name. It is on the screen of the user. Only the zip has `<user>` and `<pc>`.
2. A path of 48 characters or fewer shows whole. A longer path shows its first 15 characters, then `…`, then its last 32 characters: `E:\Shared PCs\L… room\Sam\AppData\Local\fn8\logs`.
3. The default folder is `C:\Users\<name>\AppData\Local\fn8\logs`: 26 characters and the name. Thus it shows whole for a user name of 22 characters or fewer.
4. The `title` of the path has the whole path at all times. When the row shows the short path, a screen reader gets the whole path as hidden text, and the short path is `aria-hidden`.
5. The path uses the style of the row `Config` (`.path`: 12 px, the secondary text color). The user can select it.
6. The row never cuts off the path. 48 characters are 338 px in Cascadia Mono, and the row of 640 px leaves 397 px for the path.
7. The path is not a link. `Open` opens the folder, as in the rows `Config` and `Folder`.

**The states.**

| State | `data-logs` on the row | The button `Export` | Then |
|---|---|---|---|
| At rest | `idle` | `Export` | |
| The export runs | `running` | `Exporting`, with `aria-busy="true"` and `aria-disabled="true"`. A frame in the text color and the fill of a selected item. | `Open` still works |
| Done | `idle` | `Export` | The snackbar of section 19.5 |
| Failed | `idle` | `Export` | The info bar of section 19.6 |

Rules:

1. One export runs at a time. A click on `Exporting` does nothing.
2. `Export` and `Exporting` have the same width (96 px), so the path does not move when the word changes.
3. The state `running` shows from the click to the reply of the command. It has no minimum time, no progress bar and no `Cancel`: the zip holds a small number of text files.
4. The button is not `disabled` while the export runs, because a disabled button loses the keyboard focus. The focus stays on the button from the click to the result.
5. The export does not wait for a game. The user needs it when a clip fails in a game. It uses no graphics card and no network.
6. The export works while the recorder does not run. The zip then has no live state, and the summary says that the recorder does not run.
7. If `log_folder` fails, the row shows no path and `Open` is disabled. `Export` still works.
8. If `open_log_folder` fails, the snackbar shows a cross and `Failed`, as for a copy that fails.

**Markup.**

```html
<div class="setting" data-logs="idle">
  <div class="setting-name"><span>Logs</span><!-- the help glyph of section 3.6 --></div>
  <div class="setting-control">
    <span class="path" title="C:\Users\Sam\AppData\Local\fn8\logs" data-content>C:\Users\Sam\AppData\Local\fn8\logs</span>
    <button class="btn" type="button" aria-label="Open log folder" title="Open the log folder">Open</button>
    <button class="btn log-export" type="button" aria-label="Export logs" title="Zip the logs to Downloads and copy the zip">Export</button>
  </div>
</div>
```

A short path: `<span class="path" title="…" data-content><span aria-hidden="true">E:\Shared PCs\L… room\Sam\AppData\Local\fn8\logs</span><span class="visually-hidden">the whole path</span></span>`.

### 19.5 Done: the snackbar

Additions to section 10.4.

| Event | Symbol | Text | Then |
|---|---|---|---|
| The zip is in Downloads and on the clipboard | Check | `Copied` | The file name and the size (data), the keys `Ctrl` + `V`, the button `Folder` |
| The zip is in Downloads, and the clipboard did not take it | Check | `Saved` | The file name and the size (data), the button `Folder` |

1. The data is one item: the file name, a middle dot, the size. Example: `fn8-logs-2026-12-07-213004.zip · 184 kB`.
2. The file name comes from the command: `fn8-logs-<YYYY-MM-DD-HHMMSS>.zip`, in local time.
3. The size: below 1 MB in whole kB (`184 kB`, and `1 kB` for less than 1 kB). From 1 MB in MB with 1 decimal (`2.4 MB`). 1 kB = 1,000 bytes.
4. `Folder`: Explorer shows the zip in the Downloads folder (`open_folder` with the path of the zip, a command that exists). Its `title` is `Show the zip in Downloads`. It is the word of the snackbars of section 16.9.
5. The snackbar follows the rules of each snackbar: 4 s, the pointer and the focus stop the time, it does not take the focus, and it has `role="status"`.
6. The clipboard has the zip as a file, as for a clip (`CF_HDROP`). It replaces what the clipboard had.
7. Each export makes a new zip with a new name. fn8 deletes no zip: the Downloads folder belongs to the user.
8. `Saved` with no keys is the state of section 16.9 for a file that is not on the clipboard. The user can drag the zip from the folder.

### 19.6 Failed: the info bar below the row

Additions to section 10.5. Each bar has the error mark, a title of 1 to 3 words, a help glyph and `Retry`.

| Reason | Title | Tooltip |
|---|---|---|
| The disk of the Downloads folder is full | `Disk full` | `The disk of the Downloads folder is full, so make room and try again.` |
| The Downloads folder is missing, or fn8 cannot write to it | `No access` | `fn8 cannot write to the Downloads folder, so check that the folder exists.` |
| Each other error | `Export failed` | The error text of the command, as for `Check failed` in the row `Version` |

1. The bar shows directly below the row `Logs`. It has `role="alert"`.
2. `Retry` starts the export again, as a click on `Export` does. The bar goes away when an export starts.
3. The bar also goes away when the user opens a different section or a different screen.
4. A failed export shows no snackbar.
5. After a failed export, the Downloads folder has no part of a zip, and the clipboard did not change (need 4 of section 19.13).
6. The focus stays on `Export`. `Retry` is the next button in the Tab order.

### 19.7 The row `Last F8`

The brief of WP-D14 made this item optional. Reason for it, in one line: the row answers the question of the owner on the screen (did fn8 see the key, and what did it do), and it is a row of its own because a row has no second line (section 7.1, rule 3).

The row has the name, a help glyph, and data at the right: a mark, the result, and the time of the press.

| The last press (`Status`, the field of WP-LG1) | `data-press` | Mark | Text | Time | Tooltip |
|---|---|---|---|---|---|
| No press since the recorder started | `none` | | `None` | | `fn8 saw no press since it started, and it cannot see the key if the game runs as administrator.` |
| A press, and the save runs | `saving` | Waiting (3 squares, dashed frame) | `Saving` | Yes | `fn8 saw the key and writes the clip now.` |
| A press, and fn8 saved a clip | `saved` | Check | `Saved` | Yes | `fn8 saw the key and saved a clip.` |
| A press while the buffer was off | `buffer-off` | Inverse cross | `Buffer off` | Yes | `fn8 saw the key, but the buffer was off, so there was nothing to save.` |
| A press, and the save failed | `save-failed` | Inverse cross | `Save failed` | Yes | `fn8 saw the key, but it could not write the clip, and the logs have the reason.` |
| A press, and the buffer had no frames | `no-frames` | Inverse cross | `No frames` | Yes | `fn8 saw the key, but the buffer had no frames, so set the game to borderless mode.` |
| A press during the key test of Settings > Save | `test` | `i` | `Test` | Yes | `fn8 saw the key during the key test, so it saved no clip.` |
| The recorder does not run (no pipe) | `not-running` | | `Not running` | | `The recorder is not running, so fn8 cannot see the key.` |

Rules:

1. The name is `Last` and the name of the save key (`hotkey.save_vk`), as in the info bar `F8 works`. With a different key: `Last F9`.
2. The row shows the `Status` of the recorder. The app keeps no state of its own. The recorder knows the presses since its start.
3. The row changes at once with each `status` event. A press while the user looks at the row shows as `Saving`, and then as its result. The row is not a live region: a screen reader does not read each press.
4. The time is the local time of the press with seconds, in the 24 hour form: `21:28:41`. A press of a different day has the day first, in the form of a day header: `Sun 6 Dec · 21:28:41`.
5. The time is data in the tertiary text color. The result is UI text.
6. A result that this table does not have shows the mark `i` and the result text of the recorder as data.
7. The 3 results with a cross differ by their words. The tooltip of each gives the next step.
8. The row has no button. `Test` of Settings > Save stays the key test.
9. The first lines of `summary.txt` in the zip say the same as this row.

### 19.8 What the zip holds (WP-LG1)

This table is for the reader of this document. The screen does not list the content.

| Entry | Content |
|---|---|
| `summary.txt` (the first entry) | Plain text: the version, the buffer state, the game, the last F8 press and its result, the last save, the last 5 warning or error lines, and known signs |
| `logs/` | Each `fn8*.log` of the log folder (the recorder and the app, 5 files each) and `fn8-update.log` |
| `config.toml` | The settings file |
| `system.txt` | The Windows version, the graphics card and its driver version, the monitors with size and refresh rate, the fn8 version |
| `status.json` | The live state at the export: the buffer state, the game, the length of the buffer, the last F8 press |

In each text file of the zip, `<user>` replaces the Windows user name and `<pc>` replaces the PC name. Names of games and programs stay.

### 19.9 Text, tooltips and names for a screen reader

| Place | Text |
|---|---|
| Row `Logs` | `Logs`, `Open`, `Export`, `Exporting` |
| Row `Last F8` | `Last F8`, `None`, `Saving`, `Saved`, `Buffer off`, `Save failed`, `No frames`, `Test`, `Not running` |
| Snackbars | `Copied`, `Saved`, `Folder` |
| Info bars | `Disk full`, `No access`, `Export failed`, `Retry` |

| Element | Name or attribute |
|---|---|
| Help glyphs | `Help: Logs`, `Help: Last F8`, and `Help: ` with the title of an info bar |
| Path | The whole path |
| `Open` | `Open log folder` |
| `Export`, `Exporting` | `Export logs`. While the export runs: `aria-busy="true"` and `aria-disabled="true"`. |
| Marks of `Last F8` | `OK`, `Failed`, `Waiting`, `Info` (the names of the marks of section 3.5) |
| Snackbar | `role="status"`: a screen reader reads the text, the file name, the size and the keys |
| Info bar | `role="alert"` |

| Button | `title` |
|---|---|
| `Open` | `Open the log folder` |
| `Export` | `Zip the logs to Downloads and copy the zip` |
| `Folder` of the snackbar | `Show the zip in Downloads` |

Each tooltip is 1 sentence of 20 words or fewer. Each label has 1 or 2 words. Each visible text that is not data has 2 words or fewer.

Formats (additions to section 3.7):

| Value | Rule | Example |
|---|---|---|
| Log folder | 48 characters or fewer: whole. Longer: the first 15 characters, `…`, the last 32 characters. | `E:\Shared PCs\L… room\Sam\AppData\Local\fn8\logs` |
| Time of a press | Hours, minutes and seconds, local time, 24 hours. A different day: the day and a middle dot first. | `21:28:41`, `Sun 6 Dec · 21:28:41` |
| Zip in the snackbar | File name, middle dot, size | `fn8-logs-2026-12-07-213004.zip · 184 kB` |
| Size of the zip | Below 1 MB: whole kB. From 1 MB: MB with 1 decimal. | `184 kB`, `2.4 MB` |

### 19.10 Keys

1. No key is new. An export is a rare action, and the Keys list of the settings does not change.
2. The Tab order of the section App: `Startup`, `Theme`, `Open` of `Config`, the help glyph of `Last F8`, then the help glyph of `Logs`, `Open`, `Export`, then the help glyph and `Retry` of the info bar, then `Version`. Each row has its help glyph before its control (section 3.6).
3. Space and Enter press `Export`, as for each button.

### 19.11 States with no color (additions to section 9)

| State | Signal |
|---|---|
| The export runs | The word `Exporting`, a frame in the text color, the lighter fill |
| The export is done | The check symbol and `Copied` in the snackbar |
| The export failed | The info bar with the inverse triangle and a frame in the text color |
| fn8 saved a clip after the last press | Check mark and `Saved` |
| The last press saved no clip | Inverse cross and the reason in 2 words |
| The save of the last press runs | The mark with 3 squares and a dashed frame, and `Saving` |
| fn8 saw no press | No mark, and `None` |

### 19.12 Styles and checks

1. The styles are at the end of `design/v2/components.css` (section "Log export"): 2 rules, tokens only, no radius, no color literal. WP-U10 copies them to `ui/src/styles/components.css`.
2. One class is new: `.log-export`. It gives the button a minimum width of 96 px, and the look of a selected item while `aria-busy` is `true`.
3. No token and no symbol is new. `tokens.css` did not change.
4. `data-logs` on the row `Logs` and `data-press` on the row `Last F8` are the only places for these states.
5. `build.py`: the new functions are at the end, before `PAGES`. `short_path()` has the rule of the path. The output of each older page is the same as before.

Checks (additions to section 12):

| Check | Fails when |
|---|---|
| css | The rules of this section in `components.css` have a radius other than 0, a radius token or a color literal |
| mockups: logs | The row `Logs` has no state (`data-logs`: `idle` or `running`), or does not show exactly 1 path. The path shows more than 48 characters, is not the output of the rule of section 19.4 for its `title`, has no `title`, or is cut off by the row. A short path has no whole path for a screen reader. The row does not have the 2 buttons `Open` and `Export`, or one of them does not have its name (`Open log folder`, `Export logs`). The button reads `Exporting` or is busy while no export runs, or reads `Export` while an export runs. A busy button is `disabled`, has no `aria-disabled`, or looks the same as `Open`. The tooltip of the row does not say `user name` and `PC name`. The row of the last press has no state (`data-press`), a name that does not start with `Last`, a word or a mark that is not that of its state, a time while no press exists, no time for a press, or a time that is not in the form `21:28:41`. |

The other checks apply with no change: a title of an info bar has 3 words or fewer, a button has 2 words or fewer, each tooltip is 1 sentence of 20 words or fewer, and the row, the info bar and the snackbar do not cut off their content.

The self-test has 171 cases (section 18.17 says 149). The 22 new cases: a color literal in the rules of this section, 2 good pages (the 2 rows at rest, and the row `Logs` while the export runs with a short path and no press: both must pass), and 19 bad inputs: a path of 52 characters, a long path that is cut at its end, a short path with no whole path for a screen reader, a path with no title, a path that the row cuts off, a row with no `Open`, an `Open` with no name, an export that runs with a button that reads `Export`, a busy button while no export runs, a busy button that is disabled, a busy button with the look of a button at rest, a tooltip that does not name the PC name, a row `Logs` with an unknown state, a saved press with the mark of a failure, a press with no time, a time with no seconds, no press with a time, a press with the word of a different result, and a row of the last press with an unknown state. `ui/scripts/design-check.ts` needs the same rule when WP-U10 builds the screens.

`check.py` reports 116 pages, 232 renders, and 52 token pairs for each theme.

### 19.13 Decisions that the integrator must know

The command names and the field name in this section are the names of WP-LG1: `log_folder`, `open_log_folder`, `export_logs` (error tag `kind`: `disk_full`, `no_access`, `other` with `message`), `open_folder` and `Status.last_press`.

| Control | Command (proposal) | Returns |
|---|---|---|
| The path of the row `Logs` | `log_folder` | The log folder, with the real user name |
| `Open` | `open_log_folder` | Nothing. Explorer shows the folder. |
| `Export`, `Retry` | `export_logs` | `path`, `bytes`, `copied` |
| `Folder` of the snackbar | `open_folder` (it exists), with the path of the zip | Nothing. Explorer shows the zip. |
| The row `Last F8` | No command: the field of the last press in `Status` (the command `get_status` and the event `status`) | The time and the result of the press |

What the screens need from the engine. The design works without each of them, with the limit that the row gives.

| # | Need | Without it |
|---|---|---|
| 1 | `log_folder` gives the folder that fn8 uses (also with the override of the log folder), with the real user name | The row shows no path, and `Open` is disabled |
| 2 | The result of `export_logs` says if the clipboard has the zip (`copied`) | A clipboard error reads as `Export failed`. The zip is in Downloads then, and `Retry` makes a second zip. |
| 3 | The error of `export_logs` names its kind: disk full, no access to the Downloads folder, other | One title, `Export failed`, with the error text as the tooltip |
| 4 | A failed export leaves no part of a zip in Downloads and does not change the clipboard | The user can send a broken zip, or paste an old file |
| 5 | `Status` has the last press: its time, and its result as one of in progress, saved, buffer off, save failed, no frames, test | No row `Last F8`. The zip still has the press. |
| 6 | The recorder sends the event `status` after each press and after each result, also while the buffer is off | The row is late, or it stays `None` while the buffer is off |
| 7 | `export_logs` works while the recorder does not run | `Export` fails in the case in which the user needs it most |
| 8 | An export of a full log folder takes 2 s or less | The button needs a progress bar and `Cancel`. This design has none. |

More decisions:

1. The brief of WP-D14 named the button of the snackbar `Show`. This design uses `Folder`: the snackbars of section 16.9 and the queue use that word for the same action, and one word for one action is the rule. Question 3 asks the owner.
2. `Export` has 2 meanings now: a clip in the editor, the logs in Settings > App. The owner chose the word for this row. No screen shows both.
3. The row `Logs` shows the real user name on the screen. A screenshot of the settings thus shows it, as a screenshot of the row `Config` does now.
4. The row `Last F8` shows `None` when the recorder is of an older version, because that recorder sends no press. An update starts the recorder again, so this state lasts only until then.
5. The tooltip of `None` names 1 cause (a game that runs as administrator). Other causes are possible: a different program takes the key, or the recorder started after the press.
6. The export does not wait for a game. Nobody measured its time or its cost in a game. Need 8 gives the limit of this design.
7. A second click on `Export` makes a second zip. fn8 deletes no zip and no log from this row.
8. The numbers, the times and the paths of the mockups are invented.
9. Nobody used this design with a real export, a real clipboard or Discord. The mockups are static. The owner must accept the look.

### 19.14 The shortest paths

| Task | Steps |
|---|---|
| Find the log folder | `Settings`, `App`: the row `Logs` shows the path. 0 more clicks. |
| Open the log folder | `Settings`, `App`, `Open` |
| Send the logs in Discord | `Settings`, `App`, `Export`, then Ctrl+V in Discord |
| Know if fn8 saw the key | `Settings`, `App`: the row `Last F8`. 0 more clicks. |

### 19.15 Questions for the owner

The owner answered all 3 in a form (2026-12-07), each as in the mockups. 1: yes. 2: keep the row `Last F8`. 3: `Folder`.

| # | Question | In the mockups | The other answer |
|---|---|---|---|
| 1 | Are the 6 words of section 19.1 good? | `Logs`, `Export` and `Exporting`, `Last F8`, `Buffer off`, `Disk full` and `No access`, `kB` | A different word for one of them |
| 2 | Do you want the row `Last F8`? | Yes, above `Logs` | `no row`: Settings > App gets only the row `Logs`. The zip still has the last press. |
| 3 | Is `Folder` right for the button that shows the zip in Downloads? | `Folder`, the word of the other snackbars | `show`: the button reads `Show` |

### 19.16 Not in this version

| Left out | Reason |
|---|---|
| A tray item, a button in an error message | The owner chose the row in Settings > App |
| A list of the content of the zip on the screen, or a preview | Few words on the screen. `summary.txt` is the first entry of the zip. |
| A choice of what goes into the zip | The owner chose the content. Each choice is 1 more control. |
| An upload, or a button that sends the zip | fn8 uses the network only for the update |
| A progress bar and `Cancel` for the export | The export is short (need 8 of section 19.13) |
| A key for `Export` | A rare action |
| A list of the last presses on the screen | The log has each press. The row shows the last one. |
| A button that deletes the logs or the old zips | fn8 keeps 5 log files for each program. The Downloads folder belongs to the user. |
| The result of the last export in the row | The snackbar shows it. The zip is in Downloads. |
| The user name hidden on the screen | The owner asked where the log folder is. The row shows the real path. |
| A setting for the log level | Nobody asked for it |

## 20. Highlights: clips that fn8 saves by itself (WP-D15, WP-AC2)

Status: approved by the owner, 2026-12-07, with the answers of section 20.16. Not built. WP-AC1 measures the detector at the same time. This section gives the screens, not the detector.

The owner asked: "new feature: auto-clipping, how do existing  software implement it and how can we make it better?" The research is in `docs/research/auto-clipping.md`. The owner then chose in a form (2026-12-07):

1. Highlights: each kill, a multi-kill (2 or more kills in one fight), an ace, a clutch, and the death of the player. No clip for a round win or a match win.
2. Games: Valorant first, Overwatch 2 after it.
3. Automatic clips go into their own list with a size cap. The oldest automatic clips expire. One key keeps a clip.
4. An automatic clip always has the clip length from Settings (30 s now).

The owner saw the screens of WP-D15 and answered a second form (2026-12-07). Section 20.16 has the 5 answers. They gave the word `Highlights` (the first screens had a different word), the rule of section 20.3 that replaces a clip, the cap of 10 GB, and the Recycle Bin for a clip over the cap. WP-AC2 changed the design to these answers.

If this section and sections 1 to 19 disagree, this section is correct.

The design in 10 lines:

1. The feature has one word: `Highlights`. A highlight is a kill, a multi-kill, an ace, a clutch or a death. The word `Auto` stays the word of the buffer (section 17).
2. Settings gets the section `Highlights`. `Save highlights` is off by default. Off: the section has 2 rows, the library and the tray are as before, and fn8 does no detector work.
3. The library gets 2 tabs at the top of the sidebar: `Clips` and `Highlights`. The key H changes the list.
4. A card shows its highlight as a label on the picture: `KILL`, `3 KILLS`, `ACE`, `CLUTCH`, `DEATH`.
5. One clip for one fight: a new clip that shows each highlight of an older clip replaces that clip. 2 kills with 9 s between them give 1 clip `2 KILLS`.
6. `Keep` (key K) moves a clip from `Highlights` to `Clips`. The cap takes only clips of the list `Highlights`. It never takes a clip that the user kept.
7. The sidebar shows the cap as a meter. The cap is 10 GB at the start. A clip over the cap goes to the Recycle Bin. The clips that go next have a dashed frame and the cell `EXPIRES NEXT`.
8. The editor shows each highlight of the clip as a diamond in a lane below the ruler.
9. fn8 shows for each game if the detection works: in the list of the games, in the top bar (the tag `HIGHLIGHTS` or `NO DETECTION`), in an info bar and in the tray menu. F8 always works.
10. During a match fn8 shows nothing and plays no sound for a highlight: no overlay, no pop-up, no counter, no tray icon change.

### 20.1 New words (approved, with the word of the owner)

Each word has one example with invented numbers.

| # | Word | Where | Meaning | Example |
|---|---|---|---|---|
| 1 | `Highlights` | Section of the settings. Second tab of the library. Lane of the editor. | The feature, and the list of the clips that fn8 saved by itself. One event is a highlight. | You play Valorant and press no key. After the match, the list `Highlights` has 8 clips. |
| 2 | `Save highlights` | First row of Settings > Highlights, a switch | fn8 saves a clip by itself when a highlight happens | Off: only F8 saves a clip. On: fn8 also saves a clip when you kill 3 enemies. |
| 3 | `Reads`, `Own recording only` | Second row of Settings > Highlights | What fn8 looks at to find a highlight | fn8 looks at the video that it records for the kill banner. It does not open the game. |
| 4 | `Kill` | Row of Settings > Highlights, a switch. Label of a clip. | On: each kill of yours is in a clip. A clip that shows 1 kill has the label `KILL`. | You kill 1 enemy at 21:36:10, and your next kill is at 21:36:50. The clip has the label `KILL`. |
| 5 | `Multi-kill`, and the labels `2 kills`, `3 kills` and so on | Row of Settings > Highlights, a switch. Label of a clip. | 2 or more kills of yours in the 30 s of 1 clip. The label counts them. | You kill at 0:17 and at 0:26. fn8 keeps 1 clip, label `2 KILLS`. It ends at 0:30. |
| 6 | `Ace` | Row, a switch. Label. | You kill each of the 5 enemies in one round | Your 5th kill of the round: the clip has the label `ACE`. |
| 7 | `Clutch` | Row, a switch. Label. | You win a round as the last player of your team who is alive | Your 4 teammates are dead, 2 enemies are alive, and your team wins the round. |
| 8 | `Death` | Row, a switch. Label. | An enemy kills you | You die at 21:39. The clip shows the 26 s before your death. |
| 9 | `Clips` | First tab of the library | Each clip that you saved with F8, and each clip that you kept | The 148 clips that the library shows today |
| 10 | `Keep`, `Kept` | Button on a card of the list `Highlights` (key K). Button of the editor header. Snackbar. | The clip goes to the list `Clips`. The cap cannot take it, and no newer clip replaces it. | You press K on the clip `3 KILLS`. `Highlights` goes from 163 to 162 clips, `Clips` from 148 to 149. |
| 11 | `Cap` | Row of Settings > Highlights. Meter at the bottom of the sidebar. | The most disk space that the list `Highlights` uses | Cap 10 GB: about 500 clips of 20 MB. Clip 501 moves the oldest clip of the list to the Recycle Bin. |
| 12 | `Expires next` | Cell on a card. Button of the toolbar with a count. | This clip goes to the Recycle Bin when the next 5 clips arrive | The list has 9.95 of 10 GB. The next 5 clips need 100 MB. The 3 oldest clips (57 MB) get the cell. |
| 13 | `Watching` | State of a game in Settings > Highlights | fn8 records this game now and looks for highlights | You are in a Valorant match: the row `Valorant` shows a check mark and `Watching`. |
| 14 | `Ready` | State of a game | fn8 can find highlights in this game. The game does not record now. | Valorant is closed: the row shows `Ready`. |
| 15 | `No detection` | State of a game. Tag of the top bar. Title of an info bar. | fn8 records the game and cannot find its screen elements. It saves no clip by itself. | A Valorant update moves the kill banner. fn8 shows `NO DETECTION`. You still clip with F8. |
| 16 | `Not supported` | State of a game | The game that records has no detector | You play Elden Ring: its row shows `Not supported`, and its switch is off. |
| 17 | The tag `HIGHLIGHTS` | The end of the recorder status in the top bar | fn8 looks for highlights in the game that records now | The top bar shows `Valorant · 30 s · 20 MB` and then `HIGHLIGHTS` in a frame. |
| 18 | `Turn off` | Button of the info bar `No detection` | Stop the highlights for this game. Step 1 has no button `Check update` (section 20.6). | After `Turn off`, the row `Valorant` is off, and the info bar goes away. |
| 19 | `Sound` | Row of Settings > Highlights, a switch | fn8 plays the save sound when it saves a clip by itself | Off: you hear nothing at a kill. On: the save sound plays 4 s after the kill. |
| 20 | `Games` | Head of the list in Settings > Highlights | The games in which fn8 finds highlights | `Valorant` and `Overwatch 2`, each with a switch |
| 21 | `Next highlight`, `Previous highlight` | Keys list of the editor (N, Shift+N) | The playhead goes to the next or the previous diamond | The playhead is at 0:14. N moves it to the kill at 0:19. |
| 22 | `No highlights yet` | The empty list `Highlights` | `Save highlights` is on, and fn8 saved no clip by itself | Your first match with `Save highlights` on, before fn8 saved a clip |
| 23 | `Clips expire` | Info bar below the row `Cap` | The new cap is smaller than the list | The list has 3.2 GB, and you type 3 for the cap. The bar shows `12 clips · 228 MB`. |
| 24 | The diamond (no word on the screen) | Mark in the highlights lane. The empty list. | Solid: a kill, an ace, a clutch. A frame: a death. | A clip `3 KILLS` has 3 solid diamonds at 0:19, 0:22 and 0:26. |

No word of sections 1 to 19 goes away. `Sound` and `Cap` are words of the sections Save and Storage. In the section `Highlights` they mean the same for the highlights.

`Highlight` and `Highlights` are 2 words: `Highlight` (section 18) is a color of the subtitles, `Highlights` are the clips that fn8 saves by itself. The row `Highlight` and the property `--sub-highlight` of section 18 did not change. One screen of the product can show both words: the editor of a clip with highlights has the lane `HIGHLIGHTS`, and its tab `Subtitles` has the row `HIGHLIGHT`. No mockup shows this state, because `editor-highlights.html` shows the tab `Export`. Question 11 of section 20.16 has the decision: both words stay.

### 20.2 Mockups

15 pages, each in dark and light (30 screenshots in `design/v2/screenshots/`). Each clip, each time and each number is invented: `build.py` runs no detector. The mockups show fn8 with the detectors of 2 games. Valorant comes first. Until the detector of Overwatch 2 exists, the list `Games` has the row `Valorant` only.

| Mockup | Content |
|---|---|
| `settings-highlights.html` | `Save highlights` is on, each of the 5 kinds is on, the cap is 10 GB, and fn8 watches Valorant: the row shows a check mark and `Watching`, and the top bar shows the tag `HIGHLIGHTS` |
| `settings-highlights-off.html` | The default: `Save highlights` is off. The section has 2 rows. |
| `settings-highlights-first.html` | The first time that `Save highlights` turns on: the tooltip of `Reads` is open, the 5 kinds have their default values, and no game runs (`Ready`) |
| `settings-highlights-unsupported.html` | Elden Ring records: its row is first, with `Not supported` and a switch that is off and disabled |
| `settings-highlights-lost.html` | The detection stopped in Valorant: the warning mark and `No detection` in the row, the info bar below the list, and `NO DETECTION` in the top bar |
| `library-highlights.html` | The list `Highlights`: the 2 tabs, 12 of 163 clips with their labels, `Keep` on each card, the cap meter `3.0/10 GB` |
| `library-highlights-full.html` | The list is full (`10.0/10 GB`, 536 clips). `Expires next 3` is pressed: the 3 oldest clips with a dashed frame and the cell `EXPIRES NEXT`. |
| `library-highlights-select.html` | 3 clips are selected: the selection toolbar with `Keep` as the primary action |
| `library-highlights-kept.html` | After K on the newest clip: the card is gone, the counts of the tabs changed, and the snackbar `Kept` has `Undo` |
| `library-highlights-empty.html` | fn8 watches Valorant, and the list has no clip: the diamond, `No highlights yet` and a help glyph |
| `library-highlights-clips.html` | The list `Clips`: the kept clip `3 KILLS` is a clip as each other, with `Copy` and the star. 3 older clips have a label too. |
| `library-highlights-lost.html` | The info bar `No detection` above the grid, with `Turn off` (step 1: the picture of the game is not 16:9) |
| `editor-highlights.html` | The clip `3 KILLS` in the editor: the highlights lane with 3 diamonds, a line from each diamond through the video, the label and `Keep` in the header |
| `tray-highlights.html` | A sheet: the line of the tray menu and the tooltip in each state, and the signs of a save |
| `components-highlights.html` | A sheet: the rule of the clips in 9 pictures (6 cases and 3 edge cases), each state of the card, the tabs (also with counts of 4 digits), the cap meter, the toolbars, the snackbars, the card menu, the Keys lists, the 5 top bars (1 with a long name of a game), the 5 states of a game, the 2 info bars, the lane with each kind of mark, the 2 symbols |

The older mockups do not change: only `index.html` has 15 new links. `build.py` got 2 small additions in shared parts: `card()` reads the values `highlight` and `auto` of a clip, and `timeline()` has the parameter `highlights`. The 9 pictures of the rule come from the function `highlight_clips()` of `build.py`, which is the rule of section 20.3 in code. The build stops if the function gives other clips for a picture than the text of the picture says.

### 20.3 Terms, and the rule that puts highlights into one clip

| Term | Meaning |
|---|---|
| Highlight | One event that fn8 finds in its recording: a kill of the player, an ace, a clutch, a death of the player. It has a kind and a time. An ace is the kill that makes it. |
| Counts | A highlight counts if its switch is on. A kill counts if `Kill` or `Multi-kill` is on. |
| Wait | The 4 s after a highlight that counts |
| Group | The highlights of one wait, from the first to the last |
| Shows | A clip shows a highlight if the time of the highlight is in the 30 s of the clip |
| Label | The 1 name of a clip with a highlight: `Kill`, `<N> kills`, `Ace`, `Clutch` or `Death` |
| Replace | A new clip takes the place of an older clip of the list `Highlights`, and fn8 deletes the older clip |
| List `Highlights` | The clips that fn8 saved by itself and that the user did not keep |
| Kept clip | A clip that was in the list `Highlights` and that the user moved to `Clips` |

The rule is the choice of the owner (section 20.16, answer 2): the second clip shows both kills, so it replaces the first clip. The sheet `components-highlights.html` shows the rule in 9 pictures.

1. A highlight that counts starts a wait of 4 s. A highlight that counts in the wait starts the wait again. A lone kill starts a wait also when `Kill` is off and `Multi-kill` is on, because the next kill can make a clip `2 KILLS`.
2. When the wait ends, fn8 looks at the last 30 s (`clip.seconds`). These 30 s are the clip. Thus the clip ends 4 s after the last highlight of the group, and that highlight is at 0:26 of a clip of 0:30.
3. The label says what the clip shows. N of `<N> kills` is the count of the kills of the player in the 30 s of the clip, not in the group. The order of the labels is `Ace`, `Clutch`, `<N> kills`, `Kill`, `Death`. The clip gets the strongest label whose switch is on. If no label of the clip has its switch on, fn8 saves no clip.
4. `Kill` on: each kill of the player is in a clip, and a clip that shows 1 kill has the label `Kill`. `Multi-kill` on: the kills in the 30 s of 1 clip go into 1 clip that counts them (`2 kills` and higher), and this clip can replace the older clips of these kills (rule 6). With `Multi-kill` off, a clip that shows 2 kills or more has the label `Kill`, and no clip replaces a clip: each kill makes a clip (case H). With `Kill` off, a lone kill makes no clip (case F). A user who does not want the clips `DEATH` turns `Death` off.
5. The clip stores each highlight that it shows and that counts, with its kind and its time. These are the marks of the editor (section 20.7).
6. Replace: after the save, fn8 looks at the older clips of the list `Highlights`. The new clip replaces an older clip if 2 conditions are true. The new clip shows each highlight of the older clip. And the first of these highlights is at 0:05 of the new clip or later (the lead). fn8 deletes the older clip for good, with no Recycle Bin, because the new clip shows the same highlights. 2 limits apply. With `Multi-kill` off, no clip replaces a clip (rule 4). And no clip replaces a clip with the label `Death`, because its use is the time before the death (case I).
7. fn8 never replaces a clip that the user kept, opened in the editor, copied, renamed or selected, or that a job reads. Then both clips stay. A clip that the user opened, copied or renamed is safe from that time on. A selected clip is safe while it is selected.
8. A replace shows no snackbar and plays no sound. In the window of fn8, the card of the new clip takes the place of the card of the older clip.
9. The wait (4 s) and the lead (5 s) are not settings (section 20.15).

The 9 pictures of the sheet. Each of the 5 switches is on, if the row does not name a switch.

| Case | Highlights | Clips | To judge |
|---|---|---|---|
| A | 3 kills at 0:20, 0:23 and 0:26.5 (6.5 s) | 1 clip `3 KILLS`, from 0:00.5 to 0:30.5 | The rule works as the owner chose |
| B | 2 kills at 0:28 and 0:37 (9 s between them) | 1 clip `2 KILLS`, from 0:11 to 0:41. It replaces the clip `KILL` that fn8 saved at 0:32. | The choice of the owner. Kill 1 is at 0:17 of the clip. It was at 0:26 of the first clip. |
| C | A kill at 0:26, the death of the player at 0:28 | 1 clip `KILL` with 2 marks | The label does not say that the player died |
| D | A slow ace: kills at 0:26, 0:33, 0:40, 0:59 and 1:02 | 2 clips: `3 KILLS` (kills 1 to 3) and `ACE` (kills 3 to 5). They share 8 s. The clips `KILL` and `2 KILLS` are replaced. | An ace that is longer than the clip length is not whole in 1 clip. This follows from choice 4 of the owner. |
| E | 2 kills at 0:30 and 0:58 (28 s between them) | 2 clips `KILL`. They share 2 s. | The second clip starts at 0:32, after kill 1 |
| F | `Kill` is off, `Multi-kill` is on (the default). 2 kills at 0:28 and 0:37. | No clip after kill 1. 1 clip `2 KILLS` after kill 2. | With the default switches, a multi-kill is 2 kills or more in 30 s |
| G | 2 kills at 0:30 and 0:55 (25 s between them) | 2 clips: `KILL` and `2 KILLS`. Kill 1 is at 0:01 of the clip `2 KILLS`, so the first clip stays. | Edge case 1: decided, no change |
| H | `Kill` is on, `Multi-kill` is off. 2 kills at 0:28 and 0:37. | 2 clips `KILL`. They share 21 s. | Edge case 2: decided, each kill makes a clip |
| I | The death of the player at 0:30, a kill at 0:48 | 2 clips: `DEATH`, and `KILL` with 2 marks. They share 12 s. | Edge case 3: decided, no clip replaces a clip `DEATH` |

The weak results of the rule. The integrator decided results 1 to 3 on 2026-12-07, after the review of WP-AC2 (questions 8 to 10 of section 20.16). The owner can change each decision. Results 4 to 7 have no change in the design.

| # | Weak result | Cases | Decision, or a possible change |
|---|---|---|---|
| 1 | A label counts a kill in the first 5 s of the clip, which has almost no time before it. The older clip of that kill stays, so 2 clips show the kill. This happens for 2 kills with 21 to 26 s between them. | G | Decided: no change. With `Multi-kill` on, the label counts each kill that the clip shows. A label that leaves out a kill on the screen looks like a detection error. Not chosen: a kill counts only at 0:05 of the clip or later. Then case G gives no clip with the default switches. |
| 2 | With `Kill` on and `Multi-kill` off, the second kill in 30 s was in no clip | H | Decided: changed (rule 4). With `Multi-kill` off, each kill makes a clip `KILL`, and no clip replaces a clip. |
| 3 | A replace removes time before the first highlight: 26 s become 5 s in the worst case. This hurt a clip `DEATH` most, because its tooltip says "so that you can see how it happened". | B, I | Decided: changed for a death (rule 6). No clip replaces a clip `DEATH`. For a kill, the lead of 5 s is the least time before it. |
| 4 | The count N follows `Length` of Settings > Clip, not the fight. With 120 s, 2 kills with 100 s between them are 1 clip `2 KILLS`. With 15 s, 2 kills with 12 s between them are 2 clips `KILL`. | F | Only kills in the last 30 s of a clip count, also in a longer clip |
| 5 | A fight that is longer than the clip length gives 2 clips that share video, and no clip is whole | D | None with a fixed clip length (choice 4 of the owner) |
| 6 | The label of a clip with a kill and a death is `KILL` | C | None. The 2 marks of the editor show both. |
| 7 | fn8 writes each clip that it replaces later. Case D writes 4 files and deletes 2 of them. | B, D | None in this design. The cost of a save during a fight is not measured (section 20.15, decision 17). |

F8 and a highlight:

1. F8 works as before at all times. It saves the last 30 s to the list `Clips`.
2. If the F8 clip holds each highlight of a group, fn8 saves no automatic clip for that group. The user has the clip already.
3. With `Save highlights` on, an F8 clip of a game with a detector gets the same label and the same marks.
4. An automatic save does not copy to the clipboard (`Auto copy` is for F8 only), and it starts no `Auto subtitles` job. The job starts when the user keeps the clip.
5. The replace is only for the list `Highlights`. No clip replaces an F8 clip, and an F8 clip replaces no clip.

### 20.4 Settings > Highlights

The section list has 9 sections: `Highlights` is between `Games` and `Subtitles`.

With `Save highlights` off, the section has the 2 rows `Save highlights` and `Reads`. With `Save highlights` on, it has 9 rows and the list `Games`, in this order:

| Row | Control | `aria-label` | Config field (a proposal, section 20.15) | Default |
|---|---|---|---|---|
| `Save highlights` | Switch | `Save highlights` | `highlights.enabled` | Off |
| `Reads` | Text: `Own recording only`. No control. | | | |
| `Kill` | Switch | `Kill` | `highlights.kill` | Off |
| `Multi-kill` | Switch | `Multi-kill` | `highlights.multi_kill` | On |
| `Ace` | Switch | `Ace` | `highlights.ace` | On |
| `Clutch` | Switch | `Clutch` | `highlights.clutch` | On |
| `Death` | Switch | `Death` | `highlights.death` | Off |
| `Cap` | Number field with `GB`. Whole numbers from 1 to 100. No switch: the list always has a cap. | `Cap in GB` | `highlights.cap_bytes` | 10 GB |
| `Sound` | Switch | `Sound` | `highlights.sound` | Off |
| `Games` | The head of the list: the name, a help glyph, the count of the games with a detector | | | |
| A game of the list | Switch | `Highlights in Valorant` | `highlights.games_off` (the games that the user turned off) | On |

Section 20.10 gives each tooltip. Section 20.13 gives the reason for each default.

**The list `Games`.** A row is a row of the index of section 14.4 (`.game`), 32 px high. From left to right: the symbol of Buffering (only for the game that records now), the name, the state, the switch.

| State (`data-detect`) | Mark | Text | When | Switch |
|---|---|---|---|---|
| `ready` | None | `Ready` | The game has a detector and does not record now | On |
| `watching` | Check | `Watching` | The game records, and fn8 looks for highlights | On |
| `lost` | Warning (exclamation mark on mid gray) | `No detection` | The game records, and the detector cannot find the screen elements of the game | On |
| `unsupported` | `i` | `Not supported` | The game that records has no detector. The row shows only while that game records, as the first row. | Off and disabled |
| `off` | None | No text | The user turned the game off | Off |

Rules:

1. A change applies at once. The app writes the field and sends `Request::ReloadConfig`, as for each other row. No info bar shows, and the buffer does not start again.
2. `Save highlights` off stops the detector at once. The clips of the list `Highlights` stay, and no clip expires, because no clip arrives.
3. First use: the first time that `Save highlights` turns on, the tooltip of `Reads` opens by itself, and the focus goes to its help glyph. Esc or the next click closes it. The row `Reads` shows at all times, also while the switch is off, so the user can read it before the first click.
4. The row `Reads` has 3 words on the screen. Its tooltip has the rest (rule 3 of the brief: 6 words or fewer).
5. `Cap`: a number below the size of the list shows the info bar `Clips expire` below the row, with the count and the size of the clips that expire (`12 clips · 228 MB`) and the button `Undo`. `Undo` writes the old number again. fn8 moves these clips to the Recycle Bin at the next automatic save, not at the change. So the user has time to keep clips.
6. The count at the right of `Games` is the count of the games with a detector. The row of a game with no detector is not in the count.
7. A switch of a game that is off stops the detector for that game only. F8 and the buffer do not change.
8. The 5 switches of the kinds have no disabled state. With each of them off, fn8 saves no clip by itself, and the detector does no work.
9. The rows of the kinds follow the detectors (decision of the integrator, brief of WP-AC8, decision 1). A row shows only if the detector of a game gives that kind: a kill gives `Kill` and `Multi-kill`, a death gives `Death`, an ace gives `Ace`, a clutch gives `Clutch`. Step 1 has Valorant with kills and deaths, so the app shows 3 rows. The mockups show the 5 rows of the 2 games of the design. A kind with no row keeps its value in the settings. The check of the UI fails when `Save highlights` is on and the section shows no kind or no game.

### 20.5 Library: the 2 lists

**When the tabs show.** The tabs show when `Save highlights` is on, or when the list `Highlights` has 1 clip or more. In each other case the library is the library of section 5: no tab, no new word.

**Layout.** The sidebar has, from top to bottom: the 2 tabs (44 px, the height of the toolbar), the game list of section 5.2, and at the bottom the storage (list `Clips`) or the cap meter (list `Highlights`).

| Part | Content | Data that it changes |
|---|---|---|
| Tab `Clips` | The name and the count of the clips. `role="tab"`, `aria-selected`. | The list that shows (UI state, not in the config). The window opens on `Clips`. |
| Tab `Highlights` | The name and the count of the clips of the list | The same |
| Game list | The games of the list that shows, with their counts. `All games` is first. | The filter |
| Cap meter | The label `CAP`, a help glyph, `3.0/10 GB`, a bar | None. It shows `highlights.cap_bytes` and the size of the list. |
| Toolbar | Search, Sort, and the button `Expires next` with a count (only when 1 clip or more expires next). No Favorites button. | The filter |
| Card | Section 5.5, with the changes below | |

**The card.**

| Part | In the list `Highlights` | In the list `Clips` |
|---|---|---|
| Label of the highlight | A cell at the bottom right of the picture, at the left of the length: `3 KILLS`. Uppercase, bold. | The same, for a kept clip and for an F8 clip with a highlight |
| Star | None. The key F does nothing. | As before |
| `Expires next` | A cell at the top right of the picture with a dashed frame, and the card has a dashed frame | Never |
| Line 1, line 2 | As section 5.5: the game, then the time. A clip of the list has no title until the user gives it one (F2). | As before |
| Main button | `Keep` | `Copy`, or `Fit` |
| `More` menu | `Keep`, `Copy`, `Edit`, `Select`, `Rename`, `Folder`, separator, `Delete` | As section 5.5 |
| `aria-label` | `Valorant, 3 kills, 30 seconds, 18.6 of 20 megabytes`, and `, expires next` at the end if it does | The label is in the name, after the game |

**Keep.**

| Input | Result | Data |
|---|---|---|
| `Keep` on a card, or K | The card goes away from `Highlights`. The count of `Highlights` is 1 lower, the count of `Clips` is 1 higher. Snackbar `Kept` with `Undo` (Ctrl+Z, 8 s). | The file moves from the folder `Highlights` to the clip folder. The clip is a clip of `Clips` from now on. It keeps its label and its marks. |
| `Keep` in the selection toolbar, or K with a selection | The same for each selected clip. Snackbar: `Kept`, `3 clips`, `Undo`. | The same |
| `Undo` | The clips are in `Highlights` again, at their old places | The files move back |
| `Save` in the editor (section 16.4) | The clip is kept, because it has work of the user. The button `Keep` of the header shows `Kept`. | The same as `Keep` |
| `Save as new` | The new clip is in `Clips`. The clip of the list stays in `Highlights`. | |
| `Copy` (Ctrl+C), `Rename`, `Edit` | No change of the list. They do not keep the clip. After one of them, no newer clip replaces the clip (section 20.3, rule 7). | |
| `Delete`, or Del | As for each clip: the Recycle Bin, and the snackbar `Deleted` with `Undo` | |

**The cap.**

1. The cap counts only the files of the list `Highlights`. The storage cap of section 5.3 counts only the list `Clips`. A kept clip is under the rules of `Clips`: with the default settings (no storage cap) fn8 never deletes it.
2. After each automatic save, fn8 first replaces (section 20.3, rule 6). Then it moves the oldest clips of the list to the Recycle Bin until the list is at the cap or below it.
3. An expired clip goes to the Recycle Bin of Windows. The owner chose it (section 20.16, answer 5): "You can get it back, and the Recycle Bin grows with each match." Thus the cap is a limit for the list, not for the disk: the disk space is free only after the user empties the Recycle Bin. The tooltip of the row `Cap` says so.
4. An expiry shows no snackbar and plays no sound. The count of the tab and the meter change. fn8 has no `Undo` for an expiry: the user restores the clip in the Recycle Bin of Windows.
5. A clip that the user restores is in the folder `Highlights` again. Thus it is in the list again, with its label and its marks. It is one of the oldest clips, so it expires again at the next automatic save if the list is full. To hold it, the user keeps it.
6. `Expires next` marks the oldest clips that go to the Recycle Bin when the next 5 clips arrive. The room for 5 clips is 5 times the limit of Settings > Clip (100 MB at 20 MB). With more free room than that, no clip has the mark, and the button `Expires next` does not show.
7. The button `Expires next` shows the count. Pressed (`aria-pressed="true"`), the grid shows only these clips, and the toolbar shows found and total (`3/536`).
8. The meter has no state "full" of its own: a full list is the normal state after some weeks. The bar is full, and the button `Expires next` shows.
9. fn8 never moves a clip to the Recycle Bin that is open in the editor or that an export job reads. It takes the next oldest clip.
10. A replaced clip does not go to the Recycle Bin: fn8 deletes it for good (section 20.3, rule 6).
11. Windows limits the size of the Recycle Bin of each drive, and some folders have no Recycle Bin. Decision 15 of section 20.15 gives the open point.

**Multi-select, search, sort.** Section 5.6 applies. The selection toolbar has: the count, the total size, `Keep` (inverse, K), `Copy` (Ctrl+C), Delete (bin, Del) and Clear. It has no Favorite and no `Fit`. The search also looks in the label: `ace` finds each clip `ACE`. The sort has the 4 values of section 5.4.

**Empty list.** Centered: the diamond (64 px), and one line: `No highlights yet` with a help glyph. There is no button: the settings are 1 click away in the top bar.

**Status bar.** The path is the folder of the list that shows: the clip folder, or its folder `Highlights`.

### 20.6 The state of the detection: where it shows

Other recorders miss clips with no warning. That is the complaint that players name most (research, section 4). So fn8 shows the state in 4 places. None of them is on the screen of the game.

| State | Top bar, at the end of the recorder status | Settings > Highlights, row of the game | Info bar | Tray menu, line 2 |
|---|---|---|---|---|
| `Save highlights` off | No sign | The list does not show | None | No line |
| On, no game records | No sign | `Ready` | None | `Highlights: on` |
| On, a game with no detector records | No sign | `Not supported`, first row | None | `Highlights: not in Elden Ring` |
| On, fn8 watches the game | The tag `HIGHLIGHTS` | Check mark, `Watching` | None | `Highlights: watching Valorant` |
| On, the detection stopped | A warning mark and the tag `NO DETECTION` | Warning mark, `No detection` | `No detection` in the library (both lists) and below the list `Games` | `Highlights: no detection in Valorant` |
| On, the user turned the game off | No sign | No text, the switch is off | None | `Highlights: off for Valorant` |

The top bar:

1. The sign is inside the recorder status (`.status`), after the data. The tags have the look of `.kind-tag`: uppercase, 16 px high, in a frame. Their class is `.highlight-tag`, with `data-detect="watching"` or `"lost"`.
2. The full text of the status (`aria-label` and `title`) ends with `, highlights on` or with `, no highlight detection`: `Buffering: Valorant, 30 s, 20 MB, highlights on`.
3. The sign shows only while a game records. It never shows with `Auto`, `Off` or the tag `Desktop`.
4. The status has `role="status"`, so a screen reader reads a change one time.
5. The status never cuts off the tag. If the top bar has no room, the name of the game gets `…` (`.status-game` in `.status-text`), and the `title` of the status has the whole name. The sheet shows a name of 31 characters in a top bar of 800 px. `check.py` fails on a tag that is not whole.

The info bar `No detection`:

1. Mark: warning. Title: `No detection`. Data: the game and the time when the detection stopped (`Valorant · 21:44`). A help glyph. Button: `Turn off`.
2. Step 1 of the detector has 2 tests (`status.highlights.lost.reason`), and neither is a game update (decision of the integrator, brief of WP-AC8, decision 2). So the bar has no button `Check update`, and its tooltip follows the reason: `picture_shape` (the picture of the game is not 16:9) or `black_bars` (a 4:3 picture in a 16:9 frame). Section 20.10 gives both texts. The tooltip of the row of the game (`title`) follows the reason in the same way.
3. `Turn off` turns the switch of that game off in Settings > Highlights. The bar goes away.
4. The bar stays after the game closes. It goes away when the detection works again, after `Turn off`, or after an fn8 update.
5. The state is not an error: F8 and the buffer work. So the mark is the warning mark, and the tray keeps the icon of Buffering.

### 20.7 Editor: the highlights lane

1. A clip with 1 highlight or more has the lane `HIGHLIGHTS`. It is the first lane below the ruler, 20 px high, above the text lane and the subtitle lane. Its head shows the label `HIGHLIGHTS` and the count.
2. Each highlight is a mark: a diamond of 16 px whose center is at the time of the highlight. A kill is solid. A death is a frame. An ace and a clutch are solid and have their word (`ACE`, `CLUTCH`) at the right of the diamond. If the word does not fit before the end of the lane, it is at the left.
3. A line goes from each mark down through the video row and stops at its bottom edge. The line has 2 tones (white and black dashes), so it shows on each picture. A split and the playhead cross the sound lanes, so the 3 kinds of line differ.
4. A mark is a button. A click moves the playhead to the highlight. N moves the playhead to the next mark, Shift+N to the previous mark.
5. A mark has no edit: the user cannot move or delete it. A mark in a removed part or outside the selection stays, under the dark range.
6. The marks are not in the exported video. They do not change the predicted size.
7. The header shows the label of the clip as a tag (`.highlight-tag`) at the left of the size badge. A clip of the list `Highlights` also has the button `Keep` (hint `K`) between the size badge and `Copy`. After the click the button shows a check mark and `Kept` and takes no click.
8. The status bar shows the file with its folder: `Highlights\Valorant 2026-12-04 21-41-33.mp4`.

Markup of the lane:

```html
<div class="tl-row tl-row--highlights" role="group" aria-label="Highlights">
  <div class="tl-head"><span class="label">Highlights</span><span class="tl-head-data" data-content>3</span></div>
  <div class="tl-body">
    <button class="highlight-mark" type="button" data-kind="kill" style="left: 63.333%"
            aria-label="Kill at 0:19.0" title="Kill · 0:19.0"><svg class="ico">…</svg></button>
  </div>
</div>
```

| Attribute | Values | Meaning |
|---|---|---|
| `data-kind` on `.highlight-mark` | `kill`, `death`, `ace`, `clutch` | The kind of the highlight |
| `aria-label` | `Kill at 0:19.0`, `Death at 0:27.6`, `Ace at 0:26.0`, `Clutch at 0:26.0` | The kind and the time |
| `.highlight-line` in `.tl-over` | One for each mark, `left` as the mark | The line through the video |
| `.timeline--highlights` | On the timeline | It moves the video row down by the height of the lane |

### 20.8 During a match

1. fn8 draws nothing on the game and opens no window: no overlay, no pop-up, no counter, no notification.
2. An automatic save plays no sound (`highlights.sound` is off by default) and does not change the tray icon. The icon of Saving and the save sound stay the signs of F8.
3. The tag `HIGHLIGHTS`, the list and the counts are in the window of fn8. A player who has that window on a second monitor sees a new card 4 s after a highlight, and a replace changes a card. The card shows what the player did. It shows nothing about the enemies. Decision 9 of section 20.15 gives the stricter variant.

### 20.9 Tray

The tray belongs to `fn8.exe`. The icons, the clicks and the items of the menu stay (section 4, section 17.7). The mockup is `tray-highlights.html`.

| `Save highlights` | The recorder | Line 2 of the menu | Tooltip of the icon |
|---|---|---|---|
| Off | Each state | No line | No change |
| On | fn8 waits for a game, or the desktop records | `Highlights: on` | No change |
| On | Valorant records, and fn8 watches it | `Highlights: watching Valorant` | `fn8: buffering Valorant, 30 s, 20 MB, highlights on` |
| On | Valorant records, and the detection stopped | `Highlights: no detection in Valorant` | `fn8: buffering Valorant, 30 s, 20 MB, no highlight detection` |
| On | A game with no detector records | `Highlights: not in Elden Ring` | No change |
| On | Valorant records, and its switch is off | `Highlights: off for Valorant` | No change |

1. The line is below the status line (`design/spec.md` section 4.3, item 1). It is disabled: it is information only.
2. The menu gets no new item that takes a click. `Settings` opens the app.
3. No state of the highlights changes the icon, and fn8 shows no notification.
4. A tooltip has 127 characters or fewer (`design/spec.md` section 4.1, rule 6). With a long name of a game, fn8 cuts the name, not the end of the text. The longest tooltip is `fn8: buffering <game>, 120 s, 50 MB, no highlight detection`: 53 characters and the name. Thus a name of 74 characters fits. `check.py` fails on a tooltip of the sheet with more than 127 characters.

### 20.10 Text, tooltips and names for a screen reader

| Place | Text | Tooltip of the help glyph |
|---|---|---|
| Settings, section list | `Highlights` | |
| `Save highlights` | | `fn8 saves a clip by itself when a highlight happens in a supported game, and F8 works as before.` |
| `Reads` | `Own recording only` | `fn8 looks only at its own recording, so it reads no game memory and puts nothing in the game.` |
| `Kill` | | `Each kill of yours is in a clip.` |
| `Multi-kill` | | `2 or more kills in the length of 1 clip: fn8 keeps 1 clip that counts them.` |
| `Ace` | | `You kill each of the 5 enemies in one round.` |
| `Clutch` | | `You win a round as the last player of your team who is alive.` |
| `Death` | | `Your own death, so that you can see how it happened.` |
| `Cap` (row of the settings) | `GB` | `Over the cap, the oldest clips go to the Recycle Bin: empty it to free the disk space.` |
| `CAP` (meter of the library) | `3.0/10 GB` | `Over the cap, the oldest clips go to the Recycle Bin, but never a clip that you kept.` |
| `Sound` | | `fn8 plays the save sound when it saves a highlight, at the volume of the section Save.` |
| `Games` | `Ready`, `Watching`, `No detection`, `Not supported` | `fn8 finds highlights only in these games, and each row shows if the detection works.` |
| Library, tabs | `Clips`, `Highlights` | |
| Library, card | `Keep`, the labels, `Expires next` | |
| Library, toolbar | `Expires next`, `Keep`, `Copy`, `selected` | |
| Library, empty list | `No highlights yet` | `fn8 saves a clip here when a highlight happens in Valorant or Overwatch 2, and F8 saves to Clips.` |
| Top bar | `Highlights`, `No detection` (tags) | |
| Editor | `Highlights` (lane), `Keep`, `Kept`, `Ace`, `Clutch` (words of a mark) | |

| Info bar | Mark | Data | Tooltip | Buttons | Where |
|---|---|---|---|---|---|
| `No detection`, the picture is not 16:9 (`picture_shape`) | Warning | The game and the time | `fn8 reads the kill feed only in a 16:9 picture, so it saves no highlights now, but F8 works.` | `Turn off` | Library (both lists), Settings > Highlights |
| `No detection`, black bars (`black_bars`) | Warning | The game and the time | `The picture has black bars, so fn8 cannot read the kill feed and saves no highlights, but F8 works.` | `Turn off` | Library (both lists), Settings > Highlights |
| `Clips expire` | Warning | The count and the size | `The list is over this cap, so the next save moves its oldest clips to the Recycle Bin.` | `Undo` | Settings > Highlights, below `Cap` |

| Snackbar | Symbol | Text | Then |
|---|---|---|---|
| Keep of 1 clip | Check | `Kept` | Button `Undo` with the hint `Ctrl+Z` |
| Keep of a selection | Check | `Kept` | The count (`3 clips`), then `Undo` |

| Element | Name for a screen reader |
|---|---|
| Tabs of the library | `role="tablist"` with the name `Lists`. Each tab: its word and its count. |
| Card with a highlight | The label is in the name after the game: `Valorant, 3 kills, 30 seconds, 18.6 of 20 megabytes` |
| Cap meter | `role="progressbar"` with the name `Highlights` and the value in percent |
| Button `Expires next` | Its text and its count, with `aria-pressed` |
| Row of a game | `Valorant, watching`. The switch: `Highlights in Valorant`, with `aria-checked`. |
| Marks of the state of a game | `OK`, `Warning`, `Info` (section 3.5) |
| Recorder status | The full text of section 20.6 |
| Highlights lane | `role="group"` with the name `Highlights`. Each mark: `Kill at 0:19.0`. |
| Help glyphs | `Help: ` and the name of the row |

Each tooltip is 1 sentence of 20 words or fewer. Each label has 1 to 3 words. Each button has 1 or 2 words. The name of the game and the time in a text are data. The 2 tooltips of `No detection` follow the 2 tests of step 1 of the detector (section 20.6). The row of the game has the short form as its `title`: `fn8 reads the kill feed of Valorant only in a 16:9 picture`, or `The picture of Valorant has black bars`.

### 20.11 Keys

| Screen | Key | Action |
|---|---|---|
| Library | H | Shows the other list: `Clips` or `Highlights`. Only while the tabs show. |
| Library, list `Highlights` | K | `Keep` for the card with the focus, or for the selection |
| Library, list `Highlights` | F | Nothing: the list has no favorites |
| Editor, a clip of the list `Highlights` | K | `Keep` |
| Editor, a clip with marks | N, Shift+N | Next highlight, previous highlight |

1. The Keys list of the library gets the rows `K Keep` and `H Clips/Highlights`. In the list `Highlights` it has no row `F Favorite`.
2. The Keys list of the editor gets the rows `N Next highlight`, `Shift+N Previous highlight` and `K Keep`.
3. No key is global. In a game, only F8 does something.
4. The tabs of the library are 1 Tab stop before the game list. Left and Right change the tab.
5. In Settings > Highlights the Tab order is the order of the rows. The list `Games` is 1 Tab stop: Up and Down move, Space changes the switch (section 14.11).
6. The key H was free: no Keys list and no key table of sections 1 to 19 or of `design/spec.md` has it.

### 20.12 States with no color (additions to section 9)

| State | Signal |
|---|---|
| A clip has a highlight | A cell with uppercase bold text on the picture, at the left of the length |
| A clip expires next | A dashed frame around the card, and a dashed cell `EXPIRES NEXT` on the picture |
| The list that shows | The tab has bold text and a 2 px line below it |
| fn8 watches the game | The tag `HIGHLIGHTS` in a frame, and a check mark with `Watching` in the row |
| The detection stopped | The warning mark (exclamation mark on mid gray) with `NO DETECTION` or `No detection` |
| A game with no detector | The `i` mark, `Not supported`, a name in the tertiary color, and a switch with no fill |
| A kill, an ace, a clutch on the timeline | A solid diamond (with its word for an ace and a clutch) |
| A death on the timeline | A diamond that is a frame |

### 20.13 Defaults, and the reason for each

| Setting | Default | Reason |
|---|---|---|
| `Save highlights` | Off | Rule 1 of the brief. Players of other recorders got clips that they did not want. |
| `Multi-kill`, `Ace`, `Clutch` | On | These are the highlights that players ask for most (research, section 4: "clips specific highlights (ex. 3k's 4k's Aces)"). The owner said yes (answer 3). |
| `Kill`, `Death` | Off | The owner chose both kinds, so both exist. The owner also chose that they stay off until the user turns them on (answer 3: "2 clicks"). They are the most frequent highlights: an estimate of 25 to 40 clips for a match with all 5 on, and 3 to 6 with the 3 others. The estimate is not measured, and it is from before the replace of section 20.3, which lowers it. |
| `Cap` | 10 GB | The owner chose it (answer 4): about 500 clips at the limit of 20 MB (200 clips at 50 MB). With all 5 kinds on, that is an estimate of 12 to 20 matches. The complaints of players name 60 GB and 100 GB of clips. |
| `Sound` | Off | Rule 2 of the brief |
| Each game with a detector | On | The user turned `Save highlights` on for a reason |
| Wait | 4 s | The integrator confirmed it (section 20.15). It is not a setting. |
| Lead of a replace | 5 s | A number of the integrator (section 20.3, rule 6). It is not a setting. |
| Room for `Expires next` | 5 clips | The user sees the mark before the clip is gone, also in a fight with many kills |
| Key of `Keep` | K | The first letter. The key is free in the library and in the editor. |
| Key of the lists | H | The first letter of `Highlights`. No screen uses the key H. |
| Keys of the marks | N, Shift+N | `Next`. The keys are free in the editor. |

### 20.14 Styles, symbols and checks

1. The styles are at the end of `design/v2/components.css` (section "Highlights"): tokens only, no radius, no color literal. No token is new.
2. New classes: `.list-tabs`, `.list-tab` (the look of `.panel-tabs`), `.thumb-end`, `.thumb-highlight`, `.thumb-expires`, `.clip-card.is-expiring`, `.highlight-tag` (the look of `.kind-tag`), `.status-text`, `.status-game`, `.highlight-hero`, `.highlight-games`, `.highlight-now`, `.highlight-state`, `.timeline--highlights`, `.tl-row--highlights`, `.highlight-mark`, `.highlight-mark--end`, `.highlight-line`. The cap meter is `.storage` with `.cap-meter`. A row of a game is `.game` with `.highlight-game`.
3. 2 symbols are new in `build.py`: `highlight` (a solid diamond) and `highlight-off` (a diamond that is a frame). Both have straight lines only.
4. `.highlight-tag` is a class of its own, because the buffer check of section 17.12 permits `.kind-tag` in the status only for the desktop.
5. The word `Highlights` is 3 letters longer than the word of the first screens. Thus the 2 tabs of the library do not have the same width: each tab has the width of its text and half of the free room (`flex: 1 1 auto`, 4 px of padding). In the sidebar of 208 px, 2 counts of 4 digits fit with 5 px at each side of the text. The head of the lane is 176 px wide, and `HIGHLIGHTS` with its count needs less. The tag `HIGHLIGHTS` never shrinks (section 20.6).
6. The property `--sub-highlight` and the row `Highlight` of section 18 did not change.

Checks (additions to section 12):

| Check | Fails when |
|---|---|
| css | The rules of this section in `components.css` have a radius other than 0, a radius token or a color literal |
| build | The rule of section 20.3 (`highlight_clips()` in `build.py`) gives other clips for a picture of the sheet than the text of the picture says. Then `build.py` stops, and `check.py` stops with it. |
| mockups: highlights | The library does not have the 2 tabs `Clips` and `Highlights` with 1 selected tab, or the selected tab and the list that shows disagree. A tab cuts off its text. A label is not `Kill`, `<2 or more> kills`, `Ace`, `Clutch` or `Death`, or the accessible name of its card does not have it. A card of the list `Highlights` has no label, not exactly 1 `Keep` button, or a star. The cell `Expires next`, the dashed frame and the accessible name of a card disagree. `Expires next` is pressed, and the grid does not show exactly its count of clips with the frame. The bar, the value and the figure of the cap meter differ by more than 2%. A game has no state, a mark that is not the mark of its state, the symbol of Buffering while it does not record, or a switch that disagrees with its state. A game with no detector has a switch that takes a click. 2 games record at the same time. `Save highlights` is off and the section shows a kind of highlight or a game, or it is on and the section does not show the 5 kinds and a game. The sign of the highlights shows while no game records, or the name of the status does not say it, or `NO DETECTION` has no warning mark. The text of a tag of the highlights is not inside the tag, or the tag is not inside the recorder status. A tooltip of the tray has more than 127 characters. The highlights lane has no name or a wrong count. A mark is not a button with its kind and its name, has a wrong word, is more than 2 px from its time, or has no line to the video. |

The self-test has 206 cases (section 19.12 says 171). The 35 new cases: a color literal in the rules of this section, 5 good inputs that must pass (a page with each part, a list with `Expires next` pressed, a top bar with `NO DETECTION`, a section that is off, tabs with counts of 4 digits) and 29 bad inputs, 1 or more for each line of the check above. 3 of the bad inputs are for the long word: tabs with counts of 6 digits, a tag `HIGHLIGHTS` with a width of 40 px, and a tooltip of the tray with 128 characters. `ui/scripts/design-check.ts` needs the same rule when a UI package builds the screens.

`check.py` reports 131 pages, 262 renders, and 52 token pairs for each theme.

### 20.15 Decisions that the integrator must know

The names of the fields and the requests in this section are proposals. `crates/fn8-types` is read-only for this package. If WP-AC1 or the engine package uses a different name, that name is correct.

What the screens need from the engine. The design works without each of them, with the limit that the row gives.

| # | Need | Without it |
|---|---|---|
| 1 | The config group `highlights`: `enabled`, `kill`, `multi_kill`, `ace`, `clutch`, `death`, `cap_bytes` (10 GB at the start), `sound`, `games_off` | No section `Highlights` |
| 2 | `Status` says the state of the highlights: off, on with no game, watching, lost (with the time when it started) or no detector, for the game that records | The top bar, the rows and the tray cannot show `Watching` and `No detection`. Then the top complaint of players stays open. |
| 3 | A test in the detector that says "lost": the game records, a match runs, and the screen elements are not where the detector expects them. It must not say "lost" in a menu or a lobby. | The UI shows `Watching` while fn8 finds nothing. WP-AC1 must say if this test is possible. |
| 4 | Each clip stores: its label, the list (automatic or not), and each highlight with its kind and its time in the clip. The label and the marks stay with the clip when the user restores it from the Recycle Bin. | No label, no marks, no list, no replace |
| 5 | A request that keeps a clip (the file moves out of the folder `Highlights`) and its reverse for `Undo` | No `Keep` |
| 6 | The cap: after each automatic save, the engine moves the oldest clips of the list to the Recycle Bin. It skips a clip that the editor or an export job has open. It tells the UI which clips are gone. | The list grows with no limit |
| 7 | The list of the games with a detector, from the engine | The UI has a fixed list |
| 8 | The tray: line 2 of the menu and the 2 tooltips of section 20.9, and no icon change at an automatic save | The tray shows nothing about the highlights |
| 9 | The replace of section 20.3: after each automatic save, the engine compares the highlights of the new clip with the highlights of the older clips of the list, deletes each replaced clip for good, and tells the UI. The UI tells the engine when the user opens, copies, renames or selects a clip of the list, so that the engine does not replace it. | 2 kills with 9 s between them give 2 clips that share 21 s |

The integrator decided 4 points on 2026-12-07 (brief of WP-AC2). Decisions 1, 3, 4, 6 and 8 have them. After the review of WP-AC2, the integrator decided 3 edge cases of the rule on the same day (decisions 1 and 2, and questions 8 to 10 of section 20.16).

1. The rule of the clips is in section 20.3. The owner chose it (answer 2). The integrator decided: the wait stays 4 s, and it is not a setting. The lead of 5 s for a replace is a number of the integrator. This package has no measurement that gives a better number, so 5 s stays. A smaller lead gives fewer pairs of clips as in case G, and less time before the first highlight. For a death, 5 s is short. Thus no clip replaces a clip `DEATH` (section 20.3, rule 6).
2. Decided by the integrator on 2026-12-07, after the review of WP-AC2: `Kill` is "each kill", as in the first form of the owner. With `Kill` on, each kill of the player is in a clip. `Multi-kill` puts the kills in the length of 1 clip into 1 clip that counts them, and only with `Multi-kill` on a clip replaces a clip. With `Kill` on and `Multi-kill` off, each kill makes a clip `KILL` (case H). A clip that shows 1 kill has the label `Kill`.
3. Confirmed by the integrator: `Keep` moves the clip to `Clips`, and it does not set the star. With a storage cap (section 5.3, off by default) a kept clip can go to the Recycle Bin as each old clip. Only a favorite is safe from the storage cap.
4. Confirmed by the integrator: `Save` in the editor keeps the clip (section 20.5). If it did not, the cap would take work of the user. The main button of a card of the list is `Keep`, and the keys K and N stay. The key of the 2 lists is H, because the word is `Highlights`.
5. An expired clip goes to the Recycle Bin (the owner, answer 5). The engine uses the recycler of the library. The tests of the cap use a fake recycler and temp folders (`docs/workplan/COMMON.md`, rule 2.5). A replaced clip is deleted for good, so the engine also needs a delete that is not the recycler.
6. Confirmed by the integrator: an F8 clip that holds each highlight of a group stops the automatic clip of that group (section 20.3). Without this rule, each F8 press after a kill gives 2 clips of the same seconds.
7. An F8 clip gets a label and marks only while `Save highlights` is on. With it off, fn8 does no detector work, so new clips have no label. Old labels stay.
8. Confirmed by the integrator: an automatic save does not copy to the clipboard, starts no subtitles job, plays no sound and does not change the tray icon. A copy to the clipboard during a match would replace what the player copied. The row `Sound` stays, and it is off by default.
9. The window of fn8 shows a new card of the list `Highlights` at once (section 20.8). The stricter variant: the list `Highlights` and its count do not change while the game has the focus. This design does not propose it: it adds a state that the user cannot see, and the card shows nothing about the enemies.
10. The folder `Highlights` is inside the clip folder, so a move is a rename on the same drive. A change of the clip folder (Settings > Storage) does not move old clips (section 10.6). The same holds for the folder `Highlights`.
11. The label counts the kills of the player in the 30 s of the clip (section 20.3, rule 3). Thus the engine needs the time of each kill, for the count and for the replace. The kill banner of Valorant shows the number of the kill in the round. WP-AC1 must say which count the detector can give. If only the count of the round is possible, the label changes its meaning, and the tooltip of `Multi-kill` must change.
12. This design cannot show a detector that misses highlights while it believes that it works. Only the measured miss rate of WP-AC1 answers that.
13. The estimate of the clips for each match (section 20.13) is not measured. The owner chose the cap of 10 GB with the figure "about 500 clips".
14. Nobody used this design with a real detector or a real game. The mockups are static. The owner approved the look on screenshots.
15. The cap is a limit for the list, not for the disk (section 20.5). Windows limits the size of the Recycle Bin of each drive: when it is full, Windows deletes its oldest files for good. A folder with no Recycle Bin (a network drive, or a drive whose Recycle Bin is off) deletes an expired clip for good. The engine package must check both on Windows 11 and say if the UI can know that the folder `Highlights` has no Recycle Bin. Then the tooltip of `Cap` needs a second text. This design does not have that text.
16. A replace deletes a file that the user did not delete. The order is: save the new clip, check that its file is whole, delete the older clip, apply the cap. If the save fails, the older clip stays.
17. fn8 writes each clip that it replaces later (weak result 7). The cost of a save during a fight is not measured. WP-AC1 or the engine package must measure it before the build, because the FPS cost is the main goal.
18. The status never cuts off the tag of the highlights, and a long name of a game gets `…` (section 20.6). The status of section 17 has no rule for a long name. A UI package can use `.status-text` and `.status-game` for each status.
19. The word `Highlight` of section 18 stays (brief of WP-AC2). The integrator told the owner on 2026-12-07. The owner can say `rename`.
20. `highlight_clips()` in `build.py` is the rule of section 20.3 in code, with the 9 cases of the sheet. The engine package can use the cases as tests.

### 20.16 Questions for the owner

The owner answered questions 1 to 5 in a form (2026-12-07). The integrator decided questions 6 to 11 (section 20.15, and section 20.3 for questions 8 to 10). The owner can change each of these decisions.

1. The look and the word: "Yes to the look. Call it Highlights."
2. Two kills with 9 s between them: "B: 1 clip, label 2 KILLS. The second clip shows both kills, so it replaces the first clip." Not chosen: "A: 2 clips, each with the label KILL. They share 21 s."
3. The highlights that are on when a user turns the feature on: "Multi-kill, Ace, Clutch. Kill and Death stay off until you turn them on (2 clicks)."
4. The cap at the start: "10 GB: about 500 clips".
5. A clip that goes over the cap: "It goes to the Recycle Bin. You can get it back, and the Recycle Bin grows with each match."

| # | Question | In the first screens | Answer |
|---|---|---|---|
| 1 | Is the word of the first screens the right word for the feature and its list? | A different word | `Highlights` (the owner) |
| 2 | 2 kills with 9 s between them: how many clips? | 2 clips `KILL` that share 21 s | 1 clip `2 KILLS` that replaces the first clip (the owner). The wait stays 4 s (the integrator). |
| 3 | Which kinds are on when you turn `Save highlights` on? | `Multi-kill`, `Ace`, `Clutch` on. `Kill` and `Death` off. | The same (the owner) |
| 4 | The default cap of the list | `5 GB`: about 250 clips | `10 GB`: about 500 clips (the owner) |
| 5 | What happens to a clip that expires? | Deleted, with no Recycle Bin | It goes to the Recycle Bin (the owner) |
| 6 | The main button on a card of the list `Highlights` | `Keep` (`Copy` is Ctrl+C and in the `More` menu) | `Keep` (the integrator) |
| 7 | Are the keys right? | K keeps. N goes to the next highlight. | K and N stay. H changes the list, because the word is `Highlights` (the integrator). |

Questions 8 to 10 come from the weak results of section 20.3. Each has one example.

| # | Question, with an example | Decision of the integrator | Not chosen |
|---|---|---|---|
| 8 | You kill 2 enemies with 25 s between them. The second clip shows kill 1 in its first second. | 2 clips: `KILL` and `2 KILLS`. The label counts each kill that the clip shows. | `Count from 0:05`: 2 clips `KILL`. A kill counts only if the clip shows 5 s or more before it. With `Kill` off, there is no clip. |
| 9 | `Kill` is on, and `Multi-kill` is off. You kill 2 enemies with 9 s between them. | `Each kill`: 2 clips `KILL` that share 21 s | 1 clip `KILL` for kill 1, and no clip for kill 2 |
| 10 | `Death` is on. You die, and you kill an enemy 18 s later. | `Keep DEATH`: 2 clips. `DEATH` shows 26 s before your death, and `KILL` shows the kill. No clip replaces a clip `DEATH`. | 1 clip `KILL` that shows 8 s before your death |
| 11 | The editor can show the lane `HIGHLIGHTS` and the row `HIGHLIGHT` of the subtitles (a color) on one screen. | Both words stay | `Rename the row`: the row of the subtitles gets a different word, for example `Pop color` |

### 20.17 Not in this version

| Left out | Reason |
|---|---|
| A clip for a round win or a match win | The owner did not choose it |
| One clip for one fight with a length that follows the fight | The owner chose the clip length of the settings |
| A setting for the wait, for the lead of a replace, or for the seconds after a highlight | The integrator decided: 4 s and 5 s, no setting. A setting adds a row that few users need. |
| A notification, a sound by default, an overlay, a counter of the kills | Rule 2 of the brief. Publishers forbid real-time help (research, section 7). |
| A row `Later` for a game whose detector does not exist yet | The list shows what works now |
| A count of the new clips since the last visit | The list is newest first, and the day headers show the last session at the top |
| A star in the list `Highlights` | `Keep` is the 1 way out of the list. 2 ways to protect a clip make the cap hard to explain. |
| A filter of the list by the kind of the highlight | The search finds a label (`ace`). The game list and the sort stay as they are. |
| A move or a delete of a mark in the editor | A mark is a fact of the recording, not an edit |
| A review screen after the match | The list `Highlights` with its day headers is that review |
| Highlights in the first run | `Save highlights` is off by default. The first run stays at 3 steps. |
| An item `Highlights on` in the tray menu | The brief: the state in one line. The switch is in the settings. |
| Screens that only Overwatch 2 needs | Not in this package. The design uses no part that only Valorant has. |
| A list of the replaced clips, or `Undo` for a replace | The new clip shows each highlight of the replaced clip |
| A view of the Recycle Bin in fn8, or a button that empties it | Windows has both |
| A second cap for the Recycle Bin | The owner chose the Recycle Bin with the fact that it grows with each match |

## 21. The PC check, the buffer health and the tray menu (WP-D16)

Status: approved by the owner, 2026-12-07 (form: look and the 13 words yes, the answers of section 21.16). Question 4 changed section 17: the window has the 3 cells `Off`, `Auto`, `On` of the tray, and the row `Follow games` is gone. WP-PC1 and WP-R3 built the engines. WP-U11 built these screens (section 21.18). The integrator read answer `b` (binding): the selected cell, in the window and in the tray, is `Status.buffer_mode`, the mode that the user selected. In `Auto` with a game that records, `Auto` stays selected; the status text and the icon show that it records.

The owner said: "making sure that the PC that function 8 is running on ensures that every software that is running or might be conflicting is informed to the user in some parts. So I can also check why my version is running and why my friend's one is not running well. Turning the buffer on and off also sometimes works, sometimes doesn't". And in a form: "It's just that the clipping is failing, I think we need to make sure that it is running. So maybe having some checks on that or validation ... Best would be to just have the tray icon open up the UI and that they're perfectly synced together ... right now the menu on the tray icon is like incredibly wide. I don't know why the title can only just be function eight".

The owner then chose in a form (2026-12-07):

1. The PC check looks for 5 groups: other recorders, a save key that a different program takes or a game that runs as administrator, overlays and sound mixers, the state of the PC, and anti-cheat software (information only).
2. Where: Settings (a section `PC check` with a list and `Run`), the first run, and the summary of the log export. No warning mark in the top bar.
3. When: at the start of the app and when a game starts.
4. The tray menu: the title `fn8` only, `Open fn8`, `Buffer` with `Off`, `Auto` and `On` in sync with the window, `Settings` opens the window, `Restart`, `Exit`.

If this section and sections 1 to 20 disagree, this section is correct.

The design in 9 lines:

1. Settings gets the section `PC check`: the row `Last run` with the button `Run`, the row `Found` with a count for each of the 3 levels, and the list of the findings.
2. A finding is 1 line: the mark of its level, the name, a detail of 30 characters or fewer, a help glyph with the fix, and 1 button or none.
3. The 3 levels are `Blocks`, `May affect` and `Info`. They differ by symbol and fill: an inverse triangle, an exclamation mark on mid gray, and an `i` in a frame. No hue.
4. The first run shows the check as the line `PC check` of step 1, with the findings below it. No finding stops `Next`.
5. A finding shows in these 2 places and in the log export. The top bar, the tray and the section list get no mark, no sound and no notification.
6. While the buffer is on and gets no video, the status of the top bar shows the waiting mark and `Restarting`, and the switch stays on `On`.
7. If the restart does not help, the status is the state Error with the reason (`No video`), and the library shows an info bar with `Retry` and `PC check`.
8. The tray menu has 9 items and no status text: `fn8`, `Open fn8`, `Buffer` with `Off`, `Auto` and `On`, `Settings`, `Restart`, `Exit`. The long text is in the tooltip of the icon.
9. The tray and the window show one state. One table (section 21.9) gives the icon, the tooltip, the bullet, the status and the switch for each state.

### 21.1 New words (the owner must say yes)

| # | Word | Where | Meaning |
|---|---|---|---|
| 1 | `PC check` | A section of Settings. A line of step 1 of the first run. A button of the info bar `No video`. | fn8 looks at this PC for programs and settings that can stop or slow the clips |
| 2 | `Last run`, `Run`, `Running` | The first row of the section, and its button | The time of the last check. `Run` starts a check now. `Running` shows while the check runs. |
| 3 | `Found` | The row above the list | What the last run found: one count for each level |
| 4 | `Blocks` | A level: the inverse triangle | fn8 cannot record, or cannot save a clip, until you fix this |
| 5 | `May affect` | A level: the exclamation mark on mid gray | Clips work. The item can cost FPS, sound, quality or a clip. |
| 6 | `Info` | A level: the `i` in a frame | A fact about this PC. No action is necessary. |
| 7 | `Nothing found`, `Checking` | The place of the list while it has no row | The last run found nothing. Or the first run of the check is in progress. |
| 8 | `3 found` | The line `PC check` of the first run | The count of the findings of the levels `Blocks` and `May affect` |
| 9 | `PC check failed` | An info bar of the section | The check did not run |
| 10 | `Restarting` | The status of the top bar | The buffer is on, no video arrived for 5 s, and fn8 restarts the buffer |
| 11 | `No video` | The status of the top bar in the state Error, and the title of an info bar | The restart did not help. The text is `Status.error` of the recorder: `No video` is the text of the mockups. |
| 12 | `Open fn8`, `Restart`, `Exit` | Items of the tray menu | Open the window. Start the recorder again. End the recorder and the window. |
| 13 | `Buffer` with `Off`, `Auto`, `On` | A group of 3 lines in the tray menu | The words of section 17 in a new place |

Words of sections 1 to 20 with a new place: `Open`, `Change key`, `Retry`, `Settings`.

Words that go away: `Save clip`, `Buffer on`, `Open library`, `Quit fn8` and the status line of the tray menu.

Text that comes from the engine is data: the name, the detail and the fix of each finding. The mockups show invented text for them.

### 21.2 Mockups

9 pages, each in dark and light (18 screenshots in `design/v2/screenshots/`). Each program, each number, each time and each path is invented: `build.py` reads no process list, no registry and no disk. The games and the programs are names that everybody knows.

| Mockup | Content |
|---|---|
| `settings-pc-check.html` | The section with 7 findings: 1 `Blocks`, 5 `May affect`, 1 `Info`. The tooltip of the first finding is open: it has the fix. A game records. |
| `settings-pc-check-clear.html` | The empty state: each count is 0, and the place of the list reads `Nothing found` |
| `settings-pc-check-running.html` | A run is in progress: the button reads `Running`, and the findings of the last run stay |
| `first-run-1-pc.html` | Step 1 of the first run with the line `PC check`: 3 findings, 1 of them `Blocks`. `Next` is on. |
| `first-run-1-pc-clear.html` | Step 1 when the check found nothing: 3 check marks |
| `buffer-restarting.html` | The library while the buffer is on and gets no video: `Restarting`, and the cell `On` stays selected |
| `buffer-no-video.html` | The restart did not help: the state Error with `No video`, the cell `On` stays selected (the mode that the user selected), and the info bar has `Retry` and `PC check` |
| `tray-menu.html` | A sheet: the menu in 4 states, each item, the table of section 21.9 with the real icons and the 3 cells, each click on the group `Buffer`, and the answer `b` of question 4 |
| `components-pc-check.html` | A sheet: the 3 levels, the row `Last run` in 4 states, the row `Found` with a list, with a long name and a long detail, with nothing found and before the first result, the tooltips, the info bar `PC check failed`, the line of the first run in 4 states (also with 7 findings: 5 show), the 3 top bars of the health, and the info bar `No video` |

`first-run-1.html` and `first-run-1-failed.html` did not change: they show step 1 of version 2, with 2 lines.

### 21.3 Terms, and the data of a finding

| Term | Meaning |
|---|---|
| Run | One pass of the PC check. fn8 starts a run at the start of the app and when a game starts. The user starts a run with `Run`. |
| Finding | One program, setting or fact that a run found |
| Level | How much a finding matters: `Blocks`, `May affect` or `Info` |
| Fix | One action that removes the finding, as 1 sentence |

The data is that of the brief of WP-PC1: the command `pc_check` gives `PcCheck { at_ms, findings }`, and a finding is `{ id, group, level, name, detail, fix }`. If WP-PC1 uses a different name, the name of WP-PC1 is correct.

| Field | Where it shows |
|---|---|
| `at_ms` | The time of the row `Last run` |
| `level`: `blocks`, `may_affect`, `info` | The mark of the line, the order of the list, the counts of the row `Found` |
| `name` | The name of the line: 22 characters or fewer |
| `detail` | The detail of the line: 30 characters or fewer |
| `fix` | The tooltip of the help glyph of the line |
| `id` | The button of the line (section 21.4). The first run uses it to hide the finding of the encoder (section 21.5). |
| `group` | Not on the screen. The name of the program says what it is. |

The order of a list: the level first (`Blocks`, `May affect`, `Info`). Inside a level, the order of the engine stays.

### 21.4 Settings > `PC check`

The section list has 10 sections. `PC check` is between `Subtitles` and `App`: the section App has the rows `Last F8` and `Logs`, so the 3 places for a diagnosis are together.

The section has 2 rows and the list, in this order.

**The row `Last run`.** From left to right:

| Part | Text | Name for a screen reader | `title` |
|---|---|---|---|
| Name | `Last run` | | |
| Help glyph | `?` | `Help: Last run` | |
| Time | The time of the last run (data), in the form of section 19.9: `21:30:04`, and `Sun 6 Dec · 23:58:10` for a different day | | |
| Button | `Run`. During a run: `Running`. | `Run PC check` | `Check this PC again now` |

The tooltip of the help glyph: `fn8 checks this PC when it starts and when a game starts, and it uses no network.`

| State | `data-pc-run` on the row | Time | Button |
|---|---|---|---|
| At rest | `idle` | The last run | `Run` |
| A run is in progress, and an older result exists | `running` | The last run | `Running`, with `aria-busy="true"` and `aria-disabled="true"`. A frame in the text color and the fill of a selected item. |
| The first run after the start of the app is in progress | `first` | None | `Running`, as above |

1. One run is in progress at a time. A click on `Running` does nothing.
2. `Run` and `Running` have the same width (80 px), so the time does not move when the word changes.
3. The button is not `disabled` during a run, because a disabled button loses the keyboard focus (as `Exporting`, section 19.4).
4. A run has no progress bar and no `Cancel`: it ends in 2 s or less (acceptance 2 of WP-PC1).
5. A run that fn8 starts by itself changes the section in the same way: the button reads `Running`, then the time and the list change. No snackbar, no sound and no notification show a result.
6. `Run` works while the recorder does not run and while a game records. The check uses no graphics card and no network.

**The row `Found`.** The name, a help glyph, and at the right 3 cells: one for each level, with the mark of the level, the count (data) and the word.

1. The 3 cells show at all times, in the order `Blocks`, `May affect`, `Info`. A level with the count 0 has the tertiary text color, and its mark is an empty frame with a gray symbol.
2. The words are the legend of the marks: no screen shows a mark of a level with no word for it.
3. The `title` of a cell gives the meaning: `Blocks: Clips fail until you fix this`, `May affect: This can cost FPS, sound or a clip`, `Info: No action is necessary`.
4. The tooltip of the help glyph says what fn8 looks for: `fn8 looks for other recorders, key conflicts, overlays, sound mixers, PC limits and anti-cheat software.`
5. Before the first result (`data-pc-found="first"`), the row shows no cell.
6. The cells are not buttons, and the list has no filter.

**The list.** One line of 36 px for each finding. From left to right:

| Part | Content | Rule |
|---|---|---|
| Mark | The mark of the level. Its name for a screen reader is the word of the level. | `Blocks`: inverse, a triangle. `May affect`: mid gray, an exclamation mark. `Info`: a frame, an `i`. |
| Name | `name` (data), in a column of 168 px. A finding of the level `Blocks` has a bold name. | 22 characters or fewer show whole. A longer name shows its first 21 characters and `…`. |
| Detail | `detail` (data), in the secondary text color, 12 px | 30 characters or fewer show whole. A longer detail shows its first 29 characters and `…`. |
| Help glyph | `?`, with the name `Help: ` and the name of the finding | The tooltip is `fix`. It opens below the glyph, right edges aligned (`help--end`). |
| Button | 1 button or none (the table below) | The button is after the help glyph in the Tab order |

1. When the line shows a short text, the `title` of the cell has the whole text, a screen reader gets the whole text as hidden text, and the short text is `aria-hidden` (as the path of section 19.4).
2. The line never cuts a text. Its widest content is 22 characters, 30 characters, the help glyph and a button of 96 px: that fits 640 px. It also fits the 480 px of the first run, where a line has no button.
3. The line has the hover fill of a row of the index. A click on the line does nothing: the help glyph and the button are its 2 controls.
4. The list does not scroll by itself. With many findings the pane scrolls, as in each other section. Thus no tooltip is cut.
5. A finding that a later run does not find goes away. The list has no history.
6. The list is not a live region. The row `Found` is not one either: a run by itself must not read text to the user in a game.

The buttons (a proposal). The app selects the button from the `id` of the finding:

| Finding | Button | Name for a screen reader | A click |
|---|---|---|---|
| A different program takes the save key | `Change key` | `Change save key` | Opens Settings > Save with the row `Key` in the state of `Change` (section 7.2, rule 5) |
| Windows records in the background (Xbox Game Bar) | `Open` | `Open Windows settings` | Opens Windows Settings > Gaming > Captures (`ms-settings:gaming-gamedvr`). The `title` names the page. |
| Each other finding | None | | |

fn8 changes nothing outside fn8: no button closes a program, and no button changes a setting of Windows or of a different program. A button opens the place where the user makes the change.

**The place of the list with no finding.** One line of 44 px:

| State | Mark | Text |
|---|---|---|
| The last run found nothing | Check | `Nothing found` |
| The first run after the start of the app is in progress | Waiting (3 squares, dashed frame) | `Checking` |

**A run that fails.** An info bar shows between the row `Last run` and the row `Found`: the error mark, the title `PC check failed`, a help glyph with the error text of the command, and `Retry`. The bar has `role="alert"`. The list keeps the result of the last good run. `Retry` and `Run` start a run, and the bar goes away then.

**Markup.**

```html
<div class="setting" data-pc-run="idle">
  <div class="setting-name"><span>Last run</span><!-- the help glyph of section 3.6 --></div>
  <div class="setting-control">
    <span class="dim" data-content>21:30:04</span>
    <button class="btn pc-run" type="button" aria-label="Run PC check" title="Check this PC again now">Run</button>
  </div>
</div>
<div class="pc-found" data-pc-found="done">
  <div class="game-head">
    <div class="setting-name"><span>Found</span><!-- the help glyph --></div>
    <div class="pc-levels" role="group" aria-label="Findings by level">
      <span class="pc-level" data-level="blocks" data-count="1" title="Blocks: Clips fail until you fix this">
        <span class="mark mark--inv" aria-hidden="true">…</span><span data-content>1</span><span>Blocks</span>
      </span>
      <!-- data-level="may-affect" with .mark--mid, then data-level="info" with .mark -->
    </div>
  </div>
  <ul class="pc-list" aria-label="Findings">
    <li class="pc-finding" data-level="may-affect">
      <span class="mark mark--mid" role="img" aria-label="May affect">…</span>
      <span class="pc-name" title="Xbox Game Bar" data-content>Xbox Game Bar</span>
      <span class="pc-detail" title="Background recording on" data-content>Background recording on</span>
      <!-- the help glyph, with the class help--end: the tooltip is the fix -->
      <button class="btn" type="button" aria-label="Open Windows settings" title="Open Windows Settings > Gaming > Captures">Open</button>
    </li>
  </ul>
</div>
```

### 21.5 First run: the line `PC check` of step 1

Step 1 (`Encoder`) is the step of the checks. It gets a third line, below `Recorder` and `Encoder`. The step list keeps 3 steps, and the status bar keeps `1/3`.

| State | `data-pc-line` | Mark of the line | Data | Then |
|---|---|---|---|---|
| The check runs for the first time | `running` | Waiting | | |
| No finding of the levels `Blocks` and `May affect` | `done` | Check | | The line looks as the line `Recorder` |
| 1 finding or more of those levels | `done` | The mark of the most severe finding | The count: `3 found` | A help glyph, the button `Run`, and the findings below the line |

1. The findings are the lines of section 21.4, in the box of the checks. A line has no button here: the tooltip gives the fix, and Settings > `PC check` has the buttons.
2. A finding of the level `Info` does not show here. Settings shows each finding.
3. The finding of the encoder does not show here: the line `Encoder` of the same step has it, with `Retry`.
4. **No finding stops the first run.** `Next` stays on, also with a finding of the level `Blocks`. Reason: the user fixes most findings outside fn8 or in a later step (the key in step 3, the folder in the settings), and a setup that does not continue gives the user no clips at all. Only the failed line `Encoder` turns `Next` off, as before. Question 3 asks the owner.
5. The help glyph of the line: `These programs or settings can stop or slow clips, and Settings > PC check shows them again.`
6. `Run` starts the check again, for a user who fixed a finding. During that run the line has the waiting mark, and the count and the findings stay.
7. The box shows the 5 most severe findings. The count is that of each finding of the 2 levels (`7 found`), and Settings > `PC check` shows each one. The box does not scroll, so no tooltip is cut.
8. `Skip` and `Finish` do not change. fn8 runs the check again at the start of the app, so a finding is in Settings after the first run.

### 21.6 The log export

The log export gets no screen and no new control. The row `Logs` and its tooltip (section 19.4) do not change.

WP-PC1 adds the section `PC check` to `summary.txt` and the file `pc_check.json` to the zip. The design asks for 2 things there (needs 13 and 14 of section 21.14): the summary uses the 3 words of the levels (`Blocks`, `May affect`, `Info`) and the order of the list, so that the summary of a friend reads as the screen of the owner. And the summary gives the count of the restarts of the buffer.

### 21.7 Buffer health: a buffer that is on and gets no video

WP-R3 adds a watchdog to the recorder: while the state is Buffering, it checks that video arrives. After 5 s with no video it restarts the buffer one time. If that does not help, the recorder goes to the state Error with a reason. The health is a part of `Status`. The names below are a proposal: the names of WP-R3 are correct.

| What the recorder reports | `data-state`, `data-health` on the status | Symbol | Text on the screen | `aria-label` and `title` | The selected cell |
|---|---|---|---|---|---|
| The buffer is on, and video arrives | `buffering`, no `data-health` | Frame with a square | `Valorant · 30 s · 20 MB` (no change) | `Buffering: Valorant, 30 s, 20 MB` (no change) | The mode (`Auto` or `On`) |
| The buffer is on, no video arrived for 5 s, and fn8 restarts the buffer | `buffering`, `restarting` | The waiting mark: 3 squares in a dashed frame | `Restarting` | `No video from Valorant for 5 s. fn8 restarts the buffer.` | The mode: it stays |
| The restart gave video | `buffering`, no `data-health` | Frame with a square | As the first row | As the first row | The mode |
| The restart did not help | `error`, `stalled` | Triangle | `Status.error` in bold, for example `No video` | `Error: No video from Valorant` | The mode: it stays |

Rules:

1. `Restarting` is the state "buffer on but not recording". The selected cell stays the mode that the user asked for, and the status says what fn8 does about it. The 2 parts disagree on purpose, and only in this state.
2. The waiting mark is the mark of each state in progress (section 3.5). The status has no frame with a square then, so no part of the top bar says that fn8 records.
3. The app shows each `Status` at once and keeps no timer. The recorder decides when 5 s are over and how long a restart can take.
4. A restart that helps shows no other sign: no snackbar, no info bar and no sound. The buffer starts empty then, and the log has the restart.
5. A press of the save key during `Restarting` gives the result that the row `Last F8` shows (section 19.7). The top bar does not change.
6. The desktop: `No video from the desktop for 5 s. fn8 restarts the buffer.` The text on the screen is the same.
7. The status has `role="status"`, so a screen reader reads `No video from Valorant for 5 s. fn8 restarts the buffer.` one time.
8. The same status shows for each restart of the buffer that fn8 starts by itself. If the app knows that the recorder program restarts (the item `Restart` of the tray, or the restart after an update of WP-R3), it shows `Restarting` in the place of `Not running` and `Start`. The build: the recorder sends no event before it ends, so the app shows `Restarting` (the waiting mark, no `data-state`, no selected cell) for 15 s after a recorder left with no `Exit`, then `Not running` and `Start`. A recorder that crashed also shows `Restarting` for these 15 s.

**The state Error after a restart that did not help.** The top bar is the state Error of section 3.3. The library shows this info bar (an addition to section 10.5):

| Mark | Title | Data | Tooltip | Buttons |
|---|---|---|---|---|
| Error | `Status.error`, for example `No video` | The game and the time: `Valorant · 21:44` | `Valorant gave no picture for 5 s and a restart did not help, so run the PC check.` | `Retry` (primary), `PC check` |

1. `Retry` sends `Request::SetBufferMode` with the mode of `Status.buffer_mode` (`On` if that mode is `Off`). In the state Error each request acts: it is the retry.
2. `PC check` opens Settings > `PC check` and starts a run. It takes the place of `Details` of the general error bar: the findings are the details that help here.
3. The bar goes away when the recorder leaves the state Error.
4. The recorder plays the error sound one time when the state Error starts, as for each error (`design/spec.md` section 4.1). A restart plays no sound.
5. If `Status` does not say that the error came from the watchdog, the library shows the general error bar with `Retry` and `Details`.

**Markup.**

```html
<div class="status" id="buffer-status" data-state="buffering" data-source="game" data-health="restarting" role="status"
     aria-label="No video from Valorant for 5 s. fn8 restarts the buffer." title="No video from Valorant for 5 s. fn8 restarts the buffer.">
  <span class="mark mark--wait" role="img" aria-label="Waiting">…</span><span>Restarting</span>
</div>
```

### 21.8 Tray: the menu, the clicks and the tooltips

The tray belongs to `fn8.exe`, and Windows draws its menu: the font, the colors and the bullet are those of Windows. `tray-menu.html` shows the items in the style of the app. This section replaces sections 4.2 and 4.3 of `design/spec.md` and the menu rows of section 17.7.

**Clicks on the icon.**

| Input | Result |
|---|---|
| Click | `Open fn8` |
| Double-click | `Open fn8` |
| Right-click | Opens the menu |

No click on the icon changes the buffer.

**The menu.**

| Order | Item | Kind | A click |
|---|---|---|---|
| 1 | `fn8` | The title. Gray. | None |
| 2 | The line of the highlights (section 20.9). Only while `Save highlights` is on. | Gray | None |
| 3 | Separator | | |
| 4 | `Open fn8` | The default item: Windows draws it bold | Starts `fn8-ui.exe`, or brings its window to the front. A window that was open shows the screen that it had. A new window opens on the library. |
| 5 | Separator | | |
| 6 | `Buffer` | The name of the group. Gray. | None |
| 7 | `Off` | A radio item | The table of the clicks, below |
| 8 | `Auto` | A radio item | |
| 9 | `On` | A radio item | |
| 10 | Separator | | |
| 11 | `Settings` | | Opens the window on Settings, on the section that was open last (`Clip` at first). It opens no file. |
| 12 | `Restart` | | Starts the recorder again. The window stays open. The buffer starts empty, in the state of a new start of fn8. No question. |
| 13 | `Exit` | | Ends the recorder and the window. No question. If the export queue has a job, the window follows rule 9 of section 15.8: it hides, the queue finishes, then the app ends. |

1. The menu has no status text. The widest item of the 9 has 8 characters (`Open fn8`, `Settings`), so the menu is as narrow as Windows permits. The state is in the icon and in its tooltip.
2. With `Save highlights` on, the line of the highlights is the widest item: `Highlights: no detection in Valorant` has 36 characters. Section 20.9 owns that line. A short form (`Highlights: Valorant`) is a point for the build of the highlights.
3. `Save clip` is gone: the save key does it, and the owner's list does not have it. `Open library` is `Open fn8` now.
4. The menu shows no error text. In the state Error the icon and the tooltip show it, and `Restart` is the action.

**The group `Buffer`.**

1. The bullet is the mode that the user selected (`Status.buffer_mode`): the selected cell of the top bar (section 17.4, and the table of section 21.9). It is not a setting that the tray keeps.
2. A click on a line selects that mode: `Request::SetBufferMode`, the request of a click on a cell of the window. The menu closes. The next menu shows the mode of the `Status` then.
3. Each line takes a click. A click on the line with the bullet changes nothing, and the recorder writes the reason in its log.

The clicks:

| State (the bullet) | A click on `Off` | A click on `Auto` | A click on `On` |
|---|---|---|---|
| `Auto` | `Off`: no game starts the buffer, until the user selects `Auto` or `On` | The bullet | `On`: fn8 records the desktop now |
| `Auto`, a game records | `Off`: the game stops, and no game starts the buffer | The bullet | `On`: the game records, and the desktop after it |
| `On`, the desktop | `Off`: the recording stops | `Auto`: the recording stops, and the next game starts it | The bullet |
| `Off` | The bullet | `Auto`: the next game starts the buffer, and a game that has focus starts it at once | `On`: fn8 records now |

4. `Auto` and `On` after `Off` record the game that `Off` stopped while it runs, also when the window of fn8 or the taskbar has the focus.
5. In the states Saving, `Restarting` and Error the bullet stays at the mode that the user selected.

**The tooltips of the icon.** Additions to `design/spec.md` section 4.1 and to section 17.7. Each tooltip has 127 characters or fewer, and fn8 cuts the name of the game, not the end of the text.

| State | Icon | Tooltip |
|---|---|---|
| `Auto` | Auto | `fn8: auto, waits for a game` (no change) |
| `On`, a game | Buffering | `fn8: buffering Valorant, 30 s, 20 MB` (no change). Section 20.9 adds the state of the highlights. |
| `On`, the desktop | Buffering | `fn8: buffering the desktop, 30 s, 20 MB` (no change) |
| `Off` | Off | `fn8: off` (no change) |
| Saving | Saving, for 1 s | `fn8: saving clip` (no change) |
| No video, fn8 restarts the buffer | Buffering | `fn8: no video from Valorant, restarting` |
| Error after a restart that did not help | Error | `fn8: ` and `Status.error` with the game, for example `fn8: No video from Valorant` |

1. No icon is new. During `Restarting` the icon of Buffering stays: the restart is short, and an icon that changes 2 times in a few seconds is a flash. Only the tooltip changes.
2. The icon of Error shows from the moment that the restart did not help.

### 21.9 One state in the tray and in the window

The owner: "perfectly synced together". The tray and the window read the same `Status`, and neither keeps a state of its own. This table is the contract. `tray-menu.html` shows it with the real icons.

| `Status` | Tray icon | Bullet of the menu | Status of the top bar | The 3 cells of the top bar |
|---|---|---|---|---|
| `off`, mode `auto` | Auto | `Auto` | 4 corners, `Auto` | `Off [Auto] On` |
| `buffering`, a game, mode `auto` | Buffering | `Auto` | Frame with a square, `Valorant · 30 s · 20 MB` | `Off [Auto] On` |
| `buffering`, a game, mode `on` | Buffering | `On` | Frame with a square, `Valorant · 30 s · 20 MB` | `Off Auto [On]` |
| `buffering`, the desktop, mode `on` | Buffering | `On` | Frame with a square, the tag `Desktop`, `30 s · 20 MB` | `Off Auto [On]` |
| `buffering`, the desktop, mode `auto` (`Desktop` on) | Buffering | `Auto` | Frame with a square, the tag `Desktop`, `30 s · 20 MB` | `Off [Auto] On` |
| `off`, mode `off` | Off | `Off` | Empty frame, `Off` | `[Off] Auto On` |
| `saving` | Saving | The mode | Square with an arrow, `Saving` | The mode |
| `buffering`, the buffer restarts | Buffering | The mode | Waiting mark, `Restarting` | The mode |
| `error` | Error | The mode | Triangle, `Status.error` | The mode |

The brackets show the selected cell. The tooltips are those of section 21.8.

1. A change that starts in one place shows in the other place in 1 s or less. The window gets the event `status`. The tray builds its menu from the current `Status` each time that it opens, and it sets its icon at each change.
2. The window does not guess the next state after a click (section 17.4, rule 6), and the tray does not either: both wait for the `Status`.
3. A request that changes nothing must not look as a change. The recorder answers with the `Status` that is true then, and it logs the reason (item 3 of WP-R3).
4. A test for the build: the menu model of the tray and the top bar of the window get the same `Status` fixtures, and each fixture must give its row of this table in both. The build: `crates/fn8/src/control.rs` test `the_table_of_section_21_9_selects_the_same_cell_in_the_tray_and_the_window` writes 10 rows to `ui/src/lib/fixtures/buffer_table.json` with the bullet of the tray, and `ui/src/lib/buffer.test.ts` gives each row to the top bar, which must select the same cell and show the status of its row.

### 21.10 Text, tooltips and names for a screen reader

| Place | Text |
|---|---|
| Section list | `PC check` |
| Row `Last run` | `Last run`, `Run`, `Running` |
| Row `Found` | `Found`, `Blocks`, `May affect`, `Info` |
| The place of the list | `Nothing found`, `Checking` |
| Buttons of a finding | `Change key`, `Open` |
| Info bar of the section | `PC check failed`, `Retry` |
| First run, step 1 | `PC check`, `Run`, and the count as data: `3 found` |
| Top bar | `Restarting` |
| Info bar of the library | `Status.error` (for example `No video`), `Retry`, `PC check` |
| Tray menu | `fn8`, `Open fn8`, `Buffer`, `Off`, `Auto`, `On`, `Settings`, `Restart`, `Exit` |

| Tooltip | Text |
|---|---|
| `Last run` | `fn8 checks this PC when it starts and when a game starts, and it uses no network.` |
| `Found` | `fn8 looks for other recorders, key conflicts, overlays, sound mixers, PC limits and anti-cheat software.` |
| A finding | The `fix` of the engine: 1 sentence of 20 words or fewer. The mockups show 9 invented examples. |
| `PC check failed` | The error text of the command |
| The line `PC check` of the first run | `These programs or settings can stop or slow clips, and Settings > PC check shows them again.` |
| The info bar `No video` | `Valorant gave no picture for 5 s and a restart did not help, so run the PC check.` The name is that of the game, or `The desktop`. |

| Element | Name or attribute |
|---|---|
| Help glyphs | `Help: Last run`, `Help: Found`, `Help: PC check`, and `Help: ` with the name of a finding or the title of an info bar |
| `Run`, `Running` | `Run PC check`. During a run: `aria-busy="true"` and `aria-disabled="true"`. |
| The counts of the row `Found` | A group with the name `Findings by level`. Each cell reads its count and its word. The marks are `aria-hidden` there. |
| The list | A list with the name `Findings` |
| The mark of a finding | `Blocks`, `May affect` or `Info` |
| A short name or detail | The whole text as hidden text, and in the `title` |
| `Change key`, `Open` | `Change save key`, `Open Windows settings` |
| The status `Restarting` | `No video from Valorant for 5 s. fn8 restarts the buffer.` |
| The lines of the group `Buffer` in the tray | Radio items of the menu of Windows: a screen reader reads the word and if it has the bullet |

Each tooltip is 1 sentence of 20 words or fewer. Each label has 1 or 2 words. Each visible text that is not data has 2 words or fewer.

Formats (additions to section 3.7):

| Value | Rule | Example |
|---|---|---|
| Name of a finding | 22 characters or fewer: whole. Longer: the first 21 characters and `…`. | `The Elder Scrolls V: …` |
| Detail of a finding | 30 characters or fewer: whole. Longer: the first 29 characters and `…`. | `Exclusive fullscreen on monit…` |
| Time of a run | The form of the time of a press (section 19.9) | `21:30:04`, `Sun 6 Dec · 23:58:10` |
| Count of the first run | The number and `found` | `3 found` |

### 21.11 Keys

1. No key is new. A run is a rare action, and the Keys list of the settings does not change.
2. The Tab order of the section: the help glyph of `Last run`, `Run`, the help glyph of `Found`, then for each finding its help glyph and its button.
3. Step 1 of the first run: the help glyph of the line `PC check`, `Run`, the help glyph of each finding, then `Skip` and `Next`. Enter still presses `Next`.
4. The tray menu has the keys of each menu of Windows: the arrow keys, Enter and Esc.

### 21.12 States with no color (additions to section 9)

| State | Signal |
|---|---|
| A finding of the level `Blocks` | The inverse mark with a triangle, and a bold name |
| A finding of the level `May affect` | The mid gray mark with an exclamation mark |
| A finding of the level `Info` | The mark with a frame and an `i` |
| A level with no finding | The count 0, the tertiary text color, and an empty frame as the mark |
| A run is in progress | The word `Running`, a frame in the text color, the lighter fill |
| Nothing found | The check mark and `Nothing found` |
| The buffer is on and gets no video | The waiting mark (a dashed frame) and `Restarting`, next to the inverse cell `On` |
| The restart did not help | The triangle, the reason in bold, and the info bar with a frame in the text color |
| The state of the tray menu | The bullet, and the icon |

### 21.13 Styles and checks

1. The styles are at the end of `design/v2/components.css` (section "PC check, buffer health"): 17 rules, tokens only, no radius, no color literal. The UI package copies them to `ui/src/styles/components.css`.
2. The new classes: `.pc-run`, `.pc-levels`, `.pc-level`, `.pc-finding`, `.pc-name`, `.pc-detail`, `.pc-empty`, `.pc-sub`. The row `Found` uses `.game-head` of the index.
3. No token and no symbol is new. `tokens.css` did not change. The 3 marks of the levels are the marks of the info bars (section 3.9).
4. `data-pc-run`, `data-pc-found`, `data-level`, `data-pc-line` and `data-health` are the only places for these states.
5. The picture of the tray menu on the sheet uses `.menu` and inline styles: the tray menu is not a part of `components.css`.
6. `build.py`: the new functions are in one block at its end. WP-U11 changed the top bar of the pages of sections 17 to 21 to the 3 cells (`buffer_cells`); the output of each older page is the same as before.

Checks (additions to section 12):

| Check | Fails when |
|---|---|
| css | The rules of this section in `components.css` have a radius other than 0, a radius token or a color literal |
| mockups: overflow | A line of a finding, its name, its detail, the counts of the row `Found` or the place of an empty list cuts off its content |
| mockups: pc check | A finding has no level, a mark that is not that of its level, more than 1 button, a button with no name, or not exactly 1 help glyph. A name shows more than 22 characters or a detail more than 30, is not the output of the rule of section 21.4 for its `title`, or has no `title`. A short text has no whole text for a screen reader. A list has no name, has no finding, or does not have the most severe level first. The row `Found` does not have 1 count for each level in their order, a count is not that of its list, or a cell has the wrong word. The place of the list reads `Nothing found` with a finding, or reads nothing with no finding. Before the first result the row shows a count or a finding, or the place does not read `Checking`. The row `Last run` has no state, not exactly 1 button `Run` with the name `Run PC check`, a button that reads `Running` or is busy while no run is in progress, a busy button that is `disabled`, a time before the first result, no time after it, a time in a different form, or a tooltip that does not say `no network`. The line `PC check` of the first run does not have the mark of its most severe finding, has a wrong count, shows more than 5 findings, shows a finding of the level `Info` or a finding with a button, or `Next` is off while no line failed. A status reads `Restarting` or has the waiting mark with no `data-health`. A status with `data-health="restarting"` does not have the state buffering, the waiting mark, the word `Restarting`, and a name that says `no video` and `restarts`. A status with `data-health="stalled"` does not have the state error and a name that starts with `Error: `. The tray menu does not have its 9 items in their order, has the line of the highlights in a place other than line 2, does not have 3 lines in the group `Buffer`, has more or fewer than 1 bullet, has the bullet at a line other than its state, or has a gray line with the bullet. |

The checks `mockups: buffer` (section 17.12) and the limit of 127 characters for a tooltip of the tray (section 20.14) apply to the new pages with no change.

The self-test had 248 cases at the approval. With the 3 cells of WP-U11 it has 252 (the check `mockups: buffer` has 16 cases, section 17.12). `ui/scripts/design-check.ts` has the same rule `pc check` with 23 bad inputs on the app (WP-U11).

`check.py` reports 139 pages and 278 renders (WP-U11: `buffer-on.html` is new, `settings-capture-follow.html` and `settings-capture-follow-off.html` are gone).

### 21.14 Decisions that the integrator must know

The names in this section are those of the briefs of WP-PC1 (`pc_check`, `PcCheck`, the event `pc_check`, the fields of a finding) and of WP-R3 (the health in `Status`, the tray commands). If a package uses a different name, the name of the package is correct.

| Control | Command or request (proposal) | Returns |
|---|---|---|
| The section when it opens, the line of the first run | `pc_check`, or the result that the app has from the last event `pc_check` | `at_ms` and the findings |
| `Run`, `Retry` of the section, `PC check` of the info bar | `pc_check` | The same |
| `Change key` | No command: the app opens Settings > Save | |
| `Open` of a finding | A command that opens one fixed address of the Windows settings (new) | Nothing |
| The status `Restarting`, the info bar `No video` | No command: the health in `Status` (the command `get_status` and the event `status`) | |
| `Retry` of the info bar, the lines `Off`, `Auto`, `On` of the tray, the 3 cells of the window | `Request::SetBufferMode` (the command `set_buffer_mode`) | The `Status` after the request |

What the screens need from the engines. The design works without each of them, with the limit that the row gives.

| # | Need | Package | Without it |
|---|---|---|---|
| 1 | `name` is the name that the user knows (`OBS`, `Xbox Game Bar`, the name of the game), not the name of a file, and has 22 characters or fewer | WP-PC1 | The line shows 21 characters and `…` |
| 2 | `detail` has 30 characters or fewer and is not a sentence: a fact, a middle dot, a number (`On · 1 encoder session`) | WP-PC1 | The line shows 29 characters and `…`, and the user reads the whole text in the `title` |
| 3 | `fix` is 1 sentence of 20 words or fewer with 1 action | WP-PC1 | A long tooltip. The tooltip is 280 px wide, so 3 sentences cover 4 lines of the list. |
| 4 | `level` is `blocks` only if fn8 cannot record or cannot save a clip while the finding is there | WP-PC1 | The inverse mark shows for a finding that costs nothing, and the user stops reading it |
| 5 | `id` is the same for the same kind of finding in each run, and the list of the ids is in the report of WP-PC1 | WP-PC1 | No button in a line. The first run shows the finding of the encoder below the line `Encoder` too. |
| 6 | A run ends in 2 s or less (acceptance 2 of WP-PC1) | WP-PC1 | The button needs a progress bar and `Cancel`. This design has none. |
| 7 | The event `pc_check` comes after each run that fn8 starts by itself, with the result | WP-PC1 | The open section shows the old result until a click on `Run` |
| 8 | A run that fails gives an error with a text | WP-PC1 | The info bar has no tooltip |
| 9 | `Status` says that the buffer restarts, from the moment that the watchdog sees no video until the restart gives video or fails | WP-R3 | The top bar shows `Valorant · 30 s · 20 MB` while nothing records. That is the case of the owner. |
| 10 | After a restart that did not help, `Status.error` is a reason of 24 characters or fewer (`No video`), and `Status` says that the error came from the watchdog | WP-R3 | A long reason pushes the tabs. The library shows the general error bar with `Details` and no `PC check`. |
| 11 | A request for an `Off` that fn8 can go to from `Auto` and from the desktop: no game starts the buffer until the user selects `Auto` or `On` | WP-R3 | The line `Off` of the tray is gray in the states `Auto` and `On` with the desktop |
| 12 | A request for `Auto` from `Off`: fn8 follows the games again at once | WP-R3 | The line `Auto` of the tray is gray in the state `Off` |
| 13 | `summary.txt` of the log export uses the words `Blocks`, `May affect` and `Info` and the order of the list | WP-PC1 | The summary of a friend and the screen of the owner use different words for the same finding |
| 14 | `summary.txt` gives the count of the restarts of the buffer since the recorder started | WP-R3 | A buffer that restarts each minute looks good on each screen |
| 15 | The tooltips of section 21.8, and no icon change during a restart of the buffer | WP-R3 | The tray says `buffering` while nothing records |

More decisions:

1. **The tray has 3 lines and the window has 2 cells.** Both are choices of the owner: the 2 cells on 2026-12-06 (section 17.14, question 2), the 3 lines on 2026-12-07. They show the same state at all times (section 21.9). They do not offer the same clicks: needs 11 and 12 give the tray 3 clicks that the window does not have. Answer B of question 4 makes them one control: `Off`, `Auto` and `On` are then values that the user selects in both places, the first cell of the switch never changes its word, and the row `Follow games` has no job. B needs the same new requests as needs 11 and 12, a change of the built top bar switch, and a change of section 17. This design recommends B if the owner accepts that cost, because one control with one meaning is what "perfectly synced" asks for. WP-R3 builds the tray now, so the answer to question 4 is the first thing to get.
2. Section 17.15 left out the 3 cells because the engine had 1 request. Needs 11 and 12 are that request.
3. A click on the tray icon opens the window now (item 7 of WP-R3). `design/spec.md` section 4.2 opened the menu with a click.
4. The level of a finding is a decision of WP-PC1. The mockups show a game that runs as administrator as `Blocks` and a key that a different program takes as `May affect`: fn8 still sees the key through Raw Input, and the other program acts on it too.
5. The older info bars `F8 clash` and `No key` of Settings > Save (section 10.5) say what 2 findings say. They stay: they show after an action of the user in that section. The UI package can take their data from the PC check.
6. The first run shows the check of the start of the app. No game runs then, so the findings about a game (administrator, fullscreen mode) do not show there.
7. The owner did not choose a mark in the top bar. So a finding of the level `Blocks` that comes when a game starts shows only in Settings > `PC check`, and the row `Last F8` shows its effect. The info bar `No video` is the 1 place that sends the user to the PC check.
8. The tooltip of the info bar `No video` names the PC check as the next step. Nobody measured how often a finding explains a buffer with no video.
9. The `Open` button of a finding opens a window of Windows. That is a click of the user, not an action of fn8 by itself.
10. The names, the details and the fixes of the mockups are invented. The numbers (22 and 30 characters) come from the widths of the 2 places, not from real findings.
11. Section 4 of this document changes: the menu and the clicks are those of section 21.8. WP-R3 changes the same lines for the build. If the 2 texts differ, the integrator decides.
12. Nobody used this design with a real check, a real recorder or a real tray. The mockups are static. The owner must accept the look.

### 21.15 The shortest paths

| Task | Steps |
|---|---|
| See what can stop the clips on this PC | `Settings`, `PC check`. 0 more clicks. |
| Check again after a fix | `Settings`, `PC check`, `Run` |
| Compare with the PC of a friend | Both: `Settings`, `App`, `Export`. The summary of each zip has the section `PC check`. |
| Know if the buffer records now | The status of the top bar, or the tooltip of the tray icon. 0 clicks. |
| Start a buffer that gets no video | `Retry` in the info bar, or `Restart` in the tray menu |
| Turn the buffer off from the tray | Right-click on the icon, `Off` |
| Open the settings from the tray | Right-click on the icon, `Settings` |

### 21.16 Questions for the owner

The owner answered all 5 in a form (2026-12-07). 1: yes. 2: a line of step 1. 3: a `Blocks` finding shows, and `Next` stays on. 4: `b`, the same 3 cells `Off`, `Auto`, `On` in the window and in the tray, and the row `Follow games` goes away. 5: one list, the most severe finding first.

| # | Question | In the mockups | The other answers |
|---|---|---|---|
| 1 | Are the 13 words of section 21.1 good? | `PC check`, `Last run`, `Run`, `Found`, `Blocks`, `May affect`, `Info`, `Nothing found`, `Restarting`, `No video`, `Open fn8`, `Restart`, `Exit` | A different word for one of them |
| 2 | Where does the PC check show in the first run? | A: a line of step 1, with the findings below it. No more clicks. | `b`: a step of its own (4 steps: `Encoder`, `PC`, `Limit`, `Key`) |
| 3 | What does a `Blocks` finding do in the first run? | A: it shows, and `Next` stays on | `b`: `Next` is off until a run finds no `Blocks` finding. `Skip` still works. |
| 4 | The tray has `Off`, `Auto`, `On`. The window has 2 cells. Which do you want? | A: as they are. Both show the same state. In some states a line of the tray is gray. | `b`: the window gets the same 3 cells, and you select `Off`, `Auto` or `On` in both places (the row `Follow games` goes away). `c`: the tray shows the 2 cells of the window. |
| 5 | How does the list show the findings? | A: one list, the most severe finding first | `b`: 5 groups with a head for each (`Recorders`, `Key`, `Overlays`, `PC`, `Anti-cheat`), and a check mark for a group with no finding |

### 21.17 Not in this version

| Left out | Reason |
|---|---|
| A mark for a finding in the top bar, in the section list or on the tray icon | The owner did not choose the mark in the top bar |
| A notification, a snackbar or a sound when a run finds something | Nothing visible or audible while a game runs. The user opens the section. |
| A button that closes a program or changes a setting of Windows | fn8 changes nothing outside fn8. A button opens the place. |
| `Ignore` for a finding | Each choice is 1 more control and a list to keep. A finding of the level `Info` asks for no action. |
| The group of a finding on the screen, or a filter | The name says what the program is. Question 5 asks the owner. |
| A history of the runs | The log export has the result of the last run |
| A progress bar and `Cancel` for a run | A run ends in 2 s or less |
| A key for `Run` | A rare action |
| A screen for the summary of the log export | The owner chose the engine only |
| The PC check as a step of its own in the first run | A step with nothing found is a click with no value. Question 2 asks the owner. |
| A count of the restarts on a screen | The log summary has it (need 14). A screen shows what is true now. |
| An icon of its own for `Restarting` in the tray | 5 icons are enough. The restart is short. |
| The item `Save clip` in the tray menu | The save key does it. The list of the owner does not have it. |
| A status line or an error line in the tray menu | The owner: the menu is too wide. The tooltip has the text. |
| A question before `Restart` and `Exit` | One click in an open menu is a clear choice. `Restart` costs the buffer of 30 s. |

### 21.18 The build (WP-U11)

1. Settings > `PC check` (between `Subtitles` and `App`, address `#/settings/pc-check`), the line `PC check` of the first run, the status `Restarting` and the info bar `No video` are built as sections 21.4, 21.5 and 21.7 give them. The list logic is in `ui/src/lib/pc_check.ts` (order, counts, short texts, buttons, the line of the first run); the list is `ui/src/lib/components/PcFindings.svelte`.
2. The app reads the last result with `last_pc_check` at its start and then takes each event `pc_check`. `Run`, `Retry` and `PC check` of the info bar call `pc_check`. A run that fn8 starts by itself shows no `Running`: the engine sends no event when a run starts, only when it ends (need 7).
3. The buttons of a finding (by its `id`): `save_key_taken` gets `Change key` (it opens `#/settings/save/change`, the row `Key` in the state of `Change`), `xbox_game_bar` gets `Open` (the new command `open_windows_settings(page)` with the fixed list `WindowsSettingsPage`: `gaming_captures` is `ms-settings:gaming-gamedvr`). The first run hides the finding `encoder`.
4. The 3 cells of section 17.4 replace the switch with 2 cells. The tray and the window show `Status.buffer_mode`; `bun test` checks the table of section 21.9 against the fixture of the Rust test (rule 4 of section 21.9).
5. `Settings` of the tray (`--screen settings`, the address `#/settings`) and Ctrl+, open the section that was open last (`Clip` at first): the app keeps it in the local storage of the window.
6. The mock (`bun run dev:mock`) has the scenarios `buffer-on`, `buffer-restarting`, `buffer-no-video`, `pc-check-clear`, `pc-check-running`, `pc-check-first`, `pc-check-failed`, `pc-check-long`, `first-run-pc` and `first-run-pc-clear`. `bun run design-check` renders each state next to its mockup.
7. Not proven: nobody used the build with a real recorder, a real tray or a real PC check. The owner tests a package.

## 22. Several speakers: the workspace `Subtitles`, a lane for each speaker, 2 lines at the same time (WP-D17)

Status: approved by the owner, 2026-12-07 (form: look and the 15 words yes, the answers of section 22.19). Built: WP-SB4 (the engine) and WP-U12 (the screens, section 22.21). The names of the data in this section were a proposal: the names of the engine are in section 22.21.

The owner said (2026-12-07): "the subtitles track must include editing for multiple speakers. discord may have more than one (edge case in parties), up to 5 or 6 (considering overwatch) -> and own subs. the UI might get messy, so it would be useful if we optimize the 'workspace'".

The owner then chose in a form (2026-12-07):

1. Split: fn8 splits the voices by itself, then the owner fixes the wrong lines by hand.
2. Names: `Speaker 1`, `Speaker 2` and so on. The owner can change each name. fn8 remembers a voice, so the name comes back in the next clip. The voice prints stay on this PC.
3. On the video: a text color for each speaker (each color can change), a speaker can be hidden (for example to show only the lines of the owner), and 2 lines show when 2 people speak at the same time. No name is before a line.
4. The workspace, 4 parts: a workspace `Subtitles` in which the timeline shows the speaker lanes, and the video and the sound lanes fold to one thin row. One lane for each speaker, and a speaker with no lines is hidden. Each lane folds and unfolds, and fn8 remembers the layout. The list of the lines has a filter for a speaker, and the keys 1 to 7 move a line to a speaker.
5. This replaces the choice of 2026-12-06 "no speaker labels" (section 18.20).

Facts: fn8 records Discord as 1 mixed track, and the microphone as its own track. Thus each line of the `Mic` track is a line of the owner, and fn8 must split the `Discord` track by voice. fn8 cannot read the names in Discord. A party in Overwatch 2 has 5 or 6 voices. Thus a clip has 7 speakers at most: the owner and 6 voices.

If this section and sections 1 to 21 disagree, this section is correct. Section 22.17 lists each rule of sections 6, 10 and 18 that this section changes.

The design in 10 lines:

1. The tab `Subtitles` of the right panel is the workspace. The key U opens it and leaves it (section 18.4). There is no new screen and no new button for it.
2. In the workspace, the timeline has one lane for each speaker, 24 px high. The video and the sound lanes are 1 thin row of 20 px. With 7 speakers the timeline is 232 px high: that is 20 px less than the timeline of section 18 with its 1 subtitle lane.
3. A speaker is a number from 1 to 7, a name and a lane. The number is the key that moves a line to that speaker. The owner is speaker 1, with the name `You`.
4. The tools row of the workspace has the actions of the selected line: `Split`, `Join`, `Remove`, and one cell for each speaker. Thus the panel has more room for the lines.
5. The head of a lane has the number, the name (Enter changes it), a toggle that hides the speaker on the video, and a button that unfolds the lane. An unfolded lane shows the voice below its bars.
6. The panel shows the speaker of the selection: the name, the color, and the mark of a voice that fn8 recognized, with the button `Not Mira`.
7. The color of a speaker is the color of its lines on the video. It is content of the video: a hue shows on the picture and in the swatches of the speaker. Each lane, each list and each mark is gray.
8. When 2 speakers speak at the same time, the picture shows 2 lines, one above the other. A line does not move while it shows.
9. fn8 keeps a voice print for each speaker with a name, on this PC. Settings > Subtitles has the switch `Remember voices` and the list `Voices` with `Remove`.
10. A line whose speaker fn8 is not sure of has a dashed bar and a dashed number. The filter `Unsure` shows these lines, so the owner can check them first.

### 22.1 New words (the owner must say yes)

| # | Word | Where | Meaning |
|---|---|---|---|
| 1 | `SPEAKERS`, `SPEAKER` | Head of the first row of the timeline, with the count. Label of the cells in the tools row. Label of the speaker in the panel. | A person who speaks in the clip |
| 2 | `You` | Name of speaker 1 | The owner: the voice of the `Mic` track |
| 3 | `Speaker 2` to `Speaker 7` | Name of a speaker with no name | The form of the owner: `Speaker 1, 2, ...` |
| 4 | `New` | Button after the cells in the tools row | The selected line goes to a new speaker |
| 5 | `Hide`, `Show`, `Show only` | `More` menu of a speaker. `Hide` is also the name of the toggle of a lane (`Hide Mira`). | The lines of the speaker do not show on the video. `Show only`: only this speaker shows. |
| 6 | `Merge into`, `Merged` | `More` menu of a speaker, and the snackbar | 2 speakers become 1, because fn8 found one voice 2 times |
| 7 | `Recognized`, `Not Mira` | Row of the speaker in the panel | fn8 took the name from a voice that it remembers. The button says that the name is wrong: it has the name of the speaker. |
| 8 | `All`, `Unsure` | Filter of the list of the lines | Each line. The lines whose speaker fn8 is not sure of. |
| 9 | `Split voices`, `Splitting voices`, `Not split` | `More` menu of the lines and button of an info bar. Label of the job. Title of the info bar. | fn8 finds the speaker of each line of the `Discord` track |
| 10 | `Speaker limit` | Info bar | fn8 found more than 7 voices |
| 11 | `Voice model` | Row of Settings > Subtitles, and an info bar | The file that finds who speaks |
| 12 | `Remember voices`, `Voices`, `No voices`, `Remove all` | Settings > Subtitles | The switch, the list, the empty list, and the item of its `More` menu |
| 13 | `Voice removed`, `Voices removed` | Snackbars | Section 22.13 |
| 14 | `SUBTITLES` | Cell of the status bar in the workspace (section 3.4 has `EDITOR`) | The workspace is on |
| 15 | `3 tracks` | Data in the thin row `VIDEO` | The sound lanes that the row folds |

No word of sections 1 to 21 goes away. 2 words get a second use: `Hide` and `Show` did not exist, but `Split` now has 3 uses (the clip with S, a line with Shift+Enter, and `Split voices`). `Highlight` stays the row of the style (section 18.1).

### 22.2 Mockups

21 pages, each in dark and light (42 screenshots in `design/v2/screenshots/`). Each name, each word, each time and each color is invented: `build.py` reads no sound and runs no model. The user is Sam. The clip `Team wipe` (Overwatch 2, 30 s, 18.6 MB of 20 MB) has 22 lines of 7 speakers: `You`, `Mira` and `Jonas` (fn8 recognized both voices), `Speaker 4`, `Kai` (a name that the user typed in this clip), `Speaker 6` and `Speaker 7`. Lines of 2 speakers overlap 5 times. The playhead is at 0:09.8, in line 7 (`pull them in, pull them in`, Mira) and in line 8 (`I am going in`, the owner).

| Mockup | Content |
|---|---|
| `editor-speakers.html` | The workspace with 7 speakers: 7 folded lanes, the thin row `VIDEO`, the tools row of the line, the speaker `Mira` in the panel, 2 lines on the picture |
| `editor-speakers-2.html` | 2 speakers: the owner and the 1 voice that the split found in the `Discord` track (the clip `Flick` of section 18) |
| `editor-speakers-1.html` | 1 speaker: a clip with a `Game` track and a `Mic` track. No filter, and the cells are `1` and `New`. |
| `editor-speakers-rename.html` | The user types `Le` in the lane of speaker 4, and fn8 shows the voice `Lena` that it remembers |
| `editor-speakers-menu.html` | The `More` menu of speaker 7, and the open list of `Merge into` with the pointer on `Mira` |
| `editor-speakers-move.html` | A drag of line 20 from the lane of speaker 7 to the lane of Jonas: an outline at the old place, a frame around the lane, the bar in the lane |
| `editor-speakers-hidden.html` | `Show only` on the owner: 6 hidden speakers with an inverse toggle and dashed bars, and the picture shows 1 line |
| `editor-speakers-pop.html` | 2 lines at the same time in the style `Word pop`: 2 groups of words, each in the color of its speaker, each with 1 current word |
| `editor-speakers-unfold.html` | The lane of Mira is unfolded: `4 lines`, `Discord`, and the voice below the bars. The timeline is 252 px high. |
| `editor-speakers-clip.html` | The video and the sound lanes are unfolded in the workspace. The timeline is 400 px high, and the player keeps 184 px. |
| `editor-speakers-filter.html` | The list shows the 4 lines of Mira (`4/22`), and the list of the filter is open |
| `editor-speakers-limit.html` | fn8 found 9 voices: the info bar `Speaker limit`, 4 lines that are not sure, and the filter `Unsure` |
| `editor-speakers-mix.html` | An old clip with one `Mix` track: 3 speakers, the tag `MIX`, and fn8 recognized the voice of the owner |
| `editor-speakers-not-split.html` | Subtitles that an older fn8 version made: the info bar `Not split` with `Split voices` |
| `editor-speakers-keys.html` | The Keys list of the workspace |
| `editor-speakers-export.html` | The tab `Export` of the same clip: the timeline of section 6, and 5 pairs of bars of half the height in the subtitle lane |
| `editor-speakers-running.html` | The second part of the subtitles job: `SPLITTING VOICES`, `84%`, `Cancel` |
| `editor-speakers-wheel.html` | The color wheel of Mira is open (section 22.19, question 3): the wheel, the preview square, the value and `Done`. Only the cells of the wheel and the preview square have a hue. |
| `settings-subtitles-voices.html` | Settings > Subtitles: `Voice model` on the disk, `Remember voices` on, and 5 voices |
| `settings-subtitles-voices-empty.html` | No voice model (`36.6 MB`, `Download`) and `No voices` |
| `components-speakers.html` | A sheet with each state: the 7 colors, the picture with 2 lines in both styles, the lanes, the tools row, the speaker in the panel, the lists, the menus, the job, the info bars, the rows of the settings, the snackbars, the Keys list |

The mockups of section 18 show the tab `Subtitles` before this section: no speakers, the row `COLOR` in the style, the actions of a line in the panel. `build.py` did not change their content: only `index.html` changed.

### 22.3 Terms and the data

| Term | Meaning |
|---|---|
| Speaker | A person who speaks in the clip. A clip has 7 speakers at most. |
| Number | 1 to 7. The number of a speaker in this clip, and the key that moves a line to it. |
| Speaker lane | The row of one speaker in the timeline of the workspace, with one bar for each of its lines |
| Folded, unfolded | The 2 heights of a speaker lane (24 px, 44 px), and the 2 states of the video and the sound lanes in the workspace (1 thin row, or their heights of section 6) |
| Slot | One of the 2 places for a line on the picture: the lower slot and the upper slot |
| Voice split | The job that finds the speaker of each line of the `Discord` track (or of the `Mix` track of an old clip) |
| Voice model | The files that the voice split needs. They are a second download: 36.6 MB to download, 35.6 MB on the disk (WP-SB4, measured). The screens show the size that the engine gives. |
| Voice print | A list of numbers that the voice model makes from a voice. It is not sound, and nobody can play it. |
| Voice | A name with its voice prints, which fn8 keeps on this PC. It gives a speaker its name in the next clip. |
| Recognized | fn8 gave this speaker the name of a voice. The user did not type it. |
| Unsure | fn8 is not sure of the speaker of this line |

The data that the controls change (a proposal, in the form of section 18.3):

```text
Subtitles      { style, lines, speakers }       speakers: new. Old stored edits have none.
Speaker        { number: 1..=7, name: Option<String>, color: "#RRGGBB", hidden: bool, source: mic | discord | mix,
                 voice: Option<voice id>, recognized: bool, not_voices: [voice id] }
SubtitleLine   { start_ms, end_ms, words, track, speaker: 1..=7, sure: bool }
Transcript     { lines, tracks, speakers, voices_found }        voices_found: the count before the limit of 7
SubtitleStyle  { kind, size, font, color, highlight, position }  color: only for stored edits with no speakers

config.toml    subtitles.remember_voices = true
               subtitles.own_name = "You"
               ui.subtitles_workspace = { clip_lanes_unfolded = false, unfolded_speakers = [] }
voices         %LOCALAPPDATA%\fn8\voices: for each voice an id, the name, the color, the voice prints,
               the count of its clips and the day of the last clip. No sound.
```

Rules:

1. The lines are in the order of time. The lines of one speaker do not overlap. Lines of 2 speakers can overlap (section 22.8).
2. A line has 1 speaker. A line with the words of 2 people needs `Split` first (section 22.7, rule 6).
3. The name of a speaker with no name is not in the data: fn8 makes `Speaker` and the number. The name of speaker 1 of a clip with a `Mic` track is `subtitles.own_name`.
4. Each change of a speaker or of the speaker of a line is 1 step of `Undo` (section 6.8, rule 4). A fold and the filter of the list are no edits: they are no step of `Undo`.
5. Stored edits with subtitles and no speakers (a clip of fn8 before this section) load with this rule: each `Mic` line gets speaker 1 (`You`), each `Discord` line gets speaker 2, each `Mix` line gets speaker 1 (`Speaker 1`), and each speaker gets the color `style.color` of the clip. Thus the picture of that clip does not change. Section 22.18 asks for a test of this.
6. The hidden state and the color of a speaker are edits of the clip: the export uses them, and `Save` is inverse after a change.

### 22.4 The workspace: how the user enters and leaves it, and what changes

The workspace is the tab `Subtitles` of section 18.4 while the clip has subtitles. It has no control of its own.

| Part of the editor | Tab `Export` (sections 6 and 18) | Tab `Subtitles`, the clip has subtitles (the workspace) |
|---|---|---|
| Subtitles in the timeline | 1 lane `SUBTITLES` of 20 px, with each line | 1 lane for each speaker, 24 px |
| Video and sound lanes | 56 px, and 44 px for each track | 1 thin row of 20 px, until the user unfolds it |
| Head of the first row | `TRACKS` | `SPEAKERS` and the count of the lanes |
| Tools row | The tools of the clip (section 6.8) | The actions of the selected line (section 22.7) |
| Right panel | Targets, predicted size, `Save` | Style, the speaker of the selection, the lines (section 22.12) |
| Status bar | `EDITOR` | `SUBTITLES` |
| Keys 1 to 7 | 1 to 4 select a target | 1 to 7 move the selected line to a speaker |

1. Enter: the key U, or a click on the tab `Subtitles`. Leave: the key U, or a click on the tab `Export`. These are the rules of section 18.4. Esc does not leave the workspace: it keeps its 3 steps (section 18.9, rule 5).
2. The workspace needs subtitles. While the tab `Subtitles` shows the model, a job, `No subtitles` or `No speech` (section 18.5), the timeline and the tools row stay as in the tab `Export`: there is nothing to fold for.
3. The change is at once, with no animation (section 3.11). The playhead, the selected line and the steps of `Undo` stay.
4. Nothing locks. Each key of the clip works in the workspace: Space, I, O, S, X, `[`, `]`, C, T, Ctrl+S, Ctrl+C. A split, a removed part, a speed band and the handles show in the thin row. Only the buttons of the clip tools are in the tab `Export`.
5. A clip opens with the tab `Export` (section 18.4, rule 6). Question 6 of section 22.19 asks the owner.
6. fn8 remembers the layout of the workspace in `ui.subtitles_workspace`: if the video and the sound lanes are unfolded, and the numbers of the unfolded speaker lanes. The next clip opens the workspace with that layout. At first, each lane is folded.
7. The text lane (section 6.12) and the highlights lane (section 20.7) keep their place below the first row and their 20 px, if the clip has them.
8. The player shows the subtitles in both tabs, as the export draws them.

### 22.5 The speaker lanes

The head of a speaker lane, from left to right (176 px, as each head of the timeline):

| Part | Look | Pointer | Key | `aria` name | Data |
|---|---|---|---|---|---|
| Fold button (`.fold-btn`) | A triangle of 10 px: to the right (folded), down (unfolded) | A click folds or unfolds the lane | Enter, with the focus on it | `Unfold Mira`, `Fold Mira`, with `aria-expanded` | `ui.subtitles_workspace.unfolded_speakers` |
| Number (`.spk-cell`) | The number in a frame of 16 px | | | Part of the name of the lane | `Speaker.number` |
| Name (`.spk-name`) | Text, 12 characters, then `…`. Bold in the current lane. | A click selects the speaker. A double-click starts the typing. | Enter starts the typing (section 22.6) | The name. `title`: `Mira: Enter or a double-click changes the name` | `Speaker.name` |
| Mark of a recognized voice (`.voice-mark`) | 4 bars of 12 px, only for a recognized voice | | | `Recognized`. `title`: `fn8 recognized the voice of Mira` | `Speaker.recognized` |
| Hide toggle (`.spk-hide`) | A button of 24 x 20 px with a picture and a line of text. Hidden: inverse, and the picture has a slash. | A click hides or shows the speaker on the video | H | `Hide Mira`, with `aria-pressed`. `title`: `Hide Mira on the video (H)`, or `Show Mira on the video (H)` | `Speaker.hidden` |

The lane is a group with the name `Speaker 2: Mira`. Its body has one bar for each line of the speaker. A bar has the look and the rules of section 18.6: no text, a `title` with the times and the words, a click selects the line, the selected bar has 2 ends that take a drag, and a drag of the bar moves the line in time.

The heights in a window of 1280 x 800 (measured in the mockups):

| Layout | Timeline | Player | Mockup |
|---|---|---|---|
| 7 speakers, each lane folded | 232 px | 352 px | `editor-speakers.html` |
| 7 speakers, 1 lane unfolded | 252 px | 332 px | `editor-speakers-unfold.html` |
| 7 speakers, each speaker lane unfolded (not a mockup: 20 + 7 x 44 + 20 + 24) | 372 px | 212 px | |
| 7 speakers, the video and the sound lanes unfolded | 400 px | 184 px | `editor-speakers-clip.html` |
| 3 speakers, 1 `Mix` track | 136 px | 448 px | `editor-speakers-mix.html` |
| 2 speakers | 112 px | 472 px | `editor-speakers-2.html` |
| 1 speaker | 88 px | 496 px | `editor-speakers-1.html` |
| For comparison: the tab `Export` of the same clip (section 6.1) | 252 px | 332 px | `editor-speakers-export.html` |

Rules:

1. The lanes are in the order of the numbers, from the top. They are between the first row and the video, where the subtitle lane of section 18.6 is.
2. A speaker has a lane only if it has a line. A speaker with no line has no lane and no row in the filter (the choice of the owner: "speakers with no lines are hidden").
3. A folded lane is 24 px high: 1 row with the bars. It is the layout at first.
4. An unfolded lane is 44 px high, as a sound lane. Its head gets a second row: the count of the lines and the track of the voice (`4 lines`, `Discord`). Its body shows the voice below the bars: the waveform of its track (section 6.13), only in the times in which this speaker speaks. Thus the user sees where a line must start and end.
5. The limit for a calm screen: with each lane folded, the timeline of the workspace is not higher than 252 px, the timeline of section 6 with 3 sound lanes and the subtitle lane. 7 speakers need 232 px. `check.py` fails if a folded workspace is higher.
6. The player keeps 160 px. If an unfold makes the player lower than that, fn8 folds the speaker lane that the user unfolded first, then the next, until the player has 160 px. In a window of 1280 x 800 this occurs only when the video and the sound lanes are unfolded and 2 or more speaker lanes are unfolded. `check.py` fails if a mockup of the workspace has a player lower than 160 px.
7. The current lane is the lane of the speaker that the panel shows: the speaker of the selected line, or the speaker that the user selected with a click on its name. Its head has a 2 px bar at the left, a lighter fill and a bold name.
8. The video and the sound lanes are 1 row at the bottom (`.tl-row--clip`): a fold button, `VIDEO`, the count of the sound lanes (`3 tracks`), and a filmstrip of 20 px. The handles are 20 px high. The times of the handles are below it, as before.
9. A click on the fold button of that row unfolds the video (56 px) and each sound lane (44 px), with their controls of section 6.13. The button is then in the head of the video. This is 1 fold for the video and each track together. Question 4 asks the owner about a fold for each sound lane.
10. A dropped range (section 6.3, rule 3) is dark on the video and on the sound lanes. It is not dark on a speaker lane, as in the text lane. The picture shows no line there.
11. The playhead crosses each lane. A click in the body of a lane moves the playhead.
12. The Tab order of the timeline: the help glyph of `SPEAKERS`, then for each lane the fold button, the name, the hide toggle and the bars (1 Tab stop for the lane, then Left and Right go to the bar before and after), then the fold button of `VIDEO`, then the handles.
13. Widths (measured in `editor-speakers.html`): the name has 85 px, room for 12 characters. A longer name ends with `…`, and its `title` has the whole name.

### 22.6 The speakers: number, name, new, merge, hide

The numbers:

1. Speaker 1 is the `Mic` track: the owner. Its name is `You`, until the owner changes it. Each line of the `Mic` track is a line of speaker 1.
2. The voices of the `Discord` track get the numbers 2 to 7, in the order of their first line. A voice with no name has the name `Speaker` and its number: `Speaker 2`. Thus the number in the name is the key of the speaker. Question 2 asks the owner.
3. An old clip with one `Mix` track has no speaker 1 from a track. Its voices get the numbers 1 to 7 in the order of their first line. If fn8 recognizes the voice of the owner, that speaker gets the number 1 and the name of the owner, and the mark of a recognized voice.
4. A number stays with its speaker while the clip has that speaker. A merge and a speaker with no line leave a number free: the other numbers do not change, so a key keeps its speaker.

| Action | Pointer | Key | Result | Data |
|---|---|---|---|---|
| Select a speaker | A click on the name in its lane | Tab to the name | The lane is the current lane, and the panel shows the speaker. No line is selected. | None |
| Change the name | A double-click on the name, in the lane or in the panel. `Rename` of the `More` menu. | Enter, with the focus on the name | The name is a field with a dashed frame and a caret, as a line (section 18.9). Enter ends the typing. Esc keeps the old name. A click outside ends it. A name has 24 characters at most. An empty name gives `Speaker` and the number again. | `Speaker.name`. For speaker 1 of a clip with a `Mic` track: `subtitles.own_name`, so the name is the same in each clip. |
| Take the name of a voice | While the user types: a list below the name with each voice whose name starts with the typed letters. A click takes one. | Down, then Enter | The speaker gets that name. fn8 adds the voice print of this speaker to that voice (section 22.10). | `Speaker.name`, `Speaker.voice` |
| Add a speaker | `New` in the tools row, with a selected line | The key of the first free number | The selected line goes to a new speaker with the first free number, the name `Speaker` and that number, and the color of that number. `New` is disabled with no selected line and with 7 speakers. | `Subtitles.speakers`, `SubtitleLine.speaker` |
| Merge 2 speakers | `Merge into` of the `More` menu opens the list of the other speakers. A click takes one. | In the open list: Up and Down, Enter, or the number of a speaker | Each line of this speaker goes to that speaker. This speaker goes away, and its number is free. The other speaker keeps its name, its color and its hidden state. The snackbar `Merged` has both names and `Undo` for 8 s. | `SubtitleLine.speaker`, `Subtitles.speakers` |
| Hide a speaker | The hide toggle of its lane. `Hide` or `Show` of the `More` menu. | H: the speaker of the selected line, or the selected speaker | The lines of the speaker do not show on the picture and in the export. The toggle is inverse, the name and the number are gray, each bar is a dashed outline with no fill, and each row of the list is gray with a line through the words. | `Speaker.hidden` |
| Show only 1 speaker | `Show only` of the `More` menu | Shift+H | Each other speaker is hidden. If each other speaker is hidden already, each speaker shows again. This is the way to "only the lines of the owner". | `Speaker.hidden` of each speaker |
| Change the color | A swatch or the hex field in the panel (section 22.9) | Left and Right in the group, or a typed value | Each line of the speaker has the new color at once | `Speaker.color` |

Rules:

1. A merge can make 2 lines of one speaker overlap. Rule 4 of section 22.7 then applies.
2. If the speaker that stays has a name and `Remember voices` is on, fn8 adds the voice print of the merged speaker to that voice. Thus fn8 finds that voice 1 time in the next clip.
3. A speaker with no line keeps its number, its name and its color until the editor closes the clip. Its cell stays in the tools row, so a key still moves a line to it, and `Undo` works. Then fn8 removes it. fn8 never removes speaker 1 of a clip with a `Mic` track.
4. A hidden speaker and a muted track (section 18.6, rule 10) both hide a line. A line shows only if its speaker shows and its track is not muted. The 2 states do not change each other.
5. A hidden line takes no slot on the picture (section 22.8). With `Show only` on the owner, the lines of the owner never share the picture.
6. The `More` menu of a speaker has 4 items: `Rename` (hint `Enter`), `Hide` or `Show` (hint `H`), `Show only` (hint `Shift+H`), a separator, `Merge into` (a triangle: it opens a list). The menu opens from `More` in the panel, and from a right-click on the head of a lane. `Merge into` is disabled if the clip has 1 speaker lane.
7. There is no action that deletes a speaker. `Remove` (X) removes a line, and a speaker with no line has no lane.

### 22.7 The lines: the tools row, and a line that goes to a different speaker

The tools row of the workspace (`.tools--lines`, a toolbar with the name `Line`), from left to right. Each control is disabled while no line is selected, and `Undo` works as before.

| Control | Key | Text | `title` | What it does | Data |
|---|---|---|---|---|---|
| `Split` | Shift+Enter | `Split` | `Split this line at the caret (Shift+Enter)` | The rule of section 18.9. Both lines keep the speaker. | `lines` |
| `Join` | J | `Join` | `Join with the next line of this speaker (J)` | 1 line from the start of this line to the end of the next line of the same speaker. Disabled if the speaker has no later line. | `lines` |
| `Remove` | X | `Remove` | `Remove this line (X)` | The rule of section 18.9 | `lines` |
| `SPEAKER`, with a help glyph | 1 to 7 | One cell for each speaker of the clip, with its number. The cell of the speaker of the line is inverse. | `Move the line to Mira (2)` | The line goes to that speaker | `SubtitleLine.speaker` |
| `New` | The first free number | `New` | `Move the line to a new speaker (3)`. With 7 speakers: `A clip has 7 speakers at most`. | Section 22.6 | `Subtitles.speakers` |
| The start and the length of the line | | `0:08.6 · 1.6 s` | | Data. It changes during a drag of an end. | |
| `Undo` | Ctrl+Z | `Undo` | | Section 6.8 | |

The cells are a radio group with the name `Speaker of this line`. Each cell has the name `Speaker 2: Mira`. Widths (measured in `editor-speakers.html`): with 7 speakers the row uses 871 px of 928 px.

A line goes to a different speaker in 3 ways:

| Way | How | Result |
|---|---|---|
| Key | Select a line. Press 1 to 7. | The line goes to that speaker. The line stays selected, so Down goes to the next line. |
| Cell | Select a line. Click a cell of the tools row. | The same |
| Drag | Drag the bar of a line to a different lane | During the drag: the old place has a dashed outline, the lane below the pointer has a dashed frame and a lighter fill, and the bar shows there. After the drop: the same result. The times do not change. |

Rules:

1. A key from 1 to 7 does nothing with no selected line, with the number of the speaker that the line has (see rule 7), and with a free number that is not the first free number.
2. A drag of a bar does 1 thing. While the pointer is in the lane of the bar, the drag moves the line in time (section 18.6, rule 8). When the pointer leaves the lane, the bar goes back to its times and changes the lane. Esc during a drag puts the bar back.
3. With a filter for a speaker, a line that goes to a different speaker leaves the list. The next line of the list is then selected.
4. The lines of one speaker do not overlap. If a line overlaps a line of its new speaker, the line that starts first ends at the start of the other line. If that leaves less than 0.5 s for it, the 2 lines become 1 line (the rule of `Join`).
5. Each of these is 1 step of `Undo`.
6. A line with the words of 2 people: put the caret between the 2 parts (or the playhead, section 18.9), press Shift+Enter, then press the key of the second speaker. The second line is selected after a split.
7. A line that is not sure has a dashed bar in its lane and a dashed number in the list (`title`: `fn8 is not sure of the speaker.`). A move of the line makes it sure. The key of its own speaker also makes it sure: the user says that the speaker is right. Data: `SubtitleLine.sure`.
8. Up and Down select the line before and after in the list, also across speakers. With a filter, they stay in the list of the filter.
9. While the user types in a line or in a name, the keys 1 to 7, H, J and X type a character.

### 22.8 Two lines at the same time on the picture

The owner chose: 2 lines when 2 people speak at the same time, and no name before a line. Section 18.3, rule 1 said that the second line waits. The new rules:

1. The picture shows 2 lines at most. Each line has the color of its speaker (section 22.9).
2. The picture has 2 slots. The lower slot is at the position of the style (section 18.8: the center of the bottom edge of the block). The upper slot is 1.6 text heights above it.
3. A line that starts while no other line shows takes the lower slot. A line that starts while 1 line shows takes the free slot. A line keeps its slot until it ends: no line moves while it shows (section 3.11).
4. Thus the line that started first is the lower line, and the second speaker is above it. If the first line ends before the second line, the second line stays in the upper slot, and the next line takes the lower slot.
5. If 2 lines start at the same time, the speaker with the lower number takes the lower slot.
6. A third line that starts while 2 lines show waits for a free slot: this is the old rule of section 18.3, for the third speaker only. If less than 0.5 s of it is left then, it does not show. Its bar and its row stay, with the `title` `2 lines show at this time.`
7. `Line`: a line that shares its time with a different line shows 1 row at a time, for its whole time. If it has more words than 1 row, the next row shows when its first word starts (the rule of section 18.7 for 2 rows). Thus the picture never has more than 2 rows of subtitles: the same room as 1 line with 2 rows.
8. `Word pop`: each of the 2 lines shows its group of 1 to 3 words in its slot. The words of a group have the color of the speaker, and the current word has the highlight color. A group of 1 word (for example with the 9:16 crop) keeps the color of its speaker: it has no second word to differ from. Question 3 asks the owner.
9. If the upper slot has no room above the lower slot, because the user put the block at the top of the picture, the upper slot is below the lower slot. Both slots stay inside the picture, or inside the crop frame.
10. In the tab `Export`, the subtitle lane of section 18.6 shows each line. 2 lines at the same time have a bar of half the height: the upper bar is the line of the upper slot.
11. A line of a hidden speaker, a line of a muted track and a line in a removed part take no slot.
12. A drag of a line on the picture moves the position of the style: both slots move together. A click on a line of the picture selects that line.
13. The 2 lines have the same style, size, font and width limit (90%). There is no name, no box and no mark before a line.
14. The heights (the size `M`, as parts of the height of the export picture): 2 lines in `Line` use 14.3% (5.5% x 1.6 + 5.5%). 2 groups in `Word pop` use 28.6%.

`editor-speakers.html` shows rules 2 and 4 in `Line`, `editor-speakers-pop.html` shows rule 8, `editor-speakers-hidden.html` shows rule 11, and the sheet shows rules 4, 8 and 9.

### 22.9 The colors of the speakers

Each speaker starts with the color of its number. The 7 colors, with the contrast against the black edge of the text (computed by `check.py`):

| Number | Name | Value | Contrast against black |
|---|---|---|---|
| 1 | White | `#FFFFFF` | 21.0:1 |
| 2 | Cyan | `#33E0FF` | 13.2:1 |
| 3 | Green | `#5CFF5C` | 15.9:1 |
| 4 | Pink | `#FF5CCD` | 7.7:1 |
| 5 | Orange | `#FF9A3D` | 9.9:1 |
| 6 | Violet | `#B8A1FF` | 9.6:1 |
| 7 | Red | `#FF4D4D` | 6.4:1 |

1. Why these 7: each color is light, so the black edge of section 18.7 (rule 3) reads on a dark and on a bright game picture. Each color has 4.5:1 or more against the edge. Each 2 colors differ by 40 or more (CIE76: the smallest difference is 44.5, between Orange and Red). No color is the default highlight color: each differs from Yellow `#FFE600` by 40 or more (the smallest is 52.1, Orange). `check.py` fails on each of these 3 limits.
2. The owner is White: a clip with 1 speaker has the look of section 18. Red is the last color, because it has the lowest contrast of the 7. Each other place in the order is a choice of this design: nobody tested the order on a real clip.
3. The color is a row of the speaker in the panel (section 22.12): `COLOR`, 7 swatches, the button `Wheel` (section 22.19, question 3), and the hex field below them. The swatches and the field have the rules of section 18.8 (rules 1 to 3): a swatch is a radio button of 16 x 20 px with the name of its color, and the hex field takes each other color. The 3 parts do not fit 1 row of the panel of 320 px (measured), so the hex field is a second row at the right; the row `HIGHLIGHT` has the same 2 rows.
4. The row `COLOR` of the style (section 18.8) goes away, because each speaker has its row. The row `HIGHLIGHT` stays in the style: 1 highlight color for the clip. `style.color` stays in the data for stored edits with no speakers (section 22.3, rule 5).
5. If the color of a speaker is the highlight color, the current word of that speaker in `Word pop` is white. If both are white, the current word has no mark.
6. A dark color gets the white edge of section 18.7 (rule 3).
7. A voice that fn8 remembers keeps its color: a recognized speaker gets the name and the color of its voice. A speaker with no voice gets the color of its number.
8. The exemption of section 18.16 does not grow: a hue shows on the picture and in the fill of a swatch. A lane, a bar, a number, a row of the list and the mark of a voice are gray. In the UI, a speaker differs by its number, its name and its lane.

### 22.10 The voices that fn8 remembers

1. When the user gives a speaker a name and `Remember voices` is on, fn8 stores the voice print of that speaker with the name. This is a voice. The help glyph of `SPEAKER` in the panel says so. There is no snackbar.
2. fn8 also keeps a voice of the owner, from the `Mic` track of each clip with subtitles. It is the first row of the list `Voices`, with the name of the owner. fn8 uses it to find the owner in an old clip with one `Mix` track.
3. After a voice split, fn8 compares each speaker of the `Discord` track with each voice. A speaker that is near enough to a voice (WP-SB3 gives the limit) gets its name, its color and the mark of a recognized voice. Each other speaker is `Speaker` and its number.
4. If 2 speakers of one clip are near the same voice, fn8 makes them 1 speaker.
5. The mark shows in 2 places: 4 bars after the name in the lane, and the row `Recognized` with the button `Not Mira` in the panel. The mark says that the name came from fn8. A name that the user typed in this clip has no mark.
6. `Not Mira`: the speaker gets the name `Speaker` and its number again, the mark goes away, fn8 does not add this voice print to the voice `Mira`, and fn8 does not give this speaker that name again in this clip. The voice `Mira` stays in the list. `Undo` takes the step back. The `title` of the button is `This voice is not Mira`.
7. A new name for a recognized speaker does both: the old voice does not get this voice print, and the new name gets it.
8. The voices are in `%LOCALAPPDATA%\fn8\voices` (a proposal). A voice has no sound. fn8 never sends a voice, the log export of section 19 does not take that folder, and no update changes it.

Settings > Subtitles gets 2 rows and a list, below the row `Model`:

| Row | Control | States | `aria` name | Data |
|---|---|---|---|---|
| `Voice model` | By state (`data-voice-model`), as the row `Model` of section 18.11. `none`: the download size (`36.6 MB`) and `Download`. `downloading`: a progress bar of 160 px, `13.0/36.6 MB`, `Cancel`. `ready`: a check mark, the size on the disk (`35.6 MB`), `Remove`. A failed download shows the info bar `Download failed` with `Retry` below the row (section 18.14). The sizes come from the engine. | 4 states | The progress bar: `Download progress` | The files of the voice model |
| `Remember voices` | Switch `Off`, `On` | On by default (the choice of the owner in the form) | `Remember voices` | `subtitles.remember_voices` |
| `Voices` | A head with the count and `More`, then the list: one row for each voice | A row: the mark of a voice, the name, `14 clips · Sat 5 Dec` (the clips with that voice, and the day of the last one), and a cross (`Remove Mira`). No voice: the list reads `No voices`, and the head has no `More`. | The list: `Voices`. A row: `Mira, 14 clips`. | The folder of the voices |

1. With `Remember voices` off, fn8 stores no voice print and gives no name from a voice. The voices that it has stay in the list, until the user removes them.
2. The cross of a row removes that voice. The snackbar `Voice removed` has the name and `Undo` for 8 s, and fn8 deletes the voice prints after that time. Each clip keeps the names of its speakers.
3. `Remove all` in the `More` menu of `Voices` removes each voice, also the voice of the owner. The snackbar `Voices removed` has the count and `Undo` for 8 s.
4. `Remove` of the row `Voice model` deletes the files of the voice model. Each clip keeps its speakers. A subtitles job then makes the lines with no voice split.
5. The list scrolls, and the section does not (the rule of the index of section 14).
6. The Tab order: `Auto subtitles`, `Model`, `Voice model`, `Remember voices`, the help glyph of `Voices`, `More`, the list (1 Tab stop, then Up and Down, and Del removes the voice of the row).

### 22.11 The voice split: the job, and the states

The voice split is the second part of a subtitles job (section 18.12). The first part makes the words and the lines. The second part finds the speaker of each line of the `Discord` track. It is 1 job of the queue with 1 progress bar: `Cancel`, `Retry`, `Wait for game` and the `Queue` button work as before.

| State | When | What shows | Mockup |
|---|---|---|---|
| The split runs | The second part of the job | The tab `Subtitles` shows `SPLITTING VOICES`, the percent of the whole job, the progress bar, `24.1/30.0 s · Discord`, and `Cancel`. The timeline is that of the tab `Export`. | `editor-speakers-running.html` |
| The split found 1 voice | 1 voice in the `Discord` track | 2 lanes: `You` and `Speaker 2`. No info bar: 1 voice is a normal result. If a second person spoke, the user selects a line of that person and presses 3 (or `New`). | `editor-speakers-2.html` |
| No `Discord` track | The clip has a `Mic` track and no `Discord` track | The job has no second part. 1 lane: `You`. The list has no filter, and the tools row has the cells `1` and `New`. | `editor-speakers-1.html` |
| The owner said nothing | No line of the `Mic` track | Speaker 1 has no lane. Its cell stays in the tools row. | |
| More than 7 voices | The voice model found more voices than a clip has speakers | The rule below, and the info bar `Speaker limit` with the count (`9 voices`) | `editor-speakers-limit.html` |
| An old clip | The clip has only the `Mix` track | The split runs on the mixed sound, with the game sound in it. The clip has 7 speakers at most, and the owner is one of them (section 22.6, rule 3). The job line reads `24.1/30.0 s · Mix`. The tag `MIX` and its tooltip stay (section 18.5). | `editor-speakers-mix.html` |
| Subtitles of an older fn8 version | The stored edits have lines and no speakers | The rule of section 22.3 (rule 5): `You` and `Speaker 2`. The info bar `Not split` with the button `Split voices`. | `editor-speakers-not-split.html` |
| No voice model | The speech model is on the disk, and the voice model is not | A subtitles job makes the lines with no second part. The info bar `Voice model` with `Download`. After the download, the voice split of this clip starts with no second click (the rule of section 18.5, rule 2). | `components-speakers.html` |
| The split failed | The voice model stopped with an error | The lines stay, with `You` and `Speaker 2`. The info bar `Not split` shows, and `Split voices` is the retry. The queue shows the job as failed (section 18.12). | |

Rules:

1. The limit: fn8 asks for 6 voices at most in a `Discord` track, and for 7 in a `Mix` track. If the voice model finds more, the voices with the most speech stay. Each line of a different voice goes to the nearest voice that stays, and that line is not sure.
2. The info bar `Speaker limit` shows while the clip has a line that is not sure from this rule. Thus it goes away when the user has checked each of these lines.
3. `Split voices` in the `More` menu of the lines starts the voice split of this clip again, as a job of the queue. It gives each line of the `Discord` track (or of the `Mix` track) a speaker again. The lines of the `Mic` track, the words and the times do not change. `Undo` brings the speakers of before back. The item is disabled if the clip has no `Discord` track and no `Mix` track, and while a job of this clip waits or runs.
4. `Auto subtitles` (section 18.12) also does the voice split, if the voice model is on the disk.
5. `Start` of a clip with a stored transcript (section 18.3, rule 4) brings the lines back with their speakers, with no model run.
6. The first download in the tab `Subtitles` (`Download`, section 18.5) gets the speech model and the voice model. The size of the block `MODEL` is the size of both. A user who has the speech model sees the info bar `Voice model` after the first job.
7. The voice model runs in the app, on the processor, with the rules of section 18.10 (rule 8). A GPU path needs the yes of the owner first.
8. The percent of the job does not go back when the second part starts. The label changes from `TRANSCRIBING` to `SPLITTING VOICES`.

### 22.12 The right panel in the workspace

From top to bottom (measured in `editor-speakers.html`: the panel is 688 px high and has no scroll bar):

1. The 2 tabs (section 18.4).
2. The style: the rows `STYLE`, `SIZE`, `FONT`, `HIGHLIGHT` and `POSITION` of section 18.8. 164 px.
3. The speaker of the selection (`.spk-block`, a group with the name `Speaker`), below a line of 1 px. Row 1: `SPEAKER` with a help glyph, the number, the name (bold), and `More` at the right. Row 2: `COLOR`, 7 swatches and the hex field. Row 3, only for a recognized voice: the mark, `Recognized`, and the button `Not Mira`. 77 px, or 113 px with row 3. The block does not show while nothing is selected.
4. An info bar, if the clip has one (`Speaker limit`, `Not split`, `Voice model`, or a bar of section 18.14). 36 px.
5. The head of the list: `LINES`, the count, the tag `MIX` for an old clip, a help glyph, then at the right the filter and `More`.
6. The list. It has the room that is left: 12 rows with a recognized speaker (303 px), 14 rows with no row 3. Section 18 had 13 rows with no speakers.

The list:

1. A row has the start, the number of its speaker in a frame, and the words. Its `title` has the times and the name: `0:08.6 to 0:10.2 · Mira`.
2. The rows are in the order of time, also across speakers.
3. The filter (`.spk-filter`, a select with the name `Lines of`): `All` (the default), `Unsure` (only if the clip has such a line), a separator, then each speaker with a lane: its number, its name and its count. The filter is not there for a clip with 1 speaker lane.
4. With a filter, the count reads `4/22`, and the select shows the number and the name (`2 Mira`). The lanes and the picture do not change: the filter is for the list only.
5. The filter stays until the user changes it or the editor closes the clip. A click on a bar of a line that the list does not show sets the filter to `All`.
6. The `More` menu of the list has 3 items: `Split voices`, `Reset style`, a separator, `Remove subtitles`.
7. The actions of a line are not in the panel: they are in the tools row (section 22.7).
8. The Tab order of the panel: the 2 tabs, the rows of the style (section 18.15, rule 4, with no `COLOR`), the help glyph of `SPEAKER`, the name, `More`, the swatches and the hex field of `COLOR`, `Not Mira`, the help glyph of `LINES`, the filter, `More`, the list.

### 22.13 Text, tooltips and names for a screen reader

Each tooltip is 1 sentence of 20 words or fewer. The numbers are computed.

| Place | Text | Tooltip of the help glyph |
|---|---|---|
| First row of the timeline | `SPEAKERS`, the count | `Each lane has the lines of one speaker, and the keys 1 to 7 move the selected line.` |
| Lane, unfolded | `4 lines`, `Discord` (data) | |
| Thin row | `VIDEO`, `3 tracks` | |
| Tools row | `Split`, `Join`, `Remove`, `SPEAKER`, `1` to `7`, `New`, `Undo` | `A key from 1 to 7 moves the selected line to that speaker, and New adds a speaker.` |
| Speaker in the panel | `SPEAKER`, the name, `COLOR` | `fn8 keeps the voice of a speaker with a name on this PC, so the name comes back.` |
| Recognized voice | `Recognized`, `Not Mira` | |
| `More` menu of a speaker | `Rename`, `Hide`, `Show`, `Show only`, `Merge into` | |
| List | `LINES`, `All`, `Unsure` | The tooltips of section 18.14 |
| `More` menu of the list | `Split voices`, `Reset style`, `Remove subtitles` | |
| Job | `SPLITTING VOICES`, `Cancel` | |
| Status bar | `SUBTITLES` | |

Info bars (additions to section 10.5), each in the tab `Subtitles`:

| Mark | Title | Data | Tooltip | Buttons |
|---|---|---|---|---|
| Warning | `Speaker limit` | `9 voices` | `fn8 found 9 voices, so the lines of the 2 shortest voices went to the nearest voice.` | |
| Info | `Not split` | | `All Discord lines have one speaker, because fn8 did not split the voices of this clip yet.` | `Split voices` |
| Info | `Voice model` | | `The voice model is a file of 36.6 MB that finds who speaks, and fn8 downloads it after a click.` (the size from the engine) | `Download` |

Settings > Subtitles (additions to section 10.6):

| Row | Other text | Tooltip |
|---|---|---|
| `Voice model` | `Download`, `Cancel`, `Remove` | With no voice model: the tooltip of the info bar `Voice model`. With the voice model: `The voice model runs on this PC, and Remove gives the disk space back.` |
| `Remember voices` | `Off`, `On` | `fn8 keeps a voice print for each speaker with a name on this PC, and no voice leaves it.` |
| `Voices` | `No voices`, `Remove all` | `A voice gives a speaker its name in the next clip, and Remove deletes its voice print.` |

Snackbars (additions to section 10.4):

| Event | Symbol | Text | Then |
|---|---|---|---|
| `Merge into` | Check | `Merged` | Both names (`Speaker 7 · Mira`) and the button `Undo` with the hint `Ctrl+Z`, for 8 s |
| The cross of a voice | | `Voice removed` | The name and `Undo`, for 8 s |
| `Remove all` | | `Voices removed` | The count and `Undo`, for 8 s |

The `title` of a control with no help glyph:

| Control | `title` |
|---|---|
| Fold button of a lane | `Unfold`, `Fold` |
| Fold button of the row `VIDEO` | `Unfold the video and the sound lanes`, `Fold the video and the sound lanes` |
| Name of a speaker | `Mira: Enter or a double-click changes the name` |
| Mark of a recognized voice | `fn8 recognized the voice of Mira` |
| Hide toggle | `Hide Mira on the video (H)`, `Show Mira on the video (H)` |
| Bar of a line | The `title` of section 18.14. At the end, for a hidden speaker: `This speaker is hidden.` For a line that is not sure: `fn8 is not sure of the speaker.` |
| Row of the list | `0:08.6 to 0:10.2 · Mira`, with the same end |
| `Join` | `Join with the next line of this speaker (J)` |
| Cell of the tools row | `Move the line to Mira (2)` |
| `New` | `Move the line to a new speaker (3)`, or `A clip has 7 speakers at most` |
| Row `COLOR` of a speaker | `The color of the lines of Mira` |
| `Not Mira` | `This voice is not Mira` |
| Filter | `Show the lines of one speaker` |
| Item of `Merge into` | `Give each line of Speaker 7 to Mira` |
| Voice in the list of the names | `This speaker is Lena` |

Names for a screen reader:

| Element | Name |
|---|---|
| Speaker lane (`role="group"`) | `Speaker 2: Mira` |
| Fold button | `Unfold Mira`, `Fold Mira`, `Unfold video and sound`, `Fold video and sound`, each with `aria-expanded` |
| Hide toggle | `Hide Mira`, with `aria-pressed` |
| Mark of a recognized voice (`role="img"`) | `Recognized` |
| Name while the user types (`role="textbox"`) | `Name of speaker 4` |
| Voice of an unfolded lane (`role="img"`) | `Voice of Mira` |
| Row of the video and the sound lanes (`role="group"`) | `Video and sound` |
| Tools row (`role="toolbar"`) | `Line` |
| Cells of the tools row (`role="radiogroup"`) | `Speaker of this line`. Each cell: `Speaker 2: Mira`. |
| Speaker in the panel (`role="group"`) | `Speaker`. Its palette: `Color`. Its hex field: `Color as a hex value`. |
| Help glyphs | `Help: Speakers`, `Help: Speaker`, `Help: Voice model`, `Help: Remember voices`, `Help: Voices`, and `Help: ` with the title of an info bar |
| Filter | `Lines of` |
| `More` menu of a speaker | `Speaker 7: Speaker 7`. The list of `Merge into`: `Merge into`. The list of the names: `Voices`. |
| List of the voices in the settings | `Voices`. A row: `Mira, 14 clips`. Its cross: `Remove Mira`. |

### 22.14 Keys

The Keys list of the workspace (`editor-speakers-keys.html`) is the Keys list of section 18.15 with 3 changes: the row `1-7` `Speaker` replaces the row `1-4` `Target`, and 2 rows are new after the row of J.

| Key | Text | What it does |
|---|---|---|
| U | `Subtitles` | Opens and leaves the workspace (section 22.4) |
| 1-7 | `Speaker` | Moves the selected line to that speaker. The first free number makes a new speaker. |
| H | `Hide speaker` | Hides or shows the speaker of the selected line, or the selected speaker |
| Shift+H | `Show only` | Hides each other speaker. A second press shows each speaker. |

More keys, not in the list:

| Key | Where | What it does |
|---|---|---|
| Enter | The focus is on the name of a speaker | Starts the typing of the name, and ends it |
| Esc | While the user types a name | Keeps the old name |
| Down, Enter | While the user types a name, and fn8 shows a voice | Takes the name of that voice |
| Enter | The focus is on a fold button | Folds or unfolds |
| Up/Down, Enter, 1 to 7 | The open list of `Merge into` | Selects the speaker that gets the lines |
| Left/Right | The focus is on a bar of a lane | The bar before and after in that lane |
| Del | The focus is on a voice in the settings | Removes that voice |

1. The keys 1 to 4 select a target only while the tab `Export` shows. While the tab `Subtitles` shows, they are speaker keys, also for a clip with no subtitles: then they do nothing. Thus a key never changes a target that the user does not see.
2. Shift+1 to Shift+3 still mute a track (section 6.13). A muted track hides its lines (section 18.6, rule 10).
3. H was free in the editor. In the library, H changes the list (section 20): a different screen.
4. Enter has 1 meaning for the selection: it starts the typing, in a line (section 18.15) or in the name of a speaker.
5. There is no key for the filter and no key for a fold. Both are rare, and each has a button.

### 22.15 States with no color (additions to section 9)

| State | Signal |
|---|---|
| The workspace is on | The tab `Subtitles` is bold with a 2 px line, the first row reads `SPEAKERS`, and the status bar reads `SUBTITLES` |
| A speaker | Its number in a frame, its name, and its lane. No hue. |
| The current lane | A 2 px bar at the left of the head, a lighter fill, a bold name |
| A folded lane, an unfolded lane | A triangle to the right, a triangle down (and `aria-expanded`) |
| A hidden speaker | The toggle is inverse and has a slash. The name and the number are gray. Each bar is a dashed outline with no fill. Each row of the list is gray with a line through the words. |
| A recognized voice | 4 bars after the name. In the panel: the same mark and `Recognized`. |
| A line that is not sure | Bar: a dashed frame, with its fill. List: a dashed frame around the number. |
| The speaker of the selected line | The inverse cell in the tools row |
| A drag to a different lane | Old place: a dashed outline. The lane below the pointer: a dashed frame and a lighter fill. |
| The user types a name | A dashed frame and a caret |
| 2 lines at the same time, in the tab `Export` | 2 bars of half the height, one above the other |
| A filter is on | The count reads `4/22`, and the select shows the number and the name |
| The color of a speaker now | A 2 px frame in the text color around its swatch (section 18.16) |

On the picture, 2 speakers differ by their color only: that is the choice of the owner (a color for each speaker, and no name before a line).

### 22.16 Styles, symbols and checks

1. The styles are at the end of `design/v2/components.css` (section "Speakers"), with the rules of that file: tokens only, no radius, no color literal. The UI package copies them to `ui/src/styles/components.css`.
2. The new classes: `.timeline--workspace`, `.tl-row--speaker`, `.tl-row--clip`, `.fold-btn`, `.spk-head`, `.spk-row`, `.spk-cell`, `.spk-name`, `.spk-rename`, `.voice-mark`, `.spk-hide`, `.spk-wave`, `.sub-drop`, `.sub-bar--upper`, `.sub-bar--lower`, `.tools--lines`, `.segmented--keys`, `.spk-block`, `.spk-block-end`, `.spk-voice`, `.spk-item`, `.spk-filter`, `.sub-list--speakers`, `.voice-head`, `.voice-head-end`, `.voice-list`, `.voice`, `.voice-name`, `.voice-data`, `.voice-remove`, `.voice-empty`. The color wheel (WP-U12): `.color-control`, `.wheel-btn`, `.wheel-pop`, `.wheel-face`, `.wheel-cell`, `.wheel-now`, `.wheel-side`, `.wheel-preview`, `.wheel-value`. The states: `.is-unfolded`, `.is-hidden`, `.is-current` and `.is-target` on a lane, `.is-unsure` and `.is-moving` on a bar, `.is-unsure` on a number.
3. No token is new, and `tokens.css` did not change. The 2 heights of the workspace are in `components.css`: `--speaker-lane-height` (24 px), and `--filmstrip-height` is 20 px while `data-clip-lanes="folded"`.
4. 5 symbols are new in `build.py` (`ICONS`), each with straight lines only: `fold`, `unfold`, `voice` (4 bars), `subs` (a picture with a line of text), `subs-off` (a picture with a slash).
5. The UI sets `--tl-top` on the timeline of the workspace: the top of the video row, below the speaker lanes. It sets the color of a line as `--sub-color` on its block on the picture (section 18.17, rule 4), and `data-slot` (`single`, `lower`, `upper`), `data-speaker` and `data-line` on that block.
6. `data-workspace` and `data-clip-lanes` on the timeline, `data-speaker` on a lane and on the speaker of the panel, `data-line` on a bar and on a row, `data-filter` on the filter, `data-voice-model` on the row of the settings, and `aria-expanded` and `aria-pressed` on the 2 buttons of a lane are the only places for these states.
7. `build.py`: `lane()` and `timeline()` have the parameter `levels`, `timeline()` and `sub_lane()` have the slots of the lines, `video_subs()` has `attrs`, and `editor()` has `mode`. The output of each older page is the same as before.

Checks (additions to section 12):

| Check | Fails when |
|---|---|
| contrast: speaker colors | The colors of the speakers are not 7. A color has less than 4.5:1 against black. 2 colors differ by less than 40 (CIE76). A color differs from the default highlight color by less than 40. |
| css | The rules of this section in `components.css` have a radius other than 0, a radius token or a color literal |
| mockups: overflow | Also for `.spk-row`, `.spk-block`, `.spk-voice`, `.voice-head` and `.voice`. `.tl-head`, `.tools` and `.panel` were in the check before. |
| mockups: subtitles (changed) | In the one subtitle lane, 2 bars lie on each other. 2 bars at the same time with half the height pass. The rule that compares the list with the one lane does not run for a workspace: the rule below does. |
| mockups: speakers | A workspace has no speaker lane or more than 7, or its head shows a different count. A lane has no name, is not in the order of the numbers, shows a different number, shows no name, has no fold button with the state of the lane, is not 24 px (folded) or 44 px (unfolded) high, has no hide toggle with a name and a state, has no line, or has 2 lines that overlap. The bars of a lane do not show the state of its hide toggle. More than 1 line is selected, or the ends do not belong to exactly 1 selected line. The row of the video has no fold button with its state, or it is folded with a sound lane or with more than 24 px. A folded workspace is higher than 252 px. The player of a workspace is lower than 160 px. A workspace shows while the tab `Export` is selected, or the status bar does not read `Subtitles`. A row of the list shows a speaker that is not the lane of its bar. A list with a filter has a line of a different speaker, or the list and the lanes have a different count of lines or a different selected line. The workspace has no tools row with a cell for each lane, the checked cell is not the speaker of the selected line, or a cell takes a click with no selected line. The panel shows a speaker that is not the current lane, without its number, or with a palette that does not have 7 colors. The picture does not show the lines at the playhead that are not hidden. A picture shows more than 2 lines, 2 lines in the same slot, 2 lines of one speaker, 2 lines that lie on each other, or a line with 2 rows next to a second line. The row `Voice model` does not have the 1 button of its state. The head of `Voices` shows a different count than the list, an empty list does not say so, or a voice has no name and no `Remove` button that names it. |

The tolerance of each limit: 1 px for a height, and exact for a count.

The self-test has 300 cases (252 before this section). The 48 new cases: the real colors of the speakers and 4 bad sets (a dark color, 2 colors that look alike, a color that is the highlight color, 6 colors), a color literal in the rules of this section, 4 good pages (an editor in the workspace with 2 speakers and the voices of the settings, 2 lines of 2 speakers on the picture, a hidden speaker, 2 bars of half the height in the one subtitle lane), and 38 bad inputs: 2 lines of one speaker that overlap, a lane with no line, 8 lanes, a wrong count of speakers, lanes in a wrong order, a head with a different number, a folded lane with the class of an unfolded lane, a folded lane of 40 px, a hide toggle with no state, a hidden speaker with solid bars, a selected line with no ends, a folded video row with a sound lane, a video row whose fold button has the wrong state, a folded workspace of 288 px, a player of 120 px, a workspace in the tab `Export`, a workspace with `EDITOR` in the status bar, a row with the number of a different speaker, a filter with a line of a different speaker, a list with 1 line for 2 lines, a different selected line in the list and in the lanes, no tools row, a checked cell of a different speaker, cells that take a click with no selected line, a panel with a different speaker, a palette of 6 colors, a picture with a line that is not at the playhead, a picture with a line of a hidden speaker, 3 lines on a picture, 2 lines in the same slot, 2 lines of one speaker, 2 lines that lie on each other, a line with 2 rows next to a second line, 2 full bars at the same time in the one subtitle lane, a row `Voice model` with a wrong button, a wrong count of voices, an empty list with no text, and a voice whose button does not name it. `ui/scripts/design-check.ts` needs the same rules when a package builds the screens.

`check.py` reports 160 pages, 320 renders, 52 token pairs for each theme, and the colors of the speakers: 7 colors, 6.42:1 as the lowest contrast against the black edge, and 44.5 as the smallest difference. `tokens.css` did not change. With the wheel (WP-U12), the self-test has 308 cases: a good popover of the wheel, and 7 bad inputs (a hue on the frame, on a value, on a button, a wheel outside a popover, a popover that is not a dialog, a preview square outside the popover, 2 cells of the color now).

### 22.17 What this section changes in sections 6, 10 and 18

Each of these places has a sentence that points to this section. Until a package builds this section, sections 6 and 18 are what fn8 does.

| Place | Before | With this section |
|---|---|---|
| Section 6 (start), 6.1 (rule 5 and the table), 6.3, 6.8 (rule 5) | The timeline and the tools row of the editor | A sentence for the workspace, and 3 rows of measured heights |
| Section 10.3, 10.7 | The text of the editor and its Keys list | A pointer to sections 22.13 and 22.14 |
| Section 18.3, rule 1 | No 2 lines overlap. The second line waits. | The lines of one speaker do not overlap. 2 speakers at the same time: 2 lines (section 22.8). Only a third line waits. |
| Section 18.6 | The subtitle lane, in both tabs | In the tab `Subtitles`: the speaker lanes. In the tab `Export`: the same lane, with bars of half the height for 2 lines at the same time. |
| Section 18.8 | 6 rows of the style, with `COLOR` | 5 rows. `COLOR` is a row of each speaker (section 22.9). |
| Section 18.9, part 4 | The actions of the selected line at the bottom of the panel | The same actions in the tools row of the workspace. The list has their room. |
| Section 18.9 and 18.21 (rule 5), `Join` | Joins with the next line | Joins with the next line of the same speaker |
| Section 18.9, rule 7 | The `More` menu has 2 items | 3 items: `Split voices` is first |
| Section 18.12 | A subtitles job makes the lines | It also splits the voices, if the voice model is on the disk |
| Section 18.15 | The keys 1 to 4 select a target in both tabs | Only in the tab `Export`. In the tab `Subtitles`, 1 to 7 are the speakers. |
| Section 18.18, need 3 | Lines that do not overlap | Lines of one speaker that do not overlap, and a slot for each line (section 22.18) |
| Section 18.20 | Left out: speaker labels, a color for each speaker, 2 lines at the same time | Both are in. A name before a line stays out. |

Nothing changes in the model, the download, the job states, `Auto subtitles` (lines only), the 2 styles, the sizes, the fonts, the position, `Save`, `Quick cut`, and the keys U, Up, Down, Enter, Shift+Enter, J and X.

### 22.18 Decisions that the integrator must know

What the screens need from the engine. The design works without each of them, with the limit that the row gives.

| # | Need | Without it |
|---|---|---|
| 1 | The speaker of each line of the `Discord` track (and of a `Mix` track), 6 voices at most (7 in `Mix`), from a voice split on the processor | 2 speakers: `You` and `Speaker 2`. The user moves each line by hand. |
| 2 | The lines of one speaker do not overlap. Lines of 2 speakers keep their real times. (This changes `merge_lines` of WP-SB2: the later line of a different track does not wait.) | No 2 lines at the same time |
| 3 | A voice print for each speaker of a clip, and a distance between 2 voice prints with a limit (WP-SB3 measures both) | No voices: each clip starts with `Speaker 2` to `Speaker 7`. `Remember voices`, the mark and `Not Mira` have no use. |
| 4 | A value for each line that says if the speaker is sure (for example the part of the words of the line that the speaker covers) | No dashed bar, and no filter `Unsure` |
| 5 | The count of the voices before the limit of 7 | No info bar `Speaker limit` |
| 6 | The times in which each speaker speaks, in the track | An unfolded lane shows the track only inside its bars |
| 7 | The export draws 2 lines at the same time, each in the color of its speaker, in the 2 slots of section 22.8, and it draws no line of a hidden speaker | The export draws the lines as today, in 1 color, and the second line waits |
| 8 | The voice model as a second state for the app (none, downloading with the bytes, failed, ready with the size), as the state of section 18.18 (need 6) | 1 download for both models, and a user with the speech model has no voice split until a new download |
| 9 | `subtitles.remember_voices`, `subtitles.own_name` and `ui.subtitles_workspace` in the config (`crates/fn8-types`), and `speakers` in the stored edits | No memory of the layout and of the name of the owner |
| 10 | The voice split as a part of the subtitles job of the queue, with 1 percent for both parts, and as a job of its own for `Split voices` | The tab cannot show `SPLITTING VOICES` |

More decisions:

1. Speaker 1 is the owner, and the voices of Discord start at `Speaker 2`. The form of the owner says `Speaker 1, 2, ...`. This design puts the number of the key in the name. Question 2 asks the owner.
2. The tools row of the workspace has the actions of the line, and the buttons of the clip tools are in the tab `Export` only. Their keys work in both tabs. Question 5 asks the owner.
3. The voice of the owner is a voice that fn8 keeps with no click, from the `Mic` track. It is a voice print of the owner only. `Remember voices` off stops it, and `Remove` deletes it.
4. A voice print of a friend is data about a person. It stays on this PC, it has no sound, and the owner can remove each voice. No screen says this to the friend.
5. The first write of speakers into the stored edits of an older clip must keep each other edit and the look of the clip. The package that builds it must prove that: load stored edits with subtitles in a color other than white, with cuts, a speed, a crop, a text item and track volumes, let the rule of section 22.3 (rule 5) write, load the clip again, and compare each value and the picture. WP-U12 has this check in the browser mock (`ui/src/lib/speakers.test.ts`, section 22.21).
6. Nobody measured the voice split when this design was made. WP-SB3 gives the numbers. If the split is right for less than about 3 of 4 lines, the fix by hand is the main work, and the keys 1 to 7 and the filter carry it: the design does not depend on a good split.
7. The 7 colors, the 1.6 text heights between the slots, the 24 px of a lane, the 160 px of the player and the 24 characters of a name are choices of this design. Nobody saw them on a real clip. The voice model is 36.6 MB to download and 35.6 MB on the disk (WP-SB4); the mockups show these sizes.
8. A line that waits for a free slot (a third speaker at the same time) can be short or can go away. The export and the player must use the same rule, and a test must compare them, as `subtitle_rules.json` does for section 18.
9. A subtitles job with a voice split takes longer and uses more memory than the job of section 18. The rule of the queue stays: no job starts while a game records, if `Wait for game` is on.
10. The mockups are static. Nobody used this design with a real voice model, a real party, a real pointer or a real keyboard. The owner must accept the look.

### 22.19 Questions for the owner

The owner answered in a form (2026-12-07). 1: yes. 2: A (you are speaker 1, the voices of Discord are `Speaker 2` to `Speaker 7`). 4: A. 5: A. 6: A. 3: the owner did not pick A or B and wrote "the colours should have a color wheel option". Integrator reading (binding until the owner says otherwise): A stays (the words in the color of the speaker, the current word in the highlight color), and each color control (the color of a speaker, `HIGHLIGHT`, `COLOR` of section 18.8) gets a color wheel next to its swatches and its hex field. The wheel opens in a popover from a button `Wheel` at the end of the swatches. It is video content as the swatches: only the wheel and the preview square show hue (the exemption of section 18.17), and the frame, the labels and the buttons stay gray. The package that builds the screens designs its exact look and keys within the rules of section 1, and adds a mockup and a check for it.

Each question has the answer of the mockups first. The owner can answer with the letters.

| # | Question | A: in the mockups | The other answers |
|---|---|---|---|
| 1 | Are the 15 words of section 22.1 good? | `SPEAKERS`, `You`, `Speaker 2`, `New`, `Hide`, `Show only`, `Merge into`, `Recognized`, `Not Mira`, `Unsure`, `Split voices`, `Speaker limit`, `Voice model`, `Remember voices`, `Voices` | `b`: a different word for one of them (say which) |
| 2 | Which number does the owner have? | You are speaker 1 (key 1, the first lane), and the voices of Discord are `Speaker 2` to `Speaker 7`. The number in a name is its key. | `b`: the voices of Discord are `Speaker 1` to `Speaker 6` (keys 1 to 6), and you are the last lane with the key 7. `c`: you are the first lane with the key 1, and the voices are `Speaker 1` to `Speaker 6` with the keys 2 to 7 (the name and the key differ by 1). |
| 3 | `Word pop` with speakers: which word has the color of the speaker? | The words have the color of the speaker, and the current word has the highlight color (yellow) | `b`: the words are white, and the current word has the color of the speaker. The row `HIGHLIGHT` then goes away. |
| 4 | What folds in the timeline? | Each speaker lane folds alone. The video and the sound lanes fold together, as 1 thin row. | `b`: the video and each sound lane also fold alone, to a row of 20 px, in both tabs |
| 5 | Where are the actions of a line (`Split`, `Join`, `Remove`, the cells 1 to 7)? | In the tools row, in the place of the clip tools. The list has 12 to 14 rows. | `b`: in the panel, as today, with the cells as a third row. The tools row keeps the clip tools, and the list has 8 rows. |
| 6 | Which tab does a clip open with? | `Export`, as today. U opens the workspace. | `b`: the tab that you used last, so a second clip opens in the workspace |

### 22.20 Not in this version

| Left out | Reason |
|---|---|
| A name before a line on the video | The owner: no name before the line |
| The names of Discord | fn8 cannot read them: it records the sound of Discord, and it puts nothing in Discord |
| More than 7 speakers | The owner: 5 or 6 voices and the owner. The keys are 1 to 7. |
| More than 2 lines at the same time | The owner chose 2 lines. A third line waits. |
| A style, a size or a position for one speaker | 1 style for the clip keeps the panel small (section 18.20). A speaker has a color and a hidden state. |
| A swatch or a hue in a lane or in the list | The rule of the look: a hue shows on the picture and in a swatch only |
| Words in the bars, a zoom of the timeline | Section 18.20. The list has the words. |
| A fold for each sound lane alone | 1 fold for the video and the sound lanes is 1 click. Question 4 asks the owner. |
| A drag of a lane on a different lane to merge | A merge by a wrong drag is easy. `Merge into` is 2 clicks, and it has `Undo`. |
| A new order of the lanes | The order is the order of the keys |
| A key for each speaker to hide it, a key for the filter | H and Shift+H hide. Shift+1 to Shift+3 are the tracks. |
| An action to add a line by hand | Section 18.20. `Text` (T) adds words that the model did not find. |
| A question before `Merge into`, `Remove` of a voice and `Remove all` | Each has `Undo` for 8 s |
| A list of the clips of a voice, a search for a person in the library | It needs the speakers of each clip in the index. It is possible later. |
| The same name for 2 voices as 1 row | A second voice print with the same name goes to the same voice |
| A voice split of the `Game` track | The owner: no game voice lines (section 18) |
| A count of the speakers that the user gives before the split | The split finds the count. WP-SB3 measures if a given count is better. |
| The voice model on the graphics card | A new GPU path needs the yes of the owner first (`docs/workplan/COMMON.md`, rule 2.10) |
| An export of the voices to a different PC | The voice prints stay on this PC |

### 22.21 The build (WP-U12)

1. The workspace is the tab `Subtitles` of a clip with subtitles, as sections 22.4 to 22.12 give it: the speaker lanes and the thin row `VIDEO` in `ui/src/lib/components/Timeline.svelte`, the tools row `Line` in `ui/src/lib/screens/Editor.svelte`, the panel in `ui/src/lib/components/SubtitlesPanel.svelte`, the name of a speaker with the list of the voices in `SpeakerName.svelte`, the 2 slots on the picture in `VideoSubs.svelte`, and Settings > Subtitles in `ui/src/lib/screens/VoicesSection.svelte`.
2. The names of the engine (WP-SB4): the commands `voice_model`, `download_voice_model`, `cancel_voice_model_download`, `remove_voice_model`, `undo_remove_voice_model`, `split_voices`, `edit_speakers`, `list_voices`, `remove_voice`, `remove_all_voices`, `undo_remove_voices`; the event `voice_model`; the data `Subtitles.speakers`, `SubtitleLine.speaker`, `unsure` (`share`, `no_segment`, `limit`) and `share`, `Transcript.split` (`voices_found`, `speakers`, `segments`); the job kind `split_voices` and the step `splitting`; the config `subtitles.remember_voices`, `subtitles.own_name` and `ui.subtitles_workspace`. Each change of the speakers goes through `edit_speakers`, and the editor stores the answer as 1 step of `Undo`.
3. The rules that repeat a rule of the engine are in `ui/src/lib/speakers.ts`: the 2 slots (`placedLines`, the rule of the export), the rule of section 22.3 (rule 5), and the changes of `edit_speakers` for the browser mock. `bun test` compares them with the answers of the engine in `speaker_rules.json` (11 cases) and `speakers.json` (10 changes).
4. The color wheel (question 3): the button `Wheel` at the end of the swatches of each color control (the color of a speaker and `HIGHLIGHT`; the row `COLOR` of section 18.8 went away with rule 4 of section 22.9). The popover has the wheel (24 hues of 15 degrees, 6 rings of lightness from 90% to 40% with full saturation, White in the middle), the preview square, the value and `Done`. Each cell has straight edges. A click on a cell or an arrow key sets the color at once: Left and Right change the hue (Shift: 3 steps), Up goes to the lighter ring, Down to the darker ring. Esc, Enter and `Done` close it. The hex field stays below the swatches. A color that no cell has starts the keys at the nearest cell. The mockup is `editor-speakers-wheel.html`, and `check.py` and `ui/scripts/design-check.ts` fail when a part of the popover other than the cells and the preview square has a hue.
5. The progress of the voice split is an estimate of the engine (WP-SB4): the panel shows `~84%` and `~24.1/30.0 s · Discord`, and the progress bar has the text `About 84%` for a screen reader.
6. The checks: `bun test` (the slots, the changes, the first write of section 22.18 decision 5), `bun run design-check` (each mockup of this section next to the app, dark and light, with the rules of section 22.16), and `bun run timeline-check` (7 speaker lanes, the heights at 1280 x 800, a fold and an unfold, the player that keeps 160 px, the keys 1 to 7, U, J, X, Shift+Enter, H, Shift+H and Ctrl+Z).
7. Not proven: nobody used the build with a real voice model, a real party in Discord, or a real pointer and keyboard. The owner tests a package.

## 23. Motion in the fn8 window (WP-MO1, WP-MO2)

Status: approved by the owner on 2026-12-10 (answers in section 23.10) and built in WP-MO2 (section 23.11). Section 3.11 now reflects this build.

The owner asked on 2026-12-10: "what i want to do is add clean, responsive and fast animations to the app". The look stays black and white, monospace, square corners (`border-radius: 0`), modern terminal and minimal. When the owner approves this section, it replaces section 3.11. Until then, section 3.11 stays active.

Interactive demo (self-contained, dark and light, 4 variants, no network): `design/v2/motion/demo.html`.

### 23.1 Tokens

Every variant changes only these 8 tokens in `tokens.css`. No place has per-variant rules.

| Token | `Off` (and reduced motion) | `Snap` | `Quick` (recommended) | `Calm` | Use |
|---|---|---|---|---|---|
| `--dur-fast` | `0ms` | `60ms` | `100ms` | `140ms` | Progress `scaleX`, fold chevron turn, `Copied` check wipe, tooltip reveal |
| `--dur-enter` | `0ms` | `80ms` | `130ms` | `180ms` | Menus (`...`), popovers (`Queue`, `Keys`, `Wheel`), snackbar in, new clip card and new queue row reveal |
| `--dur-exit` | `0ms` | `60ms` | `100ms` | `130ms` | Menus, popovers, snackbar out, cleared queue rows out |
| `--dur-move` | `0ms` | `90ms` | `150ms` | `200ms` | Segmented and switch indicator glide, queue FLIP, grid FLIP, timeline lane fold FLIP, workspace swap |
| `--dur-screen` | `0ms` | `110ms` | `180ms` | `240ms` | Library to Editor shared-element View Transition (and back) |
| `--ease-out` | `linear` | `linear` | `cubic-bezier(0.2, 0, 0, 1)` | `cubic-bezier(0.16, 1, 0.3, 1)` | Entrances, FLIP moves, indicator glides, screen morph |
| `--ease-in` | `linear` | `linear` | `cubic-bezier(0.4, 0, 1, 1)` | `cubic-bezier(0.4, 0, 1, 1)` | Exits (menus, popovers, snackbar, removed rows) |
| `--ease-linear` | `linear` | `linear` | `linear` | `linear` | Progress fills (`scaleX`) and opacity cross-fades |

Changes to existing tokens in `design/v2/tokens.css`:

| Existing token | Action | Reason |
|---|---|---|
| `--dur-instant` (`0ms`) | Keep | Hover, press, focus, selection, drag, initial load and scroll stay instant. |
| `--dur-progress` (`100ms`) | Replace with `--dur-fast` | The 2 progress fills (`.progress-fill` and `.queue-meter-fill`) move from `width` to `transform: scaleX()` and use `--dur-fast` with `--ease-linear`. |
| `--dur-confirm` (`2000ms`) | Keep | State lifetime for `Copied` and the 2 px frame of a new card. Not an animation duration. |
| `--dur-snackbar` (`4000ms`) | Keep | State lifetime of a snackbar. Unchanged under reduced motion. |
| `--dur-undo` (`8000ms`) | Keep | State lifetime of a snackbar with `Undo`. Unchanged under reduced motion. |
| `--dur-tray-flash` (`1000ms`) | Keep | State lifetime of the tray `saving` flash. Unchanged under reduced motion. |

Reduced motion (`@media (prefers-reduced-motion: reduce)`) and `:root[data-motion="off"]` set all 5 animated duration tokens (`--dur-fast`, `--dur-enter`, `--dur-exit`, `--dur-move`, `--dur-screen`) to `0ms`. Script reads one helper before calling `document.startViewTransition` or Svelte `flip` so reduced motion runs zero animations.

### 23.2 Rules (binding)

1. Animate only a response to the user or a change of state. Never fade in elements on initial load or on scroll.
2. Zero work while idle. No `infinite` animation, no keyframe loop and no decorative `requestAnimationFrame` loop. An idle fn8 window repaints nothing (`docs/research/perf-audit-ui.md`, section 2, item 2).
3. Compositor properties only: `transform`, `opacity` and `clip-path`. Never animate `width`, `height`, `left`, `top`, `right`, `bottom`, `margin`, `padding`, `border-width`, `background-color`, `box-shadow` or `filter`.
4. Input never waits for an animation. A click, key or hover reacts in the same frame. Every animation can be interrupted mid-flight and starts from the current state.
5. Hover and press stay instant (`0ms`).
6. No floaty springs, no bounce and no overshoot. Every `cubic-bezier(x1, y1, x2, y2)` keeps `0 <= y1 <= 1` and `0 <= y2 <= 1`.
7. Grayscale only and square corners (`border-radius: 0`) during every frame of every animation. No glow, no blur, no shadow loops and no animated gradients.
8. No new npm dependency. WP-MO2 uses CSS transitions, Svelte 5 built-ins (`svelte/transition`, `svelte/animate` with `flip`) and the same-document View Transitions API (`document.startViewTransition` in Chromium / WebView2).
9. `prefers-reduced-motion: reduce` gives `0ms` for all 8 places.

### 23.3 Places that move (8 places, most useful first)

| # | Place | Why it helps the user | Motion and properties | Tokens | Primitive for WP-MO2 |
|---|---|---|---|---|---|
| 1 | Screen change: Library to Editor (and back) | Keeps spatial continuity between the clicked clip card and the player so the user never loses track of which clip opened. | Shared-element morph on `view-transition-name: clip-picture` (`.thumb` to `.picture` and back); chrome does an opacity cross-fade. A second navigation calls `skipTransition()` first. | `--dur-screen`, `--dur-fast`, `--ease-out`, `--ease-linear` | `document.startViewTransition` in `App.svelte` |
| 2 | Selected cell of a segmented control or switch (`Off`/`Auto`/`On`, `Off`/`On`, speaker `1` to `7`) | Confirms direction and active value on click or arrow key without color or glow. | One inverse indicator behind the cells glides with `transform: translateX() scaleX()`. Text weight and color flip on the click frame. Interruptible mid-glide. | `--dur-move`, `--ease-out` | CSS `transform` indicator in `Segmented.svelte` and `Switch.svelte` |
| 3 | Menus (`...`), popovers (`Queue`, `Keys`), tooltips (`?`) and the `Wheel` popover | Anchors the floating surface to the control that opened it instead of popping a detached box. | Directional rectangular shutter wipe (`clip-path: inset(0 0 100% 0)` down, `inset(100% 0 0 0)` up) plus `opacity: 0` to `1`. Tooltips use `--dur-fast`. | `--dur-enter`, `--dur-exit`, `--dur-fast`, `--ease-out`, `--ease-in` | CSS / Svelte transition on `.menu`, `.queue`, `.keys-list`, `.wheel-pop`, `.tip` |
| 4 | Snackbar in and out | Draws quiet peripheral attention above the status bar without pulling focus. | Enters with `transform: translateX(-50%) translateY(6px)` + `clip-path: inset(100% 0 0 0)` + `opacity: 0` to resting state; retracts downward on close or expiry. | `--dur-enter`, `--dur-exit`, `--ease-out`, `--ease-in` | Svelte custom compositor transition in `Snackbar.svelte` |
| 5 | Export queue rows: add, finish, reorder, clear | Shows a finished job moving below the divider and the next queued job promoting to the top without forcing the user to re-read every row. | Reordering rows slide with `transform: translateY()` (FLIP); added rows wipe in with `clip-path` + `opacity`; cleared rows exit with `opacity: 0` + `transform: translateX(8px)`. Moving rows keep an opaque surface background. | `--dur-move`, `--dur-enter`, `--dur-exit`, `--ease-out`, `--ease-in` | Svelte `animate:flip` + compositor transitions in `Queue.svelte` |
| 6 | New clip card after F8 | Shows the new clip landing at the top left of `TODAY` and shows where the older cards moved. | Sibling cards shift to their new grid cells with FLIP `transform: translate(dx, dy)`; the new card wipes in with `clip-path: inset(0 0 100% 0)` + `opacity: 0` and holds its 2 px `.is-new` frame for `--dur-confirm` (2 s). | `--dur-enter`, `--dur-move`, `--ease-out` | Svelte `animate:flip` + shutter transition in `Library.svelte` |
| 7 | Timeline: fold and unfold of speaker and clip lanes, and the `Subtitles` workspace | Keeps track of vertical lane shifts when folding a speaker (`24 px` / `44 px`), folding video and sound lanes (`20 px`), or switching tabs (`Export` / `Subtitles`). | Zero `height` animation. The DOM snaps to target height in 1 frame: `.fold-btn .ico` turns `transform: rotate(0deg)` to `90deg`; the revealed waveform or lane wipes in with `clip-path`; lower lanes slide with FLIP `transform: translateY()`; active panel tab underline slides with `transform: translateX() scaleX()`. | `--dur-fast`, `--dur-move`, `--ease-out` | CSS `transform` + FLIP in `Timeline.svelte` and `SubtitlesPanel.svelte` |
| 8 | Progress fills and `Copied` confirmation | Removes the last 2 layout-animating `width` transitions and gives crisp feedback on `Copy`. | `.progress-fill` and `.queue-meter-fill` use `width: 100%`, `transform-origin: left center` and `transform: scaleX(var(--progress))`. The check icon of `Copied` wipes left-to-right (`clip-path: inset(0 100% 0 0)` to `inset(0)`) for 1 run; button stays `Copied` for `--dur-confirm` (2 s). | `--dur-fast`, `--ease-linear`, `--ease-out` | CSS `scaleX` + single-run `@keyframes check-wipe` |

Boundary with performance packages (WP-PF): the playhead `left` to `transform` optimization in `Timeline.svelte` belongs to WP-PF, not WP-MO1 or WP-MO2.

### 23.4 What does not move (`0ms`)

1. Hover, press, active state and focus outlines (`:hover`, `:active`, `:focus-visible`).
2. Initial screen mount when `fn8-ui.exe` opens, and scrolling the clip grid, games list or settings.
3. Direct manipulation: dragging trim handles, splits, crop frame, text items, sliders and playhead scrubbing.
4. Multi-select card highlights (`Space`, `Ctrl+click`, `Shift+click`) and search match highlights.
5. Idle recorder status, `Saving` indicator and error info bars (never pulse or blink).
6. The timeline (speaker and clip lane folds, the `Subtitles` workspace swap, and the panel tabs).

### 23.5 Variants

The owner compares 4 presets (3 motion variants and `Off` as the reference) in `design/v2/motion/demo.html`. Every preset changes only the 8 tokens in section 23.1.

| Variant | Range | Curve | Character |
|---|---|---|---|
| `Off` | `0ms` | `linear` | Reference (current section 3.11 and `prefers-reduced-motion: reduce`). |
| `Snap` | `60` to `110 ms` | `linear` | Most terminal and mechanical: crisp linear shutter with zero deceleration tail. |
| `Quick` (recommended) | `100` to `180 ms` | `cubic-bezier(0.2, 0, 0, 1)` | Fast and responsive with sharp deceleration into place and zero overshoot. Recommended default. |
| `Calm` | `140` to `240 ms` | `cubic-bezier(0.16, 1, 0.3, 1)` | Slightly longer spatial continuity for shared-element and FLIP moves, still under 250 ms with zero overshoot. |

The demo page (`design/v2/motion/demo.html`) works in a 1000 px frame with no server, dark theme first, a `Light` toggle (`T`), variant keys `1` to `4`, a `0.25x` slow-inspection toggle (`S`), and dedicated replay buttons and keys (`E`, `B`, `M`, `N`, `Q`, `F`, `L`, `P`) for all 8 places.

### 23.6 Change to section 3.11 (proposal, waiting for the owner)

When the owner approves this section and picks a variant, section 3.11 becomes:

1. Hover, press, focus, selection, drag, initial load and scroll have no animation (`--dur-instant: 0ms`).
2. Only the 8 state-change places of section 23.3 move, using only compositor properties (`transform`, `opacity`, `clip-path`), the 8 motion tokens of section 23.1, and zero idle loops.
3. Every animation is interruptible and never blocks input.
4. `prefers-reduced-motion: reduce` (and `Motion: Off` if approved in Settings > App) sets all 5 animated duration tokens to `0ms`.
5. State lifetimes stay unchanged: 2 s for `Copied` and a new card (`--dur-confirm`), 4 s for a snackbar (`--dur-snackbar`), 8 s with `Undo` (`--dur-undo`), and 1 s for the tray flash (`--dur-tray-flash`).

### 23.7 Check rules for WP-MO2

WP-MO2 adds these 8 checks to `design/v2/check.py` and `ui/scripts/design-check.ts`, together with one self-test bad input for each check so every check is proven to fail when its limit is exceeded.

| # | Rule | Fails when | Self-test bad input |
|---|---|---|---|
| 1 | `motion-property` | Any CSS `transition`, `transition-property` or `@keyframes` declaration in product styles animates a property outside `{transform, opacity, clip-path, none}` (for example `all`, `width`, `height`, `left`, `top`, `margin`, `padding`, `background-color`, `box-shadow`, `filter`). | `.progress-fill { transition: width var(--dur-fast) linear; }` and `.card { transition: all var(--dur-enter) linear; }` |
| 2 | `motion-duration` | Any product CSS rule uses a non-zero literal duration instead of an approved `--dur-*` token, or any motion duration token (excluding state lifetimes) exceeds `--dur-screen` or `300ms`. | `.menu { transition: opacity 400ms linear; }` and `:root { --dur-screen: 450ms; }` |
| 3 | `motion-idle` | Any stylesheet uses `infinite` in an `animation` or `animation-iteration-count` rule, or an idle screen in the headless browser has `document.getAnimations().length > 0` after settling. | `@keyframes blink { 50% { opacity: 0.4; } } .status { animation: blink 1s linear infinite; }` |
| 4 | `motion-curve` | Any `cubic-bezier(x1, y1, x2, y2)` has `y1 < 0`, `y1 > 1`, `y2 < 0` or `y2 > 1` (overshoot or spring bounce), or a product rule uses a raw timing curve outside `tokens.css` instead of `--ease-out`, `--ease-in`, `--ease-linear` or `linear`. | `:root { --ease-out: cubic-bezier(0.34, 1.56, 0.64, 1); }` |
| 5 | `motion-reduced` | `@media (prefers-reduced-motion: reduce)` in `tokens.css` omits any of `--dur-fast`, `--dur-enter`, `--dur-exit`, `--dur-move` or `--dur-screen` as `0ms`, or any of those 5 tokens computes to non-zero under `emulateMedia({ reducedMotion: "reduce" })`. | Removing `--dur-move: 0ms;` from `@media (prefers-reduced-motion: reduce)` |
| 6 | `motion-grayscale` | Any `@keyframes` block, `::view-transition*` rule or animated state introduces a color with `R != G` or `G != B` (outside `.footage`, `.sub-swatch > i`, `.wheel-cell` and `.wheel-preview`), or introduces a `box-shadow` or `filter` glow. | `@keyframes flash { from { color: #3b82f6; } to { color: #ffffff; } }` |
| 7 | `motion-instant-input` | Any `:hover`, `:active` or `.is-hover` rule declares a non-zero `transition-duration` or `animation`. | `.btn:hover { transition: opacity var(--dur-fast) linear; }` |
| 8 | `motion-no-load-stagger` | Any screen (`Library`, `Editor`, `Settings`, `FirstRun`) has active entrance animations (`document.getAnimations().length > 0`) on initial mount without user interaction. | `.clip-card { animation: card-in var(--dur-enter) var(--ease-out); }` on mount |

### 23.8 Files in `design/v2/motion/`

1. `design/v2/motion/demo.html`: one self-contained interactive showcase (inline CSS and JS, zero network requests, under 300 KB).
2. `design/v2/motion/build_demo.py`: reproducible generator that builds `demo.html` from `tokens.css`, `components.css`, `screens/mock.css` and `build.py`.
3. `design/v2/motion/verify_demo.py`: headless Chromium verifier (checks zero radius, grayscale, monospace font, zero overflow at 1000 px, zero idle animations, reduced-motion zero override, static CSS motion rules) and mid-motion PNG frame capture.
4. `design/v2/motion/frame-1-screen-morph.png`, `frame-2-segmented-and-surfaces.png`, `frame-3-queue-and-f8-flip.png`: mid-motion frames captured in headless Chromium at 1000 px width.

### 23.9 Questions for the owner

Each question lists the recommended choice first (`A`). Reply with the letters.

| # | Question | A (recommended) | Other choices |
|---|---|---|---|
| 1 | Which motion variant feels best in `demo.html`? | `Quick` (100 to 180 ms, sharp ease-out `cubic-bezier(0.2, 0, 0, 1)`) | `B`: `Snap` (60 to 110 ms, `linear`). `C`: `Calm` (140 to 240 ms, deeper ease-out). `D`: `Off` (keep 0 ms everywhere). |
| 2 | Add a `Motion` switch (`Off` / `On`) in `Settings > App` below `Theme`? | Yes: `Motion` switch (`Off` / `On`, default `On`; Windows reduced motion still forces `Off`). | `B`: No setting in fn8; follow Windows `prefers-reduced-motion: reduce` only. |
| 3 | Keep the Library to Editor shared-element morph (place 1)? | Yes: the clicked clip card morphs into the player with `document.startViewTransition`. | `B`: Fast opacity cross-fade only (`--dur-fast`). `C`: Instant `0ms` screen change. |
| 4 | Keep timeline lane fold and `Subtitles` workspace motion (place 7)? | Yes: chevron rotation, waveform wipe and FLIP lane shift (zero height animation). | `B`: Chevron rotation only; lanes snap at `0ms`. `C`: Instant `0ms` in the timeline. |
| 5 | Keep the clip grid FLIP shift when a new clip arrives after F8 (place 6)? | Yes: sibling cards FLIP-shift and the new card wipes in with its 2 s frame. | `B`: New card wipes in only; sibling cards snap. `C`: Instant `0ms` with the 2 s frame as today. |

### 23.10 The owner's answers (form, 2026-12-10, binding)

| # | Answer | Effect on the build |
|---|---|---|
| 1 | `Quick` | The `Quick` column of section 23.1 is the token set of the app. `Snap` and `Calm` are not built. |
| 2 | Yes: a `Motion` switch in Settings > App, On by default | New setting `ui.motion` (default `true`). `Off` sets `:root[data-motion="off"]` (all 5 animated durations `0ms`). Windows reduced motion still gives `0ms` with the switch On. |
| 3 | Yes: the clip card grows into the player | Place 1 is built with `document.startViewTransition`. |
| 4 | `C`: instant in the timeline | Place 7 is NOT built. Timeline fold, unfold and the `Subtitles` workspace stay `0ms`, as today. |
| 5 | Yes: the other cards shift and the new card wipes in | Place 6 is built with `animate:flip` and the shutter. |

So 7 of the 8 places of section 23.3 move (1 to 6 and 8). Section 23.4 gets one more line: the timeline (folds, the workspace swap, the panel tabs) does not move.

### 23.11 The build (WP-MO2)

1. Tokens (`ui/src/styles/tokens.css`, `design/v2/tokens.css`): the 8 `Quick` tokens of section 23.1 replace `--dur-progress`. `:root[data-motion="off"]` and `@media (prefers-reduced-motion: reduce)` set all 5 animated durations to `0ms`. State lifetimes stay unchanged.
2. Helper (`ui/src/lib/motion.ts`): reads `data-motion` and `prefers-reduced-motion`, returns token durations in ms, provides compositor-only Svelte transitions (`shutter`, `snackTransition`, `queueRowIn`, `queueRowOut`, `cardShutterIn`) and `syncIndicator`, and wraps `document.startViewTransition` with `skipTransition()` before each new navigation.
3. The 7 built places:
   - Place 1 (`App.svelte`): Library to Editor shared-element View Transition (`view-transition-name: clip-picture`) and back, with `::view-transition { pointer-events: none; }` so input never waits.
   - Place 2 (`Segmented.svelte`, `Switch.svelte`, speaker `1` to `7` in `Editor.svelte`): sliding inverse indicator (`transform: translateX() scaleX()`).
   - Place 3 (`Menu.svelte`, `Queue.svelte`, `KeysList.svelte`, `ColorWheel.svelte`, `.tip` in `app.css`): directional `clip-path` + `opacity` shutter.
   - Place 4 (`Snackbar.svelte`): bottom-edge `transform` + `clip-path` + `opacity` reveal and retract.
   - Place 5 (`Queue.svelte`): `animate:flip` row reorder with opaque `.job` surface, shutter row enter, and slide+fade row exit.
   - Place 6 (`Library.svelte`): `animate:flip` grid shift and new-card shutter wipe on F8 and highlight saves, keeping the 2 s `.is-new` frame.
   - Place 8 (`components.css`, `app.css`, `CapMeter.svelte`, `ClipCard.svelte`, `Editor.svelte`, `Library.svelte`, `Queue.svelte`, `Settings.svelte`, `StatusBar.svelte`, `SubtitlesPanel.svelte`, `VoicesSection.svelte`): all progress fills moved from `width` to `transform: scaleX(var(--progress))`, plus single-run `check-wipe` on `Copied`.
   - Place 7 is not built (`Timeline.svelte` and `SubtitlesPanel.svelte` keep `0ms`).
4. Setting (`ui.motion`, default `true`): added to `UiConfig` in `crates/fn8-types/src/config.rs`, persisted in `crates/fn8-ui/src/config_store.rs`, covered in `crates/fn8-ui/tests/contract.rs`, `ui/src/lib/types.ts`, `ui/src/lib/contract.test.ts` and `ui/src/lib/fixtures/config.json`. The `Motion` switch sits below `Theme` in `Settings > App` (`Settings.svelte` and `design/v2/screens/settings-app*.html`) and updates `data-motion` on `<html>` at once.
5. Checks (`design/v2/check.py`, `ui/scripts/design-check.ts`, `ui/scripts/settings-check.ts`): all 8 rules of section 23.7 plus `motion-timeline-instant` (9 rules total), each with self-test bad inputs that fail, plus headless checks for 0 idle animations after 1 s, 0 animations on mount, 0 ms tokens and 0 animations under reduced motion and `ui.motion = false`, and mid-flight click+`Esc` interruption.

## 24. Editor navigation and inline rename by clip name (WP-NV1)

Status: approved by the owner (form, 2026-12-10) and built in WP-NV1.

The owner said on 2026-12-10: "when i'm in highlights, and press back, it goes to the library, making me click on highlights again and navigate to the clip i was watching. would be nice to rename clips, navigate to the next clip after watching it."

Binding choices from the owner's form:

1. Back (the header button and `Esc`) returns to the same list (`Clips` or `Highlights`), with the same game filter, search, sort and favorites filter, and focuses the card of the clip that was open.
2. Click the clip name in the editor header to rename it (the same inline rename that `F2` and `More` > `Rename` start).
3. `Prev` and `Next` buttons in the editor header (keys `PageUp` and `PageDown`). Nothing jumps by itself (no automatic jump at the end of a clip, no `Play next` switch).

### 24.1 New words

| Word | Where | Hint | `title` | Meaning |
|---|---|---|---|---|
| `Prev` | Editor header, after Back | `PgUp` | `Previous clip (PageUp)` | Open the previous clip in the list order |
| `Next` | Editor header, after `Prev` | `PgDn` | `Next clip (PageDown)` | Open the next clip in the list order |
| `Prev/Next` | Editor `Keys` list | `PageUp/PageDown` | | Previous or next clip in the list order |

### 24.2 Editor header layout

Height 44 px. From left to right:

1. Back: arrow with the hint `Esc`.
2. `Prev` with the hint `PgUp`. Disabled on the first clip of the order and when the editor opened with no list.
3. `Next` with the hint `PgDn`. Disabled on the last clip of the order and when the editor opened with no list.
4. Heading (`.editor-heading`): the clip name (`.editor-title` > `button.editor-title-btn`, `data-content`) and the metadata line (`.editor-meta`, `data-content`).
5. Optional highlight tag, size badge, optional `Keep` (`K`), `Copy` (`Ctrl+C`), and `More`.

Rules for the clip name button (`.editor-title-btn`):

1. Looks like plain title text at rest (transparent background, zero border, zero padding, zero radius, no new icon).
2. Shows its rename affordance only on `:hover` and `:focus-visible` with a grayscale underline (`text-decoration: underline; text-underline-offset: 2px;`), instant (`0ms`).
3. `aria-label` names the action and the clip (`Rename <title or game>`). `title` reads `Rename (F2)`.
4. A click starts the same inline rename input (`.input--title`) that `F2` and `More` > `Rename` start, with the same `Enter` (save), `Esc` (cancel) and blur (save) rules.

### 24.3 Library state survival and Back focus

1. The Library stores `list`, `game`, `searchText`, `query`, `sort`, `favoritesOnly`, `expiresOnly` and `focusPath` in shared app state (`ui/src/lib/app.svelte.ts`) so they survive unmounting the Library while the Editor is open.
2. When the Library opens a clip, it stores the ordered clip paths of the visible grid (`editorOrder`), the index of the open clip (`editorIndex`), and `returnPath` / `returnIndex`.
3. Leaving the Editor via Back or `Esc` restores the Library list and filters, focuses the card of the clip that was open (`returnPath`), and scrolls it into view (`block: "nearest"`).
4. If the clip that was open left the list (deleted, kept out of `Highlights`, or expired), the Library focuses the card at its old index, or the last card if that index is past the end.
5. Back keeps the shared-element View Transition of place 1 (section 23.3): the returning card is scrolled into view before the transition takes its snapshot so the morph lands on the visible card.

### 24.4 Prev and Next behavior

1. `Prev` (`PageUp`) opens `editorOrder[editorIndex - 1]`. `Next` (`PageDown`) opens `editorOrder[editorIndex + 1]`.
2. There is no wrap: `Prev` is disabled at index `0` and `Next` is disabled at the last index.
3. When the Editor opens without a list (a hash typed by hand, a snackbar `Edit`, or the export queue), `editorOrder` is empty and both `Prev` and `Next` are disabled.
4. Back after `Prev` or `Next` presses focuses the clip that is open now, not the first clip that opened the Editor.
5. `Prev` and `Next` leave the clip by the same rules as `Esc`: pending debounced edits flush to the backend on unmount, a highlight hold releases, an open rename saves on blur, and a running Save job keeps running in the queue. There is no confirmation dialog.
6. `Prev` and `Next` are not a new motion place (section 23): the clip changes at once with no View Transition.

### 24.5 Keys

Added to the `Keys` list of the editor (`EDITOR_KEYS` and `WORKSPACE_KEYS`, right before `Esc` `Back`):

| Key | Text | What it does |
|---|---|---|
| PageUp/PageDown | `Prev/Next` | Open the previous or next clip in the Library order |

1. `PageUp` and `PageDown` do nothing at the ends of the order or when the Editor opened with no list.
2. `PageUp` and `PageDown` must not fire while the user types (clip rename field, subtitle text field, text overlay field, speaker name field, custom number fields, search).
3. No key conflict: `PageUp` and `PageDown` were unused in the editor.

### 24.6 Checks (WP-NV1)

1. Unit tests (`ui/src/lib/navigation.test.ts`, `ui/src/lib/editor_keys.test.ts`): `Prev`/`Next` bounds and no-wrap, no-list disabled, return-focus fallback when a clip leaves the list, and `PageUp`/`PageDown` in `EDITOR_KEYS` and `WORKSPACE_KEYS` with zero conflicts.
2. Headless browser check (`ui/scripts/nav-check.ts`, `bun run nav-check`): verifies `Highlights` + game filter + 3rd card + `Esc` focus and viewport visibility, 2 `Next` presses + `Esc` focusing the 5th card, `Prev`/`Next` disabled at first/last and without a list, `PageUp`/`PageDown` ignored at ends and while renaming, click-name inline rename persisting back to the Library card, and deleted-clip index fallback.
3. `python design/v2/check.py`, `bun run design-check`, `bun run timeline-check`, `bun run settings-check` and all motion checks of section 23.7 keep passing.

## 25. Mic level: a bar in Settings > Audio that moves when you speak (WP-D18)

Status: built with way 2 (WP-U15). The owner answered the 3 questions of section 25.13 on 2026-12-11. Where this section names way 1 (the recorder), way 2 is correct for the build: the app reads the microphone while Settings > Audio shows.

The owner said on 2026-12-11, in this order: "would also like to see if there's a microphone regression, seemingly, a lot of my recent clips don't pick up my microphone anymore", then "also would like to add a mic check". In a form the owner then chose only "A level bar in Settings > Audio that moves when you speak". The owner did NOT choose: a warning when the mic gives no sound, a line in PC check, a 5 s test recording.

The cause of the silent clips: the microphone stream of the recorder stopped, and fn8 did not see it. WP-A9 (`crates/fn8-audio/src/mic_watch.rs`) repaired it: the recorder opens the microphone again after a read error or 2 s with no packet, tries again every 2 s, and notes 10 s of only silent packets. This section uses those states.

The design in 8 lines:

1. Settings > Audio gets 1 row, `Mic level`, right below `Mic device`. It is not a control.
2. The bar has 30 square cells of 2 dB, from -60 dB at the left to 0 dB at the right. A lit cell has the text color.
3. The last 3 cells (above -6 dB) are hatched while they are not lit. A peak in the top cell shows the inverse cell `Loud`. No hue.
4. 1 cell above the bar is the peak mark: the highest level of the last 2 s. A number at the left of the bar gives it: `-9 dB`.
5. While no sound comes, the frame of the bar is dashed, no cell is lit, and 1 word with a mark says why: `Muted`, `Reconnecting`, `Cannot open`, `Buffer off`, `Off`, `Not running`.
6. The level comes from the recorder, from the stream that goes into the clip (way 1, recommended). The bar thus shows what each clip gets.
7. The bar gets 10 updates each second, rises at once and falls 4 dB each update. No CSS transition, no loop, no work while the page is closed.
8. A screen reader reads the bar as a meter with 1 value, and hears a change of the state once.

If this section and sections 1 to 24 disagree, this section is correct.

### 25.1 New words (the owner must say yes)

| # | Word | Where | Meaning |
|---|---|---|---|
| 1 | `Mic level` | The name of the new row of Settings > Audio | The sound level of the microphone, as the buffer gets it |
| 2 | `Loud` | An inverse cell at the left of the bar | A peak reached the top cell (above -2 dB): the voice can distort |
| 3 | `Muted` | The state word, with the exclamation mark on mid gray | The microphone sent only silence for 10 s |
| 4 | `Reconnecting` | The state word, with the waiting mark | The stream stopped, and the recorder opens the microphone again |
| 5 | `Cannot open` | The state word, with the inverse cross | The recorder cannot open a microphone, and it tries again every 2 s |

Words of sections 1 to 24 with a new place: `Buffer off` (section 19.7), `Off`, `Not running` (section 19.7).

The level is data: `-9 dB`. The names of the devices are data: the mockups show invented names (`Headset Mic`).

### 25.2 Mockups

10 pages, each in dark and light (20 screenshots in `design/v2/screenshots/`). Each level and each device name is invented: `build.py` reads no device and no sound.

| Mockup | Content |
|---|---|
| `settings-audio-mic.html` | A game records, and the owner speaks: the bar at -14 dB, the peak mark at -9 dB. The tooltip is open. |
| `settings-audio-mic-silence.html` | A game records, and the owner says nothing: the noise of the room lights 2 cells (-57 dB) |
| `settings-audio-mic-loud.html` | A loud peak: the bar at -3 dB, the peak mark in the top cell, `Loud`, and the tooltip of `Loud` |
| `settings-audio-mic-muted.html` | `Muted`, with its tooltip |
| `settings-audio-mic-reconnecting.html` | `Reconnecting`, with its tooltip |
| `settings-audio-mic-cannot-open.html` | `Cannot open`: no microphone opens. `Mic device` reads `Default`. |
| `settings-audio-mic-buffer-off.html` | Way 1: fn8 waits for a game (`Auto`), so the bar is still and reads `Buffer off` |
| `settings-audio-mic-off.html` | `Microphone` is off: `Mic device` is disabled, and the bar reads `Off` |
| `settings-audio-mic-app.html` | Way 2 (question 1, B): fn8 waits for a game, and the bar moves, because the app reads the microphone. The new tooltip of `Microphone` is open. |
| `components-mic.html` | A sheet: the bar at 4 levels, each state with its tooltip, the motion of 1 word in 8 moments, a change of `Mic device`, way 2, and the table of the states |

`settings-audio.html` did not change: it shows Settings > Audio of version 2. The mockups of this section show the rows as WP-U13 built them: `Source`, `Discord voice`, `Microphone`, `Mic device`, `Mic level`, `Loudness`, `Balance`.

### 25.3 Where the level comes from (question 1)

A bar needs the sound of the microphone. 2 ways exist.

| | Way 1: the recorder (recommended) | Way 2: the app |
|---|---|---|
| Who reads the microphone | The recorder, from the stream of the buffer. It already reads it. | `fn8-ui.exe` opens a second stream while Settings > Audio is open |
| With the buffer off | The bar is still and reads `Buffer off` | The bar moves |
| What the bar proves | The clip gets this sound | The device gives sound. The stream of the buffer can still be dead. |
| The fault of 2026-12-11 (a dead stream in the recorder) | The bar shows `Reconnecting`, or no sound | The bar moves, and the clip stays silent |
| Windows microphone mark | Only while the buffer is on, as today | Also while the page is open with the buffer off |
| Tooltip of `Microphone` | No change | `Adds the microphone, which fn8 opens while the buffer is on or while this page is open.` |
| New code | A peak in the drain of the recorder, 1 request, 1 event | A capture stream in the app (WASAPI), its own reopen and its own states |
| Cost while a game runs | 1 comparison for each sample of the microphone, only while the page is open, and about 10 short lines each second on the pipe (not measured) | A second capture stream and a thread in the app while the page is open (not measured) |

The recommendation is way 1, because the owner asked for a check of the clips: "a lot of my recent clips don't pick up my microphone anymore". Only the stream of the buffer can show that a clip gets the voice. Way 2 can show a moving bar while the clips stay silent. The owner usually has `Auto`, so with way 1 the bar moves while a game runs: the owner opens fn8 during a match, or the owner selects `On` for a moment.

Option C of question 1 uses both: way 1 while the buffer records, way 2 while it is off. It has the cost and the code of both ways.

### 25.4 The row `Mic level`

1. Place: right below `Mic device`, above `Loudness`. The row has the height of each row (44 px).
2. From left to right: the name `Mic level` and its help glyph, then at the right edge the text part and the bar.
3. The bar is at the right edge, as each control of Settings. Its size is 244 x 18 px: 30 cells of 6 x 12 px with gaps of 2 px, 2 px padding and a 1 px frame.
4. The text part at the left of the bar has a fixed width of 136 px and is aligned to the right. A state word or `Loud` never moves the bar.
5. The row shows in each state. While `Microphone` is off, the row stays and reads `Off`, so that the owner sees why no voice comes.

### 25.5 The bar

1. Scale: cell k (1 to 30) is lit when the level is above -60 + 2 (k - 1) dB. -60 dB and lower lights no cell. 0 dB lights 30 cells.
2. Levels: the recorder sends the peak of each 100 ms window, in dB below full scale (dBFS), as an integer, clamped to -60 to 0. The peak is the largest absolute sample value of all channels. It is not RMS and not LUFS: a peak shows the risk of distortion.
3. Lit cell: `--text`. Cell that is not lit: `--sunken`. Frame: `--stroke-control`, 1 px. Background inside the frame: `--bg`.
4. Near the limit: the last 3 cells (above -6 dB) have a hatch (`--text-tertiary` lines on `--sunken`, `--hatch-step`) while they are not lit. A lit cell there is solid, as each lit cell.
5. Peak mark: 1 cell with `--text`, alone above the lit cells: the highest level of the last 2 s. When the bar reaches it, it is a lit cell like the others.
6. Readout: the level of the peak mark as `-9 dB`, at the left of the bar, `--font-caption`, `--text-secondary`, 6 characters wide (`-60 dB` is the widest). It changes at most when the peak mark changes.
7. `Loud`: an inverse cell (`--inv`, `--on-inv`, `--font-caption-strong`, 20 px high) at the left of the readout. It shows while the peak mark is in the top cell (a peak above -2 dB). It thus holds for 2 s after the last loud peak.
8. No sound (each state of section 25.6 other than `Live`): the frame is dashed, no cell is lit, no peak mark, no readout, no `Loud`. The state word and its mark take the text part.

The mockups show a whole number of cells. The build sets the classes `is-lit` and `is-peak` on the cells. It does not draw a part of a cell.

### 25.6 States

The app selects the first line that applies.

| # | State | When | Word and mark | Tooltip of the help glyph | `aria-valuetext` |
|---|---|---|---|---|---|
| 1 | Not running | The app has no connection to the recorder | `Not running` | `The recorder is not running, so fn8 cannot read the microphone.` | `Not running` |
| 2 | Off | `audio.microphone` is false | `Off` | `Microphone is off, so clips have no voice.` | `Off` |
| 3 | Buffer off (way 1) | `Status.state` is not `buffering` or `saving` (the mode `Off`, or `Auto` with no game) | `Buffer off` | `fn8 reads the microphone only while the buffer records, so the bar moves while a game runs.` | `Buffer off` |
| 4 | Cannot open | `Status.mic` is `failed` | `Cannot open`, the inverse cross | `fn8 cannot open a microphone and tries again every 2 s, so check the cable and Mic device.` | `Cannot open` |
| 5 | Reconnecting | `Status.mic` is `reopening`, or `off` while the buffer records (the first open) | `Reconnecting`, the waiting mark | `The microphone stopped, so fn8 opens it again, and clips have no voice until then.` | `Reconnecting` |
| 6 | Muted | `Status.mic` is `muted` | `Muted`, the exclamation mark on mid gray | `The microphone sends only silence for 10 s, so check its mute button and the microphone access of Windows.` | `Muted` |
| 7 | Live | `Status.mic` is `open` | No word. `Loud` while the peak mark is in the top cell. | `The sound that the buffer gets from this microphone, so each clip has this level.` With `Loud`: `The voice is near the limit and can distort, so lower the gain of the microphone.` | `-9 dB`, with `Loud`: `-1 dB, loud` |

Way 2 changes state 3: the bar moves with the level from the app, and the tooltip of state 7 is `The sound of this microphone, also with the buffer off, while this page is open.`

Before `Muted` (the first 10 s of only silence), the bar is in the state `Live`: no cell is lit, and the readout reads `-60 dB`. The noise of a room usually gives a peak above -60 dB with a microphone at a usual gain (not measured on the owner's microphone). Thus 1 or 2 lit cells that move a little mean "the microphone works, the room is quiet", and a still `-60 dB` means "no sound, or a very quiet microphone".

A change of `Mic device`: the app saves the setting, the recorder opens the new microphone, the state is `Reconnecting` up to the first packet, then `Live` with the level of the new microphone. With `Missing` (the saved device is gone), the bar shows the default device, which the recorder then uses.

### 25.7 Motion

Section 23 applies. The bar is data, as a progress fill: its updates are not an animation of section 23.3.

1. Updates: 10 each second, 1 for each 100 ms window of the recorder.
2. Rise: at once. The bar takes a higher level in the same update.
3. Fall: at most 4 dB (2 cells) in 1 update, 40 dB each second. After a word, the bar is down in about 1.2 s.
4. Peak mark: it takes each higher level at once, holds it for 20 updates (2 s), then goes to the bar. It does not fall slowly.
5. No CSS transition and no keyframe on the bar, the cells, the readout or `Loud`. The cells change in steps: the look of a terminal.
6. No work while nothing changes: the app writes to the DOM only when the count of the lit cells, the peak mark or the state changes. At silence, nothing repaints.
7. No work while nobody looks: the app asks for the level only while Settings > Audio shows and the window is visible (section 25.10). In the tray, on another screen or with the window minimized, the recorder sends no level.
8. Reduced motion and `Motion` off: no change. The bar has no animation to turn off, and the level is the content that the owner asked for.
9. `Muted`, `Reconnecting` and `Cannot open` do not blink and do not pulse (section 23.4, rule 5).

`components-mic.html` shows 1 word and the silence after it in 8 moments (0.0 s to 2.2 s), made with the rule of this section (`mic_ballistics` in `build.py`).

### 25.8 Keyboard and screen reader

1. The bar is not a control: `role="meter"`, no `tabindex`, no key. Tab goes from the help glyph of `Mic level` to the switch of `Loudness`. The help glyph takes the focus and shows the tooltip of the state.
2. Name: `aria-label="Mic level"`. Range: `aria-valuemin="-60"`, `aria-valuemax="0"`.
3. Value: `aria-valuenow` is the peak mark (the readout), not the bar. It changes at most when the peak mark changes: about 1 time in 2 s while the owner speaks. `aria-valuetext` is `-9 dB`, or `-1 dB, loud`, or the state word.
4. The cells, the readout and `Loud` have `aria-hidden="true"`: the value of the meter says them once.
5. The state word is in an element with `role="status"` (polite). It is always in the DOM and is empty in the state `Live`. A screen reader thus hears `Muted`, `Reconnecting` or `Cannot open` once, when the state changes, and never a level.
6. The meter is not a live region. A screen reader reads the level only when the user moves to it.

### 25.9 States with no color (additions to section 9)

| State | Signal |
|---|---|
| Speech | Lit cells from the left, and 1 lit cell alone above them (the peak mark) |
| Near the limit | A hatch in the 3 top cells while they are not lit |
| Loud | The top cell is lit, and the inverse cell `Loud` |
| No sound | A dashed frame, no lit cell, and a word |
| Muted, Reconnecting, Cannot open | The marks of section 3: the exclamation mark on mid gray, the dashed waiting mark, the inverse cross |

### 25.10 Data: a proposal for the engine

This section does not change `crates/fn8-types`. An engine package makes the change after the owner's yes. If it uses different names, the names of that package are correct.

1. `Status.mic: MicHealth`, sent with each `Status` when it changes (never in a hot loop, as the comment of `Event` asks). Values:

| Value | From `MicSlot` (WP-A9) |
|---|---|
| `off` | The recorder has no microphone stream: the buffer is off, or `audio.microphone` is false |
| `open` | A stream gives packets |
| `muted` | Only silent packets (`AUDCLNT_BUFFERFLAGS_SILENT`) for 10 s (`MIC_SILENT_LOG`), or only zero samples for 10 s (new, see point 4) |
| `reopening` | From a stop (a read error, or `MIC_STALL` with no packet) to the first packet after it (the `outage` of `MicSlot`) |
| `failed` | The last open failed, and the recorder tries again every `MIC_RETRY` |

   A recorder of an older version sends no field. The app then hides the row `Mic level`.

2. `Request::WatchMic { on: bool }`. The app sends `on: true` when Settings > Audio shows and the window is visible, again every 5 s while it stays, and `on: false` when the page or the window closes. The recorder stops the levels after `on: false`, after 15 s with no new `on: true`, and when the app disconnects. A request answers with the `Status`.
3. `Event::MicLevel { peak_db: i8 }`: every 100 ms while a watch runs and `Status.mic` is `open` or `muted`. `peak_db` is the peak of the last 100 ms window, rounded, clamped to -60 to 0 (-60 for only zeros). About 40 bytes for each line, 10 lines each second.
4. A request to the engine: `muted` also for 10 s of only zero samples with no silent flag. A real microphone never gives exact zeros, and the clips of the owner had a `Mic` track of only zeros. Then `Muted` shows for both kinds of a silent stream.
5. The recorder computes the peak only while a watch runs: 1 comparison for each sample in the drain that it already does. With no watch, its work does not change. Not measured: an engine package measures the CPU time with and without a watch.
6. Way 2 needs none of points 2 and 3 for the buffer off, but a capture stream in `crates/fn8-ui` with the same states.

### 25.11 Styles and checks

New rules in `design/v2/components.css` (section "Settings > Audio: the mic level"): `.mic-meter`, `.mic-meter--idle`, `.mic-cells`, `.mic-cell`, `.mic-cell--hot`, `.is-lit`, `.is-peak`, `.mic-text`, `.mic-readout`, `.mic-loud`, `.mic-state`, and `.select:disabled` (the select of `Mic device` while `Microphone` is off). Each color is a token. No transition.

`design/v2/check.py` checks each row `[data-mic]` of each mockup. The self-test gives these rules 24 bad rows and 5 good rows, and the CSS check 1 bad rule (a color literal in the mic rules):

1. The row has a known state, the name `Mic level`, and is right below `Mic device` in Settings > Audio.
2. The bar is a meter with the name `Mic level`, the range -60 to 0, a value and a text. It takes no keyboard focus.
3. 30 cells. Only the last 3 are near the limit, and they look different from a cell below -6 dB while they are not lit.
4. While the bar moves: the lit cells start at the left and agree with the level (`data-level`), the peak mark is 1 cell above them at the value, 1 readout (hidden from a screen reader) gives the value, `Loud` shows only while the peak mark is in the top cell and is an inverse cell, and the text of the value ends with `, loud` exactly then.
5. With no sound: a dashed frame, no lit cell, no peak mark, no readout, no `Loud`, the value -60, the word and the mark of the state, in 1 element with `role="status"`.
6. In way 1 the bar moves only while the top bar says that the buffer records, and `Buffer off` never shows while it records.
7. The state `Off` shows exactly while the switch `Microphone` is off.

The checks of section 12 (radius 0, no hue, monospace, word limits, help glyphs, overflow, no animation on mount) apply to the 10 pages.

### 25.12 Decisions that the integrator must know

1. The bar shows the peak, not the loudness (LUFS): the owner checks that the voice arrives and does not distort. `Loudness` and `Balance` change the clip after the save, not the bar.
2. The readout is the peak mark, not the bar, so that the number stays readable for 2 s.
3. `Muted` waits for the 10 s of WP-A9, so that the log line and the window agree. Before that, the empty bar and `-60 dB` show the silence at once.
4. `Reconnecting` covers a device that stays listed but gives no packet: the recorder reopens it every 2 s (WP-A9), and the state stays until a packet comes.
5. With way 1 the owner sees the bar only while a game records or the mode is `On`. Question 1 asks if that is enough.
6. No warning outside Settings > Audio: no info bar, no tray mark, no sound. The owner did not choose them.
7. The row has no button. A test recording was not chosen.

### 25.13 Questions for the owner

Each question has the recommendation first (`A`).

| # | Question | A (recommended) | Other choices |
|---|---|---|---|
| 1 | Where does the level come from? | Way 1: the recorder. The bar shows exactly what each clip gets. With the buffer off, the bar is still and reads `Buffer off`. | `B`: Way 2: the app opens the microphone while Settings > Audio is open, also with the buffer off. Windows shows its microphone mark then. The bar can move while the clips stay silent. `C`: Both: the recorder while the buffer records, the app while it is off. |
| 2 | The number at the left of the bar (`-9 dB`)? | Keep it: it tells a quiet room (`-57 dB`) from a stream of only zeros (`-60 dB`). | `B`: No number: only the bar. |
| 3 | The look and the 5 new words (`Mic level`, `Loud`, `Muted`, `Reconnecting`, `Cannot open`)? | Yes | `B`: Change: say which. |

The owner's answers (2026-12-11):

1. Question 1: "B: the app opens the mic while Settings > Audio is open, also with the buffer off. It can move while clips stay silent." Way 2 is the chosen way. It is not the recommended way 1, and not both (C).
2. Question 2: "Yes". The number at the left of the bar stays.
3. Question 3: "Yes: build it". The look and the words `Mic level`, `Loud`, `Muted`, `Reconnecting`, `Cannot open` stay.

As built (WP-U15, way 2):

1. `fn8-ui.exe` opens its own shared-mode capture stream on the microphone of `Mic device` (`fn8_audio::MicMeter`), with the device choice and the reopen rules of the recorder (section 25.10, the column `From MicSlot`). The recorder does not change.
2. The command `watch_mic(on)` and the event `mic_level { health, peak_db }` (`open`, `muted`, `reopening`, `failed`) replace `Request::WatchMic` and `Event::MicLevel` of section 25.10. The page asks every 5 s. The stream closes 15 s after the last ask, and at once when the page leaves Settings > Audio, when the window hides or is minimized, and when `Microphone` goes off.
3. The states are `Live`, `Muted`, `Reconnecting`, `Cannot open` and `Off`. `Buffer off` does not apply (the bar moves with the buffer off). `Not running` does not apply: the app reads the microphone also when the recorder does not run.
4. The tooltip of `Microphone` is the text of way 2 (section 25.3), and the tooltip of `Live` is the text of way 2 (section 25.6).

### 25.14 Not in this version

1. A warning in the library or in the tray when the microphone gives no sound (not chosen).
2. A line of the PC check for the microphone (not chosen).
3. A test recording (not chosen).
4. A gain control: Windows and the device set the gain.
5. A bar for the game, Discord or the music.

## 26. The mark key and the marks on the timeline (WP-MD6)

Medal has a key that marks a moment in the recording, and its editor shows the marks. fn8 has the mark key. A long clip (the long key) is then easy to trim: the marks show where the moments are.

### 26.1 Settings > Save: the row `Mark key`

1. The row comes after `Long length`. It is the key recorder of the rows `Key` and `Long key`: the keycap, `Change`, and while a key is set `Off`, then `Test`. The keycap says `Off` while no key is set (the default).
2. `Change`: the same rules as `Key` (section 7.2, rule 5). One key recorder listens at a time.
3. A key that another key of fn8 already uses is refused: the info bar `Same key` with the key, and the tooltip `The save key already uses this key, so pick a different one.` (or `The long key`, `Push to talk`). The save key and the long key clash with the mark key on the same chord; push to talk clashes on the same main key, whatever the modifiers. The rows `Key`, `Long key` and `Push to talk` refuse the mark key the same way. A modifier key alone (Ctrl, Alt, Shift, Win) is never the mark key or the push-to-talk key.
4. `Test`: the recorder takes the next press of the mark key and does not mark. The info bar is the one of `Key` (`Ctrl+F9 works`, or `No key` with `Retry`).
5. The info bar `F8 clash` shows below the row whose key is F8 alone.

### 26.2 The recorder

1. A press of the mark key stores the time of the press in memory: the last 64 presses, and none older than the longest ring. It writes no file. While `Sound` is on, it plays the mark sound (`assets/sounds/mark.wav`: the save sound 1.5 times higher, the owner's choice of 2026-12-19) at half the volume of the save sound. Windows plays one sound of fn8 at a time, so a mark during the save sound cuts it. A press while no buffer runs does nothing and plays nothing.
2. A save (F8, the long key, an automatic highlight) takes the presses at its request. Each press inside the saved file (from its first frame to its end, both edges included) becomes a mark: milliseconds from the first frame (`ClipMeta.bookmarks`, the column `bookmarks` of schema 7).
3. An export (`Save as new`) has no marks. A clip of an older version has no marks.

### 26.3 Editor: the marks on the timeline

1. Each mark is a short vertical tick, 2 px wide and 12 px high, inside the top edge of the video row, at the time of the mark. It has 2 tones like the playhead (a line of the handle color with an edge of the other tone), so it shows on each picture. It lies above the dark of a removed range. It never covers a lane above the video or the ruler. No new lane or panel.
2. A tick is a button of 10 px for the pointer, out of the tab order. A click moves the playhead to the mark. The hover makes the tick 4 px wide.
3. B moves the playhead to the next mark, Shift+B to the previous mark (M is `Mute player`). The Keys list gets the rows `B Next mark` and `Shift+B Previous mark` after `Shift+N`.
4. A mark has no edit, and it is not in the exported video.

| Element | Markup | Meaning |
|---|---|---|
| `.bookmark-tick` in `.tl-over` | `<button class="bookmark-tick" type="button" style="left: 14.167%" aria-label="Mark at 0:08.5" title="Mark · 0:08.5">` | One mark |
