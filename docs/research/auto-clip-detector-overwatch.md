# Auto-clip detector for Overwatch 2: measurement, round 1 (WP-AC16)

Date: 2026-12-07. This document is research. It adds no product code. The tools and the data are in `scratch/ac16/` (private, not in git).

Each number from a public video is a `proxy`: the video is compressed, and it is not a frame of the fn8 recorder. `E` is an elimination, `F` is a final blow, and `D` is a death of the player.

Section 18 is the review of round 1 by the integrator, with the decisions.

## 1. Short answers

**Is the picture method ready for this game? No, not in round 1.** The rule was frozen. Then it ran 1 time on 4 full matches that nobody looked at before (0.89 hours).

| Kind | Found | Late | False | Limit | Result |
|---|---|---|---|---|---|
| E, elimination | 99 of 102 (97.1%) | 0 | 11 (12.3 for each hour) | 95% found, 1 false for each hour | not ready: too many false events |
| F, final blow | 33 of 46 (71.7%) | 0 | 1 (1.1 for each hour) | the same | not ready: too many misses |
| D, death | 22 of 25 (88.0%) | 0 | 2 (2.2 for each hour) | the same | not ready: misses and false events |

The rule also gave 3 events in the spans in which the player does not play (the limit is 0).

**Question 1: which sign gives each event, and how good is a rule for it?**

1. E: the red box of the notice below the crosshair. It needs no name and no kill feed. The rule finds 97% of the boxes. The false events come from the part of the rule that follows a box from sample to sample (5 of 11), from `ASSIST` boxes (4 of 11) and from the start of the kill cam (2 of 11). They do not come from the sign.
2. F: the red box, and a row of the kill feed with the name of the player as the killer. The red box is the same for a final blow and for an elimination that a teammate finished. The kill feed has no mark for the rows of the player. Thus F needs the name test of section 5, and the name test is the weak part: 13 of 46 final blows were missed.
3. D: the grey box `YOU WERE ELIMINATED BY` at the same place. 3 of 25 were missed because the box is half-transparent and the background changes its colour.

**Question 2: which parts of the picture, and are 2 samples each second enough?** 3 parts, together 11.6% of the frame (section 6). 2 samples each second are enough for E and D: no miss came from the rate. 4 samples each second gave 2 more F of 57 with the changed rule, and they made the frozen rule worse (17 false E in place of 11).

**Question 3: what breaks the rule?** Measured: a bright background behind a box, `ASSIST` boxes, the first second of the kill cam, 2 boxes of the same width, and a name picture that is not the name. Not measured: other team colours, HDR, other shapes of the picture, other languages, the mode that hides names (section 11).

**Question 4: what must the owner decide?** Section 15. The most important decision: is a `Kill` an elimination or a final blow? E gives 107 events and 43 `Multi-kill` clips for each hour of play. F gives 53 events and 16 clips for each hour. E is the kind that the picture method can reach. F is the kind that it does not reach in this round.

**After the look at the misses** I changed the rule (9 changes, section 10). This result is not clean for the 4 matches. A fifth match that the changed rule did not see gave: E 20 of 21 with 0 false, F 8 of 11 with 0 false, D 7 of 7 with 0 false, and 0 events in the spans. It is 1 match of 11.6 minutes. It shows the direction. It does not prove a limit.

## 2. Words for the screen elements

| Word | What it is |
|---|---|
| Elimination | The game gives it to each player who did damage to a target that dies. Players say "elim". |
| Final blow | The last hit on a target. The scoreboard counts it apart. |
| Assist | The notice shows a red box with the word `ASSIST` when the player helped with an elimination. The box shows alone, or together with the elimination box of the same target. |
| Activity feed | The word of the publisher for the notices below the crosshair. This document says "the notice". |
| Kill feed | The rows at the top right: killer, weapon or ability, arrow, target. One row for each final blow of any player. |
| Team status indicator | A counter `N vs N` above the kill feed. It came with the patch of 2026-08-11. |
| Multi-kill line | `DOUBLE KILL` to `SEXTUPLE KILL`, above the boxes. It came with the patch of 2026-08-11. |
| Kill cam | After a death, the game shows the last seconds from the view of the killer. |
| Death spectating | After the kill cam, the game shows the view of a teammate until the respawn. |
| Play of the Game | After the match, the game shows the best play of one player from the view of that player. |
| Name plate | The name of the player below the health bar, at the bottom left. |

The patch of 2026-08-11 changed 3 signs (the patch notes of the publisher, "In-Combat Feedback Improvements": `https://overwatch.blizzard.com/en-us/news/patch-notes/live/2026/08/`):

1. A number in the red box: the part of the damage to the target that the player did, in percent.
2. The team status indicator. It moves the kill feed down by 0.054 of the height of the frame. A switch turns it off (Gameplay, HUD, `Show Team Status Indicator`).
3. The multi-kill line, and an icon before the name of the killer in the kill feed row of a multi-kill.

2 matches of the test set show none of the 3 changes (their recording is older than the patch, or the switches are off). The other 6 matches show them.

## 3. Test set

8 public videos, 104.7 minutes, 1080p at 60 frames each second, no sound, upload dates from 2026-08-11 to 2026-12-07. Each video is one full match from its start, with 5 players in each team and the default colours. The private list of the downloads has each address, date, size and time window.

