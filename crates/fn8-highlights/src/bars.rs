//! Test B of "No detection" (research document, section 5): black bars. A 4:3 game in a 16:9
//! capture has black bars at the left and at the right. The kill feed region holds the right edge
//! of the frame, so the test reads the right 5% of the frame inside the region picture, and the
//! motion in the part of the region left of it. It reads the rows that the kill feed rule reads
//! (y 0.07 to 0.31 of the frame with the measured numbers).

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
    /// the left edge of the region (x 0.68). Default 0.85, left of the bar of a 4:3 picture
    /// (x 0.875).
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
    pub(crate) fn new(rule: BlackBarRule) -> Self {
        Self {
            rule,
            previous: Vec::new(),
            current: Vec::new(),
            window: VecDeque::new(),
            since: None,
            fires: false,
        }
    }

    /// Takes the top `rows` rows of the picture of the rule (BGR, `width` pixels wide) at time
    /// `at`.
    pub(crate) fn sample(&mut self, picture: &[u8], width: usize, rows: usize, at: Ticks) {
        let column = |x: f64| {
            (((x - FEED_REGION.x) / FEED_REGION.width * width as f64)
                .round()
                .max(0.0) as usize)
                .min(width)
        };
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
