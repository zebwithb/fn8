# CPUI spike (WP-N1): can a native CPU-rendered window carry the fn8 app?

Status: WP-N1 result, 2026-12-05. Reader: the owner and the integrator.

> **Decision (2026-12-05): stay on Tauri.** The owner opened the spike window and said: "the cpui native seemed worse, i couldn't click the settings button, and i dont seem to experience the same speed". The spike wired only the library and the player (Settings had no screen), but the owner's speed impression at 2560x1440 decides it: CPU drawing scales with the window area, and the offscreen measurements ran at 1280x800. The crate `crates/fn8-native` and the `cpui` workspace dependency were removed after this decision; this document and the git history (merge `98ae750`) keep the result. The library window closes when the owner plays, which frees the WebView2 memory.

The owner said: "there's a github repo cpui we could use". The repo is https://github.com/DEEIX-AI/cpui (crate `cpui` 0.1.3, Apache-2.0).

## 1. Result

1. The spike crate `crates/fn8-native` shows the library screen and a clip player in the design v2 look, with CPUI 0.1.3.
2. It reads the owner's real library without a write. It reads the recorder state over the pipe with `GetStatus` only.
3. The library idle uses **26 MB private memory in 1 process**. The Tauri app uses **339 MB in 8 processes**.
4. The CPUI app creates **no GPU device**. Idle, it uses **0 to 0.9 ms CPU per second**.
5. The player plays a 1600 x 900, 60 fps clip at **58.6 fps** with **2.2 % dropped frames**. It uses **54 % of one CPU core**, mostly for decode and the copy of the frame.
6. Recommendation: **move now**, after one check by the owner (section 7).

## 2. How it was measured

1. All runs are release builds on the owner's PC: AMD Ryzen 7 5800X3D, 16 threads, display 2560 x 1440 at 96 DPI (scale 1.0).
2. No window opened. `fn8-native bench` drives a `cpui::Context` into an offscreen target of 1280 x 800, the same way the window does: one frame each time a thread wakes it.
3. `crates/fn8-native/scripts/measure.ps1` starts the bench hidden. Each second it reads `PrivateMemorySize64`, `WorkingSet64`, `TotalProcessorTime` and the counter `\GPU Engine(pid_<pid>_*)\Utilization Percentage`. The first 3 s are not counted.
4. The same counter query on `dwm.exe` returned 30 engine instances. So the query works, and 0 instances means that the process has no GPU device.
5. The PC was busy: VALORANT, Discord PTB and SteelSeries Sonar ran, and the CPU load was about 70 %. The numbers are therefore a realistic case: fn8 runs beside a game.
6. The clip for the player: `Desktop 2026-12-05 01-27-06.mp4` (VALORANT, 1600 x 900, 60 fps, 29.5 s, 18.6 MB). The decoder scaled it to 1110 x 625, the size of the player area.

## 3. Measurements

| Measurement | fn8-native (CPUI) | fn8-ui.exe (Tauri 2 + WebView2) |
|---|---|---|
| Processes | 1 | 8 (given in the brief) |
| Library open and idle: private memory | 26.3 MB | 339 MB (given) |
| Library open and idle: working set | 31.2 MB | 475 MB (given) |
| Player, 30 s 1600x900 60 fps clip: private memory | 71.0 MB | Not measured: the player needs a visible WebView2 window |
| Player: working set | 74.0 MB | Not measured (same reason) |
| CPU time per second, idle | 0 to 0.9 ms (3 runs) | Not measured: no number in the brief, and a new run needs a visible window |
| CPU time per second, playing | 543 ms (one earlier run with a scaled copy: 462 ms) | Not measured (visible window) |
| Dropped frames, playing | 39 of 1770 (2.2 %), 1 late draw, 58.6 fps shown | Not measured (visible window) |
| Draw time per frame, playing | 3.4 ms average, 47 ms maximum | Not measured |
| Decode and RGBA conversion per frame (CPU, 2 threads) | 3.3 ms average | WebView2 decodes on the GPU [INFERENCE] |
| GPU use | None: 0 GPU engine instances for the process in all runs | WebView2 composites on the GPU that the game uses (brief); not measured again |
| Start to the first frame, inside the process | 340 to 480 ms; of this, CPUI font setup 270 to 420 ms | Not measured (visible window) |
| Start to the first frame, from process start | 0.9 to 2.3 s (includes loading the FFmpeg DLLs) | Not measured (visible window) |
| Exe size | 7.3 MB (7,269,376 bytes) | 13.5 MB (13,509,632 bytes, release, main checkout) plus the WebView2 runtime of Windows |
| Shared files | FFmpeg DLLs (about 170 MB), the same for both | The same |

