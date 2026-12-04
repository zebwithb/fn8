# WP-R2: research, smooth motion for clips

Lane: Opus 5.5, thinking low (omp). Wave 2. Depends on: nothing.

## Goal

The owner asked: "One time I saw an overwatch clip being able to be so smooth, i wonder what tech they used to make it seem so incredibly fluid despite it being a 60fps clip or 30fps clip."

Find out what makes those clips smooth, and what fn8 could do to give the owner the same result. First sources the integrator found (read them, then go further):

- https://anima.nz/ai-motion-blur/ (record at a high frame rate, interpolate with RIFE or SVP, then blend the extra frames into 60 fps: motion blur without the artifacts of motion vectors)
- https://ctt.cx/video/smoothie/smoothievsblur/ (the tools `blur`, `Smoothie`, `teres`: VapourSynth plus FFmpeg)
- https://github.com/couleur-tweak-tips/smoothie-rs, https://github.com/f0e/blur

## Questions

1. What do these tools do, step by step (frame blending, weights, interpolation, pre-interpolation)? What input do they need (recording frame rate)?
2. Options for fn8, each with: quality, export time for a 30 s 900p60 clip on the owner's PC (RTX 4070, Ryzen 7 5800X3D), cost during play, effect on the 20 MB limit, license fit, and the work to build it:
   - a. Export-time interpolation to a high rate, then blending to 60 fps: FFmpeg `minterpolate` plus `tmix`; RIFE (for example `rife-ncnn-vulkan`); NVIDIA Optical Flow FRUC.
   - b. Recording at 120 to 240 fps and blending on export: the extra capture and encode cost during play (the FPS cost is fn8's main goal, target 2 to 3%), and the ring memory.
   - c. Anything better that you find.
3. Licenses: fn8 ships FFmpeg as an LGPL build and must not include GPL code. Name the license of each tool and model.

## Demo

Make short demos (5 s each, no audio) from one owner clip, so the owner can compare:

1. Copy one clip from `%USERPROFILE%\Videos\fn8\Overwatch\` (the newest one with camera motion) into `scratch/r2/`. Strip the audio (`-an`): the clips contain the owner's and friends' voices. Never modify the original.
2. Variants: original; FFmpeg `minterpolate` to 240 fps, then blended to 60 fps; RIFE to 240 fps, then blended to 60 fps (only if a portable build runs without an install). Encode each at the 20 MB budget rate for 30 s (4.94 Mbps, 900p60) so the comparison is fair.
3. Put the files in `scratch/r2/` and list them with their sizes and processing times. Never play them (desktop rule): the integrator shows them to the owner.

## Your files

- `docs/research/smooth-motion.md` (new)
- `scratch/r2/**` (gitignored, demo files and downloaded portable tools)

## Rules

COMMON.md applies: nothing visible or audible, no installs (a portable zip in `scratch/r2/` is fine), no microphone, commit only `docs/research/smooth-motion.md` on your branch. Give sources with links for each claim.

## Acceptance

1. `docs/research/smooth-motion.md` answers the 3 questions with sources, and ends with one recommendation and its counted cost (files or crates to change, export time, cost during play).
2. The demo files exist with the measured times, or the report says exactly why a variant could not run.
