# WP-D10: design of Resolution, Advanced mode, GPU choice and the export queue

Lane: Fable 5.2, thinking high (omp). Depends on: design v2 (approved), the contract commit "Contract: resolution, advanced mode" on master.

## Goal

The owner said (2026-12-06): "First implement 1080p60 option resize option for higher resolution, also higher quality limits -> which should be flagged advanced mode, an export queue, optimize export speeds and add support to amd using the most cost optimized option there is."

The owner then chose:

1. Resolution: `Auto / 720p / 1080p / 1440p / 4K`, always at the highest frame rate. A larger screen scales down; fn8 never scales up.
2. Advanced mode unlocks: bigger size limits (100 MB, 500 MB, 1 GB, custom), no size limit (constant quality), manual bitrate and quality floor, and "encoding, gpu selection, and other advanced features premiere pro might implement?".
3. AMD support (the encoder status shows `h264_amf` or `av1_amf` on an AMD card).

You design the screens. The owner sees them before anyone builds them. WP-U6 builds them after the owner says yes. WP-H1 (recorder), WP-X3 (export) and WP-X4 (export queue engine) build the parts behind the screens at the same time.

## The look (the owner's words, binding)

- "a sleek black and white, modern terminal like vibes (clean sharp edges -> no rounded edges) to have a clipping library like medal, editor etc."
- "Make it more minimalist ... it's way too verboses, and also explanation can be solved with little symbols or helps symbols or whatever :) -> need to make it much more concise"
- So: grayscale only, monospace, `border-radius: 0` everywhere, labels of 1 to 3 words, no visible non-data text over 6 words, an explanation is the tooltip of a help glyph, a settings row is label + control + help glyph, secondary actions in a `...` menu.
- Lesson of WP-D8: the owner did not find a bare plus symbol. Each add or start action is a button with words.
- Advanced must not make the normal screen heavier. With Advanced off, Settings shows one new row (`Resolution`) and one switch (`Advanced`), nothing else.

## What to design

1. **Settings > Clip: `Resolution`.** A segmented control or a select with `Auto 720p 1080p 1440p 4K`. The prediction line of today (the output format for the length, the limit and the profile) follows the choice. A fixed size under the quality floor shows the low-quality state with a symbol, not a hue. A choice above the screen size shows what fn8 records (`1440p` on a 1080p screen records 1080p).
2. **`Advanced` switch** and the advanced rows, shown only while it is on. The fields are in `crates/fn8-types/src/config.rs` (`AdvancedConfig`, plus `clip.limit_bytes` above 50 MB, `capture.max_fps` up to 240, `audio.bitrate`):
   - `Size`: `Limit`, `Bitrate`, `Quality`. `Limit` adds 100 MB, 500 MB, 1 GB and a custom value to 20 MB and 50 MB. `Bitrate` shows a bitrate field. `Quality` shows a quality value 1 to 100 and says the size is not limited (help glyph).
   - `Floor` (quality floor in bits per pixel, default = codec floor).
   - `Speed`: `Fast`, `Balanced`, `Quality`.
   - `Frame rate`: 30, 60, 120, 144, 240.
   - `Audio`: the AAC bitrate.
   - `GPU`: a list of the adapters (name, vendor, the encoders it has: `AV1`, `H.264`, or `None`), default `Auto`.
   - Pick the order and grouping. Propose up to 2 more Premiere-style options only if they fit fn8 and the owner's minimal style; mark them "proposal" in the spec.
3. **Export dialog of the editor.** The targets of today plus, with Advanced on, the large limits, `Bitrate` and `Quality`, and the resolution. `Export` adds a job to the queue and returns the user to the editor.
4. **The export queue.** Where it lives (choose: a section of the library sidebar, a drawer, a status-bar item; justify in one line), and each state: empty, 1 running, running + 2 queued, done (open, copy, show in folder), failed (error text), cancelled. Cancel of a job, remove of finished jobs. A small indicator elsewhere when jobs run (count and progress). Keys for each action.
5. **Encoder status** with an AMD card (`av1_amf 1920x1080 60 fps`), a GPU without AV1 (`(no AV1)` mark), and a GPU without an encoder (error state).

## Deliver

- Mockups in `design/v2/screens/` (new files, for example `settings-advanced*.html`, `export-queue*.html`), dark and light, with screenshots, made the way of the existing mockups.
- A new section in `design/v2/spec.md`: each control, the exact config field it writes, each text, each `aria` name, the keys, the states, and the new words. List the new words at the top of the section: the owner must approve each new word.
- `python design/v2/check.py` passes (radius 0, grayscale, words rule) with your new pages.
- In your report: 4 screenshots as Markdown images with absolute paths (Settings with Advanced off, Settings with Advanced on, the export dialog with Advanced on, the queue with running + queued + done).

## Your files

- New files in `design/v2/screens/` and their screenshots
- `design/v2/spec.md` (your new section, and the Clip rows of section 7)
- `design/v2/build.py` and `design/v2/check.py`, only if your pages need it

Read-only: everything else. WP-D9 changes `design/v2/icons/**` at the same time: do not touch it.

## Read first

1. `design/v2/spec.md` (sections 3, 7, 10) and the Settings and Editor mockups in `design/v2/screens/`.
2. `crates/fn8-types/src/config.rs` and `budget.rs` (the fields and their meaning).
3. `docs/workplan/WP-D8.md` (the last design package and its lessons).
4. `ui/src/lib/screens/Settings.svelte` (the Clip section of today) and `Editor.svelte` (the export dialog of today).

## Rules

1. COMMON.md applies. Note section 3.7 (the repository is public): synthetic data only (the user `Sam`, invented clips, games that everybody knows; GPU names such as `AMD Radeon RX 7800 XT` or `NVIDIA GeForce RTX 4070` are allowed).
2. Open no window: browsers run headless.
3. Give counts in your report (pages, states, new words), not time estimates.

## Not in this package

Code in `ui/` or `crates/`. The build is WP-U6.
