# Performance Audit: Save Latency and Background Work

Date: 2026-12-09
Scope: Time from F8 press to clip on disk and clipboard, plus all background work while a game runs.
Crates audited: `fn8`, `fn8-media`, `fn8-input`, `fn8-games`, `fn8-shell`, `fn8-ipc`, `fn8-highlights`, `fn8-update`, `fn8-library`, and their direct interfaces in `fn8-ring` and `fn8-encode`.
Method: Read-only audit of code at commit `89def43` and measured numbers in `docs/workplan/wave1-review.md`, `docs/research/clip-sound-balance.md`, and `docs/research/auto-clip-detector-overwatch.md`.

## End-to-End F8 Save Path Summary

When the user presses F8 during a game, the path runs in this order:

1. `fn8-hotkey` (`crates/fn8-input/src/raw_input.rs:471-476`) receives `WM_INPUT`, records `qpc_now()`, and sends the press to `fn8-wake`.
2. `fn8-wake` (`crates/fn8/src/app.rs:2744-2790`) forwards the event and signals the Win32 wake event of the main thread.
3. The main thread (`crates/fn8/src/app.rs:2324-2333`) submits a `SaveJob` to `Saver` (`crates/fn8/src/saver.rs:149-158`). If an automatic highlight (`AutoJob`) is running, F8 waits in the queue (`PressStart::AfterAuto`).
4. `fn8-save` (`crates/fn8/src/save.rs:236-263`) waits up to 1 s for one video packet at or after the F8 timestamp (typically 1 frame: 16.7 ms at 60 fps).
5. `fn8-save` copies packet references from `PacketRing` and PCM blocks from `TrackRing` (`cut_clip`).
6. `write_clip` (`crates/fn8/src/save.rs:322-354`) runs either `balance_audio` (rule + AAC encode) or `normalize_audio` (AAC decode + loudness + AAC encode), then runs `save_within_limit` (MP4 mux with `+faststart`, repeated if GOPs drop).
7. `save_stopped_clip` (`crates/fn8/src/save.rs:259-261`) writes the clip row to SQLite (`library.add`).
8. `SaveJob::confirm` (`crates/fn8/src/app.rs:3005-3048`) copies the file path to the clipboard and plays the save sound.
9. `SaveJob::run` (`crates/fn8/src/app.rs:2998-3000`) synchronously encodes and muxes up to 4 separate audio tracks (`write_tracks`) before signaling `SaveDone` and freeing `fn8-save`.

---

## 1. Ranked Findings

Findings are ranked by expected effect on FPS cost during gameplay first, then F8 save latency, then CPU and memory use.

### Finding 1: Synchronous `write_tracks` runs at normal priority on `fn8-save` and blocks the save queue

- **Location**:
  - `crates/fn8/src/app.rs:2962-3002` (`SaveJob::run`)
  - `crates/fn8/src/app.rs:3075-3107` (`AutoJob::run`)
  - `crates/fn8/src/saver.rs:149-158` (`Saver::start`)
  - `crates/fn8-media/src/tracks.rs:400-438` (`write_tracks`)
- **Cost now**:
  - Per F8 save, `SaveJob::run` runs on `fn8-save` at normal thread priority. After `self.confirm(&clip)` plays the save sound and sets the clipboard, line 2998 calls `clip.write_tracks(&self.library)` synchronously on the same thread.
  - `write_tracks` encodes up to 4 audio tracks sequentially with `AacEncoder::new_track` and muxes `<clip>.tracks.m4a` with `+faststart`.
  - `docs/research/clip-sound-balance.md` section 8.1 measured 204 ms per 96 kbps stereo track and 116 ms for a 64 kbps mono mic track on a 30 s clip. That equals 524 ms (3 tracks) to 728 ms (4 tracks) of 100% single-core CPU work for a 30 s clip, and scales to 1.0 to 2.9 s for 60 s and 120 s clips [INFERENCE].
  - FPS cost: a normal-priority thread saturates one CPU core right after F8 while the game runs, competing with game threads and risking 1% low FPS drops [INFERENCE].
  - Latency cost: `Saver::start` does not mark the save done (`guard.0.done()`) or send `MainEvent::SaveDone` until `write_tracks` finishes. This delays the tray flash (`TrayEvent::SaveOk`), `Event::ClipSaved`, clearing `Status.state == Saving`, and any second F8 press by 524 to 728 ms.
  - Worse, `AutoJob::run` also runs `write_tracks` while holding the single `Saver` slot at `THREAD_MODE_BACKGROUND_BEGIN`. If the user presses F8 during an automatic highlight save, F8 waits behind the background-priority `write_tracks` encode, which can stall F8 by more than 1 to 2 s under game CPU load [INFERENCE].
