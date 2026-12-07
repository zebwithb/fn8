# WP-AC5: read a region of the captured frame into memory (`fn8-capture`)

Lane: Opus 5.5, thinking high (omp). Depends on: `fn8-capture` (WP-V1). Runs at the same time as WP-AC6 (the library) and WP-AC4 (measurement). They do not touch your files.

## Goal

The owner asked (2026-12-07): "new feature: auto-clipping, how do existing  software implement it and how can we make it better?" The feature is `Highlights` (`design/v2/spec.md` section 20). fn8 finds the kills and the deaths of the player in the kill feed of its own recording (`docs/research/auto-clip-detector.md`). The crate `fn8-highlights` (on master) takes a BGRA picture of the kill feed region 2 times each second.

Today no frame leaves the GPU in the recorder. This package builds the one new GPU step: a copy of a small rectangle of the captured BGRA frame into memory. A later package calls it from the recorder.

## The owner's yes, and its limit (binding)

The owner (form, 2026-12-07): "Yes. fn8 may read this part of the picture." The form said what the step is: fn8 copies this small part of the picture from the graphics card to memory, 2 times each second, as a plain copy, with no video processor.

The yes covers exactly this:

1. `CopySubresourceRegion` from the captured BGRA texture into a staging texture of the same format (BGRA, 8 bits).
2. `Map` of that staging texture for reading, and a copy of its bytes.

It does not cover: a video processor, a shader, a scale or a colour conversion on the GPU, an NV12 texture, a render target, a compute step. If you need one of them, stop and report it: it needs a new yes of the owner (`docs/workplan/COMMON.md` 2.10).

Background: on 2026-12-06 a test of another new GPU path reset the display driver (System log, source `nvlddmkm`, event 153). A driver reset can make the screens of the owner black for a moment. It counts as a visible change of the desktop.

## What to build

`crates/fn8-capture/src/region.rs`: a reader that never waits for the GPU on the thread that calls it.

1. **Copy:** queue the copy of a rectangle of a BGRA texture into the staging texture, with the capture time of the frame. This call returns at once. The staging texture has the size of the rectangle. A rectangle of another size makes a new staging texture.
2. **Read:** map the staging texture with `D3D11_MAP_FLAG_DO_NOT_WAIT`. If the GPU has not finished the copy, the call says "not ready", and the caller tries again at its next frame. If it has: copy the rows into a buffer that the caller owns and reuses, and give the width, the height, the row stride and the capture time of the copy.
3. One picture at a time: a new copy while a picture waits replaces that picture.
4. Errors, never a panic: a rectangle that is empty or not inside the texture, a texture that is not BGRA with 8 bits, a lost device. After an error the reader can be used again.
5. Use the device lock as the other code of this crate does (`GpuDevice::lock`): the capture callback and the encoder use the same device from other threads.
6. The reader knows nothing about games or highlights. The caller gives the rectangle.

A proposal for the API (keep the meaning, choose better names if you find them). Write the final API into the doc comment of `crates/fn8-capture/src/lib.rs`: it is the contract for the recorder package.

```
RegionReader::new(device: &GpuDevice) -> RegionReader
reader.copy(texture: &ID3D11Texture2D, rect: Rect, time: Ticks) -> Result<(), CaptureError>
reader.read(picture: &mut RegionPicture) -> Result<bool, CaptureError>      // true: `picture` holds the last copy
RegionPicture { bgra: Vec<u8>, width: u32, height: u32, stride: usize, time: Ticks }
```

`Rect` is the type of `convert.rs`. The sizes that the recorder will use: 614x378 at (1305, 75) of 1920x1080, and 819x504 at (1740, 100) of 2560x1440.

## Before each GPU run (binding)

1. Check that no game records: the last line of `%LOCALAPPDATA%\fn8\logs\fn8.log` that names the buffer must say that fn8 waits for a game, or that the buffer is off. If a game records, do not run a GPU test. Work on the code, and try again later. Never start, stop or change the installed fn8.
2. The first run of the new path is ONE short test. Then read the System log before any other GPU run:
   `powershell -NoProfile -Command "Get-WinEvent -FilterHashtable @{LogName='System'; ProviderName='nvlddmkm'; StartTime=(Get-Date).AddHours(-1)} -ErrorAction SilentlyContinue | Select TimeCreated, Id, Message"`
