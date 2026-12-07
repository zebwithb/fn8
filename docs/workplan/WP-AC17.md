# WP-AC17: measure the detector of Highlights for Overwatch 2, round 2 (the final blow from the kill feed and the name of the player, the death box, a proof on new matches from 3 uploaders or more)

Lane: Fable 5.2, thinking high (omp). Depends on: `docs/research/auto-clip-detector-overwatch.md` (round 1: sections 1 to 17. The review of the integrator: section 18), `docs/research/auto-clipping.md` (sections 11 and 12) and the design `design/v2/spec.md` section 20. No product code. Nothing else of Highlights runs at the same time.

## Goal

The owner asked (2026-12-07): "how effective is our method for ow2". Round 1 gave the first numbers, on 4 full matches that nobody looked at before: eliminations 99 of 102 with 11 false events, final blows 33 of 46 with 1 false event, deaths 22 of 25 with 2 false events. No kind was ready for a port.

Then the owner decided (form, 2026-12-07, binding):

1. What is a `Kill` in Overwatch? "Only my final blows: I made the last hit."
2. From how many kills in one clip is it a `Multi-kill`? "2 kills, as in Valorant".
3. What next? "Start round 2 now: 1 agent tests the fixed rule on new matches. No code, no build."

So fn8 needs 2 events of the player in this game:

- **F, a final blow.** It is a `Kill`. 2 or more in one clip are a `Multi-kill`.
- **D, a death.**

An elimination that a teammate finished is not a `Kill`, and it gives no clip. The label of a clip is a promise: it counts the kills that the clip shows. Players of other recorders complain most about missed clips (`docs/research/auto-clipping.md`, section 1, point 3). So a miss and a false clip both count.

The direction of the owner for the own row of the kill feed (2026-12-07): "matching the user down left and top right should be a good hint to see the character's hero and name (beware the hero could change during a match)"

Round 1 measured the name half of this hint, and it is the weak part of F (section 18, point 4):

1. The name is a safe test: 0 rows of another player passed it in 4 matches, and a teammate with a name of the same length and the same first letter stayed below the limit.
2. The rule loses final blows. A row has a low name score while it comes in, so it passes up to 3.0 s late, and then the rule cannot say which box the row belongs to. A short name has less margin.
3. In 2 matches the rule took a part of the health bar for the name. The changed rule of round 1 does not have this fault.
4. The rule did not use the hero. The hero half of the hint is not measured.

"Our method" stays: fn8 finds the moment in its own recording. The recorder copies small parts of the picture 2 times each second, and a rule of colours and shapes reads them on the CPU. No program part in the game, no game memory, no game file, no client program, no upload, nothing on the screen during the match. No text reader, and no stored picture of the game.

You make F and D ready for a port, and you prove them on matches that nobody looked at. "Not ready", with the numbers that show it, is a valid result. You write no product code.

## What is known (read sections 4 to 12 and 18 of the document of round 1)

1. **The notice below the crosshair.** One red box with a skull for each elimination of the player. The box is the same for a final blow and for an elimination that a teammate finished. An `ASSIST` box is a red box of the same kind with another icon. A wide red box is the box of an object (a turret, a mine).
2. **The death box.** A grey box at the same place (`YOU WERE ELIMINATED BY`). It is half-transparent.
3. **The kill feed.** One row for each final blow of any player: the name and the hero icon of the killer, an icon of the weapon or the ability, an arrow, the hero icon and the name of the target. Some rows have 1 to 3 small pictures beside the hero icon of the killer. By eye they look like the hero icons of the helpers: check it. A new row comes at the top. A row has no mark for the player: the glow at the left end shows at rows of each player. A row can also show the end of an object.
4. **The name plate.** The name of the player below the health bar, at the bottom left. It does not change when the hero changes. It stays while the game shows the view of a teammate.
5. **The views that are not the play of the player** (the kill cam, the view of a teammate, the Play of the Game) have a thin light line across the frame, below the top band. In the Play of the Game of the player, the own rows show again.
6. **The rule to start from:** the changed rule of round 1 (`rules_after.frozen.py`, section 10: 9 changes). It is not proven. On the 4 matches of the first run (not clean): E 101 of 102 with 2 false events, F 43 of 46 with 0, D 25 of 25 with 0. On a fifth match: E 20 of 21, F 8 of 11, D 7 of 7, 0 false events. That match is a first sign only (section 18, point 1.9).
7. **The volume** (the labels of 8 matches): 53 final blows and 28 deaths for each hour. With the default switches and a final blow as the kill: 16 clips for each hour.

