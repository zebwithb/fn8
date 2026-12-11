//! The place of the parts of a detector in a frame of each shape that it reads, and the strips
//! of the bar test above and below the picture (WP-AC21, `docs/research/auto-clip-shapes.md`,
//! sections 4 and 9).
//!
//! A 16:9 frame keeps the place of the parts at their fractions of the frame, pixel for pixel.
//! A 4:3 or a 16:10 frame gets the place of the research document when its game has that
//! shape ([`crate::GameDetector::shapes`]). Each other shape has no place: the state is `Lost`
//! with `picture_shape`.

use std::fmt;

use crate::games::{GameDetector, MAX_PARTS};
use crate::region::{PixelRect, has_aspect};

/// What stands behind a place. The log names it with the place, so that the first live match
/// at a new shape checks it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaceStatus {
    /// Measured on matches at this shape: the 16:9 places of both games.
    Measured,
    /// Measured on public matches only (compressed uploads, not frames of the recorder):
    /// Valorant at 4:3 (`fill`, research document section 7).
    MeasuredProxy,
    /// From screenshots and short clips, with no match at this shape: Valorant and Overwatch 2
    /// at 16:10 (research document sections 4 and 10).
    Guess,
}

impl fmt::Display for PlaceStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            PlaceStatus::Measured => "measured",
            PlaceStatus::MeasuredProxy => "measured, proxy",
            PlaceStatus::Guess => "guess",
        })
    }
}

/// The edge of the frame that a part keeps its distance to (in pixels of a 16:9 frame of the
/// same width), for [`PlaceRule::Width`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    /// The part keeps its place from the top edge.
    Top,
    /// The part keeps its place from the bottom edge: it moves down by H - W x 9/16.
    Bottom,
}

/// How the parts of a game move in a frame of a shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaceRule {
    /// Each part at its fractions of the frame: the place of a 16:9 frame.
    Fractions,
    /// The picture of the game scales with the height, and the parts are fixed to the right
    /// edge: each part is the part of a 16:9 frame of the same height (width H x 16/9), moved
    /// to the right edge of the frame. Valorant `fill`: width 0.5689 H, height 0.35 H, top
    /// 0.07 H, left W - width, each value rounded down.
    Height,
    /// The picture of the game scales with the width: each part is the part of a 16:9 frame
    /// of the same width (height W x 9/16), at the top edge or moved down to the bottom edge,
    /// one edge for each part, in the order of the parts. Overwatch 2 at 16:10: the notice
    /// part at the bottom edge, the band part at the top edge.
    Width(&'static [Edge]),
}

/// A shape of the frame that a detector reads, and the place of its parts in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameShape {
    /// The aspect of the frame (width, height): (16, 9), (4, 3) or (16, 10). A frame has the
    /// shape when its aspect is within [`crate::ASPECT_TOLERANCE`] of this aspect.
    pub aspect: (u32, u32),
    /// The name of the place in the log: `16:9`, `fill` or `16:10`.
    pub place: &'static str,
    /// How the parts move.
    pub rule: PlaceRule,
    /// What stands behind the place.
    pub status: PlaceStatus,
}

impl FrameShape {
    /// True if a frame of `width` x `height` has this shape.
    pub fn matches(&self, width: u32, height: u32) -> bool {
        has_aspect(width, height, self.aspect)
    }
}

/// The rows of each strip of the bar test above and below the picture (at most the rows of
/// the bar).
pub const BAR_STRIP_ROWS: u32 = 8;

/// The place of the parts of a game in a frame of one size: the rectangles that the recorder
/// reads, in their order (the parts of [`crate::GameDetector::parts`], then the 2 strips of the
/// bar test above and below the picture, for each shape that is not 16:9).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// The width of the frame.
    pub width: u32,
    /// The height of the frame.
    pub height: u32,
    /// The shape of the frame.
    pub shape: FrameShape,
    rects: [PixelRect; MAX_PARTS],
    parts: usize,
    strips: usize,
    /// The left edge and the width of each part as fractions of the frame width, not rounded.
    spans: [(f64, f64); MAX_PARTS],
}

