//! Steps 2 to 5 of the rule: the own mark boxes in the row places of one picture, and the rows of
//! the player. A port of `feed_slots` (`det.py`) and `rows` (`rules.py`) of the prototype. The
//! values follow the float types of the prototype (single precision for the yellow map and the
//! stored box values, double precision for the sums), so that the Rust rule finds the same boxes.

use crate::lab::Lab;
use crate::region::FEED_REGION;
use crate::rule::KillFeedRule;

/// The kill side of a row place (the box left of x 0.93).
pub(crate) const KILL: usize = 0;
/// The death side of a row place (the box right of x 0.93).
pub(crate) const DEATH: usize = 1;

/// The best box of one side of one row place. The values are single precision, as the prototype
/// stored them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct SlotBox {
    /// The box score: the mean yellow level of the frame minus the mean of the core.
    pub score: f32,
    /// The x of the box centre, as a fraction of the frame.
    pub x: f32,
    /// The share of ally colour in the strip next to the box.
    pub ally: f32,
    /// The yellow level of the weakest side of the box.
    pub side: f32,
    /// The top row of the box in the picture of the rule.
    pub top: f32,
}

/// The buffers of one picture: the picture of the rule in BGR, the yellow map, and the 2 sums.
#[derive(Debug)]
pub(crate) struct FeedMaps {
    lab: Lab,
    /// The brightness level of the yellow test for each L.
    level_l: [f32; 256],
    /// The yellow level of the yellow test for each b (with 128 added).
    level_b: [f32; 256],
    /// The picture of the rule, BGR.
    pub picture: Vec<u8>,
    /// The yellow level of each pixel.
    map: Vec<f32>,
    /// The sum of the yellow map over each rectangle from the top left corner.
    sum_yellow: Vec<f64>,
    /// The count of ally colour pixels over each rectangle from the top left corner.
    sum_ally: Vec<u32>,
    /// The band sums of the box score for the rows of one row place (see `fill_bands`).
    bands: Vec<f64>,
    /// The values of one side in the side test.
    side: Vec<f32>,
}

impl FeedMaps {
    pub(crate) fn new(rule: &KillFeedRule) -> Self {
        let mut level_l = [0.0f32; 256];
        let mut level_b = [0.0f32; 256];
        for v in 0..256usize {
            level_l[v] = ((v as f32 - rule.yellow_l_min) / rule.yellow_l_range).clamp(0.0, 1.0);
            let b = v as f32 - 128.0;
            level_b[v] = ((b - rule.yellow_b_min) / rule.yellow_b_range).clamp(0.0, 1.0);
        }
        let (w, h) = (rule.width as usize, rule.height as usize);
        FeedMaps {
            lab: Lab::new(),
            level_l,
            level_b,
            picture: vec![0; w * h * 3],
            map: vec![0.0; w * h],
            sum_yellow: vec![0.0; (w + 1) * (h + 1)],
            sum_ally: vec![0; (w + 1) * (h + 1)],
            bands: Vec::new(),
            side: Vec::new(),
        }
    }

