# WP-SB3: measure speaker separation (diarization) of the Discord track, on the CPU

Lane: Opus 5.5, thinking medium (omp). Depends on: WP-SB2 (subtitles engine on master). WP-D17 designs the screens at the same time. The engine package (WP-SB4) is briefed from your numbers.

## Goal

The owner said (2026-12-07): "the subtitles track must include editing for multiple speakers. discord may have more than one (edge case in parties), up to 5 or 6 (considering overwatch) -> and own subs. the UI might get messy, so it would be useful if we optimize the 'workspace'".

fn8 records Discord as ONE mixed track (process loopback of `Discord.exe` / `DiscordPTB.exe`). The mic is its own track. So the Discord voices must be split by voice on the PC.

## The owner's choices (form, 2026-12-07, binding)

1. "Automatic voice split, then I fix wrong lines by hand (measure it first on real clips)". You measure.
2. Speakers are `Speaker 1, 2, ...`, renamable, and fn8 remembers a voice so the name comes back in the next clip. Voice prints stay on this PC.
3. On the video: a color per speaker, hide a speaker, 2 lines stacked when 2 people talk at once. No name before the line.
4. This replaces the owner's choice of 2026-12-06 "no speaker labels".

## What to measure

1. **Engine:** `sherpa-onnx` 2.0.3 (already a dependency of `crates/fn8-subtitles`) offline speaker diarization: a pyannote segmentation model plus a speaker embedding model plus clustering (`offline_speaker_diarization.rs` of the crate). Try at least 2 embedding models (for example 3D-Speaker CAM++ or ERes2Net, and NeMo TitaNet small) with the int8 or fp32 segmentation model. Write each model's download URL, size, SHA-256 and license (the model card), and the duties that the license gives.
2. **Data:** 30 s windows with 1 to 6 speakers, the case of a game party. Use public data with a speaker truth (for example AMI, VoxConverse or LibriCSS; check the license allows this use) downloaded into `scratch/sb3/`, never committed. Make them sound like Discord: Opus 64 kbps or lower through the bundled FFmpeg, 48 kHz to 16 kHz, short turns, some overlap, game sound under the voices at a low level. Also run the owner's own clips that have a `Discord` track if any exist (the integrator found 4 tracks files in `%USERPROFILE%\Videos\fn8`; read only, copy the audio out). Their truth: none, so report only counts and timings for them, no text.
3. **Numbers per model** (each from a real run, 4 CPU threads, through `scripts/low.cmd`):
   - Diarization error rate (DER) and the count of speakers found against the truth, for 1, 2, 3, 4, 5 and 6 speakers.
   - The share of subtitle LINES that get the right speaker when you combine the result with the Parakeet word times of WP-SB2 (a line takes the speaker that covers most of its words). This is the number the owner feels.
   - Time per 30 s, peak RAM, load time.
   - With a fixed speaker count (the user says "5") against automatic count.
4. **Voice memory:** take the embedding of each found speaker; for the same person in 2 different windows, how often does cosine similarity pick the right stored voice among 6 stored voices? Give a threshold and its error rates (wrong name against no name).
5. **CPU only.** No CUDA, DirectML or other GPU provider (COMMON.md 2.10; the owner did not allow it).

## Deliver

1. `docs/research/subtitles-diarization.md`: the facts, the tables, the commands, linked sources, model licenses, and a recommendation (model, threshold, auto or fixed count, the rule that maps lines to speakers). Simplified Technical English. No transcript text and no personal data.
2. Your final message: the tables, the recommendation, and the exact list of downloads (the integrator removes them later).

## Your files

- `docs/research/subtitles-diarization.md` (new), `scratch/sb3/**` (gitignored: tools, models, audio, results). A Python venv in `scratch/sb3/` is allowed. No code in `crates/` or `ui/`.

## Rules

1. COMMON.md applies. Never open a microphone. Play no sound. Never start or stop the owner's fn8.
2. Speech of the owner and friends stays in `scratch/sb3/`. Never commit it, never quote it.
3. Run each long job through `scripts/low.cmd`: the owner may play.
4. Give counts in your report, not time estimates.