impl Place {
    /// The place of the parts of `game` in a frame of `width` x `height`: the first shape of
    /// [`crate::GameDetector::shapes`] that the frame has. `None`: no shape matches, or a
    /// rectangle is not inside the frame.
    pub(crate) fn of(game: &GameDetector, width: u32, height: u32) -> Option<Place> {
        let shape = *game.shapes.iter().find(|s| s.matches(width, height))?;
        let parts = game.parts.len();
        if parts == 0 {
            return None;
        }
        let strips = if shape.aspect == (16, 9) { 0 } else { 2 };
        if parts + strips > MAX_PARTS {
            return None;
        }
        let (w, h) = (f64::from(width), f64::from(height));
        let empty = PixelRect {
            x: 0,
            y: 0,
            width: 0,
            height: 0,
        };
        let mut place = Place {
            width,
            height,
            shape,
            rects: [empty; MAX_PARTS],
            parts,
            strips,
            spans: [(0.0, 0.0); MAX_PARTS],
        };
        for (i, part) in game.parts.iter().enumerate() {
            let (rect, span) = match shape.rule {
                PlaceRule::Fractions => (part.pixels(width, height), part.cut.x_fractions()),
                PlaceRule::Height => {
                    // A 16:9 frame of the same height, moved to the right edge.
                    let bw = h * 16.0 / 9.0;
                    let (left, part_width) = part.cut.x_fractions();
                    let rect = part.cut.pixels_in((bw, h), (w - bw, 0.0));
                    (rect, ((bw * left + w - bw) / w, bw * part_width / w))
                }
                PlaceRule::Width(edges) => {
                    // A 16:9 frame of the same width, at the top or at the bottom edge.
                    let bh = w * 9.0 / 16.0;
                    let dy = match edges.get(i)? {
                        Edge::Top => 0.0,
                        Edge::Bottom => h - bh,
                    };
                    let rect = part.cut.pixels_in((w, bh), (0.0, dy));
                    (rect, part.cut.x_fractions())
                }
            };
            place.rects[i] = rect;
            place.spans[i] = span;
        }
        if strips == 2 {
            // The bars of a 16:9 picture in the middle of the frame: the rows above
            // y = (H - W x 9/16) / 2, and the same rows at the bottom. Each strip is the whole
            // width, in the middle rows of its bar.
            let bar = ((h - w * 9.0 / 16.0) / 2.0 + 1e-6).floor().max(0.0) as u32;
            let rows = bar.min(BAR_STRIP_ROWS);
            if rows == 0 {
                return None;
            }
            let top = (bar - rows) / 2;
            place.rects[parts] = PixelRect {
                x: 0,
                y: top,
                width,
                height: rows,
            };
            place.rects[parts + 1] = PixelRect {
                x: 0,
                y: height - bar + top,
                width,
                height: rows,
            };
        }
        let inside = |r: &PixelRect| {
            r.width > 0
                && r.height > 0
                && u64::from(r.x) + u64::from(r.width) <= u64::from(width)
                && u64::from(r.y) + u64::from(r.height) <= u64::from(height)
        };
        place.rects().iter().all(inside).then_some(place)
    }

    /// The rectangles that the recorder reads, in their order: the parts, then the strips.
    pub fn rects(&self) -> &[PixelRect] {
        &self.rects[..self.parts + self.strips]
    }

    /// The rectangles of the parts of the game, in the order of
    /// [`crate::GameDetector::parts`].
    pub fn parts(&self) -> &[PixelRect] {
        &self.rects[..self.parts]
    }

    /// The 2 strips of the bar test above and below the picture (the strip above first), or
    /// none for a 16:9 frame.
    pub fn strips(&self) -> &[PixelRect] {
        &self.rects[self.parts..self.parts + self.strips]
    }

    /// The left edge and the width of part `part` as fractions of the frame width, not
    /// rounded: the columns of the black bar test at the sides of the frame come from it.
    pub fn span(&self, part: usize) -> (f64, f64) {
        self.spans[part]
    }

    /// The aspect of the frame (width / height).
    pub fn aspect(&self) -> f64 {
        f64::from(self.width) / f64::from(self.height.max(1))
    }

    /// True if the pictures of one sample have the sizes of [`Place::rects`], in their order.
    pub fn fits(&self, sizes: impl IntoIterator<Item = (u32, u32)>) -> bool {
        let mut rects = self.rects().iter();
        for (width, height) in sizes {
            match rects.next() {
                Some(r) if (r.width, r.height) == (width, height) => {}
                _ => return false,
            }
        }
        rects.next().is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{detector_for, games};

    fn valorant() -> &'static GameDetector {
        detector_for("VALORANT").unwrap()
    }

