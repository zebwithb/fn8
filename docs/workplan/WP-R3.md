# WP-R3: the buffer that always runs: Auto arming, state log, health watchdog, tray = the app

Lane: Opus 5.5, thinking high (omp). Depends on: WP-G3 and WP-U8 (buffer follows the games, on master), WP-LG1 (logs, `Status.last_press`, on master). Runs at the same time as WP-PC1 (PC check engine) and WP-D16 (design).

## Goal

The owner said (2026-12-07): "Another fix that we need to include is game detection and turning on the buffer ... Turning the buffer on and off also sometimes works, sometimes doesn't".

In a form the owner chose what fails: "Auto: game starts but buffer stays off", and wrote:

> "It's just that the clipping is failing, I think we need to make sure that it is running. So maybe having some checks on that or validation or some login on that would be nice. And also the tray icon and the UI, are they decoupled? Are they linked together? Because I remember that clicking on settings leads to a file and not the UI. So maybe we have some decoupling there happening. Best would be to just have the tray icon open up the UI and that they're perfectly synced together basically that you can turn on or off turn it on or off from the tray icon to that you can restart it or if you can exit also right now the menu on the tray icon is like incredibly wide. I don't know why the title can only just be function eight and we should be good on that. It could also be because we have some background processes that are starting and not starting, not listening to the right thing, or might happen during an update where we're not fully restarting all the components."

("login" means logging. "function eight" means fn8.)

## Evidence the integrator found (owner's PC, fn8 0.1.238, `%LOCALAPPDATA%\fn8\logs\fn8*.log`)

1. No log line for a `SetBuffer` request, a tray toggle, or an Auto decision that does NOT arm. A click that does nothing leaves no trace.
2. `crates/fn8/src/app.rs` `set_buffer(on = true)` returns at once when `tray_model.is_buffer_checked()` is true. If the tray state and the real pipeline differ, `On` does nothing, silently.
3. `msrdc.exe` (Remote Desktop client, a window of 450 x 220) was taken as a game and armed the buffer, then the window capture failed (`0x80070057`).
4. Valorant (`VALORANT-Win64-Shipping.exe`, window client 2576 x 1431 on a 2560 x 1440 monitor): in 3 of 3 sessions the window gave no new frame in 3 s, and fn8 fell back to the monitor ("Older clips are lost").
5. At 22:32:34 a Desktop buffer started and stopped 0.8 s later, with no reason in the log.
6. The tray menu `Settings` opens `config.toml` in an editor (`TrayCommand::OpenSettings`), and `Library` opens the clip folder. The tray belongs to `fn8.exe`, the window to `fn8-ui.exe`.

## What to build

