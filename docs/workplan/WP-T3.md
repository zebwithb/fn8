# WP-T3: automatic clip playback check (Discord preview proxy)

Lane: Gemini 4 Neon, thought level high (agy). Wave 1b. Depends on: wave 1 (merged).

## Goal

The owner wants clips that play in Discord. Discord desktop and web use Chromium. This package checks automatically that an fn8 clip plays in a headless Chromium browser (Microsoft Edge) and meets the format rules that Discord needs. The real Discord preview stays an owner test, but this check finds most format problems first.

## Your files

- `crates/fn8-media/examples/sample_clip.rs`
- `scripts/check_clip_playback.py`
- `scripts/clip-playback/**` (the HTML test page, test inputs that a script makes)

## Read first

1. `docs/PLAN.md` sections 1, 3.2 and 5.6.
2. `docs/research/audio-mux-hotkey.md` (MP4, AAC and Discord notes).
3. `crates/fn8-media/src/lib.rs`, `crates/fn8-media/tests/acceptance.rs` (how the tests make H.264 packets with `h264_mf`).
4. `design/check.py` (how this repo runs headless Playwright with Python).

## Deliver

1. `sample_clip` example: `cargo run -p fn8-media --example sample_clip -- --out <path> [--seconds 15] [--limit-bytes 20000000]`. It makes a 1600 x 900, 60 fps H.264 High clip with a moving test pattern and a frame counter, plus AAC-LC 128 kbps stereo with a 1 kHz tone that starts at 2.0 s. It saves through `fn8_media::save_within_limit`, so the file is made the same way that fn8 saves clips. Use `h264_mf` (it runs headless with no GPU). Add `--nvenc` for `h264_nvenc`.
2. `scripts/check_clip_playback.py <mp4>... [--limit-bytes N]`. Exit 0 only if every check passes. Print one line for each check.
   - ffprobe checks (`%LOCALAPPDATA%\fn8-dev\ffmpeg-8.1.3-lgpl-shared-20261130\bin\ffprobe.exe`): video `h264`, profile High or lower, level 5.1 or lower, `yuv420p`, BT.709 tagged, constant frame rate, first frame a keyframe; audio (when present) AAC-LC, 48 kHz, 1 or 2 channels; top-level box `moov` before `mdat`; file size at or below the limit.
   - Browser checks: Playwright with `channel="msedge"`, headless, `--mute-audio` and `--autoplay-policy=no-user-gesture-required`. Load a local HTML page with a muted `<video>`. Fail on a `MediaError`, on `readyState` below 2 after 10 s, or on a duration that differs from ffprobe by more than 0.1 s. Play for 2 s of real time: `currentTime` must advance by 1.5 s or more, and `getVideoPlaybackQuality().totalVideoFrames` must be 60 or more.
   - Audio decode: decode the file with `OfflineAudioContext.decodeAudioData` (it opens no audio device). The audio must decode, and the RMS level after 2.1 s must be at least 20 dB above the level before 1.9 s (the tone in the sample clip). Make the tone check optional with `--expect-tone-at 2.0`, so real clips without a tone still pass.
3. Negative inputs: a script step makes 3 bad files in `scratch/clip-playback/` with ffmpeg (the same clip without `+faststart`, an HEVC version, and a copy over the limit). The check must fail on each one for its own reason.

## Rules for this package

- No window and no sound: headless Edge only, with `--mute-audio`. Never use a normal `AudioContext` (it opens the audio output).
- Delete the generated MP4 files at the end, except the ones that a test run must keep for the report (keep them in `scratch/`).

## Acceptance

1. `cargo clippy -p fn8-media --all-targets -- -D warnings` passes with the new example.
2. `check_clip_playback.py` passes on the `sample_clip` output (both `h264_mf` and `--nvenc`) and on a spike clip (`cargo run --release -p fn8-encode --example spike -- --synthetic --seconds 10 --out scratch/clip-playback/spike.mp4`; the spike has no audio, so the audio checks must say "no audio track" and not fail).
3. It fails on each of the 3 bad files with the right reason.
4. Report: the Edge version, and the number of video frames decoded in 2 s.
