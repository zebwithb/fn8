# WP-GP0: the base of the GPUI app (theme, kit, shell, state, pictures with no window)

Lane: Opus 5.5, thinking high (omp). Depends on: nothing. The screen packages depend on you: your kit and your document `docs/workplan/GPUI-KIT.md` are their contract.

## Goal

`docs/workplan/GPUI.md` has the owner's direction and the rules. You build the base of `crates/fn8-app` so that 8 or more agents can then build the screens in parallel, each in its own files, with one look and one way to do each thing.

The bar from the owner's last native test (2026-12-05, another library): "i couldn't click the settings button, and i dont seem to experience the same speed". So: each control of your kit works, and the window is fast at 2560 x 1440.

## Deliver

1. **The build.** `cargo build -p fn8-app` makes `fn8-app.exe` with `gpui` and `gpui_platform` `=0.3.0`. If the pins do not build on this toolchain or with this workspace, stop and report: do not change a pin.
2. **`theme`.** Each token of `design/v2/tokens.css`, dark and light, and the type scale. A test reads `tokens.css` and fails when a color or a size of the Rust theme differs. The theme follows `ui.theme` of the config. The font: Cascadia Mono, then Consolas.
3. **`kit`.** The shared controls, each with the states of `design/v2/components.css` (rest, hover, press, focus, disabled, selected): button (text, icon with text, primary), icon button, icon (the paths of `ui/src/lib/icons.ts`), help glyph with tooltip, switch, segmented control, select, menu (the `...` menu), slider, text input (caret, selection, copy and paste), scroll area with the square 10 px bar that is always visible, list tabs, snackbar, info bar, size badge, mark, keys list, and a virtual grid with a thumbnail image and a bounded image cache (the library has 500 or more cards). Read the Svelte components in `ui/src/lib/components` for the behavior of each. The doc comment of `kit/mod.rs` lists the API.
4. **`shell`.** The window: square corners (`DWMWCP_DONOTROUND`), the fn8 icon, the title bar in the theme color (`crates/fn8-ui/src/window.rs` and `window_icon.rs` have the Windows calls of the Tauri app). The top bar with the 3 cells `Off`, `Auto`, `On` and the recorder status, the status bar, and the change between screens. A screen package adds its screen in its own file and 1 line of a list: design it so.
5. **`model`.** The state of the app from `fn8_ui::Backend` (use `MockBackend` in tests and pictures, `RealBackend` in the program) and its events. A backend call runs on the background executor, never on the thread of the window. An error shows as a snackbar. One documented way for a screen to read state, call the backend and get events.
6. **One real screen as the pattern:** Settings with its section list, and 1 section complete against the backend (pick the smallest section that has a switch, a select, a slider or segmented control, and a help glyph; `write_config` stores each change). And a gallery view of the kit (each control in each state), not in the release program path: it exists for the pictures.
7. **`shot`: pictures with no visible window.** A command or test that draws any view into a PNG file under `scratch/gpui/` at 1280 x 800 and 2560 x 1440, dark and light, with no window on the screen. Find the way in GPUI 0.3.0 (hidden window, off-screen target, or the headless context). This needs the GPU: rule 8 of `GPUI.md` section 4. And the checks of the look on a picture and on the element tree: fail on a pixel with a hue, on a corner that is not square, on a visible text of more than 6 words that is not data, on a control with no name. Each check has a self-test with 1 bad input.
8. **Numbers** (after the owner's yes for the GPU; else report them as not measured), with the method of `docs/research/cpui-spike.md` section 2: processes, private memory, working set, CPU time for each second and GPU engine use, for the Settings screen idle, at 2560 x 1440; frames drawn while idle (the target is 0); the time from process start to the first frame; the size of the release exe. Write them to `docs/research/gpui-base.md` next to the numbers of the Tauri app (8 processes, 339 MB private, 475 MB working set).
9. **`docs/workplan/GPUI-KIT.md`:** the contract for the screen packages. How to add a screen. The kit API with 1 short example for each control. How to read state and call the backend. How to make pictures and run the checks. What a screen must never do. Then your proposal for the screen packages of phase 1: the list, the files of each, and what each needs from the kit that is missing.

## Acceptance (each is a test that fails when the limit is exceeded)

1. Theme: the test against `tokens.css` passes for dark and light.
2. Kit: for each control, a test on the test platform of GPUI (no GPU) for the click, the keys and the disabled state. The tooltip of the help glyph shows on keyboard focus.
3. Model: a test with `MockBackend` shows that a config change of the Settings section reaches `write_config`, and that a `Status` event changes the top bar.
4. Look (needs the GPU yes): the checks of item 7 pass on the gallery and on Settings, dark and light, at both sizes.
5. Idle (needs the GPU yes): an idle window draws 0 frames in 10 s.

## Your files

- `crates/fn8-app/**`
- `docs/workplan/GPUI-KIT.md`, `docs/research/gpui-base.md` (new files)

Read-only: everything else. `crates/fn8-player` belongs to WP-GP1 and `crates/fn8-view` to WP-GP3 and WP-GP4: do not depend on code that they have not written yet. The root `Cargo.toml` is the integrator's: a dependency that the table does not have is a contract change request.

## Not your work

The Library, the Editor, the other Settings sections, First run, the player, the installer, the removal of Tauri.

## Checks

Through `scripts/low.cmd`: `cargo fmt -p fn8-app --check`, `cargo clippy -p fn8-app --all-targets -- -D warnings`, `cargo test -p fn8-app`. Tests that need the GPU are `#[ignore]` with the prefix `gpu_`.

## Final message

The format of `COMMON.md` section 5, and: the pictures (gallery and Settings, dark and light) as Markdown images with absolute paths; the table of numbers; each thing that GPUI 0.3.0 cannot do as the design says; the list of what the owner must test by hand in the window (you never open it).
