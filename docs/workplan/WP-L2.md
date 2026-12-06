# WP-L2: clip versions (Save, Original, Save as new) and Copy of the edited clip (engine)

Lane: Opus 5.5, thinking high (omp). Depends on: WP-X4 and WP-U6 (export queue, on master).

## Goal

The owner said (2026-12-06): "also another thing is when an exported clip is made it should overwrite the clipboard original clip with the exported clip. doing ctrl c on an in flight editing clip could be possible exporting it and putting it into your clipboard. would need some kind of 'original version' and save as new functions."

Today:

1. F8 saves a clip and puts the original on the clipboard.
2. `Export` in the editor makes a SECOND clip in the library (`<name> (20 MB).mp4`) and copies it when its job ends (the copy rule, `crates/fn8-ui/src/export_queue.rs`).
3. `Copy` / Ctrl+C in the editor header copies the ORIGINAL file, also when the clip has edits (`ui/src/lib/screens/Editor.svelte`, the header `Copy` button).

You build the engine of a new model. WP-D11 designs the screens at the same time; the owner approves them, then WP-U7 builds them. Until then the editor keeps working through the commands of today plus yours.

## The model (decisions of the integrator, binding)

1. **One clip, two files.** A clip has its original (the file that F8 saved, never changed) and at most one edited version (a render of the edits of the clip). The library shows ONE card for the clip. The card, its size badge, Copy, drag-out and the player use the current version: the edited version when it exists, else the original.
2. **Edits stay non-destructive.** The editor always edits from the original with the stored edits (`ClipEdits`, schema 3). The edited version is only a render. A new render replaces the old edited version (the old file is deleted after the new one is complete, never before).
3. **Save** (the export of today, new default): render the edits into the clip's edited version with the chosen target. When the job ends, the edited version goes to the clipboard if the job asked for a copy (copy rule of today).
4. **Save as new:** today's behavior: a new, separate clip with its own original (the render) and no edits.
5. **Original:** the clip goes back to its original: the edited version file is deleted (Recycle Bin through the recycler of today) and the edits stay stored, so the user can Save again. Undo of `Original` is not required; say if it is cheap.
6. **Clipboard swap:** when an edited version is made and the clipboard holds the ORIGINAL file of that same clip (the F8 auto copy), replace it with the edited version, also when the job did not ask for a copy. Never touch a clipboard that holds anything else. Reading the clipboard (`CF_HDROP` file list) is allowed; writing happens only in these cases.
7. **Copy of an edited clip in flight (Ctrl+C):** a new command copies the clip in its current state:
   - no edits, or the stored edits are already rendered and unchanged: copy the current version at once;
   - edits that are not rendered yet: add a Save job (target: the target of the clip's last export, else the clip's own limit, else `Fit 20 MB`) with a copy, and return the job ID. The window follows it like any job.
8. **Delete** of a clip removes both files. **Rename** and **move** (library of today) keep the two files together. **Storage cap** counts both files. The **scan** of the clip folder must not show an edited version file as a second clip: choose a file name rule (for example `<name>.edit.mp4`, or a hidden subfolder) and document it.
9. **Library schema 4:** add what the model needs (for example `edited_path`, `edited_bytes`, `edited_edits_hash` or the target). The first open of an older library must keep every old value. Old export files (`<name> (20 MB).mp4`) stay separate clips: no guess about their source.

## Your files

- `crates/fn8-library/**`
- `crates/fn8-ui/**` (backend, real, mock backend, queue, commands, types, `tests/contract.rs`)
- `ui/src/lib/types.ts`, `ui/src/lib/backend.ts`, `ui/src/lib/mock.ts`, `ui/src/lib/exports.ts`, `ui/src/lib/contract.test.ts`, `ui/src/lib/fixtures/**`
- `ui/src/lib/screens/Editor.svelte` and `Library.svelte`: ONLY so that today's buttons keep working on the new model (Export = Save; the header Copy = the new copy command). No new controls: WP-U7 builds them after the owner approves WP-D11.
- `Cargo.lock`

Read-only: everything else, also `crates/fn8-types` (write a contract change request if `ClipMeta` must change; the library can return its own type until then) and `design/`.

## Read first

1. `crates/fn8-library/src/db.rs` (migrations, `add`, `set_edits`, `scan`, `remove`, `rename_file`), `crates/fn8-library/src/lib.rs`.
2. `crates/fn8-ui/src/export_queue.rs` (copy rule), `real.rs` (`export_path`, `run_export`), `clipboard.rs`, `backend.rs`, `commands.rs`, `types.rs`.
3. `ui/src/lib/screens/Editor.svelte` (`exportNow`, `copy`, the header), `Library.svelte`, `exports.ts`.
4. `docs/workplan/WP-X4.md`, `WP-U6.md`.

## Acceptance (each check fails when its limit is exceeded)

1. Library tests: Save makes one card with an edited version; a second Save replaces it (the old file is gone only after the new one is complete); Original deletes the edited version and keeps the edits; Save as new makes a second card; delete, rename, move and the storage cap handle both files; a scan shows no edited version as a clip.
2. Migration: a schema 3 library with nondefault values in every column (favorite, title, tracks, edits) opens as schema 4 with every value kept (test), and the integrator's probe on a copy of the owner's library (counts only).
3. Clipboard swap with a fake clipboard: the original of the same clip on the clipboard gets replaced; any other content stays; no write when nothing matches.
4. Copy in flight: the 3 cases of decision 7 (instant, rendered and unchanged, new job), with the fake export of the queue tests.
5. Contract fixtures for every new shape, checked in `contract.test.ts`. The mock backend has the same model, so `bun test` and the headless checks test real logic.
6. Today's screens still work: `bun run design-check`, `timeline-check`, `queue-check`, `settings-check`, `games-check` pass.
7. Through `scripts/low.cmd`: `cargo fmt --all --check`; `cargo clippy -p fn8-library -p fn8-ui --all-targets -- -D warnings`; `cargo test -p fn8-library -p fn8-ui`; in `ui/`: `bun run check`, `bun test`.

## Rules

1. COMMON.md applies, in full. Note sections 2.9 (`scripts/low.cmd`), 2.10 (no D3D11 GPU runs) and 3.7 (the repository is public: synthetic data only, the user `Sam`).
2. Never write the owner's real clipboard in a test: use a fake. Never touch the owner's real library: work on copies in `scratch/` or a temp folder.
3. The owner uses fn8 while you work. Never start, stop or change the installed `fn8.exe` or `fn8-ui.exe`. Open no window. Run `gpu_` tests only when no game records (read the last lines of `%LOCALAPPDATA%\fn8\logs\fn8.log`).
4. Give counts in your report, not time estimates.

## Not in this package

The new controls and their look (WP-D11 designs them, WP-U7 builds them), more than one edited version per clip, a release.
