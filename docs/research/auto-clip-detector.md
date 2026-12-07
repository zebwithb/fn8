# Auto-clip detector for Valorant: measurement (WP-AC1)

Date: 2026-12-07. Research only. No product code changed.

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
