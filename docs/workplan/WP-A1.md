# WP-A1: audio capture

Lane: Gemini 4 Carbon, thought level high (agy). Wave 1. Depends on: nothing.

## Goal

Capture the game's audio only (WASAPI process loopback), with system loopback as a fallback and an optional microphone mix. Players praise game-only audio in Steam Game Recording.

## Your files

- `crates/fn8-audio/**`

## Read first

1. `docs/PLAN.md` section 5.5.
2. `docs/research/audio-mux-hotkey.md`, questions 1 and 2.
3. The API in `crates/fn8-audio/src/lib.rs` and `fn8_types::media::{AudioChunk, AudioSink}`.

## Deliver

The API in `crates/fn8-audio/src/lib.rs`. Details:

1. Process loopback needs Windows build 20348 or later (the owner PC has build 26200). In this mode `get_mixformat`, `get_audioclock` and `get_current_padding` do not work: pass the format yourself (48 kHz, 32-bit float, stereo, automatic conversion).
2. Take the QPC position of each buffer (`u64QPCPosition`, 100 ns units) as the `time` of the chunk.
3. Loopback sends nothing during silence. Fill gaps in QPC time with zero samples, so the AAC stream has no holes.
4. The mixer sums game and microphone and limits the result to -1.0..1.0 without wrap-around.

**Never open the microphone, in tests or in any run.** Test the microphone path only through the pure mixer with synthetic samples.

## Acceptance (tests that fail when a limit is exceeded)

1. Mixer tests: sums, clipping, different chunk lengths, one side silent.
2. Silence fill tests: a 50 ms gap gives 2,400 zero frames at 48 kHz. No fill when chunks are continuous. Times stay increasing.
3. `live_system_loopback`: 3 s of system loopback (it plays nothing and records nothing audible). Fails unless chunks arrive, times increase, and the frame count is within 1% of 3 x 48,000.
4. `live_process_loopback_self`: process loopback of the test's own PID for 2 s. Fails unless the capture starts and the silence fill gives a continuous stream within 1% of 2 x 48,000 frames.
5. Fallback test: process loopback for a PID that does not exist falls back to `System` and reports a reason.
