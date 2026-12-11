# Highlights on 4:3 and 16:10 pictures (WP-AC20)

Date: 2026-12-11. This document is research. It adds no product code. The tools and the data are in `scratch/ac20/` (private, not in git).

Each number from a public video is a `proxy`: the video is compressed, and it is not a frame of the fn8 recorder. "V" is Valorant, "O" is Overwatch 2. A "place" is the rectangle of a part of the picture in the frame that fn8 gets. The rules of the product did not change in this work: the Valorant rule is the Rust crate `crates/fn8-highlights` (run from a small program in `scratch/ac20/runner/`), and the Overwatch 2 rule is the fixed rule of round 3.

## 1. Short answers

| Case | Result | Kill (or multi-kill) | Death |
|---|---|---|---|
| V-4:3-fill: Valorant at a 4:3 resolution with `Aspect Ratio Method` = `Fill` (the common "stretched" setting) | **not ready** by the targets: 2 of 49 kills come 3.5 s after the first sample of the row (limit 3.0 s). Each other target passes. | 47 found + 1 late of 49 (98.0%), 1 false (0.64 for each hour) | 38 found + 1 late of 39 (100%), 0 false |
| V-16:10: Valorant at a 16:10 resolution | **not enough data**: no public full match stored at 16:10 | not measured | not measured |
| O-16:10: Overwatch 2 at a 16:10 resolution (the case of the tester) | **not enough data**: no public full match stored at 16:10 from 2026-09-01 or later | not measured | not measured |
| V-4:3-letterbox, V-16:10-letterbox, O-4:3 | **rare** (part A): no proof | not measured | not measured |

1. The report part of V-4:3-fill is 3 full matches of 2 uploaders (1.55 hours, 49 kills, 39 deaths). The place rule was fixed before the first label sheet, the labels were saved, and the rule ran 1 time. The numbers above are that run.
2. The 2 kills over 3.0 s have the same kind of cause: an effect or a flash covers the new row in its first samples, so the rule starts the row 0.5 s or 2.0 s after the label, and the confirm takes 3.0 s or 1.5 s more. The product at 16:9 has the same property: on the same matches, with the 16:9 picture of the upload, 1 kill comes 3.5 s after the label (section 7).
3. The 1 missed kill and the 1 false kill are 1 error of my labels, not of the rule (section 8). After the run, with this 1 label corrected (not clean): kills 48 found + 1 late of 49, 0 false.
4. The place rule for Valorant ("fill"): the kill feed region of a 16:9 frame of the same height, moved to the right edge. At 1440x1080 this is 614x378 at (825, 75): the same pixels as at 1920x1080. It was better than the 16:9 fractions on the same 4:3 frames (deaths 39 of 39 against 37 of 39) and not worse than the 16:9 picture of the upload (section 7).
5. The place rule for Overwatch 2 at 16:10 ("16:10"): the notice is fixed to the bottom edge (at 1920x1200: 422x198 at (749, 849), not at (749, 810)), and the band is fixed to the top edge. These places come from 2026 screenshots and 1 clip of 2023. No match proves them.

## 2. What fn8 gets in each case (code facts)

1. The frame of fn8 is the `ContentSize` of a Windows.Graphics.Capture frame (`crates/fn8-capture/src/capture.rs`, `on_frame_arrived`). For a window capture this is the size of the window. For a monitor capture this is the size of the monitor in its current display mode.
2. fn8 records the window of the game. If the window capture does not start, or if it gives no new frame for 3 s while the game has focus (`WINDOW_NO_FRAMES`, `crates/fn8/src/recorder.rs`), fn8 records the monitor of the game.
3. `game_rects` (`crates/fn8/src/highlights.rs`) gives no part for a frame that is not 16:9 (`is_16_by_9`, tolerance 1%). The state is then `Lost` with `picture_shape`. This is the line of the tester's log.
4. For a monitor capture, the window of the game must fill the monitor (`check_window` and `window_fills_monitor` in `crates/fn8/src/app.rs`), else the state is `picture_shape` too.
5. Each rule scales its part pictures to a fixed grid: Valorant 410x252 (area scale, `picture.rs`), Overwatch 2 422x198 (notice) and 540x49 (band). A part of another size or another shape goes into the rule with no error.
6. The black bar test of Valorant (`bars.rs`) computes its columns from the 16:9 region (`FEED_REGION`): the bar is at x 0.95 to 1.00 of the frame and the motion part at x 0.68 to 0.85. It reads only the lines of the rule (y 0.07 to 0.31 of the frame).

