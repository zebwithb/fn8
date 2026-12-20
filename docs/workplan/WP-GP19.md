# WP-GP19: the second round of Settings

Lane: Opus 5.5, thinking high (omp). Depends on: master with WP-GP17 and WP-GP18 merged.

## Goal

The 10 screen packages, the kit round (WP-GP17) and the base round (WP-GP18) are on master. A second reviewer (Opus 5.5) then read each area of the new window on master, from the first line to the last, and found faults that the first reviews missed. This round does 3 things in your area, in this order: (1) it fixes the findings of the second review, (2) it replaces each local solution (`// CCR <n>:`) by the kit call or the base call that now exists, (3) it closes the open points that the integrator kept from the first reviews. The rule of the move holds: port, do not design again. The Svelte screen is the truth for the behavior and for each text; design/v2 is the truth for the look.

## Your files

`crates/fn8-app/src/screens/settings/` (all 11 files, also the frame `mod.rs`) and the 3 test files `crates/fn8-app/tests/screens/settings_clip_audio_save.rs`, `settings_storage_games_highlights.rs`, `settings_subtitles_pc_check_app.rs`. For item 6 only: `crates/fn8-view/src/format.rs` (the key roles and the clash rule). No other file.

## What to read first

All texts are in the folder that your task names (`reviews/`):

1. `AREA-settings-opus.md`: the second review of your area. Its findings are numbered; this brief names them `O1`, `O2` and so on. Each has its lines, a sequence that shows it, and a fix. Read it whole.
2. `WP-GP17-report.md`, `WP-GP17-fable.md` (section G) and `WP-GP17-opus.md` (section G): the kit round. For each `// CCR` place they give the kit call that replaces the local solution, and the trap for the author (a wrapper to remove, a changed ID in a test, a changed width).
3. `WP-GP18-report.md`: the base round. For each `// CCR` place that needs a base call, it gives the call.
4. `OPEN-settings.md`: the open points of the integrator for your area.
5. On master: `docs/workplan/GPUI-KIT.md` section 2 (the calls of the kit and the model, also the new ones).

## The items

1. The second review: O1 (the status bar of Settings shows `fn8 0.1.0`: read the version from `app_info()`), O3 (Games, Highlights and App draw for each status change: notify only for the values that they show, as Clip, Save and Audio do), O4 (`folder_picked` moves the focus while Games does not show), and the late reply of `read_voices` that it names in A2 (an old list puts a removed voice back). O2 (`watch_mic`) is fixed in the base: check that Audio uses it. The key `?` of the Keys list is fixed on master (Windows gives Shift+/ as the key `?` with no Shift): change the `shift-/` strings of your 3 test files to `?`.
2. The switch to the kit: `Button::busy` and `min_width` (`app.rs:294`, `pc_check.rs:231`), the mark of a level with no finding and `kit::findings::mark_kind` (`pc_check.rs:144`, `:56`), `Select::with_focus` (`games.rs:1342`), the menu of `Add game` as a word opener with a handle (`games.rs:256`: the ID `add-game`, `.end()`, keep the guards `menu_loading`, `menu_reads` and `shown`), the `...` of a row of the index with `.quiet()` and `.title("More (Shift+F10)")` and 1 handle for each row (close the other menu before an open), `RowHelp::Focus` (`highlights.rs:364`).
3. The switch to the base: `Section::left` in each section that needs it (`save.rs:284`), the shared key rows (`save.rs:304`, `:313`), `update_config_task` in place of `after_write` (`games.rs:677`), `scan_games` (`games.rs:620`), the shared lengths and profiles (`games.rs:90`), the state symbol (`games.rs:147`), the path rule (`games.rs:162`), the shared test helper and the `pub use` of the section types (`games.rs:2223`, `clip.rs:210`, `save.rs:465`: the tests move from the `#[cfg(test)]` modules into the 3 test files), `spaced_bar` from the frame, the sample setters (`set_sample_pc`, `set_sample_update`, `set_sample_running_programs`, `set_sample_pick`) for the pictures and tests that the first rounds could not make: the PC check with an older result and `Running`, the 2 update states, `Browse…` and `Add folder`.
4. The bar `PC check failed` and `PcState::error` go: `pc_check` gives no error, so the bar cannot show (the Svelte app never shows it either). Remove the bar, its text and its test.
5. Each point of `OPEN-settings.md`. 2 of them are decisions of the integrator: (a) the snackbar `Removed` shows also when the user left Games before the write reply (the Svelte app shows it: remove the `shown` test of the 2 undo paths); (b) a click on the cross of a voice and then Del removes the next voice (keep it).
6. The Mark key. The public app got 1 feature after the start of the move (version 0.1.536, package WP-MD6), and its backend is on master: a fourth key of fn8. Port its Settings side: the row `Mark key` in Settings > Save (off at first: the keycap says `Off`, as in the row `Long key`; `Test`, `Off`, the notices and `Retry mark key`), the fourth key role `bookmark` in `fn8_view::format` (the roles in the order save, long, talk, bookmark; the config fields `hotkey.bookmark_vk` and `hotkey.bookmark_mods`; the test key of the backend for it), and the rule `Same key` for the 4 keys: the save key, the long key and the mark key clash on the same chord; the push-to-talk key clashes on the same main key, whatever the modifiers. The truth is the Svelte code: `git diff 6ed608b origin/main -- ui/src/lib/screens/Settings.svelte ui/src/lib/format.ts ui/src/lib/format.test.ts`, and `design/v2/spec.md` section 26.1. Tests: the row sets and clears the key; each of the 4 rows refuses a key of another row with `Same key`; 1 picture of the row.

## Rules for each change

1. Each fix of the behavior has 1 test that fails without it. A look has a picture and a measured number.
2. The shell KEEPS each screen view after the user leaves the screen. An observer, a timer or a task acts only while its screen shows, and a reply that comes late, or for another clip or item, changes nothing. Compare the open (`EditorState::opens()`), not the path, in a reply of the editor.
3. Each backend call goes through `AppModel::call`, `model_action` or the calls of `GPUI-KIT.md` section 2. A quiet model reaches no real recorder, microphone, picker or disk of the owner.
4. A switch to a kit call or a base call shows no difference in look and behavior, except a fix that a review names. Delete the local solution and its `// CCR` mark. Where a test uses an element ID that the kit names in another way, change the test.
5. A test window sends no focus events until the test calls `window.activate_window()`. A kit menu opens with a shutter motion: a test advances the clock before it clicks an item. A tree read draws the window again, so a test of a redraw uses a draw counter in a cached view.
6. A part draws again only for a value that it shows: not for each status event, each percent step of a job of another clip, each picture of the player or each pointer move. Where a finding asks for it, add a draw counter and a test.

## Not in this round

The keys of other keyboard layouts in the key recorder (numpad, layouts that are not US): a package of its own. The model, the kit and the shell: a need there is a contract change request with a local solution marked `// CCR <n>:`.

## Acceptance

1. Each item is done, or your report says with the line why the claim is wrong.
2. No `// CCR` mark is left in your files, except a mark that this brief names as not in this round.
3. `cargo fmt`, `cargo clippy -p fn8-app --all-targets -- -D warnings` and `cargo test -p fn8-app` pass. The hidden GPU pictures of your area pass with 0 driver events, and your report shows 1 picture of each changed look.
4. An idle screen of your area draws 0 frames in 10 s.