Limits of the CPUI numbers:

1. The window was not measured. A real window adds winit and the presentation buffers: about 8 MB for two 1280 x 800 buffers [INFERENCE]. CPUI frees the buffers of an idle window.
2. The window copies only the redrawn area to the screen (GDI `BitBlt`). DWM composites each window on the GPU, also a CPUI window and a WebView2 window. CPUI itself adds no GPU work.
3. The library has 5 clips. Each thumbnail is 384 x 216 RGBA (332 KB), so 5 thumbnails use 1.7 MB. 500 clips need a bounded cache (section 5).
4. The player was muted (`FN8_ALLOW_AUDIO_RENDER` was not set). With audio, it keeps the decoded samples: 11.5 MB for 30 s of 48 kHz stereo float.

## 4. Theme: design v2 tokens in CPUI

`crates/fn8-native/src/theme.rs` makes the dark and the light theme from the tokens of `design/v2/tokens.css`. Each color has R = G = B. `with_radius(0.0)` sets each radius to 0. Motion is 0.

| Design v2 token | CPUI mapping |
|---|---|
| `--bg` | `Theme::background` |
| `--surface` | fn8 containers (`.bg(...)`) |
| `--surface-raised` | `Theme::tooltip` |
| `--surface-hover`, `--selected` | fn8 hover styles (`.hover(...)`) and the game list |
| `--control` | `Theme::surface` (CPUI fills inputs and menus with it) and fn8 buttons |
| `--control-hover` | `Theme::secondary` and fn8 hover styles |
| `--control-press` | Not used in the spike. CPUI can express it with `.active(...)` |
| `--sunken` | `Theme::muted` |
| `--video-bg` | The black video area |
| `--stroke` | fn8 dividers and card borders. Not a theme color: CPUI separators use `Theme::border` |
| `--stroke-control` | `Theme::border`, `Theme::border_strong` |
| `--text` | `Theme::foreground`, `Theme::secondary_foreground`, `Theme::tooltip_foreground` |
| `--text-secondary` | fn8 text colors |
| `--text-tertiary` | `Theme::muted_foreground` |
| `--text-disabled` | **Cannot express**: CPUI dims a disabled control with `disabled_opacity`, not with a color |
| `--inv`, `--inv-hover`, `--inv-press`, `--on-inv` | `accent`, `accent_hover`, `accent_active`, `accent_foreground` (also `danger` and `success`) |
| `--mid`, `--on-mid` | `warning`, `warning_foreground` |
| `--focus` | `Theme::ring` (CPUI draws its own ring width) |
| `--scrim`, `--on-scrim` | `Theme::scrim` and the length cell of a thumbnail |
| `--handle`, `--lane-dim`, `--video-text` | fn8 canvas colors |
| `--font-mono` | `FontSet` with Cascadia Mono, then Consolas, for UI and mono text |
| Caption 12, body 13, subtitle 16, title 24 px | `font_size_sm`, `font_size`, `font_size_heading`, `font_size_title` |
| Display 40 px | `.text_size(40)` on the text |
| Weights 400 and 700 | `font_normal`, `font_bold` (Cascadia Mono is a variable font; bold works) |
| Line heights 16, 20, 24, 32, 48 px | **Cannot express**: CPUI takes the line height from the font metrics |
| `--label-spacing` (0.08 em) | **Cannot express**: CPUI has no letter spacing |
| Radius 0 | `with_radius(0.0)`. **Not for all widgets**: `Badge`, `Switch`, `Radio`, `Avatar` and the scroll bar thumb are round in all themes. fn8 does not use them |
| Scroll bar: square, 10 px, always visible | **Cannot express**: the CPUI thumb is round and shows only while the pointer is on the area |
| Shadows (none) | `Theme::shadow` with alpha 0 |
| Motion 0; progress 100 ms linear | `Theme::motion = 0`; a progress fill can use `animate_with` |
| Control height 28, large 36 | `control_height`, `control_height_lg` |

