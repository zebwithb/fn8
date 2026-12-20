# WP-GP8F: fix round of the editor: the subtitles and the speakers

Lane: Opus 5.5, thinking high (omp). Depends on: the package WP-GP8 on its branch (not merged), the editor layout of WP-GP6 with its fix round on master, and the base changes on master that this brief names.

## Goal

WP-GP8 ported the tab `Subtitles`, the tools row `Line`, the subtitles over the picture and the color wheel. The reviewer found 1 crash path and 11 small faults, and each mouse path of the package is not proven: it was tested in the base editor that stacks all parts in 1 column. You fix the findings below, and you make the parts work inside the real editor of WP-GP6. The numbers are those of the review of Claude Fable 5.2 (`WP-GP8-fable.md`: M1 to M12, W1 to W14, and the 7 verdicts). The review of Gemini 4 Neon did not finish (its quota ran out): if the file `WP-GP8-neon.md` exists when you start, read it too and do its findings that are marked BLOCKS THE MERGE or FIX AT THE MERGE; say in your report if it existed.

## Your files

`crates/fn8-app/src/screens/editor/subtitles.rs`, `speakers.rs`, `video_subs.rs`, `crates/fn8-app/src/kit/wheel.rs` and `crates/fn8-app/tests/screens/editor_subtitles.rs`. No other file.

## What the base has now (use it; do not copy it)

1. The editor of WP-GP6 is on master: the layout, the right panel with its tabs, the sized picture box, the speaker lanes of the timeline, and the key bindings that send the orders `SplitLine`, `JoinLine`, `HideSpeaker`, `MoveLine` and the new `StartSubtitles`. Read `screens/editor/mod.rs` first: the size of the panel (it pads the panel itself), what the layout caches, and how it draws a slot.
2. `EditorOrder::StartSubtitles`: U on the tab `Export` of a clip with no subtitles. You run it with your own conditions (`toggleTab` and `startSubtitles` of `Editor.svelte`). Each `match` on `EditorOrder` in your files needs the new arm.
3. `EditorState::step_to` now sends `Edits` before `Selection`: the base half of M1 is done.
4. `AppModel::model_action(ModelKind, cx, job)` (`GPUI-KIT.md` section 2): use it for each call of the speech and the voice model, and remove the event that the part gave to the model (your request 3, M7).
5. `timeline.rs` of WP-GP6 has copies of 7 functions of your `speakers.rs` (`select_line`, `choose_speaker`, `change_speakers`, `move_line_to`, `end_rename`, `read_voices`, `own_name`), each marked `// CCR 12:`. Make your 7 functions `pub(super)` with the full rules (your `move_line_to` gets the line index for the drag of a bar to a lane), and list in your report the exact calls that replace each copy. You do not edit `timeline.rs`: the integrator joins them.

## How your parts sit in the editor (the layout of WP-GP6 with its fix round, on master)

The editor draws each heavy part as a cached view in a fixed box, so that a picture of the player does not draw it again. No parent draws your part any more: your part draws only when it notifies itself.

| Slot | Box | Size at 1280 x 800 |
|---|---|---|
| `subtitles` (your tab) | cached, fills `panel-content` | 287 x 636 at x 977, y 124 |
| `speakers` (the tools row `Line`) | cached row in `editor-main`, between the transport and the timeline | 928 x 28 |
| `video_subs` (the subtitles over the picture) | cached, fills `picture` | `state.picture_size()` |

1. The root of `subtitles` is `div().size_full()`. The root of `speakers` is `.w_full().h(px(28))` (`speakers.rs` lines 596 to 604 of WP-GP8 have no `w_full()`). `flex_1` does nothing on the root of a cached view, and a `.flex()` root with no width takes the width of its content.
2. No outer padding: the panel gives 12 px above and below and 16 px at each side. `subtitles.rs` lines 2102 to 2109 of WP-GP8 have `.p(SPACE_6)`: with the panel padding that leaves 239 px of width.
3. The content scrolls inside the box. The box does not clip, so higher content paints over the status bar. At 800 x 500 the box is 287 x 336.
4. Observe each entity that `render` reads and that is no view: the events of the state, the playhead, the parts of the model. Treat the event `Clip` as "each value starts again" (the workspace, the selection, the filter). `speakers.rs` line 617 of WP-GP8 reads the playhead for `can_split` with no observer: `Split` then stays on or off after a seek.
5. A part that reads the playhead observes it with a compare and notifies only when its shown value changes.
6. A small view inside a slot that notifies (a caret, a percent step) draws the whole slot: GPUI marks each ancestor dirty. Keep a part that changes often a small view of its own.
7. Open each menu and popover through the deferred draw of the kit: it leaves the box and is not clipped.
8. A cached view that draws the player picture must observe the player (the wake of a paused seek notifies only the `Player` entity). Your block over the picture draws no player picture, so this is only a note.

