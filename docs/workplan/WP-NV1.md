# WP-NV1: back to the same list, Prev and Next in the editor, rename by the clip name

Lane: build, Gemini 4 Neon thinking high (Antigravity). Depends on: master with WP-MO2 (motion, section 23). Your spec section is 24.

## Goal

The owner said (2026-12-10, after installing 0.1.463): "when i'm in highlights, and press back, it goes to the library, making me click on highlights again and navigate to the clip i was watching. would be nice to rename clips, navigate to the next clip after watching it."

Cause of the first part: `list`, `game` and the focused card are local `$state` of `ui/src/lib/screens/Library.svelte`. The Library unmounts when the editor opens, so a return starts at `Clips`, all games, top of the grid.

Rename exists today (card `...` > `Rename`, F2, editor `More` > `Rename`, F2), but the owner did not find it.

## The owner's choices (form, 2026-12-10, binding)

1. Back: no choice needed. Back (the header button and Esc) returns to the list the user came from (`Highlights` or `Clips`), with the same game filter, search, sort and favorites filter, and the clip that was open is the focused card and scrolled into view.
2. Rename: "Also: click the clip name in the editor header to rename it". The name in the editor header becomes a control: a click (and F2, as today) starts the same inline rename. The `More` > `Rename` item stays.
3. Next clip: "Prev and Next buttons in the editor header (keys PageUp and PageDown). Nothing jumps by itself." NOT chosen: an automatic jump at the end of a clip, a `Play next` switch. Do not build them.

## The owner's direction (binding)

- The look: "a sleek black and white, modern terminal like vibes (clean sharp edges -> no rounded edges)". Grayscale only, monospace, `border-radius: 0`, minimal: labels of 1 to 3 words, a key hint on each button, no visible text over 6 words. Each action is a button with a word (the owner did not find a bare symbol before). So the buttons read `Prev` and `Next` with their key hints.
- Motion (section 23, owner's choice `Quick`): Prev and Next are not a new motion place. The clip changes at once. Back keeps the shared-element morph of place 1 to the card of the clip that was open (the card must be in view before the transition takes its snapshot). Rules of section 23.2 stay (only `transform`, `opacity`, `clip-path`; zero idle work).

## What to build

1. **The list state survives the editor.** Keep `list`, `game`, search, sort, favorites filter and the open clip in a place that outlives the Library (for example `ui/src/lib/app.svelte.ts`, or the hash `#/library/highlights`). Back and Esc restore it, focus the card of the clip that was open, and scroll it into view (`block: "nearest"`). If that clip left the list (deleted, or a highlight that expired), focus the card at its old index, or the last one.
2. **The order for Prev and Next.** When the Library opens a clip, it stores the ordered paths of the cards it shows (the same list, filter, search and sort, in grid order). The editor's `Prev` / `Next` open the previous / next path of that order. The first clip has `Prev` disabled, the last has `Next` disabled (no wrap). When the editor opened with no list (a hash typed by hand, a snackbar `Edit`), both are disabled. Back after some Next presses focuses the clip that is open now, not the first one.
3. **Pending work on a change.** Prev and Next leave the clip by the same rules as Esc (whatever Esc does with edits, a running save or an open rename: do the same, in the same order). Do not add a dialog.
4. **Rename by the name.** The clip name in the editor header is a button-like text: a click starts the inline rename that F2 starts today, with the same Enter, Esc and blur rules. It shows the rename affordance only by hover and focus underline (grayscale), no new icon. Its `aria-label` names the action.
5. **Keys.** PageUp = `Prev`, PageDown = `Next` in the editor. They must not fire while the user types (rename field, subtitles text, search). Add them to the Keys list of the editor (`KeysList`, the key table of the spec).
6. **Spec.** New section 24 of `design/v2/spec.md`: the rules above, the header layout, a table of new words (`Prev`, `Next`), key table rows. Update the editor header mockups in `design/v2/screens/` (through `design/v2/build.py`, which generates them) and their screenshots, so `bun run design-check` compares app and mockup.

## Acceptance (each must be able to fail)

1. A UI test (bun test, or a headless check script in `ui/scripts/`) on the mock: open `Highlights`, pick a game filter, open the 3rd card, press Esc: the list is `Highlights`, the filter is the same, the 3rd card has the focus and is in the viewport.
2. Same flow with 2 presses of `Next`, then Esc: the 5th card has the focus.
3. On the first card `Prev` is disabled, on the last `Next` is disabled; PageUp/PageDown do nothing there and do nothing while the rename field has the focus.
4. A click on the clip name opens the rename field; Enter saves the new name (the card in the Library shows it after Back).
5. `bun run check` 0 errors, `bun test`, `bun run design-check`, `bun run timeline-check`, `bun run settings-check`, `python design/v2/check.py` pass (all through `scripts/low.cmd`). The motion checks of section 23.7 still pass.

## Your files

- `ui/src/**` (not `ui/src/lib/fixtures/`), `ui/scripts/*.ts` (a new check script is allowed; add it to `ui/package.json` scripts).
- `design/v2/spec.md` (section 24, the key table, and the header lines of the editor section that change), `design/v2/build.py`, `design/v2/components.css`, `design/v2/screens/**` and `design/v2/screenshots/**` for the editor header only.

Read-only: everything else, including `crates/` (no contract change: `setTitle` and `renameClip` exist). If you need a contract change, stop and write a contract change request.

## Rules

1. COMMON.md applies. Section 3.7: synthetic data only (the user `Sam`, invented clips and games).
2. Open no window: browsers run headless. Play no sound. Run each build and test through `scripts/low.cmd`: the owner may play a game. Run no `gpu_` test. Never start or stop the owner's fn8.
3. Commit early and often on your branch (a quota limit can stop the run). Do not merge, do not push.
4. Give counts in your report, not time estimates.

## Report

Per COMMON.md section 5: what you built, the checks with counts, 2 PNG screenshots of the real app (mock mode, headless, 1280 x 800, dark): the editor header with `Prev` / `Next` and the name, and the Highlights list after Back with the focused card, as Markdown images with absolute paths. Then contract change requests and what only the owner can test.