| Part | Matches | Uploaders | Hours | E | F | D | Spans in which the player does not play |
|---|---|---|---|---|---|---|---|
| Tune part | 3 (ranked 2, unranked 1; a damage hero, a support, a hero with 2 forms) | 2 | 0.65 | 62 | 35 | 17 | not labelled |
| Report part, first run (r1 to r4) | 4 (ranked 1, unranked 3; a tank 2 times, a damage hero, a support) | 2, not in the tune part | 0.89 | 102 | 46 | 25 | 7.4 minutes |
| Report part, added match (r5) | 1 (unranked, a damage hero) | 1 of the 2 | 0.19 | 21 | 11 | 7 | 2.2 minutes |
| Private test clips | 1 clip of play (29 s, practice range), 3 clips of a menu | | 0.03 | 8 | 8 | 0 | 0 |

1. The labels are by eye, by one reader, before a run of a rule on that match. The notice was read on a grid of 1 s for all minutes. The kill feed was read on a grid of 3 s for all minutes, and at full size 1.0 s after each E label.
2. Weak points of the set. 4 of the 5 report matches are from one uploader: they have the same player name and the same settings. The report part has 2 changes of the hero (one match). The tune part has 1.
3. The first run had 7.4 minutes in which the player does not play. The brief asks for 8 minutes. The plan of the downloads, written before the first download, gives the last video to a fifth report match in this case. I labelled r5 by eye before a rule ran on it. At that time I knew the causes of the misses of r1 to r4. With r5 the report part has 9.6 minutes.
4. Because r5 took the last video, no clip with other team colours was measured.

## 4. What the signs are (checked facts)

1. **The red box (N1).** One box for each elimination: a skull icon, the name of the target and, after the patch, the damage number. A box stays about 2.5 s. A new box comes at the top and moves the older boxes down. I saw 3 boxes at most: a fourth notice removed the oldest box (1 case). I found no difference between the box of a final blow and the box of an elimination that a teammate finished: colour, icon and size are the same. The number does not show a final blow: a final blow had the number 2, and an elimination that a teammate finished had the number 66.
2. **The multi-kill line (N2).** It counts eliminations, not final blows: a line for 5 had 4 final blows of the player and 1 of a teammate. It moves the boxes down by about 44 lines. The rule does not read it.
3. **Other notices at the same place (N3).** Counts by eye in the 5 report matches:

| Notice | Count | Looks like |
|---|---|---|
| The red box of the killer in the kill cam, with the name of the player or of a teammate | 32 | an elimination box with no number |
| The red boxes in the Play of the Game | 19 | elimination boxes. In 2 matches it was the play of the player. |
| `ASSIST` box with no elimination | 17 | a red box of the same size with another icon |
| `ASSIST` box together with the elimination box of the same target | not counted | 2 red boxes of the same width |
| Box of an object (a turret, a mine, a platform) | 8 | a wide red box with the skull |
| Eliminations that the game gave to the player after the death, before the kill cam | 2 | a real elimination box |
| A grey death box of another player inside the kill cam | 1 | the death box |

   Not counted: red and blue status notices with pointed ends, blue `PROTECTED BY` and `SAVED BY` notices (8 in one match), white prompts, the orange `CHANGE HERO` prompt.
4. **The kill feed (K1, K2).** A row has no mark for the player: the glow at the left end shows at rows of each player. A row with the player as the target is not a safe sign of a death: it also shows when an object of the player is destroyed. Thus D comes from the grey box.
5. **The name plate (H1).** The name does not change when the hero changes. The rule uses no hero icon, so a change of the hero has no effect: after the first change of the hero, 13 of 13 final blows were found (7 in a report match, 6 in a tune match). While the game shows the view of a teammate, the bottom left still shows the HUD of the player. Thus the bottom left is not a test for "the player does not play now".
6. **The views (V1).** The kill cam, the view of a teammate and the Play of the Game have a thin light line across the frame, below the top band. It crosses the kill feed part. The rule uses this line as the test for "this is not the play of the player".

## 5. The rule that was measured (frozen)

File: `scratch/ac16/rules_ow.py`, frozen copy `rules_ow.frozen.py` (sha256 starts with `8143bb77`). All sizes are for a frame of 1080 lines. The rule scales each part to this size.

1. **Colour maps of the notice part.** Red map and grey map. For each line, the rule takes the run of the box colour from the centre column to the 2 sides. Lines with the same run make a box of 24 to 34 lines.
2. **Elimination box.** Red, 84 to 300 px wide, with white text. Icon score = width of the icon / height of the icon + the white part of its 4 corners. The skull has 1.25 or more (mean of the samples from 0.5 s after the first sample). The rule gives E 0.5 s after the first sample. The time of the event is the first sample.
3. **One event for one box.** A box of a later sample is the same box if its width differs by 8 px or less. A box lives 3.5 s at most. It is gone after 1.0 s with no sample.
4. **Views.** A bar line is a line with 70% or more of its columns light, in lines 60 to 140 of the kill feed part, in 2 samples in a row. The rule gives no E if a bar line showed from 4.0 s before the box to its event.
5. **Death box.** Grey (each colour 185 or more, largest minus smallest 24 or less), 240 to 422 px wide, with dark text. The rule gives D at the first sample. It gives no second D for 6.0 s.
6. **Name picture.** The rule turns the hud part by 3.6 degrees, makes a map of white, and keeps the low values of the last 12 samples (1 each second). The lowest group of lines with text, 8 to 18 lines high, is the name. The first name must stay for 3 s. Another name takes its place only after 30 s. The picture stays in memory. It goes to no file and no log.
7. **Own row.** While a red box shows, and for 2.0 s after it, the rule compares the name picture with the map of white of the kill feed part (a normalized correlation; the name picture whole, and cut by 14, 28 and 42 px at the left). A score of 0.60 or more, with the end of the name left of column 600, is a row with the player as the killer.
8. **Final blow.** A new own row from 1.5 s before to 2.0 s after the first sample of an elimination box gives F for that box.
9. **Object.** A red box of 301 px or more with the skull is an object. An own row 2.0 s or less from it is the row of the object, not a final blow.

