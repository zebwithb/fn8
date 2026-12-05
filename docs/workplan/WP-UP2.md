# WP-UP2: Check for updates by click

Lane: Opus 5.5, thinking low (omp). Wave 3. Depends on: WP-UP1 (merged).

## Goal

The owner installed fn8 and updated once through the app. Then the owner looked at Settings > App (screenshot not in the repository) and said (2026-12-05): "need to add auto check or click to check", then "automatic check doesn't have to be so often".

Today the app checks the local update folder only at start and every 10 minutes (`UPDATE_CHECK_MS` in `ui/src/lib/app.svelte.ts`), and Settings > App has no way to check now.

The look is design v2, approved by the owner: black and white, square corners, few words (labels of 1 to 3 words, explanations in a `?` tooltip), symbols for states. See `design/v2/spec.md`.

## Your files

- `ui/src/**`, `ui/scripts/**`
- `design/v2/spec.md` (only the App rows in sections 7.2 and 10.6, and the `Update ready` info bar row in 10.5)

Read-only: everything else. The backend command `check_update` already exists (`crates/fn8-ui/src/system.rs`, it runs `fn8-update.exe --check`, reads files only, no network). It returns `None` for a development build and when no newer package exists.

## Deliver

1. Settings > App, row `Version`: the version as data, then a `Check` button.
   - Click: the button reads `Checking` and is disabled while the check runs.
   - A newer package: the `Update ready` info bar with `Install` shows (the same one as in the Library and at the top of Settings > App).
   - No newer package: a check mark and `Up to date` next to the version, until the next check.
   - Error: a warning mark and `Check failed`, with the error in the tooltip.
   - A development build (no installed version): `Check` is disabled, and its tooltip says `Only the installed fn8 updates.`
2. Automatic check: at the start of the app and then once an hour (`UPDATE_CHECK_MS = 3_600_000`). A click resets that timer.
3. The mock backend (`bun run dev:mock`) can show each state (for example with `?mock=update-none`, `?mock=update-ready`, `?mock=update-error`), and a short delay so `Checking` is visible.
4. Spec rows for the new texts and tooltips (1 sentence each).

## Rules

COMMON.md applies. Do not start the Tauri window. Check in `bun run dev:mock` with a headless browser.

## Acceptance (fail when a limit is exceeded)

1. `bun test`: the check states (checking, up to date, update ready, failed, development build), and the click resets the hourly timer.
2. `bun run design-check` covers the new states (dark and light) with 0 problems; `bun run check` has 0 errors; `bun run build` passes.
3. In the final report, show 2 headless screenshots of Settings > App: `Up to date`, and `Update ready` after a click (Markdown images, absolute paths).