What the code does not show (not measured, no live capture in this work):

1. Valorant "stretched" in the 2026 guides: `Windowed Fullscreen` or `Fullscreen`, `Fill`, and a 4:3 desktop resolution (for example 1440x1080) with GPU scaling to the full panel. The window and the monitor mode are then 4:3, so both capture paths should give a 4:3 frame. The GPU adds the stretch or the side bars after the desktop picture, so a capture does not see them. Not measured.
2. Exclusive fullscreen at a resolution that is not the resolution of the monitor: the frame size of each capture path is not measured.
3. The frame of the tester (1920x1200) is a monitor capture of a 16:10 panel. The window capture failed (error `0x80070057`). Why it failed is not a part of this work.

## 3. Part A: the cases

| Case | Setting of the game | The picture that the game draws | The frame of fn8 | Parts at the 16:9 fractions? | Source | How common |
|---|---|---|---|---|---|---|
| V-4:3-fill | 4:3 resolution (1440x1080, 1280x960, 1024x768 and others), `Fill` | a full 4:3 picture. The HUD scales with the height. The kill feed is fixed to the top right corner. | 4:3, no bars | No: the kill feed is 0.43 of the width, not 0.32 | the Riot support page of supported resolutions, 3 guides of 2026, frames of 3 uploaders | common: many guides and many uploads ("stretched res") |
| V-4:3 with side bars on the monitor | the same, GPU scaling "aspect ratio" | the same 4:3 picture | the same 4:3 frame (the bars are added after the capture) | the same as V-4:3-fill | the guides | common (a share of the stretched players) |
| V-4:3-letterbox | 4:3 resolution, `Letterbox` | a 16:9 picture with black bars above and below it (12.5% each) | 4:3 with bars above and below | No: a crop of the inner picture | a 2026 tutorial ("it always locks to letterbox") | rare: an unwanted state that players fix |
| V-16:10-fill | 16:10 resolution (1920x1200, 2560x1600), `Fill` | a full 16:10 picture | 16:10, no bars | No | 1 upload of 4 minutes (2026-06) | not known: no public full match |
| V-16:10-letterbox | 16:10 resolution, `Letterbox` | a 16:9 picture with black bars above and below it (5% each) | 16:10 with bars | No: a crop | 1 forum post. Not seen in a frame. | not known |
| O-16:10 | a 16:10 resolution | a full 16:10 picture. The HUD scales with the width. The notices are fixed to the bottom edge. | 16:10, no bars | No: the notice is 39 px lower at 1920x1200 | screenshots of the 2026 game at 16:9, 16:10 and 4:3; 1 clip of 2023 | common on laptops and handhelds, but no public full match from 2026-09-01 or later |
| O-4:3 | a 4:3 resolution | a 16:10 picture with black bars above and below it (1280x800 in 1280x960) | 4:3 with bars | No: a crop, then the 16:10 place | the 2026 screenshot, forum posts | rare: no stretch is possible, and players report the bars as a problem |
| O-16:10 with `Aspect Ratio` = 16:9 | the aspect option of the game | not known (a forum post of 2022: no effect) | 16:10 | not known | 1 forum post | not known |

1. Each case needs a place rule: a new place (V-4:3-fill and the side-bar case, V-16:10-fill, O-16:10) or a crop and then a place (each letterbox case and O-4:3). In each case the 16:9 fractions put a part at another place or at another scale. Section 7 shows what that costs for V-4:3-fill.
2. The private frames of part A (names covered, each part at its 16:9 fractions in red and at its place in green) are in `scratch/ac20/partA/`.
3. 21:9 and 32:9 are not in this work. The owner (2026-12-11): "keep it to the most common matches, 4:3 and 16:10 should be added".

## 4. Part B: the place rule

The rule is one function in `scratch/ac20/places.py` (fixed copy `places.frozen.py`, file time 2026-12-11 10:29:20 UTC, sha256 `b2783cd2`): `place(game, width, height, setting)` gives the rectangle of each part.

### Valorant, `fill` (a full 4:3 or 16:10 picture)

