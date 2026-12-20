# WP-GP21: the second round of the editor: the player, the timeline, the text items and the tab Export

Lane: Opus 5.5, thinking high (omp). Depends on: master with WP-GP17 and WP-GP18 merged.

## Goal

The 10 screen packages, the kit round (WP-GP17) and the base round (WP-GP18) are on master. A second reviewer (Opus 5.5) then read each area of the new window on master, from the first line to the last, and found faults that the first reviews missed. This round does 3 things in your area, in this order: (1) it fixes the findings of the second review, (2) it replaces each local solution (`// CCR <n>:`) by the kit call or the base call that now exists, (3) it closes the open points that the integrator kept from the first reviews. The rule of the move holds: port, do not design again. The Svelte screen is the truth for the behavior and for each text; design/v2 is the truth for the look.

## Your files

`crates/fn8-app/src/screens/editor/mod.rs`, `timeline.rs`, `video_texts.rs`, `panel.rs`, `save.rs`, and the test files `crates/fn8-app/tests/screens/editor.rs` and `editor_export.rs`. For item 7 only: `crates/fn8-view/src/editor_keys.rs` and a new `crates/fn8-view/src/marks.rs` (with its line in `lib.rs`). No other file. `state.rs` is base. `subtitles.rs`, `speakers.rs` and `video_subs.rs` belong to another round that runs beside you (WP-GP22): you call their public functions and do not edit them.

## What to read first

All texts are in the folder that your task names (`reviews/`):

1. `AREA-editor-opus.md`: the second review of your area. Its findings are numbered; this brief names them `O1`, `O2` and so on. Each has its lines, a sequence that shows it, and a fix. Read it whole.
2. `WP-GP17-report.md`, `WP-GP17-fable.md` (section G) and `WP-GP17-opus.md` (section G): the kit round. For each `// CCR` place they give the kit call that replaces the local solution, and the trap for the author (a wrapper to remove, a changed ID in a test, a changed width).
3. `WP-GP18-report.md`: the base round. For each `// CCR` place that needs a base call, it gives the call.
4. `OPEN-editor.md`: the open points of the integrator for your area.
5. On master: `docs/workplan/GPUI-KIT.md` section 2 (the calls of the kit and the model, also the new ones).
6. `AREA-subtitles-opus.md`: the second review of the subtitles. 3 of its findings are in `timeline.rs`, so they are yours: its findings 3, 5 and 7 (named `S3`, `S5`, `S7` below).

## The items

