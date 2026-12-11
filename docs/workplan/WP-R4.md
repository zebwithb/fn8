# WP-R4: the monitor capture of a game takes the monitor of the game, not the whole desktop

Lane: Opus 5.5, thinking low (omp). Depends on: `crates/fn8/src/recorder.rs` (the fallback to the monitor of the game), `crates/fn8-capture/src/capture.rs`.

## Goal

A tester sent a log export (fn8 0.1.448, a laptop with 2 monitors: 1920x1200 primary and 1920x1080). The window capture of Overwatch failed, and fn8 recorded the monitor of the game. Once, the source was both monitors side by side:

```
WARN the window capture did not start: cannot read the size of Window(1836220): Windows call failed: Could not capture the given window. (0x80070057): Could not capture the given window. (0x80070057); fn8 captures the monitor of the window
INFO Buffer on: Overwatch (monitor: window capture failed), source 3840x1200, output 2304x720 at 30 fps, ...
```

90 s later, the same fallback took the right monitor: `source 1920x1200`. The owner asked for a fix of the 3840x1200 recording (2026-12-11).

## Change

1. Find the cause: which code path can give a capture of 3840x1200 (a capture of all monitors, a wrong monitor handle, the size of the virtual desktop, a window that spans 2 monitors at the start of a game, `MonitorFromWindow` with an invalid window).
2. Fix it: a monitor capture of a game is always 1 monitor. If the window of the game cannot give its monitor, take the monitor with the largest part of the window, else the primary monitor. Log which monitor and its size in the `Buffer on:` line, or in the line before it.
3. A unit test of the choice of the monitor with invented monitor rectangles (2 monitors side by side, a window on each, a window across both, a window with no rectangle). No live capture.

The failure of the window capture itself (`0x80070057`) is not your work: write in your report what the code shows about it, in a few lines.

## Your files

- `crates/fn8/src/recorder.rs`
- `crates/fn8-capture/**`

Read-only: everything else. No CHANGELOG entry.

## Checks

`cargo fmt --all --check`, `cargo clippy -p fn8 -p fn8-capture --all-targets -- -D warnings`, `cargo test -p fn8-capture` and the unit tests of `fn8` that touch the recorder, each through `scripts/low.cmd`. Run no GPU test and no test marked `ignored`.

## Deliver

Commits on your branch, and a final message with the cause, the fix, the test names, the check results, and each point in which you did not follow this brief.

## Rules

1. COMMON.md applies. Note section 3.7. Never open a microphone. Play no sound. Do not capture the real screen. Start nothing that the owner can see or hear. Start no game.
2. Run each build and each test through `scripts/low.cmd`: the owner may play.
3. Give counts in your report, not time estimates.
