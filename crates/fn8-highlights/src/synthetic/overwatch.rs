//! Synthetic pictures of the 2 parts of Overwatch 2, drawn with filled rectangles only (the
//! recorder draws the same rectangles on the GPU with `ClearView`:
//! `fn8_capture::SyntheticMode::Overwatch`). Each rectangle is in the grid of the part at the
//! size of a 1080p frame ([`NOTICE_GRID`]: 422x198, [`BAND_GRID`]: 540x49) and scales to the
//! size of the canvas as [`super::Canvas::fill`] does. Colours are BGR bytes; the last column
//! and line of a rectangle are not included. The reference rule (`rules_ow3.frozen.py`) gives
//! the same results for these pictures at 422x198 and 540x49.
//!
//! The notice part (background 80, 70, 60: the line place has no stroke):
//!
//! | Picture | Rectangles (x0, y0, x1, y1) | Colour (BGR) | The rule finds |
//! |---|---|---|---|
//! | [`level_line`]`(L)` = [`line`]`(left, right, stars)` | letters: `x, 34, x + 2, 59` for `x = left + 4k` while `x + 1 < right`, then `right - 1, 34, right + 1, 59`; stars: `left + 2 + 5k, 26, left + 4 + 5k, 31` for `k < min(L, 5)`; the lower point of the icon: `left + 10, 60, left + 12, 68` | 255, 255, 255 | a line of level L ([`line_ends`]: 2: 131 to 287, 3: 138 to 281, 4: 112 to 306, 5: 117 to 301, 6: 124 to 294) |
//! | [`line`]`(134, 283, 2)` | as above | 255, 255, 255 | a line of 150 px: a line with no level |
//! | [`side_strokes`]`(left)` | `left - 22, 34, left - 20, 59` | 255, 255, 255 | with a line: strokes left of the group, no line |
//! | [`death_box`] | the box `62, 120, 362, 148`; letters `x, 130, x + 4, 139` for `x = 100, 130, ..., 310` (8) | box 210, 210, 210; letters 40, 40, 40 | a death box of 300 px with 8 text groups |
//! | [`grey_box`] | the box of [`death_box`] with no letter | 210, 210, 210 | no death box |
//! | [`pill`] | the pill `137, 24, 283, 69`; dark lines `s + d, 24, s + d + 1, 69` for `s = 137, 160, 183, 206, 229, 252, 274` and `d = 0, 4, 8` | pill 200, 200, 200; lines 40, 40, 40 | a light pill (light 0.868, flat 1.000): no line (with no pill test: level 3) |
//!
//! The band part (background 130, 120, 110: in play, step share 0):
//!
//! | Picture | Rectangles | Colour (BGR) | The rule finds |
//! |---|---|---|---|
//! | [`edge`] | `0, 0, 540, 30` | 30, 30, 30 | the edge of the top band of a view (step share 1.000 at line 27) |

use fn8_types::Ticks;

use super::Fill;
use crate::FeedPicture;

/// The grid of the notice part: its size in a 1920 x 1080 frame.
pub const NOTICE_GRID: (i32, i32) = (422, 198);
/// The grid of the band part: its size in a 1920 x 1080 frame.
pub const BAND_GRID: (i32, i32) = (540, 49);
/// The background of the notice part.
pub const NOTICE_BACKGROUND: [u8; 3] = [80, 70, 60];
/// The background of the band part: a scene in play.
pub const BAND_BACKGROUND: [u8; 3] = [130, 120, 110];

const WHITE: [u8; 3] = [255, 255, 255];
const GREY_BOX: [u8; 3] = [210, 210, 210];
const DARK_TEXT: [u8; 3] = [40, 40, 40];
const PILL: [u8; 3] = [200, 200, 200];
const TOP_BAND: [u8; 3] = [30, 30, 30];

/// The first and the last column of the group of a line of `level` (2 to 6) in the notice
/// part: the width of the level, centred on column 209.
pub fn line_ends(level: u8) -> (i32, i32) {
    match level {
        2 => (131, 287),
        3 => (138, 281),
        4 => (112, 306),
        5 => (117, 301),
        _ => (124, 294),
    }
}

/// A multi-kill line from column `left` to column `right` (both in the group) with `stars`
/// stars above its icon: thin white letters in the lines 34 to 58, the stars in the lines 26
/// to 30, and the lower point of the icon in the lines 60 to 67.
pub fn line(left: i32, right: i32, stars: u32) -> Vec<Fill> {
    let mut fills = Vec::new();
    let mut x = left;
    while x + 1 < right {
        fills.push(([x, 34, x + 2, 59], WHITE));
        x += 4;
    }
    fills.push(([right - 1, 34, right + 1, 59], WHITE));
    for k in 0..stars as i32 {
        fills.push(([left + 2 + 5 * k, 26, left + 4 + 5 * k, 31], WHITE));
    }
    fills.push(([left + 10, 60, left + 12, 68], WHITE));
    fills
}

