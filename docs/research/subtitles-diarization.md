# Subtitles: speaker separation of the Discord track, measured

Work package WP-SB3. Date: 2026-12-07.

The owner said: "the subtitles track must include editing for multiple speakers. discord may have more than one (edge case in parties), up to 5 or 6 (considering overwatch) -> and own subs." The owner chose (form, 2026-12-07): an automatic voice split first, then manual fixes, measured first on real clips. Speakers are `Speaker 1, 2, ...`, the user can rename them, and fn8 remembers a voice on this PC.

fn8 records Discord as 1 mixed track. The mic is its own track. So fn8 must split the Discord track by voice on the PC. This document gives the measured facts for the sherpa-onnx 2.0.3 speaker diarization on the CPU, and a recommendation for WP-SB4.

## 1. Result

The recommended setup: pyannote segmentation 3.0 (fp32) plus the CAM++ speaker embedding model (3D-Speaker, VoxCeleb, English), automatic speaker count, clustering threshold 0.7.

| Measure | `libri_test` (party case, 1 to 6 speakers) | `ami` (real talk, 1 to 4 speakers) |
|---|---|---|
| Subtitle lines with the right speaker | 86.9 % | 89.6 % |
| Lines right with 6 speakers | 77.5 % | not in the set |
| Words with the right speaker | 89.0 % | 94.3 % |
| Diarization error rate (DER), collar 0.25 s | 11.3 % | 15.7 % |
| DER, collar 0 s | 20.6 % | 23.2 % |
| Windows with the right speaker count | 56.7 % | 49.2 % |
| Time per 30 s, 4 threads | 2.39 s to 2.63 s (mean of 3 runs) plus 0.25 s for the voice prints | |
| Peak RAM | 236 MB for the process. The Python process used 49 MB before the load | |
| Load time | 0.64 s to 0.96 s | |
| Model files | 6.0 MB (segmentation) + 29.6 MB (CAM++) | |

Voice memory with the same models (threshold 0.55, 1:1 rule, section 4): a known friend gets the right name in 79.1 % of the found speakers, a wrong name in 1.2 %, and no name in 19.7 %. A stranger gets a stored name in 2.1 %.

All 4 embedding models give almost the same line accuracy (85.2 % to 87.1 % with int8 segmentation). The segmentation model limits the result more than the embedding model. The models differ in time, RAM, file size and voice memory.

Run conditions: CPU only, provider `cpu`, 4 threads for segmentation and 4 for embeddings, below-normal priority (`scripts\low.cmd`), sherpa-onnx 2.0.3 Python wheel (the same version as the Rust crate). The PC has a 16-thread CPU. Other work ran on the PC during the accuracy runs, so only the timing runs (section 5) give times.

## 2. Recommendation for WP-SB4

