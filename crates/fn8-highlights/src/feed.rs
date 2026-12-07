//! Steps 1 to 3 and 5 of the rule of round 3 (research document, section 30): the box of each
//! row place, the colour windows, the plate boundary and the arrow beside it, and the own rows
//! of one picture. A port of `yellow_maps`, `box_features`, `classify` and `own_rows` of
//! `rules3.frozen.py`. The values follow the float types of the prototype (single precision for
//! the yellow maps and the stored features, double precision for the box sums and the window
//! means), so that the Rust rule finds the same rows.

use crate::lab::Lab;
use crate::region::FEED_REGION;
use crate::rule::{ARROW_GAPS, ARROW_LINES, KillFeedRule, PLATE_LINES, PLATE_SMOOTH, WINDOW_GAP};

/// The side of an own row: the player killed (`Kill`) or died (`Death`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Side {
    /// The plates are right of the box: an own kill row.
    Kill = 0,
    /// The plates are left of the box: an own death row.
    Death = 1,
}

/// The colour windows on one side of a box (`AMAX`, `AMIN`, `PMAX`, `PMIN` and `XB` of the
/// prototype). All 0 and the boundary -1 when the side has no window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Plates {
    /// The mean of green minus red of the ally window (the highest).
    pub ally: f32,
    /// The mean of green minus red of the enemy window (the lowest).
    pub enemy: f32,
    /// The distance of the ally window from the first window, in pixels.
    pub ally_at: i32,
    /// The distance of the enemy window from the first window, in pixels.
    pub enemy_at: i32,
    /// The plate boundary: the x where the 2 plates meet, -1 if none.
    pub boundary: i32,
}

impl Default for Plates {
    fn default() -> Self {
        Plates {
            ally: 0.0,
            enemy: 0.0,
            ally_at: 0,
            enemy_at: 0,
            boundary: -1,
        }
    }
}

/// The best box of one zone of one row place (zone 0: box centre at x 0.93 or less, zone 1:
/// right of it), with the features beside it. The colours and the arrow are computed only for a
/// box with a score of [`KillFeedRule::feature_score`] or more.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct BoxFeatures {
    /// The box score (double precision, as the prototype compares it).
    pub score: f64,
    /// The left column of the box.
    pub x0: i32,
    /// The top line of the box.
    pub y0: i32,
    /// The width of the box.
    pub width: i32,
    /// The windows right of the box (index 0: a kill box) and left of it (index 1).
    pub plates: [Plates; 2],
    /// The arrow value of a kill box (index 0) and of a death box (index 1).
    pub arrow: [f32; 2],
}

impl BoxFeatures {
    /// The 16 values of `box_features` of the prototype, single precision.
    #[cfg(test)]
    pub(crate) fn python(&self) -> [f32; 16] {
        let [r, l] = self.plates;
        [
            self.score as f32,
            self.x0 as f32,
            self.y0 as f32,
            self.width as f32,
            r.ally,
            r.enemy,
            r.ally_at as f32,
            r.enemy_at as f32,
            r.boundary as f32,
            l.ally,
            l.enemy,
            l.ally_at as f32,
            l.enemy_at as f32,
            l.boundary as f32,
            self.arrow[0],
            self.arrow[1],
        ]
    }
}

/// The buffers of one picture: the picture of the rule in BGR, the 2 yellow maps, and the sums.
#[derive(Debug)]
pub(crate) struct FeedMaps {
    lab: Lab,
    /// The brightness level of the yellow test for each L.
    level_l: [f32; 256],
    /// The yellow level of the map of the box for each b (with 128 added).
    level_b: [f32; 256],
    /// The yellow level of the strict map for each b (with 128 added).
    level_strict: [f32; 256],
    /// The picture of the rule, BGR.
    pub picture: Vec<u8>,
    /// The yellow level of each pixel (the map of the box).
    map: Vec<f32>,
    /// The strict yellow level of each pixel (the map of the arrow).
    strict: Vec<f32>,
    /// The sum of the yellow map over each rectangle from the top left corner.
    sum_yellow: Vec<f64>,
    /// The sum of green minus red over each rectangle from the top left corner.
    sum_plates: Vec<i32>,
    /// The band sums of the box score for the lines of one row place (see `fill_bands`).
    bands: Vec<f64>,
    /// The window means of one side of a box.
    windows: Vec<f64>,
    /// The smoothed column means of green minus red in the lines of one box.
    columns: Vec<f32>,
    /// The column means before the smoothing.
    means: Vec<f32>,
    /// The arrow values of single columns.
    arrow: Vec<f32>,
}

