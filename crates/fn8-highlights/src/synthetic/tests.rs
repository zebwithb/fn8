//! Tests of the detector on pictures that the code draws: the rows of the kill feed, the 4 changes
//! of round 2 (row life, second kill test, hold, self-revive rows), a flash, a yellow background,
//! black bars, late and missing samples, other sizes, and the cost.

use std::time::Instant;

use fn8_types::Ticks;
use fn8_types::highlight::HighlightKind::{self, Death, Kill};

use super::{ALLY, Canvas, GRID_HEIGHT, GRID_WIDTH, PALE_YELLOW, PORTRAIT, WHITE, top};
use crate::{
    FEED_REGION, FeedPicture, Highlight, KillFeedDetector, KillFeedRule, PictureError,
    SAMPLE_INTERVAL,
};

/// A bright sand colour: yellow in Lab, but a flat area with no box.
const SAND: [u8; 3] = [120, 200, 225];
/// A pale yellow with a yellow level of 0.61 (b* = 17): a weaker own mark.
const DIM_YELLOW: [u8; 3] = [197, 230, 235];

/// A canvas in the size of the rule, filled with `background`.
fn rule_size(background: [u8; 3]) -> Canvas {
    let mut canvas = Canvas::new(GRID_WIDTH as u32, GRID_HEIGHT as u32);
    canvas.fill(0, 0, GRID_WIDTH, GRID_HEIGHT, background);
    canvas
}

fn secs(s: f64) -> Ticks {
    Ticks((s * Ticks::PER_SECOND as f64).round() as i64)
}

/// The hold of the measured rule.
fn hold() -> usize {
    KillFeedRule::default().hold as usize
}

/// Runs the detector over (time, picture) samples, and gives (kind, time in seconds) of each
/// highlight.
fn detect(samples: &[(f64, &Canvas)]) -> Vec<(HighlightKind, f64)> {
    let mut detector = KillFeedDetector::default();
    let mut found = Vec::new();
    for &(at, canvas) in samples {
        let out = detector
            .sample(&canvas.picture(secs(at)))
            .expect("a valid picture");
        found.extend(out.iter().map(|h: &Highlight| (h.kind, h.at.as_secs_f64())));
    }
    found
}

/// The same picture at 2 samples each second from `from` for `count` samples.
fn steady(canvas: &Canvas, from: f64, count: usize) -> Vec<(f64, &Canvas)> {
    (0..count)
        .map(|i| (from + 0.5 * i as f64, canvas))
        .collect()
}

#[test]
fn an_own_kill_row_gives_one_kill_at_its_first_sample() {
    let mut feed = rule_size(PORTRAIT);
    feed.kill_row(0);
    let empty = rule_size(PORTRAIT);
    let mut samples = steady(&empty, 0.0, 4);
    samples.extend(steady(&feed, 2.0, 10));
    assert_eq!(detect(&samples), [(Kill, 2.0)]);
}

#[test]
fn an_own_death_row_gives_one_death() {
    let mut feed = rule_size(PORTRAIT);
    feed.death_row(2);
    assert_eq!(detect(&steady(&feed, 1.0, 10)), [(Death, 1.0)]);
}

#[test]
fn a_row_of_other_players_gives_no_highlight() {
    let mut feed = rule_size(PORTRAIT);
    for slot in 0..6 {
        feed.other_row(slot);
    }
    assert_eq!(detect(&steady(&feed, 0.0, 20)), []);
}

#[test]
fn two_new_rows_in_one_sample_give_two_highlights() {
    let mut two_kills = rule_size(PORTRAIT);
    two_kills.kill_row(0);
    two_kills.kill_row(1);
    assert_eq!(
        detect(&steady(&two_kills, 0.0, hold() + 2)),
        [(Kill, 0.0), (Kill, 0.0)]
    );

    let mut kill_and_death = rule_size(PORTRAIT);
    kill_and_death.other_row(0);
    kill_and_death.kill_row(1);
    kill_and_death.death_row(2);
    assert_eq!(
        detect(&steady(&kill_and_death, 0.0, hold() + 2)),
        [(Kill, 0.0), (Death, 0.0)]
    );
}