1. **Models.** Use `sherpa-onnx-pyannote-segmentation-3-0/model.onnx` (fp32) and `3dspeaker_speech_campplus_sv_en_voxceleb_16k.onnx`. Reasons: the fastest group (with TitaNet-S), the least RAM after ResNet34-LM, the best voice memory among the models without LibriSpeech in their training data, and Apache-2.0. The fp32 segmentation model was 0.8 points better on lines than int8 and not slower. The int8 file saves only 4.5 MB.
2. **Settings.** `FastClusteringConfig { num_clusters: -1, threshold: 0.7 }`, `min_duration_on: 0.3`, `min_duration_off: 0.5`, `window_shift_ratio: 0.1` (the crate defaults, except the threshold). The threshold 0.7 had the lowest DER on `libri_dev` for CAM++ (table in section 3.4).
3. **Automatic count, not fixed.** A fixed count (the user says "5") helped on `libri_test` by 0.7 points of lines, but it cost 9.3 points on `ami` (79.6 % against 88.9 % for CAM++). With a fixed count, the clustering splits 1 person into 2 when a person in the count spoke too little. Do not ask the user for a count before the split. With 5 and 6 people, the automatic count finds too few speakers (4.45 and 4.50 on average). So the most frequent repair is "move these lines to a new speaker". The editor also needs "these 2 speakers are 1 person" (merge).
4. **Line rule.** Keep the WP-SB2 lines (pause 600 ms, sentence end, 12 words) on the Discord track. A line takes the speaker that covers most of its words (rule R1): 87.8 % right. The speaker with the most time over the line (R2) gives 87.7 %. Splitting a line where the word speaker changes (R3) gives 86.2 %: worse, because the speaker borders of the diarization are not exact. 5.2 % of the lines have words of 2 true speakers. The editor needs a "split the line here" action for these lines.
5. **Word speaker.** A word takes the speaker segment that overlaps it most. A word in no segment takes the nearest segment within 0.5 s. Otherwise it has no speaker and does not vote.
6. **Voice memory.** fn8 computes a voice print per found speaker: the CAM++ embedding of the speaker's own segments, without the parts where another found speaker talks. `OfflineSpeakerDiarization` does not return its embeddings, so this is a second pass with `SpeakerEmbeddingExtractor` (0.25 s per 30 s). Match the found speakers of a clip to the stored voices 1 to 1 (the Hungarian method on cosine similarity), then give a name only when the similarity is 0.55 or more. Use 0.60 when a wrong name is worse than no name: wrong name 0.6 %, stranger named 1.5 %, right name 70.9 %.
7. **Overlap.** The owner chose 2 stacked lines when 2 people talk at the same time. The diarization gives overlapping segments for this. This package did not measure the overlap detection itself. On `ami` (18 % to 27 % overlap with 3 to 4 speakers), the missed speech was 12.6 % of the speech time. [Inference] Most of it is the second voice in an overlap.

## 3. Accuracy

### 3.1 Automatic count, all models (int8 segmentation unless named)

| Model | Threshold | `libri_test` DER (collar 0 / 0.25 s) | Right count | Lines right | `ami` DER (collar 0 / 0.25 s) | Right count | Lines right |
|---|---|---|---|---|---|---|---|
| CAM++ (3D-Speaker) | 0.7 | 22.6 % / 12.9 % | 62.5 % | 86.1 % | 24.8 % / 17.1 % | 42.4 % | 88.9 % |
| CAM++, fp32 segmentation | 0.7 | 20.6 % / 11.3 % | 56.7 % | 86.9 % | 23.2 % / 15.7 % | 49.2 % | 89.6 % |
| ERes2Net (3D-Speaker) | 0.6 | 23.4 % / 13.9 % | 58.3 % | 85.3 % | 27.9 % / 20.5 % | 35.6 % | 85.2 % |
| TitaNet-S (NeMo) | 0.7 | 22.4 % / 12.7 % | 55.8 % | 86.1 % | 24.1 % / 16.3 % | 45.8 % | 89.1 % |
| ResNet34-LM (WeSpeaker) | 0.7 | 22.2 % / 12.7 % | 59.2 % | 86.1 % | 25.1 % / 17.3 % | 39.0 % | 87.8 % |

DER parts for CAM++ with fp32 segmentation, collar 0 s: `libri_test` missed speech 3.2 %, false speech 6.3 %, wrong speaker 11.1 %. `ami`: missed speech 12.6 %, false speech 3.4 %, wrong speaker 7.2 %. The false speech on `libri_test` comes mostly from the truth: the truth phrases are cut tight by Silero VAD, and the diarization joins pauses shorter than 0.5 s. With 1 speaker, DER is 10.7 % at collar 0 s and 1.1 % at collar 0.25 s.

### 3.2 Per speaker count, automatic count

Each cell: lines right / DER at collar 0.25 s / mean count of speakers found.

`libri_test` (20 windows per cell):

