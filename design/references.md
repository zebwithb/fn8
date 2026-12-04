# fn8 UI: references

Checked 2026-12-04. I read each page below. For 4 references I also looked at the picture that the page shows (marked "picture"). I copied no asset, no icon, no text and no code. All pictures in the mockups are CSS gradients.

Not examined: a running copy of Medal, the NVIDIA App, Steam or Discord. The owner's desktop must stay quiet, so I started no app. The findings come from the vendor pages, guides and user threads.

## 1. NVIDIA App: overlay and gallery

- Page: https://www.nvidia.com/en-us/geforce/news/nvidia-app-download-and-features/
- Picture: https://www.nvidia.com/content/dam/en-zz/Solutions/geforce/news/nvidia-app-download-and-features/nvidia-overlay-features-crop.png
- What it is: a dark side panel (Alt+Z). Each row has an icon, a name, and a second line with the hotkey and the action ("Alt+Shift+F10 - Toggle on/off"). A strip of 4 thumbnails opens the Gallery. The Gallery sorts captures by game and filters by screenshot or video.

| Took | Where in fn8 |
|---|---|
| The hotkey is next to the action name, always visible | Tray menu: `Save clip` with `F8`. Tooltips of buttons give the key. |
| Name plus one line of help in each row | Settings rows |
| Captures sorted by game | Library filter chips by game |
| Neutral dark gray surfaces, one accent color | Dark theme tokens |

| Rejected | Reason |
|---|---|
| 8 features in one panel (Record, Photo mode, Highlights, Filters, Statistics) | fn8 has one job. More features cost attention and frames. |
| The Instant Replay row shows "Toggle on/off", not the state | Users lose clips when Instant Replay is off and they do not know (`docs/research/ui-ux.md`, section 4). fn8 shows the state in the tray icon, in the first menu line and in the top bar. |
| An overlay over the game | fn8 draws nothing over the game. An overlay toast was also recorded into the next clip (same research). |
| Thumbnails with no size and no length | Each fn8 card shows length and size. |

## 2. Steam Game Recording: timeline and export dialog

- Guide with pictures: https://steamdeckhq.com/tips-and-guides/how-to-use-game-recording-on-the-steam-deck-all-features-explained/
- Picture, export dialog: https://steamdeckhq.com/wp-content/uploads/2024/11/SteamGameRecordingExportVideo-1-1024x640.png
- Picture, clip editor: https://steamdeckhq.com/wp-content/uploads/2024/11/SteamGameRecordingEditClipsSteamDeck-1024x640.jpg
- User thread with the beta notes: https://steamcommunity.com/discussions/forum/1/4843149028236029944/
- Valve page: https://store.steampowered.com/gamerecording (the text reader returned the page header only, so I did not use it)
- What it is: the export dialog has 3 tabs: Original, File Size, Custom. Below the tabs: a thumbnail, then LENGTH (9:42, 1280x800, 60fps) and SIZE (533.18 MB, H.264, 7.5 Mbps), then the file name and folder, then "Export Video" and "Cancel". The clip editor has a thin timeline bar, a highlighted range with 2 dashed handles, a time readout ("0:00 / 0:41"), and a Save button with "Save Clip" or "Save new Clip".

| Took | Where in fn8 |
|---|---|
| The 3 export choices Original / File Size / Custom | The 4 targets: Original, Fit 20 MB, Fit 50 MB, Custom. "File Size" became 2 presets with one click each, because the Discord limits are known. |
| Size, codec, bitrate, length, picture size and frame rate are visible before the export starts | The "Predicted size" block: large size, limit, format line, bitrate line |
| Time readout "current / total" | Transport row: `0:23.4 / 1:00.0` |
| A new clip keeps the original ("Save new Clip") | Each export and each Save copy writes a new file. The source never changes. |
| Copy to clipboard as an export path (thread, post 9) | `Copy` on each card, `Export and copy` in the Trim screen |

| Rejected | Reason |
|---|---|
| Tabs for the targets | A tab hides the size of the other choices. fn8 shows the predicted size of each target in one list, so the user compares them with no click. |
| A slider for the file size | A slider needs a decision. "Fit 20 MB" needs none. Custom has a number field. |
| A thin timeline with no pictures | The user finds the moment faster on a filmstrip. |
| The size is not next to the clip in the list (users asked for it, see `docs/research/ui-ux.md`) | The size badge is on each card. |
| Export shows a progress bar and then a dialog that the user must close (thread, posts 1 to 5) | fn8 shows the result in the same panel. `Save copy` has no progress bar because it is instant. |

## 3. Medal: library, filters, sharing

