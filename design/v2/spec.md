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
4. `Buffer` with a switch of 2 cells: `Off` and `On`. The cell of the current state is inverse.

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

1. Hover, press, focus, menus, tooltips and screen changes have no animation (0 ms).
2. Only a progress fill moves (100 ms, linear). With `prefers-reduced-motion: reduce` it does not move.
3. The times of `design/spec.md` for states stay: 2 s for `Copied` and for a new card, 4 s for a snackbar, 8 s with `Undo`.

## 4. Tray

The menu, the clicks and the tooltips of `design/spec.md` section 4 stay. The 4 icons are new. They keep the file names.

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

## 5. Library

Mockups: `library.html`, `library-select.html`, `library-search.html`, `library-empty.html`, `library-error.html`, `library-save-failed.html`, `library-over.html`.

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
5. The card menu: `Copy`, `Edit`, `Select`, `Favorite` (or `Unfavorite`), `Rename`, `Folder`, separator, `Delete`. A clip over its limit has `Fit` as the first item. The item with the focus is inverse.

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

### 6.1 Layout

1. Header, 44 px: Back (arrow with the hint `Esc`), the title, one line of data (`Elden Ring · Thu 3 Dec, 23:05 · 1:00 · 1600 x 900 · 60 fps`), the size badge, `Copy` with the hint `Ctrl+C`, and `More`.
2. `More` opens: `Favorite` (or `Unfavorite`), `Rename`, `Folder`, `Reset edits`, separator, `Delete`. These actions are not buttons in the header.
3. Left, from top to bottom: the player, the transport row (28 px), the tools row (28 px), the timeline.
4. Right, 320 px: the export panel.
5. The timeline has a fixed height: 20 px for the ruler, 20 px for the text lane (only if the clip has a text item), 56 px for the video, 44 px for each sound lane, and 24 px for the times of the handles. The player gets the rest.

The height of the player in a window of 1280 x 800 (measured in the mockups):

| Clip | Timeline | Player |
|---|---|---|
| 3 lanes | 232 px | 352 px |
| 3 lanes and a text lane | 252 px | 332 px |
| 1 lane (`Mix`) | 144 px | 440 px |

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
| Video | `VIDEO` | The filmstrip |
| Sound lane | The name, the peak level, the mute toggle, the volume | The waveform (section 6.13) |

The marks on the timeline:

1. The selection has 2 white handles of 12 px with a black grip line, at the video row. Each handle continues as a thin line through the lanes, because a trim also cuts the sound. The time of each handle is inverse, below the last lane.
2. A kept part has a white line above and below the video.
3. A range that the export drops is dark on the video and faded on the lanes. These ranges are: before the start handle, after the end handle, and each removed part.
4. The playhead crosses each row. It has a square at the top. The whole playhead (the square and the full line, a hit area of at least 9 px) can be grabbed and dragged (owner: "i want to be able to click on the whole pin", built in WP-U2F).
5. A split is a thin line through each row, with a short bar at the top (section 6.9). A split can be removed (owner: "'split' should be able to be removed", built in WP-U2F): a `✕` handle at its top on hover and focus; `Delete` or `Backspace` on a focused split; `S` on a split (the button reads `Join S`). A join keeps the part unless both parts were removed.
6. The range that `Save copy` uses is a hatched bar of 5 px below the last lane. With cuts, each kept part has its own bar.
7. During an export the tools row and the timeline have 50% opacity, and their controls are disabled.

A click in a body moves the playhead. A drag of a handle changes the selection, as before.

### 6.4 Targets

One row of 36 px for each target: the key (1 to 4), a square radio mark, the name, the size badge of the prediction. The detail lines (`Same quality`, the format) are gone: the format of the selected target is below the predicted size. The selected row has a frame and bold text.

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
| Speed, crop, text, volume or mute of a track, or Smooth | Disabled | The edits of the clip that need a re-encode, for example `Speed, crop and text need Export, because Save copy does not encode the video.` The list uses the words `speed`, `crop`, `text`, `track volume` and `Smooth`. |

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
| Edit | A change that the export applies: the selection, a split, a removed part, a speed, the crop, a text item, the volume or mute of a track |
| Split | A border between 2 parts |
| Part | The range between 2 splits, or between a split and a handle. With no split, the selection is 1 part. |
| Part at the playhead | The part that contains the playhead. If the playhead is on a split, it is the part at the right. |
| Lane | The row of one sound track |

