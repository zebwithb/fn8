//! The part of the frame that the detector reads, and test A of "No detection" (the capture size).

use fn8_types::Ticks;

/// A region of a frame in fractions of its width and its height (x from the left, y from the
/// top).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FeedRegion {
    /// The left edge, as a fraction of the frame width.
    pub x: f64,
    /// The top edge, as a fraction of the frame height.
    pub y: f64,
    /// The width, as a fraction of the frame width.
    pub width: f64,
    /// The height, as a fraction of the frame height.
    pub height: f64,
}

/// The kill feed region of Valorant in a 16:9 frame (research document, section 4, step 1): x
/// 0.68 to 1.00, y 0.07 to 0.42. The recorder reads this part of each captured frame 2 times
/// each second.
pub const FEED_REGION: FeedRegion = FeedRegion {
    x: 0.68,
    y: 0.07,
    width: 0.32,
    height: 0.35,
};

/// The time between 2 samples that the rule expects (2 samples each second). The detector uses
/// the capture times, so a sample that is late or missing is not an error.
pub const SAMPLE_INTERVAL: Ticks = Ticks::from_millis(500);

/// A rectangle of pixels in a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PixelRect {
    /// The left column.
    pub x: u32,
    /// The top row.
    pub y: u32,
    /// The width in pixels.
    pub width: u32,
    /// The height in pixels.
    pub height: u32,
}

impl FeedRegion {
    /// The pixels of the region in a frame of `width` x `height`, each value rounded down:
    /// 1920x1080 gives 614x378 at (1305, 75), 2560x1440 gives 819x504 at (1740, 100). The
    /// rounding ignores float errors below 1e-6 of a pixel, so that 1440 x 0.35 gives 504.
    pub fn pixels(&self, width: u32, height: u32) -> PixelRect {
        let part = |size: u32, fraction: f64| (f64::from(size) * fraction + 1e-6).floor() as u32;
        PixelRect {
            x: part(width, self.x),
            y: part(height, self.y),
            width: part(width, self.width),
            height: part(height, self.height),
        }
    }
}

/// How the fractions of a [`PicturePart`] become pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cut {
    /// The left edge, the top edge, the width and the height, each rounded down
    /// ([`FeedRegion::pixels`]): the kill feed region of Valorant.
    Down(FeedRegion),
    /// The left, top, right and bottom edges as fractions of the frame; each edge is the
    /// fraction times the frame size, rounded to the nearest pixel (a tie to the even pixel,
    /// as `round` of Python): the cutter of the reference of Overwatch 2.
    Nearest([f64; 4]),
}

/// One part of the frame that a detector reads. The recorder copies only these pixels from the
/// GPU, and the detector of the game gets one picture of each part for each sample, in the
/// order of [`crate::GameDetector::parts`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PicturePart {
    /// The name of the part for the log (`kill feed`, `notice`, `band`).
    pub name: &'static str,
    /// The place of the part in a frame.
    pub cut: Cut,
}

impl PicturePart {
    /// The pixels of the part in a frame of `width` x `height`, at the fractions of the frame
    /// (the place of a 16:9 frame).
    pub fn pixels(&self, width: u32, height: u32) -> PixelRect {
        self.cut
            .pixels_in((f64::from(width), f64::from(height)), (0.0, 0.0))
    }
}

impl Cut {
    /// The pixels of the cut in a picture of `basis` (width, height, not rounded) whose top
    /// left corner is at `offset` in the frame. A [`Cut::Down`] rounds each value down (float
    /// errors below 1e-6 of a pixel do not count), a [`Cut::Nearest`] rounds each edge to the
    /// nearest pixel (a tie to the even pixel). With the basis of the frame and no offset this
    /// is [`PicturePart::pixels`].
    pub(crate) fn pixels_in(&self, basis: (f64, f64), offset: (f64, f64)) -> PixelRect {
        let (bw, bh) = basis;
        let (dx, dy) = offset;
        match *self {
            Cut::Down(region) => {
                let down = |v: f64| (v + 1e-6).floor().max(0.0) as u32;
                PixelRect {
                    x: down(bw * region.x + dx),
                    y: down(bh * region.y + dy),
                    width: down(bw * region.width),
                    height: down(bh * region.height),
                }
            }
            Cut::Nearest([x0, y0, x1, y1]) => {
                let edge = |v: f64| v.round_ties_even().max(0.0) as u32;
                let (left, top) = (edge(bw * x0 + dx), edge(bh * y0 + dy));
                let (right, bottom) = (edge(bw * x1 + dx), edge(bh * y1 + dy));
                PixelRect {
                    x: left,
                    y: top,
                    width: right.saturating_sub(left),
                    height: bottom.saturating_sub(top),
                }
            }
        }
    }

    /// The left edge and the width of the cut as fractions of the width of a 16:9 frame (not
    /// rounded).
    pub(crate) fn x_fractions(&self) -> (f64, f64) {
        match *self {
            Cut::Down(region) => (region.x, region.width),
            Cut::Nearest([x0, _, x1, _]) => (x0, x1 - x0),
        }
    }
}

/// The largest relative difference between the aspect of a capture and the aspect of a shape
/// (16:9, 4:3, 16:10) that still counts as that shape (1%). 1366x768 (0.05% off) is 16:9.
/// 16:10 is 10% off 16:9, and 4:3 is 17% off 16:10.
pub const ASPECT_TOLERANCE: f64 = 0.01;

/// True if a capture of `width` x `height` has the aspect `shape` (width, height) within
/// [`ASPECT_TOLERANCE`].
pub(crate) fn has_aspect(width: u32, height: u32, shape: (u32, u32)) -> bool {
    if width == 0 || height == 0 || shape.0 == 0 || shape.1 == 0 {
        return false;
    }
    let aspect = f64::from(width) / f64::from(height);
    let want = f64::from(shape.0) / f64::from(shape.1);
    (aspect / want - 1.0).abs() <= ASPECT_TOLERANCE
}

/// True if a capture of `width` x `height` is 16:9 within [`ASPECT_TOLERANCE`]. Each detector
/// reads a 16:9 frame at the fractions of its parts; the other shapes that a detector reads
/// are in [`crate::GameDetector::shapes`], and [`crate::GameDetector::place`] is test A of
/// "No detection".
pub fn is_16_by_9(width: u32, height: u32) -> bool {
    has_aspect(width, height, (16, 9))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_region_has_the_sizes_of_the_brief() {
        let r1080 = FEED_REGION.pixels(1920, 1080);
        assert_eq!((r1080.width, r1080.height), (614, 378));
        assert_eq!((r1080.x, r1080.y), (1305, 75));
        let r1440 = FEED_REGION.pixels(2560, 1440);
        assert_eq!((r1440.width, r1440.height), (819, 504));
        assert!(r1440.x + r1440.width <= 2560 && r1440.y + r1440.height <= 1440);
    }

    #[test]
    fn only_a_16_by_9_capture_passes_test_a() {
        for (w, h) in [
            (1920, 1080),
            (2560, 1440),
            (1600, 900),
            (1366, 768),
            (3840, 2160),
        ] {
            assert!(is_16_by_9(w, h), "{w}x{h}");
        }
        for (w, h) in [
            (1920, 1200),
            (1440, 1080),
            (1280, 1024),
            (3440, 1440),
            (0, 0),
        ] {
            assert!(!is_16_by_9(w, h), "{w}x{h}");
        }
    }
}
