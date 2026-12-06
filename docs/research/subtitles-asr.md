# Subtitles: 2 local speech models, measured

Work package WP-SB1. Date: 2026-12-06.

The owner asked for "asr speech transcription locally hosted customisable subtitles". fn8 makes subtitles from the voice tracks of a clip on this PC and burns them into the export. This document gives the measured facts for 2 candidate models. The owner picks on a blind review page. WP-SB2 builds the engine after the pick.

## 1. Result

| Measure | Parakeet TDT 0.6B v3 (sherpa-onnx, int8) | Whisper large-v3-turbo (whisper.cpp, q5_0), VAD off | Whisper large-v3-turbo, VAD on |
|---|---|---|---|
| Model download | 487,211,443 B (`.tar.bz2`) | 574,041,195 B | 574,041,195 B + 885,098 B (VAD model) |
| Model on disk | 670.6 MB (4 files) | 574.0 MB | 574.9 MB |
| Load time | 2.2 s to 3.1 s | 1.0 s to 2.3 s | 1.0 s to 1.6 s |
| Peak RAM | 1,439 MB (whole track), 882 MB (with VAD) | 877 MB | 1,047 MB (DTW on, flash attention off) |
| Time per 30 s of track | 2.6 s (RTF 0.086 to 0.090), 1.0 s to 1.6 s with VAD | 45 s to 77 s (RTF 1.50 to 2.64), language auto | 46 s to 55 s with speech, 0.3 s without speech (language auto) |
| Time per 30 s, language fixed to `en` | not applicable | 23.0 s (1 clip) | 28.2 s (1 clip, DTW on) |
| Words on 30 s digital silence | 0: PASS | 2: FAIL | 0: PASS |
| Words on 30 s synthetic music | 0 | 2 (made up) | 0 |
| Words on 30 s `Game` track | 7 (real game voice lines) | 21 | 3 |
| Detected language | not reported by the API. Text was English on all 5 clips with text: right | `en` on 5 English clips (p 0.93 to 0.999): right. `ko` (p 0.66) on 1 clip without clear speech: wrong. `en` (p 0.38) on silence | `en` on 5 English clips (p 0.93 to 0.999): right. No detection when VAD finds no speech |
| Word timestamps | Yes. Token start times and TDT token durations, joined into words at the SentencePiece word marker | Token offsets from the timestamp tokens (heuristic) | Token times from DTW (`--dtw large.v3.turbo`). DTW needs flash attention off (`-nfa`) |

Run conditions: CPU only, 4 threads, below-normal priority, no GPU path. The PC has an RTX 4070 and a 16-thread CPU. The whisper.cpp release loaded the `ggml-cpu-haswell.dll` backend (AVX2, FMA). The owner may have used the PC during the runs, so the times have noise: the same Whisper file took 42 s in one run and 75 s in another.

Notes on the table:

1. RTF is the real-time factor: processing time divided by audio time. Less than 1 is faster than real time.
2. Whisper always encodes a full 30 s window. With language `auto` it runs the encoder 2 times (detection, then transcription). The encoder takes 20 s to 35 s per run on 4 CPU threads. This is the main cost.
3. The Whisper VAD (Silero v5.1.2 in whisper.cpp) skips a track without speech, so these tracks take 0.3 s. A track with speech still costs a full encoder run.
4. The `Game` track fixture contains real game voice lines ("enemy remaining" type lines). The words on it are not made up. This confirms the owner's choice to transcribe only the `Mic` and `Discord` tracks.

## 2. Input

1. Clips: the clip folder has 9 clips. Only 2 clips have a separate tracks file (`<clip>.tracks.m4a`, tracks `Game` and `Mic`). No clip has a `Discord` or `Music` track. So the set is 2 `Mic` tracks and 5 `Mix` tracks (the first audio track of the clip), 7 tracks in total. The 5 `Mix` tracks were picked by Silero VAD speech time.
2. Each engine got the same files: 16 kHz, mono, 16-bit PCM WAV, one file per track, decoded with PyAV. No gain change.
3. Fixtures: 30 s of digital silence, 30 s of the `Game` track of 1 clip, and 30 s of synthetic music (chords, bass, kick, hi-hat, no voice). The synthetic music replaces a `Music` track because no clip has one.
4. Speech found by the 2 engines: on 2 of the 7 tracks, both engines gave no text with VAD on. Whisper with VAD off gave 3 words on each of these 2 tracks. The owner can judge these tracks on the review page.

## 3. Commands

All files are in `scratch/sb1/` (gitignored). Python 3.12 with a venv in `scratch/sb1/venv` (packages: `sherpa-onnx` 2.0.3, `av` 19.0.2, `numpy`, `soundfile`, `psutil`).

1. Decode the tracks and find speech: `scripts\low.cmd python scratch/sb1/prep.py`.
2. Parakeet, whole track: `scripts\low.cmd python scratch/sb1/run_parakeet.py parakeet <wav files>`.
3. Parakeet, with Silero VAD segments (sherpa-onnx `VoiceActivityDetector`, threshold 0.5): `scripts\low.cmd python scratch/sb1/run_parakeet.py parakeet_vad --vad <wav files>`.
4. Whisper: `python scratch/sb1/run_whisper.py whisper <wav files>`. It starts `whisper-cli.exe -m ggml-large-v3-turbo-q5_0.bin -f <wav> -t 4 -l auto -ojf -ng --dtw large.v3.turbo` at below-normal priority. `-ng` turns the GPU off.
5. Whisper with VAD: the same, with `--vad -vm ggml-silero-v5.1.2.bin`. This run also had `-nfa`, so that DTW works.
6. Peak RAM: Parakeet reads `peak_wset` of its own process. Whisper polls `peak_wset` of `whisper-cli.exe` every 50 ms.
7. Review page: `python scratch/sb1/make_review.py parakeet_vad whisper_vad`.

