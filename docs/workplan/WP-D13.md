# WP-D13: design of subtitles (local speech to text, burned into the export)

Lane: Fable 5.2, thinking high (omp). Depends on: design v2 with sections 15 and 16 (on master). WP-D12 (section 17) may run at the same time: your section is 18.

## Goal

The owner asked (2026-12-06): "asr speech transcription locally hosted customisable subtitles". fn8 makes subtitles from the clip's voice tracks on this PC and burns them into the export (Discord shows no soft subtitles). WP-SB1 measures 2 speech models at the same time. You design the screens. The owner sees them before a UI package builds them.

## The owner's choices (form, 2026-12-06, binding)

1. Voices: the **mic** and **Discord** tracks. No game voice lines. **No speaker labels.**
2. When: **both**. A `Subtitles` action in the editor, and a setting for automatic subtitles after each save (**default off**; it runs only when idle, never while a game records).
3. Look: **both styles, chosen per clip**:
   - Line: 1 to 2 lines at the bottom.
   - Word pop: 1 to 3 big words, the current word highlighted (TikTok style).
4. Custom controls: **edit words and times**, **size S/M/L and position (drag)**, **text and highlight color** (the fn8 UI stays gray), **font choice** (Windows fonts).
5. No `.srt` file.
6. Model: **download on first use** (about 0.6 GB, SHA-256 checked). Before that, the subtitle action must show the download state: not downloaded, downloading with progress, failed, ready.

## Facts to build on

- The export already draws text items with DirectWrite: Cascadia Mono Bold, white, black edge (`crates/fn8-export/src/text.rs`, spec section 6.12). The default subtitle look uses the same font and edge.
- Clips with separate tracks have `Mic` and `Discord` lanes (section 6.13). An old clip has one `Mix` lane (section 6.14): it has no separate voice tracks. Design that state (for example: subtitles from the `Mix`, with game sound in it, marked as such).
- Subtitles live on the timeline like the other lanes (FL Studio playlist style, the owner's choice for the editor).

## The look (the owner's words, binding)

- "a sleek black and white, modern terminal like vibes (clean sharp edges -> no rounded edges)" and "Make it more minimalist ... explanation can be solved with little symbols or helps symbols".
- Grayscale only, monospace, `border-radius: 0`, labels of 1 to 3 words, no visible non-data text over 6 words, explanations in help-glyph tooltips, secondary actions in the `...` menu. Each action is a button with words (the owner did not find a bare plus symbol).
- Color exception: the subtitle colors are video content, not UI. Only the color swatches and the video preview may show hue. If `check.py` fails on them, add one exact exemption for the swatch element and say so in your report.

## What to design

1. **Editor:** where `Subtitles` starts, the state while it runs (download first if needed, then transcribe), and the subtitle lane on the timeline with one block per line.
2. **Edit:** change the text of a line, split and join lines, move the start and end of a line, delete a line. Keys for each.
3. **Style panel:** `Line` or `Word pop`, size S/M/L, drag on the video for position, text color, highlight color (Word pop), font. Default values for each.
4. **Settings:** the automatic subtitle switch (default off), the model state (size on disk, `Remove` to give the space back), the language (`Auto` first).
5. **States:** no model, download running, download failed, transcribing, no speech found, done, old clip with only `Mix`.
6. **Export:** the subtitles are part of the edits. Say how the predicted size and the queue (section 15) show them, if at all.

## Deliver

- Mockups in `design/v2/screens/` (new files, dark and light, with screenshots), in the way of the existing mockups. Invented subtitle text only.
- A new section 18 in `design/v2/spec.md`: each control, its key, its text, its `aria` name, the states, the data each control changes, and a table of new words at the top for the owner.
- `python design/v2/check.py` passes with the new pages (through `scripts/low.cmd`).
- In your report: 4 screenshots as Markdown images with absolute paths (editor with the subtitle lane and Line style, Word pop with the style panel, a line in edit, the download state).

## Your files

- New files in `design/v2/screens/` and their screenshots, `design/v2/spec.md` (section 18, and the lines of sections 6, 7 and 10 that it changes), `design/v2/components.css`, `design/v2/build.py`, `design/v2/check.py` only if your pages need it.

Read-only: everything else.

## Rules

1. COMMON.md applies. Section 3.7: synthetic data only (the user `Sam`, invented clips, games that everybody knows).
2. Open no window: browsers run headless. Run long jobs through `scripts/low.cmd`: the owner may play.
3. Give counts in your report, not time estimates.

## Not in this package

Code in `ui/` or `crates/`. The choice of the speech model (WP-SB1).
