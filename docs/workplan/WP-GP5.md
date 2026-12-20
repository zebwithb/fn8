# WP-GP5: the Library screen in GPUI

Lane: Opus 5.5, thinking high (omp). Depends on: the base of the GPUI app (merged). Beside you: 8 other screen packages, each in its own files.

## Goal

`docs/workplan/GPUI-SCREENS.md` has the rules of each screen package. You build the Library: the screen that the owner sees first and most. It is the clip library "like medal" of the owner's first words, and it often stays open beside a game. The Tauri app costs 8 processes and 339 MB for it. Yours shows 500 clips, scrolls with no stutter at 2560 x 1440, and draws nothing while nothing changes.

## Sources

- `ui/src/lib/screens/Library.svelte` (998 lines), `ui/src/lib/components/ClipCard.svelte`, `Thumb.svelte`, `Highlight.svelte`, `ListTabs.svelte`.
- `design/v2/spec.md`: sections 5 (Library), 16 (clip versions: the card of a clip with an edited version, `Fit`, the pencil), 20 (Highlights: the list tabs, the cap, keep, the bars), 23 (motion), 24 (the return from the editor to the card), and the parts of 15 and 18 about the marks of a card.
- Mockups: `design/v2/screens/library-*.html`.
- Logic: `fn8_view::{format, card_marks, card_preview, thumbs, navigation, exports, highlights, disk, versions, buffer, update_check, motion}`.
- The rules that the web checks enforce, as a list of what must hold: `ui/scripts/design-check.ts`, `thumbs-check.ts`, `preview-check.ts`, `nav-check.ts`, `versions-check.ts`.

## Your files

`crates/fn8-app/src/screens/library/*`, `crates/fn8-app/src/kit/card.rs`, `crates/fn8-app/tests/screens/library.rs`.

## What to build

1. The grid: the cards in groups by day with their headers, on `kit::VirtualGrid` with sections and its picture cache; the list tabs `Clips` and `Highlights`; the search, the filter and the sort; the empty states of each list.
2. The card (`kit/card.rs`): the thumbnail (a picture area), the length, the size badge, the status mark (`fn8_view::card_marks`), the star, the `...` menu, the selection box, the inline rename of the title, the highlight labels. Each state of `ClipCard.svelte`.
3. The hover preview of a card (`fn8_view::card_preview`): with `fn8-player` (`GPUI-KIT.md` section 6.1). It starts after the delay of the rule, plays muted, and ends when the pointer leaves, the card scrolls away or the user leaves the screen. Only 1 preview at a time, and its frames leave the GPU when it ends.
4. Selection and the keys of the screen: click, Ctrl and Shift click, Ctrl+A, the arrows over the grid (with `columns()` and `scroll_to`), Enter, F, Del with its undo snackbar, Ctrl+C, F2, `/`, and each other key of the Keys list of the Svelte screen.
5. The actions of a card and of a selection: open in the editor, copy, the drag to another program (the call of the model, never a real drag in a test), favorite, rename, delete and undo, open the folder, `Fit`, `Original`, keep and the other Highlights actions.
6. The bars above the grid: the update bar, the disk bar, the lost bar, the cap meter, the info bars of the recorder (each from the kit), in the order and with the rules of the Svelte screen.
7. The status bar data of the screen (the count, the storage, the clip folder as a button), and the return from the editor: the card of the clip that was open has the focus and is in view.
8. What the screen follows: a saved clip, a saved highlight, the queue, a thumbnail that arrives later, a change of the library.

## Acceptance (beside `GPUI-SCREENS.md` section 5)

1. 500 mock clips: the grid builds only the rows in view (count the built cards), and after a scroll and no more input the window draws 0 frames.
2. A thumbnail that arrives later shows on its card with no other input.
3. The preview: it starts, it is the only one, and after it ends no frame is drawn and its picture left the cache.
4. The return from the editor puts the focus on the card of that clip, also when the card was out of view.
5. Pictures: the list `Clips` with cards, a selection of 3 cards, the open `...` menu, the rename of a title, the empty list, the list `Highlights` with its cap meter, a card with each status mark.

## Not your work

The editor, the queue popup (`shell/queue.rs`), the top bar and the status bar themselves, the morph between the Library and the editor (no part of the wave).
