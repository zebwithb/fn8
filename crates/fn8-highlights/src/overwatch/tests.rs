//! Tests of the detector of Overwatch 2 on pictures that the code draws (WP-AC19, tests 1 to
//! 11 and 22): the moments of the multi-kill line, the times of the kills, the view test, the
//! death box, the pill test, `complete_before`, the sizes of 1080p and 1440p, bad pictures, other
//! numbers, and the cost.

use std::time::Instant;

use fn8_types::Ticks;
use fn8_types::highlight::HighlightKind::{self, Death, Kill};
use proptest::prelude::*;

use super::{OverwatchDetector, OverwatchRule, StopKind, milli};
use crate::synthetic::Fill;
use crate::synthetic::overwatch::{
    PartCanvas, death_box, edge, grey_box, level_line, line, line_ends, pill, side_strokes,
};
use crate::{Evidence, FeedPicture, PictureError};

/// The sizes of the 2 parts in a 1920 x 1080 and a 2560 x 1440 frame: (notice, band).
const P1080: ((u32, u32), (u32, u32)) = ((422, 198), (540, 49));
const P1440: ((u32, u32), (u32, u32)) = ((564, 264), (719, 65));

fn secs(s: f64) -> Ticks {
    Ticks((s * Ticks::PER_SECOND as f64).round() as i64)
}

/// One sample: the rectangles of the notice part, and the edge of a view in the band part.
#[derive(Clone, Debug, Default)]
struct Sample {
    notice: Vec<Fill>,
    view: bool,
}

impl Sample {
    fn notice(fills: Vec<Fill>) -> Sample {
        Sample {
            notice: fills,
            view: false,
        }
    }

    fn level(level: u8) -> Sample {
        Sample::notice(level_line(level))
    }

    fn view(mut self) -> Sample {
        self.view = true;
        self
    }

    fn pictures(&self, ((nw, nh), (bw, bh)): ((u32, u32), (u32, u32))) -> (PartCanvas, PartCanvas) {
        let notice = PartCanvas::notice(nw, nh).with(&self.notice);
        let band = PartCanvas::band(bw, bh);
        let band = if self.view { band.with(&edge()) } else { band };
        (notice, band)
    }
}

/// What a run gives: the highlights (kind, time in seconds) and the stopped signs (kind, level,
/// time of the sample that stopped it).
#[derive(Debug, Default)]
struct Out {
    found: Vec<(HighlightKind, f64)>,
    stopped: Vec<(StopKind, u8, f64)>,
}

/// Runs `detector` over (time, sample) at the part sizes `size`.
fn run_on(
    detector: &mut OverwatchDetector,
    size: ((u32, u32), (u32, u32)),
    samples: &[(f64, Sample)],
) -> Out {
    let mut out = Out::default();
    for (t, sample) in samples {
        let (notice, band) = sample.pictures(size);
        let at = secs(*t);
        let found = detector
            .sample(&notice.picture(at), &band.picture(at))
            .expect("a valid picture");
        assert_eq!(found.len(), detector.evidence().len());
        out.found
            .extend(found.iter().map(|h| (h.kind, h.at.as_secs_f64())));
        out.stopped.extend(
            detector
                .stopped()
                .iter()
                .map(|s| (s.kind, s.level, s.at.as_secs_f64())),
        );
    }
    out
}

/// [`run_on`] with the measured rule.
fn run(size: ((u32, u32), (u32, u32)), samples: &[(f64, Sample)]) -> Out {
    run_on(&mut OverwatchDetector::default(), size, samples)
}

/// 4 samples each second from `from` to `to` (not included), each the sample of `f(t)`.
fn quarter(from: f64, to: f64, f: impl Fn(f64) -> Sample) -> Vec<(f64, Sample)> {
    (0..)
        .map(|i| from + 0.25 * f64::from(i))
        .take_while(|&t| t < to - 1e-9)
        .map(|t| (t, f(t)))
        .collect()
}