/// The multi-kill line of `level` (2 to 6): [`line`] from [`line_ends`] with `min(level, 5)`
/// stars.
pub fn level_line(level: u8) -> Vec<Fill> {
    let (left, right) = line_ends(level);
    line(left, right, u32::from(level.min(5)))
}

/// Strokes 21 and 22 px left of a line that starts at column `left`: not a part of its group
/// (the gap is 20 px), but in the 20 columns left of it.
pub fn side_strokes(left: i32) -> Vec<Fill> {
    vec![([left - 22, 34, left - 20, 59], WHITE)]
}

/// A death box: a grey box of 300 x 28 px centred on the middle of the frame, with 8 dark
/// letters in its middle lines.
pub fn death_box() -> Vec<Fill> {
    let mut fills = grey_box();
    fills.extend((0..8).map(|i| ([100 + 30 * i, 130, 104 + 30 * i, 139], DARK_TEXT)));
    fills
}

/// The grey box of [`death_box`] with no text.
pub fn grey_box() -> Vec<Fill> {
    vec![([62, 120, 362, 148], GREY_BOX)]
}

/// A light pill with dark text at the place of the line (`PERK EQUIPPED!`): its light gaps
/// pass the shape tests of a line of level 3, and the pill test stops it.
pub fn pill() -> Vec<Fill> {
    let mut fills = vec![([137, 24, 283, 69], PILL)];
    for s in [137, 160, 183, 206, 229, 252, 274] {
        for d in [0, 4, 8] {
            fills.push(([s + d, 24, s + d + 1, 69], DARK_TEXT));
        }
    }
    fills
}

/// The band part in a view that is not the play of the player: the dark top band ends at line
/// 30.
pub fn edge() -> Vec<Fill> {
    vec![([0, 0, 540, 30], TOP_BAND)]
}

/// A BGRA picture of one part of Overwatch 2 in any size, drawn from rectangles of its grid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartCanvas {
    grid: (i32, i32),
    width: u32,
    height: u32,
    bgra: Vec<u8>,
}

impl PartCanvas {
    /// The notice part at `width` x `height` (422x198 at 1080p, 564x264 at 1440p) with its
    /// background and nothing on it.
    pub fn notice(width: u32, height: u32) -> PartCanvas {
        PartCanvas::new(NOTICE_GRID, width, height, NOTICE_BACKGROUND)
    }

    /// The band part at `width` x `height` (540x49 at 1080p, 719x65 at 1440p) in play.
    pub fn band(width: u32, height: u32) -> PartCanvas {
        PartCanvas::new(BAND_GRID, width, height, BAND_BACKGROUND)
    }

    fn new(grid: (i32, i32), width: u32, height: u32, background: [u8; 3]) -> PartCanvas {
        let mut canvas = PartCanvas {
            grid,
            width,
            height,
            bgra: vec![255; width as usize * height as usize * 4],
        };
        canvas.draw(&[([0, 0, grid.0, grid.1], background)]);
        canvas
    }

    /// Fills each rectangle of `fills` (grid coordinates) in its order. The corners scale to
    /// the size of the canvas and round to the nearest pixel; parts outside are cut.
    pub fn draw(&mut self, fills: &[Fill]) {
        let sx = f64::from(self.width) / f64::from(self.grid.0);
        let sy = f64::from(self.height) / f64::from(self.grid.1);
        let px = |v: i32, s: f64, max: u32| {
            ((f64::from(v) * s).round() as i64).clamp(0, i64::from(max)) as usize
        };
        let stride = self.stride();
        for &([x0, y0, x1, y1], bgr) in fills {
            let (x0, x1) = (px(x0, sx, self.width), px(x1, sx, self.width));
            let (y0, y1) = (px(y0, sy, self.height), px(y1, sy, self.height));
            if x1 <= x0 {
                continue;
            }
            for y in y0..y1 {
                let row = &mut self.bgra[y * stride..][..stride];
                for px in &mut row.as_chunks_mut::<4>().0[x0..x1] {
                    px[..3].copy_from_slice(&bgr);
                }
            }
        }
    }

    /// The canvas with `fills` drawn on it.
    pub fn with(mut self, fills: &[Fill]) -> PartCanvas {
        self.draw(fills);
        self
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
