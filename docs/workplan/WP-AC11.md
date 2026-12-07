# WP-AC11: port the rule changes of round 2 to `fn8-highlights` (row life, second kill test, hold, self-revive rows)

Lane: Opus 5.5, thinking high (omp). Depends on: WP-AC3 (`fn8-highlights`, merge `b1a082f`) and `docs/research/auto-clip-detector.md` sections 14 and 26 (commit `55b0c52`). Runs at the same time as WP-AC12 (measurement, no product code) and WP-AC8 (the screens). They do not touch your files. WP-AC7 (the recorder) starts after your merge.

## Goal

The owner asked (2026-12-07): "new feature: auto-clipping, how do existing  software implement it and how can we make it better?" The feature is `Highlights`: fn8 finds the kills and the deaths of the player in the kill feed of its own recording, and saves a clip by itself. The owner chose: "Step 1 now: Kill, Multi-kill and Death."

The crate `fn8-highlights` has the rule of the first measurement. Round 2 measured 4 changes of the rule on a larger set. On all labelled data, the rule of the crate finds 151 of 201 kills (75.1%) with 6 false. The changed rule finds 184 (91.5%) with 5 false (section 26, point 2). You port the 4 changes, and nothing else of the rule.

Read first: the document sections 4, 11, 14, 15 and 26, the crate (the doc comment of `lib.rs` first), and `docs/workplan/WP-AC3.md` (how the first port proved that it is equal to the Python rule).

## The 4 changes (section 14 has the old value, the new value and the reason of each)

1. **Row life.** A row shows for 5.0 s. A track whose first sample is more than 5.0 s old and that was not seen in the last sample (a gap of more than 0.6 s) takes no new row. A lost row is the same row only until its first sample + 5.0 s.
2. **A second kill test.** A box with a score of 0.42 or more and an ally colour of 0.80 or more is a kill row, with no side test.
3. **Hold.** 4 samples (1.5 s), not 3.
4. **A row with the own mark on both sides** is not a kill and not a death (a self-revive row): a kill box and a death box whose tops are less than 10 px apart both go away, before the boxes of one row merge.

The reference is the Python rule of round 2. It is private: the task text gives its folder. `rules2.py` has `rows4` (with `outline` = `None`), `track_events` with `life` and `gap`, and `p4_events(slots, None, rate=2.0, hold=4, life=5.0)`. The Rust rule gives the same rows and the same events as this code, sample for sample. The numbers of one picture (`feed_slots`) did not change in round 2.

Not ported: the outline test (section 14, row 5: tested, not added), and each cause of section 26, point 4 (round 3 measures them first).

## What to build

1. `KillFeedRule`: the new numbers, each with a doc comment as the others have (`Measured: ...`), and 4 as the default hold.
2. The tracker and the row step: the 4 changes, with the meaning of the Python code. Keep the names and the structure of the crate where you can.
3. `KillFeedDetector::complete_before` and the doc comments that name the hold: a highlight has the time of the first of the 4 samples that confirm its row.
4. The doc comment of `lib.rs`: the 4 changes in 1 line each (old value, new value), with the section of the document.
5. **Synthetic pictures for other crates.** The tests of the crate draw kill feed pictures with a helper (`Canvas` in `synthetic.rs`). Make that helper a public module behind the Cargo feature `synthetic` (off by default): a type that draws a picture of the kill feed region in any size, with own kill rows, own death rows and rows of other players at row places, and gives its BGRA bytes, its size and its stride. Document it in `lib.rs`. The tests of the crate use the same type. The recorder package uses it in its tests, so that no second drawing code exists. The feature adds no dependency.

The clip rule (`ClipPlanner`, `replaced`) does not change. Its tests stay green.

## Tests (each change is a test that fails without the change)

Synthetic pictures:

1. Row life: a kill row leaves, and 5.5 s after its first sample a new kill row shows at the same place: 2 kills. A row that the detector lost for 1 sample comes back before its first sample + 5.0 s: 1 kill.
2. The second kill test: an own row whose mark has a weak right side, with ally colour right of it: 1 kill. The same row with ally colour under 0.80: no kill.
3. Hold: a row in 3 samples gives no highlight. A row in 4 samples gives 1 highlight with the time of its first sample. Each test that used the hold of 3 follows the rule (`rule().hold`), not a fixed number.
4. A row with the own mark on both sides gives no highlight. A kill row and a death row in 2 rows of one sample still give 1 kill and 1 death.
5. The tests that exist stay, with the new hold.

Private parity (`#[ignore]`, the names start with `private_`):

6. Export again with the Python rule of round 2: the pictures of the WP-AC1 set (as the first port did), and the 32 labelled clips of round 2 with f01 (their kill feed pictures are in the round 2 folder as region videos of 410x252). The rows of each sample and the events of the Rust rule are equal to the Python values: 0 differences. Print the counts.
7. The rows of section 14 from the Rust events: report part 98 of 107 kills with 3 false and 15 of 17 deaths with 1 false, all data 184 of 201 kills with 5 false and 25 of 29 deaths with 1 false. If a number differs, find the cause before you report.
8. The exported pictures stay under 3 GB (C: has about 50 GB free). Sample at 2 each second.

Cost and checks:

9. One sample of 819x504 takes 2 ms or less as the median of 200 samples (release build, the test that exists).
10. `cargo fmt -p fn8-highlights`, `cargo clippy -p fn8-highlights --all-targets --all-features -- -D warnings`, `cargo test -p fn8-highlights`, `cargo test -p fn8-highlights --features synthetic`, the private tests and the cost test in a release build.

## Deliver

1. The code, the tests, and the doc comments.
2. Your final message: the new numbers of `KillFeedRule`, each test count, the numbers of the private parity tests (samples, differences, the 4 rows of test 7), the number of the cost test, the public API of the feature `synthetic` in 8 lines or fewer, and each place where the Rust rule differs from the Python rule or from the document (with the reason).

## Your files

- `crates/fn8-highlights/**`, `Cargo.lock`.
- `scratch/ac11/**` (gitignored, private): the exported pictures and values, tools.

Read-only: everything else. This includes `crates/fn8-types`.

## Rules

1. COMMON.md applies. The crate keeps `#![forbid(unsafe_code)]`, no GPU code, no Windows call, no file access outside tests, no thread.
2. The test pictures are private. No frame, no sound and no player name goes into a file that git tracks, into a test name or into your report. Synthetic pictures in tests are drawn by code.
3. Run each build and each test through `scripts/low.cmd`: the owner may play.
4. Give counts in your report, not time estimates. Mark a number that comes from public videos as proxy.

## Not in this package

A new rule or a new number that round 2 did not measure. The causes of section 26, point 4. Ace, Clutch and round boundaries. The recorder. The screens.
