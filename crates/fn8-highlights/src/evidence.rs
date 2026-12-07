//! The numbers of each highlight and the totals of the detector (research document, section 38,
//! point 8): the first matches of the owner log them, so that the numbers of section 30 that sit
//! near a limit are measured on pictures with no compression.

use std::fmt;

use crate::feed::OwnRow;

/// The numbers of the row of one highlight, over the samples that saw the row up to its
/// confirmation. Each range is (smallest, largest). [`fmt::Display`] gives them in 1 log line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RowEvidence {
    /// The count of the samples of the row.
    pub samples: u32,
    /// The count of the samples with the arrow (strong samples).
    pub strong: u32,
    /// The box score (limit of the rule: 0.30).
    pub box_score: (f32, f32),
    /// The arrow value at the own end of the row (limits: 0.20 for a kill, 0.25 for a death).
    pub arrow: (f32, f32),
    /// The mean of green minus red of the ally window (limit: +30 or more).
    pub ally: (f32, f32),
    /// The mean of green minus red of the enemy window (limit: -40 or less).
    pub enemy: (f32, f32),
    /// The largest plate boundary minus the smallest, in pixels of the picture of the rule
    /// (a track takes a row only within 1 px of its last boundary).
    pub plate_spread: u32,
}

impl Default for RowEvidence {
    fn default() -> Self {
        let empty = (f32::INFINITY, f32::NEG_INFINITY);
        RowEvidence {
            samples: 0,
            strong: 0,
            box_score: empty,
            arrow: empty,
            ally: empty,
            enemy: empty,
            plate_spread: 0,
        }
    }
}

impl RowEvidence {
    /// Adds the numbers of one sample of the row (not the plate boundary: the tracker keeps it).
    pub(crate) fn add(&mut self, row: &OwnRow) {
        let widen = |range: &mut (f32, f32), v: f32| {
            range.0 = range.0.min(v);
            range.1 = range.1.max(v);
        };
        self.samples += 1;
        self.strong += u32::from(row.strong);
        widen(&mut self.box_score, row.score);
        widen(&mut self.arrow, row.arrow);
        widen(&mut self.ally, row.ally);
        widen(&mut self.enemy, row.enemy);
    }
}

impl fmt::Display for RowEvidence {
    /// For example `samples 4, arrow 3; box 0.31..0.45, arrow 0.22..0.81, ally +41..+62, enemy
    /// -88..-55, plate spread 1 px`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "samples {}, arrow {}; box {:.2}..{:.2}, arrow {:.2}..{:.2}, ally {:+.0}..{:+.0}, enemy {:+.0}..{:+.0}, plate spread {} px",
            self.samples,
            self.strong,
            self.box_score.0,
            self.box_score.1,
            self.arrow.0,
            self.arrow.1,
            self.ally.0,
            self.ally.1,
            self.enemy.0,
            self.enemy.1,
            self.plate_spread
        )
    }
}

/// The counts of the detector since the last [`crate::KillFeedDetector::reset`].
/// [`fmt::Display`] gives them in 1 log line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DetectorTotals {
    /// The samples that the detector read.
    pub samples: u64,
    /// The highlights of the rule.
    pub highlights: u64,
    /// The highlights of the second set of numbers (log only).
    pub second_set: u64,
    /// The rows of the rule that ended with no highlight.
    pub rows_without_highlight: u64,
    /// The samples in which the layout test saw a row of any player.
    pub layout_rows: u64,
    /// The samples of `layout_rows` in which a row ended at the usual x (good samples).
    pub layout_good: u64,
    /// How many times the layout test started to fire.
    pub layout_fired: u64,
}

impl std::ops::AddAssign for DetectorTotals {
    fn add_assign(&mut self, other: Self) {
        self.samples += other.samples;
        self.highlights += other.highlights;
        self.second_set += other.second_set;
        self.rows_without_highlight += other.rows_without_highlight;
        self.layout_rows += other.layout_rows;
        self.layout_good += other.layout_good;
        self.layout_fired += other.layout_fired;
    }
}

impl fmt::Display for DetectorTotals {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} samples, {} highlights, {} highlights of the second set, {} rows with no highlight; layout test: {} samples with a row, {} good, fired {} times",
            self.samples,
            self.highlights,
            self.second_set,
            self.rows_without_highlight,
            self.layout_rows,
            self.layout_good,
            self.layout_fired
        )
    }
}
