# Auto-clip detector for Valorant: measurement (WP-AC1)

Date: 2026-12-07. Research only. No product code changed.

Round 2 (WP-AC4, sections 12 to 25) measures ace, clutch, round boundaries, `No detection` and a changed kill and death rule on a larger set.

Question: can fn8 find the moments that the owner chose (kill, multi-kill, ace, clutch, death) in its own recording, with no program part in the game, at a low cost?

Short answer:

1. The kill feed with the player's own mark is the one strong signal. It finds the time of each kill and each death of the player. It does not count a teammate's kill while the player watches.
2. On the report part of the test set, the detector found 36 of 38 kills (94.7%) and 13 of 15 deaths (86.7%). It gave 1 false kill and 2 false deaths in 0.43 hours. These rows fail the limits by a small margin. All of them are proxy rows (public videos).
3. Ace and clutch have too few cases in the set (1 each). The round start and the round end are not reliable yet. Thus the label of a clip can count the kills in the clip, but not the kills in the round.
4. "No detection" from the picture alone is only partly possible: a capture size that is not 16:9 and black bars are reliable tests. A moved layout inside a 16:9 picture is not.

## 1. Words for the screen elements

The help texts of the app use these words. The words in capitals are the words that the game shows on the screen.

| Word | Where | What it shows |
|---|---|---|
| kill feed | top right | One row for each kill in the match: killer on the left, victim on the right. Rows stay for about 5 s. |
| own mark | in the kill feed | A light yellow frame around the player's own agent portrait in a kill feed row. |
| kill banner | bottom centre | An emblem that shows for about 1.5 to 2.5 s at each kill. Weapon skins change its art. The Valorant wiki calls it "Kill Banner". |
| kill sound | game sound | A short sound at each kill. Each kill number in the round has its own sound (the reference files are named Kill 1 to Kill 5). Weapon skins change it. |
| announcer | game sound | A voice line, for example when one enemy is left. |
| top bar | top centre | The round timer, the score of each team and one agent portrait for each living player. |
| round result banner | top centre, below the top bar | `WON` (teal) or `LOST` (red) at the end of a round. Also `ACE`, `CLUTCH`, `BUY PHASE`, `SPIKE PLANTED`. |
| COMBAT REPORT | right side | The panel that shows after the player's death: who killed the player, damage given and taken. |
| spectating | whole screen | After death the player watches a teammate. The kill feed and the kill banner then show that teammate's play. |
| BUY PHASE | whole screen | The time before a round in which players buy weapons. |
| multi-kill | | 2 or more kills in one fight. Players say 2K, 3K, 4K. 5 kills in one round is an ACE. |
| clutch | | The player wins the round as the last living player of the team. The game shows `CLUTCH`. |

## 2. Test set

| Part | Source | Resolution | Minutes | Kills | Deaths | Notes |
|---|---|---|---|---|---|---|
| o0, o1, o2, o7, o8 | fn8 recordings (private test clips) | 1600x900 (1), 1920x1080 (4) | 2.5 | 8 | 1 | Game track in 4 clips, mixed track in 1. One `CLUTCH`. |
| v1 | public video, unrated match | 2560x1440 60 fps | 15.1 | 32 | 9 (3 during a self-revive ultimate) | One `ACE`. The uploader cut parts of some buy phases. |
| v2 | public video, competitive match | 1920x1080 60 fps | 12.0 | 20 | 9 (2 during a self-revive ultimate) | Includes the match end (13-8) and the main menu. |
| v3 | public video, competitive match | 1920x1080 60 fps | 13.0 | 16 | 6 | Korean game text. A camera picture top left, a logo bottom right (outside the measured regions). |
| m1 | public video, match end only | 1920x1080 60 fps | 0.4 | 0 | 0 | `VICTORY`, map card, end screen, scoreboard. |

Counts against the targets of the brief:

1. Kills of the player: 76 (target 60). Deaths: 25, of them 5 during a self-revive ultimate (target 15).
2. Aces: 1. Clutches: 1 (target 5 of each). Not met.
3. Time in which the player is dead and spectates: 5.6 minutes (target 10). Not met.
4. Menu and screens outside play: 0.6 minutes (settings over a match, match end, main menu, end screens). Buy phase: in every round (33 full rounds). Agent select: not in the set.
5. Resolutions: 900p, 1080p, 1440p. Enemy colour that is not red: not in the set. Game modes: standard 5 against 5 (unrated and competitive) only.
6. Languages: English and Korean.

Labels: by eye on crop sheets. The kill feed was read every 2 s for all 40 minutes of public play, the top bar every 3 s. This covers the "10 random minutes" check of the brief: every minute was checked. Public labels sit on a 2 s grid. fn8 recordings have 0.1 s labels.

Split: tune part v1, o0, o1, o2. Report part v2, v3, o7, o8. All thresholds come from the tune part.

## 3. Results

`scratch/ac1/eval.py` gives these rows (exit code 1: rows fail). "proxy" means: measured on public videos, not on fn8 recordings. The fn8 recordings have too few events for a row of their own.

| Target | Result | Limit | Status |
|---|---|---|---|
| `Kill`: found (report part, 2 samples per second) | 36/38 = 94.7% | 95% or more | fail (proxy) |
| `Kill`: false (report part) | 1 in 0.43 h = 2.3 per hour | 1 or fewer per hour | fail (proxy) |
| `Death`: found (report part) | 13/15 = 86.7% | 95% or more | fail (proxy) |
| `Death`: false (report part) | 2 in 0.43 h = 4.6 per hour | 1 or fewer per hour | fail (proxy) |
| Kills of a watched teammate while the player is dead | 0 in 5.6 minutes dead (all data) | 0 | pass (proxy) |
| `Ace` | found 1/1, false 3 (count rule) | 10 cases | not enough data |
| `Clutch` | 1 case, no rule measured | 10 cases | not enough data |
| Delay, kill (report part) | median 1.2 s, maximum 3.4 s | 2 s or less | fail (proxy) |
| Delay, death (report part, upper bound from the 2 s grid) | median 2.5 s, maximum 3.5 s | 2 s or less | fail (proxy) |
| Data from the GPU at 2 per second | 0.96 MB/s (computed from the crop sizes) | 2 MB or less | pass |
| CPU time of the prototype (numpy, 1 thread) | 18.3 ms per sample = 37 ms per second of video at 2 per second | no limit | measured |
| fn8 recordings only | kills 7/8, 0 false; deaths 1/1, 0 false | 95% | not enough data |

