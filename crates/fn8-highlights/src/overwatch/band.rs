//! The view test of the band part (`view_step` of the reference): the lower edge of the dark
//! top band of a view that is not the play of the player.

use super::OverwatchRule;

/// The grey value of OpenCV for 8 bits (`COLOR_BGR2GRAY`: weights 0.114, 0.587 and 0.299 in
/// 15-bit fixed point, rounded). Equal to OpenCV for each of the 16,777,216 colours (the test
/// `private_overwatch_gray_is_bit_exact_with_opencv`).
pub(crate) fn gray(b: u8, g: u8, r: u8) -> u8 {
    ((u32::from(b) * 3735 + u32::from(g) * 19235 + u32::from(r) * 9798 + (1 << 14)) >> 15) as u8
}

/// The work buffers of the view test, kept between samples.
#[derive(Debug, Default)]
pub(crate) struct BandMaps {
    gray: Vec<u8>,
    /// For each line `y`: the sum of the grey values of the lines `y` to `y + step_up - 1`,
    /// for each column (whole numbers: exact in `f32`).
    sums: Vec<f32>,
}

impl BandMaps {
    /// The largest count of the columns of one line with a step, and that line (the first line
    /// with this count). The step share is the count divided by `width`.
    pub(crate) fn step(
        &mut self,
        rule: &OverwatchRule,
        bgr: &[u8],
        (width, height): (u32, u32),
    ) -> (u32, u32) {
        let (w, h) = (width as usize, height as usize);
        self.gray.clear();
        self.gray.extend(
            bgr[..w * h * 3]
                .as_chunks::<3>()
                .0
                .iter()
                .map(|p| gray(p[0], p[1], p[2])),
        );
        let (n, gap) = (rule.step_up as usize, rule.step_gap as usize);
        let (mut best, mut at) = (0u32, rule.band_rows.0);
        if n == 0 || w == 0 || n > h {
            return (best, at);
        }
        self.sums.clear();
        self.sums.resize((h - n + 1) * w, 0.0);
        for (y, sum) in self.sums.chunks_exact_mut(w).enumerate() {
            for line in self.gray[y * w..(y + n) * w].chunks_exact(w) {
                for (s, &g) in sum.iter_mut().zip(line) {
                    *s += f32::from(g);
                }
            }
        }
        let count = n as f32;
        for y in rule.band_rows.0 as usize..rule.band_rows.1 as usize {
            // The lines above the edge and below it must be inside the picture.
            if y < gap + n || y + gap + n > h {
                continue;
            }
            let above = &self.sums[(y - gap - n) * w..][..w];
            let below = &self.sums[(y + gap) * w..][..w];
            let steps = above
                .iter()
                .zip(below)
                .filter(|&(&a, &b)| {
                    let (above, below) = (a / count, b / count);
                    below - above >= rule.step_min.max(rule.step_rel * below)
                })
                .count() as u32;
            if steps > best {
                best = steps;
                at = y as u32;
            }
        }
        (best, at)
    }
}
