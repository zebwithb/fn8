# WP-AC19: Highlights for Overwatch 2: the multi-kill of the game and the death (the port of the rule of round 3, 2 parts of the picture, the recorder)

Lane: Opus 5.5, thinking high (omp). Depends on: `docs/research/auto-clip-detector-overwatch.md` sections 36 to 52 (the rule of round 3 and its review, commit `6a8c3b2`), and the Highlights code of `master` (the crate `fn8-highlights`, the region tap of `fn8-encode`, the recorder). No other package of this lane runs. The other lane (subtitles) does not touch your files now.

## Goal

The owner asked (2026-12-07): "new feature: auto-clipping, how do existing  software implement it and how can we make it better?" The feature is `Highlights`: fn8 finds highlights in its own recording and saves a clip by itself. Valorant has it (step 1: `Kill`, `Multi-kill`, `Death`). The owner chose "Valorant first, Overwatch 2 after it".

For Overwatch 2 the owner chose what a `Multi-kill` is (2026-12-08): "Follow the game: a clip when the game shows DOUBLE KILL or more. About 13 clips each hour. It needs no name test. A kill also counts when a teammate made the last hit." After 3 rounds of measurement the owner said (2026-12-09): "Build it now. 1 agent builds Multi-kill and Death for Overwatch 2 into fn8. You get a test package and test 1 match." And for the picture: "Yes, 4 times each second. fn8 found 63 of 67. It reads fewer pixels each second than in Valorant."

You build this: the detector of this game in `fn8-highlights` (a port of the measured rule), the read of its 2 parts in the region tap, and the recorder that uses the detector of the game that records. After your package the integrator makes a test package, and the owner plays 1 match. So each event, and each thing that the rule stops, must be in the log with its numbers.

What the measurement says (sections 43 and 52, public videos, so each number is a proxy): with 4 samples each second the rule finds 63 of 67 multi-kills of the game and 150 of 150 deaths, with 0 false events in 5.24 hours. The level of each found multi-kill is right. Not measured: a frame of the fn8 recorder, the cost in Rust, a capture that is not 1920 x 1080, and a game language other than English.

Read first: the document, sections 36 to 52 (38 is the rule, 45 the parts, 46 what breaks it, 47 the log line and the notes for a port, 52 the review with its decisions). Then the doc comment of `crates/fn8-highlights/src/lib.rs`, `crates/fn8-encode/src/tap.rs`, `crates/fn8/src/highlights.rs` with `highlights/worker.rs` and `highlights/state.rs`, and `docs/workplan/WP-AC13.md` (how the last port proved that it is equal to the Python rule).

## The yes of the owner for the picture (binding)

fn8 may read 2 parts of the frame of this game, 4 times each second:

| Part | x | y | At 1920 x 1080 |
|---|---|---|---|
| notice (the notices below the crosshair) | 0.390 to 0.610 | 0.675 to 0.858 | 422 x 198 px at (749, 729) |
| band (the lower edge of the dark top band of a view) | 0.660 to 0.941 | 0.100 to 0.1454 | 540 x 49 px at (1267, 108) |

1. No other pixel of the frame comes to the CPU for this game. Not the rectangle around the 2 parts, not the kill feed, not the name plate.
2. No picture of a part, and no piece of one, goes into a file, a log or a message. The log has numbers only.
3. The edge of a rectangle is the fraction times the frame size, rounded to the nearest pixel. This is the cutter of the reference. `FeedRegion::pixels` rounds down and gives other rectangles.

## The reference

The Python rule of round 3 is private. The task text gives its folder. `rules_ow3.frozen.py` is the whole rule, and `P` holds its numbers. You port these parts: the grey part of `notice_boxes` (the death box, kind `D`) with `_runs`, `_bands` and `_boxes_of`, the `BoxTracker` for kind `D`, `line_of`, `line_numbers` and `line_level` (the multi-kill line), `view_step` (the view test), and `Detector` (`_view`, `_moment`, `update`). `cache3.py` holds the numbers of each sample of each clip (4 each second) and `replay`, which gives the events from them. `data3.py` gives the 2 part pictures of each sample from the region videos.

The Rust rule gives the same numbers and the same events as this code, sample for sample.