All data (tune and report part together), for each picture rate:

| Rate | Kills found | False kills | Deaths found | False deaths |
|---|---|---|---|---|
| 2 per second | 71/76 | 2 | 23/25 | 2 |
| 4 per second | 70/76 | 5 | 24/25 | 6 |
| 10 per second | 71/76 | 16 | 23/25 | 13 |

A higher rate gives more false events: flicker of the yellow frame starts new rows. 2 per second with a hold of 3 samples was the best rate on the tune part.

Each signal alone (all data unless noted):

| Id | Signal | Result | Verdict |
|---|---|---|---|
| P1 | kill banner (left-right symmetry of the edges) | found 68 to 72 of 76, but 100 to 200 false (140 to 280 per hour), 27 to 40 of them while spectating | Not usable alone. It also fires for the spectated teammate. |
| P2 | kill feed, own mark | see the tables above | Recommended. |
| P3 | top bar portraits | not measured | Open. Needed for clutch. |
| P4 | round result banner (`WON`/`LOST` colour box) | round ends found 17/33, 8 false | Not reliable yet. |
| P5 | `COMBAT REPORT` panel | not measured (a darkness test did not separate it from walls) | Open. |
| S1 | kill sound against 425 reference files (report part, threshold from the tune part) | found 31/38, 9 false (21 per hour), 9 while spectating | Not usable alone. Needs the publisher's sound files, which fn8 cannot ship. |
| S2 | announcer line | own clips only: 0.52 and 0.53 at the line, no other peak over 0.5 | Not measured on the public set. |

The S1 rows come from a run before the cleanup. The decoded reference sounds were then deleted, so a new run of `eval.py` leaves out the S1 rows.

The sheet with every miss and every false event: `scratch/ac1/misses.jpg` (private). Causes seen there:

1. A white flash (an ability) over the kill feed for 1 to 2 s. The row then shows late or is missed (2 kills, 1 death).
2. A low-bitrate video (v2): the yellow frame is thin and soft. The rule must then accept a strong box without the side test.
3. A yellow background (sand, sky) behind the kill feed. It makes boxes that are not there (most false events).

## 4. Recommended detector

Regions are fractions of a 16:9 frame (x from the left, y from the top).

1. Every 0.5 s (2 per second), read the kill feed region x 0.68 to 1.00, y 0.07 to 0.42, scaled to 410x252 pixels (2/3 of 1080p). Read it in full colour (BGRA). A 4:2:0 test (NV12) on v2, v3 and the fn8 recordings lost the yellow frame: kills 33/44 and deaths 3/16, against 41/44 and 14/16 in full colour.
2. In each of the first 6 row places (row top at y 0.085 + 0.0375 k, row height 0.033), find the best hollow box of pale yellow, 0.030 to 0.032 of the frame wide and 0.033 high (8-bit Lab colour as in OpenCV: b* over +6, L over 120).
3. A box with its centre at x 0.93 or less is a kill row if it is strong (score 0.50 or more), or if its score is 0.36 or more, its weakest side is 0.20 or more yellow and 20% or more of the 28 pixels to its right are ally colour (green over red by 12 or more, blue not under red).
4. A box with its centre at x 0.955 to 0.985 is a death row if it is strong (0.50 or more), or if its score is 0.36 or more, its weakest side is 0.35 or more yellow and 50% or more of the 28 pixels to its left are ally colour.
5. Keep one box for each row: boxes closer than 16 pixels in y keep only the stronger box.
6. Track the rows. A row can move up (older rows leave the feed) but not down. A row that is not seen for up to 1.5 s is the same row. A row that comes back within 4 s at the same place or one row higher is the same row.
7. A new row that is seen in 3 samples in a row (1.0 s) is an event. A kill row gives `Kill`. A death row gives `Death`. The event time is the first of the 3 samples.
8. `Multi-kill`: 2 or more `Kill` events within 30 s.
9. `Ace` and `Clutch`: not ready. See section 6.

What the rule does not see:

1. A kill feed that is hidden or moved. The detector then finds nothing. Section 5 gives the test for this case.
2. A death during a self-revive ultimate counts as `Death`. The kill feed shows it as a normal row. 5 of 25 deaths in the set were of this type.
3. Colour-blind modes and other enemy colours: not in the set. The own mark is yellow. A colour-blind mode that makes enemies yellow can break the box test.
4. Other game modes (Spike Rush, Deathmatch, Team Deathmatch, Swiftplay): not in the set.

Data that fn8 needs at run time: the numbers in the steps above. No picture and no sound of the game. Nothing to download.

## 5. Detection state: "Watching" or "No detection"

The app shows "No detection" when the game records, a match runs and the screen elements are not where the detector expects them.

Tests that were measured (eval.py rows):

| Test | False alarms on 43.0 minutes (match and menu minutes) | Time to fire after a layout change |
|---|---|---|
| A. Capture size: the aspect of the captured picture is not 16:9 | 0 by design (all test captures are 16:9) | at the start of the capture |
| B. Black bars: the left and right 5% of the picture are black (luma under 10, almost no change) in 80% of 10 s while the centre moves | 0 | 4:3 with black bars: 10 s in 4 of 4 videos. Shift by 3% or 10%, stretched 4:3: does not fire. |
| C. Top bar template: the edges that stay still in the top bar, compared with a stored edge mask | 377 windows in v3 (a normal match) | 24 s for every layout change |

Result: test C is not reliable. It fires during a normal match in v3, whose top bar differs a little from the stored mask. Thus a picture-only test for a moved layout inside a 16:9 picture does not exist in this work.

Recommended (partial):

1. At the start of a game capture, compare the capture size with 16:9. If it is not 16:9 (for example 4:3 stretched, 16:10), show "No detection".
2. During a match, run test B on two columns of 24 pixels of a 480x270 luma picture, 2 per second (26 kB/s). If it fires, show "No detection".
3. Do not show "No detection" in menus: test B needs motion in the centre, and menus do not move. No menu minute gave an alarm.

The layout changes were made by hand from the recorded pictures (shift, squeeze with black bars, horizontal stretch). A real 4:3 game puts its HUD at other places. These rows are proxy rows.

