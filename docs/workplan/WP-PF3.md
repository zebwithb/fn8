# WP-PF3: the app costs less beside a game

Lane: Gemini 4 Neon, thought level high (agy). Depends on: `master` with the 3 audit reports and the new default of `Wait for game`. Runs at the same time as WP-PF1 (recorder crates) and WP-PF2 (`crates/fn8`).

## Goal

The owner said (2026-12-09): "wondering if we can get neon to improve our app, optimize it for speed, latency and have a low impact on running processes".

The FPS cost of a game is the main goal of fn8 (COMMON.md section 1). The app window often stays open beside a game. Your audit report is `docs/research/perf-audit-ui.md`. Read it first. Also read finding 9 of `docs/research/perf-audit-latency.md` (the same update check). This package builds the safe fixes. The look of the app does not change: no new text, no new setting, no new look.

The owner chose on 2026-12-09: `Wait for game` is on by default (already on `master`, `UiConfig::default`). A stored `false` stays.

## Your files

- `crates/fn8-ui/` (not `src/thumbs.rs`)
- `crates/fn8-export/`
- `ui/` (not `src/lib/components/Thumb.svelte`, `src/lib/thumbs.ts`, `src/lib/screens/Library.svelte`, `scripts/thumbs-check.ts`: another package changes the thumbnails now)

All other paths are read-only.

## Decisions of the integrator

They are fixed. If one cannot hold, stop and write why.

1. Finding 1: the export worker and its helper threads (`fn8-export-queue`, `fn8-export-decode`, `fn8-export-audio`) run below normal priority. The waiting worker reads `config.toml` and the status only on a wake, not each second (keep a slow fallback only while the recorder pipe is not connected). Do not change the default of `Wait for game` again.
2. Finding 2 (WebView2 flags, `TrySuspend`, memory target) is NOT in this package. It changes the real window, and only a visible test can prove it. The integrator asks the owner first.
3. Finding 3:
   1. `check_update` starts no `fn8-update.exe` when it is automatic and a game runs.
   2. The PC check thread runs below normal priority.
   3. Skip the `Library.svelte` part (another package owns the file now).
4. Finding 4: the clip folder for the asset scope comes without a scan. The first scan runs after the window opens, on a background thread, and the library refreshes only when the scan added or removed clips. `storage_usage` counts with 1 query. Remove the extra `readClipNames` at start. Skip the `Library.svelte` part.
5. Finding 5: `get_clip` for the editor, `parseTrackAudio` with a `Float32Array` view (keep a fallback for big-endian), the track decode after the first video frame, the filmstrip seeks on whole seconds. The waveform of an old clip without tracks file: a Rust `mix_levels` command instead of `fetch` of the whole file, if it stays small; else skip it and write why.
6. Finding 6: the player pauses when the page is hidden. `VideoSubs` computes the placed lines only when the edits change. The playhead moves with `transform`. The clock and timeline update at most at the video frame rate. `ui/scripts/timeline-check.ts`, `player-check.ts` and the subtitle tests stay green, and the pictures of the subtitles stay the same.
7. Finding 7: debounce the size prediction while a drag runs (about 50 ms), and cache the parsed config in `RealBackend` (check the file time and size, and update the cache in `write_config`). A hand edit of `config.toml` must still show at once.
8. Finding 8: release the subtitle model before the worker waits for a game.
9. Finding 9: `content-visibility: auto` on the clip cards. `design/v2/check.py` and `ui/scripts/design-check.ts` stay green. An open card menu and a focus ring are never cut.

## Rules

- COMMON.md applies. Note section 2 (desktop rules: no window, no sound, headless browsers only, no clipboard write) and section 3.7 (public repo: no user name, home path, email, host name, and no list of programs or games of this PC; fixtures use invented data).
- A game may run on this PC. Start each build and test with `scripts/low.cmd`.
- No GPU export runs on the D3D11 path (COMMON.md 2.10).

## Checks

1. `cargo fmt`, `cargo clippy --all-targets -- -D warnings` and `cargo test` for `fn8-ui` and `fn8-export`.
2. In `ui/`: `bun run check`, `bun test`, and the check scripts `design-check`, `timeline-check`, `player-check`, `queue-check`, `settings-check`.
3. Tests for: no `fn8-update.exe` during a game, the thread priorities, the count of `list_clips` calls at start (1, not 3), the count of predictions during a drag, `parseTrackAudio` time on 30 s of stereo before and after, the release of the subtitle model.

Final message: COMMON.md section 5. Last line `WP-PF3 DONE branch=<branch> head=<short sha>`.