impl FeedMaps {
    pub(crate) fn new(rule: &KillFeedRule) -> Self {
        let mut level_l = [0.0f32; 256];
        let mut level_b = [0.0f32; 256];
        let mut level_strict = [0.0f32; 256];
        for v in 0..256usize {
            level_l[v] = ((v as f32 - rule.yellow_l_min) / rule.yellow_l_range).clamp(0.0, 1.0);
            let b = v as f32 - 128.0;
            level_b[v] = ((b - rule.yellow_b_min) / rule.yellow_b_range).clamp(0.0, 1.0);
            level_strict[v] =
                ((b - rule.yellow_strict_b_min) / rule.yellow_b_range).clamp(0.0, 1.0);
        }
        let (w, h) = (rule.width as usize, rule.height as usize);
        FeedMaps {
            lab: Lab::new(),
            level_l,
            level_b,
            level_strict,
            picture: vec![0; w * h * 3],
            map: vec![0.0; w * h],
            strict: vec![0.0; w * h],
            sum_yellow: vec![0.0; (w + 1) * (h + 1)],
            sum_plates: vec![0; (w + 1) * (h + 1)],
            bands: Vec::new(),
            windows: Vec::new(),
            columns: Vec::new(),
            means: Vec::new(),
            arrow: Vec::new(),
        }
    }

    /// Finds the best box of each zone of each row place in [`FeedMaps::picture`], with its
    /// features. It reads the lines of the picture up to [`KillFeedRule::rows_used`] only.
    pub(crate) fn features(&mut self, rule: &KillFeedRule, out: &mut Vec<[BoxFeatures; 2]>) {
        self.maps(rule);
        out.clear();
        out.resize(rule.slots as usize, [BoxFeatures::default(); 2]);
        let w = rule.width as usize;
        let stride = w + 1;
        let bh = rule.box_height as i32;
        let (t, inset) = (rule.box_line as i32, rule.box_inset as i32);
        let wi = w as i32;
        let limit = rule.feature_score();
        for (k, slot) in out.iter_mut().enumerate() {
            let Some((ylo, yhi)) = rule.slot_rows(k as u32) else {
                continue;
            };
            self.fill_bands(rule, ylo, yhi);
            // (score, x0, y0, width) of the best box of each zone, as `box_features` keeps it.
            let mut best: [Option<(f64, i32, i32, i32)>; 2] = [None, None];
            for &bw in &rule.box_widths {
                let bw = bw as i32;
                if bw >= wi || bh <= 2 * inset.max(t) || bw <= 2 * inset.max(t) {
                    continue;
                }
                let frame = f64::from(bw * bh - (bw - 2 * t) * (bh - 2 * t));
                let core_area = f64::from((bw - 2 * inset) * (bh - 2 * inset));
                // The first largest score of each zone, in the order of the lines, then the
                // columns. The centre x grows with x0, so zone 0 is the first columns.
                let columns = wi - bw;
                let split = (0..columns)
                    .find(|&x0| centre_x(rule, x0, bw) > rule.split_x)
                    .unwrap_or(columns);
                let mut zone: [Option<(f64, i32, i32)>; 2] = [None, None];
                for y0 in ylo..=yhi {
                    let band = &self.bands[(y0 - ylo) as usize * 3 * stride..][..3 * stride];
                    let (outer, rest) = band.split_at(stride);
                    let (inner, core) = rest.split_at(stride);
                    let score = |x0: i32| {
                        let x = x0 as usize;
                        let (bw, t, inset) = (bw as usize, t as usize, inset as usize);
                        let o = outer[x + bw] - outer[x];
                        let i = inner[x + bw - t] - inner[x + t];
                        let c = core[x + bw - inset] - core[x + inset];
                        (o - i) / frame - c / core_area
                    };
                    for (z, range) in [(0, 0..split), (1, split..columns)] {
                        for x0 in range {
                            let s = score(x0);
                            if zone[z].is_none_or(|(b, _, _)| s > b) {
                                zone[z] = Some((s, x0, y0));
                            }
                        }
                    }
                }
                for z in 0..2 {
                    // An empty zone: the prototype takes the first value of its masked map (-1).
                    let (s, x0, y0) = zone[z].unwrap_or((-1.0, 0, ylo));
                    if best[z].is_none_or(|(b, ..)| s > b) {
                        best[z] = Some((s, x0, y0, bw));
                    }
                }
            }
            for (z, found) in best.into_iter().enumerate() {
                let Some((score, x0, y0, width)) = found else {
                    continue;
                };
                let mut b = BoxFeatures {
                    score,
                    x0,
                    y0,
                    width,
                    ..BoxFeatures::default()
                };
                if score >= limit {
                    self.box_values(rule, &mut b);
                }
                slot[z] = b;
            }
        }
    }

