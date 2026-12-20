# WP-GP10F: fix round of Settings > Storage, Games and Highlights

Lane: Opus 5.5, thinking medium (omp). Depends on: the package WP-GP10 on its branch (not merged), and the base changes on master that this brief names.

## Goal

WP-GP10 ported the 3 sections. Both reviewers say: do not merge it as it is. Nothing in it can break another screen, but the owner would meet faults in each of the 3 sections: a menu that cannot close, `Add game` that goes dead, a cap field that overflows, and an index that is not 1 Tab stop. You fix the findings below. The numbers are those of the 2 review texts: `F` is the review of Claude Fable 5.2 (`WP-GP10-fable.md`, findings M1 to M8 and W1 to W11), `N` is the review of Gemini 4 Neon (`WP-GP10-neon.md`, findings 1 to 16). Read both whole: each finding has its lines, a sequence that shows it, and a fix. Where both name the same fault, it is 1 fix.

## Your files

`crates/fn8-app/src/screens/settings/storage.rs`, `games.rs`, `highlights.rs` and `crates/fn8-app/tests/screens/settings_storage_games_highlights.rs`. No other file.

## What the base has now (use it; do not copy it)

1. `Switch::with_focus(handle)`, `Switch::tab_stop(false)` and `Switch::locked(true)` (`GPUI-KIT.md` section 2), and `Button::tab_stop(false)`, `IconButton::tab_stop(false)`. With them the index of Games and the list `Games` of Highlights are 1 Tab stop each, the list holds the focus handle of the switch of each row, and a switch of a scan game keeps the focus while `Auto start` is off. Remove `ListSwitch` and its read of the focus through the type-name ID of GPUI (`// CCR 1`).
2. `model::local_now()` and `model::local_offset_min()`: the time of `No detection` is local (`// CCR 7`). The test builds its expected text with the same offset.
3. The gate passes `m.scan_games(cx)` and `m.game_programs(cx)`. Keep the write of the newest config before the scan (`config_flush`), in the shape that the gate accepts, and mark it with a comment that says why.

## The fixes

1. Do each finding that a review marks BLOCKS THE MERGE or FIX AT THE MERGE: F M1 to M8, and N1 to N13 and N16.
2. The decision on the disk bar (F M8, N10): remove the bar of Storage, its test lines and its picture. `Settings.svelte`, the mockup and the spec have no bar there, and the brief of WP-GP10 was wrong to ask for it.
3. The local menu (`LocalMenu`: F M1 and M7, N1, N2, N11): it stays local until the kit has a menu that a word button and a key open. Make it equal to `kit/menu.rs` in each key and click rule: a click on the opener closes it, Up and Down wrap, each plain key except Tab stays in the menu, the focus goes back to the opener only while it is still in the menu, and a menu whose row left the view closes. Tests: 2 clicks on `Add game`, Shift+F10 then Del, `...` then a scroll then `A`.
4. The cap fields (F M3, N4, F W8): the Storage cap cannot overflow (`18446744074` wrote a cap of 0.29 GB in a release build, and the recorder then removes clips). Test the largest value that the field takes. The Highlights cap follows the Svelte rules for an empty field and for a value above 100 GB.
5. N3 and F W9: no panic in the key handler of the Highlights list with no open row. Test it.
6. N5 and F M4: the usage of Highlights is read after the newest config is on the disk, and an older reply changes nothing.
7. N6: the keys of the index of Games and of the list of Highlights do not act while the Keys list or the queue is open.
8. The kept sections (N9, F W3, W4): each observer and task checks that the section shows; `shown(false)` clears `undo_cap`, `focus_next` and an open or loading menu.
9. The index after a change of its size (F M2): no empty index after a search from a scrolled place, and the right count of rows after a maximize. Test both.
10. These CAN WAIT findings are also in this round: F W5 (an older scan result never replaces a newer one), F W6 (`Removed`, `Ignored` and `Folder added` show only when the write worked), and the look points of N12 and F W11 that are 1 to 3 lines each in your files (say which ones you did).
11. The tests: correct the weak ones that both reviews name, and add the tests of `Add folder` after the picker (`Not a game folder`, the focus on a known folder, `Folder added` with its count) and of the 2 cap fields. If a test cannot reach a section type, write the exact re-export that you need as a contract change request.
12. Write the inventory table that `GPUI-SCREENS.md` section 7.1 asks for and that the report of WP-GP10 does not have.

## Not in this round

These need a change of the kit or of the base, and the integrator does them: a kit menu that a word button and a key open (your request 2), `LENGTHS` and `PROFILES` in `fn8_view` (3), `normalize` (4), the icon conversion (5), `Select::with_focus` (6), a row help with a focus handle (8), a scan of the model that writes the config first (9), and the cost of the 2 sorts of 200 rows for each frame (N14, F W10: do it only if it is a cache in your file of a few lines).

## Acceptance

1. Each item above is done, or your report says with the line why the claim is wrong.
2. Each fix of the behavior has a test that fails without it.
3. `cargo fmt`, `cargo clippy -D warnings` and `cargo test -p fn8-app` pass, and the hidden GPU pictures of the 3 sections pass with 0 driver events.
4. The index of 200 games builds only the rows in view, is 1 Tab stop, and draws 0 frames in 10 s of idle after a scroll.
