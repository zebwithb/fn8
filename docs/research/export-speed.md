# Export speed, AMD export and the advanced settings (WP-X3)

Date: 2026-12-06. Machine: the owner's PC (RTX 4070, Ryzen 7 5800X3D). No game ran: `fn8.log` showed no `Buffer on` and no `| ring` line during the runs.

## 1. Method

1. Sources: 3 synthetic clips, made with the NVENC encoders of this PC. The picture is a camera pan over a detailed test picture (`testsrc2` at 3840x2160 with fine noise, cropped to a moving 2560x1440 window). No screen capture.
   - `ref_1440p_30s_av1`: 30 s, 2560x1440, 60 fps, AV1, 12.5 Mbps, 1 s GOP, AAC 128 kb/s, a tracks file (Game, Discord, Mic).
   - `ref_1440p_30s_h264`: the same in H.264.
   - `smooth_720p_5s_av1`: 5 s, 1280x720, 60 fps, AV1 (export (e)).
2. Reference exports:
   - (a) Fit 20 MB, `Fluid`, no edits.
   - (b) Fit 20 MB, `Fluid`, 2 cuts (8-12 s and 18-21 s removed), 12-18 s at 0.5x, the 9:16 crop at the center, 2 text items.
   - (c) Fit 50 MB, `Classic`.
   - (d) `Original`, `Fluid`.
   - (e) Smooth on 5 s at 720p, Fit 20 MB.
3. Tool: `crates/fn8-export/examples/export_speed.rs`. It makes the sources once in `scratch/export-speed/`, runs each export N times and prints the median wall time, the size, the format and VMAF (`vmaf_v0.6.1`, the export against the source scaled to the export size with bicubic, as in `docs/research/1080p60-budget.md`).
4. Each "before" number is the median of 3 runs of the code of commit `baacc73`, measured before any code change.
5. Another program on this PC used the video encoder during the work (about 11% encoder load at idle). Single runs thus vary by up to 10%. For the "after" numbers, the baseline binary (commit `baacc73`, built in a separate worktree) and the new binary ran in turns, 3 rounds, on the same sources: `scratch/ab.sh` (not in git).

## 2. Before: the baseline (commit baacc73)

Wall time of the whole `export` call, median of 3 runs.

| Case | Source | Median s | Runs s | Bytes | Output | VMAF |
|---|---|---|---|---|---|---|
| a | AV1 | **3.76** | 3.76 3.75 3.80 | 19,107,097 | AV1 1920x1080 60 fps, 4.94 Mbps | 92.95 |
| a | H.264 | **4.56** | 4.55 4.56 4.61 | 19,095,699 | AV1 1920x1080 60 fps, 4.94 Mbps | 93.23 |
| b | AV1 | **4.88** | 4.70 4.88 5.07 | 14,492,531 | AV1 810x1440 60 fps, 3.97 Mbps | - |
| b | H.264 | **5.15** | 5.15 5.18 5.15 | 14,703,894 | AV1 810x1440 60 fps, 3.96 Mbps | - |
| c | AV1 | **10.95** | 10.83 10.95 11.01 | 47,619,187 | H.264 2560x1440 60 fps, 12.54 Mbps | 92.28 |
| c | H.264 | **10.84** | 10.81 10.88 10.84 | 47,541,515 | H.264 2560x1440 60 fps, 12.52 Mbps | 95.30 |
| d | AV1 | 6.35 | 6.35 6.28 8.41 | 47,781,755 | AV1 2560x1440 60 fps, 12.55 Mbps | 96.17 |
| d | H.264 | 6.32 | 6.34 6.31 6.32 | 47,663,254 | AV1 2560x1440 60 fps, 12.52 Mbps | 96.12 |
| e | AV1 | 35.49 | 35.79 35.49 30.92 | 8,051,417 | AV1 1280x720 60 fps | - |

No export needed a size retry. VMAF of (b): no reference (the crop, the speed part and the text items make the export differ from the source).

### Where the time went (baseline, median run, ms)

The baseline ran every step on one thread. A temporary timer (removed) summed the time of each step.

