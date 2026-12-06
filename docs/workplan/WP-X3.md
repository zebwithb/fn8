# WP-X3: faster export, AMD export and the advanced settings in the export

Lane: Opus 5.5, thinking high (omp). Depends on: the contract commit "Contract: resolution, advanced mode" on master (`fn8_types::budget::{Resolution, OutputRule, capped_bitrate}`, `fn8_types::config::{ClipEncode, SizeRule, EncoderSpeed}`).

## Goal

The owner said (2026-12-06): "First implement 1080p60 option resize option for higher resolution, also higher quality limits -> which should be flagged advanced mode, an export queue, optimize export speeds and add support to amd using the most cost optimized option there is."

The owner then chose: a resolution setting `Auto / 720p / 1080p / 1440p / 4K` at the highest frame rate, never scaled up; Advanced mode with bigger size limits (100 MB, 500 MB, 1 GB, custom), no size limit (constant quality), manual bitrate and quality floor, and "encoding, gpu selection, and other advanced features premiere pro might implement?"; AMD through the cheapest route, the FFmpeg AMF encoders of the bundled LGPL build (the same VCN encoder that AMD ReLive uses).

You own `fn8-export`: make it faster, make it run on AMD, and give it the resolution and the advanced settings. WP-H1 does the recorder, WP-X4 the export queue in `fn8-ui`, WP-D10 the screens.

## Decisions of the integrator (binding)

### 1. Speed: measure first

1. Make 3 reference sources with the encoders of this PC (synthetic content with motion and fine detail, not a capture of the screen): 30 s 2560x1440 60 fps AV1 at 12.5 Mbps with a tracks file, and the same in H.264. Keep them in `scratch/` or a temp folder, never in git.
2. Reference exports: (a) Fit 20 MB, `Fluid`, no edits; (b) Fit 20 MB with 2 cuts, a 0.5x part, the 9:16 crop and 2 text items; (c) Fit 50 MB `Classic`; (d) `Original`; (e) Smooth on 5 s at 720p.
3. Measure the wall time of each 3 times on an idle GPU and record the median. Then profile where the time goes: open, decode, filters, the CPU path of the text, encode, each size retry, audio, mux. Write the table into `docs/research/export-speed.md` before you change code.
4. Then make it faster. You choose the methods; candidates: no size retry when the first encode can fit (a better first bitrate, or the guard of the recorder), an encoder preset per `EncoderSpeed` (the export of today uses which preset? measure p4, p5, p7 with VMAF), audio work on a second thread, fewer GPU to CPU copies for text frames, a keyframe copy when the source already fits the target and has no edits, two NVENC sessions on GOP chunks when the GPU has 2 encoders. Keep the quality: VMAF of each reference export at most 0.5 below its baseline at the same target (WP-Q2 has the VMAF method).
5. Target: the median of (a), (b) and (c) at least 30% faster each. If one cannot reach it, the profile table shows why. Write the before and after table into `docs/research/export-speed.md`.

### 2. AMD in the export

1. Today: NVDEC decode into CUDA frames, `crop` and `scale_cuda`, `*_nvenc`. CUDA does not exist on AMD.
2. Add a D3D11 path: `d3d11va` decode, crop and `scale_d3d11` (both in the bundled build), and the encoder of the vendor: `*_amf` on AMD. Text frames go through the CPU as today (download, blend, upload).
3. Test the D3D11 path on this NVIDIA PC with `*_nvenc` on D3D11 frames. Then only the encoder name differs on AMD. Measure the D3D11 path against the CUDA path. If D3D11 is as fast, one path for both vendors is allowed (fewer code paths); say which you chose and why.
4. The vendor comes from the adapter of the export (decision 4). AV1 that does not open falls back to H.264, as today. No encoder: `ExportError` with one short message.

### 3. Resolution and size rules in the export

