# WP-PF1: the recorder costs less while it buffers

Lane: Gemini 4 Neon, thought level high (agy). Depends on: `master` with the 3 audit reports. Runs at the same time as WP-PF2 (save path, `crates/fn8`) and WP-PF3 (`fn8-ui`, `ui/`, `fn8-export`).

## Goal

The owner said (2026-12-09): "wondering if we can get neon to improve our app, optimize it for speed, latency and have a low impact on running processes".

The FPS cost of a game is the main goal of fn8 (COMMON.md section 1). Your audit report is `docs/research/perf-audit-recorder.md`. Read it first. This package builds the safe fixes of that report and makes 2 experiments possible. It changes no default that the owner can see or hear.

## Your files

- `crates/fn8-ring/`
- `crates/fn8-encode/` (not `src/tap.rs`: WP-PF2 changes it for its finding 6). The default preset stays `p5` (decision 6).
- `crates/fn8-capture/`
- `crates/fn8-audio/`
- `crates/fn8-media/src/tracks.rs` and the tests of `crates/fn8-media` that cover it
- `crates/fn8/tests/tracks.rs` only if a test there must follow the new `TrackRing` (no file of `crates/fn8/src`)

All other paths are read-only. `crates/fn8/src`, `crates/fn8-media/src/{loudness,balance,limiter,mux,aac}.rs` belong to WP-PF2.

## Decisions of the integrator

They are fixed. If one cannot hold, stop and write why.

1. Finding 8 (audio packets with no keyframe): the ring must never grow without a limit. While no video keyframe exists, `push_audio` keeps at most the newest 2 s of audio. GOP eviction removes audio in `O(evicted)`. Add the test of the report (10 minutes of audio with no video, `stats().bytes` stays small) and keep the proptest suite green.
2. Finding 4 (pacer): replace `std::thread::sleep` with a high-resolution waitable timer (`CREATE_WAITABLE_TIMER_HIGH_RESOLUTION`) and a stop event. Do not call `timeBeginPeriod`. Move `Pacer` out of the shared lock, and drop a replaced `CapturedFrame` after the unlock. If the timer cannot be created, fall back to the sleep and log it once.
3. Finding 9: skip `get_frame` and the video processor blit on a tick when the budget guard will hold the frame. Keep the counts of `PipelineStats` the same.
4. Finding 7: a silent block in `TrackRing` stores a count of frames, not zero samples. The tracks file, `Balance` and each clip must give the same bytes as before for the same input. Prove it with a test.
5. Finding 6, parts 2 and 3 only: `add_samples` on contiguous slices, and the process scan (`CreateToolhelp32Snapshot`, every 5 s) off the audio thread, on a background thread. Do NOT change the WASAPI buffer size, the wait loop or the emit step (part 1): it can lose audio, and it waits for a measured A/B.
6. Experiments, defaults unchanged:
   1. Finding 1: `CaptureOptions` gets the ratio of `MinUpdateInterval` to the frame interval. The default stays 1/2. `examples/spike.rs` gets a flag for it.
   2. Finding 3: the D3D11 device gets an optional GPU thread priority (`IDXGIDevice::SetGPUThreadPriority`). The default stays 0 (no call). `examples/spike.rs` gets a flag for it. Do NOT run it on the GPU with a value other than 0: the integrator runs that A/B later.
   3. Finding 2: make `p1` to `p7` reachable for a test (a test-only or example-only way is fine). The default preset stays `p5`. Measure, with the existing GPU tests and fixtures, the encode time (mean and p95) and the picture quality (VMAF, as in `docs/research/1080p60-budget.md`) of `p3`, `p4` and `p5` at 20 MB / 30 s for `h264_nvenc` and `av1_nvenc`. Put the table in your final message. The owner chooses after the FPS A/B.
7. Finding 5 (the live AAC coder) is NOT in this package. The owner listens to examples first.

## Rules

- COMMON.md applies. Note section 2 (desktop rules: no window, no sound, no microphone, live capture only with `FN8_ALLOW_LIVE_CAPTURE=1` and at most 15 s) and section 3.7 (public repo: no user name, home path, email, host name, and no list of programs or games of this PC).
- A game may run on this PC. Start each build and test with `scripts/low.cmd`.
- GPU runs: short (under 60 s each), only with code paths that exist today plus decision 3. No new texture sizes. After your first GPU run, read the System log for `nvlddmkm` events of the last hour (COMMON.md 2.10). If one appears, stop all GPU runs and report.

## Checks

1. `cargo fmt`, `cargo clippy --all-targets -- -D warnings` and `cargo test` for each crate you changed.
2. The `gpu_` tests of `fn8-encode` and `fn8-capture` that cover the pipeline and the budget guard (`--ignored --test-threads=1`).
3. Before and after numbers: `examples/spike.rs --seconds 10 --stats-json` on the live monitor with `FN8_ALLOW_LIVE_CAPTURE=1` (ticks missed, encode ms mean and max, frames held). Delete the clip file after the check.
4. `crates/fn8-ring/examples/bench_push.rs` before and after.

Final message: COMMON.md section 5. Last line `WP-PF1 DONE branch=<branch> head=<short sha>`.