1. The second review. O1 is fixed on master (a clip whose stored edits do not read opens with new edits): add its test if the mock can give that error, else say so. O2, the cost of a hover: first measure it with a test (simulated pointer moves over 5 bars, counted with the draw counter of the rows), then give each bar and each lane head its hover look in a small view of its own, or drop the hover look of the bars; the same in the panel (the target rows) and the header (the title). O2 also rates an open point higher: the transport view and `tick` clone the whole edits for each picture of the player: keep the export length and the tip in the transport view and change them on `Edits`, and borrow the edits in `tick`. O3: a job event clones the edits about 4 times (compare a cheap key first). O4: the first play of a clip starts with no sound (decode the tracks after a good `open_player`, with the `is_quiet` guard). O5: the stretch cache of the sound forgets a part that is no longer a segment. O6: `Smooth` reads the edits of the state in its handler.
2. From the subtitles review: S3 (the speaker lanes copy all lines 2 to 3 times for each lane at each draw, and the rows draw again for each typed letter: let the bars borrow the subtitles), S5 (a bar drag after an emptied typed line moves the wrong line: keep the line in the drag and find its index at the first move), S7 (a right click on a speaker lane while the speaker menu is open: this needs the menu handle of the other round; mark it `// CCR` and say what call you need from `subtitles.rs`).
3. The switch to the kit: `InputLook::Heading` for the title rename (`mod.rs:1506`: remove the 60 % wrapper), the heading button (`mod.rs:1651`: `.heading().with_focus(..)`, remove `on_key_down`), `PanelTabs` (`mod.rs:1833`: keep `TabsView` as the cached view that draws it), in the panel `ScrollArea::bar_when_scrolls("Export")` (`panel.rs:1879`: delete the 2 canvases and the `scrolls` field), `Button::state()` with `Meter` (`panel.rs:1934`, `:1962`; the meter is `.decorative()`, the button says the percent), `Segmented::block()` (`panel.rs:2252`), the large mark of the figure line, `Slider::gain` (`timeline.rs:4487`: delete `GainSlider` and `gain_key`), the compact icon buttons of the lane heads.
4. The switch to the base: `EditorState::shown()` and the event `Left` in place of `panel::editor_shows` (`panel.rs:422`), `EditorState::opens()` in place of the 2 local counters (`panel.rs:732`, `save.rs:60`), the limiter (`timeline.rs:381`), and the player that notifies the view that drew it: remove the local observer of the picture view (the report of WP-GP6F calls it CCR 13).
5. Each point of `OPEN-editor.md`. The drags of the timeline and of the text items end at a clip change. K and then Ctrl+S before the reply must not lose the Save (1 guard for both). `Original` compares the path, not the open.
6. After your last change, run the play measure (`FN8_EDITOR_GPU=play`, release) 3 times before your change and 3 times after it, in turns, and give the 6 numbers for 1280 x 800 and for 2560 x 1440. The limits are 480 and 528 ms CPU for each second.
7. The marks of the Mark key. The public app got 1 feature after the start of the move (version 0.1.536, package WP-MD6), and its backend is on master: a press of the mark key in a game marks the moment, and a saved clip has its marks in `ClipMeta.bookmarks` (ms). Port its editor side: 1 tick for each mark on the timeline (`.bookmark-tick` in `.tl-over`: a button at the place of the mark with the name `Mark at 0:08.5` and the tip `Mark · 0:08.5`; a click moves the playhead to it), the keys B (`Next mark`) and Shift+B (`Previous mark`) with the rule of `stepMark` (a mark within 1 ms of the playhead counts as the playhead, so a second press goes on), and the 2 rows in the Keys list after N and Shift+N. The truth is the Svelte code: `git diff 6ed608b origin/main -- ui/src/lib/marks.ts ui/src/lib/marks.test.ts ui/src/lib/editor_keys.ts ui/src/lib/components/Timeline.svelte ui/src/lib/screens/Editor.svelte ui/src/styles/components.css`. Port `marks.test.ts` case by case. The ticks sit in the cached rows: a picture of the player draws them 0 times. 1 picture with 2 marks.
8. The sound of an old clip. A clip with no separate sound tracks (a clip of an old fn8 version, a clip with no sidecar file, an MP4 from another program) plays with no sound today (`timeline.rs:1011`), and plays its mixed sound in the Svelte app. The backend call for it is a package of its own (WP-GP24): `AppState::decode_mix(&self, path: &Path) -> AppResult<TrackAudio>`, the mixed sound of the clip in the form of `decode_track`. Use it for a clip with no tracks: 1 lane `Mix` with the gain and the mute of `mix_gain_db` and `mix_muted` of the edits (the lane exists already for the look), through the same sound path as the track lanes, with the `is_quiet` guard. If the call is not on master when you start, mark the place `// CCR` with this exact call and say so in your report.
9. The digit keys on other keyboard layouts. Shift+1, 2, 3 (mute a lane) act on a US layout only, and on a French layout the plain digit keys 1 to 4 (the targets) never act. First read how the Svelte editor reads these keys (`event.key` or `event.code` in `Editor.svelte`), and say in your report what the old app does on a French, a German and a UK layout. Then match it. If the old app reads the place of the key (`event.code`), bind the place of the key in GPUI (read the GPUI 0.3.0 source for the key code of a keystroke on Windows), with a test for each of the 3 layouts where the test platform can send it.

## Rules for each change

1. Each fix of the behavior has 1 test that fails without it. A look has a picture and a measured number.
2. The shell KEEPS each screen view after the user leaves the screen. An observer, a timer or a task acts only while its screen shows, and a reply that comes late, or for another clip or item, changes nothing. Compare the open (`EditorState::opens()`), not the path, in a reply of the editor.
3. Each backend call goes through `AppModel::call`, `model_action` or the calls of `GPUI-KIT.md` section 2. A quiet model reaches no real recorder, microphone, picker or disk of the owner.
4. A switch to a kit call or a base call shows no difference in look and behavior, except a fix that a review names. Delete the local solution and its `// CCR` mark. Where a test uses an element ID that the kit names in another way, change the test.
5. A test window sends no focus events until the test calls `window.activate_window()`. A kit menu opens with a shutter motion: a test advances the clock before it clicks an item. A tree read draws the window again, so a test of a redraw uses a draw counter in a cached view.
6. A part draws again only for a value that it shows: not for each status event, each percent step of a job of another clip, each picture of the player or each pointer move. Where a finding asks for it, add a draw counter and a test.

## Not in this round

`state.rs`, the kit, the model and `fn8-player`: a need there is a contract change request with a local solution marked `// CCR <n>:`.

## Acceptance

1. Each item is done, or your report says with the line why the claim is wrong.
2. No `// CCR` mark is left in your files, except a mark that this brief names as not in this round.
3. `cargo fmt`, `cargo clippy -p fn8-app --all-targets -- -D warnings` and `cargo test -p fn8-app` pass. The hidden GPU pictures of your area pass with 0 driver events, and your report shows 1 picture of each changed look.
4. An idle screen of your area draws 0 frames in 10 s.
5. 60 pictures of the player draw the header, the tabs, the tab content, the tools row and the rows 0 times, and a pointer move over the rows draws at most the part under the pointer.
