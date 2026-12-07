//! The clip rule of Highlights (`design/v2/spec.md` section 20.3, rules 1 to 9, and "F8 and a
//! highlight"). The same rule is `highlight_clips()` in `design/v2/build.py`.

use std::collections::VecDeque;

use fn8_types::Ticks;
use fn8_types::config::HighlightsConfig;
use fn8_types::highlight::{HighlightKind, HighlightLabel, HighlightMark};

use crate::Highlight;

/// The wait: a highlight that counts starts a wait of 4 s, and a highlight that counts in the
/// wait starts it again (rule 1). When the wait ends, fn8 saves the clip. Not a setting
/// (rule 9).
pub const WAIT: Ticks = Ticks::from_secs(4);

/// The lead: a new clip replaces an older clip only if the first highlight of the older clip is
/// at 0:05 of the new clip or later (rule 6). Not a setting (rule 9).
pub const LEAD: Ticks = Ticks::from_secs(5);

/// The 5 switches of Settings > Highlights.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Switches {
    /// `Kill`: each kill of the player is in a clip. Default off.
    pub kill: bool,
    /// `Multi-kill`: the kills in the length of 1 clip go into 1 clip that counts them, and a
    /// clip can replace older clips. Default on.
    pub multi_kill: bool,
    /// `Ace`. Default on.
    pub ace: bool,
    /// `Clutch`. Default on.
    pub clutch: bool,
    /// `Death`: the death of the player. Default off.
    pub death: bool,
}

impl Default for Switches {
    /// The design defaults: `Multi-kill`, `Ace` and `Clutch` on, `Kill` and `Death` off (the
    /// owner: "Kill and Death stay off until you turn them on").
    fn default() -> Self {
        Self {
            kill: false,
            multi_kill: true,
            ace: true,
            clutch: true,
            death: false,
        }
    }
}

impl Switches {
    /// True if a highlight of `kind` counts: its switch is on. A kill or an ace counts if `Kill`
    /// or `Multi-kill` is on, because the next kill can make a clip `2 kills`.
    pub fn counts(&self, kind: HighlightKind) -> bool {
        let kill = kind.is_kill() && (self.kill || self.multi_kill);
        kill || match kind {
            HighlightKind::Ace => self.ace,
            HighlightKind::Clutch => self.clutch,
            HighlightKind::Death => self.death,
            HighlightKind::Kill => false,
        }
    }

    /// True if a switch is on. With each switch off, fn8 saves no clip by itself and the
    /// detector does no work (section 20.4, rule 8).
    pub fn any(&self) -> bool {
        self.kill || self.multi_kill || self.ace || self.clutch || self.death
    }

    /// The label of a clip that shows `highlights` (rule 3): the strongest label whose switch is
    /// on, in the order `Ace`, `Clutch`, `<N> kills`, `Kill`, `Death`. N counts each kill and ace
    /// in `highlights`. With `Multi-kill` off, 2 kills or more have the label `Kill` (rule 4).
    /// `None`: no label has its switch on, and fn8 saves no clip.
    pub fn label(&self, highlights: &[Highlight]) -> Option<HighlightLabel> {
        let has = |kind: HighlightKind| highlights.iter().any(|h| h.kind == kind);
        let kills = highlights.iter().filter(|h| h.kind.is_kill()).count();
        if self.ace && has(HighlightKind::Ace) {
            Some(HighlightLabel::Ace)
        } else if self.clutch && has(HighlightKind::Clutch) {
            Some(HighlightLabel::Clutch)
        } else if self.multi_kill && kills >= 2 {
            Some(HighlightLabel::Kills {
                count: u8::try_from(kills).unwrap_or(u8::MAX),
            })
        } else if self.kill && kills >= 1 {
            Some(HighlightLabel::Kill)
        } else if self.death && has(HighlightKind::Death) {
            Some(HighlightLabel::Death)
        } else {
            None
        }
    }
}

impl From<&HighlightsConfig> for Switches {
    /// The 5 switches of the settings.
    fn from(config: &HighlightsConfig) -> Self {
        Self {
            kill: config.kill,
            multi_kill: config.multi_kill,
            ace: config.ace,
            clutch: config.clutch,
            death: config.death,
        }
    }
}

