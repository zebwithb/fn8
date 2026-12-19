# WP-GP0G: the second fix round of the GPUI base (the re-check findings)

Lane: Opus 5.5, thinking high (omp). Depends on: WP-GP0F (branch `t3/gpui-base-review-fixes`, head `c064ce0`, not merged). The owner's first look at the window and the 10 screen packages of phase 1 depend on you.

## Goal

`docs/workplan/GPUI.md` has the owner's direction and the rules. `docs/workplan/WP-GP0F.md` has the first fix round and the decisions of the integrator: they stay valid. Two reviewers checked the result of that round again. Gemini 4 Neon confirms 26 of the 30 first findings as fixed, 4 as partly fixed, and has 12 new findings. Its rating is high risk, because the owner would hit 4 of them in the first minute of the demo. Your task text names the file with its text; the findings of the second reviewer (Claude Fable 5.2) come as a message in your thread while you work.

The owner opens `fn8-app.exe --demo --stats` right after your round. The owner's words about the last native test are the bar: "i couldn't click the settings button, and i dont seem to experience the same speed". In the demo of `c064ce0`, the controls of the tab `Kit` do not react at all, 1 menu cannot close, and the window has round corners and a light title bar. Each of these fails that look.

Below, `R1` is new finding 1 of the Neon re-check. Check each claim against the code and the GPUI 0.3.0 source. Where a claim is wrong, say so in your report and change nothing for it.

## Change

### A. Before the owner's demo

1. **The window frame (R1).** The square corners, the caption color and the icon are applied for the first theme too, also when that theme is dark (the default). A test fails when the frame of the first theme is not applied (count the calls through a seam, on the test platform).
2. **The tab `Kit` is live (R2).** Each control of the gallery keeps its value and reacts: a switch switches, a segment selects, a select selects, a slider moves, the list tabs change, a menu item shows a snackbar with its name, the text inputs take text. The gallery keeps the rows that show a forced look (hover, press, focus, disabled) for the pictures, and each such row is clearly a state row: put the live control first in its group. No control of the gallery opens by itself in the program: a forced-open menu exists only in the pictures. Add a select with a long list (20 or more items, `.list()`), so letter keys and the scroll bar of a list can be tried.
3. **The log of the demo (R3).** `--demo` never touches `fn8-ui.log` of the user. With `--stats`, the demo writes its lines to its own file, `fn8-demo.log` in the temp folder of the user, and it starts that file new at each run. Without `--stats`, the demo writes no file. The real app (no `--demo`) keeps `fn8-ui.log` and its single-instance claim.
4. **Undo in the text input (R7).** After Ctrl+Backspace and Ctrl+Z, the caret is where it was before the delete, with no selection. The test checks the selection, not only the text.
5. **`--stats` is useful to the integrator.** Each line has: the frames drawn in that second, the CPU time of the process in that second in ms, the private memory in MB, and the size of the window. The first line names the build (the version and `demo` or `real`).

### B. Before the 10 screen packages

