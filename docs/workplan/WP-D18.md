# WP-D18: design of a microphone level bar in Settings > Audio

Lane: Opus 5.5, thinking high (omp). Depends on: design v2 on master (sections up to 24, and section 10: the rows `Microphone` and `Mic device` of Settings > Audio). Your section is 25.

## Goal

The owner's clips of 1 session had a `Mic` track with only zeros: the microphone stream stopped, and fn8 did not see it (fixed in WP-A9: fn8 now opens the microphone again). The owner then said (2026-12-11): "also would like to add a mic check", and chose in a form: "A level bar in Settings > Audio that moves when you speak". The owner did NOT choose: a warning in the app when the mic gives no sound, a line in PC check, a test recording.

So the owner wants to see, in Settings > Audio, that the microphone works: a bar that moves with the voice.

## What is known

1. The rows today (section 10): `Microphone` (a switch, `audio.microphone`) and `Mic device` (a select, `audio.microphone_device`, with `Missing` when the saved device is gone).
2. The tooltip of `Microphone` says: `Adds the microphone, which fn8 opens only while the buffer is on.` A bar needs sound from the microphone. Two ways exist, and the design must choose one and say why, or give both as a question for the owner:
   1. The recorder already reads the microphone while the buffer is on. It can send the level to the app (a new field of the status, about 10 times each second). With the buffer off, the bar shows a state, for example `Buffer off`, and stays still.
   2. The app opens the microphone itself while Settings > Audio is visible, also with the buffer off. Then the tooltip of `Microphone` changes, and Windows shows its microphone mark during that time.
3. Since WP-A9 the recorder knows these states of the microphone: open with sound, open with only silent packets (muted, for 10 s or more), no packets (it opens the microphone again), and the device does not open. The bar can show them.
4. The bar follows the device of `Mic device`. A change of the device changes the bar.

## What to design

1. The bar in the row of `Mic device` or in a row of its own under it: its look at silence, at speech, at a loud sound near clipping, and in each state of point 3 and with `Microphone` off.
2. The words: each state word (1 to 3 words) and each tooltip.
3. The motion: how fast the bar rises and falls, and a peak mark if you add one. Section 23 (motion) applies.
4. Keyboard and screen reader: the bar is not a control. Give its `aria` role and how a screen reader hears it (no flood of updates).
5. Questions for the owner as multiple choice at the end, with your recommendation first: at least the choice between way 1 and way 2 of point 2.

## The look (the owner's words, binding)

- "a sleek black and white, modern terminal like vibes (clean sharp edges -> no rounded edges)".
- Grayscale only (no accent hue), monospace type, grid, text-first controls with keyboard hints, modern, not retro.
- "Make it more minimalist ... it's way too verboses, and also explanation can be solved with little symbols or helps symbols or whatever :) -> need to make it much more concise": labels of 1 to 3 words, no explanatory sentences on the screen, a help glyph with a tooltip.
- `border-radius: 0` on each element. A loud level near clipping differs by fill, symbol or inversion, never by hue.
- The owner wants to see screens before anyone builds them.

## Deliver

- Mockups in `design/v2/screens/` (dark and light, with screenshots), in the way of the existing mockups: Settings > Audio with the bar at silence, at speech, at a loud peak, muted, no device, buffer off (or the app reads the microphone, for way 2), and `Microphone` off. Synthetic data only (the user `Sam`, invented device names).
- A new section 25 in `design/v2/spec.md`: each element, text, `aria` name, state, the data it needs (a proposal for the status field or the request of the app), a table of new words at the top, and the questions for the owner at the end. Change the lines of section 10 that the bar changes.
- `python design/v2/check.py --screenshots` passes (through `scripts/low.cmd`).
- In your report: the screenshots of each state, as Markdown images with absolute paths.

## Your files

- New files in `design/v2/screens/` and their screenshots, `design/v2/spec.md` (section 25, and the lines of section 10 that it changes), `design/v2/components.css`, `design/v2/build.py`, `design/v2/check.py` only if your pages need it.

Read-only: everything else.

## Rules

1. COMMON.md applies. Section 3.7: synthetic data only. Never open a microphone.
2. Open no window: browsers run headless. Play no sound. Run long jobs through `scripts/low.cmd`: the owner may play.
3. Give counts in your report, not time estimates.

## Not in this package

Code in `ui/` or `crates/`. The status field or the request (an engine package after the owner's yes).
