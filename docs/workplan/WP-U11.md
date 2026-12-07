# WP-U11: build the PC check, the buffer health and the 3-cell buffer switch in the window

Lane: Opus 5.5, thinking medium (omp). Depends on: WP-D16 (design, `design/v2/spec.md` section 21, approved, merge `25746cd`, answers `18e4000`), WP-PC1 (PC check engine, merge `aff2260`), WP-R3 (buffer mode, health, tray, merge `775f862`).

## Goal

The owner said (2026-12-07): "making sure that the PC that function 8 is running on ensures that every software that is running or might be conflicting is informed to the user in some parts. So I can also check why my version is running and why my friend's one is not running well. Turning the buffer on and off also sometimes works, sometimes doesn't". And: "Best would be to just have the tray icon open up the UI and that they're perfectly synced together".

The engines and the tray exist. You build the window side of section 21.

## The owner's choices (binding)

1. Section 21 is approved: the look and the 13 words.
2. Answers of section 21.16: the PC check is a line of first-run step 1; a `Blocks` finding shows there and `Next` stays on; one list, the most severe finding first; **`b`: the window switch gets the same 3 cells `Off`, `Auto`, `On` as the tray, and the row `Follow games` goes away.**
3. No warning mark in the top bar for findings (the owner did not choose it). The info bar `No video` is the one place that sends the user to the PC check.
4. Integrator reading of answer `b` (confirmed by the integrator, binding): the selected cell, in the window and in the tray, is `Status.buffer_mode`, the mode that the user selected. In `Auto` with a game that records, `Auto` stays selected; the status text and the icon show that it records. Update table 21.9 to this.

## The look (the owner's words, binding)

- "a sleek black and white, modern terminal like vibes (clean sharp edges -> no rounded edges)" and "Make it more minimalist ... explanation can be solved with little symbols or helps symbols".
- Grayscale only, monospace, `border-radius: 0`, labels of 1 to 3 words, no visible non-data text over 6 words, help glyphs with tooltips, each action a button with words. Levels differ by symbol, fill or inversion, not by hue.

## The engine API (from the reports; the code is the truth)

- PC check: commands `pc_check` -> `PcCheck { at_ms, findings }`, `last_pc_check` -> `PcCheck | null`; event `pc_check` (`{"type":"pc_check","check":…}`); `PcFinding { id, group, level: blocks | may_affect | info, name, detail, fix: string | null }`.
- Buffer: command `set_buffer_mode(mode)` with `off | auto | on`. `Status.buffer_mode`, `Status.health` (tag `kind`: `idle`, `starting`, `ok`, `restarting { reason }`, `failed { reason }`), `Status.buffer_restarts`, `Status.version`. After a failed restart `state` = `error`, `error` = `"No video"`.
- Window flag `fn8-ui --screen settings | library` (the tray `Settings` and `Open fn8`).

## What to build

1. Settings section `PC check` (section 21: rows `Last run` with `Run` / `Running`, `Found` with a count per level, the list, `Nothing found`, `Checking`, the info bar `PC check failed`). The finding buttons `Change key` (opens Settings > Save) and `Open` (a new command that opens one fixed Windows settings address; only the addresses that the findings need, a fixed list, no free URL).
2. First run step 1: the line `PC check` with `3 found` and the findings below it (at most 5), `Next` stays on.
3. Top bar: the 3-cell switch `Off` / `Auto` / `On` calls `set_buffer_mode` and shows `Status.buffer_mode`; the status `Restarting` during `health.kind = restarting`; the state Error `No video` with an info bar `No video` with `Retry` (`set_buffer_mode(on)` or the mode before) and `PC check` (opens the section).
4. Remove `Follow games`: the Settings row, `buffer.ts` logic for 2 cells, the mock, and the field `capture.auto_buffer` from `fn8_types::config` (a serde-ignored old key must still load; prove the first write keeps every other value with an old `config.toml` that has `auto_buffer = false` and nondefault values). `SetBuffer { on: false }` then means `Off`.
5. Settings opens on the section that was open last (21.8); the window shows `Restarting` during a tray `Restart` (21.7 rule 8).
6. Update section 17 and table 21.9 of `design/v2/spec.md` to the built behavior, and the section 21 mockups that show 2 cells.

## Your files

- `ui/**`, `crates/fn8-ui/src/**`, `crates/fn8-ui/tests/**`.
- For item 4 only: `crates/fn8-types/src/config.rs`, `crates/fn8/src/**` (the users of `auto_buffer`).
- `design/v2/spec.md` sections 17 and 21, and the mockups of sections 17 and 21 with their screenshots (`design/v2/build.py`, `design/v2/screens/`, `design/v2/screenshots/`, `design/v2/check.py` only if needed).

Read-only: everything else.

## Acceptance (each item is a check that fails when the limit is exceeded)

1. `cd ui && bun run check && bun test` pass. Rust fixtures of `PcCheck` with each level and of each `health` kind parse with exact keys in `contract.test.ts`.
2. Table 21.9 as a test: the tray menu model (Rust) and the top bar (TS) get the same `Status` fixtures and give the same selected cell for each row (fixture written by Rust, read by `bun test`).
3. The mock has each state of the section 21 mockups and the 3-cell switch; `bun run design-check` renders each next to its mockup, dark and light, 0 problems; `bun run timeline-check` still passes.
4. The list is sorted most severe first, and the counts of `Found` equal the list (a test).
5. Item 4: old config with `auto_buffer = false` and nondefault values loads, first write keeps every other value, `auto_buffer` is gone.
6. `cargo fmt`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test -p fn8-ui -p fn8-types -p fn8`. Each command the UI calls is in `generate_handler!` with matching names and arguments (grep in your report).
7. No check opens the real window, the tray, Explorer or a Windows settings page: say so in your report.

## Rules

1. COMMON.md applies. No window, no tray, no sound, no clipboard write. Run each build and test through `scripts/low.cmd`: the owner may play. Never start or stop the owner's fn8. No `gpu_` test.
2. After a fresh checkout run `scripts/dev-setup.ps1` once.
3. The repository is public: mock data is invented (the user `Sam`).
4. Give counts in your report, not time estimates.