1. **Find and fix why Auto does not arm** when a game starts. Reproduce it in a test of the controller (`GameController`, the event loop of `app.rs`) with fake game events: a game that starts while the buffer was manually Off, a game that starts during a Desktop buffer, a second game, a game after an update restart, a game that starts before the first game scan ends, `capture.auto_buffer` on and off. Each case that fails today becomes a test that passes after your fix. Say the root cause in your report.
2. **Log every state change with its reason**, one line each: each `SetBuffer` and tray toggle (from where, the state before and after), each Auto decision (armed, or NOT armed and why: Never list, unknown program not fullscreen, manual Off, desktop off, ...), each stop (game ended, window closed, user, error). No line at 60 Hz.
3. **Fix the silent early return** of `set_buffer`: the decision uses the real pipeline state, and a request that changes nothing logs why.
4. **Health watchdog ("make sure it is running"):** while the state says Buffering, check that the ring gets video packets. If no packet arrives for 5 s: log it, restart the pipeline once, and if that fails, go to the Error state with a reason that the UI and the tray show. Add the health to `fn8_types::ipc::Status` (serde default) and to the `Status` literals in `crates/fn8-ui/src/backend.rs` and `real.rs`, and the fixtures `status.json` and `events.json` (`FN8_UPDATE_FIXTURES=1 cargo test -p fn8-ui --test contract`).
5. **False arm:** `msrdc.exe` and other remote desktop and system windows must not arm (`NON_GAME_EXES` in `crates/fn8-input/src/game_detect.rs` or the index of `crates/fn8-games`; add to the required list in its test). Also refuse a window smaller than 640 x 360 for an unknown program.
6. **Valorant window capture:** find why the window gives no frames (borderless window larger than the monitor? DWM? a capture flag?). If a fix exists without injection and without a new GPU path, do it. Else make the fallback start at once for this case and log the reason once, not as a surprise. Measure with a live capture only under COMMON 2.3, and never while the owner plays (check `Get-Process VALORANT-Win64-Shipping`).
7. **Tray = the app** (owner's words above). The tray menu of `fn8.exe`:
   - Title line: `fn8` only (today the menu is very wide: find which line makes it wide and shorten it; long status text goes to the tooltip).
   - `Open fn8`: starts `fn8-ui.exe` from the same folder, or brings its window to the front if it runs (its single instance code). Left click and double click on the icon do the same.
   - `Buffer`: `Off`, `Auto`, `On` as 3 radio items, always the same state as the top bar of the window (both read `Status`; the window already gets `status` events).
   - `Settings`: opens the window on Settings (a start argument or a request to the running window), NOT `config.toml`.
   - `Restart`: restarts the recorder (and keeps the window).
   - `Exit`: ends the recorder and the window.
   - Keep the line of spec section 20.9 (Highlights) if it is on master when you start; it belongs to another package.
   Update `design/v2/spec.md` section 4 (the menu) to this list.
8. **Restart after an update:** the window compares the version of the running recorder (in `Status` or a request) with its own version. If they differ, it restarts the recorder once and logs it. Check that `fn8-update` stops and starts both programs, and say what you found.

## Your files

- `crates/fn8/src/**`, `crates/fn8/tests/**`, `crates/fn8-shell/**` (tray menu), `crates/fn8-input/src/game_detect.rs`, `crates/fn8-games/**` (index entries only), `crates/fn8-capture/**` (only for item 6), `crates/fn8-types/src/ipc.rs`, `crates/fn8-ui/src/**` and `crates/fn8-ui/tests/**` (Status literals, fixtures, open-on-Settings, version check), `crates/fn8-update/**` (only if item 8 finds a gap), `ui/src/lib/types.ts` and `ui/src/lib/fixtures/**` (new Status fields only, so `bun test` stays green), `design/v2/spec.md` section 4.

WP-PC1 works at the same time in `crates/fn8-ui/src/` (a new PC check module and its commands). Touch only the lines of `crates/fn8-ui/src/lib.rs` that you need.

## Acceptance (each item is a test that fails when the limit is exceeded)

1. Each Auto case of item 1 is a controller test with fake game events and fake time.
2. A test checks that each `SetBuffer` and each Auto decision logs exactly one line with its reason (capture the `say!`/tracing output).
3. Watchdog: a fake pipeline that stops giving packets is restarted once after 5 s, and goes to Error with a reason after a second stall. A pipeline that gives packets is never restarted.
4. `msrdc.exe` and a 450 x 220 unknown window do not arm.
5. Tray: a test of the menu model lists exactly the items of item 7 in that order, the title is `fn8`, and each command maps to its action (no `open_settings` of the file).
6. `cargo fmt`, `cargo clippy -p fn8 -p fn8-shell -p fn8-input -p fn8-games -p fn8-types -p fn8-ui --all-targets -- -D warnings`, `cargo test` on those crates, `cd ui && bun run check && bun test`.

## Rules

1. COMMON.md applies. No window, no tray icon, no sound, no microphone in a test. Never start or stop the owner's fn8. No `gpu_` test unless the owner plays nothing, and then each under 60 s (COMMON 2.7). Never the D3D11 export path (COMMON 2.10).
2. Run each build and test through `scripts/low.cmd`. After a fresh checkout run `scripts/dev-setup.ps1` once.
3. The repository is public: no personal data (COMMON 3.7). Never commit a real log.
4. Give counts in your report, not time estimates. List the new `Status` fields and the tray commands in your report: the UI package is briefed from them.
