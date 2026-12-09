# WP-AC18: measure the detector of Highlights for Overwatch 2, round 3 (the multi-kill of the game and the death, a view test that holds on a bright scene, a proof on new matches from 4 uploaders or more)

Lane: Fable 5.2, thinking high (omp). Depends on: `docs/research/auto-clip-detector-overwatch.md` (round 1: sections 1 to 18. Round 2: sections 19 to 34. The review of round 2 by the integrator: section 35), `docs/research/auto-clipping.md` (sections 11 and 12) and the design `design/v2/spec.md` section 20. No product code. Nothing else of Highlights runs at the same time.

## Goal

The owner asked (2026-12-07): "how effective is our method for ow2". 2 rounds gave numbers, each on full matches that nobody looked at before:

1. Round 1: no kind was ready.
2. Round 2 (a `Kill` was a final blow of the player): the rule found 54 of 54 final blows, but it gave 8 false final blows (6.26 for each hour). 4 of its 21 `Multi-kill` clips showed no real multi-kill. Deaths: 36 of 37 found, 0 false.
3. The review of round 2 (section 35) found 2 more faults. The test of the view fails on a bright scene: a recording of fn8 that shows the Play of the Game of the player gives a false event when the rule keeps the state of its session. And the name test is the part that failed in 2 rounds.

Then the owner decided (form, 2026-12-08, binding). The owner saw the result of round 2 and a picture of the multi-kill lines of the game from a private test clip: 5 eliminations in 10 s, 2 of them final blows, and the game counted 5 kills.

1. What is a `Multi-kill` in Overwatch? "Follow the game: a clip when the game shows DOUBLE KILL or more. About 13 clips each hour. It needs no name test. A kill also counts when a teammate made the last hit."
2. What is the next step? "Round 3 now: 1 agent repairs the known faults and tests the rule on 6 or more new matches. No code, no build."

So fn8 needs 2 events of the player in this game:

- **M, a multi-kill of the game.** The game shows a line above the elimination boxes, from `DOUBLE KILL` to `SEXTUPLE KILL`. One moment starts with `DOUBLE KILL` and can go up. Its level is the count of the last line (2 to 6). It is the `Multi-kill` of fn8, and the level is the count in the label of the clip (`3 kills`).
- **D, a death.**

The single `Kill` (a final blow, the answer of the owner of 2026-12-07) is off by default. It is NOT a target of this round: do no work on the kill feed and on the name test. The rule and the numbers of round 2 stay on record.

The label of a clip is a promise: it counts the kills that the game counted. Players of other recorders complain most about missed clips (`docs/research/auto-clipping.md`, section 1, point 3). So a miss and a false clip both count.

"Our method" stays: fn8 finds the moment in its own recording. The recorder copies small parts of the picture 2 times each second, and a rule of colours and shapes reads them on the CPU. No program part in the game, no game memory, no game file, no client program, no upload, nothing on the screen during the match. No text reader, and no stored picture of the game.

You make M and D ready for a port, and you prove them on matches that nobody looked at. "Not ready", with the numbers that show it, is a valid result. You write no product code.

## What is known (read sections 4, 21, 30 and 35 of the document)

