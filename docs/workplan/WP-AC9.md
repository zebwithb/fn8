# WP-AC9: the region tap of the video pipeline (`fn8-encode`)

Lane: Opus 5.5, thinking high (omp). Depends on: WP-AC5 (`fn8_capture::RegionReader`, on master). Runs at the same time as WP-AC6 (the library) and WP-AC4 (measurement). They do not touch your files.

## Goal

The owner asked (2026-12-07): "new feature: auto-clipping, how do existing  software implement it and how can we make it better?" The feature is `Highlights` (`design/v2/spec.md` section 20): fn8 finds the kills and the deaths of the player in the kill feed of its own recording, and saves a clip by itself. The detector (`fn8-highlights`, on master) takes a BGRA picture of the kill feed region 2 times each second.

Today no picture leaves the GPU in the recorder: the thread `fn8-video` (`crates/fn8-encode/src/pipeline.rs`) takes the newest captured frame at each tick, converts it, and gives the frame back. WP-AC5 built the reader that copies a rectangle of a frame into memory with no wait. You put that reader into the video thread as a tap: an optional part that gives the pictures of a rectangle to another thread. The recorder package (WP-AC7) uses it for the kill feed. The tap knows nothing about games or highlights.

A low FPS cost is the main goal of fn8. The video thread makes each frame of each clip, so the tap must never make it wait.

## The owner's yes, and its limit (binding)

The owner (form, 2026-12-07): "Yes. fn8 may read this part of the picture." The yes covers a plain copy of a small rectangle to memory, 2 times each second. It is the reader of WP-AC5 (`CopySubresourceRegion` into a staging texture, and `Map`). The tap makes no other new GPU call: no video processor, no shader, no scale, no NV12 texture. If you need one, stop and report it: it needs a new yes of the owner (`docs/workplan/COMMON.md` 2.10).

## What to build

In `crates/fn8-encode/src/pipeline.rs` (a new file of the crate for the tap type is fine):

1. **A handle that lives longer than a pipeline.** The recorder makes the tap one time and gives it to each pipeline that it starts (a new pipeline comes after a change of the window, a lost device, a restart of the buffer). The receiver of the pictures stays the same.
2. **The rectangle.** The caller gives a function from the size of the frame content to the rectangle (`fn8_capture::Rect`), or to "no rectangle" for a size that it does not read. The tap calls it when the content size changes. `fn8-encode` gets no dependency on `fn8-highlights`.
3. **The copy.** While the tap is on, one time in each interval that the caller gives (0.5 s for the kill feed), on a tick that has a new frame, the video thread queues the copy of the rectangle of that frame before the frame goes back to the capture pool.
4. **The read.** At each later tick the video thread asks the reader with no wait. A picture that is ready goes to the receiver, with the time of the tick whose packet shows that frame (`tick.time`: the clock of the packets in the ring, so the recorder can cut a clip at that time).
5. **A still picture.** Windows delivers no new frame while the screen does not change, and the pipeline repeats its last frame. The receiver must still get 2 samples each second, else a clip whose wait ends on a still picture comes late. So when a sample is due and no new frame came since the last sample, the tap sends "the same picture again" with the time of the tick, and no bytes.
6. **A size that the caller does not read.** When the function gives no rectangle, the tap makes no copy, and it tells the receiver the content size one time for each change of the size.
7. **No wait, no allocation.** The handover never blocks the video thread and allocates nothing in the steady state (the buffers go back and forth). If the receiver did not take the last sample, the new sample replaces it, and a counter counts it.
8. **Off costs nothing.** On and off need no new pipeline. While the tap is off, or a pipeline has no tap, the video thread does 1 atomic load for each tick and no GPU call for it.
9. **Errors never stop the video.** A reader error skips that sample, counts, and writes at most 1 log line in 10 s. The next interval tries again.
10. **Counters** for the tests and for the recorder: copies, pictures, repeats, replaced samples, errors, and the longest time of one copy call and of one read call on the video thread.
11. The synthetic source (`VideoPipeline::start_synthetic`) has the tap too: the tests use it.

A proposal for the API (keep the meaning, choose better names if you find them). Write the final API into the doc comment of `crates/fn8-encode/src/lib.rs`: it is the contract for the recorder package. Each existing caller of `VideoPipeline::start` and `start_synthetic` must compile with no change.

