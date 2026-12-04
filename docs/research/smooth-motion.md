# Smooth motion for clips (WP-R2)

The owner asked: "One time I saw an overwatch clip being able to be so smooth, i wonder what tech they used to make it seem so incredibly fluid despite it being a 60fps clip or 30fps clip."

Short answer: the smooth clips use **frame blending**. A tool makes many frames per second (recorded or interpolated), then averages groups of them into each 60 fps output frame. This gives real-looking motion blur on moving parts, and static parts (the HUD) stay sharp.

## 1. What the tools do

Tools: `blur` (tekno), `Smoothie` / `smoothie-rs` (Couleur Tweak Tips), `teres` (Anima). All three use VapourSynth for the filters and FFmpeg to encode ([ctt.cx: Smoothie vs. blur](https://ctt.cx/video/smoothie/smoothievsblur/)).

Steps:

1. Optional deduplication: find duplicate frames (game stutter) and replace them with interpolated frames. Without this step, the output looks unsmooth at those points ([blur README](https://github.com/f0e/blur)).
2. Optional pre-interpolation: a slow, accurate AI model (RIFE) doubles or triples the frame rate first ([blur README](https://github.com/f0e/blur), [ctt.cx](https://ctt.cx/video/smoothie/smoothievsblur/)).
3. Interpolation: a fast method (SVP, motion vectors, or RIFE) raises the rate to a high value. blur recommends about 5x the input rate, and SVP stops at 10x ([blur README](https://github.com/f0e/blur)).
4. Frame blending: each output frame is a weighted average of the N high-rate frames in its time slot. "blur amount" 1 means all frames in the slot are blended. Weight functions: equal, gaussian, gaussian_sym, pyramid, vegas, ascending, descending, or custom ([blur README](https://github.com/f0e/blur), [anima.nz](https://anima.nz/ai-motion-blur/)).
5. Encode to the output rate (normally 60 fps).

Input needed: any rate works, but a higher recording rate gives fewer artifacts. blur says 60 fps input gives "occasionally ... smearing artifacts", and 120 to 180 fps recordings reduce them greatly ([blur README](https://github.com/f0e/blur)). The technique started with Minecraft players who recorded at 500+ fps and blended without interpolation ([anima.nz](https://anima.nz/ai-motion-blur/)). blur shows 60 fps interpolated to 600 fps looking comparable to real 600 fps footage ([blur README](https://github.com/f0e/blur)).

## 2. Options for fn8

Measured on the owner's PC (RTX 4070, Ryzen 7 5800X3D), 5 s cut of an owner clip at 1600x900, 60 fps. Times for 30 s are the 5 s time times 6 ([INFERENCE] linear scaling).

| Option | Quality | Export time, 5 s (measured) | 30 s (scaled) | Cost during play | 20 MB limit | License | Work |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Original (no blending) | Baseline | 1.4 s | about 8 s | None | Fits | LGPL | None |
| a1. FFmpeg `minterpolate` 240 fps, then `tmix` 4 frames, `fps=60` | Visible warping on fast motion (motion-vector blocks) [INFERENCE: typical for `mci`] | 511 s | about 51 min | None | Same CBR rate, fits | LGPL ([vf_minterpolate.c](https://github.com/FFmpeg/FFmpeg/blob/master/libavfilter/vf_minterpolate.c), not in the GPL list of [configure](https://github.com/FFmpeg/FFmpeg/blob/master/configure)) | Filter string only |
| a2. RIFE v4.6 (`rife-ncnn-vulkan`) 240 fps, then `tmix` 4, `fps=60` | Best of the tested ones [INFERENCE: owner must judge] | 31 s (23 s RIFE, rest PNG I/O) | about 3 min | None | Same CBR rate, fits | MIT ([rife-ncnn-vulkan](https://github.com/nihui/rife-ncnn-vulkan), [RIFE](https://github.com/hzwer/ECCV2022-RIFE)), ncnn BSD-3 | Ship a 2nd exe and models, pipe frames |
| a3. FFmpeg `fruc_vulkan` (NVIDIA Optical Flow hardware) 240 fps, then `tmix` | Between a1 and a2 [INFERENCE] | Not run (see below) | Not measured | None | Fits | LGPL filter, uses only the driver's `VK_NV_optical_flow` ([commits](https://github.com/FFmpeg/FFmpeg/commits/master/libavfilter/vf_fruc_vulkan.c), [joho-todai](https://joho-todai.com/en/ffmpeg-nvidia-gpu-frame-interpolation-vulkan/)) | Needs FFmpeg 8.2 or master build with Vulkan |
| a4. NVIDIA Optical Flow SDK `NvOFFRUC` (CUDA) | Like a3 | Not run | - | None | Fits | Closed, not redistributable ([SDK license](https://docs.nvidia.com/video-technologies/optical-flow-sdk/license/index.html), [ffmpeg-devel 2023](https://ffmpeg.org/pipermail/ffmpeg-devel/2023-January/305235.html)) | Rejected: license |
| b. Record at 120 to 240 fps, blend on export | Best (real frames, no artifacts) | Blend only, about 2 s [INFERENCE] | about 10 s | Capture and NVENC work scale with frame rate: about 2x at 120, 4x at 240 [INFERENCE]. Game must also reach that rate | Encode at the ring rate per second; at the same Mbps, each frame gets 2 to 4x fewer bits | n/a | Capture, ring and encoder settings change |

Notes:

1. Why a3 did not run: `fruc_vulkan` was merged into FFmpeg master in June to August 2026 ([commits](https://github.com/FFmpeg/FFmpeg/commits/master/libavfilter/vf_fruc_vulkan.c)). The `.dev` build (FFmpeg 8.1.3 LGPL shared) does not contain it, and it has no `ffmpeg.exe`. No portable build with it was found in this work package.
2. Option b and the FPS goal: fn8's main goal is the ShadowPlay level of 2 to 3% FPS cost (`docs/workplan/COMMON.md`). Doubling or quadrupling the capture and encode work goes against that goal [INFERENCE: not measured here]. Ring memory at a fixed bitrate does not change, but the quality per frame drops. To keep the quality per frame, the bitrate and ring size grow 2 to 4x. Also, 120 fps still needs interpolation for strong blur (blur recommends about 5x).
3. Size: blending removes fine detail in moving areas, so the encoder spends fewer bits there. All demos use the same CBR rate (4.94 Mbps), so the size is the same: about 2.97 MB per 5 s, which is about 17.8 MB per 30 s.
4. 30 fps clips: the same steps work. Use blur's formula to keep the look: new amount = old amount x (new fps / old fps) ([blur README](https://github.com/f0e/blur)).

## 3. Licenses

| Tool or model | License | Fits fn8 (LGPL FFmpeg, no GPL)? |
| --- | --- | --- |
| blur | GPL-3.0 ([repo](https://github.com/f0e/blur)) | No. Read only |
| smoothie-rs | GPL-3.0 ([repo](https://github.com/couleur-tweak-tips/smoothie-rs)) | No. Read only |
| teres | GPL-3.0 [INFERENCE: GitHub license field not checked] ([repo](https://github.com/animafps/teres)) | No |
| VapourSynth core | LGPL-2.1 [INFERENCE] | Yes, but it needs Python and plugins. Not needed |
| SVP / SVPflow | Proprietary, paid ([svp-team.com](https://www.svp-team.com/)) | No |
| MVTools | GPL-2.0 ([repo](https://github.com/pinterf/mvtools)) | No |
| FFmpeg `minterpolate`, `tmix`, `fps`, `fruc_vulkan` | LGPL-2.1+ | Yes |
| RIFE code and models (ECCV2022-RIFE, Practical-RIFE v4.x) | MIT ([ECCV2022-RIFE](https://github.com/hzwer/ECCV2022-RIFE), [Practical-RIFE](https://github.com/hzwer/Practical-RIFE)) | Yes |
| rife-ncnn-vulkan | MIT ([repo](https://github.com/nihui/rife-ncnn-vulkan)) | Yes |
| NVIDIA Optical Flow SDK `NvOFFRUC` | NVIDIA SDK license, binaries not redistributable | No |

## 4. Demo

Source: `Overwatch 2026-12-04 18-21-23.mp4` (newest clip, 1600x900, 60 fps, 29.4 s), seconds 24 to 29 (highest frame difference in the clip). Audio removed (`-an`). The original was only read. Every file: 1600x900, 60 fps, 300 frames, h264_nvenc p7 CBR 4.94 Mbps, no audio stream (checked with ffprobe). Not played.

| File in `scratch/r2/` | Size (bytes) | Processing time (5 s clip) |
| --- | --- | --- |
| `r2_1_original.mp4` | 2,968,631 | 1.4 s |
| `r2_2_minterpolate240_blend60.mp4` | 2,968,607 | 511 s |
| `r2_3_rife240_blend60.mp4` | 2,968,567 | 31.1 s (PNG extract + RIFE 22.9 s + blend and encode) |

Commands (demo used the system FFmpeg 6.0 GPL build for convenience; the filters used are LGPL):

```
ffmpeg -ss 24 -i <clip> -t 5 -an -c:v libx264 -crf 8 src_5s.mkv
ffmpeg -i src_5s.mkv -vf "minterpolate=fps=240:mi_mode=mci:mc_mode=aobmc:me_mode=bidir:vsbmc=1,tmix=frames=4:weights='1 1 1 1',fps=60" <ENC> r2_2.mp4
rife-ncnn-vulkan -i in -o out -m rife-v4.6 -n 1200 -j 2:4:4
ffmpeg -framerate 240 -i out/%08d.png -vf "tmix=frames=4:weights='1 1 1 1',fps=60,format=yuv420p" <ENC> r2_3.mp4
ENC = -c:v h264_nvenc -preset p7 -tune hq -rc cbr -b:v 4940k -maxrate 4940k -bufsize 9880k -g 120 -an
```

## 5. Recommendation

Add an optional "Smooth" export in fn8: RIFE v4.6 through `rife-ncnn-vulkan` to 4x the clip rate, then `tmix` (equal weights, 4 frames) and `fps=60`, then the normal 20 MB encode. Keep recording at 60 fps.

Why: it adds no cost during play (the main goal), it fits the 20 MB budget at the same rate, and its licenses (MIT, BSD-3, LGPL) fit. `minterpolate` is about 16x slower. Recording at 120 to 240 fps raises the FPS cost.

Counted cost:

1. Crates to change: 1 (`fn8-export`: a smooth step that pipes decoded frames to `rife-ncnn-vulkan.exe` and the result back into the FFmpeg filter graph with `tmix,fps=60`). Plus 1 setting in the config type (`crates/fn8-types`, contract change) and 1 UI toggle.
2. Files shipped: `rife-ncnn-vulkan.exe`, `vcomp140.dll`, the `rife-v4.6` model folder (about 6 MB [INFERENCE]).
3. Export time: about 3 min for a 30 s 900p60 clip (measured 31 s per 5 s, with PNG files on disk; a pipe instead of PNG files saves part of the 8 s I/O).
4. Cost during play: none. The export runs after the save. Run it at low priority so a running game keeps its GPU time [INFERENCE: GPU contention not measured].
5. Later: when an LGPL FFmpeg build with `fruc_vulkan` is available, measure it. It runs on the optical flow hardware and needs no extra exe.

Tests only the owner can do: watch the 3 demo files and say which looks best, and if the RIFE export time is acceptable.
