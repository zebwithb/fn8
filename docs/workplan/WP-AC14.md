# WP-AC14: measure the detector of Highlights, round 4 (new matches for the rule and for the lower box limit, the enemy colour setting, a stretched picture)

Lane: Fable 5.2, thinking high (omp). Depends on: `docs/research/auto-clip-detector.md` sections 1 to 38 (commit `988fa65`) and the design `design/v2/spec.md` section 20. No product code. Runs at the same time as WP-AC13 (it ports the rule of round 3 to Rust) and WP-AC7 (the recorder). They do not touch your files.

## Goal

The owner asked (2026-12-07): "new feature: auto-clipping, how do existing  software implement it and how can we make it better?" The feature is `Highlights`. The owner chose: "Step 1 now: Kill, Multi-kill and Death." For 2 kills with 9 s between them the owner chose: "1 clip, label 2 KILLS. The second clip shows both kills, so it replaces the first clip." So the label of a clip is a promise: it counts the kills that the clip shows. Players of other recorders complain most about missed clips (research document `docs/research/auto-clipping.md`, section 1, point 3), so fn8 must say `No detection` when it cannot read a game.

Round 3 made a rule that is right in most of a full match (section 31). The review (section 38) left 3 questions that a port cannot answer:

1. Is the rule as good on matches that nobody looked at? And is the second set of numbers of section 36 (box 0.20, 3 of the 4 samples with the arrow) better? Round 3 chose it after a look at the misses, so it is not a clean result.
2. Does the rule work for a player with other settings of the game? Round 3 added a test of the enemy colour, and the game has a setting for the enemy colour. All matches of the test set have the default colours.
3. What does the rule do with a picture that is stretched from 4:3 to 16:9?

You answer them with measurements. You write no product code. A later package ports what you find.

Read first: the document (sections 26 to 38 with care), and `design/v2/spec.md` sections 20.3 and 20.6.

## Part A: the rule and the second set on new matches (do this first)

1. The 2 things under test are fixed now. Do not change them before the rows of part A are printed and saved.
   1. **The rule:** `rules3.frozen.py` of round 3 with the confirm limit of the review (section 38, point 5: a row gives an event only if it is confirmed 3.0 s or less after its first sample). The task text gives the Python reference.
   2. **The second set:** the same rule with a box limit of 0.20 and 3 of the 4 samples with the arrow.
2. Add 2 new full matches or more: public videos, standard mode, 1080p, 60 frames each second, the default colours of the game, 15 minutes or more of each, with nothing over the kill feed. In 1 of them the game shows the label of 2 letters in the place of the own name, as in f03 (section 38, point 4), if you find such a match in a short search. Find out which setting of the game gives this label, and say how sure you are.
3. Label each kill and each death of the player by eye, as round 3 did (section 28), and the spans in which the player is dead and watches.
4. Run the rule and the second set on the new matches 1 time. Print the rows of the targets for both. Save the output before you look at a miss.
5. **The decision rule, fixed now.** The second set replaces the numbers of the rule if, on the new matches, it finds more deaths, it has no more false events than the rule (kills and deaths together), and its multi-kill clips are not worse (the clips that exist, the right count, the clips with no real multi-kill). Else the rule stays. Write the result of this rule as the first line of your report. The integrator decides.
6. After the saved run: look at each miss and each false event, and give the cause of each.

## Part B: settings of the game that change the kill feed

1. **The enemy colour.** The game has a setting for it with 4 values: red (the default), purple and 2 yellows. Find out from public videos if the setting changes the colour of the enemy plate in the kill feed (the review did not verify this). If it does: for each of the 3 other values, get 10 minutes or more of a match, label it by eye, and measure the rule and the second set as they are.
2. If a value breaks the rule: find a test of the plates that works for all 4 values (for example "a plate that is not the ally colour", or a short list of enemy colours). Look also at the own mark with a yellow enemy colour: the yellow maps of the rule can take a yellow plate for a part of the own mark. Measure the changed rule on these videos and on all labelled data of rounds 1 to 3. It must not make the default colours worse. These videos are a tune part then: say so beside each number.
3. **The ally colour.** Find out if a setting of the game changes the colour of the ally plate. If one does, treat it as the enemy colour.
4. **A test for `No detection` that needs only the kill feed region:** rows of any player show for a long time, and no row is an own row. Give the numbers for a limit (for example N rows of any player with no own row between them) on all full matches: the false alarms, and the time to the alarm in a video in which the rule finds nothing because of its colours. A player with 0 kills and 0 deaths in many rounds must not get an alarm too early: say what the limit costs.

## Part C: a stretched picture and a larger source (if the limits allow)

1. A real 4:3 picture stretched to 16:9 (factor 1.33): 10 minutes or more of a public match with kills and deaths of the player, labels by eye. Measure the rule and the second set as they are. Then say what must change (the box widths, the windows, the row end of the layout test), and if a test can see that a picture is stretched.
2. A source above 1080p: 10 minutes or more at 1440p, labels by eye, the rule and the second set as they are. The live recorder scales its region from the size of the game to 410 x 252 px.

