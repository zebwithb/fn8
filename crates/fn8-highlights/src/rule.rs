//! The numbers of the kill feed rule (research document, sections 4, 14, 30, 32 and 38). The
//! defaults are the measured values of round 3 (WP-AC12, `rules3.frozen.py`: the dictionary `P`)
//! with the 3 additions of the review (section 38): the confirm limit, the second set of numbers
//! and the numbers of each highlight.

use fn8_types::Ticks;

/// Each number of the kill feed rule. Pixel values are pixels of the picture of the rule
/// ([`KillFeedRule::width`] x [`KillFeedRule::height`], the region at 2/3 of 1080p). Colours are
/// 8-bit values: Lab as OpenCV computes it for 8 bits (L from 0 to 255, a and b with 128 added),
/// and the BGR values of the picture.
///
/// The [`Default`] is the measured rule. A rule with other numbers never panics: a box, a window
/// or a line that does not fit the picture finds nothing.
#[derive(Clone, Debug, PartialEq)]
pub struct KillFeedRule {
    /// The width of the picture of the rule. The detector scales each region picture to this
    /// size. Measured: 410.
    pub width: u32,
    /// The height of the picture of the rule. Measured: 252.
    pub height: u32,

    /// The top of the first row place, in pixels (y 0.085 of the frame). Measured: 11.
    pub slot_top: i32,
    /// The distance between 2 row places, in pixels (0.0375 of the frame). Measured: 27.
    pub slot_pitch: i32,
    /// The count of the row places, from the top of the kill feed. Measured: 6.
    pub slots: u32,
    /// The top of a box can be this many pixels above the top of its row place. Measured: 1
    /// (round 2: 5). A box 5 px off sits between 2 rows and gave second events (section 30).
    pub slot_above: i32,
    /// The top of a box can be this many pixels below the top of its row place. Measured: 3
    /// (round 2: 5).
    pub slot_below: i32,

    /// The widths of the own mark (the box around the own portrait) that the rule tries, in
    /// pixels (0.030 and 0.032 of the frame). The first width wins a tie. Measured: 38 and 41.
    pub box_widths: Vec<u32>,
    /// The height of the own mark, in pixels (0.033 of the frame). Measured: 24.
    pub box_height: u32,
    /// The thickness of the frame of the box score, in pixels. Measured: 2.
    pub box_line: u32,
    /// The inset of the core of the box score from the outer edge, in pixels. Measured: 5.
    pub box_inset: u32,
    /// The box search runs apart for box centres at this x of the frame or less, and for box
    /// centres right of it. The side of a box does not come from its x. Measured: 0.93.
    pub split_x: f64,
    /// The least box score of a row (the mean yellow level of the frame minus the mean of the
    /// core). The box alone is never enough: a row needs the plates beside it. Measured: 0.30
    /// (round 2: 0.36 with the side tests, or 0.50 alone).
    pub box_score: f64,

    /// Pale yellow: the yellow level is 0 at b (minus 128) of this value. Measured: 6.
    pub yellow_b_min: f32,
    /// The strict yellow map of the arrow: the yellow level is 0 at b (minus 128) of this value.
    /// A teal plate over an orange wall is yellow in the map of the box, not in this map.
    /// Measured: 20.
    pub yellow_strict_b_min: f32,
    /// Pale yellow: the yellow level grows from 0 to 1 over this range of b (both maps).
    /// Measured: 18.
    pub yellow_b_range: f32,
    /// Pale yellow: the brightness level is 0 at this L. Measured: 120.
    pub yellow_l_min: f32,
    /// Pale yellow: the brightness level grows from 0 to 1 over this range of L. Measured: 50.
    pub yellow_l_range: f32,
    /// Pale yellow: a (minus 128) must be below this value. Measured: 15.
    pub yellow_a_below: f32,
    /// Pale yellow: a (minus 128) must be above this value. Measured: -25.
    pub yellow_a_above: f32,

    /// The width of a colour window beside a box, in pixels. The rule reads green minus red in
    /// the 18 middle lines of the row. Measured: 24.
    pub window: i32,
    /// The distance between 2 colour windows, in pixels. Measured: 4.
    pub window_step: i32,
    /// The colour windows start up to this many pixels from the box. Measured: 300.
    pub window_reach: i32,
    /// The ally window (the window with the highest mean of green minus red on one side of the
    /// box) has this mean or more. Measured: +30 (section 33: +50 makes a death under the COMBAT
    /// REPORT panel 2.5 s late).
    pub ally_window: f64,
    /// The enemy window (the window with the lowest mean) has this mean or less. Measured: -40.
    pub enemy_window: f64,

