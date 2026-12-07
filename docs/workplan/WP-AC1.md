# WP-AC1: measure the detector for automatic clips (Valorant)

Lane: Opus 5.5, thinking high (omp). Depends on: the research in `docs/research/auto-clipping.md`. WP-D15 designs the screens at the same time.

## Goal

The owner asked (2026-12-07): "new feature: auto-clipping, how do existing  software implement it and how can we make it better?" fn8 will save a clip by itself when a moment happens in the game. It finds the moment in its own recording: small regions of the picture and the game sound. It adds no program part to the game, reads no game memory, changes no game file and shows nothing during the match.

The owner chose (form, 2026-12-07, binding):

1. Moments: `Kill` (each kill of the player), `Multi-kill` (2 or more kills in one fight), `Ace`, `Clutch`, `Death` (the player's own death). No clip for a round win or a match win.
2. Valorant first. Overwatch 2 comes after it and is not part of this package.
3. "Measure the detector on real clips and draw the screens, at the same time. No build before you see the screens."

You measure. You write no product code. The engine package is briefed after your numbers and after the owner approved the screens.

## What is known

Read `docs/research/auto-clipping.md` first. Sections 5 and 6 give the signals and a first look on 3 clips:

- Picture, by eye: the kill banner showed for 6 of 6 kills of the player.
- Sound: a plain matcher with reference kill sounds found 4 of 6 kills, a phase-only matcher 5 of 6. The scores are low.
- Trap: an announcer line is at the time of some kills. It also plays for a teammate's kill. Check each sound against the picture.

## Signals to measure

Measure each signal alone. Then measure the best combination.

| Id | Signal | Gives |
|---|---|---|
| P1 | Kill banner at the bottom centre | A kill of the player. Weapon skins change the art. |
| P2 | Kill feed at the top right: the row with the player's own mark | Kill (player on the left side), death (player on the right side) |
| P3 | Header at the top centre: one portrait for each living player | Context: last player of the team, enemies left |
| P4 | Banner at the top centre at the end of a round (for example `CLUTCH`, `ACE`) | Clutch, ace |
| P5 | The view after the player's death (the report on the right, the watch controls) | Death, and the time in which a kill on the screen is not the player's kill |
| S1 | Kill sounds in the `Game` track | Kill, and the number of the kill in the round |
| S2 | Announcer lines in the `Game` track (fixed sounds) | Ace, clutch, one enemy left |

You may add a signal that you find. Prefer methods that need no stored picture or sound of the game: fn8 cannot ship files of the publisher. If a method needs templates, say where a user's fn8 gets them.

## Test set

1. The integrator's private clips and notes. The task text gives the path. The clip files are read-only.
2. Public gameplay videos, for other weapon skins and other settings. Download them into `scratch/ac1/video/` (at most 3 GB in total, at most 40 minutes of play). Analyse them on this PC only.
3. The set must contain, with real counts in your report:
   - 60 or more kills of the player and 15 or more deaths.
   - Aces and clutches: as many as you find without cuts and edits (target 5 of each).
   - 10 or more minutes in which the player is dead and watches a teammate who gets kills.
   - Menu, agent select, buy phase and the end of a match.
   - 1080p and 1440p. One or more videos with an enemy colour that is not red. Say which game modes the set covers.
4. Labels: find each event by eye on crop sheets (the read tool shows pictures). A label must never come only from the detector under test. Check 10 random minutes fully by eye for events that every detector missed.
5. Tune on one part of the set. Report on the other part (or leave one video out in turn). Say which.

## Method

1. Offline only. Decode with the FFmpeg of `.dev`. Python with numpy, scipy and OpenCV is allowed (a venv in `scratch/ac1/` if you need more packages; no system install).
2. No GPU code. No live capture. No sound output. COMMON.md 2.10: a new GPU code path needs the owner's yes before its first run. The live recorder would read the regions on the GPU: describe that path, do not run it.
3. Act like the live recorder: sample the picture at 2, 4 and 10 times per second and give the result for each rate. Scale each region to the small size that the detector needs, and give the bytes per second that the recorder must read from the GPU.
4. Give the delay from the event to the moment the rule fires.
5. Do not open the source code of other recorders or kill detectors (for example Segra and RePlays, both GPL). Use the signals of this brief and your own look at the pictures. The facts in `docs/research/auto-clipping.md` are allowed.

## Targets

`scratch/ac1/eval.py` prints one row for each target and exits with 1 when a row with enough data fails.

| Target | Limit |
|---|---|
| `Kill`: found | 95% or more of the kills in the report part |
| `Kill`: false | 1 or fewer for each hour of video |
| `Death`: found | 95% or more |
| `Death`: false | 1 or fewer for each hour |
| Kills of a watched teammate while the player is dead | 0 counted |
| `Ace`, `Clutch` | Give found and false counts. With fewer than 10 cases the row says `not enough data`. |
| Delay | 2 s or less |
| Data from the GPU at the recommended rate | 2 MB or less for each second |
| CPU time of the prototype (1 thread) for each second of video | Give the number. It has no limit: the Rust port is measured in the engine package. |

A target that you can measure only on public videos, and not on fn8's own recording, is marked `proxy` in the table.

## Additions from the design (2026-12-07, sent to the running agent as a steer)

WP-D15 designed the screens (spec section 20 on its branch). The screens need 4 more facts from this package.

1. **Detection state.** The app shows for each game `Watching` or `No detection`. `No detection` means: the game records, a match runs, and the screen elements are not where the detector expects them. Other recorders miss clips with no warning: this is the top complaint of players. Find a test that sets `No detection` from the recording only (picture regions, game sound, the size of the capture). It must not fire in a menu, in a lobby, in agent select or between matches. Measure it:
   - False alarms on the menu minutes and on the match minutes of your set. Limit: 0. This is a new row of `eval.py`.
   - Found: move the layout by hand (shift the regions by 3% and by 10% of the frame, a frame with black bars, a 4:3 picture that is stretched) and give the time until the test fires. This row has no limit.
   - If no reliable test exists, say so. Then give the best partial test, for example a capture size that the detector does not support, which fn8 knows at the start of the game.
2. **Counts.** Say which of these the detector can give, with numbers:
   - The time of each kill of the player. This is necessary: the label of a clip counts the kills that the clip shows.
   - The number of the kill in the round.
   - The start and the end of each round.
   - How it finds `Ace` and `Clutch`: from the banner of the game, or from the counts above.
3. **Volume.** From your labels, give the count of each moment for each hour of play and for each match: kills, groups of 2 or more kills inside 30 s, aces, clutches, deaths. The default size cap of the list of automatic clips depends on it.
4. **Words.** In the document, name each screen element with the word that players use (for example "kill banner"). The help texts of the app use these words.

Put the 4 answers into `docs/research/auto-clip-detector.md`, each under its own heading. Nothing else changes: the targets above, the test set, the method and the rules stay.

## Deliver

1. `docs/research/auto-clip-detector.md`: the result table, the recommended detector (regions as fractions of the frame, rates, rules as numbered steps), what breaks it (settings, modes, resolutions, languages), the data it needs at run time, the cost, the new code paths that the recorder needs, and the open points. Simplified Technical English. No personal data, no player names, no frames and no sounds of the game (COMMON.md 3.7).
2. `scratch/ac1/` (private): `labels.json`, `eval.py`, the crop sheets, one sheet with every miss and every false alarm, the list of the downloaded videos (address, size, minutes), and a cleanup list.
3. Delete the downloaded videos at the end. Keep the labels and the small crops.
4. Your final message: the table, the counts of the test set, the absolute path of the sheet with the misses, and the list of downloads.

## Your files

- `docs/research/auto-clip-detector.md` (new).
- `scratch/ac1/**` (gitignored, private).

Read-only: everything else. No code in `crates/` or `ui/`.

## Rules

1. COMMON.md applies. Never open a microphone. Play no sound. Do not capture the real screen.
2. Run each long job through `scripts/low.cmd`: the owner may play.
3. Give counts in your report, not time estimates.