1. **A picture that arrives later shows (N5, R4).** `ThumbReady` makes the card draw its picture also when its screen is a cached view. A test with a cached view proves it.
2. **The editor has shared state (R5).** 3 packages build the editor in parallel (WP-GP6 player and timeline, WP-GP7 export panel and save, WP-GP8 subtitles and speakers), and they must not edit one file. Read `ui/src/lib/screens/Editor.svelte` and define the shared state now, as an entity that each part gets with the app view: each value that 2 or more of the 3 packages read or write (the clip, the stored edits and their undo and redo steps, the playhead, play and pause, the seek order, the open workspace, the selection, the tracks and their lanes). One typed way to change it, so that 1 change is 1 undo step and each part hears it. The rules come from `fn8-view` (`edits`, `subtitles`, `speakers`, `versions`). The player itself (`fn8-player`) stays the work of WP-GP6: the state holds the order, not the player. Tests: a change by one part reaches another part; undo and redo.
3. **A Settings section hears its route (R6).** `Route::Settings { section, test, change }` reaches the section view, also when the section exists already, and the section takes each order once.
4. **Kit controls that 2 or more packages need exist now** (R5, second part), each with its states, its tests and its row in the gallery: the hatch fill (`kit/hatch.rs`), the bars (`kit/bars.rs`: the disk bar, the cap meter, a progress bar), the keycap (`kit/keycap.rs`: the look of a key, normal and hero size; the recorder that listens for a key stays the work of WP-GP9, in a file of its own). Read their Svelte components and `design/v2/components.css`. After this, no row of the package table needs a file of another row. WP-GP14 (the look checks of each screen and state) runs after the screens: say so in the table.
5. **The Keys list blocks the pointer (N15, R8)**, as the other popups do. A test proves that a control below it does not react.
6. **A list menu is as wide as its items (R9)**, up to a limit that you take from the design. A picture with a long item shows it (hidden GPU run).
7. **The checks that cannot fail (N13, R11):** the test of the event sink fails when the sink keeps a strong reference; the source check for a sentence finds a string child on the line after `.child(`.
8. **Esc on a help glyph (N1):** with the Keys list open, the first Esc hides the tooltip of the focused glyph, the second closes the Keys list. Tab still leaves the glyph. If GPUI 0.3.0 cannot do both, keep Tab and say so.
9. **No setting is lost at a close (R10).** A close of the window with a config write in flight or waiting writes the newest config before the app ends. A test with a slow write proves it.
10. **Small (R12):** the focus flag of the snackbar resets with the snackbar; `set_keys` notifies only on a change.
11. **`docs/workplan/GPUI-KIT.md`:** the editor state, the route of a section, the new kit controls, the table with no dependency between rows, and the order (WP-GP14 last).

## Acceptance (each is a test that fails when the limit is exceeded)

1. Frame: the first theme applies the frame, dark and light.
2. Kit: for each kind of control in the gallery, a click or key changes what the gallery shows (a test on the test platform walks the live controls). No menu is open in the demo app after its first frame.
3. Demo log: a test of the launch code shows that `--demo` opens no file in the log folder of the app, and that `--demo --stats` writes to the temp file.
4. Undo: the selection after Ctrl+Z.
5. `ThumbReady` in a cached view; the editor state between 2 parts; the route of a section; the Keys list blocks; the close writes the newest config.
6. The parallel proof again: 3 scratch branches fill 1 editor part each (timeline, panel, subtitles), and `git merge-tree` reports no conflict between any 2 of them. Delete the scratch branches.
7. Look (hidden GPU runs): the pictures and their checks pass on each view, dark and light, at 1280 x 800 and 2560 x 1440, with the new gallery rows. `gpu_idle` passes its limits.

## Your files

- `crates/fn8-app/**`
- `docs/workplan/GPUI-KIT.md`, `docs/research/gpui-base.md`

Read-only: everything else, also `crates/fn8-ui` (a need there is a contract change request with the exact change), `crates/fn8-view`, `crates/fn8-player` and the root `Cargo.toml`.

## Not your work

No screen: not the Library, not the timeline, not a Settings section. The dummy parts of acceptance 6 are the test of the API.

## Checks

Through `scripts/low.cmd`: `cargo fmt -p fn8-app --check`, `cargo clippy -p fn8-app --all-targets -- -D warnings`, `cargo test -p fn8-app`, the hidden GPU tests (`gpu_shot`, `gpu_idle`), and `cargo build --release -p fn8-app`. After each GPU run, read the driver log before the next one.

## Final message

The format of `COMMON.md` section 5, and: a table with each finding (the 4 partly fixed ones, R1 to R12, and each finding of the second reviewer) and its state (fixed with the test that proves it, not a fault with the reason, or not fixed with the reason); the pictures of the tab `Kit` and of Settings, dark and light, as Markdown images with absolute paths; the numbered steps of the owner's test of `fn8-app.exe --demo --stats`, with what to try in each step and where the stats file is.
