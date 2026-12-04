# fn8 UI: interaction spec

> `design/v2/spec.md` (WP-D3, approved by the owner on 2026-12-04) replaces the look and the UI text of this document. The behavior in this document stays valid where `design/v2/spec.md` does not change it.

Status: WP-D1 result, 2026-12-04. Reader: WP-U2 (builds the UI in Svelte) and the owner.

This document gives the behavior of the 5 screens in `docs/PLAN.md` section 3.4. The look is in these files:

| File | Content |
|---|---|
| `design/tokens.css` | Color (dark and light), type, spacing, radius, shadow, motion, semantic states |
| `design/components.css` | The styles of each component. Copy this file into the UI. It has no color literals. |
| `design/screens/*.html` | Static mockups at 1280 x 800. Open `design/screens/index.html`. |
| `design/screens/components.html` | Each component state that the screen mockups do not show |
| `design/screenshots/*.png` | Renders of each mockup, dark and light |
| `design/icons/*.svg`, `assets/tray/*.ico` | Tray icons |
| `assets/sounds/*.wav` | Save sound and error sound |
| `design/references.md` | The references behind the decisions |

`design/screens/mock.css` and `mock.js` are for the mockups only. Do not copy them into the product.

## 1. Rules of the design

1. The clip size and the Copy action are the two most important controls. They are always visible on a clip. They never hide behind hover.
2. fn8 shows nothing during play. The only signals during a game are the tray icon and two sounds.
3. Each state has a shape or a word, not only a color. A color-blind user gets the same information.
4. One action has one name. See the terms below.
5. No account, no feed, no ads, no upsell, no upload. No network request.
6. A change in Settings applies at once. There is no Save button.
7. fn8 deletes a clip only when the user asks, or when the user set a storage cap. A deleted clip goes to the Recycle Bin.

## 2. Terms

Use these words in the UI text and in the code. Do not use a second word for the same thing.

| Term | Meaning |
|---|---|
| Clip | One saved MP4 file |
| Buffer | The last seconds of the game that the recorder keeps in memory |
| Save | F8 writes the buffer to a clip |
| Limit | The largest file size that a clip can have (20 MB, 50 MB or a custom value) |
| Size badge | The pill "18.4 / 20 MB" with a check mark or a warning sign |
| Selection | The part of a clip between the start handle and the end handle |
| Save copy | Writes the selection to a new clip with no re-encode. Instant. Cuts on whole seconds. |
| Export | Writes the selection to a new clip with a re-encode. Exact cut. Can change the size. |
| Target | The export choice: Original, Fit 20 MB, Fit 50 MB or Custom |
| Library | The screen with all clips |

## 3. Rules for all screens

### 3.1 Window

1. `fn8-ui.exe` has one window. Default size: 1280 x 800. Minimum size: 960 x 600.
2. The window has the native Windows title bar (Tauri `decorations: true`). The title is `fn8`.
3. The mockups show the content area below the title bar.
4. When the window closes, `fn8-ui.exe` exits. The recorder continues.

### 3.2 Top bar

The top bar is 48 px high. It is on the Library, Trim and Settings screens. From left to right:

1. The word `fn8`.
2. Two tabs: `Library` and `Settings`. The selected tab has semibold text and a 3 px bar below it. The Trim screen keeps `Library` selected.
3. The recorder status: an icon and a text (section 3.3).
4. The `Buffer` switch. It sends `SetBuffer { on }`. It shows the state from the last `Status`.

The first-run screen has the top bar with `fn8` and the word `Setup` only.

### 3.3 Recorder status

The status icon has the same shape as the tray icon of that state. The top bar and the tray menu use the same text.

| `Status.state` | Other condition | Icon | Text |
|---|---|---|---|
| `off` | `games.auto_arm` is on | Empty ring | `Off. Starts when a game has focus.` |
| `off` | `games.auto_arm` is off | Empty ring | `Off` |
| `buffering` | `game` has a value | Ring with dot | `Buffering: Valorant, 30 s, 20 MB` |
| `buffering` | `game` is empty | Ring with dot | `Buffering: screen, 30 s, 20 MB` |
| `saving` | | Disc with arrow | `Saving clip` |
| `error` | | Triangle | `Error: ` + `Status.error` |
| No pipe connection | | Empty ring | `The recorder is not running` and a `Start` button |

Rules:

1. The game name is `Status.game`. If it ends with `.exe`, remove `.exe` for the display.
2. The values `30 s` and `20 MB` are `Status.clip_seconds` and `Status.limit_bytes`.
3. If the UI starts and the pipe does not connect, the UI starts `fn8.exe` (PLAN 5.9). It shows `The recorder is not running` only if that fails after 3 s.

### 3.4 Theme

1. Dark is the default theme. Light is the second theme.
2. The root element gets `data-theme="dark"` or `data-theme="light"`.
3. The Theme setting has 3 values: `Dark`, `Light`, `Use system setting`. `Use system setting` follows `prefers-color-scheme`.
4. Store the value in `config.toml` as `[ui] theme = "dark" | "light" | "system"`. `toml_edit` keeps this key and the recorder ignores it. See the contract change request in the WP-D1 report for a typed field.

### 3.5 Type and icons

1. Text font: Segoe UI Variable (token `--font-ui`). Sizes follow the Windows 11 type ramp: 12/16 caption, 14/20 body, 20/28 subtitle, 28/36 title.
2. Use weight 400 and weight 600 only. Do not use italic.
3. Use sentence case for all text: `Open library`, not `Open Library`.
4. Numbers that change (sizes, times) use `font-variant-numeric: tabular-nums` (class `num`).
5. Icons come from the Windows icon font `Segoe Fluent Icons`, with `Segoe MDL2 Assets` as the fallback for Windows 10 (token `--font-icon`). fn8 ships no icon files for the UI. An icon is decoration: give the button an `aria-label`.