/// A sample with nothing in the notice part and no view.
fn empty(_: f64) -> Sample {
    Sample::default()
}

fn within(t: f64, from: f64, to: f64) -> bool {
    t >= from - 1e-9 && t < to - 1e-9
}

fn kills_at(count: usize, t: f64) -> Vec<(HighlightKind, f64)> {
    vec![(Kill, t); count]
}

/// Tests 1 and 9: a line of level 2 in 2 samples 0.25 s apart gives 2 `Kill` with the time of
/// the first sample; in 1 sample only, or in 2 samples 1.75 s apart, none. At 1080p and 1440p.
#[test]
fn a_level_needs_2_samples_and_gives_its_kills_at_the_first_sample() {
    for size in [P1080, P1440] {
        let two = quarter(9.0, 16.0, |t| {
            if within(t, 10.0, 10.5) {
                Sample::level(2)
            } else {
                empty(t)
            }
        });
        assert_eq!(run(size, &two).found, kills_at(2, 10.0), "{size:?}");

        let one = quarter(9.0, 16.0, |t| {
            if within(t, 10.0, 10.25) {
                Sample::level(2)
            } else {
                empty(t)
            }
        });
        assert!(run(size, &one).found.is_empty(), "{size:?}");

        let apart = quarter(9.0, 16.0, |t| {
            if within(t, 10.0, 10.25) || within(t, 11.75, 12.0) {
                Sample::level(2)
            } else {
                empty(t)
            }
        });
        assert!(run(size, &apart).found.is_empty(), "{size:?}");
        // Also with a line of no level between them: the 2 samples are 1.75 s apart.
        let between = quarter(9.0, 16.0, |t| {
            if within(t, 10.0, 10.25) || within(t, 11.75, 12.0) {
                Sample::level(2)
            } else if within(t, 10.25, 11.75) {
                Sample::notice(line(134, 283, 2))
            } else {
                empty(t)
            }
        });
        assert!(run(size, &between).found.is_empty(), "{size:?}");
    }
}

/// Test 2: level 2, then level 3: 2 `Kill` at the first sample of the moment, then 1 `Kill` at
/// the first of the 2 samples of level 3. Each level 2 to 6 gives its count. A line with a width
/// between 2 levels gives none.
#[test]
fn a_higher_level_gives_1_kill_for_each_new_level() {
    let samples = quarter(9.0, 16.0, |t| {
        if within(t, 10.0, 10.75) {
            Sample::level(2)
        } else if within(t, 10.75, 12.0) {
            Sample::level(3)
        } else {
            empty(t)
        }
    });
    let mut detector = OverwatchDetector::default();
    let out = run_on(&mut detector, P1080, &samples);
    let mut want = kills_at(2, 10.0);
    want.push((Kill, 10.75));
    assert_eq!(out.found, want);

    for level in 2..=6u8 {
        let samples = quarter(9.0, 16.0, |t| {
            if within(t, 10.0, 11.0) {
                Sample::level(level)
            } else {
                empty(t)
            }
        });
        assert_eq!(
            run(P1080, &samples).found,
            kills_at(usize::from(level), 10.0),
            "level {level}"
        );
    }

    let between = quarter(9.0, 16.0, |t| {
        if within(t, 10.0, 12.0) {
            Sample::notice(line(134, 283, 2))
        } else {
            empty(t)
        }
    });
    assert!(run(P1080, &between).found.is_empty());
}