- **Fix**:
  - Move `write_tracks` off `fn8-save` onto a dedicated `fn8-tracks` worker thread that runs permanently in `THREAD_MODE_BACKGROUND_BEGIN`.
  - Send `PendingTracks` and the clip path to `fn8-tracks` after `SaveJob::confirm` (and after `save_highlight` in `AutoJob::run`), so `fn8-save` completes and releases the save slot immediately.
  - Pause or avoid starting a new `fn8-tracks` encode while an F8 `SaveJob` is writing its MP4, so F8 never shares CPU or disk bandwidth with a prior track encode.
  - Files touched: `crates/fn8/src/app.rs`, `crates/fn8/src/saver.rs`, `crates/fn8/src/save.rs`.
- **Measure**:
  - Track burst baseline: `cargo test -p fn8 --release --test tracks measure_track_cpu_and_ring_memory -- --ignored --nocapture`.
  - FPS impact during saves: `scripts/auto-fps-ab.ps1` or `scripts/perf-ab.ps1` with periodic F8 triggers during the capture window.
  - New unit test in `crates/fn8/src/app.rs` or `crates/fn8/src/saver.rs`: verify `MainEvent::SaveDone` arrives before `write_tracks` finishes and an F8 save does not wait on `AutoJob` track encoding.
- **Risk**:
  - Shutdown must wait for or abort the active `fn8-tracks` job cleanly (`with_part_cleanup` already deletes `.tracks.m4a.part` on error).
  - If the user deletes or renames the clip before `fn8-tracks` runs, `fn8-tracks` must check that the clip MP4 still exists before writing `.tracks.m4a`.
  - If the user opens the clip editor in `fn8-ui` within 1 s of F8, the tracks file may finish moments later; `Library::update_tracks` already updates SQLite after write.
  - No impact on clip size limit, A/V sync, or GPU driver reset.
- **Size**: 3 files, about 120 to 180 lines.

### Finding 2: Automatic highlight saves (`AutoJob`) run full audio re-encode during gameplay and cause F8 priority inversion

- **Location**:
  - `crates/fn8/src/app.rs:1542-1560` (`queue_plan`)
  - `crates/fn8/src/app.rs:3075-3129` (`AutoJob::run`)
  - `crates/fn8/src/highlights/auto.rs:80-124` (`save_highlight`)
  - `crates/fn8/src/save.rs:322-354` (`write_clip`)
- **Cost now**:
  - Per detected highlight (16 to 43 clips per hour in Overwatch 2 and VALORANT per `docs/research/auto-clip-detector-overwatch.md` and `docs/research/auto-clip-detector.md`), `AutoJob::run` runs `save_highlight` -> `write_clip` during active gameplay.
  - `docs/research/clip-sound-balance.md` section 12.3.6 measured a 30 s `write_clip` with 4 tracks at 256 kbps in a release build: 27 ms with no audio step, 557 ms with `Loudness`, and 619 ms with `Balance` (135 ms rule + ~450 ms encode).
  - Combined with `write_tracks` (Finding 1), one 30 s automatic highlight consumes 1.1 to 1.3 s of CPU, allocates an 11.5 MB `Vec<f32>` mix buffer (46 MB at 120 s), and writes 40 to 100 MB to disk during active fights.
  - Even in `THREAD_MODE_BACKGROUND_BEGIN`, this burst evicts L3 cache lines and uses memory bandwidth and SSD queues while the game renders, risking 1% low FPS dips [INFERENCE].
  - Because `Saver` runs `SaveJob` (F8) and `AutoJob` on the same single thread, pressing F8 while an `AutoJob` runs in `THREAD_MODE_BACKGROUND_BEGIN` creates priority inversion: the normal-priority F8 save waits until the background-priority `AutoJob` finishes (`PressStart::AfterAuto`), which can push F8 latency well past 1 s [INFERENCE].
- **Fix**:
  - Run `AutoJob` on its own dedicated `fn8-auto-save` thread in `THREAD_MODE_BACKGROUND_BEGIN`, completely separate from the F8 `fn8-save` thread. `queue_plan` already snapshots `CutClip` on the main loop, so `AutoJob` does not share mutable state with `SaveJob`.
  - Keep `AutoJob` paused between jobs while an F8 save is active so the two threads do not compete for disk or CPU at the exact same instant.
  - Optionally defer `Balance` or `Loudness` re-encoding on automatic highlights until the game stops or loses focus (saving live AAC packets immediately in 27 ms during play), or apply Findings 3 and 4 so immediate `Balance` uses less than half the current CPU.
  - Files touched: `crates/fn8/src/saver.rs`, `crates/fn8/src/app.rs`, `crates/fn8/src/highlights/auto.rs`.
- **Measure**:
  - `scripts/auto-fps-ab.ps1` and `scripts/perf-ab.ps1` with Highlights enabled and highlight saves triggered during the benchmark run.
  - `cargo test -p fn8 --release --test balance cost_balance_save_time -- --ignored --nocapture`.
  - New test in `crates/fn8/src/saver.rs`: verify an F8 `SaveJob` starts within 5 ms even while an `AutoJob` is blocked in mid-save.