/// Change 1 of round 2: the life of a row (5.0 s).
#[test]
fn a_new_row_at_the_place_of_a_row_after_its_life_is_a_new_kill() {
    let mut feed = rule_size(PORTRAIT);
    feed.kill_row(0);
    let empty = rule_size(PORTRAIT);

    // The row leaves after 2 s. 5.5 s after its first sample a new kill row shows at the same
    // place: 2 kills (the WP-AC1 rule took the new row for the old row for 4 s after it left).
    let mut samples = steady(&feed, 0.0, 4);
    samples.extend(steady(&empty, 2.0, 7));
    samples.extend(steady(&feed, 5.5, hold()));
    assert_eq!(detect(&samples), [(Kill, 0.0), (Kill, 5.5)]);

    // The row shows for 5 s, the detector misses it in 1 sample, and a row shows at the same
    // place 5.5 s after its first sample: the old track takes no new row after its life.
    let mut samples = steady(&feed, 0.0, 10);
    samples.push((5.0, &empty));
    samples.extend(steady(&feed, 5.5, hold()));
    assert_eq!(detect(&samples), [(Kill, 0.0), (Kill, 5.5)]);

    // The detector loses the row for 1 sample, and it comes back at its first sample + 5.0 s:
    // the same row, 1 kill.
    let mut samples = steady(&feed, 0.0, 9);
    samples.push((4.5, &empty));
    samples.extend(steady(&feed, 5.0, 4));
    assert_eq!(detect(&samples), [(Kill, 0.0)]);
}

/// A kill row whose own mark has a weak right side: a dim pale yellow box with no right line,
/// and ally colour from the gap right of the box to x `ally_end` of the grid.
fn weak_kill_row(canvas: &mut Canvas, slot: u32, ally_end: i32) {
    canvas.kill_row(slot);
    let y = top(slot);
    canvas.fill(135, y, 175, y + 24, [40, 36, 34]);
    canvas.fill(135, y, 171, y + 24, DIM_YELLOW);
    canvas.fill(137, y + 2, 171, y + 22, PORTRAIT);
    canvas.fill(175, y, 260, y + 24, [40, 36, 34]);
    canvas.fill(175, y, ally_end, y + 24, ALLY);
}

/// Change 2 of round 2: the second kill test (score 0.42 or more, ally colour 0.80 or more).
#[test]
fn a_weak_right_side_with_ally_colour_is_a_kill() {
    let mut detector = KillFeedDetector::default();
    let mut feed = rule_size(PORTRAIT);
    weak_kill_row(&mut feed, 1, 260);
    detector.sample(&feed.picture(secs(0.0))).unwrap();
    // The box passes only the second test: no strong box, and a side under the side test.
    let kill = detector.slots()[1][0];
    let rule = detector.rule();
    assert!(
        f64::from(kill.score) >= rule.second_kill_score && f64::from(kill.score) < rule.kill_strong,
        "score {}",
        kill.score
    );
    assert!(f64::from(kill.side) < rule.kill_side, "side {}", kill.side);
    assert_eq!(kill.ally, 1.0);
    assert_eq!(detect(&steady(&feed, 0.0, hold() + 2)), [(Kill, 0.0)]);

    // The same row with ally colour in 15 of the 28 columns of the strip (0.54): no kill.
    let mut feed = rule_size(PORTRAIT);
    weak_kill_row(&mut feed, 1, 190);
    assert_eq!(detect(&steady(&feed, 0.0, hold() + 2)), []);
}

/// Change 3 of round 2: the hold of 4 samples (1.5 s).
#[test]
fn a_row_needs_4_samples_and_has_the_time_of_the_first() {
    assert_eq!(hold(), 4);
    let mut feed = rule_size(PORTRAIT);
    feed.kill_row(0);
    let empty = rule_size(PORTRAIT);
    let mut samples = steady(&feed, 1.0, 3);
    samples.extend(steady(&empty, 2.5, 6));
    assert_eq!(detect(&samples), []);
    let mut samples = steady(&feed, 1.0, 4);
    samples.extend(steady(&empty, 3.0, 6));
    assert_eq!(detect(&samples), [(Kill, 1.0)]);
}

