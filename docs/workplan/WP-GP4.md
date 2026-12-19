# WP-GP4: the view logic of the editor and the subtitles in Rust (`fn8-view`)

Lane: Opus 5.5, thinking medium (omp). Depends on: nothing. The Editor packages of phase 1 depend on you.

## Goal

`docs/workplan/GPUI.md` has the owner's direction and the rules. The Svelte app keeps its logic with no window in `ui/src/lib/*.ts`, each with a Bun test file. The GPUI editor needs the same logic in Rust. You port your modules into `crates/fn8-view`, with their tests.

The doc comment of `crates/fn8-view/src/lib.rs` has the rules of the crate. The most important: one copy of each rule. The editor logic of TypeScript is in large part a copy of Rust rules: `fn8_types::edit` (`ClipEdits`, its checks, the kept parts, the speeds), `fn8_types::budget`, `fn8-export` (the plan of an export, the crop, the text) and `fn8_ui::types` (`predict_export_budget`). Before you port a function, search these crates for it. If Rust has it, use it and port nothing. If Rust has it in a private place, name it in your report as a contract change request (make it public); until then write the small function in your module and mark it.

## Your modules

Each is one file `crates/fn8-view/src/<name>.rs` from `ui/src/lib/<name>.ts`, with the tests of `ui/src/lib/<name>.test.ts` where that file exists:

`edits`, `budget`, `audio`, `waveform`, `wheel`, `editor_keys`, `versions`, `speakers`, `subtitles`.

Rules of the port:

1. Port the logic, not the web code. `audio.ts` has the mix of the lanes on the time line of the export (the output segments, the gain of each lane, the speed of each part, the limiter): port the math and the plan of the mix as data. The Web Audio graph (`AudioContext`, nodes) has no Rust form here: `fn8-player` (WP-GP1) plays samples from a source that the editor package builds from your plan. List each function with no Rust form in your report, with the place where the GPUI app needs it.
2. The types are those of `fn8_types::edit`, `fn8_ui::types` and `fn8-types`. `ui/src/lib/types.ts` is their TypeScript copy: never port it.
3. A text for the screen is the same text, to the character. A number format is the same format.
4. Each test of the Bun file becomes a Rust test with the same inputs and the same expected values. Do not drop a test.
5. `format.ts` belongs to WP-GP3. Where your module needs a function of it, write the small function in your module, private, and name it in your report, so that the integrator can join the 2 copies. The constant `COPY_NEEDS_REENCODE` is yours.
6. Where the TypeScript rule and the Rust rule of the engine disagree, the engine is right for the result of an export, but the screen of the Svelte app is what the owner knows. Do not pick: report each difference with an input that shows it.

Add your `pub mod` lines to `lib.rs` below the line `// The modules of WP-GP4 go below this line, A to Z.` and nowhere else.

## Acceptance

1. `cargo test -p fn8-view` passes. Your report has a table: module, tests in the Bun file, tests in Rust, functions that Rust already had, functions with no Rust form.
2. For each ported test file, the count of Rust tests is the count of Bun tests or more.
3. `cargo tree -p fn8-view -e normal` has no `gpui` crate.

## Your files

- `crates/fn8-view/src/<your modules>.rs`, your lines of `crates/fn8-view/src/lib.rs`, and `[dependencies]` of `crates/fn8-view/Cargo.toml` (`workspace = true` entries only)

Read-only: everything else, also `ui/` and `crates/fn8-types`.

## Checks

Through `scripts/low.cmd`: `cargo fmt -p fn8-view --check`, `cargo clippy -p fn8-view --all-targets -- -D warnings`, `cargo test -p fn8-view`.

## Rules

`COMMON.md` and `GPUI.md` apply. Your work needs no GPU, no window and no web browser. Final message: the format of `COMMON.md` section 5, the table of the acceptance, and the list of differences of rule 6.