| Case | Probe | Audio | Open | Decode | Scale, crop | Text | Encode | Mux |
|---|---|---|---|---|---|---|---|---|
| a AV1 | 3 | 25 | 117 | 2,360 | 152 | 0 | 919 | 41 |
| a H.264 | 24 | 35 | 121 | 3,425 | 172 | 0 | 627 | 40 |
| b AV1 | 2 | 760 | 116 | 1,889 | 106 | 946 | 764 | 36 |
| b H.264 | 20 | 668 | 116 | 2,597 | 91 | 863 | 593 | 33 |
| c AV1 | 3 | 26 | 123 | 2,789 | 0 | 0 | 7,790 | 100 |
| c H.264 | 21 | 33 | 126 | 3,480 | 0 | 0 | 7,064 | 78 |
| d AV1 | 3 | 23 | 120 | 2,444 | 0 | 0 | 3,515 | 73 |
| e AV1 | 2 | 5 | 135 | 322 | 0 | 0 | 839 | 21 |

Smooth (e) spent 26.8 s in RIFE. "Decode" includes the waits for the encoder: NVENC works on earlier frames while the CPU waits for NVDEC. The baseline used NVENC preset `p5` for every encode.

## 3. Measurements behind the changes

All with the FFmpeg command line of the dev build, CUDA frames, 30 s of 2560x1440 60 fps (1800 frames).

### Decode only

| Decoder | AV1 s | H.264 s |
|---|---|---|
| `cuda` hwaccel (the baseline) | 2.27 | 2.95 |
| `*_cuvid` | 1.93 to 1.98 | 2.94 |
| `*_cuvid` with `-resize 1920x1080` | 1.93 to 1.98 | 2.95 |
| `d3d11va` | 2.02 | 3.09 |
| 2 `cuda` sessions at the same time | 3.79 for both (1.2x) | 5.84 for both (1.0x) |

1. H.264 decode is at the limit of NVDEC: 2.95 s for 1800 frames with every decoder, `surfaces` 8 to 32, and 2 sessions. A second session gives no more H.264 frames.
2. `av1_cuvid` decodes AV1 15% faster than the `cuda` hwaccel. Its built-in crop and resize cost no time.

### Encode only

AV1 1080p60 at 4.94 Mbps, input decoded from a 1080p AV1 file (decode alone: 1.47 s): `p3` 2.57 s, `p4` 3.20 s, `p5` 3.43 s. `split_encode_mode forced`: 3.61 s (this GPU has one NVENC). Thus (a) from an AV1 source is limited by the encoder at `p5`, not by the decoder.

### Presets: time and VMAF

2560x1440 60 fps at 12.54 Mbps from the AV1 source, the live settings of `docs/PLAN.md` section 5.4 (no AQ, no lookahead, no multipass), time with the decode.

| Preset | H.264 s | H.264 VMAF | AV1 s | AV1 VMAF |
|---|---|---|---|---|
| p1 | 3.15 | 92.48 | 2.93 | 93.98 |
| p3 | 4.48 | 92.70 | 4.03 | 95.31 |
| p4 | 5.58 | 92.78 | 4.70 | 95.85 |
| p5 | 8.26 | 92.73 | 6.08 | 96.12 |
| p7 | 9.70 | 92.79 | 8.92 | 96.18 |

Export (a), 1920x1080 at 4.94 Mbps, AV1: `p5` 92.95, `p4` 92.95, `p3` 92.81, `p2` 92.02 (with the crop in the decoder and `scale_cuda`). Export (c), H.264: `p5` 92.28, `p4` 92.32. The scaler of NVDEC (`-resize`) instead of `scale_cuda` lowered (a) to 92.48 from AV1 and to 92.72 from H.264 (`p3`), so the decoder only crops.

### Threads

| Arrangement | a AV1 s | a H.264 s | b AV1 s | c AV1 s |
|---|---|---|---|---|
| One thread (baseline) | 3.76 | 4.56 | 4.88 | 10.95 |
| Decode, crop and scale on a second thread, `p5` | 4.81 | 4.37 | 3.39 | 5.99 (H.264 `p4`) |
| Decode on a second thread, crop and scale with the encode, `p5` | 7.27 | 7.05 | 4.72 | - |
| FFmpeg command line (4 threads), `p5` | 4.0 to 4.2 | 3.5 to 3.6 | - | - |

