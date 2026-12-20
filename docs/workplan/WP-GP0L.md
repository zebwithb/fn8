# WP-GP0L: the last round of the GPUI base before the screen packages

Lane: Opus 5.5, thinking high (omp). Depends on: WP-GP0J (the join of the base of WP-GP0H and the shared kit controls of WP-GP0K; its branch is in your task text). The 10 screen packages of phase 1 start on your result.

## Goal

`docs/workplan/GPUI.md` has the owner's direction and the rules. The briefs `WP-GP0F.md`, `WP-GP0G.md` and `WP-GP0H.md` have the 3 fix rounds before you and the decisions of the integrator: they stay valid. Two reviewers (Claude Fable 5.2 and Gemini 4 Neon) read the result of round 3 and the 8 shared controls. The kind of finding changed: the faults of the earlier rounds are gone, and what is left is API that 2 or more screen packages need and that the base does not have, or has in a form that makes a package build the wrong thing.

10 agents that never talk to each other build the screens next: the Library (WP-GP5), the editor in 3 packages (WP-GP6 player and timeline, WP-GP7 export panel and save, WP-GP8 subtitles and speakers), Settings in 3 packages (WP-GP9, WP-GP10, WP-GP11), First run (WP-GP12), the export queue (WP-GP13), then the look checks (WP-GP14). Each gets `docs/workplan/GPUI-KIT.md`, its own files, the Svelte source and `fn8-view`. A package cannot edit a base file. So each gap below becomes a wrong screen, a second copy, or 2 packages that bind the same key.

Your task text names the files with the 2 review texts. Below, `N1` is finding 1 of the Neon text and `F1` finding 1 of the Fable text; `N-C` and `F-4` are their lists of what a blank agent must guess (Neon part 4, Fable part 4). Check each claim against the code, the Svelte source and the GPUI 0.3.0 source. Where a claim is wrong, say so in your report and change nothing for it.

Do part A first, in its order, and commit it. Then part B. A correct part A alone is a good result.

## Part A: what a screen package would copy or collide on

1. **`Keep` moves the clip (F1).** `keep_clip` gives the card at a new path. The editor state follows: one call for "the clip moved" (the new path, the card, the clip, the key of the stored edits; the edits and the undo steps stay), the held clip and the clip of the shell follow, and the next store, the next Save and the release use the new path (`Editor.svelte` lines 1050 to 1055 and 1080). `update_card` also updates the clip (`Favorite` twice sets 2 different values, line 1215). The mock backend of `fn8-ui` gets 1 clip of the list Highlights that can be kept, so a package test can run this. Test: open that clip, keep it, change an edit, flush: the edits are stored at the new path, and the leave releases the new path.
2. **The size prediction has 1 home (N5, F11).** The export panel computes it, and the header (`Copy`, `Save`) reads it: the prediction and "already fits" (`Editor.svelte` lines 354 to 371 and 1136). Put both in the editor state, with the writer and the readers in the table of `GPUI-KIT.md`. A load sets the rendered version from the card (`Editor.svelte` line 1456).
3. **Keys and focus.**
   1. With the Keys list or the queue open, no key of a screen acts, and Esc closes the popup first (N1, F3): a key context of the shell that the keys of a screen exclude. Svelte: `App.svelte` line 64, `Editor.svelte` line 1312, `Library.svelte` line 612.
   2. The keys never stop (F2): when the focused control goes away or turns off, and after a click in the top bar or the status bar, the open screen has the focus again. Tests: click a button that then turns off, then `?` opens the Keys list; click a buffer cell, then a key of the screen acts.
   3. Two kinds of control (F4): a control that only presses (button, icon button, help glyph, switch) holds back Space and Enter only; a control that takes arrows (slider, segmented, list tabs, select, a list) holds back the arrows too. Left, Right, Page Up and Page Down of a screen act while a button has the focus (`Editor.svelte` lines 1346 and 1353). A control of a package that sets `kit::CONTROL` stays correct.
   4. A section of Settings has its keys (F7, N-C): one hook that gets the key while its section shows, also when the focus is in the section list, and the Keys list shows the keys of the shown section. 2 sections can use the same key (Ctrl+Z in Games and in Subtitles) with no collision.
   5. A text input tells its owner about Esc and about the loss of the focus (F11): events, so a rename field ends as the Svelte fields do.
4. **A section can fill the pane (F7, N-C):** Games and Subtitles have a list that scrolls by itself at the full height (`Settings.svelte` line 634).
5. **The update (N2, F6):** the state says "installing" from the start of an install to its end, a second call while one runs does nothing, the failure says `Update failed` (`UpdateBar.svelte` line 22), and the update bar of the kit reads the state (its `installing(..)` stays as a call that changes nothing, so no user breaks).
6. **Small API that a package would else copy** (each additive, each with a test and a line in `GPUI-KIT.md`):
   1. `Button` and `Help` take a focus handle from outside, as `IconButton` does; a `Help` tip opens from code (N11, F-4).
   2. The snackbar of an ended job for a job that a screen claimed: public, 1 copy (N-C).
   3. The status bar: the data of a screen can be a button (the clip folder of the Library opens the folder, `Library.svelte` line 645), and a screen sets the word of its mode (`Subtitles` in the editor, `Editor.svelte` line 2319) (N10, F10).
   4. The time of the recorder error in the status part (F10).
   5. A row of Settings with no help glyph, and a tip that opens upward (F-4).
   6. The mark "Highlights was shown once" (`HighlightsSection.svelte` line 24 keeps it in `localStorage`) and the notice `Buffer restarts` (`Settings.svelte` lines 64 to 69): decide the home of each, build it, and write it down. A new key of the config file needs a change in `fn8-types`: that is a contract change request, so prefer a home that needs none, and say what you chose.
