# WP-V1: capture and NVENC encode (milestone M0, critical path)

Lane: Opus 5.5, thinking high (omp). Wave 1. Depends on: nothing.

## Goal

Build the video half of the recorder: Windows.Graphics.Capture (WGC), frame pacing, `ID3D11VideoProcessor` conversion to NV12 and `h264_nvenc` through FFmpeg with D3D11 hardware frames, without a copy to the CPU. This path decides the FPS cost, which is the owner's main goal.

## Your files

- `crates/fn8-capture/**`
- `crates/fn8-encode/**` (including `examples/spike.rs`)

## Read first

1. `docs/PLAN.md` sections 5.2 to 5.4.
2. `docs/research/capture-encode.md` (API names, traps, prior art).
3. `docs/dev-setup.md` (FFmpeg 8.1.3 LGPL, `.dev`, the test runner).
4. The API in `crates/fn8-capture/src/lib.rs` and `crates/fn8-encode/src/lib.rs`, and `fn8_types::{media, budget, time}`.

## Deliver

The API in both `lib.rs` files, with these settings for the encoder: `rc=vbr`, `b` = `maxrate` = target, `bufsize` = target x 1 s, `g` = fps, `forced-idr=1`, `bf=0`, `preset=p5`, `tune=hq`, `profile=high`, `spatial-aq=0`, `temporal-aq=0`, `rc-lookahead=0`, `multipass=disabled`, BT.709 limited range tagged on the stream.

Known traps (from Backsight's notes, verify each):

1. FFmpeg 8.1 `nvenc.c` does not lock the D3D11 device. Wrap `avcodec_send_frame` and `avcodec_receive_packet` in `ID3D11Multithread::Enter` and `Leave`.
2. Set the hardware frame pool `initial_pool_size = 0`.
3. `rsmpeg` 0.18 `AVCodecContext::open(Some(dict))` frees the options twice when it fails. Call `avcodec_open2` directly.
4. A forced keyframe needs `forced-idr=1`, or it is not marked as a keyframe.
5. Guard `IsBorderRequired` and `MinUpdateInterval` with `ApiInformation::IsPropertyPresent`.

The dev-setup probe measured the first NVENC open at 356 ms on this PC (not the 6 to 10 s that Backsight reported). Open the encoder once at start anyway.

## Acceptance (tests that fail when a limit is exceeded)

1. Unit tests: pacer decisions (new, repeat, drop) for frame times at 30, 144 and 300 FPS. Letterbox rectangles for 16:9, 16:10 and 21:9 sources.
2. `gpu_synthetic_encode`: `SyntheticSource` -> converter -> NVENC, 1600 x 900, 60 fps, 4,938,666 bps, 600 frames. Fails unless: the first packet is a keyframe, a keyframe comes every 60 frames, pts are strictly increasing by 1, and `stream_info().extradata` is not empty.
3. `gpu_noise_budget`: noise mode, 1800 frames (30 s at 60 fps), at 4,938,666 bps and again at 12,538,666 bps. Fails if the sum of packet bytes is above `bitrate x 30 / 8 + bitrate / 8`.
4. The spike: `cargo run -p fn8-encode --example spike -- --seconds 10 --out scratch/spike.mp4 --synthetic` writes an MP4. `.dev` `ffprobe` reports h264 High, 60 fps, a GOP of 60. Live mode (without `--synthetic`) refuses to run unless `FN8_ALLOW_LIVE_CAPTURE=1`.
5. A timing report in your final message: NVENC open time, mean and 95th percentile encode time per frame, and the GPU time of one `VideoProcessorBlt` for 2560 x 1440 -> 1600 x 900 and 1920 x 1080 -> 1920 x 1080 (D3D11 timestamp queries).

## Owner tests (not yours to run)

The PresentMon A/B test (`scripts/perf-ab.ps1`, WP-T1) needs live capture in a real game. The owner runs it after this WP merges.
