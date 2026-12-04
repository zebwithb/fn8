# WP-Q2: measurement, 1080p60 inside 20 MB

Lane: Opus 5.5, thinking low (omp). Wave 2. Depends on: nothing.

## Goal

The owner asked (2026-12-04): "i'm wondering, if we keep 1080p resolution, 60fps if we can still achieve it within discord limits even with smart compression methods?"

Today a 30 s clip at the 20 MB limit gets 4.94 Mbps of video (`docs/PLAN.md` section 5.6). The size rule (`crates/fn8-types/src/budget.rs`, `MIN_BITS_PER_PIXEL = 0.05`) then picks 1600x900 at 60 fps (0.057 bits per pixel per frame), because 1920x1080 at 60 fps gives only 0.040. Find out, with measurements, which method gives the best picture at 1080p60 inside 20 MB, and whether it beats today's 900p60.

Facts the integrator checked:

- Discord plays AV1 attachments and embeds on all platforms since its patch notes of July 7, 2025 (https://discord.com/blog/discord-patch-notes-july-7-2025). HEVC plays only partly (needs hardware decode on Windows, https://codecs.wiki/docs/utilities/Discord).
- The owner's GPU (RTX 4070) has `av1_nvenc`, `hevc_nvenc` and `h264_nvenc`. The `.dev` FFmpeg 8.1.3 LGPL build has `libvmaf`, `ssim`, `psnr` and `xpsnr`. Its binaries are in `%LOCALAPPDATA%\fn8-dev\ffmpeg-8.1.3-lgpl-shared-20261130\bin`.
- The recorder encodes live with low-cost settings (no lookahead, no spatial or temporal AQ, no multipass: `docs/PLAN.md` section 5.4), because the FPS cost is fn8's main goal (target 2 to 3%). An export runs after the save, so it can use slower, better settings.

## Candidates, each at the 20 MB budget for 30 s (video 4.94 Mbps, audio 128 kbps)

1. H.264 1600x900 60 fps, live settings (today).
2. H.264 1920x1080 60 fps, live settings.
3. H.264 1920x1080 60 fps, export settings (preset p7, multipass, lookahead, spatial and temporal AQ).
4. AV1 1920x1080 60 fps, live settings.
5. AV1 1920x1080 60 fps, export settings.
6. HEVC 1920x1080 60 fps, export settings (reference only, Discord support is partial).

## Method

1. Source: a high-quality game sequence of at least 1080p60 with fast camera motion and a HUD. Find a public one (for example from the AOM, Xiph or Netflix test sets, or a lossless game capture with a license that allows testing), and name its source and license. If the file `scratch/q2/owner-source.mp4` appears in the main checkout (`C:\Users\Sam\.t3\projects\fn8\scratch\q2\`), also run on it: it is an owner clip at a higher bitrate. Never copy owner clips anywhere else, and never commit them.
2. Encode each candidate. Score each with VMAF (model `vmaf_v0.6.1`, against the source scaled to 1920x1080) and XPSNR. Also report the 1% lowest VMAF frames, because fast flicks show the damage.
3. Check every file: under 20,000,000 bytes, 60 fps CFR, plays in headless Edge (`scripts/check_clip_playback.py`; AV1 must decode there too).
4. Measure the encode cost of the live settings for candidates 1, 2 and 4: GPU encode time per frame (NVENC session), so the integrator can judge the FPS risk. Do not measure in-game FPS: that needs the owner.
5. Crops for the owner: the same frame (the worst motion frame) of candidates 1, 3 and 5 next to each other, as one PNG.

## Your files

- `docs/research/1080p60-budget.md` (new)
- `scratch/q2/**` in your worktree (gitignored)

## Rules

COMMON.md applies: nothing visible or audible, no installs, GPU runs under 60 s each, commit only the research document on your branch. Give a source link for each external claim.

## Acceptance

1. `docs/research/1080p60-budget.md` has a table with each candidate: size in bytes, VMAF mean and 1% low, XPSNR, encode time per frame, and pass or fail of the playback check.
2. It ends with one recommendation: the codec, settings and size rule change (for example a codec-specific `MIN_BITS_PER_PIXEL`), with the counted work (crates and files to change) and the risks (for example older phones decoding AV1).
3. The comparison PNG exists in `scratch/q2/`. Show it in the final report as a Markdown image with an absolute path.
