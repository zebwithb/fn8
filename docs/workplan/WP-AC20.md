# WP-AC20: measure Highlights on 4:3 and 16:10 pictures (Valorant and Overwatch 2): where each part of the picture goes, and a proof on matches in these shapes

Lane: Opus 5.5, thinking high (omp; owner 2026-12-11: "use opus instead"). Depends on: `docs/research/auto-clip-detector.md` (Valorant), `docs/research/auto-clip-detector-overwatch.md` (Overwatch 2, sections 36 to 53), `crates/fn8-highlights/src/region.rs`, `bars.rs`, `games.rs` and the design `design/v2/spec.md` section 20. No product code. Nothing else of Highlights runs at the same time.

## Goal

A tester played Overwatch 2 on a laptop with a 1920x1200 screen (16:10). Highlights showed `No detection`. The log said: `Highlights: no detection in Overwatch (picture_shape): the frames are 1920x1200, not 16:9. fn8 saves no highlight.`

The owner asked "can we add support for every resolution?" and then decided (2026-12-11): "keep it to the most common matches, 4:3 and 16:10 should be added".

Each 16:9 size works now: the parts of the picture are fractions of the frame. The problem is the shape. The test `is_16_by_9` (tolerance 1%) stops each other shape, and the black bar test stops a picture with bars at its sides. Both rules of the product (Valorant and Overwatch 2) were measured on 16:9 pictures only.

You find out, for each game and for 4:3 and 16:10:

1. Which picture the game draws, for each setting of the game that changes it, and which frames fn8 then gets.
2. Where each part of the picture of the rule is in these frames (a "place rule").
3. Whether the rule of the product, unchanged, with the parts at these places, finds the events on matches in that shape.

"Not ready", with the numbers that show it, is a valid result for a case. A case that has no proof keeps `No detection` in the product: a guessed place gives false clips.

"Our method" stays: fn8 finds the moment in its own recording. The recorder copies small parts of the picture, and a rule of colours and shapes reads them on the CPU. No program part in the game, no game memory, no game file, no upload, nothing on the screen during the match. No text reader, and no stored picture of the game. The parts stay the parts that the owner approved (Valorant: the kill feed. Overwatch 2: the notice and the band). A new part or a larger part needs a new yes of the owner: propose it, do not use it.

## What is known (check each one)