| Use | Code point | Use | Code point |
|---|---|---|---|
| Copy | E8C8 | Back | E72B |
| Delete | E74D | Show in folder, Open folder | E838 |
| Favorite, off | E734 | Play | E768 |
| Favorite, on | E735 | Pause | E769 |
| Rename | E8AC | Volume | E767 |
| Fits (check mark) | E73E | Chevron down | E70D |
| Over the limit, warning | E7BA | Close | E711 |
| Error | EA39 | Add | E710 |
| Info | E946 | Undo | E7A7 |
| Done (circle with check) | E930 | Trim and export | E78A |
| Settings: Clip | E714 | Settings: Storage | EDA2 |
| Settings: Capture | E7F4 | Settings: Games | E7FC |
| Settings: Audio | E8D6 | Settings: Startup | E7E8 |
| Settings: Hotkey | E765 | Settings: Appearance | E790 |

### 3.6 Formats

| Value | Rule | Example |
|---|---|---|
| Size | 1 MB = 1,000,000 bytes. Round the size up to 0.1 MB. Never round down. | `18.4` |
| Size badge | Size, slash, limit, unit. The limit has no decimal when it is a whole number. | `18.4 / 20 MB` |
| Size of 1,000 MB or more | Use GB with 2 decimals for the size. | `1.24 GB / 20 MB` |
| Storage | GB with 1 decimal. | `3.2 / 50 GB` |
| Clip length | Minutes and seconds. | `0:30`, `1:00` |
| Time in the Trim screen | Minutes, seconds, tenths. | `0:23.4` |
| Picture size | Width, the letter x, height. | `1600 x 900` |
| Frame rate | Number and `fps`. | `60 fps` |
| Day header | `Today`, `Yesterday`, then weekday, day and month. Add the year for an older year. | `Wed 2 Dec` |
| Time of day | The short time format of Windows. | `21:30` |

The badge state comes from the bytes, not from the rounded number: `bytes <= limit` is "fits". Because the size is rounded up, a number that is not larger than the limit always means "fits".

### 3.7 Size badge and the limit of a clip

1. Each clip has one limit: `ClipMeta.limit_bytes`. If it is empty, use `Config.clip.limit_bytes`.
2. Fits: class `badge-size--ok`, check mark icon, hidden text `Fits: `. Color token `--size-ok`.
3. Over: class `badge-size--over`, warning icon, hidden text `Over the limit: `. Color token `--size-over`.
4. The badge is never on top of a thumbnail or a video. A picture can have any color, so the contrast is not known there.
5. A clip that was made for 50 MB shows `47.1 / 50 MB`, also when the limit in Settings is 20 MB now. The user sees the limit in the badge.

### 3.8 Errors

| Source | Where the UI shows it | Text and action |
|---|---|---|
| `Status.state = error` | Top bar status, and an error info bar at the top of the Library | Title: `Status.error`. Text: `fn8 cannot save clips now. Your saved clips are safe.` Buttons: `Try again` sends `SetBuffer { on: true }`. `Details` shows `Status.encoder` and the error text, which the user can select. |
| `Status.error` contains `No frames` | The same info bar | Title: `No frames from the game`. Text: `Set the game to borderless mode. Exclusive full screen can stop the capture.` |
| Export fails | Error info bar in the export panel | Title: `The export failed`. Text: `The encoder returned an error. The original clip did not change.` Button: `Try again`. |
| Encoder check fails in the first run | Step 1 | See section 8. |
| A clip file is missing | The card goes away at the next folder scan | No message. |

An error info bar has `role="alert"`. It stays until the state changes. fn8 never shows a modal dialog for an error.

### 3.9 Focus and keyboard

1. Each control can get focus with Tab. The order is the reading order: left to right, top to bottom. Each screen section below gives the order.
2. The focus ring is 2 px, token `--focus`, with a 2 px offset. Show it for keyboard focus only (`:focus-visible`).
3. Esc closes a menu first, then cancels a rename or a key capture, then goes back from the Trim screen to the Library.
4. A shortcut with one letter (F, I, O, M) is off while a text input has focus.
5. F8 is not a UI shortcut. The recorder listens to F8 at all times, also when the fn8 window has focus.

Global shortcuts:

| Key | Action |
|---|---|
| Ctrl+1 | Library |
| Ctrl+, | Settings |
| Esc or Alt+Left | Back |

### 3.10 Motion

1. Hover, press, menu open and menu close: 167 ms (`--dur-normal`, `--ease-out`).
2. Opacity only: 83 ms (`--dur-fast`).
3. Screen change and progress bar: 250 ms (`--dur-slow`).
4. Nothing moves in a loop. No animation runs while the window is in the background.
5. With `prefers-reduced-motion: reduce`, the three durations are 0 ms (the tokens do this).

## 4. Screen 1: tray

Owner: `fn8.exe` (native, no webview). Mockups: `tray.html`, `tray-icons.html`.

### 4.1 Icon states