1. `ExportJob` gets the settings that the export needs from `ClipEncode`: the output rule (resolution, frame rate, quality floor), the audio bitrate, the encoder speed and the GPU. You choose the shape (for example one field `encode: ClipEncode`). `plan_source` gives the same answers, so the prediction in the editor stays equal to the export.
2. Targets: today `Original` and `Fit { limit_bytes, max_height, max_fps }`. Add a fixed bitrate and a constant quality target (same meaning as `SizeRule::Bitrate` and `SizeRule::Quality`). A `Fit` above 50 MB uses `capped_bitrate`, so a 1 GB target gives a smaller file, not a 1 GB file.
3. A fixed resolution never scales up (`pick_output`).

### 4. GPU selection

`gpu` is a DXGI adapter description. Open the decoder, filters and encoder on that adapter (`d3d11va` device by adapter index; for the CUDA path, the CUDA device of the same adapter: match by LUID or PCI bus ID, not by index). Not present: the default adapter, one log line.

## Your files

- `crates/fn8-export/**`
- `docs/research/export-speed.md` (new)
- `crates/fn8-ui/src/real.rs` and `crates/fn8-ui/src/types.rs`: ONLY the lines that build an `ExportJob` or call `plan_source`, so the workspace compiles. Fill new fields from `Config::clip_encode()` or with defaults. WP-X4 changes the export flow in these files at the same time: keep your edits small; the integrator joins the two.
- `Cargo.lock`

Read-only: everything else, also `crates/fn8-types`, `crates/fn8-encode`, `crates/fn8`. Write a contract change request when you need a change there.

## Read first

1. `crates/fn8-export/src/lib.rs` (the API and the rules), `run.rs`, `reencode.rs`, `graph.rs`, `av.rs`, `plan.rs`, `smooth.rs`, `text.rs`.
2. `crates/fn8-types/src/budget.rs`, `config.rs` (`ClipEncode`, `SizeRule`), `edit.rs`.
3. `docs/research/1080p60-budget.md` (VMAF method, settings), `docs/research/smooth-motion.md`.
4. `crates/fn8-export/tests/gpu.rs`.

## Acceptance (each check fails when its limit is exceeded)

1. A `gpu_` speed test for (a), (b) and (c): each fails when its median wall time is above 70% of the baseline median in `docs/research/export-speed.md` (the baseline is a constant in the test, measured on this RTX 4070 without a game).
2. Every export with a size limit stays at or below the limit (the existing tests, plus 100 MB and 1 GB targets, which stay at or below `capped_bitrate`).
3. VMAF of (a), (b), (c) at most 0.5 below the baseline (a `gpu_` test or a documented script run; give the numbers).
4. The D3D11 path with `*_nvenc`: the GPU tests of today pass on it (cuts, speed, crop, text, track mix, size retry, cancel within 1 s, no temp files left).
5. Unit tests: `plan_source` for each new target, the resolution rule, the cap, and the vendor and encoder choice (NVIDIA, AMD, AMD without AV1, no encoder).
6. Cancel still stops within 1 s and deletes every temp file, also on the new paths.
7. Through `scripts/low.cmd`: `cargo fmt --all --check`; `cargo clippy -p fn8-export -p fn8-ui --all-targets -- -D warnings`; `cargo test -p fn8-export -p fn8-ui`; `cargo test -p fn8-export -- --ignored --test-threads=1`.

## Rules

1. COMMON.md applies. Note section 2 (desktop rules), 2.9 (`scripts/low.cmd`) and 3.7 (the repository is public).
2. GPU work only when no game runs: before each measurement or `gpu_` run, read the last lines of `%LOCALAPPDATA%\fn8\logs\fn8.log`. A `Buffer on` or `| ring` line from the last 60 s means a game records: wait. A game on the GPU makes the timings worthless, so redo a run that overlapped one. Never start or stop the owner's fn8.
3. Give counts and measured numbers in your report, not time estimates.

## Not in this package

The recorder (WP-H1), the queue (WP-X4), the screens (WP-D10, WP-U6), Intel QSV, a release. A test on a real AMD card.
