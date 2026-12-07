# WP-AC12: measure the detector of Highlights, round 3 (full matches: second events, the COMBAT REPORT panel, a moved kill feed)

Lane: Fable 5.2, thinking high (omp). Depends on: `docs/research/auto-clip-detector.md` sections 1 to 26 (commit `55b0c52`) and the design `design/v2/spec.md` section 20. No product code. Runs at the same time as WP-AC11 (it ports the rule of round 2 to Rust) and WP-AC8 (the screens). They do not touch your files.

## Goal

The owner asked (2026-12-07): "new feature: auto-clipping, how do existing  software implement it and how can we make it better?" The feature is `Highlights`. The owner chose: "Step 1 now: Kill, Multi-kill and Death." For 2 kills with 9 s between them the owner chose: "1 clip, label 2 KILLS. The second clip shows both kills, so it replaces the first clip." So the label of a clip is a promise: it counts the kills that the clip shows.

Round 2 made the rule better on short clips. The review (section 26) then looked at each event of one full match by eye: 3 of 13 kill events and 4 of 12 death events are false. 2 of them are a second event for one kill. With the default switches, each gives a clip `2 KILLS` that shows 1 kill. The report rows of round 2 did not show this, because most of their minutes are short clips with few buy phases.

You change the rule so that it is right in a full match, and you prove it on full matches that the rule did not see before. You write no product code. A later package ports your changes.

Read first: the document (all sections, with the reviews in sections 11 and 26), and `design/v2/spec.md` sections 20.3 and 20.6.

## What to measure

Each item gets a section in the document with its numbers, its rule as numbered steps, and its limits.

1. **Full matches with labels.** Label each kill and each death of the player in f01 (by eye, as the labels of the first rounds). Add 2 new full matches for the report part: public videos, standard mode, 1080p, 60 frames each second, 15 minutes or more of each, with the kill feed and the lower right part of the kill feed region not covered. Label them the same way, and label the spans in which the player is dead and watches a teammate.
2. **The parts.** Tune part: v1 and f01 (the review used f01), and the tune clips of round 2. Report part: v2, v3, the 2 new matches, and the report clips of round 2. Decide this before the first run of the detector on the new matches. Do not change the rule after you look at a miss or a false event of the report part: if you look, say so.
3. **The causes of section 26, point 4.** For each cause: a change of the rule (old value, new value, reason), measured alone and with the others:
   1. The strong box test that passes with no colour and no side support (the row of a teammate, the row of an enemy on a pale wall).
   2. The COMBAT REPORT panel: the player card with a yellow frame at the 6th row place, at the death and in the next buy phase.
   3. The tracker: a track of 1 or 2 samples takes an own row that moves up. A row that moves up by 2 places in one sample is a new row. A new row comes only below the rows that show (round 2 has tests for the rows of any player).
   4. The row of a teammate in front of a wall with a pale pattern that passes the full kill test for 2 samples.
   5. Second events of one death, and the test "at most 1 death event in N seconds" (section 26, point 5): keep it, change it or drop it, with numbers.
   6. The second kill test of round 2 and the rows of teammates (point 4.7): the rule gives 0 events for a row of a teammate, while the player lives and while the player watches.
4. **A moved kill feed** (sections 20 and 26, point 6). A side test that uses the place of the box in its row, not a fixed x of the frame. Measure moves of 3% and 10% to the left and to the right. Measure a stretched picture: make it from the 3 clips of round 2 with a 4:3 picture (cut the black bars, scale the picture to 16:9). For each case the result is one of 2: the events are right, or a test shows `No detection` in 30 s or less. A death that comes out as a kill is the worst result.
5. **A death under a screen effect** (section 25, point 1), if the full matches have cases.
6. **The cost.** The owner said yes to the read of the kill feed region only (x 0.68 to 1.00, y 0.07 to 0.42 of the frame, 2 times each second). A rule for step 1 that needs another part of the picture needs a new yes: do not build on one, and say so if nothing else works. Give the time of each new picture feature for one sample (numpy, 1 thread). The limit of the Rust detector is 2 ms for one sample.