| State | Icon file | Shape | Tooltip | Sound |
|---|---|---|---|---|
| Off | `assets/tray/off.ico` | Empty gray ring | `fn8: off` | None |
| Buffering | `assets/tray/buffering.ico` | Green ring with a dot | `fn8: buffering Valorant, 30 s, 20 MB` | None |
| Saving | `assets/tray/saving.ico` | White disc with a down arrow and a dark edge | `fn8: saving clip` | `saved.wav` when the file is on the disk |
| Error | `assets/tray/error.ico` | Red triangle with an exclamation mark | `fn8: ` + reason, for example `fn8: Encoder stopped` | `error.wav`, one time, when the error starts |

Rules:

1. Each ICO file has 16, 20, 24 and 32 px images. Windows selects the image for the display scale.
2. The Saving icon shows for 1,000 ms (`--dur-tray-flash`). Then the icon of the current state shows again.
3. The Error icon stays until the recorder leaves the error state.
4. F8 while the buffer is off: play `error.wav`, show the Error icon for 1,000 ms, and set the tooltip to `fn8: buffer is off`. Then show the Off icon again.
5. If the game audio falls back to all system audio, add `. Audio: system` to the Buffering tooltip.
6. A tooltip has 127 characters or fewer. It has no period at the end.
7. The icon does not blink and has no animation.

### 4.2 Clicks

| Input | Result |
|---|---|
| Click | Open the menu |
| Right-click | Open the menu |
| Double-click | Open the library |

A click does not turn the buffer off. A wrong click must not stop the recording with no signal. "One tray click stops it" (PLAN 3.1) is the `Buffer on` item: one click in the open menu.

### 4.3 Menu

| Order | Item | Behavior |
|---|---|---|
| 1 | Status line | The text of section 3.3. Disabled: it is information only. |
| 2 | Separator | |
| 3 | `Save clip` with `F8` on the right | Same as F8. Disabled while the state is Off or Error. The key text follows the Hotkey setting. |
| 4 | `Buffer on` | A check mark shows when the buffer is on. A click sends the opposite state. The label does not change. |
| 5 | Separator | |
| 6 | `Open library` | Starts `fn8-ui.exe`, or brings its window to the front. |
| 7 | `Settings` | Starts `fn8-ui.exe` on the Settings screen. |
| 8 | Separator | |
| 9 | `Quit fn8` | Stops the recorder and removes the icon. No question. |

## 5. Screen 2: library

Mockups: `library.html`, `library-empty.html`, `library-error.html`, card states in `components.html`.

### 5.1 Layout

From top to bottom:

1. Error info bar (only in the error state).
2. Filter bar: 32 px chips.
3. Clip area: scrolls. Clips are in groups by day, newest day first, newest clip first.
4. Footer: 40 px. Clip count, total size, folder path, `Open folder`, storage.

The grid uses `repeat(auto-fill, minmax(280px, 1fr))` with a 16 px gap. At 1280 px it has 4 columns.

### 5.2 Clip card

| Part | Content |
|---|---|
| Thumbnail | 16:9, Windows shell thumbnail, cropped to fill. While it loads: `--video-bg`. |
| Length | Bottom right of the thumbnail, white on the dark scrim, for example `0:30` |
| Favorite mark | Top left of the thumbnail. Only for a favorite. |
| Actions | Top right of the thumbnail: Favorite, Rename, Delete. They show while the card has hover or keyboard focus. |
| Line 1 | The title. If the clip has no title: the game name. |
| Line 2 | With a title: game, middle dot, time of day. With no title: time of day. |
| Size badge | Bottom left. Always visible. |
| Main button | Bottom right. Always visible. `Copy`, or `Fit 20 MB` for a clip over its limit. |

Decision: a clip with no title shows the game name, not the file name. The card already shows the game, the day and the time, and a file name such as `Valorant 2026-12-04 21-12-33` says the same thing 2 times. The tooltip of the card gives the file name, the picture size and the frame rate.

### 5.3 Card actions

| Action | Input | Result |
|---|---|---|
| Open | Click on the card, or Enter | The Trim screen opens for this clip |
| Copy | `Copy` button, or Ctrl+C | The clip file goes to the clipboard as a file (`CF_HDROP`). The button shows a check mark and `Copied` for 2 s. A snackbar shows: `Copied "Ceiling shot". Press Ctrl+V in Discord.` |
| Fit | `Fit 20 MB` button (only on a clip over its limit) | An export of the whole clip with the Fit target starts on the card. The card foot shows `Fit 20 MB: 62%`, a progress bar and `Cancel`. When it is complete: the new clip is at the top of the library, it is on the clipboard, and a snackbar shows `Exported and copied: 19.0 / 20 MB. Press Ctrl+V in Discord.` with the button `Delete the original`. |
| Drag out | Press on the card and move 6 px or more | A file drag starts (copy). The drag image is the thumbnail at 160 px with the size badge. The card has 50% opacity during the drag. A drop on Discord uploads the file. |
| Favorite | Star button, or F | The state changes at once. A favorite has the mark on its thumbnail. The storage cap never removes a favorite. |
| Rename | Pencil button, or F2 | Line 1 becomes a text input with the text selected. Enter or a click outside saves. Esc cancels. An empty text removes the title. The limit is 80 characters. Rename changes `ClipMeta.title` only: the file name stays. |
| Delete | Bin button, or Del | The card goes away at once. A snackbar shows `Deleted "Double save".` with `Undo` for 8 s. Ctrl+Z also undoes. After 8 s, or when the next delete starts, or when the window closes, fn8 moves the file to the Recycle Bin. Keyboard focus goes to the next card. |
| Menu | Right-click, or Shift+F10, or the Menu key | The card menu: `Copy`, `Trim and export`, separator, `Favorite` or `Remove from favorites`, `Rename`, `Show in folder`, separator, `Delete`. A clip over its limit has `Fit 20 MB` as the first item. |