1. **Valorant** has a setting for a picture that is not 16:9 ("Aspect Ratio Method": letterbox or fill, by public guides). With fill, a 4:3 resolution (for example 1440x1080) gives a picture that the screen stretches. Round 4 measured public videos of a 4:3 stretch: the rule found the events with no change. But those videos were uploaded at 16:9 after the stretch. fn8 records the window of the game, so it can get the 1440x1080 frame from before the stretch. Find which frames fn8 gets.
2. **Overwatch 2** draws a full 16:10 picture with no bars (forum posts). The HUD then moves. It is not known whether the HUD scales with the height or with the width, and to which edge or point each part is fixed. For 4:3 and for 21:9 the posts tell of black bars. Check each claim on frames.
3. **What fn8 gets.** fn8 records the window of the game. If the window capture fails, it records the monitor of the game (the tester's log shows this, with the error `0x80070057`). With exclusive fullscreen at a resolution that is not the resolution of the monitor, the frame size of each path is not known. Read `crates/fn8-capture` and the recorder code. Write what the code shows, and mark the rest `not measured`. Do not capture the real screen.
4. A video that a player uploads after a stretch is 16:9. A frame of fn8 from before the stretch is the same picture at a different width. Check this on one video: squeeze it back to 4:3 and compare.
5. The 2 gates of the product: `region::is_16_by_9` (test A) and `bars.rs` (test B, black bars at the sides of a 16:9 frame).
6. The Valorant rule scales the kill feed picture to a fixed width (410 px). The Overwatch rule reads the parts at the frame size. Check what each rule does with a picture that is narrower or wider for the same height.

## Part A: the cases (no rule yet)

1. Make a table of the cases: game x shape (4:3, 16:10) x setting of the game (fill, letterbox, native) x the frame of fn8 (size, bars). Use the settings menus in public videos and guides, and frames of public videos. Mark each case: common (many public videos or guides), rare, or not possible.
2. For each case: one frame, with each part of the rule marked at its 16:9 place and at its true place. Cover each player name.
3. Say which cases need no place rule (the parts are at the same fractions), which need a crop (bars), and which need a new place.

## Part B: the place rule (the tune part)

1. For each case that needs a place: measure the place of each part on frames of the tune part (videos that are not in the report part). Express the place as an anchor (an edge or the center of the frame) plus a size that follows the height or the width. Give the numbers for 1920x1200, 1680x1050, 1280x800, 1440x1080 and 1024x768.
2. For a case with bars: find the inner picture. The black bar test of the product reads the right 5% of the frame: say what it does on these frames.
3. Put the place rule into one file (`scratch/ac20/places.py`) with one function: (game, frame width, frame height, setting) to the rectangle of each part. The rules of the product do not change.
4. Then save a fixed copy with its file time.

## Part C: the proof (the report part)

**The order is strict.**

1. Fix `places.py` (part B, point 4). You can download and cut the report videos before this point. You make no label sheet and no feature file of a report match before this point.
2. Label the report part by eye, with the kinds of the rule of the game (Valorant: each kill of the player, each death. Overwatch 2: each multi-kill line with its level, each death). Check your labels with a scan that uses no rule. Save a copy of the labels.
3. Run the rule of the product with the parts at the places of `places.py`, 1 time. Save the output.
4. Then look at each miss, each late event and each false event, and give the cause of each.
5. No change of `places.py` after the first label sheet of a report match. A change after the run has no clean proof in this round: give its numbers apart, as "not clean".

The rule of the product:

1. Overwatch 2: the fixed rule of round 3 (`rules_ow3` in the private folder of round 3; the task text gives it), at 4 samples each second. The Rust port has parity with it (doc section 53).
2. Valorant: the Python files of the rule are gone. Run the Rust rule of `crates/fn8-highlights`, unchanged, from a small program in `scratch/ac20/` that uses the crate by its path and gives it the part pictures. Check it first on 16:9 frames of one public match: the events must equal the events of the same program with the 16:9 parts.
3. Give each part picture at the frame size that fn8 gets in the case (for a stretch: the 4:3 frame).

The test set:

1. Public videos from 2026-09-01 or later (Valorant: after the patch of 2026-03-17 is enough), full matches of a standard mode, the default colours, English, with nothing over the parts.
2. For each common case of part A: 2 full matches or more from 2 uploaders or more, 2 matches at most from one uploader, no uploader in the tune part and in the report part. Each case needs 20 events or more of each kind (Overwatch 2: 10 moments or more of `DOUBLE KILL` or higher). A case that does not reach its counts is `not enough data`: say what is missing, for example 1 match that a tester records on a 16:10 laptop.
3. Limits: at most 16 videos and 240 minutes in total. Download only the minutes that you need, with no sound. Cut only the regions that the rule and the labels need, then delete each download before the next one, so that the downloads use 3 GB or less at one time. `scratch/ac20/` stays under 6 GB. Analyse on this PC only.

The counting: the counting of the round of the rule (Overwatch 2: round 3, section 36 to 51. Valorant: round 5, found / late / false). Events and labels in the last 2.0 s of a clip are not counted.

## Targets

`scratch/ac20/eval.py` prints one row for each case and kind, marked `proxy`, and exits with 1 when a row with enough data fails. Each row gives the count of misses that its limit permits with its count of events.

| Target (each case, the report part) | Limit |
|---|---|
| Each kind: found or late | 90% or more |
| Each kind: false | 1 or fewer for each hour |
| Overwatch 2, multi-kill: the level of a found moment is right | 90% or more |
| Delay from the first sample of the sign to the event | 3.0 s or less |
| The same matches at 16:9 (the video as uploaded, the 16:9 parts), for a stretch case | give the counts, as a reference |

**When is a case ready for a port?** Fixed now: a case is ready if each of its kinds meets its limits on the report part. Write for each case: ready, not ready (with the cause), or not enough data. The integrator decides.

## Part D: what a port needs (after the saved run)

1. The place rule for each ready case, as numbers for `region.rs`, and the frame sizes that it covers.
2. The gates: which shapes pass test A, and what test B (black bars) must do for each case. A shape that is not ready keeps `picture_shape`.
3. The cost for one sample at the largest frame of each case. The limit is 1 ms (Overwatch 2) and 2 ms (Valorant).
4. What breaks it: settings of the game, other shapes, a window that does not fill the monitor.
5. The log line for a frame shape: numbers only.

## Deliver

1. A new doc `docs/research/auto-clip-shapes.md`. First the short answers: each case, ready or not, with found, late and false. Then: the table of cases, the place rule with its numbers, what fn8 gets in each case (code facts and `not measured`), the test set with counts, the result tables, the cause of each miss and each false event, part D, and what is not measured. Simplified Technical English. No personal data, no player names, no video addresses, no names of the sites of the videos, no frames and no sounds of the game in git.
2. `scratch/ac20/` (private): the frames of part A with names covered, `places.py` with its fixed copy, `labels.json` with the copy from before the run, the runner, `eval.py` with its saved outputs, one sheet with every miss, late event and false event, the list of the downloads (address, date, size, minutes, uploader as a letter), `NOTES.md` with the order of the work, and `README.md`.
3. Your final message. First: each case, "ready", "not ready" or "not enough data", with found, late and false. Then: the table of cases, the place rule, the counts of the test set, the absolute paths of the sheets, each point in which you did not follow this brief, and what stays not measured.

## Your files

- `docs/research/auto-clip-shapes.md` (new).
- `scratch/ac20/**` (gitignored, private).

Read-only: everything else. No code in `crates/` or `ui/`.

## Rules

1. COMMON.md applies. Note section 3.7. Never open a microphone. Play no sound. Do not capture the real screen. Start nothing that the owner can see or hear. Start no game and no program of another recorder.
2. Run each long job and each build through `scripts/low.cmd`: the owner may play.
3. Stay inside the limits of the test set. If a limit stops you, report the row as `not enough data`.
4. Give counts in your report, not time estimates.
5. Do not open the source code or the program files of other recorders or kill detectors (for example Segra, RePlays, OverwatchDataAnalysis: GPL. Medal, Outplayed, SteelSeries Moments: closed). Their public documents are allowed.
6. Mark each row from public videos `proxy`. A passing proxy is not a pass for the live recorder.
