# WP-GP20: the second round of the first run, the export queue and the bars

Lane: Opus 5.5, thinking medium (omp). Depends on: master with WP-GP17 and WP-GP18 merged.

## Goal

The 10 screen packages, the kit round (WP-GP17) and the base round (WP-GP18) are on master. A second reviewer (Opus 5.5) then read each area of the new window on master, from the first line to the last, and found faults that the first reviews missed. This round does 3 things in your area, in this order: (1) it fixes the findings of the second review, (2) it replaces each local solution (`// CCR <n>:`) by the kit call or the base call that now exists, (3) it closes the open points that the integrator kept from the first reviews. The rule of the move holds: port, do not design again. The Svelte screen is the truth for the behavior and for each text; design/v2 is the truth for the look.

## Your files

`crates/fn8-app/src/screens/first_run.rs`, `crates/fn8-app/src/shell/queue.rs`, `top_bar.rs`, `status_bar.rs`, `mod.rs` (the shell), and the test files `crates/fn8-app/tests/screens/first_run.rs`, `queue.rs` and `crates/fn8-app/tests/model.rs`. No other file.

## What to read first

All texts are in the folder that your task names (`reviews/`):

1. `AREA-shell-opus.md`: the second review of your area. Its findings are numbered; this brief names them `O1`, `O2` and so on. Each has its lines, a sequence that shows it, and a fix. Read it whole.
2. `WP-GP17-report.md`, `WP-GP17-fable.md` (section G) and `WP-GP17-opus.md` (section G): the kit round. For each `// CCR` place they give the kit call that replaces the local solution, and the trap for the author (a wrapper to remove, a changed ID in a test, a changed width).
3. `WP-GP18-report.md`: the base round. For each `// CCR` place that needs a base call, it gives the call.
4. `OPEN-shell.md`: the open points of the integrator for your area.
5. On master: `docs/workplan/GPUI-KIT.md` section 2 (the calls of the kit and the model, also the new ones).

## The items

1. The second review. O1 is fixed on master (the key `?` as Windows sends it, and Shift+Q); change the other `shift-/` strings of your test files to `?`, so that the tests send the key that Windows sends. O2: the top bar shows the tag `Highlights` or `No detection`, the warning mark for `lost`, and the suffix in the name and the tooltip (`fn8_view::highlights::status_sign` exists and nothing calls it); the game name gets the ellipsis, the tag never. O3: a first start shows Setup at once, not the Library first (the start route reads `is_first_run()`). O4: the queue popup and the snackbar are cached views with a fixed width, so that a picture of the player draws neither (a draw counter and a test). O5: the open shutter of the queue at its first open, and after the list grew while it was closed.
2. The switch to the kit: the 24 px row buttons and the cross (`queue.rs:630`, `:720`: `.compact()`, keep `.tab_stop(false)`), `Help::inert` and `InfoBar::inert` during the close motion (`queue.rs:1485`, `:1598`: delete `inert_help`), the dim mark of a cancelled job, the list of the queue in `ScrollArea::bar_when_scrolls("Exports")` (the content keeps 1 element path), `Meter` in the `Queue` button of the status bar (`status_bar.rs:297`) with `.decorative()`: the button says the percent in its own name. `top_bar.rs:218` is the brand box, not a meter: leave it.
3. The switch to the base: the mock key test that answers "not pressed", "held by another program" or stays pending (`first_run.rs:138`, `:255`: delete the local hook, and test `Missed` through the view), the shared key rows of Save and the first run.
4. The top bar and the status bar notify only for a difference that they show (the first review of WP-GP9F, request 4).
5. Each point of `OPEN-shell.md`, and from the second review the tests that it asks for in E: the 4 states of the `Queue` button, the tag of the top bar, `Finish` after a slow volume write keeps the chosen limit.
6. The 4 queue tests that run the real export thread and poll the real clock can time out on a loaded PC: give them a wait that does not depend on real time, or mark in your report why that cannot be done.

## Rules for each change

1. Each fix of the behavior has 1 test that fails without it. A look has a picture and a measured number.
2. The shell KEEPS each screen view after the user leaves the screen. An observer, a timer or a task acts only while its screen shows, and a reply that comes late, or for another clip or item, changes nothing. Compare the open (`EditorState::opens()`), not the path, in a reply of the editor.
3. Each backend call goes through `AppModel::call`, `model_action` or the calls of `GPUI-KIT.md` section 2. A quiet model reaches no real recorder, microphone, picker or disk of the owner.
4. A switch to a kit call or a base call shows no difference in look and behavior, except a fix that a review names. Delete the local solution and its `// CCR` mark. Where a test uses an element ID that the kit names in another way, change the test.
5. A test window sends no focus events until the test calls `window.activate_window()`. A kit menu opens with a shutter motion: a test advances the clock before it clicks an item. A tree read draws the window again, so a test of a redraw uses a draw counter in a cached view.
6. A part draws again only for a value that it shows: not for each status event, each percent step of a job of another clip, each picture of the player or each pointer move. Where a finding asks for it, add a draw counter and a test.

## Not in this round

The keys of other keyboard layouts. The model and the kit: a need there is a contract change request with a local solution marked `// CCR <n>:`.

## Acceptance

1. Each item is done, or your report says with the line why the claim is wrong.
2. No `// CCR` mark is left in your files, except a mark that this brief names as not in this round.
3. `cargo fmt`, `cargo clippy -p fn8-app --all-targets -- -D warnings` and `cargo test -p fn8-app` pass. The hidden GPU pictures of your area pass with 0 driver events, and your report shows 1 picture of each changed look.
4. An idle screen of your area draws 0 frames in 10 s.