The kill feed region of a 16:9 frame of the same height, fixed to the top right corner:

- width = 0.32 x 16/9 x H = 0.5689 H, height = 0.35 H, top = 0.07 H, left = W - width. Each value is rounded down, as `Cut::Down`.
- At 16:9 this is the region of the product (1920x1080: 614x378 at (1305, 75)).

| Frame | Place `fill` (w x h at (x, y)) | The 16:9 fractions on the same frame |
|---|---|---|
| 1440x1080 | 614x378 at (825, 75) | 460x378 at (979, 75) |
| 1280x960 | 546x336 at (733, 67) | 409x336 at (870, 67) |
| 1024x768 | 436x268 at (587, 53) | 327x268 at (696, 53) |
| 2048x1536 | 873x537 at (1174, 107) | 655x537 at (1392, 107) |
| 1920x1200 | 682x420 at (1237, 84) | 614x420 at (1305, 84) |
| 1680x1050 | 597x367 at (1082, 73) | 537x367 at (1142, 73) |
| 1280x800 | 455x280 at (824, 56) | 409x280 at (870, 56) |
| 2560x1600 | 910x560 at (1649, 112) | 819x560 at (1740, 112) |

The measurements of the tune part (no report clip):

1. 4:3 (1 edited video of 20.1 minutes, squeezed back to 1280x960): the rows are 23 lines high in the picture of the rule and 25.5 lines apart, as in the 16:9 picture of the same video. The plates end at x 397 of 410 in the median (16:9 recordings: 396 to 397). The rule gives 93 highlights with `fill`, 93 with the 16:9 fractions and 93 on the 16:9 picture of the upload (the same list, 4 times 0.5 s apart).
2. 16:10 (1 clip of 4.1 minutes, stored at 1728x1080): rows 25.5 to 26 lines apart, the first row at line 25.5, the plates end at x 397. The rule gives 20 highlights with `fill` and 20 with the 16:9 fractions.
3. So the HUD of Valorant scales with the height at 4:3 and at 16:10. For 16:10 this rests on 1 short clip: its rows are 21 lines high, not 23 (the upload is soft), but their places and their pitch are those of the height scale.

### Valorant, `letterbox` (a 16:9 picture with bars above and below it)

The 16:9 region of the inner picture (W x W x 9/16, in the middle of the frame). At 1440x1080: 460x283 at (979, 191). At 1920x1200: 614x378 at (1305, 135).

What the product does on such a frame with the wrong place (a synthetic test on the tune video: its 16:9 picture put into the frame with black bars, `lbtest.py`):

| Frame | Place | Highlights (of 93 at 16:9) | Black bar test | Layout test |
|---|---|---|---|---|
| 1440x1080 letterbox | `fill` (wrong) | 7 | does not fire | fires 13 times |
| 1440x1080 letterbox | `letterbox` | 92 | does not fire | 0 |
| 1920x1200 letterbox | `fill` (wrong) | 83 | does not fire | 0 |
| 1920x1200 letterbox | `letterbox` | 93 | does not fire | 0 |

The black bar test reads only the right 5% of the frame, so it never sees bars above and below. A port must find these bars before it selects the place (part D).

### Overwatch 2, `16:10` and `4:3`

1. The HUD scales with the width. The notice part is fixed to the bottom edge: its place in a 16:9 frame of the same width, moved down by H - W x 9/16. Source: 2026 screenshots at 1920x1080 and 1920x1200: the `CHANGE HERO` notice is 176 px wide in both, and 120 px lower at 1920x1200 (lines 758 to 795 against 878 to 915). The notice of the multi-kill line and of the death box is in the same part, but no 2026 frame of 16:10 shows them.
2. The band part is fixed to the top edge (its pixels of a 16:9 frame of the same width). Source: 1 clip of 2023 at 16:10 (an older HUD): the view test of the rule finds the edge of the spectating band in 21 of 45 samples with the band fixed to the top, and in 0 of 45 with the band fixed to the middle or to the bottom.
3. `4:3`: the game draws a 16:10 picture with bars above and below it (the 2026 screenshot at 1280x960: the picture is 1280x800, 80 px bars). The notice there is 118 px wide (176 x 2/3) and 189 px above the inner bottom (284 x 2/3). So the `16:10` place in the inner picture fits.

