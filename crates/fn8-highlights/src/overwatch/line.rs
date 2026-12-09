//! The multi-kill line of the game in the notice part (`line_of`, `line_numbers` and
//! `line_level` of the reference).

use super::{OverwatchRule, milli};

/// The numbers of the line place of one picture of the notice part (the dictionary of
/// `line_numbers`). Shares are in thousandths, rounded to 3 decimals as the reference does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct LineNumbers {
    /// The width of the group of stroke columns (`w`).
    pub width: u32,
    /// The first column of the group, a column of the notice part (`xl`).
    pub left: i32,
    /// The last column of the group (`xr`).
    pub right: i32,
    /// The first line of the letters with strokes, or -1 (`top`).
    pub top: i32,
    /// The last line of the letters with strokes, or -1 (`bot`).
    pub bottom: i32,
    /// The count of the lines of the letters with strokes (`tall`).
    pub tall: u32,
    /// The share of stroke pixels in the group (`fill`).
    pub fill: u16,
    /// The stroke pixels above the letters at the left end (`star`).
    pub star: u32,
    /// The stroke pixels below the letters at the left end (`tip`).
    pub tip: u32,
    /// The width of the row of the stars, a number for the log (`sw`).
    pub stars_width: u32,
    /// The stroke pixels in the 20 columns left of the group (`left`).
    pub side: u32,
    /// The share of light pixels in the group (`light`).
    pub light: u16,
    /// The share of the light pixels within [`OverwatchRule::line_flat`] of their median
    /// (`flat`).
    pub flat: u16,
}

/// The work buffers of the line, kept between samples.
#[derive(Debug, Default)]
pub(crate) struct LineMaps {
    /// The smallest colour value of each pixel of the line place.
    min: Vec<u8>,
    tmp: Vec<u8>,
    eroded: Vec<u8>,
    open: Vec<u8>,
    stroke: Vec<bool>,
    columns: Vec<u32>,
    groups: Vec<(usize, usize)>,
    light: Vec<u8>,
}

/// The half-open range `from..to` of a slice of `len` items, cut as a slice of numpy cuts it
/// (both ends at most `len`, an empty range when `to` is before `from`).
fn cut(from: i64, to: i64, len: usize) -> std::ops::Range<usize> {
    let len = len as i64;
    let a = from.clamp(0, len);
    let b = to.clamp(a, len);
    a as usize..b as usize
}