Rules:

1. An edit never changes the clip file. fn8 stores the edits with the clip. When the user opens the clip again, the edits are there. There is no "save" step and no question when the user leaves the editor.
2. `Export` and `Save copy` make a new clip. The new clip has no edits. It has one sound track, so its editor shows one `Mix` lane.
3. `Reset edits` in the `More` menu removes all edits of the clip. `Undo` brings them back.
4. `Undo` (Ctrl+Z) takes back the last edit. Ctrl+Y does it again. The steps live until the user leaves the editor. `Undo` is disabled if there is no step.
5. The tools row, from left to right: `Split`, `Remove`, `SPEED` with 4 segments, `CROP` with 2 segments, `Text`, and `Undo` at the right. `Split`, `Remove` and `SPEED` apply to the part at the playhead. `SPEED` and `Remove` show the state of that part.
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

## 7. Settings

Mockups: `settings.html` (Clip), `settings-capture.html`, `settings-audio.html`, `settings-save.html`, `settings-storage.html`, `settings-games.html` and 11 more pages for Games (section 14.1), `settings-app.html`.

### 7.1 Layout

1. Left: the list of 7 sections, 208 px. A click shows that section. The pane shows one section at a time (it was one long page).
2. Right: the section name and its rows, 640 px wide at most.
3. One row of 44 px for each setting: the name (1 to 3 words), a help glyph, and the control at the right. There is no description line.
4. A switch has 2 cells, `Off` and `On`. The word next to the switch is gone.
5. The control has an `aria-label` with the name of the row.
6. Up and Down in the section list change the section.

### 7.2 Rows

Section 10.6 gives the tooltip of each row.

| Section | Row | Control | Config field |
|---|---|---|---|
| Clip | `Length` | Select: 15, 30, 45, 60, 90, 120 s | `clip.seconds` |
| Clip | `Limit` | Segments: `20 MB`, `50 MB`, `Custom`. `Custom` shows a number field and `MB`. | `clip.limit_bytes` |
| Clip | `Profile` | Segments `Fluid`, `Sharp`, `Classic`, each with a help glyph, then the output format as data: `1920 x 1080 · 60 fps` (from the size budget of the profile). When the recorder reports no AV1 (`Status.encoder` has `(no AV1)`): a warning mark, `No AV1` and a help glyph before the segments. | `clip.profile` |
| Clip | `Auto copy` | Switch | `clip.copy_to_clipboard` |
| Capture | `Source` | Segments: `Window`, `Monitor` | `capture.mode` (new) |
| Capture | `Max FPS` | Select: `60`, `30` | `capture.max_fps` |
| Capture | `Pointer` | Switch | `capture.cursor` |
| Audio | `Source` | Segments: `Game`, `System`, `Off` | `audio.source` |
| Audio | `Discord voice` | Switch | `audio.discord_voice` (new) |
| Audio | `Microphone` | Switch | `audio.microphone` |
| Audio | `Mic device` | Select: `Default · <name>`, then each active input device by its full Windows name. Disabled while `Microphone` is off. A saved device that is not connected shows a warning mark and `Missing`. | `audio.microphone_device` (new, WP-A5) |
| Audio | `Loudness` | Switch | `audio.normalize` (new) |
| Audio | `Bitrate` | Select: 96, 128, 160, 192 kbps | `audio.bitrate` (new) |
| Save | `Key` | The key, `Change`, `Test` | `hotkey.save_vk` |
| Save | `Sound` | Switch | `confirm.sound` |
| Save | `Volume` | Slider, the number, Play (symbol) | `confirm.volume` |
| Storage | `Folder` | The path, `Change`, `Open` | `storage.folder` |
| Storage | `Cap` | Number field with `GB`, and a switch | `storage.cap_bytes` |
| Games | `Auto start` | Switch | `games.auto_arm` |
| Games | `Now` | Data: the status symbol and the game that fn8 records, then `Ignore`. With no game: `None`. (Section 14.6) | `Status.game`, `games.deny` |
| Games | `Folders` | One cell for each folder, with a cross. Then `Add folder`. (Section 14.7) | `games.folders` |
| Games | `Index` | The count, `Off` (only if a game is off), Search, `Add game`. Below it: the list of the games, one row for each game, with a switch. (Sections 14.3 to 14.5) | `games.allow`, `games.deny` |
| App | `Startup` | Switch | `start_with_windows` |
| App | `Theme` | Select: `Dark`, `Light`, `System` | `ui.theme` |
| App | `Config` | The path of `config.toml`, and `Open` | |
| App | `Version` | Data: `<version> · <sha>`, then `Check`. While a check runs: `Checking`, disabled. After a check: check mark and `Up to date`, or warning mark and `Check failed`. Development build: `Check` disabled. fn8 also checks at the start and once an hour. A click restarts the hour (WP-UP2). A click always looks on GitHub too (WP-UP3). | |
| App | `Online check` | Switch. On: the check at the start and once an hour also looks for a new release on GitHub. Off: no network at all; a click on `Check` still looks (WP-UP3). | `updates.check_online` |

