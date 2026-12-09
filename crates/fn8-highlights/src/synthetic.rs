//! Synthetic kill feed pictures, drawn by code (Cargo feature `synthetic`, off by default). The
//! tests of this crate and of the recorder use them, so that only one drawing code exists. No
//! picture of a game is in the repository.
//!
//! [`Canvas`] draws the kill feed region in any size. Each row is drawn in the coordinates of the
//! picture of the rule (410x252: the region at 2/3 of 1080p) and scaled to the size of the
//! canvas. A row place `slot` (0 to 5, from the top) has its top at y `11 + 27 * slot`. A row
//! is 24 px high and starts 1 px below the top of its place (`y = 12 + 27 * slot`), so the 2 gap
//! lines of the rule (the top of the place, and 27 px below it) show the background. Each row
//! ends at x 396 (its last column is 395), where the rows of the game end, and each row is made
//! of filled rectangles only: the recorder draws the same rectangles on the GPU.
//!
//! The rectangles of each row, in the order of drawing: (x0, y0, x1, y1) of the 410x252 grid,
//! the last column and line not included, `y = 12 + 27 * slot`, colours as BGR bytes.
//!
//! [`Canvas::kill_row`] (an own kill row, [`Row::kill`]):
//!
//! | # | Rectangle | Colour (BGR) | Part |
//! |---|---|---|---|
//! | 1 | 116, y, 396, y + 24 | 40, 34, 36 | the row (green minus red -2) |
//! | 2 | 116, y + 5, 128, y + 19 | 140, 230, 240 | the arrow (strict yellow) |
//! | 3 | 130, y, 168, y + 24 | 170, 200, 236 | the frame of the own portrait (yellow, not strict) |
//! | 4 | 132, y + 2, 166, y + 22 | 150, 140, 135 | the own portrait |
//! | 5 | 170, y, 255, y + 24 | 180, 200, 40 | the ally plate (own name) |
//! | 6 | 262, y + 8, 290, y + 16 | 255, 255, 255 | the weapon (white) |
//! | 7 | 295, y, 360, y + 24 | 60, 60, 220 | the enemy plate |
//! | 8 | 360, y, 396, y + 24 | 150, 140, 135 | the enemy portrait |
//!
//! [`Canvas::death_row`] (an own death row, [`Row::death`]):
//!
//! | # | Rectangle | Colour (BGR) | Part |
//! |---|---|---|---|
//! | 1 | 116, y, 396, y + 24 | 40, 34, 36 | the row |
//! | 2 | 116, y, 152, y + 24 | 150, 140, 135 | the enemy portrait |
//! | 3 | 152, y, 200, y + 24 | 60, 60, 220 | the enemy plate |
//! | 4 | 207, y + 8, 235, y + 16 | 255, 255, 255 | the weapon |
//! | 5 | 240, y, 342, y + 24 | 180, 200, 40 | the ally plate (own name) |
//! | 6 | 344, y, 382, y + 24 | 170, 200, 236 | the frame of the own portrait |
//! | 7 | 346, y + 2, 380, y + 22 | 150, 140, 135 | the own portrait |
//! | 8 | 384, y + 5, 396, y + 19 | 140, 230, 240 | the arrow |
//!
//! [`Canvas::other_row`] (a row of other players, [`Row::other`]): rectangles 1, 3 to 8 of the
//! kill row, with the frame (3) in white (255, 255, 255) and no arrow (2).
//!
//! The background of the canvas is (90, 110, 130). With these rows the rule finds: a kill box
//! at x 130 (score 0.78, arrow 1.00, ally window +160, enemy window -160, plate boundary x 259)
//! and a death box at x 344 (the same values, plate boundary x 235).

use fn8_types::Ticks;

use crate::FeedPicture;

pub mod overwatch;

/// The width of the grid of [`Canvas::fill`]: the width of the picture of the rule.
pub const GRID_WIDTH: i32 = 410;
/// The height of the grid of [`Canvas::fill`]: the height of the picture of the rule.
pub const GRID_HEIGHT: i32 = 252;

/// BGR colours of the rows.
const BACKGROUND: [u8; 3] = [90, 110, 130];
/// The dark row: a little red (green minus red -2), so that the plate boundary is at the edge
/// of the ally plate.
const DARK_ROW: [u8; 3] = [40, 34, 36];
/// Yellow in the map of the box (level 0.78) and 0 in the strict map of the arrow; not white
/// text (S 71).
const MARK: [u8; 3] = [170, 200, 236];
/// A pale frame with a yellow level of 0.28: a box score from 0.20 to 0.30.
const WEAK_MARK: [u8; 3] = [215, 238, 238];
/// Strict yellow (level 1 in both maps).
const ARROW: [u8; 3] = [140, 230, 240];
const ALLY: [u8; 3] = [180, 200, 40];
const ENEMY: [u8; 3] = [60, 60, 220];
const WHITE: [u8; 3] = [255, 255, 255];
const FACE: [u8; 3] = [150, 140, 135];

/// One rectangle of a row: (x0, y0, x1, y1) of the 410x252 grid and its BGR colour.
pub type Fill = ([i32; 4], [u8; 3]);

/// The kind of a [`Row`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RowKind {
    Kill,
    Death,
    Other,
    BothEnds,
}

/// A row of the kill feed that [`Canvas::row`] draws: one of the 4 kinds, with changes for the
/// tests of the rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    kind: RowKind,
    moved: i32,
    arrow: bool,
    weak: bool,
    plate: i32,
}

