//! The death box of the notice part (kind `D`): the grey part of `notice_boxes` of the
//! reference (`_runs`, `_bands`, `_boxes_of` with the grey maps).

use super::OverwatchRule;
use super::milli;

/// One death box of a picture of the notice part: a grey box with dark text, centred on the
/// middle of the frame. The values of `_boxes_of` (`y0`, `y1`, `x0`, `x1`, `w`, `cover`,
/// `text`, `runs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DeathBox {
    /// The first line of the box.
    pub top: u32,
    /// The last line of the box.
    pub bottom: u32,
    /// The first column of the box.
    pub left: u32,
    /// The last column of the box.
    pub right: u32,
    /// The width of the box (2 times the run of one side).
    pub width: u32,
    /// The share of the box colour or the text in the middle lines, in thousandths (rounded
    /// to 3 decimals as the reference does).
    pub cover: u16,
    /// The share of dark text in the middle lines, in thousandths.
    pub text: u16,
    /// The count of the groups of columns with dark text (the letters).
    pub groups: u32,
}

/// The work buffers of the death box search, kept between samples.
#[derive(Debug, Default)]
pub(crate) struct NoticeMaps {
    /// The run of the box colour left of the centre column (with it), for each line.
    left: Vec<i32>,
    /// The run of the box colour right of the centre column, for each line.
    right: Vec<i32>,
    ok: Vec<bool>,
    bands: Vec<(u32, u32, i32)>,
    widths: Vec<i32>,
    found: Vec<DeathBox>,
}

/// The grey map (the box colour): the smallest colour value is [`OverwatchRule::grey_min`] or
/// more, and the spread is [`OverwatchRule::grey_spread`] or less.
const GREY: u8 = 1;
/// The second grey map (the grey between the letters).
const GREY2: u8 = 2;
/// The dark map (the text).
const DARK: u8 = 4;

/// The maps of one BGR pixel: [`GREY`], [`GREY2`] and [`DARK`]. The search reads them only at
/// the pixels that it walks, so most pixels of a picture are never read.
fn maps(rule: &OverwatchRule, px: &[u8]) -> u8 {
    let mn = px[0].min(px[1]).min(px[2]);
    let mx = px[0].max(px[1]).max(px[2]);
    let range = i32::from(mx) - i32::from(mn);
    let spread = i32::from(rule.grey_spread);
    (u8::from(mn >= rule.grey_min && range <= spread) * GREY)
        | (u8::from(mn >= rule.grey2_min && range <= 2 * spread) * GREY2)
        | (u8::from(mx <= rule.dark) * DARK)
}

impl NoticeMaps {
    /// The death boxes of `bgr` (`width` x `height`, 3 bytes for each pixel) into `out`, top
    /// first.
    pub(crate) fn death_boxes(
        &mut self,
        rule: &OverwatchRule,
        bgr: &[u8],
        (width, height): (u32, u32),
        out: &mut Vec<DeathBox>,
    ) {
        out.clear();
        let (w, h) = (width as usize, height as usize);
        let c = rule.centre as usize;
        if c >= w || h == 0 {
            return;
        }
        let pixel = |y: usize, x: usize| maps(rule, &bgr[(y * w + x) * 3..][..3]);

        // `_runs`: the closing of each line with a line of 2 * gap + 1 pixels, then the run of
        // the box colour from the centre column to the left (with it) and to the right.
        self.left.clear();
        self.right.clear();
        let gap = rule.gap as usize;
        for y in 0..h {
            let grey = |x: usize| pixel(y, x) & GREY != 0;
            self.left.push(run(w, grey, c, gap, false) as i32);
            self.right.push(run(w, grey, c + 1, gap, true) as i32);
        }

        self.found.clear();
        for side_is_left in [true, false] {
            let (side, other) = if side_is_left {
                (&self.left, &self.right)
            } else {
                (&self.right, &self.left)
            };
            self.ok.clear();
            self.ok.extend(side.iter().zip(other).map(|(&s, &o)| {
                2 * i64::from(s) >= i64::from(rule.death_w.0) && o >= s - rule.death_sym
            }));
            bands(
                &self.ok,
                side,
                rule.death_band_w,
                rule.band_min,
                &mut self.widths,
                &mut self.bands,
            );
            for (i, &(a0, a1, aw)) in self.bands.iter().enumerate() {
                let mut best = None;
                let height_of = |top: u32, bottom: u32| bottom - top + 1;
                if (rule.box_h.0..=rule.box_h.1).contains(&height_of(a0, a1)) {
                    best = Some((a0, a1, aw));
                }
                for &(b0, b1, bw) in &self.bands[i + 1..] {
                    if b0 - a0 > rule.box_pad.1 {
                        break;
                    }
                    if rule.box_pad.0 <= b0 - a0
                        && (rule.box_h.0..=rule.box_h.1).contains(&height_of(a0, b1))
                        && (aw - bw).abs() <= rule.death_pair_w
                    {
                        best = Some((a0, b1, (aw + bw).div_euclid(2)));
                        break;
                    }
                }
                let Some((y0, y1, hw)) = best else {
                    continue;
                };
                let bw = 2 * hw;
                if !(i64::from(rule.death_w.0)..=i64::from(rule.death_w.1)).contains(&i64::from(bw))
                {
                    continue;
                }
                let x0 = (c as i32 - hw + 1).max(0) as usize;
                let x1 = (c as i32 + hw).min(w as i32 - 1) as usize;
                let (m0, m1) = (y0 as usize + 9, (y1 as usize).saturating_sub(8));
                if m1 <= m0 || x1 < x0 {
                    continue;
                }
                let (mut cover, mut text, mut groups, mut was) = (0usize, 0usize, 0u32, false);
                for x in x0..=x1 {
                    let mut any = false;
                    for y in m0..m1 {
                        let f = pixel(y, x);
                        let t = f & DARK != 0;
                        cover += usize::from(f & (GREY2 | DARK) != 0);
                        text += usize::from(t);
                        any |= t;
                    }
                    groups += u32::from(any && !was);
                    was = any;
                }
                let area = ((m1 - m0) * (x1 - x0 + 1)) as f64;
                let (cover, text) = (cover as f64 / area, text as f64 / area);
                if cover >= rule.fill
                    && rule.death_text.0 <= text
                    && text <= rule.death_text.1
                    && groups >= rule.death_runs
                {
                    self.found.push(DeathBox {
                        top: y0,
                        bottom: y1,
                        left: x0 as u32,
                        right: x1 as u32,
                        width: bw as u32,
                        cover: milli(cover),
                        text: milli(text),
                        groups,
                    });
                }
            }
        }
        // The 2 sides find the same box: keep the first of boxes 12 lines apart or less.
        self.found.sort_by_key(|b| b.top);
        for b in &self.found {
            if out
                .last()
                .is_some_and(|last: &DeathBox| b.top - last.top <= 12)
            {
                continue;
            }
            out.push(*b);
        }
    }
}

