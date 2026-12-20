# WP-GP9F: fix round of Settings > Clip, Audio and Save, the key recorder and the mic level

Lane: Opus 5.5, thinking medium (omp). Depends on: the package WP-GP9 on its branch (not merged), and the base changes on master that this brief names.

## Goal

WP-GP9 ported the 3 sections and 2 kit controls. Both reviewers found no blocker: each real call passes the gate, and no test or demo opens a microphone. They found faults that the owner would meet in the test of the app. You fix the ones below. The numbers are those of the 2 review texts: `F` is the review of Claude Fable 5.2 (`WP-GP9-fable.md`), `N` is the review of Gemini 4 Neon (`WP-GP9-neon.md`).

## Your files

`crates/fn8-app/src/screens/settings/clip.rs`, `audio.rs`, `save.rs`, `crates/fn8-app/src/kit/key_recorder.rs`, `crates/fn8-app/src/kit/level.rs` and `crates/fn8-app/tests/screens/settings_clip_audio_save.rs`. No other file.

## What the base has now (use it; do not copy it)

1. The gate passes `m.running_programs(cx)` and the 3 other reads of the model (`GPUI-KIT.md` section 2).
2. `AppModel::is_quiet()`.
3. `AppModel::config_flush()`: `let flush = model.config_flush();` then `flush.flush(app)` inside the job writes the newest config before a backend call that reads the config file.

## The fixes

1. F1. `F8 clash` reads the running programs of the PC on each config change and each status change, also with the window hidden during a game (each press of push to talk is a status change). The Svelte app reads once for each open of Save and once for each change of the role of F8 (`Settings.svelte` lines 331 to 342). Keep the role that the last read was for, read only when the role changes while the section shows, and drop a result whose role is not the current one (a late result showed `F8 clash` under another key). Use the plain `m.running_programs(cx)` and remove the statement with `RealCall::RunningPrograms` (`// CCR 1`). Tests: the count of reads for 10 config changes and 10 status changes is 0, and a late result for an old role shows no bar.
2. F2. The field `Floor in bits per pixel` is enabled at the first open when Size is Quality (`clip.rs` line 587 calls `predict`, and only `sync` sets the disabled state). Test it with a config that has Advanced on, Size Quality and Floor Custom.
3. F3. Save does not predict again after a new profile or a new encoder line. Use the `Asked` of `clip.rs` for both sections.
4. F4. The word `Held` of the mic level is gray (`components.css` line 4583). Give 1 picture of `Held`.
5. F5. `key_vk` computes `0x6F + n` before its range test: `key_vk("f65535")` overflows. Test it.
6. F7. A click that brings the window back can leave the recorder in the listening look with no focus: `Change`, Alt+Tab away, then a click on another control of fn8. End the listening on a left press outside the root of the recorder. The reviewer inferred this from the GPUI source: check it there first, and say what you found.
7. F8, the part in your files. The mic meter asks every 5 s also while the window is hidden, and it does not ask at once when the window returns. Svelte asks only while the window is visible, and at once on its return (`MicLevel.svelte` lines 77 to 85). The race with the config write stays for the base (write a contract change request, as the review names it).
8. F9. `Test` of Key, of Long key and of push to talk is off while any of the 3 tests runs: 1 shared value for Save and Audio, as Svelte has. 2 tests at once let Save show `F8 works` with no F8 press.
9. F10. State that outlives the leave of Settings, which Svelte loses with the screen: `custom_limit`, the notices of Save and of push to talk, and `SaveSection::screen`, which is read once. A start of a recorder in Save clears the notice of push to talk too (`Settings.svelte` line 357).
10. F12. Each of the 3 sections draws again for each status change (the recorder changes the status every 30 s and at each save). Compare the values that the section shows before the notify. The test: 10 status events that change no shown value draw 0 frames.
11. F15, F16. The doc of `Reserved` names `Esc`, which is never sent. The `Focusable` impl of the recorder says "a test checks": add the test or remove the impl. The picture run waits for the end of a switch motion (2 of 21 pictures show a switch in the middle of its move).
12. The 4 tests that cannot fail (review part C): the `ctrl-,` case uses `ctrl-1` and asserts the route, "another section ends it" must fail when `listen(false)` leaves `shown(false)`, `SectionOrder::Change` asserts the listening, and the 800 MB case reads the config.
13. Put the inventory table of the review (part A and G1) into your report, with the test of each row, and add a test for these rows that have none: `Low quality` with its 3 tips, `Buffer restarts`, the held modifiers on the keycap, Mouse 5, `Space` refused, the stop and the new ask of the meter at a device change, and that `?` and `Q` act again after the listening ends.
14. N3. A start of the window on the route of Save with `test: true` (the tray opens it so) drops the key test: `SaveSection::test` returns while the config is not read yet. Keep the order and run it when the config arrives. Test it with a cold start on that route.
15. N5. The observers of `ClipSection` and `SaveSection` run `sync()` and a prediction for each config and status event while another section or another screen shows (the shell keeps each visited section). They return while the section does not show, and `shown(true)` runs `sync`. The test: with the Library open, 10 status events start 0 predictions.
16. N6. The readout `0.035 bpp` of `Floor` `Auto` is `text_tertiary` (`.dim`, `Settings.svelte` line 756), not `text_secondary`.
17. N9. The picture run also shows the mic level in `Held` and in `Off`, and it waits 16 frames, so no switch is in the middle of its move.
18. N10. `level.rs` lines 70 to 71: the status word has no empty name for a screen reader while the level is live.

## Not in this round

These need a change of the base, and the integrator does them: the recorder stores a wrong key for the numpad and for a keyboard layout that is not US (F6: it needs the key state of Windows), a quiet app with a fake meter for the tests (F14), a mock that answers "not pressed" to a key test (`No key` and `Retry` stay with no test), the mic ask after the config write.

## Acceptance

1. Each item above is done, or your report says with the line why the claim is wrong.
2. Each fix of the behavior has a test that fails without it.
3. `cargo fmt`, `cargo clippy -D warnings` and `cargo test -p fn8-app` pass, and the hidden GPU pictures of the 3 sections pass with 0 driver events.
4. No microphone opens in a test or in the demo, and no frame in 10 s of idle in each of the 3 sections.