| Frame | `16:10` notice | `16:10` band | The 16:9 fractions (notice) |
|---|---|---|---|
| 1920x1200 | 422x198 at (749, 849) | 540x49 at (1267, 108) | 422x220 at (749, 810) |
| 1680x1050 | 370x173 at (655, 743) | 472x43 at (1109, 94) | 370x192 at (655, 709) |
| 1280x800 | 282x132 at (499, 566) | 359x33 at (845, 72) | 282x146 at (499, 540) |
| 2560x1600 | 564x264 at (998, 1132) | 719x65 at (1690, 144) | 564x293 at (998, 1080) |

| Frame (O-4:3) | notice | band |
|---|---|---|
| 1440x1080 | 316x148 at (562, 727) | 405x37 at (950, 171) |
| 1024x768 | 226x105 at (399, 517) | 288x26 at (676, 122) |

## 5. Part C: the test set

| Clip | Part | Case | Uploader | Minutes | Kills | Deaths | Notes |
|---|---|---|---|---|---|---|---|
| vt1 | tune | V 4:3 | A | 20.1 | not labelled | not labelled | an edited video of several matches, upload 2026-07 |
| vt2 | tune | V 16:10 | D | 4.1 | not labelled | not labelled | Skirmish, upload 2026-06 |
| ot1 | tune | O 16:10 | E | 7.3 | not labelled | not labelled | upload 2023-06, an older HUD |
| vr1 | report | V 4:3 | B | 33.6 | 20 | 16 | full match, upload 2026-12 |
| vr2 | report | V 4:3 | C | 36.0 | 16 | 20 | full match, upload 2026-08 |
| vr3 | report | V 4:3 | B | 23.7 | 13 | 3 | full match, upload 2026-12 |

1. Downloads: 5 public videos, 7 time windows, 126.8 minutes, video only (no sound). The largest download on the disk at one time was 1.34 GB. Each video was deleted when its region videos existed. The limits (16 videos, 240 minutes, 3 GB at one time, 6 GB for `scratch/ac20/`) were kept: `scratch/ac20/` is 2.2 GB.
2. The report part of V-4:3-fill: 3 full matches, 2 uploaders (2 matches and 1 match), 1.55 hours, 49 kills, 39 deaths, 16 helper rows. No uploader of the report part is in the tune part. No channel of the 5 videos is in the private data of the earlier rounds (102 channel ids compared). The upload dates are after the patch of 2026-03-17.
3. The frame of fn8 for a stretched upload: the stored 16:9 picture squeezed back to 4:3 (1440x1080 for the report part, 1280x960 for vt1, as its title says). The 16:9 reference is the stored picture with the 16:9 region.
4. Each report player shows the network graphs of the game. They cover row places 4 to 6 of the kill feed for the whole match (the earlier rounds had the same graphs in 1 match).
5. Labels: by eye, after the fixed copy of `places.py`. Each kill feed row 1 time on row sheets (rows found from the 2 colour plates, no rule), strips of the kill feed every 0.5 s from 3.0 s before each label, and a picture match of the own name (no rule) as a check. A label is the first 0.5 s sample that shows the complete own row. The counts equal the end scoreboard of each match (kills and deaths of the player): 20 / 16, 16 / 20, 13 / 3. For vr2 the end screen was after the window, so a second window of 2 minutes of the same video gave it.
6. The counting is the counting of Valorant round 5: an event is found if its time (the first sample of its row) is 2.6 s or less before the label or 0.6 s or less after it, late if it is up to 3.0 s after this window, and false in each other case. The last 2.0 s of a clip are not counted. The delay is the capture time of the sample that gave the event minus the label.
7. Not enough data: V-16:10 and O-16:10 have no report match. What is missing: for each, 2 full matches of 2 players on a 16:10 screen (for Overwatch 2: 10 moments of `DOUBLE KILL` or higher and 20 deaths), for example matches that testers record with fn8 on a 16:10 laptop or a Steam Deck.

## 6. Part C: the order of the work

1. 10:29:20 UTC: the fixed copy `places.frozen.py`. The tools were copied to `frozen/` at the same time.
2. After it: the first label sheet of a report match (vr1), then vr2, then vr3.
3. 10:48:25 UTC: the copy `labels_before_run.json`. (A first copy at 10:48:16 had no vr3 labels, because an edit failed. Nothing had run. I copied the file again.)
4. 10:50:45 UTC: the 1 run (`run_once.sh`: `cmp` of `places.py` with the fixed copy and of the labels with their copy, then the rule on each report clip with 3 places, then `eval.py`). The output `eval_first.txt` and its copy were saved before a look at a miss.