/// Test 2, with the numbers of each kill: the level, the kill number, the delay, the group.
#[test]
fn a_kill_has_the_numbers_of_its_line() {
    let mut detector = OverwatchDetector::default();
    let mut found = Vec::new();
    for (t, sample) in quarter(9.0, 12.0, |t| {
        if within(t, 10.0, 10.75) {
            Sample::level(2)
        } else if within(t, 10.75, 11.5) {
            Sample::level(3)
        } else {
            empty(t)
        }
    }) {
        let (notice, band) = sample.pictures(P1080);
        let at = secs(t);
        detector
            .sample(&notice.picture(at), &band.picture(at))
            .unwrap();
        found.extend_from_slice(detector.evidence());
    }
    let numbers: Vec<(u8, u8, u8, f64, u32, i32, i32)> = found
        .iter()
        .map(|e| match e {
            Evidence::MultiKill(m) => (
                m.level,
                m.kill,
                m.kills,
                m.delay.as_secs_f64(),
                m.width,
                m.left,
                m.right,
            ),
            other => panic!("{other:?}"),
        })
        .collect();
    let (l2, r2) = line_ends(2);
    let (l3, r3) = line_ends(3);
    assert_eq!(
        numbers,
        [
            (2, 1, 2, 0.25, (r2 - l2 + 1) as u32, l2, r2),
            (2, 2, 2, 0.25, (r2 - l2 + 1) as u32, l2, r2),
            (3, 1, 1, 1.0, (r3 - l3 + 1) as u32, l3, r3),
        ]
    );
    let Evidence::MultiKill(first) = found[0] else {
        unreachable!()
    };
    assert_eq!(first.letter_lines, 25);
    assert_eq!(first.step, 0.0);
    assert!((0.18..=0.60).contains(&first.strokes), "{first}");
    let totals = detector.totals();
    assert_eq!(
        (
            totals.moments,
            totals.multi_kills,
            totals.kills,
            totals.deaths
        ),
        (1, 2, 3, 0)
    );
    assert_eq!(totals.level_samples, 6);
    assert_eq!(totals.samples, 12);
}

/// Test 3: 2 samples of a lower level after a higher level are a new moment with its own kills,
/// from the first of the 2 samples.
#[test]
fn a_lower_level_is_a_new_moment() {
    let samples = quarter(9.0, 16.0, |t| {
        if within(t, 10.0, 10.5) {
            Sample::level(3)
        } else if within(t, 10.5, 11.0) {
            Sample::level(2)
        } else {
            empty(t)
        }
    });
    let mut want = kills_at(3, 10.0);
    want.extend(kills_at(2, 10.5));
    let mut detector = OverwatchDetector::default();
    assert_eq!(run_on(&mut detector, P1080, &samples).found, want);
    assert_eq!(detector.totals().moments, 2);
}

/// Test 4: a moment whose first known level comes more than 3.0 s after its first sample gives
/// no kill and 1 stopped sign `M too late`.
#[test]
fn a_first_level_after_3_s_is_too_late() {
    let samples = quarter(9.0, 18.0, |t| {
        if within(t, 10.0, 13.25) {
            Sample::notice(line(134, 283, 2))
        } else if within(t, 13.25, 14.0) {
            Sample::level(2)
        } else {
            empty(t)
        }
    });
    let out = run(P1080, &samples);
    assert!(out.found.is_empty(), "{:?}", out.found);
    assert_eq!(out.stopped, [(StopKind::MultiKillTooLate, 2, 13.5)]);

    // 3.0 s after its first sample is in time.
    let samples = quarter(9.0, 18.0, |t| {
        if within(t, 10.0, 12.75) {
            Sample::notice(line(134, 283, 2))
        } else if within(t, 12.75, 13.5) {
            Sample::level(2)
        } else {
            empty(t)
        }
    });
    assert_eq!(run(P1080, &samples).found, kills_at(2, 10.0));
}

