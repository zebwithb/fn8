//! Synthetic kill feed pictures, drawn by code (Cargo feature `synthetic`, off by default). The
//! tests of this crate and of the recorder use them, so that only one drawing code exists. No
//! picture of a game is in the repository.
//!
//! [`Canvas`] draws the kill feed region in any size. Each row is drawn in the coordinates of the
//! picture of the rule (410x252: the region at 2/3 of 1080p) and scaled to the size of the
//! canvas. A row place `slot` (0 to 5, from the top) has its top at y `11 + 27 * slot`.

use fn8_types::Ticks;

use crate::FeedPicture;

/// The width of the grid of [`Canvas::fill`]: the width of the picture of the rule.
pub const GRID_WIDTH: i32 = 410;
/// The height of the grid of [`Canvas::fill`]: the height of the picture of the rule.
pub const GRID_HEIGHT: i32 = 252;

/// BGR colours of the rows.
const DARK_ROW: [u8; 3] = [40, 36, 34];
const PALE_YELLOW: [u8; 3] = [140, 230, 240];
const ALLY: [u8; 3] = [180, 200, 40];
const ENEMY: [u8; 3] = [60, 60, 220];
const WHITE: [u8; 3] = [255, 255, 255];
const PORTRAIT: [u8; 3] = [90, 110, 130];

/// A BGRA picture of the kill feed region with rows at row places. The background is a flat game
/// picture with no yellow and no ally colour.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Canvas {
    width: u32,
    height: u32,
    bgra: Vec<u8>,
}

impl Canvas {
    /// A canvas of `width` x `height` pixels (for example 614x378 at 1080p, 819x504 at 1440p)
    /// with no row. Alpha is 255.
    pub fn new(width: u32, height: u32) -> Self {
        let mut canvas = Canvas {
            width,
            height,
            bgra: vec![255; width as usize * height as usize * 4],
        };
        canvas.fill(0, 0, GRID_WIDTH, GRID_HEIGHT, PORTRAIT);
        canvas
    }

    /// Fills the rectangle from (x0, y0) to (x1, y1) of the 410x252 grid with a BGR colour. The
    /// corners scale to the size of the canvas. Parts outside the canvas are cut.
    pub fn fill(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, bgr: [u8; 3]) {
        let sx = f64::from(self.width) / f64::from(GRID_WIDTH);
        let sy = f64::from(self.height) / f64::from(GRID_HEIGHT);
        let px = |v: i32, s: f64, max: u32| {
            ((f64::from(v) * s).round() as i64).clamp(0, i64::from(max)) as usize
        };
        let (x0, x1) = (px(x0, sx, self.width), px(x1, sx, self.width));
        let (y0, y1) = (px(y0, sy, self.height), px(y1, sy, self.height));
        if x1 <= x0 {
            return;
        }
        let stride = self.stride();
        for y in y0..y1 {
            let row = &mut self.bgra[y * stride..][..stride];
            for px in &mut row.as_chunks_mut::<4>().0[x0..x1] {
                px[..3].copy_from_slice(&bgr);
            }
        }
    }

    /// A row in which the player killed an enemy: the own mark (a pale yellow box around the own
    /// portrait) at x 0.80 of the frame, ally colour right of it, the enemy half of the row at the
    /// right.
    pub fn kill_row(&mut self, slot: u32) {
        let y = top(slot);
        self.fill(120, y, 410, y + 24, DARK_ROW);
        self.own_mark(135, y, PALE_YELLOW);
        self.fill(175, y, 260, y + 24, ALLY);
        self.fill(300, y, 410, y + 24, ENEMY);
        self.fill(370, y + 2, 406, y + 22, PORTRAIT);
    }

    /// A row in which an enemy killed the player: the own mark at x 0.97 of the frame, ally
    /// colour left of it, the enemy half of the row at the left.
    pub fn death_row(&mut self, slot: u32) {
        let y = top(slot);
        self.fill(120, y, 410, y + 24, DARK_ROW);
        self.fill(120, y, 200, y + 24, ENEMY);
        self.fill(240, y, 352, y + 24, ALLY);
        self.own_mark(352, y, PALE_YELLOW);
    }

    /// A row of other players: white and red portrait frames, no own mark.
    pub fn other_row(&mut self, slot: u32) {
        let y = top(slot);
        self.fill(120, y, 410, y + 24, DARK_ROW);
        self.own_mark(135, y, WHITE);
        self.fill(175, y, 260, y + 24, ALLY);
        self.fill(300, y, 410, y + 24, ENEMY);
        self.own_mark(352, y, ENEMY);
    }

    /// The BGRA bytes, row after row, with no padding.
    pub fn bgra(&self) -> &[u8] {
        &self.bgra
    }

    /// The width in pixels.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// The height in pixels.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// The bytes from the start of one row to the start of the next row (`width * 4`).
    pub fn stride(&self) -> usize {
        self.width as usize * 4
    }

    /// The canvas as a [`FeedPicture`] with the capture time `at`.
    pub fn picture(&self, at: Ticks) -> FeedPicture<'_> {
        FeedPicture {
            bgra: &self.bgra,
            width: self.width,
            height: self.height,
            stride: self.stride(),
            at,
        }
    }

    /// A box 38 wide and 24 high with lines of 2 pixels in `frame`, and a portrait inside.
    fn own_mark(&mut self, x: i32, y: i32, frame: [u8; 3]) {
        self.fill(x, y, x + 38, y + 24, frame);
        self.fill(x + 2, y + 2, x + 36, y + 22, PORTRAIT);
    }
}

/// The top of row place `slot` in the grid (row top y 0.085 + 0.0375 k of the frame).
fn top(slot: u32) -> i32 {
    11 + 27 * slot as i32
}

#[cfg(test)]
mod tests;