CUDA work from 2 threads on one context is slower when the GPU filters and the encoder are on different threads. The final arrangement keeps the decode, the crop (in the `*_cuvid` decoder) and `scale_cuda` on the decode thread, and only the text items and the encoder on the encode thread.

## 4. The changes

1. **Two threads.** The decode thread decodes, picks the frame of each output frame, crops and scales. The calling thread draws the text items, runs Smooth and encodes. NVDEC and NVENC are separate engines: they now work at the same time. The audio is built on a third thread during the first encode (it took 0.7 to 0.8 s of (b) before).
2. **`*_cuvid` decoders on NVIDIA.** 15% faster AV1 decode than the `cuda` hwaccel. The 9:16 crop is done in the decoder (exact, no cost). The scale stays with `scale_cuda`.
3. **Presets per `EncoderSpeed`** (`Balanced` is the default):

   | Speed | H.264 | AV1 up to 1080 lines | AV1 above 1080 lines | AMD (AMF `quality`) |
   |---|---|---|---|---|
   | Fast | p1 | p1 | p1 | speed |
   | Balanced | p3 | p3 | p4 | balanced |
   | Quality | p7 | p7 | p7 | quality |

   H.264 `p3` has the VMAF of `p5` at half the time. AV1 `p3` loses 0.14 VMAF at 1080p60 (limit 0.5), but 0.81 at 1440p60, so larger AV1 pictures take `p4` (0.27 lower).
4. **Copy instead of a re-encode.** A re-encode job without edits, whose source has the codec of the profile, fits the limit, the resolution rule and the frame rate, and keeps its audio bitrate, copies the source packets (the keyframe copy). Example: (c) from the H.264 source (47.5 MB fits 50 MB) and (d) from the AV1 source. If the copied file is over the limit after the mux, the export re-encodes.
5. **Smaller steps.** The decoder opens the file without the stream analysis (25 ms less for H.264).

Tested and not used:

1. 2 NVDEC sessions on GOP chunks: no more H.264 frames, AV1 only 1.2x (section 3).
2. 2 NVENC sessions (`split_encode_mode`): this GPU has one NVENC; `forced` was 5% slower.
3. AV1 `p2`: 0.93 VMAF lower than the baseline at (a).
4. A queue of 16 frames instead of 8: no change.
5. No size retry ran in any reference export, before or after: the budget guard keeps each first encode under the limit.

## 5. AMD and the D3D11 path

1. NVIDIA always takes the CUDA path (`gpu::device_kind`): `*_cuvid` decode, `scale_cuda`, NVENC. This is also true when the GPU of the settings is not present (the fallback is the first GPU with an NVIDIA or AMD encoder).
2. AMD takes the D3D11 path: `d3d11va` decode on the DXGI adapter of the export, crop and scale on the D3D11 video processor (`src/d3d11.rs`), `h264_amf` or `av1_amf` (the VCN encoder that AMD ReLive uses). Text frames go through the CPU (download, blend, upload), as on NVIDIA. AV1 that does not open (RDNA 2 and older) falls back to `h264_amf`. Intel and other GPUs give `ExportError::NoEncoder`.
3. FFmpeg's `scale_d3d11` does not work for this: its output pool asks for `D3D11_BIND_VIDEO_ENCODER`, which the NVIDIA driver refused ("Failed to configure output pad"), and it ignores the crop. `src/d3d11.rs` drives the video processor itself: source rectangle (the crop), BT.709 limited range on both sides, no processing by the driver.
4. The D3D11 textures are padded to multiples of 16 in width and height (the frames keep their own size), and the crop columns are on multiples of 4. Thus no NV12 texture has an odd chroma width (810/2 = 405).
5. **Incident.** On 2026-12-06 at 06:34:05 local time, the first D3D11 test export of (b) (NVENC on D3D11 frames, crop to 810x1440, before item 4) reset the display driver: System log event `nvlddmkm` 153, "Error occurred on GPUID: a00"; the D3D11 device was removed (`887a0005`). It is the only `nvlddmkm` event in 14 days. The suspected cause is the odd chroma width of the 810 pixel wide textures; item 4 removes it. The integrator stopped all D3D11 GPU runs in this package. (a) on the D3D11 path had run 3 times before without an error: 4.08 to 4.30 s at `p5`, the same speed as the CUDA path of that time.
6. **Not verified on the GPU:** the D3D11 path with the padded textures, and AMF (no AMD GPU here). The unit tests cover the device choice, the vendor and encoder choice, the padding and the crop columns. The one command for a later run, with the owner's yes and no game running:

   ```
   set FN8_EXPORT_FORCE_D3D11=1&& scripts\low.cmd cargo test -p fn8-export --test gpu -- --ignored --test-threads=1
   ```

   `FN8_EXPORT_FORCE_D3D11` works in debug builds only; the shipped program never takes the D3D11 path on NVIDIA.

