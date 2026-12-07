# WP-U12: build the `Subtitles` workspace with several speakers, and the color wheel

Lane: Opus 5.5, thinking high (omp). Depends on: WP-D17 (design, `design/v2/spec.md` section 22, approved, answers `3f2347a`), WP-SB4 (engine, merge `99a873f`).

## Goal

The owner said (2026-12-07): "the subtitles track must include editing for multiple speakers. discord may have more than one (edge case in parties), up to 5 or 6 (considering overwatch) -> and own subs. the UI might get messy, so it would be useful if we optimize the 'workspace'".

The engine exists. You build section 22 in `ui/` and connect it.

## The owner's choices (binding)

1. Section 22 is approved: the look and the 15 words.
2. Answers of section 22.19: the owner is speaker 1 (`You`), Discord voices are `Speaker 2` to `Speaker 7`, the number is the key; each speaker lane folds alone, the video and sound lanes fold together to 1 thin row; the line actions and the cells 1 to 7 are in the tools row; a clip opens on `Export`, U opens the workspace.
3. Question 3: the owner wrote "the colours should have a color wheel option". Integrator reading (binding, in section 22.19): in `Word pop` the words have the speaker color and the current word the highlight color; EACH color control (the color of a speaker, `HIGHLIGHT`, `COLOR` of section 18.8) gets a button `Wheel` at the end of its swatches that opens a color wheel in a popover. Only the wheel and its preview square show hue (the exemption of section 18.17); its frame, labels and buttons stay gray. Keyboard: the wheel is usable with arrow keys (hue and lightness or saturation) and the hex field stays. Add a mockup page for the wheel (dark and light) in `design/v2/`, its row in section 22, and a check in `check.py` that only the wheel and the preview have hue.
4. Earlier: `Auto subtitles` makes lines only; a muted track hides its lines; no `.srt`; no name before a line on the video; voice prints stay on this PC.

## The look (the owner's words, binding)

- "a sleek black and white, modern terminal like vibes (clean sharp edges -> no rounded edges)" and "Make it more minimalist ... explanation can be solved with little symbols or helps symbols".
- Grayscale only in the UI, monospace, `border-radius: 0`, labels of 1 to 3 words, no visible non-data text over 6 words, help glyphs with tooltips, secondary actions in the `...` menu, each action a button with words.

## The engine API (from the WP-SB4 report; the code is the truth)

- Voice model: `voice_model`, `download_voice_model`, `cancel_voice_model_download`, `remove_voice_model`, `undo_remove_voice_model`; event `voice_model`. Real size: 36.6 MB download, 35.6 MB on disk (the mockups show an old guess of 38 MB: show the engine value, and update the mockups).
- Jobs: `split_voices(request)`; job kind `split_voices`; `running.step` = `{ step: transcribing | splitting, track, done_ms, total_ms }`; `transcribed.split` = `{ speakers, voices_found, recognized }`.
- Speakers: `edit_speakers(path, edits, change)` returns `{ edits, line }` and stores nothing (the editor stores through its normal write, one `Undo` step per change). `SpeakerChange` kinds: `move_lines`, `new_speaker`, `merge`, `split_line`, `rename`, `take_voice`, `not_voice`, `hide`, `show_only`, `color`.
- Voices: `list_voices`, `rename_voice`, `remove_voice`, `remove_all_voices`, `undo_remove_voices`.
- Data: `Subtitles.speakers`; `SubtitleLine.speaker`, `unsure` (`share` | `no_segment` | `limit`), `share`; `Transcript.split` with `voices_found`, `speakers`, `segments`.
- Config: `subtitles.remember_voices`, `subtitles.own_name`, `ui.subtitles_workspace`.
- Fixtures: `speakers.json`, `speaker_rules.json` (the slot rule the player must match).
- Known engine limits: Cancel waits for the end of the split call (about 3 s per 30 s), and the progress during that call is an estimate: show it as such, without a false precise percent.

## Your files

- `ui/**`, `crates/fn8-ui/src/**` and `crates/fn8-ui/tests/**` (only command registration and fixtures if needed).
- `design/v2/spec.md` section 22 (the wheel row, engine names, the real model size), `design/v2/build.py`, `design/v2/screens/`, `design/v2/screenshots/`, `design/v2/components.css`, `design/v2/check.py` (the wheel page and its check; the section 22 pages that show `38 MB`).

Read-only: everything else.

## Acceptance (each item is a check that fails when the limit is exceeded)

1. `cd ui && bun run check && bun test` pass.
2. The player's slot rule equals the engine: `speaker_rules.json` drives a `bun test` that gives the same lines in the same slots for each row.
3. The mock has each state of the section 22 mockups and the wheel; `bun run design-check` renders each next to its mockup, dark and light, 0 problems; `bun run timeline-check` passes with 7 speaker lanes, fold and unfold, keys 1 to 7, U, J, X, Shift+Enter, Ctrl+Z.
4. Layout limits of section 22 as checks: the folded workspace is 252 px or lower, the player is 160 px or higher at 1280 x 800, with 7 speakers.
5. The first write keeps old data: load stored edits with subtitles in a non-white color, cuts, a speed, a crop, a text item and track volumes in the mock, do one speaker change, save, load again, compare every value.
6. `cargo clippy -p fn8-ui --all-targets -- -D warnings` and `cargo test -p fn8-ui` pass; each command the UI calls is in `generate_handler!` with matching names and arguments (grep in your report). `python design/v2/check.py --screenshots` passes.
7. No check opens the real window, plays sound or writes the clipboard: say so in your report.

## Rules

1. COMMON.md applies. Run each build and test through `scripts/low.cmd`: the owner may play. Never start or stop the owner's fn8. No `gpu_` test.
2. After a fresh checkout run `scripts/dev-setup.ps1` once.
3. The repository is public: mock data is invented (the user `Sam`, invented friends).
4. Give counts in your report, not time estimates.
