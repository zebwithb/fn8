# WP-GP13F: fix round of the export queue

Lane: Opus 5.5, thinking medium (omp). Depends on: the package WP-GP13 on its branch (not merged), and the base changes on master that this brief names.

## Goal

WP-GP13 ported the queue popup. Both reviewers found no blocker: the package changes only its 2 files, reaches no real call outside the model, and has no panic path. The faults are in the focus, the motion of the rows and the tests. You fix the findings below. The numbers are those of the 2 review texts: `F` is the review of Claude Fable 5.2 (`WP-GP13-fable.md`), `N` is the review of Gemini 4 Neon (`WP-GP13-neon.md`). Read both whole: each finding has its lines, a sequence that shows it, and a fix. Where both name the same fault, it is 1 fix.

## Your files

`crates/fn8-app/src/shell/queue.rs` and `crates/fn8-app/tests/screens/queue.rs`. No other file.

## What the base has now (use it; do not copy it)

`Button::tab_stop(false)` and `IconButton::tab_stop(false)` (`GPUI-KIT.md` section 2): the buttons `Copy`, `Folder`, `Retry` and `Cancel` of a row take no Tab stop, as `Queue.svelte` has it (`tabindex="-1"`). This is the Tab part of your request 1; the 24 px size stays open. The test `keyboard_navigation_row_shortcuts_and_shell_keys` now checks that Tab leaves the list after 1 stop, and that Enter on a row button that a click focused does not open the editor.

## The fixes

1. Do each finding that a review marks FIX AT THE MERGE: F1 to F4 and N1 to N5.
2. F1 and N1 are the same fault: a done job that opens the editor closes the queue first, so the focus lands on the `Queue` button and Space does not play. The navigation closes the popups. The test: in the editor, open the queue with a click, Down, Enter on a done job, then a key of the editor acts.
3. N2 and F5 are the same fault: the motion wrappers change the element path of a row, so a row that moves plays its enter wipe again, and a button in it loses its focus handle. Compute the offset and the wipe from a start time in the row view, as `kit/bars.rs` line 102 does, with no wrapper element that has an ID. The kit rule is "keep the element path of a control the same". Tests: a row that moves after a `Retry` plays no second enter, and the focus stays on a `Copy` button while a row above changes place.
4. These CAN WAIT findings are also in this round: F6 (the slide of a row uses the place on the screen: the popup grows from its bottom edge), F9 (a leaving row draws in its own place, with its end column), N6 (a late reply of `Copy` or `Retry` after a close and a new open changes nothing: a counter that each open raises), F10 (`sync` copies no map of all clip names), and the 3 keys of F11 that act in Svelte and not here (Shift+O, Shift+R, Ctrl+Del, `Queue.svelte` lines 148 to 158).
5. F3: the idle test must see a motion that never ends. Use the pattern of `tests/kit.rs` (`frames_asked`), and assert the count of the popup container in the percent step test.
6. N3: the test `wait_for_game_and_run_now_drive_the_model` has a race at its start against the job with id 1. Remove the race. Say in your report what the thread `fn8-export-queue` does in a test (both reviews have the answer: check it), and that no test can hang on it.
7. F4: the contract comment at the top of `queue.rs` says where the focus goes at an open with no job.

## Not in this round

These need a change of the kit or of the shell, and the integrator does them: the 24 px buttons of a row (the rest of your request 1), a `Help` and an `InfoBar` that draw with no handler during the close motion (request 2, F7), the dim mark of a cancelled job (request 3), and the focus that leaves the open popup when a focused button goes away (F8: a request for the shell).

## Acceptance

1. Each item above is done, or your report says with the line why the claim is wrong.
2. Each fix of the behavior has a test that fails without it.
3. `cargo fmt`, `cargo clippy -D warnings` and `cargo test -p fn8-app` pass, and the hidden GPU pictures of the queue pass with 0 driver events.
4. The numbers of the package still hold: a percent step in a queue of 20 rows draws 1 row, an open queue draws 0 frames in 10 s of idle with motion on, and a closed popup acts on nothing.
