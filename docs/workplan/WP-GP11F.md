# WP-GP11F: fix round of Settings > Subtitles, PC check and App

Lane: Opus 5.5, thinking medium (omp). Depends on: the package WP-GP11 on its branch (not merged), and the base changes on master that this brief names.

## Goal

WP-GP11 ported the 3 sections. Both reviewers found no crash and no real call that a test or the demo can reach. They found faults that the owner would meet in the test of the app. You fix the ones below. The numbers are those of the 2 review texts: `F` is the review of Claude Fable 5.2 (`WP-GP11-fable.md`), `N` is the review of Gemini 4 Neon (`WP-GP11-neon.md`).

## Your files

`crates/fn8-app/src/screens/settings/subtitles.rs`, `pc_check.rs`, `app.rs` and `crates/fn8-app/tests/screens/settings_subtitles_pc_check_app.rs`. No other file.

## What the base has now (use it; do not copy it)

1. `AppModel::model_action(ModelKind, cx, job)` (`GPUI-KIT.md` section 2): a call of the speech or the voice model that gives the state back. The model takes the reply only when no backend event of that model came while the call ran.
2. `model::local_now()` and `model::local_offset_min()`: the local time.
3. The gate passes `m.log_folder(cx)` and the 3 other reads of the model.
4. `IconButton::tab_stop(false)` and `Button::tab_stop(false)`.
5. `AppModel::run_pc_check` does nothing while a run runs.
6. The demo (`common::app(.., true)` in a test, `--demo` for the owner) has a sample PC check with findings. A quiet model that is no demo still has none.
7. `AppModel::config_flush()`: `let flush = model.config_flush();` then `flush.flush(app)` inside the job writes the newest config before a backend call that reads or writes the config file.

## The fixes

1. F1, N1 (Neon: blocks the merge). The reply of a model call can replace a newer state: a fast failure sends `Failed`, and the older reply `Downloading` then shows a download with no end. Use `model_action` for `Download`, `Retry`, `Cancel`, `Remove` and `Undo` of both models. Remove `set_state` and the event that the section gave to the model (`// CCR 1`). The test: an event of the model arrives while the call runs, and the row shows the state of the event.
2. F2, N2. The list `Voices` is 1 Tab stop (spec 22.10 rule 6, `VoicesSection.svelte` line 175). The cross of a row takes no Tab stop. `active` follows the row that contains the focus, also in the key handler. After Del on the last row, the new last row has the focus. Correct the test `the_list_is_1_tab_stop_with_up_down_and_del`: it presses Tab and checks where the focus goes, and it checks which voice Del removes when a cross has the focus after a click on it.
3. N3 part 1, F6. `Remove` and `Undo` of the speech model write the config file in the backend. Write the newest config of the model first (item 7 above), so a write in flight cannot put `auto = true` back. Part 2 of N3 (a change in the few ms before the config is read again) stays for the base.
4. F3, N5. The times of `Last F8`, `Last run` and the voices are local: use `model::local_now()` in the 3 files and remove the local function (`// CCR 3`). A test that reads a time builds its expected text with the same offset.
5. F4, N4. With the sample PC check of the demo, the section shows `Last run`, the findings and `Run`, and a click on `Run` shows `Not in demo`. Test it with a demo app. The test at line 432 that pins the state with no result keeps a quiet model that is no demo.
6. N7. Each info bar and the update bar of the 3 sections has 8 px above and below (`components.css` line 2863). Give 1 picture and the measured gap.
7. N8, F9. `Retry` of `PC check failed` goes through the same path as `Run`. F9 says the bar cannot show, because the model never sets `pc.error`: check it. If it is true, write it as a contract change request and add no test for the bar.
8. N9. `m.log_folder(cx)` in place of the tuple with `RealCall::LogFolder` (`// CCR 8`).
9. F7, N10. After the 8 s of `Undo`, clear `removed_at`: Ctrl+Z is then free again.
10. F8, N12. A failed log export that ends while another section shows leaves no bar at the return (`Settings.svelte` lines 183 to 186, spec 19.6 rule 3).
11. F10 (the small look points that need no kit change): the 2 literal sizes at `app.rs` lines 346 and 355 become `size::SPACE_1` and `size::SPACE_2`. After Del on the last row the focus stays in the list (item 2).
12. The weak tests that both reviews name: make each one able to fail, or remove it. `last_f8_shows_each_text_of_fn8_view` asserts the time, the mark and the data. `the_findings_show_the_worst_first` asserts the count of each level and 1 text. The 2 tests in `app.rs` run with motion on (rule 5.6 of `GPUI-SCREENS.md`).
13. The pictures: `subtitles-download` shows the voice model with its own size (36.6 MB, not 487.9 MB). Add the state of the mockup `settings-pc-check-running` (an older result and `Running`).
14. Write the inventory table that `GPUI-SCREENS.md` section 7.1 asks for and that the report of WP-GP11 does not have: 1 row for each control, text, state and backend call of the 3 Svelte sections, with its test.

## Not in this round

These need a change of the kit or of the base, and the integrator does them in 1 round for all packages: the centered word and the busy look of `Run` and `Export` (CCR 2), the mark of a level with count 0 and a mark with no name for a screen reader (CCR 6), `mark_kind` (CCR 7), a way to set the update state in a test (CCR 4, so acceptance 3 and the 2 update pictures stay open), sample voices in the demo (CCR 5), the 24 px cross.

## Acceptance

1. Each item above is done, or your report says with the line why the claim is wrong.
2. Each fix of the behavior has a test that fails without it.
3. `cargo fmt`, `cargo clippy -D warnings` and `cargo test -p fn8-app` pass, and the hidden GPU pictures of the 3 sections pass with 0 driver events.
4. No frame in 10 s of idle in each of the 3 sections, with motion on (the test of the package still passes).
