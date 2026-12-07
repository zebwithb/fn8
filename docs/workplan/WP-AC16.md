# WP-AC16: measure a detector of Highlights for Overwatch 2, round 1 (the notice below the crosshair, the kill feed, the name of the player)

Lane: Fable 5.2, thinking high (omp). Depends on: `docs/research/auto-clipping.md` (sections 5, 6, 11 and 12), `docs/research/auto-clip-detector.md` (the measurement of the Valorant detector: sections 30, 38, 49 and 63) and the design `design/v2/spec.md` section 20. No product code. Nothing else of Highlights runs at the same time.

## Goal

The owner asked (2026-12-07): "new feature: auto-clipping, how do existing  software implement it and how can we make it better?" The feature is `Highlights`. The owner chose the games: "Valorant first, Overwatch 2 after it". The detector for Valorant is in fn8 (`crates/fn8-highlights`, the rule of round 3). On 11 public full matches it found 133 of 133 kills and 82 of 89 deaths, with 3 false kills and 1 false death (`docs/research/auto-clip-detector.md`, section 63: a proxy).

Now the owner asks: "how effective is our method for ow2". No number exists. You measure it.

"Our method" is: fn8 finds the moment in its own recording. The recorder copies a small part of the picture 2 times each second, and a rule of colours and shapes reads it on the CPU. fn8 adds no program part to the game, reads no game memory and no game file, needs no client program, uploads nothing, and shows nothing during the match. It has no text reader, and it ships no picture of the game.

The label of a clip is a promise: it counts the kills that the clip shows. The owner chose: "1 clip, label 2 KILLS. The second clip shows both kills, so it replaces the first clip." Players of other recorders complain most about missed clips (`docs/research/auto-clipping.md`, section 1, point 3). So a miss and a false clip both count.

You answer 4 questions with numbers:

1. For each event of the player: which sign of the game gives it, and how good is a rule for it on matches that nobody looked at?
   - **E, an elimination.** The game gives it to each player who did damage to the target.
   - **F, a final blow.** The player made the last hit.
   - **D, a death** of the player.
2. Which parts of the picture must fn8 read, and are 2 samples each second enough?
3. What breaks the rule: the settings of the game, and the views in which a kill on the screen is not a kill of the player?
4. What must the owner decide? What is a `Kill` in this game: E or F? How many clips does each choice give in an hour?

You write no product code. A later package ports what you find.

## What is known (facts for a start: check each one)

`docs/research/auto-clipping.md`, section 11: how other recorders find the highlights of this game. 2 of them read the picture, and they state limits: the colour settings of the game, the language, the size and the shape of the picture, HDR, an object such as a turret, the kill cam, the view of a teammate, the Play of the Game. These limits are your test list.

Section 12: a first look on 1 private test clip of the practice range (29 s, 8 kills). It gives the places of the signs. It has no other player, no death and no real fight.

1. **The notice below the crosshair.** One red box for each elimination, in the middle of the width, at y 0.70 to 0.80 of the height. A box stays 2.0 to 2.5 s. For 2 or more eliminations in a short time, the game writes a line above the boxes (`DOUBLE KILL` to `SEXTUPLE KILL`).
2. **The kill feed at the top right.** One row for each final blow of any player: the name and the hero icon of the killer on a plate, an icon of the weapon or the ability, an arrow, the hero icon and the name of the target on a plate. A new row comes at the top. A row stays about 6.5 s.
3. **The name of the player.** The HUD at the bottom left shows a portrait of the hero of the player, and the name of the player on a plate below the health bar. A kill feed row shows the same name in about the same size.

## The direction of the owner for the own row (2026-12-07)

"matching the user down left and top right should be a good hint to see the character's hero and name (beware the hero could change during a match)"

So the first test for an own row of the kill feed is: compare the name and the hero at the bottom left of the HUD with the name and the hero icon in the row. Measure this test first. Facts and open points for it:

1. fn8 has no text reader. Compare the 2 names as pictures (the shape of the letters), not as text. The name at the bottom left is tilted by some degrees, and its plate has another colour.
2. The portrait at the bottom left and the hero icon of the kill feed are different pictures of the hero, and a skin changes the portrait. A rule can learn the hero icon of the player from the rows that pass the name test.
3. The hero can change during a match. Find how the rule sees a change (the portrait at the bottom left changes), and what it must forget then. A hero with 2 forms can change the portrait with no change of the hero: measure it if the test set has one.
4. While the player is dead, the game can show the view of another player. Find what the bottom left shows then. If it shows the name of that player, the name test gives the rows of that player. Then the rule must keep the name of the player from the time before, and the bottom left becomes a test for "the player does not play now".
5. A setting of the game can hide or replace names (a mode for streamers). Then the 2 names can differ. Say what the rule does then.
6. 2 players can have names that look alike. Give the margin of the name test between the own name and the nearest other name of each match.
7. The name of a player is personal data. A rule keeps the picture of the name in memory only. No part of it goes into a log or a file. Say which numbers a log line can have with no name in it.
8. If the kill feed has a mark for the rows of the player that needs no name (a frame, a glow, a colour), use it alone or with the name test. The first look cannot show it: each row of that clip is a row of the player.

## Signals to measure

Measure each signal alone. Then measure the best rule for each event.

| Id | Signal | Gives |
|---|---|---|
| N1 | The box of the notice below the crosshair | E. Find what the number in the box is, and if the box differs for a final blow. |
| N2 | The line above the boxes for 2 or more eliminations in a short time | The count of the game: a check for the label of a clip. Its text depends on the language: use it only as a shape, or not at all. |
| N3 | Other notices at the same place (for example for an assist, a save, or an object such as a turret) | What must not give an event. List each kind with its count. |
| K1 | The kill feed: a row with the player as the killer | F. It needs the test for the own row. |
| K2 | The kill feed: a row with the player as the target | D. |
| H1 | The HUD at the bottom left: the name and the portrait of the player | The reference for K1 and K2, a change of the hero, and "the player does not play now". |
| V1 | The view after the death of the player (the notice of the death, the kill cam, the view of a teammate) | D, and the spans in which a kill on the screen is not a kill of the player. |

You can add a signal that you find. Prefer a signal that no setting of the game changes.

## Test set

1. Public videos of the game from August 2026 or later: a standard mode with 5 players in each team, 1080p, 60 frames each second, the default colours of the game, 10 minutes or more of one match from its start, with nothing over the notice, the kill feed and the bottom left of the HUD. Write the date of each video into your list. If a patch of the game changed a sign, name its date.
2. **The tune part:** 3 full matches or more from 2 uploaders or more. Among them: a damage hero, a tank and a support.
3. **The report part:** 3 full matches or more from 2 uploaders or more who are not in the tune part, with heroes of 2 roles or more. 1 match or more has a change of the hero, if you find one. You can look at a video to choose it (the HUD is free, the colours are the default colours). Do not study its kills, and run no rule on it, before the rule is fixed.
4. The report part has, with real counts in your report: 60 eliminations or more, 25 final blows or more, 20 deaths or more, and 8 minutes or more in which the player does not play (dead, kill cam, the view of a teammate, the Play of the Game).
5. Labels, by eye, on crop sheets, before a run of a rule on that match: each E (the first sample of its box), each F, each D, each span in which the player does not play, each change of the hero, and each notice that is not an elimination. Read the notice on a grid of 1 s or closer and the kill feed on a grid of 3 s or closer, for all minutes. A label never comes only from the detector under test.
6. The private test clips: the task text gives their folder (1 clip of play now). Give their rows apart from the public rows.
7. Limits: at most 8 videos and 130 minutes in total. Download only the minutes that you need, with no sound. Cut the region videos, then delete each download before the next one, so that the downloads use 3 GB or less at one time. `scratch/ac16/` stays under 5 GB. Analyse on this PC only.