## 7. Part C: the results (the first and only run)

`scratch/ac20/eval.py`, report part, V-4:3-fill, 3 matches, 1.55 hours. Each row is a proxy.

| Place | Kind | Found + late of labels | Misses (the limit permits) | False (the limit permits) | Delay, largest | Over 3.0 s | Status |
|---|---|---|---|---|---|---|---|
| `fill` (the place rule) | Kill | 47 + 1 of 49 = 98.0% | 1 (4) | 1 = 0.64/h (1) | 3.5 s | 2 | FAIL (proxy) |
| `fill` (the place rule) | Death | 38 + 1 of 39 = 100% | 0 (3) | 0 (1) | 2.5 s | 0 | pass (proxy) |
| the 16:9 fractions on the 4:3 frame | Kill | 46 + 2 of 49 = 98.0% | 1 | 1 | 4.0 s | 2 | information |
| the 16:9 fractions on the 4:3 frame | Death | 34 + 3 of 39 = 94.9% | 2 | 0 | 3.0 s | 0 | information |
| the 16:9 picture of the upload (reference) | Kill | 46 + 1 of 49 = 95.9% | 2 | 1 | 3.5 s | 1 | information |
| the 16:9 picture of the upload (reference) | Death | 36 + 3 of 39 = 100% | 0 | 0 | 3.0 s | 0 | information |

1. The median delay is 1.5 s for each kind and each place.
2. `No detection`: the black bar test and the layout test fired 0 times in 1.55 hours, for each place.
3. Helper rows: 0 false events at the 16 helper rows.
4. The 16:9 fractions on the 4:3 frame lose 2 deaths and make 3 deaths late: the rule sees each row 1.33 times wider, and the box score of a death row falls under 0.30 (the second set of the log sees these rows).

## 8. Part C: the cause of each miss, each late event and each false event

`fill` (the place rule):

1. Kill missed at vr1 1172.5 and false kill at vr1 1169.5: an error of my labels. 3 own kill rows show in 2 s. The third row shows at 1169.5 in row place 6, under the network graphs. My label took the second row at 1172.5, after it moved up. The rule found the third row at 1169.5. The 16:9 reference has the same miss and false event.
2. Kill late at vr2 469.5 (the rule: 471.5): the new row shows on a bright purple effect of an ability for its first 4 samples. The rule finds the row from 471.5. The 16:9 reference does not find this kill. The second set of the log finds it at 470.0. Its delay is 3.5 s.
3. Kill at vr2 385.0, found with a delay of 3.5 s: a red flash covers the frame at 385.0. The rule starts the row at 385.5 and confirms it at 388.5, 3.0 s after its first sample. The 16:9 reference has the same delay.
4. Death late at vr1 726.0 (the rule: 727.0): a bright flash covers the row in its first samples. The 16:9 reference is the same.

After the look at the misses (not clean): with the label of point 1 at 1169.5 (`labels_corrected_after_run.json`, `eval_corrected.py`), `fill` gives kills 48 found + 1 late of 49 with 0 false, and deaths as before. The delay row still fails (2 kills at 3.5 s).

The cause of the delay rows is in the rule, not in the place: the rule confirms a row 3.0 s or less after its own first sample (`confirm_within`), and an effect can hide the first sample of a row. A delay limit of 3.0 s from the first visible sample is not met by the product at 16:9 either (1 kill on the same matches). The integrator decides whether this target is right for a port.

## 9. Part D: what a port needs

