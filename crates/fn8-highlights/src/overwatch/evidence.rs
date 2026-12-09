//! The numbers of each highlight of Overwatch 2, of each sign that the rule stopped, and the
//! totals (WP-AC19, part A, point 5): the match of the owner is the proof that counts, so the
//! log shows what the detector saw.

use std::fmt;

use fn8_types::Ticks;

/// The numbers of one `Kill` of a multi-kill line of the game. A known level of the line gives
/// 1 `Kill` for each new level, each with these numbers. [`fmt::Display`] gives 1 log line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MultiKillEvidence {
    /// The capture time of the first sample of the moment of the line.
    pub first: Ticks,
    /// The time from the first sample of the moment to the sample that made the level known.
    pub delay: Ticks,
    /// The level of the line (2 for `DOUBLE KILL` to 6 for `SEXTUPLE KILL`).
    pub level: u8,
    /// This kill is kill number `kill` (from 1) of the kills of this level.
    pub kill: u8,
    /// The kills of this level: the level at the first level of a moment, then the new levels.
    pub kills: u8,
    /// The width of the group (the icon and the words), in pixels of the notice part at 1080p.
    pub width: u32,
    /// The first column of the group.
    pub left: i32,
    /// The last column of the group.
    pub right: i32,
    /// The width of the row of the stars above the icon (a number for the log, not a test).
    pub stars: u32,
    /// The share of stroke pixels in the group (limits 0.18 to 0.60).
    pub strokes: f32,
    /// The share of light pixels in the group (the pill test: over 0.70 ...).
    pub light: f32,
    /// The share of the light pixels that are flat (... with 0.46 or more is a pill).
    pub flat: f32,
    /// The count of the lines of the letters with strokes (limit 21 of 25).
    pub letter_lines: u32,
    /// The step share of the band part in the sample of the level (a view from 0.90).
    pub step: f32,
}

impl fmt::Display for MultiKillEvidence {
    /// For example `multi-kill line level 3 (kill 1 of 1), delay 0.50 s, group 144 px (138 to
    /// 281), stars 13 px, strokes 0.514, light 0.514, flat 1.000, letter lines 25, step 0.000`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "multi-kill line level {} (kill {} of {}), delay {:.2} s, group {} px ({} to {}), stars {} px, strokes {:.3}, light {:.3}, flat {:.3}, letter lines {}, step {:.3}",
            self.level,
            self.kill,
            self.kills,
            self.delay.as_secs_f64(),
            self.width,
            self.left,
            self.right,
            self.stars,
            self.strokes,
            self.light,
            self.flat,
            self.letter_lines,
            self.step
        )
    }
}

/// The numbers of one `Death`: the death box of the notice part. [`fmt::Display`] gives 1 log
/// line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeathEvidence {
    /// The width of the box, in pixels of the notice part at 1080p (limits 240 to 422).
    pub width: u32,
    /// The count of the groups of columns with dark text (limit 6 or more).
    pub groups: u32,
    /// The share of dark text in the middle lines of the box (limits 0.05 to 0.50).
    pub text: f32,
    /// The step share of the band part in the sample of the box (a view from 0.90).
    pub step: f32,
}

impl fmt::Display for DeathEvidence {
    /// For example `death box 300 px, 8 text groups, text 0.096, step 0.000`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "death box {} px, {} text groups, text {:.3}, step {:.3}",
            self.width, self.groups, self.text, self.step
        )
    }
}

/// The kind of a sign that the rule stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopKind {
    /// A known level of the line while a view shows, or 4.0 s or less after a view.
    MultiKillInView,
    /// The first known level of a moment more than 3.0 s after its first sample.
    MultiKillTooLate,
    /// A death box 4.0 s or less after a view (a kill cam shows the death box of the killer).
    DeathInView,
}

impl StopKind {
    /// The words of the log: `M in a view`, `M too late` or `D in a view`.
    pub fn words(self) -> &'static str {
        match self {
            StopKind::MultiKillInView => "M in a view",
            StopKind::MultiKillTooLate => "M too late",
            StopKind::DeathInView => "D in a view",
        }
    }
}

/// A sign that the rule stopped: it gives no highlight. [`fmt::Display`] gives 1 log line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stopped {
    /// What the rule stopped.
    pub kind: StopKind,
    /// The capture time of the first sample of the sign (the moment, or the box).
    pub first: Ticks,
    /// The capture time of the sample that stopped it.
    pub at: Ticks,
    /// The level of the line (0 for a death box).
    pub level: u8,
    /// The step share of the band part in the sample that stopped it.
    pub step: f32,
}

impl fmt::Display for Stopped {
    /// For example `M in a view: level 2, from the first sample 0.25 s, step 1.000`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}: level {}, from the first sample {:.2} s, step {:.3}",
            self.kind.words(),
            self.level,
            (self.at - self.first).as_secs_f64(),
            self.step
        )
    }
}

/// The counts of the detector of Overwatch 2 since the last reset. [`fmt::Display`] gives 1
/// log line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OverwatchTotals {
    /// The samples that the detector read.
    pub samples: u64,
    /// The samples with a line (with a level or with no level).
    pub line_samples: u64,
    /// The samples with a line with a level.
    pub level_samples: u64,
    /// The samples with the edge of the top band (step share 0.90 or more).
    pub step_samples: u64,
    /// The moments of the line.
    pub moments: u64,
    /// The known levels that gave kills (`M`).
    pub multi_kills: u64,
    /// The `Kill` highlights.
    pub kills: u64,
    /// The `Death` highlights.
    pub deaths: u64,
    /// The stopped signs `M in a view`.
    pub stopped_view: u64,
    /// The stopped signs `M too late`.
    pub stopped_late: u64,
    /// The stopped signs `D in a view`.
    pub stopped_death_view: u64,
}

impl std::ops::AddAssign for OverwatchTotals {
    fn add_assign(&mut self, other: Self) {
        self.samples += other.samples;
        self.line_samples += other.line_samples;
        self.level_samples += other.level_samples;
        self.step_samples += other.step_samples;
        self.moments += other.moments;
        self.multi_kills += other.multi_kills;
        self.kills += other.kills;
        self.deaths += other.deaths;
        self.stopped_view += other.stopped_view;
        self.stopped_late += other.stopped_late;
        self.stopped_death_view += other.stopped_death_view;
    }
}

impl fmt::Display for OverwatchTotals {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} samples, {} with a line, {} with a level, {} with the edge of a view; {} moments, {} known levels, {} kills, {} deaths; stopped: {} M in a view, {} M too late, {} D in a view",
            self.samples,
            self.line_samples,
            self.level_samples,
            self.step_samples,
            self.moments,
            self.multi_kills,
            self.kills,
            self.deaths,
            self.stopped_view,
            self.stopped_late,
            self.stopped_death_view
        )
    }
}