## Decisions of the integrator

They are fixed. If one cannot hold, stop and write why.

1. The game has the name `Overwatch`: the name of `crates/fn8-games/index.toml` and of `Status.game`.
2. The detector gives the kinds `Kill` and `Death`. `fn8-types` does not change. A multi-kill of the game with the level L is L highlights `Kill`. fn8 sees no single kill in this game: write this in the doc comment of the game.
3. The times of the kills. The first M of a moment with the level L gives L kills, each with the time of the first sample of the moment. A later M of the same moment gives 1 kill for each new level, with the time of the first of the 2 samples that made the level known. The reason is in section 52, point 2.6.
4. `complete_before`: each highlight that comes later has a time that is not before it, and it is never more than 3.0 s before the last sample. The ring keeps only 5 s more than the clip length (`RING_MARGIN` in `crates/fn8/src/highlights.rs`), and the recorder closes a clip with this value.
5. This game has 4 samples each second (0.25 s). Valorant keeps 2. The numbers of `P` do not change with the rate: the rows of the reference with 4 samples each second are the proof.
6. Not in the port: the red boxes (kinds `E` and `O`), the icon score and the pairing of the red boxes. M and D do not use them: `_boxes_of` for kind `D` reads the grey maps only.
7. `No detection` for this game has 1 test: the picture shape (16:9), as today. It has no black bar test, because the parts do not hold the edge of the frame. A view is not `No detection`.
8. No number of `P` changes, and no new test comes. The rule reads the English text of the game only.
9. A capture of another size: the detector scales each part to the size of the rule (422 x 198 and 540 x 49) with the `Scaler` of the crate. This is not measured.
10. No text and no design of the app changes. The list `Games` gets its second row from the data.
11. The tap uses 1 `RegionReader` for each rectangle, and `crates/fn8-capture/src/region.rs` does not change. So the GPU calls are the calls of today: a copy of a rectangle into a staging texture of its size, and a map with `DO_NOT_WAIT`. A new kind of GPU call is not allowed (COMMON.md 2.10).

## What to build

### Part A: the detector (`crates/fn8-highlights`)

1. The game in `games.rs`: `Overwatch` after `VALORANT`, with its kinds. A game also has its parts of the picture and its sample interval now. The recorder takes both from there.
2. The numbers of the rule as a type, each with a doc comment (`Measured: ...`) as `KillFeedRule` has them. The defaults are the values of `P`.
3. The picture features of one sample: the grey maps and the death boxes of the notice part, the numbers of the line place and the level of the line, and the step share of the band part with its line. Port these calls of the reference bit for bit: `cvtColor(BGR2GRAY)` for 8 bits, `erode` and `dilate` with a kernel of 1 x 7 (`_runs`), the top-hat with a square of 7 x 7 (`line_numbers`), and the median of numpy. The reference rounds some float values before a test reads them (`round(x, 3)` in `line_numbers`): give the same result at each tie.
4. The state between samples: the tracker of the death box, the moment of the line, the time of the last view, the time of the last D. One detector lives for the whole watch of a game, not for one clip.
5. The detector. It takes the 2 pictures of one sample (BGRA, any size, one capture time) and gives the highlights. It also gives `complete_before` (decision 4), a reset, the numbers of each highlight, each thing that the rule stopped in the last sample, and the totals.
   1. The numbers of M: the time of the first sample of the moment, the delay, the level, the width of the group, its left end and its right end, the width of the star row, the stroke share, the light share and the flat share, the count of the letter lines with strokes, the step share.
   2. The numbers of D: the width of the box, the count of the text groups, the step share.
   3. The stopped things: `M in a view`, `M too late` and `D in a view`, each with its level and the step share.
   4. The totals since the last reset: the samples, the samples with a line, the samples with a level, the samples with the step, the moments, the highlights of M and of D, and the stopped things of each kind.
   5. Each of these types has numbers only, is `Copy`, and has a `Display` of 1 log line.