impl LineMaps {
    /// `line_of`: the numbers of the line place of `bgr` (`width` x `height`, BGR), or `None`
    /// when no group of stroke columns starts near the centre column.
    pub(crate) fn numbers(
        &mut self,
        rule: &OverwatchRule,
        bgr: &[u8],
        (width, height): (u32, u32),
    ) -> Option<LineNumbers> {
        let rows = cut(
            i64::from(rule.line_rows.0),
            i64::from(rule.line_rows.1),
            height as usize,
        );
        let cols = cut(
            i64::from(rule.line_cols.0),
            i64::from(rule.line_cols.1),
            width as usize,
        );
        let (h, w) = (rows.len(), cols.len());
        if h == 0 || w == 0 {
            return None;
        }
        let stride = width as usize * 3;
        self.min.clear();
        for y in rows.clone() {
            let line = &bgr[y * stride + cols.start * 3..][..w * 3];
            self.min.extend(
                line.as_chunks::<3>()
                    .0
                    .iter()
                    .map(|p| p[0].min(p[1]).min(p[2])),
            );
        }
        // The top-hat: the picture minus its opening (an erode, then a dilate) with a square
        // of `k` pixels. The pixels outside the line place count for neither.
        let k = rule.line_kernel.max(1) as usize;
        morph(&self.min, w, h, k, u8::min, &mut self.tmp, &mut self.eroded);
        morph(
            &self.eroded,
            w,
            h,
            k,
            u8::max,
            &mut self.tmp,
            &mut self.open,
        );
        self.stroke.clear();
        self.stroke.extend(
            self.min
                .iter()
                .zip(&self.open)
                .map(|(&v, &o)| v >= rule.line_white && v.saturating_sub(o) >= rule.line_hat),
        );

        let y0 = i64::from(rule.line_rows.0);
        let x0 = i64::from(rule.line_cols.0);
        let text = cut(
            i64::from(rule.line_text.0) - y0,
            i64::from(rule.line_text.1) - y0,
            h,
        );
        let stars = cut(
            i64::from(rule.line_stars.0) - y0,
            i64::from(rule.line_stars.1) - y0,
            h,
        );
        let below = cut(
            i64::from(rule.line_below.0) - y0,
            i64::from(rule.line_below.1) - y0,
            h,
        );
        let s = |y: usize, x: usize| self.stroke[y * w + x];
        self.columns.clear();
        self.columns
            .extend((0..w).map(|x| text.clone().filter(|&y| s(y, x)).count() as u32));

        // `_groups` and `_grow`: the column groups 30 px or less from the centre column, and
        // each next group 18 px or less away.
        self.groups.clear();
        let mut x = 0;
        while x < w {
            if self.columns[x] < rule.line_need {
                x += 1;
                continue;
            }
            let start = x;
            while x < w && self.columns[x] >= rule.line_need {
                x += 1;
            }
            self.groups.push((start, x - 1));
        }
        let c = i64::from(rule.centre) - x0;
        let seed = i64::from(rule.line_seed);
        let near = |&(u, v): &(usize, usize)| v as i64 >= c - seed && u as i64 <= c + seed;
        let mut i0 = self.groups.iter().position(near)?;
        let mut i1 = self.groups.iter().rposition(near)?;
        let gap = rule.line_gap as usize;
        while i0 > 0 && self.groups[i0].0 - self.groups[i0 - 1].1 - 1 <= gap {
            i0 -= 1;
        }
        while i1 + 1 < self.groups.len() && self.groups[i1 + 1].0 - self.groups[i1].1 - 1 <= gap {
            i1 += 1;
        }
        let (xl, xr) = (self.groups[i0].0, self.groups[i1].1);
        let gw = xr - xl + 1;

        let row_min = f64::max(4.0, 0.04 * gw as f64);
        let (mut top, mut bottom, mut tall, mut strokes) = (-1i64, -1i64, 0u32, 0usize);
        for y in text.clone() {
            let count = (xl..=xr).filter(|&x| s(y, x)).count();
            strokes += count;
            if count as f64 >= row_min {
                if top < 0 {
                    top = (y - text.start) as i64;
                }
                bottom = (y - text.start) as i64;
                tall += 1;
            }
        }
        let text0 = i64::from(rule.line_text.0);
        let icon = cut(xl as i64 - 4, (xl + rule.line_icon as usize) as i64, w);
        let count_in = |rows: &std::ops::Range<usize>| {
            rows.clone()
                .map(|y| icon.clone().filter(|&x| s(y, x)).count() as u32)
                .sum::<u32>()
        };
        let star = count_in(&stars);
        let tip = count_in(&below);
        let star_columns: Vec<usize> = icon
            .clone()
            .filter(|&x| stars.clone().any(|y| s(y, x)))
            .collect();
        let stars_width = match (star_columns.first(), star_columns.last()) {
            (Some(a), Some(b)) => (b - a + 1) as u32,
            _ => 0,
        };
        let side = self.columns[cut((xl as i64 - 24).max(0), (xl as i64 - 4).max(0), w)]
            .iter()
            .sum();

        self.light.clear();
        for y in text.clone() {
            let row = &self.min[y * w..][xl..=xr];
            self.light
                .extend(row.iter().copied().filter(|&v| v >= rule.line_white));
        }
        let area = (text.len() * gw) as f64;
        let light = self.light.len() as f64 / area;
        let flat = if self.light.is_empty() {
            0.0
        } else {
            self.light.sort_unstable();
            let n = self.light.len();
            let median = if n % 2 == 1 {
                f64::from(self.light[n / 2])
            } else {
                (f64::from(self.light[n / 2 - 1]) + f64::from(self.light[n / 2])) / 2.0
            };
            let limit = f64::from(rule.line_flat);
            let flat = self
                .light
                .iter()
                .filter(|&&v| (f64::from(v) - median).abs() <= limit)
                .count();
            flat as f64 / n as f64
        };
        Some(LineNumbers {
            width: gw as u32,
            left: (xl as i64 + x0) as i32,
            right: (xr as i64 + x0) as i32,
            top: if top < 0 { -1 } else { (top + text0) as i32 },
            bottom: if bottom < 0 {
                -1
            } else {
                (bottom + text0) as i32
            },
            tall,
            fill: milli(strokes as f64 / area),
            star,
            tip,
            stars_width,
            side,
            light: milli(light),
            flat: milli(flat),
        })
    }
}