1. **The notice below the crosshair.** One red box with a skull for each elimination of the player (E). An `ASSIST` box is a red box of the same kind with another icon. A wide red box is the box of an object. The skull test of round 2 has no margin (section 23).
2. **The multi-kill line.** It shows above the boxes, and it moves the boxes down by about 44 lines of the notice part. It is a slanted red glow with white letters. Its icon has small stars above a skull: 2 at `DOUBLE KILL` and 3 at `TRIPLE KILL`, by eye in 2 clips. Verify this for each level. The game counts eliminations, not final blows.
3. **The window of the game**, from the labels of 14 matches on a grid of 1 s: a line shows at an elimination that comes 0 to 3 s after the elimination before it (52 of 52 cases). At 4 s it shows in 7 of 11 cases. At 5 s or more it does not show. The labels have 40 moments in 3.01 hours: 30 of level 2, 7 of level 3, 2 of level 4 and 1 of level 5.
4. **Colours.** In the 1 clip with a custom enemy colour (n3 of round 2) the boxes are yellow, and the line is red. On a white background the line is hard to see (n3, 371 s), and the box is clear. Checked by eye on 1 clip each.
5. **The death box.** A grey box with dark text. Round 2: 36 of 37, 0 false. The 93 death boxes of the English clips are 288 to 420 px wide (limits 240 and 422). In the Korean clip the box is about 205 px wide, and the rule finds 0 of 10.
6. **The views that are not the play of the player:** the kill cam, the view of a teammate, the Play of the Game, the break between 2 rounds, the screens at the end. The kill cam and the Play of the Game show notices again: boxes, and lines. The rule of round 2 knows such a view by a thin light line below a dark band at the top of the frame (the bar line). **This test fails on a bright scene** (section 35, point 2.1): the line is then not brighter than the lines beside it. In the private test clip p7 the bar line reads 0.24 to 0.55 for 3.5 s (limit 0.70), while the Play of the Game of the player shows 2 elimination boxes and the lines again.
7. **An elimination after the death of the player** is a label by the counting of round 1. The game can give it, and its line, while the kill cam runs.
8. **The rule to start from:** the fixed rule of round 2 (`rules_ow2.frozen.py`): the notice part (boxes, the box tracker, the death box) and the bar line. Its kill feed part and its name test are not needed for M and D.

## Part A: the rule, on the data of rounds 1 and 2 (the tune part)

Nobody can call the data of rounds 1 and 2 clean: use all of it (13 matches, the extra clips, the private test clips) to build and to tune. Its labels have each line of the game (`lines`: time and level).

1. **Two signs for M. Measure both, then choose or join them.**
   1. The chain of the boxes: 2 or more eliminations, each a short time after the one before it. Find the window of the game with 4 samples each second, and give the count of pairs near the limit. A box that the rule does not find breaks a chain or lowers its level. An `ASSIST` box that passes as an elimination makes a false moment or a level that is too high.
   2. The line itself: its shape and its place above the boxes, and the count of the stars for the level. Say on which backgrounds the rule loses the line.
   3. Say what each sign gives alone, and what the 2 give together: moments found, false moments, the level.
2. **The view test.** Find a test that holds on a bright scene and on a dark scene, for each kind of view of point 6 above. The dark band above the line is one idea. Give its numbers for each kind of view, and its margin. The private test clips p6 and p7 are one session (p7 was saved 99 s after p6): run them in this order and keep the state of the rule. This run must give 0 events in p7.
3. **Run each recording of fn8 of one session in its order, with the state kept.** A cold start for each clip hid the fault of point 6 above in round 2.
4. **Eliminations after the death of the player.** Find a test that tells the box and the line of the player in the kill cam from the notices that the kill cam shows again. If no test exists, say so with numbers, and say how many moments the rule loses.
5. **Deaths.** D must not get worse with the new view test. Give the numbers of the 1 miss of round 2 (section 25) with your rule.
6. **Custom colours and languages.** Give M and D for n3 (a custom enemy colour), x1 (a custom colour of the own team) and x2 (Korean). Prefer a test of the shape or of the place to a fixed colour value. For each test of the rule, name the settings of the game that change it, and give the count of samples just below and just above each limit. Ask for each test: which background breaks it?
7. **For each part of the rule that has 1 case as its reason:** 1 run with the part and 1 run with no such part, on all data. The cut of the name picture cost round 2 its proof in this way.
8. **One event for one moment.** The event of a moment comes 3.0 s or less after the first sample of the sign that starts it (the second box, or the line). When the level goes up, the same moment gets the higher level. Give for each moment: the time of each elimination in it, the time of each event, and the delay. A port makes a clip that ends 4 s after the last kill, and the recorder keeps 5 s more than the clip length.
9. **The rule file.** Put the whole rule into one file (`scratch/ac18/rules_ow3.py`) with one function that gives the events from the pictures, and its numbers in one place. Write each change against `rules_ow2.frozen.py` as: old, new, reason. Name each picture feature with its time (numpy, 1 thread). If you keep the kill feed part in the file, it must not change M and D.

