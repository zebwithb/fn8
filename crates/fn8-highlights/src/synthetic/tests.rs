//! Tests of the detector on pictures that the code draws: the rule of round 3 (the arrow, the
//! order of the plates, the plate boundary, the tracker, the layout test), the 3 additions of
//! the review (the confirm limit, the second set, the numbers of each highlight), a flash, a
//! yellow background, black bars, late and missing samples, other sizes, and the cost.

use std::time::Instant;

use fn8_types::Ticks;
use fn8_types::highlight::HighlightKind::{self, Death, Kill};
use proptest::prelude::*;

use super::{BACKGROUND, Canvas, GRID_HEIGHT, GRID_WIDTH, Row, WHITE};
use crate::{
    BlackBarRule, FEED_REGION, FeedPicture, Highlight, KillFeedDetector, KillFeedRule, LayoutRule,
    PictureError, SAMPLE_INTERVAL, SecondSet,
};

/// A bright sand colour: yellow in both yellow maps, but a flat area with no box.
const SAND: [u8; 3] = [120, 200, 225];

/// The sizes of the arrow, plate order and plate boundary tests: the picture of the rule, the
/// region at 1080p and at 1440p.
const SIZES: [(u32, u32); 3] = [(410, 252), (614, 378), (819, 504)];

/// A canvas of `size` with `rows` at their row places.
fn draw((w, h): (u32, u32), rows: &[(u32, Row)]) -> Canvas {
    let mut canvas = Canvas::new(w, h);
    for &(slot, row) in rows {
        canvas.row(slot, row);
    }
    canvas
}

/// A canvas in the size of the rule, with `rows`.
fn rule_size(rows: &[(u32, Row)]) -> Canvas {
    draw((GRID_WIDTH as u32, GRID_HEIGHT as u32), rows)
}

/// A canvas in the size of the rule, filled with `background`.
fn flat(background: [u8; 3]) -> Canvas {
    let mut canvas = rule_size(&[]);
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

/// Runs `detector` over (time, picture) samples, and gives (kind, time in seconds) of each
/// highlight.
fn run(detector: &mut KillFeedDetector, samples: &[(f64, &Canvas)]) -> Vec<(HighlightKind, f64)> {
    let mut found = Vec::new();
    for &(at, canvas) in samples {
        let out = detector
            .sample(&canvas.picture(secs(at)))
            .expect("a valid picture");
        assert_eq!(out.len(), detector.evidence().len());
        found.extend(out.iter().map(|h: &Highlight| (h.kind, h.at.as_secs_f64())));
    }
    found
}

/// [`run`] with the measured rule.
fn detect(samples: &[(f64, &Canvas)]) -> Vec<(HighlightKind, f64)> {
    run(&mut KillFeedDetector::default(), samples)
}

/// The same picture at 2 samples each second from `from` for `count` samples.
fn steady(canvas: &Canvas, from: f64, count: usize) -> Vec<(f64, &Canvas)> {
    (0..count)
        .map(|i| (from + 0.5 * i as f64, canvas))
        .collect()
}

/// 2 samples each second from `from`, one for each picture.
fn series<'a>(from: f64, pictures: &[&'a Canvas]) -> Vec<(f64, &'a Canvas)> {
    pictures
        .iter()
        .enumerate()
        .map(|(i, &c)| (from + 0.5 * i as f64, c))
        .collect()
}

/// Test 1: a row needs 4 samples, 2 of them with the arrow, at each size.
#[test]
fn an_own_row_needs_the_arrow_in_2_of_its_4_samples() {
    for size in SIZES {
        let empty = draw(size, &[]);
        for (row, kind) in [(Row::kill(), Kill), (Row::death(), Death)] {
            let strong = draw(size, &[(1, row)]);
            let weak = draw(size, &[(1, row.no_arrow())]);
            for (arrows, want) in [
                ([true; 4], vec![(kind, 1.0)]),
                ([true, false, true, false], vec![(kind, 1.0)]),
                ([false, true, false, false], vec![]),
            ] {
                let pictures: Vec<&Canvas> = arrows
                    .iter()
                    .map(|&a| if a { &strong } else { &weak })
                    .chain([&empty; 6])
                    .collect();
                assert_eq!(
                    detect(&series(1.0, &pictures)),
                    want,
                    "{size:?} {kind:?} {arrows:?}"
                );
            }
        }
    }
}