Copy of a clip that is over its limit is permitted (Ctrl+C or the menu). The snackbar then shows a warning: `Copied, but the clip is over 20 MB. Discord rejects it.` with the button `Fit 20 MB`.

The limit in the `Fit` label is the limit of the clip (section 3.7), for example `Fit 25 MB` for a custom limit.

### 5.4 Filter

1. The first chip is `All games` with the total count. It is selected at the start.
2. Then one chip for each game, most clips first, 5 games at most. More games go into the `More` menu.
3. One game chip can be selected at a time. A selected chip has the accent border, the tinted fill and semibold text.
4. `Favorites` is a separate toggle. It works together with the game chip (both conditions apply).
5. If the filter has no result, the clip area shows `No clips for this filter` and the button `Show all clips`.

### 5.5 New clip while the library is open

On `ClipSaved`, add the card at the top of `Today`. Give it the accent border for 2 s. Do not move the scroll position.

### 5.6 Footer

1. Left: `148 clips · 3.2 GB`, the folder path in the mono font, and `Open folder`.
2. Right, with no storage cap: `No storage cap. fn8 never deletes clips.`
3. Right, with a storage cap: `Storage cap`, a bar, and `3.2 / 50 GB`.

### 5.7 Empty library

Show, centered: the large `F8` key, the title `No clips yet`, and 3 numbered steps:

1. `Start a game.`
2. `Press F8 after a good moment.`
3. `fn8 saves the last 30 s here and copies the clip for Discord.`

Then the button `Test the F8 key` (opens Settings, Hotkey, and starts the test) and the line `The buffer is off. It starts when a game has focus.` (or the current status text). The filter bar is hidden. The key name and `30 s` follow the settings.

### 5.8 Keyboard and focus order

Focus order: tabs, Buffer switch, filter chips, clip cards (one Tab stop for the grid), footer `Open folder`.

| Key | Action in the grid |
|---|---|
| Arrow keys | Move the focus to the next card in that direction |
| Home, End | First card, last card |
| Enter | Open the Trim screen |
| Ctrl+C | Copy |
| F | Favorite on or off |
| F2 | Rename |
| Del | Delete |
| Ctrl+Z | Undo the last delete (while its snackbar shows) |
| Shift+F10 | Card menu |

Inside a card, Tab goes to the main button, then to Favorite, Rename, Delete. Each card has `aria-label` with the title, the game, the length and the size, for example `Ace on Mirage, Counter-Strike 2, 30 seconds, 21.3 of 20 megabytes, over the limit`.

### 5.9 Snackbar

1. Position: bottom center, 16 px above the footer. One snackbar at a time: a new one replaces the old one.
2. It has `role="status"`. It does not take the focus.
3. Lifetime: 4 s for information, 8 s when it has an Undo button. Hover or focus stops the timer.

## 6. Screen 3: trim and export

Mockups: `trim.html`, `trim-over.html`, `trim-exporting.html`, `trim-done.html`. Timeline and Custom states are in `components.html`.

### 6.1 Layout

1. Header row: Back button, title, one line of details (`Elden Ring · Thu 3 Dec 2026, 23:05 · 1:00 · 1600 x 900, 60 fps`), size badge of the clip, `Copy`, Favorite, Rename, Show in folder, Delete.
2. Left column: video player, transport row, timeline.
3. Right column, 344 px: the export panel.

The player keeps 16:9. If the window is not high enough, the player gets smaller and the timeline stays visible.

### 6.2 Player and transport

1. The player is an HTML `<video>` element with no native controls. A click on the video is Play or Pause.
2. Play starts at the playhead. If the playhead is outside the selection, play starts at the selection start. At the selection end, play goes back to the selection start and continues (loop).
3. Transport row, left to right: Play or Pause, time (`0:23.4 / 1:00.0`), `Set start`, `Set end`, selection (`Selection: 0:12.0 to 0:46.0 · 34.0 s`), Mute, volume slider.
4. The volume slider changes the sound of the player only. It does not change the clip.

### 6.3 Timeline

Parts, top to bottom: the ruler with time labels, the filmstrip (56 px, 12 frames at equal time steps), a row with one mark for each second.

1. The area outside the selection is dark (`--trim-dim`).
2. The selection has a white frame and 2 handles. Each handle is 12 px wide, outside the selection: the inner edge of a handle is the cut point.
3. Below each handle is its time, for example `0:12.0`.
4. The playhead is a 2 px white line with a cap. A click on the ruler or the filmstrip moves the playhead. A drag scrubs.
5. During a handle drag, the video shows the frame at the handle.
6. The shortest selection is 1 s. A handle stops 1 s before the other handle.

Handle movement:

| Input | Result |
|---|---|
| Drag | The handle moves freely, 1 frame steps. Within 6 px of a whole second, the handle goes to that second (magnet). |
| Alt + drag | No magnet |
| Left, Right (handle has focus) | Move to the previous or the next whole second |
| Shift + Left, Right | Move 1 frame |
| Home, End | Start of the clip, end of the clip (the other handle limits this) |
| `Set start` button, or I | Start handle goes to the playhead |
| `Set end` button, or O | End handle goes to the playhead |

Each handle is `role="slider"` with `aria-label` (`Clip start`, `Clip end`) and `aria-valuetext` (the time).

Snap rule:

1. An export can cut at each frame. The handles are free for an export.
2. `Save copy` cuts on whole seconds only, because the clip has one keyframe each second and `Save copy` does not re-encode.
3. `Save copy` uses the selection moved outward to whole seconds: the start goes down to the whole second, the end goes up. The user never loses a part of the selection.
4. When a handle is between two seconds, a blue bar under the filmstrip shows the range that `Save copy` uses (class `ghost`). The note below the `Save copy` button gives the same range as text.