## Method

1. Offline only, in Python (numpy, scipy, OpenCV). No GPU code, no live capture, no sound output.
2. Act like the live recorder: 2 samples each second. Give each result row also for 4 samples each second, as information: more samples need a new yes of the owner.
3. **The parts of the picture.** The rule reads 3 small parts of the picture at most. Give each part as fractions of the frame, its pixels at 1080p and at 1440p, and its bytes for each second (4 bytes for each pixel). The region of Valorant is 11.2% of the frame. The yes of the owner covers only that region, so each part that you propose needs a new yes: make the parts small, and say what each part is for. A part that changes slowly (the bottom left) can have a lower rate.
4. No text reader and no stored picture of the game. If only a text reader reaches a target, say so, with the numbers of the best rule that has none.
5. **Colours can be a setting of the game.** Prefer a test of the shape, or of the relation between colours in the same picture, to a fixed colour value. For each test of the rule, name the settings of the game that change it.
6. **One event for one moment.** A box that stays for 5 samples gives 1 event. 2 boxes in a stack give 2 events. A row that moves down in the kill feed gives 1 event.
7. **The time.** An event has the time of the first sample of its sign. The rule must give an event 3.0 s or less after that sample (the recorder keeps 5 s more than the clip length). Give the delay of each event.
8. **The views that are not the play of the player.** Label them, and count each event in them as false.
9. The order of the work, for a clean proof:
   1. Build and tune the rule on the tune part and on the private test clip.
   2. Put the whole rule into one file (`scratch/ac16/rules_ow.py`) with one function that gives the events from the pictures, and its numbers in one place. Fix it: save a copy with its file time.
   3. Then label the report part by eye, and save a copy of the labels.
   4. Run the rule on the report part 1 time. Save the output.
   5. Then look at each miss, each late event and each false event, and give the cause of each. A change of the rule after this point is not a result of the report part: give it apart, as "not clean".
10. **The counting, fixed now.** An event in the window of its label is "found". Write the window into the document before the run: 1.5 s or less on each side. An event of the same kind 3.0 s or less after the window, for a label with no event in its window, is "late": the clip is right and the mark is late. Each other event is "false": a row or a notice of another player, a view that is not the play of the player, a second event for 1 label, or an object of the game. A late event is not a false event.
11. Do not open the source code or the program files of other recorders or kill detectors (for example Segra, RePlays and OverwatchDataAnalysis: GPL. Medal, Outplayed and SteelSeries Moments: closed). Their public documents are allowed: section 11 quotes them.

## Targets

`scratch/ac16/eval.py` prints one row for each target and exits with 1 when a row with enough data fails. Each row from public videos is marked `proxy`. A row with fewer than 10 cases says `not enough data`.

| Target (the report part) | Limit |
|---|---|
| E: found or late | 95% or more |
| E: false | 1 or fewer for each hour |
| F: found or late | 95% or more |
| F: false | 1 or fewer for each hour |
| D: found or late | 95% or more |
| D: false | 1 or fewer for each hour |
| Events that are late | give the count |
| Events in the spans in which the player does not play | 0, with 8 minutes or more |
| The test for the own row: rows of other players that pass it, and own rows that fail it | give the counts and the margin |
| An elimination with the final blow of a teammate that the rule gives as F, and a final blow of the player that the rule gives only as E | give the counts |
| Multi-kill clips with the default switches (the clip rule of the design, section 20.3), with E as the kill and with F as the kill | 95% of the clips exist, 90% with the right count, 0 clips with no real multi-kill |
| The line of the game for 2 or more eliminations against the count of the rule | give the counts |
| Delay from the first sample of the sign to the event | 3.0 s or less for each event |
| Bytes from the GPU for each second, all parts | give the number |
| Time of the rule for one sample (numpy, 1 thread) | give the number. The Rust detector of Valorant has a limit of 2 ms and uses 1.3 to 1.5 ms. |

