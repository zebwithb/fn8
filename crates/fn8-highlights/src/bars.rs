//! The black bar tests of "No detection".
//!
//! Test B (research document, section 5): black bars at the sides. A 4:3 game in a 16:9 capture
//! has black bars at the left and at the right. The kill feed region holds the right edge of the
//! frame, so the test reads the right 5% of the frame inside the region picture, and the motion
//! in the part of the region left of it. It reads the rows that the kill feed rule reads (y 0.07
//! to 0.31 of the frame with the measured numbers). The columns come from the place of the
//! region in the frame (WP-AC21: the place `fill` of a 4:3 or 16:10 frame is wider than the
//! 16:9 region).
//!
//! The bar test above and below (WP-AC21, `docs/research/auto-clip-shapes.md` section 9, point
//! 2): a 16:9 picture in a 4:3 or a 16:10 frame (the setting `Letterbox`) has black bars above
//! and below it, and the parts are then not at their place. The recorder reads 2 strips of the
//! whole width in the rows above y = (H - W x 9/16) / 2 and in the same rows at the bottom
//! ([`crate::Place::strips`]). The test fires when both strips are black and flat while the
//! first part moves, with the window, the share and the minimum span of test B.

use std::collections::VecDeque;

use fn8_types::Ticks;

use crate::picture::FeedPicture;
use crate::region::FEED_REGION;

/// The numbers of the black bar tests. The defaults are the numbers of the measured test B, on
/// the region picture instead of a 480x270 picture of the whole frame. The bar test above and
/// below uses the same numbers, except `bar_from_x` and `motion_to_x`.
#[derive(Clone, Debug, PartialEq)]
pub struct BlackBarRule {
    /// The left edge of the bar, as a fraction of the frame width (the right 5%). Default 0.95.
    pub bar_from_x: f64,
    /// The right edge of the part that must move, as a fraction of the frame width. It starts at
    /// the left edge of the region (x 0.68 in a 16:9 frame). Default 0.85, left of the bar of a
    /// 4:3 picture (x 0.875).
    pub motion_to_x: f64,
    /// The bar is black: its mean luma (0 to 255) is below this value. Default 10.
    pub dark_luma: f64,
    /// The bar is flat: the standard deviation of its luma is below this value. Default 4.
    pub flat_luma: f64,
    /// The picture moves: the mean absolute change of luma since the last sample is above this
    /// value. Default 4.
    pub motion: f64,
    /// The time over which the test counts samples. Default 10 s.
    pub window: Ticks,
    /// The test fires when this share of the samples of the window has a black bar and motion.
    /// Default 0.8.
    pub share: f64,
    /// The test fires only after this time from the first sample after a reset (20 samples at 2
    /// each second span 9.5 s). Default 9.5 s.
    pub min_span: Ticks,
    /// The test fires only when the window holds this many samples or more (half of the 20
    /// samples of 10 s), so that a few samples after a long gap do not decide. Default 10.
    pub min_samples: usize,
}

impl Default for BlackBarRule {
    fn default() -> Self {
        Self {
            bar_from_x: 0.95,
            motion_to_x: 0.85,
            dark_luma: 10.0,
            flat_luma: 4.0,
            motion: 4.0,
            window: Ticks::from_secs(10),
            share: 0.8,
            min_span: Ticks::from_millis(9500),
            min_samples: 10,
        }
    }
}

/// The window of a bar test: the samples of the last [`BlackBarRule::window`], each with a
/// bar and motion or not.
#[derive(Debug, Default)]
struct HitWindow {
    /// The time of each sample of the window, and whether it had a black bar with motion.
    window: VecDeque<(Ticks, bool)>,
    /// The time of the first sample after a reset.
    since: Option<Ticks>,
    fires: bool,
}

impl HitWindow {
    fn push(&mut self, rule: &BlackBarRule, at: Ticks, hit: bool) {
        self.window.push_back((at, hit));
        while self
            .window
            .front()
            .is_some_and(|&(t, _)| at - t >= rule.window)
        {
            self.window.pop_front();
        }
        let since = *self.since.get_or_insert(at);
        let hits = self.window.iter().filter(|&&(_, hit)| hit).count();
        self.fires = at - since >= rule.min_span
            && self.window.len() >= rule.min_samples
            && hits as f64 >= rule.share * self.window.len() as f64;
    }

