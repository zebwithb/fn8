# WP-SB4: engine of several speakers (voice split, voice memory, 2 lines at once in the export)

Lane: Opus 5.5, thinking high (omp). Depends on: WP-SB2 (subtitles engine), WP-SB3 (measurement, `docs/research/subtitles-diarization.md`, merge `522993e`), WP-D17 (design, `design/v2/spec.md` section 22, approved, answers `3f2347a`). WP-U12 builds the screens on your API after you.

## Goal

The owner said (2026-12-07): "the subtitles track must include editing for multiple speakers. discord may have more than one (edge case in parties), up to 5 or 6 (considering overwatch) -> and own subs. the UI might get messy, so it would be useful if we optimize the 'workspace'".

fn8 records Discord as ONE mixed track and the mic as its own track. fn8 splits the Discord voices on the PC.

## The owner's choices (binding)

1. Automatic voice split, then the owner fixes wrong lines by hand. No speaker count question.
2. The owner is speaker 1 (`You`, from the `Mic` track). Discord voices are `Speaker 2` to `Speaker 7`; the number in a name is its key. Names are renamable; fn8 remembers voices so a name comes back in the next clip. Voice prints stay on this PC and have no sound.
3. On the video: a color per speaker (changeable; a color wheel in the UI), hide a speaker, 2 lines at the same time in 2 slots (section 22.8). No name before a line. In `Word pop` the words have the speaker color and the current word the highlight color.
4. CPU only. No GPU provider (COMMON 2.10; the owner did not allow it).
5. Earlier choices stay: `Auto subtitles` makes lines only, no automatic `Save`; a muted track hides its lines; no `.srt`.

## The decisions of the integrator from WP-SB3 (binding)

1. Models: pyannote segmentation 3.0 `model.onnx` (fp32, MIT, "Copyright (c) 2022 CNRS") and `3dspeaker_speech_campplus_sv_en_voxceleb_16k.onnx` (CAM++, Apache-2.0, ONNX export by k2-fsa). URLs, sizes and SHA-256 are in section 9 of the research document. Together about 37 MB: the second model state of need 8 (a download of its own, as the speech model: `.part` resume, SHA-256, `Remove`).
2. sherpa-onnx `OfflineSpeakerDiarization` with automatic count: `num_clusters -1`, `threshold 0.7`, `min_duration_on 0.3`, `min_duration_off 0.5`.
3. Line rule R1: a line takes the speaker that covers most of its words. A line is **unsure** (need 4) when that speaker covers less than 80 % of its words, or when no segment covers it. Store the share so the UI can show it.
4. Voice memory: a voice print per speaker from a second `SpeakerEmbeddingExtractor` pass over that speaker's segments. Match stored voices to the speakers of a clip 1:1 (Hungarian or greedy on cosine similarity), and give the stored name at **0.55** or more. The owner's own voice comes from the `Mic` track only.
5. More than 6 Discord voices (7 in an old `Mix` clip): keep the 6 (or 7) with the most speech, give the lines of the others to the nearest kept voice and mark them unsure, and report the found count (need 5).

## What to build (section 22.18, needs 1 to 10)

1. Needs 1, 3, 4, 5, 6, 10: the voice split as a part of the subtitles job (one percent for both parts) and as a job of its own (`Split voices`). Speaker segments (need 6) stored with the transcript, outside the edits.
2. Need 2 and 7: lines of one speaker do not overlap; lines of 2 speakers keep their real times (this changes `merge_lines` of WP-SB2). The export draws up to 2 lines at once in the 2 slots of section 22.8, each in its speaker color, no line of a hidden speaker, `Word pop` as point 3 above. A third line at the same time follows rule 8 of section 22.18, and the export and the player use the same rule: write a Rust fixture with the answers (`subtitle_rules.json` pattern) so WP-U12 can test the player against it.
3. Need 8: the voice model state for the app, like the speech model state.
4. Need 9: `subtitles.remember_voices` (default on), `subtitles.own_name` (default `You`), `ui.subtitles_workspace` (fold layout), and `speakers` in the stored edits (number, name, color, hidden). Stored voices in a file next to the library database (name, print, last seen); commands to list, rename, forget one ("Not Mira" = do not give this name to this speaker in this clip, and lower the match for that pair), and remove all.
5. Commands for the screens: move lines to a speaker (key 1 to 7), move to a new speaker, merge 2 speakers, split a line at a word, rename, hide, color. Each change is one step of `Undo`.

## Your files

- `crates/fn8-subtitles/**`, `crates/fn8-types/src/edit.rs`, `crates/fn8-types/src/config.rs`, `crates/fn8-export/src/text.rs`, `crates/fn8-export/src/reencode.rs`, `crates/fn8-export/src/lib.rs` (doc), `crates/fn8-library/**` (only if the transcript or voices need a place there), `crates/fn8-ui/src/**` and `crates/fn8-ui/tests/**` (commands, job kind, model state, fixtures), `ui/src/lib/types.ts` and `ui/src/lib/fixtures/**` (types and fixtures only, so `bun test` stays green, no screens), `THIRD-PARTY.md` and `licenses/` (the MIT text of pyannote with its copyright line, Apache-2.0 for CAM++ with the change note), `Cargo.toml` and `Cargo.lock` if needed.

Read-only: everything else.

## Acceptance (each item is a test that fails when the limit is exceeded)

1. Line assignment: on a fixed fixture of words and speaker segments (no model), R1 gives the expected speaker for each line, the 80 % unsure rule holds, and lines of one speaker never overlap.
2. A `live_` test (`#[ignore]`, model download into `scratch/`, public LibriSpeech audio as in WP-SB3, never committed): on 3 windows with 3 speakers, at least 80 % of the lines get the right speaker, and the split of 30 s takes 4 s or less on 4 threads at below-normal priority.
3. Voice memory: with 2 windows of the same 3 voices, the second window gets the stored names for at least 2 of 3 voices, and a stranger voice gets no name (fixed embeddings in a unit test for the matcher, plus the live test).
4. Export pixel tests: 2 lines in the 2 slots with 2 colors; a hidden speaker draws nothing; `Word pop` with 2 speakers; a third line follows rule 8; the older subtitle and text tests still pass unchanged.
5. First write keeps the old data (decision 5 of section 22.18): load stored edits with subtitles in a non-white color, cuts, a speed, a crop, a text item and track volumes, let the first speaker write happen, load again, and compare every value. Also an old `config.toml` with non-default values.
6. Download: wrong SHA-256 refused and deleted, resume from `.part`, `Remove` gives the bytes back (local HTTP server, as WP-SB2).
7. `cargo fmt`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test` on the crates you touch, `cd ui && bun run check && bun test`.

## Rules

1. COMMON.md applies. Never open a microphone. Play no sound. Never start or stop the owner's fn8. No `gpu_` test.
2. Run each build and test through `scripts/low.cmd`. After a fresh checkout run `scripts/dev-setup.ps1` once.
3. The repository is public: no personal data, no speech of the owner or friends, never a voice print of a real person in a fixture.
4. Give counts in your report, not time estimates. Put the final command, event, field and config names in your report: WP-U12 is briefed from it.
