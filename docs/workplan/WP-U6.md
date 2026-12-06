# WP-U6: build Resolution, Advanced mode, the GPU list and the export queue screens

Lane: Opus 5.5, thinking high (omp). Depends on: WP-D10 (design, merged with the owner's yes), WP-H1 (recorder), WP-X3 (export), WP-X4 (queue engine), all on master.

## Goal

The owner said (2026-12-06): "First implement 1080p60 option resize option for higher resolution, also higher quality limits -> which should be flagged advanced mode, an export queue, optimize export speeds and add support to amd using the most cost optimized option there is."

The engines are built and merged: the recorder (WP-H1), the export (WP-X3) and the export queue (WP-X4). WP-D10 designed the screens. The owner saw them and answered `yes, b, wait yes format no, 1`. You build the screens, so the owner can use every new feature in the app.

The look (the owner's words, binding): "a sleek black and white, modern terminal like vibes (clean sharp edges -> no rounded edges)" and "Make it more minimalist ... explanation can be solved with little symbols or helps symbols". A label has 1 to 3 words, an explanation is the tooltip of a help glyph, no hue, no radius. Each add or start action is a button with words.

## The spec (binding)

`design/v2/spec.md` section 15 and the mockups `design/v2/screens/settings-advanced*.html`, `settings-resolution-*.html`, `editor-export-*.html`, `export-queue*.html` with their screenshots. Build what section 15 says. If the spec and this brief differ, this brief wins: say so in your report.

## The owner's answers (2026-12-06, binding)

1. `yes`: the look and the 16 rows of new words of section 15.1.
2. `b`: the values of `Speed` are `Fast`, `Balanced`, `Slow`. `Quality` means only the size mode. The contract already says so: `EncoderSpeed::Slow`, wire name `"slow"` (master). Update section 15 (word table, rows, tooltips) and the mockups that show `Speed`, and rerun `python design/v2/check.py`.
3. `wait yes`: build the proposal `Wait for game` (section 15.14 row 2, mockup `export-queue-waiting.html`). Contract on master: `ui.wait_for_game` (bool, default false). While it is on and the recorder records a game (`Status.state` is buffering and `Status.game` is set), the queue starts no new job; a running job finishes. `Run now` starts the waiting jobs once, also while the game records. Move the proposal into the design part of section 15.
4. `format no`: do not build `Format`. Delete `editor-export-format.html`, its 2 screenshots and the proposal row, and remove its words.
5. `1` (closing the window while exports run or wait): the window hides, the queue finishes, then the app exits. No question to the user. A second start of `fn8-ui.exe` while it is hidden shows the window again (check how the app handles a second start today, and say what you found). With an empty queue, close exits at once, as today. Exit from the tray or the system still cancels the jobs and deletes the `.part` file (WP-X4).
6. AMD export test: `a` = never on this PC. COMMON.md section 2.10 applies.

## Decisions of the integrator (binding)

Section 15.13 lists what the screens need from the engines. Do each one:

1. **GPU list:** `fn8_capture::adapters()` (WP-H1) gives name, vendor, LUID and memory. Add `fn8-capture` to `fn8-ui` (`workspace = true` or path dependency, as the other `fn8-*` crates are added). The encoders of each adapter: derive them from the vendor with the facts of `docs/PLAN.md` section 5.4 and `docs/workplan/WP-H1.md` ("Facts"), plus the AV1 report of the recorder for the adapter that records (`Status.encoder` with `(no AV1)`). Do not open an encoder for the list: no new GPU work.
2. **Retry:** the job list carries what `Retry` needs (the request), or a command `retry_export_job(id)`; you choose.
3. **Copy rule (section 15.7):** at the end of a job, copy to the clipboard only if no later job with a copy runs or waits.
4. **Clip with no limit:** a clip recorded in the `Bitrate` or `Quality` mode has `limit_bytes: None` in the library, and the badge shows the no-limit mark. Check what the recorder writes today (`crates/fn8/src/save.rs`, `recorder.rs`). If it writes a number, change that one place.
5. **Predicted size of a `Quality` target:** `fn8_export::plan_source` already estimates it (WP-X3, `quality_bitrate`). Show it.
6. **Export targets:** the UI `ExportTarget` gets `Bitrate` and `Quality` (map them to the targets of `fn8_export`; WP-X3 named `ExportTarget::from(SizeRule)`). With `Advanced` off, the custom limit is 1 to 50 MB in Settings and in the `Custom` target.
7. **`Status.limit_bytes` 0** means no size limit (doc on master): show `No limit`, never "0 MB".
8. **TS port:** `ui/src/lib/budget.ts` repeats `pick_output` and `plan_source`. Port the resolution rule, the quality floor override and the bits-per-pixel cap. Extend the Rust contract test so `predictions.json` also has cases with a fixed resolution and with Advanced settings (`ExportSettings::from(&config.clip_encode())`), and the TS test checks them.
9. **Styles:** move the rules of `design/v2/screens/components-advanced.css` to the end of `design/v2/components.css` (the D10 request), and use them in `ui/`.
10. **Settings rows of sections 7.2 and 10.6:** change `Max FPS` (Capture) and `Bitrate` (Audio) as section 15.4 says, and update those sections so the spec has one answer.

## Your files

- `ui/**`
- `crates/fn8-ui/**`
- `design/v2/**` (section 15 and the Clip, Capture and Audio rows of sections 7 and 10, the mockups and screenshots of section 15, `components.css`, `build.py`, `check.py`)
- `crates/fn8/src/save.rs` and `crates/fn8/src/recorder.rs`: only for decision 4, if needed
- `Cargo.lock`

Read-only: everything else, also `crates/fn8-types`. Write a contract change request when you need a change there.

## Read first

1. `design/v2/spec.md` section 15, then the mockups of section 15.2.
2. `crates/fn8-types/src/config.rs` (`AdvancedConfig`, `ClipEncode`, `UiConfig.wait_for_game`) and `budget.rs`.
3. `crates/fn8-ui/src/export_queue.rs`, `real.rs`, `types.rs`, `lib.rs` (window events, `RunEvent::Exit`), `ui/src/lib/exports.ts`.
4. `ui/src/lib/screens/Settings.svelte`, `Editor.svelte`, `Library.svelte`, `ui/src/lib/budget.ts`, `mock.ts`.
5. `ui/scripts/design-check.ts`, `timeline-check.ts`, `queue-check.ts`.

## Acceptance (each check fails when its limit is exceeded)

1. The mock has each state of the section 15 mockups. `bun run design-check` renders each state next to its mockup, dark and light, with the rules of section 15.12, and 0 problems.
2. `bun run queue-check` covers: add 3 jobs, cancel one, `Retry` a failed one, `Clear`; `Wait for game` on with a game in the mock status keeps a job queued, `Run now` starts it, the end of the game starts the rest; the copy rule (2 jobs with a copy: only the last copies).
3. A new headless check of Settings: `Advanced` off shows only `Resolution` and the switch; on shows the 7 rows; off again gives the old behavior; the custom limit refuses 51 MB with `Advanced` off; `Speed` shows `Fast Balanced Slow`.
4. Rust tests: the close rule (a window close with jobs hides and the app exits after the last job; with no jobs it exits at once), `Wait for game` in the queue worker with a fake status, retry, the copy rule.
5. Old settings survive: a `config.toml` of fn8 0.1.172 with nondefault values in each section and comments: one write from the new Settings keeps each other value and each comment, and adds only the new keys.
6. The TS port test passes on the extended `predictions.json`.
7. Through `scripts/low.cmd`: `cargo fmt --all --check`; `cargo clippy -p fn8-ui -p fn8 --all-targets -- -D warnings`; `cargo test -p fn8-ui -p fn8`; in `ui/`: `bun run check`, `bun test`, `bun run design-check`, `bun run timeline-check`, `bun run queue-check`, `bun run games-check`; `python design/v2/check.py`.
8. In your report: 4 pictures of the BUILT screens from the design check as Markdown images with absolute paths (Settings with Advanced on, the export panel with Advanced on, the queue with running + queued + done, the queue while it waits for a game). List what only the owner can test in the real window.

## Rules

1. COMMON.md applies. Note sections 2.9 (`scripts/low.cmd`), 2.10 (no D3D11 GPU runs on this PC) and 3.7 (the repository is public).
2. Synthetic data only in fixtures, the mock and pictures (the user `Sam`, invented clips, games that everybody knows, GPU names such as `AMD Radeon RX 7800 XT`).
3. The owner uses fn8 while you work. Never start, stop or change the installed `fn8.exe` or `fn8-ui.exe`. Open no window: browsers run headless. Run `gpu_` tests only when no game runs (read the last lines of `%LOCALAPPDATA%\fn8\logs\fn8.log`).
4. Give counts in your report, not time estimates.

## Not in this package

`Format`, Intel QSV, a test on an AMD card, a release. The integrator merges, builds the package and gives it to the owner.
