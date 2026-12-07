//! The kill feed detector for Valorant: steps 1 to 7 of section 4 of the research document, with
//! the 4 changes of section 14 (round 2).

use fn8_types::Ticks;
use fn8_types::highlight::HighlightKind;

use crate::Highlight;
use crate::bars::{BlackBarRule, BlackBars};
use crate::feed::{FeedMaps, SlotBox, rows};
use crate::picture::{FeedPicture, PictureError, Scaler};
use crate::rule::KillFeedRule;
use crate::tracker::RowTracker;

/// Finds the kills and the deaths of the player in the kill feed of Valorant: the rows with the
/// own mark (a pale yellow frame around the own portrait). It keeps the rows between samples, and
/// runs the black bar test on the same pictures.
#[derive(Debug)]
pub struct KillFeedDetector {
    rule: KillFeedRule,
    scaler: Scaler,
    maps: FeedMaps,
    slots: Vec<[SlotBox; 2]>,
    kill_rows: Vec<i32>,
    death_rows: Vec<i32>,
    kills: RowTracker,
    deaths: RowTracker,
    bars: BlackBars,
    last: Option<Ticks>,
}

impl Default for KillFeedDetector {
    /// The measured rule and the default black bar test.
    fn default() -> Self {
        Self::new(KillFeedRule::default(), BlackBarRule::default())
    }
}

impl KillFeedDetector {
    /// A detector with the numbers of `rule` and of `bars`.
    pub fn new(rule: KillFeedRule, bars: BlackBarRule) -> Self {
        Self {
            maps: FeedMaps::new(&rule),
            rule,
            scaler: Scaler::default(),
            slots: Vec::new(),
            kill_rows: Vec::new(),
            death_rows: Vec::new(),
            kills: RowTracker::default(),
            deaths: RowTracker::default(),
            bars: BlackBars::new(bars),
            last: None,
        }
    }

    /// The numbers of the rule.
    pub fn rule(&self) -> &KillFeedRule {
        &self.rule
    }

    /// Takes one picture of the kill feed region and gives the new highlights (`Kill` or
    /// `Death`), oldest first. The time of a highlight is the capture time of the first of the
    /// [`KillFeedRule::hold`] samples (4 with the measured rule, 1.5 s) that confirm its row, so
    /// it is earlier than `picture.at`.
    ///
    /// The detector expects 2 samples each second. A late or a missing sample is not an error:
    /// the grace time, the gap and the life of the rule use the capture times. A picture that
    /// the detector cannot read gives an error, and the detector keeps its state.
    pub fn sample(&mut self, picture: &FeedPicture) -> Result<Vec<Highlight>, PictureError> {
        picture.check()?;
        if self.last.is_some_and(|last| picture.at <= last) {
            return Err(PictureError::Time);
        }
        self.last = Some(picture.at);
        let size = (self.rule.width, self.rule.height);
        let used = self.rule.rows_used();
        self.scaler
            .scale(picture, size, used, &mut self.maps.picture);
        self.bars
            .sample(&self.maps.picture, size.0 as usize, used, picture.at);
        self.maps.slots(&self.rule, &mut self.slots);
        rows(
            &self.rule,
            &self.slots,
            &mut self.kill_rows,
            &mut self.death_rows,
        );

        let mut times = Vec::new();
        let mut found = Vec::new();
        self.kills
            .step(&self.rule, &mut self.kill_rows, picture.at, &mut times);
        found.extend(times.drain(..).map(|at| Highlight {
            kind: HighlightKind::Kill,
            at,
        }));
        self.deaths
            .step(&self.rule, &mut self.death_rows, picture.at, &mut times);
        found.extend(times.drain(..).map(|at| Highlight {
            kind: HighlightKind::Death,
            at,
        }));
        found.sort_by_key(|h| h.at);
        Ok(found)
    }

    /// Each highlight with a time before this value is already out of [`KillFeedDetector::sample`]:
    /// a row that can still give a highlight started at this time or later. A highlight has the
    /// time of the first of the [`KillFeedRule::hold`] samples (4 with the measured rule) that
    /// confirm its row, so this value stays at the first sample of a new row until the row has
    /// its highlight or the tracker drops it. Give it to [`crate::ClipPlanner::poll`]. Before
    /// the first sample: the earliest time.
    pub fn complete_before(&self) -> Ticks {
        let Some(last) = self.last else {
            return Ticks(i64::MIN);
        };
        [self.kills.pending_since(), self.deaths.pending_since()]
            .into_iter()
            .flatten()
            .fold(last + Ticks(1), Ticks::min)
    }

    /// True while the black bar test fires (test B of "No detection"): the right 5% of the
    /// frame was black and flat in 80% of the last 10 s while the picture left of it moved. Test
    /// A (the capture size) is [`crate::is_16_by_9`].
    pub fn no_detection(&self) -> bool {
        self.bars.fires()
    }

    /// Forgets the rows and the black bar window. Call it when the game or the capture changes.
    pub fn reset(&mut self) {
        self.kills.reset();
        self.deaths.reset();
        self.bars.reset();
        self.last = None;
    }

    /// The box values of each row place in the last sample (for the parity test).
    #[cfg(test)]
    pub(crate) fn slots(&self) -> &[[SlotBox; 2]] {
        &self.slots
    }

    /// The tops of the kill rows and of the death rows of the last sample, sorted (for the parity
    /// test).
    #[cfg(test)]
    pub(crate) fn rows(&self) -> (&[i32], &[i32]) {
        (&self.kill_rows, &self.death_rows)
    }
}
