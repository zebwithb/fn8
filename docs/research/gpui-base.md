# The cost of the GPUI base (WP-GP0, WP-GP0F)

The GPUI window of fn8 costs a fraction of the Tauri app in the measures that an agent can take. With Settings open and idle at 2560 x 1440 in a hidden window, it is 1 process with 123 MB of private memory, against 8 processes and 339 MB for the Tauri app. It draws 0 frames while nothing changes, and it uses no GPU time while idle. The idle cost of a visible window is not measured: only the owner opens the window, and `fn8-app.exe --stats` measures it then.

## How it was measured

The method is that of `docs/research/cpui-spike.md` section 2. The test `crates/fn8-app/tests/gpu_idle.rs` opens Settings > Capture in a hidden window of 2560 x 1440 at scale 1.0. No window shows. Windows sends no paint message to a hidden window, so the test sends one each 16 ms itself, as Windows does for a visible window on each vertical blank of a 60 Hz screen; GPUI then draws a frame only when a view changed. The test draws 1 frame on the GPU, then reads each second, for 13 s, the frames that the window drew, the private memory, the working set and the CPU time of its process. The first 3 s do not count. A hidden PowerShell reads the counter `\GPU Engine(pid_<pid>_*)\Utilization Percentage` in the same seconds. The backend is the mock (`MockBackend` with a mic meter that opens no microphone), so the test touches no file of the user.

The test fails above its limits: more than 0 frames in the 10 s, more than 250 MB of private memory, or more than 20 ms of CPU time in 1 s on average. The memory and the CPU limits are about 2 times the measures below, so a leak or a frame loop fails, and the noise of the 15.6 ms clock of `GetProcessTimes` does not.

## Numbers

The runs were on 2026-12-19 on the owner's PC, with the release build of the test (the numbers of the WP-GP0 report came from a debug build).

| Measurement | GPUI base (`fn8-app`) | Tauri app (`fn8-ui.exe`) |
|---|---|---|
| Processes | 1 | 8 |
| Settings idle, 2560 x 1440: private memory | 123.1 MB | 339 MB |
| Settings idle: working set | 96.1 MB | 475 MB |
| Frames drawn while idle, 10 s, with a paint message each 16 ms | 0 | not measured |
| CPU time for each second, idle, with the paint messages | 10.9 ms average, 31.3 ms highest second | not measured |
| GPU engine use, idle | 13 engine instances, 0 % in each of 13 samples | not measured |
| Start of the process to the end of the first frame | 623 ms | not measured |
| Size of the release exe | 26.8 MB (26,822,656 bytes) | 13.5 MB, plus the WebView2 runtime of Windows |

The debug build of the same test gave 123.4 MB, 0 frames and 21.9 ms of CPU time in each second.

## What the numbers mean

The CPU time comes in steps of 15.6 ms: 10.9 ms each second is 7 steps in 10 s. It includes the 60 paint messages of the test in each second and the wake of its own timer; each paint message runs the frame request of GPUI, which finds no changed view and draws nothing. The total is about 1 % of one core.

The frames of a visible window: GPUI on Windows marks each visible window for a new frame on each vertical blank of the screen (`gpui_platform_windows`, `begin_vsync_thread`). The test sends the same request to the hidden window and counts the frames that GPUI drew: 0. So the count says that no view changes while the app is idle. It does not measure the cost of the vertical blank thread itself, of the compositor of Windows, or of a screen of 144 or 240 Hz.

The test on the test platform of GPUI (`tests/model.rs`, `an_idle_window_draws_no_frame_in_10_s`) checks the same rule with no GPU: it advances the clock 10 s and fails when the frame number of the window changes.

The exe is larger than the Tauri exe because it holds the whole UI: GPUI, its text and Direct3D code, and the backend of `fn8-ui`. The Tauri exe needs the WebView2 runtime of Windows in addition, which is not counted in its 13.5 MB.

## Not measured

1. A visible window: the owner opens it. `fn8-app.exe --stats` (also with `--demo`) writes 1 line each second to the log of the app with the frames that the window drew and the CPU time of the process in that second: the idle cost of a visible window on the owner's screens, the cost of a drag or a scroll, and the frames of a motion.
2. The working set with the swap chain on the screen, and the feel at 2560 x 1440.
3. The Library with 500 clips: it is a screen of phase 1. The grid of the kit lays out only the rows in view (test `grid_has_sections_and_draws_only_the_rows_in_view`), and its picture cache keeps 2 times the cards in view and ends idle with 140 cards in view (test `a_grid_with_more_cards_in_view_than_the_cache_ends_idle`).