## 5. Gaps

| Feature | CPUI has it | fn8 must build it | Blocked |
|---|---|---|---|
| Video player | No video widget | Built in the spike: FFmpeg CPU decode, RGBA at the area size, play clock, seek, waveform, dropped-frame count. Audio output through WASAPI is built but only runs with `FN8_ALLOW_AUDIO_RENDER=1`; it was not run | No |
| Drag a clip out to Discord (OLE drag source) | No (only drop: `dropped_files`) | `DoDragDrop` with a `CF_HDROP` data object, started from a pointer drag on the UI thread. The logic of `crates/fn8-ui/src/drag.rs` can stay. CPUI gives no window handle; `win.rs` finds it with `EnumWindows` | No |
| File drop | Yes: `Ui::dropped_files`, `Ui::files_hovering` | | No |
| Tray | No | Not needed: `fn8.exe` has its own tray (`fn8-shell`) | No |
| Multi-select grid | Only in `Table` | The selection state, Ctrl and Shift clicks (`Input::command`, `Input::shift`) | No |
| Virtual scrolling of 500 clips | `Ui::list` builds only the visible rows (one row height) | Rows of cards (4 per row) in a list, day headers as rows, and a bounded thumbnail cache (64 thumbnails = 21 MB) | No |
| Text input in the search box | Yes: `text_input`, IME, clipboard text. Drawn in the spike; typing was not tested | | No |
| Keyboard shortcuts | Yes: `Keymap`, `Shortcut`, `Action`, `key_pressed`. The player uses Space, Esc, Left, Right; not tested | | No |
| Tooltips on keyboard focus | **No**: a CPUI tooltip shows only on hover (`popup.rs`, `tooltip_range`) | A popover that opens while the help glyph has focus | No |
| Screen reader names | Yes: AccessKit (UI Automation on Windows); `aria_label` on widgets, canvases and custom areas. Not tested with Narrator | | No |
| Window icon | Yes: `Options::icon` (used). Not seen: no window opened | | No |
| Square window corners (`DWMWCP_DONOTROUND`) | No API | Built in `win.rs`: DWM corner preference, dark title bar and caption color `--bg`. Not seen: no window opened | No |
| DPI scaling | Yes: the scale factor of winit; text and lines are drawn at the physical size | The decoder size follows the player area at open; after a resize, CPUI scales the frame without a filter (issue #163) | No |
| Editor timeline with thumbnails and 3 waveform lanes | Canvas (vector) and custom areas (`Frame::pixels` for images) | Built in the spike: 1 waveform lane with a playhead and seek by click or drag. fn8 builds the filmstrip, 3 lanes and handles. Drag responses are not in the API yet (issue #166); the spike reads the pointer while the area is pressed | No |
| Crop frame and text overlay (design v2.1) | Custom area over the video: rectangles, polygons, text | Frame, handles, text editing on the video | No |
| Square scroll bars | No | A fork or a patch of CPUI, or fn8's own scroll area | **Yes, in CPUI 0.1.3** |
| Letter spacing of uppercase labels | No | Drop the spacing, or a patch of CPUI | **Yes, in CPUI 0.1.3** |

## 6. Risks

1. **Maturity.** The repo was created on 2026-11-28 (7 days ago). Version 0.1.3, 1,012 stars, 53 forks, 45 open issues and pull requests (2026-12-05). One company (DEEIX AI) maintains it.
2. **API churn.** 0.1.3 already deprecates `Ui::custom` for `Ui::custom_area`. The spike uses 2 hidden APIs: `Offscreen::with_fonts` (offscreen fonts) and `Offscreen::with_threads` (bench option). Pin `cpui = "=0.1.3"` and update on purpose.
3. **Open issues that matter for fn8:**
   1. #163: images that CPUI scales down alias (nearest pixel). fn8 must scale thumbnails and video in FFmpeg. The spike does.
   2. #177: overlapping plain boxes in a stack can change their z-order. The thumbnail overlays use a stack.
   3. #162: 1 px separators lose their background in the base layer. fn8 draws its own dividers.
   4. #166: no drag responses or scroll offsets in the API yet (pull request #160 is open).
   5. #165 and #139: window control and several windows are still in pull requests.
   6. #48: tray, global hotkeys and more desktop functions are missing (fn8.exe keeps its own).
4. **CPU cost of the player.** CPU drawing scales with the redrawn area. The 1110 x 625 player costs 54 % of one core with CPU decode. A full 2560 x 1440 window copies 5 times more pixels per frame [INFERENCE]. GPU decode (D3D11VA) would cut the decode part; it adds work to the video engine of the GPU.
5. **Font setup.** CPUI needs 270 to 420 ms at start to set up fonts and fallbacks. File paths instead of family names did not make it faster (314 ms).
6. **License.** Apache-2.0 permits commercial use and a fork. A shipped build must keep the license and the `NOTICE` file of CPUI. fn8 itself has no license yet ("let's worry about official stuff later").
7. **Not seen in a real window.** The rules permit no visible window. The window, the corners, the icon, the title bar, typing and resize were not seen.

## 7. Recommendation: move now

1. The main goal of fn8 is a low FPS cost. The library window often stays open beside a game. CPUI cuts it from 8 processes and 339 MB to 1 process and 26 MB, with no GPU device and no CPU use while idle.
2. The editor (WP-U3) is not built yet. If it is built in Svelte first, a later move rewrites it a second time.
3. The 2 blocked items (square scroll bars, letter spacing) are small visual changes. A fork is possible under Apache-2.0.
4. Condition: before WP-U3 starts, the owner opens the window once (step below) and confirms the look, the square corners, the icon, scrolling and typing.

The owner's check:

1. Build: `cargo build --release -p fn8-native`
2. Run: `cargo run --release -p fn8-native` (opens a window; it reads the library and never writes it)
3. Double-click a clip to play it. Press Space to play or pause. Press Esc to go back.

The counted work of a move:

| Part | Count |
|---|---|
| Screens to build in CPUI | 4: Library (7 states), Editor (11 mockup states), Settings (7 sections), First run (3 steps) |
| Shared parts to build | 19 Svelte components today (top bar, status bar, size badge, help glyph, menu, snackbar, keys list, info bar, update bar, slider, switch, segmented, select, timeline, thumbnail, mark, icon, highlight, clip card) |
| fn8 widgets that CPUI lacks | 5: tooltip on focus, OLE drag source, virtual card grid with multi-select, thumbnail cache, square scroll area |
| Crates | 1 new app crate (from `fn8-native`); `fn8-ui` becomes a backend library (keep `backend.rs`, `real.rs`, `config_store.rs`, `drag.rs`, `clipboard.rs`, `single_instance.rs`; remove the Tauri commands and config); remove `ui/` (5,325 lines of Svelte and TypeScript) and the `tauri` and `tauri-build` workspace dependencies |
| Checks to rebuild | 2 browser checks (`ui/scripts/design-check.ts`, `ui/scripts/timeline-check.ts`) and 5 Bun test files become Rust offscreen tests. The gray and square-corner pixel checks exist already (`crates/fn8-native/tests/offscreen.rs`). `design/v2/check.py` stays for the mockups |
| Delegates | 4 in parallel: library and shell, editor, settings and first run, missing widgets |

## 8. Files

| File | Content |
|---|---|
| `crates/fn8-native/src/theme.rs` | The design v2 themes and fonts |
| `crates/fn8-native/src/data.rs` | The library read through a copy of `library.db`; text formats |
| `crates/fn8-native/src/media.rs` | FFmpeg CPU decode: thumbnails, video frames, audio peaks, PNG |
| `crates/fn8-native/src/player.rs` | The player: clock, seek, dropped frames, waveform, WASAPI output behind `FN8_ALLOW_AUDIO_RENDER=1` |
| `crates/fn8-native/src/status.rs` | The recorder state over the pipe (`GetStatus` only) |
| `crates/fn8-native/src/ui.rs` | The CPUI app: library and player |
| `crates/fn8-native/src/render.rs` | Offscreen frames, PNG files, the gray and corner checks |
| `crates/fn8-native/src/win.rs` | Square window corners and title bar through DWM |
| `crates/fn8-native/tests/offscreen.rs` | Offscreen tests: library (dark, light), tooltip, player, and the checks themselves |
| `crates/fn8-native/scripts/measure.ps1` | The measurement script |
