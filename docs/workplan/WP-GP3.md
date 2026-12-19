# WP-GP3: the view logic of the library, the shell and Settings in Rust (`fn8-view`)

Lane: Gemini 4 Neon, thought level high (agy). Depends on: nothing. The screen packages of phase 1 depend on you.

## Goal

`docs/workplan/GPUI.md` has the owner's direction and the rules. The Svelte app keeps its logic with no window in `ui/src/lib/*.ts`, each with a Bun test file. The GPUI app needs the same logic in Rust. You port your modules into `crates/fn8-view`, with their tests.

The doc comment of `crates/fn8-view/src/lib.rs` has the rules of the crate. The most important: one copy of each rule. Before you port a function, search `fn8-types`, `fn8-export`, `fn8-library`, `fn8-games` and `fn8-ui` for it. If Rust has it, use it and port nothing. Example: `clipEncode` of `budget.ts` is `Config::clip_encode` of `fn8-types`.

## Your modules

Each is one file `crates/fn8-view/src/<name>.rs` from `ui/src/lib/<name>.ts`, with the tests of `ui/src/lib/<name>.test.ts` where that file exists:

`format`, `disk`, `thumbs`, `card_marks`, `card_preview`, `navigation`, `exports`, `update_check` (its tests are in `update.test.ts`), `logs`, `pc_check`, `motion`, `mic_level`, `games`, `buffer`, `highlights`. Also the logic that `input_devices.test.ts` tests, in the module where it fits.

Rules of the port:

1. Port the logic, not the web code. A function that only calls the backend (`invoke`), touches the DOM or builds a Svelte transition has no Rust form here: list it in your report, with the place where the GPUI app needs it. `motion`: port the times, the curves and the rules (`design/v2/spec.md` section 23), not `TransitionConfig`.
2. The types are those of `fn8_ui::types`, `fn8_ui` and `fn8-types`. `ui/src/lib/types.ts` is their TypeScript copy: never port it.
3. A text for the screen is the same text, to the character. A number format is the same format.
4. Each test of the Bun file becomes a Rust test with the same inputs and the same expected values. Do not drop a test. A test that only checks web code goes into the list of rule 1.
5. An icon name (`IconName` of `icons.ts`): use a Rust enum `Icon` in `crates/fn8-view/src/icon.rs` with one variant for each name that your modules return. WP-GP0 draws the icons; it maps your enum later.
6. `budget.ts` and `edits.ts` belong to WP-GP4. Where your module needs a function of them that Rust does not have yet, write the small function in your module, private, and name it in your report, so that the integrator can join the 2 copies.

Add your `pub mod` lines to `lib.rs` below the line `// The modules of WP-GP3 go below this line, A to Z.` and nowhere else.

## Acceptance

1. `cargo test -p fn8-view` passes. Your report has a table: module, tests in the Bun file, tests in Rust, functions that Rust already had, functions with no Rust form.
2. For each ported test file, the count of Rust tests is the count of Bun tests or more.
3. `cargo tree -p fn8-view -e normal` has no `gpui` crate.

## Your files

- `crates/fn8-view/src/<your modules>.rs`, `crates/fn8-view/src/icon.rs`, your lines of `crates/fn8-view/src/lib.rs`, and `[dependencies]` of `crates/fn8-view/Cargo.toml` (`workspace = true` entries only)

Read-only: everything else, also `ui/`.

## Checks

Through `scripts/low.cmd`: `cargo fmt -p fn8-view --check`, `cargo clippy -p fn8-view --all-targets -- -D warnings`, `cargo test -p fn8-view`.

## Rules

`COMMON.md` and `GPUI.md` apply. Your work needs no GPU, no window and no web browser. Final message: the format of `COMMON.md` section 5 and the table of the acceptance.