/// Tests 5 and 9: a line while the band shows its edge gives no kill and 1 stopped sign `M in a
/// view`. A line that starts 4.0 s or less after the last sample of a view: none. A line that
/// starts later: its kills. At 1080p and 1440p.
#[test]
fn no_kill_in_a_view_or_4_s_after_it() {
    for size in [P1080, P1440] {
        // The view from 10.0 s to 12.0 s: its last sample is at 11.75 s.
        let view = |t: f64, line_from: f64| {
            let s = if within(t, 10.5, 11.0) || within(t, line_from, line_from + 0.75) {
                Sample::level(2)
            } else {
                empty(t)
            };
            if within(t, 10.0, 12.0) { s.view() } else { s }
        };
        let out = run(size, &quarter(9.0, 22.0, |t| view(t, 15.75)));
        assert!(out.found.is_empty(), "{size:?}: {:?}", out.found);
        assert_eq!(
            out.stopped,
            [
                (StopKind::MultiKillInView, 2, 10.75),
                (StopKind::MultiKillInView, 2, 16.0)
            ],
            "{size:?}"
        );
        let out = run(size, &quarter(9.0, 22.0, |t| view(t, 16.0)));
        assert_eq!(out.found, kills_at(2, 16.0), "{size:?}");
        assert_eq!(
            out.stopped,
            [(StopKind::MultiKillInView, 2, 10.75)],
            "{size:?}"
        );
    }
}

/// Tests 6 and 9: a death box gives 1 `Death` at its first sample, and still 1 when it shows
/// for 3 s. A second box 5 s later: none; 6.5 s later: 1 more. A grey box with no text: none. A
/// death box 4.0 s or less after a view: none, and 1 stopped sign `D in a view`. 1 sample with
/// the edge alone does not stop a death. At 1080p and 1440p.
#[test]
fn a_death_box_gives_1_death() {
    for size in [P1080, P1440] {
        let boxes = |second: f64| {
            quarter(9.0, second + 4.0, move |t| {
                if within(t, 10.0, 13.0) || within(t, second, second + 1.0) {
                    Sample::notice(death_box())
                } else {
                    empty(t)
                }
            })
        };
        let out = run(size, &boxes(15.0));
        assert_eq!(out.found, [(Death, 10.0)], "{size:?}");
        let out = run(size, &boxes(16.5));
        assert_eq!(out.found, [(Death, 10.0), (Death, 16.5)], "{size:?}");

        let grey = quarter(9.0, 14.0, |t| {
            if within(t, 10.0, 13.0) {
                Sample::notice(grey_box())
            } else {
                empty(t)
            }
        });
        assert!(run(size, &grey).found.is_empty(), "{size:?}");

        // A view from 20.0 s to 20.5 s: its last sample is at 20.25 s.
        let after_view = |from: f64| {
            quarter(19.0, from + 2.0, move |t| {
                let s = if within(t, from, from + 1.0) {
                    Sample::notice(death_box())
                } else {
                    empty(t)
                };
                if within(t, 20.0, 20.5) { s.view() } else { s }
            })
        };
        let out = run(size, &after_view(24.25));
        assert!(out.found.is_empty(), "{size:?}");
        assert_eq!(out.stopped, [(StopKind::DeathInView, 0, 24.25)], "{size:?}");
        let out = run(size, &after_view(24.5));
        assert_eq!(out.found, [(Death, 24.5)], "{size:?}");

        // 1 sample with the edge, and the box in the same sample and the next one.
        let single = quarter(29.0, 33.0, |t| {
            let s = if within(t, 30.0, 31.0) {
                Sample::notice(death_box())
            } else {
                empty(t)
            };
            if within(t, 30.0, 30.25) { s.view() } else { s }
        });
        let out = run(size, &single);
        assert_eq!(out.found, [(Death, 30.0)], "{size:?}");
    }
}

/// Test 6, with the numbers of a death.
#[test]
fn a_death_has_the_numbers_of_its_box() {
    let mut detector = OverwatchDetector::default();
    let (notice, band) = Sample::notice(death_box()).pictures(P1080);
    let found = detector
        .sample(&notice.picture(secs(1.0)), &band.picture(secs(1.0)))
        .unwrap();
    assert_eq!(found.len(), 1);
    let [Evidence::Death(death)] = detector.evidence() else {
        panic!("{:?}", detector.evidence());
    };
    assert_eq!((death.width, death.groups), (300, 8));
    assert!((death.text - 0.096).abs() < 1e-6, "{death}");
    assert_eq!(detector.totals().deaths, 1);
}