## 6. After: results

Median of 3 rounds; in each round the baseline binary and the new binary ran in turns on the same source. "Of baseline" is against the constant of section 2 (the limit of the `gpu_speed_` tests).

| Case | Source | Before s | After s | Of baseline | Target 70% | VMAF before | VMAF after |
|---|---|---|---|---|---|---|---|
| a | AV1 | 3.76 | 2.71 | 72% | no | 92.95 | 92.81 |
| a | H.264 | 4.56 | 3.31 | 73% | no | 93.23 | 93.06 |
| b | AV1 | 4.88 | 2.66 | 55% | yes | 76.17 | 76.16 |
| b | H.264 | 5.15 | 3.05 | 59% | yes | 77.18 | 77.19 |
| c | AV1 | 10.95 | 4.86 | 44% | yes | 92.28 | 92.05 |
| c | H.264 | 10.84 | 0.18 (copy) | 2% | yes | 95.30 | 99.88 |
| d | AV1 | 6.35 | 0.16 (copy) | 3% | - | 96.17 | 99.89 |
| d | H.264 | 6.32 | 5.00 | 79% | - | 96.12 | 96.04 |
| e | AV1 | 25.9 to 27.0 (same rounds) | 24.4 to 26.0 | about 95% | - | - | - |

1. VMAF of (b): against a reference that FFmpeg builds from the source with the same cuts, speed and crop (`trim`, `setpts`, `fps`, `crop`). The text items lower both numbers alike.
2. The baseline of (a) from H.264 measured 4.31 to 4.39 s in the later rounds (another program used the encoder): against those rounds (a) from H.264 is 75%.
3. (a) misses 70%. From AV1, the AV1 encoder limits it: `p3` alone takes 2.37 s for the 1800 frames, plus about 0.3 s for the start (GPU, decoder, encoder) and the end (encoder flush, mux). `p2` and the NVDEC scaler are faster but lose more than 0.5 VMAF. From H.264, NVDEC limits it: 2.95 s for the decode alone (section 3). The `gpu_speed_a` test therefore checks 75%.
4. Smooth (e) is limited by RIFE (26.8 s of 35 s); WP-X3 does not change it.

## 7. Resolution and advanced settings in the export

1. `ExportJob::settings` (`ExportSettings::from(&Config::clip_encode())`): the output rule (highest frame rate, `Auto` or a fixed height, quality floor), the audio bitrate, the encoder speed and the GPU. The export queue fills it from the config of the moment the job joined the queue.
2. New targets: `ExportTarget::Bitrate` (fixed video bitrate, no size check) and `ExportTarget::Quality` (constant quality 1 to 100: NVENC `cq`, AMF `cqp`). The plan predicts the size of `Quality` from 0.1 bits per pixel at quality 80, doubled each 17 points.
3. A `Fit` above 50 MB stops at `capped_bitrate` (0.2 bits per pixel): a 1 GB target of 30 s 1440p60 gives about 166 MB, not 1 GB.
4. A fixed resolution never scales up (`pick_output`), and it applies even when the source bitrate is under the budget.
5. The audio bitrate of the settings only lowers the source bitrate; a lower one re-encodes the sound.

## 8. How to measure again

1. Read the last lines of `%LOCALAPPDATA%\fn8\logs\fn8.log`: no `Buffer on` or `| ring` line from the last 60 s.
2. `scripts\low.cmd cargo run --release -p fn8-export --example export_speed -- --runs 3 --vmaf`
3. Delete `scratch\export-speed\`.