    /// The yellow maps, green minus red and the sums of the lines that the rule reads.
    fn maps(&mut self, rule: &KillFeedRule) {
        let w = rule.width as usize;
        let stride = w + 1;
        for y in 0..rule.rows_used() {
            let pixels = self.picture[y * w * 3..][..w * 3].as_chunks::<3>().0;
            let map = &mut self.map[y * w..][..w];
            let strict = &mut self.strict[y * w..][..w];
            for ((level, strict), px) in map.iter_mut().zip(strict.iter_mut()).zip(pixels) {
                // The yellow level is 0 for a dark pixel: the rule computes b only for the pixels
                // that pass the test of L, then a only for those that pass the test of b. The
                // strict map has a higher limit of b, so it is 0 where the map of the box is 0.
                let fy = self.lab.f(px, 1);
                let level_l = self.level_l[usize::from(Lab::l(fy))];
                *level = 0.0;
                *strict = 0.0;
                if level_l > 0.0 {
                    let b = usize::from(Lab::b(fy, self.lab.f(px, 2)));
                    let level_b = self.level_b[b];
                    if level_b > 0.0 {
                        let a = f32::from(Lab::a(self.lab.f(px, 0), fy)) - 128.0;
                        if a < rule.yellow_a_below && a > rule.yellow_a_above {
                            *level = level_b * level_l;
                            *strict = self.level_strict[b] * level_l;
                        }
                    }
                }
            }
            let (above, here) = self.sum_yellow[y * stride..][..2 * stride].split_at_mut(stride);
            let mut run = 0.0f64;
            for ((sum, prev), &level) in here[1..].iter_mut().zip(&above[1..]).zip(map.iter()) {
                run += f64::from(level);
                *sum = prev + run;
            }
            let (above, here) = self.sum_plates[y * stride..][..2 * stride].split_at_mut(stride);
            let mut run = 0i32;
            for ((sum, prev), px) in here[1..].iter_mut().zip(&above[1..]).zip(pixels) {
                run += i32::from(px[1]) - i32::from(px[2]);
                *sum = prev + run;
            }
        }
    }

