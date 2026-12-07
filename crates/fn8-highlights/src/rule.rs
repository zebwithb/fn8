//! The numbers of the kill feed rule (research document, sections 4 and 14). The defaults are the
//! measured values of WP-AC1 (`rules.py` and `det.py` of the prototype) with the 4 changes of
//! round 2 (WP-AC4, `rules2.py`: `rows4`, `track_events` with `life` and `gap`, `p4_events`).

use fn8_types::Ticks;

/// Each number of the kill feed rule. Pixel values are pixels of the picture of the rule
/// ([`KillFeedRule::width`] x [`KillFeedRule::height`], the region at 2/3 of 1080p). Colours are
/// 8-bit values: Lab as OpenCV computes it for 8 bits (L from 0 to 255, a and b with 128 added),
/// and the BGR values of the picture.
///
/// The [`Default`] is the measured rule. A rule with other numbers never panics: a box or a strip
/// that does not fit the picture finds nothing.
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
    /// The search above and below the top of each row place, in pixels. Measured: 5.
    pub slot_search: i32,

    /// The widths of the own mark (the box around the own portrait) that the rule tries, in
    /// pixels (0.030 and 0.032 of the frame). The first width wins a tie. Measured: 38 and 41.
    pub box_widths: Vec<u32>,
    /// The height of the own mark, in pixels (0.033 of the frame). Measured: 24.
    pub box_height: u32,
    /// The thickness of the frame of the box score, in pixels. Measured: 2.
    pub box_line: u32,
    /// The inset of the core of the box score from the outer edge, in pixels. Measured: 5.
    pub box_inset: u32,

    /// Pale yellow: the yellow level is 0 at b (minus 128) of this value. Measured: 6.
    pub yellow_b_min: f32,
    /// Pale yellow: the yellow level grows from 0 to 1 over this range of b. Measured: 18.
    pub yellow_b_range: f32,
    /// Pale yellow: the brightness level is 0 at this L. Measured: 120.
    pub yellow_l_min: f32,
    /// Pale yellow: the brightness level grows from 0 to 1 over this range of L. Measured: 50.
    pub yellow_l_range: f32,
    /// Pale yellow: a (minus 128) must be below this value. Measured: 15.
    pub yellow_a_below: f32,
    /// Pale yellow: a (minus 128) must be above this value. Measured: -25.
    pub yellow_a_above: f32,

    /// Ally colour: green minus red is this value or more. Measured: 12.
    pub ally_green_over_red: i16,
    /// Ally colour: blue minus red is this value or more. Measured: 0.
    pub ally_blue_over_red: i16,
    /// The width of the strip next to the box in which the rule counts ally colour. Measured: 28.
    pub ally_strip: i32,
    /// The gap between the right edge of a kill box and its strip. Measured: 2.
    pub ally_gap_kill: i32,
    /// The gap between the left edge of a death box and its strip. Measured: 1.
    pub ally_gap_death: i32,
    /// The first row of the box that the strip covers. Measured: 3.
    pub ally_row_top: i32,
    /// The row of the box below the last row that the strip covers. Measured: 21.
    pub ally_row_bottom: i32,

    /// The depth of each side of the box in the side test (the yellow level of a side is the
    /// mean of the largest value across this depth). Measured: 3.
    pub side_depth: usize,

    /// A kill box has its centre at this x of the frame or less. A death box has its centre
    /// right of it. Measured: 0.93.
    pub kill_max_x: f64,
    /// A kill box with this score or more is a kill row without the other tests. Measured: 0.50.
    pub kill_strong: f64,
    /// The least score of a kill box. Measured: 0.36.
    pub kill_score: f64,
    /// The least share of ally colour right of a kill box. Measured: 0.20.
    pub kill_ally: f64,
    /// The least yellow level of the weakest side of a kill box. Measured: 0.20.
    pub kill_side: f64,
    /// The second kill test (round 2): a kill box with this score or more and
    /// [`KillFeedRule::second_kill_ally`] or more ally colour is a kill row, with no side test.
    /// It finds the own mark when the game draws it as a thin outline around the whole row: the
    /// box around the portrait then has a weak right side. Measured: 0.42.
    pub second_kill_score: f64,
    /// The least share of ally colour right of a kill box in the second kill test.
    /// Measured: 0.80.
    pub second_kill_ally: f64,

    /// The least x of the centre of a death box, as a fraction of the frame. Measured: 0.955.
    pub death_min_x: f64,
    /// The largest x of the centre of a death box. Measured: 0.985.
    pub death_max_x: f64,
    /// A death box with this score or more is a death row without the other tests.
    /// Measured: 0.50.
    pub death_strong: f64,
    /// The least score of a death box. Measured: 0.36.
    pub death_score: f64,
    /// The least share of ally colour left of a death box. Measured: 0.50.
    pub death_ally: f64,
    /// The least yellow level of the weakest side of a death box. Measured: 0.35.
    pub death_side: f64,

    /// A kill box and a death box whose tops are less than this apart in y are one row with the
    /// own mark on both sides (a self-revive row): it is not a kill and not a death. Each box
    /// within this distance of such a row goes away, before the boxes of one row merge.
    /// Measured: 10.
    pub self_row: f32,

    /// 2 boxes closer than this in y are one row: the stronger box stays. Measured: 16.
    pub row_merge: i32,

    /// A row can move up by this many pixels between 2 samples and stay the same row (older
    /// rows leave the feed). Measured: 34.
    pub track_up: i32,
    /// A row can move down by this many pixels and stay the same row. Measured: 6.
    pub track_down: i32,
    /// A row that is not seen for up to this time is the same row. Measured: 1.5 s.
    pub grace: Ticks,
    /// The life of a row: the game shows a row for about this time. A track whose first sample
    /// is older than this, and that was not seen for more than [`KillFeedRule::gap`], takes no
    /// new row: a row at its place is a new row. A confirmed row that left the tracker is the
    /// same row as a row that comes back at the same place or up to [`KillFeedRule::track_up`]
    /// higher only until its first sample + this time. Measured: 5.0 s.
    pub life: Ticks,
    /// A track not seen for more than this time can end its life (see [`KillFeedRule::life`]).
    /// With 2 samples each second, a track not seen in the last sample. Measured: 0.6 s.
    pub gap: Ticks,
    /// A new row becomes an event in its sample number `hold` (the samples in which the row is
    /// seen, the first one included). The check runs from the second sample on, so 1 acts as 2.
    /// The time of the event is the time of the first of these samples. Measured: 4 (1.5 s at 2
    /// samples each second).
    pub hold: u32,
}

