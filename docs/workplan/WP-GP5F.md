# WP-GP5F: fix round of the Library

Lane: Opus 5.5, thinking high (omp). Depends on: the package WP-GP5 on its branch (not merged), and the base changes on master that this brief names.

## Goal

WP-GP5 ported the Library. Both reviewers say: do not merge it as it is. They found no crash, but faults that break the main mouse and key flows: the `...` menu of a card closes under the pointer, the keys of a card do nothing until a card is clicked, and the kept Library moves the focus while the editor shows. You fix the findings below. The numbers are those of the 2 review texts: `F` is the review of Claude Fable 5.2 (`WP-GP5-fable.md`), `N` is the review of Gemini 4 Neon (`WP-GP5-neon.md`). Read both whole: each finding has its lines, a sequence that shows it, and a fix. Where both name the same fault, it is 1 fix.

## Your files

`crates/fn8-app/src/kit/card.rs`, `crates/fn8-app/src/screens/library/mod.rs`, `actions.rs`, `render.rs`, `preview.rs` and `crates/fn8-app/tests/screens/library.rs`. No other file.

## What the base has now (use it; do not copy it)

1. `model::local_now()` and `model::local_offset_min()`: remove the FFI copy of the time offset and its `unsafe` code (F CCR 1, N11).
2. `Button::tab_stop(bool)` and `IconButton::tab_stop(bool)`.
3. The model sets `return_index` in `open_clip_from_list` and `step_clip` (F5), and the base test of the return from the editor accepts the focus on a card (F7, your request 3).
4. `fn8-player` holds no lock on the clip file any more: a rename and a delete of a clip that plays succeed (WP-GP16). So the part of N5 about the open file handle at Del, `Keep`, `Original` and `Fit` is solved in the player. The other parts of N5 stay yours. The player also has `Player::release_pictures` and `Playback::release()`; a player that drops needs no call.

## The fixes

1. Do each finding that a review marks BLOCKS THE MERGE or FIX AT THE MERGE: F1 to F8 (F5 and F7 are done in the base: check that they hold with your screen) and N1 to N11.
2. N1 and F2 are the same rule, the one that each kept screen needs: the shell keeps the Library view while another screen shows. While `!shown_now`, the view moves no focus, takes no `return_path`, starts no preview and no timer, and a reply that arrives then changes the data only. `left()` clears `save_error`, `over_notice`, `fit_error`, `show_details` and `selected` (F3), and it cancels the search task. Tests: with the editor open, a jobs event, a `ClipSaved` event and a late `remove` reply move no focus, and Esc back then gives a card with the focus: Enter and the arrows act.
3. N3: after each open, after Ctrl+1, after `H` and after a click in a bar, the keys of the card with the focus ring act, with no click on a card first. The test of the package that calls `focus()` by hand after `h` (line 627) loses that call.
4. N2 and F1: the `...` menu stays open while the pointer is on it, on each card. Test it with the mouse on a card that is not the focus card: open the menu, move to an item, click it, and check the action.
5. N5 without its file handle part, F6, F17 and F18: the preview stops when its card leaves the view (also in the 400 ms before it starts), when the window hides, at `left()`, and a stopped player does not start again in a paint. A preview follows the file version of its clip. Tests for each of the 4 cases: 0 decoded frames after the stop.
6. N6 and F9: the buttons inside a card are Tab stops only in the focus card (`ClipCard.svelte` line 119). Test: Tab from the focus card reaches the status bar in the count of stops that the Svelte card has.
7. These CAN WAIT findings are also in this round, because the owner would meet them at once: F8 (`/` and Ctrl+F with the selection toolbar), F10 (after Esc on the menu the focus is on the card), F11 (Page Up and Page Down scroll the grid), F12 (a card with no thumbnail shows the frame at 1 s, as `Thumb.svelte` line 52), F16 the first 3 points (an open rename is discarded at `left()`, a scroll does not end a rename, Fit of a selection queues in order).
8. The tests that cannot fail, as both reviews name them: `the_preview_plays_and_its_pictures_leave_the_gpu_at_its_end` runs in the Library and fails when the stop is removed. Add the tests of `preview-check.ts` rules 1 to 4 (the delay, only 1 preview, leave, blur, Motion off, `Preview` off).
9. Write in your report what 1 scroll step, 1 hover change, 1 preview frame and 1 thumbnail that arrives draw again, with the count of built cards at 500 clips (the test of the package gives the count).

## Not in this round

These need a change of the kit or are a later package: Shift+F10 and the ContextMenu key (a menu that code opens), the 22 px cell look of `...`, the hints `F`, `Del`, `Esc` of the selection toolbar, the `/` inside the search box, the 24 px foot buttons, the 3 motions of spec section 23 (the move of the cards, the open of a card, the check of `Copied`), a loop and a cover fit in `fn8-player`, the time offset of the date of each clip (F15), and the cost findings F19 to F21 and N12 beyond what item 5 needs.

## Acceptance

1. Each item above is done, or your report says with the line why the claim is wrong.
2. Each fix of the behavior has a test that fails without it.
3. `cargo fmt`, `cargo clippy -D warnings` and `cargo test -p fn8-app` pass, with 0 failing base tests (the base test of the return from the editor passes now). The hidden GPU pictures of the Library pass with 0 driver events.
4. With 500 clips, the count of built cards is the count in view, and an idle Library draws 0 frames in 10 s with motion on. A hidden Library decodes 0 frames.
