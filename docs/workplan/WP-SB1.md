# WP-SB1: measure 2 local speech models for subtitles

Lane: Opus 5.5, thinking low (omp). Depends on: nothing.

## Goal

The owner asked (2026-12-06): "asr speech transcription locally hosted customisable subtitles". fn8 will make subtitles from the clip's own voice tracks on this PC, and burn them into the export (Discord shows no soft subtitles). No cloud, no account, no upload.

The owner chose (form, 2026-12-06): "Measure both on 5 of my clips, then pick". You measure. The owner picks on a blind review page. The engine package (WP-SB2) is briefed after the pick.

The 2 candidates:

1. **Parakeet TDT 0.6B v3** (NVIDIA, CC-BY-4.0, 25 European languages including Dutch and English), through sherpa-onnx (int8 ONNX).
2. **Whisper large-v3-turbo** (OpenAI, MIT, 99 languages), through whisper.cpp (ggml, quantized, for example q5_0 or q8_0). Measure it with its built-in Silero VAD on and off.

Other owner choices that apply: transcribe the **mic** and **Discord** tracks (not game voice lines), no speaker labels, model downloaded on first use (about 0.6 GB, SHA-256 checked).

## What to measure

1. **Clips.** Pick 5 clips of the owner from `%USERPROFILE%\Videos\fn8` that have separate tracks (the file next to the clip, see `crates/fn8-library` and `docs/PLAN.md`) and speech in the mic or Discord track. Find speech by level or VAD. If fewer than 5 clips have separate tracks, add clips with one `Mix` track and say so. The clip files are read-only: copy the audio out into `scratch/sb1/`.
2. **Same input.** Each engine gets the same audio: 16 kHz mono, one file per track.
3. **CPU only.** Run each engine on the CPU, 4 threads, through `scripts/low.cmd` (the owner may play). Do NOT run CUDA, Vulkan, DirectML or any other GPU path: COMMON.md 2.10 says a new GPU code path needs the owner's yes before its first run. Write the GPU options down as facts only.
4. **Numbers for each engine** (make each a row in a table, from a real run):
   - Model download size and disk size, with the download URL and SHA-256.
   - Load time, peak RAM, time for each 30 s of track (real-time factor).
   - Words emitted on audio without speech (made-up text). Fixtures: 30 s of digital silence, 30 s of a `Game` track without voice, 30 s of a `Music` track. Count the words. This is a test: more than 0 words on silence is a fail for that row.
   - Detected language for each track, and whether it is right.
   - Word timestamps: does the engine give a start and end time for each word? Give the method.
5. **Rust integration facts:** the crate (name, version, license, maintained or not), how it links (static or DLL), the size it adds to the package, the build needs on Windows (CMake, clang: `.dev` has libclang), AMD support of its GPU options, and the model license duties (CC-BY-4.0 attribution).

## Deliver

1. `docs/research/subtitles-asr.md`: the facts, the table, the commands, linked sources, and your recommendation with its reason. Simplified Technical English. No transcript text, no personal data (COMMON.md 3.7).
2. `scratch/sb1/review.html`: a blind page for the owner. It works offline from `file://`. For each clip and track: an audio player, and the text of engine A and engine B side by side. The current word is highlighted while the audio plays, so that the owner can judge the sync. A and B are assigned at random per clip. Put the key in `scratch/sb1/key.json` (not in the page). The page asks one question per clip: `A`, `B` or `Same`, and shows the answers as text that the owner can paste back. Grayscale, monospace, square corners (the fn8 look).
3. Your final message: the table, the absolute path of the review page, and the exact list of downloads you made (the integrator cleans them up later).

## Your files

- `docs/research/subtitles-asr.md` (new).
- `scratch/sb1/**` (gitignored, private: tools, models, audio, transcripts, review page, key). Downloads go there or into `%LOCALAPPDATA%\fn8-dev`. A Python venv in `scratch/sb1/` is allowed (not a system install).

Read-only: everything else. No code in `crates/` or `ui/`.

## Rules

1. COMMON.md applies. Never open a microphone. Play no sound: the review page is for the owner, do not play it.
2. Transcripts are private speech of the owner and friends. They stay in `scratch/sb1/`. Never commit them, and do not quote them in your final message.
3. Give counts in your report, not time estimates.
