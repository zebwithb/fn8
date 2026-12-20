# The cost of the GPUI base (WP-GP0, WP-GP0F, WP-GP0G, WP-GP0H, WP-GP0L, WP-GP0M)

The GPUI window of fn8 costs a fraction of the Tauri app in the measures that an agent can take. With Settings open and idle at 2560 x 1440 in a hidden window, it is 1 process with 122 MB of private memory, against 8 processes and 339 MB for the Tauri app. It draws 0 frames while nothing changes, and it uses no GPU time while idle. The idle cost of a visible window is not measured: only the owner opens the window, and `fn8-app.exe --stats` measures it then.

## How it was measured

The method is that of `docs/research/cpui-spike.md` section 2. The test `crates/fn8-app/tests/gpu_idle.rs` opens Settings > Capture in a hidden window of 2560 x 1440 at scale 1.0. No window shows. Windows sends no paint message to a hidden window, so the test sends one each 16 ms itself, as Windows does for a visible window on each vertical blank of a 60 Hz screen; GPUI then draws a frame only when a view changed. The test draws 1 frame on the GPU, then reads each second, for 13 s, the frames that the window drew, the private memory, the working set and the CPU time of its process. The first 3 s do not count. A hidden PowerShell reads the counter `\GPU Engine(pid_<pid>_*)\Utilization Percentage` in the same seconds. The backend is the mock (`MockBackend` with a mic meter that opens no microphone), so the test touches no file of the user.

The test fails above its limits: more than 0 frames in the 10 s, more than 0 % of GPU engine use in a sample after the warm-up (or no sample), more than 250 MB of private memory, or more than 20 ms of CPU time in 1 s on average. The memory and the CPU limits are about 2 times the measures below, so a leak or a frame loop fails, and the noise of the 15.6 ms clock of `GetProcessTimes` does not.

## Numbers

The runs were on 2026-12-19 and 2026-12-20 on the owner's PC, with the release build of the test (the numbers of the WP-GP0 report came from a debug build). The column of the base has the run of WP-GP0M, the closing pass before the screen packages. The run of WP-GP0L gave 122.2 MB of private memory, 0 frames, 6.25 ms of CPU time each second and 492 ms to the first frame; the run of WP-GP0H gave 122.3 MB, 0 frames, 6.25 ms and 623 ms; the run of WP-GP0G gave 122.2 MB, 0 frames, 9.4 ms and 646 ms; the run of WP-GP0F gave 123.1 MB, 0 frames and 10.9 ms.

| Measurement | GPUI base (`fn8-app`) | Tauri app (`fn8-ui.exe`) |
|---|---|---|
| Processes | 1 | 8 |
| Settings idle, 2560 x 1440: private memory | 122.4 MB | 339 MB |
| Settings idle: working set | 80.5 MB | 475 MB |
| Frames drawn while idle, 10 s, with a paint message each 16 ms | 0 | not measured |
| CPU time for each second, idle, with the paint messages | 9.38 ms average, 31.25 ms highest second | not measured |
| GPU engine use, idle | 13 engine instances, 0 % in each of 13 samples | not measured |
| Start of the process to the end of the first frame | 472 ms | not measured |
| Size of the release exe | 28.5 MB (28,474,368 bytes; WP-GP0L: 28,349,952) | 13.5 MB, plus the WebView2 runtime of Windows |

The debug build of the same test gave 123.4 MB, 0 frames and 21.9 ms of CPU time in each second (WP-GP0G). The highest second of the WP-GP0M run is 2 steps of the 15.6 ms clock of `GetProcessTimes`; the average of 9.38 ms is 6 steps in 10 s (WP-GP0L: 4 steps).

## What the numbers mean

The CPU time comes in steps of 15.6 ms: 9.4 ms each second is 6 steps in 10 s. It includes the 60 paint messages of the test in each second and the wake of its own timer; each paint message runs the frame request of GPUI, which finds no changed view and draws nothing. The total is about 1 % of one core.

The frames of a visible window: GPUI on Windows marks each visible window for a new frame on each vertical blank of the screen (`gpui_platform_windows`, `begin_vsync_thread`). The test sends the same request to the hidden window and counts the frames that GPUI drew: 0. So the count says that no view changes while the app is idle. It does not measure the cost of the vertical blank thread itself, of the compositor of Windows, or of a screen of 144 or 240 Hz.

The test on the test platform of GPUI (`tests/model.rs`, `an_idle_window_draws_no_frame_in_10_s`) checks the same rule with no GPU: it advances the clock 10 s and fails when the frame number of the window changes.

The exe is larger than the Tauri exe because it holds the whole UI: GPUI, its text and Direct3D code, and the backend of `fn8-ui`. The Tauri exe needs the WebView2 runtime of Windows in addition, which is not counted in its 13.5 MB.

A view that holds a progress bar draws again at each percent step of an export, and a bar of its own does not change that. GPUI 0.3.0 marks each ancestor view of a view that changed as changed too (`Window::mark_view_dirty`), and a changed view renders again, so the owner of a bar renders when its bar moves, also when the bar is a view of its own. The test `a_percent_step_draws_the_view_of_the_bar_once_and_nothing_after_it` (`tests/kit.rs`) measures the cost on the test platform: with the motion off, 10 steps give 10 renders of the owner and none between the steps; with the motion on, 1 step gives 8 renders in 7 frames (the 100 ms of `--dur-fast`), then none. A screen keeps the render of the owner of a bar small: its parts that do not move are cached views.

## Not measured

1. A visible window: the owner opens it. `fn8-app.exe --stats` writes 1 line each second with the frames that the window drew, the CPU time of the process in that second, its private memory and the size of the window; the first line names the version and `demo` or `real`. The real app writes the lines to `fn8-ui.log`; `--demo --stats` writes them to `fn8-demo.log` in the temp folder of the user (a new file at each run) and never touches the logs of the app. They give the idle cost of a visible window on the owner's screens, the cost of a drag or a scroll, and the frames of a motion.
2. The working set with the swap chain on the screen, and the feel at 2560 x 1440.
3. The Library with 500 clips: it is a screen of phase 1. The grid of the kit lays out only the rows in view (test `grid_has_sections_and_draws_only_the_rows_in_view`), and its picture cache keeps 2 times the cards in view and ends idle with 140 cards in view (test `a_grid_with_more_cards_in_view_than_the_cache_ends_idle`).

## The memory of the pictures of the Library

A thumbnail is a JPEG of 640 x 360, 921,600 bytes when it is decoded. The picture cache keeps 2 times the cards in view, so that a scroll back shows the pictures at once. At 3840 x 2160 the grid shows about 140 cards, and 2 times 140 pictures would be about 258 MB, above the limit of 250 MB of `gpu_idle`. So the cache has a second limit: at most 64 MB of decoded pictures out of view (`THUMB_CACHE_BYTES`, about 69 pictures), and it drops the oldest picture out of view above it. The pictures of the current frame always stay: at 3840 x 2160 they are about 129 MB, so the pictures use at most about 193 MB there, and about 108 MB at 2560 x 1440 (48 cards in view). The test `the_picture_cache_keeps_its_byte_limit_out_of_view` scrolls a grid of 40 pictures with a limit of 10 and fails when the pictures out of view use more bytes than the limit. Not measured: the memory of a real Library of 500 clips on the GPU.
