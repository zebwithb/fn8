# WP-T2: synthetic game and automatic FPS A/B

Lane: Opus 5.5, thinking high (omp). Wave 1b. Depends on: wave 1 (merged).

## Goal

Gate 1 needs the FPS cost of fn8 on the owner PC. The owner asked: "can you autonomously test most of these?" Thus the integrator runs the FPS test itself, with a synthetic game instead of a real one. The run happens only when the owner is away from the PC (no keyboard or mouse input for some minutes), and it stops at once when the owner touches the PC.

Why a visible window: Windows.Graphics.Capture (WGC) copies a frame only when the screen changes. An offscreen benchmark does not change the screen, so it does not measure the capture cost. The synthetic game must present to a window that covers the primary monitor, like a borderless game.

## Your files

- `crates/fn8-bench/**` (new crate, binary `fn8-bench`). The root `members = ["crates/*"]` picks it up.
- `scripts/auto-fps-ab.ps1`
- `scripts/auto-fps-fixtures/**`
- `crates/fn8-encode/examples/spike.rs` (only to add machine-readable stats, see below)
- `docs/auto-tests.md` (new)

## Read first

1. `docs/PLAN.md` sections 5.2, 5.3 and 7 (the limits).
2. `docs/workplan/wave1-review.md`, WP-V1 entries (spike stats, the live check, 8 missed pacer ticks).
3. `scripts/perf-ab.ps1`: reuse its definition of average FPS and 1% low, so both scripts report the same numbers.
4. `crates/fn8-encode/examples/spike.rs`.

## Deliver

### `fn8-bench`

1. D3D11 with a flip-model swap chain (`DXGI_SWAP_EFFECT_FLIP_DISCARD`). Use `DXGI_PRESENT_ALLOW_TEARING` with sync interval 0 when the system supports it, so the frame rate is not capped by the display.
2. `--present borderless`: a `WS_POPUP` window that covers the primary monitor, topmost while it runs.
   `--present exclusive [--resolution WxH]`: `SetFullscreenState(TRUE)` on the primary output, at the native mode by default. Restore the window and the display mode on every exit path: normal end, error, panic, Ctrl+C, abort. A display left at the wrong resolution is the worst failure of this package.
   `--present offscreen`: render to a texture with no window. For development only.
3. `--load heavy`: a full-screen pixel shader with a loop count. A 3 s calibration finds the loop count that gives about `--target-fps` (default 144) with nothing else running. `--loops N` fixes the count, so that every A and B run does the same work. `--load light`: a trivial shader with no frame cap (an esports-like, CPU-limited load).
4. Measure the QPC time of each `Present` for `--seconds` after `--warmup` seconds. Write JSON (`--out`): frames, average FPS, 1% low, the frame-time percentiles, the loop count, the present mode, the resolution, and an `interrupted` flag.
5. Owner protection:
   - Read `GetLastInputInfo` at start. If newer input arrives, stop within 100 ms, restore the display, close the window, and exit with code 3 (`interrupted: true`).
   - Stop the same way when the session locks or the display turns off.
   - Hold `SetThreadExecutionState(ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED)` while running and clear it at exit.
   - A watchdog thread ends the process at `warmup + seconds + 10 s`.
   - No sound, no notification, no taskbar flash.
6. `--smoke-hidden`: the same window and swap chain code, but with `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE` at position (-32000, -32000), 256 x 256, for 60 presents. This is the only window mode that you may run. You may not run `borderless` or `exclusive`: they cover the owner's screen. The integrator runs them after the owner's yes.

### Spike stats

Add `--stats-json <path>` to the spike. Write the numbers that it prints now (captured, encoded, repeated, dropped, held, ticks missed, encode time mean and max, bytes, keyframes), plus the output size and the number of frame pool recreations.

### `scripts/auto-fps-ab.ps1`

PowerShell 5.1. It starts nothing until its checks pass.

1. `-WaitIdleMinutes 5 -MaxWaitHours 8`: wait until there was no keyboard or mouse input for that long. Also wait while a `cargo.exe` or `rustc.exe` process runs, or while the total CPU load is above 10% over 60 s.
2. Build nothing. Use already built release binaries of `fn8-bench` and the spike. Print the build command if they are missing.
3. Calibrate the heavy load once. Then run interleaved rounds (`-Rounds 3`, default) for `heavy` and for `light`:
   - A: the bench alone.
   - B: the spike in live mode (it sets `FN8_ALLOW_LIVE_CAPTURE=1` for the spike only), started 3 s before the bench and stopped after it.
   - Order: A B A B A B. Sample the CPU (percent of all cores) and the working set of the spike once per second.
4. After the A/B: the spike with the bench in `exclusive` at the native mode for 15 s, then `exclusive --resolution 1920x1080` for 15 s. Record the spike stats: a frozen capture (OBS issue 14021) shows as few captured frames, and the resolution change shows as a frame pool recreation.
5. Delete every MP4 that the spike wrote. Keep only JSON and a `summary.md` in `scratch/auto-perf/<date-time>/`.
6. Enforce the limits of PLAN section 7 for the `heavy` load: fn8 FPS cost 3.0% or less, 1% low cost 5.0% or less, spike CPU 1.0% of all cores or less, spike working set 150 MB or less (1 MB = 1,000,000 bytes). Exit 1 and name each exceeded limit. For `light` and the exclusive runs, report the numbers without a limit. Exit 3 when the owner interrupted the run.
7. NVIDIA Instant Replay (ShadowPlay): find out from files, the registry or the running processes whether Instant Replay is on, and cite your evidence in `docs/auto-tests.md`. Record the state in the results. If it is on, the A runs are not "recorder off": mark the result as not valid for the gate. Never change NVIDIA settings and never end an NVIDIA process. If the state cannot be read, record "unknown" and say why.
8. `-SelfTest`: run the compare and limit logic on fixture JSON files in `scripts/auto-fps-fixtures/` (one passing set and one set for each limit) and exit 1 on a wrong result. `-WhatIf`: print the plan and start nothing.

### `docs/auto-tests.md`

Simplified Technical English (short active sentences, numbered steps, no idioms, no em dashes): what the automatic FPS test does, what the owner sees if they come back during a run, how to run it by hand, and how to read `summary.md`.

## Acceptance

1. `cargo clippy -p fn8-bench --all-targets -- -D warnings`, `cargo test -p fn8-bench` and the spike example build pass.
2. `fn8-bench --present offscreen --load heavy --seconds 10` gives a coefficient of variation of the frame rate of 3% or less over 3 runs. Report the numbers. Other agents may compile at the same time, so a noisy result is not a failure, but say so.
3. `fn8-bench --smoke-hidden` exits 0 and showed nothing (no taskbar button, no focus change).
4. A unit test proves that the display-mode restore code runs on the panic path (test the guard type, not the real display).
5. `auto-fps-ab.ps1 -SelfTest` exits 0, and each failing fixture fails for its own reason. `-WhatIf` starts nothing.
6. The spike `--stats-json` output parses and matches the printed numbers in one synthetic run.
