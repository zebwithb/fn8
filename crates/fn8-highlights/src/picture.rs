//! The region picture that the recorder gives, and its scale to the size of the rule.

use fn8_types::Ticks;

/// One picture of a part of the frame that a detector reads ([`crate::PicturePart`]: the kill
/// feed region of Valorant, the notice part or the band part of Overwatch 2) in BGRA, 8 bits
/// for each channel, in the size of the capture (the kill feed of Valorant: 614x378 at 1080p,
/// 819x504 at 1440p). The alpha channel is not read.
#[derive(Clone, Copy, Debug)]
pub struct FeedPicture<'a> {
    /// The pixels, row after row. Row `y` starts at byte `y * stride`.
    pub bgra: &'a [u8],
    /// The width in pixels.
    pub width: u32,
    /// The height in pixels.
    pub height: u32,
    /// The bytes from the start of one row to the start of the next row (`width * 4` or more).
    pub stride: usize,
    /// The capture time of the picture.
    pub at: Ticks,
}

/// A picture that the detector cannot read. The detector ignores the sample and keeps its rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PictureError {
    /// The width or the height is 0.
    #[error("the picture has no pixels")]
    Empty,
    /// The stride is less than `width * 4`, or the buffer is shorter than the picture.
    #[error("the buffer does not hold the picture")]
    Buffer,
    /// The capture time is not later than the time of the last sample.
    #[error("the capture time is not later than the last sample")]
    Time,
    /// The pictures of one sample are not one picture for each part of the game, or they have
    /// other capture times.
    #[error("the pictures of the sample do not match the parts of the game")]
    Parts,
}

impl FeedPicture<'_> {
    /// Checks the size of the buffer.
    pub(crate) fn check(&self) -> Result<(), PictureError> {
        if self.width == 0 || self.height == 0 {
            return Err(PictureError::Empty);
        }
        let row = self.width as usize * 4;
        let need = (self.height as usize - 1)
            .checked_mul(self.stride)
            .and_then(|rows| rows.checked_add(row));
        if self.stride < row || need.is_none_or(|need| self.bgra.len() < need) {
            return Err(PictureError::Buffer);
        }
        Ok(())
    }
}

/// The source pixels and their weights for each pixel of one axis of the output (area
/// resampling: each output pixel is the mean of the source area that it covers). Each output
/// pixel has `per` entries; the unused entries have the weight 0.
#[derive(Debug, Default)]
struct Taps {
    per: usize,
    index: Vec<u32>,
    weight: Vec<u16>,
}

/// The bits of the fixed-point weight of one axis. The weights of one output pixel add up to
/// 2^8, so the vertical pass of 8-bit values fits 16 bits (255 x 256) and runs 8 lanes wide.
const WEIGHT_BITS: u32 = 8;

impl Taps {
    fn new(source: u32, output: u32) -> Self {
        let scale = f64::from(source) / f64::from(output);
        let one = f64::from(1u32 << WEIGHT_BITS);
        let mut pixels: Vec<Vec<(u32, u16)>> = Vec::with_capacity(output as usize);
        for o in 0..output {
            let start = f64::from(o) * scale;
            let end = start + scale;
            let mut taps = Vec::new();
            let mut s = start.floor();
            while s < end {
                let overlap = end.min(s + 1.0) - start.max(s);
                let weight = (overlap / scale * one).round() as u16;
                if weight > 0 {
                    taps.push(((s as u32).min(source - 1), weight));
                }
                s += 1.0;
            }
            // The weights add up to exactly 2^8: the largest weight takes the rounding error.
            let sum: u16 = taps.iter().map(|t| t.1).sum();
            let largest = taps.iter().map(|t| t.1).max().unwrap_or(0);
            if !taps.is_empty() && sum <= largest + (1 << WEIGHT_BITS) {
                if let Some(largest) = taps.iter_mut().max_by_key(|t| t.1) {
                    largest.1 = (largest.1 + (1 << WEIGHT_BITS)) - sum;
                }
            } else {
                // A large reduction (for example 564 to 10 pixels): the rounding error is
                // larger than the largest weight. Each weight is the rounded end of its source
                // area minus the rounded start, so the weights add up to exactly 2^8.
                taps.clear();
                let mut s = start.floor();
                while s < end {
                    let from = ((start.max(s) - start) / scale * one).round() as u16;
                    let to = ((end.min(s + 1.0) - start) / scale * one).round() as u16;
                    if to > from {
                        taps.push(((s as u32).min(source - 1), to - from));
                    }
                    s += 1.0;
                }
            }
            pixels.push(taps);
        }
        let per = pixels.iter().map(Vec::len).max().unwrap_or(0);
        let mut taps = Taps {
            per,
            index: Vec::with_capacity(per * pixels.len()),
            weight: Vec::with_capacity(per * pixels.len()),
        };
        for pixel in pixels {
            for k in 0..per {
                let (index, weight) = pixel.get(k).copied().unwrap_or((pixel[0].0, 0));
                taps.index.push(index);
                taps.weight.push(weight);
            }
        }
        taps
    }
}

/// Scales a region picture to the size of the rule in 3-channel BGR (area resampling with 8-bit
/// weights: an error of 1 level at most). A picture that has the size of the rule is copied,
/// with no change to a pixel.
#[derive(Debug, Default)]
pub(crate) struct Scaler {
    source: (u32, u32),
    output: (u32, u32),
    columns: Taps,
    rows: Taps,
    /// One output row after the vertical pass: B, G, R, A of each source column, times 2^8.
    line: Vec<u16>,
}