## Part A: the rule, on the data of round 1 (the tune part)

Nobody can call the data of round 1 clean: use all of it (8 matches and the private test clip) to build and to tune.

1. **Where do the final blows go?** For each final blow label of round 1, give the name score of its row for each sample of the life of the row (0, 0.5, 1.0 s and so on after its first sample), and the sample in which a rule can first say "own row". This shows how a row comes in, and what a limit costs.
2. **A tracker for the rows of the kill feed.** A new row comes at the top and moves the older rows down. Follow each row from its first sample. A row that passes the own-row test in a later sample gets the time of its first sample. Measure: the final blows found, the time error, and the rows that the tracker joins or splits.
3. **F from the kill feed alone, against F from the box and the row together.** With a tracker, a final blow can be "a new own row that is not the row of an object, in the play of the player". Measure both designs. Say what the red box adds: the rows of objects, the time, a check.
4. **The hero** (the second half of the hint of the owner). The hero icon of the killer is beside the name in the row. Measure what it adds for the rows with a low name score: learn the icon from the rows that pass the name test, and forget it when the hero changes. Find how the rule sees a change of the hero (the portrait at the bottom left, or the icon of the next own row). A hero with 2 forms is in the tune part. If the small pictures of point 3 of "What is known" are helper icons, the hero of the player also shows in rows of teammates: such a row must not pass as an own row (the Valorant detector had a look-alike of this kind, `docs/research/auto-clip-detector.md`, section 49). If the icon adds nothing, say so with numbers.
5. **The name of the target** (the idea of section 10): the red box and the row both show the name of the target. Measure if a compare of the 2 names as pictures joins a row to its box. Use it only if it makes a number better.
6. **Short names, thin letters, bright backgrounds.** Give the margin of the own-row test for each match: the lowest score of an own row that the rule accepts, and the highest score of a row of another player.
7. **The name picture.** How long after the start of a match does the rule have it? What happens to a final blow before that time? The name picture stays in memory only. No part of it goes into a log or a file.
8. **Deaths.** The changes 4 to 6 of section 10. Find the notice for a death with no killer (a fall, the own weapon), and what the game shows when a teammate brings the player back. If the data does not have a case, say so.
9. **The views.** 0 events in the kill cam, in the view of a teammate and in the Play of the Game. The own rows of a Play of the Game of the player must give no second event.
10. **Eliminations** are not a target of this round. If the rule uses the red box, give its numbers as information, and keep what round 1 found: a tracker by place, and a better test for the skull icon than its width and its corners (`ASSIST` boxes reach its values).
11. **One event for one moment**, and an event 3.0 s or less after the first sample of its sign (the recorder keeps 5 s more than the clip length). The time of an event is the first sample of its sign.
12. **Prefer a test of the shape or of the place** to a fixed colour value: colours can be a setting of this game. For each test of the rule, name the settings of the game that change it, and give the count of samples just below and just above each limit.
13. **The rule file.** Put the whole rule into one file (`scratch/ac17/rules_ow2.py`) with one function that gives the events from the pictures, and its numbers in one place. Write each change against `rules_after.frozen.py` as: old, new, reason. Name each picture feature with its time (numpy, 1 thread).

## Part B: the proof, on new matches (the report part)