## Part B: the proof, on new matches (the report part)

**The order is strict.** Round 2 kept it, and the work log showed it.

1. Fix the rule file: save a copy with its file time. You can download and cut the report videos before this point. You make no label sheet, no picture for a look and no feature file of a report match before this point. Do not open a new private test clip before this point.
2. Label the report part by eye. Then check your labels with a scan that uses no rule (a plain colour mask for red and for grey box shapes in the notice part): look at each group that has no label. Save a copy of the labels.
3. Run the rule on the report part 1 time. Save the output.
4. Then look at each miss, each late event and each false event, and give the cause of each.
5. **No change of a rule file after the first label sheet of a match that proves it.** This is true for a spare match too. If you change the rule after the first run, the changed rule has no clean proof in this round: give its numbers apart, as "not clean", and add no match "for it". If you propose a change for a next round, measure first what it costs on the labels.

The test set:

1. Public videos of the game from 2026-09-01 or later: a standard mode with 5 players in each team, 1080p, 60 frames each second, the default colours of the game, English, 10 minutes or more of one match from its start, with nothing over the notice and over the top band of the frame.
2. **8 full matches or more, from 4 uploaders or more who are not in rounds 1 and 2, and 2 matches at most from one uploader.** Heroes of 3 roles. 2 matches or more on a map with bright scenes.
3. The report part has, with real counts in your report: 25 moments or more, 20 deaths or more, 10 minutes or more in which the player does not play, and 3 views or more of a Play of the Game of the player. For the Play of the Game you can add short windows from the end of other matches of new uploaders: label them, and count them in the spans.
4. Labels: each E (the first 1 s tile of its box), each line of the game with its level, each moment (the time of its first line and its top level), each D, each span in which the player does not play with the kind of its view, each notice that is not an elimination, and each notice that a view shows again. A line that the game gives to the player after the death of the player is a label. A line in a Play of the Game, in a kill cam (of the killer) or in the view of a teammate is not a label.
5. Extra clips, as information, with their rows apart from the report part: each new private test clip of play (the task text gives the folder), in the order of its session.
6. Limits: at most 12 videos and 200 minutes in total. Download only the minutes that you need, with no sound. Cut only the regions that the rule and the labels need, then delete each download before the next one, so that the downloads use 3 GB or less at one time. `scratch/ac18/` stays under 6 GB. Analyse on this PC only.

The counting, fixed now:

1. M: a moment is found if the rule gives a moment 1.5 s or less from the label of its first line. It is late if the rule gives it 3.0 s or less after this window. Each other moment of the rule is false. A moment in a span in which the player does not play is false, but for the labels of point 4.
2. The level of a found moment is right if the top level of the rule is the top level of the label.
3. D and E: the counting of round 1 (section 7).
4. Events and labels in the last 2.0 s of a clip are not counted.

## Targets

`scratch/ac18/eval.py` prints one row for each target and exits with 1 when a row with enough data fails. Each row from public videos is marked `proxy`. A row with fewer than 10 cases says `not enough data`. `eval.py` first gives the known rows of round 2 with your copy of the rule to start from (section 24: E 138 of 149 with 1 false, D 36 of 37 with 0 false): this proves your copy.

| Target (the report part) | Limit |
|---|---|
| M: found or late | 95% or more |
| M: false | 1 or fewer for each hour |
| M: the level of a found moment is right | 90% or more |
| D: found or late | 95% or more |
| D: false | 1 or fewer for each hour |
| Events in the spans in which the player does not play (M and D), for each kind of view | 0, with 10 minutes or more and 3 views or more of a Play of the Game of the player |
| Events in the views of the recordings of fn8, each session in its order | 0 |
| Events that are late | give the count |
| Delay from the first sample of the sign to the event | 3.0 s or less for each event |
| `Multi-kill` clips with the default switches (the clip rule of the design, section 20.3), each elimination of a moment as a kill | 95% of the clips exist, 90% with the right count, 0 clips with no real multi-kill |
| E: found, late, false | give the counts |
| The same rows for the other phase, and for 4 samples each second | give the counts (information: more samples need a new yes of the owner) |