/// A morphology pass with a square of `k` pixels (anchor `k / 2`) and the operation `op`
/// (`u8::min` for an erode, `u8::max` for a dilate): first along the lines into `tmp`, then
/// along the columns into `out`. A window that leaves the picture uses only its pixels inside.
fn morph<F: Fn(u8, u8) -> u8 + Copy>(
    src: &[u8],
    w: usize,
    h: usize,
    k: usize,
    op: F,
    tmp: &mut Vec<u8>,
    out: &mut Vec<u8>,
) {
    let (before, after) = (k / 2, k - 1 - k / 2);
    tmp.clear();
    tmp.resize(w * h, 0);
    out.clear();
    out.resize(w * h, 0);
    for (line, dst) in src.chunks_exact(w).zip(tmp.chunks_exact_mut(w)) {
        for (x, d) in dst.iter_mut().enumerate() {
            let window = &line[x.saturating_sub(before)..(x + after + 1).min(w)];
            *d = window.iter().fold(window[0], |a, &b| op(a, b));
        }
    }
    for (y, dst) in out.chunks_exact_mut(w).enumerate() {
        let (a, b) = (y.saturating_sub(before), (y + after + 1).min(h));
        dst.copy_from_slice(&tmp[a * w..][..w]);
        for line in tmp[(a + 1) * w..b * w].chunks_exact(w) {
            for (d, &v) in dst.iter_mut().zip(line) {
                *d = op(*d, v);
            }
        }
    }
}

/// `line_level`: 0 for no line, 2 to 6 for the level of the line, 1 for a line with a width
/// between 2 levels. The level is the width of the group (the icon and the English words), and
/// the 2 ends of the group are at the places of that level.
pub(crate) fn line_level(rule: &OverwatchRule, line: Option<&LineNumbers>) -> u8 {
    let Some(q) = line else {
        return 0;
    };
    let share = |milli: u16| f64::from(milli) / 1000.0;
    if q.tall < rule.line_tall
        || !(rule.line_top.0..=rule.line_top.1).contains(&q.top)
        || !(rule.line_bottom.0..=rule.line_bottom.1).contains(&q.bottom)
    {
        return 0;
    }
    let fill = share(q.fill);
    if !(rule.line_fill.0 <= fill && fill <= rule.line_fill.1)
        || q.star < rule.line_star
        || q.tip < rule.line_tip
        || q.side > rule.line_side
    {
        return 0;
    }
    if share(q.light) > rule.line_pill.0 && share(q.flat) >= rule.line_pill.1 {
        return 0;
    }
    for &(level, a, b) in &rule.line_levels {
        let half = ((f64::from(a) + f64::from(b)) / 2.0 - 1.0) / 2.0;
        if (a..=b).contains(&q.width)
            && (f64::from(q.left) - (rule.line_middle - half)).abs() <= rule.line_end
            && (f64::from(q.right) - (rule.line_middle + half)).abs() <= rule.line_end
        {
            return level;
        }
    }
    u8::from((rule.line_any.0..=rule.line_any.1).contains(&q.width))
}