**The order is strict.** Round 1 broke it for its last match (section 18, point 1.9).

1. Fix the rule file: save a copy with its file time. You can download and cut the report videos before this point. You make no label sheet, no picture for a look and no feature file of a report match before this point.
2. Label the report part by eye. Then check your labels with a scan that uses no rule (a plain colour mask for red and for grey box shapes in the notice part, and each new row of the kill feed): look at each group that has no label. Save a copy of the labels.
3. Run the rule on the report part 1 time. Save the output.
4. Then look at each miss, each late event and each false event, and give the cause of each.
5. **No change of a rule file after the first label sheet of a match that proves it.** This is true for a spare match too. If you change the rule after the first run, the changed rule has no clean proof in this round: give its numbers apart, as "not clean", and add no match "for it".

The test set:

1. Public videos of the game from 2026-09-01 or later: a standard mode with 5 players in each team, 1080p, 60 frames each second, the default colours of the game, 10 minutes or more of one match from its start, with nothing over the notice, the kill feed and the bottom left of the HUD.
2. **4 full matches or more, from 3 uploaders or more who are not in round 1, and 2 matches at most from one uploader.** Heroes of 3 roles. 1 match or more with a change of the hero, if you find one. 1 match or more with a player name of 5 letters or fewer, if you find one.
3. The report part has, with real counts in your report: 40 final blows or more, 20 deaths or more, and 8 minutes or more in which the player does not play. Plan the count of the matches so that the first run reaches these counts.
4. Labels: each E (the first 1 s tile of its box), each F, each D, each span in which the player does not play, each change of the hero, each notice that is not an elimination, and each row of the kill feed that shows the end of an object of the player or by the player. An F label has the time of its elimination box, as in round 1, so that both rounds count in the same way. If the rule takes the time of an F from the row, give the difference between the 2 times.
5. Extra clips, as information, with their rows apart from the report part: 1 public clip with other team colours (a colour blind option), 1 public match in a language that is not English, and each private test clip of play (the task text gives the folder. New clips can appear there while you work).
6. Limits: at most 8 videos and 130 minutes in total. Download only the minutes that you need, with no sound. Cut the region videos, then delete each download before the next one, so that the downloads use 3 GB or less at one time. `scratch/ac17/` stays under 5 GB. Analyse on this PC only.

The counting is the counting of round 1 (section 7): found (an event of the same kind 1.5 s or less from its label), late (3.0 s or less after the window, for a label with no event in its window), false (each other event. An event in a span in which the player does not play is false. An elimination that the game gives to the player after the death of the player is a label). Events and labels in the last 2.0 s of a clip are not counted.

## Targets

`scratch/ac17/eval.py` prints one row for each target and exits with 1 when a row with enough data fails. Each row from public videos is marked `proxy`. A row with fewer than 10 cases says `not enough data`. `eval.py` first gives the known rows of round 1 with your copy of the rule to start from (the 3 rows of section 10 for the changed rule): this proves your copy.

| Target (the report part) | Limit |
|---|---|
| F: found or late | 95% or more |
| F: false | 1 or fewer for each hour |
| D: found or late | 95% or more |
| D: false | 1 or fewer for each hour |
| Events that are late | give the count |
| Events in the spans in which the player does not play | 0, with 8 minutes or more |
| Rows of another player that the rule takes as an own row | 0. Give the count of the rows of other players in the report part. |
| An elimination with the final blow of a teammate that the rule gives as F | 0. Give the count of these eliminations. |
| `Multi-kill` clips with the default switches (the clip rule of the design, section 20.3), a final blow as the kill | 95% of the clips exist, 90% with the right count, 0 clips with no real multi-kill |
| Delay from the first sample of the sign to the event | 3.0 s or less for each event |
| E: found, late, false (if the rule uses the red box) | give the counts |
| The same rows for 4 samples each second | give the counts (information: more samples need a new yes of the owner) |

