# WP-H1: AMD GPUs and the advanced settings in the recorder

Lane: Opus 5.5, thinking high (omp). Depends on: the contract commit "Contract: resolution, advanced mode" on master (`fn8_types::budget::{Resolution, OutputRule, capped_bitrate}`, `fn8_types::config::{AdvancedConfig, SizeMode, EncoderSpeed, ClipEncode, SizeRule, Config::clip_encode}`).

## Goal

The owner said (2026-12-06): "First implement 1080p60 option resize option for higher resolution, also higher quality limits -> which should be flagged advanced mode, an export queue, optimize export speeds and add support to amd using the most cost optimized option there is."

The owner then chose (2026-12-06):

1. Resolution: a setting `Auto / 720p / 1080p / 1440p / 4K`, always at the highest frame rate (60 fps by default). A larger screen scales down. fn8 never scales up.
2. Advanced mode unlocks: bigger size limits (100 MB, 500 MB, 1 GB, custom), no size limit (constant quality), manual bitrate and quality floor, and "encoding, gpu selection, and other advanced features premiere pro might implement?".
3. AMD: the cheapest route. The owner asked: "nvidia has the driver's shadow play to treasure advantage of, does amd have similar 'cheap' and efficient tech?" Yes: AMD ReLive (Adrenalin "Record & Stream") uses the VCN hardware encoder through AMF. fn8 uses the same encoder through the FFmpeg AMF encoders (`h264_amf`, `av1_amf`) that the bundled LGPL FFmpeg build already has. No new SDK, no new license, no new download.

You do the recorder part of all three: AMD encoding, the resolution and every advanced setting in the recorder. WP-X3 does the export, WP-X4 the export queue, WP-D10 the screens.

FPS cost stays the main goal (COMMON.md 1.1). On NVIDIA, the default settings must give the same encoder, the same options and the same clips as today.

## Facts (sources read 2026-12-06)

