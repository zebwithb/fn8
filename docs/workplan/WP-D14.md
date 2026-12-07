# WP-D14: design of the log export (Settings > App, row `Logs`)

Lane: Fable 5.2, thinking high (omp). Depends on: design v2 on master (sections up to 18). Your section is 19.

## Goal

The owner asked (2026-12-07): "another thing is a log export in case clipping doesn't work despite the buffering being on." WP-LG1 builds the engine at the same time. You design the screens. The owner sees them before WP-U10 builds them.

## The owner's choices (form, 2026-12-07, binding)

1. Where: Settings > App, a row `Logs` with `Export`. The owner also asked "where is the log file location": the row also shows where the logs are, and a button opens that folder. No tray item, no button in an error message.
2. The zip holds the recorder, app and updater logs, the settings file, PC facts, the live state (buffer, game, last F8 press) and a short summary on top.
3. Privacy: fn8 replaces the Windows user name and the PC name with `<user>` and `<pc>` in the zip. Game and app names stay. Say this in a help tooltip, not in visible text.
4. Output: the zip goes to the Downloads folder and onto the clipboard, so Ctrl+V in Discord attaches it.

## The look (the owner's words, binding)

- "a sleek black and white, modern terminal like vibes (clean sharp edges -> no rounded edges)" and "Make it more minimalist ... explanation can be solved with little symbols or helps symbols".
- Grayscale only, monospace, `border-radius: 0`, labels of 1 to 3 words, no visible non-data text over 6 words, help glyphs with tooltips, secondary actions in the `...` menu, each action a button with words (the owner did not find a bare plus symbol).

## What to design

1. The row `Logs` in Settings > App (`settings-app.html`): the folder path (shortened in the middle if long, full path in a tooltip), `Open` (the folder), `Export`, and a help glyph.
2. States: export running (short), done (snackbar: copied, the file name and size, `Show` opens the Downloads folder), failed (the reason in 1 to 3 words, `Retry`).
3. Optional, only if it fits the rules: the last F8 press and its result as one data line in the row (the engine gives it in the status). Choose and justify in one line.
4. The words, the keys (if any) and the `aria` names.

## Deliver

- Mockups in `design/v2/screens/` (dark and light, with screenshots), in the way of the existing mockups. Synthetic data only (the user `Sam`).
- A new section 19 in `design/v2/spec.md`: each control, its text, its `aria` name, the states, the command it calls (proposal; the names of WP-LG1 are correct), and a table of new words at the top for the owner.
- `python design/v2/check.py --screenshots` passes (through `scripts/low.cmd`).
- In your report: the screenshots of the row, the done snackbar and the failed state as Markdown images with absolute paths.

## Your files

- New files in `design/v2/screens/` and their screenshots, `design/v2/spec.md` (section 19, and the lines of sections 7 and 10 that it changes), `design/v2/components.css`, `design/v2/build.py`, `design/v2/check.py` only if your pages need it.

Read-only: everything else.

## Rules

1. COMMON.md applies. Section 3.7: synthetic data only.
2. Open no window: browsers run headless. Run long jobs through `scripts/low.cmd`: the owner may play.
3. Give counts in your report, not time estimates.

## Not in this package

Code in `ui/` or `crates/`.