impl Default for KillFeedRule {
    fn default() -> Self {
        Self {
            width: 410,
            height: 252,
            slot_top: 11,
            slot_pitch: 27,
            slots: 6,
            slot_search: 5,
            box_widths: vec![38, 41],
            box_height: 24,
            box_line: 2,
            box_inset: 5,
            yellow_b_min: 6.0,
            yellow_b_range: 18.0,
            yellow_l_min: 120.0,
            yellow_l_range: 50.0,
            yellow_a_below: 15.0,
            yellow_a_above: -25.0,
            ally_green_over_red: 12,
            ally_blue_over_red: 0,
            ally_strip: 28,
            ally_gap_kill: 2,
            ally_gap_death: 1,
            ally_row_top: 3,
            ally_row_bottom: 21,
            side_depth: 3,
            kill_max_x: 0.93,
            kill_strong: 0.50,
            kill_score: 0.36,
            kill_ally: 0.20,
            kill_side: 0.20,
            second_kill_score: 0.42,
            second_kill_ally: 0.80,
            death_min_x: 0.955,
            death_max_x: 0.985,
            death_strong: 0.50,
            death_score: 0.36,
            death_ally: 0.50,
            death_side: 0.35,
            self_row: 10.0,
            row_merge: 16,
            track_up: 34,
            track_down: 6,
            grace: Ticks::from_millis(1500),
            life: Ticks::from_secs(5),
            gap: Ticks::from_millis(600),
            hold: 4,
        }
    }
}

impl KillFeedRule {
    /// The first and the last top row of a box in row place `k`, if the place fits the picture.
    pub(crate) fn slot_rows(&self, k: u32) -> Option<(i32, i32)> {
        let yc = self.slot_top + self.slot_pitch * k as i32;
        let ylo = (yc - self.slot_search).max(0);
        let yhi = (yc + self.slot_search).min(self.height as i32 - self.box_height as i32 - 1);
        (ylo <= yhi).then_some((ylo, yhi))
    }

    /// The count of the rows of the picture of the rule that the rule reads, from the top (175
    /// of 252 with the measured numbers: the kill feed rows 1 to 6).
    pub fn rows_used(&self) -> usize {
        (0..self.slots)
            .filter_map(|k| self.slot_rows(k))
            .map(|(_, yhi)| (yhi + self.box_height as i32) as usize)
            .max()
            .unwrap_or(0)
    }
}