impl Row {
    fn new(kind: RowKind) -> Row {
        Row {
            kind,
            moved: 0,
            arrow: true,
            weak: false,
            plate: 0,
        }
    }

    /// An own kill row: the arrow and the own portrait at the left, then the ally plate and the
    /// enemy plate.
    pub fn kill() -> Row {
        Row::new(RowKind::Kill)
    }

    /// An own death row: the enemy plate, then the ally plate, then the own portrait and the
    /// arrow at the right.
    pub fn death() -> Row {
        Row::new(RowKind::Death)
    }

    /// A row of other players: a white portrait frame, no arrow.
    pub fn other() -> Row {
        Row::new(RowKind::Other)
    }

    /// A row with the own mark at both ends (a self-revive row): the own portrait and the arrow
    /// at each end, the ally plate next to each portrait, and the enemy plate between them.
    pub fn both_ends() -> Row {
        Row::new(RowKind::BothEnds)
    }

    /// The same row `dx` pixels of the grid to the right (to the left for a negative value).
    /// Parts outside the region are cut.
    pub fn moved(self, dx: i32) -> Row {
        Row {
            moved: self.moved + dx,
            ..self
        }
    }

    /// The same row with no arrow (a weak sample).
    pub fn no_arrow(self) -> Row {
        Row {
            arrow: false,
            ..self
        }
    }

    /// The same row with a pale frame around the own portrait: a box score from 0.20 to 0.30
    /// (under the limit of the rule, over the limit of the second set).
    pub fn weak_box(self) -> Row {
        Row { weak: true, ..self }
    }

    /// The same row with the far edge of the ally plate `dx` pixels further from the own
    /// portrait: the plate boundary moves by `dx` (up to 6 px for a kill row).
    pub fn plate_moved(self, dx: i32) -> Row {
        Row {
            plate: self.plate + dx,
            ..self
        }
    }

    /// The rectangles of the row at row place `slot`, in the order of drawing (the table of
    /// the module documentation).
    pub fn fills(&self, slot: u32) -> Vec<Fill> {
        let y = 12 + 27 * slot as i32;
        let mark = if self.weak { WEAK_MARK } else { MARK };
        let p = self.plate;
        let mut fills: Vec<Fill> = vec![([116, y, 396, y + 24], DARK_ROW)];
        let mut add = |x0: i32, dy0: i32, x1: i32, dy1: i32, bgr: [u8; 3]| {
            fills.push(([x0, y + dy0, x1, y + dy1], bgr));
        };
        match self.kind {
            RowKind::Kill | RowKind::Other => {
                let own = self.kind == RowKind::Kill;
                if own && self.arrow {
                    add(116, 5, 128, 19, ARROW);
                }
                add(130, 0, 168, 24, if own { mark } else { WHITE });
                add(132, 2, 166, 22, FACE);
                add(170, 0, 255 + p, 24, ALLY);
                add(262, 8, 290, 16, WHITE);
                add(295, 0, 360, 24, ENEMY);
                add(360, 0, 396, 24, FACE);
            }
            RowKind::Death => {
                add(116, 0, 152, 24, FACE);
                add(152, 0, 200, 24, ENEMY);
                add(207, 8, 235, 16, WHITE);
                add(240 - p, 0, 342, 24, ALLY);
                add(344, 0, 382, 24, mark);
                add(346, 2, 380, 22, FACE);
                if self.arrow {
                    add(384, 5, 396, 19, ARROW);
                }
            }
            RowKind::BothEnds => {
                if self.arrow {
                    add(116, 5, 128, 19, ARROW);
                }
                add(130, 0, 168, 24, mark);
                add(132, 2, 166, 22, FACE);
                add(170, 0, 230, 24, ALLY);
                add(230, 0, 290, 24, ENEMY);
                add(290, 0, 342, 24, ALLY);
                add(344, 0, 382, 24, mark);
                add(346, 2, 380, 22, FACE);
                if self.arrow {
                    add(384, 5, 396, 19, ARROW);
                }
            }
        }
        for ([x0, _, x1, _], _) in &mut fills {
            *x0 += self.moved;
            *x1 += self.moved;
        }
        fills
    }
}

/// A BGRA picture of the kill feed region with rows at row places. The background is a flat game
/// picture with no yellow and no plate colour.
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
        canvas.fill(0, 0, GRID_WIDTH, GRID_HEIGHT, BACKGROUND);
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

    /// Draws `row` at row place `slot` (0 to 5, from the top).
    pub fn row(&mut self, slot: u32, row: Row) {
        for ([x0, y0, x1, y1], bgr) in row.fills(slot) {
            self.fill(x0, y0, x1, y1, bgr);
        }
    }

    /// An own kill row ([`Row::kill`]): the rule finds it in each sample, with the arrow.
    pub fn kill_row(&mut self, slot: u32) {
        self.row(slot, Row::kill());
    }

    /// An own death row ([`Row::death`]): the rule finds it in each sample, with the arrow.
    pub fn death_row(&mut self, slot: u32) {
        self.row(slot, Row::death());
    }

    /// A row of other players ([`Row::other`]): no own mark, no highlight.
    pub fn other_row(&mut self, slot: u32) {
        self.row(slot, Row::other());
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
}

#[cfg(test)]
mod tests;