/// Change 4 of round 2: a row with the own mark on both sides (a self-revive row) is not a kill
/// and not a death.
#[test]
fn a_row_with_the_own_mark_on_both_sides_gives_no_highlight() {
    let self_row = |canvas: &mut Canvas, slot: u32| {
        canvas.kill_row(slot);
        let y = top(slot);
        canvas.fill(240, y, 352, y + 24, ALLY);
        canvas.own_mark(352, y, PALE_YELLOW);
    };
    let mut feed = rule_size(PORTRAIT);
    self_row(&mut feed, 1);
    assert_eq!(detect(&steady(&feed, 0.0, 10)), []);

    // A self-revive row next to an own kill row and an own death row: 1 kill and 1 death.
    let mut feed = rule_size(PORTRAIT);
    feed.kill_row(0);
    self_row(&mut feed, 2);
    feed.death_row(4);
    assert_eq!(detect(&steady(&feed, 0.0, 10)), [(Kill, 0.0), (Death, 0.0)]);
}

#[test]
fn a_row_that_moves_up_stays_one_row() {
    // Kill row in place 1 below a row of other players. The older row leaves the feed, and the
    // kill row moves up to place 0.
    let mut before = rule_size(PORTRAIT);
    before.other_row(0);
    before.kill_row(1);
    let mut after = rule_size(PORTRAIT);
    after.kill_row(0);
    let mut samples = steady(&before, 0.0, hold());
    samples.extend(steady(&after, 0.5 * hold() as f64, 8));
    assert_eq!(detect(&samples), [(Kill, 0.0)]);
}

#[test]
fn a_flash_of_1_s_does_not_split_a_row() {
    let mut feed = rule_size(PORTRAIT);
    feed.kill_row(0);
    let flash = rule_size(WHITE);
    // Seen at 0.0 and 0.5, a white flash at 1.0 and 1.5, seen again from 2.0.
    let mut samples = steady(&feed, 0.0, 2);
    samples.extend(steady(&flash, 1.0, 2));
    samples.extend(steady(&feed, 2.0, 6));
    assert_eq!(detect(&samples), [(Kill, 0.0)]);
    // A flash after the event gives no second event either.
    let mut samples = steady(&feed, 0.0, hold());
    let after = 0.5 * hold() as f64;
    samples.extend(steady(&flash, after, 2));
    samples.extend(steady(&feed, after + 1.0, 6));
    assert_eq!(detect(&samples), [(Kill, 0.0)]);
}

#[test]
fn a_yellow_background_gives_no_box() {
    let sand = rule_size(SAND);
    assert_eq!(detect(&steady(&sand, 0.0, 20)), []);
    let mut feed = rule_size(SAND);
    feed.kill_row(1);
    assert_eq!(detect(&steady(&feed, 0.0, 10)), [(Kill, 0.0)]);
}

#[test]
fn a_late_or_missing_sample_uses_the_capture_times() {
    let mut feed = rule_size(PORTRAIT);
    feed.kill_row(0);
    let times = |ts: &[f64]| ts.iter().map(|&t| (t, &feed)).collect::<Vec<_>>();
    // Late: the third sample arrives at 1.3 s instead of 1.0 s.
    assert_eq!(detect(&times(&[0.0, 0.5, 1.3, 1.8, 2.3])), [(Kill, 0.0)]);
    // Missing: no sample at 0.5 s.
    assert_eq!(detect(&times(&[0.0, 1.0, 1.5, 2.0])), [(Kill, 0.0)]);
    // No sample for 2 s (more than the grace time): the rule drops a row only at a sample that
    // does not see it, so the row stays.
    assert_eq!(detect(&times(&[0.0, 2.0, 2.5, 3.0])), [(Kill, 0.0)]);
    // Samples that do not see the row for 2 s before it is confirmed: the row starts again.
    let flash = rule_size(WHITE);
    let mut samples = steady(&feed, 0.0, 2);
    samples.extend(steady(&flash, 1.0, 4));
    samples.extend(steady(&feed, 3.0, hold()));
    assert_eq!(detect(&samples), [(Kill, 3.0)]);
}

