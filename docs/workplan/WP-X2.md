# WP-X2: export of every edit (speed, crop, text, track mix) and the Smooth export

Lane: Opus 5.5, thinking high (omp). Wave 3. Depends on: WP-X1, WP-A4, WP-E1, WP-R2 (merged). Contract on master: `crates/fn8-types/src/edit.rs` (`ClipEdits`, commit `a76ba46`). WP-U3 builds the editor UI at the same time.

## Goal

The owner asked for more editing in the editor (2026-12-04): cuts, volume and mute per track (Game, Discord, Mic), speed, 9:16 crop for TikTok or Shorts, and text on the video. The owner approved the design ("the editor design is a good upgrade") and the smooth export demo ("the smooth demo is nice"). `fn8-export` today exports cuts at 1x only. Make it export every field of `ClipEdits`, and keep every export inside its size target (Discord: 20 MB free, 50 MB Nitro Basic; 1 MB = 1,000,000 bytes).

The FPS cost stays fn8's main goal: an export runs only when the owner exports, never during play by itself. The Smooth export uses the GPU for minutes: run its helper at below-normal priority.

## Your files

- `crates/fn8-export/**`
- `scripts/publish.ps1` (ship the RIFE files), `scripts/dev-setup.ps1` and `docs/dev-setup.md` (pin the RIFE download with its SHA-256, like FFmpeg)

Read-only: everything else. WP-U3 changes `ExportRequest` to carry `edits: ClipEdits` and owns `crates/fn8-ui`; the integrator connects `RealBackend::export_clip` and `predict_export` to your new API at merge. So keep the call simple: one function that takes the source, the output path, the `ClipEdits`, the target and the profile.

## Deliver

1. `ExportJob` takes `edits: ClipEdits` instead of `segments` (clean cutover in your crate). `plan()` uses the edits: the export length after speed (`output_ms`), the picture after the crop, and an estimate of the export time.
2. **Speed:** each kept segment at its speed: the video retimed (a 0.5x part shows each frame twice, a 2x part drops frames; constant frame rate out), the sound with `atempo` so the pitch stays.
3. **Crop 9:16:** a full-height crop at `crop_9x16` (left edge as a part of the free width), on the GPU before the scale; width 9/16 of the height, even; never scaled up (spec 6.11).
4. **Text:** each text item drawn on the video between its times (clip times mapped through the speed and the cuts), Cascadia Mono Bold, white with a black edge, height `TextSize::height_fraction` of the export picture, centered at `x`, `y`. Find the font on Windows 11 (`C:\Windows\Fonts`); if FFmpeg `drawtext` is not in the LGPL build, rasterize the text yourself and overlay it; if that needs a new workspace dependency, write a contract change request and say which crate and license.
5. **Track mix:** for a clip with a `.tracks.m4a` (`fn8_types::tracks`), mix the tracks with their gain and mute (apply the stored `fn8_gain_db` first, then the lane gains), limit at -1 dBFS, no loudness rule again (spec 13.4 rules 5 and 6). An old clip uses its own sound with `mix_gain_db` and `mix_muted`. All tracks muted gives a silent track (Discord needs one track).
6. **Smooth** (`docs/research/smooth-motion.md`): RIFE v4.6 (`rife-ncnn-vulkan`, MIT) to 4x the frame rate, then `tmix=frames=4` equal weights and back to the clip rate, then the normal encode inside the target. Run `rife-ncnn-vulkan.exe` hidden at below-normal priority, frames through a pipe or a temporary folder that is deleted. Progress and Cancel keep working (cancel stops the helper and removes temporary files). Ship the exe, `vcomp140.dll`, the `rife-v4.6` model and its LICENSE: `dev-setup.ps1` downloads the pinned Windows release (20221029) into `.dev`, `publish.ps1` copies the 4 items into the package, and `fn8-export` finds them next to `fn8-ui.exe` (or in `.dev` for tests).
7. `Save copy` stays a keyframe copy and refuses edits that are not `is_cuts_only()` with a typed error.

## Rules

COMMON.md applies. GPU runs (invisible) under 60 s each, tests `gpu_` and `#[ignore]`, except one Smooth test that may run up to 120 s; give it its own name and say so. Synthetic clips only (`fn8.exe --synthetic` or FFmpeg test sources); never read the owner's clips. No sound output.

## Acceptance (fail when a limit is exceeded)

1. Every export below is under its target, passes `scripts/check_clip_playback.py`, and `plan()` predicts its size within 10% and its length within 1 frame.
2. Speed: a 10 s 1x + 10 s 2x + 10 s 0.5x export lasts 10 + 5 + 20 s within 1 frame; a 1 kHz tone keeps 1 kHz (dominant frequency within 2%) in each part.
3. Crop: a 1600x900 clip with `crop_9x16 = Some(0.5)` gives 506x900; the pixels come from the center (a test pattern with known columns).
4. Text: a text item appears only between its mapped times and only inside its box (pixel test on 3 frames).
5. Track mix: with 3 tone tracks, muting Mic removes its tone (more than 40 dB down), +6 dB on Game raises it 6 dB within 0.5 dB, and the peak stays at or below -1 dBFS.
6. Smooth: a 5 s 60 fps synthetic clip with motion exports at 60 fps with the right frame count; report the export time and scale it to a 30 s clip. Cancel during Smooth stops within 1 s and leaves no temporary files.
7. `publish.ps1` dry run into `scratch/` contains the 4 RIFE items; `dev-setup.ps1` verifies the SHA-256.
8. `cargo clippy -p fn8-export --all-targets -- -D warnings`, `cargo test -p fn8-export` and the `gpu_` tests pass.