| Target (the tune part: the 13 matches of rounds 1 and 2, the new rule against the labels) | Limit |
|---|---|
| M: found or late, false, the level | give the counts |
| D: found or late, against the rule of round 2 | not fewer |
| False D events, against the rule of round 2 | not more |

**When is a kind ready for a port?** Fixed now: M or D is ready if, on the report part, it meets its limits for found and for false, has 0 events in the spans, and has 0 events in the views of the recordings of fn8. M also needs its limit for the level. The integrator ports the rule if M and D are ready. Write for each kind: ready, not ready (with the cause), or not enough data. The integrator decides.

## Part C: what a port needs (after the saved run)

1. **The parts of the picture**, final for this rule: each part as fractions of the frame, its pixels at 1080p and at 1440p, its rate, its bytes for each second, and what it is for. Each part needs a yes of the owner, so make the parts few and small: M and D from the notice part and 1 more small part for the view, if the rule permits it. One picture for each part from a public video, with each player name covered: the owner sees them in a form.
2. **The cost:** for each picture feature, the count of pixels that it reads and its time in numpy. The Rust detector of Valorant has a limit of 2 ms for one sample.
3. **What breaks it:** the table of section 30 again, with what this round measured.
4. **`No detection`:** which sign tells the rule that it cannot work in this match (a custom colour, a language, a moved HUD)? Give numbers. Build no test.
5. **The log line** of an event: numbers only.
6. **For the port:** how a moment becomes kill events with times (point 8 of part A), and what the rule needs from the recorder when the capture is the monitor and the game has no focus (section 35, point 8). Write what you find. Build nothing.

## Deliver

1. `docs/research/auto-clip-detector-overwatch.md`: new sections after section 35, with the title "Round 3". Do not change sections 1 to 35, but you can add one line at the top that points to round 3. First the short answers: M and D ready or not, with found, late, false and the level. Then: the test set with counts, the rule as numbered steps with its numbers, each change against the rule to start from, the 2 signs of M and what each gives, the view test with its numbers for each kind of view, the result tables, the cause of each miss and each false event, part C, the open points, and what is not measured. Simplified Technical English. No personal data, no player names, no video addresses, no names of the sites of the videos, no frames and no sounds of the game (COMMON.md, section 2).
2. `scratch/ac18/` (private): `labels.json` with the copy from before the run, the output of the label scan, `rules_ow3.py` with the fixed copy, copies of the tools from the minute of the fixed copy, `eval.py` with its saved outputs, the crop sheets, one sheet with every miss, every late event and every false event of the report part, the pictures of the parts, the list of the downloads (address, date, size, minutes, uploader as a letter), `NOTES.md` with the order of the work, and `README.md`.
3. Your final message. First: for M and for D, "ready", "not ready" or "not enough data", with found, late and false of the report part, and the level for M. Then: the tables of the targets, the counts of the test set, the rule as numbered steps, the changes, what each sign of M gives, the view test, the parts of the picture, the absolute paths of the sheets and of the list of the downloads, each point in which you did not follow this brief, and what stays not measured.

## Your files

- `docs/research/auto-clip-detector-overwatch.md` (new sections only).
- `scratch/ac18/**` (gitignored, private).

Read-only: everything else. No code in `crates/` or `ui/`.

## Rules

1. COMMON.md applies. Never open a microphone. Play no sound. Do not capture the real screen. Start nothing that the owner can see or hear. Start no game and no program of another recorder.
2. Run each long job through `scripts/low.cmd`: the owner may play.
3. Stay inside the limits of the test set. If a limit stops you, report the row as `not enough data`. Part A, the fixed rule and part B come before part C.
4. Give counts in your report, not time estimates.
5. Do not open the source code or the program files of other recorders or kill detectors (for example Segra, RePlays and OverwatchDataAnalysis: GPL. Medal, Outplayed and SteelSeries Moments: closed). Their public documents are allowed: `docs/research/auto-clipping.md`, section 11, quotes them.
6. "The picture method does not reach the limit for a multi-kill" is a valid result. Give the numbers that show it, and say what the best rule gives.
