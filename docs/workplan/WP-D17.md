# WP-D17: design of subtitles with several speakers and the `Subtitles` workspace of the editor

Lane: Fable 5.2, thinking high (omp). Depends on: design v2 on master (section 18 subtitles, built; sections up to 21). Your section is 22. WP-SB3 measures the speaker split at the same time.

## Goal

The owner said (2026-12-07): "the subtitles track must include editing for multiple speakers. discord may have more than one (edge case in parties), up to 5 or 6 (considering overwatch) -> and own subs. the UI might get messy, so it would be useful if we optimize the 'workspace'".

Facts: fn8 records Discord as ONE mixed track, the mic as its own track. fn8 splits the Discord voices by voice on the PC (WP-SB3 measures how well). Discord names are not readable. So the maximum is the owner plus 5 or 6 Discord speakers: 7 speakers.

## The owner's choices (form, 2026-12-07, binding)

1. Split: automatic voice split, then the owner fixes wrong lines by hand.
2. Names: `Speaker 1, 2, ...`, renamable; fn8 remembers a voice so the name comes back in the next clip (voice prints stay on this PC). The owner's own lines come from the mic track: design how they show (for example `You` or the owner's name, renamable).
3. On the video: a text color per speaker (each changeable), hide a speaker (for example only the owner's own lines), and 2 lines stacked when 2 people talk at once (today the second line waits, section 18.3 rule 1). NO name before the line.
4. Workspace, all 4 chosen:
   - A `Subtitles` workspace: the timeline shows the speaker lanes; the video and sound lanes fold to one thin row.
   - One lane per speaker; speakers with no lines are hidden.
   - Fold or unfold any lane; fn8 remembers the layout.
   - The line list filters by speaker, and keys move a line to another speaker (1 to 7).
5. This replaces "no speaker labels" of 2026-12-06 (section 18.20).

## The look (the owner's words, binding)

- "a sleek black and white, modern terminal like vibes (clean sharp edges -> no rounded edges)" and "Make it more minimalist ... explanation can be solved with little symbols or helps symbols".
- Grayscale only in the UI, monospace, `border-radius: 0`, labels of 1 to 3 words, no visible non-data text over 6 words, help glyphs with tooltips, secondary actions in the `...` menu, each action a button with words. Speaker colors are video content: only swatches and the video preview show hue (the exemption of section 18.17). In the UI a speaker is told apart by its number, its name and a monochrome mark, not by hue.

## What to design

1. The `Subtitles` workspace of the editor at 1280 x 800 with 7 speakers: how the user enters and leaves it (key, tab of section 18.4), what folds, the speaker lanes (name, number key, hide toggle, fold), and the same screen with 2 and with 1 speaker. It must stay calm with 7 lanes: measure the heights.
2. Speakers: rename (inline), merge 2 speakers into 1 (the split found one voice twice), split a wrong line to another speaker (keys 1 to 7, drag a bar to another lane), hide a speaker on the video, the color of each speaker (default palette of 7 that reads on game video, changeable).
3. Voice memory: how a remembered name shows (a mark that says "recognized"), how the user says "this is not Sam", and where the user deletes stored voices (Settings > Subtitles).
4. Stacked lines on the video: 2 lines at once, the order, the position rules with `Line` and `Word pop`.
5. States: split running, split found 1 speaker, more than 7 found (the rule), an old clip with only `Mix` (one track: the split runs on it, the owner's voice is a speaker too), no Discord track.
6. Update section 18 where this changes it (18.3 rule 1, 18.20) and say so.

## Deliver

- Mockups in `design/v2/screens/` (dark and light, with screenshots), in the way of the existing mockups. Synthetic data only (the user `Sam`, invented friends and lines).
- A new section 22 in `design/v2/spec.md`: each control, key, text, `aria` name, states, the data it changes (proposal; the names of the engine package are correct), a table of new words at the top, and questions for the owner as multiple choice at the end.
- `python design/v2/check.py --screenshots` passes (through `scripts/low.cmd`).
- In your report: screenshots of the workspace with 7 speakers, with 2 speakers, a speaker rename, and stacked lines on the video, as Markdown images with absolute paths.

## Your files

- New files in `design/v2/screens/` and their screenshots, `design/v2/spec.md` (section 22, and the lines of sections 6, 18 and 10 that it changes), `design/v2/components.css`, `design/v2/build.py`, `design/v2/check.py` only if your pages need it.

Read-only: everything else.

## Rules

1. COMMON.md applies. Section 3.7: synthetic data only.
2. Open no window: browsers run headless. Run long jobs through `scripts/low.cmd`: the owner may play.
3. Give counts in your report, not time estimates.

## Not in this package

Code in `ui/` or `crates/`. The choice of the diarization model (WP-SB3).
