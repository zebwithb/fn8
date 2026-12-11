# WP-AC21: Highlights on 4:3 and 16:10 pictures (the port of the places of WP-AC20)

Lane: Opus 5.5, thinking high (omp). Depends on: `docs/research/auto-clip-shapes.md` (sections 1, 4, 9 and the review, section 13), `crates/fn8-highlights/src/region.rs`, `bars.rs`, `games.rs`, the `overwatch` folder, `crates/fn8/src/highlights.rs` and `crates/fn8/src/highlights/`. The rules of both games do not change.

## Goal

A tester played Overwatch 2 on a laptop with a 1920x1200 screen (16:10). Highlights showed `No detection` with the reason `picture_shape`: fn8 reads only 16:9 frames. The owner decided (2026-12-11): "keep it to the most common matches, 4:3 and 16:10 should be added". WP-AC20 measured the places of the parts of the picture. Valorant at a stretched 4:3 picture passed on 3 public matches (proxy, at parity with 16:9, review section 13). No public 16:10 match exists, so 16:10 has no proof. The owner then asked: "can't we just guess where the ui is going to be?" So 16:10 comes in as a guess from screenshots and 1 short clip, and the first live match checks it by the log.

Each 16:9 size keeps its current place, pixel for pixel. A shape that is not in the list below keeps `picture_shape`.

## The shapes (binding)

| Frame | Game | Place | Status in the log |
|---|---|---|---|
| 16:9 (as now, 1%) | both | as now | `measured` |
| 4:3 (within 1%), no bars | Valorant | `fill` (section 4: width 0.5689 H, height 0.35 H, top 0.07 H, left W - width, each rounded down as `Cut::Down`) | `measured, proxy` |
| 16:10 (within 1%), no bars | Valorant | `fill`, the same formula | `guess` |
| 16:10 (within 1%), no bars | Overwatch | `16:10` (section 4: the notice of a 16:9 frame of the same width, moved down by H - W x 9/16; the band of a 16:9 frame of the same width, at the same top) | `guess` |
| 4:3 | Overwatch | none: `picture_shape` (rare, the game draws bars) | |
| 4:3 or 16:10 with black bars above and below the picture | both | none: the state `Lost` with `black_bars` | |
| each other shape (21:9, 32:9, 5:4, ...) | both | none: `picture_shape` | |

1. The pixel numbers of each place must equal the tables of section 4 at each size listed there. Put them into unit tests.
2. The bars above and below: a new test, as section 9 point 2 says (the rows above y = (H - W x 9/16) / 2 and the same rows at the bottom are black and flat, with motion in the picture). Reuse the shape of test B (`bars.rs`: a window of samples, a share, a minimum span). Use the existing reason `black_bars`. No change of `fn8-types` unless you cannot avoid it: if you must, stop and say why in your report.
3. Test B (black bars at the sides) computes its columns from the 16:9 region now. It must compute them from the place in use (section 9 point 2).
4. The log line when a place is chosen, once for each capture size (section 9 point 6, numbers only), with the status of the table: `Highlights: picture 1440x1080 (1.333), place fill (measured, proxy): fn8 reads 1 part, 2 times each second: 614x378 at (825, 75).` A `guess` must be visible in the log, so that the first live match can check it.
5. A monitor capture: the window of the game must still fill the monitor (`check_window`, `window_fills_monitor` in `crates/fn8/src/app.rs`). Do not change that.
6. The parts stay the parts that the owner approved (Valorant: the kill feed. Overwatch 2: the notice and the band), and their rates stay.

## Tests and checks

1. Unit tests: the place of each size of the tables, the gate for each row of the table above (a 2560x1080 frame and a 1280x1024 frame give `picture_shape`), test B with the place `fill`, the new bar test (fires on a 4:3 frame with a 16:9 picture inside bars, does not fire on a full 4:3 frame).
2. The GPU test `gpu_a_picture_that_is_not_16_by_9_gives_lost_picture_shape_and_no_clip` in `crates/fn8/tests/highlights.rs` uses 1440x1080, which now passes for Valorant. Change it to a shape that stays unsupported, and add a GPU test of a synthetic Valorant kill feed at 1440x1080 at the place `fill` that gives the same highlights as at 1920x1080. **Write the GPU tests, but do not run them**: the integrator runs each GPU test (a driver reset risk on this PC).
3. Run: `bash scratch/ac7-check.sh .` (fmt, clippy, the tests of fn8, fn8-shell, fn8-capture) and `cargo test -p fn8-highlights --features synthetic`, each through `scripts/low.cmd`. The private parity tests (`--ignored private_`) need data that you do not have: the rules do not change, so do not change a file that they test.
4. The cost tests of the crate (`--ignored cost_`) through `scripts/low.cmd`, with the numbers in your report.

## Your files

- `crates/fn8-highlights/**`
- `crates/fn8/src/highlights.rs`, `crates/fn8/src/highlights/**`, `crates/fn8/tests/highlights.rs`
- `crates/fn8/src/app.rs` only if a place needs it, and only in the Highlights code.

Read-only: everything else. No UI text change: if a text of the app says "16:9", name it in your report (the integrator plans a design package). No CHANGELOG entry: the integrator writes it.

## Deliver

1. Commits on your branch.
2. Your final message: the table above with each row as built, the log line of each case, the test names, the check results with the counts, the cost numbers, and each point in which you did not follow this brief.

## Rules

1. COMMON.md applies. Note section 3.7. Never open a microphone. Play no sound. Do not capture the real screen. Start nothing that the owner can see or hear. Start no game.
2. Run each build and each test through `scripts/low.cmd`: the owner may play.
3. Run no GPU test.
4. Give counts in your report, not time estimates.
