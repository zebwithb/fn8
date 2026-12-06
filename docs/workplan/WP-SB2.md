# WP-SB2: subtitles engine (Parakeet on this PC, burned into the export)

Lane: Opus 5.5, thinking high (omp). Depends on: WP-SB1 (model measured, merged `6d7f62b`), WP-D13 (design approved, `design/v2/spec.md` section 18, merged `dc99d09`).

## Goal

The owner asked (2026-12-06): "asr speech transcription locally hosted customisable subtitles". After the measurement the owner chose: "i think parakeet might be the best".

fn8 makes subtitles from the clip's voice tracks on this PC and burns them into the export (Discord shows no soft subtitles). No cloud, no account, no upload. You build the engine and the app backend. A later package (WP-U9) builds the screens in `ui/` on your API.

## The owner's choices (binding)

1. Model: **Parakeet TDT 0.6B v3 int8** through **sherpa-onnx**, with **Silero VAD** in front. Facts, commands, URLs and SHA-256 values: `docs/research/subtitles-asr.md` (WP-SB1). Measured there: 1.0 to 2.6 s per 30 s of track on 4 CPU threads, 0 words on silence and music, a start and an end for each word.
2. **CPU only.** Do not enable CUDA, DirectML or any other GPU provider. COMMON.md 2.10: a new GPU code path needs the owner's yes before its first run, and the owner did not give it.
3. Voices: the `Mic` and `Discord` tracks. No game voice lines. No speaker labels. An old clip with one `Mix` track: transcribe the `Mix`, and mark the lines with the track `mix`.
4. When: the `Subtitles` tab (`Start`, key U) and the setting `Auto subtitles` (default off). The owner chose for `Auto subtitles`: "A: words wait, I press Save when I want them". So an automatic job makes the lines only. It does NOT do a `Save`, and the clip file, the card and the clipboard do not change. Automatic jobs never run while a game records.
5. Look: 2 styles chosen for each clip, `Line` (1 to 2 rows at the bottom) and `Word pop` (1 to 3 big words, the current word in the highlight color). Controls: the words and the times, size S/M/L, position (drag), text color, highlight color, font (Windows fonts).
6. No `.srt` file.
7. Model: download on first use, SHA-256 checked, in the app process (`fn8-ui.exe`). The recorder `fn8.exe` never uses the network and never loads the model.
8. Owner answers on the screens: a muted track hides its lines. Enter ends typing (UI only).

## The design is binding

Read `design/v2/spec.md` section 18 completely. Sections 18.3 (data and rules for lines), 18.10 (model states), 18.12 (automatic jobs and the queue), 18.13 (export, predicted size) and 18.18 (the 11 needs of the screens) are your requirements. Section 18.18 says the names are a proposal: you choose the final names, and you write them in your crate's `lib.rs` doc so that WP-U9 can build on them.

Provide each of the 11 needs of section 18.18:

1. A start and an end for each word.
2. The track of each line (`mic`, `discord`, `mix`).
3. Lines that do not overlap, from the 2 voice tracks together (rule 18.3.1).
4. The transcript stays with the clip, outside the edits. `Start` after `Remove subtitles` or `Reset edits` brings the lines back with no model run.
5. A subtitles job is a job of the export queue (`crates/fn8-ui/src/export_queue.rs`): percent, Cancel, `Retry`, and `Wait for game` (`ui.wait_for_game`).
6. The model state as 1 value for the app: none, downloading (bytes done, total), failed (reason), ready (size on disk). `Remove` deletes the model.
7. The export draws text in 2 user colors, in any Windows font family (bold face), in 1 or 2 rows, plus the `Word pop` style. Extend `crates/fn8-export/src/text.rs` (DirectWrite, today white Cascadia Mono Bold, 1 row). The existing text items keep their exact look.
8. The list of the Windows font families with a bold face (DirectWrite).
9. The language that the model found, as a code, if the model gives one. WP-SB1: sherpa-onnx gives no language for Parakeet. Then return `None` and say so; `Auto` stays without a code.
10. Config: `subtitles.auto` (default false), `subtitles.language` (default `"auto"`), `ui.subtitle_style` (last style the user set).
11. A download that continues from a `.part` file after a network error.

## Your files

