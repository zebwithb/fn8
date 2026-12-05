# WP-I2: connect the editor (WP-U3) to the new export (WP-X2)

Lane: Opus 5.5, thinking medium (omp). Wave 3. Depends on: WP-U3 (merge `7468d9c`) and WP-X2 (merge `a0d4411`), both on master.

## Goal

Master does not build `fn8-ui` now: WP-X2 changed the `fn8-export` API (`ExportJob` takes `edits: ClipEdits`, `Segment` and `segments` are gone, `snap_segments`, `kept_ms` and `ExportPlan::segments` use `fn8_types::edit::KeptSegment`, `ExportPlan` gained `output_ms` and `estimated_ms`, new `crop_area`, `smooth_available`, and the errors `CopyNeedsReencode`, `SmoothUnavailable`, `Smooth`, `Text`). Read the API doc at the top of `crates/fn8-export/src/lib.rs` first.

Connect the editor to it, so what the owner edits is what the export makes. The owner asked for the editing (2026-12-04: "in the editor is it possible to do more eidting"), approved the design ("the editor design is a good upgrade") and the smooth export ("the smooth demo is nice"). The editor ships to the owner in one update after this package.

The look is design v2: black and white, square corners, few words (labels of 1 to 3 words, explanations in a `?` tooltip). See `design/v2/spec.md`.

## Your files

- `crates/fn8-ui/**`
- `ui/src/**`, `ui/scripts/**`
- `design/v2/spec.md`: only section 6.6 (Save copy) and the export info bars of section 10.5

Read-only: everything else, also `crates/fn8-export` and `crates/fn8-types` (contract change requests in your report).

## Deliver

1. **Build again:** move `fn8-ui` to the new API. Remove `fn8_ui::edit_segments` and every use of `Segment`.
2. **One request shape:** `ExportPredictionRequest` and `ExportRequest` carry `edits: ClipEdits` only (remove `segments` everywhere, clean cutover). `Settings.svelte` sends the edits of a whole clip (`ClipEdits` with one part, as `ClipEdits::new`) for its output-format preview.
3. **Real prediction:** `predict_export` uses `fn8_export::plan_source` with the edits, the target, the mode (`KeyframeCopy` for Save copy) and the profile encoding, and returns its picture size, fps, predicted bytes, `output_ms` and `estimated_ms`. Remove WP-U3's stand-in estimate for speed and crop. `export_clip` builds `ExportJob { edits, .. }`.
4. **The UI copy of the size rules** (`ui/src/lib/budget.ts`, used by the mock backend): make it give the same results as `plan_source` for the same edits (export length after speed, crop width from `crop_area`, the profile floors). Extend the Rust to TypeScript fixture `predictions.json` with cases that have speed, cuts, crop and Smooth, and keep the contract test that compares them.
5. **Smooth:** the switch is disabled with the tooltip `Smooth needs the helper files.` when `smooth_available()` is false (a new backend field or command). With Smooth on, the export panel shows the time estimate from `estimated_ms` (for example `~3 min`), and progress and Cancel keep working.
6. **Errors:** map `CopyNeedsReencode`, `SmoothUnavailable`, `Smooth` and `Text` to the `Export failed` info bar with a short title and a 1-sentence tooltip each (spec 10.5).
7. **Text preview rule:** the export draws text with the em size = `TextSize::height_fraction` x export picture height, centered at `x`, `y`. Make the editor preview use the same rule (CSS font size from the em size, same font Cascadia Mono Bold), so the preview matches the file.
8. **Spec 6.6:** `Save copy` is enabled only for `is_cuts_only()` edits; its disabled tooltip names what needs a re-encode (speed, crop, text, track volume, Smooth). Update the row.

## Rules

COMMON.md applies. Do not start the Tauri window (headless `bun run dev:mock` only). GPU runs under 60 s, `gpu_` and `#[ignore]`. Synthetic clips only; never the owner's clips or library.

## Acceptance (fail when a limit is exceeded)

1. `cargo fmt --all --check`, `cargo clippy -p fn8-ui --all-targets -- -D warnings`, `cargo test -p fn8-ui` pass; `cargo test -p fn8-ui -- --ignored gpu_` passes with a real export through `export_clip` of a synthetic clip with a 2x part, a 9:16 crop and one text item: the file has the planned length (within 1 frame), 506x900 picture from a 1600x900 source, and is under its target.
2. The predictions contract: the TypeScript `predictExport` and `plan_source` agree on every fixture case (same width, height, fps, output ms; bytes within 1%).
3. `bun run check`, `bun run build`, `bun test`, `bun run timeline-check`, `bun run player-check`, `bun run design-check` pass.
4. `rg -n "segments" crates/fn8-ui ui/src` finds no request or response field named `segments` (internal `kept_segments` calls are fine).
5. Final report: a headless screenshot of the editor export panel with Smooth on and the time estimate, and one of the crop with text, where the preview text and a frame from the exported file are side by side at the same size.
