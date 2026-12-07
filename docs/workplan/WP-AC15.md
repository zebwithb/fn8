# WP-AC15: measure the detector of Highlights, round 5 (rows that look like an own row: the player as a helper, a teammate with a yellow portrait)

Lane: Fable 5.2, thinking high (omp). Depends on: `docs/research/auto-clip-detector.md` sections 1 to 49 (commit `dca9846`) and the design `design/v2/spec.md` section 20. No product code. Nothing else of Highlights runs at the same time.

## Goal

The owner asked (2026-12-07): "new feature: auto-clipping, how do existing  software implement it and how can we make it better?" The feature is `Highlights`. The owner chose: "Step 1 now: Kill, Multi-kill and Death." For 2 kills with 9 s between them the owner chose: "1 clip, label 2 KILLS. The second clip shows both kills, so it replaces the first clip." So the label of a clip is a promise: it counts the kills that the clip shows. Players of other recorders complain most about missed clips (research document `docs/research/auto-clipping.md`, section 1, point 3), so a miss and a false clip both count.

The rule of round 3 is in fn8 (`crates/fn8-highlights`). Round 4 measured it on 3 new full matches (section 41): 31 of 31 kills, 27 of 27 deaths (2 events late), and 2 false kills in 0.90 hours. The limit is 1 false kill for each hour. Both false kills come from rows that look like an own row. A patch of the game (2026-03-17) made both:

1. **A helper row.** A teammate kills, and the player is a helper. The kill feed of the own team then shows the agent icon of each helper left of the portrait of the killer. The helper icon of the player has a small yellow frame with an arrow.
2. **A teammate with a yellow portrait.** The patch added an agent whose portrait has yellow parts. Its kill rows and its death rows pass the arrow test. Only the box score stops them: in part A of round 4 it is 0.10 to 0.20 in 36 of these rows, and 0.33 in 1 (section 49, point 3).

These look-alikes are in each match of today. With the default switches, a false kill near a real kill gives a clip with a wrong count. They also block the lower box limit that finds more deaths: the limit of 0.20 finds 27 of 27 deaths in the window, but it is 0.05 or less above the rows of the yellow portrait (section 49, points 3 and 4).

You build a test for each look-alike, you choose the box limit again with these tests, and you prove the result on new matches of today that have both look-alikes. You write no product code. A later package ports what you find.

Read first: the document (sections 26 to 49 with care: section 30 is the rule, sections 42, 46 and 49 have the facts of the look-alikes), and `design/v2/spec.md` sections 20.3 and 20.6.

## Part A: the tests, on the data of rounds 1 to 4 (the tune part)

Nobody can call the data of rounds 1 to 4 clean: use all of it to build and to tune.