### 6.4 Targets

The panel always shows 4 targets as a radio group. Each row has a name, one line of detail, and the predicted size badge.

| Target | Result | Detail line | Limit for the badge |
|---|---|---|---|
| `Original` | Same picture size, frame rate and bitrate as the source. Exact cut. | `Same quality` | The limit of the clip (section 3.7) |
| `Fit 20 MB` | The largest format that fits 20 MB (budget rule) | The output format, for example `1600 x 900, 60 fps` | 20 MB |
| `Fit 50 MB` | The largest format that fits 50 MB | The output format | 50 MB |
| `Custom` | The user sets `Size limit` (1 to 1000 MB), `Resolution` (Source, or a smaller height from 1440, 1080, 900, 720) and `Frame rate` (60 or 30, not above the source) | `Your own limits` | The custom size limit |

Rules:

1. When the screen opens: `Original` is selected if the whole clip fits its limit. If not, `Fit` with the limit of the clip is selected.
2. If the selection at source quality already fits a Fit target, that target does the same as `Original`. Its detail line is `Same as Original`. fn8 never uses a higher bitrate or a larger picture than the source.
3. The 3 Custom fields show below the target list while `Custom` is selected.
4. Keys 1, 2, 3 and 4 select the targets.

### 6.5 Predicted size

The block below the targets shows the prediction for the selected target. It changes while the user moves a handle.

| Line | Content |
|---|---|
| Label | `Predicted size` |
| Figure | Size at 40 px, then `/ 20 MB`, then the check mark or the warning sign |
| Bar | Its full length is the larger of the size and the limit. A tick marks the limit. The fill is green (fits) or red (over). |
| Verdict | Fits: `Fits Discord (20 MB)`. Over: `1.3 MB over the limit`. |
| Format | `1600 x 900 · 60 fps · H.264` |
| Detail | `34.0 s · video 4.34 Mbps · audio 128 kbps` |

How to compute it (use `fn8_types::budget` on the Rust side, do not write the formula again in TypeScript):

1. `seconds` = length of the selection. `source_bps` = `bytes * 8 / clip length`.
2. Original: size = `source_bps * seconds / 8`. Format = the source format.
3. Fit N: `video_bps` = `budget::video_bitrate(N, seconds rounded up, 128000)`. If `source_bps * seconds / 8` is not larger than `N * 0.95`, use the Original result. If not: format = `budget::pick_output(source width, source height, video_bps, source fps)` and size = `N * 0.95`.
4. Custom: the same as Fit with the custom limit. The Resolution and Frame rate fields limit the format.
5. Save copy: size = `source_bps * (whole-second range) / 8`. Show it in the note below the button with the word `about`.

Notices in the panel, below the prediction (one at a time, first match):

| Condition | Kind | Title | Text | Button |
|---|---|---|---|---|
| The prediction is over the limit | Warning | `Discord rejects files over 20 MB` | `Use Fit 20 MB, or make the selection shorter than 28 s.` | `Use Fit 20 MB` |
| `OutputFormat.below_quality_floor` | Warning | `Low picture quality` | `120 s is long for 20 MB. Make the selection shorter, or use Fit 50 MB.` | |
| The output is 30 fps and the source is 60 fps | Warning | `The export uses 30 fps` | `A selection of 52 s or less keeps 60 fps.` | |
| A Fit target does the same as Original | Info | `This clip already fits 20 MB` | `Use Save copy or Copy. An export does not make it better.` | |
| The recorder state is Buffering and `game` has a value | Warning | `A game is running` | `An export uses the graphics card and can lower the FPS of the game.` | |

The seconds in these texts are computed: the longest whole-second selection that removes the condition. If no length removes it, leave that sentence out.

### 6.6 Actions

| Button | Behavior |
|---|---|
| `Export and copy` (accent, 40 px) | Starts the export of the selection with the selected target. When it is complete, the new clip goes to the clipboard. Shortcut: Ctrl+Enter. |
| `Copy` (replaces `Export and copy`) | Only when the target is `Original` and the selection is the whole clip: there is nothing to export, so the button copies the clip. |
| `Save copy` | Writes the whole-second range to a new clip, at once. Then a snackbar shows `Saved a copy: 12.1 / 20 MB.` with the button `Copy`. Shortcut: Ctrl+S. Disabled when the selection is the whole clip, with the note `This is the whole clip with no change. Move a handle to cut the clip.` |

The note below `Save copy`: `Save copy is instant and keeps the quality. It cuts on whole seconds: 0:12 to 0:46, about 26.7 MB.`

New files:

1. An export or a copy never changes the source file.
2. The new file is next to the source. Name: the source name plus ` (20 MB)`, ` (50 MB)`, ` (custom)`, ` (original)` or ` (trim)`. If the name exists, add ` 2`, ` 3`.
3. The new clip keeps the game and the title of the source. Its date is now, so it is at the top of the library under `Today`.
4. `limit_bytes` of the new clip: the target limit for Fit and Custom. The limit of the source for Original and Save copy.

### 6.7 Export states

