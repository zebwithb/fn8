# WP-U2F: editor timeline fixes (playhead grab, remove a split)

Lane: Opus 5.5, thinking low (omp). Wave 2. Depends on: WP-X1 (merged: splits and cuts in the editor).

## Goal

The owner tested the editor in the real app and asked (2026-12-04), with a screenshot of the timeline (not in the repository):

- "i want to be able to click on the whole pin": today only the small square at the top of the playhead reacts. The whole playhead (the square and the full vertical line through the ruler and the thumbnail strip) must be grabbable and draggable.
- "'split' should be able to be removed": a split (the dashed vertical line) cannot be undone today.

The look stays design v2, which the owner approved: black and white only, square corners, few words (labels of 1 to 3 words, explanations in a `?` tooltip), symbols instead of text where possible. See `design/v2/spec.md`.

## Your files

- `ui/**`, except the files of WP-A5 below

Read-only: everything else, also `design/**`. WP-A5 (microphone choice) works at the same time and owns `ui/src/lib/screens/Settings.svelte`, `ui/src/lib/backend.ts`, `ui/src/lib/mock.ts`, `ui/src/lib/types.ts` and `ui/src/lib/fixtures/**`: do not edit those.

## Deliver

1. **Playhead:** a pointer down anywhere on the playhead (the square and the whole line, with a hit area at least 9 px wide over the full height of the ruler and the thumbnail strip) starts a drag that moves the playhead and seeks the video. The cursor shows it can be dragged. A click on the ruler or the strip still seeks. Dragging the playhead never moves the start or end handles.
2. **Remove a split, 3 ways:**
   - each split line shows a small square `✕` handle at its top on hover and on keyboard focus; a click removes the split;
   - each split line is focusable (a button with an `aria-label` such as `Remove split 0:10.3`); `Delete` or `Backspace` removes the focused split;
   - when the playhead is on a split (within 1 frame), the `Split S` button reads `Join S`, and `S` removes that split.
3. **Join rule:** removing a split joins its two parts. The joined part is removed only if both parts were removed; otherwise it is kept. The export segments and the predicted size update at once.
4. The Keys list shows the new keys.

## Rules

COMMON.md applies. Do not start the Tauri window. Check in `bun run dev:mock` with a headless browser only.

## Acceptance (fail when a limit is exceeded)

1. `bun test` has tests for: the join rule (kept + kept, kept + removed, removed + removed), `S` on a split joins, `Delete` on a focused split joins, the segments after a join.
2. A headless-browser test drags the playhead by its line (not the square) from 0:05 to 0:10 and checks the playhead time within 1 frame, and checks that the start and end handles did not move.
3. `bun run check`, `bun run build`, `bun test` and `bun run design-check` pass. The design check covers a new state with a split handle visible.
4. In the final report, show one screenshot of the timeline with a split handle visible (Markdown image, absolute path).
