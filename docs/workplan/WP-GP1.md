# WP-GP1: the clip player for the GPUI app (`fn8-player`)

Lane: Opus 5.5, thinking high (omp). Depends on: nothing. The Editor and Library packages of phase 1 depend on you.

## Goal

`docs/workplan/GPUI.md` has the owner's direction and the rules. The Svelte editor plays a clip with the `<video>` element of the web view, which decodes on the GPU, and plays the sound of the tracks through Web Audio (`ui/src/lib/player.ts`, `ui/src/lib/audio.ts`, `ui/src/lib/screens/Editor.svelte`). GPUI has no video element. You build the player that the GPUI editor needs, and you measure its cost, because the cost of the player decides if the move is good for the owner: the main goal of fn8 is a low FPS cost, and the owner's window is 2560 x 1440.

The doc comment of `crates/fn8-player/src/lib.rs` is the API to deliver.

## Read first

1. `ui/src/lib/player.ts` and the player part of `Editor.svelte`: what the editor asks of a player (seek on each drag of the playhead, skip of a removed part, a speed for each part, the sound as the clock).
2. The player of the CPUI spike, in the git history: `git show 347aa75:crates/fn8-native/src/player.rs` and `git show 347aa75:crates/fn8-native/src/media.rs` (FFmpeg decode on the CPU, RGBA at the size of the area, a play clock, seek, a count of dropped frames, WASAPI output). Its numbers: `docs/research/cpui-spike.md` section 3 (58.6 fps shown, 2.2 % dropped, 54 % of one core for a 1600 x 900 clip at 60 fps in an area of 1110 x 625).
3. `crates/fn8-media` and `crates/fn8-export`: how fn8 opens a clip and its tracks with `rsmpeg`.
4. In GPUI 0.3.0: `Window::paint_image`, `RenderImage`, `App::drop_image`, `Window::request_animation_frame`.

## Deliver

1. The player and the GPUI element of the API. Decode on a thread of the player, scaled by FFmpeg to the size of the picture area (never larger than the clip), BGRA. H.264 and AV1 clips (fn8 writes both).
2. Seek: exact to the frame when paused (the editor shows the frame under the playhead); while the user drags, the newest seek wins and older ones are dropped.
3. The clock: with sound, the sound is the clock; with no sound, a monotonic clock. A late frame is dropped and counted, never shown late.
4. The sound: a source trait that the app implements (the mix of the tracks with the edits comes later, from the editor package), and a WASAPI output stream that opens on the first play with sound. In tests a fake output takes the samples.
5. No work while paused or hidden: no decode, no draw, no timer.
6. A bench program with no window on the screen (`cargo run -p fn8-player --example bench`, or a test) that plays a clip into an off-screen or hidden GPUI target and prints the numbers of the table below. It needs the GPU: rule 8 of `GPUI.md` section 4.
7. `docs/research/gpui-player.md`: the numbers, the method, and your advice: is CPU decode enough for the editor at 2560 x 1440, or does the player need another decode path. Name the options and what each needs from the owner. Do not build another path.

Test clips: make them with the FFmpeg of `.dev` (a test pattern with motion, H.264 and AV1, 1600 x 900 and 2560 x 1440, 60 fps, 30 s) into `scratch/gpui/`. Never use a clip of the owner, and commit no clip.

## Acceptance (each is a test that fails when the limit is exceeded)

1. Decode pace, no GPU (`perf_` test, `#[ignore]`, run it): decode plus convert of the 1600 x 900, 60 fps H.264 clip at 1110 x 625 takes at most 8.0 ms for each frame on average.
2. Seek, no GPU: a seek to any time gives the frame of that time (compare with a frame-by-frame decode of the same clip, 20 times); 50 seeks in 1 s end on the frame of the last seek.
3. Clock, no GPU: with a fake sound clock that runs 2 % fast, the picture stays within 1 frame of the clock for 30 s, and the dropped frames are counted.
4. Idle, no GPU: a paused player decodes 0 frames in 5 s.
5. Memory (needs the GPU yes, `gpu_` test): 1,800 frames through the element leave at most 2 frames in the image atlas.

## Numbers to report (need the GPU yes; else "not measured")

For each clip (900p60 H.264, 900p60 AV1, 1440p60 H.264) and each area (1110 x 625 and 2200 x 1238): frames shown for each second, dropped frames in percent, CPU time for each second, GPU engine use of the process, private memory, and the time from a seek to the new frame. The method: `docs/research/cpui-spike.md` section 2. Say how busy the PC was.

## Your files

- `crates/fn8-player/**`
- `docs/research/gpui-player.md` (new file)

Read-only: everything else. `crates/fn8-app` belongs to WP-GP0: do not depend on it. The root `Cargo.toml` is the integrator's.

## Checks

Through `scripts/low.cmd`: `cargo fmt -p fn8-player --check`, `cargo clippy -p fn8-player --all-targets -- -D warnings`, `cargo test -p fn8-player`, and the `perf_` tests with `-- --ignored perf_`.

## Rules

1. `COMMON.md` and `GPUI.md` apply. Play no sound: the WASAPI output never opens in your runs (`FN8_ALLOW_AUDIO_RENDER` stays unset). No Direct3D video code. No visible window.
2. Final message: the format of `COMMON.md` section 5, the table of numbers, and what only the owner can judge (how smooth the picture looks, the sound).
