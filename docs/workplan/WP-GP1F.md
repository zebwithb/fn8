# WP-GP1F: the player writes each frame straight into the picture of GPUI

Lane: Opus 5.5, thinking low (omp). Depends on: WP-GP1 (merged).

## Goal

`docs/workplan/GPUI.md` has the owner's direction and the rules. GPUI 0.3.0 makes a picture only from an `image::Frame`. The player of WP-GP1 (`crates/fn8-player`) had no `image` crate, so each decoded frame goes through a PAM file in memory: 1 copy more and a swap of red and blue. WP-GP1 measured that cost: 1.0 ms for each frame at 1110 x 624 and 6.3 ms at 2200 x 1238. The main goal of fn8 is a low cost beside a game, so this cost goes away.

`image` (0.25, the version that GPUI builds, no default features) is in the root `[workspace.dependencies]` now.

## Change

1. The scaler of the player writes BGRA straight into the buffer of the frame that GPUI takes. No PAM step, no second copy, no channel swap after the scale.
2. Nothing else changes: the API, the clock, the seek and the drop rule stay as they are.
3. `docs/research/gpui-player.md`: add the numbers after the change next to the numbers before it (the same cases, the same method), and correct each sentence that the change makes wrong.

## Acceptance

1. All tests of the crate pass, also the `perf_` tests (`-- --ignored perf_`) and the hidden GPU test of the frames in the atlas.
2. A test fails when the picture of a frame has red and blue swapped or a wrong row (compare some pixels of a known test frame with the same frame decoded by the test in plain RGB).
3. The bench of the 2 cases with the highest cost before (1440p60 H.264 in 2200 x 1238, and 900p60 AV1 in 1110 x 625), in a hidden window: the CPU time for each second and the dropped frames, before and after. Report the numbers. If the CPU time did not go down, say so and say why.

## Your files

- `crates/fn8-player/**`
- `docs/research/gpui-player.md`

Read-only: everything else.

## Checks

Through `scripts/low.cmd`: `cargo fmt -p fn8-player --check`, `cargo clippy -p fn8-player --all-targets -- -D warnings` (also with `--features bench`), `cargo test -p fn8-player`, the `perf_` tests, the GPU test and the 2 bench runs.

## Rules

`COMMON.md` and `GPUI.md` apply. Play no sound. No Direct3D video code. GPU runs only in a hidden window, each under 60 s; read the driver log after each run. Test clips come from the FFmpeg of `.dev` into `scratch/gpui/`; never a clip of the owner. Final message: the format of `COMMON.md` section 5 with the table before and after.