| Model | 1 | 2 | 3 | 4 | 5 | 6 |
|---|---|---|---|---|---|---|
| CAM++ | 100.0 % / 3.3 % / 1.00 | 84.2 % / 13.7 % / 2.15 | 84.7 % / 17.1 % / 2.95 | 83.9 % / 13.5 % / 3.45 | 88.1 % / 10.8 % / 4.50 | 73.8 % / 18.7 % / 4.65 |
| CAM++, fp32 segmentation | 100.0 % / 1.1 % / 1.00 | 87.9 % / 10.6 % / 2.05 | 86.8 % / 13.8 % / 2.85 | 82.8 % / 14.1 % / 3.15 | 85.0 % / 10.3 % / 4.45 | 77.5 % / 17.6 % / 4.50 |
| ERes2Net | 100.0 % / 3.3 % / 1.00 | 84.2 % / 14.8 % / 2.40 | 83.7 % / 19.2 % / 3.45 | 83.3 % / 13.4 % / 3.80 | 86.0 % / 12.8 % / 4.90 | 72.7 % / 19.0 % / 5.10 |
| TitaNet-S | 100.0 % / 3.3 % / 1.00 | 85.8 % / 12.2 % / 2.10 | 83.7 % / 18.2 % / 2.95 | 83.9 % / 11.7 % / 3.40 | 87.0 % / 10.9 % / 4.50 | 74.9 % / 19.3 % / 4.70 |
| ResNet34-LM | 100.0 % / 3.3 % / 1.00 | 86.3 % / 12.2 % / 2.10 | 85.8 % / 16.6 % / 2.85 | 83.3 % / 12.7 % / 3.45 | 88.6 % / 10.2 % / 4.55 | 71.1 % / 20.4 % / 4.80 |

`ami` (14, 16, 16 and 13 windows):

| Model | 1 | 2 | 3 | 4 |
|---|---|---|---|---|
| CAM++ | 98.4 % / 5.7 % / 1.07 | 89.9 % / 18.4 % / 1.75 | 84.4 % / 21.7 % / 1.75 | 83.9 % / 22.8 % / 2.54 |
| CAM++, fp32 segmentation | 98.4 % / 4.3 % / 1.00 | 87.7 % / 19.2 % / 1.88 | 82.2 % / 22.4 % / 1.94 | 90.9 % / 16.9 % / 2.92 |
| ERes2Net | 95.9 % / 9.7 % / 1.21 | 87.0 % / 22.1 % / 2.06 | 77.8 % / 25.9 % / 2.38 | 81.1 % / 24.5 % / 2.92 |
| TitaNet-S | 98.4 % / 5.7 % / 1.00 | 92.0 % / 14.9 % / 1.62 | 84.4 % / 21.6 % / 1.75 | 82.5 % / 22.9 % / 2.54 |
| ResNet34-LM | 97.6 % / 7.8 % / 1.21 | 90.6 % / 17.0 % / 1.69 | 82.2 % / 20.9 % / 1.94 | 81.8 % / 23.6 % / 2.69 |

The count of a `ami` window counts only speakers with 1 s or more of speech. A speaker with less speech (a short "yeah") is in the truth but not in the count. So the mean count found can be lower than the count without an error in the lines.

### 3.3 Fixed count against automatic count (int8 segmentation)

Fixed: `num_clusters` is the true count of the window.

| Model | Count | `libri_test` DER 0.25 s | Lines right | Lines right, 6 speakers | `ami` DER 0.25 s | Lines right |
|---|---|---|---|---|---|---|
| CAM++ | automatic | 12.9 % | 86.1 % | 73.8 % | 17.1 % | 88.9 % |
| CAM++ | fixed | 12.7 % | 86.8 % | 75.4 % | 22.5 % | 79.6 % |
| ERes2Net | automatic | 13.9 % | 85.3 % | 72.7 % | 20.5 % | 85.2 % |
| ERes2Net | fixed | 12.3 % | 87.4 % | 74.9 % | 22.0 % | 82.0 % |
| TitaNet-S | automatic | 12.7 % | 86.1 % | 74.9 % | 16.3 % | 89.1 % |
| TitaNet-S | fixed | 12.0 % | 87.6 % | 77.0 % | 21.7 % | 81.6 % |
| ResNet34-LM | automatic | 12.7 % | 86.1 % | 71.1 % | 17.3 % | 87.8 % |
| ResNet34-LM | fixed | 12.5 % | 86.7 % | 74.3 % | 22.5 % | 81.6 % |

With a fixed count of 6, CAM++ found 6 speakers in only 65 % of the 6-speaker windows: the segmentation gave fewer segments than speakers.

### 3.4 Threshold choice on `libri_dev` (int8 segmentation, automatic count)

DER at collar 0 s over the 48 windows. The lowest value per model is in bold. A higher threshold gives fewer speakers.