| Target (the tune part: the 8 matches of round 1, the new rule against `rules_after.frozen.py`) | Limit |
|---|---|
| F and D that are found or late | not fewer |
| False events | not more |

**When is a kind ready for a port?** Fixed now: F or D is ready if, on the report part, it meets its 2 limits and has 0 events in the spans in which the player does not play. The integrator ports the rule if F and D are ready. Write for each kind: ready, not ready (with the cause), or not enough data. The integrator decides.

## Part C: what a port needs (after the saved run)

1. **The parts of the picture**, final for this rule: each part as fractions of the frame, its pixels at 1080p and at 1440p, its rate, its bytes for each second, and what it is for. Each part needs a yes of the owner, so make the parts small. One picture for each part from a public video, with each player name covered: the owner sees them in a form.
2. **The cost.** The name test was the cost in round 1 (38.6 ms of 47.5 ms in Python for a sample that reads the kill feed). Limit it to the places where a name can be. Give for each picture feature: the count of pixels that it reads, the size of each compare, and its time in numpy. The Rust detector of Valorant has a limit of 2 ms for one sample.
3. **What breaks it:** the table of section 11 again, with what this round measured (other team colours, another language, a short name, the mode that hides names if a video shows it).
4. **`No detection`:** the 2 ideas of section 11 with the numbers of this round. Build no test.
5. **The log line** of an event: numbers only, and no part of a name picture.

## Deliver

1. `docs/research/auto-clip-detector-overwatch.md`: new sections after section 18, with the title "Round 2". Do not change sections 1 to 18, but you can add one line at the top that points to round 2. First the short answers: F and D ready or not, with found, late and false. Then: the test set with counts, the rule as numbered steps with its numbers, each change against the rule to start from, the result tables, the cause of each miss and each false event, the hero and the name (what each half of the hint of the owner gives, with numbers), part C, the open points, and what is not measured. Simplified Technical English. No personal data, no player names, no video addresses, no names of the sites of the videos, no frames and no sounds of the game (COMMON.md 3.7). Write "private test clips" for the fn8 recordings: the document does not say whose clips they are.
2. `scratch/ac17/` (private): `labels.json` with the copy from before the run, the output of the label scan, `rules_ow2.py` with the fixed copy, `eval.py` with its saved outputs, the crop sheets, one sheet with every miss, every late event and every false event of the report part, the pictures of the parts, the list of the downloads (address, date, size, minutes, uploader as a letter), `NOTES.md` with the order of the work, and `README.md`.
3. Your final message. First: for F and for D, "ready", "not ready" or "not enough data", with found, late and false of the report part. Then: the tables of the targets, the counts of the test set, the rule as numbered steps, the changes, what each half of the hint gives, the parts of the picture, the absolute paths of the sheets and of the list of the downloads, each point in which you did not follow this brief, and what stays not measured.

## Your files

- `docs/research/auto-clip-detector-overwatch.md` (new sections only).
- `scratch/ac17/**` (gitignored, private).

Read-only: everything else. No code in `crates/` or `ui/`.

## Rules

1. COMMON.md applies. Never open a microphone. Play no sound. Do not capture the real screen. Start nothing that the owner can see or hear. Start no game and no program of another recorder.
2. Run each long job through `scripts/low.cmd`: the owner may play.
3. Stay inside the limits of the test set. If a limit stops you, report the row as `not enough data`. Part A, the fixed rule and part B come before part C.
4. Give counts in your report, not time estimates.
5. Do not open the source code or the program files of other recorders or kill detectors (for example Segra, RePlays and OverwatchDataAnalysis: GPL. Medal, Outplayed and SteelSeries Moments: closed). Their public documents are allowed: `docs/research/auto-clipping.md`, section 11, quotes them.
6. "The picture method does not reach the limit for a final blow" is a valid result. Give the numbers that show it, and say what the best rule gives.