- Feature list: https://medal.tv/blog/posts/medal-tv-feature-list-pc-game-clipping-editing-and-easy-sharing
- Filters: https://support.medal.tv/support/solutions/articles/48001158191-how-to-filter-clips
- Picture, top bar and filter bar: https://s3.amazonaws.com/cdn.freshdesk.com/data/helpdesk/attachments/production/48390739342/original/gkyvyUDFpofARrMhj_N9hegJOXkT-qt28A.png?1759343446
- Sharing: https://support.medal.tv/support/solutions/articles/48001169792-how-to-share-your-clips
- What it is: the top bar shows key caps next to actions ("F8 Bookmarks", "ESC Start Recording") and the capture format ("1080p 60 FPS"). The filter bar has 6 icon-only menus: Games, File Location, Type, Hashtag, People, Filter By. Sharing is a "Post" or "Copy Link" menu: the clip goes to Medal first, then a link goes to Discord or TikTok. The feature list names F8 as the default clip key.

| Took | Where in fn8 |
|---|---|
| A key cap drawn as a key | The `keycap` component: Settings, first run step 3, empty library |
| Filter by game | Filter chips |
| The capture format in view | Status line: `Buffering: Valorant, 30 s, 20 MB` |
| F8 is Medal's default key | Hotkey warning `Medal also uses F8` while Medal runs |

| Rejected | Reason |
|---|---|
| Upload, then share a link | fn8 has no upload. `Copy` puts the file on the clipboard and Discord plays it inline. |
| 6 filter menus with icons only | The owner wants lean. fn8 has one filter (game) with text labels, plus Favorites. |
| Types such as Montages, Sessions, Auto Clips, Projects | fn8 has one type: a clip. |
| Views, likes, followers, premium offers, a clip feed | Not in the product (COMMON.md, rule 3). |
| Effects, music, memes, text | Outside the job "clip under 50 MB for Discord". |

## 4. Discord: upload limits and the upload moment

- Discord FAQ: https://support.discord.com/hc/en-us/articles/25444343291031-File-Attachments-FAQ
- Third-party guide (lower trust, used for the refusal message only): https://onesol.io/blog/discord-file-too-large
- What it is: free accounts upload 20 MB, Nitro Basic 50 MB, Nitro 1 GB. Discord checks the size of the original file, before compression. MP4 with H.264, HEVC or AV1 plays. Discord says that it is "experimenting with various file upload size limits". Several files in one message show as a mosaic. The guide says that users see the refusal as a pop-up ('Your files are too powerful'), and that a boosted server has its own limit (50 MB at level 2, 100 MB at level 3).

| Took | Where in fn8 |
|---|---|
| The limit is a hard pass or fail, checked on the original file | The size badge has 2 states only: fits or over. No "almost". |
| 20 MB and 50 MB as the two common limits | First run step 2, `Fit 20 MB`, `Fit 50 MB` |
| The limits can change | `Custom` limit in Settings and in the export targets |
| A boosted server gives 50 MB to a free user | `Fit 50 MB` is always in the target list, also for a user with a 20 MB limit |
| Discord shows a refusal only after the user tries | fn8 shows the verdict before the user leaves fn8: on the card, and before an export starts |

| Rejected | Reason |
|---|---|
| The Discord colors and logo | fn8 is not a Discord product. The UI text uses the name "Discord" only. |
| A "Send to Discord" button that drives the Discord window | That needs simulated input or an account. `Ctrl+V` is one key press and works in each chat app. |

## 5. Windows 11: type, geometry, color, motion

- Typography: https://learn.microsoft.com/en-us/windows/apps/design/signature-experiences/typography
- Geometry: https://learn.microsoft.com/en-us/windows/apps/design/signature-experiences/geometry
- Color: https://learn.microsoft.com/en-us/windows/apps/design/signature-experiences/color
- Motion: https://learn.microsoft.com/en-us/windows/apps/design/signature-experiences/motion

| Took | Where in fn8 |
|---|---|
| Segoe UI Variable. Type ramp 12/16, 14/20, 18/24, 20/28, 28/36, 40/52. Regular and Semibold only. Sentence case. Minimum 12 px. | `--font-*` tokens, spec section 3.5 |
| Corner radius 4 px for controls and bars, 8 px for cards, menus and dialogs | `--radius-control`, `--radius-card` |
| "Darker colors indicate background surfaces of less importance" | `--bg` is darker than `--surface`, which is darker than `--surface-raised` |
| Accent color used sparingly, for interactive state | One accent. Only one accent button for each screen region. |
| Do not use red and green as the only difference (8% of men are red-green color-blind) | Check mark and warning sign in the size badge. Shapes for the tray states. Spec section 10. |
| Timing 83 ms (opacity), 167 ms, 250 ms. Ease `cubic-bezier(0, 0, 0, 1)`. | `--dur-*` and `--ease-*` tokens |

