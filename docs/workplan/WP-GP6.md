# WP-GP6: the editor in GPUI: the player, the timeline, the layout, the keys and the text items

Lane: Opus 5.5, thinking high (omp). Depends on: the base of the GPUI app (merged), `fn8-player` (merged). Beside you: WP-GP7 (the tab `Export`, `Keep`, `Copy`) and WP-GP8 (subtitles and speakers) build the other parts of the same screen at the same time, in their own files.

## Goal

`docs/workplan/GPUI-SCREENS.md` has the rules of each screen package. You build the frame and the heart of the editor: the picture with the player, the transport, the timeline, the layout that places each part, and the keys. The owner asked for this editor in these words: "in the editor is it possible to do more eidting, also seeing the spectograms like in fl studio to see the audio levels/activity through different audio tracks?" (chosen: waveform lanes, one for each track), and about the built one: "i want to be able to click on the whole pin, also 'split' should be able to be removed".

The player decides if the move to GPUI is good for the owner. The web view decodes on the GPU; `fn8-player` decodes on the CPU (0.6 to 1.4 CPU cores while a clip plays, `docs/research/gpui-player.md`). So: no decode and no frame while the clip is paused or the editor is hidden, and no part of the screen draws for a frame of the player except the parts that show the playhead.

## Sources

- `ui/src/lib/screens/Editor.svelte` (2,328 lines: read all of it; your parts are the script logic of the player, the edits, the keys and the layout, and the markup of the header, the picture, the transport, the tools row `Edit` and the tabs), `ui/src/lib/components/Timeline.svelte` (862 lines), `GainSlider.svelte`, `ui/src/lib/player.ts`, `ui/src/lib/audio.ts`.
- `design/v2/spec.md`: sections 6 and 13 (the editor and its version 2.1: cuts, splits, speed, crop, text items, the sound lanes), 22 (the workspace `Subtitles`: the speaker lanes of the timeline, the folds), 23 (motion), 24 (Prev, Next and the rename of the title), and section 16 for the header.
- Mockups: `design/v2/screens/editor-*.html`.
- Logic: `fn8_view::{edits, audio, waveform, editor_keys, navigation, speakers, subtitles, format, motion}`; the player `crates/fn8-player` (its `lib.rs` doc is its API).
- The rules of the web checks: `ui/scripts/timeline-check.ts`, `player-check.ts`, `nav-check.ts`, and the rules `lanes` of `design-check.ts`.
- `GPUI-KIT.md` section 3: the slots of the editor, the shared state and the owner of each value. Read it twice.

## Your files

`crates/fn8-app/src/screens/editor/mod.rs`, `screens/editor/timeline.rs`, `screens/editor/video_texts.rs`, `crates/fn8-app/tests/screens/editor.rs`.

## What to build

1. The layout (`mod.rs`): the header (Library, Prev, Next, the title and its rename, the facts, the tag, the size badge, the slot `save`, `More`), the picture box, the transport, the tools rows, the timeline, the right panel with its 2 tabs, the workspace `Subtitles` with its folds. You place the slots of the other 2 packages; you do not fill them. Keep the base code of `mod.rs` that opens, follows and leaves a clip.
2. The player: `fn8-player` in the picture box, at the size of the box (never larger than the clip). Play, pause, the seek on each move of the playhead (the newest wins), the skip of a removed part, the speed of each part (`ui/src/lib/player.ts` is the rule). The player follows the state: `playing`, the `Seek` event, and it writes the playhead.
3. The sound of the player: a `SoundSource` from the mix plan of `fn8_view::audio` (the tracks of the clip with the gain and the mute of each lane, the speed of each part, the limiter), decoded through the backend (`decode_track`). The output opens only on the first play, never in a test.
4. The timeline: the filmstrip, the trims, the cuts and the splits (a split can be removed; the whole pin takes the click), the speed parts, the text bars and the line bars, the playhead, the zoom and the scroll, the sound lanes with the waveform of each track, its gain and its mute, and the speaker lanes of the workspace (the name of a speaker is `kit::speaker_name`).
5. The text items and the crop over the picture (`video_texts.rs`): the 9:16 crop frame with its shades, the text item at the playhead with its drag, its typing and its tools.
6. The keys of the editor (`fn8_view::editor_keys`, the Keys list): bound on the screen; a key whose action is in a slot of another package is an order (`EditorOrder`).
7. Each edit is a rule of `fn8_view::edits` given to `commit`: 1 change is 1 undo step.

## Acceptance (beside `GPUI-SCREENS.md` section 5)

1. With a paused clip and no input, the window draws 0 frames and the player decodes 0 frames. With the editor left, the same.
2. While a clip plays, a part that does not show the playhead is not drawn (count the draws of 1 such part of yours).
3. A drag of the playhead of 50 moves ends on the frame of the last move.
4. Each key of the Keys list does what it does in the Svelte editor, with the focus on the screen and with the focus on a button. With the focus in a text input, a letter types.
5. Each edit of the tools row is 1 undo step; undo and redo give the edits of before and after, compared with `fn8_view::edits`.
6. Pictures: the editor with a clip (the picture area), a trim, a split and a removed part, a speed part, a text item selected, the crop, the sound lanes with 3 tracks, the workspace `Subtitles` with 2 speaker lanes.
7. Measure and report, in a hidden GPU run with a test clip from the FFmpeg of `.dev` (never a clip of the owner): the frames shown and dropped for each second and the CPU time for each second of the whole editor while a 1600 x 900 clip at 60 fps plays, at 1280 x 800 and at 2560 x 1440.

## Not your work

The tab `Export`, `Keep` and `Copy` (WP-GP7). The tab `Subtitles`, the tools row `Line` and the subtitles over the picture (WP-GP8). The player crate itself (a need there is a contract change request). No Direct3D video code.

## Notes from the last review of the base

1. A clip with no video file (each clip of the mock, so the demo and the tests): the picture box is empty, the user sees no error, and the rest of the editor works. The sound output never opens in the demo. A clip that plays in a test or a picture run is a test clip that you make with the FFmpeg of `.dev`.
2. Prev and Next follow the order of the Library that the model keeps, and a navigation from a key of yours goes through the shell as `GPUI-KIT.md` section 1 says.
3. The text over the video uses the bare look of the kit text input (`InputLook::Bare`). The rename field of the editor title is NOT the look `InputLook::Title`: that is the title of a Library card (20 px, body type, full width). The editor overrides it in `ui/src/styles/app.css` line 149 (`.editor-heading .input--title`: 28 px high, the subtitle type, at most 60 % wide). Build it with `InputLook::Bare(16.0)` in a 28 px frame of your own, and write a contract change request for a heading look of the kit.