/// Test 2: a row with the box and the plates but no arrow gives no highlight, and the confirm
/// limit lets `complete_before` pass its first sample.
#[test]
fn a_row_with_no_arrow_gives_no_highlight_and_does_not_hold_complete_before() {
    let weak = rule_size(&[(2, Row::kill().no_arrow())]);
    let mut detector = KillFeedDetector::default();
    let limit = detector.rule().confirm_within.unwrap();
    assert_eq!(limit, Ticks::from_secs(3));
    for (at, canvas) in steady(&weak, 4.0, 10) {
        let out = detector.sample(&canvas.picture(secs(at))).unwrap();
        assert_eq!(out, []);
        // The row is found in each sample, as a weak sample.
        assert!(detector.own_rows().0.iter().any(|r| !r.strong));
        assert!(
            secs(at) - detector.complete_before() <= limit,
            "at {at}: complete_before {:?}",
            detector.complete_before()
        );
    }
    // From the first sample + 3.0 s on, the row can give no highlight.
    assert_eq!(detector.complete_before(), secs(8.5) + Ticks(1));
}

/// Test 3: the confirm limit of 3.0 s after the first sample.
#[test]
fn a_row_confirmed_more_than_3_s_after_its_first_sample_gives_no_highlight() {
    let strong = rule_size(&[(0, Row::kill())]);
    let weak = rule_size(&[(0, Row::kill().no_arrow())]);
    for (second_arrow, want) in [(3.0, vec![(Kill, 0.0)]), (3.5, vec![])] {
        let samples: Vec<(f64, &Canvas)> = (0..10)
            .map(|i| {
                let t = 0.5 * f64::from(i);
                (
                    t,
                    if t == 0.0 || t == second_arrow {
                        &strong
                    } else {
                        &weak
                    },
                )
            })
            .collect();
        assert_eq!(detect(&samples), want, "second arrow at {second_arrow} s");
    }
    // With no limit the second case gives its highlight: the limit is the cause.
    let rule = KillFeedRule {
        confirm_within: None,
        ..KillFeedRule::default()
    };
    let samples: Vec<(f64, &Canvas)> = (0..10)
        .map(|i| {
            let t = 0.5 * f64::from(i);
            (t, if t == 0.0 || t == 3.5 { &strong } else { &weak })
        })
        .collect();
    let mut detector = KillFeedDetector::new(rule, BlackBarRule::default());
    assert_eq!(run(&mut detector, &samples), [(Kill, 0.0)]);
}