- New crate `crates/fn8-subtitles/**`: model files (paths, download, resume, SHA-256, remove), VAD + Parakeet transcription, the rules that make lines, the job API.
- `crates/fn8-types/src/edit.rs` and `crates/fn8-types/src/config.rs`: the subtitle data in `ClipEdits` and the 3 config fields. Old config files and old stored edits must load unchanged (serde defaults).
- `crates/fn8-export/src/text.rs`, `crates/fn8-export/src/reencode.rs` and `crates/fn8-export/src/lib.rs` (doc): draw the subtitles.
- `crates/fn8-library/**` only if the transcript needs a place there (a file next to the clip, or a column). If you change the schema, see Acceptance 6.
- `crates/fn8-ui/src/**` (not `ui/`): Tauri commands, the queue job kind, the model download in the app, `Auto subtitles`, and the `Status` or event fields the screens need. Also the fixtures in `crates/fn8-ui/tests/` that your new fields change (`FN8_UPDATE_FIXTURES=1 cargo test -p fn8-ui --test contract`).
- Root `Cargo.toml` (workspace member, `[workspace.dependencies]` entries for `sherpa-onnx` and anything you need, for example `sha2`), `Cargo.lock`.
- `scripts/publish.ps1`: ship the runtime DLLs of sherpa-onnx next to `fn8-ui.exe`, if your build needs them.
- `THIRD-PARTY.md` and `licenses/`: credit for the model (CC-BY-4.0: NVIDIA, the license link, "int8 ONNX export by k2-fsa"), sherpa-onnx (Apache-2.0), ONNX Runtime (MIT).

Read-only: everything else, `ui/` included.

## Acceptance (each item is a test that fails when the limit is exceeded)

1. **No made-up text:** 0 words on 30 s of digital silence, and 0 words on 30 s of synthetic music (generate both in the test). More than 0 words fails.
2. **Speed:** a `measure_` test in release (`#[ignore]`) runs 30 s of speech on 4 threads below normal priority and fails above 4.0 s. Speech: a public sample (for example the LibriSpeech FLAC of the Parakeet model card, CC-BY-4.0), downloaded into `scratch/` at test time, never committed. Mark tests that need the model or the network `live_`.
3. **Words and lines:** word times rise, lie inside the track, and each word lies inside its line. Lines do not overlap, also with mic and Discord speech at the same time. Test the line rules of 18.3.5 on fixed word lists (no model needed).
4. **Download:** a wrong SHA-256 is refused and the file is deleted. An interrupted download continues from the `.part` file (a local HTTP server in the test, not the internet). `Remove` gives back the bytes.
5. **Export:** pixel tests like the existing tests of `text.rs`: `Line` with 2 rows, `Word pop` with the highlight on the current word, a user color, a non-default font, the position. The existing text item tests still pass unchanged. A line of a muted track is not drawn. A line in a removed part is not drawn, and a line in a 0.5x part shows twice as long.
6. **Existing data survives:** load stored edits with cuts, a speed, a 9:16 crop, a text item and track volumes, run a subtitles job that writes the subtitles, load again, and compare every old value. Do the same for an old `config.toml` with non-default values and the first config write. If you change the library schema, also prove it on a COPY of a library database with non-default values (`favorite`, `title`).
7. **Auto subtitles:** with `subtitles.auto` on, a new clip gets a queued subtitles job. While a game records, the job does not start. The clip file and its edited version do not change.
8. **Recorder stays lean:** `fn8.exe` does not link sherpa-onnx (check the import table or the dependency tree in a test or in your report).

## Risks to examine and report

1. Windows 11 has its own `onnxruntime.dll` in `System32` (Windows ML). Make sure `fn8-ui.exe` loads the ONNX Runtime version that sherpa-onnx needs (DLL next to the exe, or a static link). Say which one you chose and how you proved it.
2. The package size: WP-SB1 measured about 22.6 MB of DLLs. Report the real number for `fn8-ui.exe` and its DLLs.
3. RAM: about 0.9 GB with VAD. Load the model only for a job and free it after the queue has no subtitle job.

## Rules

1. COMMON.md applies. Never open a microphone. Play no sound. Run each build and test through `scripts/low.cmd`: the owner may play.
2. No `gpu_` test, and no D3D11 export path (COMMON 2.10).
3. Never commit speech of the owner or of friends. Fixtures are synthetic or public samples downloaded at test time into `scratch/`.
4. The repository is public: no personal data (COMMON 3.7).
5. Give counts in your report, not time estimates. Put the final API (names of commands, events, fields) in your report: WP-U9 is briefed from it.
