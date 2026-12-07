# WP-AC4: measure the detector of Highlights, round 2 (Ace, Clutch, the misses, `No detection`)

Lane: Opus 5.5, thinking high (omp). Depends on: `docs/research/auto-clip-detector.md` (WP-AC1, with the review in its section 11) and the design `design/v2/spec.md` section 20.

## Goal

The owner asked (2026-12-07): "new feature: auto-clipping, how do existing  software implement it and how can we make it better?" The feature is `Highlights`. WP-AC1 measured a detector for Valorant: the row of the kill feed with the player's own mark gives the time of each kill and each death. 4 of its 7 limits failed by a small margin, and 2 kinds are not ready.

The owner chose (form, 2026-12-07): "Step 1 now: Kill, Multi-kill and Death. Ace and Clutch come in step 2, after one more measurement." You do that measurement. You write no product code. WP-AC3 ports the rule of WP-AC1 to Rust at the same time. It does not touch your files.

Read first: `docs/research/auto-clip-detector.md` (all sections), `design/v2/spec.md` sections 20.3, 20.6 and 20.15.

## What to measure

Each item gets a section in the document with its numbers, its rule as numbered steps, and its limits.

1. **Ace.** A rule that finds an ace of the player, with 10 or more real cases. Sources to try: the round result banner of the game, a count of the player's kills between round boundaries, the top bar. Give found and false counts. Say if the rule needs the language of the game.
2. **Clutch.** A rule that finds a round that the player won as the last living player of the team, with 10 or more real cases. Sources to try: the top bar portraits, the round result banner.
3. **Round boundaries.** The start and the end of each round. WP-AC1 found 17 of 33 round ends with 8 false. Limit: 95% found, and 1 false or fewer for each hour.
4. **The misses of the kill and death rows.** Change the rule so that the 4 failed rows of WP-AC1 pass on the report part. Causes that WP-AC1 and the review named: a white flash over the kill feed, a soft picture, a yellow background, and 2 new rows of the player in one sample (2 kills, or a kill and the death). Do not tune on the report part: use the tune part and new videos. Keep 0 kills of a watched teammate.
5. **`No detection`.** The app must say when fn8 finds nothing because the layout is wrong. WP-AC1 found tests only for a wrong picture size and for black bars. Measure a test "the kill feed is alive": fn8 sees rows of any player at the row places while a match runs. Limits: 0 false alarms in match minutes, and no alarm in a menu, in agent select and between matches. Give the time until the test fires after the layout moves. If the test needs more of the picture than the kill feed region (x 0.68 to 1.00, y 0.07 to 0.42), say which part and how many bytes each second.
6. **What the first set did not have.** Each with its own rows: agent select, a colour-blind mode or an enemy colour that is not red (yellow is the hard case: the own mark is yellow), the modes Deathmatch, Team Deathmatch, Swiftplay and Spike Rush, 10 minutes or more of spectating, and one more resolution if you find it.
7. **fn8 recordings.** The task text gives the folder of the private test clips. New clips can appear there while you work. Give their rows apart from the public rows.
8. **Delay.** The limit was 2 s, and the kill rows need 1.0 s of presence. Say what the shortest safe hold is, and what it costs in false events.

## Test set

1. The data of WP-AC1 (features, crops, labels, tools): the task text gives its folder. It is read-only: copy what you need into `scratch/ac4/`.
2. New public videos, for the cases above. Download them into `scratch/ac4/video/`: at most 4 GB in total, and at most 60 minutes of play in total. For aces and clutches you can use videos that are a list of rounds, if each round is whole and nothing covers the regions that you measure. Analyse on this PC only. Delete the videos at the end.
3. Labels: by eye on crop sheets. A label never comes only from the detector under test.
4. Keep a tune part and a report part. Say which video is in which part. The report part of WP-AC1 (v2, v3, o7, o8) stays a report part.

## Method

1. Offline only, in Python (numpy, scipy, OpenCV; a venv in `scratch/ac4/` if you need more). No GPU code, no live capture, no sound output.
2. Act like the live recorder: 2 samples each second is the base rate. If a rule needs a second region or a higher rate, give the bytes that the recorder must read from the GPU each second. The limit for all regions together is 4 MB each second at 1080p.
3. Prefer rules that need no stored picture and no stored sound of the game: fn8 cannot ship files of the publisher. A rule that reads text must say how it works in other languages.
4. Write each changed number of the rule of section 4 as "old value, new value, reason". WP-AC3 ports the old rule to Rust now. A later package ports your changes.
5. Do not open the source code of other recorders or kill detectors (for example Segra and RePlays, both GPL).

## Targets

`scratch/ac4/eval.py` prints one row for each target and exits with 1 when a row with enough data fails. A row that you measured only on public videos is marked `proxy`. A row with fewer than 10 cases says `not enough data`.

| Target | Limit |
|---|---|
| `Kill`: found, report part | 95% or more |
| `Kill`: false | 1 or fewer for each hour |
| `Death`: found | 95% or more |
| `Death`: false | 1 or fewer for each hour |
| Kills of a watched teammate while the player is dead | 0 |
| Multi-kill clips with the default switches (the table of section 11 of the document) | 95% of the clips exist, 90% with the right count, 0 clips with no real multi-kill |
| `Ace`: found, false | 90% or more of 10 cases or more, 0 false in the match minutes |
| `Clutch`: found, false | 90% or more of 10 cases or more, 0 false in the match minutes |
| Round ends | 95% found, 1 false or fewer for each hour |
| `No detection`: false alarms | 0 |
| Data from the GPU, all regions | 4 MB or less for each second at 1080p |

## Deliver

1. `docs/research/auto-clip-detector.md`: new sections after section 11, with the title "Round 2". Do not change sections 1 to 11, but you can add one line at the top that points to round 2. Simplified Technical English. No personal data, no player names, no video addresses, no frames and no sounds of the game (COMMON.md 3.7). Write "private test clips" for the fn8 recordings: the document does not say whose clips they are.
2. `scratch/ac4/` (private): `labels.json`, `eval.py`, the crop sheets, one sheet with every miss and every false event, the list of the downloads (address, size, minutes), and a cleanup list.
3. Your final message: the table of the targets, the counts of the test set, the changed numbers of the rule, the absolute path of the miss sheet, and the list of the downloads.

## Your files

- `docs/research/auto-clip-detector.md` (new sections only).
- `scratch/ac4/**` (gitignored, private).

Read-only: everything else. No code in `crates/` or `ui/`.

## Rules

1. COMMON.md applies. Never open a microphone. Play no sound. Do not capture the real screen.
2. Run each long job through `scripts/low.cmd`: the owner may play.
3. Stay inside the download limits. If a limit stops you, report the row as `not enough data`.
4. Give counts in your report, not time estimates.