/// Test 7: a light pill with dark text at the place of the line gives no kill (and with no pill
/// test it reads as a line of level 3). A line with strokes left of its group gives no kill.
#[test]
fn a_pill_and_strokes_left_of_the_group_give_no_kill() {
    let pills = quarter(9.0, 14.0, |t| {
        if within(t, 10.0, 12.0) {
            Sample::notice(pill())
        } else {
            empty(t)
        }
    });
    assert!(run(P1080, &pills).found.is_empty());
    let no_pill_test = OverwatchRule {
        line_pill: (1.0, 1.0),
        ..OverwatchRule::default()
    };
    let out = run_on(&mut OverwatchDetector::new(no_pill_test), P1080, &pills);
    assert_eq!(out.found, kills_at(3, 10.0));

    let (left, _) = line_ends(2);
    let side = quarter(9.0, 14.0, |t| {
        if within(t, 10.0, 12.0) {
            let mut fills = level_line(2);
            fills.extend(side_strokes(left));
            Sample::notice(fills)
        } else {
            empty(t)
        }
    });
    assert!(run(P1080, &side).found.is_empty());
}

/// `complete_before` waits for the first sample of a moment that can still give its first
/// level, and for the last sample with a level that the next sample can make known.
#[test]
fn complete_before_waits_for_an_open_moment() {
    let mut detector = OverwatchDetector::default();
    assert_eq!(detector.complete_before(), Ticks(i64::MIN));
    let mut step = |t: f64, sample: Sample| {
        let (notice, band) = sample.pictures(P1080);
        detector
            .sample(&notice.picture(secs(t)), &band.picture(secs(t)))
            .unwrap();
        detector.complete_before()
    };
    assert_eq!(step(9.0, Sample::default()), secs(9.0) + Ticks(1));
    // A line with no level opens a moment at 10.0 s.
    assert_eq!(step(10.0, Sample::notice(line(134, 283, 2))), secs(10.0));
    assert_eq!(step(10.25, Sample::level(2)), secs(10.0));
    // Level 2 is known: the last sample of level 2 can pair with a next one (a lower level of
    // a new moment would take its time).
    assert_eq!(step(10.5, Sample::level(2)), secs(10.5));
    assert_eq!(step(11.5, Sample::default()), secs(10.5));
    // 1.5 s after the last sample with a level, nothing waits.
    assert_eq!(step(12.0, Sample::default()), secs(12.0) + Ticks(1));
}