## Part D: proposals (after the results of parts A to C are saved)

Section 36 says: "The next step is a rule that starts from the arrow and the plates, with the box only for the place of the row." If parts A to C show that the box is still the weak part, write this rule (`scratch/ac14/rules4.py`), tune it on the data of rounds 1 to 3, and report it on the matches of part A. You looked at the misses of these matches before, so say this beside each number. More open causes: the false kill of v2 (the row of a teammate on an orange wall, section 31) and the limit of the layout test (section 37, point 3). Parts A and B are the task. Part D is optional.

## Test set

1. The data of rounds 1 to 3 (features, region videos, labels, tools): the task text gives the folder. It is read-only. Copy only what you need into `scratch/ac14/` (the features are small, the region videos are large).
2. New public videos: at most 8 videos, 110 minutes and 6 GB in total. Plan the downloads before you start them, and download only the minutes that you need. Analyse on this PC only. Download no sound. Delete the videos at the end.
3. Labels: by eye on crop sheets. A label never comes only from the detector under test. To find the rows of a full match, you can use a detector with very low limits to propose times, if you also read the kill feed on a fixed grid (every 2 s or closer) for all minutes.
4. The private test clips: the task text gives their folder. New clips can appear there while you work. Give their rows apart from the public rows.

## Method

1. Offline only, in Python (numpy, scipy, OpenCV). No GPU code, no live capture, no sound output.
2. Act like the live recorder: 2 samples each second.
3. The rule reads only the kill feed region (x 0.68 to 1.00, y 0.07 to 0.42 of the frame, 2 times each second). This is the part of the picture that the owner said yes to. A rule that needs another part needs a new yes: do not build on one, and say so if nothing else works.
4. Prefer a rule that needs no stored picture and no text of the game.
5. Write each changed number as "old value, new value, reason". Put a changed rule into one file with one function that gives the events from the pictures. Say which picture features are new.
6. Do not open the source code of other recorders or kill detectors (for example Segra and RePlays, both GPL).

## Targets

`scratch/ac14/eval.py` prints one row for each target, for the rule and for the second set, and exits with 1 when a row with enough data fails. A row that you measured only on public videos is marked `proxy`. A row with fewer than 10 cases says `not enough data`.

| Target (part A: the new full matches) | Limit |
|---|---|
| `Kill`: found | 95% or more |
| `Kill`: false | 1 or fewer for each hour |
| `Death`: found | 95% or more |
| `Death`: false | 1 or fewer for each hour |
| Second events for one kill or one death | 0 |
| Events from a row of a teammate (the player lives or watches) | 0, with 10 minutes or more of watching |
| Multi-kill clips with the default switches | 95% of the clips exist, 90% with the right count, 0 clips with no real multi-kill |
| `No detection` (black bars, layout test): false alarms, all match minutes | 0 |

| Target (parts B and C) | Limit |
|---|---|
| Each value of the enemy colour: `Kill` and `Death` found, false events | the limits of part A, or the new test of `No detection` fires in 3 minutes or less of play |
| The default colours with a changed plate test, all labelled data of rounds 1 to 3 | not worse than the rule in each number |
| The new test of `No detection`: false alarms, all full matches | 0 |
| A picture stretched by 1.33 | right events, or `No detection`. 0 deaths that come out as kills. |
| A source of 1440p | the limits of part A |

## Deliver

1. `docs/research/auto-clip-detector.md`: new sections after section 38, with the title "Round 4". Do not change sections 1 to 38, but you can add one line at the top that points to round 4. Simplified Technical English. No personal data, no player names, no video addresses, no names of the sites of the videos, no frames and no sounds of the game (COMMON.md 3.7). Write "private test clips" for the fn8 recordings: the document does not say whose clips they are.
2. `scratch/ac14/` (private): `labels.json`, `eval.py` with its saved output, the crop sheets, one sheet with every miss and every false event of part A, one sheet that shows a kill feed row for each value of the enemy colour, the list of the downloads (address, size, minutes), and each changed rule file.
3. Your final message. First line: the result of the decision rule of part A. Then: the tables of the targets for the rule and for the second set, the counts of the test set, the answer for each setting of part B (does it change the kill feed, what breaks, what repairs it), the numbers of part C, each proposal with its numbers, the absolute paths of the sheets and of the list of the downloads, and what stays not measured.

## Your files

- `docs/research/auto-clip-detector.md` (new sections only).
- `scratch/ac14/**` (gitignored, private).

Read-only: everything else. No code in `crates/` or `ui/`.

## Rules

1. COMMON.md applies. Never open a microphone. Play no sound. Do not capture the real screen. Start nothing that the owner can see or hear.
2. Run each long job through `scripts/low.cmd`: the owner may play.
3. Stay inside the download limits. If a limit stops you, report the row as `not enough data`. Parts A and B come before part C.
4. Give counts in your report, not time estimates.
