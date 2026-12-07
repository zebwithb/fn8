//! Tests of the detector on pictures that the code draws: the rows of the kill feed, a flash, a
//! yellow background, black bars, late and missing samples, other sizes, and the cost.

use std::time::Instant;

use fn8_types::Ticks;
use fn8_types::highlight::HighlightKind::{self, Death, Kill};

use crate::{FEED_REGION, FeedPicture, Highlight, KillFeedDetector, PictureError, SAMPLE_INTERVAL};

/// BGR colours.
const DARK_ROW: [u8; 3] = [40, 36, 34];
const PALE_YELLOW: [u8; 3] = [140, 230, 240];
const ALLY: [u8; 3] = [180, 200, 40];
const ENEMY: [u8; 3] = [60, 60, 220];
const WHITE: [u8; 3] = [255, 255, 255];
const PORTRAIT: [u8; 3] = [90, 110, 130];
const SAND: [u8; 3] = [120, 200, 225];

/// A picture of the region, drawn in the coordinates of the picture of the rule (410x252) and
/// scaled to its own size.
struct Canvas {
    width: u32,
    height: u32,
    bgra: Vec<u8>,
}

impl Canvas {
    fn new(width: u32, height: u32, background: [u8; 3]) -> Self {
        let mut canvas = Canvas {
            width,
            height,
            bgra: vec![255; (width * height * 4) as usize],
        };
        canvas.fill(0, 0, 410, 252, background);
        canvas
    }

    fn rule_size(background: [u8; 3]) -> Self {
        Self::new(410, 252, background)
    }

    /// Fills the rectangle from (x0, y0) to (x1, y1) of the 410x252 grid.
    fn fill(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, colour: [u8; 3]) {
        let sx = f64::from(self.width) / 410.0;
        let sy = f64::from(self.height) / 252.0;
        let px = |v: i32, s: f64, max: u32| {
            ((f64::from(v) * s).round() as i64).clamp(0, i64::from(max)) as usize
        };
        let (x0, x1) = (px(x0, sx, self.width), px(x1, sx, self.width));
        let (y0, y1) = (px(y0, sy, self.height), px(y1, sy, self.height));
        for y in y0..y1 {
            for x in x0..x1 {
                let i = (y * self.width as usize + x) * 4;
                self.bgra[i..i + 3].copy_from_slice(&colour);
            }
        }
    }

    /// A hollow box with lines of 2 pixels and a portrait inside.
    fn own_mark(&mut self, x: i32, y: i32, frame: [u8; 3]) {
        self.fill(x, y, x + 38, y + 24, frame);
        self.fill(x + 2, y + 2, x + 36, y + 22, PORTRAIT);
    }

    /// The top of row place `slot` (row top y 0.085 + 0.0375 k of the frame).
    fn top(slot: i32) -> i32 {
        11 + 27 * slot
    }

    /// A row in which the player killed an enemy: the own mark at x 0.80 of the frame, ally
    /// colour right of it, the enemy half of the row at the right.
    fn own_kill_row(&mut self, slot: i32) {
        let y = Self::top(slot);
        self.fill(120, y, 410, y + 24, DARK_ROW);
        self.own_mark(135, y, PALE_YELLOW);
        self.fill(175, y, 260, y + 24, ALLY);
        self.fill(300, y, 410, y + 24, ENEMY);
        self.fill(370, y + 2, 406, y + 22, PORTRAIT);
    }

    /// A row in which an enemy killed the player: the own mark at x 0.97 of the frame, ally
    /// colour left of it.
    fn own_death_row(&mut self, slot: i32) {
        let y = Self::top(slot);
        self.fill(120, y, 410, y + 24, DARK_ROW);
        self.fill(120, y, 200, y + 24, ENEMY);
        self.fill(240, y, 352, y + 24, ALLY);
        self.own_mark(352, y, PALE_YELLOW);
    }

    /// A row of other players: white and red portrait frames, no own mark.
    fn other_row(&mut self, slot: i32) {
        let y = Self::top(slot);
        self.fill(120, y, 410, y + 24, DARK_ROW);
        self.own_mark(135, y, WHITE);
        self.fill(175, y, 260, y + 24, ALLY);
        self.fill(300, y, 410, y + 24, ENEMY);
        self.own_mark(352, y, ENEMY);
    }

    fn picture(&self, at: f64) -> FeedPicture<'_> {
        FeedPicture {
            bgra: &self.bgra,
            width: self.width,
            height: self.height,
            stride: self.width as usize * 4,
            at: secs(at),
        }
    }
}

fn secs(s: f64) -> Ticks {
    Ticks((s * Ticks::PER_SECOND as f64).round() as i64)
}