Not in this round: `Ace`, `Clutch` and round boundaries (step 2).

## Test set

1. The data of round 1 and round 2 (features, region videos, labels, tools): the task text gives the folder. It is read-only: copy what you need into `scratch/ac12/`.
2. New public videos: only the 2 full matches (and a third one if a video proves to be not usable). At most 3 GB and 50 minutes in total. Plan the downloads before you start them. Analyse on this PC only. Download no sound. Delete the videos at the end.
3. Labels: by eye on crop sheets. A label never comes only from the detector under test. To find the rows of a full match, you can use a detector with very low limits to propose times, if you also read the kill feed on a fixed grid (every 2 s or closer) for all minutes.
4. The private test clips: the task text gives their folder. New clips can appear there while you work. Give their rows apart from the public rows.

## Method

1. Offline only, in Python (numpy, scipy, OpenCV). No GPU code, no live capture, no sound output.
2. Act like the live recorder: 2 samples each second. The rule of round 2 (`rules2.py`: `p4_events` with a hold of 4 samples and a row life of 5.0 s) is the start.
3. Prefer a rule that needs no stored picture and no text of the game.
4. Write each changed number as "old value, new value, reason". Put the whole rule into one file (`scratch/ac12/rules3.py`) with one function that gives the events from the pictures: the port package reads it. Say which picture features are new, because the port must build them in Rust.
5. Do not open the source code of other recorders or kill detectors (for example Segra and RePlays, both GPL).

## Targets

`scratch/ac12/eval.py` prints one row for each target and exits with 1 when a row with enough data fails. A row that you measured only on public videos is marked `proxy`. A row with fewer than 10 cases says `not enough data`.

| Target (report part) | Limit |
|---|---|
| `Kill`: found, full matches | 95% or more |
| `Kill`: false, full matches | 1 or fewer for each hour |
| `Death`: found, full matches | 95% or more |
| `Death`: false, full matches | 1 or fewer for each hour |
| Second events for one kill or one death, full matches | 0 |
| Events from a row of a teammate, full matches (the player lives or watches) | 0, with 10 minutes or more of watching |
| Multi-kill clips with the default switches, full matches | 95% of the clips exist, 90% with the right count, 0 clips with no real multi-kill |
| The short clips of round 2, report part | not worse than section 24: 98 of 107 kills, 3 false kills, 15 of 17 deaths, 1 false death |
| A moved kill feed (3%, 10%, stretched) | right events, or `No detection` in 30 s or less. 0 deaths that come out as kills. |
| `No detection`: false alarms, all match minutes | 0 |
| Time of the new picture features for one sample | give the number |

## Deliver

1. `docs/research/auto-clip-detector.md`: new sections after section 26, with the title "Round 3". Do not change sections 1 to 26, but you can add one line at the top that points to round 3. Simplified Technical English. No personal data, no player names, no video addresses, no names of the sites of the videos, no frames and no sounds of the game (COMMON.md 3.7). Write "private test clips" for the fn8 recordings: the document does not say whose clips they are.
2. `scratch/ac12/` (private): `labels.json`, `rules3.py`, `eval.py`, the crop sheets, one sheet with every miss and every false event of the full matches, the list of the downloads (address, size, minutes).
3. Your final message: the table of the targets, the counts of the test set, the changed numbers of the rule with the new picture features, the absolute path of the miss sheet and of the list of the downloads, and what the first match of the owner with the feature must show that no public video can show.

## Your files

- `docs/research/auto-clip-detector.md` (new sections only).
- `scratch/ac12/**` (gitignored, private).

Read-only: everything else. No code in `crates/` or `ui/`.

## Rules

1. COMMON.md applies. Never open a microphone. Play no sound. Do not capture the real screen.
2. Run each long job through `scripts/low.cmd`: the owner may play.
3. Stay inside the download limits. If a limit stops you, report the row as `not enough data`.
4. Give counts in your report, not time estimates.
