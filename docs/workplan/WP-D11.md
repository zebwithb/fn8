# WP-D11: design of clip versions (Save, Original, Save as new) and Copy of the edited clip

Lane: Fable 5.2, thinking high (omp). Depends on: design v2 with section 15 (approved, on master).

## Goal

The owner said (2026-12-06): "also another thing is when an exported clip is made it should overwrite the clipboard original clip with the exported clip. doing ctrl c on an in flight editing clip could be possible exporting it and putting it into your clipboard. would need some kind of 'original version' and save as new functions."

WP-L2 builds the engine at the same time. You design the screens. The owner sees them before WP-U7 builds them.

## The model (binding, the same text as WP-L2)

1. One clip, two files: the original (what F8 saved, never changed) and at most one edited version (a render of the clip's edits). The library shows ONE card. Card, size badge, Copy, drag-out and player use the current version: the edited version when it exists, else the original.
2. The editor always edits from the original with the stored edits. The edited version is only a render.
3. **Save** (the new default of the editor's export): render the edits into the clip's edited version. It replaces an older edited version.
4. **Save as new:** a new separate clip (today's `Export`).
5. **Original:** back to the original. The edited version is deleted, the edits stay, so Save works again.
6. When a Save ends and the clipboard holds the original of that clip, fn8 replaces it with the edited version.
7. **Ctrl+C / Copy** in the editor copies the clip as it is now: at once when nothing changed since the last Save, else it adds a Save job with a copy (the queue of section 15 shows it) and the clipboard gets the result.

## The look (the owner's words, binding)

- "a sleek black and white, modern terminal like vibes (clean sharp edges -> no rounded edges)" and "Make it more minimalist ... explanation can be solved with little symbols or helps symbols".
- Grayscale only, monospace, `border-radius: 0`, labels of 1 to 3 words, no visible non-data text over 6 words, explanations in help-glyph tooltips, secondary actions in the `...` menu. Each action is a button with words (the owner did not find a bare plus symbol).

## What to design

1. **Editor:** where `Save`, `Save as new` and `Original` live (for example `Save` as the primary button with `Ctrl+S`, `Save as new` and `Original` in the `...` menu, or a split button; choose and justify in one line). Today the panel has `Export` (Ctrl+Enter) and `Save copy` (Ctrl+S, the instant keyframe copy): resolve the names and keys so each key has one meaning, and say what happens to `Save copy`.
2. **States of the editor:** no edits; edits not saved; saved and unchanged; a Save job running or queued; the clip is the original again. The header `Copy` button shows which version it copies, and its state while a Copy waits for its job.
3. **Library card:** a small monochrome mark for a clip with an edited version (symbol, not hue); the `...` menu has `Original` and `Save as new` where it makes sense.
4. **Snackbars:** Save done (copied or not), Copy waiting, Original (with the size it gives back).
5. **Queue:** a Save job and a Save-as-new job are told apart (target text or a mark).

## Deliver

- Mockups in `design/v2/screens/` (new files, dark and light, with screenshots), in the way of the existing mockups, and the mock data of section 15.
- A new section 16 in `design/v2/spec.md`: each control, its key, its text, its `aria` name, the states, the command it calls (names from WP-L2's brief), and a table of new words at the top for the owner.
- `python design/v2/check.py` passes with the new pages.
- In your report: 4 screenshots as Markdown images with absolute paths (editor with unsaved edits, editor saved, library card with an edited version, Copy waiting for its job).

## Your files

- New files in `design/v2/screens/` and their screenshots, `design/v2/spec.md` (section 16, and the lines of sections 6 and 15 that it changes), `design/v2/components.css`, `design/v2/build.py`, `design/v2/check.py` only if your pages need it.

Read-only: everything else.

## Rules

1. COMMON.md applies. Section 3.7: synthetic data only (the user `Sam`, invented clips, games that everybody knows).
2. Open no window: browsers run headless. Run long jobs through `scripts/low.cmd`: the owner may play.
3. Give counts in your report, not time estimates.

## Not in this package

Code in `ui/` or `crates/`.