impl Scaler {
    /// Writes the top `rows` rows of `picture` scaled to `width` x `height` into `out`
    /// (`width * height * 3` bytes, BGR).
    pub(crate) fn scale(
        &mut self,
        picture: &FeedPicture,
        (width, height): (u32, u32),
        rows: usize,
        out: &mut [u8],
    ) {
        let w = width as usize;
        if (picture.width, picture.height) == (width, height) {
            for y in 0..rows {
                let row = &picture.bgra[y * picture.stride..][..w * 4];
                let dst = &mut out[y * w * 3..][..w * 3];
                let (dst, _) = dst.as_chunks_mut::<3>();
                let (src, _) = row.as_chunks::<4>();
                for (d, s) in dst.iter_mut().zip(src) {
                    *d = [s[0], s[1], s[2]];
                }
            }
            return;
        }
        if self.source != (picture.width, picture.height) || self.output != (width, height) {
            self.source = (picture.width, picture.height);
            self.output = (width, height);
            self.columns = Taps::new(picture.width, width);
            self.rows = Taps::new(picture.height, height);
            self.line = vec![0; picture.width as usize * 4];
        }
        let sw = picture.width as usize;
        let (rows_per, columns_per) = (self.rows.per, self.columns.per);
        for oy in 0..rows.min(self.output.1 as usize) {
            self.line.fill(0);
            let taps = oy * rows_per..(oy + 1) * rows_per;
            for (&index, &weight) in self.rows.index[taps.clone()]
                .iter()
                .zip(&self.rows.weight[taps])
            {
                if weight == 0 {
                    continue;
                }
                let row = &picture.bgra[index as usize * picture.stride..][..sw * 4];
                for (acc, &px) in self.line.iter_mut().zip(row) {
                    *acc += u16::from(px) * weight;
                }
            }
            let dst = &mut out[oy * w * 3..][..w * 3];
            let (dst, _) = dst.as_chunks_mut::<3>();
            let (line, _) = self.line.as_chunks::<4>();
            match columns_per {
                2 => columns::<2>(&self.columns, line, dst),
                3 => columns::<3>(&self.columns, line, dst),
                4 => columns::<4>(&self.columns, line, dst),
                _ => {
                    let index = self.columns.index.chunks_exact(columns_per);
                    let weight = self.columns.weight.chunks_exact(columns_per);
                    for ((d, index), weight) in dst.iter_mut().zip(index).zip(weight) {
                        *d = column(line, index, weight);
                    }
                }
            }
        }
    }
}

/// The horizontal pass of one output row with `N` taps for each output pixel.
fn columns<const N: usize>(taps: &Taps, line: &[[u16; 4]], dst: &mut [[u8; 3]]) {
    let index = taps.index.as_chunks::<N>().0;
    let weight = taps.weight.as_chunks::<N>().0;
    for ((d, index), weight) in dst.iter_mut().zip(index).zip(weight) {
        *d = column(line, index, weight);
    }
}

/// One output pixel of the horizontal pass.
#[inline(always)]
fn column(line: &[[u16; 4]], index: &[u32], weight: &[u16]) -> [u8; 3] {
    let mut sum = [1u32 << (2 * WEIGHT_BITS - 1); 4];
    for (&i, &wt) in index.iter().zip(weight) {
        let src = line[i as usize];
        for c in 0..4 {
            sum[c] += u32::from(src[c]) * u32::from(wt);
        }
    }
    let px = sum.map(|v| (v >> (2 * WEIGHT_BITS)) as u8);
    [px[0], px[1], px[2]]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(bgra: &[u8], width: u32, height: u32) -> FeedPicture<'_> {
        FeedPicture {
            bgra,
            width,
            height,
            stride: width as usize * 4,
            at: Ticks::ZERO,
        }
    }

    #[test]
    fn a_short_buffer_is_an_error() {
        let data = vec![0u8; 10 * 10 * 4 - 1];
        assert_eq!(picture(&data, 10, 10).check(), Err(PictureError::Buffer));
        assert_eq!(picture(&data, 0, 10).check(), Err(PictureError::Empty));
        let mut narrow = picture(&data, 10, 9);
        narrow.stride = 39;
        assert_eq!(narrow.check(), Err(PictureError::Buffer));
        assert_eq!(picture(&data, 10, 9).check(), Ok(()));
    }

    #[test]
    fn area_scaling_keeps_a_flat_colour_and_averages_a_pattern() {
        // 819 columns: a flat colour stays the same colour after the scale to 410.
        let (w, h) = (819u32, 504u32);
        let mut data = vec![0u8; (w * h * 4) as usize];
        for px in data.as_chunks_mut::<4>().0 {
            px.copy_from_slice(&[140, 230, 240, 255]);
        }
        let mut out = vec![0u8; 410 * 252 * 3];
        Scaler::default().scale(&picture(&data, w, h), (410, 252), 252, &mut out);
        assert!(
            out.as_chunks::<3>()
                .0
                .iter()
                .all(|px| px == &[140, 230, 240])
        );

        // Columns of 0 and 200 at half the size give 100 in each output pixel.
        let (w, h) = (820u32, 504u32);
        let mut data = vec![0u8; (w * h * 4) as usize];
        for (i, px) in data.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let v = if i % 2 == 0 { 0 } else { 200 };
            px.copy_from_slice(&[v, v, v, 255]);
        }
        Scaler::default().scale(&picture(&data, w, h), (410, 252), 252, &mut out);
        assert!(out.iter().all(|&v| v == 100));
    }
}
