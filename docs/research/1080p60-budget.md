# 1080p60 inside 20 MB: measurement (WP-Q2)

Date: 2026-12-05. Machine: owner PC, RTX 4070, while the owner played Overwatch (GPU and CPU not idle).

## 1. Question

Can a 30 s clip stay at 1920x1080 and 60 fps inside the Discord free limit (20,000,000 bytes) and look better than today's 1600x900 at 60 fps?

Answer: yes, with AV1. AV1 at 1080p60 with the live settings scores 82.2 VMAF. Today's H.264 900p60 scores 75.0. H.264 at 1080p60 does not beat 900p60.

## 2. Method

1. Source: `CSGO` from the Xiph.org Derf collection, Twitch set (https://media.xiph.org/video/derf/), 1920x1080, 60 fps, 4:2:0, first 1800 frames (30 s). License: "These video game recordings are placed in the public domain" (https://media.xiph.org/video/derf/twitch/copyright.txt). It has fast camera turns and a HUD. No owner clip existed in `scratch/q2/` of the main checkout.
2. Encoder: FFmpeg 8.1.3 LGPL from `.dev`, NVENC on the RTX 4070. Video target 4,940 kbps (`docs/PLAN.md` section 5.6). Audio: AAC-LC 128 kbps (silent track, so the audio part is smaller than in a real clip: see section 4).
3. Live settings (`docs/PLAN.md` section 5.4): `-rc vbr -b:v 4940k -maxrate 4940k -bufsize 4940k -g 60 -forced-idr 1 -bf 0 -preset p5 -tune hq`, no AQ, no lookahead, no multipass.
4. Export settings: `-rc vbr -b:v 4940k -maxrate 7410k -bufsize 9880k -g 60 -preset p7 -tune hq -multipass fullres -rc-lookahead 32 -spatial-aq 1 -temporal-aq 1 -bf 3 -b_ref_mode middle`.
5. Scores: VMAF `vmaf_v0.6.1` and XPSNR against the source. Candidate 1 is scaled to 1920x1080 (bicubic) before scoring, as a player does. "1% low" is the mean of the 18 worst frames.
6. Playback: `scripts/check_clip_playback.py` (headless Edge). The script only accepts H.264 in its format checks. The browser checks (load, duration, playback, audio decode) are the ones that count for AV1 and HEVC.
7. Encode time per frame: the run time of the encode to a null output, minus the run time of the same pipeline without the encoder (Y4M read, and the scale for candidate 1), divided by 1800. Best of 3 runs. NVENC works in a pipeline, so this is throughput, not latency. It includes the frame upload from system memory, which fn8 does not do (fn8 gives D3D11 textures). Thus it is an upper bound.

Scripts and logs: `scratch/q2/run.py`, `score.py`, `timing.py`, `enc.json`, `score.json`, `timing.json` (gitignored).

## 3. Results

| # | Candidate | Size (bytes) | VMAF mean | VMAF 1% low | XPSNR Y / U / V (dB) | Encode time per frame | Playback (Edge) | 60 fps CFR |
|---|---|---|---|---|---|---|---|---|
| 1 | H.264 1600x900 live (today) | 18,046,242 | 75.05 | 51.83 | 28.67 / 39.35 / 41.16 | 1.20 ms | Pass | Pass |
| 2 | H.264 1920x1080 live | 18,470,861 | 74.42 | 46.79 | 28.27 / 38.65 / 39.59 | 2.33 ms | Pass | Pass |
| 3 | H.264 1920x1080 export | 19,536,638 | 71.57 | 37.27 | 28.20 / 39.09 / 39.99 | not measured (export) | Pass | Pass |
| 4 | AV1 1920x1080 live | 18,626,110 | **82.20** | 56.75 | 29.31 / 39.78 / 40.63 | **0.85 ms** | Pass | Pass |
| 5 | AV1 1920x1080 export | 19,825,572 | 81.99 | **56.83** | 29.52 / 39.96 / 40.76 | not measured (export) | Pass | Pass |
| 6 | HEVC 1920x1080 export (reference) | 19,793,679 | 80.17 | 55.99 | **29.74 / 40.44 / 41.06** | not measured (export) | Pass (2 dropped frames) | Pass |

Notes:

1. All six files are under 20,000,000 bytes, at 60/1 fps with constant packet durations.
2. Export wall times for 1800 frames, from the Y4M source: H.264 14.8 s, AV1 11.7 s, HEVC 17.4 s.
3. The worst frames of every candidate are in the same fast turn (frames 704 to 721). AV1 live has its worst frame at 540.
4. The encode times are noisy, because the owner's game used the same GPU. The 3 runs of candidate 4 gave 3.75 s, 5.31 s and 8.03 s in total. The order (AV1 < H.264 900p < H.264 1080p) held in the best run and in the first single run (0.87 ms, 1.52 ms, 2.36 ms).
5. My first encodes had no BT.709 color tags in the stream (the check failed on that tag only). A stream-copy remux with the `*_metadata` bitstream filters added the tags. The playback check then passed. The recorder already writes these tags.

## 4. Findings

1. **AV1 at 1080p60 beats today's 900p60 at the same size.** VMAF mean +7.2, 1% low +4.9, XPSNR Y +0.6 dB. It also has the lowest encode time per frame of the live candidates.
2. **H.264 at 1080p60 is not better than 900p60.** The mean is the same (74.4 against 75.0) and the 1% low is worse (46.8 against 51.8). The current `MIN_BITS_PER_PIXEL = 0.05` rule is correct for H.264.
3. **The export settings do not help at this bitrate.** H.264 export scored lower than H.264 live (71.6 against 74.4). AV1 export is equal to AV1 live. A probable cause: spatial and temporal AQ move bits to flat areas, which VMAF and PSNR do not reward. The crop in section 5 shows no clear visual gain either. [INFERENCE: not tested with AQ off and multipass on.]
4. **HEVC is not needed.** It is at the AV1 level, and Discord plays it only with hardware decode on Windows (https://codecs.wiki/docs/utilities/Discord).
5. Audio: the test track was silent AAC. A real 128 kbps track adds at most 480,000 bytes in 30 s. Candidate 4 then stays under 19,110,000 bytes. The budget in `budget.rs` already reserves the audio bitrate and a 5% margin.

## 5. Picture comparison

Frame 711 (fast turn, worst VMAF of candidate 3), center crop 640x540. From left: source, candidate 1, candidate 3, candidate 5.

File: `scratch/q2/compare_frame711.png` (not committed).

## 6. Recommendation

1. Record with **AV1 (`av1_nvenc`) and the live settings** at 1920x1080 60 fps when the GPU has an AV1 encoder (RTX 40 and newer). Keep H.264 and the 0.05 rule for GPUs without AV1.
2. Change the size rule to a codec-specific floor:
   - `MIN_BITS_PER_PIXEL_H264 = 0.05` (as today).
   - `MIN_BITS_PER_PIXEL_AV1 = 0.035`. 1080p60 at 4.94 Mbps is 0.0397, so a 30 s clip at 20 MB stays at 1080p60. 900p60 would need only 0.035 × 1600 × 900 × 60 = 3.02 Mbps.
   - `pick_output` takes the codec as a parameter.
3. Do not use the export settings for a re-encode to the 20 MB limit. Use the live settings with `-preset p7`. [INFERENCE: p7 without AQ was not measured.]

Counted work:

1. `crates/fn8-types/src/budget.rs`: codec-specific floor, new `pick_output` parameter, tests for both codecs (read-only for most packages: needs a contract change).
2. `crates/fn8/src/recorder.rs` and `crates/fn8-encode/src/nvenc.rs`: pick AV1 when the GPU supports it (both already map `VideoCodec::Av1` to `av1_nvenc`).
3. `crates/fn8/src/save.rs` and `crates/fn8-export/src/reencode.rs`: they hard-code `h264_nvenc` and must follow the clip codec.
4. `crates/fn8-ui/src/backend.rs` and `real.rs`: encoder text.
5. `scripts/check_clip_playback.py`: accept AV1 in the format checks.

Checks to add: one GPU test that the AV1 live encode of a fixture stays under the byte limit, and the playback check on an AV1 clip.

Risks:

1. **Older phones and PCs.** AV1 needs a decoder. Discord plays AV1 on all platforms since July 2025 (https://discord.com/blog/discord-patch-notes-july-7-2025), but phones without hardware AV1 decode use software decode, which can stutter at 1080p60 and drain the battery. [INFERENCE: not tested on a phone.] Keep an H.264 export option for these friends.
2. **Other apps.** Some messengers and editors do not accept AV1 in MP4. The H.264 export path above covers this.
3. **One source only.** These numbers come from one CS:GO sequence. Overwatch has more particles and more color. The owner should check one real clip (test 2 below).
4. **FPS cost.** AV1 encode time per frame was lower here. In-game FPS was not measured. The owner must measure it.

Tests that only the owner can do:

1. Record Overwatch with AV1 1080p60 and with H.264 900p60, and compare the FPS (PresentMon, `scripts/perf-ab.ps1`).
2. Send one AV1 clip in Discord and open it on a phone.
