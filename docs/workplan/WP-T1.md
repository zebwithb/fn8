# WP-T1: owner test kit

Lane: Gemini 4 Hydrogen, thought level high (agy). Wave 1. Depends on: nothing.

## Goal

Give the owner simple, exact steps and one script for the tests that only the owner can do. The most important one measures the FPS cost, because a low FPS cost is the reason fn8 exists.

## Your files

- `scripts/perf-ab.ps1`
- `scripts/perf-fixtures/**` (test CSV files)
- `docs/owner-tests.md`

## Read first

1. `docs/PLAN.md` section 7 (the limits) and section 8.
2. PresentMon command line documentation (GameTechDev/PresentMon on GitHub). Pin one release and its SHA-256.

## Deliver

1. `scripts/perf-ab.ps1`, PowerShell 5.1 compatible:
   - `-Label off|shadowplay|fn8 -Process <game.exe> -Recorder <exe> -Seconds 60 -Runs 3 -Out scratch\perf\<date>`: waits for the game process (the owner starts the game, the script never does), records each run with PresentMon, and samples the CPU and working set of the recorder once per second. `-Recorder` defaults to `fn8.exe`. For the M0 gate it is `spike.exe` (the WP-V1 spike in live mode). It also records whether `fn8-ui.exe` or a `msedgewebview2.exe` child of fn8 runs.
   - `-Compare <folder>`: computes the average FPS and the 1% low for each label, the cost in percent against `off`, and exits 1 if any PLAN section 7 limit is exceeded: fn8 cost more than ShadowPlay cost + 1 point, fn8 cost above 3%, 1% low cost above 5%, recorder CPU above 1% of total, recorder working set above 150 MB, or a UI process during play.
   - `-SelfTest`: runs `-Compare` on the CSV files in `scripts/perf-fixtures/` (one passing set and one set for each failing limit) and exits 1 if a result is wrong.
   - PresentMon downloads on first use into `%LOCALAPPDATA%\fn8-dev\presentmon\` with a SHA-256 check. PresentMon needs admin rights or the "Performance Log Users" group: the script checks this first and prints the exact fix.
2. `docs/owner-tests.md` in Simplified Technical English (numbered steps, one action each, exact commands, what to paste back):
   - Test 1: FPS cost A/B (one GPU-limited game, one esports game).
   - Test 2: Ctrl+V of a saved clip into Discord (desktop app), and drag-out as the fallback.
   - Test 3: F8 in a game that runs as administrator.
   - Test 4: tray icon states and save sound, once the recorder exists.

## Acceptance

1. `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/perf-ab.ps1 -SelfTest` exits 0, and each failing fixture makes the compare step fail for the right reason.
2. Parameter validation without a game: `-Label fn8 -Process notagame.exe -Seconds 1 -Runs 1 -WhatIf` prints the plan and starts nothing.

Do not run PresentMon or start a game. Do not ask for admin rights.