/// Runs the detector over (time, picture) samples, and gives (kind, time in seconds) of each
/// highlight.
fn detect(samples: &[(f64, &Canvas)]) -> Vec<(HighlightKind, f64)> {
    let mut detector = KillFeedDetector::default();
    let mut found = Vec::new();
    for &(at, canvas) in samples {
        let out = detector
            .sample(&canvas.picture(at))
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
    let mut feed = Canvas::rule_size(PORTRAIT);
    feed.own_kill_row(0);
    let empty = Canvas::rule_size(PORTRAIT);
    let mut samples = steady(&empty, 0.0, 4);
    samples.extend(steady(&feed, 2.0, 10));
    assert_eq!(detect(&samples), [(Kill, 2.0)]);
}

#[test]
fn an_own_death_row_gives_one_death() {
    let mut feed = Canvas::rule_size(PORTRAIT);
    feed.own_death_row(2);
    assert_eq!(detect(&steady(&feed, 1.0, 10)), [(Death, 1.0)]);
}

#[test]
fn a_row_of_other_players_gives_no_highlight() {
    let mut feed = Canvas::rule_size(PORTRAIT);
    for slot in 0..6 {
        feed.other_row(slot);
    }
    assert_eq!(detect(&steady(&feed, 0.0, 20)), []);
}

#[test]
fn two_new_rows_in_one_sample_give_two_highlights() {
    let mut two_kills = Canvas::rule_size(PORTRAIT);
    two_kills.own_kill_row(0);
    two_kills.own_kill_row(1);
    assert_eq!(
        detect(&steady(&two_kills, 0.0, 6)),
        [(Kill, 0.0), (Kill, 0.0)]
    );

    let mut kill_and_death = Canvas::rule_size(PORTRAIT);
    kill_and_death.other_row(0);
    kill_and_death.own_kill_row(1);
    kill_and_death.own_death_row(2);
    assert_eq!(
        detect(&steady(&kill_and_death, 0.0, 6)),
        [(Kill, 0.0), (Death, 0.0)]
    );
}

#[test]
fn a_row_that_moves_up_stays_one_row() {
    // Kill row in place 1 below a row of other players. The older row leaves the feed, and the
    // kill row moves up to place 0.
    let mut before = Canvas::rule_size(PORTRAIT);
    before.other_row(0);
    before.own_kill_row(1);
    let mut after = Canvas::rule_size(PORTRAIT);
    after.own_kill_row(0);
    let mut samples = steady(&before, 0.0, 4);
    samples.extend(steady(&after, 2.0, 8));
    assert_eq!(detect(&samples), [(Kill, 0.0)]);
}

#[test]
fn a_flash_of_1_s_does_not_split_a_row() {
    let mut feed = Canvas::rule_size(PORTRAIT);
    feed.own_kill_row(0);
    let flash = Canvas::rule_size(WHITE);
    // Seen at 0.0 and 0.5, a white flash at 1.0 and 1.5, seen again from 2.0.
    let mut samples = steady(&feed, 0.0, 2);
    samples.extend(steady(&flash, 1.0, 2));
    samples.extend(steady(&feed, 2.0, 6));
    assert_eq!(detect(&samples), [(Kill, 0.0)]);
    // A flash after the event gives no second event either.
    let mut samples = steady(&feed, 0.0, 4);
    samples.extend(steady(&flash, 2.0, 2));
    samples.extend(steady(&feed, 3.0, 6));
    assert_eq!(detect(&samples), [(Kill, 0.0)]);
}

#[test]
fn a_yellow_background_gives_no_box() {
    let sand = Canvas::rule_size(SAND);
    assert_eq!(detect(&steady(&sand, 0.0, 20)), []);
    let mut feed = Canvas::rule_size(SAND);
    feed.own_kill_row(1);
    assert_eq!(detect(&steady(&feed, 0.0, 10)), [(Kill, 0.0)]);
}

#[test]
fn a_late_or_missing_sample_uses_the_capture_times() {
    let mut feed = Canvas::rule_size(PORTRAIT);
    feed.own_kill_row(0);
    // Late: the third sample arrives at 1.3 s instead of 1.0 s.
    assert_eq!(
        detect(&[(0.0, &feed), (0.5, &feed), (1.3, &feed), (1.8, &feed)]),
        [(Kill, 0.0)]
    );
    // Missing: no sample at 0.5 s.
    assert_eq!(
        detect(&[(0.0, &feed), (1.0, &feed), (1.5, &feed)]),
        [(Kill, 0.0)]
    );
    // No sample for 2 s (more than the grace time): the rule drops a row only at a sample that
    // does not see it, so the row stays.
    assert_eq!(
        detect(&[(0.0, &feed), (2.0, &feed), (2.5, &feed)]),
        [(Kill, 0.0)]
    );
    // Samples that do not see the row for 2 s before it is confirmed: the row starts again.
    let flash = Canvas::rule_size(WHITE);
    let mut samples = steady(&feed, 0.0, 2);
    samples.extend(steady(&flash, 1.0, 4));
    samples.extend(steady(&feed, 3.0, 4));
    assert_eq!(detect(&samples), [(Kill, 3.0)]);
}

#[test]
fn other_capture_sizes_find_the_same_rows() {
    for (w, h) in [(614, 378), (819, 504), (512, 315)] {
        let mut feed = Canvas::new(w, h, PORTRAIT);
        feed.own_kill_row(1);
        feed.own_death_row(3);
        assert_eq!(
            detect(&steady(&feed, 0.0, 6)),
            [(Kill, 0.0), (Death, 0.0)],
            "{w}x{h}"
        );
    }
}

#[test]
fn complete_before_waits_for_a_row_that_is_not_confirmed() {
    let mut feed = Canvas::rule_size(PORTRAIT);
    feed.own_kill_row(0);
    let mut detector = KillFeedDetector::default();
    assert_eq!(detector.complete_before(), Ticks(i64::MIN));
    detector.sample(&feed.picture(1.0)).unwrap();
    detector.sample(&feed.picture(1.5)).unwrap();
    assert_eq!(detector.complete_before(), secs(1.0));
    let out = detector.sample(&feed.picture(2.0)).unwrap();
    assert_eq!(
        out,
        [Highlight {
            kind: Kill,
            at: secs(1.0)
        }]
    );
    assert_eq!(detector.complete_before(), secs(2.0) + Ticks(1));
}

#[test]
fn reset_forgets_the_rows_and_a_bad_picture_is_an_error() {
    let mut feed = Canvas::rule_size(PORTRAIT);
    feed.own_kill_row(0);
    let mut detector = KillFeedDetector::default();
    let mut count = 0;
    for i in 0..6 {
        count += detector
            .sample(&feed.picture(f64::from(i) * 0.5))
            .unwrap()
            .len();
    }
    assert_eq!(detector.sample(&feed.picture(2.5)), Err(PictureError::Time));
    detector.reset();
    for i in 0..6 {
        count += detector
            .sample(&feed.picture(10.0 + f64::from(i) * 0.5))
            .unwrap()
            .len();
    }
    assert_eq!(count, 2);
    let short = FeedPicture {
        bgra: &feed.bgra[..100],
        ..feed.picture(20.0)
    };
    assert_eq!(detector.sample(&short), Err(PictureError::Buffer));
}

/// A 4:3 game in a 16:9 capture: the right 5% of the frame is black. The left part of the region
/// moves (a new pattern in each sample).
fn pillarbox(seed: u32) -> Canvas {
    let mut canvas = Canvas::rule_size(PORTRAIT);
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
        detector.sample(&frame.picture(at)).unwrap();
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
        detector.sample(&frame.picture(i as f64)).unwrap();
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
        detector.sample(&still.picture(f64::from(i) * 0.5)).unwrap();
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
        detector.sample(&frame.picture(i as f64 * 0.5)).unwrap();
        assert!(!detector.no_detection());
    }
}