| Threshold | CAM++ | ERes2Net | TitaNet-S | ResNet34-LM |
|---|---|---|---|---|
| 0.3 | 34.7 % | 34.1 % | 29.6 % | 33.9 % |
| 0.4 | 27.3 % | 26.2 % | 25.4 % | 27.6 % |
| 0.5 | 23.4 % | 23.3 % | 23.2 % | 22.6 % |
| 0.6 | 21.2 % | **20.9 %** | 22.0 % | 20.2 % |
| 0.7 | **20.6 %** | 21.1 % | **20.5 %** | **19.6 %** |
| 0.8 | 22.5 % | 22.5 % | 20.9 % | 22.1 % |
| 0.9 | 29.8 % | 28.9 % | 25.0 % | 25.7 % |

### 3.5 Line rules (automatic count, both sets, 1,694 lines)

| Model | Lines with words of 2 or more true speakers | R1: most words | R2: most time | R3: split at a speaker change | Words right |
|---|---|---|---|---|---|
| CAM++ | 5.2 % | 87.0 % | 86.8 % | 85.5 % | 89.6 % |
| CAM++, fp32 segmentation | 5.2 % | 87.8 % | 87.7 % | 86.2 % | 90.7 % |
| ERes2Net | 5.2 % | 85.2 % | 85.1 % | 83.2 % | 88.1 % |
| TitaNet-S | 5.2 % | 87.1 % | 86.8 % | 84.9 % | 89.5 % |
| ResNet34-LM | 5.2 % | 86.7 % | 86.4 % | 85.0 % | 89.7 % |

### 3.6 The owner's clips

2 clips in the owner's clip folder have a `Discord` track. There is no truth, so this section gives counts and times only (CAM++, fp32 segmentation, automatic count).

| Clip | Track length | Speech found | Speakers found | Parakeet lines | Time |
|---|---|---|---|---|---|
| 1 | 29.8 s | 3.4 s in 2 segments | 2 | 1 | 0.93 s |
| 2 | 29.9 s | 5.5 s in 4 segments | 1 | 4 | 1.36 s |

The 4 models found the same speaker counts on these 2 clips. The clips have little Discord speech, so they do not test the party case. The owner must judge the split on a real party clip (section 11).

## 4. Voice memory

Test: each of the 20 six-speaker windows of `libri_test` gives 6 stored voices. The found speakers of the 119 other windows are the queries. A query is known when its true speaker is among the 6 stored voices, else it is a stranger. A voice print is the embedding of the found speaker's own speech in 1 window: 8.0 s on average, 5.4 s in the 6-speaker windows. The voice prints come from the diarization output, so a print can contain a part of another voice, as in fn8.

Rules:

1. Best voice: a query takes the stored voice with the highest cosine similarity if the similarity is the threshold or more.
2. 1:1 rule: in 1 clip, a stored voice names at most 1 found speaker (the Hungarian method on similarity), then the same threshold.

Percentages of known queries: right name, wrong name, no name. Percentage of stranger queries: a stored name given.

CAM++ with fp32 segmentation (1,450 known and 5,462 stranger queries; the best stored voice is the right one for 96.6 % of the known queries):

| Threshold | Right name | Wrong name | No name | Stranger named | 1:1: right name | 1:1: wrong name | 1:1: no name | 1:1: stranger named |
|---|---|---|---|---|---|---|---|---|
| 0.40 | 93.6 % | 2.4 % | 4.0 % | 13.9 % | 92.3 % | 2.0 % | 5.7 % | 11.3 % |
| 0.45 | 91.8 % | 2.1 % | 6.1 % | 7.8 % | 90.6 % | 1.7 % | 7.7 % | 6.4 % |
| 0.50 | 86.9 % | 1.8 % | 11.3 % | 4.2 % | 86.2 % | 1.4 % | 12.3 % | 3.5 % |
| **0.55** | 79.7 % | 1.4 % | 18.9 % | 2.4 % | **79.1 %** | **1.2 %** | **19.7 %** | **2.1 %** |
| 0.60 | 71.2 % | 0.7 % | 28.1 % | 1.6 % | 70.9 % | 0.6 % | 28.6 % | 1.5 % |
| 0.65 | 58.1 % | 0.3 % | 41.6 % | 1.2 % | 57.9 % | 0.3 % | 41.8 % | 1.1 % |
| 0.70 | 43.9 % | 0.1 % | 56.0 % | 0.7 % | 43.7 % | 0.1 % | 56.1 % | 0.7 % |

