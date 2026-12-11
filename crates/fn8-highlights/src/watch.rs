//! One front for the recorder: the detector of a game of [`crate::games`], with the same calls
//! for each game. The recorder names no game and no detector type.

use std::fmt;

use fn8_types::Ticks;

use crate::bars::EdgeBars;
use crate::games::DetectorKind;
use crate::overwatch::{
    DeathEvidence, MultiKillEvidence, OverwatchDetector, OverwatchTotals, Stopped,
};
use crate::{
    BlackBarRule, DetectorTotals, FEED_REGION, FeedPicture, GameDetector, Highlight,
    KillFeedDetector, PictureError, Place, RowEvidence,
};

/// The numbers of one highlight. [`fmt::Display`] gives 1 log line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Evidence {
    /// The row of the kill feed of Valorant.
    Row(RowEvidence),
    /// The multi-kill line of Overwatch 2.
    MultiKill(MultiKillEvidence),
    /// The death box of Overwatch 2.
    Death(DeathEvidence),
}

impl fmt::Display for Evidence {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Evidence::Row(row) => write!(f, "Row: {row}"),
            Evidence::MultiKill(line) => write!(f, "Line: {line}"),
            Evidence::Death(death) => write!(f, "Box: {death}"),
        }
    }
}

/// A thing of the last sample for the log only: it makes no plan, no clip and no event for the
/// app, and it does not change [`GameWatch::complete_before`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LogOnly {
    /// A highlight of the second set of numbers of Valorant ([`KillFeedDetector::second_set`]).
    SecondSet(Highlight, RowEvidence),
    /// A sign that the rule of Overwatch 2 stopped ([`OverwatchDetector::stopped`]).
    Stopped(Stopped),
}

/// The counts of the detector of a game. [`fmt::Display`] gives 1 log line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Totals {
    /// The counts of the kill feed detector of Valorant.
    Valorant(DetectorTotals),
    /// The counts of the detector of Overwatch 2.
    Overwatch(OverwatchTotals),
}

impl Totals {
    /// The samples that the detector read.
    pub fn samples(&self) -> u64 {
        match self {
            Totals::Valorant(t) => t.samples,
            Totals::Overwatch(t) => t.samples,
        }
    }
}

impl fmt::Display for Totals {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Totals::Valorant(t) => t.fmt(f),
            Totals::Overwatch(t) => t.fmt(f),
        }
    }
}

/// The detector of one game, with its counts before its last reset since the last
/// [`GameWatch::take_totals`].
#[derive(Debug)]
enum Detector {
    KillFeed(Box<KillFeedDetector>, DetectorTotals),
    Overwatch(Box<OverwatchDetector>, OverwatchTotals),
}

/// The detector of a game of [`crate::games`] behind one front: it takes the pictures of the
/// parts of 1 sample ([`GameDetector::parts`], in their order, of one frame; with a place, also
/// the strips of the bar test above and below) and gives the highlights with their numbers, the
/// things for the log only, [`GameWatch::complete_before`], the tests of "No detection", the
/// totals and a reset. One watch lives for the watch of one game; a change of the game needs a
/// new watch.
#[derive(Debug)]
pub struct GameWatch {
    game: &'static GameDetector,
    detector: Detector,
    /// The place of the parts in the frames that come now (`None`: the parts only, at the
    /// place of a 16:9 frame).
    place: Option<Place>,
    /// The bar test above and below the picture (a place with strips only).
    edges: EdgeBars,
    found: Vec<(Highlight, Evidence)>,
    log: Vec<LogOnly>,
}

impl GameWatch {
    /// The watch of `game` with the measured rule of its detector, with no place: the pictures
    /// of the parts only, at the place of a 16:9 frame.
    pub fn new(game: &'static GameDetector) -> GameWatch {
        let detector = match game.detector {
            DetectorKind::KillFeed => Detector::KillFeed(Box::default(), DetectorTotals::default()),
            DetectorKind::Overwatch => {
                Detector::Overwatch(Box::default(), OverwatchTotals::default())
            }
        };
        GameWatch {
            game,
            detector,
            place: None,
            edges: EdgeBars::new(BlackBarRule::default()),
            found: Vec::new(),
            log: Vec::new(),
        }
    }

