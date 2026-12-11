//! The kill feed detector for Valorant: the rule of round 3 of the research document (section
//! 30, `rules3.frozen.py`), with the 3 additions of the review (section 38): the confirm limit,
//! the second set of numbers, and the numbers of each highlight.

use fn8_types::Ticks;

use crate::Highlight;
use crate::bars::{BlackBarRule, BlackBars};
use crate::evidence::{DetectorTotals, RowEvidence};
use crate::feed::{BoxFeatures, FeedMaps, OwnRow, own_rows};
use crate::layout::Layout;
use crate::picture::{FeedPicture, PictureError, Scaler};
use crate::rule::KillFeedRule;
use crate::tracker::{TrackRule, Tracker};

/// Finds the kills and the deaths of the player in the kill feed of Valorant: the rows with the
/// own mark (a pale yellow frame around the own portrait, the yellow arrow at the own end, and
/// the ally plate and the enemy plate in the order of the side). It keeps the rows between
/// samples, and runs the black bar test and the layout test on the same pictures.
#[derive(Debug)]
pub struct KillFeedDetector {
    rule: KillFeedRule,
    track_rule: TrackRule,
    second_rule: Option<(f64, TrackRule)>,
    scaler: Scaler,
    maps: FeedMaps,
    boxes: Vec<[BoxFeatures; 2]>,
    rows: Vec<OwnRow>,
    second_rows: Vec<OwnRow>,
    tracker: Tracker,
    second_tracker: Tracker,
    layout: Layout,
    layout_features: Vec<[f32; 4]>,
    bars: BlackBars,
    last: Option<Ticks>,
    evidence: Vec<RowEvidence>,
    second_set: Vec<(Highlight, RowEvidence)>,
    totals: DetectorTotals,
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
            track_rule: TrackRule::new(&rule, rule.strong_samples),
            second_rule: rule
                .second_set
                .map(|s| (s.box_score, TrackRule::new(&rule, s.strong_samples))),
            rule,
            scaler: Scaler::default(),
            boxes: Vec::new(),
            rows: Vec::new(),
            second_rows: Vec::new(),
            tracker: Tracker::default(),
            second_tracker: Tracker::default(),
            layout: Layout::new(),
            layout_features: Vec::new(),
            bars: BlackBars::new(bars),
            last: None,
            evidence: Vec::new(),
            second_set: Vec::new(),
            totals: DetectorTotals::default(),
        }
    }

    /// The numbers of the rule.
    pub fn rule(&self) -> &KillFeedRule {
        &self.rule
    }

    /// Takes one picture of the kill feed region and gives the new highlights (`Kill` or
    /// `Death`), oldest first. The time of a highlight is the capture time of the first sample
    /// of its row, so it is earlier than `picture.at`: a row is confirmed in its sample number
    /// [`KillFeedRule::hold`] (4 with the measured rule, 1.5 s), when
    /// [`KillFeedRule::strong_samples`] of them have the arrow, and at most
    /// [`KillFeedRule::confirm_within`] after its first sample. [`KillFeedDetector::evidence`]
    /// gives the numbers of the row of each highlight.
    ///
    /// The detector expects 2 samples each second. A late or a missing sample is not an error:
    /// the grace time and the life of the rule use the capture times. A picture that the
    /// detector cannot read gives an error, and the detector keeps its state.
    pub fn sample(&mut self, picture: &FeedPicture) -> Result<Vec<Highlight>, PictureError> {
        self.evidence.clear();
        self.second_set.clear();
        picture.check()?;
        if self.last.is_some_and(|last| picture.at <= last) {
            return Err(PictureError::Time);
        }
        self.last = Some(picture.at);
        let at = picture.at;
        let size = (self.rule.width, self.rule.height);
        let used = self.rule.rows_used();
        self.scaler
            .scale(picture, size, used, &mut self.maps.picture);
        self.bars
            .sample(&self.maps.picture, size.0 as usize, used, at);
        self.layout.features(
            &self.rule,
            &self.maps.picture,
            used,
            &mut self.layout_features,
        );
        let layout = self
            .layout
            .step(&self.rule.layout, &self.layout_features, at);
        self.maps.features(&self.rule, &mut self.boxes);

        own_rows(&self.rule, &self.boxes, self.rule.box_score, &mut self.rows);
        let mut found = Vec::new();
        let ended = self
            .tracker
            .step(&self.track_rule, &self.rows, at, &mut found);
        // Oldest first; a stable sort keeps the order of the tracker for equal times.
        found.sort_by_key(|(h, _)| h.at);
        self.evidence.extend(found.iter().map(|(_, e)| *e));

        if let Some((box_score, second)) = &self.second_rule {
            own_rows(&self.rule, &self.boxes, *box_score, &mut self.second_rows);
            self.second_tracker
                .step(second, &self.second_rows, at, &mut self.second_set);
            self.second_set.sort_by_key(|(h, _)| h.at);
        }

        let totals = &mut self.totals;
        totals.samples += 1;
        totals.highlights += found.len() as u64;
        totals.second_set += self.second_set.len() as u64;
        totals.rows_without_highlight += ended;
        totals.layout_rows += u64::from(layout.row);
        totals.layout_good += u64::from(layout.good);
        totals.layout_fired += u64::from(layout.started);
        Ok(found.into_iter().map(|(h, _)| h).collect())
    }

    /// The numbers of the row of each highlight that the last call of
    /// [`KillFeedDetector::sample`] gave, in the same order: one item for each highlight.
    pub fn evidence(&self) -> &[RowEvidence] {
        &self.evidence
    }

    /// The highlights of the second set of numbers ([`KillFeedRule::second_set`]) in the last
    /// call of [`KillFeedDetector::sample`], oldest first, with the numbers of their rows. They
    /// are for the log of the first matches only: they never make a clip, and they do not
    /// change [`KillFeedDetector::complete_before`]. This method goes away when the box limit
    /// is decided (round 4).
    pub fn second_set(&self) -> &[(Highlight, RowEvidence)] {
        &self.second_set
    }

    /// Each highlight with a time before this value is already out of
    /// [`KillFeedDetector::sample`]: a row that can still give a highlight started at this time
    /// or later. A highlight has the time of the first sample of its row, so this value stays
    /// at the first sample of a new row until the row has its highlight, the tracker drops it,
    /// or the confirm limit ends ([`KillFeedRule::confirm_within`]: then this value is at most
    /// 3.0 s before the last sample). Give it to [`crate::ClipPlanner::poll`]. Before the first
    /// sample: the earliest time.
    pub fn complete_before(&self) -> Ticks {
        let Some(last) = self.last else {
            return Ticks(i64::MIN);
        };
        self.tracker
            .pending_since(&self.track_rule)
            .map_or(last + Ticks(1), |first| first.min(last + Ticks(1)))
    }

    /// True while the black bar test fires (test B of "No detection"): the right 5% of the
    /// frame was black and flat in 80% of the last 10 s while the picture left of it moved. Test
    /// A (the capture shape) is [`crate::GameDetector::place`]. The layout test is apart:
    /// [`KillFeedDetector::layout_lost`].
    pub fn no_detection(&self) -> bool {
        self.bars.fires()
    }

    /// The place of the region picture in the frame for the black bar test: its left edge and
    /// its width as fractions of the frame width ([`crate::Place::span`]). The default is the
    /// 16:9 region ([`crate::FEED_REGION`]: 0.68 and 0.32). A new place resets the black bar
    /// test.
    pub fn set_span(&mut self, left: f64, width: f64) {
        self.bars.set_span(left, width);
    }

    /// True while the layout test fires (test F of "No detection", section 32): the last 60 s
    /// have 20 or more samples with a row of any player, and 10% or less of them have a row
    /// that ends at the usual x. The recorder writes it to the log only: it does not show
    /// `No detection` for it until matches of the owner show 0 false alarms (section 38,
    /// point 6).
    pub fn layout_lost(&self) -> bool {
        self.layout.fires()
    }

    /// The counts since the last reset or the last call, and a new count from 0 (the rows
    /// stay).
    pub(crate) fn take_totals(&mut self) -> DetectorTotals {
        std::mem::take(&mut self.totals)
    }

    /// The counts since the last [`KillFeedDetector::reset`].
    pub fn totals(&self) -> DetectorTotals {
        self.totals
    }

    /// Forgets the rows, the black bar window, the layout window and the totals. Call it when
    /// the game or the capture changes.
    pub fn reset(&mut self) {
        self.tracker.reset();
        self.second_tracker.reset();
        self.layout.reset();
        self.bars.reset();
        self.last = None;
        self.evidence.clear();
        self.second_set.clear();
        self.totals = DetectorTotals::default();
    }

    /// The boxes of each row place in the last sample (for the tests).
    #[cfg(test)]
    pub(crate) fn boxes(&self) -> &[[BoxFeatures; 2]] {
        &self.boxes
    }

    /// The own rows of the rule and of the second set in the last sample (for the tests).
    #[cfg(test)]
    pub(crate) fn own_rows(&self) -> (&[OwnRow], &[OwnRow]) {
        (&self.rows, &self.second_rows)
    }

    /// The features of the layout test in the last sample (for the parity test).
    #[cfg(test)]
    pub(crate) fn layout_features(&self) -> &[[f32; 4]] {
        &self.layout_features
    }

    /// S and V of OpenCV for one pixel (for the parity test).
    #[cfg(test)]
    pub(crate) fn hsv(&self, b: u8, g: u8, r: u8) -> (u8, u8) {
        self.layout.hsv(b, g, r)
    }
}
