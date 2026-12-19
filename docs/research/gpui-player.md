# The clip player of the GPUI app (WP-GP1): numbers and advice

Status: WP-GP1 result, 2026-12-19. Reader: the owner and the integrator.

## 1. Result

The new crate `crates/fn8-player` plays a clip in a GPUI element. It decodes with FFmpeg on the CPU, on a thread of the player, and scales each frame to the size of the picture area (never larger than the clip). The window draws the picture as a GPUI image and drops the old image from the memory of the GPU at once. The clock is the sound when the app gives a sound, else a monotonic clock. A paused player decodes nothing and draws nothing.

In a hidden GPUI window on the owner's PC, the player shows 60 frames each second with 0 to 0.33 % dropped frames for each of the 6 cases of the brief. 5 cases cost 0.6 to 1.3 CPU cores while the clip plays. The sixth case, a 2560 x 1440 clip in a 2200 x 1238 area, costs 1.9 cores. The GPU memory stays flat over 1,800 frames.

WP-GP1F removed the copy of each frame into a GPUI image (section 4.2). In 2 repeated cases on the same day, the CPU time fell by 28 to 34 %: the 2560 x 1440 clip in the large area now costs 1.4 cores, with 0 dropped frames (section 3.5).

The advice (section 5): CPU decode is enough for the editor at 2560 x 1440. For larger clips in a large area, a cap of the decoded size can still lower the cost. Do not build a GPU decode path now.

## 2. How it was measured

All runs are release builds on the owner's PC: AMD Ryzen 7 5800X3D (16 threads), NVIDIA RTX 4070, display 2560 x 1440 at 239 Hz, scale 1.0. Each run started through `scripts/low.cmd` (below-normal priority). The PC was in use: the CPU load after the runs was 20 to 57 % (`Win32_Processor.LoadPercentage`).

No window showed. The bench (`cargo run -p fn8-player --release --features bench --example bench -- <case> 20`) opens a GPUI window with `show: false` and `focus: false`. A hidden GPUI window has a client area of 0 x 0, so the bench gives it the size of the area with `SetWindowPos` and no flag that shows or activates it. Windows sends no paint message to a hidden window, so a thread of the bench posts `WM_PAINT` after each frame of the compositor (`DwmFlush`, 240 times each second). This is what the vsync thread of GPUI does for a visible window. One picture of each run was drawn off screen with `render_to_image` (no present) to check that the window really draws the full picture.

Each run plays 3 s, then measures 20 s. It reads the CPU time of the process (`GetProcessTimes`), the private memory (`PrivateUsage`), the GPU engine use of the process (`\GPU Engine(pid_*)\Utilization Percentage`), and the GPU memory of the process in 2 ways: the DXGI local segment (`QueryVideoMemoryInfo`) and `\GPU Process Memory(pid_*)\Dedicated Usage` every 100 ms. The counters run on a thread of their own. In the first runs they ran on the window thread, and the 2 s that the counter setup takes there dropped 34 % of the frames.

The test clips are a moving noise pattern (detail like a game, with motion), 30 s at 60 fps, a key frame each second, no B-frames, made with the FFmpeg of `.dev` into `scratch/gpui/`: H.264 High with CABAC (`libopenh264`, 6 Mbit/s at 1600 x 900, 12 Mbit/s at 2560 x 1440) and AV1 (`libaom`, 6 Mbit/s). No clip of the owner was used.

The driver log (System, `nvlddmkm`) had 0 events after each GPU run.

## 3. Measurements

### 3.1 Playing, in the hidden window

| Clip | Area | Decoded picture | Shown (fps) | Dropped | CPU (ms each s) | GPU 3D engine | Private memory | GPU memory, dedicated |
|---|---|---|---|---|---|---|---|---|
| 900p60 H.264 | 1110 x 625 | 1110 x 624 | 60.0 | 0.00 % | 579 | 4.0 % | 153 MB | 29.7 MB |
| 900p60 AV1 | 1110 x 625 | 1110 x 624 | 60.0 | 0.00 % | 1,259 | 5.1 % | 186 MB | 29.7 MB |
| 1440p60 H.264 | 1110 x 625 | 1110 x 624 | 60.0 | 0.00 % | 1,014 | 4.8 % | 171 MB | 29.7 MB |
| 900p60 H.264 | 2200 x 1238 | 1600 x 900 | 60.0 | 0.00 % | 565 | 8.1 % | 213 MB | 73.4 MB |
| 900p60 AV1 | 2200 x 1238 | 1600 x 900 | 60.0 | 0.00 % | 1,249 | 8.1 % | 249 MB | 73.4 MB |
| 1440p60 H.264 | 2200 x 1238 | 2200 x 1238 | 59.8 | 0.33 % | 1,872 | 13.6 % | 290 MB | 88.9 MB |

The window drew 60 frames each second in each case: one draw for each new picture, none between. No other GPU engine (video decode, copy) of the process had use. The GPU memory had the same value at the start, at its peak and at the end of each run. Before the scale threads (section 3.2), the last case showed 30.7 frames each second with 48.9 % dropped.

