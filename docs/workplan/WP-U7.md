# WP-U7: build clip versions (Save, Save as new, Original) and Copy of the edited clip

Lane: Opus 5.5, thinking high (omp). Depends on: WP-D11 (design, merged with the owner's yes), WP-L2 (engine; launch after its merge).

## Goal

The owner said (2026-12-06): "also another thing is when an exported clip is made it should overwrite the clipboard original clip with the exported clip. doing ctrl c on an in flight editing clip could be possible exporting it and putting it into your clipboard. would need some kind of 'original version' and save as new functions."

WP-L2 built the engine. WP-D11 designed the screens. You build the screens on the engine.

The look (the owner's words, binding): "a sleek black and white, modern terminal like vibes (clean sharp edges -> no rounded edges)" and "Make it more minimalist ... explanation can be solved with little symbols or helps symbols". Each action is a button with words.

## The spec (binding)

`design/v2/spec.md` section 16 and the mockups of section 16 with their screenshots. If the spec and this brief differ, this brief wins: say so in your report and update the spec.

## The owner's answers (2026-12-06, binding)

1. Look and the new words (`Save`, `Save as new`, `Original`, `Saved`, `Source`, `Quick cut`, `New`, `Copy queued`, the pencil): yes.
2. `Save` does NOT copy. The clipboard changes only by the swap rule (it holds this clip's original) or by Ctrl+C / `Copy`.
3. Today's `Save copy` (the instant keyframe cut): the owner answered "keep". Integrator reading: it stays a visible button in the export panel, as today, named `Quick cut` (the word the owner approved), with no key (Ctrl+S is now `Save`). If the panel has no room, say so with a measurement instead of moving it into the menu. Update section 16 to this.
4. `Fit` on a library card does a `Save` with the Fit target: the result stays 1 card (the proposal of section 16, now part of the design). A Fit of several selected cards does one Save per card.

## Decisions of the integrator (binding)

1. Use the engine of WP-L2 as merged (its report names the final commands). No second way to export stays: the editor's old `Export` flow goes away.
2. `ui/scripts/design-check.ts` gets the versions rule and the new `buttonNames` that WP-D11's report names. `check.py` permits `Save as new` as the one button with 3 words.
3. The mock backend uses the engine's model (WP-L2 built it), so the headless checks test real logic.

## Your files

- `ui/**`
- `crates/fn8-ui/**`: only for wiring that the screens need and WP-L2 did not give (say each change).
- `design/v2/**` (section 16, the mockups and screenshots it changes, `check.py`)
- `Cargo.lock`

Read-only: everything else.

## Acceptance (each check fails when its limit is exceeded)

1. The mock has each state of the section 16 mockups. `bun run design-check` renders each next to its mockup, dark and light, 0 problems.
2. A new headless check `bun run versions-check`: Save on unsaved edits gives one card with the pencil and does not change the mock clipboard; with the original on the mock clipboard, Save swaps it; Ctrl+C on unsaved edits shows `Copy queued`, then the clipboard holds the edited version; `Original` removes the pencil and keeps the edits; `Save as new` gives a second card; `Quick cut` works as `Save copy` did; `Fit` on a card gives no second card.
3. `bun run queue-check`, `settings-check`, `timeline-check`, `games-check` still pass.
4. Through `scripts/low.cmd`: `cargo fmt --all --check`; `cargo clippy -p fn8-ui --all-targets -- -D warnings`; `cargo test -p fn8-ui`; in `ui/`: `bun run check`, `bun test`; `python design/v2/check.py`.
5. In your report: 4 pictures of the BUILT screens (editor with unsaved edits, editor saved, library card with the pencil, Copy queued) as Markdown images with absolute paths, and what only the owner can test in the real window.

## Rules

1. COMMON.md applies, in full (2.9 `scripts/low.cmd`, 2.10 no D3D11 GPU runs, 3.7 public repository: synthetic data, the user `Sam`).
2. Never write the owner's real clipboard or touch the owner's real library in a test. Never start, stop or change the installed `fn8.exe` or `fn8-ui.exe`. Open no window.
3. Give counts in your report, not time estimates.

## Not in this package

More than one edited version per clip, a release.