    fn overwatch() -> &'static GameDetector {
        detector_for("Overwatch").unwrap()
    }

    /// (width, height, x, y) of a rectangle, as the tables of the research document write it.
    fn whxy(r: &PixelRect) -> (u32, u32, u32, u32) {
        (r.width, r.height, r.x, r.y)
    }

    fn parts(game: &GameDetector, width: u32, height: u32) -> Vec<(u32, u32, u32, u32)> {
        game.place(width, height)
            .unwrap_or_else(|| panic!("{} has a place at {width}x{height}", game.game))
            .parts()
            .iter()
            .map(whxy)
            .collect()
    }

    /// Section 4, the table of Valorant `fill`: each size, pixel for pixel (`places.frozen.py`
    /// of WP-AC20 gives the same numbers). 4:3 is `measured, proxy`, 16:10 is a `guess`.
    #[test]
    fn valorant_fill_has_the_pixels_of_the_table_of_section_4() {
        let table = [
            ((1440, 1080), (614, 378, 825, 75)),
            ((1280, 960), (546, 336, 733, 67)),
            ((1024, 768), (436, 268, 587, 53)),
            ((2048, 1536), (873, 537, 1174, 107)),
            ((1920, 1200), (682, 420, 1237, 84)),
            ((1680, 1050), (597, 367, 1082, 73)),
            ((1280, 800), (455, 280, 824, 56)),
            ((2560, 1600), (910, 560, 1649, 112)),
        ];
        for ((w, h), want) in table {
            let place = valorant().place(w, h).unwrap();
            assert_eq!(place.shape.place, "fill", "{w}x{h}");
            assert_eq!(parts(valorant(), w, h), [want], "{w}x{h}");
            let status = if place.shape.aspect == (4, 3) {
                PlaceStatus::MeasuredProxy
            } else {
                assert_eq!(place.shape.aspect, (16, 10), "{w}x{h}");
                PlaceStatus::Guess
            };
            assert_eq!(place.shape.status, status, "{w}x{h}");
        }
    }

    /// Section 4, the table of Overwatch 2 `16:10`: the notice part fixed to the bottom edge,
    /// the band part fixed to the top edge, a `guess`.
    #[test]
    fn overwatch_16_by_10_has_the_pixels_of_the_table_of_section_4() {
        let table = [
            ((1920, 1200), [(422, 198, 749, 849), (540, 49, 1267, 108)]),
            ((1680, 1050), [(370, 173, 655, 743), (472, 43, 1109, 94)]),
            ((1280, 800), [(282, 132, 499, 566), (359, 33, 845, 72)]),
            ((2560, 1600), [(564, 264, 998, 1132), (719, 65, 1690, 144)]),
        ];
        for ((w, h), want) in table {
            let place = overwatch().place(w, h).unwrap();
            assert_eq!(
                (place.shape.place, place.shape.status),
                ("16:10", PlaceStatus::Guess),
                "{w}x{h}"
            );
            assert_eq!(parts(overwatch(), w, h), want, "{w}x{h}");
        }
    }

    /// Each 16:9 size keeps its place of before WP-AC21, pixel for pixel: the fractions of
    /// each part, no strip, `measured`.
    #[test]
    fn each_16_by_9_size_keeps_its_place() {
        for (w, h) in [
            (1920, 1080),
            (2560, 1440),
            (1366, 768),
            (1600, 900),
            (3840, 2160),
        ] {
            for game in games() {
                let place = game.place(w, h).unwrap();
                assert_eq!(place.shape.place, "16:9");
                assert_eq!(place.shape.status, PlaceStatus::Measured);
                assert!(place.strips().is_empty());
                let want: Vec<PixelRect> = game.parts.iter().map(|p| p.pixels(w, h)).collect();
                assert_eq!(place.parts(), want, "{} {w}x{h}", game.game);
                for (i, part) in game.parts.iter().enumerate() {
                    assert_eq!(place.span(i), part.cut.x_fractions());
                }
            }
        }
        assert_eq!(parts(valorant(), 1920, 1080), [(614, 378, 1305, 75)]);
        assert_eq!(
            parts(overwatch(), 1920, 1080),
            [(422, 198, 749, 729), (540, 49, 1267, 108)]
        );
    }

    /// The gate of each row of the table of the brief: Valorant reads 16:9, 4:3 and 16:10;
    /// Overwatch 2 reads 16:9 and 16:10 (4:3 draws bars: `picture_shape`). 21:9, 32:9 and 5:4
    /// have no place in either game.
    #[test]
    fn the_gate_follows_the_table_of_the_shapes() {
        let name = |game: &GameDetector, w, h| game.place(w, h).map(|p| p.shape.place);
        assert_eq!(name(valorant(), 1920, 1080), Some("16:9"));
        assert_eq!(name(valorant(), 1440, 1080), Some("fill"));
        assert_eq!(name(valorant(), 1920, 1200), Some("fill"));
        assert_eq!(name(overwatch(), 1920, 1080), Some("16:9"));
        assert_eq!(name(overwatch(), 1920, 1200), Some("16:10"));
        assert_eq!(name(overwatch(), 1440, 1080), None);
        assert_eq!(name(overwatch(), 1024, 768), None);
        for game in games() {
            for (w, h) in [
                (2560, 1080),
                (3440, 1440),
                (5120, 1440),
                (1280, 1024),
                (1080, 1920),
                (0, 0),
            ] {
                assert_eq!(game.place(w, h), None, "{} {w}x{h}", game.game);
            }
        }
        // Within 1% of a shape: 1366x768 is 16:9; 1440x1088 (0.7% off 4:3) is 4:3.
        assert_eq!(name(valorant(), 1440, 1088), Some("fill"));
        assert_eq!(name(valorant(), 1440, 1100), None);
    }

    /// `places.frozen.py` of WP-AC20, written again: `fill` and `16:10` of Valorant and of
    /// Overwatch 2, with the rounding of Python.
    fn reference(game: &str, w: u32, h: u32) -> Vec<(u32, u32, u32, u32)> {
        let (wf, hf) = (f64::from(w), f64::from(h));
        let down = |v: f64| (v + 1e-6).floor() as u32;
        let near = |v: f64| v.round_ties_even() as u32;
        if game == "V" {
            let width = 0.32 * 16.0 / 9.0 * hf;
            return vec![(
                down(width),
                down(hf * 0.35),
                down(wf - width),
                down(hf * 0.07),
            )];
        }
        let dy = hf - wf * 9.0 / 16.0;
        let o_box = |[a, b, c, d]: [f64; 4], dy: f64| {
            let (l, t) = (near(wf * a), near(wf * 9.0 / 16.0 * b + dy));
            let (r, btm) = (near(wf * c), near(wf * 9.0 / 16.0 * d + dy));
            (r - l, btm - t, l, t)
        };
        vec![
            o_box([0.39, 0.675, 0.61, 0.858], dy),
            o_box([0.66, 0.1, 0.941, 0.1454], 0.0),
        ]
    }

    /// The place equals the formula of section 4 at each height from 480 to 2160 lines, for
    /// each 4:3 and 16:10 width of that height.
    #[test]
    fn the_places_follow_the_formula_of_section_4_at_each_size() {
        let mut checked = 0;
        for h in 480..=2160u32 {
            for w in [h * 4 / 3, h * 16 / 10] {
                if let Some(place) = valorant().place(w, h) {
                    let got: Vec<_> = place.parts().iter().map(whxy).collect();
                    assert_eq!(got, reference("V", w, h), "V {w}x{h}");
                    checked += 1;
                }
                if has_aspect(w, h, (16, 10)) {
                    let got = parts(overwatch(), w, h);
                    assert_eq!(got, reference("O", w, h), "O {w}x{h}");
                    checked += 1;
                }
            }
        }
        assert!(checked > 4000, "{checked}");
    }

    /// The strips of the bar test: the whole width, 8 rows in the middle of the rows above
    /// y = (H - W x 9/16) / 2, and the same rows at the bottom. The parts and the strips fit
    /// the 4 rectangles of the tap.
    #[test]
    fn the_strips_lie_in_the_bars_of_a_16_by_9_picture() {
        let strips = |game: &GameDetector, w, h| {
            game.place(w, h)
                .unwrap()
                .strips()
                .iter()
                .map(whxy)
                .collect::<Vec<_>>()
        };
        // 1440x1080: bars of 135 rows; 1920x1200: bars of 60 rows.
        assert_eq!(
            strips(valorant(), 1440, 1080),
            [(1440, 8, 0, 63), (1440, 8, 0, 1008)]
        );
        assert_eq!(
            strips(overwatch(), 1920, 1200),
            [(1920, 8, 0, 26), (1920, 8, 0, 1166)]
        );
        let place = valorant().place(1440, 1080).unwrap();
        assert_eq!(place.rects().len(), 3);
        assert!(place.fits([(614, 378), (1440, 8), (1440, 8)]));
        assert!(!place.fits([(614, 378)]));
        assert!(!place.fits([(614, 378), (1440, 8), (1440, 9)]));
        for game in games() {
            for (w, h) in [(1440, 1080), (1920, 1200), (1280, 800), (1024, 768)] {
                if let Some(place) = game.place(w, h) {
                    assert!(place.rects().len() <= MAX_PARTS);
                    let bar = (f64::from(h) - f64::from(w) * 9.0 / 16.0) / 2.0;
                    for s in place.strips() {
                        let bottom = f64::from(s.y + s.height);
                        assert!(bottom <= bar || f64::from(s.y) >= f64::from(h) - bar);
                    }
                }
            }
        }
    }

    /// The spans of the black bar test at the sides: the place `fill` at 1440x1080 starts at
    /// x 0.573 of the frame and is 0.427 of its width (the 16:9 region: 0.68 and 0.32).
    #[test]
    fn the_span_of_fill_is_the_place_in_fractions_of_the_frame() {
        let (left, width) = valorant().place(1440, 1080).unwrap().span(0);
        assert!((left - 825.6 / 1440.0).abs() < 1e-9, "{left}");
        assert!((width - 614.4 / 1440.0).abs() < 1e-9, "{width}");
        assert!((left + width - 1.0).abs() < 1e-9);
        assert_eq!(valorant().place(1920, 1080).unwrap().span(0), (0.68, 0.32));
    }
}