Which settings change each test: steps 1, 2 and 5 use fixed colour values (the team colours of the game). Steps 3, 4, 6, 7 and 8 use shapes and places. Step 6 needs the name plate at its default place.

## 6. The parts of the picture

| Part | Fractions of the frame (x0, y0, x1, y1) | 1080p | 1440p | Rate | Bytes for each second at 1080p | What it is for |
|---|---|---|---|---|---|---|
| notice | 0.390, 0.675, 0.610, 0.858 | 422 x 198 | 563 x 264 | 2 | 668,448 | E and D |
| feed | 0.660, 0.025, 0.999, 0.225 | 651 x 216 | 868 x 288 | 2 | 1,124,928 | F (the first 4 rows), and the bar line of the views |
| hud | 0.102, 0.870, 0.239, 0.930 | 263 x 65 | 351 x 86 | 1 | 68,380 | the name of the player |

1. Together: 11.6% of the frame (the Valorant region: 11.2%). 1.86 MB for each second at 1080p and 3.31 MB at 1440p (the Valorant region: 1.86 MB and 3.30 MB).
2. Each part needs a new yes of the owner. One picture for each part, with each player name covered, is in `scratch/ac16/parts/`.
3. E and D need only the notice part and the bar line. If the owner chooses E as the `Kill`, the hud part is not necessary, and the feed part can be the band of the bar line only (lines 60 to 140 of the part).

## 7. The counting

Fixed in the brief, before the run:

1. Found: an event of the same kind 1.5 s or less from its label. A label is the first tile of 1 s that shows the sign, so the first sample can be 1.0 s before the label.
2. Late: an event of the same kind 3.0 s or less after the window, for a label with no event in its window.
3. False: each other event. An event in a span in which the player does not play is false.
4. Events and labels in the last 2.0 s of a clip are not counted.

**Not done as the brief says:** the brief asks for the window in this document before the run. This document did not exist at the time of the first run. The window was fixed in the private code copy `scratch/ac16/frozen/core_before_run.py` (file time before the run) and in the brief.

## 8. Results of the frozen rule

The first run on r1 to r4 is the proof. The run on r5 is clean too (the rule is the same, and the labels are from before the run), but it came after the first run.

| Match | E found | E false | F found | F false | D found | D false |
|---|---|---|---|---|---|---|
| r1 (ranked, a tank, 2 changes of the hero) | 34 of 35 | 1 | 15 of 18 | 0 | 8 of 10 | 0 |
| r2 (a damage hero) | 26 of 26 | 3 | 11 of 11 | 0 | 7 of 7 | 1 |
| r3 (a support) | 18 of 20 | 7 | 6 of 7 | 0 | 5 of 6 | 1 |
| r4 (a tank) | 21 of 21 | 0 | 1 of 10 | 1 | 2 of 2 | 0 |
| **First run, r1 to r4** | **99 of 102** | **11** | **33 of 46** | **1** | **22 of 25** | **2** |
| r5 (a damage hero), added | 20 of 21 | 0 | 2 of 11 | 0 | 6 of 7 | 0 |
| r1 to r5 | 119 of 123 (96.7%) | 11 (10.1 for each hour) | 35 of 57 (61.4%) | 1 (0.9 for each hour) | 28 of 32 (87.5%) | 2 (1.8 for each hour) |
| Tune part (the rule was built on it) | 61 of 62 | 0 | 35 of 35 | 0 | 17 of 17 | 0 |
| Private test clip of play | 8 of 8 | 0 | 7 of 8 | 0 | 0 of 0 | 0 |
| Private test clips of a menu (3) | no event | | | | | |

No event was late. The tune part shows how much a result on known matches says: 0 errors there, 36 errors on the first run.

### Targets (`eval.py`, the first run on r1 to r4)

| Target | Result | Limit | Status |
|---|---|---|---|
| E: found or late | 99 of 102 = 97.1% | 95% or more | pass, proxy |
| E: false | 11 in 0.89 h = 12.3 for each hour | 1 or fewer | FAIL, proxy |
| F: found or late | 33 of 46 = 71.7% | 95% or more | FAIL, proxy |
| F: false | 1 in 0.89 h = 1.1 for each hour | 1 or fewer | FAIL, proxy |
| D: found or late | 22 of 25 = 88.0% | 95% or more | FAIL, proxy |
| D: false | 2 in 0.89 h = 2.2 for each hour | 1 or fewer | FAIL, proxy |
| Events that are late | 0 | give the count | proxy |
| Events in the spans in which the player does not play | 3 in 7.4 minutes (r1 to r5: 3 in 9.6 minutes) | 0, with 8 minutes or more | FAIL with r5, proxy |
| Own row: rows of other players that pass the name test | 0. 7 rows passed outside a final blow label. I looked at each: 3 own rows that passed late, 1 own row of an object, 3 own rows in the kill cam or the Play of the Game. | give the counts | proxy |
| Own row: final blows with no own row from the rule | 12 of 46: 8 with the wrong name picture, 2 with a low name score, 1 from the rule for objects, 1 row that went to another box | give the counts | proxy |
| An elimination with the final blow of a teammate that the rule gives as F | 1 of 56 | give the counts | proxy |
| A final blow of the player that the rule gives only as E | 12 of 46 | give the counts | proxy |
| Multi-kill clips, default switches, E as the kill | 43 of 44 exist, 33 with the right count (1 too low, 9 too high), 2 with no real multi-kill | 95% exist, 90% right, 0 with no real multi-kill | FAIL, proxy |
| Multi-kill clips, default switches, F as the kill | 10 of 15 exist, 9 with the right count | the same | FAIL, proxy |
| The line of the game against the count of the rule | 6 equal, 0 lower, 2 higher (r1 to r5: 8 equal, 3 lower, 2 higher) | give the counts | proxy |
| Delay from the first sample of the sign to the event | largest 2.0 s (E 1.5 s, F 2.0 s, D 0.0 s) | 3.0 s or less | pass, proxy |
| Bytes from the GPU for each second, all parts | 1.86 MB at 1080p, 3.31 MB at 1440p | give the number | |
| Time of the rule for one sample | mean 12.2 ms, 95% of the samples 47.9 ms or less (Python with numpy and OpenCV, 1 thread) | give the number | section 13 |
| Information: the other phase of 2 samples each second | E 98 found and 1 late, 10 false. F 34 found, 2 false. D 21 found and 1 late, 1 false. | | proxy |
| Information: 4 samples each second | E 101 found, 17 false. F 35 found, 1 false. D 22 found, 2 false. | | proxy |

