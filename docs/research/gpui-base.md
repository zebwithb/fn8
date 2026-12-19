# The cost of the GPUI base (WP-GP0)

The GPUI window of fn8 costs a fraction of the Tauri app. With Settings open and idle at 2560 x 1440, it is 1 process with 123 MB of private memory, against 8 processes and 339 MB for the Tauri app. It draws 0 frames while nothing changes, and it uses no GPU time while idle.

## How it was measured

The method is that of `docs/research/cpui-spike.md` section 2. The test `crates/fn8-app/tests/gpu_idle.rs` opens Settings > Capture in a hidden window of 2560 x 1440 at scale 1.0 (no window shows: Windows sends no paint message to a hidden window, so GPUI draws only when the test asks). It draws 1 frame on the GPU, then reads each second, for 13 s, the private memory, the working set and the CPU time of its process. The first 3 s do not count. A hidden PowerShell reads the counter `\GPU Engine(pid_<pid>_*)\Utilization Percentage` in the same seconds. The backend is `MockBackend`, so the test touches no file of the user.

The run was on 2026-12-19 on the owner's PC, with a debug build of the test (the test platform of GPUI needs the feature `test-support`, and a second release build of GPUI did not fit on the disk, which had 8.8 GB free). A release build uses less memory and CPU time, so these numbers are an upper limit. The exe size is that of the release build.

## Numbers

| Measurement | GPUI base (`fn8-app`) | Tauri app (`fn8-ui.exe`) |
|---|---|---|
| Processes | 1 | 8 |
| Settings idle, 2560 x 1440: private memory | 123.0 MB (debug build) | 339 MB |
| Settings idle: working set | 93.1 MB (debug build) | 475 MB |
| CPU time for each second, idle | 4.69 ms average, 31.25 ms highest second (debug build) | not measured |
| GPU engine use, idle | 13 engine instances, 0 % in each of 13 samples | not measured |
| Frames drawn while idle, 10 s | 0 (test `an_idle_window_draws_no_frame_in_10_s`) | not measured |
| Start of the process to the end of the first frame | 975 ms (debug build) | not measured |
| Size of the release exe | 23.1 MB (23,146,496 bytes) | 13.5 MB, plus the WebView2 runtime of Windows |

## What the numbers mean

The CPU time comes in steps of 15.6 ms, the clock of `GetProcessTimes`: 4.69 ms each second is 3 steps in 10 s. The test did not split it by thread. The likely source, from the GPUI code, is the thread that waits for each vertical blank of the screen and marks the windows for a new frame (`gpui_platform_windows`, `begin_vsync_thread`). That thread runs while the window is open, also when it draws nothing. The total is under 0.5 % of one core.

The count of frames comes from the test platform of GPUI: the test advances the clock 10 s with Settings open and fails when the frame number of the window changes. GPUI draws a visible window on a vertical blank only when a view changed, so this count is also the count of a visible window, unless the pointer or a key changes something. A self-test in the same test shows that a change does draw 1 frame.

The exe is larger than the Tauri exe because it holds the whole UI: GPUI, its text and Direct3D code, and the backend of `fn8-ui`. The Tauri exe needs the WebView2 runtime of Windows in addition, which is not counted in its 13.5 MB.

The time to the first frame includes the start of the D3D11 device, the font list of DirectWrite and the shaders of a debug build, which compile at run time. A release build has compiled shaders.

## Not measured

1. A visible window: the owner opens it. The test of the owner in the window gives the working set with the swap chain on the screen, and the feel at 2560 x 1440.
2. A release build of the measurement, for the reason above.
3. The Library with 500 clips: it is a screen of phase 1. The grid of the kit draws only the rows in view (test `grid_draws_only_the_rows_in_view_and_bounds_the_cache`), and its picture cache keeps at most 96 pictures.