| State | Panel content |
|---|---|
| Ready | Targets, prediction, notices, `Export and copy`, `Save copy` |
| Exporting | Targets at 50% opacity and locked. `Exporting: Fit 20 MB`, percent at 40 px, progress bar, format, `21.1 of 34.0 s encoded`, button `Cancel`, note `fn8 copies the clip when the export is complete.` The timeline is locked. The player still works. |
| Done | `Exported and copied` with the done icon, the size badge of the new clip, `Press Ctrl+V in Discord.`, format and length, file name, buttons `Copy again` and `Show in folder`, then `New export` and the note `The new clip is in the library, under Today.` Focus goes to `Copy again`. |
| Failed | The Ready content plus the error info bar `The export failed` with `Try again` |
| Cancelled | Back to Ready. fn8 deletes the partial file. No message. |

If the user leaves the Trim screen during an export, the export continues. The Library shows the progress on the card of the source clip (the state `Fit in progress` in `components.html`, with the target name).

### 6.8 Keyboard and focus order

Focus order: Back, `Copy`, Favorite, Rename, Show in folder, Delete, Play, `Set start`, `Set end`, Mute, volume, start handle, end handle, targets (one Tab stop, arrow keys inside), Custom fields, notice button, `Export and copy`, `Save copy`.

| Key | Action |
|---|---|
| Space | Play or Pause |
| Left, Right | Playhead 1 s back or forward (when no handle and no slider has focus) |
| , and . | Playhead 1 frame back or forward |
| I, O | Set start, Set end |
| M | Mute |
| 1, 2, 3, 4 | Select a target |
| Ctrl+Enter | Export and copy |
| Ctrl+S | Save copy |
| Ctrl+C | Copy the clip |
| F, F2, Del | Favorite, Rename, Delete (Delete goes back to the Library with the undo snackbar) |
| Esc | Back to the Library |

## 7. Screen 4: settings

Mockups: `settings.html`, `settings-hotkey.html`, `settings-games.html` (one page, 3 scroll positions).

### 7.1 Layout and behavior

1. Left: a list of 10 sections, 200 px wide. A click scrolls the page to the section. The section at the top of the view is marked (bar at the left, semibold text).
2. Right: one column, 760 px wide at most. Each section has a title and rows. A row has the name and one line of help at the left, and the control at the right.
3. Each change applies at once: the UI writes `config.toml` with `toml_edit` and sends `ReloadConfig`. A slider or a number field waits 300 ms after the last change.
4. A switch shows the word `On` or `Off` next to it.
5. If the write fails, show an error info bar at the top of the page: `fn8 cannot write the settings file` and the path.

### 7.2 Rows

| Section | Row | Control | Config field | Help text |
|---|---|---|---|---|
| Clip | `Clip length` | Select: 15, 30, 45, 60, 90, 120 s | `clip.seconds` | `fn8 keeps this much of the game in memory.` |
| Clip | `Size limit` | Segments: `20 MB`, `50 MB`, `Custom`. Custom shows a number field (1 to 1000) and `MB`. | `clip.limit_bytes` | `Discord free: 20 MB. Nitro Basic: 50 MB. fn8 makes each new clip fit the limit.` |
| Clip | Result (info bar, no control) | | | Title: `A 30 s clip at 20 MB is 1600 x 900 at 60 fps`. Text: `Video 4.94 Mbps. The buffer uses about 20 MB of memory.` |
| Clip | `Video format` | Select: `H.264`, `AV1` | `clip.codec` | `H.264 plays in Discord on each device.` |
| Clip | `Copy each saved clip` | Switch | `clip.copy_to_clipboard` | `After a save, press Ctrl+V in Discord.` |
| Capture | `Screen` | None | | `fn8 records the monitor that shows the game.` |
| Capture | `Maximum frame rate` | Select: `60 fps`, `30 fps` | `capture.max_fps` | `fn8 uses 30 fps when a long clip needs it to stay sharp.` |
| Capture | `Show the mouse pointer` | Switch | `capture.cursor` | |
| Audio | `Sound source` | Radio: `Game only`, `All system audio`, `No sound` | `audio.source` | `With Game only, the clip has no sound from a music player, a browser or voice chat.` |
| Audio | `Microphone` | Switch | `audio.microphone` | `Adds the default microphone to each clip.` |
| Hotkey | `Save key` | Key, `Change`, `Test` | `hotkey.save_vk` | `The game also receives this key.` |
| Confirmation | `Save sound` | Switch | `confirm.sound` | `fn8 plays a short sound when the clip is on the disk.` |
| Confirmation | `Volume` | Slider 0 to 100, the number, `Play` | `confirm.volume` | |
| Confirmation | `Tray icon` | None | | `The tray icon changes for 1 s after each save. It shows a triangle while fn8 has an error.` |
| Storage | `Clip folder` | `Change`, `Open` | `storage.folder` | The path, in the mono font |
| Storage | `Storage cap` | Number field with `GB`, and a switch | `storage.cap_bytes` | Off: `Off. fn8 never deletes clips.` On: `When the folder is larger than the cap, fn8 moves the oldest clips to the Recycle Bin. Favorites stay.` |
| Games | `Start with a game` | Switch | `games.auto_arm` | `The buffer starts when a full-screen game has focus.` |
| Games | `Always start for` | List of programs, `Add program` | `games.allow` | `Programs that start the buffer when they have focus.` |
| Games | `Never start for` | List of programs, `Add program` | `games.deny` | `If a program is in both lists, fn8 does not start.` |
| Startup | `Start fn8 with Windows` | Switch | `start_with_windows` | `fn8 starts in the tray. It opens no window.` |
| Appearance | `Theme` | Select: `Dark`, `Light`, `Use system setting` | `[ui] theme` | |
| About | `fn8` and the version | `Open config file` | | The path of `config.toml` |

More rules:

