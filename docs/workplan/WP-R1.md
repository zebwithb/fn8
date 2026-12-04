# WP-R1: packet ring buffer

Lane: Gemini 4 Neon, thought level high (agy). Wave 1. Depends on: nothing. Platform-neutral.

## Goal

Keep the last N seconds of encoded video and audio in RAM, so that F8 saves a clip instantly without a re-encode. This is the OBS replay-buffer design.

## Your files

- `crates/fn8-ring/**`

## Read first

1. `docs/PLAN.md` section 5.7.
2. `docs/research/audio-mux-hotkey.md`, question 3 (how OBS purges whole GOPs and keeps 2 keyframes).
3. The API and rules in `crates/fn8-ring/src/lib.rs` and `fn8_types::media`.

## Deliver

The API in `crates/fn8-ring/src/lib.rs`. One mutex around a `VecDeque<Arc<Packet>>` is the expected design. Keep the lock time short: `clip` clones `Arc`s only. `wait_for` uses a condition variable, not a sleep loop.

## Acceptance (tests that fail when a limit is exceeded)

1. Property tests (`proptest`): random sequences of video packets (60 fps, keyframe every 60 frames, random sizes) mixed with audio packets (1024 samples at 48 kHz). After every push:
   - the front video packet is a keyframe,
   - at least 2 keyframes remain once 2 were pushed,
   - the video span is at most `clip_length` + 1 GOP + 1 frame,
   - `stats().bytes` equals the sum of the payload sizes.
2. Property tests for `clip(press, length)`: the result obeys the rules in `fn8_types::media::ClipPackets`, the first video time is at or after `press - length`, and no packet is after `press`.
3. Error cases: empty ring, no keyframe in the window, no stream info.
4. Concurrency: 2 producer threads (video, audio) and 1 thread that calls `clip` in a loop for 2 s. The test fails on a deadlock (a watchdog thread with a timeout) or on a broken rule.
5. `wait_for` returns true when a later packet arrives and false after its timeout.

Report the median `push` time for 100,000 pushes in your final message (measured, not a test).