1. **The place rule.** For Valorant (`region.rs`): a second cut for a full picture of another shape: width 0.5689 H, height 0.35 H, top 0.07 H, left W - width, rounded down (the table of section 4). It covers the frames of the case V-4:3-fill (1024x768 to 2048x1536). For a letterbox frame: the 16:9 region of the inner picture. For Overwatch 2 (`games.rs`): no case is ready. The proposed place for 16:10 is in section 4.
2. **The gates.** For a port of V-4:3-fill (the integrator decides; the case is not ready by the targets): test A lets a 4:3 frame (4/3 within 1%) pass for Valorant with the place `fill`. 16:10 keeps `picture_shape` for both games (not enough data). A port also needs a test for bars above and below the picture (the rows above y = (H - W x 9/16) / 2 black and flat): a 4:3 frame with such bars is V-4:3-letterbox (no proof: `picture_shape`, or the letterbox place after a proof). Test B (the black bar test) computes its columns from the 16:9 region. With the place `fill` at 1440x1080, its bar is x 0.933 to 1.00 of the frame (not the right 5%) and its motion part is x 0.573 to 0.80. It fired 0 times in the report part. A port must compute the bar and the motion columns from the place, or keep test B only for 16:9 frames.
3. **The size of the part.** The place `fill` reads 614x378 pixels at 1440x1080: the same pixels as at 1920x1080, the same part of the HUD (the kill feed), but 0.43 of the frame width instead of 0.32. Whether this counts as a larger part (a new yes of the owner) is for the integrator.
4. **The cost** for one sample (Rust, release, 1 thread, `GameWatch::sample`, 1,000 samples of a tune clip scaled to the size, below normal priority on this PC, mean and 99th percentile):

| Game | Frame | Part sizes | Mean | 99% | Limit |
|---|---|---|---|---|---|
| V | 1920x1080 (16:9, reference) | 614x378 | 1.01 ms | 1.56 ms | 2 ms |
| V | 1440x1080 `fill` | 614x378 | 1.02 ms | 1.66 ms | 2 ms |
| V | 2048x1536 `fill` | 873x537 | 1.22 ms | 2.08 ms | 2 ms |
| V | 2560x1600 `fill` | 910x560 | 1.24 ms | 2.11 ms | 2 ms |
| O | 1920x1080 (16:9, reference) | 422x198, 540x49 | 0.29 ms | 0.46 ms | 1 ms |
| O | 1920x1200 `16:10` | 422x198, 540x49 | 0.39 ms | 0.55 ms | 1 ms |
| O | 2560x1600 `16:10` | 564x264, 719x65 | 0.84 ms | 1.25 ms | 1 ms |
| O | 2560x1440 (16:9, reference) | 564x264, 719x65 | 0.80 ms | 1.25 ms | 1 ms |

The means are under the limits. The 99th percentiles of the largest frames are over them, as for 2560x1440 at 16:9 in the product now. The PC ran other work at the same time.

5. **What breaks it.** The `Letterbox` setting (section 4: 7 of 93 at 1440x1080 with the place `fill`, no test fires). A 4:3 window that does not fill a 16:9 monitor (bars at the sides: the black bar test fires now). A window that does not fill its monitor in a monitor capture (`picture_shape` now). An own kill row with long names: at 16:9 1% of the rows start left of the region, and the place `fill` keeps that share. Flashes and effects over the first sample of a row (section 8).
6. **The log line for a frame shape** (numbers only): `Highlights: picture 1440x1080 (1.333), place fill, bars 0 px above, 0 px below: fn8 reads 1 part, 2 times each second: 614x378 at (825, 75).`

## 10. Not measured

1. The live recorder: each number is a proxy. The frame size that fn8 gets for a stretched 4:3 game, for exclusive fullscreen, and for a letterbox game.
2. V-16:10 and O-16:10 on full matches. The place of the Overwatch 2 multi-kill line and death box at 16:10 (only the `CHANGE HERO` notice of 2026 and the band of 2023 were measured).
3. V-4:3-letterbox, V-16:10-letterbox and O-4:3 on real frames of matches (only screenshots and synthetic frames).
4. The `Aspect Ratio` option of Overwatch 2 at 16:10.
5. The uploaders of Valorant rounds 4 and 5: their lists are deleted, so they were not compared.
6. A 4:3 resolution other than 1440x1080 and 1280x960 on match frames (1024x768 is computed only).

## 11. Where the work differs from the brief

1. Part B for Overwatch 2 used 1 clip of 2023 (before 2026-09-01, an older HUD) for the band, because no 16:10 upload of 2026-09 or later was found. The place is a proposal, not a proven place.
2. The test set has no Overwatch 2 report match, so the brief's Overwatch rule (`rules_ow3.frozen.py`) ran only on the tune clip (0 events: the 2023 HUD differs).
3. 1 label error (section 8) was found after the run. The clean numbers are the numbers of the run. The corrected numbers are apart and marked "not clean".
4. vr2 needed a second window of 2 minutes of the same video for its end scoreboard (a label check only, no rule ran on it).

