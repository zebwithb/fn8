# WP-A3: even out the clip loudness on save

Lane: Gemini 4 Carbon, thought level high (agy). Wave 2. Depends on: WP-C1, WP-A2 (merged).

## Goal

The owner tested the first build in Overwatch and said: "it's not picking up pc audio yet it seems". The integrator measured why (2026-12-04):

- The owner uses SteelSeries Sonar. Overwatch renders into the virtual device "Sonar - Gaming". Sonar mixes and amplifies, then plays on "Speakers (3- SMSL USB DAC)".
- Process loopback of Overwatch, 3 s in game: RMS -46.4 dBFS, peak -31.4 dBFS. The final output on the DAC at the same time: RMS -30.6 dBFS, peak -14.2 dBFS.
- The saved clip (game + microphone): RMS -61.4 dBFS over 29.7 s, peak -29.9 dBFS. In normal playback that is almost silent.

So fn8 records the game, but far quieter than the owner hears it. Fix: when a clip is saved, apply one gain to the whole audio track, so the clip has a common loudness. The setting is `fn8_types::config::AudioConfig::normalize` (default on).

## Your files

- `crates/fn8-media/**` (a new module, for example `src/loudness.rs`)
- `crates/fn8/src/save.rs`, `crates/fn8/src/cli.rs`, `crates/fn8/src/settings.rs` (the flag and the call in the save flow)
- `docs/clip-test.md` (one line for the new flag)

## Read first

1. `crates/fn8-media/src/{lib,mux,aac}.rs` (`save_within_limit`, `AacEncoder` with its priming handling).
2. `crates/fn8/src/save.rs` (the save flow) and `crates/fn8/src/settings.rs`.
3. ITU-R BS.1770-4 (K-weighting, 400 ms blocks with 75% overlap, absolute gate -70 LUFS, relative gate -10 LU).
4. `docs/workplan/wave1-review.md`, WP-M1 and WP-C1 entries.

## Deliver

1. `fn8_media::normalize_audio(clip: &mut ClipPackets, target: LoudnessTarget) -> Result<LoudnessReport, MediaError>`:
   - Decode the AAC packets of the clip (FFmpeg `aac` decoder).
   - Measure the integrated loudness (BS.1770-4) and the sample peak of the decoded audio.
   - Gain = target loudness minus measured loudness, limited so that the peak stays at or below the ceiling, and limited to the range -20 dB to +30 dB. No gain when the measured loudness is below -70 LUFS (silence) or when the gain is within 0.5 dB of 0.
   - Apply the gain and encode again with `AacEncoder` (same bitrate). Replace the audio packets. The QPC `time` of the audio must stay aligned with the video: the first decoded sample keeps the time of the first original packet, and the encoder delay is handled as in `AacEncoder`.
   - `LoudnessTarget` default: -16 LUFS, peak ceiling -1.0 dBFS. `LoudnessReport { measured_lufs, peak_dbfs, gain_db, applied }`.
2. In `fn8`: call it in the save flow before `save_within_limit`, when `audio.normalize` is true and the clip has audio. Add the flag `--normalize on|off`. Print the gain on the `Saved` line, for example `audio -46.2 LUFS +29.0 dB`.
3. The size limit stays a check that can fail: the new audio packets have the same bitrate, and `save_within_limit` still measures the file.

## Acceptance (fail when a limit is exceeded)

1. Loudness accuracy: for 3 test signals made in the test (a 1 kHz sine at -23 dBFS, pink noise at -30 dBFS, a signal with 10 s of silence and 5 s of noise), the measured loudness is within 0.5 LU of FFmpeg's `ebur128` filter (`%LOCALAPPDATA%\fn8-dev\ffmpeg-8.1.3-lgpl-shared-20261130\bin\ffmpeg.exe`). Write the reference values into the test after you measure them, and say how in a comment.
2. Gain rules: a quiet clip (-46 LUFS, peak -31 dBFS) gets +30 dB (the cap): result about -16 LUFS. A clip with a high peak gets less gain and its peak stays at or below -1.0 dBFS. A silent clip gets no gain.
3. A/V sync after normalization: the onset test of WP-M1 (a tone that starts 500 ms after video time zero) still decodes at 500 ms within 3 ms.
4. A synthetic end-to-end run (`fn8 --synthetic ... --save-after ... --no-sound --no-clipboard --mic off`) saves a clip that passes `scripts/check_clip_playback.py`, and the `Saved` line shows the gain.
5. Save time with normalization for 20 MB / 30 s and 50 MB / 30 s: report it. It must stay at or below 1 s (PLAN section 7).
6. `cargo clippy -p fn8-media -p fn8 --all-targets -- -D warnings` and `cargo test -p fn8-media -p fn8` pass.

## Rules

COMMON.md applies. Never open the microphone (`--mic off` in every run). No audio output.
