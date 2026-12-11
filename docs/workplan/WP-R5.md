# WP-R5: the window capture finds the new window of a game (error `0x80070057` at the start of a game)

Lane: Opus 5.5, thinking medium (omp). Depends on: WP-R4 on master (merge `ddb9fa1`: the monitor capture takes 1 monitor), `crates/fn8/src/app.rs` (the target of the buffer, `CaptureTarget::Window(game.hwnd)`), `crates/fn8/src/recorder.rs` (the fallback `WindowFallback::StartFailed`), and the crate that finds the window of a game (`crates/fn8-games` or the game watch in `fn8`).

## Goal

A tester sent a log export (fn8 0.1.448, a laptop, Overwatch in exclusive fullscreen). The window capture of the game failed twice at the start of a game:

```
WARN the window capture did not start: cannot read the size of Window(1836220): Windows call failed: Could not capture the given window. (0x80070057): Could not capture the given window. (0x80070057); fn8 captures the monitor of the window
```

fn8 then recorded the monitor (a whole-desktop bug that WP-R4 fixed). The cause that WP-R4 found in the code (`[INFERENCE]`, no live test): the window handle was stale. A game can make a new window when it goes to exclusive fullscreen at its start, and fn8 keeps the old handle. The owner chose (2026-12-11): "Fix it: 1 delegate".

The owner's words for the buffer: "Turning the buffer on and off also sometimes works, sometimes doesn't", and the owner chose game-window capture (the monitor is the fallback).

## Change

1. Find the cause in the code: where fn8 takes `game.hwnd`, when it reads it again, and what happens when the process of the game makes a new main window. Say what the code shows, and mark the rest `[INFERENCE]`.
2. Fix it: before the window capture starts, and when it fails with an invalid handle, fn8 finds the current main window of the game process again (a visible top-level window of the process, the largest one, not a tool window). If it finds a new handle, it starts the window capture on it. If the window capture still fails, the monitor fallback of WP-R4 stays. While a monitor capture runs, a later valid window of the game may move the buffer back to the window capture only if the code already has such a path (do not build a new one: say so in your report).
3. Log the result once: the old handle, the new handle, and whether the window capture started.
4. Unit tests with invented window lists (a process with 1 window, with a new window after the start, with a tool window and a main window, with no window). No live capture, no game.

## Your files

- `crates/fn8/src/app.rs` (only the code of the capture target and the game window)
- `crates/fn8/src/recorder.rs`
- `crates/fn8-games/**`
- `crates/fn8-capture/**`

Read-only: everything else, `crates/fn8/src/highlights*` too (another delegate changes them). No CHANGELOG entry.

## Checks

Through `scripts/low.cmd`: `cargo fmt --all --check`, `cargo clippy -p fn8 -p fn8-capture -p fn8-games --all-targets -- -D warnings`, `cargo test -p fn8-capture -p fn8-games`, `cargo test -p fn8 --lib`. Run no GPU test and no test marked `ignored`.

## Deliver

Commits on your branch, and a final message with the cause, the fix, the log line, the test names, the check results with counts, what stays not measured, and each point in which you did not follow this brief.

## Rules

1. COMMON.md applies. Note section 3.7. Never open a microphone. Play no sound. Do not capture the real screen. Start nothing that the owner can see or hear. Start no game.
2. Give counts in your report, not time estimates.