## The fixes

1. Do each finding that the review marks FIX AT THE MERGE: M1 to M12.
2. M1, your half: `video_subs` does not act on `Selection` (it does not show the selection), and no index of a line is read with a measure of other edits. The test: select the last line, split it, undo, with a sized picture: no panic, and the block shows the lines of after the undo.
3. The kept part (M2, M6): the shell keeps the editor and your parts after the user leaves. No observer, task or flag of yours acts while the editor does not show the clip of the state: a download that ends starts no job for another clip or after the leave (spec 18.5 rule 2: "if the editor still shows that clip"), and a job of the left clip commits nothing. If you need to know which clip the editor shows and the state does not tell you, write the exact getter as a contract change request and use the route of the app view until then (WP-GP7 does it so, read its fix).
4. A late reply (M5): each reply of `start` and of a job checks the path of the state before it changes anything.
5. The typing (M3, M4, M8, W5): after a join with Delete, the field has the joined words; `Split` and `Join` of the tools row do not end the typing; the list of the lines takes only its own keys (`kit::PRESS`), so Left, Right, Page Up and Page Down stay keys of the editor. W5: Up and Down during the typing keep the typing, as spec 18.9 rule 1 says (Svelte ends it: the spec wins here, write it in your report). Tests for each, with the real bindings of the editor.
6. The look in the real panel (M9, M10, M11): the tab has no padding of its own and a gap of 12 px, the style rows line up (1 row for each setting, the name cell at 88 px), and the wheel popover has its right edge at the right edge of `Wheel`. Give pictures inside the real editor at 1280 x 800 and the measured places.
7. M12: the drag of the block ends when the button is not down.
8. These CAN WAIT findings are also in this round: W1 (`Split` reads the playhead at the press), W2 (Space and Enter on the focused block act as in Svelte), W4 (the flag of the speaker menu clears when the speaker block goes away), W9 (the voices are read when the lines arrive while the tab is open), W10 (a job that ends before the stored edits are loaded is not marked seen).
9. The cost while a clip plays (verdicts 4 and 6): with the layout of WP-GP6, the tab `Subtitles` and the tools row draw 0 times for 60 pictures of the player, and the block over the picture draws only when its shown text changes. Test it with the counters, and do W7 as far as it is needed for that (no clone of all subtitles for an event that changes none).
10. The mouse paths in the real layout (verdict 6): a pointer click on each item of the speaker menu, on a wheel cell, on a swatch and on a row of the list; `five_cases_of_the_engine_give_the_same_edits_through_the_controls` runs with the mouse.
11. The 5 tests that cannot fail for what their name says (review part 4): make each one real or rename it. Add tests for these rules that have none: Shift+Enter at the caret, Backspace and Delete at an edge, `Join`, `Remove`, the filter, `Start` and its reply, `Cancel` of a job, a failed job, and idle 0 frames with the tab open.
12. The pictures: each state inside the real editor, with no picture in the middle of a motion (2 of the pictures of WP-GP8 were not settled), and 1 picture of a line in its typing.
13. Write the inventory table that `GPUI-SCREENS.md` section 7.1 asks for and that the report of WP-GP8 does not have.

## Not in this round

These need a change of the kit, and the integrator does them: a kit menu whose screen holds the open state (your request 1: `OpenMenu` stays in `wheel.rs`), `Backspace` and `Delete` public in `kit/mod.rs` (2: the re-export stays in `wheel.rs`), an input look with the caption type (4), the 6 tooltips and names of W6 that the kit has no place for, the shutter of the wheel popover (W12).

## Acceptance

1. Each item above is done, or your report says with the line why the claim is wrong.
2. Each fix of the behavior has a test that fails without it.
3. `cargo fmt`, `cargo clippy -D warnings` and `cargo test -p fn8-app` pass, and the hidden GPU pictures pass with 0 driver events and with no hue outside a declared picture area (the GPU test reads pixels; say that it ran).
4. The 5 cases of the speaker engine give the same edits as `edit_speakers`, through the controls with the mouse and with the keys.
