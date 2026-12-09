//! The numbers of the rule of Overwatch 2 (research document
//! `docs/research/auto-clip-detector-overwatch.md`, section 38). The defaults are the values of
//! the dictionary `P` of the fixed rule of round 3 (WP-AC18, `rules_ow3.frozen.py`, sha256
//! `f582315e`). Only the numbers of `M` (the multi-kill line of the game), `D` (the death box)
//! and the view test are here: the red boxes (`E`, `O`) and their icon score are not a part of
//! the port (WP-AC19, decision 6).

use fn8_types::Ticks;

/// Each number of the rule of Overwatch 2. Pixel values are pixels of the 2 part pictures at the
/// size of a 1920 x 1080 frame ([`OverwatchRule::notice_size`], [`OverwatchRule::band_size`]):
/// the detector scales each part picture to this size. Colours are 8-bit values of the BGR
/// picture. Times are capture times.
///
/// The [`Default`] is the measured rule. A rule with other numbers never panics: a box, a line
/// or a band that does not fit the picture finds nothing.
#[derive(Clone, Debug, PartialEq)]
pub struct OverwatchRule {
    /// The size of the picture of the notice part (the notices below the crosshair).
    /// Measured: 422 x 198 (x 0.390 to 0.610, y 0.675 to 0.858 of a 1920 x 1080 frame).
    pub notice_size: (u32, u32),
    /// The size of the picture of the band part (the lower edge of the dark top band of a
    /// view). Measured: 540 x 49 (x 0.660 to 0.941, y 0.100 to 0.1454).
    pub band_size: (u32, u32),

    /// The column of the middle of the frame in the notice part. A death box and the line are
    /// centred on it. Measured: 211.
    pub centre: u32,
    /// The grey map of a death box: the smallest colour value of a pixel is this or more.
    /// Measured: 185.
    pub grey_min: u8,
    /// The grey map: the largest colour value minus the smallest is this or less. The second
    /// grey map (the grey between the letters) allows 2 times this. Measured: 40.
    pub grey_spread: u8,
    /// The second grey map (the grey between the letters of a death box): the smallest colour
    /// value is this or more. Measured: 150.
    pub grey2_min: u8,
    /// Dark text on a grey box: the largest colour value is this or less. Measured: 125.
    pub dark: u8,
    /// The run of the box colour from the centre column can jump over a gap of this many
    /// pixels (a closing of the grey map with a line of `2 * gap + 1` pixels). Measured: 3.
    pub gap: u32,
    /// A line of a death box: the run on the other side of the centre column is at most this
    /// many pixels shorter. Measured: 40.
    pub death_sym: i32,
    /// The lines of one band differ by this many pixels or less in their run on one side.
    /// Measured: 6.
    pub death_band_w: i32,
    /// The 2 bands of a death box differ by this many pixels or less in their run. Measured: 9.
    pub death_pair_w: i32,
    /// A band has this many lines or more. Measured: 2.
    pub band_min: u32,
    /// The height of a box, in lines (both included). Measured: 24 to 34.
    pub box_h: (u32, u32),
    /// The top of the lower band of a box is this many lines below the top of the upper band
    /// (both included). Measured: 14 to 25.
    pub box_pad: (u32, u32),
    /// The width of a death box, in pixels (both included). Measured: 240 to 422.
    pub death_w: (u32, u32),
    /// The box colour or the text covers this share of the middle lines of a box, or more.
    /// Measured: 0.80.
    pub fill: f64,
    /// The share of dark text in the middle lines of a death box (both included). Measured:
    /// 0.05 to 0.50.
    pub death_text: (f64, f64),
    /// A death box has this many groups of columns with dark text (letters) or more. A flash
    /// of an effect has 1. Measured: 6.
    pub death_runs: u32,
    /// A death box that the rule does not see for longer than this is gone. Measured: 1.0 s.
    pub box_grace: Ticks,
    /// A death box shows for this long at most: a later box of the same width is a new box.
    /// Measured: 3.5 s.
    pub box_life: Ticks,
    /// No second `Death` within this time after a `Death`. Measured: 6.0 s.
    pub death_again: Ticks,