/// The run of the closed grey map of one line from column `from`: to the left (with `from`)
/// or to the right, up to the first pixel that the closing leaves open. The closing is OpenCV
/// `dilate`, then `erode` with a line of `2 * gap + 1` pixels (the pixels outside the line
/// count for neither): a gap of `2 * gap` pixels or less between 2 runs of the map, and a gap
/// of `gap` pixels or less at an end of the line, close; no pixel of the map opens.
fn run(n: usize, set: impl Fn(usize) -> bool, from: usize, gap: usize, right: bool) -> usize {
    // A gap of this many pixels or more never closes: the scans stop there.
    let never = 2 * gap + 1;
    let mut count = 0;
    let mut x = from;
    while x < n {
        if set(x) {
            count += 1;
        } else {
            // The gap that holds `x`: from `a` to `b`, both included.
            let mut a = x;
            while a > 0 && !set(a - 1) && x - a + 1 < never {
                a -= 1;
            }
            let mut b = x;
            while b + 1 < n && !set(b + 1) && b - a + 1 < never {
                b += 1;
            }
            let len = b - a + 1;
            let closes = len < never
                && match (a == 0, b == n - 1) {
                    (true, true) => false,
                    (true, false) | (false, true) => len <= gap,
                    (false, false) => true,
                };
            if !closes {
                break;
            }
            // The rest of the gap in the direction of the run.
            let (rest, next) = if right {
                (b - x + 1, b + 1)
            } else {
                (x - a + 1, a.wrapping_sub(1))
            };
            count += rest;
            x = next;
            continue;
        }
        x = if right { x + 1 } else { x.wrapping_sub(1) };
    }
    count
}

/// `_bands`: groups of lines that follow each other, are `ok`, and have a run on one side
/// within `band_w` of the median of the group so far: (first line, last line, median), with
/// `band_min` lines or more.
fn bands(
    ok: &[bool],
    ext: &[i32],
    band_w: i32,
    band_min: u32,
    widths: &mut Vec<i32>,
    out: &mut Vec<(u32, u32, i32)>,
) {
    out.clear();
    let n = ok.len();
    let mut y = 0;
    while y < n {
        if !ok[y] {
            y += 1;
            continue;
        }
        let mut y1 = y;
        widths.clear();
        widths.push(ext[y]);
        while y1 + 1 < n && ok[y1 + 1] && (ext[y1 + 1] - median(widths)).abs() <= band_w {
            y1 += 1;
            let at = widths.partition_point(|&v| v <= ext[y1]);
            widths.insert(at, ext[y1]);
        }
        if (y1 - y + 1) as u32 >= band_min {
            out.push((y as u32, y1 as u32, median(widths)));
        }
        y = y1 + 1;
    }
}

/// `int(np.median(values))` of sorted values that are 0 or more: the middle value, or the mean
/// of the 2 middle values rounded down.
fn median(sorted: &[i32]) -> i32 {
    let n = sorted.len();
    if n % 2 == 1 {
        sorted[n / 2]
    } else {
        (sorted[n / 2 - 1] + sorted[n / 2]).div_euclid(2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The runs of the closed map equal the runs of `_runs` of the reference (a dilate and an
    /// erode with a line of 7 pixels, the pixels outside the line count for neither), for each
    /// line of 12 pixels and each start column.
    #[test]
    fn the_runs_equal_dilate_then_erode() {
        let n = 12usize;
        for bits in 0u32..1 << n {
            let mask: Vec<bool> = (0..n).map(|i| bits >> i & 1 == 1).collect();
            let set = |x: usize| mask[x];
            let window = |x: usize| x.saturating_sub(3)..(x + 4).min(n);
            let dilated: Vec<bool> = (0..n).map(|x| mask[window(x)].iter().any(|&v| v)).collect();
            let closed: Vec<bool> = (0..n)
                .map(|x| dilated[window(x)].iter().all(|&v| v))
                .collect();
            for c in 0..n {
                let left = closed[..=c].iter().rev().take_while(|&&v| v).count();
                assert_eq!(run(n, set, c, 3, false), left, "{mask:?} left of {c}");
                let right = closed[c..].iter().take_while(|&&v| v).count();
                assert_eq!(run(n, set, c, 3, true), right, "{mask:?} right from {c}");
            }
        }
    }

    #[test]
    fn the_median_rounds_down() {
        assert_eq!(median(&[3]), 3);
        assert_eq!(median(&[3, 4]), 3);
        assert_eq!(median(&[3, 5]), 4);
        assert_eq!(median(&[1, 2, 9]), 2);
    }
}