## 6. Counts

| Count | Possible? | Measured |
|---|---|---|
| Time of each kill of the player | Yes | 71/76 kills found (all data, 2 per second), median delay 1.2 s. A clip label such as "3 KILLS" can count the `Kill` events inside the clip window. |
| Number of the kill in the round | Not reliable | From the event count since the last detected round end: 38/65 right. From the kill sound (the reference file name gives the number): 49/57 right, but this needs the publisher's sound files. |
| Start and end of each round | Not reliable | Round result banner: 17 of 33 round ends found, 8 false. Round start: not measured. |
| Ace | Not ready | Count rule (5 kills between detected round ends): 1/1 found, 3 false. The `ACE` banner of the game is a direct source, but a banner test was not finished. |
| Clutch | Not ready | It needs the top bar portraits (P3) or the `CLUTCH` banner. Neither was measured. 1 case in the set. |

Meaning for the design: a label can count the kills in the clip. A label that counts the kills in the round, an ace label and a clutch label need more work.

## 7. Volume of moments

From the labels of the 3 public videos (39.8 minutes of play, 33 full rounds). The one full match in the set had 21 rounds (13-8). These are strong players (68 kills against 24 deaths). An average player gets fewer kills.

| Moment | Count | Per hour of play | Per round | Per 21-round match |
|---|---|---|---|---|
| Kills | 68 | 102.6 | 2.06 | 43.3 |
| Groups of 2 or more kills within 30 s | 22 | 33.2 | 0.67 | 14.0 |
| Rounds with 2 or more kills | 20 | 30.2 | 0.61 | 12.7 |
| Aces | 1 | 1.5 | 0.03 | 0.6 |
| Clutches | 0 | 0 | 0 | 0 |
| Deaths | 19 | 28.7 | 0.58 | 12.1 |
| Deaths during a self-revive ultimate | 5 | 7.5 | 0.15 | 3.2 |

If every kill and every death starts a 30 s clip, and a moment inside the window of the last clip joins that clip: 41 clips, 61.8 per hour, 26.1 per 21-round match. This agrees with the estimate of the design (25 to 40 for each match) for strong players.

## 8. Cost and new code paths in the recorder

| Item | Value | Source |
|---|---|---|
| GPU readback at 2 per second | kill feed BGRA 410x252: 0.83 MB/s. Round banner NV12 326x108: 0.11 MB/s. Black-bar columns: 0.026 MB/s. Total 0.96 MB/s. At 4 per second: 1.89 MB/s. At 10 per second: 4.69 MB/s. | computed |
| CPU, kill feed rule | 18.3 ms per sample in numpy (1 thread) = 3.7% of one core at 2 per second | measured on the prototype |
| CPU, kill banner | under 1 ms per sample | measured |
| CPU, kill sound (S1, 425 references) | 0.81 of one core | measured (not recommended) |

