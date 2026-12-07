//! Highlights: fn8 finds kills and deaths of the player in its own recording, and saves a clip by
//! itself (`design/v2/spec.md` section 20, `docs/research/auto-clip-detector.md`). Work package
//! WP-AC3 (`docs/workplan/WP-AC3.md`).
//!
//! The owner (2026-12-07): "new feature: auto-clipping, how do existing  software implement it
//! and how can we make it better?", then "Yes. fn8 may read this part of the picture." (the kill
//! feed region, 2 times each second) and "Step 1 now: Kill, Multi-kill and Death."
//!
//! This crate has no `unsafe`, no GPU code, no Windows call, no file access and no thread. The
//! recorder reads the kill feed region from the GPU 2 times each second and calls it.
//!
//! # API
//!
//! Part 1, the kill feed detector for Valorant (a port of the measured rule of section 4 of the
//! research document, steps 1 to 7):
//!
//! - [`FEED_REGION`]: the part of a 16:9 frame that the detector reads (x 0.68 to 1.00, y 0.07
//!   to 0.42). [`FeedRegion::pixels`] gives the crop for a capture size (614x378 at 1080p,
//!   819x504 at 1440p). [`SAMPLE_INTERVAL`]: the detector expects 2 samples each second.
//! - [`FeedPicture`] `{ bgra, width, height, stride, at }`: one picture of the region in BGRA,
//!   with its capture time. Any size: the detector scales it to the size of the rule (410x252).
//! - [`KillFeedDetector::new`]`(`[`KillFeedRule`]`, `[`BlackBarRule`]`)` (or `default()`: the
//!   measured numbers). [`KillFeedDetector::sample`] takes one
//!   picture and gives zero or more [`Highlight`] `{ kind, at }` (kind `Kill` or `Death`, `at` =
//!   the capture time of the first of the 3 samples that confirm the row). It uses the capture
//!   times, so a late or a missing sample is not an error. [`KillFeedDetector::complete_before`]:
//!   each highlight with an earlier time is already out (give it to [`ClipPlanner::poll`]).
//!   [`KillFeedDetector::no_detection`]: the black bar test (part 3). [`KillFeedDetector::reset`]
//!   forgets the rows: call it when the game or the capture changes.
//! - [`KillFeedRule`]: each number of the rule, with the measured values as the default. WP-AC4
//!   can change them. [`BlackBarRule`]: the numbers of the black bar test.
//!
//! Part 2, the clip rule (spec section 20.3, rules 1 to 9, and "F8 and a highlight"):
//!
//! - [`Switches`] `{ kill, multi_kill, ace, clutch, death }`: the 5 switches of Settings >
//!   Highlights. The default is the design default (`Multi-kill`, `Ace` and `Clutch` on).
//! - [`WAIT`] (4 s) and [`LEAD`] (5 s): constants, not settings.
//! - [`ClipPlanner::new`]`(switches, clip_length)`. [`ClipPlanner::push`] takes each highlight,
//!   [`ClipPlanner::manual_save`] takes the time of each F8 save, and
//!   [`ClipPlanner::poll`]`(complete_before)` gives a [`ClipPlan`] `{ start, end, label,
//!   highlights }` when a wait ends. Save the seconds from `start` to `end` into the list
//!   `Highlights`. [`ClipPlanner::describe`] gives the label and the highlights of an F8 clip.
//!   [`ClipPlan::marks`] gives the marks of the editor.
//! - [`replaced`]`(new, older, switches)`: a pure function. It gives the indexes of the older
//!   clips of the list `Highlights` ([`ListedClip`]) that the new clip replaces.
//!
//! Part 3, what fn8 supports, and the detection state:
//!
//! - [`detector_for`]`(game)`: the [`GameDetector`] of a game by the name that the recorder
//!   knows (`Status.game`, for example `VALORANT`), with the kinds that it gives now.
//! - [`is_16_by_9`]`(width, height)`: test A of "No detection" (tolerance
//!   [`ASPECT_TOLERANCE`]). Test B (black bars) runs inside the detector.
//! - [`games`]: each game with a detector, for the list `Games` of Settings > Highlights.
//!   [`GameDetector::has_work`]: a kind that the detector gives has its switch on.
//! - [`watch_state`]`(config, game)`: the `DetectionState` of `Status.highlights` for the
//!   settings (`fn8_types::config::HighlightsConfig`) and the game that records. The recorder
//!   gives `Lost` in the place of `Watching` while a test of "No detection" fails.
//!   `Switches::from(&config)` gives the 5 switches.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod bars;
mod clips;
mod detector;
mod feed;
mod games;
mod lab;
mod picture;
mod region;
mod rule;
mod tracker;

#[cfg(test)]
mod private_parity;
#[cfg(test)]
mod synthetic;

pub use bars::BlackBarRule;
pub use clips::{ClipPlan, ClipPlanner, LEAD, ListedClip, Switches, WAIT, replaced};
pub use detector::KillFeedDetector;
pub use games::{GameDetector, detector_for, games, watch_state};
pub use picture::{FeedPicture, PictureError};
pub use region::{
    ASPECT_TOLERANCE, FEED_REGION, FeedRegion, PixelRect, SAMPLE_INTERVAL, is_16_by_9,
};
pub use rule::KillFeedRule;

use fn8_types::Ticks;
use fn8_types::highlight::HighlightKind;

/// One highlight: a kind and a capture time (the QueryPerformanceCounter clock of the recorder).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Highlight {
    /// The kind of the highlight.
    pub kind: HighlightKind,
    /// The capture time of the highlight. For a highlight of the detector: the capture time of
    /// the first of the samples that confirm the row.
    pub at: Ticks,
}