/// A clip that fn8 saves into the list `Highlights`: the seconds from `start` to `end`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClipPlan {
    /// The start of the clip: `end` minus the clip length.
    pub start: Ticks,
    /// The end of the clip: the end of the wait, 4 s after the last highlight of the group.
    pub end: Ticks,
    /// The label of the clip.
    pub label: HighlightLabel,
    /// Each highlight that the clip shows and that counts (rule 5), oldest first. Store them with
    /// the clip: [`replaced`] needs them.
    pub highlights: Vec<Highlight>,
}

impl ClipPlan {
    /// The marks of the editor: each highlight with its time from the start of the clip.
    pub fn marks(&self) -> Vec<HighlightMark> {
        self.highlights
            .iter()
            .map(|h| HighlightMark {
                kind: h.kind,
                at_ms: u32::try_from((h.at - self.start).as_millis().max(0)).unwrap_or(u32::MAX),
            })
            .collect()
    }

    /// The clip as an entry of the list `Highlights`, not touched.
    pub fn listed(&self) -> ListedClip<'_> {
        ListedClip {
            start: self.start,
            label: self.label,
            highlights: &self.highlights,
            touched: false,
        }
    }
}

/// A clip of the list `Highlights` as [`replaced`] needs it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ListedClip<'a> {
    /// The capture time of the start of the clip.
    pub start: Ticks,
    /// The label of the clip.
    pub label: HighlightLabel,
    /// The highlights of the clip ([`ClipPlan::highlights`]).
    pub highlights: &'a [Highlight],
    /// The user kept, opened, copied, renamed or selected the clip, or a job reads it (rule 7).
    /// fn8 never replaces it.
    pub touched: bool,
}

/// Rule 6: the indexes of the clips of `older` that the clip `new` replaces. `older` holds the
/// clips of the list `Highlights` only: no clip replaces an F8 clip.
///
/// `new` replaces an older clip if it shows each highlight of that clip, and the first of these
/// highlights is [`LEAD`] or more after the start of `new`. 3 limits apply: with `Multi-kill`
/// off, no clip replaces a clip (rule 4). No clip replaces a clip with the label `Death`. No clip
/// replaces a touched clip (rule 7).
pub fn replaced(new: &ListedClip, older: &[ListedClip], switches: &Switches) -> Vec<usize> {
    if !switches.multi_kill {
        return Vec::new();
    }
    older
        .iter()
        .enumerate()
        .filter(|(_, old)| {
            let first = old.highlights.iter().map(|h| h.at).min();
            old.label != HighlightLabel::Death
                && !old.touched
                && first.is_some_and(|first| first >= new.start + LEAD)
                && old.highlights.iter().all(|h| new.highlights.contains(h))
        })
        .map(|(i, _)| i)
        .collect()
}

/// Says when to save an automatic clip, with which label and which highlights.
///
/// A group is a chain of highlights that count, with [`WAIT`] or less between 2 neighbours. Its
/// clip ends at the end of the wait: [`WAIT`] after its last highlight.
#[derive(Debug)]
pub struct ClipPlanner {
    switches: Switches,
    length: Ticks,
    /// The highlights of the last clip lengths, in the order of their time.
    recent: Vec<Highlight>,
    /// The times of the F8 saves of the last clip length.
    manual: Vec<Ticks>,
    /// Each group with an end up to this time is closed.
    closed: Ticks,
    /// The clips of closed groups that [`ClipPlanner::poll`] did not give yet, oldest first.
    ready: VecDeque<ClipPlan>,
}

impl ClipPlanner {
    /// A planner with the switches of the settings and the clip length of Settings > Clip
    /// (`clip.seconds`, 30 s by default).
    pub fn new(switches: Switches, length: Ticks) -> Self {
        Self {
            switches,
            length,
            recent: Vec::new(),
            manual: Vec::new(),
            closed: Ticks(i64::MIN),
            ready: VecDeque::new(),
        }
    }

    /// Changes the switches. The change applies to the groups that are not closed.
    pub fn set_switches(&mut self, switches: Switches) {
        self.switches = switches;
    }

