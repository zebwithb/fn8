# WP-D16: design of the PC check, the buffer health and the tray menu

Lane: Fable 5.2, thinking high (omp). Depends on: design v2 on master (sections up to 20). Your section is 21. WP-R3 and WP-PC1 build the engines at the same time.

## Goal

The owner said (2026-12-07): "making sure that the PC that function 8 is running on ensures that every software that is running or might be conflicting is informed to the user in some parts. So I can also check why my version is running and why my friend's one is not running well. Turning the buffer on and off also sometimes works, sometimes doesn't".

And in a form: "It's just that the clipping is failing, I think we need to make sure that it is running. So maybe having some checks on that or validation ... Best would be to just have the tray icon open up the UI and that they're perfectly synced together ... right now the menu on the tray icon is like incredibly wide. I don't know why the title can only just be function eight".

## The owner's choices (form, 2026-12-07, binding)

1. The PC check looks for 5 groups: other recorders (NVIDIA Instant Replay, Medal, Outplayed, OBS, Steam, Xbox Game Bar); F8 taken by another app or a game that runs as administrator; overlays and audio mixers (Discord overlay, RivaTuner/Afterburner, Sonar, Voicemeeter); PC state (GPU driver age, encoder, disk space, fullscreen mode, power plan); anti-cheat (information only).
2. Where: Settings (a section `PC check` with a list and `Run`), the first run, and the log export summary (engine only, no screen). NOT a warning mark in the top bar (the owner did not choose it).
3. When: at the start of the app and when a game starts.
4. The tray menu (WP-R3 builds it): title `fn8` only, `Open fn8`, `Buffer` `Off` / `Auto` / `On` in sync with the window, `Settings` opens the window (not a file), `Restart`, `Exit`.

## The look (the owner's words, binding)

- "a sleek black and white, modern terminal like vibes (clean sharp edges -> no rounded edges)" and "Make it more minimalist ... explanation can be solved with little symbols or helps symbols".
- Grayscale only, monospace, `border-radius: 0`, labels of 1 to 3 words, no visible non-data text over 6 words, help glyphs with tooltips, secondary actions in the `...` menu, each action a button with words. Levels (blocks, may affect, info) differ by symbol, fill or inversion, not by hue.

## What to design

1. **Settings > `PC check`:** the list of findings (level symbol, name, a short detail, a fix in a tooltip or an action), `Run`, the time of the last run, the empty state ("nothing found"), a run in progress.
2. **First run:** where the PC check shows (a step, or a line on an existing step), and what a `blocks` finding does there.
3. **Buffer health:** WP-R3 adds a watchdog (no video for 5 s: one restart, then Error with a reason). Design how the top bar and the tray tooltip show "buffer on but not recording" and the restart. Reuse the states of section 17 (`Auto`, `On`, `Off`) and section 9 (states with no color).
4. **Tray menu:** the exact items, words and order for section 4 (a picture of the native menu is enough; it uses the Windows menu, not the web view). Keep the line of section 20.9 (Highlights).

## Deliver

- Mockups in `design/v2/screens/` (dark and light, with screenshots), in the way of the existing mockups. Synthetic data only (the user `Sam`, programs that everybody knows).
- A new section 21 in `design/v2/spec.md`: each control, text, `aria` name, the states, the data it shows (proposal; the names of WP-R3 and WP-PC1 are correct), and a table of new words at the top for the owner. Questions for the owner at the end, as multiple choice.
- `python design/v2/check.py --screenshots` passes (through `scripts/low.cmd`).
- In your report: screenshots of the PC check list with findings, the empty state, the first run, and the health state, as Markdown images with absolute paths.

## Your files

- New files in `design/v2/screens/` and their screenshots, `design/v2/spec.md` (section 21, and the lines of sections 4, 7, 8 and 10 that it changes), `design/v2/components.css`, `design/v2/build.py`, `design/v2/check.py` only if your pages need it.

Read-only: everything else.

## Rules

1. COMMON.md applies. Section 3.7: synthetic data only.
2. Open no window: browsers run headless. Run long jobs through `scripts/low.cmd`: the owner may play.
3. Give counts in your report, not time estimates.

## Not in this package

Code in `ui/` or `crates/`.
