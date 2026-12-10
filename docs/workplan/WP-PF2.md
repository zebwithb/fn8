# WP-PF2: a faster save, and less work while a game runs

Lane: Gemini 4 Neon, thought level high (agy). Depends on: `master` with the 3 audit reports. Runs at the same time as WP-PF1 (recorder crates) and WP-PF3 (`fn8-ui`, `ui/`, `fn8-export`).

## Goal

The owner said (2026-12-09): "wondering if we can get neon to improve our app, optimize it for speed, latency and have a low impact on running processes".

The FPS cost of a game is the main goal of fn8, then the time from F8 to the clip (COMMON.md section 1, PLAN.md section 7: a save in 1 s or less at 50 MB / 30 s). Your audit report is `docs/research/perf-audit-latency.md`. Read it first. This package builds its safe fixes. It changes no sound and no default that the owner can hear or see.

## Your files

- `crates/fn8/src/` and `crates/fn8/tests/` (not `tests/tracks.rs`: WP-PF1 may change it)
- `crates/fn8-media/src/{loudness,balance,limiter,mux}.rs` and their tests
- `crates/fn8-library/`
- `crates/fn8-encode/src/tap.rs` only for finding 6 (a wake of the tap receiver)

All other paths are read-only. `crates/fn8-media/src/tracks.rs`, `crates/fn8-ring`, `crates/fn8-audio` and the rest of `crates/fn8-encode` belong to WP-PF1. `crates/fn8-ui` belongs to WP-PF3.

## Decisions of the integrator

They are fixed. If one cannot hold, stop and write why.

1. Findings 1 and 2: an F8 save never waits behind other work.
   1. `write_tracks` runs on its own worker thread in background mode (`THREAD_MODE_BACKGROUND_BEGIN`), after the clip, the sound and the clipboard. `SaveDone` and the next F8 do not wait for it. While an F8 save writes its clip, the tracks worker starts no new job.
   2. An automatic highlight save (`AutoJob`) runs on its own thread in background mode, apart from the F8 save thread. An F8 press during a highlight save starts at once.
   3. Shutdown waits for a running tracks job or ends it cleanly. A clip that is gone before its tracks job runs gets no tracks file and no error dialog (a log line only).
2. Finding 3 and finding 5 of `perf-audit-recorder.md`: the AAC coder. The owner listened to 2 level-matched files of a real clip at 256 kbps (`twoloop` against `fast` with `aac_is=0`) and answered "same" (2026-12-10). Thus:
   1. The live encoder of the recorder (`Recorder::try_start_audio`, `crates/fn8/src/recorder.rs`) uses `AacEncoder::new_mix` instead of `AacEncoder::new`.
   2. `reencode_with_gain` (`Loudness`) uses `AacEncoder::new_mix` instead of `AacEncoder::new_fast`.
   3. Do NOT encode in parallel chunks: chunk seams can click.
   4. Measure the CPU time of the live encoder for 30 s of stereo at 256 kbps before and after (a small test or example), and keep the onset and A/V sync tests green.
3. Finding 4: `Balance` is faster with the exact same result. `private_owner_clips_match_the_reference` (it needs the owner's clips: run it if the fixture path exists, else say that it did not run) and all `balance` tests stay green. Report `rule_time` before and after from `cost_balance_save_time`.
4. Finding 5: the mux.
   1. Drop leading GOPs in memory when a strict lower bound of the file size is already over the limit, before any write.
   2. Try `reserved_moov_size` instead of the `+faststart` rewrite. Keep it only if `scripts/check_clip_playback.py` passes on H.264 and AV1 clips (moov before mdat), the size tests pass, and the unused space stays under 16 KB. Else keep `+faststart` and write why.
   3. `av_write_frame` instead of `av_interleaved_write_frame` only if the packets are already in decode order for each stream. Prove it with a test.
5. Finding 6: the highlights worker sleeps until the next sample, the next command or its own next deadline. No 50 ms poll. No lost wakeup on `Stop` or `Flush` (test it).
6. Finding 7: skip the `Status` build when no app is connected, call `client_and_monitor` once in `check_window`. Replace the 1 s audio device poll with `IMMNotificationClient` only if the callback does nothing but send a message; else keep the poll. Do not change the ring (WP-PF1) or the watchdog limits.
7. Finding 8: the clipboard and the sound come before `library.add`. `Event::ClipSaved` still comes after the row is in the library.
8. Finding 9 belongs to WP-PF3.

## Rules

- COMMON.md applies. Note section 2 (desktop rules: no window, no sound, no audio output stream without `FN8_ALLOW_AUDIO_RENDER=1`, no microphone, live capture only with `FN8_ALLOW_LIVE_CAPTURE=1` and at most 15 s) and section 3.7 (public repo: no user name, home path, email, host name, and no list of programs or games of this PC).
- A game may run on this PC. Start each build and test with `scripts/low.cmd`.
- GPU runs: short (under 60 s each), only with code paths that exist today.

## Checks

1. `cargo fmt`, `cargo clippy --all-targets -- -D warnings` and `cargo test` for `fn8`, `fn8-media` and `fn8-library`.
2. Before and after, release build: `gpu_save_time_20mb_and_50mb_30s_with_normalization_under_1s`, `cost_balance_save_time`, and the `tracks` measurement test. Put the numbers in a table.
3. A new test: an F8 save starts within 50 ms while a highlight save or a tracks job runs.
4. `python scripts/check_clip_playback.py` on the clips of the save tests (H.264 and AV1), with the limit.

Final message: COMMON.md section 5. Last line `WP-PF2 DONE branch=<branch> head=<short sha>`.