    /// Finds the best box of each side of each row place in [`FeedMaps::picture`]. It reads the
    /// rows of the picture up to [`KillFeedRule::rows_used`] only.
    pub(crate) fn slots(&mut self, rule: &KillFeedRule, out: &mut Vec<[SlotBox; 2]>) {
        let w = rule.width as usize;
        let stride = w + 1;
        // The yellow map, the ally mask and their sums.
        for y in 0..rule.rows_used() {
            let pixels = self.picture[y * w * 3..][..w * 3].as_chunks::<3>().0;
            let map = &mut self.map[y * w..][..w];
            for (level, px) in map.iter_mut().zip(pixels) {
                // The yellow level is 0 for a dark pixel: the rule computes b only for the pixels
                // that pass the test of L, then a only for those that pass the test of b.
                let fy = self.lab.f(px, 1);
                let level_l = self.level_l[usize::from(Lab::l(fy))];
                *level = 0.0;
                if level_l > 0.0 {
                    let level_b = self.level_b[usize::from(Lab::b(fy, self.lab.f(px, 2)))];
                    if level_b > 0.0 {
                        let a = f32::from(Lab::a(self.lab.f(px, 0), fy)) - 128.0;
                        if a < rule.yellow_a_below && a > rule.yellow_a_above {
                            *level = level_b * level_l;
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
            let (above, here) = self.sum_ally[y * stride..][..2 * stride].split_at_mut(stride);
            let mut run = 0u32;
            for ((sum, prev), px) in here[1..].iter_mut().zip(&above[1..]).zip(pixels) {
                let (b, g, r) = (i16::from(px[0]), i16::from(px[1]), i16::from(px[2]));
                run += u32::from(
                    g - r >= rule.ally_green_over_red && b - r >= rule.ally_blue_over_red,
                );
                *sum = prev + run;
            }
        }

        out.clear();
        out.resize(rule.slots as usize, [SlotBox::default(); 2]);
        let bh = rule.box_height as i32;
        let (t, inset) = (rule.box_line as i32, rule.box_inset as i32);
        let wi = w as i32;
        for (k, slot) in out.iter_mut().enumerate() {
            let Some((ylo, yhi)) = rule.slot_rows(k as u32) else {
                continue;
            };
            self.fill_bands(rule, ylo, yhi);
            for &bw in &rule.box_widths {
                let bw = bw as i32;
                if bw >= wi {
                    continue;
                }
                let frame = f64::from(bw * bh - (bw - 2 * t) * (bh - 2 * t));
                let core_area = f64::from((bw - 2 * inset) * (bh - 2 * inset));
                // The first largest score of each side, in the order of the rows, then the
                // columns. The centre x grows with x0, so the kill side is the first columns.
                let columns = wi - bw;
                let split = (0..columns)
                    .find(|&x0| centre_x(rule, x0, bw) > rule.kill_max_x)
                    .unwrap_or(columns);
                let mut best: [Option<(f64, i32, i32)>; 2] = [None, None];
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
                    for (side, range) in [(KILL, 0..split), (DEATH, split..columns)] {
                        for x0 in range {
                            let s = score(x0);
                            if best[side].is_none_or(|(b, _, _)| s > b) {
                                best[side] = Some((s, x0, y0));
                            }
                        }
                    }
                }
                for (side, found) in best.into_iter().enumerate() {
                    let Some((score, x0, y0)) = found else {
                        continue;
                    };
                    if score <= f64::from(slot[side].score) {
                        continue;
                    }
                    slot[side] = SlotBox {
                        score: score as f32,
                        x: centre_x(rule, x0, bw) as f32,
                        ally: self.ally_share(rule, side, x0, y0, bw) as f32,
                        side: self.weakest_side(rule, x0, y0, bw),
                        top: y0 as f32,
                    };
                }
            }
        }
    }

    /// For each top row `y0` from `ylo` to `yhi`: the sums of the yellow map over the rows of
    /// the frame band, the inner band and the core band of the box, from column 0 to each column
    /// (`bands`, 3 arrays of `width + 1` for each row). A box sum is then the difference of 2
    /// values. The sums of the yellow map are exact in double precision (each yellow level is a
    /// multiple of 2^-33, each sum is below 2^17), so this order gives the same bits as the 4
    /// corners of the prototype.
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
                (y0 + t, y0 + bh - t),
                (y0 + inset, y0 + bh - inset),
            ];
            for (top, bottom) in bands {
                let (top, bottom) = (row(top), row(bottom));
                self.bands
                    .extend(bottom.iter().zip(top).map(|(b, a)| b - a));
            }
        }
    }

    /// The share of ally colour in the strip right of a kill box or left of a death box.
    fn ally_share(&self, rule: &KillFeedRule, side: usize, x0: i32, y0: i32, bw: i32) -> f64 {
        let (w, h) = (rule.width as i32, rule.height as i32);
        let (a0, a1) = if side == KILL {
            let a0 = x0 + bw + rule.ally_gap_kill;
            (a0, a0 + rule.ally_strip)
        } else {
            let a1 = x0 - rule.ally_gap_death;
            (a1 - rule.ally_strip, a1)
        };
        let (a0, a1) = (a0.max(0), a1.min(w));
        let (r0, r1) = (
            (y0 + rule.ally_row_top).clamp(0, h),
            (y0 + rule.ally_row_bottom).clamp(0, h),
        );
        if a1 <= a0 || r1 <= r0 {
            return 0.0;
        }
        let stride = rule.width as usize + 1;
        let at = |x: i32, y: i32| i64::from(self.sum_ally[y as usize * stride + x as usize]);
        let count = at(a1, r1) - at(a1, r0) - at(a0, r1) + at(a0, r0);
        count as f64 / f64::from((a1 - a0) * (r1 - r0))
    }