3. An `nvlddmkm` event after your run: stop all GPU runs at once, and end with `WP-AC5 BLOCKED` and the event. Do not try a second time.
4. Each GPU run is shorter than 60 s (COMMON.md 2.7). Each GPU test is `#[ignore]`, and its name starts with `gpu_`.

## Tests (each limit is a test that fails over the limit)

In a new file `crates/fn8-capture/tests/gpu_region.rs`:

1. **Exact pixels.** A BGRA texture in which each pixel holds its own x and y. The picture of the reader is equal to the same rectangle of the texture, byte for byte, for: 614x378 at (1305, 75) of 1920x1080, 819x504 at (1740, 100) of 2560x1440, a rectangle of 1x1, and a rectangle that ends at the right and the bottom edge. The stride of the picture is used, not `width * 4`.
2. **The time.** The picture has the capture time of its copy. A second copy before a read gives the second picture and the second time.
3. **A new size.** A copy of 614x378, then a copy of 819x504 from a larger texture: both pictures are right.
4. **Errors.** An empty rectangle, a rectangle outside the texture, and a texture of another format each give an error, and the next good copy works.
5. **No wait.** 200 rounds at 60 rounds each second with a copy in each round and a read in the next round, with a texture of 2560x1440 and the rectangle of 819x504. Limits: one `copy` call takes 0.2 ms or less as the median and 2 ms or less as the largest value. One `read` call that gives a picture takes 1.0 ms or less as the median and 4 ms or less as the largest value. Print the numbers.
6. **The GPU time of the pipeline.** Measure the GPU time of the NV12 blit as the test `gpu_blit_timing` of `tests/gpu.rs` does (2560x1440 to 1600x900, and 1920x1080 to 1920x1080), with no region read and with a region copy of the same source frame 2 times each second at 60 blits each second. Limit: the mean GPU time for each blit with the region read is at most 0.05 ms more than without it. Print both numbers. If the method of `gpu_blit_timing` cannot show the cost of the copy, say so and give the best measure that you find.
7. `cargo fmt -p fn8-capture`, `cargo clippy -p fn8-capture --all-targets -- -D warnings`, `cargo test -p fn8-capture`, and `cargo test -p fn8-capture -- --ignored gpu_region` (only your tests: the other GPU tests of the crate belong to the integrator).

The test of the FPS cost in a game is not in this package. The recorder package measures it with `fn8-bench`.

## Deliver

1. The reader, its tests, and the API in the doc comment of `lib.rs`.
2. Your final message: the API, each test count, the numbers of tests 5 and 6, the bytes for each second that the recorder reads at 1080p, 1440p and 2160p with 2 reads each second, the result of the System log check after the first run and after the last run, and the open points for the recorder package (which thread calls `copy` and `read`, and when).

## Your files

- `crates/fn8-capture/src/region.rs` (new), `crates/fn8-capture/tests/gpu_region.rs` (new).
- `crates/fn8-capture/src/lib.rs`: the `mod` line, the `pub use` line and the lines of the doc comment for the reader. No other change.
- `crates/fn8-capture/Cargo.toml`: features of the `windows` crate, only if the reader needs one. `Cargo.lock`.

Read-only: everything else. Another package of another work lane can change other files of `crates/fn8-capture` at the same time, so keep your change of `lib.rs` to these lines.

## Rules

1. COMMON.md applies. Each `unsafe` block has a `// SAFETY:` comment.
2. Do not capture the real screen: the tests use textures that the test makes, or `SyntheticSource`.
3. Run each build and each test through `scripts/low.cmd`: the owner may play.
4. Give counts in your report, not time estimates.

## Not in this package

The call from the recorder, the detector thread, the save of a clip, the settings, the FPS test with a game load, a scale of the picture on the GPU.