#[test]
fn other_capture_sizes_find_the_same_rows() {
    for (w, h) in [(614, 378), (819, 504), (512, 315)] {
        let mut feed = Canvas::new(w, h);
        feed.kill_row(1);
        feed.death_row(3);
        assert_eq!(
            detect(&steady(&feed, 0.0, hold() + 2)),
            [(Kill, 0.0), (Death, 0.0)],
            "{w}x{h}"
        );
    }
}

#[test]
fn complete_before_waits_for_a_row_that_is_not_confirmed() {
    let mut feed = rule_size(PORTRAIT);
    feed.kill_row(0);
    let mut detector = KillFeedDetector::default();
    assert_eq!(detector.complete_before(), Ticks(i64::MIN));
    let mut at = 1.0;
    for _ in 1..hold() {
        assert_eq!(detector.sample(&feed.picture(secs(at))).unwrap(), []);
        assert_eq!(detector.complete_before(), secs(1.0));
        at += 0.5;
    }
    let out = detector.sample(&feed.picture(secs(at))).unwrap();
    assert_eq!(
        out,
        [Highlight {
            kind: Kill,
            at: secs(1.0)
        }]
    );
    assert_eq!(detector.complete_before(), secs(at) + Ticks(1));
}

#[test]
fn reset_forgets_the_rows_and_a_bad_picture_is_an_error() {
    let mut feed = rule_size(PORTRAIT);
    feed.kill_row(0);
    let mut detector = KillFeedDetector::default();
    let mut count = 0;
    for i in 0..6 {
        count += detector
            .sample(&feed.picture(secs(f64::from(i) * 0.5)))
            .unwrap()
            .len();
    }
    assert_eq!(
        detector.sample(&feed.picture(secs(2.5))),
        Err(PictureError::Time)
    );
    detector.reset();
    for i in 0..6 {
        count += detector
            .sample(&feed.picture(secs(10.0 + f64::from(i) * 0.5)))
            .unwrap()
            .len();
    }
    assert_eq!(count, 2);
    let short = FeedPicture {
        bgra: &feed.bgra()[..100],
        ..feed.picture(secs(20.0))
    };
    assert_eq!(detector.sample(&short), Err(PictureError::Buffer));
}

/// A 4:3 game in a 16:9 capture: the right 5% of the frame is black. The left part of the region
/// moves (a new pattern in each sample).
fn pillarbox(seed: u32) -> Canvas {
    let mut canvas = rule_size(PORTRAIT);
    let content_end = ((0.875 - FEED_REGION.x) / FEED_REGION.width * 410.0).round() as i32;
    let mut state = seed.wrapping_mul(2_654_435_761).wrapping_add(1);
    for y in (0..252).step_by(6) {
        for x in (0..content_end).step_by(6) {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            let v = (state % 200) as u8 + 30;
            canvas.fill(x, y, (x + 6).min(content_end), y + 6, [v, v, v]);
        }
    }
    canvas.fill(content_end, 0, 410, 252, [0, 0, 0]);
    canvas
}

#[test]
fn black_bars_with_motion_fire_after_10_s() {
    let frames: Vec<Canvas> = (0..40).map(pillarbox).collect();
    let mut detector = KillFeedDetector::default();
    let mut first = None;
    for (i, frame) in frames.iter().enumerate() {
        let at = i as f64 * 0.5;
        detector.sample(&frame.picture(secs(at))).unwrap();
        if detector.no_detection() && first.is_none() {
            first = Some(at);
        }
    }
    // The first sample has no motion (no earlier sample), so the window of 0.5 s to 10.0 s
    // holds 20 samples with bars and motion.
    assert_eq!(first, Some(9.5));

    // 1 sample each second: the test still fires after 10 s.
    let mut detector = KillFeedDetector::default();
    let mut first = None;
    for (i, frame) in frames.iter().enumerate().take(20) {
        detector.sample(&frame.picture(secs(i as f64))).unwrap();
        if detector.no_detection() && first.is_none() {
            first = Some(i);
        }
    }
    assert_eq!(first, Some(10));
}