## 4. Downloads

| File | Source | SHA-256 |
|---|---|---|
| `sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2` | https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2 | `1495e91b59d7fc53ddca91f3431758ec99f8fa253fdb0e1e851be0f72b14b0f9` |
| `silero_vad.onnx` (sherpa-onnx VAD) | https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/silero_vad.onnx | `9e2449e1087496d8d4caba907f23e0bd3f78d91fa552479bb9c23ac09cbb1fd6` |
| `ggml-large-v3-turbo-q5_0.bin` | https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo-q5_0.bin | `394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2` |
| `ggml-silero-v5.1.2.bin` (whisper.cpp VAD) | https://huggingface.co/ggml-org/whisper-vad/resolve/main/ggml-silero-v5.1.2.bin | `29940d98d42b91fbd05ce489f3ecf7c72f0a42f027e4875919a28fb4c04ea2cf` |
| `whisper-bin-x64.zip` (whisper.cpp release b5907, CPU) | https://github.com/ggml-org/whisper.cpp/releases/download/b5907/whisper-bin-x64.zip | `ecca07b277d943e9b9f4712856a144b857271a6b333104e511e1988e80db582b` |

## 5. Rust integration facts

| Fact | Parakeet through sherpa-onnx | Whisper through whisper.cpp |
|---|---|---|
| Crate | [`sherpa-onnx`](https://crates.io/crates/sherpa-onnx) 2.0.3 (official, k2-fsa), with `sherpa-onnx-sys` | [`whisper-rs`](https://crates.io/crates/whisper-rs) 0.16.0, with `whisper-rs-sys` 0.15.0 |
| Crate license | Apache-2.0 | Unlicense |
| Maintained | Yes: release 2026-11-22. The project releases often | Yes, but slower: release 2026-03-12. The repository moved to Codeberg |
| Link | Crate features `static` and `shared`. The `shared` build needs `onnxruntime.dll` and `sherpa-onnx-c-api.dll` next to the exe | Builds whisper.cpp from source and links it statically |
| Size added to the package | About 22.6 MB as DLLs (`onnxruntime.dll` 17.8 MB, `sherpa-onnx-c-api.dll` 4.8 MB, sizes from the 2.0.3 Python wheel) | About 2 MB to 3 MB (release DLLs: `whisper.dll` 1.3 MB, `ggml-base.dll` 0.7 MB, 1 CPU backend about 1 MB). A static build includes only the CPU code that the build targets |
| Windows build needs | The crate uses prebuilt libraries (not tested in this package) | CMake, a C++ compiler (MSVC) and libclang for bindgen. `.dev` has libclang 18.1.1. CMake is not in `.dev` |
| GPU options (facts, not run) | CUDA (NVIDIA only). DirectML (DirectX 12, works on AMD, NVIDIA and Intel) | Crate features `cuda` (NVIDIA), `vulkan` (AMD, NVIDIA, Intel), `hipblas` (AMD ROCm), `openblas` (CPU), `intel-sycl`, `metal`, `coreml` |
| Model license | CC-BY-4.0 (NVIDIA). Duty: give credit to NVIDIA, link the license, and say that the model was changed (int8 ONNX export by k2-fsa). Put this in the About screen and the license file | MIT (OpenAI). Duty: include the copyright and license text |
| Languages | 25 European languages, including English and Dutch | 99 languages |
| VAD | Silero VAD in the same crate (`silero_vad.onnx`, 0.6 MB) | Silero VAD built into whisper.cpp (`ggml-silero-v5.1.2.bin`, 0.9 MB) |

Other facts:

1. The whisper.cpp release b5907 also contains `parakeet-cli.exe` and `parakeet.dll`. This package did not test them.
2. sherpa-onnx can also run Whisper models (ONNX export). This package did not test that.
3. Sources: [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx), [Parakeet TDT 0.6B v3 model card](https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3), [whisper.cpp](https://github.com/ggml-org/whisper.cpp), [whisper-rs](https://codeberg.org/tazz4843/whisper-rs), [CC-BY-4.0](https://creativecommons.org/licenses/by/4.0/).

## 6. Recommendation

Use Parakeet TDT 0.6B v3 through sherpa-onnx, with Silero VAD in front.

Reasons:

1. Speed. On 4 CPU threads it needs 1.0 s to 2.6 s per 30 s of track. Whisper needs 23 s to 77 s. An export must not wait 1 minute for subtitles, and a lower CPU load disturbs a game less.
2. No made-up text. It gave 0 words on silence and on music, with and without VAD. Whisper gave words on silence and music when VAD was off.
3. Word times. TDT gives a duration for each token, so each word has a start and an end. Whisper needs DTW for good word times, and DTW needs flash attention off.

Risks and limits:

1. Parakeet supports 25 European languages. Whisper supports 99. All speech in the measured clips was English.
2. Parakeet uses more RAM on a whole 30 s track (1,439 MB). With VAD segments it used 882 MB.
3. The sherpa-onnx DLLs add about 22.6 MB to the package. whisper.cpp adds about 2 MB to 3 MB.
4. The quality of the text and the sync is the owner's call on the blind review page. This document does not rate it.