The 900p clips in the 2200 x 1238 area decode at 1600 x 900, because the player never decodes larger than the clip. The GPU then scales the picture up to the area.

### 3.2 Decode and conversion on the CPU, no window

Each number is the average for each frame of 600 frames, as fast as the decoder thread runs (`perf_decode_table`). "Scale" is `swscale` (YUV to RGBA and the resize, with 1 slice thread for each started million output pixels, at most 3). "Image" is the copy into a GPUI image (section 4.2). The table shows the numbers of WP-GP1, before WP-GP1F; section 3.5 has the numbers after.

| Clip | Decoded picture | Decode | Scale | Image | Sum | Frames each second, at most |
|---|---|---|---|---|---|---|
| 900p60 H.264 | 1110 x 624 | 1.60 ms | 2.21 ms | 0.96 ms | 4.77 ms | 209 |
| 900p60 AV1 | 1110 x 624 | 0.22 ms | 2.51 ms | 1.01 ms | 3.73 ms | 268 |
| 1440p60 H.264 | 1110 x 624 | 4.26 ms | 3.79 ms | 0.99 ms | 9.04 ms | 110 |
| 900p60 H.264 | 1600 x 900 | 1.84 ms | 0.37 ms | 2.41 ms | 4.62 ms | 216 |
| 900p60 AV1 | 1600 x 900 | 0.87 ms | 0.41 ms | 2.29 ms | 3.57 ms | 280 |
| 1440p60 H.264 | 2200 x 1238 | 3.13 ms | 3.54 ms | 6.35 ms | 13.03 ms | 77 |

"Decode" is the time that the decoder thread waits for FFmpeg. The decoders have threads of their own (2 for H.264, 4 for AV1 with `libdav1d`), so their CPU time is higher than this column; the CPU column of section 3.1 has all of it. The acceptance test `perf_decode_and_convert_900p_h264` measured 5.01 ms for each frame of the 900p H.264 clip at 1110 x 624 over all 1,799 frames; its limit is 8.0 ms. With 1 scale thread, the scale of the last row took 8.18 ms.

### 3.3 Seek

The time from a seek to the picture of that time, paused, for 20 random times (`perf_seek_time`). The window adds at most one frame of the display (4.2 ms at 239 Hz).

| Clip | Decoded picture | Mean | Median | Longest |
|---|---|---|---|---|
| 900p60 H.264 | 1110 x 624 | 38.2 ms | 36.6 ms | 56.7 ms |
| 900p60 AV1 | 1110 x 624 | 87.1 ms | 76.4 ms | 175.4 ms |
| 1440p60 H.264 | 1110 x 624 | 83.3 ms | 81.9 ms | 119.1 ms |
| 900p60 H.264 | 1600 x 900 | 37.4 ms | 35.9 ms | 53.2 ms |
| 900p60 AV1 | 1600 x 900 | 97.6 ms | 94.0 ms | 254.7 ms |
| 1440p60 H.264 | 2200 x 1238 | 103.9 ms | 98.9 ms | 154.2 ms |

A seek decodes from the key frame before the time (one key frame each second in fn8 clips), so it decodes up to 60 frames. While the user drags the playhead, the newest seek wins: a burst of 50 seeks made the decoder start 1 seek, and 50 seeks spread over 1 s each ended on the frame of the last seek (test `fifty_seeks_in_one_second_end_on_the_last`).

### 3.4 Paused, and the memory of the GPU

| Clip and area, paused | CPU (ms each s) | Window frames | Decoded frames | Private memory | GPU memory, dedicated |
|---|---|---|---|---|---|
| 900p60 H.264 in 1110 x 625 | 79 | 0 | 0 | 130 MB | 23.9 MB |
| 1440p60 H.264 in 2200 x 1238 | 72 | 0 | 0 | 207 MB | 66.1 MB |

The GPU test `gpu_atlas_keeps_two_frames` (`tests/gpu.rs`) plays 1,800 frames through the element. It fails when the GPU memory grows by more than 2 pictures (5.5 MB at 1110 x 624). It grew by 0.0 MB on both counters. One picture kept for each frame would grow 5 GB.

### 3.5 After WP-GP1F: no copy into the GPUI image

WP-GP1F lets `swscale` write BGRA straight into the buffer that becomes the GPUI image (section 4.2). The 2 cases with the highest cost ran in the bench before and after the change, on the same day, with the same method as section 3.1 (20 s each, hidden window). The PC was in use, so the "before" numbers of this table are higher than those of section 3.1.

| Clip and area | Before: CPU (ms each s) | Before: dropped | After: CPU (ms each s) | After: dropped | CPU change |
|---|---|---|---|---|---|
| 1440p60 H.264 in 2200 x 1238 | 2,068 | 5.33 % (70 frames) | 1,360 | 0.00 % | -34 % |
| 900p60 AV1 in 1110 x 625 | 1,447 | 0.00 % | 1,044 | 0.00 % | -28 % |

After the change, `perf_decode_table` gives these numbers for each frame. "Image" is now only the wrap of the buffer, with no copy. The scale includes the first writes into the new buffer of each frame.