More rules:

1. The section `Save` replaces the sections Hotkey and Confirmation. The section `App` replaces Startup, Appearance and About. The row `Tray icon` (information only) is gone. The version is in the status bar.
2. `Discord voice` is disabled when `Source` is `System` or `Off`. Its tooltip is then: `System audio already has the voice chat.`
3. `Loudness` and `Bitrate` are disabled when `Source` is `Off` and `Microphone` is off.
4. The rows `Always` and `Never` are gone (WP-D8). The index replaces them: a program that the user adds is a row with the source `Added`, a switch and a cross. Section 14 gives each control and the config change that it makes.
5. `Key`, `Change`: the key has a dashed frame, and the buttons are replaced by `Cancel` with the hint `Esc`. The tooltip is: `Press the new key, or press Esc to cancel.`
6. The warnings of the save key and the results of `Test` are info bars below the row (section 10.5).
7. A change of `Length`, `Limit` or `Profile` while the recorder is buffering shows the info bar `Buffer restarts` for 4 s.

## 8. First run

Mockups: `first-run-1.html`, `first-run-1-failed.html`, `first-run-2.html`, `first-run-3.html`, `first-run-3-done.html`.

1. The step list has 3 steps: `Encoder`, `Limit`, `Key`. A done step has a check mark. The current step has an inverse number, bold text and a help glyph. The help glyph holds the explanation of the step.
2. A step has no title and no text below the step list. The content is in the center, 480 px wide.
3. Bottom: `Skip` at the left. `Back` (from step 2) and `Next` or `Finish` with the hint `Enter` at the right.

| Step | Content |
|---|---|
| 1, check passed | 2 lines: a check mark and `Recorder`. A check mark, `Encoder` and `Status.encoder`. |
| 1, check runs | Each line has the waiting mark (3 squares, dashed frame). |
| 1, check failed | The `Encoder` line has an inverse cross, `Status.error`, a help glyph and `Retry`. `Next` is disabled. |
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
| Save copy | Check | `Saved` | The size badge and the button `Copy` |
| Fit from a card is complete | Check | `Copied` | The keys, the size badge and the button `Delete original` |
| New folder | `i` | `Folder changed` | |
| First start after an update (WP-UP1) | Check | `Updated · <version>` | The app opens on Settings (App) |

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

### 10.6 Settings