```
RegionTap::new(interval: Ticks, region: impl Fn(u32, u32) -> Option<Rect> + Send + Sync + 'static) -> (RegionTap, TapReceiver)
tap.set_on(bool)            tap.stats() -> TapStats
VideoPipeline::start_with_tap(device, target, cursor, settings, sink, &RegionTap)      // and the synthetic variant
TapReceiver::recv_timeout(Duration) -> Option<TapSample>
TapSample::Picture { bgra, width, height, stride, time }    // the buffer goes back to the tap when the receiver is done
TapSample::Repeat { time }                                  // item 5
TapSample::NoRegion { width, height, time }                 // item 6
```

## Before each GPU run (binding)

1. Check that no game records: the last line of `%LOCALAPPDATA%\fn8\logs\fn8.log` that names the buffer must say that fn8 waits for a game, or that the buffer is off. If a game records, do not run a GPU test. Work on the code, and try again later. Never start, stop or change the installed fn8.
2. After the first run of your first GPU test, read the System log before any other GPU run:
   `powershell -NoProfile -Command "Get-WinEvent -FilterHashtable @{LogName='System'; ProviderName='nvlddmkm'; StartTime=(Get-Date).AddHours(-1)} -ErrorAction SilentlyContinue | Select TimeCreated, Id, Message"`
3. An `nvlddmkm` event after your run: stop all GPU runs at once, and end with `WP-AC9 BLOCKED` and the event. Do not try a second time.
4. Each GPU run is shorter than 60 s, except test 6 (70 s). Each GPU test is `#[ignore]`, and its name starts with `gpu_`. Run only your own GPU tests.

## Tests (each limit is a test that fails over the limit)

Tests with no GPU (they run in `cargo test -p fn8-encode`):

1. The schedule as a pure function or a small state machine: with ticks at 60 each second, a copy comes one time in each 0.5 s and only on a tick with a new frame. With no new frame for 3 s, a repeat comes 2 times each second. Off gives nothing.
2. The handover: the receiver that is slow gets the newest sample, the counter of the replaced samples is right, and no call blocks (a test with a receiver that never reads).

GPU tests in a new file `crates/fn8-encode/tests/gpu_tap.rs`, with the synthetic source and a sink that keeps the packet times:

3. **Rate, size and time.** 10 s at 1920x1080 and 60 frames each second, with the rectangle 614x378 at (1305, 75): 19 to 21 pictures arrive, each is 614x378, the times rise, and each time is the time of a packet of the sink.
4. **The right pixels.** A picture is equal to the same rectangle of the frame that its packet shows, byte for byte, for a synthetic mode whose frames you can compute or read back. If no mode permits it, say so, and compare 2 rectangles of one frame that overlap.
5. **On and off, and a new pipeline.** Off: 0 samples in 3 s. On again: the first picture comes in 1 s or less. A second pipeline with the same tap gives its pictures to the same receiver. A function that gives no rectangle gives 1 `NoRegion` and no copy.
6. **The cost on the video thread.** 60 s at 2560x1440 and 60 frames each second with the rectangle 819x504, one run with the tap on and one run with no tap. Limits: the longest copy call is 2 ms or less and the longest read call is 4 ms or less, `ticks_missed` with the tap is at most 2 more than with no tap, and the mean encode time differs by 5% or less. Print each number.
7. `cargo fmt -p fn8-encode`, `cargo clippy -p fn8-encode --all-targets -- -D warnings`, `cargo test -p fn8-encode`, `cargo test -p fn8-encode --test gpu_tap -- --ignored`, and `cargo check -p fn8 -p fn8-bench --all-targets` (the callers compile with no change).

A synthetic frame is easy to compress, so test 6 is a proxy for a game: say so in your report. The FPS cost in a game is not in this package.

## Deliver

1. The tap, its tests, and the API in the doc comment of `lib.rs`.
2. Your final message: the API, each test count, the numbers of test 6, the result of the System log check after the first GPU run and after the last GPU run, and the open points for the recorder package.

## Your files

- `crates/fn8-encode/src/**`, `crates/fn8-encode/tests/gpu_tap.rs` (new), `crates/fn8-encode/Cargo.toml`, `Cargo.lock`.

Read-only: everything else. This includes `crates/fn8-capture` (the reader of WP-AC5 is on master: if it has a fault, report it and do not change it).

## Rules

1. COMMON.md applies. Each `unsafe` block has a `// SAFETY:` comment.
2. Do not capture the real screen: the tests use the synthetic source.
3. Run each build and each test through `scripts/low.cmd`: the owner may play.
4. Give counts in your report, not time estimates. Mark each limit that you measured only on a proxy as proxy.

## Not in this package

The detector and its thread, the save of a clip, the settings, the state in `Status`, the FPS test with a game load.
