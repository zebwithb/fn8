# WP-GP11: Settings in GPUI: the sections Subtitles, PC check and App

Lane: Opus 5.5, thinking medium (omp). Depends on: the base of the GPUI app (merged). Beside you: WP-GP9 and WP-GP10 build the other sections of Settings, each in its own files.

## Goal

`docs/workplan/GPUI-SCREENS.md` has the rules of each screen package. You build 3 sections of Settings.

- Subtitles: the speech model and the voice model of the subtitles, which run on this PC only (the owner: "asr speech transcription locally hosted"). The model comes with a download on first use, with its size shown; `Auto subtitles` is off by default; the voices that fn8 remembers.
- PC check: the owner asked that fn8 "make sure that it is running ... checks ... validation ... logging". One list of findings, the worst first; the level `Blocks` shows what stops fn8.
- App: the update (`Check`, `Install`, the automatic check with the opt-out `Online check`), the rows `Last F8` and `Logs` (the owner: "a log export in case clipping doesn't work despite the buffering being on", and "where is the log file location": the folder shows, with `Open`), the theme, the motion, the version.

## Sources

- `ui/src/lib/screens/Settings.svelte` (1,310 lines: read all of it; your parts are the sections Subtitles, PC check and App with their script logic), `ui/src/lib/screens/VoicesSection.svelte` (183 lines), `ui/src/lib/components/PcFindings.svelte`, `UpdateBar.svelte`.
- `design/v2/spec.md`: sections 18 (the model rows and `Auto subtitles`), 22 (the voices), 21 (the PC check: read all of it), 19 (the log export: read all of it), 7 (Settings), 23 (motion), and the parts about the update.
- Mockups: `design/v2/screens/settings-*.html` of your sections.
- Logic: `fn8_view::{subtitles, pc_check, logs, update_check, format, motion}`, the parts of the model for the update, the 2 models and the PC check (`GPUI-KIT.md` section 2).
- The rules of the web checks: `ui/scripts/settings-check.ts`.
- The pattern: `screens/settings/capture.rs`.

## Your files

`crates/fn8-app/src/screens/settings/subtitles.rs`, `pc_check.rs`, `app.rs`, `crates/fn8-app/tests/screens/settings_subtitles_pc_check_app.rs`.

## What to build

1. Subtitles: the row of each model in each of its states (none with its sizes, a download with its progress and `Cancel`, failed with its reason and `Retry`, ready with `Remove` and its undo of 8 s, also by Ctrl+Z through `Section::key`), `Auto subtitles` (off with the model; back with the undo), the voices (`VoicesSection.svelte`: the list, rename, remove, the switch). After a backend call that changes the config (`Remove` turns `Auto subtitles` off), read the config again through the model.
2. PC check: `Run`, the time of the last run, the count for each level, the list (`kit::findings`) with the fix button of each finding (a Windows settings page opens through the model: gated), the states with no finding and while a check runs.
3. App: the update row and the update bar (`kit::update_bar`, the state of the model: the found update, `installing`, the download; `Check`, `Install`, `Cancel`); `Online check`; `Last F8` with its texts (`fn8_view::logs`); `Logs` with the folder, `Open` and `Export` (the snackbar with `Folder`, the error texts for a full disk and no access); the theme (`Dark`, `Light`, `System`), `Motion` with its `Preview`; the version and the commit; `Updated` after an update (the route of the updater).
4. Each real call (the updater, the folder window, the Windows settings, the log export) goes through the gate: in the demo it shows `Not in demo`.

## Acceptance (beside `GPUI-SCREENS.md` section 5)

1. Each state of a model row from mock states; `Remove`, then Ctrl+Z inside 8 s gives the model and `Auto subtitles` back; after 8 s it does not.
2. After `Remove`, the next change of another setting does not turn `Auto subtitles` on again in the stored config.
3. An install: `Install` is off from the click to the end, a cancel shows no failure, a failure shows `Update failed` and `Install` is on again.
4. The findings: the order, the level words and the texts are those of `fn8_view::pc_check`.
5. `Last F8` and the log export: each text of `fn8_view::logs` for each result of the mock.
6. Pictures: Subtitles with a model in each state and with voices; PC check with findings of 3 levels, with none, and while it runs; App with an update ready, with a download, and with the log rows.

## Not your work

The sections of WP-GP9 and WP-GP10, the section list of Settings, the subtitles of the editor (WP-GP8), the updater itself.
