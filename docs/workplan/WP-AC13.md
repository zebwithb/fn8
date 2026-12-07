# WP-AC13: port the rule of round 3 to `fn8-highlights` (the arrow, the order of the plates, the plate boundary, the layout test)

Lane: Opus 5.5, thinking high (omp). Depends on: WP-AC11 (`fn8-highlights` with the rule of round 2, merge `278c887`) and `docs/research/auto-clip-detector.md` sections 27 to 38 (commit `988fa65`). Runs at the same time as WP-AC7 (the recorder: `crates/fn8/**`, the tray, the synthetic video of `fn8-capture`) and WP-AC14 (measurement, no product code). They do not touch your files. WP-AC8 (the screens) waits on its branch.

## Goal

The owner asked (2026-12-07): "new feature: auto-clipping, how do existing  software implement it and how can we make it better?" The feature is `Highlights`: fn8 finds the kills and the deaths of the player in the kill feed of its own recording, and saves a clip by itself. The owner chose: "Step 1 now: Kill, Multi-kill and Death." For 2 kills with 9 s between them the owner chose: "1 clip, label 2 KILLS. The second clip shows both kills, so it replaces the first clip." So the label of a clip is a promise: it counts the kills that the clip shows.

The crate has the rule of round 2. In a full match it gives false events and second events (section 26). Round 3 measured a new rule on 4 full matches that the rule did not see (1.03 hours, proxy): 59 of 60 kills, 2 false kills, 31 of 36 deaths, 0 false deaths, 0 second events. The rule of the crate on the same matches: 56 of 60 kills, 5 false kills, 27 of 36 deaths, 7 false deaths, 2 second events. You port the rule of round 3, with 3 additions that the review decided (section 38, points 5, 6 and 8).

Read first: the document sections 26 to 38 (section 30 is the rule, section 38 has the decisions), the crate (the doc comment of `lib.rs` first), and `docs/workplan/WP-AC11.md` (how the last port proved that it is equal to the Python rule).

## The reference

The Python rule of round 3 is private: the task text gives its folder. The file `rules3.frozen.py` is the whole rule (`yellow_maps`, `box_features`, `row_features`, `classify`, `own_rows`, `Tracker`, `Layout`, `Detector`). Its numbers are the dictionary `P`. The Rust rule gives the same rows and the same events as this code, sample for sample, with the additions below.

## What to build

1. **The picture features** (section 30, steps 1 to 4: `yellow_maps` and `box_features`).
   1. The box search: the top of the box is 1 px above to 3 px below the row top (it was 5 px each way).
   2. The strict yellow map (b* from 20), beside the map of round 1.
   3. Green minus red and its integral image. The ally window and the enemy window on each side of a box (windows of 24 px, every 4 px, up to 300 px from the box).
   4. The plate boundary.
   5. The arrow value at each end.
2. **The rows of one sample** (`classify`, `own_rows`): the side from the order of the plates, strong samples and weak samples, a row with the own mark at both ends, 1 box for each row.
3. **The tracker** (`Tracker`): the 4 passes, the plate boundary, a new row only below the rows that show, 4 samples of which 2 are strong, the end of a track.
4. **Addition 1, the confirm limit** (section 38, point 5). A row gives a highlight only if it is confirmed 3.0 s or less after its first sample (`KillFeedRule::confirm_within`). A row past the limit stays in the tracker and holds its place, but it gives no highlight. `KillFeedDetector::complete_before` then is never more than 3.0 s before the last sample: the recorder closes a clip with this value, and its buffer keeps only 5 s more than the clip length. The task text gives the Python reference of the limit.
5. **Addition 2, the second set of numbers** (section 38, points 4 and 8). The lower box limit of section 36 (box 0.20, and 3 of the 4 samples with the arrow) is not confirmed, so it never makes a clip. The detector runs it beside the rule: it computes the picture features 1 time for each box with a score of 0.20 or more, and a second tracker with the second set gives its own highlights. The review checked in Python that the features with the lower limit give the same events of the rule on each labelled clip. `KillFeedDetector::sample` and `complete_before` do not change with the second set. A new method gives the highlights of the second set for the last sample. Write in its doc comment that it is for the log of the first matches, and that it goes away when the box limit is decided.
6. **Addition 3, the numbers of each highlight** (section 38, point 8). For each highlight of the rule and of the second set: the count of its samples, the count with the arrow, the smallest and the largest box score, arrow value, ally window value and enemy window value of its row, and the spread of its plate boundary in px. A type with numbers only, `Copy`, with `Display` for 1 log line. And the totals since the last `reset`: the samples, the highlights of the rule, the highlights of the second set, the rows that ended with no highlight, and the counts of the layout test (the samples with a row, the good ones, how many times the test started to fire).
7. **The layout test** (section 32: `row_features` and `Layout`), with its numbers in the rule. A new method says if it fires. `KillFeedDetector::no_detection` stays the black bar test alone: the recorder writes the layout test to the log and does not show `No detection` for it yet (section 38, point 6). The test needs the white text measure. Port the S and V values of OpenCV for 8 bits (`COLOR_BGR2HSV`) so that "V 200 or more and S 60 or less" is equal for each of the 16,777,216 colours, as the Lab test of the crate does.
8. **`KillFeedRule`**: remove the numbers that the rule does not use any more (the strong box, the side test, the ally fraction, the second kill test, the fixed x of a death box). Add each number of `P` with a doc comment as the others have (`Measured: ...`). The defaults are the values of `P`, the confirm limit of 3.0 s, and the second set (0.20 and 3).
9. **The synthetic pictures** (`synthetic::Canvas`, feature `synthetic`). `kill_row` and `death_row` draw an own row that the new rule finds in each sample: the arrow at the own end, and the 2 plates in the right order. `other_row` gives no highlight. Add what your tests need (for example an own row with no arrow, an own row with a weak box, a row with another plate boundary). Draw each row with filled rectangles only: the recorder package draws the same rows into a test video with rectangles of the GPU, and it copied the rectangles of today by hand. Put a table of the rectangles of each row (grid px, colour) into the doc comment of `synthetic.rs` and into your final message.
10. The doc comment of `lib.rs`: the rule of round 3 in short, the 3 additions, and each new public item.