    /// For each top line `y0` from `ylo` to `yhi`: the sums of the yellow map over the lines of
    /// the frame band, the inner band and the core band of the box, from column 0 to each
    /// column (`bands`, 3 arrays of `width + 1` for each line). A box sum is then the difference
    /// of 2 values. The sums of the yellow map are exact in double precision (each yellow level
    /// is a multiple of 2^-33, each sum is below 2^17), so this order gives the same bits as the
    /// 4 corners of the prototype.
    fn fill_bands(&mut self, rule: &KillFeedRule, ylo: i32, yhi: i32) {
        let stride = rule.width as usize + 1;
        let bh = rule.box_height as usize;
        let (t, inset) = (rule.box_line as usize, rule.box_inset as usize);
        self.bands.clear();
        let sums = &self.sum_yellow;
        let row = |y: usize| &sums[y * stride..][..stride];
        for y0 in ylo as usize..=yhi as usize {
            let bands = [
                (y0, y0 + bh),
                (y0 + t, (y0 + bh).saturating_sub(t)),
                (y0 + inset, (y0 + bh).saturating_sub(inset)),
            ];
            for (top, bottom) in bands {
                let (top, bottom) = (row(top), row(bottom.max(top)));
                self.bands
                    .extend(bottom.iter().zip(top).map(|(b, a)| b - a));
            }
        }
    }

    /// The sum of green minus red from column `x0` to `x1` and line `y0` to `y1` (the last
    /// column and line not included).
    fn plate_sum(&self, rule: &KillFeedRule, x0: i32, y0: i32, x1: i32, y1: i32) -> i32 {
        let stride = rule.width as usize + 1;
        let at = |x: i32, y: i32| self.sum_plates[y as usize * stride + x as usize];
        at(x1, y1) - at(x1, y0) - at(x0, y1) + at(x0, y0)
    }

    /// Steps 2 to 4 for one box: the colour windows and the plate boundary on each side, and
    /// the arrow value at each end.
    fn box_values(&mut self, rule: &KillFeedRule, b: &mut BoxFeatures) {
        let (w, h) = (rule.width as i32, rule.height as i32);
        let used = rule.rows_used() as i32;
        let (ya, yb) = (b.y0 + PLATE_LINES.0, b.y0 + PLATE_LINES.1);
        let (ww, ws) = (rule.window.max(1), rule.window_step.max(1));
        if yb <= used && ww <= w {
            self.smooth_columns(rule, ya, yb);
            let area = f64::from(ww * (yb - ya));
            // Right of the box: windows from the box outwards.
            let first = b.x0 + b.width + WINDOW_GAP;
            let last = (w - ww).min(b.x0 + b.width + rule.window_reach);
            let starts: Vec<i32> = (first..=last).step_by(ws as usize).collect();
            b.plates[0] = self.plates(rule, &starts, first, ya, yb, area, 1);
            // Left of the box.
            let first = b.x0 - ww - WINDOW_GAP;
            let stop = (-1).max(b.x0 - rule.window_reach);
            let starts: Vec<i32> = std::iter::successors(Some(first), |s| Some(s - ws))
                .take_while(|&s| s > stop)
                .filter(|&s| s >= 0)
                .collect();
            b.plates[1] = self.plates(rule, &starts, first, ya, yb, area, -1);
        }
        let (top, bottom) = (b.y0 + ARROW_LINES.0, b.y0 + ARROW_LINES.1);
        let gaps = (
            (b.y0 + ARROW_GAPS.0).max(0),
            (b.y0 + ARROW_GAPS.1).min(h - 1),
        );
        let n8 = rule.arrow_width.max(1) as i32;
        let length = w - n8 + 1;
        if bottom > used || top >= bottom || gaps.1 >= used || length <= 0 {
            return;
        }
        let kill = (
            0.max(b.x0 - rule.kill_arrow_reach),
            length.min(b.x0 + rule.kill_arrow_reach + 1),
        );
        let right = b.x0 + b.width;
        let death = (
            0.max(right + rule.death_arrow_reach.0),
            length.min(right + rule.death_arrow_reach.1 + 1),
        );
        for (index, (a0, a1)) in [kill, death].into_iter().enumerate() {
            if a1 > a0 {
                b.arrow[index] = self.arrow_max(rule, (top, bottom), gaps, (a0, a1), n8);
            }
        }
    }