    fn reset(&mut self) {
        self.window.clear();
        self.since = None;
        self.fires = false;
    }
}

/// The mean absolute change between 2 lists of luma values of the same length (0 when the
/// lengths differ: the first sample, or a new size).
fn motion(previous: &[u8], current: &[u8]) -> f64 {
    if previous.len() != current.len() || current.is_empty() {
        return 0.0;
    }
    let change: u64 = previous
        .iter()
        .zip(current)
        .map(|(&a, &b)| u64::from(a.abs_diff(b)))
        .sum();
    change as f64 / current.len() as f64
}

/// The sum, the sum of squares and the count of luma values: black and flat when the mean is
/// below [`BlackBarRule::dark_luma`] and the standard deviation below
/// [`BlackBarRule::flat_luma`]. Integer sums: the same numbers as sums of floats (each value
/// is a whole number far below 2^53), at a lower cost.
#[derive(Clone, Copy, Debug, Default)]
struct LumaStats {
    sum: u64,
    squares: u64,
    count: u64,
}

impl LumaStats {
    fn add(&mut self, v: u8) {
        let v = u64::from(v);
        self.sum += v;
        self.squares += v * v;
        self.count += 1;
    }

    fn black(&self, rule: &BlackBarRule) -> bool {
        self.count > 0 && {
            let count = self.count as f64;
            let mean = self.sum as f64 / count;
            let std = (self.squares as f64 / count - mean * mean).max(0.0).sqrt();
            mean < rule.dark_luma && std < rule.flat_luma
        }
    }
}

/// The state of test B (black bars at the sides).
#[derive(Debug)]
pub(crate) struct BlackBars {
    rule: BlackBarRule,
    /// The left edge and the width of the region picture as fractions of the frame width.
    span: (f64, f64),
    /// The luma of the part that must move, in the last sample.
    previous: Vec<u8>,
    current: Vec<u8>,
    window: HitWindow,
}

/// The luma of a BGR pixel, as OpenCV `COLOR_BGR2GRAY` computes it for 8 bits.
fn luma(px: &[u8; 3]) -> u8 {
    ((u32::from(px[2]) * 4899 + u32::from(px[1]) * 9617 + u32::from(px[0]) * 1868 + 8192) >> 14)
        as u8
}

/// The luma of the BGR bytes of a BGRA pixel.
fn luma4(px: &[u8; 4]) -> u8 {
    luma(&[px[0], px[1], px[2]])
}

impl BlackBars {
    /// The test with the numbers of `rule`, for the 16:9 region ([`FEED_REGION`]).
    pub(crate) fn new(rule: BlackBarRule) -> Self {
        Self {
            rule,
            span: (FEED_REGION.x, FEED_REGION.width),
            previous: Vec::new(),
            current: Vec::new(),
            window: HitWindow::default(),
        }
    }

    /// The place of the region picture in the frame: its left edge and its width as
    /// fractions of the frame width. A new place resets the test.
    pub(crate) fn set_span(&mut self, left: f64, width: f64) {
        if self.span != (left, width) {
            self.span = (left, width);
            self.reset();
        }
    }

    /// Takes the top `rows` rows of the picture of the rule (BGR, `width` pixels wide) at time
    /// `at`.
    pub(crate) fn sample(&mut self, picture: &[u8], width: usize, rows: usize, at: Ticks) {
        let (left, span) = self.span;
        let column =
            |x: f64| (((x - left) / span * width as f64).round().max(0.0) as usize).min(width);
        let bar = column(self.rule.bar_from_x);
        let moving = column(self.rule.motion_to_x);

        let mut stats = LumaStats::default();
        self.current.clear();
        for y in 0..rows {
            let row = &picture[y * width * 3..][..width * 3];
            let (pixels, _) = row.as_chunks::<3>();
            for px in &pixels[bar..] {
                stats.add(luma(px));
            }
            self.current.extend(pixels[..moving].iter().map(luma));
        }
        let black = stats.black(&self.rule);
        let motion = motion(&self.previous, &self.current);
        std::mem::swap(&mut self.previous, &mut self.current);
        self.window
            .push(&self.rule, at, black && motion > self.rule.motion);
    }

