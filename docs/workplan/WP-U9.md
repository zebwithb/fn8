# WP-U9: build the subtitle screens on the engine of WP-SB2

Lane: Opus 5.5, thinking high (omp). Depends on: WP-D13 (design, `design/v2/spec.md` section 18, approved), WP-SB2 (engine, merged `62a9fe9`, review fixes `2fa062e`, `be9cbaa`).

## Goal

The owner asked (2026-12-06): "asr speech transcription locally hosted customisable subtitles", and chose the model: "i think parakeet might be the best". The engine exists. You build the screens of section 18 in `ui/` and connect them to the engine.

## The owner's choices (binding)

1. Design section 18 is approved: the look and the 16 words. The answers of section 18.19: the tab `Subtitles` next to `Export` with the key U; Enter ends the typing, Shift+Enter splits; the lines of a muted track go away; `Auto subtitles` makes the lines only (the owner: "A: words wait, I press Save when I want them"): no automatic `Save`, the card and `Copy` keep the original.
2. The look of the burned-in subtitles is approved (owner "yes" on the `Line` and `Word pop` pictures of WP-SB2).
3. **Language: remove it.** The owner chose "Remove the Language select (editor and Settings)", because Parakeet finds the language by itself and cannot take or report a language. This changes section 18: no `Language` select in the head of the list, no `Language` row in Settings > Subtitles, no `Auto · EN`, and no tooltip about languages. Remove the engine plumbing too, so no dead code stays: the command `subtitle_languages`, the `language` of the `start_subtitles` request, `subtitles.language` in the config, the `language` fields in `fn8_types::edit`, `crates/fn8-subtitles/src/languages.rs` and `detected_language`. An old `config.toml` that still has `subtitles.language` must load, and the first write must keep every other value.
4. Speed is accepted as measured (2.5 s per 30 s, 3.7 s under load). CPU only: no GPU provider (COMMON 2.10).

## The look (the owner's words, binding)

- "a sleek black and white, modern terminal like vibes (clean sharp edges -> no rounded edges)" and "Make it more minimalist ... explanation can be solved with little symbols or helps symbols".
- Grayscale only, monospace, `border-radius: 0`, labels of 1 to 3 words, no visible non-data text over 6 words, help glyphs with tooltips, secondary actions in the `...` menu, each action a button with words. The subtitle colors are video content: only the color swatches and the video preview show hue (the exemption of section 18.17).

## The engine API (from the WP-SB2 report; the code is the truth)

- Commands: `subtitle_model`, `download_subtitle_model`, `cancel_subtitle_model_download`, `remove_subtitle_model` (also turns `Auto subtitles` off), `undo_remove_subtitle_model` (turns it on again), `start_subtitles(request: { clip_path, replace? })` returns `transcript { edits }` or `queued { id }`, `clip_transcript(path)`, `font_families` (`{ name, bold }`).
- Event: `subtitle_model { model }`. Model state: `none`, `downloading`, `failed { reason: network | check | disk_full }`, `ready { disk_bytes }`.
- Queue: `QueuedExport.kind` = `export`, `subtitles` or `auto_subtitles`. A finished subtitles job is `ExportState::transcribed { lines, written }`. 0 lines = `No speech`.
- Errors: `NoModel`, `NoVoiceTrack`.
- Rule: after `transcribed { written: true }` for the open clip, read the edits again (`get_clip_edits`) before the next write, so a write from the editor never replaces the lines of the job.

Where section 18 and the engine names differ, the engine names are correct: update section 18 to them.

## Your files

- `ui/**` (screens, `types.ts`, the mock, the tests, the design check of the UI).
- `crates/fn8-ui/src/**` and `crates/fn8-ui/tests/**` (commands, fixtures).
- For the language removal only: `crates/fn8-subtitles/**`, `crates/fn8-types/src/config.rs`, `crates/fn8-types/src/edit.rs`.
- `design/v2/spec.md` section 18 (the language removal, and engine names), and the section 18 mockups and screenshots that show the language (`design/v2/build.py`, `design/v2/screens/`, `design/v2/screenshots/`, `design/v2/check.py` only if needed).

Read-only: everything else.

## Acceptance (each item is a check that fails when the limit is exceeded)

1. `cd ui && bun run check && bun test` pass. Today `bun test` fails 4 tests in `contract.test.ts`, because the Rust fixtures have the new keys (`subtitles` in `config.json`, `kind` in the queue jobs) and `types.ts` does not. Add the types (also `subtitles.json`) and fix the checker test; do not loosen the exact-key checks.
2. The mock has each state of the section 18 mockups (without the language). `bun run design-check` renders each next to its mockup, dark and light, 0 problems. `bun run timeline-check` passes with the subtitle lane.
3. A `bun test` for each rule of the screens that repeats an engine rule (the lines of a muted track hide, a line in a removed part hides, the current word of `Word pop`) uses a Rust fixture with the engine's answers, in the pattern of `crates/fn8-ui/tests/contract.rs`.
4. Keys: U, Enter, Shift+Enter, J (join), X (remove a line) work and do not clash with the keys of sections 6, 15 and 16 (a test over the key table).
5. The first write keeps old values: an old `config.toml` with non-default values and `subtitles.language = "nl"` loads, the first config write keeps every other value, and `subtitles.language` is gone or ignored. Old stored edits with a `language` field load.
6. Rust: `cargo fmt`, `cargo clippy -p fn8-ui -p fn8-subtitles -p fn8-types --all-targets -- -D warnings`, `cargo test` on those crates pass. Every new Tauri command is in `generate_handler!`, and the `invoke` names and argument names match (grep in your report).
7. No check opens the real window: say so in your report.

## Rules

1. COMMON.md applies. No window, no sound, no microphone. Run each build and test through `scripts/low.cmd`: the owner may play.
2. No `gpu_` test. Never start or stop the owner's fn8.
3. After a fresh checkout run `scripts/dev-setup.ps1` once: the sherpa-onnx archive is now pinned there (`SHERPA_ONNX_ARCHIVE_DIR`).
4. The repository is public: no personal data (COMMON 3.7). Mock data is invented.
5. Give counts in your report, not time estimates.
