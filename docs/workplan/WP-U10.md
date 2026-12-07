# WP-U10: build the rows `Last F8` and `Logs` (Settings > App) on the engine of WP-LG1

Lane: Opus 5.5, thinking medium (omp). Depends on: WP-D14 (design, `design/v2/spec.md` section 19, approved and merged `a04dec4`, answers `4ec9a7b`), WP-LG1 (engine, merged on master).

## Goal

The owner asked (2026-12-07): "another thing is a log export in case clipping doesn't work despite the buffering being on." The owner also asked "where is the log file location". The engine exists. You build the 2 rows of section 19 in `ui/` and connect them.

## The owner's choices (binding)

1. Design section 19 is approved: the look and the 6 words (`Logs`, `Export` / `Exporting`, `Last F8`, `Buffer off`, `Disk full` / `No access`, `kB`).
2. Answers of section 19.15: keep the row `Last F8`; the snackbar button reads `Folder`.
3. Form of the brief WP-LG1: only Settings > App (no tray item, no button in an error message); the zip goes to Downloads AND the clipboard; the user name and the PC name are replaced in the zip.

## The look (the owner's words, binding)

- "a sleek black and white, modern terminal like vibes (clean sharp edges -> no rounded edges)" and "Make it more minimalist ... explanation can be solved with little symbols or helps symbols".
- Grayscale only, monospace, `border-radius: 0`, labels of 1 to 3 words, no visible non-data text over 6 words, help glyphs with tooltips, each action a button with words.

## The engine API (from the WP-LG1 report; the code is the truth)

- `log_folder() -> PathBuf`: the real folder (`FN8_LOG_DIR` or `%LOCALAPPDATA%\fn8\logs`), real user name.
- `open_log_folder() -> ()`: makes the folder if missing, opens it in Explorer.
- `export_logs() -> LogExport { path, bytes, copied }`, error `LogExportError` with tag `kind`: `disk_full`, `no_access`, `other { message }`.
- `open_folder` (exists) with the zip path for the snackbar button `Folder`.
- `Status.last_press: Option<KeyPress>`, `KeyPress { key, at_ms, buffer_on, result }`, `PressResult` (tag `kind`): `saving`, `saved { path, bytes }`, `buffer_off`, `test`, `save_failed { reason }`, `no_frames`. Already mirrored in `ui/src/lib/types.ts`. `LogExport` and `LogExportError` are not: add them.

Where section 19 and the engine names differ, the engine names are correct: update section 19.

## Your files

- `ui/**` (screens, `types.ts`, the mock, tests, the design check of the UI).
- `crates/fn8-ui/src/**` and `crates/fn8-ui/tests/**` only for a fixture of `LogExport` and its errors (contract pattern of `tests/contract.rs`), and for command registration fixes.
- `design/v2/spec.md` section 19 (engine names), only if needed.

Read-only: everything else.

## Acceptance (each item is a check that fails when the limit is exceeded)

1. `cd ui && bun run check && bun test` pass. A Rust fixture of `LogExport` and of each `LogExportError` kind parses with the TS types in `contract.test.ts` (exact keys).
2. The mock has each state of the section 19 mockups: the 2 rows, `Exporting`, the snackbar `Copied` (and the state with `copied = false`), each info bar (`Disk full`, `No access`, `Export failed`) with `Retry`, each `Last F8` result kind, `None` (no press or an old recorder), the long path. `bun run design-check` renders each next to its mockup, dark and light, 0 problems.
3. A `bun test` maps each `PressResult` kind to the text of section 19, and the time of `at_ms` to local time as the mockups show it.
4. A second click on `Export` while it runs does nothing (the button is disabled during `Exporting`).
5. `cargo clippy -p fn8-ui --all-targets -- -D warnings` and `cargo test -p fn8-ui` pass. Each command the UI calls is in `generate_handler!`, names and arguments match (grep in your report).
6. No check opens the real window, Explorer, or writes the clipboard: say so in your report.

## Rules

1. COMMON.md applies. No window, no sound, no clipboard write in a test. Run each build and test through `scripts/low.cmd`: the owner may play.
2. No `gpu_` test. Never start or stop the owner's fn8.
3. After a fresh checkout run `scripts/dev-setup.ps1` once.
4. The repository is public: mock data uses the user `Sam`.
5. Give counts in your report, not time estimates.