| Section | Row | Other text | Tooltip |
|---|---|---|---|
| Clip | `Length` | | `fn8 keeps this much of the game in memory.` |
| Clip | `Limit` | `20 MB`, `50 MB`, `Custom`, `MB` | `Discord free is 20 MB and Nitro Basic is 50 MB, and each new clip fits this limit.` |
| Clip | `Profile` | `Fluid`, `Sharp`, `Classic`, `No AV1` | Row: `The picture that fits this length and limit, at video 4.94 Mbps and 20 MB of memory.` `Fluid`: `AV1 at 60 fps, and long clips get a smaller picture.` `Sharp`: `AV1 with the largest picture, and long clips drop to 30 fps.` `Classic`: `H.264 plays on every phone and PC.` `No AV1`: `This graphics card has no AV1 encoder, so fn8 uses H.264.` |
| Clip | `Auto copy` | | `After each save, press Ctrl+V in Discord.` |
| Capture | `Source` | `Window`, `Monitor` | `Window shows only the game, and fn8 uses the monitor if the window gives no frames for 3 s.` |
| Capture | `Max FPS` | | `fn8 uses 30 fps when a long clip needs it to stay sharp.` |
| Capture | `Pointer` | | `Shows the mouse pointer in the clip.` |
| Audio | `Source` | `Game`, `System`, `Off` | `Game keeps music players and browsers out of the clip.` |
| Audio | `Discord voice` | | `Adds the voice chat of Discord to each clip.` |
| Audio | `Microphone` | | `Adds the microphone, which fn8 opens only while the buffer is on.` |
| Audio | `Mic device` | `Default · <name>`, `Missing` | `The microphone that fn8 adds to each clip.` When missing: `This microphone is not connected, so fn8 records the default device.` |
| Audio | `Loudness` | | `fn8 sets each saved clip to a common loudness.` |
| Audio | `Bitrate` | | `A higher value leaves less of the size limit for the picture.` |
| Save | `Key` | `Change`, `Test`, `Cancel` | `The game also receives this key.` |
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
| App | `Version` | `<version> · <sha>` | `The installed version and its git commit.` |
| App | `Version` | `Check` | `Look for a new version now.` |
| App | `Version` | `Check` (development build) | `Only the installed fn8 updates.` |
| App | `Version` | `Check failed` | The error of the check. |
| App | `Online check` | | `Looks for new fn8 releases on GitHub.` |

Section names: `Clip`, `Capture`, `Audio`, `Save`, `Storage`, `Games`, `App`.

`aria-label` of the symbol buttons: `Play sound`, `Remove ` and the folder or the program name. Section 14.10 gives each other name of the section Games for a screen reader.

### 10.7 First run and Keys lists

| Place | Text | Tooltip |
|---|---|---|
| Step 1 | `Encoder`, `Recorder`, `Retry` | `fn8 records with the encoder of your graphics card, which keeps the FPS cost low.` |
| Step 1, failed line | | `fn8 needs an NVIDIA graphics card (GTX 900 series or newer) and a current driver.` |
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
| Esc | `Back` | With a text item: section 6.12 rule 8 |

No new key is a key of version 2. The keys of the `More` menu also stay free: F (`Favorite`), F2 (`Rename`), Del (`Delete`, which deletes the clip). Thus `Remove` uses X and not Del. S, C and X have no Ctrl, so they are different from Ctrl+S, Ctrl+C and the cut command of Windows (Ctrl+X, not used). Shift+1-3 are different from 1-4. The UI reads the position of a key (`KeyboardEvent.code`), so `[`, `]` and Shift+1 work on each keyboard layout.

The Keys list of the settings: Tab `Next`, Up/Down `Section`, Ctrl+1 `Library`.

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
5. The separate tracks must have the same gain as the saved mix (the loudness gain of `audio.normalize`), or fn8 must store that gain. If not, rule 4 of section 6.13 is false.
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
| Settings for one game (its own key, limit or profile) | Not in the owner's 3 words. Each game uses the settings of the other sections. |
| A drop of a program file on the window | `Add game` and `Browse…` do the same in 2 clicks. |
| A button to scan again | The scan runs when the section opens and takes less than 1 s. |