7. **The demo and the reads (F9):** a read that a screen makes when it opens (`scan_games`, `game_programs`, `running_programs`, `log_folder`) shows no `Not in demo` snackbar, and in the demo it gives sample data, so the Games list of the demo and of the pictures is not empty. A click that would act on the PC still shows `Not in demo`.
8. **The pictures of a screen with color (F-4):** the hue check of the picture run allows the areas that a screen declares as a picture (a thumbnail, the video, the color wheel). Until now only the gallery ran, with no real thumbnail. One call for a screen to declare such an area, and a self-test.
9. **`docs/workplan/GPUI-KIT.md`:** each change of part A. The 5 wrong places that F11 names. Decisions that the reviewers found open, written as decisions: the hover preview of a Library card uses `fn8-player` in WP-GP5; the morph between the Library and the editor (`App.svelte` line 80) is no part of the wave (name it as open for a later package); the line "it needs no change of a base file" gets the rule that follows. And this rule, in the first section: "If you need a change in a base file, do not edit it. Write the exact change as a contract change request in your report, and build your part with a local solution in your own files until the integrator adds it."

## Part B: faults inside one base file (no package changes for them)

1. The same clip opened again reads its card, its edits and its transcript again; a clip that is gone shows as missing (N9, F5).
2. A hold of the store also holds the flush at a leave and at the end of the app, so older edits never replace the lines of a subtitles job (N7).
3. The gate of real calls (N8, F9): block comments, a call by path (`fn8_ui::AppState::install_update(app, ..)`, a method passed as a function), each `fn8_ui::` path that reaches the PC (work with a list of the allowed paths, not of the forbidden ones), and the GPUI calls that the reviews name.
4. The close test of the config with a slow write through the whole path (Fable claim 5).
5. The number field (F8): `set_value` with the same value keeps what the user types; the decimals are separate from the step (the limit of the editor takes `12.5` with step 1, `Editor.svelte` line 2187). `set_spec` exists already (WP-GP0J).
6. The progress fill (Fable part 5, point 6): a percent step of an export draws the bar, not the whole view that holds it. Measure with a test that counts the draws of the owner view during 10 percent steps.
7. Shift+Enter in a text input (Fable part 5, point 5): it adds no line break.

## Acceptance (each is a test that fails when the limit is exceeded)

1. Each item has the test that its text names, or a test of your choice that fails when the fault comes back. For 4 items of part A, of your choice, remove the fix once and see the test fail; say which 4.
2. The parallel proof for Settings: 2 scratch branches fill the sections Games and Subtitles, each binds Ctrl+Z through the hook of A.3.4 and uses the fill layout; `git merge-tree` reports no conflict, the merged result compiles, and a test of the merged result shows that Ctrl+Z reaches the shown section only. Delete the scratch branches.
3. All tests of `fn8-app` pass, also those of the shared kit controls (`tests/kit_shared.rs`). The existing tests of `fn8-ui` pass after the change of its mock (`cargo test -p fn8-ui`).
4. Look (hidden GPU runs): the pictures and their checks pass on each view, dark and light, at 1280 x 800 and 2560 x 1440. `gpu_idle` passes its limits.

## Your files

- `crates/fn8-app/**`
- `crates/fn8-ui/src/backend.rs`: only the mock backend, only for item A.1 (and A.7 if the sample data belongs there)
- `docs/workplan/GPUI-KIT.md`, `docs/research/gpui-base.md`

Read-only: everything else. A need in `fn8-types`, `fn8-view`, `fn8-player` or the other files of `fn8-ui` is a contract change request with the exact change.

## Not your work

No screen. Not for this round (name them as open in your report): the stale hover of other controls during a slider drag, IME with a real input method, the help cursor, the hatch painter.

## Checks

Through `scripts/low.cmd`: `cargo fmt -p fn8-app -p fn8-ui --check`, `cargo clippy -p fn8-app -p fn8-ui --all-targets -- -D warnings`, `cargo test -p fn8-app`, `cargo test -p fn8-ui`, the hidden GPU tests, and `cargo build --release -p fn8-app`. After each GPU run, read the driver log before the next one.

## Final message

The whole report in your LAST message (the integrator reads only that one): the format of `COMMON.md` section 5, a table with each item of A and B and its state (done with the test that proves it, not a fault with the reason, or not done with the reason), each decision that you made (A.6.6, A.9), the contract change requests, and what is open.
