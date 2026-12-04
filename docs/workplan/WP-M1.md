# WP-M1: MP4 mux with size check, AAC encoder

Lane: Gemini 4 Carbon, thought level high (agy). Wave 1. Depends on: nothing.

## Goal

Turn the packets of one clip into an MP4 that plays in Discord and is never larger than the limit. Encode audio to AAC-LC. A save must not re-encode video, so the game sees no extra GPU work.

## Your files

- `crates/fn8-media/**`

## Read first

1. `docs/PLAN.md` sections 5.5 to 5.7.
2. `docs/research/audio-mux-hotkey.md` (OBS replay-buffer save, size-fit math, AAC notes).
3. `docs/dev-setup.md`.
4. The API in `crates/fn8-media/src/lib.rs` and `fn8_types::media::{ClipPackets, Packet, AudioChunk, StreamInfo}`.

## Deliver

The API in `crates/fn8-media/src/lib.rs`. Details:

1. One time zero for both streams: the `time` of `clip.video[0]`. Audio before it is dropped. This keeps audio and video in sync.
2. `movflags=+faststart`, so `moov` comes before `mdat` and Discord can preview the clip.
3. Write `<out>.part`, then rename. On an error, leave no `.part` file and no partial output.
4. `save_within_limit`: if the file is still over the limit after 3 removed GOPs, keep the last file and return `over_limit = true`. The recorder then shows an error.
5. `AacEncoder`: FFmpeg native `aac` encoder, AAC-LC, 128 kbps default, 1024-sample frames. Handle the encoder delay (priming samples) so that the audio start lines up with video.

Test fixtures need real H.264 packets. Make them in test code from synthetic NV12 frames. Use `h264_mf` (Media Foundation) if it works headless. Otherwise use `h264_nvenc` and mark those tests `gpu_`. Do not depend on `fn8-encode` (another agent writes it now).

## Acceptance (tests that fail when a limit is exceeded)

1. Round trip: mux a 10 s clip, then read it back with libavformat. Fails unless: duration is 10 s within 1 frame, the first video frame is a keyframe, the streams are h264 and aac, and the top-level box order has `moov` before `mdat`.
2. A/V sync: audio packets that start 300 ms before the first video keyframe. After mux, the audio start time is within one AAC frame (21.3 ms) of video time zero.
3. Size table test: for a list of limits from far above to far below the clip size, `save_within_limit` gives a file at or below the limit whenever `over_limit` is false. When the limit is between the full size and one GOP less, `gops_dropped >= 1`.
4. No `.part` file remains after success or after an error (test an error by writing to a folder that does not exist).
5. `AacEncoder`: 1 s of a 440 Hz sine at 48 kHz gives packets with duration 1024, increasing `time`, and 47 or 48 packets after `flush`.
6. `AacSink` delivers packets to a test `PacketSink`.