Ready for a port, by the definition of the brief: **E not ready, F not ready, D not ready.**

### The name test: margin

1. The limit is 0.60. With the right name picture, the samples of an own row have a median of 0.79, and 5% of them are below 0.38. The low samples are the first samples of a row: a row that came in had 0.56, 0.43 and 0.41, and then 0.78. 71 of 1646 samples are from 0.55 to 0.60.
2. Samples that are not in the life of a labelled own row: 105 from 0.55 to 0.60, and 61 at 0.60 or more (4 matches). Each row that passed 0.60 is an own row (see the targets). No row of another player passed. One match has a teammate with a name of the same length and the same first letter: this name stayed below 0.55.
3. A short name has less margin. In the match with the shortest name picture (71 px), 2 own rows stayed at 0.50 to 0.59 for 2.5 to 3.0 s.

### Numbers near a limit (r1 to r5)

1. Icon score, limit 1.25: 245 samples below 1.20, 24 from 1.20 to 1.25, 14 from 1.25 to 1.30, 1569 at 1.30 or more. `ASSIST` boxes reached 1.26 and 1.33.
2. Wide red boxes: the boxes of objects have 1.33 to 1.64. Status notices have a median of 1.13, and 2 of 95 samples have 1.25 or more.
3. Death box: the dark text part is 0.07 to 0.37 (limit 0.05). The lowest value is a name in a script with thin lines.
4. Bar line, limit 0.70: the kill cam comes in over 2 samples with 0.52 to 0.56. In play, single samples reached 0.63.

## 9. The cause of each miss and each false event

The sheets `scratch/ac16/misses_report_*.jpg` and `misses_r5_*.jpg` show each case (private).

### First run, r1 to r4

| Kind | Count | Cause |
|---|---|---|
| E miss | 1 | 3 eliminations in 2 s. The third box had the width of the first box (2 px apart), so the rule took it as the same box. |
| E miss | 2 | A bright yellow background behind the box. The red map breaks. The box was found in 1 or 2 samples, with widths that differ by more than 8 px. |
| E false | 5 | One box, 2 events. The width that the rule reads changes by 10 to 16 px from sample to sample. The limit for "the same box" is 8 px. |
| E false | 2 | An `ASSIST` box and the elimination box of the same target have the same width. The rule mixed their samples, and the `ASSIST` box got the icon score of the skull. |
| E false | 2 | An `ASSIST` box with an icon score of 1.26 and 1.33 in its first samples. |
| E false | 2 | The red box of the killer in the first second of the kill cam. The bar line was at 0.52 to 0.56, below the limit of 0.70. Both are in a span. |
| F miss | 8 | One match: the rule took the lower edge of the health bar as the name, 2 times (from 106 s to 506 s, and from 660 s). The edge is 16 lines high for this hero, inside the limits for a name. |
| F miss | 2 | The name score stayed at 0.50 to 0.59 (a short name). The rows passed 2.5 and 3.0 s after the box: too late for the window of 2.0 s. |
| F miss | 1 | The rule for objects: the box of an object showed 1.0 s before the elimination box, and the rule gave the own row to the object. |
| F miss | 1 | 2 eliminations 2 s apart. The rule gave the own row of the second box to the first box. This is also the 1 false F. |
| F miss | 1 | It follows an E miss (the bright background). |
| F false | 1 | See above. |
| D miss | 3 | The death box is half-transparent. A blue, yellow or light background behind it moves its colour out of the grey map (the limit is 24 between the colour channels). |
| D false | 1 | A white flash of an effect in 1 sample. The rule gives D at the first sample of a grey box. |
| D false | 1 | The death box of another player inside the kill cam. It is in a span. |

### r5 (the frozen rule)

| Kind | Count | Cause |
|---|---|---|
| E miss | 1 | 5 eliminations in 8 s. A new box took the place of a box of nearly the same width in 0.5 s. |
| F miss | 7 | The edge of the health bar as the name, from 254 s. |
| F miss | 1 | The name picture did not have the last letter (thin letters over a bright background). The row had 0.54 to 0.57 for 2.5 s. |
| F miss | 1 | It follows the E miss. |
| D miss | 1 | The grey map, as above. |

## 10. After the look at the misses (not a result of the report part)