    /// The width of the arrow window in columns. Measured: 8.
    pub arrow_width: usize,
    /// A kill box with this arrow value or more is a strong sample (the arrow value: the strict
    /// yellow of the middle lines of the row minus the yellow of the gaps above and below it).
    /// Measured: 0.20.
    pub kill_arrow: f64,
    /// A death box with this arrow value or more is a strong sample. Measured: 0.25.
    pub death_arrow: f64,
    /// The first column of the arrow window of a kill box is from this many pixels left to this
    /// many pixels right of the left box edge. Measured: 50.
    pub kill_arrow_reach: i32,
    /// The first column of the arrow window of a death box is from the first value to the second
    /// value of pixels from the right box edge. Measured: -24 and +12.
    pub death_arrow_reach: (i32, i32),

    /// A kill box and a death box whose tops are less than this apart in y are one row with the
    /// own mark at both ends (a self-revive row): it is not a kill and not a death. Each box
    /// within this distance of such a row goes away, before the boxes of one row merge.
    /// Measured: 10.
    pub self_row: f32,
    /// 2 boxes closer than this in y are one row: the stronger box stays. Measured: 16.
    pub row_merge: i32,

    /// A row becomes an event in its sample number `hold` (the samples in which the row is
    /// seen, the first one included), if [`KillFeedRule::strong_samples`] of them have the
    /// arrow. The check runs from the second sample on, so 1 acts as 2. The time of the event is
    /// the time of the first of these samples. Measured: 4 (1.5 s at 2 samples each second).
    pub hold: u32,
    /// The samples of a row with the arrow (strong samples) that an event needs. A row under a
    /// screen effect loses the arrow for some samples. Measured: 2.
    pub strong_samples: u32,
    /// A row gives an event only if it is confirmed this time or less after its first sample.
    /// A row past the limit stays in the tracker and holds its place, but it gives no event. So
    /// [`crate::KillFeedDetector::complete_before`] is never more than this time before the last
    /// sample. `None`: no limit (the rule of round 3 as measured). Default: 3.0 s (section 38,
    /// point 5: each event of the 6 full matches is confirmed 1.5 s or 2.0 s after its first
    /// sample).
    pub confirm_within: Option<Ticks>,
    /// Two rows are the same row only if their plate boundaries (the x where the 2 plates meet)
    /// differ by this many pixels or less. Measured: 1.
    pub plate_tolerance: f64,
    /// A row can move down by this many pixels and stay the same row. A row can move up by any
    /// distance (older rows leave the feed). Measured: 6.
    pub track_down: i32,
    /// A row that is not seen for up to this time is the same row. Measured: 1.5 s.
    pub grace: Ticks,
    /// The life of a row: the game shows a row for about this time. A track that was not seen in
    /// the sample before and whose first sample is older than this takes no new row. A confirmed
    /// row stays in the tracker until its first sample + this time. Measured: 5.0 s.
    pub life: Ticks,

    /// The second set of numbers: a lower box limit that runs beside the rule, for the log of the
    /// first matches only (section 38, point 4). It never makes a clip. `None`: off.
    pub second_set: Option<SecondSet>,

    /// The numbers of the layout test (test F of "No detection", section 32).
    pub layout: LayoutRule,
}

/// The second set of numbers (section 36: box 0.20, and 3 of the 4 samples with the arrow). It
/// is not confirmed on new matches, so its highlights go to the log only. It goes away when the
/// box limit is decided (round 4, WP-AC14).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SecondSet {
    /// The least box score of a row. Default: 0.20.
    pub box_score: f64,
    /// The samples with the arrow that an event needs. Default: 3.
    pub strong_samples: u32,
}

impl Default for SecondSet {
    fn default() -> Self {
        Self {
            box_score: 0.20,
            strong_samples: 3,
        }
    }
}

/// The numbers of the layout test (test F of "No detection", section 32). Rows of any player are
/// right-aligned: a row ends at x 394 to 397 of the picture of the rule. The test fires when most
/// rows end at another x.
#[derive(Clone, Debug, PartialEq)]
pub struct LayoutRule {
    /// The test reads the first this many row places. Measured: 3.
    pub places: u32,
    /// A column is "row" if the mean colour of the 16 middle lines of the row differs from the
    /// mean colour of the 2 gap lines by more than this (sum over blue, green and red).
    /// Measured: 36.
    pub row_threshold: f64,
    /// Holes of this many columns or less in the "row" columns are filled. Measured: 6.
    pub row_gap: usize,
    /// A row place shows a row if its longest run is this many columns or more. Measured: 100.
    pub row_length: u32,
    /// ... and this share or more of the columns of the run are "row" before the fill.
    /// Measured: 0.85.
    pub row_cover: f64,
    /// ... and the text measure at the row place is this or more. Measured: 0.04.
    pub row_text: f64,
    /// A row ends at the usual place if the last column of its run is in this range (both
    /// included). Measured: 388 to 404 (the usual value is 394 to 397).
    pub row_end: (i32, i32),
    /// The columns of the text measure (the first included, the last not). Measured: 150 to 372.
    pub text_columns: (usize, usize),
    /// A pixel is white text if its HSV value (OpenCV, 8 bits) is this or more. Measured: 200.
    pub white_value: u8,
    /// ... and its HSV saturation is this or less. Measured: 60.
    pub white_saturation: u8,
    /// The test counts the samples with a row over this time. Measured: 60 s.
    pub window: Ticks,
    /// The test fires only if the window has this many samples with a row or more. One row is
    /// not enough: 20 samples need the rows of 2 kills or more. Measured: 20.
    pub min_samples: usize,
    /// The test fires if this share of the samples with a row or less are good (a row ends at
    /// the usual place). Measured: 0.10.
    pub good_share: f64,
}