    /// Takes one highlight. The order of the calls does not need to follow the time. A highlight
    /// with a time before the end of a closed group starts no group, but a later clip that shows
    /// it counts it.
    pub fn push(&mut self, highlight: Highlight) {
        let at = self.recent.partition_point(|h| h.at <= highlight.at);
        self.recent.insert(at, highlight);
    }

    /// Takes the capture time of an F8 save (the end of the F8 clip). If the F8 clip holds each
    /// highlight of a group, fn8 saves no automatic clip for that group.
    pub fn manual_save(&mut self, at: Ticks) {
        self.manual.push(at);
    }

    /// The next automatic clip, if a wait has ended. `complete_before`: each highlight with a
    /// time before this value is pushed ([`crate::KillFeedDetector::complete_before`]). A wait
    /// ends when `complete_before` is later than its end, so a highlight that the detector
    /// confirms late still joins its group. Call it after each sample, until it gives `None`.
    pub fn poll(&mut self, complete_before: Ticks) -> Option<ClipPlan> {
        while let Some((first, last)) = self.next_group() {
            let end = last + WAIT;
            if complete_before <= end {
                break;
            }
            self.closed = end;
            let held = self
                .manual
                .iter()
                .any(|&f| f - self.length <= first && last <= f);
            if !held && let Some(plan) = self.describe(end - self.length, end) {
                self.ready.push_back(plan);
            }
        }
        // A later clip shows no highlight before (complete_before - 1 clip length). The open
        // group keeps its first highlight for the F8 test.
        let mut keep = Ticks(complete_before.0.saturating_sub(2 * self.length.0));
        if let Some((first, _)) = self.next_group() {
            keep = keep.min(first);
        }
        self.recent.retain(|h| h.at >= keep);
        let keep = Ticks(complete_before.0.saturating_sub(self.length.0));
        self.manual.retain(|&f| f >= keep);
        self.ready.pop_front()
    }

    /// The label and the highlights of the clip from `start` to `end`, for example an F8 clip
    /// (with `Save highlights` on it gets the same label and marks). `None`: the clip shows no
    /// highlight whose label has its switch on. It knows the highlights from 2 clip lengths
    /// before the last `complete_before` of [`ClipPlanner::poll`] on.
    pub fn describe(&self, start: Ticks, end: Ticks) -> Option<ClipPlan> {
        let highlights: Vec<Highlight> = self
            .recent
            .iter()
            .filter(|h| start <= h.at && h.at <= end && self.switches.counts(h.kind))
            .copied()
            .collect();
        let label = self.switches.label(&highlights)?;
        Some(ClipPlan {
            start,
            end,
            label,
            highlights,
        })
    }

    /// Forgets the highlights, the F8 saves, the groups and the clips that `poll` did not give.
    /// Call it when the game changes.
    pub fn reset(&mut self) {
        self.recent.clear();
        self.manual.clear();
        self.closed = Ticks(i64::MIN);
        self.ready.clear();
    }

