//! Test B of "No detection" (research document, section 5): black bars at the sides. A 4:3
//! game in a 16:9 capture has black bars at the left and at the right. The kill feed region
//! holds the right edge of the frame, so the test reads the right 5% of the frame inside the
//! region picture, and the motion in the part of the region left of it. It reads the rows that
//! the kill feed rule reads (y 0.07 to 0.31 of the frame with the measured numbers). The
//! columns come from the place of the region in the frame (WP-AC21: the place `fill` of a 4:3
//! or 16:10 frame is wider than the 16:9 region).
//!
//! fn8 has no bar test above and below the picture (WP-AC22: the owner said no to the strips).
//! A 16:9 picture with black bars above and below it gives missed events, with no warning.

use std::collections::VecDeque;

use fn8_types::Ticks;

use crate::region::FEED_REGION;

/// The numbers of the black bar test. The defaults are the numbers of the measured test B, on
/// the region picture instead of a 480x270 picture of the whole frame.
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

/// The state of the black bar test.
#[derive(Debug)]
pub(crate) struct BlackBars {
    rule: BlackBarRule,
    /// The left edge and the width of the region picture as fractions of the frame width.
    span: (f64, f64),
    /// The luma of the part that must move, in the last sample.
    previous: Vec<u8>,
    current: Vec<u8>,
    /// The time of each sample of the window, and whether it had a black bar with motion.
    window: VecDeque<(Ticks, bool)>,
    /// The time of the first sample after a reset.
    since: Option<Ticks>,
    fires: bool,
}

/// The luma of a BGR pixel, as OpenCV `COLOR_BGR2GRAY` computes it for 8 bits.
fn luma(px: &[u8; 3]) -> u8 {
    ((u32::from(px[2]) * 4899 + u32::from(px[1]) * 9617 + u32::from(px[0]) * 1868 + 8192) >> 14)
        as u8
}

impl BlackBars {
    /// The test with the numbers of `rule`, for the 16:9 region ([`FEED_REGION`]).
    pub(crate) fn new(rule: BlackBarRule) -> Self {
        Self {
            rule,
            span: (FEED_REGION.x, FEED_REGION.width),
            previous: Vec::new(),
            current: Vec::new(),
            window: VecDeque::new(),
            since: None,
            fires: false,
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

        let (mut sum, mut squares, mut count) = (0.0f64, 0.0f64, 0usize);
        self.current.clear();
        for y in 0..rows {
            let row = &picture[y * width * 3..][..width * 3];
            let (pixels, _) = row.as_chunks::<3>();
            for px in &pixels[bar..] {
                let v = f64::from(luma(px));
                sum += v;
                squares += v * v;
                count += 1;
            }
            self.current.extend(pixels[..moving].iter().map(luma));
        }
        let black = count > 0 && {
            let mean = sum / count as f64;
            let std = (squares / count as f64 - mean * mean).max(0.0).sqrt();
            mean < self.rule.dark_luma && std < self.rule.flat_luma
        };
        let motion = if self.previous.len() == self.current.len() && !self.current.is_empty() {
            let change: u64 = self
                .previous
                .iter()
                .zip(&self.current)
                .map(|(&a, &b)| u64::from(a.abs_diff(b)))
                .sum();
            change as f64 / self.current.len() as f64
        } else {
            0.0
        };
        std::mem::swap(&mut self.previous, &mut self.current);

        self.window
            .push_back((at, black && motion > self.rule.motion));
        while self
            .window
            .front()
            .is_some_and(|&(t, _)| at - t >= self.rule.window)
        {
            self.window.pop_front();
        }
        let since = *self.since.get_or_insert(at);
        let hits = self.window.iter().filter(|&&(_, hit)| hit).count();
        self.fires = at - since >= self.rule.min_span
            && self.window.len() >= self.rule.min_samples
            && hits as f64 >= self.rule.share * self.window.len() as f64;
    }

    /// True if the last sample completed a window with black bars and motion.
    pub(crate) fn fires(&self) -> bool {
        self.fires
    }

    pub(crate) fn reset(&mut self) {
        self.previous.clear();
        self.window.clear();
        self.since = None;
        self.fires = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synthetic::Canvas;
    use crate::{FeedPicture, GameWatch, KillFeedDetector, PixelRect, detector_for};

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

    /// With a place, a sample needs one picture of each part of the place, at its size and
    /// with one capture time. The 2 strips of WP-AC21 are not part of a sample any more.
    #[test]
    fn a_sample_needs_one_picture_of_each_part_of_the_place() {
        let game = detector_for("Overwatch").unwrap();
        let place = game.place(1920, 1200).unwrap();
        let mut watch = GameWatch::new(game);
        watch.set_place(Some(place));
        let pictures = cut(place.parts(), |x, y| noise(x, y, 1));
        let strip = cut(
            &[PixelRect {
                x: 0,
                y: 26,
                width: 1920,
                height: 8,
            }],
            |_, _| 0,
        );
        fn picture((bgra, width, height): &(Vec<u8>, u32, u32), at: Ticks) -> FeedPicture<'_> {
            FeedPicture {
                bgra,
                width: *width,
                height: *height,
                stride: *width as usize * 4,
                at,
            }
        }
        let at = secs(0.5);
        assert_eq!(
            watch.sample(&[picture(&pictures[0], at)]).err(),
            Some(crate::PictureError::Parts)
        );
        let with_strip = [
            picture(&pictures[0], at),
            picture(&pictures[1], at),
            picture(&strip[0], at),
        ];
        assert_eq!(
            watch.sample(&with_strip).err(),
            Some(crate::PictureError::Parts)
        );
        let odd_time = [picture(&pictures[0], at), picture(&pictures[1], secs(0.6))];
        assert_eq!(
            watch.sample(&odd_time).err(),
            Some(crate::PictureError::Parts)
        );
        let all = [picture(&pictures[0], at), picture(&pictures[1], at)];
        assert!(watch.sample(&all).is_ok());
        // A place of another game counts as none: the parts of the game only.
        watch.set_place(detector_for("VALORANT").unwrap().place(1440, 1080));
        assert_eq!(watch.place(), None);
    }
}