    /// The column means of green minus red of lines `ya` to `yb` (single precision, as
    /// `GR[ya:yb].mean(0)`), smoothed over [`PLATE_SMOOTH`] columns as `np.convolve(..., "same")`:
    /// each smoothed value is the single precision sum, from left to right, of the single
    /// precision products of the means and 1/9. At the 4 columns of each end the prototype adds
    /// the products in double precision.
    fn smooth_columns(&mut self, rule: &KillFeedRule, ya: i32, yb: i32) {
        let w = rule.width as i32;
        let lines = (yb - ya) as f32;
        self.means.clear();
        for x in 0..w {
            let sum = self.plate_sum(rule, x, ya, x + 1, yb);
            self.means.push(sum as f32 / lines);
        }
        let k = 1.0f32 / PLATE_SMOOTH as f32;
        let half = (PLATE_SMOOTH / 2) as i32;
        self.columns.clear();
        for c in 0..w {
            let (lo, hi) = ((c - half).max(0), (c + half).min(w - 1));
            let products = self.means[lo as usize..=hi as usize].iter().map(|&m| m * k);
            let value = if hi - lo + 1 == PLATE_SMOOTH as i32 {
                products.fold(0.0f32, |sum, p| sum + p)
            } else {
                products.fold(0.0f64, |sum, p| sum + f64::from(p)) as f32
            };
            self.columns.push(value);
        }
    }

    /// The ally window and the enemy window of the windows that start at `starts`, and the
    /// plate boundary between them. `dir` is 1 right of the box and -1 left of it.
    #[allow(clippy::too_many_arguments)]
    fn plates(
        &mut self,
        rule: &KillFeedRule,
        starts: &[i32],
        first: i32,
        ya: i32,
        yb: i32,
        area: f64,
        dir: i32,
    ) -> Plates {
        if starts.is_empty() {
            return Plates::default();
        }
        let ww = rule.window.max(1);
        self.windows.clear();
        for &s in starts {
            let sum = self.plate_sum(rule, s, ya, s + ww, yb);
            self.windows.push(f64::from(sum) / area);
        }
        let ws = rule.window_step.max(1);
        let (mut hi, mut lo) = (0usize, 0usize);
        for (i, &m) in self.windows.iter().enumerate() {
            if m > self.windows[hi] {
                hi = i;
            }
            if m < self.windows[lo] {
                lo = i;
            }
        }
        let ally = self.windows[hi] as f32;
        let enemy = self.windows[lo] as f32;
        let (ally_at, enemy_at) = (ws * hi as i32, ws * lo as i32);
        // The middle of the 2 values: the stored single precision values, added in single
        // precision, then halved in double precision.
        let level = f64::from(ally + enemy) / 2.0;
        let xa = first + dir * ally_at + ww / 2;
        let xe = first + dir * enemy_at + ww / 2;
        let step = if xe >= xa { 1 } else { -1 };
        let mut c = xa;
        let mut boundary = -1;
        loop {
            if 0 <= c
                && (c as usize) < self.columns.len()
                && f64::from(self.columns[c as usize]) < level
            {
                boundary = c;
                break;
            }
            if c == xe {
                break;
            }
            c += step;
        }
        Plates {
            ally,
            enemy,
            ally_at,
            enemy_at,
            boundary,
        }
    }

