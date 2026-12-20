# WP-GP8: the editor in GPUI: the subtitles and the speakers

Lane: Opus 5.5, thinking high (omp). Depends on: the base of the GPUI app (merged). Beside you: WP-GP6 builds the layout, the player and the timeline of the same screen, and WP-GP7 the tab `Export`, each in its own files.

## Goal

`docs/workplan/GPUI-SCREENS.md` has the rules of each screen package. You build the subtitles of the editor. The owner asked: "asr speech transcription locally hosted customisable subtitles", and later: "the subtitles track must include editing for multiple speakers. discord may have more than one ... up to 5 or 6 ... -> and own subs ... optimize the 'workspace'".

What the owner chose: the subtitles are burned into the export; the voices are the microphone and Discord, never the game; the looks `Line` and `Word pop`, chosen for each clip; the user edits the words and the times, the size S, M, L and the position by a drag, the text color and the highlight color, the font; the owner is speaker 1 (`You`), the Discord voices are `Speaker 2` to `7`, each can get a name; a color for each speaker, a speaker can be hidden, 2 lines stacked, no name in front of a line; the keys 1 to 7 move a line to a speaker. About the colors: "the colours should have a color wheel option": each color control has a `Wheel` popover. The window stays gray: the hue shows only in the wheel, in a color swatch and in the preview over the video.

## Sources

- `ui/src/lib/components/SubtitlesPanel.svelte` (631 lines), `VideoSubs.svelte`, `ColorControl.svelte`, `ColorWheel.svelte`, `SpeakerName.svelte`; `ui/src/lib/screens/Editor.svelte` (read all of it; your parts are the script logic of the subtitles, the transcript, the speakers, the jobs `subtitles` and `split_voices`, the font list, and the markup of the tab `Subtitles`, of the tools row `Line` and of the subtitles over the picture).
- `design/v2/spec.md`: sections 18 (subtitles: read all of it) and 22 (several speakers: read all of it), 23 (motion).
- Mockups: the editor mockups of `design/v2/screens` with `subtitles` or `speakers` in their name.
- Logic: `fn8_view::{subtitles, speakers, wheel, format}`, `fn8_types::edit`, the speaker commands of `fn8-ui` (`edit_speakers`, `split_voices`, the voices).
- The rules `subtitles` of `ui/scripts/design-check.ts`.
- `GPUI-KIT.md` section 3: the slots, the shared state, and rule 4 (the hold of the store while a job writes its lines).

## Your files

`crates/fn8-app/src/screens/editor/subtitles.rs`, `screens/editor/speakers.rs`, `screens/editor/video_subs.rs`, `crates/fn8-app/src/kit/wheel.rs`, `crates/fn8-app/tests/screens/editor_subtitles.rs`.

## What to build

1. The tab `Subtitles` (`subtitles.rs`): the states with no model, with a download, with no lines (`Start`), with a job that runs (its 2 steps), with lines. The list of the lines with its filter, the selected line, the typing of a line with its words and times, the style (the look, the size, the colors, the font list with its preview), the current speaker with its name (`kit::speaker_name`), its color, its `More` menu (`Rename`, `Hide`, `Show only`, `Merge into`) and the voices that fn8 remembers.
2. The tools row `Line` of the workspace (`speakers.rs`): the actions of a line and the cells 1 to 7.
3. The subtitles over the picture (`video_subs.rs`): the lines at the playhead as the export draws them (`fn8_view::subtitles` gives the pieces, the 2 stacked lines and the highlight of `Word pop`), with the previewed font; a click selects, a double click types and opens the tab, a drag moves the position. It follows the playhead: it is 1 of the parts that draw while a clip plays, and it draws only when the shown text changes.
4. The color wheel (`kit/wheel.rs`): the `Wheel` popover of a color control (24 hues in 6 rings and white, the arrows, the hex field), from `fn8_view::wheel`. It is the 1 control of the window with a hue: declare its area for the look checks.
5. The jobs: `Start` and `Split voices` store the edits first, then start their job; when a job wrote its lines, hold the store, read the transcript and the stored edits, commit the lines, end the hold. A failed split shows `Not split`.
6. The orders of the keys: `SplitLine`, `JoinLine`, `HideSpeaker { only }`, `MoveLine(n)`.
7. Each edit is a rule of `fn8_view::subtitles` or `fn8_view::speakers` given to `commit`: 1 change is 1 undo step, and undo keeps the selected line.

## Acceptance (beside `GPUI-SCREENS.md` section 5)

1. Each fixture case of the engine that `fn8_view::speakers` and `fn8_view::subtitles` test gives the same edits through your controls for 5 cases of your choice (a move of lines, a new speaker, a merge, a split of a line, a rename).
2. A job that ends while an edit waits for its store: the lines of the job are in the edits afterward, and the older edits did not replace them.
3. While a clip plays and the shown line does not change, `video_subs` is not drawn again.
4. The window has no hue outside the declared areas (the wheel, the swatches, the preview over the video): the look checks pass with the wheel open.
5. The name of a speaker: Enter starts the typing, Enter ends it, Esc ends it with no change, 24 characters at most, a voice of the list takes the name.
6. Pictures: the tab in each state of item 1, a line in its typing, the style with the font list open, the wheel open, the speaker `More` menu, the workspace with the tools row `Line`, the subtitles over the picture in `Line` and in `Word pop` with 2 speakers.

## Not your work

The speaker lanes of the timeline and the layout (WP-GP6). Settings > Subtitles with the models (WP-GP11). The speech engine.