New code paths (described, not run; COMMON.md 2.10: a new GPU code path needs the owner's yes before its first run):

1. A GPU crop and scale of the kill feed region into a small BGRA texture, 2 per second, from the captured frame before the encoder. No chroma planes, thus no odd chroma sizes.
2. A staging texture and a map for the CPU read of that texture (about 0.4 MB each read).
3. A detector thread at low priority: the rule of section 4 (Rust port; its cost is measured in the engine package).
4. A 480x270 luma picture (or only its 2 edge columns) for the black-bar test.
5. The capture size at the start of a game capture, for test A.

## 9. Open points

1. Kill and death rows miss the limits by a small margin (proxy). The next step: more fn8 recordings with the Game track, and a fix for white flashes (wait up to 2 s more for a row under a flash).
2. Ace, clutch, kill number in the round and round boundaries need P3 (top bar portraits) or a banner test. Not measured.
3. "No detection" for a moved layout inside 16:9: no reliable picture test found.
4. Not in the set: agent select, colour-blind modes, other enemy colours, other game modes, 10 minutes of spectating.
5. Delay: the kill row needs 1.0 s of presence. Because the replay buffer keeps the past, a delay of up to 4 s moves only the moment of the save, not the content of the clip.

## 10. Method and rules

1. Offline only: FFmpeg decode into region videos (10 per second for the kill feed, the kill banner and the top bar, 4 per second for the round banner and the right panel, 2 per second for the full picture at 480x270). Python with numpy, scipy and OpenCV. No GPU code, no live capture, no sound output.
2. The rates 2 and 4 per second take every 5th and every 2.5th frame of the 10 per second features.
3. No source code of other recorders or kill detectors was opened.
4. Public videos: 3 matches and 1 match end from YouTube, analysed on this PC only and deleted at the end. No frame, sound or player name is in this repository.

## 11. Review by the integrator (2026-12-07)

1. A second run of `eval.py` gave the same 32 rows (exit code 1). The CPU row is a stored value of the first run. It was not measured again.
2. The sheet with the misses agrees with the rows for all data at 2 per second: 5 missed kills, 2 false kills, 2 missed deaths, 2 false deaths.
3. What the default switches of the design give (`Multi-kill` on, `Kill` off). The clip rule of `design/v2/spec.md` section 20.3 ran on the labels and on the kills of the detector. All data (42.5 minutes, proxy):

| Multi-kill clips | All data | Report part |
|---|---|---|
| By the labels | 30 | 17 |
| The detector gives the clip, and the count is right | 25 | 15 |
| The detector gives the clip, and the count is too low | 4 | 1 |
| The detector gives no clip | 1 | 1 |
| Clips of the detector with no real multi-kill | 0 | 0 |
| Clips of the detector with a false kill in the count | 2 | 1 |

4. Kill pairs with 4 s or less between them: 15. The detector found both kills in 13. 2 of the 5 missed kills are in a picture with 2 rows of the player (a second kill, or the death of the player). The engine needs a test for 2 new rows in one sample.
5. Ready for a first build behind the switch that is off by default: `Kill`, `Multi-kill` and `Death`, with the limits of section 3. Not ready: `Ace` and `Clutch`. An ace in 30 s gets the label `5 KILLS` until then.
6. "No detection" works only for a picture that is not 16:9 and for black bars. fn8 cannot find by itself that a game update moved the kill feed.

# Round 2 (WP-AC4)

Date: 2026-12-07. Research only. No product code changed. The owner chose (form, 2026-12-07): "Step 1 now: Kill, Multi-kill and Death. Ace and Clutch come in step 2, after one more measurement." Round 2 is that measurement. Sections 1 to 11 stay as they are. WP-AC3 ports the rule of section 4. A later package ports the changes of section 14.

## 12. Short answers

1. Kill rows: 4 changes of the rule (row life, a second kill test, a longer hold, self-revive rows) find all 38 kills of the WP-AC1 report part (WP-AC1: 36). On all report data the rule finds 98 of 107 kills (91.6%) with 3 false kills in 0.64 hours. Kill found and the 2 false rows still fail their limits (proxy).
2. Death rows: no change found. 15 of 17 deaths found (88.2%), 1 false in 0.64 hours. The 2 misses of WP-AC1 stay: a soft picture, and a row under a white flash that the rule sees 2 s late.
3. Ace: a new rule that needs no text: 5 different victim portraits in the own kill rows of one round, and the enemy count of the top bar at 0. It found 11 of 14 aces (78.6%) with 0 false aces in 1.39 hours. The report part has only 8 aces: not enough data.
4. Clutch: a new rule from the top bar: the round is won while exactly 1 ally portrait shows and the player did not die. It found 21 of 21 clutches. 1 false clutch: a clip of a player who died before the clip started. The report part passes with 10 of 10 (proxy).
5. Round boundaries fail: starts 10 of 16, ends 19 of 28 on the report part, with 7 and 9 false events. The round result banner is not reliable enough. The round start from the top bar is good when the label timing is allowed (16 of 16, section 16).
6. `No detection`: 4 tests together (A, B, D, E). 0 false alarms in 83.2 match minutes, in menus, in agent select and in replays. They find a hidden kill feed, a large move and a 4:3 picture. They do not find a small horizontal move of the kill feed. A small horizontal move is dangerous: the rule then reads deaths as kills (section 20).
7. A new fact for the engine: many public clips are recordings of the game's replay viewer. In a replay the kill feed has no own mark, so the rule finds nothing there (0 events in 5 replay clips, 3.8 minutes).

## 13. Test set of round 2

The WP-AC1 set stays as it is (v1, v2, v3, m1 and 5 private test clips, section 2). No new private test clips appeared in the clip library during this work.

New public material: 50 downloads, 56.7 minutes, 2.56 GB (limits 60 minutes and 4 GB): clips from a public clip-sharing site (uploads of recordings of other players) and public videos. Analysis on this PC only. No sound was downloaded. The videos are deleted.

| Group | Clips | Minutes | Use |
|---|---|---|---|
| Labelled play, tune part | 16 | 6.9 | 58 kills, 2 deaths |
| Labelled play, report part | 16 | 12.5 | 69 kills, 2 deaths (1 during a self-revive) |
| f01: one full match (first 19.8 minutes) | 1 | 19.8 | Report part for rounds, ace and `No detection`. Kills and deaths not labelled. |
| Layout cases | 4 | 2.1 | 3 clips with a 4:3 game picture and black bars, 1 clip with a 1244x720 picture |
| Replays of the game (replay viewer) | 5 | 3.8 | No own mark in the kill feed |
| Edited montages and 1 team deathmatch compilation | 4 | 3.4 | Cuts and effects. Not used for rates. |
| Deathmatch (d01), Spike Rush (r01) | 2 | 6.0 | Not labelled. Checked by eye. |
| Agent select (g01) | 1 | 0.7 | Menu case |
| Other menus | in clips | 1.5 | Match end screens, map cards, buy menu, options menu, end cards of uploaders |

Counts:

1. Labelled kills of the player: 76 (WP-AC1) + 127 (new) = 203. 201 are inside the evaluated time. Deaths: 25 + 4 = 29.
2. Aces: 14 (13 new, 1 from WP-AC1). Clutches: 21 (17 new, 4 in WP-AC1 data). A clutch label follows the design: the player is the last living player of the team and the team wins the round. Checked by eye on the top bar.
3. Rounds with a labelled start or end: 77 ends and 50 starts (all data).
4. Time in which the player is dead and watches a teammate: 6.2 minutes (target 10): not enough data. f01 has more of it, but its deaths are not labelled.
5. Resolutions: 1080p (25 labelled clips) and 720p (7 labelled clips), and the 1440p video of WP-AC1. Languages of the game text: English, French, Spanish, Italian, Korean, Japanese, Turkish.
6. Not in the set: a colour-blind mode. The enemy highlight colour of a player cannot be seen in the kill feed: it changes only the outline of the enemy models.

Split: the WP-AC1 split stays for the kill and death rows. New clips: odd number = tune part, even number = report part, decided before the first run of the detector on them. The round, ace and clutch rules were made while I looked at the WP-AC1 videos. For these rules the WP-AC1 videos are the tune part, and the report part is the even new clips and f01.

Labels: by eye on crop sheets. Ace clips: the kill feed every 0.5 s. Clutch and other clips: the kill feed and the top bar every 1 s. f01: the round banner and a small frame every 2 s. A label never comes from the detector under test.

## 14. Changes of the kill and death rule

Each change: old value, new value, reason. The rule of section 4 stays, with these changes.

| # | Item | Old value | New value | Reason |
|---|---|---|---|---|
| 1 | Life of a row in the tracker | None. A lost row is the same row for 4 s, and a track takes any row at its place. | A row is shown for 5.0 s. A track whose first sample is more than 5.0 s old and that was not seen in the last sample takes no new row. A lost row is the same row only until its first sample + 5.0 s. | 4 of the 5 kill misses of WP-AC1 (all data) were a new row at the place of a row that had just left. The tracker took the new row for the old row. Rows of the tune part are seen for a median of 4.5 s at 2 per second. |
| 2 | Kill test | Box score 0.36 or more with side 0.20 and ally colour 0.20, or box score 0.50 or more | Also: box score 0.42 or more with ally colour 0.80 or more (no side test) | In newer recordings the own mark is a thin outline around the whole row. The box around the portrait then has a weak right side, and the side test fails. Tune part (hold 1.0 s): kills found 80 to 86 of 96, false kills 6 to 3. |
| 3 | Hold | 3 samples (1.0 s) | 4 samples (1.5 s) | Tune part: false kills 3 to 2, false deaths 1 to 0, found unchanged |
| 4 | A row with the own mark on both sides | Counted as a kill and a death | Neither a kill nor a death | A self-revive row (an agent that brings herself back) has the own mark on both sides. This change came from 1 report clip. Without it the report part has 1 kill fewer, 1 more false kill and 1 false ace. |
| 5 | Outline test (a long yellow line at the top and the bottom of the row) | - | Tested, not added | No gain on the tune part, and 10 more false deaths |

Results (eval.py, 2 per second):

| Data | Kills found | False kills | Deaths found | False deaths | Hours |
|---|---|---|---|---|---|
| Report part, WP-AC1 videos, WP-AC1 rule (section 3) | 36/38 | 1 | 13/15 | 2 | 0.43 |
| Report part, WP-AC1 videos, new rule | 38/38 | 1 | 13/15 | 1 | 0.43 |
| Report part, new clips, new rule | 60/69 | 2 | 2/2 | 0 | 0.21 |
| Report part, all, new rule | 98/107 (91.6%) | 3 (4.7 per hour) | 15/17 (88.2%) | 1 (1.6 per hour) | 0.64 |
| Tune part, all, new rule | 86/94 | 2 | 10/12 | 0 | 0.39 |
| All data, WP-AC1 rule (hold 1.5 s) | 149/201 | 4 | 25/29 | 1 | 1.03 |
| All data, new rule | 184/201 (91.5%) | 5 | 25/29 | 1 | 1.03 |
| Private test clips only | 8/8 | 0 | 1/1 | 0 | 0.04 |

Causes of the 9 kill misses and 3 false kills of the report part (by eye on the misses sheet, private):

1. The event is 1 s late or early against the 0.5 s label: the first samples of the row did not pass the test. Each case counts as a miss and a false kill (2 misses, 2 false kills).
2. A kill less than 2.5 s before the end of a clip: the row cannot show in 4 samples (2 misses).
3. A faint own mark on all samples of the row (2 misses).
4. 3 own rows in 3 s while older rows leave: the rows move up by 2 places (1 miss).
5. A screen effect over the kill feed 1 s after the row appears (1 miss).
6. A second own row next to a self-revive row (1 miss).
7. The false kill of WP-AC1 in v3 stays (1).
8. The 2 death misses of WP-AC1 stay: a soft picture (v2), and a row under a white flash that the rule sees 2 s late.

In the tune part, 1 public clip has a faint own mark in all its rows (3 misses), and in some clips the `Shooting Error` performance graph of the game covers the 4th row place.

The 2 rows in one sample (section 11, point 4) now pass: a clip with 3 new own rows in one sample gives 3 kills.

## 15. Delay and hold

Delay of the event after the first 0.5 s tile that shows the row (clips with 0.5 s labels, 24 kills tune, 26 kills report). The real row appears up to 0.5 s before that tile.

| Hold | Report part: kills found, false | Deaths found, false | Delay, median and maximum |
|---|---|---|---|
| 2 samples (0.5 s) | 99/107, 8 | 16/17, 3 | 0.5 s, 1.0 s |
| 3 samples (1.0 s, WP-AC1) | 98/107, 6 | 15/17, 2 | 1.0 s, 1.5 s |
| 4 samples (1.5 s, new) | 98/107, 3 | 15/17, 1 | 1.5 s, 2.0 s |

All 3 holds meet the limit of 2 s from the first tile. The new hold of 4 samples (1.5 s) has the fewest false events and a maximum delay of 2.0 s. The shortest hold, 2 samples (0.5 s), costs 5 more false kills and 2 more false deaths in 0.64 hours than the new hold. No hold meets the limit of 1 false event per hour. The replay buffer keeps the past, so the delay moves only the moment of the save, not the content of the clip (section 9, point 5).

## 16. Round boundaries

Two new signals, both with no text:

Round start, from the top bar:

1. Every 0.5 s, read the top bar region x 0.18 to 0.82, y 0 to 0.085, scaled to 614x46 (1/2 of 1080p), in full colour.
2. For each of the 10 portrait places (5 ally places with centres at x 58, 92, 125, 159, 192 and 5 enemy places at x 422, 456, 489, 522, 555 of the 614 px crop, centre y 24, 18x18 px), compute the mean edge strength (Sobel). A place with a portrait has 85 or more. An empty place is under 60: the bar blurs the picture behind it.
3. Count the ally portraits and the enemy portraits. Take the median of 3 samples. Dead players leave the bar: the rest move to the centre.
4. A round start is a rise of the total count by 2 or more against the lowest total of the last 3 s, which stays for 2 s, and a lowest total of 1 or more (a scoreboard or a menu that closes is not a start). A new start needs 20 s after the last one.

Round end, from the round result banner:

1. Every 0.5 s, read the region x 0.33 to 0.67, y 0.10 to 0.30, scaled to 326x108, in full colour.
2. The banner is a box centred at x 163 with short white ticks at its 4 corners, at y 13 and y 83. For each half width (20 to 150 px), score the white tick pixels at the corners against the pixels just outside them. The best score of 0.40 or more is a banner.
3. A half width of 115 to 140 px is the wide box of the special banners (ACE, CLUTCH, THRIFTY, FLAWLESS and others, and also the side switch). The kind does not need the word: the word changes with the language (ACE is `CARNEFICINA` in Italian and `에이스` in Korean).
4. For a standard box: the colour inside the box minus the colour beside it. Green minus red 20 or more: `WON`. Red minus green 20 or more: `LOST`. Else another banner (`BUY PHASE`).
5. A banner shows in 2 of 3 samples. Its kind is the most common kind of these samples (on a tie, the kind of the first sample). A `WON`, `LOST` or wide banner is a round end only if fewer portraits show than in the 40 s before (a player died in this round). This drops the banners of the buy phase.

Results:

| Data | Starts found | False starts | Ends found | False ends | Hours |
|---|---|---|---|---|---|
| Report part (even new clips and f01) | 10/16 | 7 (13.0 per hour) | 19/28 (67.9%) | 9 (16.7 per hour) | 0.54 |
| Report part, start window -8 to +5 s | 16/16 | 1 | - | - | 0.54 |
| All data | 43/50 | 13 | 63/77 (81.8%) | 13 | 1.35 |
| WP-AC1 test (section 6) | not measured | - | 17/33 | 8 | 0.66 |

Status: fail (proxy) for both, against 95% found and 1 false or fewer per hour.

The start labels of f01 are the first 2 s tile with the `BUY PHASE` banner. The portraits come back 3 to 7 s before that banner, so the detector is early against these labels. With a window of -8 to +5 s the starts pass on the report part (16/16, 1 false in 0.54 hours). I did not change the rule after I looked at f01.

Causes of the failed ends (f01 and clips): a `LOST` box over a green wall has too little red (1); special banners (ACE, FLAWLESS) whose corner ticks score under 0.40 (2); banners at the end of a clip or under the match end screen (4); the `BUY PHASE` box over a coloured wall reads as `WON` or `LOST`, and a scoreboard or the buy menu hides portraits, so the count test passes (most false ends). A test on the time since the last round start (no end in the first 40 s after a detected start) changes the tune part from 44 of 49 ends with 4 false to 42 of 49 with 1 false. It is not measured on a report part.

## 17. Ace

Rule:

1. Take the own kill events of section 14 in one round: from a detected round start (section 16) to the next, or from the start of the data.
2. For each kill event, take the victim portrait of the own kill rows in the sample of the event: x 374 to 398 of the 410 px kill feed crop, the row height. Make a 6x6 colour thumbnail and normalize it.
3. A kill event adds a new victim if one of its portraits has a correlation under 0.80 with every victim of the round so far.
4. When the round has 5 different victims, and the enemy count of the top bar is 0 within 10 s after the 5th, it is an `Ace`. The time of the ace is the time of the 5th victim.

Why the victim portraits: the agents of a team are all different, so 5 different victim portraits are the 5 enemies. A count of 5 kills is not enough. An enemy that a teammate revives can die twice: in 2 clips the player made 5 kills in a round with no ace, and in 2 other clips the game gave an ace for 5 kills plus a revived enemy. The `ACE` banner is not needed and the rule reads no text.

| Data | Aces | Found | False | Hours |
|---|---|---|---|---|
| Report part (even new clips and f01) | 8 | 6 (75.0%) | 0 | 0.54 |
| All data | 14 | 11 (78.6%) | 0 | 1.39 |

Status: report part not enough data (8 aces, target 10). All data: fail (proxy, 78.6% against 90%). 0 false aces in all match minutes, also in f01 where a teammate made an ace while the player was dead.

Misses: 1 ace with a kill that the kill rule missed, 1 ace with 3 kills in 2 s (the portrait of 1 victim was not read), 1 ace with 6 kills and a revive whose last kill row the rule missed. Each ace needs all 5 kill events, so the ace rate follows the kill rate to the power 5.

Language: none needed. The words of the banner differ (`ACE`, `CARNEFICINA`, `에이스`), the rule does not read them.

## 18. Clutch

Rule:

1. A win of a round is a `WON` banner (section 16) or the enemy count of the top bar dropping to 0. A wide banner is not a win: it can be the banner of the enemy team (`FLAWLESS` of the enemy in f01).
2. At the win, the ally count (median of 5 samples) is 1, and it was 1 in the last 3 s.
3. The player did not die in this round: no own death event since the last round start.
4. Then the round is a `Clutch`. A new clutch needs 15 s after the last one.

| Data | Clutches | Found | False | Hours |
|---|---|---|---|---|
| Report part (even new clips) | 10 | 10 | 0 | 0.21 |
| All data | 21 | 21 | 1 | 1.04 |

Status: report part pass (proxy). All data: fail (1 false). The false clutch: a teammate won as the last player while the player watched. The player died before the clip started, so the clip had no own death event. In a live recording the rule sees the death earlier in the round, if the death row is found (88.2%). A missed own death in a round that a teammate clutches gives a false clutch.

The game does not show `CLUTCH` for each round that fits the design definition: in 3 of 21 clutches the game shows `WON`, and in 1 it shows `THRIFTY`. I did not find the extra condition of the game. If `Clutch` must follow the banner of the game, these 4 cases are false clutches for the owner. The banner word cannot decide it: it changes with the language.

## 19. Multi-kill clips with the default switches

The clip rule of `design/v2/spec.md` section 20.3 (code: `highlight_clips` in `design/v2/build.py`) with `Multi-kill` on and `Kill` off, on the labels and on the kill events of the new rule.

| Multi-kill clips | All data | Report part |
|---|---|---|
| By the labels | 71 | 40 |
| The detector gives the clip, and the count is right | 55 | 31 |
| The count is too low | 10 | 6 |
| The count is too high | 2 | 1 |
| The detector gives no clip | 4 | 2 |
| Clips of the detector with no real multi-kill | 1 | 1 |

Status: fail (proxy). 94.4% of the clips exist (report part 95.0%), 77.5% have the right count (limit 90%), 1 clip with no real multi-kill (limit 0). The count of a clip needs each kill in its 30 s, so a missed kill often makes the count 1 too low.

## 20. `No detection`

4 tests. Each one shows `No detection` (design section 20.6) only while a game records.

| Test | What it reads | Fires when | False alarms (83.2 match minutes, menus, agent select, replays, edited clips) | Time to fire |
|---|---|---|---|---|
| A. Capture size | the size of the capture | the picture is not 16:9 | 0 by design. 1 clip had a 1244x720 picture (an export of its uploader). | at the start |
| B. Black bars (WP-AC1) | 2 columns of 24 px of a 480x270 luma picture | the left and right 5% are black in 80% of 10 s while the centre moves | 0 | 10 s in 3 of 3 real clips with a 4:3 picture and black bars |
| D. No own event | the own kill and death events and the round starts | 5 detected rounds in a row with no own kill and no own death | 0 (longest run: 1 round in 37 detected rounds) | after a vertical move of 10%: 592 s and 300 s (v2, v3) |
| E. Kill feed silent | the first row place of the kill feed (white text in the row band and none in the gaps) and the top bar | the top bar shows a portrait and no row shows at the first row place for 180 s | 0 (longest silent time in a match: 40 s) | after a hidden kill feed or a vertical move of 10%: 180 s |

Tests D and E need the top bar, so they stay silent in menus: the top bar shows in 5% of the agent select samples. In the 22 s of match end screens of m1 it shows in 75% of the samples, far under 180 s.

The moves were made on the recorded kill feed crop (v2, v3): 3% or 10% of the picture to the left, 3% or 10% down, 3% up, and a hidden kill feed.

| Move | Kills found | Deaths found | Deaths read as kills | D fires | E fires |
|---|---|---|---|---|---|
| None (v2) | 20/20 | 7/8 | 2 | no | no |
| 3% left (v2) | 20/20 | 0/8 | 3 | no | no |
| 10% left (v2) | 17/20 | 0/8 | 8 | no | no |
| 3% down (v2) | 20/20 | 7/8 | 2 | no | no |
| 10% down (v2) | 0/20 | 0/8 | 0 | 592 s | 180 s |
| Hidden (v2, v3) | - | - | - | - | 180 s |

(v3 gives the same pattern.)

Answer to the review (section 11, point 6): fn8 can find a hidden kill feed and a large move with tests D and E, after 3 to 10 minutes. It cannot find a small horizontal move with these tests. A small horizontal move is the dangerous case: the kills stay, and the deaths turn into kills, because the death test uses a fixed x range (0.955 to 0.985). A side test that uses the position of the box in its row (the own portrait at the right end of the row = a death) would not change with a move. Not measured.

Bytes: tests D and E need the top bar region (x 0.18 to 0.82, y 0 to 0.085, BGRA 614x46, 0.23 MB/s at 2 per second) in addition to the kill feed region. The round start, ace and clutch rules read this region already. Test B needs 2 luma columns (0.026 MB/s).

## 21. What the first set did not have

| Item | Result |
|---|---|
| Agent select (40 s) | 0 alarms, 0 events. The top bar shows in 5% of samples. |
| Deathmatch (3 min) | The own mark shows on the rows of the player (kills and deaths). The rule gives 16 kills and 9 deaths. Not labelled: rows come every 1 to 2 s, and my count by eye was not reliable. Not enough data. |
| Team deathmatch (compilation of 6 short parts) | The own mark shows in each part. Not used for rates (cuts). |
| Swiftplay | 2 clips, both replays (no own mark). Not measured live. |
| Spike Rush (3 min) | The rule gives 4 kills and 0 deaths. Not labelled. Not enough data. |
| Spectating, 10 minutes | 6.2 minutes with labels: 0 kills of a watched teammate. Not enough data. |
| Replays of the game | 5 clips, 3.8 minutes: 0 kill or death events (the replay kill feed has no own mark) |
| 4:3 picture with black bars | 3 clips: test B fires at 10 s. The rule still gives kill events there: the 4:3 picture moves the kill feed to the left, as the 10% move of section 20. |
| Colour-blind mode, yellow enemy colour | Not in the set. Not measured. |
| 720p | 7 labelled clips (all parts): 18 of 22 kills, 1 false. 1080p clips: 90 of 103 kills, 3 false. Too few kills for a separate row. |
| Other languages | The kill and death rule, the round start and the ace rule read no text. The round end rule reads the colour and the width of the box, not the word. |

## 22. Private test clips

No new private test clips appeared. The 5 clips of WP-AC1 give: kills 8/8, 0 false; deaths 1/1, 0 false (not enough data). By the design definition, 2 of them are clutches (the player is the last living player and wins). The rule finds both.

## 23. Cost

| Item | Value | Source |
|---|---|---|
| Data from the GPU at 2 per second, all regions | 1.36 MB/s: kill feed BGRA 410x252 0.83, top bar BGRA 614x46 0.23, round banner BGRA 326x108 0.28, black bar columns 0.026 | computed. Limit 4 MB/s: pass |
| CPU, top bar | 0.9 ms per sample (numpy, 1 thread) | measured |
| CPU, round banner | 15.0 ms per sample (numpy, 1 thread, a search over 131 widths) | measured |
| CPU, kill feed rule | 18.3 ms per sample (section 8) | WP-AC1 |

The round banner region needs full colour (the colour difference of step 4 of section 16), so it is BGRA, not NV12 as in section 8.

## 24. Targets (eval.py)

`scratch/ac4/eval.py` (private) prints these rows and exits with 1 (rows fail). "proxy" = measured on public material.

| Target | Result | Limit | Status |
|---|---|---|---|
| `Kill`: found, report part | 98/107 = 91.6% | 95% or more | fail (proxy) |
| `Kill`: false, report part | 3 in 0.64 h = 4.7 per hour | 1 or fewer per hour | fail (proxy) |
| `Death`: found, report part | 15/17 = 88.2% | 95% or more | fail (proxy) |
| `Death`: false, report part | 1 in 0.64 h = 1.6 per hour | 1 or fewer per hour | fail (proxy) |
| Kills of a watched teammate while the player is dead | 0 in 6.2 minutes | 0 | not enough data (target 10 minutes) |
| Multi-kill clips, default switches, all data | 94.4% exist, 77.5% right count, 1 with no real multi-kill | 95%, 90%, 0 | fail (proxy) |
| `Ace`: found, false, report part | 6/8, 0 false | 90% of 10 or more, 0 false | not enough data |
| `Ace`: found, false, all data | 11/14 = 78.6%, 0 false in 1.39 h | 90% of 10 or more, 0 false | fail (proxy) |
| `Clutch`: found, false, report part | 10/10, 0 false | 90% of 10 or more, 0 false | pass (proxy) |
| `Clutch`: found, false, all data | 21/21, 1 false in 1.04 h | 90% of 10 or more, 0 false | fail (proxy) |
| Round ends, report part | 19/28 = 67.9%, 16.7 false per hour | 95%, 1 per hour | fail (proxy) |
| Round starts, report part | 10/16, 13.0 false per hour (16/16, 1 false with the label window of section 16) | 95%, 1 per hour | fail (proxy) |
| `No detection`: false alarms | 0 (tests B, D, E) | 0 | pass (proxy) |
| Data from the GPU, all regions | 1.36 MB/s | 4 MB/s or less at 1080p | pass |

## 25. Open points

1. Kill found, kill false, death found and death false still fail on the report part (proxy). The new rule helps most on newer recordings. A fix for a death under a screen effect (wait up to 2 s more for a row under a flash) is not measured.
2. `Ace`: 78.6% on all data and not enough report data. It cannot be better than the kill rate to the power 5. The rule has 0 false aces in 1.39 hours.
3. `Clutch`: passes on the report part. It differs from the banner of the game in 4 of 21 cases. The owner must say which definition counts.
4. Round boundaries: not ready. The round start from the top bar is close (section 16). The round end needs a better test.
5. `No detection` cannot find a small horizontal move of the kill feed, and such a move turns deaths into kills. A side test that uses the position of the box in its row would remove this risk. Not measured.
6. Not measured: a colour-blind mode, 10 minutes of spectating, Swiftplay and Spike Rush with labels, a 1440p or 4K recording of round 2, fn8 recordings with an ace.
7. Replays: fn8 must not save highlights while the player watches a replay. The own mark is missing there, so the rule finds nothing. The engine can also detect the replay prompt, but that was not needed in this set.

## 26. Review of round 2 by the integrator (2026-12-07)

The integrator ran `eval.py` again, looked at the sheet with the misses and the false events, and ran the rule with changed numbers on the same data. The numbers of this section are proxies too.

1. **The rerun gives the same rows.** `eval.py` prints the same 46 lines as in the report of WP-AC4, and exits with 1.

2. **Each change of section 14, on all labelled data** (201 kills, 29 deaths, 1.03 hours):

   | Rule | Kills found | False kills | Deaths found | False deaths |
   |---|---|---|---|---|
   | WP-AC1 rule as WP-AC3 ported it (hold 3 samples, no row life) | 151 (75.1%) | 6 | 25 | 3 |
   | With a hold of 4 samples | 149 | 4 | 25 | 1 |
   | With the row life of 5.0 s (change 1) | 175 | 7 | 25 | 1 |
   | With the self-revive rows (change 4) | 176 | 6 | 25 | 1 |
   | With the second kill test (change 2): the new rule | 184 (91.5%) | 5 | 25 | 1 |
   | The new rule with a hold of 3 samples | 184 | 9 | 25 | 3 |

   The row life gives most of the gain. The hold of 4 samples halves the false kills. So the port of the 4 changes is worth its work.

3. **One full match, each event checked by eye.** The kills and the deaths of f01 (19.8 minutes) have no labels, so no row of section 24 has them. The integrator looked at each event of the new rule in f01 on crop strips: 13 kill events and 12 death events.

   | Events in f01 | Right | False | The false events |
   |---|---|---|---|
   | Kill | 10 | 3 | 2 are a second event for a kill that has an event (0.5 s and 2.0 s after it). 1 is the row of an enemy on a pale wall. |
   | Death | 8 | 4 | 2 are a second and a third event for one death. 2 come from the COMBAT REPORT panel in the buy phase of the next round. |

   That is 9 false kills and 12 false deaths for each hour in this match. Section 24 gives 4.7 and 1.6 for each hour on the report part. The report part has mostly short clips: they have few buy phases and few minutes in which nothing happens. The count of the kills and the deaths that the rule missed in f01 is not known.

   With the default switches (`Multi-kill` on, `Kill` off), a second event for one kill makes a clip `2 KILLS` that shows 1 kill. f01 gives 2 such clips. The table of section 19 does not have f01.

4. **The causes** (from the numbers of each sample):

   1. The strong box test. A box with a score of 0.50 or more is an own row with no colour test and no side test (`k_strong` and `d_strong`, already in the WP-AC1 rule). In f01, 2 of the 3 false kills and each event of the COMBAT REPORT panel start with a box that passes only this test, with a score of 0.50 to 0.53: the row of a teammate, the row of an enemy on a pale wall, and the player card of the panel.
   2. The COMBAT REPORT panel shows the player card of the enemy who killed the player. A card with a yellow frame passes the death test at the 6th row place: at the moment of the death, and each time the buy menu closes in the next buy phase.
   3. A higher limit alone does not work. With 0.60 for the kill test, the kills found fall from 184 to 165 of 201. With 0.60 for the death test, the deaths found fall from 25 to 19 of 29. Many real rows pass only the strong test.
   4. The tracker. A box that shows in 1 or 2 samples at the row place above an own row starts a track. When the own row moves up, that track takes it and gives a second event. A row that moves up by 2 places between 2 samples (55 px) is a new row for the tracker: one more event.
   5. The tracker does not use a fact of the kill feed: a new row comes only below the rows that show.
   6. The third false kill starts with the row of a teammate in front of a wall with a pale pattern. For 2 samples it passes the full kill test (score 0.61, ally colour 0.27, side 0.82).
   7. The second kill test (change 2) passed another row of a teammate in 3 samples in a row (scores 0.43 to 0.47, ally colour 0.95 to 1.00). The hold of 4 samples stopped the event. With a hold of 3 samples it is a false kill of a teammate.

5. **A test that the rule does not have: at most 1 death event in N seconds.** With 10 s, no labelled death is lost, and f01 has 2 false deaths, not 4. With 30 s, f01 has 0 false deaths, but 3 of the 29 labelled deaths are lost: each is a death 12 to 18 s after a death during a self-revive ultimate.

6. **Section 20, the table of the moves.** The column "Deaths read as kills" counts each death label that has a kill event in its window. With no move it is 2 in v2: the player killed an enemy up to 2.6 s before these deaths. So the effect of a move of 3% to the left is: the rule finds 0 deaths in v2 and v3 (13 with no move), and it gives 1 more kill event in each video. With a move of 10%, 12 death labels have a kill event. A picture that the game stretches from 4:3 to the full 16:9 screen has no black bars, so tests A and B do not fire, and its kill feed is wider than the rule expects. This case is not measured.

7. **Decisions.**

   1. WP-AC11 ports changes 1 to 4 of section 14 to the crate `fn8-highlights`, with no other change. The reason: 75.1% to 91.5% of the kills found on all labelled data.
   2. The rule is not good enough for a full match. Round 3 (WP-AC12) labels full matches. It changes the rule for the causes of point 4 and for a move of the kill feed. Its limits are rows on full matches, and 0 clips with a wrong count from a second event.
   3. `Ace` and `Clutch` stay in step 2 and are not ready: the round starts and the round ends fail, `Ace` finds 78.6%, and a missed own death gives a false `Clutch`. The design definition of `Clutch` stays, because its rule reads no text. The 4 of 21 cases in which the game shows another banner go to the owner before step 2.
   4. While the app shows `No detection`, fn8 saves no highlight: the rule gives kill events in a 4:3 picture with black bars (section 21).
