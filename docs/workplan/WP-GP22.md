# WP-GP22: the second round of the editor: the tab Subtitles, the speakers and the subtitles over the video

Lane: Opus 5.5, thinking high (omp). Depends on: master with WP-GP17 and WP-GP18 merged.

## Goal

The 10 screen packages, the kit round (WP-GP17) and the base round (WP-GP18) are on master. A second reviewer (Opus 5.5) then read each area of the new window on master, from the first line to the last, and found faults that the first reviews missed. This round does 3 things in your area, in this order: (1) it fixes the findings of the second review, (2) it replaces each local solution (`// CCR <n>:`) by the kit call or the base call that now exists, (3) it closes the open points that the integrator kept from the first reviews. The rule of the move holds: port, do not design again. The Svelte screen is the truth for the behavior and for each text; design/v2 is the truth for the look.

## Your files

`crates/fn8-app/src/screens/editor/subtitles.rs`, `speakers.rs`, `video_subs.rs`, `crates/fn8-app/src/kit/wheel.rs`, `crates/fn8-app/src/kit/speaker_name.rs`, the test file `crates/fn8-app/tests/screens/editor_subtitles.rs`, and for item 2 only: `crates/fn8-ui/src/export_queue.rs` and `crates/fn8-subtitles/src/speakers.rs`. No other file. `timeline.rs`, `mod.rs`, `panel.rs` and `save.rs` belong to another round that runs beside you (WP-GP21): its findings in `timeline.rs` are not yours.

## What to read first

All texts are in the folder that your task names (`reviews/`):

1. `AREA-subtitles-opus.md`: the second review of your area. Its findings are numbered; this brief names them `O1`, `O2` and so on. Each has its lines, a sequence that shows it, and a fix. Read it whole.
2. `WP-GP17-report.md`, `WP-GP17-fable.md` (section G) and `WP-GP17-opus.md` (section G): the kit round. For each `// CCR` place they give the kit call that replaces the local solution, and the trap for the author (a wrapper to remove, a changed ID in a test, a changed width).
3. `WP-GP18-report.md`: the base round. For each `// CCR` place that needs a base call, it gives the call.
4. `OPEN-subtitles.md`: the open points of the integrator for your area.
5. On master: `docs/workplan/GPUI-KIT.md` section 2 (the calls of the kit and the model, also the new ones).

## The items

1. The second review, O1: a typed speaker name is lost when the user presses a bar or the subtitles of another speaker, and later the name field opens by itself and takes the keys of the editor. The fix that it names: in `sync`, before `set_number`, end the rename of the old number with the typed text; in `on_name`, take the number from the field. Test the sequence of the review with an active window.
2. O2: `Split voices` replaces every line edit that the user made while it ran (the Tauri app does the same: this is a fix of the engine, not a port). In `store_split`, keep the stored lines of the end of the run, and give each line the speaker of the job line with the same start, end and track. A test in the crate of the change: lines edited during the run keep their words, and the split gives their speakers. Change no other behavior of the export queue.
3. O9: each step of a position drag writes the whole config file. Write `ui.subtitle_style` after 400 ms, as `rememberStyle` of the Svelte app does (and at the end of the drag and at a leave, so that no value is lost). O10: the tab draws again only when `game_records` or the job of this clip changes: not for each status event and not for each percent step of another job. Add a draw counter test with a status event and with a percent step of another clip.
4. O4 (Backspace at the start of an emptied line brings its words back), O6 (Ctrl+Enter ends the typing, Ctrl+S and Ctrl+Shift+S do nothing in a typed line: a key context of the typed line), O8 (the measure key of the block over the picture is `EditorState::edits_revision()` with the kind, the size, the font and the width; the block clones no `Subtitles` for each draw; the tab does not copy the font list for each draw; `names` forgets a speaker that a merge removed).
5. The switch to the kit: the speaker menu as `MenuButton::track(&handle).on_close(..)` with `handle.open` for `Merge into` (delete the use of `OpenMenu` and of `menu_generation`; `close_lost_menu`, the event `Clip` and the number keys call `handle.close`), a public function of your part that opens the speaker menu for a speaker (the timeline calls it for a right click on a lane: name it in your report), `kit::Backspace` and `kit::Delete` in place of the re-export of `kit/wheel.rs`, and delete `OpenMenu` from `kit/wheel.rs` when nothing uses it.
6. The switch to the base: `EditorState::shown()` in place of `speakers::shows` (`speakers.rs:51`), `EditorState::opens()` where a reply still compares a path.
7. Each point of `OPEN-subtitles.md`. One is a decision of the integrator: Up and Down in a typed line keep the typing (the spec and the intent of the old code; the old app ends it by a fault): keep it.

## Rules for each change

1. Each fix of the behavior has 1 test that fails without it. A look has a picture and a measured number.
2. The shell KEEPS each screen view after the user leaves the screen. An observer, a timer or a task acts only while its screen shows, and a reply that comes late, or for another clip or item, changes nothing. Compare the open (`EditorState::opens()`), not the path, in a reply of the editor.
3. Each backend call goes through `AppModel::call`, `model_action` or the calls of `GPUI-KIT.md` section 2. A quiet model reaches no real recorder, microphone, picker or disk of the owner.
4. A switch to a kit call or a base call shows no difference in look and behavior, except a fix that a review names. Delete the local solution and its `// CCR` mark. Where a test uses an element ID that the kit names in another way, change the test.
5. A test window sends no focus events until the test calls `window.activate_window()`. A kit menu opens with a shutter motion: a test advances the clock before it clicks an item. A tree read draws the window again, so a test of a redraw uses a draw counter in a cached view.
6. A part draws again only for a value that it shows: not for each status event, each percent step of a job of another clip, each picture of the player or each pointer move. Where a finding asks for it, add a draw counter and a test.

## Not in this round

The speaker lanes and the line bars of `timeline.rs` (WP-GP21). `state.rs`, the model and the rest of the kit: a need there is a contract change request with a local solution marked `// CCR <n>:`.

## Acceptance

1. Each item is done, or your report says with the line why the claim is wrong.
2. No `// CCR` mark is left in your files, except a mark that this brief names as not in this round.
3. `cargo fmt`, `cargo clippy -p fn8-app --all-targets -- -D warnings` and `cargo test -p fn8-app` pass. The hidden GPU pictures of your area pass with 0 driver events, and your report shows 1 picture of each changed look.
4. An idle screen of your area draws 0 frames in 10 s.