- **Risk**:
  - Running an F8 save while an `AutoJob` is already mid-encode can briefly hold two `Balance` mix buffers in RAM (about 23 MB for two 30 s clips).
  - If `Balance` re-encoding is deferred until game exit, a user who opens a highlight mid-session hears the raw live mix until the post-game pass runs. Separating the thread alone avoids this behavior change.
  - No impact on clip size limit, A/V sync, or GPU driver reset.
- **Size**: 2 to 3 files, about 80 to 140 lines.

### Finding 3: Single-threaded AAC re-encode dominates F8 save latency and exceeds 1 s on 60 s and 120 s clips

- **Location**:
  - `crates/fn8-media/src/aac.rs:89-126` (`AacEncoder::new_fast`, `AacEncoder::new_mix`)
  - `crates/fn8-media/src/loudness.rs:87-150, 844-945` (`normalize_audio`, `reencode_with_gain`)
  - `crates/fn8-media/src/balance.rs:768-822` (`balance_audio`)
- **Cost now**:
  - Per save when `audio.normalize` or `audio.balance` is enabled, `fn8-save` re-encodes the full clip audio sequentially on 1 CPU thread using FFmpeg's native `aac` encoder.
  - Measured save times in docs:
    - `docs/workplan/wave1-review.md` section 2: 363 to 532 ms for 30 s with `Loudness` (against 66 to 129 ms without `Loudness`).
    - `docs/research/clip-sound-balance.md` section 11 point 2.4 and section 12.3.6 (release build, 256 kbps): 30 s took 557 ms (`Loudness`) and 619 ms (`Balance`, ~450 ms encode); 60 s took 1,009 ms (`Loudness`) and 1,205 ms (`Balance`); 120 s took 3,292 ms (`Loudness`) and 2,746 ms (`Balance`). Both 60 s and 120 s exceed the 1 s save limit.
  - Two concrete causes appear in the code:
    1. `reencode_with_gain` (`loudness.rs:851`) calls `AacEncoder::new_fast` (with intensity stereo `aac_is` enabled), not `AacEncoder::new_mix` (`aac_is=0`). `docs/research/clip-sound-balance.md` section 11 point 2.4 measured `new_mix` at 341 to 354 ms vs 477 ms for `new_fast` (about 125 ms faster on 30 s) with higher waveform SNR (48.0 / 34.5 / 34.5 dB vs 34.5 / 26.0 / 26.4 dB).
    2. Encoding runs on 1 thread for the full clip (~1,406 AAC frames for 30 s, ~5,625 frames for 120 s). AAC-LC frames (1,024 samples) depend only on the previous 1,024-sample MDCT overlap window. Splitting PCM into 2 to 4 chunks with 1 to 2 overlap priming frames encoded in parallel across `std::thread::scope` can reduce AAC encode wall time by 2x to 3x (to ~130 to 180 ms on 30 s and under 1 s on 60 s) [INFERENCE].
- **Fix**:
  - First (immediate 1-line fix): change `reencode_with_gain` (`crates/fn8-media/src/loudness.rs:851`) from `AacEncoder::new_fast` to `AacEncoder::new_mix`.
  - Second: add a parallel chunked AAC encode helper in `crates/fn8-media/src/aac.rs` for contiguous audio runs of 10 s or longer. Split on exact 1,024-sample frame boundaries across `N` workers (capped at 2 to 4 threads so a running game keeps free cores), prepend 1 priming frame from the prior chunk, drop the priming output packet, and concatenate packets with continuous PTS, DTS, and QPC timestamps. Use it in `balance_audio` and `reencode_with_gain`.
  - Files touched: `crates/fn8-media/src/aac.rs`, `crates/fn8-media/src/loudness.rs`, `crates/fn8-media/src/balance.rs`.
- **Measure**:
  - `cargo test -p fn8 --release --test balance cost_balance_save_time -- --ignored --nocapture`
  - `cargo test -p fn8 --release gpu_save_time_20mb_and_50mb_30s_with_normalization_under_1s -- --ignored --nocapture`
  - `cargo test -p fn8 --test balance a_save_with_balance_mixes_the_tracks_with_their_gains` (checks waveform SNR >= 38 dB and click A/V sync within 1 ms)
  - `cargo test -p fn8-media --test loudness_acceptance`
- **Risk**:
  - An off-by-one priming frame at chunk boundaries causes an audible click or A/V sync offset. Verify boundary continuity with a new unit test that compares decoded PCM across a chunk seam against single-threaded encoding.
  - Using too many threads on a 4-core CPU during an F8 save can cause a brief FPS dip; cap worker count to `(available_parallelism / 2).clamp(1, 3)` and use 1 thread for `AutoJob`.
  - No clip size limit or GPU driver reset risk.
- **Size**: 3 files, about 100 to 160 lines (1 line for the `new_mix` switch alone).

### Finding 4: `Balance` rule takes 135 ms for 30 s due to redundant full-clip scans, silent-run filtering, and per-sample meter branches

- **Location**:
  - `crates/fn8-media/src/balance.rs:413-522` (`Meter::push`, `Meter::feed`, `measure`)
  - `crates/fn8-media/src/balance.rs:645-729` (`balance`)
  - `crates/fn8-media/src/limiter.rs:45-81` (`limiter_changes`, `first_over`)