/// The pictures of the property test.
fn property_pictures() -> Vec<Canvas> {
    vec![
        rule_size(&[]),
        rule_size(&[(0, Row::kill())]),
        rule_size(&[(0, Row::kill().no_arrow())]),
        rule_size(&[(1, Row::death())]),
        rule_size(&[(0, Row::kill()), (1, Row::death())]),
        rule_size(&[(1, Row::kill()), (2, Row::kill().plate_moved(4))]),
        rule_size(&[(0, Row::other()), (1, Row::death().no_arrow())]),
        flat(WHITE),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    /// Test 4: each highlight of `sample` has a time that is not before the value of
    /// `complete_before` after the call before it, and `complete_before` is never more than
    /// 3.0 s before the last sample.
    #[test]
    fn no_highlight_comes_before_complete_before(
        steps in proptest::collection::vec((0usize..8, prop::sample::select(vec![1u32, 1, 1, 2, 4])), 1..30)
    ) {
        let pictures = property_pictures();
        let mut detector = KillFeedDetector::default();
        let mut at = Ticks::from_secs(1);
        for (index, gap) in steps {
            let before = detector.complete_before();
            let out = detector.sample(&pictures[index].picture(at)).unwrap();
            for h in &out {
                prop_assert!(h.at >= before, "{:?} before {:?}", h.at, before);
            }
            prop_assert!(at - detector.complete_before() <= Ticks::from_secs(3));
            at = at + Ticks::from_millis(500 * i64::from(gap));
        }
    }
}

/// Test 5: the side comes from the order of the plates, not from the x of the box.
#[test]
fn the_side_comes_from_the_order_of_the_plates() {
    for size in SIZES {
        let usual = draw(size, &[(1, Row::kill()), (3, Row::death())]);
        let left = draw(
            size,
            &[(1, Row::kill().moved(-38)), (3, Row::death().moved(-38))],
        );
        let want = vec![(Kill, 0.0), (Death, 0.0)];
        assert_eq!(detect(&steady(&usual, 0.0, 6)), want, "{size:?}");
        assert_eq!(detect(&steady(&left, 0.0, 6)), want, "{size:?} 38 px left");
        // 128 px to the left the death box is in the left zone, and it is still a death.
        let far = draw(size, &[(2, Row::death().moved(-128))]);
        let found = detect(&steady(&far, 0.0, 12));
        assert!(found.iter().all(|(k, _)| *k != Kill), "{size:?}: {found:?}");
        assert_eq!(found, [(Death, 0.0)], "{size:?}");
    }
}

/// The plate boundary of the own row at row place `slot` in the last sample.
fn plate(detector: &KillFeedDetector, slot: u32) -> i32 {
    let y = 12 + 27 * slot as i32;
    detector
        .own_rows()
        .0
        .iter()
        .find(|r| (r.y - y).abs() <= 3)
        .unwrap_or_else(|| panic!("no own row at row place {slot}"))
        .plate
}

/// The plate boundary stays within 1 px of its value at 410x252 after the scale.
#[test]
fn the_plate_boundary_stays_within_1_px_after_the_scale() {
    for (row, want) in [(Row::kill(), 259), (Row::death(), 235)] {
        for size in SIZES {
            let canvas = draw(size, &[(2, row)]);
            let mut detector = KillFeedDetector::default();
            detector.sample(&canvas.picture(secs(0.0))).unwrap();
            let have = plate(&detector, 2);
            assert!(
                (have - want).abs() <= 1,
                "{size:?} {row:?}: {have}, not {want}"
            );
        }
    }
}

/// Test 6: the tracker follows a row by its plate boundary.
#[test]
fn the_tracker_follows_a_row_by_its_plate_boundary() {
    for size in SIZES {
        // A row that moves up by 2 row places in one sample is the same row.
        let low = draw(size, &[(3, Row::kill())]);
        let high = draw(size, &[(1, Row::kill())]);
        let mut samples = steady(&low, 0.0, 2);
        samples.extend(steady(&high, 1.0, 8));
        assert_eq!(detect(&samples), [(Kill, 0.0)], "{size:?} up 2 places");

        // An own kill row moves up by 1 place, and in the same sample a new own kill row with
        // another plate boundary shows at its old place: 2 highlights.
        let before = draw(size, &[(2, Row::kill())]);
        let after = draw(size, &[(1, Row::kill()), (2, Row::kill().plate_moved(3))]);
        let mut samples = steady(&before, 0.0, 2);
        samples.extend(steady(&after, 1.0, 8));
        assert_eq!(
            detect(&samples),
            [(Kill, 0.0), (Kill, 1.0)],
            "{size:?} a new row at the old place"
        );
        // The same with the same plate boundary: the tracker cannot tell the rows apart, the
        // old row takes its old place and the row above it is not new (it is above a row that
        // shows). The plate boundary is what makes the 2 rows of the case before.
        let same = draw(size, &[(1, Row::kill()), (2, Row::kill())]);
        let mut samples = steady(&before, 0.0, 2);
        samples.extend(steady(&same, 1.0, 8));
        assert_eq!(
            detect(&samples),
            [(Kill, 0.0)],
            "{size:?} the same boundary"
        );
    }

    // A box that comes above a row that shows gives no highlight (a new row comes only
    // below the rows that show).
    let below = rule_size(&[(3, Row::kill())]);
    let both = rule_size(&[(1, Row::kill().plate_moved(4)), (3, Row::kill())]);
    let mut samples = steady(&below, 0.0, 2);
    samples.extend(steady(&both, 1.0, 8));
    assert_eq!(detect(&samples), [(Kill, 0.0)]);

    // A row with the own mark at both ends gives no highlight, next to an own kill row and an
    // own death row.
    let feed = rule_size(&[(1, Row::both_ends())]);
    assert_eq!(detect(&steady(&feed, 0.0, 10)), []);
    let feed = rule_size(&[(0, Row::kill()), (2, Row::both_ends()), (4, Row::death())]);
    assert_eq!(detect(&steady(&feed, 0.0, 10)), [(Kill, 0.0), (Death, 0.0)]);
}

/// (kind, time in seconds) of each highlight.
type Found = Vec<(HighlightKind, f64)>;

/// The highlights of the rule and of the second set over `samples`.
fn second_set(samples: &[(f64, &Canvas)]) -> (Found, Found) {
    let mut detector = KillFeedDetector::default();
    let (mut rule, mut second) = (Vec::new(), Vec::new());
    for &(at, canvas) in samples {
        let out = detector.sample(&canvas.picture(secs(at))).unwrap();
        rule.extend(out.iter().map(|h| (h.kind, h.at.as_secs_f64())));
        second.extend(
            detector
                .second_set()
                .iter()
                .map(|(h, _)| (h.kind, h.at.as_secs_f64())),
        );
    }
    (rule, second)
}

/// Test 7: the second set (box 0.20, 3 of the 4 samples with the arrow) gives its own
/// highlights, and does not change the highlights of the rule.
#[test]
fn the_second_set_finds_a_weak_box_and_makes_no_highlight_of_the_rule() {
    let weak = rule_size(&[(1, Row::kill().weak_box())]);
    let mut detector = KillFeedDetector::default();
    detector.sample(&weak.picture(secs(0.0))).unwrap();
    let score = detector.boxes()[1][0].score;
    assert!((0.20..0.30).contains(&score), "score {score}");
    assert_eq!(
        second_set(&steady(&weak, 0.0, 8)),
        (vec![], vec![(Kill, 0.0)])
    );
    let strong = rule_size(&[(1, Row::kill()), (3, Row::death())]);
    let both = vec![(Kill, 0.0), (Death, 0.0)];
    assert_eq!(second_set(&steady(&strong, 0.0, 8)), (both.clone(), both));
    // 2 of the 4 samples with the arrow: a highlight of the rule, none of the second set.
    let no_arrow = rule_size(&[(1, Row::kill().no_arrow())]);
    let only_rule = rule_size(&[(1, Row::kill())]);
    let mut samples = series(0.0, &[&only_rule, &no_arrow, &only_rule, &no_arrow]);
    samples.extend(steady(&no_arrow, 2.0, 4));
    assert_eq!(second_set(&samples), (vec![(Kill, 0.0)], vec![]));
    // With no second set the detector gives none.
    let rule = KillFeedRule {
        second_set: None,
        ..KillFeedRule::default()
    };
    let mut detector = KillFeedDetector::new(rule, BlackBarRule::default());
    for (at, canvas) in steady(&weak, 0.0, 8) {
        detector.sample(&canvas.picture(secs(at))).unwrap();
        assert_eq!(detector.second_set(), []);
    }
}

/// Test 8: the numbers of a highlight and the totals.
#[test]
fn a_highlight_has_the_numbers_of_its_row_and_the_totals_count() {
    let kill = rule_size(&[(1, Row::kill())]);
    let moved = rule_size(&[(1, Row::kill().plate_moved(1))]);
    let weak = rule_size(&[(1, Row::kill().no_arrow())]);
    let mut detector = KillFeedDetector::default();
    let mut evidence = Vec::new();
    for (at, canvas) in series(0.0, &[&kill, &weak, &moved, &kill]) {
        detector.sample(&canvas.picture(secs(at))).unwrap();
        evidence.extend_from_slice(detector.evidence());
    }
    let [e] = evidence.as_slice() else {
        panic!("{evidence:?}");
    };
    assert_eq!((e.samples, e.strong, e.plate_spread), (4, 3, 1));
    // The box score of the frame: the yellow level of its colour (0.78), the same in each
    // sample.
    assert_eq!(e.box_score.0, e.box_score.1);
    assert!((0.77..0.79).contains(&e.box_score.0), "{e:?}");
    assert_eq!(e.arrow, (0.0, 1.0));
    assert_eq!((e.ally, e.enemy), ((160.0, 160.0), (-160.0, -160.0)));
    let line = e.to_string();
    assert_eq!(
        line,
        "samples 4, arrow 3; box 0.78..0.78, arrow 0.00..1.00, ally +160..+160, enemy -160..-160, plate spread 1 px"
    );

    // A row with no arrow for 2 s, then nothing: a row with no highlight after the grace time.
    let empty = rule_size(&[]);
    // Empty samples first, so that the confirmed row is not seen in the sample before the new
    // row and its life has ended.
    let mut samples = steady(&empty, 2.0, 4);
    samples.extend(steady(&weak, 10.0, 4));
    samples.extend(steady(&empty, 12.0, 5));
    for (at, canvas) in samples {
        detector.sample(&canvas.picture(secs(at))).unwrap();
    }
    let totals = detector.totals();
    assert_eq!(totals.samples, 17);
    assert_eq!(totals.highlights, 1);
    assert_eq!(totals.second_set, 1);
    assert_eq!(totals.rows_without_highlight, 1);
    assert_eq!(totals.layout_rows, 8);
    assert_eq!(totals.layout_good, 8);
    assert_eq!(totals.layout_fired, 0);
    detector.reset();
    assert_eq!(detector.totals(), Default::default());
}

/// Test 9: the layout test fires when the rows end at another x.
#[test]
fn the_layout_test_fires_for_rows_that_end_at_another_x() {
    let rows = |dx: i32| rule_size(&[(0, Row::other().moved(dx)), (1, Row::kill().moved(dx))]);
    let (usual, right) = (rows(0), rows(38));
    let mut detector = KillFeedDetector::default();
    // The usual rows for 60 s: no alarm.
    for (at, canvas) in steady(&usual, 0.0, 120) {
        detector.sample(&canvas.picture(secs(at))).unwrap();
        assert!(!detector.layout_lost(), "{at}");
    }
    let lay = LayoutRule::default();
    // The rows 38 px to the right: the alarm comes at the 20th sample when the window holds no
    // good sample.
    let mut detector = KillFeedDetector::default();
    let mut first = None;
    for (i, (at, canvas)) in steady(&right, 0.0, 30).into_iter().enumerate() {
        detector.sample(&canvas.picture(secs(at))).unwrap();
        if detector.layout_lost() && first.is_none() {
            first = Some(i + 1);
        }
        // Fewer than 20 samples with a row: no alarm.
        assert_eq!(detector.layout_lost(), i + 1 >= lay.min_samples, "{i}");
    }
    assert_eq!(first, Some(20));
    // The rows at the usual x again: the alarm stops when more than 10% are good (4 of 34).
    let mut stopped = None;
    for (i, (at, canvas)) in steady(&usual, 15.0, 10).into_iter().enumerate() {
        detector.sample(&canvas.picture(secs(at))).unwrap();
        if !detector.layout_lost() && stopped.is_none() {
            stopped = Some(i + 1);
        }
    }
    assert_eq!(stopped, Some(4));
    assert_eq!(detector.totals().layout_fired, 1);
    // The black bar test does not fire for the moved rows: `no_detection` stays the bar test.
    assert!(!detector.no_detection());
}

#[test]
fn a_row_of_other_players_gives_no_highlight() {
    let rows: Vec<(u32, Row)> = (0..6).map(|slot| (slot, Row::other())).collect();
    let feed = rule_size(&rows);
    assert_eq!(detect(&steady(&feed, 0.0, 20)), []);
}

#[test]
fn two_new_rows_in_one_sample_give_two_highlights() {
    let two_kills = rule_size(&[(0, Row::kill()), (1, Row::kill())]);
    assert_eq!(
        detect(&steady(&two_kills, 0.0, hold() + 2)),
        [(Kill, 0.0), (Kill, 0.0)]
    );
    let kill_and_death = rule_size(&[(0, Row::other()), (1, Row::kill()), (2, Row::death())]);
    assert_eq!(
        detect(&steady(&kill_and_death, 0.0, hold() + 2)),
        [(Kill, 0.0), (Death, 0.0)]
    );
}

/// The life of a row (5.0 s): a confirmed row stays until its first sample + 5.0 s.
#[test]
fn a_new_row_at_the_place_of_a_row_after_its_life_is_a_new_kill() {
    let feed = rule_size(&[(0, Row::kill())]);
    let empty = rule_size(&[]);

    // The row leaves after 2 s. 5.5 s after its first sample a new kill row shows at the same
    // place: 2 kills.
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

/// The hold of 4 samples (1.5 s).
#[test]
fn a_row_needs_4_samples_and_has_the_time_of_the_first() {
    assert_eq!(hold(), 4);
    let feed = rule_size(&[(0, Row::kill())]);
    let empty = rule_size(&[]);
    let mut samples = steady(&feed, 1.0, 3);
    samples.extend(steady(&empty, 2.5, 6));
    assert_eq!(detect(&samples), []);
    let mut samples = steady(&feed, 1.0, 4);
    samples.extend(steady(&empty, 3.0, 6));
    assert_eq!(detect(&samples), [(Kill, 1.0)]);
}

#[test]
fn a_row_that_moves_up_stays_one_row() {
    // Kill row in place 1 below a row of other players. The older row leaves the feed, and the
    // kill row moves up to place 0.
    let before = rule_size(&[(0, Row::other()), (1, Row::kill())]);
    let after = rule_size(&[(0, Row::kill())]);
    let mut samples = steady(&before, 0.0, hold());
    samples.extend(steady(&after, 0.5 * hold() as f64, 8));
    assert_eq!(detect(&samples), [(Kill, 0.0)]);
}

#[test]
fn a_flash_of_1_s_does_not_split_a_row() {
    let feed = rule_size(&[(0, Row::kill())]);
    let flash = flat(WHITE);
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

/// A yellow wall gives no box. A row on a yellow wall has no arrow: the arrow is measured
/// against the gaps above and below the row, which are yellow too (cause 4 of section 29).
#[test]
fn a_yellow_background_gives_no_box_and_no_arrow() {
    let sand = flat(SAND);
    assert_eq!(detect(&steady(&sand, 0.0, 20)), []);
    let mut feed = flat(SAND);
    feed.row(1, Row::kill());
    let mut detector = KillFeedDetector::default();
    assert_eq!(run(&mut detector, &steady(&feed, 0.0, 10)), []);
    let row = detector.own_rows().0[0];
    assert!(!row.strong && row.arrow <= 0.0, "{row:?}");
}

#[test]
fn a_late_or_missing_sample_uses_the_capture_times() {
    let feed = rule_size(&[(0, Row::kill())]);
    let times = |ts: &[f64]| ts.iter().map(|&t| (t, &feed)).collect::<Vec<_>>();
    // Late: the third sample arrives at 1.3 s instead of 1.0 s.
    assert_eq!(detect(&times(&[0.0, 0.5, 1.3, 1.8, 2.3])), [(Kill, 0.0)]);
    // Missing: no sample at 0.5 s.
    assert_eq!(detect(&times(&[0.0, 1.0, 1.5, 2.0])), [(Kill, 0.0)]);
    // No sample for 2 s (more than the grace time): the rule drops a row only at a sample that
    // does not see it, so the row stays.
    assert_eq!(detect(&times(&[0.0, 2.0, 2.5, 3.0])), [(Kill, 0.0)]);
    // Samples that do not see the row for 2 s before it is confirmed: the row starts again.
    let flash = flat(WHITE);
    let mut samples = steady(&feed, 0.0, 2);
    samples.extend(steady(&flash, 1.0, 4));
    samples.extend(steady(&feed, 3.0, hold()));
    assert_eq!(detect(&samples), [(Kill, 3.0)]);
}

#[test]
fn other_capture_sizes_find_the_same_rows() {
    for size in [(614, 378), (819, 504), (512, 315)] {
        let feed = draw(size, &[(1, Row::kill()), (3, Row::death())]);
        assert_eq!(
            detect(&steady(&feed, 0.0, hold() + 2)),
            [(Kill, 0.0), (Death, 0.0)],
            "{size:?}"
        );
    }
}

#[test]
fn complete_before_waits_for_a_row_that_is_not_confirmed() {
    let feed = rule_size(&[(0, Row::kill())]);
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
    let feed = rule_size(&[(0, Row::kill())]);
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

/// Test 10: a rule with other numbers never panics.
#[test]
fn a_rule_with_other_numbers_never_panics() {
    let rules = [
        KillFeedRule {
            width: 200,
            height: 120,
            slots: 12,
            ..KillFeedRule::default()
        },
        KillFeedRule {
            box_widths: vec![0, 4, 500],
            box_line: 30,
            window: 0,
            window_step: 0,
            window_reach: -5,
            arrow_width: 0,
            ..KillFeedRule::default()
        },
        KillFeedRule {
            slot_top: -40,
            slot_above: 50,
            slot_below: 300,
            box_height: 300,
            kill_arrow_reach: 1000,
            death_arrow_reach: (-1000, 1000),
            window_reach: 5000,
            hold: 0,
            strong_samples: 0,
            confirm_within: Some(Ticks(0)),
            second_set: Some(SecondSet {
                box_score: -1.0,
                strong_samples: 0,
            }),
            layout: LayoutRule {
                places: 12,
                text_columns: (500, 10),
                row_gap: 1000,
                min_samples: 0,
                ..LayoutRule::default()
            },
            ..KillFeedRule::default()
        },
    ];
    let feed = draw(
        (614, 378),
        &[(0, Row::kill()), (1, Row::death()), (2, Row::other())],
    );
    for rule in rules {
        let mut detector = KillFeedDetector::new(rule, BlackBarRule::default());
        for (at, canvas) in steady(&feed, 0.0, 8) {
            detector.sample(&canvas.picture(secs(at))).unwrap();
            let _ = (detector.complete_before(), detector.layout_lost());
        }
    }
}

/// A 4:3 game in a 16:9 capture: the right 5% of the frame is black. The left part of the region
/// moves (a new pattern in each sample).
fn pillarbox(seed: u32) -> Canvas {
    let mut canvas = flat(BACKGROUND);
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
/// pictures have a row at each of the 6 row places, 2 of them own rows, on a bright background
/// with noise in each pixel, so that most pixels take the long path of the yellow test and no 2
/// neighbours are the same. Run:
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
        for slot in 0..6 {
            canvas.other_row(slot);
        }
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
    let mut boxes = 0;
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
        boxes += detector
            .boxes()
            .iter()
            .flatten()
            .filter(|b| b.score >= detector.rule().feature_score())
            .count();
    }
    times.sort_by(f64::total_cmp);
    let lower_quartile = times[times.len() / 4];
    let median = times[times.len() / 2];
    println!(
        "one sample of 819x504: lower quartile {lower_quartile:.3} ms, median {median:.3} ms, fastest {:.3} ms, slowest {:.3} ms, {} samples, {:.1} boxes with features each sample",
        times[0],
        times[times.len() - 1],
        times.len(),
        boxes as f64 / 220.0
    );
    assert!(
        lower_quartile <= 2.0,
        "the lower quartile {lower_quartile:.3} ms is over the limit of 2 ms (median {median:.3} ms)"
    );
}