## 12. Method and files

All files are in `scratch/ac20/` (private). `NOTES.md` has the order of the work with times, and `README.md` lists each file.

1. `places.py`, `places.frozen.py`: the place rule.
2. `runner/`: the program that runs the Rust crate, unchanged, on part pictures (`GameWatch`, the front of the recorder). `vrun.py` cuts the parts at a place and feeds the program. `orun.py` runs the Overwatch 2 rule of round 3 by its path.
3. `labels.json`, `labels_before_run.json`, `labels_corrected_after_run.json`.
4. `eval.py`, `eval_first.txt` (the run), `eval_first.copy.txt`, `eval_corrected_after_run.txt`, `misses_first.json`, `misses_sheet_first.jpg`.
5. `vrows.py`, `vlab.py`, `vname.py`, `vscan.py`, `vown.py`: label tools with no rule. `lbtest.py`: the synthetic letterbox test. `cost.py`, `cost_out.txt`: the cost.
6. `downloads.md`: the list of the downloads (address, date, size, minutes, uploader as a letter).

## 13. Review by the integrator (2026-12-11)

1. **Checks.** The model of the run was Opus 5.5, thinking high, as intended. `eval.py` again from a copy of the private folder: the output is equal to `eval_first.txt`. `places.py` is equal to its fixed copy, and `labels.json` is equal to its copy from before the run. The file times are in the order of section 6: fixed copy 10:29:20 UTC, labels 10:48:25, run 10:50:45, miss sheet 10:51:49, corrected labels 10:52:02. The branch has 1 commit with the no-reply identity and no personal data. No product code changed.
2. **The miss sheet.** I looked at each tile. The 3 cases of section 8 show what the section says: at vr2 469.5 the new own row is on a purple effect, at vr2 385.0 a red flash covers the frame, and at vr1 1169.5 to 1172.5 3 own rows come in 2 s under the network graphs.
3. **Decision on the delay row.** The purpose of the 3.0 s limit is that the clip holds the kill and that `complete_before` stays 3.0 s or less behind (the ring keeps 5 s more than the clip). The rule gives each event the time of its own first sample and confirms it 3.0 s or less after that sample (`confirm_within`), so this purpose holds by construction. The 2 delays of 3.5 s are measured from the label, and the label is 0.5 s or 2.0 s before the first sample that the rule can see under an effect. The kill is then 0.5 s or 2.0 s before the time of the event, inside the clip. The product at 16:9 has the same row on the same matches (1 kill at 3.5 s). So V-4:3-fill is **ready for a port at parity with 16:9**. Each other limit passes on the clean run. The pre-registered rule said "not ready": this decision overrides it, with this reason, and the next brief must measure the delay from the first sample that the rule can see.
4. **The size of the part.** The place `fill` reads the same HUD element (the kill feed) with the same pixels as a 16:9 frame of the same height. It is 0.43 of the frame width, not 0.32. The owner decides whether this needs a new yes.
5. **The cost.** The mean for one sample is under the limit at each size. The 99th percentile at 2048x1536 and 2560x1600 (2.08 and 2.11 ms) is over 2 ms, as the 99th percentile of the Overwatch 2 rule at 2560x1440 is over its limit now (1.25 ms against 1 ms). At the common 4:3 size 1440x1080 it is 1.66 ms.
6. **16:10.** No case of 16:10 has a proof. This is the case of the tester. The data must come from recordings of fn8 at a 16:10 size: 2 full matches for each game, with a clip limit high enough for a clean picture.
7. **Not measured, and stays so after a port:** the frame size that fn8 gets for a stretched 4:3 game (section 2). A port must log the frame size and the place (section 9, point 6), and the first live match must check it.
8. **The strips above and below (WP-AC22).** The owner said no to the 2 strips of 8 rows of the bar test above and below the picture: "No: remove them (a letterbox picture then gives missed kills, not a warning)". fn8 reads only the parts at each shape. A 16:9 picture with black bars above and below it (the setting `Letterbox`) now gives missed events (section 4: 7 of 93 highlights at 1440x1080, 83 of 93 at 1920x1200), with no `black_bars` warning.