- **Cost now**:
  - Per save when `audio.balance` is on: `docs/research/clip-sound-balance.md` section 12.3.6 measured `rule_time` at 135 ms for a 30 s clip in a release build (~270 ms at 60 s and ~540 ms at 120 s [INFERENCE]).
  - Four specific costs appear in the code:
    1. **Silent runs through 64-bit biquads (`balance.rs:506-514`)**: `measure()` loops over `0..n` calling `meter.stereo(0.0, 0.0)` or `meter.mono(0.0)` for every sample of `Run::Silence(n)`. Voice tracks (Discord, Mic) are silent for 40% to 80% of a clip [INFERENCE]. Once biquad state decays to zero, filtering zeros wastes millions of operations.
    2. **Per-sample branching (`balance.rs:413-435`)**: `Meter::push` executes two counter checks (`frame_n == frame_len` and `step_n == step_len`) on every frame across 4 tracks plus the mix (7.2 million frames for 30 s), unlike `measure_loudness` in `loudness.rs:220-266` which processes fixed blocks in an inner loop.
    3. **Redundant full-clip scans in the step-down loop (`balance.rs:676, 685-709` and `limiter.rs:55, 76-81`)**: `balance()` already computes `sum_peak` at line 676, yet the step-down loop calls `limiter_changes` (which scans all 2.88M samples in `first_over`) even when `sum_peak * linear(gain_db) <= rule.ceiling`. On all 14 real clips (`clip-sound-balance.md` section 12.2.2), the loop ran 1 to 8 steps, and every step restarted `first_over` from sample 0 instead of from the previous step's first-over index.
    4. **Extra full-buffer passes (`balance.rs:650-713`)**: After summing tracks into the 11.5 MB `mix` vector, `balance()` walks all 2.88M samples three more times (`meter.feed`, `sum_peak`, and `for s in &mut mix { *s *= scale; }`), reading 11.5 MB from RAM on each pass.
- **Fix**:
  - In `balance.rs:685-709`: check `sum_peak * linear(gain_db) <= rule.ceiling.next_down()` before calling `limiter_changes` to return `changed = 0, complete = true` in O(1) on the final step.
  - In `limiter.rs:45-81`: add a `start_frame` parameter (or internal helper) to `limiter_changes` and `first_over`. Because `gain_db` decreases monotonically on each step, the first sample above `ceiling` can never occur before the previous step's `first_over` frame.
  - In `balance.rs:506-514`: in `Run::Silence(n)`, run the biquads only until filter state decays below `1e-30` (or at most ~500 frames), then advance `levels` and `steps` directly in O(1) per 20 ms / 100 ms block.
  - In `balance.rs:413-464`: process `Meter::feed` in 20 ms chunks (960 frames at 48 kHz, an exact divisor of the 4,800-frame 100 ms step) without per-sample branches, and compute `sum_peak` inside the mix metering pass.
  - Expected gain: reduces `rule_time` from 135 ms to about 25 to 45 ms on a 30 s clip [INFERENCE].
  - Files touched: `crates/fn8-media/src/balance.rs`, `crates/fn8-media/src/limiter.rs`.
- **Measure**:
  - `cargo test -p fn8 --release --test balance cost_balance_save_time -- --ignored --nocapture` (prints `rule X ms`).
  - `cargo test -p fn8-media --test balance` and `cargo test -p fn8 --test balance private_owner_clips_match_the_reference -- --ignored`.
- **Risk**:
  - `private_owner_clips_match_the_reference` requires exact step count and gain parity within 0.05 dB. Using `rule.ceiling.next_down()` in the O(1) peak check guarantees `f32` rounding never skips a sample that `first_over` would catch.
  - Advancing silence only after biquad state is below `1e-30` keeps K-weighting identical to full filtering.
  - No impact on clip size limit, A/V sync, or GPU driver reset.
- **Size**: 2 files, about 100 to 150 lines.

### Finding 5: MP4 `+faststart` double-writes every clip and repeats full disk writes on every GOP drop

- **Location**:
  - `crates/fn8-media/src/mux.rs:118-143` (`save_within_limit`)
  - `crates/fn8-media/src/mux.rs:394-415, 486-536` (`mux_to_part`)
- **Cost now**:
  - Per save: `mux_to_part` sets `movflags=+faststart` (line 402). FFmpeg's `movenc` writes the entire MP4 (`ftyp` + `mdat` + `moov`) to `<out>.part`, and then `av_write_trailer` (line 533) reads the entire file back and rewrites it shifted forward to move `moov` before `mdat`. A 50 MB clip produces 100 MB of writes and 50 MB of reads.
  - In `save_within_limit` (`mux.rs:125-134`), if the file exceeds `limit_bytes`, the loop drops 1 GOP and calls `write_part` (including the full `+faststart` second pass) again, up to `MAX_GOPS_DROPPED = 3` times. A 50 MB clip that drops 2 or 3 GOPs writes 300 to 400 MB and reads 150 to 200 MB to produce one 50 MB file [INFERENCE].
  - In addition, `mux_to_part` (`mux.rs:493-524`) calls `av_new_packet` and `ptr::copy_nonoverlapping` for every packet (~3,200 allocations copying up to 50 MB) and calls `av_interleaved_write_frame` even though `prepared` was already sorted by decode time at line 480.
  - Measured mux cost: 27 ms in page cache for small clips (`clip-sound-balance.md` section 12.3.6) and 66 to 129 ms for 20 to 50 MB clips (`wave1-review.md` section 2), multiplying on each GOP-drop retry or under disk load [INFERENCE].