File: `scratch/ac16/rules_after.py`, frozen copy `rules_after.frozen.py` (sha256 starts with `b0fc170a`). I made it with r1 to r4, the tune part and the private test clip in view. I froze it before a rule ran on r5.

The result tables use the stored numbers of each picture and the tracker part of the rule. A full run of each rule from the pictures gives the same events (the frozen rule: the tune part and r1 to r5. The changed rule: the same 8 matches and the private test clip of play).

| No. | Change | For which cause |
|---|---|---|
| 1 | The same box is a box at the same place (6 lines) with a width that differs by 20 px or less, or a box lower in the stack with a width that differs by 8 px or less. The rule takes the cheapest pairing that keeps the order of the stack. | one box with 2 events, 2 boxes of the same width |
| 2 | The limit of the icon score is 1.30. | `ASSIST` boxes |
| 3 | A bar line of 50% in 2 samples in a row, or of 70% in the sample of the event, also stops an E. | the first second of the kill cam |
| 4 | A grey box gives D only if it shows 0.5 s after its first sample. | the white flash |
| 5 | No D if a bar line showed in the 4.0 s before the grey box. | the death box inside the kill cam |
| 6 | The grey map permits 40 between the colour channels. | the half-transparent death box |
| 7 | The name starts at line 28 or lower of the hud part. | the edge of the health bar |
| 8 | An own row is the row of an object only if no elimination box is nearer in time to the row. | the rule for objects |
| 9 | An own row that is nearer in time to a younger box with the skull is the row of that box. | the row of the second box |

| Data | E found | E false | F found | F false | D found | D false | Events in the spans |
|---|---|---|---|---|---|---|---|
| r1 to r4: **not clean**, the changes were made for these matches | 101 of 102 | 2 | 43 of 46 | 0 | 25 of 25 | 0 | 0 in 7.4 minutes |
| r5: clean for the changed rule, 1 match | 20 of 21 (95.2%) | 0 in 0.19 h | 8 of 11 (72.7%) | 0 | 7 of 7 (`not enough data`: fewer than 10 cases) | 0 | 0 in 2.2 minutes |
| Tune part (known) | 61 of 62 | 0 | 35 of 35 | 0 | 17 of 17 | 0 | |
| Private test clip of play | 8 of 8 | 0 | 7 of 8 | 0 | | | |

What stays wrong with the changed rule:

1. E miss (r1 to r4): 1, the bright background. E miss (r5): 1, the same case as with the frozen rule.
2. E false (r1 to r4): 1 `ASSIST` box with an icon score of 1.33, and 1 status notice of 284 to 296 px (below the width of an object) with an icon score of 1.31 to 1.33 in 2 of 4 samples.
3. F miss (r1 to r4): 2 rows with a name score of 0.50 to 0.59, and 1 row that passed 2.5 s after the box. F miss (r5): 2 rows that passed 2.5 and 3.0 s after the box, and 1 that follows the E miss.
4. Multi-kill clips with the default switches, r1 to r5 (not clean): E as the kill: 50 of 51 exist, 46 with the right count. F as the kill: 17 of 17 exist, 15 with the right count.

What this shows:

1. D: each cause had a simple change, and the changed rule made no error on 32 deaths and 9.6 minutes of spans. Only 7 of these deaths are clean.
2. E: the false events of the frozen rule are a fault of the box tracker, and a tracker by place removes most of them. The icon score has no margin: `ASSIST` boxes and one status notice reach the values of the skull. A port needs a better test for the icon.
3. F: the name test does not reach 95%. A row has a low score while it comes in, so the rule sees it up to 3.0 s late. Then the rule cannot say to which box the row belongs. A test that compares the name of the target in the box with the name of the target in the row can solve this. It is not built.

## 11. What breaks it

### Settings of the game

| Setting | What changes | What the rule does | Measured |
|---|---|---|---|
| Colours of the teams (Accessibility: the colour blind options and custom colours for enemy, friendly and alerts) | The red of the box, if the notice uses the enemy colour. I did not verify it. | No red map, thus no E and no F. The grey death box is not a team colour. | not measured |
| `Kill Feed Display` off (Gameplay, HUD) | No rows at the top right | No F. E and D do not use the rows. | not measured |
| `Show Team Status Indicator` (Gameplay, HUD) | The kill feed is 0.054 of the height lower | The name test searches the whole feed part. Both states are in the test set. | yes: 6 matches with it, 2 matches and the private clip without it |
| The damage number in the box (patch of 2026-08-11) | The box is wider | Both states are in the test set. | yes |
| The mode that hides names (Social options: hide the name of the player, hide the names of other players) | The game shows another name. If the name plate and the kill feed show the same name, the name test works. I did not verify it. | | not measured |
| Language | The elimination box has no word. The death box has a sentence, so its width changes (240 to 422 px permitted, 272 to 420 px seen in English). The `ASSIST` word changes the width of that box. | A longer sentence can be wider than the part. | not measured |
| Shape of the picture (21:9, 16:10, 4:3) | The parts are fractions of a 16:9 frame. The kill feed and the name plate are near the edges. | The parts are wrong. | not measured |
| Resolution | The rule scales each part to the size of 1080p. | | not measured (each video is 1080p) |
| Render scale | It changes the 3D picture. I did not verify that the HUD stays sharp. | | not measured |
| HDR | Colour values | The colour maps can fail. | not measured |
| Size or place of the HUD | I found no such setting for the PC game in the pages that I read. | | not measured |