All models with int8 segmentation, 1:1 rule (right name / wrong name / stranger named):

| Threshold | CAM++ | ERes2Net | TitaNet-S | ResNet34-LM |
|---|---|---|---|---|
| 0.45 | 87.9 % / 1.1 % / 6.9 % | 81.7 % / 1.1 % / 4.1 % | 85.1 % / 0.3 % / 4.3 % | 85.2 % / 1.7 % / 5.4 % |
| 0.50 | 82.1 % / 0.8 % / 4.5 % | 76.1 % / 0.4 % / 2.2 % | 80.0 % / 0.2 % / 2.6 % | 78.4 % / 1.3 % / 3.2 % |
| 0.55 | 74.2 % / 0.6 % / 2.4 % | 68.5 % / 0.3 % / 1.5 % | 74.7 % / 0.2 % / 1.8 % | 69.5 % / 0.5 % / 2.0 % |
| 0.60 | 64.4 % / 0.5 % / 1.4 % | 57.8 % / 0.2 % / 1.1 % | 64.7 % / 0.1 % / 1.1 % | 58.9 % / 0.3 % / 1.5 % |
| Best stored voice right | 97.1 % | 94.4 % | 96.4 % | 96.1 % |

Facts:

1. The prints come from 1 window of 30 s. In fn8 a stored voice can be the mean of the prints of several clips. [Inference] A mean print gives a higher similarity for the same person, so more right names at the same threshold. This package did not measure it.
2. TitaNet-S has the fewest wrong names, but its training data includes LibriSpeech (section 6), so its lead on this test is not proof for voice chat.
3. Compute cost of the prints: 0.25 s per 30 s window for CAM++ and TitaNet-S, 0.51 s to 0.52 s for ERes2Net and ResNet34-LM (during other work on the PC).
4. A print is a vector of floats (CAM++: 512 values). It stays on this PC, as the owner chose.

## 5. Cost

3 timing runs per model, each on the same 24 windows of `libri_test` (4 per speaker count), 1 run at a time, automatic count. Time is the `process()` call for 1 window of 30 s.

| Embedding model | Segmentation | Load time (3 runs) | Time per 30 s (mean of each run) | Slowest window | Peak RAM of the process |
|---|---|---|---|---|---|
| CAM++ | fp32 | 0.64 s, 0.96 s, 0.86 s | 2.56 s, 2.63 s, 2.39 s | 3.71 s | 236 MB |
| CAM++ | int8 | 0.72 s, 0.65 s, 1.44 s | 2.86 s, 2.69 s, 4.72 s | 9.23 s | 231 MB |
| ERes2Net | int8 | 0.41 s, 0.39 s, 0.48 s | 4.51 s, 4.87 s, 4.54 s | 6.57 s | 379 MB |
| TitaNet-S | int8 | 0.27 s, 0.26 s, 0.34 s | 2.56 s, 2.49 s, 2.54 s | 3.19 s | 374 MB |
| ResNet34-LM | int8 | 0.23 s, 0.21 s, 0.32 s | 4.42 s, 4.44 s, 4.37 s | 5.57 s | 205 MB |

Notes:

1. The Python process used 49 MB before the load. The models add the rest.
2. The CAM++ int8 run with 4.72 s per 30 s was the first timing run after the accuracy runs. The 2 other runs gave 2.69 s and 2.86 s. [Inference] The first run had a cold file cache or other work on the PC.
3. For comparison: Parakeet with VAD needs 1.0 s to 1.6 s per 30 s (WP-SB1, `subtitles-asr.md`). The speaker split adds about 2.6 s per 30 s of Discord track (2.4 s to 2.6 s plus 0.25 s for the prints). Run it in the same job and at the same priority as Parakeet. It runs only for the Discord track: the mic track is 1 known speaker (the owner).

## 6. Data

