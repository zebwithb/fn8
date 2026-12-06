# WP-X4: export queue (engine and API)

Lane: Opus 5.5, thinking high (omp). Depends on: the contract commit "Contract: resolution, advanced mode" on master.

## Goal

The owner said (2026-12-06): "First implement 1080p60 option resize option for higher resolution, also higher quality limits -> which should be flagged advanced mode, an export queue, optimize export speeds and add support to amd using the most cost optimized option there is."

You build the export queue behind the screens: the user can export several clips (or one clip several times) and keep working while the exports run one after the other. Today `export_clip` blocks until its export is done, and a second export fails with "an export runs already".

The look of the queue comes later: WP-D10 designs it, the owner approves the screens, then WP-U6 builds them. Until then, the editor and the library use the new API with the progress display of today.

The owner's style for anything visible: "a sleek black and white, modern terminal like vibes (clean sharp edges -> no rounded edges)" and "Make it more minimalist ... it's way too verboses". You add no new screens.

## Decisions of the integrator (binding)

1. **One worker.** One export runs at a time, in the order of the queue. GPU encoder sessions and the FPS cost of a running game stay predictable. The worker is one thread in `fn8-ui`.
2. **Snapshot.** A job keeps the request and the encode settings of the moment it was added (`Config::clip_encode()` and the profile). A later change in Settings does not change a job in the queue.
3. **API** (you choose the names and shapes; each shape is in `crates/fn8-ui/src/types.rs`, `ui/src/lib/types.ts`, the contract test and a fixture):
   - add a job: returns its ID at once;
   - list the jobs: ID, clip, target, state (`queued`, `running` with done and total ms, `done` with the new `ClipMeta`, `failed` with the error text of today, `cancelled`), added time;
   - cancel one job: a queued job leaves the queue, a running job stops within 1 s (the cancel flag of `fn8_export::export`) and the next job starts;
   - remove the finished jobs;
   - one UI event with the full list on each change and on progress (at most one event for each 1% of a job).
4. **Cutover.** The commands `export_clip` and `cancel_export` and the event `export_progress` go away. The editor (`Editor.svelte`) and the library (`Library.svelte`, `Fit 20 MB`) add a job and follow it through the event. They show progress and the result as today. No second way to export stays.
5. **Memory only.** The queue lives while `fn8-ui.exe` runs. Closing the window does not stop the jobs while the process runs (the app keeps running in the tray today: check this and say what you found). Exiting the app cancels the running job and deletes its `.part` file, as cancel does.
6. **Copy to clipboard** happens when the job is done, as today, only if the request asks for it.
7. **Mock.** `ui/src/lib/mock.ts` has the same queue behavior (timers instead of encodes), so the browser checks and later WP-U6 test real logic.

## Your files

- `crates/fn8-ui/**`, except `src/window_icon.rs`, `tests/window_icon.rs` and `icons/**` (WP-U5 and WP-D9, at the same time). WP-X3 changes the lines that build an `ExportJob` in `real.rs` and `types.rs` at the same time: keep your edits of the job literal small; the integrator joins the two.
- `ui/src/lib/**` except `ui/src/lib/screens/Settings.svelte`
- `ui/src/lib/screens/Editor.svelte` and `Library.svelte`: only the export flow
- `Cargo.lock`

Read-only: everything else, also `crates/fn8-types`, `crates/fn8-export`, `design/`.

## Read first

1. `crates/fn8-ui/src/lib.rs`, `real.rs` (`export_clip`, `cancel_export`, `ExportSlot`), `backend.rs` (the trait and the mock backend), `commands.rs`, `types.rs`, `tests/contract.rs`.
2. `ui/src/lib/backend.ts`, `mock.ts`, `types.ts`, `contract.test.ts`, `app.svelte.ts`.
3. `ui/src/lib/screens/Editor.svelte` (the export phase) and `Library.svelte` (`fitRunning`).
4. `ui/scripts/design-check.ts`, `ui/scripts/timeline-check.ts`.

## Acceptance (each check fails when its limit is exceeded)

1. Rust tests of the queue with a fake export function: 3 jobs run in order; cancel of a queued job runs nothing; cancel of the running job ends it within 1 s and the next starts; a failed job does not stop the queue; the snapshot rule (a config change after the add does not reach the job); at most 101 progress events for one job; remove of finished jobs keeps the running and queued ones.
2. A real export through the queue (`gpu_`, ignored, synthetic clip): 2 jobs on one clip give 2 files and 2 library rows.
3. TypeScript tests of the mock queue with the same cases as line 1.
4. Contract: the new shapes in fixtures written by Rust and checked in `contract.test.ts`.
5. The editor and the library still export and show progress: `bun run design-check` and `bun run timeline-check` pass, and a headless check adds 2 jobs from the library and sees both finish.
6. Through `scripts/low.cmd`: `cargo fmt --all --check`; `cargo clippy -p fn8-ui --all-targets -- -D warnings`; `cargo test -p fn8-ui`; in `ui/`: `bun run check`, `bun test`, `bun run design-check`, `bun run timeline-check`.

## Rules

1. COMMON.md applies. Note section 2 (desktop rules), 2.9 (`scripts/low.cmd`) and 3.7 (the repository is public).
2. The owner uses fn8 while you work. Never start, stop or change the installed `fn8.exe` or `fn8-ui.exe`. Open no window: browsers run headless. Run `gpu_` tests only when no game runs (read the last lines of `%LOCALAPPDATA%\fn8\logs\fn8.log` first; a `Buffer on` or `| ring` line from the last 60 s means a game records).
3. Synthetic data only in fixtures and the mock (the user `Sam`, invented clips).
4. Give counts in your report, not time estimates.

## Not in this package

The look of the queue (WP-D10, WP-U6), reordering of jobs, a queue that survives an exit, parallel exports.
