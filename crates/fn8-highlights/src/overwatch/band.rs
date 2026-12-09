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
        if n == 0 || w == 0 {
            return (best, at);
        }
        let mean = |from: usize, x: usize| {
            let sum: f32 = (from..from + n)
                .map(|y| f32::from(self.gray[y * w + x]))
                .sum();
            sum / n as f32
        };
        for y in rule.band_rows.0 as usize..rule.band_rows.1 as usize {
            // The lines above the edge and below it must be inside the picture.
            if y < gap + n || y + gap + n > h {
                continue;
            }
            let count = (0..w)
                .filter(|&x| {
                    let above = mean(y - gap - n, x);
                    let below = mean(y + gap, x);
                    below - above >= rule.step_min.max(rule.step_rel * below)
                })
                .count() as u32;
            if count > best {
                best = count;
                at = y as u32;
            }
        }
        (best, at)
    }
}
