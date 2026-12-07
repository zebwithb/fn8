//! Highlights: fn8 finds kills and deaths of the player in its own recording, and saves a clip by
//! itself (`design/v2/spec.md` section 20, `docs/research/auto-clip-detector.md`). Work packages
//! WP-AC3 (`docs/workplan/WP-AC3.md`), WP-AC11 (the rule of round 2) and WP-AC13
//! (`docs/workplan/WP-AC13.md`: the rule of round 3, sections 27 to 38).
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
//! Part 1, the kill feed detector for Valorant (a port of the measured rule of round 3, section
//! 30 of the research document, `rules3.frozen.py`, with the 3 additions of section 38):
//!
//! - [`FEED_REGION`]: the part of a 16:9 frame that the detector reads (x 0.68 to 1.00, y 0.07
//!   to 0.42). [`FeedRegion::pixels`] gives the crop for a capture size (614x378 at 1080p,
//!   819x504 at 1440p). [`SAMPLE_INTERVAL`]: the detector expects 2 samples each second.
//! - [`FeedPicture`] `{ bgra, width, height, stride, at }`: one picture of the region in BGRA,
//!   with its capture time. Any size: the detector scales it to the size of the rule (410x252).
//! - [`KillFeedDetector::new`]`(`[`KillFeedRule`]`, `[`BlackBarRule`]`)` (or `default()`: the
//!   measured numbers). [`KillFeedDetector::sample`] takes one picture and gives zero or more
//!   [`Highlight`] `{ kind, at }` (kind `Kill` or `Death`, `at` = the capture time of the first
//!   sample of the row; the row is confirmed in its 4th sample). It uses the capture times, so a
//!   late or a missing sample is not an error. [`KillFeedDetector::complete_before`]: each
//!   highlight with an earlier time is already out (give it to [`ClipPlanner::poll`]); it is
//!   never more than 3.0 s before the last sample. [`KillFeedDetector::no_detection`]: the
//!   black bar test (part 3). [`KillFeedDetector::reset`] forgets the rows and the totals: call
//!   it when the game or the capture changes.
//! - [`KillFeedDetector::evidence`]` -> &[`[`RowEvidence`]`]`: the numbers of the row of each
//!   highlight of the last `sample`, in the same order. [`RowEvidence`] is `Copy`, with a
//!   `Display` of 1 log line.
//! - [`KillFeedDetector::second_set`]` -> &[(`[`Highlight`]`, `[`RowEvidence`]`)]`: the
//!   highlights of the second set of numbers in the last `sample` (log only, never a clip).
//! - [`KillFeedDetector::layout_lost`]` -> bool`: the layout test (test F of "No detection"),
//!   log only. [`KillFeedDetector::totals`]` -> `[`DetectorTotals`]: the counts since the last
//!   reset, with a `Display` of 1 log line.
//! - [`KillFeedRule`]: each number of the rule, with the measured values as the default;
//!   [`SecondSet`] and [`LayoutRule`] are parts of it. [`BlackBarRule`]: the numbers of the black
//!   bar test.
//!
//! The rule of round 3 in short (section 30):
//!
//! 1. The box: the best hollow pale-yellow box in each of the first 6 row places, 1 px above to
//!    3 px below the row top ([`KillFeedRule::slot_above`], [`KillFeedRule::slot_below`]),
//!    score 0.30 or more ([`KillFeedRule::box_score`]).
//! 2. The colours: windows of 24 px of green minus red beside the box. A kill box has the ally
//!    window (+30 or more) and then the enemy window (-40 or less) to its right, a death box to
//!    its left. The side comes from this order, not from the x of the box. Both: a row with the
//!    own mark at both ends, neither a kill nor a death.
//! 3. The arrow: the strict yellow map (b* from 20) at the own end minus the gaps above and
//!    below the row. 0.20 (kill) or 0.25 (death) or more: a strong sample; less: a weak sample.
//! 4. The plate boundary: the x where the 2 plates meet. A row keeps it for its whole life.
//! 5. The tracker: the same side and the same plate boundary (1 px), 4 passes, a row can move
//!    up by any distance, a new row only below the rows that show. A row with 4 samples, 2 of
//!    them strong, gives 1 highlight with the time of its first sample.
//! 6. The layout test: rows of any player end at x 388 to 404; in 60 s, 20 samples with a row
//!    and 10% or less good samples fire it.
//!
//! The 3 additions of the review (section 38):
//!
//! 1. The confirm limit (point 5): a row gives a highlight only if it is confirmed 3.0 s or less
//!    after its first sample ([`KillFeedRule::confirm_within`]).
//! 2. The second set of numbers (points 4 and 8): box 0.20 and 3 of the 4 samples with the
//!    arrow, beside the rule on the same pictures ([`KillFeedRule::second_set`],
//!    [`KillFeedDetector::second_set`]). Log only.
//! 3. The numbers of each highlight and the totals (point 8): [`RowEvidence`],
//!    [`DetectorTotals`].
//!
//! Removed numbers of round 2: the strong box (0.50), the side test (0.20, 0.35), the ally
//! fraction and its strip (0.20, 0.50, 28 px), the second kill test (0.42, 0.80), the fixed x of
//! a death box (0.955 to 0.985), the search of 5 px each way, the move up of at most 34 px, and
//! the gap of 0.6 s of the row life.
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
//!
//! Part 4, synthetic pictures for tests (Cargo feature `synthetic`, off by default, no
//! dependency). The module `synthetic` draws kill feed pictures, so that the tests of the
//! recorder use the same drawing code as the tests of this crate:
//!
//! - `synthetic::Canvas::new(width, height)`: a BGRA picture of the region in any size, with no
//!   row. `kill_row(slot)`, `death_row(slot)` and `other_row(slot)` draw an own kill row, an own
//!   death row and a row of other players at row place `slot` (0 to 5, from the top).
//!   `row(slot, synthetic::Row)` draws a row of `Row::kill()`, `Row::death()`, `Row::other()`
//!   or `Row::both_ends()`, changed with `moved(dx)`, `no_arrow()`, `weak_box()` or
//!   `plate_moved(dx)`. `Row::fills(slot)` gives its rectangles (`synthetic::Fill`).
//!   `fill(x0, y0, x1, y1, bgr)` fills a rectangle of the 410x252 grid
//!   (`synthetic::GRID_WIDTH` x `synthetic::GRID_HEIGHT`), scaled to the canvas.
//! - `bgra()`, `width()`, `height()` and `stride()` give the picture. `picture(at)` gives it as a
//!   [`FeedPicture`] with the capture time `at`.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod bars;
mod clips;
mod detector;
mod evidence;
mod feed;
mod games;
mod lab;
mod layout;
mod picture;
mod region;
mod rule;
mod tracker;

#[cfg(test)]
mod private_parity;
#[cfg(any(test, feature = "synthetic"))]
pub mod synthetic;

pub use bars::BlackBarRule;
pub use clips::{ClipPlan, ClipPlanner, LEAD, ListedClip, Switches, WAIT, replaced};
pub use detector::KillFeedDetector;
pub use evidence::{DetectorTotals, RowEvidence};
pub use games::{GameDetector, detector_for, games, watch_state};
pub use picture::{FeedPicture, PictureError};
pub use region::{
    ASPECT_TOLERANCE, FEED_REGION, FeedRegion, PixelRect, SAMPLE_INTERVAL, is_16_by_9,
};
pub use rule::{KillFeedRule, LayoutRule, SecondSet};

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
