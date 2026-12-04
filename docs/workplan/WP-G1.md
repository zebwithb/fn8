# WP-G1: game detection and game-window capture

Lane: Opus 5.5, thinking medium (omp). Wave 2. Depends on: WP-C1, WP-I1, WP-S2, WP-A2, WP-A3 (merged).

## Goal

The owner asked: "can we get game detection if overwatch is on only capture overwatch video". Two parts:

1. **Game detection:** `fn8.exe` starts without `--game`, waits in the tray (Off), and starts the buffer by itself when a game window gets focus. It records that game's sound (with Discord voice and mic as configured) and names the clips after the game.
2. **Game-window capture:** the video shows only the game window, not the whole monitor: no other windows, no notifications, no desktop, also after an Alt+Tab. This is the new default (`fn8_types::config::CaptureMode::Window`, changed on master by the integrator).

The FPS cost stays the main goal: detection must cost nothing measurable (event-driven, no polling of the process list).

## Your files

- `crates/fn8/**` (except the files below)
- `crates/fn8-input/src/game_detect.rs` only if a change is needed (for example the window handle in `GameEvent::Foreground` is already there; the review notes ask to limit exit tracking to armed processes)
- `docs/clip-test.md`

Read-only: `crates/fn8-types`, `crates/fn8-capture`, `crates/fn8-encode`, `crates/fn8-audio`, `crates/fn8-media`. If one of them needs a change, write a contract change request.

## Read first

1. `docs/PLAN.md` sections 3.1, 5.2 (the new capture-mode and game-detection paragraphs) and 5.10.
2. `docs/workplan/wave1-review.md`: the WP-I1 entry (`GameWatcher` tracks every foreground process every 250 ms; use an unbounded channel or drain it) and the WP-S2 entry.
3. `crates/fn8-input/src/game_detect.rs` (`GameWatcher`, `should_arm`, `is_fullscreen`, `NON_GAME_EXES`).
4. `crates/fn8-capture/src/capture.rs` (`CaptureTarget::Window(hwnd)`), `crates/fn8-encode/src/pipeline.rs`.
5. `crates/fn8/src/{app,recorder,tray,settings,cli}.rs`.

## Deliver

1. A game controller (pure logic, testable) that turns `GameEvent`s and the config (`games.auto_arm`, `allow`, `deny`) into commands: arm game X (pid, hwnd, exe), disarm, switch to game Y. Rules:
   - Arm when `should_arm` is true for the foreground window.
   - Stay armed while the game runs, also when it loses focus. Disarm when it exits.
   - A second game that gets focus while one is armed: switch to it.
   - Tray "Buffer on" off: no arming until it is turned on again.
2. Arming starts the recorder: video on `CaptureTarget::Window(hwnd)` when `capture.mode = window`, else on the monitor of that window; audio plan with `primary = Process(pid)`. Clips go to `<clip folder>\<Game>\` with the game's display name (exe name without `.exe`).
3. Window-capture fallback: when a window capture delivers no frames for 3 s while the game has focus (exclusive fullscreen), restart the video on the game's monitor. Print why and show it in the tray tooltip.
4. `--game <exe>` stays: it adds the exe to the allow list for this run (arms even when not fullscreen). New flag `--capture window|monitor` overrides `capture.mode`. Without `--game`, fn8 waits for any game.
5. Tray tooltip and status line name the armed game and the capture mode, for example `fn8: buffering Overwatch (window) | 30 s, 20 MB | ...`.
6. Limit `GameWatcher` exit tracking to the armed process if you touch `fn8-input` (review note).

## Rules

- COMMON.md applies. Every fn8 run of yours uses `--no-tray --mic off --no-sound --no-clipboard` with `--out-dir` and `--library-db` in `scratch/`. Never simulate keys or change the focus.
- Live capture only with `FN8_ALLOW_LIVE_CAPTURE=1` set for that command, 15 s or less, files deleted after the check. The owner may play while you work: a live window-capture test may capture the window that has focus at that moment; never save or show its frames beyond the playback check.
- The owner may run `fn8.exe` from the main checkout. Never touch the main checkout's `scratch` folder.

## Acceptance (fail when a limit is exceeded)

1. Controller tests with fake events: arm on a fullscreen game, no arm for `explorer.exe` or a browser, stay armed on focus loss, disarm on exit, switch games, deny list wins, `auto_arm = false` arms only the allow list, tray off blocks arming.
2. Live window capture: with `FN8_ALLOW_LIVE_CAPTURE=1`, capture the current foreground window for 10 s with `--save-after 12 --run-for 14` through the new window path (add a test-only flag such as `--capture-foreground` if needed). The clip passes `scripts/check_clip_playback.py` and its size equals the window client size scaled by the budget rules. Delete it.
3. Fallback test: a window handle that delivers no frames (for example a hidden or minimized test window that the test makes with `WS_EX_TOOLWINDOW` off-screen) triggers the switch to monitor capture within 4 s. No visible window.
4. Idle cost: with no game, fn8 waits for 30 s; report its CPU time over that period (target: under 0.1 s).
5. `cargo clippy -p fn8 -p fn8-input --all-targets -- -D warnings` and `cargo test -p fn8 -p fn8-input` pass.
6. Report what the owner must check: Overwatch arms by itself, the clip shows only the game after an Alt+Tab, the tooltip names the game.
