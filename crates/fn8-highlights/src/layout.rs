//! Test F of "No detection" (research document, section 32): the layout test. Rows of any
//! player are right-aligned, so a row ends at x 394 to 397 of the picture of the rule. The test
//! fires when most rows end at another x (a moved kill feed). A port of `row_features` and
//! `Layout` of `rules3.frozen.py`. The test needs the white text measure: the S and V values of
//! OpenCV for 8 bits (`COLOR_BGR2HSV`), which the test `private_hsv_is_bit_exact_with_opencv`
//! compares with OpenCV 4.10 for each of the 16,777,216 colours.

use std::collections::VecDeque;

use fn8_types::Ticks;

use crate::feed::pairwise_sum;
use crate::rule::{KillFeedRule, LayoutRule};

/// The lines of a row place that the test reads, below the top of the place (the first not
/// included): the text measure reads up to 25 lines below its line, with an offset of up to 4.
pub(crate) const LINES_BELOW: i32 = 30;
/// The band of a row starts this many lines below the top of its row place.
const BAND_OFFSET: i32 = 2;
/// The text measure tries the row top this many lines above and below the top of the place.
const TEXT_OFFSETS: i32 = 4;

/// The bits of the fixed-point saturation of OpenCV.
const HSV_SHIFT: u32 = 12;

/// The S table of OpenCV (`sdiv_table`): 255 * 2^12 / v, rounded to the nearest integer.
fn saturation_table() -> [i32; 256] {
    let mut table = [0i32; 256];
    for (v, entry) in table.iter_mut().enumerate().skip(1) {
        *entry = (f64::from(255 << HSV_SHIFT) / v as f64).round_ties_even() as i32;
    }
    table
}

/// S and V of one BGR pixel as OpenCV computes them for 8 bits (`COLOR_BGR2HSV`).
fn saturation_value(table: &[i32; 256], px: &[u8; 3]) -> (u8, u8) {
    let v = px[0].max(px[1]).max(px[2]);
    let low = px[0].min(px[1]).min(px[2]);
    let diff = i32::from(v - low);
    let s = (diff * table[usize::from(v)] + (1 << (HSV_SHIFT - 1))) >> HSV_SHIFT;
    (s as u8, v)
}

/// The state of the layout test, and its buffers.
#[derive(Debug)]
pub(crate) struct Layout {
    saturation: [i32; 256],
    /// The share of white text pixels of each line.
    text: Vec<f32>,
    raw: Vec<bool>,
    filled: Vec<bool>,
    /// (time, good) of the samples with a row in the window.
    history: VecDeque<(Ticks, bool)>,
    fires: bool,
}

/// What one sample gave to the layout test.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct LayoutStep {
    /// The sample shows a row of any player.
    pub row: bool,
    /// A row ends at the usual x.
    pub good: bool,
    /// The test started to fire with this sample.
    pub started: bool,
}

impl Layout {
    pub(crate) fn new() -> Self {
        Layout {
            saturation: saturation_table(),
            text: Vec::new(),
            raw: Vec::new(),
            filled: Vec::new(),
            history: VecDeque::new(),
            fires: false,
        }
    }

    /// S and V of OpenCV for one pixel (for the parity test).
    #[cfg(test)]
    pub(crate) fn hsv(&self, b: u8, g: u8, r: u8) -> (u8, u8) {
        saturation_value(&self.saturation, &[b, g, r])
    }

    /// `row_features` of the prototype: for each of the first [`LayoutRule::places`] row places
    /// (left end, right end, covered share, text) of the longest row run. `picture` is BGR,
    /// `rule.width` wide, with `lines` lines.
    pub(crate) fn features(
        &mut self,
        rule: &KillFeedRule,
        picture: &[u8],
        lines: usize,
        out: &mut Vec<[f32; 4]>,
    ) {
        let lay = &rule.layout;
        let w = rule.width as usize;
        let at = |y: i32, x: usize| -> &[u8; 3] {
            picture[(y as usize * w + x) * 3..][..3]
                .try_into()
                .expect("3 bytes")
        };
        // The white text share of each line, in the text columns.
        let (c0, c1) = (lay.text_columns.0.min(w), lay.text_columns.1.min(w));
        let columns = c1.saturating_sub(c0).max(1) as f32;
        self.text.clear();
        for y in 0..lines {
            let count = (c0..c1)
                .filter(|&x| {
                    let (s, v) = saturation_value(&self.saturation, at(y as i32, x));
                    v >= lay.white_value && s <= lay.white_saturation
                })
                .count();
            self.text.push(count as f32 / columns);
        }
        out.clear();
        for k in 0..lay.places as i32 {
            let top = rule.slot_top + rule.slot_pitch * k;
            out.push(self.place(lay, picture, w, lines as i32, top));
        }
    }