- **Fix**:
  - Pre-drop GOPs in memory in `save_within_limit` before calling `write_part`: sum the exact video and kept-audio packet payload sizes plus a conservative lower bound for MP4 container headers (`ftyp` + `mdat` header + sample tables). Drop leading GOPs in memory while that strict lower bound exceeds `limit_bytes`, eliminating wasted full-file mux retries.
  - Replace the `+faststart` second-pass rewrite with FFmpeg `movenc`'s `reserved_moov_size` option (sized from `clip.video.len() + kept_audio.len()` with a small ~8 to 16 KB safety margin). `movenc` writes `moov` directly into the front space during `av_write_trailer` with zero file copy, cutting disk writes in half. Keep `+faststart` only as a fallback if a clip exceeds the reserved size.
  - Switch `av_interleaved_write_frame` to `av_write_frame` because `prepared` is already sorted by `(sort_ticks, stream_index)` with monotonic per-stream DTS.
  - Files touched: `crates/fn8-media/src/mux.rs` (and optionally `crates/fn8-media/src/tracks.rs` `mux_tracks` for `reserved_moov_size`).
- **Measure**:
  - `cargo test -p fn8 --release gpu_save_time_20mb_and_50mb_30s_with_normalization_under_1s -- --ignored --nocapture`
  - `cargo test -p fn8 --test balance a_balanced_clip_over_its_limit_drops_gops_and_keeps_its_time`
  - `cargo test -p fn8-media --test acceptance`
  - `python scripts/check_clip_playback.py <clip.mp4> --limit-bytes <limit>` (verifies `moov` before `mdat` and browser playback)
  - New micro-benchmark in `crates/fn8-media/src/mux.rs`: measure `save_within_limit` wall time on a 50 MB synthetic clip requiring 2 GOP drops.
- **Risk**:
  - A pre-drop check that overestimates MP4 overhead could drop a GOP unnecessarily; using a strict lower bound (payload bytes + fixed box headers + 16 bytes per packet) avoids false drops while catching clear overages.
  - Unused `reserved_moov_size` becomes a `free` atom that counts toward `limit_bytes`; keeping the margin tight (8 to 16 KB) keeps overhead under 0.1% of a 20 MB clip.
  - Verify `av_write_frame` preserves valid MP4 interleaving and `scripts/check_clip_playback.py` passes on both H.264 and AV1 clips.
  - No GPU driver reset risk.
- **Size**: 1 file (`crates/fn8-media/src/mux.rs`), about 60 to 100 lines.

### Finding 6: `fn8-highlights` worker thread polls every 50 ms (20 wakeups/sec) while watching a game

- **Location**:
  - `crates/fn8/src/highlights/worker.rs:33` (`POLL = Duration::from_millis(50)`)
  - `crates/fn8/src/highlights/worker.rs:617-662` (`run`)
  - `crates/fn8-encode/src/tap.rs:174-175, 312-330` (`TapReceiver::recv_timeout`)
- **Cost now**:
  - Whenever Highlights is enabled and a supported game runs (`worker.work() != Work::Sleep`), `fn8-highlights` blocks in `source.recv(POLL)` with a 50 ms timeout on a `Mutex` + `Condvar`.
  - This wakes the thread 20 times per second to poll `commands.try_recv()` and call `worker.quiet(...)`.
  - VALORANT sends 2 samples/sec (18 unnecessary wakeups/sec); Overwatch 2 sends 4 samples/sec (16 unnecessary wakeups/sec). Each timeout acquires the tap mutex, reads `Instant::now()`, and schedules an unnecessary context switch while the game runs [INFERENCE].
- **Fix**:
  - Expose a `wake()` method on `TapReceiver` (or share a wake flag and `Condvar`) that `HighlightThread::send` notifies whenever a command is pushed.
  - In `worker.rs:642`, compute the exact next timer deadline (`QUIET_RESET = 2 s` after the last sample, or `DESCRIBE_WAIT = 3 s` when an F8 describe is pending) and pass that duration instead of `POLL = 50 ms`.
  - Result: 0 timeout wakeups/sec during normal play (thread wakes only on actual samples or commands).
  - Files touched: `crates/fn8-encode/src/tap.rs`, `crates/fn8/src/highlights/worker.rs`.
- **Measure**:
  - `cargo test -p fn8 --test highlights`
  - New unit test in `crates/fn8/src/highlights/worker.rs`: feed samples at 2 Hz for 1 s and assert 0 timeout calls to `worker.quiet`.
  - `scripts/auto-fps-ab.ps1` with Highlights enabled.