| Set | Source and license | Windows | Speakers per window | What it tests |
|---|---|---|---|---|
| `libri_dev` | [LibriSpeech](https://www.openslr.org/12) `test-clean`, 20 of its 40 speakers. CC-BY-4.0 | 48 (8 per speaker count) | 1 to 6 | Choice of the clustering threshold only |
| `libri_test` | LibriSpeech `test-clean`, the other 20 speakers | 120 (20 per speaker count) | 1 to 6 | The party case: short turns, some overlap, game sound |
| `ami` | [AMI Meeting Corpus](https://groups.inf.ed.ac.uk/ami/corpus/) test meetings ES2004a, IS1009a, TS3003a, EN2002a, `Mix-Headset`. CC-BY-4.0. Truth: [pyannote AMI-diarization-setup](https://github.com/pyannote/AMI-diarization-setup) `only_words` RTTM (Apache-2.0) | 59 | 1 to 4 (speakers with 1 s or more of speech) | Real spontaneous talk with more overlap |
| `owner` | The `Discord` track of the 2 clips in the owner's clip folder that have one | 2 | unknown (no truth) | Counts and times only |

How a `libri` window is made (`scratch/sb3/prep_libri.py`, fixed random seeds):

1. Silero VAD (sherpa-onnx, threshold 0.5) cuts each LibriSpeech utterance into speech phrases. The phrases are the speaker truth.
2. A turn is 1 or more phrases of 1 utterance, 0.8 s to 6 s long, cut at a pause.
3. Turns follow each other in a 30 s window. Each speaker of the window speaks first once, then the speakers take turns at random. The gap between 2 turns is 0.1 s to 1.2 s, sometimes 1.5 s to 3 s. With a chance of 25 %, the next turn starts 0.2 s to 1.2 s before the end of the turn before it (overlap). Each speaker must speak 1 s or more.
4. Discord sound: the voice of each speaker gets its own level (-6 dB to +3 dB) and its own Opus bitrate (24, 32, 48 or 64 kbps, 48 kHz), as Discord sends each voice as its own Opus stream. Then the voices are mixed.
5. Game sound: a synthetic bed (pink noise, a low hum and short noise bursts like shots, no voice) under the voices. Speech to game level: 15 dB to 25 dB.
6. fn8 storage: AAC 96 kbps, 48 kHz, as in the tracks file. Then 16 kHz mono for the engine.

Facts of the windows (mean per window):

| Set | Speech in the window | Overlap (share of speech time with 2 or more voices) | Turns |
|---|---|---|---|
| `libri_test`, 1 speaker | 75 % | 0 % | 7.3 |
| `libri_test`, 2 to 6 speakers | 80 % to 82 % | 2.7 % to 5.9 % | 7.0 to 8.1 |
| `ami`, 1 to 2 speakers | 71 % to 78 % | 0.9 % to 8.6 % | not counted |
| `ami`, 3 to 4 speakers | 73 % to 90 % | 18.4 % to 27.3 % | not counted |

An `ami` window gets the same chain, but Opus 32 kbps is applied to the whole mix (AMI gives 1 mixed file).

Limits of the data:

1. LibriSpeech is read speech from audio books. It is cleaner than voice chat in a game. The `ami` set is real talk, but in a meeting room. No public set with game voice chat and a speaker truth was found.
2. With 6 speakers in 30 s and 7 to 8 turns, most speakers have 1 turn. This is the hard party case: little speech per person.
3. TitaNet-S was trained with LibriSpeech among its data (model card). The test speakers of `test-clean` are not in the training part of LibriSpeech, but the recording style is the same. So TitaNet-S may look better on `libri_test` than on real voice chat.

## 7. Scoring

1. DER: 10 ms frames, overlap included, the best 1 to 1 map from found speakers to true speakers (the Hungarian method on shared time). DER = (missed speech + false speech + wrong speaker) / true speech time. Collar 0 s is strict. Collar 0.25 s ignores 0.25 s on each side of each true segment border, as in the usual DER tools.
2. Right count: the count of found speakers is the true count of the window.
3. Words: Parakeet TDT 0.6B v3 int8 words of the same window, made as in `crates/fn8-subtitles/src/asr.rs` (Silero VAD threshold 0.5, min silence 0.3 s, min speech 0.25 s, max 20 s, 4 threads). The true speaker of a word is the true segment that overlaps the word most. The found speaker of a word goes through the DER map to a true speaker.
4. Lines: the WP-SB2 rule of `crates/fn8-subtitles/src/lines.rs` (a new line after a pause of 600 ms or more, after `.`, `?`, `!`, and after 12 words). The true speaker of a line is the true speaker of most of its words. A line is right when its found speaker (rule R1, R2 or R3) is its true speaker.
5. Choices: the clustering threshold of each model comes from `libri_dev` only. The model, the fp32 segmentation and the voice memory threshold come from the `libri_test` and `ami` tables.

## 8. Commands

All files are in `scratch/sb3/` (gitignored). Python 3.12 venv `scratch/sb3/venv` with `sherpa-onnx` 2.0.3, `av` 19.0.2 (PyAV, with its own FFmpeg build: `libopus` and `aac`), `numpy`, `scipy`, `soundfile`, `psutil`. The `.dev` FFmpeg has only DLLs, no `ffmpeg.exe`, so the codec chain uses PyAV.

1. Make the windows: `scripts\low.cmd python scratch/sb3/prep_libri.py dev 8`, `... prep_libri.py test 20`, `... prep_ami.py`.
2. Word times: `scripts\low.cmd python scratch/sb3/run_parakeet.py data/libri_test data/ami_win owner`.
3. Threshold sweep: `bash scratch/sb3/sweep_dev.sh 0` and `... 1` (2 lanes). Table: `python scratch/sb3/dev_table.py`.
4. Test runs: `bash scratch/sb3/run_test.sh <name>:<model file>:<threshold> ...`. It runs `run_diar.py <tag> <model> int8 <threshold> data/libri_test data/ami_win owner` and `run_diar.py <tag> <model> int8 fixed data/libri_test data/ami_win`. fp32: `run_diar.py test_campplus_fp32_auto 3dspeaker_speech_campplus_sv_en_voxceleb_16k.onnx fp32 0.7 data/libri_test data/ami_win owner`.
5. Scores: `python scratch/sb3/score.py <tag>`. Owner clips: `python scratch/sb3/owner_report.py <tag>`.
6. Voice memory: `scripts\low.cmd python scratch/sb3/voice_memory.py <tag> <model file>`.
7. Timing: `bash scratch/sb3/run_timing.sh time`, `... time2 reverse`, `... time3`.
8. All tables: `python scratch/sb3/summary.py`.

## 9. Models: downloads and licenses

| File | Download | Size | SHA-256 | License | Duties |
|---|---|---|---|---|---|
| `sherpa-onnx-pyannote-segmentation-3-0.tar.bz2` (contains `model.onnx` 5,992,913 B and `model.int8.onnx` 1,540,506 B) | https://github.com/k2-fsa/sherpa-onnx/releases/download/speaker-segmentation-models/sherpa-onnx-pyannote-segmentation-3-0.tar.bz2 | 6,958,444 B | `24615ee884c897d9d2ba09bb4d30da6bb1b15e685065962db5b02e76e4996488` | MIT (`LICENSE` in the archive: "Copyright (c) 2022 CNRS"). Source model: [pyannote/segmentation-3.0](https://huggingface.co/pyannote/segmentation-3.0) | Ship the copyright line and the MIT text |
| `3dspeaker_speech_campplus_sv_en_voxceleb_16k.onnx` | https://github.com/k2-fsa/sherpa-onnx/releases/download/speaker-recongition-models/3dspeaker_speech_campplus_sv_en_voxceleb_16k.onnx | 29,596,979 B | `98daf9bcf1c8abf3db374fec4c27a5eda7c58705bb3f180d057b085a72a88bb5` | Apache-2.0 ([model card](https://www.modelscope.cn/models/iic/speech_campplus_sv_en_voxceleb_16k), [3D-Speaker](https://github.com/modelscope/3D-Speaker)) | Ship the Apache-2.0 text. Say that the file is changed (ONNX export by k2-fsa) |
| `3dspeaker_speech_eres2net_sv_en_voxceleb_16k.onnx` | https://github.com/k2-fsa/sherpa-onnx/releases/download/speaker-recongition-models/3dspeaker_speech_eres2net_sv_en_voxceleb_16k.onnx | 26,485,264 B | `c4947caf150b8502fdd75bbe4089b971ab1ec42e90ee3ba547faca2cde44d9ee` | Apache-2.0 ([model card](https://www.modelscope.cn/models/iic/speech_eres2net_sv_en_voxceleb_16k)) | As CAM++ |
| `nemo_en_titanet_small.onnx` | https://github.com/k2-fsa/sherpa-onnx/releases/download/speaker-recongition-models/nemo_en_titanet_small.onnx | 40,257,283 B | `ad4a1802485d8b34c722d2a9d04249662f2ece5d28a7a039063ca22f515a789e` | The NeMo toolkit license, Apache-2.0 ([model card](https://catalog.ngc.nvidia.com/orgs/nvidia/nemo/models/titanet_small/1.19.0)) | As CAM++ |
| `wespeaker_en_voxceleb_resnet34_LM.onnx` | https://github.com/k2-fsa/sherpa-onnx/releases/download/speaker-recongition-models/wespeaker_en_voxceleb_resnet34_LM.onnx | 26,530,589 B | `ce2c5db3fb2c438f1d58de35577c951bc27ea0d41ef74968de4a480a1a59e39b` | CC-BY-4.0 ([model card](https://huggingface.co/Wespeaker/wespeaker-voxceleb-resnet34-LM), [WeSpeaker license note](https://wenet-e2e.github.io/wespeaker/pretrained.html)) | Credit WeSpeaker, link the license, say that the file is changed |
| `sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2` (words only, as WP-SB1) | https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2 | 487,211,443 B | `1495e91b59d7fc53ddca91f3431758ec99f8fa253fdb0e1e851be0f72b14b0f9` | CC-BY-4.0 | See `subtitles-asr.md` |
| `silero_vad.onnx` | https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/silero_vad.onnx | 643,854 B | `9e2449e1087496d8d4caba907f23e0bd3f78d91fa552479bb9c23ac09cbb1fd6` | MIT | See `subtitles-asr.md` |

Notes:

1. The release tag is spelled `speaker-recongition-models` in sherpa-onnx.
2. The `checksum.txt` of that release (uploaded 2026-12-07 01:01 UTC) gives `e9848563...9012` for `wespeaker_en_voxceleb_resnet34_LM.onnx`. The file was uploaded again at 14:23 UTC on the same day, and its SHA-256 is now the value in the table. The 3 other embedding files match `checksum.txt`. WP-SB4 must pin the SHA-256 of the file it ships.
3. The pyannote source model on Hugging Face asks for a sign-in to download. The sherpa-onnx archive does not.

## 10. Data downloads

| File | Download | Size | SHA-256 | License |
|---|---|---|---|---|
| `test-clean.tar.gz` (LibriSpeech) | https://www.openslr.org/resources/12/test-clean.tar.gz | 346,663,984 B | `39fde525e59672dc6d1551919b1478f724438a95aa55f874b576be21967e6c23` | CC-BY-4.0 |
| `ES2004a`, `IS1009a`, `TS3003a`, `EN2002a` `.Mix-Headset.wav` (AMI) | `https://groups.inf.ed.ac.uk/ami/AMICorpusMirror/amicorpus/<meeting>/audio/<meeting>.Mix-Headset.wav` | 177,170,839 B in total | not pinned | CC-BY-4.0 |
| The 4 `.rttm` files | `https://raw.githubusercontent.com/pyannote/AMI-diarization-setup/main/only_words/rttms/test/<meeting>.rttm` | 83,120 B in total | not pinned | Apache-2.0 (repository) |

## 11. Tests that only the owner can do

1. A real party clip: 4 to 6 friends on Discord during a match. Count the lines with a wrong speaker after the split. The `libri_test` result predicts about 3 wrong lines in 13 with 6 speakers.
2. Voice memory across days: the same friends in clips of 2 different days. The test here used different book chapters, not different days, microphones or moods.
3. Discord noise suppression (Krisp) and push-to-talk change the voices. The test chain has no noise suppression.
