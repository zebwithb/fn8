# WP-AC3: the detector and the clip rule of Highlights (crate `fn8-highlights`)

Lane: Opus 5.5, thinking high (omp). Depends on: the contract commit with `fn8_types::highlight`, the measurement `docs/research/auto-clip-detector.md` (WP-AC1) and the design `design/v2/spec.md` section 20.

## Goal

The owner asked (2026-12-07): "new feature: auto-clipping, how do existing  software implement it and how can we make it better?" The feature is `Highlights`: fn8 saves a clip by itself when the player gets a kill, a multi-kill or dies. fn8 finds these moments in its own recording. The design is approved (spec section 20). The measurement found one strong signal for Valorant: the row of the kill feed with the player's own mark.

The owner chose (form, 2026-12-07):

1. "Yes. fn8 may read this part of the picture." (the kill feed region, 2 times each second)
2. "Step 1 now: Kill, Multi-kill and Death. Ace and Clutch come in step 2, after one more measurement."

You build the part with no GPU and no Windows call: a new crate that turns pictures of the kill feed into highlights, and highlights into clips. A later package (the recorder) reads the picture from the GPU and calls your crate. WP-AC4 measures Ace, Clutch and the open points at the same time, in Python. It does not touch your files.

## The crate

`crates/fn8-highlights`: a library with no `unsafe`, no `windows` dependency, no file access and no thread of its own. It depends on `fn8-types` (the types `HighlightKind`, `HighlightMark`, `HighlightLabel` and `Ticks`). The root `Cargo.toml` has `members = ["crates/*"]`, so the new folder is a member. Do not edit the root `Cargo.toml`: the integrator adds the line of the internal crates table at the merge.

The doc comment of `lib.rs` is the contract for the recorder package. Write it first. The names below are a proposal: keep the meaning, and choose better names if you find them.

### Part 1: the kill feed detector for Valorant

Port section 4 of `docs/research/auto-clip-detector.md` (steps 1 to 7) to Rust. The prototype is our own code: `det.py` (the boxes of one picture) and `rules.py` (the rows and the tracker). The task text gives its folder.

1. Input: one picture of the kill feed region in BGRA (8 bits for each channel), with its width, its height, the row stride and its capture time in `Ticks`. The region is x 0.68 to 1.00 and y 0.07 to 0.42 of a 16:9 frame. The recorder gives it in the size of the capture (614x378 at 1080p, 819x504 at 1440p). Your code scales it to the size of the rule (410x252) or works in fractions. Export the region as constants, so that the recorder reads the same part.
2. Output of each sample: zero or more highlights with a kind (`Kill` or `Death`) and a time. The time is the time of the first of the 3 samples that confirm the row (step 7 of the document).
3. The numbers of the rule (colours, sizes, scores, the hold, the grace time, the memory) are fields of one struct with a doc comment for each field. WP-AC4 can change these numbers later.
4. The detector expects 2 samples each second. It must work with a sample that is late or missing (the recorder can drop one under load): use the capture times, not a count of samples.
5. `reset()` forgets the rows: the recorder calls it when the game or the capture changes.

### Part 2: the clip rule

Port the rule of `design/v2/spec.md` section 20.3 (rules 1 to 9, and "F8 and a highlight"). The same rule is in Python in `design/v2/build.py`: the function `highlight_clips()` and the cases `RULE_CASES` and `EDGE_CASES`.

1. The switches `Kill`, `Multi-kill`, `Ace`, `Clutch`, `Death` are an input (a struct with the design defaults: `Multi-kill`, `Ace` and `Clutch` on).
2. A planner with state: it takes each highlight, and it says when to save a clip (the wait of 4 s) and with which label and marks. The clip is the last `clip.seconds` seconds (30 by default: a parameter).
3. Replace: a pure function. Input: the new clip and the older clips of the list, each with its highlights, its label and a flag "the user touched it". Output: the older clips that the new clip replaces. The lead is 5 s. With `Multi-kill` off, no clip replaces a clip. No clip replaces a clip with the label `Death`. No clip replaces a touched clip.
4. F8: the planner takes the time of a manual save. An F8 clip that holds each highlight of the group that waits stops the automatic clip of that group.
5. `Ace` and `Clutch` are in the types and in the rule (the label order is `Ace`, `Clutch`, `<N> kills`, `Kill`, `Death`), also while no detector gives them.
6. The wait (4 s) and the lead (5 s) are constants with a doc comment. They are not settings.

### Part 3: what fn8 supports, and the detection state

1. A function that says if a game has a detector, by the name of the game that the recorder knows (`Status.game`, for example `VALORANT`: see `docs/games.md`, section "Names"), and which kinds the detector gives now (`Kill`, `Death`).
2. `No detection`, part A of section 5 of the document: a function that says if a capture size is 16:9 (give the tolerance).
3. `No detection`, part B (black bars): the region picture holds the right edge of the frame. A test on its right 5% that fires after 10 s of black with a moving picture at its left. Say in your report what this test cannot see.

## Tests (each limit is a test that fails over the limit)

1. Clip rule: each of the 9 cases A to I of the sheet, with the clips and labels that `design/v2/build.py` asserts. More cases: a clip length of 15 s and of 120 s, a touched clip, an F8 press inside a wait, 2 highlights with the same time.
2. Detector, synthetic pictures: an own kill row, an own death row, a row of other players (no event), 2 new rows in one sample (2 kills, and a kill with a death), a row that moves up, a row that a flash hides for 1 s, a yellow background, a late sample.
3. Detector, private parity (`#[ignore]`, name starts with `private_`): the test reads region pictures and the events of the Python rule from the folder in the environment variable `FN8_HIGHLIGHTS_PRIVATE`. You export both from the data of WP-AC1 (raw BGRA frames with the FFmpeg of `.dev`, no picture decoder crate). Limits: on the report part, kills found 36 of 38 or more and false kills 1 or fewer, deaths found 13 of 15 or more and false deaths 2 or fewer, and 0 kills counted while the player is dead. These are the rows of the document. The test prints counts only.
4. Cost (`#[ignore]`, a release build): the time for one sample of 819x504. Limit: 2 ms as the median of 200 samples on this PC. The test fails over the limit. Give the number in your report.
5. `cargo fmt`, `cargo clippy --all-targets -- -D warnings` and `cargo test` for the crate, as COMMON.md 4.2 says.

## Deliver

1. The crate with a doc comment on each public item.
2. Your final message: the API in 10 lines or fewer, each test count, the numbers of the private parity test and of the cost test, each place where the Rust rule differs from the document or from `build.py` (with the reason), and the open points for the recorder package.

## Your files

- `crates/fn8-highlights/**` (new), `Cargo.lock`.
- `scratch/ac3/**` (gitignored, private): the exported pictures and events, tools.

Read-only: everything else. This includes `crates/fn8-types` (the contract commit has the types), the root `Cargo.toml`, `design/` and `docs/`.

## Rules

1. COMMON.md applies. No GPU code, no capture, no sound, no window.
2. The test pictures are private. No frame, no sound and no player name goes into a file that git tracks, into a test name or into your report. Synthetic pictures in tests are drawn by code.
3. Do not open the source code of other recorders or kill detectors (for example Segra and RePlays, both GPL).
4. Run each build and each test through `scripts/low.cmd`: the owner may play.
5. Give counts in your report, not time estimates.

## Not in this package

The GPU read of the region, the recorder thread, the save, the settings, the library list, the screens. `Ace` and `Clutch` detectors (WP-AC4 measures them first). Overwatch 2.