    /// The lines of the line place in the notice part (the first included, the last not).
    /// Measured: 24 to 69.
    pub line_rows: (u32, u32),
    /// The columns of the line place in the notice part (the first included, the last not).
    /// Measured: 91 to 331.
    pub line_cols: (u32, u32),
    /// The lines of the letters of the line (the first included, the last not). Measured: 34
    /// to 59 (25 lines).
    pub line_text: (u32, u32),
    /// The lines of the stars of the icon, above the letters. Measured: 24 to 33.
    pub line_stars: (u32, u32),
    /// The lines of the lower point of the icon, below the letters. Measured: 60 to 68.
    pub line_below: (u32, u32),
    /// A stroke pixel: its smallest colour value is this or more. Measured: 150.
    pub line_white: u8,
    /// A stroke pixel is this much or more above the opening of the line place with a square
    /// of [`OverwatchRule::line_kernel`] pixels (a top-hat: thin light strokes on any
    /// background). Measured: 25.
    pub line_hat: u8,
    /// The side of the square of the top-hat, in pixels. Measured: 7.
    pub line_kernel: u32,
    /// A stroke column has this many stroke pixels or more in the lines of the letters.
    /// Measured: 3.
    pub line_need: u32,
    /// Stroke columns this many pixels apart or less are one group. Measured: 18.
    pub line_gap: u32,
    /// The group starts at the stroke columns this many pixels or less from the centre column.
    /// Measured: 30.
    pub line_seed: u32,
    /// This many lines of the letters or more have strokes (4 px, or 4% of the width of the
    /// group). Measured: 21.
    pub line_tall: u32,
    /// The first line with strokes (both included). Measured: 32 to 36.
    pub line_top: (i32, i32),
    /// The last line with strokes (both included). Measured: 54 to 60.
    pub line_bottom: (i32, i32),
    /// The share of stroke pixels in the group (both included, after the rounding to 3
    /// decimals of the reference). Measured: 0.18 to 0.60.
    pub line_fill: (f64, f64),
    /// Stroke pixels above the letters at the left end of the group (the stars): this many or
    /// more. Measured: 8.
    pub line_star: u32,
    /// Stroke pixels below the letters at the left end of the group (the lower point of the
    /// icon): this many or more. Measured: 12.
    pub line_tip: u32,
    /// Stroke pixels in the 20 columns left of the group: this many or fewer. Measured: 6.
    pub line_side: u32,
    /// The icon is in the first this many columns of the group (the columns from 4 px left of
    /// the group). Measured: 34.
    pub line_icon: u32,
    /// A flat light pixel of the group is this many levels or less from the median of the
    /// light pixels. Measured: 8.
    pub line_flat: i32,
    /// Not a line: a share of light pixels over the first value with a flat share of the second
    /// value or more (a light pill with dark text, `PERK EQUIPPED!`). Measured: 0.70 and 0.46.
    pub line_pill: (f64, f64),
    /// The middle of the line, a column of the notice part. Measured: 209.0.
    pub line_middle: f64,
    /// Each end of the group is this many pixels or less from its place for the level.
    /// Measured: 4.5.
    pub line_end: f64,
    /// The width of the group (the icon and the English words) for each level, in pixels (both
    /// included), in the order of the tests. Measured: level 3 139 to 149, level 2 152 to 162,
    /// level 6 166 to 176, level 5 180 to 189, level 4 190 to 201.
    pub line_levels: [(u8, u32, u32); 5],
    /// A line with a width in this range and no level is "a line with no level" (both
    /// included). Measured: 136 to 204.
    pub line_any: (u32, u32),

    /// A level is known when 2 samples this far apart or less show it, with no other level
    /// between them. Measured: 1.5 s.
    pub moment_pair: Ticks,
    /// Before its first `M`, a moment starts again if no line shows for longer than this.
    /// Measured: 1.0 s.
    pub moment_start: Ticks,
    /// After its first `M`, a moment ends when no line shows for longer than this. Measured:
    /// 3.0 s.
    pub moment_gap: Ticks,
    /// A moment gives its first `M` this long or less after its first sample, or never.
    /// Measured: 3.0 s.
    pub moment_within: Ticks,

    /// The lines of the band part in which the rule looks for the lower edge of the top band
    /// (the first included, the last not; frame lines 112 to 153). Measured: 4 to 46.
    pub band_rows: (u32, u32),
    /// The step compares the mean of this many lines below a line with the mean of this many
    /// lines above it. Measured: 3.
    pub step_up: u32,
    /// The lines below start this many lines below the line; the lines above end this many
    /// lines above it. Measured: 1.
    pub step_gap: u32,
    /// A column has a step if the lower mean is larger by this share of itself ... Measured:
    /// 0.25.
    pub step_rel: f32,
    /// ... and by this many levels or more. Measured: 6.
    pub step_min: f32,
    /// The edge of the top band: a step in this share of the columns of one line, or more
    /// (after the rounding to 3 decimals of the reference). Measured: 0.90.
    pub view_step: f64,
    /// ... in this many samples that follow each other: then the time of the last view is set.
    /// Measured: 2.
    pub view_samples: u32,
    /// No `M` and no `D` if the edge showed this long or less before the first sample of the
    /// sign. Measured: 4.0 s.
    pub view_hold: Ticks,
}

impl Default for OverwatchRule {
    /// The measured rule of round 3 (`P` of `rules_ow3.frozen.py`).
    fn default() -> Self {
        OverwatchRule {
            notice_size: (422, 198),
            band_size: (540, 49),
            centre: 211,
            grey_min: 185,
            grey_spread: 40,
            grey2_min: 150,
            dark: 125,
            gap: 3,
            death_sym: 40,
            death_band_w: 6,
            death_pair_w: 9,
            band_min: 2,
            box_h: (24, 34),
            box_pad: (14, 25),
            death_w: (240, 422),
            fill: 0.80,
            death_text: (0.05, 0.50),
            death_runs: 6,
            box_grace: Ticks::from_millis(1000),
            box_life: Ticks::from_millis(3500),
            death_again: Ticks::from_millis(6000),
            line_rows: (24, 69),
            line_cols: (91, 331),
            line_text: (34, 59),
            line_stars: (24, 33),
            line_below: (60, 68),
            line_white: 150,
            line_hat: 25,
            line_kernel: 7,
            line_need: 3,
            line_gap: 18,
            line_seed: 30,
            line_tall: 21,
            line_top: (32, 36),
            line_bottom: (54, 60),
            line_fill: (0.18, 0.60),
            line_star: 8,
            line_tip: 12,
            line_side: 6,
            line_icon: 34,
            line_flat: 8,
            line_pill: (0.70, 0.46),
            line_middle: 209.0,
            line_end: 4.5,
            line_levels: [
                (3, 139, 149),
                (2, 152, 162),
                (6, 166, 176),
                (5, 180, 189),
                (4, 190, 201),
            ],
            line_any: (136, 204),
            moment_pair: Ticks::from_millis(1500),
            moment_start: Ticks::from_millis(1000),
            moment_gap: Ticks::from_millis(3000),
            moment_within: Ticks::from_millis(3000),
            band_rows: (4, 46),
            step_up: 3,
            step_gap: 1,
            step_rel: 0.25,
            step_min: 6.0,
            view_step: 0.90,
            view_samples: 2,
            view_hold: Ticks::from_millis(4000),
        }
    }
}
