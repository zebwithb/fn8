# The move of the fn8 app from HTML to GPUI

Read `docs/workplan/COMMON.md` first. Then read this file, then your own brief (`docs/workplan/WP-GP<n>.md`). The rules of this file bind every package of the move.

## 1. The owner's direction

The owner said (2026-12-19): "need to swarm a refactor to get rid of html to zed's rust ui framework which is fully in rust".

So the fn8 window moves from Tauri 2 with a web page (Svelte, TypeScript, CSS in `ui/`, shown by WebView2) to GPUI, the UI framework of the Zed editor (https://github.com/zed-industries/gpui, Apache-2.0). At the end, fn8 has no web view, no HTML, no CSS and no JavaScript, and `ui/`, `tauri` and `tauri-build` are gone.

The owner's words that stay valid for the look: "a sleek black and white, modern terminal like vibes (clean sharp edges -> no rounded edges)". And: "Make it more minimalist ... it's way too verboses, and also explanation can be solved with little symbols or helps symbols or whatever :) -> need to make it much more concise".

The history that you must know:

1. On 2026-12-05 a spike tried another native library, CPUI (`docs/research/cpui-spike.md`). CPUI draws on the CPU. The owner opened that window and said: "the cpui native seemed worse, i couldn't click the settings button, and i dont seem to experience the same speed". The spike had no Settings screen, and CPU drawing was slow at 2560 x 1440.
2. GPUI draws on the GPU (Direct3D 11 on Windows). It is a different library. But the owner's 2 complaints are the bar for this move: each control must work with the mouse and the keyboard, and the window must feel fast at 2560 x 1440.
3. The main goal of fn8 is a low FPS cost. The Tauri app uses 8 processes and 339 MB of private memory when it is open and idle (`docs/research/cpui-spike.md` section 3). The GPUI app must use less, and an idle or hidden window must draw nothing.

## 2. The end state

| Crate | Content | State after the cutover (WP-GP25) |
|---|---|---|
| `fn8-ui` | The backend of the app: `Backend`, `RealBackend`, the export queue, the config store, the games, the PC check, the logs | A library with no window and no feature: no Tauri. WP-GP2, WP-GP25 |
| `fn8-view` | The logic of the screens with no window (the Rust form of the old `ui/src/lib/*.ts`) | WP-GP3, WP-GP4 |
| `fn8-player` | The clip player: FFmpeg frames in a GPUI element, the clock, the sound | WP-GP1 |
| `fn8-app` | The GPUI window: theme, kit, shell, screens | Builds `fn8-ui.exe`, the installed app. WP-GP0, the screen packages, WP-GP25 |
| `ui/` | The Svelte page | Gone (WP-GP25) |

The cutover is done (WP-GP25): `fn8-app` builds `fn8-ui.exe` with the icon, the version info and the manifest of the app; the tray of the recorder, the updater and the shortcuts start it by that name. `fn8-ui.exe --smoke` checks a built app on the real data of a PC in a hidden window. The Svelte code that the screens name as their source (for example `Editor.svelte` line 1357) is in the git history of `ui/`.

## 3. The phases

1. Phase 0, the base (5 packages, in parallel): WP-GP0 (theme, kit, shell, state, pictures with no window), WP-GP1 (player), WP-GP2 (backend with no web view), WP-GP3 and WP-GP4 (view logic).
2. The gate: the owner sees pictures and numbers of the base and opens the window 1 time. The screens start only after the owner's yes.
3. Phase 1, the screens (in parallel, the list comes from the result of phase 0): Library, Editor (several packages), Settings (several packages), First run, the export queue, the checks of the look on each screen and state.
   After WP-GP6 (the editor layout) is merged: WP-GP15, the fullscreen player (`F11`) and the wide player (`W`). These 2 are new features that the owner asked for on 2026-12-20; each other package of the move only ports.
4. Phase 2, the cutover (WP-GP25, done): the installer, the updater and the tray start the GPUI app as `fn8-ui.exe`; `ui/`, Tauri and the Bun checks went; the docs and the licenses changed.

## 4. Rules for every package of the move

1. **Parity.** The behavior and each text of the screen are those of the Svelte app. The look is `design/v2` (`tokens.css`, `components.css`, `spec.md`, the mockups in `design/v2/screens`). You port; you do not design again. Where GPUI cannot do what the design says, write it in your report with a picture or a number, and do the nearest thing.
2. **Gray, square, mono.** Each UI color has R = G = B. Each radius is 0. The type is monospace. A check must fail on a radius above 0 and on a color with a hue (the video picture and the color wheel are the only exceptions).
3. **One kit.** The controls come from `fn8-app/src/kit`. No component library (for example `gpui-component`): the fn8 look is its own, and each added library is a pre-1.0 pin more. A screen that needs a new control asks for it in its report, or adds it to the kit when its brief gives it the file.
4. **One copy of each rule.** Logic with no window goes to `fn8-view`, and it uses what `fn8-types`, `fn8-export` and `fn8-ui` already have. No second copy of a type or a rule.
5. **The versions.** `gpui` and `gpui_platform` have the exact pin `=0.3.0` in the root `Cargo.toml`. GPUI is pre-1.0. Do not change the pin, and add no git dependency.
6. **Mouse and keyboard.** Each control works with a click, with Tab and with its keys, shows the focus, and has a name for a screen reader (AccessKit). A help glyph shows its tooltip on hover and on keyboard focus.
7. **Nothing on the owner's screen.** You never open a visible window. The owner opens the window. Pictures come from a hidden or off-screen draw (rule 8).
8. **The GPU.** GPUI creates a Direct3D 11 device. That is a new GPU code path on this PC (`COMMON.md` section 2.10), and it needs the owner's yes before its first run. Until the integrator sends you the owner's answer in your thread, you run nothing that creates a Direct3D device or a window: you build, and you test on the test platform of GPUI (`TestAppContext`, the feature `test-support`), which uses no GPU. After a yes: 1 short first run, then read the System log for `nvlddmkm` events (the command is in your task text) before any other run. A driver reset counts as a visible change: stop all GPU runs at once and report.
9. **No Direct3D video code.** The player decodes on the CPU. No D3D11VA, no video processor, no shared textures with a decoder.
10. **The Tauri app keeps working.** Until the cutover, `cargo build -p fn8-ui` and the checks of `ui/` pass as before. No package of phase 0 changes `ui/`.
11. **Reports.** Give counts, not time estimates. Pictures go into your final message as Markdown images with absolute paths. Files that the owner reads use Simplified Technical English.

## 5. Facts about GPUI 0.3.0 (checked 2026-12-19)

1. `gpui` 0.3.0 and `gpui_platform` 0.3.0 came out on 2026-12-09, when GPUI got its own repository. The docs: https://gpui.rs/docs/ and https://docs.rs/gpui/0.3.0. The examples: `crates/gpui/examples` of the repository (text input, virtual lists, menus, AccessKit).
2. Windows: Win32 windows, Direct3D 11, DirectWrite text, with `gpui_platform` and no extra feature. A release build compiles the shaders with `fxc.exe` of the Windows SDK (`GPUI_FXC_PATH` if GPUI does not find it). A debug build does not.
3. GPUI has no video element. On Windows, a frame goes to the window as an image (`Window::paint_image` with a `RenderImage`), and the old image must leave the atlas (`App::drop_image`), or the memory of the GPU grows with each frame.
4. GPUI has no stable API. Read the source of the pinned version in the Cargo registry, not your memory of older versions.