| Rejected | Reason |
|---|---|
| Mica or Acrylic window material | It needs a transparent webview and window effects. Solid surfaces cost nothing and are easy to check for contrast. |
| The user's Windows accent color | A fixed accent lets the contrast script check each pair. A user accent can fail 4.5:1. |
| Page transitions and connected animations | Lean and fast: screens change with no animation over 250 ms. |

## 6. Windows 11: settings pages

- Page: https://learn.microsoft.com/en-us/windows/apps/design/app-settings/guidelines-for-app-settings

| Took | Where in fn8 |
|---|---|
| One scrolling column, limited width, section headers in the BodyStrong style | Settings layout, `--settings-max-width` |
| A card for each setting: header, description, control at the right | The `setting` row |
| Toggle switch for on or off. Radio buttons for up to 5 options. Combo box for a compact list. | Switches, the Sound source radio group, selects |
| "When a user changes a setting, the app should immediately reflect the change" | No Save button |
| Theme options "Light", "Dark", "Use system setting" | Theme select |
| An About block at the end | About section |
| "Add a descriptive message if one of the controls is disabled" | Notes below disabled buttons (`Save copy`, storage cap field) |

| Rejected | Reason |
|---|---|
| "Keep the total number of settings to a maximum of four or five" | fn8 has 20 settings that PLAN.md requires. The section list at the left keeps them easy to find. |
| Expanders that hide sub-options | Each setting is visible. Nothing important hides. |
| Settings as the last item of a navigation pane | fn8 has 2 destinations. Two tabs in the top bar are enough. |

## 7. Windows: notification area (tray) and menus

- Notification area: https://learn.microsoft.com/en-us/windows/win32/uxguide/winenv-notification (written for Windows 7, "Much of the guidance still applies in principle")
- Menus: https://learn.microsoft.com/en-us/windows/apps/develop/ui/controls/menus-and-context-menus

| Took | Where in fn8 |
|---|---|
| "Use an icon with 16x16, 20x20, and 24x24 pixel versions" | ICO files with 16, 20, 24 and 32 px |
| "Prefer icons with unique outlines over square or rectangular shaped icons" | Ring, disc and triangle outlines |
| "Use icon variations ... to indicate status". Reserve red, yellow and green for status. | 4 state icons. Gray for off. |
| "Don't flash the icon." "Don't change the icon rapidly." | The Saving icon shows one time for 1 s. No blink. |
| Right-click shows the context menu. Double-click runs the default command. | Spec section 4.2 |
| Menu order: primary commands, separator, on or off command with a check mark, separator, options, exit | Tray menu order |
| "Use check marks to indicate state ... Don't ... change option labels" | `Buffer on` with a check mark. The label stays. |
| Background tasks have a suspend command. An Exit command quits for this session. | `Buffer on`, `Quit fn8` |
| Tooltip format "name - status", concise, no ending punctuation, no "how to" text | Tooltips such as `fn8: off` |
| Frequent commands sit directly on the element, secondary commands go into a context menu | `Copy` is a button on each card. Rename and Delete are also in the card menu. |

| Rejected | Reason |
|---|---|
| Left click opens a flyout window with settings | A flyout needs a window in the recorder. The recorder has no webview. The native menu is enough. |
| "Display icon in notification area" option | The tray icon is the only signal during play. fn8 never hides it. |
| Remove a menu item that does not apply | `Save clip` stays in the menu and is disabled while the buffer is off. A menu that keeps its shape is faster to use. |

## 8. Prior art from the project research

Source: `docs/research/ui-ux.md` (Hindsight, Backsight, Rewind, user threads). I did not open these projects again. COMMON.md forbids copies of their code.

| Took | Where in fn8 |
|---|---|
| Sound plus tray icon as the save signal (OBS and Hindsight findings) | Spec sections 4 and 9 |
| "18.4 / 20 MB" with a pass or fail color before export (Steam user request) | Size badge, predicted size |
| Storage cleanup only by a cap, to the Recycle Bin, favorites stay, undo (Outplayed incidents, Rewind's 8 s undo) | Storage cap texts, Delete with an 8 s Undo |
| Key clash detection (Backsight) | Hotkey warnings |

| Rejected | Reason |
|---|---|
| A card over the game after a save (Hindsight) | The owner asked for sound and tray flash only. |
| AI highlights, shorts, captions (Backsight) | Feature sprawl. |