## The public API stays

WP-AC7 builds the recorder on the API of today while you work. Keep each public item with its name, its signature and its meaning: `KillFeedDetector::{new, default, rule, sample, complete_before, no_detection, reset}`, `Highlight`, `FeedPicture`, `PictureError`, `BlackBarRule`, `FEED_REGION`, `SAMPLE_INTERVAL`, `is_16_by_9`, the clip rule, `detector_for`, `games`, `watch_state`, `GameDetector`, and `synthetic::{Canvas, GRID_WIDTH, GRID_HEIGHT}` with `new`, `fill`, `kill_row`, `death_row`, `other_row`, `bgra`, `width`, `height`, `stride` and `picture`. `KillFeedRule` keeps the fields `width`, `height`, `hold`, `life` and `grace`. Each new item is an addition. The clip rule (`ClipPlanner`, `replaced`) does not change, and its tests stay green.

## Tests (each test fails without its change)

Synthetic pictures:

1. An own kill row with the arrow in 4 samples: 1 `Kill` at the time of the first sample. With the arrow in 2 of the 4 samples: 1 `Kill`. With the arrow in 1 of the 4 samples: no highlight. The same 3 cases for an own death row.
2. A row with a box and the 2 plates and no arrow, for 10 samples: no highlight, and `complete_before` is never more than 3.0 s before the last sample.
3. The confirm limit: a row that gets its second sample with the arrow 3.0 s after its first sample gives 1 highlight. At 3.5 s it gives none.
4. A property test: each highlight of `sample` has a time that is not before the value of `complete_before` after the call before it.
5. The side comes from the order of the plates: an own kill row and an own death row that are 38 px to the left (3% of the frame) give the same highlights as at their usual place. An own death row that is 128 px to the left never gives a `Kill`.
6. The tracker: a row that moves up by 2 row places in one sample is the same row (1 highlight). An own kill row moves up by 1 place, and in the same sample a new own kill row with another plate boundary (2 px or more) shows at its old place: 2 highlights. A box that comes above a row that shows gives no highlight. A row with the own mark at both ends gives no highlight.
7. The second set: an own row with a box score from 0.20 to 0.30 and the arrow in each sample gives no highlight of the rule and 1 highlight of the second set. An own row with a strong box gives 1 of each.
8. The numbers of a highlight: the counts and the ranges of a drawn row are right. The totals count a row that ended with no highlight.
9. The layout test: rows of any player that end at the usual x for 60 s: it does not fire. The same rows 38 px to the right for 20 samples or more: it fires, and it stops when the rows are at the usual x again. Fewer than 20 samples with a row: it does not fire.
10. The tests that exist stay, changed to the new rule where they must. A rule with other numbers never panics.

Private parity (`#[ignore]`, the names start with `private_`):

11. Export with the Python rule (the task text has the folders): the kill feed pictures at 2 samples each second of each labelled clip of round 3 (the sets of rounds 1 and 2, f01, f02 and f03). For each sample: the box features, the own rows, the row features and the state of the layout test. For each clip: the events of the rule and of the second set, both with the confirm limit. The rule of round 3 reads 1 line more than the rule of round 2 (the gap line under row place 6), so the pictures of the last export are 1 line short.
12. The own rows of each sample, the events of both sets and the state of the layout test are equal to the Python values: 0 differences is the target. A plate boundary can differ by 1 px where the Python value sits at an exact tie of its float rounding. Count these samples, show 1 of them with its numbers, and the events must still be equal.
13. The rows of the document from the Rust events. The rule: report part, full matches, 59 of 60 kills with 2 false and 31 of 36 deaths with 0 false. All labelled data: 228 of 237 kills with 3 false and 52 of 58 deaths with 1 false (229 kills with no confirm limit: section 38, point 5). The second set: report part, full matches, 60 of 60 kills with 1 false and 34 of 36 deaths with 1 false. All labelled data: 229 of 237 kills with 1 false and 56 of 58 deaths with 1 false. If a number differs, find the cause before you report.
14. The exported data stays under 4 GB (C: has about 40 GB free). Delete the export of a step that you do not need any more.