1. The Result row of Clip uses `budget::video_bitrate` and `budget::pick_output` with the size of the primary monitor. Memory = (video bitrate + audio bitrate) x (clip length + 1 s) / 8. If `below_quality_floor` is true, the row is a warning: `Low picture quality at this length and limit` with the text `Use a shorter clip length or a larger limit.`
2. While the recorder state is Buffering, a change of `Clip length`, `Size limit` or `Video format` shows the snackbar `The buffer starts again with the new settings.`
3. Show `AV1` in `Video format` only when the recorder supports it (milestone M4). Until then the row shows `H.264` as text with no select.
4. `Storage cap` off writes no `cap_bytes`. The number field is disabled while the switch is off. The smallest cap is 1 GB.
5. `Clip folder`, `Change`: a folder dialog opens. After the change, show the snackbar `New clips go to the new folder. fn8 does not move the old clips.`
6. `Microphone` on: add the help line `fn8 opens the microphone only while the buffer is on.`
7. `Add program` opens a menu with the programs that have a window now (file names, for example `cs2.exe`), and the item `Type a name`. A name must end with `.exe`. Names are not case-sensitive. A name that is in the list already is not added again. Each program in a list has a remove button with `aria-label="Remove cs2.exe"`.
8. `Play` plays `saved.wav` one time at the set volume, in the UI. It is the only place where the UI makes a sound, with the hotkey test.

### 7.3 Save key

Change:

1. `Change` puts the key in the listening state: dashed border, text `Press a key`. The help text becomes `Press the new key. Esc cancels.`
2. The next key press sets the key. The UI reads the key from the keyboard event of its own window.
3. fn8 supports one key with no Ctrl, Alt, Shift or Win. A modifier key alone does not set the key.
4. These keys are not permitted: Esc, Enter, Space, Tab. They control the UI. Show `fn8 cannot use this key` for 4 s.

Warnings (a warning info bar below the row, the key is still set):

| Condition | Title | Text |
|---|---|---|
| The key is a letter, a digit, an arrow key or a punctuation key | `Games and chat use this key` | `fn8 saves a clip each time that you press G. A function key is safer.` |
| A program that uses the same key by default is running | `Medal also uses F8` | `Medal is running. One press of F8 saves a clip in both programs. Change the key in one of them.` |

Known programs for the second warning: Medal (`Medal.exe`, F8, from the Medal feature list in `design/references.md`). [INFERENCE] Steam (`steam.exe`, F12 for screenshots) is a second candidate: verify the key before you add it. Show the warning only while the program runs.

Test:

1. `Test` sends `TestHotkey`. The key shows the listening state and the help text is `Press F8 now.`
2. On `HotkeyPressed`: play `saved.wav`, and show the success info bar `fn8 received F8` with the text `The key and the sound work.`
3. After 10 s with no `HotkeyPressed`: show the warning info bar `fn8 did not receive F8` with the text `If the game runs as administrator, fn8 cannot see the key. Use a different key, or start fn8 as administrator.` and the button `Test again`.
4. The test must end when the 10 s end or when the user leaves the screen. See the contract change request about `TestHotkey` in the WP-D1 report: without it, the next real F8 press after a test with no key saves nothing.

### 7.4 Focus order

Tabs, Buffer switch, section list (one Tab stop, arrow keys inside), then each control from top to bottom.

## 8. Screen 5: first run

Mockups: `first-run-1.html`, `first-run-1-failed.html`, `first-run-2.html`, `first-run-3.html`, `first-run-3-done.html`.

1. The first run shows when `config.toml` does not exist. `Finish` or `Skip setup` writes the file. The first run then never shows again.
2. The screen has a step list at the top (`Encoder`, `Discord`, `F8 test`), one step in the center (640 px wide), and the buttons at the bottom: `Skip setup` at the left, `Back` and `Next` (or `Finish`) at the right.
3. A done step has a check mark in its circle. The current step has a filled circle and semibold text.

### 8.1 Step 1: encoder

Title: `Check the video encoder`. Text: `fn8 records with the encoder of your graphics card. This keeps the FPS cost low.`

The check starts when the step opens:

1. Connect to the recorder. Start `fn8.exe` if it does not run. Result row: `The recorder is running` with `fn8.exe answers.`
2. Remember the buffer state. Send `SetBuffer { on: true }`. Wait for a `Status`, 10 s at most.
3. `state = buffering`: result row `The encoder is ready` with `Status.encoder` in the mono font. `Next` is enabled and has the focus.
4. `state = error`, or no answer in 10 s: result row `The encoder did not start` with `Status.error` and the sentence `fn8 needs an NVIDIA graphics card (GTX 900 series or newer) and a current driver.` The row has the error color and the error icon. Below: the button `Check again` and the text `Update the graphics driver, then check again.` `Next` is disabled. `Skip setup` stays enabled.
5. Send `SetBuffer` with the remembered state.

While the check runs, each row shows `Checking…` with no icon.

### 8.2 Step 2: Discord limit

Title: `Select your Discord upload limit`. Text: `fn8 makes each clip fit this limit. Discord rejects a larger file.`

Two large choices (radio group, arrow keys change the choice):

| Choice | Line 2 | Line 3 |
|---|---|---|
| `20 MB` | `Discord free` | `A 30 s clip: 1600 x 900, 60 fps` |
| `50 MB` | `Nitro Basic` | `A 30 s clip: 1920 x 1080, 60 fps` |

Line 3 comes from the budget rule for the primary monitor. `20 MB` is selected at the start. Note below: `You can change the limit in Settings. You can also export one clip for the other limit.` `Next` writes `clip.limit_bytes`.