**When is a kind ready for a port?** Fixed now: a kind (E, F or D) is ready if, on the report part, it meets its 2 limits and has 0 events in the spans in which the player does not play. Write for each kind: ready, not ready (with the cause), or not enough data. The integrator decides.

## Volume and kinds (for a form of the owner)

From the labels of all matches, give for each hour of play and for each match:

1. The counts of E, F and D, and the groups of 2 or more in 30 s (for E and for F).
2. The clips that the clip rule of section 20.3 saves with the default switches (`Multi-kill` on, `Kill` and `Death` off) and with each switch on, for E as the kill and for F as the kill.
3. Other moments that the game shows with a sign of its own (for example a line for a kill of the whole team, the Play of the Game): the sign and its count. Build no detector for them.

## What breaks it (after the saved run)

1. **Settings.** From the pages of the publisher and from your videos, list each setting of the game that changes a sign: the colours of the teams (the colour blind options), a switch for the kill feed, the size or the place of the HUD, the language, the shape of the picture (21:9, 16:10, 4:3), the render scale, HDR, a mode that hides names. For each: what changes, and what the rule does. Measure the rule on 1 public clip with other team colours, if you find one inside the limits.
2. Of the videos that you opened to choose the test set: how many have other colours than the default colours, how many have something over a sign, and how many hide names? It is a count of how common they are, and it is a proxy.
3. **Views and modes.** What the rule gives in the kill cam, in the view of a teammate, in the Play of the Game and in a replay. Say which modes of the game the test set covers. Other modes are not in this round.
4. **`No detection`.** If the signs are absent for a whole match (the kill feed is off, the HUD is hidden), what does the rule see? Give a test idea with its numbers, or say that none exists. Build no test.

## Deliver

1. `docs/research/auto-clip-detector-overwatch.md` (new). First the short answers to the 4 questions. Then: the words for the screen elements (the words that players use), the test set with counts, the rule as numbered steps with its numbers, the parts of the picture, the result tables, the cause of each miss and each false event, what breaks it, the volume and the kinds, the cost, what a port needs (the new code paths of the recorder: more than 1 part of the picture, a rate for each part), the open points, and what is not measured. Simplified Technical English. No personal data, no player names, no video addresses, no names of the sites of the videos, no frames and no sounds of the game (COMMON.md 3.7). Write "private test clips" for the fn8 recordings: the document does not say whose clips they are.
2. `scratch/ac16/` (private): `labels.json` with the copy from before the run, `rules_ow.py` with the fixed copy, `eval.py` with its saved outputs (the tune part, the first run on the report part), the crop sheets, one sheet with every miss, every late event and every false event of the report part, one picture for each part of the picture that you propose (from a public video, with each player name covered: the owner sees it in a form), the list of the downloads (address, date, size, minutes), `NOTES.md` and `README.md`.
3. Your final message. First: for E, F and D, "ready", "not ready" or "not enough data", with found, late and false of the report part. Then: the answers to the 4 questions, the tables of the targets, the counts of the test set, the rule as numbered steps, the parts of the picture, the absolute paths of the sheets and of the list of the downloads, and what stays not measured.

## Your files

- `docs/research/auto-clip-detector-overwatch.md` (new).
- `scratch/ac16/**` (gitignored, private).

Read-only: everything else. No code in `crates/` or `ui/`.

## Rules

1. COMMON.md applies. Never open a microphone. Play no sound. Do not capture the real screen. Start nothing that the owner can see or hear. Start no game and no program of another recorder.
2. Run each long job through `scripts/low.cmd`: the owner may play.
3. Stay inside the limits of the test set. If a limit stops you, report the row as `not enough data`. The tune part, the fixed rule and the report part come before "What breaks it".
4. Give counts in your report, not time estimates.
5. "The picture method does not reach the limit for this kind" is a valid result. Give the numbers that show it.