impl Default for LayoutRule {
    fn default() -> Self {
        Self {
            places: 3,
            row_threshold: 36.0,
            row_gap: 6,
            row_length: 100,
            row_cover: 0.85,
            row_text: 0.04,
            row_end: (388, 404),
            text_columns: (150, 372),
            white_value: 200,
            white_saturation: 60,
            window: Ticks::from_secs(60),
            min_samples: 20,
            good_share: 0.10,
        }
    }
}

impl Default for KillFeedRule {
    fn default() -> Self {
        Self {
            width: 410,
            height: 252,
            slot_top: 11,
            slot_pitch: 27,
            slots: 6,
            slot_above: 1,
            slot_below: 3,
            box_widths: vec![38, 41],
            box_height: 24,
            box_line: 2,
            box_inset: 5,
            split_x: 0.93,
            box_score: 0.30,
            yellow_b_min: 6.0,
            yellow_strict_b_min: 20.0,
            yellow_b_range: 18.0,
            yellow_l_min: 120.0,
            yellow_l_range: 50.0,
            yellow_a_below: 15.0,
            yellow_a_above: -25.0,
            window: 24,
            window_step: 4,
            window_reach: 300,
            ally_window: 30.0,
            enemy_window: -40.0,
            arrow_width: 8,
            kill_arrow: 0.20,
            death_arrow: 0.25,
            kill_arrow_reach: 50,
            death_arrow_reach: (-24, 12),
            self_row: 10.0,
            row_merge: 16,
            hold: 4,
            strong_samples: 2,
            confirm_within: Some(Ticks::from_secs(3)),
            plate_tolerance: 1.0,
            track_down: 6,
            grace: Ticks::from_millis(1500),
            life: Ticks::from_secs(5),
            second_set: Some(SecondSet::default()),
            layout: LayoutRule::default(),
        }
    }
}

/// The lines of a row that the colour windows read, from the box top (the first included, the
/// last not): the 18 middle lines.
pub(crate) const PLATE_LINES: (i32, i32) = (3, 21);
/// The gap in pixels between a box and its first colour window.
pub(crate) const WINDOW_GAP: i32 = 2;
/// The width of the smoothing of the column means of green minus red (the plate boundary).
pub(crate) const PLATE_SMOOTH: usize = 9;
/// The lines of the arrow, from the box top (the first included, the last not).
pub(crate) const ARROW_LINES: (i32, i32) = (5, 19);
/// The 2 gap lines of the arrow, from the box top: 2 px above the box and 26 px below its top.
pub(crate) const ARROW_GAPS: (i32, i32) = (-2, 26);

impl KillFeedRule {
    /// The first and the last top row of a box in row place `k`, if the place fits the picture.
    pub(crate) fn slot_rows(&self, k: u32) -> Option<(i32, i32)> {
        let yc = self.slot_top + self.slot_pitch * k as i32;
        let ylo = (yc - self.slot_above).max(0);
        let yhi = (yc + self.slot_below).min(self.height as i32 - self.box_height as i32 - 1);
        (ylo <= yhi).then_some((ylo, yhi))
    }

    /// The least box score for which the detector computes the colours and the arrow: the lower
    /// limit of the rule and of the second set.
    pub(crate) fn feature_score(&self) -> f64 {
        self.second_set
            .map_or(self.box_score, |s| s.box_score.min(self.box_score))
    }

    /// The count of the lines of the picture of the rule that the rule reads, from the top (176
    /// of 252 with the measured numbers: the kill feed rows 1 to 6 and the gap line below row 6).
    pub fn rows_used(&self) -> usize {
        let below = (self.box_height as i32)
            .max(ARROW_GAPS.1 + 1)
            .max(PLATE_LINES.1)
            .max(ARROW_LINES.1);
        let boxes = (0..self.slots)
            .filter_map(|k| self.slot_rows(k))
            .map(|(_, yhi)| yhi + below)
            .max()
            .unwrap_or(0);
        let layout = (0..self.layout.places)
            .map(|k| self.slot_top + self.slot_pitch * k as i32 + crate::layout::LINES_BELOW)
            .max()
            .unwrap_or(0);
        (boxes.max(layout).max(0) as usize).min(self.height as usize)
    }
}