- **Risk**:
  - Missing a wakeup on `Command::Stop` or `Command::Flush` would delay stop or flush until the next sample or 2 s timeout. Setting a `command_pending` flag under the tap mutex and calling `notify_all()` inside `HighlightThread::send` eliminates lost wakeups.
  - No impact on clip size limit, A/V sync, or GPU driver reset.
- **Size**: 2 files, about 40 to 60 lines.

### Finding 7: Main loop polls COM audio endpoints at 1 Hz, runs duplicate Win32/mutex checks at 2 Hz, and allocates `Status` strings on every wake

- **Location**:
  - `crates/fn8/src/app.rs:90-92` (`DEVICE_CHECK_EVERY = 1 s`, `VIDEO_CHECK_EVERY = 500 ms`)
  - `crates/fn8/src/app.rs:1418-1444` (`window_gone`, `check_window`)
  - `crates/fn8/src/app.rs:1882-1907` (`publish_status`)
  - `crates/fn8/src/app.rs:2471-2646` (`main_loop`)
  - `crates/fn8/src/app.rs:2838-2935` (`AudioDevice::changed`)
  - `crates/fn8-ring/src/lib.rs:422-424` (`PacketRing::push`)
- **Cost now**:
  - While buffering a game, the main thread wakes at least 2 times per second (`VIDEO_CHECK_EVERY = 500 ms`, `DEVICE_CHECK_EVERY = 1 s`, `STATUS_EVERY = 10 s`).
  - Four recurring costs run during gameplay:
    1. **1 Hz COM audio device polling (`app.rs:2597-2602, 2838-2935`)**: Every 1 s, `AudioDevice::changed` calls `IMMDeviceEnumerator::GetDefaultAudioEndpoint` twice (Render + Capture), converts two COM wide strings into Rust `String`s, and calls `GetDevice` + `GetState` when a custom mic is selected.
    2. **Unconditional `Status` allocations on every wake (`app.rs:1882-1894, 2645`)**: Every main loop iteration calls `self.status(tray_model)` (allocating 5 to 8 heap `String`s for game name, path, encoder, version, highlights, and error) before checking `if !force && !ipc.is_connected() { return; }`. When `fn8-ui` is closed (the normal gaming state), those allocations are thrown away on every wake.
    3. **Duplicate Win32 calls (`app.rs:1429-1444`)**: Every 500 ms during monitor capture of a supported game, `check_window` calls `client_and_monitor(game.hwnd)` (`GetClientRect`, `ClientToScreen`, `MonitorFromWindow`, `GetMonitorInfoW`) twice back-to-back (line 1431 and inside `window_gone()` at line 1440).
    4. **Unneeded `PacketRing` mutex contention and condvar notifies (`app.rs:2550-2552`, `fn8-ring/src/lib.rs:422-424`)**: Every 500 ms, the watchdog acquires `PacketRing`'s mutex (`wait_for(..., ZERO)`) in contention with the video and audio encode threads (which lock it 107+ times/sec at 60 fps). Meanwhile, `PacketRing::push` calls `self.video_arrived.notify_all()` on every video packet (60 to 240 times/sec) even when zero threads are waiting.
- **Fix**:
  - Replace 1 Hz `AudioDevice::changed` polling with a Win32 `IMMNotificationClient` (`RegisterEndpointNotificationCallback`) that sends `MainEvent::AudioDeviceChanged` via `WakeBridge` (0 wakeups/sec for audio devices).
  - In `publish_status` (`app.rs:1882-1894`), compute `BufferMode` directly without calling `self.status(tray_model)`, and return early before building `Status` whenever `ipc` is `None` or `!force && !ipc.is_connected()`.
  - In `check_window` (`app.rs:1429-1444`), call `client_and_monitor(game.hwnd)` once and reuse the `Option` for both `fills` and `gone`.
  - In `PacketRing` (`crates/fn8-ring/src/lib.rs`), store `last_video_time: AtomicI64` so the watchdog reads freshness lock-free, and track `waiters: usize` inside `RingState` so `push()` calls `video_arrived.notify_all()` only when `waiters > 0`.
  - Keep `VIDEO_CHECK_EVERY = 500 ms` only until the first captured frame arrives (preserving the 4 s window fallback test), then relax the periodic health timer to 1 s (stall thresholds are 2 s, 3 s, and 5 s).
  - Files touched: `crates/fn8/src/app.rs`, `crates/fn8-ring/src/lib.rs`.
- **Measure**:
  - `cargo test -p fn8 --test idle -- --ignored --nocapture`
  - `cargo test -p fn8 --test gpu gpu_hidden_window_switches_to_the_monitor_within_4_s -- --ignored`
  - `cargo test -p fn8 --test switch`
  - `scripts/auto-fps-ab.ps1` (recorder CPU% while buffering).
