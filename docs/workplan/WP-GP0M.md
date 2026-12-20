# WP-GP0M: the closing pass of the GPUI base

Lane: Opus 5.5, thinking high (omp). Depends on: WP-GP0L (branch `t3/gpui-base-last-round`, not merged). After your pass the base goes to `master`, and 9 screen packages start on it.

## Goal

`docs/workplan/GPUI.md` has the owner's direction and the rules; `docs/workplan/GPUI-SCREENS.md` has the rules of the screen packages that build on your result. Two reviewers (Claude Fable 5.2 and Gemini 4 Neon) read the base after its last round. For the first time they found no fault that the owner hits in the demo, and 1 that blocks the screen packages. The other findings are inside base files. You close all of them in 1 pass, so that the screen agents start on a base with no known fault.

Small and exact: no new feature, no redesign, no change of an API that the screen briefs name, except where an item below says so. Your task text names the files with the 2 review texts. Below, `F1` is finding 1 of the Fable text, `N1` finding 1 of the Neon text, `F-D` and `N-D` their lists of what a blank agent must guess. Check each claim against the code, the Svelte source and the GPUI 0.3.0 source. Where a claim is wrong, say so and change nothing for it.

## Part A: the contract (do it first, commit it)

1. **A screen navigates from its own handler (F1, it blocks the wave).** `navigate` updates the screen view at once, so a call from a `cx.listener` of that screen updates the view inside its own update, which panics. `GPUI-KIT.md` prescribes exactly that call. Make the call safe from any place (defer the open of the route), keep the calls from outside working, and add tests that navigate from inside an update of a screen: Esc of the editor to the Library, the editor to the next clip (the same screen opens again), a card of the Library to the editor. One sentence in `GPUI-KIT.md` section 1.
2. **The queue popup (N8, F-D row 3):** `QueuePopup::new` gets the app view as each screen does; the popup hears that it opens and closes (so it takes the focus at each open); on a close the focus goes back to the `Queue` button when the button opened it; the shell keeps the popup for its close motion (`Queue.svelte` line 181) and removes it after. The popup that exists (the title only, Esc, the press outside) keeps working. Write the contract of the popup into `GPUI-KIT.md`.
3. **The looks of a text input (F5):** the title look (`.input--title`: `ClipCard.svelte` line 233, `Editor.svelte` line 1650), a bare box with a given type size (the text over the video, `Editor.svelte` line 1826), and the look of a typed subtitle line (`.sub-edit`, `SubtitlesPanel.svelte` line 592). Setters on `TextInput`, each with a row in the gallery and a line in the kit table.
4. **A select with separators and disabled items (N-D row 2):** `Settings > Clip > GPU` is a select whose list has a separator and disabled entries (`Settings.svelte` lines 810 to 835). Give the kit that form, or a menu button with the look of a select; say which. And a help glyph inside a cell of a segmented control (`Profile`, `Settings.svelte` lines 691 to 710), if the Svelte control has it as a focus stop; else say what it is.
5. **`GPUI-KIT.md`, the guesses that the reviewers list (F-D, N-D):** how a screen knows that Prev or Next exists (the order of the Library in the model and the neighbor of a clip); the test helper of the editor in a place that the 3 editor packages can use (`tests/common`), with its name in section 6; the key context of the rows of a popup; which event carries the mic level; what a mock clip is in a test and in the demo (it has no video file: a player shows an empty picture and reports no error to the user, and the sound output never opens in the demo); the wrong line in the doc comment of `screens/editor/mod.rs` (the slot `save` comes before `More`).

## Part B: faults inside base files

1. A clip that is opened twice in a short time is held once (F3): 2 opens of 1 path in flight give 1 hold after both replies, and the leave releases it.
2. `Keep` during a hold of the store moves the hold to the new path (F6, N2).
3. A mouse release over the top bar or the status bar gives the focus to the screen only when the press began in that bar, and never while the queue popup is open (F4, N1).
4. `Esc` with the Keys list open and a help tip shown closes the Keys list first (N5): decide by `App.svelte` line 64, and keep the test of the earlier round consistent with your decision.
5. Shift+Enter of a screen acts also while a button has the focus (N9, `Editor.svelte` line 1357).
6. `Buffer restarts` follows the newest change that restarts the buffer (N7).
7. The update: `installing` stays set after a good start of the updater, as the Svelte bar keeps it (F12, `UpdateBar.svelte` line 18).
8. `FILL` keeps the scroll of the pane and gives the list its minimum height (F9, `design/v2/components.css` lines 2425 and 2510): Games in a window of 800 x 500 scrolls.
9. The picture areas (F7, N3): the bounds are cut to the visible part; an area cannot cover a whole screen (a check fails); the shipped app does no work for them outside a test or a picture run.
10. The gate (F10, N6): the 4 ways past it that the 2 texts name.
11. Tests in the repository for the key hook of a section, its Keys list and the fill layout (F2, N4): a test section list through a seam, with 2 sections that use the same key.
12. The close test of the config (F11): it fails when the flush does not wait for the write in flight.
13. The demo data (F12): a quiet model can give an empty game list and a scan error on request of a test, and the sample data has 1 copy where your files allow it.
14. The marks file (F8): a quiet model has no path for it (an assert), and 2 marks close together end in 1 file with both.

## Acceptance (each is a test that fails when the limit is exceeded)

1. Each item has a test that fails when the fault comes back, or the reason why the test platform cannot show it. For 3 items of part A, of your choice, remove the fix once and see the test fail; say which 3.
2. All tests of `fn8-app` and `fn8-ui` pass. The hidden GPU picture runs and `gpu_idle` pass, with the new gallery rows.
3. `git merge-tree` of your head with `master` reports no conflict.

## Your files

- `crates/fn8-app/**`
- `crates/fn8-ui/src/backend.rs`: only the mock backend, only for item B.13
- `docs/workplan/GPUI-KIT.md`, `docs/research/gpui-base.md`

Read-only: everything else, also the briefs of the screen packages (`docs/workplan/WP-GP5.md` to `WP-GP13.md`, `GPUI-SCREENS.md`): if your change makes a sentence of a brief wrong, name the sentence in your report.

## Checks

Through `scripts/low.cmd`: `cargo fmt -p fn8-app -p fn8-ui --check`, `cargo clippy -p fn8-app -p fn8-ui --all-targets -- -D warnings`, `cargo test -p fn8-app`, `cargo test -p fn8-ui`, the hidden GPU tests, `cargo build --release -p fn8-app`. After each GPU run, read the driver log before the next one.

## Final message

The whole report in your LAST message (the integrator reads only that one): the format of `COMMON.md` section 5, a table with each item of A and B and its state (done with the test that proves it, not a fault with the reason, or not done with the reason), each sentence of a screen brief that your change makes wrong, and what is open.