Sources: the patch notes of 2026-08-11 (section 2), the news of the publisher on the protection for streamers (`https://overwatch.blizzard.com/en-us/news/23910164/`), a forum post on `Kill Feed Display` (`https://us.forums.blizzard.com/en/overwatch/t/psa-turn-on-kill-feed-and-kill-feed-sounds/710108`). Another recorder that reads the picture states that its kills and assists work only with the colour blind mode off (`docs/research/auto-clipping.md`, section 11).

### How common (a proxy)

Of 9 videos that I looked at as small preview pictures to choose the set: 0 with other colours, 2 with something over a sign (a logo at the right edge, a picture of the uploader at the bottom centre), 0 known to hide names. Of the 8 matches of the set: 8 with the default colours, 0 with something over a sign.

### Views and modes

| View | What shows | Frozen rule | Changed rule |
|---|---|---|---|
| Kill cam | The red box of the killer (32 by eye), 1 death box of another player | 2 E and 1 D in r1 to r5 | 0 |
| View of a teammate | The HUD of the player with no health. No red box seen. | 0 | 0 |
| Play of the Game | 19 red boxes by eye, the own rows of the player again in 2 matches | 0 | 0 |
| Scoreboard open | It covers the notice part. Seen while the player was dead or in the spawn room. | | not measured in play |
| Replay viewer, spectator view | | | not measured |

Modes in the test set: ranked play and unranked play with 5 players in each team, and the practice range (the private clip). Not in this round: 6 players in each team, other modes, console.

### `No detection`

If the signs are absent for a whole match, the rule sees nothing: no red box, no grey box and no name picture. No test is built. 2 ideas with numbers from the test set:

1. **The name picture.** In 8 of 8 matches the rule had a name picture 5 to 42 s after the start of the video. In the 3 clips of a menu it had none. A state `No detection` after 120 s of a running game with no name picture covers a hidden HUD and a HUD at another place. It does not cover other colours.
2. **Eliminations with no final blow.** In each of the 8 matches, 35% or more of the eliminations are final blows (the lowest: 7 of 20). The longest run of E events with no F event from the frozen rule was 2 to 8 in the 6 matches with the right name picture. It was 12 and 14 in the 2 matches in which the rule lost the name. A run of 10 points to a kill feed that is off, or to a name test that fails. The margin is small (8 against 12).

## 12. Volume and kinds (from the labels of all 8 matches, 1.74 hours)

| Match | Minutes | E | F | D | Groups of 2 or more E in 30 s | Groups of 2 or more F in 30 s | Multi-kill lines of the game | `Multi-kill` clips, E as the kill | `Multi-kill` clips, F as the kill |
|---|---|---|---|---|---|---|---|---|---|
| t1 | 15.5 | 25 | 16 | 7 | 7 | 5 | 5 | 9 | 6 |
| t2 | 12.8 | 15 | 7 | 7 | 5 | 1 | 0 | 4 | 1 |
| t3 | 10.5 | 22 | 12 | 3 | 3 | 3 | 2 | 11 | 4 |
| r1 | 16.4 | 35 | 18 | 10 | 9 | 5 | 0 | 12 | 5 |
| r2 | 12.5 | 26 | 11 | 7 | 6 | 1 | 4 | 10 | 2 |
| r3 | 12.0 | 20 | 7 | 6 | 3 | 2 | 0 | 12 | 3 |
| r4 | 12.7 | 21 | 10 | 2 | 5 | 2 | 4 | 11 | 5 |
| r5 | 11.6 | 21 | 11 | 7 | 4 | 2 | 5 | 6 | 2 |
| All | 104.2 | 185 | 92 | 49 | 42 | 21 | 20 | 75 | 28 |
| For each hour | | 107 | 53 | 28 | 24 | 12 | | 43 | 16 |

A group is a chain in which each event is 30 s or less after the event before it. The clips are from the clip rule of the design (section 20.3): one clip can replace an older clip.

| Switches that are on | Clips for each hour, E as the kill | Clips for each hour, F as the kill |
|---|---|---|
| `Multi-kill` (the default) | 43 | 16 |
| `Multi-kill` and `Kill` | 62 | 37 |
| `Multi-kill`, `Kill` and `Death` | 82 | 61 |
| `Multi-kill` and `Death` | 70 | 44 |
| `Death` only | 28 | 28 |

1. Labels of the 75 default clips with E as the kill: 32 with `2 kills`, 30 with `3 kills`, 9 with `4 kills`, 4 with `5 kills`. With F as the kill: 19, 8 and 1 (none with 5).
2. A match of 10 to 16 minutes gives 4 to 12 default clips with E as the kill. Eliminations come in team fights, so 2 in 30 s is the normal case, not a highlight.
3. Other moments that the game shows with a sign of its own: the multi-kill line (20 in 5 matches, from `DOUBLE KILL` to a line for 5. 3 matches have none) and the Play of the Game (in 5 of the 8 videos. The other 3 videos stop before it. 2 of the 5 are the play of the player). No detector is built for them.

## 13. Cost

Python with numpy and OpenCV 4.10, 1 thread, 801 samples of one match:

| What | Mean | 95% of the samples |
|---|---|---|
| One sample, all parts | 12.2 ms | 47.9 ms or less |
| A sample with no red box | 7.1 ms (notice part 3.1 ms, bar line 0.5 ms) | |
| A sample that reads the kill feed (102 of 801) | 47.5 ms (the name test 38.6 ms) | 61.8 ms or less |
| The hud part, 1 each second | 7.3 ms | |

This is research code, not the cost of a port. The Rust detector of Valorant has a limit of 2 ms and uses 1.3 to 1.5 ms. The name test is the cost: it correlates the name picture with the whole feed part, 4 times. A port must limit it to the places where a name can be (4 rows, the left half), and measure again.