    /// True if the last sample completed a window with black bars and motion.
    pub(crate) fn fires(&self) -> bool {
        self.window.fires
    }

    pub(crate) fn reset(&mut self) {
        self.previous.clear();
        self.window.reset();
    }
}

/// The step in pixels (in x and in y) between the pixels of the first part that the bar test
/// above and below compares for motion.
const MOTION_STEP: usize = 8;

/// The state of the bar test above and below the picture.
#[derive(Debug)]
pub(crate) struct EdgeBars {
    rule: BlackBarRule,
    /// The luma of each [`MOTION_STEP`]-th pixel of the first part, in the last sample.
    previous: Vec<u8>,
    current: Vec<u8>,
    window: HitWindow,
}

impl EdgeBars {
    pub(crate) fn new(rule: BlackBarRule) -> Self {
        Self {
            rule,
            previous: Vec::new(),
            current: Vec::new(),
            window: HitWindow::default(),
        }
    }

    /// Takes the strips above and below the picture and the picture of the first part of one
    /// sample (checked pictures) at time `at`.
    pub(crate) fn sample(&mut self, strips: &[FeedPicture], moving: &FeedPicture, at: Ticks) {
        let black = !strips.is_empty()
            && strips.iter().all(|strip| {
                let mut stats = LumaStats::default();
                for y in 0..strip.height as usize {
                    let row = &strip.bgra[y * strip.stride..][..strip.width as usize * 4];
                    let (pixels, _) = row.as_chunks::<4>();
                    for px in pixels {
                        stats.add(luma4(px));
                    }
                }
                stats.black(&self.rule)
            });
        self.current.clear();
        for y in (0..moving.height as usize).step_by(MOTION_STEP) {
            let row = &moving.bgra[y * moving.stride..][..moving.width as usize * 4];
            let (pixels, _) = row.as_chunks::<4>();
            self.current
                .extend(pixels.iter().step_by(MOTION_STEP).map(luma4));
        }
        let motion = motion(&self.previous, &self.current);
        std::mem::swap(&mut self.previous, &mut self.current);
        self.window
            .push(&self.rule, at, black && motion > self.rule.motion);
    }

    /// True if the last sample completed a window with black bars above and below the picture
    /// and motion in it.
    pub(crate) fn fires(&self) -> bool {
        self.window.fires
    }