    /// The arrow value: the largest mean of `n8` columns in a row whose first column is from
    /// `a0` to `a1` (not included). A column has the mean of the strict yellow map over the
    /// lines `top` to `bottom`, minus the larger strict yellow level of the 2 gap lines.
    fn arrow_max(
        &mut self,
        rule: &KillFeedRule,
        (top, bottom): (i32, i32),
        (gap_above, gap_below): (i32, i32),
        (a0, a1): (i32, i32),
        n8: i32,
    ) -> f32 {
        let w = rule.width as usize;
        let lines = (bottom - top) as f32;
        let (c0, c1) = (a0 as usize, (a1 + n8 - 1) as usize);
        self.arrow.clear();
        for x in c0..c1 {
            let mut sum = 0.0f32;
            for y in top..bottom {
                sum += self.strict[y as usize * w + x];
            }
            let gap = self.strict[gap_above as usize * w + x]
                .max(self.strict[gap_below as usize * w + x]);
            self.arrow.push(sum / lines - gap);
        }
        let k = 1.0f32 / n8 as f32;
        let mut best = f32::NEG_INFINITY;
        for start in 0..(a1 - a0) as usize {
            let value = self.arrow[start..start + n8 as usize]
                .iter()
                .fold(0.0f32, |sum, &q| sum + q * k);
            if value > best {
                best = value;
            }
        }
        best
    }
}

/// The x of the centre of a box as a fraction of the frame, in the order of the prototype.
fn centre_x(rule: &KillFeedRule, x0: i32, bw: i32) -> f64 {
    FEED_REGION.x
        + FEED_REGION.width * (f64::from(x0) + f64::from(bw) / 2.0) / f64::from(rule.width)
}

/// The sum of single precision values in the order of NumPy (pairwise summation with 8
/// accumulators), so that a mean has the same last bit as in the prototype.
pub(crate) fn pairwise_sum(values: &[f32]) -> f32 {
    let n = values.len();
    if n < 8 {
        values.iter().fold(0.0f32, |sum, &v| sum + v)
    } else if n <= 128 {
        let mut r = [0.0f32; 8];
        r.copy_from_slice(&values[..8]);
        let mut i = 8;
        while i < n - n % 8 {
            for (j, acc) in r.iter_mut().enumerate() {
                *acc += values[i + j];
            }
            i += 8;
        }
        let mut sum = ((r[0] + r[1]) + (r[2] + r[3])) + ((r[4] + r[5]) + (r[6] + r[7]));
        for &v in &values[i..] {
            sum += v;
        }
        sum
    } else {
        let half = n / 2;
        let half = half - half % 8;
        pairwise_sum(&values[..half]) + pairwise_sum(&values[half..])
    }
}

/// One own row of one sample (`own_rows` of the prototype), with the numbers of its box for the
/// evidence of a highlight.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct OwnRow {
    /// The top line of the box.
    pub y: i32,
    /// The plate boundary, -1 if none.
    pub plate: i32,
    /// Kill or death.
    pub side: Side,
    /// The box has the arrow (a strong sample).
    pub strong: bool,
    /// The box score (single precision, as stored).
    pub score: f32,
    /// The arrow value at the own end.
    pub arrow: f32,
    /// The mean of the ally window on the own side.
    pub ally: f32,
    /// The mean of the enemy window on the own side.
    pub enemy: f32,
}

/// The class of one box (`classify` of the prototype).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Class {
    /// A kill box with the arrow (`K`).
    StrongKill,
    /// A kill box with no arrow (`k`).
    WeakKill,
    /// A death box with the arrow (`D`).
    StrongDeath,
    /// A death box with no arrow (`d`).
    WeakDeath,
    /// The plates on both sides (`S`).
    Both,
}

impl Class {
    /// The character of the prototype, for its sort order.
    fn letter(self) -> u8 {
        match self {
            Class::StrongKill => b'K',
            Class::WeakKill => b'k',
            Class::StrongDeath => b'D',
            Class::WeakDeath => b'd',
            Class::Both => b'S',
        }
    }

    fn side(self) -> Option<Side> {
        match self {
            Class::StrongKill | Class::WeakKill => Some(Side::Kill),
            Class::StrongDeath | Class::WeakDeath => Some(Side::Death),
            Class::Both => None,
        }
    }
}

