# Automatic FPS test

This test measures the FPS cost of fn8 on the owner PC without a real game. A synthetic game (`fn8-bench`) draws frames. The M0 spike records the screen. The script `scripts/auto-fps-ab.ps1` compares the frame rate with and without the spike.

## 1. What the test does

1. The script waits until the PC is idle:
   - No keyboard or mouse input for 5 minutes (`-WaitIdleMinutes`).
   - No `cargo.exe` or `rustc.exe` process.
   - Total CPU load of 10% or less over 60 s.
   - It stops waiting after 8 hours (`-MaxWaitHours`). Then it runs nothing and exits with code 2.
2. The script calibrates the heavy load once. `fn8-bench` finds the shader loop count that gives about 144 FPS. All heavy runs use this loop count.
3. The script runs 2 loads. Each load has 5 rounds (`-Rounds`, 3 to 10) in the order A B A B, one A and one B per round:
   - A: `fn8-bench` alone.
   - B: the spike records the screen. It starts 3 s before `fn8-bench` and stops after it.
   - `heavy`: a full-screen shader that limits the frame rate on the GPU, like a demanding game.
   - `light`: a trivial shader with no frame cap, like an esports game.
   - Each run has a 5 s warmup and 45 s of measurement (`-Seconds`).
4. The script then runs 2 exclusive fullscreen checks with the spike, 15 s each:
   - At the current display mode.
   - At 1920 x 1080. The display mode changes for this run.
