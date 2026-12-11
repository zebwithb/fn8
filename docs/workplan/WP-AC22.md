# WP-AC22: Highlights on 4:3 and 16:10 with no strips above and below (remove the bar test above and below of WP-AC21)

Lane: Opus 5.5, thinking medium (omp). Depends on: WP-AC21 on master (merge `aca5b51`), `docs/research/auto-clip-shapes.md` sections 4, 9 and 13.

## Goal

WP-AC21 added a bar test above and below the picture: in each frame that is not 16:9, the tap also reads 2 strips of 8 rows across the whole width (top and bottom). These are pixels that the owner did not approve: the lane rule is that fn8 reads only the parts that the owner said yes to. The owner was asked (2026-12-11): "on a 4:3 or 16:10 screen, fn8 also reads 2 thin strips (8 rows) at the top and the bottom, to find black bars. OK?" and answered: "No: remove them (a letterbox picture then gives missed kills, not a warning)".

So fn8 reads only the approved parts again, at each shape. A letterbox picture then gives the place of a full picture and misses events (WP-AC20 section 4: 7 of 93 at 1440x1080), with no `black_bars` warning. That is the owner's choice.

## Change

1. Remove the strips from the place (`crates/fn8-highlights/src/place.rs`: `BAR_STRIP_ROWS`, the strip rectangles), the bar test above and below (`bars.rs`), and its use in `crates/fn8/src/highlights.rs` and `crates/fn8/src/highlights/**`. Keep each other part of WP-AC21: the places of each shape, the gate, the log line with the status (`measured`, `measured, proxy`, `guess`), test B with its columns from the place in use (`set_span`), and the frame size for the detection thread.
2. Keep the code of test B (bars at the sides) as it was after WP-AC21, with its tests. If the shared window code of `bars.rs` now has 1 user, make it plain again only when that is a small change, with the same numbers.
3. The log line loses its strip sentence: `Highlights: picture 1440x1080 (1.333), place fill (measured, proxy): fn8 reads 1 part, 2 times each second: 614x378 at (825, 75).` A guess keeps its last sentence.
4. Remove each test of the bar test above and below and its cost test. Update the tests that assert the log lines. The `black_bars` text of the state goes back to the text for bars at the sides only, if WP-AC21 changed it.
5. Update `docs/research/auto-clip-shapes.md`: add 1 line at the end of section 13: the owner said no to the strips, with the owner's words, and that a letterbox picture now gives misses with no warning.

## Your files

- `crates/fn8-highlights/**`
- `crates/fn8/src/highlights.rs`, `crates/fn8/src/highlights/**`, `crates/fn8/tests/highlights.rs`
- `docs/research/auto-clip-shapes.md` (the 1 line)

Read-only: everything else, `crates/fn8/src/app.rs` too (another delegate changes it). No CHANGELOG entry.

## Checks

Through `scripts/low.cmd`: `cargo fmt --all --check`, `cargo clippy -p fn8-highlights -p fn8 --all-targets --all-features -- -D warnings`, `cargo test -p fn8-highlights --features synthetic`, `cargo test -p fn8 --lib highlights`. Run no GPU test and no test marked `ignored`: the integrator runs the GPU tests.

## Deliver

Commits on your branch, and a final message with what you removed, the new log lines, the test names that changed, the check results with counts, and each point in which you did not follow this brief.

## Rules

1. COMMON.md applies. Note section 3.7. Never open a microphone. Play no sound. Do not capture the real screen. Start nothing that the owner can see or hear. Start no game.
2. Give counts in your report, not time estimates.