Cost and checks:

15. One sample of 819x504 with a row at each of the 6 row places, 2 of them own rows, takes 2 ms or less (the lower quartile of 200 samples, release build: the test that exists, with this picture). Print the median, and the time of the same picture with the rule of today, measured before your change. If the limit does not hold, say which part costs what. Do not raise the limit.
16. `cargo fmt -p fn8-highlights`, `cargo clippy -p fn8-highlights --all-targets --all-features -- -D warnings`, `cargo test -p fn8-highlights`, `cargo test -p fn8-highlights --features synthetic`, the private tests and the cost test in a release build.

## Deliver

1. The code, the tests, and the doc comments.
2. Your final message: the new public items with their signatures, the numbers of `KillFeedRule` that you added and removed, each test count, the numbers of the private parity tests (clips, samples, differences, the rows of test 13), the numbers of the cost test, the table of the rectangles of each synthetic row, the rectangles that a row of the old drawing needs so that the new rule finds it, and each place where the Rust rule differs from the Python rule or from the document (with the reason).

## Your files

- `crates/fn8-highlights/**`, `Cargo.lock`.
- `scratch/ac13/**` (gitignored, private): the exported pictures and values, tools.

Read-only: everything else. This includes `crates/fn8-types`, `crates/fn8` and `crates/fn8-capture`.

## Addition of 2026-12-07 (WP-AC7 is on master, merge `b2a1fe6`): the recorder follows your rule

The recorder package is merged. 2 tests of `crates/fn8/src/highlights.rs` tie its synthetic test video to your `Canvas`: `the_kill_feed_of_the_synthetic_video_is_the_canvas_of_the_detector` (the rectangles of `fn8_capture::SyntheticSource::kill_feed_fills` are equal to `kill_row`, `death_row` and `other_row`, pixel for pixel, at 1080p and 1440p) and `the_detector_finds_the_rows_of_the_script_at_their_times`. They fail when your `Canvas` changes. So this package now also brings the recorder to the new rule. Merge `master` into your branch 1 time, when it suits your work.

More files of yours after that merge:

- `crates/fn8-capture/src/synthetic.rs`: only `kill_feed_fills`, its helpers and its colours.
- `crates/fn8/src/highlights.rs`, `crates/fn8/src/highlights/worker.rs` and `crates/fn8/src/app.rs`: only what the 4 points below need.

What to build:

1. `kill_feed_fills` draws the rows of your `Canvas` (rectangles only: the GPU side draws them with `ClearView`). The 2 tests pass again.
2. The log of the recorder (section 38, point 8). Today a highlight gives the line `Highlight: Kill 1.6 s ago.` Each highlight line gets the numbers of its row at its end (the `Display` of addition 3 of this brief).
3. Each highlight of the second set gives 1 log line that says that it is of the second set and makes no clip. It gives no plan, no clip, no event for the app, and it does not change `complete_before`.
4. The layout test: 1 log line when it starts to fire and 1 when it stops, each with the words "log only". It does not change `Status.highlights`. And 1 line with the totals of the detector when the watch of a game ends (a flush) and when fn8 stops.

Tests and checks for the addition:

1. Unit tests in `worker.rs`, as the tests there: a highlight of the second set gives its note and no plan. A change of the layout test gives its note and no change of the work. The totals come at a flush.
2. `cargo fmt`, `cargo clippy --all-targets -- -D warnings` and `cargo test` for `fn8`, `fn8-capture` and `fn8-shell`.
3. The GPU test of the recorder 1 time: `cargo test -p fn8 --test highlights -- --ignored gpu_two_kills gpu_a_picture --test-threads=1 --nocapture`. It uses the GPU calls that run today (`ClearView` rectangles and the region tap), with no window. Before it, the log of the installed fn8 must say that fn8 waits for a game. After it, the System log must have no `nvlddmkm` event. If a buffer of the owner runs, do not start the test: say so in your report.

Nothing else changes: the port, the public API, the private parity, the cost limit, and the clip rule stay as this brief says. Name this addition in your final message.

## Rules

1. COMMON.md applies. The crate keeps `#![forbid(unsafe_code)]`, no GPU code, no Windows call, no file access outside tests, no thread, and it gets no new dependency.
2. The test pictures are private. No frame, no sound and no player name goes into a file that git tracks, into a test name or into your report. Synthetic pictures in tests are drawn by code.
3. Run each build and each test through `scripts/low.cmd`: the owner may play.
4. Give counts in your report, not time estimates. Mark a number that comes from public videos as proxy.

## Not in this package

A new rule or a new number that round 3 did not measure, other than the 3 additions. The second set as the rule of the clips. A third reason of `No detection` in the contract. `Ace`, `Clutch` and round boundaries. The recorder, other than the addition of 2026-12-07. The screens.