| Clip | Decoded picture | Decode | Scale | Image | Sum | Frames each second, at most |
|---|---|---|---|---|---|---|
| 900p60 H.264 | 1110 x 624 | 1.77 ms | 2.33 ms | 0.00 ms | 4.10 ms | 243 |
| 900p60 AV1 | 1110 x 624 | 0.86 ms | 2.40 ms | 0.00 ms | 3.27 ms | 306 |
| 1440p60 H.264 | 1110 x 624 | 4.91 ms | 3.63 ms | 0.00 ms | 8.54 ms | 117 |
| 900p60 H.264 | 1600 x 900 | 2.60 ms | 0.88 ms | 0.00 ms | 3.49 ms | 286 |
| 900p60 AV1 | 1600 x 900 | 2.86 ms | 0.65 ms | 0.00 ms | 3.50 ms | 285 |
| 1440p60 H.264 | 2200 x 1238 | 5.12 ms | 3.58 ms | 0.00 ms | 8.70 ms | 115 |

`perf_decode_and_convert_900p_h264` measured 4.12 ms for each frame (5.01 ms before). The GPU test `gpu_atlas_keeps_two_frames` grew by 0.0 MB on both counters. The test `the_picture_matches_a_plain_rgb_decode` compares pixels of the GPUI image with the same frame that the test converts to plain RGB; it fails on a swap of red and blue (checked) and on a wrong row.

## 4. What the numbers mean

### 4.1 The CPU cost

Playing costs 0.6 to 1.3 CPU cores in 5 cases, and 1.9 cores for a 2560 x 1440 clip in the large area (1.4 cores after WP-GP1F, section 3.5). AV1 costs about twice as much as H.264, because `libdav1d` decodes on the CPU with 4 threads. For a 900p H.264 clip in the small area GPUI uses 0.58 cores; the CPUI spike used 0.54 cores for a real 900p clip in the same area (`docs/research/cpui-spike.md`). The editor plays while the owner edits, not while a game runs, so this cost matters less than the idle cost.

### 4.2 The detour through a PAM file (removed by WP-GP1F)

GPUI 0.3.0 makes a `RenderImage` only from an `image::Frame`. In WP-GP1 the root `Cargo.toml` had no `image` dependency, so the player wrote the pixels into a PAM file in memory and let GPUI read it. That cost a copy, a swap of red and blue, and a new buffer for each frame: 1.0 ms at 1110 x 624 and 6.3 ms at 2200 x 1238.

Now `image` is a workspace dependency. For each frame the player makes a new buffer, `swscale` writes BGRA into it, and the buffer becomes the frame of the GPUI image with no copy (a test checks that the address stays the same). A new buffer for each frame is still necessary, because GPUI keeps the image until the window draws it. Section 3.5 has the numbers.

### 4.3 The idle cost

A paused player decodes 0 frames (test `a_paused_player_decodes_nothing`) and the window draws 0 frames. The process still uses 77 to 84 ms of CPU each second, because each of the 240 paint messages each second runs the frame callback of GPUI, which then finds nothing to draw. The vsync thread of GPUI does the same for a visible window at the refresh rate of the display [INFERENCE: the bench posts the messages itself; a visible window was not measured]. This is a cost of GPUI, not of the player. WP-GP0 should measure it on the idle Library screen, because the Library often stays open beside a game.

## 5. Advice: is CPU decode enough?

Yes, for the editor at 2560 x 1440 with clips up to 1600 x 900 (the size of the owner's clip in the CPUI spike): 60 frames each second, no dropped frames, and no work for the video engine of the GPU that the game uses. For a 2560 x 1440 clip in a large area it holds 60 frames each second with 3 scale threads and 1.4 CPU cores (section 3.5).

| Option | What it gives | What it needs from the owner |
|---|---|---|
| B. Cap the decoded size (for example 1600 x 900) and let the GPU scale up | The cost of the large area falls to that of the 900p rows | Look at a 1440p clip in the full window and judge if the picture is sharp enough |
| C. GPU decode (D3D11VA) into a texture that GPUI draws | Decode and scale leave the CPU | A yes for Direct3D video code on this PC (no today: `COMMON.md` section 2.10). GPUI 0.3.0 has no external texture on Windows (`paint_surface` is for macOS only), so it needs a fork of `gpui_renderer_d3d11` |
| D. GPU decode (D3D11VA) with a copy back to the CPU | Decode leaves the CPU; scale and upload stay | A yes for Direct3D video code on this PC |

Option A (keep CPU decode, write BGRA into the GPUI image with no copy) is done by WP-GP1F. The advice is B. Do not build C or D now: the numbers do not need them, and each needs a yes that the owner gave as a no on 2026-12-06.

## 6. Not measured

1. The sound. The WASAPI output opens only on the first play with sound, and no run had sound (`FN8_ALLOW_AUDIO_RENDER` stayed unset). The clock tests use a fake device.
2. A visible window. The owner must judge how smooth the picture looks.
3. A display scale other than 1.0.
