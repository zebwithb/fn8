# WP-D4: editor design v2.1, more editing and audio lanes

Lane: Fable 5.2, thinking high (omp). Wave 2. Depends on: WP-D3 (design v2, approved and merged).

## Goal

The owner asked: "in the editor is it possible to do more eidting, also seeing the spectograms like in fl studio to see the audio levels/activity through different audio tracks?"

Then the owner chose (2026-12-04):

1. All five edits: **cuts** (remove the boring middle, several cuts), **volume and mute for each track** (game, Discord, mic), **slow motion or speed** for a part, **crop to 9:16** for TikTok or Shorts, **text on the video**.
2. Audio lanes as **waveforms only** (not spectrograms). One lane for each track: Game, Discord, Mic. Like the lanes of an FL Studio playlist: the owner wants to see where each track is active and how loud.

The look stays the approved design v2. The owner's words for it: "a sleek black and white, modern terminal like vibes (clean sharp edges -> no rounded edges)" and "Make it more minimalist ... explanation can be solved with little symbols or helps symbols ... need to make it much more concise". On design v2: "looks good, merge". The owner accepted the size badge `18.4/20 MB` and the button `Export`. The owner rejected the first design (blue accent, rounded cards).

Product facts: the clip for Discord keeps one mixed sound track (Discord plays only the first track), so the separate tracks live in a small extra file next to the clip. Clips saved before that feature have only the mix: the editor then shows one `Mix` lane with its volume, and no per-track controls. Every export still fits the chosen target (Original, Fit 20 MB, Fit 50 MB, Custom).

## Your files

- `design/v2/screens/editor*.html` (change and add), `design/v2/components.css`, `design/v2/tokens.css` (add only, do not change existing tokens), `design/v2/build.py`, `design/v2/check.py`
- `design/v2/spec.md`: section 6 (editor) and section 10 (UI text) for the editor; add new sections if needed
- `design/v2/screenshots/editor*`, `design/v2/references.md` (add a section)

Read-only: the library, settings and first-run screens and their spec sections (approved), everything outside `design/v2/`.

## Read first

1. `design/v2/spec.md` (whole), `design/v2/screens/index.html`, the editor mockups and screenshots.
2. `docs/PLAN.md` sections 3.3 and 5.6 (trim, export, size budget).
3. `crates/fn8-export/src/lib.rs` (the export job: a list of kept segments and one target).

## Deliver

1. References first (`design/v2/references.md`, new section): look at the real editors of Medal and one or two others (for example CapCut, DaVinci Resolve cut page), and the FL Studio playlist lanes. For each: URL, what you took, what you rejected. Copy no assets.
2. Editor mockups at 1280 x 800, dark and light, synthetic data only (do not read the owner's clips):
   - the editor with 3 waveform lanes (Game, Discord, Mic) under the video timeline, each with a mute toggle and a volume control, and level readouts in dB;
   - cuts: a split at the playhead, a removed part, the kept length and the new predicted size;
   - speed: a part at 0.5x and one at 2x, shown on the timeline;
   - crop 9:16: a crop frame on the player and the output format;
   - text: one text item on the video and its time range on the timeline;
   - an old clip with one `Mix` lane;
   - the states: exporting (progress, cancel), export failed, over the limit after edits.
3. Keyboard: a shortcut for each edit (for example split, delete part, mute track), listed in the Keys list, no conflict with the existing editor keys.
4. `design/v2/spec.md`: the behavior of each new control, and each new label and tooltip (concise style).
5. The waveform look: monochrome, readable at lane height, peaks and quiet parts distinct without color, muted lane distinct by symbol or fill.

## Acceptance (fail when a limit is exceeded)

1. `python design/v2/check.py` passes with your new pages: no radius, grayscale only, contrast 4.5:1, no visible non-data text of more than 6 words, every help glyph has a hidden focus-reachable tooltip, every icon-only button has an `aria-label`, no overflow at 1280 x 800, no console error.
2. Add a check that fails when a waveform lane has no accessible name, or a mute toggle has no pressed state (`aria-pressed`). Show that it fails once on a bad input.
3. In your final report, show the 4 main editor screens as Markdown images with absolute paths: the 3 lanes, cuts with speed, crop 9:16 with text, and the old clip with one lane.

## Rules

COMMON.md applies: nothing visible or audible on the owner's desktop (headless browser only), start no sub-agents, commit only on your branch.