6. One front for the recorder. The recorder must not name a game or a detector type. Give 1 type that is made for a game of `games()`, takes the pictures of the parts of 1 sample, and gives what the worker needs for each game: the highlights, the log numbers, `complete_before`, the tests of `No detection`, the totals and a reset. Valorant keeps each log line and each behaviour of today.
7. Synthetic pictures (the feature `synthetic`, filled rectangles only): the notice part with a line of each level 2 to 6, a death box, a light pill with dark text at the place of the line, and the band part in play and in a view. Put a table of the rectangles into the doc comment and into your final message.
8. The doc comment of `lib.rs`: the rule in short, and each new public item.

### Part B: the region tap (`crates/fn8-encode`)

1. A tap sample holds the pictures of 1 to 4 rectangles of ONE frame, with 1 time. The rectangles and the interval belong to the game that records. The recorder can change them while the tap lives: the change applies at the next tick, with no new pipeline.
2. A sample goes to the receiver when each of its rectangles is read. A failed copy or a failed read skips the whole sample, as today.
3. No allocation for a sample after the first samples of a size: the buffers go back to the tap, as today.
4. With 1 rectangle and 0.5 s the tap does what it does today: each test of today passes with its expectations of today. A source switch runs 2 pipelines for a moment (`crates/fn8/src/buffer.rs`): the tap of today handles it, so keep that. Say in the doc comment how `TapStats` count with more rectangles.
5. The doc comment of `lib.rs` has the new API. This is the contract change of this package: name it in your final message.

### Part C: the recorder (`crates/fn8`)

1. The tap reads the parts of the game that records, at the interval of that game (`detector_for`). With no detector for the game, or with `Save highlights` off, it reads nothing, as today.
2. The worker uses the front of part A. A change of the game makes a new detector. The game can change while fn8 runs (a match of Valorant, then a match of this game): the tap and the worker follow at the next buffer, with no restart of fn8. `Work::Bars` and the black bar test stay for a game that has this test.
3. The log.
   1. One line when the watch starts, with each rectangle and the rate. For example: `Highlights: fn8 reads 2 parts of the 1920x1080 picture, 4 times each second: 422x198 at (749, 729), 540x49 at (1267, 108).`
   2. One line for each highlight, with its numbers.
   3. One line for each thing that the rule stopped, with the words "log only".
   4. The totals at a flush and at the stop.
4. The rule for a capture of the monitor stays (`check_window`): with this game in exclusive fullscreen fn8 records the monitor, and the tap is on only while the window of the game fills the monitor.
5. `Status.highlights`, the tray, the automatic save, the replace and the cap do not change.

### Part D: the test with no game

1. `fn8-capture`: a synthetic mode that draws the 2 parts of this game with `ClearView` and rectangles, as `SyntheticMode::KillFeed` does for Valorant. Its script repeats: a line of level 2 that goes to level 3, a death box, and a view (the band with its edge) in which a line shows again. The rectangles are the rectangles of part A, point 7: a test compares them pixel for pixel, at 1080p and at 1440p.
2. `fn8.exe`: a flag beside `--kill-feed` (with `--synthetic` only). The buffer then counts as the game `Overwatch`.
3. `docs/auto-tests.md`, section 9: the new flag, its script, and the lines of its log.

### Part E: what follows the list of the games

1. `cargo test -p fn8-ui --test contract` writes its fixtures again with `FN8_UPDATE_FIXTURES=1`. The fixture `ui/src/lib/fixtures/highlights.json` gets the second game. Commit only the files with a real change: the others differ in their line ends only.
2. `ui/src/lib/highlights.test.ts` has expectations for the real list of the games. Change only these.

## Tests (each test fails without its change)

Synthetic pictures, in `fn8-highlights`:

1. A line of level 2 in 2 samples that are 0.25 s apart: 2 `Kill` with the time of the first sample. In 1 sample only: none. In 2 samples that are 1.75 s apart: none.
2. Level 2, then level 3: 2 `Kill`, then 1 `Kill` with the time of decision 3. Each level 2 to 6 gives its count. A line with a width between 2 levels gives none.
3. 2 samples of a lower level after a higher level: a new moment with its own kills.
4. A moment whose first known level comes more than 3.0 s after its first sample: none, and 1 stopped thing `M too late`.
5. A line while the band shows its edge: none, and 1 stopped thing `M in a view`. A line that starts 4.0 s or less after the last sample of a view: none. A line that starts later: its kills.
6. A death box: 1 `Death` with the time of its first sample. The box shows for 3 s: still 1. A second box 5 s later: none. A second box 6.5 s later: 1 more. A grey box with no text: none. A death box 4.0 s or less after a view: none, and 1 stopped thing `D in a view`. 1 sample with the edge alone does not stop a D.
7. A light pill with dark text at the place of the line: none. A line with strokes left of its group: none.
8. `complete_before`, a property test: no highlight has a time before the value after the call before it, and the value is never more than 3.0 s before the last sample.
9. The parts at the sizes of a 2560 x 1440 frame give the highlights of tests 1, 5 and 6.
10. A picture that the detector cannot read gives an error, and the detector keeps its state. A rule with other numbers never panics.
11. The games: 2 games, `Overwatch` with its kinds, its 2 parts and its interval. The rectangles at 1920 x 1080 are the rectangles of the table above. Give the rectangles at 2560 x 1440 too.

The tap (`fn8-encode`):

12. 2 rectangles at 0.25 s: 1 sample in each interval, with 2 pictures of the same frame and 1 time. A change of the rectangles and of the interval while the tap is on: the next sample has the new ones, and no `Repeat` comes before its first picture.
13. The GPU tests of the tap (`gpu_tap.rs`) with 2 rectangles: the pixels of each picture are the pixels of its rectangle.

The recorder (`fn8`):

14. Unit tests of the worker, as the tests there: the kills of a moment give 1 plan with the label of the level. A stopped thing gives its note and no plan. A change of the game gives a new detector. The totals come at a flush.
15. The synthetic video of part D is equal to the drawings of part A, and the detector finds the script at its times.
16. GPU, end to end, 1 test (a `gpu_` name, under 60 s): `fn8.exe --synthetic` with the new flag saves 1 clip `3 kills` with 3 marks, and it saves no clip for the line in the view. Its log has the line of the parts, the lines of the highlights with a `Death`, and 1 stopped line.
17. The tests of today stay green. The tests of the Valorant path keep their expectations, other than the log line of the parts.

Private parity (`#[ignore]`, names that start with `private_`, the data folder from an environment variable, as `private_parity.rs` does):

18. The state part, on each stored sample. Export from `cache3/<clip>.json` of each clip the numbers that `Detector.update` reads (the D boxes, the line numbers, the step share), and the events and the stopped things of `replay`: with 4 samples each second, and with 2 samples each second in the 2 phases. The Rust state part on the same numbers gives the same events and the same stopped things: 0 differences. The private test clips p6 and p7 in their order, with 1 detector and a gap of 69 s: p7 gives 0 events.
19. The picture part. For each clip in turn: export the 2 part pictures of each sample (4 each second, `data3.samples`), run the test, and delete the export. The D boxes, the line numbers, the level and the step share of each sample are equal to the stored numbers, and the events are equal. The target is 0 differences. A value at an exact tie of the float rounding can differ: count these samples, show 1 of them with its numbers, and the events must still be equal.
20. The rows, from the Rust events of test 19, with 4 samples each second. Report part: M 25 found and 0 late of 26, 0 false, the level right in 25 of 25, 0 in the spans, and D 64 of 64 with 0 false. Tune part: M 36 found and 2 late of 41, 0 false, and D 86 of 86 with 0 false. m1: M 3 found and 1 late of 4, and D 16 of 16. The private test clips: M 3 of 3. Count them with the count of the reference (`core3.py`, read only). If a number differs, find the cause before you report.
21. One export is about 0.33 MB for each sample, so a clip of 16 minutes is 1.3 GB. Keep your scratch folder under 3 GB at each time.

Cost and checks:

22. One sample of the 2 parts at the sizes of a 2560 x 1440 frame, with a line of level 3 and a death box, takes 1 ms or less (the lower quartile of 200 samples, release build). The budget is the budget of Valorant for each second: 4 ms. Print the median, and the time at 1920 x 1080. If the limit does not hold, say which part costs what. Do not raise the limit.
23. The cost tests of the recorder (`cost_`, release) for the new synthetic mode, with the limits of today.
24. The proxy test of the recorder (`gpu_proxy`, release, 4 runs of about 62 s) for the new synthetic mode: the CPU of fn8, the missed ticks and the memory with the highlights off and on, with the limits of the test of today.
25. Checks: `cargo fmt`, `cargo clippy --all-targets -- -D warnings` and `cargo test` for `fn8-highlights` (also with `--features synthetic`), `fn8-capture`, `fn8-encode`, `fn8`, `fn8-shell` and `fn8-ui`. In `ui/`: `bun install --frozen-lockfile` 1 time, then `bun run check`, `bun test` and `bun run design-check`.

