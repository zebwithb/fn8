# WP-U5: the fn8 window gives Windows the icon pictures of the icon file

Lane: Opus 5.5, thinking low (omp). Depends on: WP-UP1 (merged). It does not depend on WP-D9 (a new icon): this package works with each icon file.

## Goal

The owner chooses the app icon on a sheet with the true pixels: 16 px for the title bar and 24 px for the taskbar. The owner's words: "also the icon should be a clean looking F8". The window of fn8 does not show these pictures.

Measured on the open window of fn8 0.1.178 (2026-12-06, display scale 100%, with `WM_GETICON` and `GetClassLongPtrW`):

| Icon of the window | Value |
|---|---|
| `ICON_SMALL` | 1 picture of 32 x 32 px |
| `ICON_BIG` | none |
| Class icons (`GCLP_HICON`, `GCLP_HICONSM`) | none |
| Sizes that Windows asks for | small 16 px, large 32 px |

The cause: Tauri 2.13 loads the icon resource of the program at the large size (`tauri::image::default_window_icon_from_app_icon_resource`) and turns it into RGBA. tao then gives it to the window as its small icon only (`set_window_icon` sends `WM_SETICON` with `ICON_SMALL`). So Windows shrinks the 32 px picture to 16 px for the title bar, and the window has no large icon. The pictures of 16, 20 and 24 px that are drawn by hand (`design/v2/icons/app/pixels/`) are in `crates/fn8-ui/icons/icon.ico`, but the window never uses them.

## Result for the user

1. The title bar shows the 16 px picture of the icon file, pixel for pixel (20 px at 125% scale, 24 px at 150%).
2. The window has a large icon from the icon file (32 px at 100% scale), for the taskbar and for Alt+Tab.
3. Nothing else changes: the same window, no new setting, no slower start.

## Decisions of the integrator (binding)

1. A new module `crates/fn8-ui/src/window_icon.rs`. One function sets the 2 icons of a window from the icon resource of a module, for a DPI value:
   - The sizes: `GetSystemMetricsForDpi` with `SM_CXSMICON`, `SM_CYSMICON`, `SM_CXICON` and `SM_CYICON`.
   - The pictures: `LoadImageW` with `IMAGE_ICON` and these sizes, from the resource `tauri::utils::platform::WINDOWS_APP_ICON_RESOURCE_ID` (the ID that tauri-build gives the app icon). Windows then takes the picture of that size from the resource. Do not go through RGBA: that is the cause of today.
   - `WM_SETICON` with `ICON_SMALL` and with `ICON_BIG`.
2. The module owns the icons that it loaded. When it sets new icons, it destroys its old icons (`DestroyIcon`) after the window has the new icons. It never destroys an icon that it did not load (the icon of tao).
3. `lib.rs`: call it one time for the window `main` in `setup`, with the DPI of the window (`GetDpiForWindow`), and again when the scale of the window changes (`WindowEvent::ScaleFactorChanged`). A failure writes 1 warning to the log and keeps the icon of today. It never stops the start of the app.
4. No new third-party crate. You may add `windows` features.

## Your files

- `crates/fn8-ui/src/window_icon.rs` (new)
- `crates/fn8-ui/src/lib.rs`: the module line, the call in `setup`, the window event
- `crates/fn8-ui/tests/window_icon.rs` (new)
- `crates/fn8-ui/Cargo.toml` (`windows` features only) and `Cargo.lock`

Read-only: everything else. Do not change `crates/fn8-ui/icons/**`: WP-D9 draws a new icon at the same time, and your test must pass with each icon file.

## Start

1. Read `crates/fn8-ui/src/lib.rs` (`run` and `setup`), `crates/fn8-ui/build.rs`, `crates/fn8-ui/tauri.conf.json`, and the part "Files" of `design/v2/icons/app/README.md` (the sizes in the icon file).
2. The build of `fn8-ui` needs `ui/dist`, which is not in git. In `ui/`, run `../scripts/low.cmd bun install` and then `../scripts/low.cmd bun run build`.

## Acceptance (each check fails when its limit is exceeded)

1. A live test in `crates/fn8-ui/tests/window_icon.rs` (prefix `live_`, `#[ignore]`, because it makes a window). The window is never shown: no `WS_VISIBLE`, no `ShowWindow`.
   - It loads the built program (`env!("CARGO_BIN_EXE_fn8-ui")`) as a resource module (`LoadLibraryExW` with `LOAD_LIBRARY_AS_IMAGE_RESOURCE` and `LOAD_LIBRARY_AS_DATAFILE`). It never starts the program.
   - For the DPI values 96, 120 and 144: after the call, `WM_GETICON` with `ICON_SMALL` gives an icon of 16, 20 and 24 px, and `WM_GETICON` with `ICON_BIG` gives an icon of 32, 40 and 48 px.
   - The pixels of each of these 6 icons are equal to the picture of that size in `crates/fn8-ui/icons/icon.ico`. The test reads the file.
   - A bad input proves that the test can fail: with the way of today (a 32 px picture as `ICON_SMALL`), the same comparison fails.
   - No leak: after 200 calls in a row, the counts of `GetGuiResources` (`GR_USEROBJECTS` and `GR_GDIOBJECTS`) of the process are at most 4 higher than after the first call.
2. Through `scripts/low.cmd`: `cargo fmt --all --check`; `cargo clippy -p fn8-ui --all-targets -- -D warnings`; `cargo test -p fn8-ui`; `cargo test -p fn8-ui --test window_icon -- --ignored --nocapture`.
3. Each `unsafe` block has a `// SAFETY:` comment (COMMON.md section 4.3).
4. In your report: the size of each of the 6 icons, the result of the pixel comparison, the 2 counts of the leak check, and what only the owner can check.

## Rules

1. COMMON.md applies. Note section 2.9 (`scripts/low.cmd` for each build and test run) and section 3.7 (the repository is public).
2. The owner uses fn8 while you work: `fn8.exe` and `fn8-ui.exe` run from the install folder. Never start, stop or change them. Never start the `fn8-ui.exe` that you built: it opens a window. Run no `gpu_` test.
3. Give counts in your report (files, tests, icons), not time estimates.

## Not in this package

The picture that the taskbar draws: no check can read it without a visible window, so the owner checks it by eye, and the integrator measures the icons of the real window after the update. The tray icon. A new icon (WP-D9). A release: the integrator merges, checks and releases.

## Correction after the merge (2026-12-06)

Result 2 is wrong for the taskbar. Measured on the taskbar of a PC with Windows 11 at 100% scale: the button of fn8 shows the 32 px picture of the icon file, resized to 24 px. It does not show the 24 px picture, and it does not ask the window.

1. The method: a capture of the taskbar button, compared with each picture of the icon file. The 24 px picture fits 33% of its pixels. A 32 px picture that is resized to 24 px fits best (mean error 10 of 255 levels).
2. The cause, from https://github.com/tringi/papers/blob/main/windows-state-of-icons.md: for a program with a shortcut in the Start menu, the Windows 11 taskbar takes the icon of the shortcut at the large size (`SM_CXICON`) and resizes it to 3/4. fn8 has such a shortcut.
3. Result 1 holds. Before this package the title bar showed the 32 px picture at 16 px, and "F8" was not readable.
4. The large icon stays at the size `SM_CXICON`, as Windows documents it.
