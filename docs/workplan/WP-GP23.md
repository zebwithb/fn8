# WP-GP23: the second round of the Library, with its cost

Lane: Opus 5.5, thinking high (omp). Depends on: master with WP-GP17 and WP-GP18 merged.

## Goal

The 10 screen packages, the kit round (WP-GP17) and the base round (WP-GP18) are on master. A second reviewer (Opus 5.5) then read each area of the new window on master, from the first line to the last, and found faults that the first reviews missed. This round does 3 things in your area, in this order: (1) it fixes the findings of the second review, (2) it replaces each local solution (`// CCR <n>:`) by the kit call or the base call that now exists, (3) it closes the open points that the integrator kept from the first reviews. The rule of the move holds: port, do not design again. The Svelte screen is the truth for the behavior and for each text; design/v2 is the truth for the look.

The Library also has a cost fault that the first rounds left for a package of its own: each scroll step, each hover change and each picture of a preview draws the whole Library again, with its 24 cards. This round fixes it. A low FPS cost is the main goal of fn8, and the Library can show on a second monitor while a game runs.

## Your files

`crates/fn8-app/src/screens/library/` (`mod.rs`, `actions.rs`, `preview.rs`, `render.rs`), `crates/fn8-app/src/kit/card.rs`, and the test file `crates/fn8-app/tests/screens/library.rs`. No other file.

## What to read first

All texts are in the folder that your task names (`reviews/`):

1. `AREA-library-opus.md`: the second review of your area. Its findings are numbered; this brief names them `O1`, `O2` and so on. Each has its lines, a sequence that shows it, and a fix. Read it whole.
2. `WP-GP17-report.md`, `WP-GP17-fable.md` (section G) and `WP-GP17-opus.md` (section G): the kit round. For each `// CCR` place they give the kit call that replaces the local solution, and the trap for the author (a wrapper to remove, a changed ID in a test, a changed width).
3. `WP-GP18-report.md`: the base round. For each `// CCR` place that needs a base call, it gives the call.
4. `OPEN-library.md`: the open points of the integrator for your area.
5. On master: `docs/workplan/GPUI-KIT.md` section 2 (the calls of the kit and the model, also the new ones).

## The items

1. The second review. O1 is fixed on master (the `Undo` of the snackbar carries its own paths). O2: a rename whose card left the view ends with a save when the user clicks another card, switches the list, searches or filters (the 3 lines that the review names), so that no card key stays dead. O3: the ring follows a focus that a press gives (a press of any mouse button on a card, a press that ends off the card, a drag out of the window, a click on the select box), so that Del and Enter act on the card with the ring. O6: a newer refresh keeps the new-clip frame and the `Over` bar of an older one. O7: a card whose thumbnail file fails shows the frame at 1 s, and `Broken` is tried again at each open. O8: a held Del deletes 1 batch, not card after card (a flag until the reply).
2. O4: the preview opens and closes its decoder off the window thread. The base round gave the player a loop and a cover fit (`Player::set_looping`, `video(..).cover()`): replace the local `CardPlayer` by the player of `fn8-player`, and use what the report of WP-GP18 says about an open and a drop that do not block the window thread. O5: each clip shows the time and the day of its own date (`model::local_offset_min_at(unix_ms)` for each clip, in place of 1 offset for all).
3. The cost. (a) The Library draws only for a value that it shows: not for each change of the status part (a push-to-talk press, each F8, the free disk space), not for a queue event of a clip that is not in the grid, not for a progress line of an update download. (b) `ENTRY.own_cache()`, the preview as a view of its own, and each card in view as a cached view with a fixed box, so that a picture of the preview draws 1 card and a scroll step builds only the cards that come into view. (c) No clone of the whole Library state, of each selected clip or of the job list in a render: read the fields that are needed. Prove it with draw counters: 60 pictures of a preview draw the other 23 cards 0 times; 1 status event draws 0 cards; after Ctrl+A on 500 clips, 1 wheel step copies no clip. Give the frame time of 1 wheel step at 2560 x 1440 with 500 clips, before and after, from a hidden GPU run.
4. The switch to the kit: the `...` of a card as `.cell().tab_stop(self.focus_card).on_close(..)` with the menu name `Clip` (`card.rs:607`: delete the local Esc listener; the card gets the focus after a close with `false`, and the ring moves to it), 1 menu handle for the card with the ring, opened by Shift+F10 and the ContextMenu key, `GridHandle::scroll_page` (`mod.rs:1488`), the compact foot buttons (24 px, the body type).
5. Each point of `OPEN-library.md`: a slow frame at 1 s does not mark a good clip `Broken`; a frame at 1 s starts only for a file that exists and in an active window; a reply after the leave sets no notice and starts no timer; the 4 preview stops that are left from the file lock go; the weak tests that it names.
6. A decision of the integrator, keep it: Del, F and Enter act on the card with the ring also when the screen root has the focus (the old app acts only with the focus on a card).

## Rules for each change

1. Each fix of the behavior has 1 test that fails without it. A look has a picture and a measured number.
2. The shell KEEPS each screen view after the user leaves the screen. An observer, a timer or a task acts only while its screen shows, and a reply that comes late, or for another clip or item, changes nothing. Compare the open (`EditorState::opens()`), not the path, in a reply of the editor.
3. Each backend call goes through `AppModel::call`, `model_action` or the calls of `GPUI-KIT.md` section 2. A quiet model reaches no real recorder, microphone, picker or disk of the owner.
4. A switch to a kit call or a base call shows no difference in look and behavior, except a fix that a review names. Delete the local solution and its `// CCR` mark. Where a test uses an element ID that the kit names in another way, change the test.
5. A test window sends no focus events until the test calls `window.activate_window()`. A kit menu opens with a shutter motion: a test advances the clock before it clicks an item. A tree read draws the window again, so a test of a redraw uses a draw counter in a cached view.
6. A part draws again only for a value that it shows: not for each status event, each percent step of a job of another clip, each picture of the player or each pointer move. Where a finding asks for it, add a draw counter and a test.

## Not in this round

The 3 motions of the Library (a card that moves, a card that opens, the `Copied` check), the toolbar hints and the `/` inside the search box: the look round (WP-GP14). The model, the rest of the kit and `fn8-player`: a need there is a contract change request with a local solution marked `// CCR <n>:`.

## Acceptance

1. Each item is done, or your report says with the line why the claim is wrong.
2. No `// CCR` mark is left in your files, except a mark that this brief names as not in this round.
3. `cargo fmt`, `cargo clippy -p fn8-app --all-targets -- -D warnings` and `cargo test -p fn8-app` pass. The hidden GPU pictures of your area pass with 0 driver events, and your report shows 1 picture of each changed look.
4. An idle screen of your area draws 0 frames in 10 s.