### 8.3 Step 3: F8 test

Title: `Press F8`. Text: `In a game, F8 saves the last 30 s. Press F8 now to test the key and the sound.`

1. The step sends `TestHotkey` when it opens. The large key has a dashed border and the text below is `Waiting for F8…`. `Finish` is disabled.
2. On `HotkeyPressed`: the key shows the pressed state (accent fill, moved down), the UI plays `saved.wav`, and the text is `fn8 received F8 and played the save sound.` with a check mark. `Finish` is enabled and has the focus.
3. After the press, a row shows: `Sound volume`, the slider, the number, `Play again`, `Use a different key`.
4. `Use a different key` starts the key capture of section 7.3 in this step.
5. A second press of F8 plays the sound again.
6. `Finish` and `Skip setup` open the Library (empty state).

## 9. Sounds

| File | When | Design |
|---|---|---|
| `assets/sounds/saved.wav` | The clip file is on the disk. Also in the F8 test and with `Play` in Settings. | 180 ms. Two soft bell notes that go up (A5 then E6). Peak -6 dBFS. |
| `assets/sounds/error.wav` | An error starts. F8 while the buffer is off. | 190 ms. Two low hollow pulses that go down (D#4 then A#3). Peak -6 dBFS. |

1. Both files are 48 kHz, 16-bit, mono. `design/sounds/make_sounds.py` makes them and checks the limits (200 ms, -3 dBFS).
2. The two sounds differ in pitch (the save sound has 4.7 times the zero crossings), in direction (up and down) and in rhythm (joined notes and separate pulses).
3. `confirm.volume` scales both sounds. `confirm.sound` off turns both sounds off. The tray icon still changes.
4. Nobody listened to the sounds during WP-D1 (desktop rule). The owner must listen and accept them.

## 10. Contrast and color-blind use

1. Each text color is a solid token. `python design/contrast.py` computes each permitted text and background pair in both themes and fails below 4.5:1.
2. Result on 2026-12-04: 86 pairs for each theme, 0 failures. Lowest text contrast: 4.83:1 in dark (`--text-tertiary` on `--control-hover`), 4.96:1 in light (`--text-tertiary` on `--control-press`).
3. Control borders, the focus ring, switch fills and the favorite star have 3:1 or more (same script).
4. Disabled text (`--text-disabled`) is outside the check. Use it only on a disabled control.
5. Do not put text on a thumbnail or a video without the scrim (`--scrim` with `--on-scrim`).

States that have a second signal next to the color:

| State | Color | Second signal |
|---|---|---|
| Clip fits | Green | Check mark icon, hidden text `Fits:` |
| Clip is over | Red | Warning sign icon, hidden text `Over the limit:`, the main button changes to `Fit` |
| Selected tab, section, segment | Accent | Bar next to the item, semibold text |
| Selected chip, target, choice | Accent border and tint | Semibold text or a filled radio mark |
| Switch | Accent fill | Knob position. In Settings also the word `On` or `Off`. In the top bar the status text gives the state. |
| Recorder state | Green, white, red, gray | Icon shape (ring, ring with dot, disc with arrow, triangle) and text |
| Info bar kind | Tint | Icon shape (circle with i, triangle, circle with x, circle with check) and the title text |
| Tray icon | Gray, green, white, red | Shape. `python design/icons/check_icons.py` compares the 4 icons at 16 px in lightness only, on a dark and on a light taskbar. |

## 11. Not in version 1

1. Selection of more than one clip. Del on one card and then the next card is the fast path.
2. Text search. The filter is by game and by favorite.
3. A capture card or toast over the game.
4. Upload, share links, accounts.
5. A custom title bar.
6. Window capture, AV1 (until milestone M4).

## 12. Decisions that the integrator must know

1. A click on the tray icon opens the menu. It does not toggle the buffer (section 4.2).
2. A clip with no title shows the game name, not the file name (section 5.2). `clip.rs` says "`None` shows the file name": the file name is in the tooltip.
3. The size badge compares a clip with its own limit, `ClipMeta.limit_bytes` (section 3.7).
4. `Export and copy` copies the new clip with no second click (section 6.6). `Clip.copy_to_clipboard` controls only the copy after F8.
5. The theme is stored as `[ui] theme` in `config.toml` (section 3.4).
6. The first run shows when `config.toml` does not exist (section 8).
7. The encoder check of the first run uses `SetBuffer` and `Status` (section 8.1). It turns the buffer on for a short time.

## 13. Checks

Run all design checks: `python design/check.py`. Add `--screenshots` to write the PNG files again.

| Check | Script | Fails when |
|---|---|---|
| Contrast | `design/contrast.py` | A text pair is below 4.5:1, a shape pair is below 3:1, or a text token is in no pair |
| Tray icons | `design/icons/check_icons.py` | An ICO has no 16, 20, 24 or 32 px image, a state is hard to see at 16 px, or two states look alike without color |
| Sounds | `design/sounds/make_sounds.py --check` | A sound is longer than 200 ms, its peak is above -3 dBFS, the format is wrong, or the two sounds are too similar |
| Tokens | `design/check.py` | `components.css` has a color literal |
| Mockups | `design/check.py` | A page has a console error, a script error, a missing file or a network request, does not fit 1280 x 800, or cuts off content in a checked container |

The mockup check needs the Python package `playwright` with Chromium. It runs headless: no window opens. The other checks need only the Python standard library.

To make the icons or the sounds again: `python design/icons/make_icons.py` and `python design/sounds/make_sounds.py`. Both give the same bytes on each run.