5. The script deletes every MP4 that the spike wrote. It keeps only JSON files and `summary.md` in `scratch\auto-perf\<date-time>\`.

`fn8-bench` presents with a flip-model swap chain (`DXGI_SWAP_EFFECT_FLIP_DISCARD`), sync interval 0, and `DXGI_PRESENT_ALLOW_TEARING` when the PC supports it. Thus the display refresh rate does not cap the frame rate. The window covers the primary monitor, because Windows.Graphics.Capture copies a frame only when the screen changes.

## 2. Limits

The script applies the limits of `docs/PLAN.md` section 7 to the heavy load:

| Check | Limit |
|---|---|
| FPS cost from A to B | 3.0% or less |
| 1% low cost from A to B | 5.0% or less |
| Spike CPU, mean while `fn8-bench` runs | 1.0% of all cores or less |
| Spike working set, peak while `fn8-bench` runs | 150 MB or less (1 MB = 1,000,000 bytes) |

The light load and the exclusive checks have no limits. The script reports their numbers.

Average FPS and 1% low have the same definitions as in `scripts/perf-ab.ps1`. The script pools the frame times of all rounds of one side. Average FPS = 1000 / mean frame time in ms. 1% low = 1000 / the 99th percentile frame time (the sorted value at index `min(n - 1, floor(0.99 * n))`).

The frame rate of one run varies by about 3% on this PC (offscreen test with other programs running). A single cost value can thus pass by chance. The script also computes the cost of each round (A-i against B-i, which run next to each other) and the 95% interval of these costs (Student t). When the pooled cost is inside 3.0% but the upper end of the interval is above 3.0%, the result is `INCONCLUSIVE_FPS_COST`. That is not a pass: run the test again with more rounds or on a quieter PC.

## 3. NVIDIA Instant Replay

If Instant Replay (ShadowPlay) records during the test, the A runs are not "recorder off". Then the result does not count for Gate 1. The script reads the state and never changes it. It never ends an NVIDIA process.

The script uses this evidence, in this order:

1. The file `%LOCALAPPDATA%\NVIDIA Corporation\NVIDIA Overlay\ShareSettings.json`, value `settings.video.irEnabled`. The NVIDIA App overlay writes this file when the owner turns Instant Replay on or off. The project ReplayGuard reads the same value and reports that the file changes at once on a hotkey toggle (https://github.com/Xitlalith/ReplayGuard). On the owner PC on 2026-12-04 the file holds `"video": { "irEnabled": true, "irBufferLength": 60 }` (written 2026-11-13). ReplayGuard documents the path `video.irEnabled`; on this PC the object is under `settings`. The script reads both.
2. The registry value `HKCU\Software\NVIDIA Corporation\Global\ShadowPlay\NVSPCAPS\IsShadowPlayEnabled`. The script only reports it. ReplayGuard found that this value is a cache that does not follow the Instant Replay toggle.
3. The processes `nvsphelper64.exe` (the ShadowPlay capture helper) and `NVIDIA Overlay.exe`. If the file gives no state and neither process runs, Instant Replay cannot record, and the state is "off".

If the script cannot find the state, it records "unknown" and the reason. Then "Valid for Gate 1" is "unknown".

On 2026-12-04 Instant Replay was **on** on the owner PC. To get a result that counts for Gate 1, turn Instant Replay off in the NVIDIA overlay (Alt+Z) before the test. Turn it on again after the test.

## 4. What the owner sees during a run

1. A dark blue full-screen picture that moves slowly. It does not flash. It has no sound.
2. In the exclusive checks, the screen can go black for a short time when the display mode changes, and again when it changes back.
3. If you touch the keyboard or the mouse, the picture closes. `fn8-bench` reads the last input time every 20 ms and stops after the current frame, so the design target is 100 ms or less. The report field `stop_latency_ms` gives the measured time. The script stops and runs nothing more. The display returns to its normal mode.
4. The window has no taskbar button and shows no notification.

`fn8-bench` also stops when the session locks or the display turns off. It keeps the display on while it runs (`SetThreadExecutionState`).

## 5. How the display mode is restored

An exclusive fullscreen run can change the display mode. `fn8-bench` restores it on these paths:

1. Normal end, error and panic: a guard leaves fullscreen (`SetFullscreenState(FALSE)`) and checks the mode. A unit test proves that the guard runs during a panic.
2. Panic on any thread: a panic hook sets the saved mode again (`ChangeDisplaySettingsExW`).
3. Ctrl+C or a closed console: `fn8-bench` stops like on owner input. On a console close, the handler waits up to 3 s for the normal path and then sets the saved mode.
4. Watchdog: at calibration + warmup + seconds + 10 s, a thread sets the saved mode and ends the process with exit code 4.
5. A killed process (for example Task Manager): `fn8-bench` cannot run code. After each exclusive run, the script runs `fn8-bench --restore-display`. This command compares the current mode with the registry mode and sets the registry mode if they differ. The result is in `exclusive-*.display.json`.

## 6. How to run the test by hand

1. Build the release binaries once:

   ```text
   cargo build --release -p fn8-bench
   cargo build --release -p fn8-encode --example spike
   ```

2. Check the logic on the fixtures. This starts no program:

   ```text
   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\auto-fps-ab.ps1 -SelfTest
   ```

3. Show the plan. This starts no program and writes no file:

   ```text
   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\auto-fps-ab.ps1 -WhatIf
   ```

4. Start the test and leave the PC:

   ```text
   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\auto-fps-ab.ps1
   ```

5. Read `scratch\auto-perf\<date-time>\summary.md`.

The full run takes about 20 minutes after the PC becomes idle. This is the sum of the run lengths: 1 calibration, 20 A and B runs of 52 to 58 s, 2 exclusive runs, and pauses. Each B run records the screen for about 58 s. The owner must allow this before the integrator starts it.

Exit codes of the script:

| Code | Meaning |
|---|---|
| 0 | All heavy-load limits are met. |
| 1 | A limit is exceeded, or a run failed. |
| 2 | The test did not start: the binaries are missing, or the PC was not idle in time. |
| 3 | The owner came back. The run stopped. |

## 7. How to read summary.md

1. **Result**: PASS, FAIL, INTERRUPTED or ERROR. Each "Failed" line names one exceeded limit.
2. **Valid for Gate 1**: "yes" only when Instant Replay was off. "no" or "unknown" means: do not use the numbers for Gate 1.
3. **Heavy load: limits**: the 4 checks of section 2, with the measured value and pass or FAIL.
4. **Frame rates per load**: pooled average FPS and 1% low for A and B. The light line gives the cost without a limit.
5. **Rounds**: the numbers of each run, and the cost of each round with its 95% interval. A large spread between rounds means a noisy PC. Then run the test again.
6. **Exclusive fullscreen**: the bench FPS, whether the swap chain stayed in fullscreen, and the spike counters. Few captured frames mean a frozen capture (OBS issue 14021). The 1920 x 1080 run must show 1 or more frame pool recreations. "Display reset after" must be False. True means that a mode change stayed behind and the script reset it.

The folder also has one `.bench.json` (report), `.frames.json` (all frame times in ms), `.spike.json` (spike counters) and `.samples.json` (spike CPU and working set, once per second) per run.

## 8. Known limits of this test

1. The spike keeps every packet in memory until it writes the MP4. A 73 s B run holds about 45 MB of packets. The recorder keeps only its ring buffer. Thus the working set of the spike is higher than the working set of the recorder will be.
2. `fn8-bench` is not a real game. The owner tests in `docs/PLAN.md` section 7 (`scripts/perf-ab.ps1` in real games) stay necessary.
3. `--present offscreen` is for development only. It does not change the screen, so it does not measure the capture cost.