- **Risk**:
  - `IMMNotificationClient` callbacks run on a Windows RPC/MMCSS thread and must only send a non-blocking message through `WakeBridge` (never re-enter COM inside the callback).
  - Keeping `waiters` inside `RingState` under the same mutex as `Condvar::wait_timeout` guarantees zero lost wakeups in `PacketRing::wait_for`.
  - Relaxing `VIDEO_CHECK_EVERY` after the first frame must still trip the 5 s stall watchdog on time (at 1 s ticks, worst-case delay is 5.9 s vs 5.5 s).
  - No impact on clip size limit, A/V sync, or GPU driver reset.
- **Size**: 2 files, about 100 to 160 lines.

### Finding 8: Synchronous SQLite `library.add` runs before clipboard copy and save sound

- **Location**:
  - `crates/fn8/src/save.rs:258-262` (`save_stopped_clip`)
  - `crates/fn8/src/app.rs:2968-2990` (`SaveJob::run`)
  - `crates/fn8-library/src/db.rs:254-281, 1182-1193` (`Library::add`, `TracksColumns::of`)
- **Cost now**:
  - Per F8 save: `save_stopped_clip` calls `library.add(&meta)` before returning to `SaveJob::run`, which only then runs `self.confirm(&clip)` (clipboard copy and save sound).
  - `Library::add` performs an `fs::metadata` stat on `<clip>.tracks.m4a` (which does not exist yet on a fresh save), acquires the SQLite mutex, begins an `IMMEDIATE` transaction, upserts the row, queries `highlight_memory`, and commits to the WAL file.
  - On an idle SSD this adds 1 to 5 ms, and during a SQLite WAL checkpoint or concurrent `fn8-ui` / `ListThread` lock wait it can add 20 to 100+ ms directly before the save sound and clipboard [INFERENCE].
- **Fix**:
  - Run `self.confirm(&clip)` immediately after `write_clip` finishes, then call `library.add(&meta)` before returning `SaveReport` (so `Event::ClipSaved` still arrives only after the row is committed).
  - Skip the `tracks_file_bytes` filesystem stat in `Library::add` when `meta.tracks.is_empty()` and the caller knows no tracks file exists yet (keep the stat in `Library::scan`).
  - Files touched: `crates/fn8/src/save.rs`, `crates/fn8/src/app.rs`, `crates/fn8-library/src/db.rs`.
- **Measure**:
  - `cargo test -p fn8 --test recorder_ipc`
  - `cargo test -p fn8 --test gpu gpu_noise_50mb_30s_clip_fits_and_working_set_stays_under_150mb -- --ignored`
  - New unit test in `crates/fn8/src/app.rs`: assert `confirm` runs before `library.add`, and `Event::ClipSaved` fires only after `library.add` succeeds.
- **Risk**:
  - If `library.add` fails, the clip is already on disk and on the clipboard (matching the existing error text `"the clip is saved, but the library index failed"`). Keeping `library.add` before `MainEvent::SaveDone` preserves the invariant that `fn8-ui` sees the new row when it handles `Event::ClipSaved`.
  - No impact on clip size limit, A/V sync, or GPU driver reset.
- **Size**: 3 files, about 30 to 50 lines.

### Finding 9: `fn8-ui` still spawns `fn8-update.exe --check` during gameplay when the UI window is open

- **Location**:
  - `crates/fn8-ui/src/commands.rs:624-635` (`check_update`)
  - `crates/fn8-ui/src/system.rs:135-192` (`online_check`, `check_update`)
- **Cost now**:
  - `fn8.exe` never spawns `fn8-update.exe`. However, if the user leaves `fn8-ui.exe` open while a game runs, the hourly automatic check (`manual = false`) sets `game_runs = true` so `online_check` returns `false`, skipping GitHub network calls, but line 634 still calls `crate::system::check_update(false)`.
  - That call spawns a child process (`fn8-update.exe --check`), which starts a new Rust process, reads `version.json`, scans the local update and download folders, and verifies local packages while a game runs.
  - Frequency: once per hour only when `fn8-ui.exe` stays open during a game. Process creation and disk scans briefly wake the OS loader and antivirus scanner [INFERENCE].
- **Fix**:
  - In `crates/fn8-ui/src/commands.rs:633`, return `Ok(None)` immediately when `game_runs` is true (`if game_runs { return Ok(None); }`), so no update process runs at all while a game runs.
  - Files touched: `crates/fn8-ui/src/commands.rs`.
- **Measure**:
  - Unit test in `crates/fn8-ui/src/commands.rs` or `crates/fn8-ui/src/system.rs`: verify automatic `check_update(manual = false)` skips spawning `fn8-update.exe` when `status.game.is_some()`.
- **Risk**:
  - A locally staged update package is not noticed until the game ends or the user clicks `Check` manually, which matches the standing rule ("No update work while a game runs").
  - No impact on clip size limit, A/V sync, or GPU driver reset.
- **Size**: 1 file, about 3 lines.

---

## 2. Already Lean (Do Not Change)