    pub(crate) fn reset(&mut self) {
        self.previous.clear();
        self.window.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synthetic::Canvas;
    use crate::{GameDetector, GameWatch, KillFeedDetector, PixelRect, detector_for};

    fn secs(s: f64) -> Ticks {
        Ticks::from_millis((s * 1000.0).round() as i64)
    }

    /// A gray value of noise in blocks of 6 px, new for each `seed`.
    fn noise(x: u32, y: u32, seed: u32) -> u8 {
        let mut state = (x / 6).wrapping_mul(73_856_093)
            ^ (y / 6).wrapping_mul(19_349_663)
            ^ seed.wrapping_mul(83_492_791).wrapping_add(1);
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        (state % 200) as u8 + 30
    }

    /// Test B with the place `fill` of a 4:3 frame (1440x1080: x 0.573 to 1.00 of the frame):
    /// the bar is the right 5% of the frame, so it starts at column 362 of the 410 columns of
    /// the picture of the rule (the 16:9 region: column 346). A picture whose frame is black
    /// from x 0.95 and moves left of it fires with the span of the place, and not with the
    /// span of the 16:9 region (columns 346 to 362 move).
    #[test]
    fn test_b_takes_its_columns_from_the_place_fill() {
        let place = detector_for("VALORANT").unwrap().place(1440, 1080).unwrap();
        let (left, width) = place.span(0);
        let bar = ((0.95 - left) / width * 410.0).round() as i32;
        assert_eq!(bar, 362);
        let frames: Vec<Canvas> = (0..40u32)
            .map(|seed| {
                let mut canvas = Canvas::new(410, 252);
                for y in (0..252).step_by(6) {
                    for x in (0..bar).step_by(6) {
                        let v = noise(x as u32, y as u32, seed);
                        canvas.fill(x, y, (x + 6).min(bar), y + 6, [v, v, v]);
                    }
                }
                canvas.fill(bar, 0, 410, 252, [0, 0, 0]);
                canvas
            })
            .collect();
        let first_fire = |detector: &mut KillFeedDetector| {
            frames.iter().enumerate().find_map(|(i, frame)| {
                let at = i as f64 * 0.5;
                detector.sample(&frame.picture(secs(at))).unwrap();
                detector.no_detection().then_some(at)
            })
        };
        let mut detector = KillFeedDetector::default();
        detector.set_span(left, width);
        assert_eq!(first_fire(&mut detector), Some(9.5));
        let mut wide = KillFeedDetector::default();
        assert_eq!(first_fire(&mut wide), None);
    }

    /// The pictures of the rectangles of `rects` of a frame whose gray value at (x, y) is
    /// `pixel(x, y)` (BGRA, alpha 255).
    fn cut(rects: &[PixelRect], pixel: impl Fn(u32, u32) -> u8) -> Vec<(Vec<u8>, u32, u32)> {
        rects
            .iter()
            .map(|r| {
                let mut bgra = Vec::with_capacity((r.width * r.height * 4) as usize);
                for y in r.y..r.y + r.height {
                    for x in r.x..r.x + r.width {
                        let v = pixel(x, y);
                        bgra.extend_from_slice(&[v, v, v, 255]);
                    }
                }
                (bgra, r.width, r.height)
            })
            .collect()
    }

    /// Feeds 40 samples, 2 each second, of the frame `pixel(x, y, seed)` (one seed for each
    /// sample) at `width` x `height` to a watch of `game` with the place of that size. Gives
    /// the time of the first sample at which a black bar test fires.
    fn first_fire(
        game: &'static GameDetector,
        (width, height): (u32, u32),
        pixel: impl Fn(u32, u32, u32) -> u8,
    ) -> Option<f64> {
        let place = game.place(width, height).unwrap();
        let mut watch = GameWatch::new(game);
        watch.set_place(Some(place));
        (0..40u32).find_map(|i| {
            let at = secs(f64::from(i) * 0.5);
            let pictures = cut(place.rects(), |x, y| pixel(x, y, i));
            let pictures: Vec<FeedPicture> = pictures
                .iter()
                .map(|(bgra, width, height)| FeedPicture {
                    bgra,
                    width: *width,
                    height: *height,
                    stride: *width as usize * 4,
                    at,
                })
                .collect();
            watch.sample(&pictures).unwrap();
            watch.no_detection().then_some(f64::from(i) * 0.5)
        })
    }

    /// The bar test above and below (section 9, point 2): a 16:9 picture that moves, with black
    /// bars above and below it (the setting `Letterbox`), fires after 10 s at 4:3 and at 16:10
    /// in both games. A full 4:3 or 16:10 picture, a full picture with a black top only, and a
    /// still letterbox picture do not fire.
    #[test]
    fn the_bar_test_above_and_below_fires_on_a_letterbox_picture_only() {
        let valorant = detector_for("VALORANT").unwrap();
        let overwatch = detector_for("Overwatch").unwrap();
        for (game, (w, h)) in [
            (valorant, (1440, 1080)),
            (valorant, (1920, 1200)),
            (overwatch, (1920, 1200)),
        ] {
            let bar = (f64::from(h) - f64::from(w) * 9.0 / 16.0) / 2.0;
            let in_bar = |y: u32| f64::from(y) < bar || f64::from(y) >= f64::from(h) - bar;
            let letterbox = |x, y, seed| if in_bar(y) { 0 } else { noise(x, y, seed) };
            assert_eq!(
                first_fire(game, (w, h), letterbox),
                Some(9.5),
                "{} {w}x{h} letterbox",
                game.game
            );
            assert_eq!(first_fire(game, (w, h), noise), None, "{w}x{h} full");
            let black_top = |x, y, seed| {
                if f64::from(y) < bar {
                    0
                } else {
                    noise(x, y, seed)
                }
            };
            assert_eq!(
                first_fire(game, (w, h), black_top),
                None,
                "{w}x{h} top only"
            );
            let still = |x, y, _| letterbox(x, y, 7);
            assert_eq!(first_fire(game, (w, h), still), None, "{w}x{h} still");
        }
    }

    /// With a place, a sample needs one picture of each rectangle of the place, at its size.
    #[test]
    fn a_sample_without_the_strips_of_the_place_is_an_error() {
        let game = detector_for("VALORANT").unwrap();
        let place = game.place(1440, 1080).unwrap();
        let mut watch = GameWatch::new(game);
        watch.set_place(Some(place));
        let pictures = cut(place.rects(), |x, y| noise(x, y, 1));
        let picture = |i: usize, at: Ticks| FeedPicture {
            bgra: &pictures[i].0,
            width: pictures[i].1,
            height: pictures[i].2,
            stride: pictures[i].1 as usize * 4,
            at,
        };
        assert_eq!(
            watch.sample(&[picture(0, secs(0.0))]).err(),
            Some(crate::PictureError::Parts)
        );
        let later = secs(0.5);
        let odd_time = [picture(0, later), picture(1, later), picture(2, secs(0.6))];
        assert_eq!(
            watch.sample(&odd_time).err(),
            Some(crate::PictureError::Parts)
        );
        let all = [picture(0, later), picture(1, later), picture(2, later)];
        assert!(watch.sample(&all).is_ok());
        // A place of another game counts as none: the parts of the game only.
        let overwatch = detector_for("Overwatch").unwrap().place(1920, 1200);
        watch.set_place(overwatch);
        assert_eq!(watch.place(), None);
        assert!(watch.sample(&[picture(0, secs(1.0))]).is_ok());
    }

    /// The cost of the bar test above and below for one sample at the largest frame of the
    /// shapes (2560x1600: 2 strips of 2560x8 and the place `fill` of 910x560 for the motion) is
    /// 0.1 ms or less (the lower quartile of 200 samples, a release build). The limit keeps
    /// Overwatch 2 at 2560x1600 under its limit of 1 ms for one sample: its mean without this
    /// test was 0.84 ms (research document section 9, point 4). Run:
    /// `scripts\low.cmd cargo test -p fn8-highlights --release -- --ignored cost_`.
    #[test]
    #[ignore = "cost: a release build on this PC"]
    fn cost_the_bar_test_above_and_below_is_0_1_ms_or_less() {
        if cfg!(debug_assertions) {
            panic!("run the cost test with --release");
        }
        let place = detector_for("VALORANT").unwrap().place(2560, 1600).unwrap();
        let samples: Vec<Vec<(Vec<u8>, u32, u32)>> = (0..4u32)
            .map(|seed| {
                cut(place.rects(), |x, y| {
                    if !(80..1520).contains(&y) {
                        (noise(x, y, seed) % 3) + 1
                    } else {
                        noise(x, y, seed)
                    }
                })
            })
            .collect();
        let mut edges = EdgeBars::new(BlackBarRule::default());
        let mut times = Vec::with_capacity(200);
        for i in 0..220u32 {
            let at = secs(f64::from(i) * 0.5);
            let pictures: Vec<FeedPicture> = samples[(i % 4) as usize]
                .iter()
                .map(|(bgra, width, height)| FeedPicture {
                    bgra,
                    width: *width,
                    height: *height,
                    stride: *width as usize * 4,
                    at,
                })
                .collect();
            let start = std::time::Instant::now();
            edges.sample(&pictures[1..], &pictures[0], at);
            let took = start.elapsed();
            std::hint::black_box(edges.fires());
            if i >= 20 {
                times.push(took.as_secs_f64() * 1000.0);
            }
        }
        assert!(edges.fires(), "the strips are black and the part moves");
        times.sort_by(f64::total_cmp);
        let lower_quartile = times[times.len() / 4];
        let median = times[times.len() / 2];
        println!(
            "the bar test above and below at 2560x1600: lower quartile {lower_quartile:.4} ms, median {median:.4} ms, fastest {:.4} ms, slowest {:.4} ms",
            times[0],
            times[times.len() - 1]
        );
        assert!(
            lower_quartile <= 0.1,
            "the lower quartile {lower_quartile:.4} ms is over the limit of 0.1 ms"
        );
    }
}