/// The pictures of the property test.
fn property_samples() -> Vec<Sample> {
    vec![
        Sample::default(),
        Sample::level(2),
        Sample::level(3),
        Sample::level(5),
        Sample::notice(line(134, 283, 2)),
        Sample::notice(death_box()),
        Sample::level(2).view(),
        Sample::default().view(),
        Sample::notice(pill()),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// Test 8: each highlight of `sample` has a time that is not before the value of
    /// `complete_before` after the call before it, and `complete_before` is never more than
    /// 3.0 s before the last sample.
    #[test]
    fn no_highlight_comes_before_complete_before(
        steps in proptest::collection::vec((0usize..9, prop::sample::select(vec![1i64, 1, 1, 2, 3, 6])), 1..60)
    ) {
        let samples = property_samples();
        let pictures: Vec<(PartCanvas, PartCanvas)> =
            samples.iter().map(|s| s.pictures(P1080)).collect();
        let mut detector = OverwatchDetector::default();
        let mut at = Ticks::from_secs(1);
        for (index, gap) in steps {
            let before = detector.complete_before();
            let (notice, band) = &pictures[index];
            let out = detector.sample(&notice.picture(at), &band.picture(at)).unwrap();
            for h in &out {
                prop_assert!(h.at >= before, "{:?} before {:?}", h.at, before);
            }
            prop_assert!(at - detector.complete_before() <= Ticks::from_secs(3));
            at = at + Ticks::from_millis(250 * gap);
        }
    }
}

/// Test 10: a picture that the detector cannot read gives an error, and the detector keeps its
/// state: the level of the samples before and after it is known.
#[test]
fn a_bad_picture_is_an_error_and_the_state_stays() {
    let mut detector = OverwatchDetector::default();
    let (notice, band) = Sample::level(2).pictures(P1080);
    assert!(
        detector
            .sample(&notice.picture(secs(10.0)), &band.picture(secs(10.0)))
            .unwrap()
            .is_empty()
    );
    let short = FeedPicture {
        bgra: &notice.bgra()[..100],
        ..notice.picture(secs(10.1))
    };
    assert_eq!(
        detector.sample(&short, &band.picture(secs(10.1))),
        Err(PictureError::Buffer)
    );
    assert_eq!(
        detector.sample(&notice.picture(secs(10.15)), &band.picture(secs(10.2))),
        Err(PictureError::Parts)
    );
    assert_eq!(
        detector.sample(&notice.picture(secs(10.0)), &band.picture(secs(10.0))),
        Err(PictureError::Time)
    );
    let found = detector
        .sample(&notice.picture(secs(10.25)), &band.picture(secs(10.25)))
        .unwrap();
    assert_eq!(found.len(), 2);
    assert!(found.iter().all(|h| h.at == secs(10.0)));

    // A reset forgets the moment and the totals.
    detector.reset();
    assert_eq!(detector.totals().samples, 0);
    assert_eq!(detector.complete_before(), Ticks(i64::MIN));
}

/// Test 10: a rule with other numbers never panics, also with pictures of other sizes.
#[test]
fn a_rule_with_other_numbers_never_panics() {
    let base = OverwatchRule::default();
    let rules = [
        OverwatchRule {
            notice_size: (10, 10),
            band_size: (3, 2),
            ..base.clone()
        },
        OverwatchRule {
            centre: 1000,
            line_rows: (190, 400),
            line_cols: (400, 10),
            line_text: (0, 300),
            line_stars: (300, 0),
            band_rows: (0, 100),
            step_up: 0,
            ..base.clone()
        },
        OverwatchRule {
            line_kernel: 0,
            line_gap: 0,
            line_seed: 0,
            gap: 500,
            box_h: (0, 1000),
            box_pad: (0, 0),
            death_w: (0, 0),
            fill: 0.0,
            death_text: (0.0, 1.0),
            death_runs: 0,
            band_min: 0,
            ..base.clone()
        },
        OverwatchRule {
            moment_pair: Ticks::ZERO,
            moment_start: Ticks::ZERO,
            moment_gap: Ticks::ZERO,
            moment_within: Ticks::ZERO,
            box_life: Ticks::ZERO,
            box_grace: Ticks::ZERO,
            death_again: Ticks::ZERO,
            view_samples: 0,
            view_hold: Ticks::ZERO,
            ..base
        },
    ];
    let samples = property_samples();
    for rule in rules {
        let mut detector = OverwatchDetector::new(rule);
        for (i, sample) in samples.iter().enumerate() {
            for (j, size) in [P1080, P1440, ((7, 3), (2, 9))].into_iter().enumerate() {
                let (notice, band) = sample.pictures(size);
                let at = secs((i * 3 + j) as f64 * 0.25);
                let _ = detector.sample(&notice.picture(at), &band.picture(at));
            }
        }
    }
}

/// The rounding of the reference (`round(x, 3)` of Python): the binary value of the share
/// decides, a tie goes to the even thousandth.
#[test]
fn shares_round_as_python_rounds() {
    assert_eq!(milli(0.0), 0);
    assert_eq!(milli(0.9), 900);
    assert_eq!(milli(486.0 / 540.0), 900);
    assert_eq!(milli(485.0 / 540.0), 898);
    // Exact ties of the binary value: round(0.0625, 3) == 0.062, round(0.1875, 3) == 0.188.
    assert_eq!(milli(0.0625), 62);
    assert_eq!(milli(0.1875), 188);
    // 0.1805 is not exact: its double is 0.18049999999999999...: round(0.1805, 3) == 0.18.
    assert_eq!(milli(0.1805), 180);
    // 2.675 is 2.67499999999999982236431605997495353221893310546875.
    assert_eq!(milli(2.675), 2675);
    assert_eq!(milli(1.0), 1000);
}

/// Test 22: one sample of the 2 parts at the sizes of a 2560 x 1440 frame, with a line of level
/// 3 and a death box, takes 1 ms or less (the lower quartile of 200 samples, a release build).
/// The pictures have noise in each pixel, so that no 2 neighbours are the same. It prints the
/// median and the time at 1920 x 1080 (no scale). Measured at WP-AC19 (means of 300 samples at
/// 1440p): the scale of the notice part 0.40 ms, the scale of the band part 0.13 ms, the
/// death boxes 0.05 ms, the line 0.15 ms, the view test 0.05 ms. Run:
/// `scripts\low.cmd cargo test -p fn8-highlights --release -- --ignored cost_`.
#[test]
#[ignore = "cost: a release build on this PC"]
fn cost_one_sample_of_the_2_parts_at_1440p_is_1_ms_or_less() {
    if cfg!(debug_assertions) {
        panic!("run the cost test with --release");
    }
    let measure = |size: ((u32, u32), (u32, u32))| {
        let mut state = 0x9e37_79b9u32;
        let mut noise = |canvas: &PartCanvas| {
            let mut bgra = canvas.bgra().to_vec();
            for v in &mut bgra {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                *v = v.saturating_add((state % 9) as u8).saturating_sub(4);
            }
            bgra
        };
        let mut fills = level_line(3);
        fills.extend(death_box());
        let pictures: Vec<(Vec<u8>, Vec<u8>)> = (0..4)
            .map(|_| {
                let (notice, band) = Sample::notice(fills.clone()).pictures(size);
                (noise(&notice), noise(&band))
            })
            .collect();
        let ((nw, nh), (bw, bh)) = size;
        let mut detector = OverwatchDetector::default();
        let mut times = Vec::with_capacity(200);
        let mut found = 0;
        for i in 0..220u32 {
            let (notice, band) = &pictures[(i / 7) as usize % pictures.len()];
            let at = secs(f64::from(i) * 0.25);
            let notice = FeedPicture {
                bgra: notice,
                width: nw,
                height: nh,
                stride: nw as usize * 4,
                at,
            };
            let band = FeedPicture {
                bgra: band,
                width: bw,
                height: bh,
                stride: bw as usize * 4,
                at,
            };
            let start = Instant::now();
            let out = detector.sample(&notice, &band).unwrap();
            let took = start.elapsed();
            found += out.len();
            std::hint::black_box(out);
            if i >= 20 {
                times.push(took.as_secs_f64() * 1000.0);
            }
        }
        times.sort_by(f64::total_cmp);
        (
            times[times.len() / 4],
            times[times.len() / 2],
            times[0],
            found,
        )
    };
    let (q1440, m1440, f1440, found) = measure(P1440);
    let (q1080, m1080, f1080, _) = measure(P1080);
    println!(
        "one sample of the 2 parts at 1440p (564x264 and 719x65): lower quartile {q1440:.3} ms, median {m1440:.3} ms, fastest {f1440:.3} ms, {found} highlights; at 1080p (422x198 and 540x49): lower quartile {q1080:.3} ms, median {m1080:.3} ms, fastest {f1080:.3} ms"
    );
    assert!(found > 0, "the detector found the line and the box");
    assert!(
        q1440 <= 1.0,
        "the lower quartile {q1440:.3} ms is over the limit of 1 ms (median {m1440:.3} ms)"
    );
}
