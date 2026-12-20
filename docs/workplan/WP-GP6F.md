# WP-GP6F: fix round of the editor: the player, the timeline, the layout, the keys and the text items

Lane: Opus 5.5, thinking high (omp). Depends on: the package WP-GP6 on its branch (not merged), and the base changes on master that this brief names. The 2 other parts of the editor (WP-GP7: the tab `Export`, `Keep`, `Copy`; WP-GP8: the subtitles) are done on their own branches. Their fix rounds start from master after yours is merged, so your layout is what they fit into.

## Goal

WP-GP6 built the frame and the heart of the editor. The player plays a 1600 x 900 clip at 60 pictures each second with 0 dropped and about half a CPU core. Both reviewers found faults that the owner would meet, and 1 cost fault: each picture of the player draws the whole editor again. You fix the findings below. The numbers are those of the 2 review texts: `F` is the review of Claude Fable 5.2 (`WP-GP6-fable.md`: B1, F1 to F8, C1 to C10, and the verdicts G1 to G9), `N` is the review of Gemini 4 Neon (`WP-GP6-neon.md`: B1 to B5, M1 to M12). Read both whole: each finding has its lines, a sequence that shows it, and a fix. Where both name the same fault, it is 1 fix.

## Your files

`crates/fn8-app/src/screens/editor/mod.rs`, `timeline.rs`, `video_texts.rs` and `crates/fn8-app/tests/screens/editor.rs`. No other file.

## What the base has now (use it; do not copy it)

1. `fn8-player` holds no lock on the clip file any more (WP-GP16, on master): a rename and a delete of a clip that plays succeed, also while the filmstrip decodes. This solves F B1 for the player. `Player::release_pictures(window, cx)` exists; a player that drops needs no call, so F5 of the Fable review needs no code of yours.
2. `ScreenEntry::of::<EditorView>(..).own_cache()` (`GPUI-KIT.md` section 2): the shell then draws the editor with no cache around it. This is step 1 of the fix of the cost fault (F G1, N B1). Steps 2 and 3 are yours, see fix 2.
3. `EditorOrder::StartSubtitles`: send it for U on the tab `Export` of a clip with no subtitles, after the workspace changed (N M8, your request 7). WP-GP8 runs it in its fix round. Each `match` on `EditorOrder` in your files needs the new arm.
4. `model::local_now()` and `model::local_offset_min()`: remove `local_offset`, which reads the offset from the file name (F6, N M7).
5. `fn8_view::budget::snap_segments`: remove `snap_whole_seconds`, and use `for_export(edits)` for the cuts-only rule of the hatch (F6, N M11).
6. `AppModel::is_quiet()`: the guard of the sound output (your request 10). It is the only guard: keep it at the place where the output opens, and keep the test that no output opens in a quiet model.

## The fixes

1. Do each finding that a review marks BLOCKS THE MERGE or FIX AT THE MERGE: F1 to F4 and F6 to F8, and N B1 to B5 and M1 to M12. N M10 (the 24 x 20 px and 16 x 16 px icon buttons) needs the kit: leave it and say so.
2. The cost fault (F G1 has the exact change in 3 steps, N B1 the same): with `own_cache()` on the entry, draw each heavy part as a cached view with a fixed box: the header, the right panel, the tools row, the content of a tab, and the rows of the timeline with a height from the state (each row height is a constant). Then a picture of the player draws only the picture, the transport, the playhead and the glue. Make acceptance 2 of the brief of WP-GP6 a test that can fail: while a clip plays, the rows, the header and the tools row draw 0 times for 60 pictures. Measure again (acceptance 7 of WP-GP6: the same test clip, 1280 x 800 and 2560 x 1440) and give the numbers before and after.
3. The right panel (N B2, F G6): tabs of 28 px with no count and the group name `Panel`, built in your file until the kit has that look (mark it `// CCR 8:`), with the tips `Export (U)` and `Subtitles (U)`. At 1280 x 800 the tab `Export` of WP-GP7 needs 628 px of content height with no padding of its own. Prove the height that your panel gives to a tab with a test, and name the number in your report.
4. F1: Shift+1, Shift+2 and Shift+3 never act in the real window, because Windows sends `!`, `@` and `#` with no Shift. Bind those keys too. The reviewer read this in the GPUI source: check it there, and write in your report what the test platform does and what Windows does.
5. The kept editor (F2, N B4, B5, F C7, F8 third point): a reply of an open acts only while the editor shows and the open is the newest one, `left()` raises the open counter, the filmstrip decode stops at a leave and at a clip change (a stop flag that the loop reads), and `left()` clears a drag that is in work. Tests: Esc before the reads end starts no player, no filmstrip and no waveform read, and a second open after a drag and Esc trims nothing.
6. F3 and N B3: an edit restarts the play only when the start, the end or the parts changed (`player.ts`, `setEdits`). The test: a volume drag of 10 steps during the play seeks 0 times.
7. The 7 speaker functions that `timeline.rs` has as a copy of `speakers.rs` of WP-GP8 (the Fable review, part D of the rules): mark each one with `// CCR 12:` and a line that names the function of WP-GP8. The integrator joins them when WP-GP8 is merged. Do not change their behavior.
8. These CAN WAIT findings are also in this round: F C3 (Left and Right on a bar of a speaker lane go to the next bar and move the focus: the same as N M6), F C6 the first 3 points (Esc during a drag of a bar puts the bar back, Shift with a letter key of the editor acts as the plain key, each clip starts at volume 70 and not muted), and F C8 (a volume change does not draw the rows and the picture).
9. The tests that cannot fail, as both reviews name them (5 in the Fable review part 2, N M12): make each one able to fail or remove it. Add a test that Space plays (with the test clip), and tests of acceptance 1 and 3 of WP-GP6 with a real player: a paused clip decodes 0 frames in 10 s, and a drag of the playhead of 50 moves ends on the decoded frame of the last move.

## Not in this round

These need a change of the base or of the kit, and the integrator does them: the sound of a clip with no tracks (your request 5: a decode of the mixed sound in the backend), the limiter of `fn8_media` (4), a gain slider and a heading button and a heading input look in the kit (6, 3, 2), compact icon buttons (N M10), a hint for an icon button (F C4), key bindings through the keyboard mapper for each layout (the rest of F1), a step that frees the other inputs of the clip before `Keep` (the track decode and the waveform read open the clip by path too: say in your report which of your tasks hold the file, and for how long). The window keeps the GPUI default of about 30 draws each second while another window is active (your decision 12): keep it.

## Acceptance

1. Each item above is done, or your report says with the line why the claim is wrong.
2. Each fix of the behavior has a test that fails without it.
3. `cargo fmt`, `cargo clippy -D warnings` and `cargo test -p fn8-app` pass, and the hidden GPU pictures of the editor pass with 0 driver events.
4. The play measure of WP-GP6 still passes its limits (58 pictures shown each second or more, 1 % dropped at most), and the CPU time for each second is not above the number of WP-GP6 (480 ms at 1280 x 800, 528 ms at 2560 x 1440). The limits are in the test; the CPU time is a reading in your report.
5. The sound output opens in no test and not in the demo.