    /// The game of the watch.
    pub fn game(&self) -> &'static GameDetector {
        self.game
    }

    /// The place of the parts in the frames that come now ([`GameDetector::place`] of their
    /// size), or `None`: the pictures of the parts only, at the place of a 16:9 frame. With a
    /// place, [`GameWatch::sample`] takes one picture of each rectangle of [`Place::rects`]
    /// (the parts, then the strips of the bar test above and below), and the black bar test at
    /// the sides reads its columns from the place of the first part. A place of another game
    /// counts as `None`. A new place resets the bar tests.
    pub fn set_place(&mut self, place: Option<Place>) {
        let place = place.filter(|p| p.parts().len() == self.game.parts.len());
        if place == self.place {
            return;
        }
        self.place = place;
        if let Detector::KillFeed(detector, _) = &mut self.detector {
            let (left, width) = place.map_or((FEED_REGION.x, FEED_REGION.width), |p| p.span(0));
            detector.set_span(left, width);
        }
        self.edges.reset();
    }

    /// The place of [`GameWatch::set_place`].
    pub fn place(&self) -> Option<&Place> {
        self.place.as_ref()
    }

    /// Takes the pictures of 1 sample (one for each part of [`GameDetector::parts`], in that
    /// order, then one for each strip of the place, with one capture time) and gives the new
    /// highlights with their numbers, oldest first. [`GameWatch::log_only`] then gives the
    /// things of the same sample for the log only. A sample that the detector cannot read gives
    /// an error ([`PictureError::Parts`] for a wrong count of pictures, a picture whose size is
    /// not the size of its rectangle of the place, or 2 capture times), and the detector keeps
    /// its state.
    pub fn sample(
        &mut self,
        pictures: &[FeedPicture],
    ) -> Result<&[(Highlight, Evidence)], PictureError> {
        self.found.clear();
        self.log.clear();
        let parts = self.game.parts.len();
        match &self.place {
            Some(place) if !place.fits(pictures.iter().map(|p| (p.width, p.height))) => {
                return Err(PictureError::Parts);
            }
            None if pictures.len() != parts => return Err(PictureError::Parts),
            _ => {}
        }
        let (pictures, strips) = pictures.split_at(parts);
        for strip in strips {
            strip.check()?;
            if strip.at != pictures[0].at {
                return Err(PictureError::Parts);
            }
        }
        match &mut self.detector {
            Detector::KillFeed(detector, _) => {
                let found = detector.sample(&pictures[0])?;
                self.found.extend(
                    found
                        .into_iter()
                        .zip(detector.evidence())
                        .map(|(h, e)| (h, Evidence::Row(*e))),
                );
                self.log.extend(
                    detector
                        .second_set()
                        .iter()
                        .map(|&(h, e)| LogOnly::SecondSet(h, e)),
                );
            }
            Detector::Overwatch(detector, _) => {
                let found = detector.sample(&pictures[0], &pictures[1])?;
                self.found
                    .extend(found.into_iter().zip(detector.evidence().iter().copied()));
                self.log
                    .extend(detector.stopped().iter().map(|&s| LogOnly::Stopped(s)));
            }
        }
        if !strips.is_empty() {
            self.edges.sample(strips, &pictures[0], pictures[0].at);
        }
        Ok(&self.found)
    }

    /// The things of the last [`GameWatch::sample`] for the log only.
    pub fn log_only(&self) -> &[LogOnly] {
        &self.log
    }

    /// Each highlight with a time before this value is already out of [`GameWatch::sample`].
    /// It is never more than 3.0 s before the last sample. Give it to
    /// [`crate::ClipPlanner::poll`].
    pub fn complete_before(&self) -> Ticks {
        match &self.detector {
            Detector::KillFeed(d, _) => d.complete_before(),
            Detector::Overwatch(d, _) => d.complete_before(),
        }
    }

    /// True while a black bar test fires: test B (black bars at the sides, Valorant only: the
    /// parts of Overwatch 2 do not hold the edge of the frame), or the bar test above and below
    /// the picture (both games, a place with strips only).
    pub fn no_detection(&self) -> bool {
        let sides = match &self.detector {
            Detector::KillFeed(d, _) => d.no_detection(),
            Detector::Overwatch(..) => false,
        };
        sides || self.edges.fires()
    }

    /// True while the layout test of Valorant fires (log only). Always false for Overwatch 2.
    pub fn layout_lost(&self) -> bool {
        match &self.detector {
            Detector::KillFeed(d, _) => d.layout_lost(),
            Detector::Overwatch(..) => false,
        }
    }

    /// Forgets the state of the detector (the rows, the moments, the windows of the tests).
    /// The counts and the place stay.
    pub fn reset(&mut self) {
        match &mut self.detector {
            Detector::KillFeed(d, before) => {
                *before += d.take_totals();
                d.reset();
            }
            Detector::Overwatch(d, before) => {
                *before += d.take_totals();
                d.reset();
            }
        }
        self.edges.reset();
        self.found.clear();
        self.log.clear();
    }

    /// The counts since the last call (across the resets), and a new count from 0.
    pub fn take_totals(&mut self) -> Totals {
        match &mut self.detector {
            Detector::KillFeed(d, before) => {
                *before += d.take_totals();
                Totals::Valorant(std::mem::take(before))
            }
            Detector::Overwatch(d, before) => {
                *before += d.take_totals();
                Totals::Overwatch(std::mem::take(before))
            }
        }
    }
}