## 14. What a port needs

1. **New code paths of the recorder.** More than 1 part of the picture for one game (3 here, 1 for Valorant). A rate for each part (2, 2 and 1 each second). A new yes of the owner for each part.
2. **A box tracker by place**, not by width (change 1 of section 10).
3. **A better test for the skull icon** than the width and the corners. `ASSIST` boxes reach its values.
4. **The name picture in memory only.** A log line can have: the width of a box, its place in the stack, the icon score, the value of the bar line, the name score, the x and y of a row, and counts. It cannot have a picture or a part of the name picture.
5. **A state `No detection`** (section 11).
6. **Delay.** E comes 0.5 s after the first sample, D 0 to 0.5 s, F up to 2.0 s. All are inside the 3.0 s that the recorder permits.
7. **The label of a clip.** With E as the kill, the count of the rule was too high for 9 of 44 clips with the frozen rule, and for 2 of 51 with the changed rule. The multi-kill line of the game is a check for the count, but it is text, and it came with a patch.

## 15. What the owner must decide, and open points

1. **What is a `Kill` in this game: an elimination or a final blow?**
   - Elimination: 107 for each hour. It needs the notice part and the bar line only. Found 97% in the first run. The game counts its own multi-kill line in eliminations.
   - Final blow: 53 for each hour. It needs 3 parts and the name test. Found 72% in the first run, and 73% with the changed rule on the match that it did not see.
   - My proposal: a `Kill` is an elimination. F stays research until a test for the name of the target exists.
2. **The default switches.** `Multi-kill` with 2 eliminations in 30 s gives 43 clips for each hour. Other answers: a higher count for this game (3 or more: about 25 clips for each hour), or the multi-kill line of the game as the sign.
3. **The 3 parts of the picture** (section 6). If the owner chooses E, 1 part and 1 band are enough.
4. **A second round before a port.** No kind is ready. The next round needs: the changed rule as the start, new matches from 3 or more uploaders, a clip with other team colours, and a recording of the fn8 recorder.

## 16. Not measured

1. A frame of the fn8 recorder. Each number is from a compressed public video.
2. Other team colours, HDR, a picture that is not 16:9, a resolution that is not 1080p, a language that is not English, the mode that hides names, a kill feed that is off.
3. The replay viewer, the spectator view, modes with 6 players in each team, other modes, console.
4. The spans in which the player does not play, for the tune part (not labelled).
5. A hero with 2 forms in the report part (the tune part has one: 12 of 12 final blows found).
6. The time of the rule in Rust.
7. The changed rule on more than 1 clean match.

## 17. Method and files

1. Offline, Python (numpy, OpenCV), CPU only. No GPU code, no live capture, no sound. No text reader and no stored picture of the game.
2. The order: tune part and private clip, then the frozen rule, then the labels of r1 to r4 with a copy, then 1 run with a saved output, then the look at the misses, then the changed rule with its frozen copy, then the labels of r5 with a copy, then 1 run of each rule on r5.
3. I did not open the source code or the program files of another recorder or kill detector.
4. Files (private): `scratch/ac16/README.md` lists each file. The proof is `eval_report_first.txt`. The run on r5 is `eval_r5_first.txt` and `eval_after_r5_first.txt`.

## 18. Review of round 1 by the integrator (2026-12-07)

The integrator ran `eval.py` again, ran the frozen rule file again on the region videos, counted the events with a count of its own, checked the labels with 2 scans that use no rule, and looked at the sheets. Each number is a proxy (public videos).

1. What the checks say.
   1. `eval.py` again, for the frozen rule (r1 to r4, r5, r1 to r5) and for the changed rule (the same 3 sets, the tune part, the private test clips): no line differs from the saved outputs.
   2. The frozen rule and the changed rule are equal to their frozen copies. The labels of r1 to r4 did not change after the first run.
   3. The order of the first run, from the file times and from the work log of the delegate. The frozen copy came 98 s after the last change of the rule. The first label sheet of the report part came 14 s after the frozen copy. The copy of the labels came 6.6 minutes after that sheet. The output of the first run came 8.6 minutes after the copy of the labels, and the sheets with the misses 49 s after the output. No label sheet, no picture for a look and no feature file of r1 to r4 is older than the frozen copy.
   4. One change of the counting came between the frozen copy and the first run. An elimination that the game gives to the player after the death of the player is a label (2 cases, before the kill cam starts). So its event is found, and it is not an event in a span. I agree: the box is in the notice of the player. Section 4 names the 2 cases. Section 7 does not name the change.
   5. A full run of the frozen rule file on the region videos of r1 to r5 (7,838 samples) gives the events that `eval.py` counts.
   6. A count of my own (each label takes the nearest free event) gives the numbers of sections 8 and 10, for both rules.
   7. The labels. The labels of the 4 matches of the first run were made in 7 minutes, so I checked them with tools of my own.
      1. Eliminations: a scan with a plain red mask and no icon test finds a red thing at 101 of the 102 labels. The 1 other label is a real box in front of a red background. At no label, the scan gives 38 groups of 2 samples or more. I looked at each: 0 elimination boxes (parts of the maps, status notices, prompts of the game).
      2. Deaths: a scan with a plain grey mask gives 8 groups at no label. I looked at each: 0 death boxes.
      3. By eye, one match (r3): 20 of 20 elimination labels show an elimination box, 6 of 6 death labels show the death box, and 14 of 15 labels of an `ASSIST` box with no elimination show that box.
      4. By eye, one match (r4): I read the kill feed 1.0 s after each of the 21 elimination labels. 21 of 21 labels (a final blow or not) agree with what I read.
      5. Not checked by me: the final blow labels of the 3 other matches, the labels of r5 and of the tune part, the spans.
   8. The sheets with the misses show the 33 items of the first run. What I see agrees with section 9. The 3 pictures of the parts have each name covered.
   9. r5 and the changed rule. The work log gives this order: the labels of r5 by eye, then 7 more minutes of changes of the box tracker of the changed rule (made with r1 to r4 and the private test clip), then the frozen copy, then the run. No rule ran on r5 in that time, and no feature file of r5 existed. But the reader knew each notice of r5 at the last changes. So r5 is a first sign for the changed rule. It is not a clean proof. Read "clean for r5" in section 10 with this limit.
   10. A correction of section 8. It says "0 errors" for the tune part and "36 errors" for the first run. The tables give 1 error for the tune part (1 elimination with no event) and 33 for the first run: 19 labels with no event and 14 false events.