    /// The features of the row place whose top is `top`.
    fn place(
        &mut self,
        lay: &LayoutRule,
        picture: &[u8],
        w: usize,
        lines: i32,
        top: i32,
    ) -> [f32; 4] {
        let none = [-1.0, -1.0, 0.0, 0.0];
        let y0 = top + BAND_OFFSET;
        let (band0, band1) = (y0 + 4, (y0 + 20).min(lines));
        let (gap0, gap1) = (y0 - 2, y0 + 25);
        if gap0 < 0 || gap1 >= lines || band1 <= band0 {
            return none;
        }
        let n = (band1 - band0) as f32;
        let pixel = |y: i32, x: usize, c: usize| picture[(y as usize * w + x) * 3 + c];
        self.raw.clear();
        for x in 0..w {
            let mut diff = 0.0f32;
            for c in 0..3 {
                let sum: u32 = (band0..band1).map(|y| u32::from(pixel(y, x, c))).sum();
                let band = sum as f32 / n;
                let gap = (f32::from(pixel(gap0, x, c)) + f32::from(pixel(gap1, x, c))) / 2.0;
                diff += (band - gap).abs();
            }
            self.raw.push(f64::from(diff) > lay.row_threshold);
        }
        // Fill holes of `row_gap` columns or less, then take the first longest run.
        self.filled.clone_from(&self.raw);
        let mut previous: Option<usize> = None;
        for x in 0..w {
            if !self.raw[x] {
                continue;
            }
            if let Some(p) = previous
                && x - p > 1
                && x - p <= lay.row_gap + 1
            {
                self.filled[p..x].fill(true);
            }
            previous = Some(x);
        }
        let mut best: Option<(usize, usize)> = None;
        let mut x = 0;
        while x < w {
            if !self.filled[x] {
                x += 1;
                continue;
            }
            let start = x;
            while x < w && self.filled[x] {
                x += 1;
            }
            let end = x - 1;
            if best.is_none_or(|(s, e)| end - start > e - s) {
                best = Some((start, end));
            }
        }
        let Some((start, end)) = best else {
            return none;
        };
        let covered = self.raw[start..=end].iter().filter(|&&r| r).count();
        let cover = (covered as f64 / (end - start + 1) as f64) as f32;
        [
            start as f32,
            end as f32,
            cover,
            self.text_measure(top) as f32,
        ]
    }

    /// The white text in the band of the row minus the white text in the gaps, the best of 9
    /// offsets of the row top (`det.text_row` of round 2).
    fn text_measure(&self, top: i32) -> f64 {
        let lines = self.text.len() as i32;
        let slice =
            |a: i32, b: i32| &self.text[a.clamp(0, lines) as usize..b.clamp(0, lines) as usize];
        let mean = |v: &[f32]| (f64::from(pairwise_sum(v)) / v.len() as f64) as f32;
        let mut best = -1.0f64;
        for dy in -TEXT_OFFSETS..=TEXT_OFFSETS {
            let yy = top + dy;
            if yy - 4 < 0 {
                continue;
            }
            let band = slice(yy + 7, yy + 17);
            let mut gaps: Vec<f32> = slice(yy - 4, yy).to_vec();
            gaps.extend_from_slice(slice(yy + 22, yy + 26));
            if band.is_empty() || gaps.is_empty() {
                continue; // the prototype gets NaN here, and `max` keeps the best value
            }
            let value = f64::from(mean(band) - mean(&gaps));
            if value > best {
                best = value;
            }
        }
        best
    }

    /// `Layout.step` of the prototype: takes the features of the sample at time `at`.
    pub(crate) fn step(
        &mut self,
        lay: &LayoutRule,
        features: &[[f32; 4]],
        at: Ticks,
    ) -> LayoutStep {
        let rows = features.iter().filter(|&&[start, end, cover, text]| {
            end - start + 1.0 >= lay.row_length as f32
                && f64::from(cover) >= lay.row_cover
                && f64::from(text) >= lay.row_text
        });
        let mut step = LayoutStep::default();
        for &[_, end, ..] in rows {
            step.row = true;
            step.good |= lay.row_end.0 as f32 <= end && end <= lay.row_end.1 as f32;
        }
        if step.row {
            self.history.push_back((at, step.good));
        }
        while self
            .history
            .front()
            .is_some_and(|&(t, _)| at - t > lay.window)
        {
            self.history.pop_front();
        }
        let n = self.history.len();
        let good = self.history.iter().filter(|&&(_, g)| g).count();
        let fires = n >= lay.min_samples && good as f64 <= lay.good_share * n as f64;
        step.started = fires && !self.fires;
        self.fires = fires;
        step
    }

    /// True while the test fires.
    pub(crate) fn fires(&self) -> bool {
        self.fires
    }

    pub(crate) fn reset(&mut self) {
        self.history.clear();
        self.fires = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_colours_have_the_s_and_v_of_opencv() {
        // Values of OpenCV 4.10 `cvtColor(COLOR_BGR2HSV)` for 8 bits.
        let layout = Layout::new();
        assert_eq!(layout.hsv(255, 255, 255), (0, 255));
        assert_eq!(layout.hsv(0, 0, 0), (0, 0));
        assert_eq!(layout.hsv(150, 140, 135), (25, 150));
        assert_eq!(layout.hsv(215, 238, 238), (25, 238));
        assert_eq!(layout.hsv(205, 236, 236), (33, 236));
    }
}