1. **`fn8-input` `GameWatcher` (`crates/fn8-input/src/game_detect.rs:139-146, 255-299, 411-455`)**: Already refactored since `wave1-review.md`. Opens only the armed game process with `PROCESS_SYNCHRONIZE` and sleeps in `MsgWaitForMultipleObjectsEx` with `INFINITE` timeout (zero polling unless anti-cheat blocks handle access, in which case it falls back to 1 s).
2. **`fn8-input` `HotkeyListener` (`crates/fn8-input/src/raw_input.rs:212-304, 466-494`)**: Event-driven `GetMessageW` with `RIDEV_INPUTSINK`. Zero polling, zero heap allocations per keystroke, ignores all keys except the single configured hotkey.
3. **`fn8-ipc` and `crates/fn8/src/ipc.rs`**: Blocking named-pipe threads (`fn8-ipc-accept`, `fn8-ipc`, `fn8-ipc-send`). Zero polling and near-zero CPU when `fn8-ui` is closed (`live_the_ipc_server_adds_at_most_0_05_s_cpu_in_30_s_without_an_app`).
4. **`fn8-highlights` pixel detector (`crates/fn8-highlights/src/overwatch/mod.rs`, `feed.rs`) and `RegionTap` (`crates/fn8-encode/src/tap.rs`)**: When Highlights is off (default), `RegionTap::tick` executes one `AtomicBool::load(Relaxed)` and `fn8-highlights` blocks in `commands.recv()`. When on, it runs at `THREAD_PRIORITY_BELOW_NORMAL` with reused buffers and measured 0.29 to 0.76 ms/sample (0.34 to 0.40% of 1 core at 4 Hz for Overwatch 2 in `docs/research/auto-clip-detector-overwatch.md` section 53) and ~0.3% of 1 core at 2 Hz for VALORANT.
5. **`fn8-highlights` list thread (`crates/fn8/src/highlights/list.rs`)**: Runs highlight replacement and Recycle Bin cap enforcement on its own `fn8-highlights-list` thread and drops SQLite locks before shell file operations.
6. **`fn8-games` scanner (`crates/fn8-games/src/scan/mod.rs`, `crates/fn8/src/game.rs`)**: Runs on a short-lived `fn8-games-scan` thread in `THREAD_MODE_BACKGROUND_BEGIN`, triggered only at startup, config reload, or at most once per 60 s for an unknown fullscreen window.
7. **`fn8-shell` tray, sounds, and clipboard (`crates/fn8-shell/src/tray.rs`, `sounds.rs`, `clipboard.rs`)**: Event-driven tray window, one-shot `SetTimer` for the 1 s flash, non-blocking `PlaySoundW` (`SND_ASYNC`), and bounded clipboard open retries (at most 5 x 10 ms).
8. **`fn8-update` separation from `fn8.exe`**: `fn8.exe` does not link or invoke `fn8-update` and has no network code.

---

## 3. Rejected Findings

1. **`GameWatcher` 250 ms polling from `wave1-review.md` (`crates/fn8-input/src/game_detect.rs`)**: Rejected because it was already replaced by event-driven `PROCESS_SYNCHRONIZE` waiting.
2. **Thread hops between F8 and `fn8-save` (`raw_input.rs` -> `WakeBridge` -> `main_loop` -> `Saver`)**: Rejected because 3 local channel/event wakeups add under 1 ms [INFERENCE], negligible against audio encode and mux time.
3. **Wait for next video packet after F8 (`crates/fn8/src/save.rs:236-238`)**: Rejected because waiting up to 1 frame (16.7 ms at 60 fps) is required by `docs/PLAN.md` section 5.7 so the exact F8 moment is in the clip.
4. **Skipping live AAC encoding when `audio.balance` is enabled (`crates/fn8/src/recorder.rs:1061`)**: Rejected because `balance_audio` relies on the live AAC packets as a lossless fallback when `changes_nothing()` is true or if `Balance` fails (`a_failed_rule_keeps_the_clip_with_its_live_sound`).
5. **`PacketRing::clip` packet copying (`crates/fn8-ring/src/lib.rs:265-320`)**: Rejected because packets use `Arc<Packet>` (`Bytes`), so cloning ~3,200 references takes under 0.5 ms [INFERENCE].
6. **`TrackRing::clip` PCM copying (`crates/fn8-media/src/tracks.rs`)**: Rejected because `crates/fn8/tests/tracks.rs:605` already enforces a 20 ms budget and copies `Arc`-backed blocks in under 1 ms.
7. **WAV volume scaling in `fn8-shell::Sounds` (`crates/fn8-shell/src/sounds.rs`)**: Rejected because the clip is ~180 ms of PCM, scales in under 0.1 ms [INFERENCE], and plays asynchronously (`SND_ASYNC`).
8. **`TrayStateMachine::set_highlights` on every main loop wake (`crates/fn8/src/tray.rs:480-495`)**: Rejected because it compares against cached state and returns an empty `Vec` with zero Win32 calls when unchanged.
9. **Moving clip thumbnails or subtitles after save**: Rejected because `fn8.exe` does not generate thumbnails or subtitles during a save (`fn8-ui` creates them later on demand).