2. **Decision: no port follows this round.** No kind is ready, by the definition of the brief and by its purpose. With an elimination as the kill, 9 of the 44 `Multi-kill` clips of the first run have a count that is too high, and 2 clips show no real multi-kill. The label of a clip is a promise, and this rule breaks it.

3. What the round says about the method, for each kind.
   1. **Elimination.** The sign is good: one red box with the skull for each elimination, in the notice of the player only. It needs no name and no kill feed. The frozen rule found 99 of 102. Its 11 false events come from the rule, not from the sign: 5 from the box tracker, 4 from `ASSIST` boxes, 2 from the first second of the kill cam. The changed rule shows that each cause has an answer (2 false events on the same 4 matches, 0 on r5). That is not a proof. The icon test has no margin (section 10), so the next round needs a better one.
   2. **Death.** The sign is good: the grey box. The frozen rule found 22 of 25, and each of its 5 errors has a simple cause. The changed rule made no error on 32 deaths. 7 of them are from the match that the changes did not see.
   3. **Final blow.** It needs the test for the own row, and the rule loses too many rows: it found 33 of 46 in the first run, and 8 of 11 with the changed rule on r5.

4. The direction of the owner for the own row: compare the name and the hero at the bottom left with the kill feed row.
   1. As a test of "whose row is it", the name made no error of the kind that gives a wrong clip. 0 rows of another player passed in the 4 matches of the first run, and r5 has no false final blow. A teammate with a name of the same length and the same first letter stayed below the limit.
   2. The rule loses final blows in 2 ways. In 2 matches it took a part of the health bar for the name (15 of the 22 misses of r1 to r5). This is a fault of the code that finds the name, and the changed rule does not have it. And a row has a low score while it comes in, so it passes up to 3.0 s late. Then the rule cannot say which box the row belongs to.
   3. The rule did not use the hero. The hero icon of the killer is beside the name in the row, so it is an option for the next round: learn the icon from the rows that pass the name test, and forget it when the portrait at the bottom left changes. Not measured.
   4. An option for the late rows, not measured: follow each new row of the kill feed from its first sample (a new row comes at the top), and give a row that passes the name test later the time of its first sample. The recorder permits 3.0 s for this.
   5. The name test is necessary only if a `Kill` is a final blow. An elimination and a death need no name.

5. The count of the clips is a design question, apart from the detector (section 12). With the default switches and an elimination as the kill, this game gives 43 clips for each hour: 2 eliminations in 30 s are the normal case of a team fight. From the labels of the 75 default clips: 3 kills or more give about 25 clips for each hour, and 4 or more give about 7.5. With a final blow as the kill: 16 clips for each hour, about 5 with 3 or more, and under 1 with 4 or more. For comparison, the Valorant rule gave 12 `Multi-kill` clips for each hour on 11 matches (`docs/research/auto-clip-detector.md`, section 63). The owner decides what a `Kill` is in this game, and from which count a clip is a `Multi-kill`.

6. Round 2 is not started. It waits for the answers of the owner. Its plan now:
   1. The start is the changed rule, frozen as it is.
   2. New full matches from 3 or more uploaders who are not in this round, and 2 matches at most from one uploader. 1 clip with other team colours. Private test clips of play, if they exist.
   3. Eliminations: a better test for the skull icon, and the first second of the kill cam.
   4. Final blows, only if the owner wants them as the kill: points 4.3 and 4.4, and the name of the target in the box against the name of the target in the row (section 10).
   5. The same proof: the frozen rule, then the labels with a copy, then 1 run. No change of a rule after the labels of a match. The labels get a check with a scan that uses no rule (point 1.7).

7. No yes of the owner for a part of the picture is asked now. The parts can change in round 2, and no code reads them. An elimination and a death need the notice part and one band of the feed part (section 6).

8. For a port, later. The index file of fn8 names the game `Overwatch` (`crates/fn8-games/index.toml`), so its detector has that name. The recorder has 1 region now, the kill feed of Valorant. A second game needs a set of regions for each game.

9. Lessons.
   1. The proof on matches that nobody looked at did its work again: the rule had 1 error on its tune part and 33 errors on the first run.
   2. Labels by eye are a look. A rule must not change after the labels of a match that proves it. The brief of the next round says so for a spare match too.
   3. Labels that one reader makes fast need a second check. A scan with a plain colour mask and a look at each group at no label is cheap. It found no error here.
   4. "2 uploaders or more" was not enough: 3 of the 4 matches of the first run come from one uploader. The next brief sets the largest count for one uploader.