/// `classify` of the prototype for a box with the least box score `box_score`. The prototype
/// computes the colours only for a box with a score of its limit or more (in double precision),
/// and then compares the stored single precision score with the limit: both must pass.
fn classify(rule: &KillFeedRule, b: &BoxFeatures, box_score: f64) -> Option<Class> {
    if b.score < box_score || f64::from(b.score as f32) < box_score {
        return None;
    }
    let order = |p: &Plates| {
        f64::from(p.ally) >= rule.ally_window
            && f64::from(p.enemy) <= rule.enemy_window
            && p.ally_at < p.enemy_at
    };
    match (order(&b.plates[0]), order(&b.plates[1])) {
        (true, true) => Some(Class::Both),
        (true, false) if f64::from(b.arrow[0]) >= rule.kill_arrow => Some(Class::StrongKill),
        (true, false) => Some(Class::WeakKill),
        (false, true) if f64::from(b.arrow[1]) >= rule.death_arrow => Some(Class::StrongDeath),
        (false, true) => Some(Class::WeakDeath),
        (false, false) => None,
    }
}

/// Step 2 and 5: the own rows of one sample for the least box score `box_score`, sorted by
/// their top. A row with the own mark at both ends (one box with the plates on both sides, or a
/// kill box and a death box closer than [`KillFeedRule::self_row`] in y) is neither a kill nor a
/// death: each box near it goes away. Then one box for each row: boxes closer than
/// [`KillFeedRule::row_merge`] in y keep only the box with the higher score. A port of
/// `own_rows`.
pub(crate) fn own_rows(
    rule: &KillFeedRule,
    boxes: &[[BoxFeatures; 2]],
    box_score: f64,
    out: &mut Vec<OwnRow>,
) {
    out.clear();
    // (class, row) of each box that passes, in the order of the row places and the zones.
    let mut candidates: Vec<(Class, OwnRow)> = Vec::new();
    for b in boxes.iter().flatten() {
        let Some(class) = classify(rule, b, box_score) else {
            continue;
        };
        let side = class.side().unwrap_or(Side::Kill);
        let own = b.plates[side as usize];
        candidates.push((
            class,
            OwnRow {
                y: b.y0,
                plate: own.boundary,
                side,
                strong: matches!(class, Class::StrongKill | Class::StrongDeath),
                score: b.score as f32,
                arrow: b.arrow[side as usize],
                ally: own.ally,
                enemy: own.enemy,
            },
        ));
    }
    if candidates.is_empty() {
        return;
    }
    let near = |a: i32, b: i32| ((a - b).abs() as f32) < rule.self_row;
    let self_rows: Vec<i32> = candidates
        .iter()
        .filter(|(c, q)| {
            c.side() == Some(Side::Kill)
                && candidates
                    .iter()
                    .any(|(d, r)| d.side() == Some(Side::Death) && near(q.y, r.y))
        })
        .chain(candidates.iter().filter(|(c, _)| *c == Class::Both))
        .map(|(_, q)| q.y)
        .collect();
    candidates.retain(|(c, q)| *c != Class::Both && !self_rows.iter().any(|&y| near(q.y, y)));
    // `cand.sort(reverse=True)` of the tuples (score, y, letter, plate boundary).
    candidates.sort_by(|(c, q), (d, r)| {
        r.score
            .total_cmp(&q.score)
            .then(r.y.cmp(&q.y))
            .then(d.letter().cmp(&c.letter()))
            .then(r.plate.cmp(&q.plate))
    });
    for (_, q) in candidates {
        if out.iter().all(|r| (q.y - r.y).abs() >= rule.row_merge) {
            out.push(q);
        }
    }
    out.sort_by_key(|q| (q.y, q.plate, q.side, q.strong));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pairwise_sum_has_the_last_bit_of_numpy() {
        // `np.full(n, 0.1, np.float32).sum()` in NumPy 1.26. A sum in a row gives other bits:
        // 1.8000003, 3.199999 and 3.4999988.
        for (n, numpy) in [(18, 1.800_000_1f32), (32, 3.2), (35, 3.499_999_8)] {
            assert_eq!(
                pairwise_sum(&vec![0.1f32; n]).to_bits(),
                numpy.to_bits(),
                "{n}"
            );
        }
    }
}