## GPU runs

1. The GPU tests of this package use the calls that run today: `ClearView` rectangles, the encoder, the region copy and its read. They show no window.
2. Before each GPU run, read the log of the installed fn8: its last line about the buffer must say `fn8 waits for a game` or `Buffer off`. If a buffer of the owner runs, do not start the run: wait, or say so in your report.
3. After your first GPU run, read the System log for `nvlddmkm` events of the last hour. An event counts as a visible change of the desktop: stop each GPU run and report.

## Deliver

1. The code, the tests and the doc comments. Commit after each part, so that a stop of your run loses little.
2. Your final message: the new public items with their signatures, the new API of the tap, the numbers of the rule that you ported, each test count, the numbers of the private parity (clips, samples, differences, the rows of test 20), the numbers of tests 22 to 24, the table of the rectangles of the synthetic pictures, each new log line with 1 example, and each place where the Rust rule differs from the Python rule or from the document, with the reason.

## Your files

- `crates/fn8-highlights/**`.
- `crates/fn8-encode/src/tap.rs`, `crates/fn8-encode/tests/gpu_tap.rs`, and in `crates/fn8-encode/src/pipeline.rs` and `crates/fn8-encode/src/lib.rs` only what the tap needs.
- `crates/fn8-capture/src/synthetic.rs` and the doc comment of `crates/fn8-capture/src/lib.rs`: only the new synthetic mode.
- `crates/fn8/src/highlights.rs`, `crates/fn8/src/highlights/**`, `crates/fn8/tests/highlights.rs`, and in `crates/fn8/src/app.rs`, `cli.rs`, `settings.rs`, `recorder.rs` and `lib.rs` only what the parts above need.
- Each other `match` on `SyntheticMode` in the workspace: only the new arm.
- `crates/fn8-ui/tests/contract.rs` (only an expectation that pins the list of the games), `ui/src/lib/fixtures/**` (written again by the test), `ui/src/lib/highlights.test.ts` (part E).
- `docs/auto-tests.md` (section 9), `Cargo.lock`.
- `scratch/ac19/**` (gitignored, private): the exports and your tools.

Read-only: everything else. This includes `crates/fn8-types`, `crates/fn8-capture/src/region.rs`, `design/**`, `ui/src` other than the 2 places above, `CHANGELOG.md`, and the private data folders of the measurement.

## Rules

1. COMMON.md applies. `fn8-highlights` keeps `#![forbid(unsafe_code)]`, no GPU code, no Windows call, no file access outside tests, no thread, and it gets no new dependency.
2. The test pictures are private. No frame, no sound and no player name goes into a file that git tracks, into a test name or into your report. Synthetic pictures in tests are drawn by code. Public files say "private test clips" and "public videos": no address, no video id, no name of a site and no name of an uploader.
3. The private data folders are read-only. Never write into them and never delete them. Run a Python tool with `python -B`, and write only into `scratch/ac19`.
4. Run each build, each test and each long script through `scripts/low.cmd`: the owner may play.
5. The disk has little room. Before each release build, read the free space of the drive. Under 8 GB: stop and report. Build with `-p <crate>`, not the whole workspace.
6. Never start, stop or change the installed `fn8.exe` and `fn8-ui.exe`.
7. Give counts in your report, not time estimates. Mark a number from public videos as proxy, and a limit that you did not measure as not measured.

## Not in this package

The single `Kill` of this game (the kill feed and the name test), eliminations, a game language other than English, a new test of `No detection`, a text or a design change of the app, `fn8-types`, a new number of the rule, `Ace` and `Clutch`, a new kind of GPU call, the FPS test with a real window, the test package, and `CHANGELOG.md`.
