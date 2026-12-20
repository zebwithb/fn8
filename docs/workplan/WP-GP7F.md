# WP-GP7F: fix round of the editor: the tab `Export`, `Keep` and `Copy`

Lane: Opus 5.5, thinking medium (omp). Depends on: the package WP-GP7 on its branch (not merged), the editor layout of WP-GP6 with its fix round on master, and the base changes on master that this brief names.

## Goal

WP-GP7 ported the tab `Export` and the header part `Keep` and `Copy`. Both reviewers found the rules of `saveState` and `copiesFor` ported right in each case. They found faults of a kept view (a copy that lands on the clipboard after the user left the editor), of a clip change during a call, and of the look. You fix the findings below, and you make the 2 parts work inside the real editor: until now they were tested in a probe window. The numbers are those of the 2 review texts: `F` is the review of Claude Fable 5.2 (`WP-GP7-fable.md`: M1 to M6, sections 2.3 to 2.6, and the verdicts G1 to G6), `N` is the review of Gemini 4 Neon (`WP-GP7-neon.md`: findings 1 to 12). Read both whole: each finding has its lines, a sequence that shows it, and a fix. Where both name the same fault, it is 1 fix.

## Your files

`crates/fn8-app/src/screens/editor/panel.rs`, `save.rs` and `crates/fn8-app/tests/screens/editor_export.rs`. No other file.

## What the base has now (use it; do not copy it)

1. The editor of WP-GP6 is on master: the layout, the right panel with its tabs, the key bindings that send the orders `Save`, `SaveAsNew`, `Copy`, `Keep` and `Target`, and the hatch of the timeline that reads `quick_cut_shown`. Your parts sit in their slots. Read `screens/editor/mod.rs` first: the size of the panel, what the layout caches, and how it draws a slot.
2. `fn8_view::budget::snap_segments` and `kept_ms`: remove `snapped_range` and take the first start and the last end of `snap_segments(&edits.kept_segments(), &[], duration_ms)` (your request 1, F section 3, N5).
3. `fn8-player` holds no lock on the clip file: `Keep` moves a clip while it plays.
4. `Button::tab_stop(bool)`.

## How your parts sit in the editor (the layout of WP-GP6 with its fix round, on master)

The editor draws each heavy part as a cached view in a fixed box, so that a picture of the player does not draw it again. No parent draws your part any more: your part draws only when it notifies itself.

| Slot | Box | Size at 1280 x 800 |
|---|---|---|
| `panel` (your tab `Export`) | cached, fills `panel-content` | 287 x 636 at x 977, y 124 |
| `save` (your header part) | plain child of the cached header `editor-header` | its content, in 1280 x 44 |

1. The root of `panel` is `div().size_full()`. `flex_1` does nothing on the root of a cached view, and a `.flex()` root with no width takes the width of its content. `panel.rs` lines 1540 to 1545 of WP-GP7 have the root `flex_1().min_h_0()`: it will not fill the box.
2. No outer padding: the panel gives 12 px above and below and 16 px at each side.
3. The content scrolls inside the box. The box does not clip, so higher content paints over the status bar. At 800 x 500 the box is 287 x 336.
4. Observe each entity that `render` reads and that is no view: the events of the state, the playhead, the parts of the model. Treat the event `Clip` as "each value starts again" (the workspace, the selection, the target).
5. `save` sits inside the cached header: the header draws again only for `Clip`, `Card`, `Moved` and the Library part. So `save` is a view of its own that notifies for what it shows (the state of a Save, a percent, `Kept`).
6. A small view inside a slot that notifies (a percent step) draws the whole slot: GPUI marks each ancestor dirty. Keep a part that changes often a small view of its own.
7. Open each menu, select list and tip through the deferred draw of the kit: it leaves the box and is not clipped.
8. Add a `draws()` counter to each of your 2 parts and a test in the real layout (`common::editor_app` of the test module of the editor): 60 moves of the playhead draw your parts 0 times.

## The fixes

1. Do each finding that a review marks BLOCKS THE MERGE or FIX AT THE MERGE: F M1 to M6, and N1 to N10.
2. The kept view (F M1, N1): the shell keeps the editor and your 2 parts after the user leaves. No observer, task or timer of yours acts while the editor does not show the clip of the state: no copy to the clipboard, no prediction, no snackbar. The decision for the late copy is: as Svelte, no copy after the leave. Tests: Ctrl+S, Ctrl+C, leave, the Save ends: the clipboard does not change; and 10 config changes in Settings start 0 predictions and clone no edits.
3. A clip change during a call (F M2, N2): a counter that `reset()` and a clip change raise. Each reply compares it before it changes anything: `save()` after its Keep, `wait_for_copy`, the write of `rendered`, `Original`, `Save as new`. Tests: `Original` on clip A while its Save runs, then another clip: the new clip keeps its own state.
4. N3: a second Ctrl+C, K, Ctrl+S or Ctrl+Shift+S before the first reply adds no second job and no second move.
5. The look of the state buttons (F M3, N4): the symbol and the word pack at the left in `Saved`, `Queued`, the percent and `Queued` of `Save as new`. F M3 has the 1 line (`.extra(div().flex_1())` before the meter). Give 1 picture and the measured places.
6. The keys in the real editor (F M4, N9): a focused target row takes only Up and Down. Left, Right, Home, End, Page Up and Page Down stay keys of the editor (`kit::PRESS`). The radio focus follows a target that a key 1 to 4 or the snackbar `Fit` changed. Test each with the real bindings of the editor, not with a direct `state.order` call: 1 to 4, K, Ctrl+C, Ctrl+S, Ctrl+Enter, Ctrl+Shift+S, and Ctrl+C in the field `Limit` (it copies text there).
7. F M5, N7: a test of acceptance 1 that can fail: after Ctrl+C, `copy_clip` for the same clip and target gives the same job; after Ctrl+S, a new one. The 2 tests of today pass with the copy arguments swapped.
8. F M6: `Original` and `Quick cut` are equal halves (measured 128 and 103 px). Give the measured widths after the fix.
9. `Quick cut` (N6, N8, F 2.3 item 1): its job keeps its snackbar when another clip opens or after a second click, and the hover and focus state does not stay on when an edit turns `Quick cut` off.
10. The panel in the real layout (F G5, N11): at 1280 x 800 the content of the tab fits the panel of WP-GP6 with `Custom` and `Advanced` on. Prove it with a test that reads the bounds of the last row and of the panel. If it does not fit, the content scrolls (a kit scroll area), and `Save` stays in view.
11. The segmented control of `Custom` stretches to the full width (your request 3, N10): the kit has no such option yet. Mark the place `// CCR 3:` and leave the width.
12. These CAN WAIT findings are also in this round: F 2.3 items 2 and 3 (your parts draw only for a value that they show: not for each percent step of each job, and not for each status change), and F 2.6: the tests that assert a constant of `fn8-view` are removed or made real.
13. The pictures: each state inside the real editor at 1280 x 800, and 1 at 2560 x 1440.

## Not in this round

These need a change of the kit, and the integrator does them: a state button look with no hover and a 12 px symbol (the rest of your request 2), a segmented control that fills its row (3), a 28 px mark for the figure line.

## Acceptance

1. Each item above is done, or your report says with the line why the claim is wrong.
2. Each fix of the behavior has a test that fails without it.
3. `cargo fmt`, `cargo clippy -D warnings` and `cargo test -p fn8-app` pass, and the hidden GPU pictures pass with 0 driver events.
4. A trim drag of 40 steps still gives 1 prediction when it rests, and an idle editor draws 0 frames in 10 s.
