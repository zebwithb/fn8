# WP-MD3: clip cards play on hover, and show their status

Lane: Opus 5.5, thinking high (omp). Read `COMMON.md`, then `WP-MD.md`, then this file. This package changes only `ui/`.

## Goal

Medal plays a muted preview of a clip when the pointer rests on its card, and each card shows its status (processing, broken, unsaved edits). fn8 cards show a still frame (`Thumb.svelte` uses `<video #t=1>`) and no status. Gap ratings: S- (hover preview) and A (status marks).

## Change

1. **Hover preview.** When the pointer rests on a card for 400 ms, the thumbnail plays the clip muted, from the start, in a loop. It stops and returns to the still frame when the pointer leaves, when the window loses focus, and when another card starts. Only 1 card plays at a time. Create the playing `<video>` only on hover and release its source after the leave, so a large library loads no extra video. With `Motion` set to reduced (Settings > App), the preview does not play. Keyboard focus does not start it.
2. **Setting.** Settings > App row `Preview` (`On`, `Off`; default `On`) with a help glyph. Add the config key in the UI section of the config if the UI settings live there (`crates/fn8-types/src/config.rs`, UI section only, plus the fixtures and the TypeScript contract).
3. **Status on the card.** A monochrome mark with 1 word, in the corner of the thumbnail, from state the app already has: `Queued` and `Export 40%` (export queue), `Edited` (an edited version exists), `Broken` (the file is missing or does not play). Use symbols, fill or inversion, never a hue. No mark when the clip is plain.
4. Screen reader text for each mark.

## Your files

- `ui/**` (`ClipCard.svelte`, `Thumb.svelte`, `Library.svelte`, the App section of `Settings.svelte`, their stores and the mock). If the app has no state for `Broken`, derive it from the error event of the video element.
- `crates/fn8-types/src/config.rs` (UI section only), the fixtures and the TypeScript contract, only for the `Preview` key.

## Acceptance

- Tests (bun) for the hover timer, the single player rule, the release of the source, and the mark of each state.
- `bun run check`, `bun test`, `bun run design-check`, and screenshots of a card with each mark, dark and light.