    /// The yellow level of the weakest of the 4 sides of a box: for each side, the mean over its
    /// length of the largest level across its depth.
    fn weakest_side(&mut self, rule: &KillFeedRule, x0: i32, y0: i32, bw: i32) -> f32 {
        let w = rule.width as usize;
        let (x0, y0, bw, bh) = (
            x0 as usize,
            y0 as usize,
            bw as usize,
            rule.box_height as usize,
        );
        let d = rule.side_depth;
        if bw <= 2 * d || bh <= 2 * d {
            return 0.0;
        }
        let map = &self.map;
        let at = |x: usize, y: usize| map[(y0 + y) * w + x0 + x];
        let mut weakest = f32::INFINITY;
        let mut take = |values: &mut Vec<f32>| {
            let mean = (f64::from(pairwise_sum(values)) / values.len() as f64) as f32;
            if mean < weakest {
                weakest = mean;
            }
            values.clear();
        };
        let values = &mut self.side;
        values.clear();
        for rows in [0..d, bh - d..bh] {
            for x in d..bw - d {
                values.push(
                    rows.clone()
                        .map(|y| at(x, y))
                        .fold(f32::NEG_INFINITY, f32::max),
                );
            }
            take(values);
        }
        for cols in [0..d, bw - d..bw] {
            for y in d..bh - d {
                values.push(
                    cols.clone()
                        .map(|x| at(x, y))
                        .fold(f32::NEG_INFINITY, f32::max),
                );
            }
            take(values);
        }
        weakest
    }
}

/// The x of the centre of a box as a fraction of the frame, in the order of the prototype.
fn centre_x(rule: &KillFeedRule, x0: i32, bw: i32) -> f64 {
    FEED_REGION.x
        + FEED_REGION.width * (f64::from(x0) + f64::from(bw) / 2.0) / f64::from(rule.width)
}

/// The sum of single precision values in the order of NumPy (pairwise summation with 8
/// accumulators), so that a mean has the same last bit as in the prototype.
fn pairwise_sum(values: &[f32]) -> f32 {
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

/// Step 3 to 5: the tops of the kill rows and of the death rows of the player in one picture. A
/// row with the own mark on both sides (a kill box and a death box closer than
/// [`KillFeedRule::self_row`] in y) is neither: each box near it goes away. Then one box for each
/// row: boxes closer than [`KillFeedRule::row_merge`] in y keep only the box with the higher
/// score. A port of `rows4` (`rules2.py`, with no outline).
pub(crate) fn rows(
    rule: &KillFeedRule,
    slots: &[[SlotBox; 2]],
    kills: &mut Vec<i32>,
    deaths: &mut Vec<i32>,
) {
    let passes = |b: &SlotBox, strong: f64, score: f64, ally: f64, side: f64| {
        let (s, a, d) = (f64::from(b.score), f64::from(b.ally), f64::from(b.side));
        s >= strong || (s >= score && a >= ally && d >= side)
    };
    let second_kill = |b: &SlotBox| {
        f64::from(b.score) >= rule.second_kill_score && f64::from(b.ally) >= rule.second_kill_ally
    };
    let mut candidates: Vec<(f32, f32, usize)> = Vec::with_capacity(slots.len() * 2);
    for slot in slots {
        let k = &slot[KILL];
        if passes(
            k,
            rule.kill_strong,
            rule.kill_score,
            rule.kill_ally,
            rule.kill_side,
        ) || second_kill(k)
        {
            candidates.push((k.score, k.top, KILL));
        }
        let d = &slot[DEATH];
        let x = f64::from(d.x);
        if rule.death_min_x <= x
            && x <= rule.death_max_x
            && passes(
                d,
                rule.death_strong,
                rule.death_score,
                rule.death_ally,
                rule.death_side,
            )
        {
            candidates.push((d.score, d.top, DEATH));
        }
    }
    // Rows with the own mark on both sides: a kill box with a death box less than `self_row`
    // away in y. Most samples have none, so this allocates nothing.
    let near = |a: f32, b: f32| (a - b).abs() < rule.self_row;
    let self_rows: Vec<f32> = candidates
        .iter()
        .filter(|&&(_, y, side)| {
            side == KILL
                && candidates
                    .iter()
                    .any(|&(_, z, other)| other == DEATH && near(y, z))
        })
        .map(|&(_, y, _)| y)
        .collect();
    candidates.retain(|&(_, top, _)| !self_rows.iter().any(|&y| near(top, y)));
    candidates.sort_by(|a, b| {
        b.0.total_cmp(&a.0)
            .then(b.1.total_cmp(&a.1))
            .then(b.2.cmp(&a.2))
    });
    kills.clear();
    deaths.clear();
    let mut kept: Vec<f32> = Vec::with_capacity(candidates.len());
    for (_, top, side) in candidates {
        if kept
            .iter()
            .all(|&q| (top - q).abs() >= rule.row_merge as f32)
        {
            kept.push(top);
            if side == KILL {
                kills.push(top as i32)
            } else {
                deaths.push(top as i32)
            }
        }
    }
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