#[test]
fn black_bars_without_motion_or_a_full_picture_do_not_fire() {
    // A menu: black bars, but nothing moves.
    let still = pillarbox(7);
    let mut detector = KillFeedDetector::default();
    for i in 0..60 {
        detector
            .sample(&still.picture(secs(f64::from(i) * 0.5)))
            .unwrap();
        assert!(!detector.no_detection());
    }
    // A 16:9 picture that moves up to the right edge.
    let frames: Vec<Canvas> = (0..60)
        .map(|seed| {
            let mut c = pillarbox(seed);
            c.fill(330, 0, 410, 252, [60, 80, 100 + (seed % 50) as u8]);
            c
        })
        .collect();
    let mut detector = KillFeedDetector::default();
    for (i, frame) in frames.iter().enumerate() {
        detector
            .sample(&frame.picture(secs(i as f64 * 0.5)))
            .unwrap();
        assert!(!detector.no_detection());
    }
}

/// WP-AC3 limit: the time for one sample of 819x504 (the region at 1440p) is 2 ms or less. The
/// pictures have rows on a bright background with noise in each pixel, so that most pixels take
/// the long path of the yellow test and no 2 neighbours are the same. Run:
/// `scripts\low.cmd cargo test -p fn8-highlights --release -- --ignored cost_`.
///
/// The limit is on the lower quartile of 200 samples (the 50th fastest sample), not on the
/// median. When other programs use the PC, they take the processor away from some samples, and
/// the time of such a sample is not the cost of the detector. Measured at the review of
/// WP-AC11 (8 runs, while other work used up to 50% of the processor): the fastest sample was
/// 1.15 to 1.21 ms in each run, and the median was 1.16 to 2.00 ms with no change of the code,
/// so a limit on the median failed at random. The test prints the median too. The recorder
/// package measures the processor time of the detector thread in a live run.
#[test]
#[ignore = "cost: a release build on this PC"]
fn cost_one_sample_of_819x504_is_2_ms_or_less() {
    if cfg!(debug_assertions) {
        panic!("run the cost test with --release");
    }
    let mut pictures = Vec::new();
    let mut state = 0x9e37_79b9u32;
    for seed in 0..4u32 {
        let mut canvas = Canvas::new(819, 504);
        canvas.fill(0, 0, GRID_WIDTH, GRID_HEIGHT, SAND);
        canvas.other_row(0);
        canvas.kill_row(1 + seed % 2);
        canvas.death_row(4);
        for v in canvas.bgra.iter_mut() {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            *v = v.saturating_add((state % 17) as u8).saturating_sub(8);
        }
        pictures.push(canvas);
    }
    let mut detector = KillFeedDetector::default();
    let mut times = Vec::with_capacity(200);
    for i in 0..220u32 {
        let canvas = &pictures[(i / 7) as usize % pictures.len()];
        let picture = canvas.picture(secs(f64::from(i) * SAMPLE_INTERVAL.as_secs_f64()));
        let start = Instant::now();
        let out = detector.sample(&picture).unwrap();
        let took = start.elapsed();
        std::hint::black_box(out);
        if i >= 20 {
            times.push(took.as_secs_f64() * 1000.0);
        }
    }
    times.sort_by(f64::total_cmp);
    let lower_quartile = times[times.len() / 4];
    let median = times[times.len() / 2];
    println!(
        "one sample of 819x504: lower quartile {lower_quartile:.3} ms, median {median:.3} ms, fastest {:.3} ms, slowest {:.3} ms, {} samples",
        times[0],
        times[times.len() - 1],
        times.len()
    );
    assert!(
        lower_quartile <= 2.0,
        "the lower quartile {lower_quartile:.3} ms is over the limit of 2 ms (median {median:.3} ms)"
    );
}