1. **Count the look-alikes.** In h01, h02 and h03 (and in each other clip of today's game), label by eye each row in which the player is a helper (the helper icon of the player shows), and each row with the teammate with the yellow portrait as the killer or as the victim. Round 4 did not count them. The report then says "the rule gives an event at M of N helper rows".
2. **A test for the helper row.** Facts for a start (section 46, point 3): in an own kill row the yellow frame is around the own portrait, and the ally plate starts at its right edge. In a helper row the ability icon, the other helper icons and the portrait of the killer are between the yellow frame and the ally plate, and the frame is smaller than a portrait. The first part of the ally plate is half transparent.
3. **A test for the yellow portrait.** A fact for a start: the own mark is a frame around the portrait with an arrow outside the portrait, at the end of the row. The yellow of the look-alike is inside the portrait. A player who plays this agent has the same yellow inside the own mark: the test must keep these own rows (part B, point 8).
4. **Prefer a test of the geometry** (where the yellow is, what is beside it) to a limit on a score that a video codec changes. The live recorder reads pictures with no compression, and most of them from a source of 1440p: scores are higher there than on a public video (section 45).
5. **Choose the box limit again**, with the tests in the rule. Each side (kill rows, death rows) can have its own limit. Give the margin as numbers, for each side: the events at rows of other players and the own rows found, for box limits from 0.30 down to 0.10 (as the table of section 49, point 3).
6. **The candidate.** Put the whole rule into one file (`scratch/ac15/rules5.py`) with one function that gives the events from the pictures, and its numbers in one place. Write each changed number as "old value, new value, reason". Say which picture features are new. Fix the candidate before part B runs: save a copy with its file time.
7. The rule keeps the confirm limit of section 38, point 5 (3.0 s), and it reads only the kill feed region.

## Part B: the proof, on new matches (the report part)

1. Add 3 new full matches or more: public videos of today's game (after the patch of 2026-03-17), standard mode, 1080p, 60 frames each second, the default colours, 15 minutes or more of each, with nothing over the kill feed. In 2 of them or more, a teammate of the player plays the agent with the yellow portrait. Helper rows show in each match of today.
2. Label each clip by eye before a run of a rule on that clip: each kill and each death of the player, the spans in which the player is dead and watches, each helper row, and each row of the teammate with the yellow portrait.
3. The 3 things under test, fixed before the run:
   1. **The rule:** `rules3.frozen.py` with the confirm limit of 3.0 s (it is in fn8 now).
   2. **The second set:** the same with a box limit of 0.20 and 3 of the 4 samples with the arrow (fn8 writes its events to the log only).
   3. **The candidate** of part A.
4. Run the 3 on the new matches 1 time. Print the rows of the targets for each. Save the output before you look at a miss.
5. **The counting, fixed now** (section 49, point 6). For each label: an event in the window of the label is "found". An event of the same kind 3.0 s or less after the window, for a label with no event in its window, is "late": the clip is right and the mark is late. A "false" event is an event at a row of another player, or a second event for an own row. A late event is not a false event.
6. **The decision rule, fixed now.** The candidate replaces the rule in fn8 if, on the new matches:
   1. it has fewer false events than the rule (kills and deaths together),
   2. it has no fewer kills and no fewer deaths than the rule (found or late),
   3. its multi-kill clips with the default switches are not worse (the clips that exist, the right count, the clips with no real multi-kill).

   If the rule has 0 false events on the new matches, the candidate replaces it if it has 0 too and has more events that are found (not late). Write the result of this rule as the first line of your report. The integrator decides.
7. After the saved run: look at each miss, each late event and each false event of the 3, and give the cause of each.
8. **The player with the yellow portrait.** Add 1 clip of 10 minutes or more of today's game in which the player plays the agent with the yellow portrait. Label it as the others, before a run. Its own rows have yellow inside the frame of the portrait, so the box score can be low. Give its rows apart, for the 3 things under test, with the same counting.

## Part C: what a port needs (after part B is saved)

1. The time of each new picture feature for one sample (numpy, 1 thread). The Rust detector has a limit of 2 ms for one sample of 819 x 504 px, and it uses 1.3 to 1.5 ms today.
2. The numbers of the candidate that sit near a limit on compressed video, and what the log of a live match must show for each (fn8 logs the numbers of each event: the box score, the arrow value, the colour windows, the spread of the plate boundary).
3. If the limits allow: the count of the own kill rows that start left of x 0.68 on all data, and the x that 99% of the own kill rows need. A wider region needs a new yes of the owner, so this is a number for that question, not a change of the rule.

## Test set

1. The data of rounds 1 to 4 (features, region videos, labels, tools): the task text gives the folders. They are read-only. Copy only what you need into `scratch/ac15/` (the features are small, the region videos are large).
2. New public videos: at most 5 videos, 100 minutes and 6 GB in total. Plan the downloads before you start them, and download only the minutes that you need. Analyse on this PC only. Download no sound. Delete the videos at the end.
3. Labels: by eye on crop sheets. A label never comes only from the detector under test. To find the rows of a full match, you can use a detector with very low limits to propose times, if you also read the kill feed on a fixed grid (every 2 s or closer) for all minutes.
4. The private test clips: the task text gives their folder. New clips can appear there while you work. Give their rows apart from the public rows.

## Method

1. Offline only, in Python (numpy, scipy, OpenCV). No GPU code, no live capture, no sound output.
2. Act like the live recorder: 2 samples each second.
3. The rule reads only the kill feed region (x 0.68 to 1.00, y 0.07 to 0.42 of the frame, 2 times each second). This is the part of the picture that the owner said yes to. A rule that needs another part needs a new yes: do not build on one, and say so if nothing else works.
4. Prefer a rule that needs no stored picture and no text of the game.
5. `scratch/ac15/eval.py` first gives the known rows of the rule on the old data: the full matches of the report part of round 3 (59 of 60 kills with 2 false, 31 of 36 deaths with 0 false, by the counting of round 3) and part A of round 4 (31 of 31 kills with 2 false, 25 of 27 deaths with 2 false, by the counting of round 4). This proves your copy of the rule. Then it prints the same data with the counting of part B, point 5.
6. Do not open the source code of other recorders or kill detectors (for example Segra and RePlays, both GPL).

## Targets

`scratch/ac15/eval.py` prints one row for each target, for the rule, the second set and the candidate, and exits with 1 when a row of the candidate with enough data fails. A row that you measured only on public videos is marked `proxy`. A row with fewer than 10 cases says `not enough data`.

| Target (part B: the new full matches) | Limit |
|---|---|
| `Kill`: found or late | 95% or more |
| `Kill`: false | 1 or fewer for each hour |
| `Death`: found or late | 95% or more |
| `Death`: false | 1 or fewer for each hour |
| Events that are late (kills and deaths) | give the count |
| Helper rows with an event | 0, with 10 helper rows or more |
| Rows of the teammate with the yellow portrait with an event | 0, with 10 rows or more |
| Events from a row of a teammate while the player watches | 0, with 10 minutes or more of watching |
| Multi-kill clips with the default switches | 95% of the clips exist, 90% with the right count, 0 clips with no real multi-kill |
| `No detection` (black bars, layout test): false alarms, all match minutes | 0 |

| Target (part A: the data of rounds 1 to 4, the candidate against the rule) | Limit |
|---|---|
| Kills and deaths that are found or late, each group of clips | not fewer than the rule |
| False events, each group of clips | not more than the rule |
| The stretched picture and the 1440p clip of round 4 | not worse than the rule |
| Time of the new picture features for one sample | give the number |

## Deliver

1. `docs/research/auto-clip-detector.md`: new sections after section 49, with the title "Round 5". Do not change sections 1 to 49, but you can add one line at the top that points to round 5. Simplified Technical English. No personal data, no player names, no video addresses, no names of the sites of the videos, no frames and no sounds of the game (COMMON.md 3.7). Write "private test clips" for the fn8 recordings: the document does not say whose clips they are.
2. `scratch/ac15/` (private): `labels.json`, `rules5.py` with the copy from before part B, `eval.py` with its saved output, the crop sheets, one sheet with every miss, every late event and every false event of part B, one sheet that shows an own kill row, a helper row and a row of the yellow portrait side by side, the list of the downloads (address, size, minutes).
3. Your final message. First line: the result of the decision rule of part B. Then: the tables of the targets for the 3 things under test, the counts of the test set and of the look-alikes, each test of the candidate as numbered steps with its numbers, the changed numbers (old value, new value, reason), the new picture features with their times, the absolute paths of the sheets and of the list of the downloads, and what stays not measured.

## Your files

- `docs/research/auto-clip-detector.md` (new sections only).
- `scratch/ac15/**` (gitignored, private).

Read-only: everything else. No code in `crates/` or `ui/`.

## Rules

1. COMMON.md applies. Never open a microphone. Play no sound. Do not capture the real screen. Start nothing that the owner can see or hear.
2. Run each long job through `scripts/low.cmd`: the owner may play.
3. Stay inside the download limits. If a limit stops you, report the row as `not enough data`. Part A and part B come before part C.
4. Give counts in your report, not time estimates.
5. If no test separates a look-alike from an own row, say so with the numbers that show it. A candidate that is equal to the rule is a valid result.