/// WP-AC3 limit: the time for one sample of 819x504 (the region at 1440p) is 2 ms or less as the
/// median of 200 samples. The pictures have rows on a bright background with noise in each
/// pixel, so that most pixels take the long path of the yellow test and no 2 neighbours are the
/// same. Run: `scripts\low.cmd cargo test -p fn8-highlights --release -- --ignored cost_`.
#[test]
#[ignore = "cost: a release build on this PC"]
fn cost_one_sample_of_819x504_is_2_ms_or_less() {
    if cfg!(debug_assertions) {
        panic!("run the cost test with --release");
    }
    let mut pictures = Vec::new();
    let mut state = 0x9e37_79b9u32;
    for seed in 0..4u32 {
        let mut canvas = Canvas::new(819, 504, SAND);
        canvas.other_row(0);
        canvas.own_kill_row(1 + (seed % 2) as i32);
        canvas.own_death_row(4);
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
        let picture = canvas.picture(f64::from(i) * SAMPLE_INTERVAL.as_secs_f64());
        let start = Instant::now();
        let out = detector.sample(&picture).unwrap();
        let took = start.elapsed();
        std::hint::black_box(out);
        if i >= 20 {
            times.push(took.as_secs_f64() * 1000.0);
        }
    }
    times.sort_by(f64::total_cmp);
    let median = times[times.len() / 2];
    println!(
        "one sample of 819x504: median {median:.3} ms, fastest {:.3} ms, slowest {:.3} ms, {} samples",
        times[0],
        times[times.len() - 1],
        times.len()
    );
    assert!(
        median <= 2.0,
        "median {median:.3} ms is over the limit of 2 ms"
    );
}