- AMD encode support by VCN version (https://github.com/GPUOpen-LibrariesAndSDKs/AMF/wiki/GPU-and-APU-HW-Features-and-Support): VCN 2.0 (RX 5000) and VCN 3.0 (RX 6600 and up) encode H.264 and HEVC, no AV1. VCN 4.0 (RX 7000) and VCN 5.0 (RX 9000) also encode AV1. RX 6300 to 6500 (Navi24) are decode only: no encoder at all. Ryzen APUs have VCN 2.0 to 4.0.
- AMD: "AV1 Encoding" on RDNA 3 and RDNA 4 only (https://www.amd.com/en/products/software/adrenalin/video-streaming.html).
- The capture (Windows Graphics Capture, D3D11) and the D3D11 video processor do not depend on the GPU vendor. Only the encoder changes.

## Decisions of the integrator (binding)

1. **Settings.** The recorder reads the encode settings only through `Config::clip_encode()`. With Advanced off it gives the behavior of today (tested in `fn8-types`). `RunSettings` keeps one `ClipEncode` instead of loose fields, and a change of any field restarts the buffer, as `profile` does today.
2. **Encoder choice.** The vendor of the D3D11 adapter decides: NVIDIA (0x10DE) uses `*_nvenc`, AMD (0x1002) uses `*_amf`. Any other vendor, or a GPU without an encoder (Navi24): the buffer does not start and `Status` shows one short error (for example `No video encoder on this GPU`), and fn8 keeps running. AV1 that does not open falls back to H.264 with the `(no AV1)` mark, as on NVIDIA today. Intel (QSV) is not in this package: keep the vendor table so that it is one more row later.
3. **Encoder abstraction.** One FFmpeg encoder type for both vendors (rename `NvencEncoder` to a vendor-neutral name; migrate every caller, no alias). The pool of D3D11 NV12 frames, the `d3d11va` device and the token bucket (`BudgetGuard`) stay shared. Check that `*_amf` accepts `AV_PIX_FMT_D3D11` frames from the same pool. If it needs another frame setup, write it and say why.
4. **Size rule in the encoder.**
   - `SizeRule::Limit(bytes)`: the budget bitrate of today, then `budget::capped_bitrate` at the chosen output format. `BudgetGuard` on, as today.
   - `SizeRule::Bitrate(bps)`: that bitrate, VBR with max rate = bitrate. `BudgetGuard` on with that bitrate, so the ring memory stays bounded.
   - `SizeRule::Quality(q)`: constant quality, no bitrate target, `BudgetGuard` off. Map `q` (1 to 100, 100 = best) to the quantizer of each encoder with one documented table per encoder (NVENC: `-rc vbr -cq`; AMF: the quality-VBR or CQP mode of `*_amf`; choose and document). Put a hard ceiling on the bitrate (`max_rate`) of 2x `MAX_BITS_PER_PIXEL` of the output, so a noise frame cannot fill the memory.
5. **Output format.** `budget::pick_output` with `ClipEncode::rule`. For `Quality`, pass `u32::MAX` as the bitrate (doc of `pick_output`). `below_quality_floor` reaches `Status` as today.
6. **Encoder speed.** `EncoderSpeed::Balanced` = the presets of today. NVENC: `Fast` p3, `Quality` p7 (document the presets). AMF: the `quality` option `speed`, `balanced`, `quality`. Measure the encode time per frame of each speed on NVIDIA with the synthetic source and write the table into `docs/PLAN.md` section 5.4.
7. **GPU selection.** `ClipEncode::gpu` is a DXGI adapter description. When it names a present adapter, the D3D11 device, the capture frame pool and the encoder use that adapter. When it is absent or not present, use the adapter of the game monitor (today), and log it once. Find out if Windows Graphics Capture delivers frames of a window on another adapter to a frame pool of the chosen device. If it does not, use the adapter of the game and set a status note. Give `fn8-capture` a public `adapters() -> Vec<AdapterInfo>` (description, vendor ID, LUID, dedicated memory) for the GPU list of the UI (WP-U6 uses it).
8. **Frame rate.** `ClipEncode::rule.max_fps` up to 240 (Advanced). The pacer and the ring must work at 120 and 144 fps. Test with the synthetic source.
9. **Audio bitrate.** `ClipEncode::audio_bitrate` sets the AAC bitrate of the clip (and the budget). Keep the tracks file as today.
10. **Self-test for an AMD friend.** No AMD PC is available to the integrator. Add `fn8.exe --self-test`: console only, no window, no tray, no sound, no capture of the screen (synthetic source), no microphone. It lists the adapters, then on the default adapter encodes 3 s of 1080p60 with each codec the GPU offers, at `Fast` and `Balanced`, into a temp folder, checks each file (duration, frame count, codec, constant frame rate) with `fn8-media`, deletes the files, prints a short report (adapter, vendor, encoder, ms per frame, bytes, pass or fail) and exits with 0 only when all pass. The owner sends this command to a friend with an AMD card. Document it in `docs/install.md` (one short section).

## Your files

- `crates/fn8-encode/**`, `crates/fn8-capture/**`, `crates/fn8/**`
- `docs/PLAN.md` (sections 5.4 and the encoder rows), `docs/install.md` (the self-test section)
- `Cargo.lock`

Read-only: everything else, also `crates/fn8-types`, `crates/fn8-export`, `crates/fn8-ui` and `ui/`. WP-X3 and WP-X4 work in the export and the UI at the same time. If you need a change in `fn8-types` (for example a field in `ipc::Status`), write a contract change request and work without it.

## Read first

1. `crates/fn8-types/src/budget.rs` and `config.rs` (the contract), `docs/research/1080p60-budget.md`.
2. `crates/fn8-encode/src/lib.rs`, `nvenc.rs`, `pipeline.rs`, `settings.rs`, `budget.rs`.
3. `crates/fn8/src/settings.rs`, `recorder.rs`, `save.rs`, `app.rs` (status).
4. `crates/fn8-capture/src/lib.rs` (the `GpuDevice` creation).
5. `docs/PLAN.md` section 5.

## Acceptance (each check fails when its limit is exceeded)

1. Unit tests: the vendor table (NVIDIA, AMD, other, no encoder); the encoder options for each vendor, codec, speed and size rule; the quality table (monotonic: a higher `q` never gives a higher quantizer); `RunSettings` from `clip_encode()` for Advanced off and on.
2. NVIDIA unchanged: a test that the encoder options of the default config are byte-equal to the options of today (write the list of today into the test before you change the code).
3. `gpu_` tests on NVIDIA with the synthetic source (each under 60 s):
   - `Limit` with 1,000,000,000 bytes and 30 s: the video bytes of the clip window are at most `capped_bitrate` x (seconds + 1) / 8.
   - `Bitrate` 20 Mbps: the measured bitrate is within 10% of the target.
   - `Quality` 80 and 40: both files play, and the 80 file is larger.
   - `1080p` from a 2560x1440 source: the stream is 1920x1080 at 60 fps. `1440p` from a 1920x1080 source: 1920x1080 (no upscale).
   - 120 fps: the clip has 120 fps constant frame rate.
   - A present adapter by description, and a name that does not exist: both record.
4. `fn8.exe --self-test` on this PC: exit 0, report in your final message.
5. A test that a vendor without an encoder gives the status error and that fn8 keeps running (simulate the vendor; no AMD hardware here).
6. The release CPU measurement stays inside its limit: `cargo test -p fn8 --release --test tracks -- --ignored --nocapture measure_`.
7. Through `scripts/low.cmd`: `cargo fmt --all --check`; `cargo clippy -p fn8-encode -p fn8-capture -p fn8 --all-targets -- -D warnings`; `cargo test -p fn8-encode -p fn8-capture -p fn8`; the `gpu_` tests of these crates with `--test-threads=1`.

## Rules

1. COMMON.md applies. Note section 2 (desktop rules), 2.9 (`scripts/low.cmd`) and 3.7 (the repository is public).
2. GPU tests only when no game runs: before each `gpu_` run, read the last lines of `%LOCALAPPDATA%\fn8\logs\fn8.log`. A `Buffer on` or `| ring` line from the last 60 s means a game records: wait and try again later. Never start or stop the owner's fn8.
3. No live screen capture unless `FN8_ALLOW_LIVE_CAPTURE=1` for that command (COMMON.md 2.3). Use the synthetic source.
4. Give counts and measured numbers in your report, not time estimates.

## Not in this package

The export (WP-X3), the queue (WP-X4), the screens (WP-D10, WP-U6), Intel QSV, HEVC, a release. Tests on a real AMD card: only the owner's friend can run `--self-test`.