    /// The first and the last time of the next group after the closed groups.
    fn next_group(&self) -> Option<(Ticks, Ticks)> {
        let mut counted = self
            .recent
            .iter()
            .filter(|h| h.at > self.closed && self.switches.counts(h.kind))
            .map(|h| h.at);
        let first = counted.next()?;
        let mut last = first;
        for at in counted {
            if at - last > WAIT {
                break;
            }
            last = at;
        }
        Some((first, last))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use HighlightKind::{Ace, Clutch, Death, Kill};
    use proptest::prelude::*;

    fn secs(s: f64) -> Ticks {
        Ticks((s * Ticks::PER_SECOND as f64).round() as i64)
    }

    fn all_on() -> Switches {
        Switches {
            kill: true,
            multi_kill: true,
            ace: true,
            clutch: true,
            death: true,
        }
    }

    fn kills(n: u8) -> HighlightLabel {
        HighlightLabel::Kills { count: n }
    }

    /// One saved clip: its end in seconds, its label, and whether a newer clip replaced it.
    type Saved = (f64, HighlightLabel, bool);

    struct Run {
        planner: ClipPlanner,
        switches: Switches,
        /// Each saved clip, whether a newer clip replaced it, whether the user touched it.
        list: Vec<(ClipPlan, bool, bool)>,
    }

    impl Run {
        fn new(switches: Switches, seconds: f64) -> Self {
            Run {
                planner: ClipPlanner::new(switches, secs(seconds)),
                switches,
                list: Vec::new(),
            }
        }

        /// The recorder: polls with `complete_before`, saves each plan and applies the replace.
        fn poll(&mut self, complete_before: Ticks) {
            while let Some(plan) = self.planner.poll(complete_before) {
                let alive: Vec<usize> = (0..self.list.len()).filter(|&i| !self.list[i].1).collect();
                let older: Vec<ListedClip> = alive
                    .iter()
                    .map(|&i| ListedClip {
                        touched: self.list[i].2,
                        ..self.list[i].0.listed()
                    })
                    .collect();
                for i in replaced(&plan.listed(), &older, &self.switches) {
                    self.list[alive[i]].1 = true;
                }
                self.list.push((plan, false, false));
            }
        }

        fn push(&mut self, at: f64, kind: HighlightKind) {
            self.poll(secs(at));
            self.planner.push(Highlight { kind, at: secs(at) });
        }

        fn finish(&mut self) -> Vec<Saved> {
            self.poll(Ticks(i64::MAX));
            self.saved()
        }

        fn saved(&self) -> Vec<Saved> {
            self.list
                .iter()
                .map(|(plan, gone, _)| (plan.end.as_secs_f64(), plan.label, *gone))
                .collect()
        }
    }

    fn run(highlights: &[(f64, HighlightKind)], switches: Switches, seconds: f64) -> Vec<Saved> {
        let mut run = Run::new(switches, seconds);
        for &(at, kind) in highlights {
            run.push(at, kind);
        }
        run.finish()
    }

    /// The 9 cases of the sheet (`RULE_CASES` and `EDGE_CASES` of `design/v2/build.py`), with the
    /// clips that `highlight_clips()` gives.
    #[test]
    fn the_9_cases_of_the_sheet_give_the_clips_of_build_py() {
        let default = Switches::default();
        let no_multi = Switches {
            multi_kill: false,
            ..all_on()
        };
        type Case<'a> = (&'a str, &'a [(f64, HighlightKind)], Switches, Vec<Saved>);
        let cases: [Case; 9] = [
            (
                "A",
                &[(20.0, Kill), (23.0, Kill), (26.5, Kill)],
                all_on(),
                vec![(30.5, kills(3), false)],
            ),
            (
                "B",
                &[(28.0, Kill), (37.0, Kill)],
                all_on(),
                vec![(32.0, HighlightLabel::Kill, true), (41.0, kills(2), false)],
            ),
            (
                "C",
                &[(26.0, Kill), (28.0, Death)],
                all_on(),
                vec![(32.0, HighlightLabel::Kill, false)],
            ),
            (
                "D",
                &[
                    (26.0, Kill),
                    (33.0, Kill),
                    (40.0, Kill),
                    (59.0, Kill),
                    (62.0, Ace),
                ],
                all_on(),
                vec![
                    (30.0, HighlightLabel::Kill, true),
                    (37.0, kills(2), true),
                    (44.0, kills(3), false),
                    (66.0, HighlightLabel::Ace, false),
                ],
            ),
            (
                "E",
                &[(30.0, Kill), (58.0, Kill)],
                all_on(),
                vec![
                    (34.0, HighlightLabel::Kill, false),
                    (62.0, HighlightLabel::Kill, false),
                ],
            ),
            (
                "F",
                &[(28.0, Kill), (37.0, Kill)],
                default,
                vec![(41.0, kills(2), false)],
            ),
            (
                "G",
                &[(30.0, Kill), (55.0, Kill)],
                all_on(),
                vec![(34.0, HighlightLabel::Kill, false), (59.0, kills(2), false)],
            ),
            (
                "H",
                &[(28.0, Kill), (37.0, Kill)],
                no_multi,
                vec![
                    (32.0, HighlightLabel::Kill, false),
                    (41.0, HighlightLabel::Kill, false),
                ],
            ),
            (
                "I",
                &[(30.0, Death), (48.0, Kill)],
                all_on(),
                vec![
                    (34.0, HighlightLabel::Death, false),
                    (52.0, HighlightLabel::Kill, false),
                ],
            ),
        ];
        for (name, highlights, switches, expected) in cases {
            assert_eq!(run(highlights, switches, 30.0), expected, "case {name}");
        }
    }

    #[test]
    fn the_clip_length_of_the_settings_sets_the_window_of_the_count() {
        // 15 s: 2 kills with 9 s between them are 1 clip; with 12 s between them, 2 clips.
        assert_eq!(
            run(&[(28.0, Kill), (37.0, Kill)], Switches::default(), 15.0),
            [(41.0, kills(2), false)]
        );
        assert_eq!(
            run(&[(28.0, Kill), (40.0, Kill)], all_on(), 15.0),
            [
                (32.0, HighlightLabel::Kill, false),
                (44.0, HighlightLabel::Kill, false)
            ]
        );
        // 120 s: 2 kills with 100 s between them are 1 clip `2 kills`, and it replaces the clip
        // `Kill` with the kill and the death.
        assert_eq!(
            run(&[(28.0, Kill), (128.0, Kill)], Switches::default(), 120.0),
            [(132.0, kills(2), false)]
        );
        assert_eq!(
            run(
                &[(28.0, Kill), (90.0, Death), (128.0, Kill)],
                all_on(),
                120.0
            ),
            [
                (32.0, HighlightLabel::Kill, true),
                (94.0, HighlightLabel::Kill, true),
                (132.0, kills(2), false)
            ]
        );
    }

    #[test]
    fn a_touched_clip_is_never_replaced() {
        let mut run = Run::new(all_on(), 30.0);
        run.push(28.0, Kill);
        run.poll(secs(33.0));
        assert_eq!(run.saved(), [(32.0, HighlightLabel::Kill, false)]);
        run.list[0].2 = true; // the user opened the clip
        run.push(37.0, Kill);
        assert_eq!(
            run.finish(),
            [(32.0, HighlightLabel::Kill, false), (41.0, kills(2), false)]
        );
    }

    #[test]
    fn an_f8_clip_that_holds_the_group_stops_its_automatic_clip() {
        // F8 at 30 s, inside the wait of the kill at 28 s: no automatic clip.
        let mut run = Run::new(all_on(), 30.0);
        run.push(28.0, Kill);
        run.planner.manual_save(secs(30.0));
        assert_eq!(run.finish(), []);

        // A second kill after the F8 save: the F8 clip does not hold the group.
        let mut run = Run::new(Switches::default(), 30.0);
        run.push(28.0, Kill);
        run.planner.manual_save(secs(30.0));
        run.push(31.0, Kill);
        assert_eq!(run.finish(), [(35.0, kills(2), false)]);

        // The F8 clip gets the same label and the same marks.
        let mut planner = ClipPlanner::new(Switches::default(), secs(30.0));
        planner.push(Highlight {
            kind: Kill,
            at: secs(28.0),
        });
        planner.push(Highlight {
            kind: Kill,
            at: secs(37.0),
        });
        planner.manual_save(secs(40.0));
        assert_eq!(planner.poll(secs(45.0)), None);
        let f8 = planner.describe(secs(10.0), secs(40.0)).expect("a label");
        assert_eq!(f8.label, kills(2));
        let marks: Vec<u32> = f8.marks().iter().map(|m| m.at_ms).collect();
        assert_eq!(marks, [18_000, 27_000]);
    }

    #[test]
    fn highlights_with_the_same_time_are_one_group() {
        assert_eq!(
            run(&[(30.0, Kill), (30.0, Kill)], Switches::default(), 30.0),
            [(34.0, kills(2), false)]
        );
        assert_eq!(
            run(&[(30.0, Kill), (30.0, Death)], all_on(), 30.0),
            [(34.0, HighlightLabel::Kill, false)]
        );
    }

    #[test]
    fn a_late_highlight_joins_its_group_before_the_wait_ends() {
        // The detector confirms the kill at 31 s only at 36 s, after the end of the wait of the
        // kill at 28 s (32 s). complete_before holds the group open.
        let mut planner = ClipPlanner::new(Switches::default(), secs(30.0));
        planner.push(Highlight {
            kind: Kill,
            at: secs(28.0),
        });
        assert_eq!(planner.poll(secs(31.0)), None);
        planner.push(Highlight {
            kind: Kill,
            at: secs(31.0),
        });
        let plan = planner.poll(secs(36.0)).expect("a clip");
        assert_eq!((plan.end, plan.label), (secs(35.0), kills(2)));
        assert_eq!(plan.marks().len(), 2);
    }

    #[test]
    fn the_label_order_and_the_switches() {
        let h = |kind, at: f64| Highlight { kind, at: secs(at) };
        let mix = [h(Kill, 1.0), h(Death, 2.0), h(Clutch, 3.0), h(Kill, 4.0)];
        assert_eq!(all_on().label(&mix), Some(HighlightLabel::Clutch));
        assert_eq!(Switches::default().label(&[h(Death, 1.0)]), None);
        assert_eq!(Switches::default().label(&[h(Kill, 1.0)]), None);
        assert!(Switches::default().counts(Kill));
        assert!(!Switches::default().counts(Death));
        let off = Switches {
            kill: false,
            multi_kill: false,
            ace: false,
            clutch: false,
            death: false,
        };
        assert!(!off.any() && Switches::default().any());
        assert!(!off.counts(Ace));
    }

    /// A direct port of `highlight_clips()` of `design/v2/build.py`, for the property test.
    fn batch(highlights: &[(f64, HighlightKind)], switches: Switches, seconds: f64) -> Vec<Saved> {
        let mut sorted = highlights.to_vec();
        sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
        let counted: Vec<(f64, HighlightKind)> = sorted
            .into_iter()
            .filter(|h| switches.counts(h.1))
            .collect();
        type Clip = (f64, HighlightLabel, bool, Vec<(f64, HighlightKind)>);
        let mut clips: Vec<Clip> = Vec::new();
        for (i, &(time, _)) in counted.iter().enumerate() {
            if i + 1 < counted.len() && counted[i + 1].0 - time <= 4.0 {
                continue;
            }
            let end = time + 4.0;
            let shown: Vec<(f64, HighlightKind)> = counted
                .iter()
                .copied()
                .filter(|h| end - seconds <= h.0 && h.0 <= end)
                .collect();
            let as_highlights: Vec<Highlight> = shown
                .iter()
                .map(|&(t, kind)| Highlight { kind, at: secs(t) })
                .collect();
            let Some(label) = switches.label(&as_highlights) else {
                continue;
            };
            for older in clips.iter_mut() {
                if switches.multi_kill
                    && older.1 != HighlightLabel::Death
                    && !older.2
                    && older.3.iter().all(|h| shown.contains(h))
                    && older.3[0].0 >= end - seconds + 5.0
                {
                    older.2 = true;
                }
            }
            clips.push((end, label, false, shown));
        }
        clips
            .into_iter()
            .map(|(end, label, gone, _)| (end, label, gone))
            .collect()
    }

    fn kind() -> impl Strategy<Value = HighlightKind> {
        prop_oneof![4 => Just(Kill), 1 => Just(Death), 1 => Just(Ace), 1 => Just(Clutch)]
    }

    proptest! {
        /// The planner (online, with polls between the highlights) gives the clips of the batch
        /// rule of `build.py` for any highlights on a 0.5 s grid, any switches, and the clip
        /// lengths 15, 30 and 120 s.
        #[test]
        fn the_planner_gives_the_clips_of_the_batch_rule(
            grid in proptest::collection::vec((0u32..400, kind()), 0..14),
            switches in (any::<bool>(), any::<bool>(), any::<bool>(), any::<bool>(), any::<bool>()),
            seconds in prop_oneof![Just(15.0), Just(30.0), Just(120.0)],
        ) {
            let switches = Switches { kill: switches.0, multi_kill: switches.1, ace: switches.2, clutch: switches.3, death: switches.4 };
            let mut highlights: Vec<(f64, HighlightKind)> = grid.iter().map(|&(t, k)| (f64::from(t) * 0.5, k)).collect();
            highlights.sort_by(|a, b| a.0.total_cmp(&b.0));
            prop_assert_eq!(run(&highlights, switches, seconds), batch(&highlights, switches, seconds));
        }
    }
}
