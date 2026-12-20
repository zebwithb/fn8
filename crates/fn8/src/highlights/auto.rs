//! The automatic save of a highlight clip (WP-AC7, part 2): the packets of a plan are cut
//! from the ring when the plan arrives, and written here on the save thread.

use std::path::PathBuf;
use std::time::Duration;

use anyhow::Context;
use fn8_highlights::{ClipPlan, Highlight, Switches};
use fn8_library::{Library, highlight_path};
use fn8_types::Ticks;
use fn8_types::highlight::{HighlightLabel, HighlightMark};

use crate::bookmarks::offsets;
use crate::save::{CutClip, SaveTarget, SavedClip, write_clip};
use crate::win::local_stamp;

/// A clip of the list `Highlights` that this run of the recorder saved: what the replace of
/// a later clip needs (`fn8_highlights::ListedClip`). Its times are valid only inside one run.
#[derive(Clone, Debug, PartialEq)]
pub struct SavedHighlight {
    /// The MP4 file in the folder `Highlights`.
    pub path: PathBuf,
    /// The size of the file.
    pub bytes: u64,
    /// The capture time of the first video frame of the file.
    pub start: Ticks,
    /// The label of the clip.
    pub label: HighlightLabel,
    /// Each highlight that the file shows and that counts, oldest first.
    pub highlights: Vec<Highlight>,
    /// From the arrival of the plan to the file on the disk.
    pub save_time: Duration,
    /// The file is larger than the size limit.
    pub over_limit: bool,
}

/// What an automatic save did.
#[derive(Debug)]
pub enum AutoSaved {
    /// The clip is in the list `Highlights`, with its row.
    Saved {
        /// The clip.
        clip: SavedHighlight,
        /// The save, for its tracks file (boxed: it holds the sound of the tracks).
        saved: Box<SavedClip>,
    },
    /// fn8 saved no clip, for this reason: the seconds that the buffer held show no
    /// highlight whose switch is on.
    NotSaved(String),
}

/// The highlights of `highlights` from `start` to `end`.
fn shown(highlights: &[Highlight], start: Ticks, end: Ticks) -> Vec<Highlight> {
    highlights
        .iter()
        .filter(|h| start <= h.at && h.at <= end)
        .copied()
        .collect()
}

/// The marks of the editor: each highlight with its time from `start`.
fn marks(highlights: &[Highlight], start: Ticks) -> Vec<HighlightMark> {
    highlights
        .iter()
        .map(|h| HighlightMark {
            kind: h.kind,
            at_ms: u32::try_from((h.at - start).as_millis().max(0)).unwrap_or(u32::MAX),
        })
        .collect()
}

/// Writes the clip of `plan` (its packets in `cut`) into the folder `Highlights` of
/// `target.out_dir` and adds its row to `library` with its label, its marks and the presses of
/// the mark key in `bookmarks` that it holds (WP-MD6).
///
/// The label and the marks describe the file: a mark is the time of a highlight minus the
/// time of the first video frame of the file. A file that starts after `plan.start` (the
/// buffer was shorter than the clip, or the size check dropped GOPs) counts only the
/// highlights that it shows, with the label rule of `switches` (`ClipPlanner::describe`). If
/// it shows none whose switch is on, fn8 saves no clip ([`AutoSaved::NotSaved`]) and deletes
/// a file that it wrote. `since`: the arrival of the plan, for the save time.
pub fn save_highlight(
    cut: CutClip,
    plan: &ClipPlan,
    switches: &Switches,
    library: &Library,
    target: &SaveTarget,
    since: Ticks,
    bookmarks: &[Ticks],
) -> anyhow::Result<AutoSaved> {
    let end = cut.end();
    if switches
        .label(&shown(&plan.highlights, cut.start(), end))
        .is_none()
    {
        return Ok(AutoSaved::NotSaved(format!(
            "the buffer holds no seconds of the clip {} that show its highlights",
            plan.label.text()
        )));
    }
    let path = highlight_path(&target.out_dir, &target.game_name, local_stamp());
    let (saved, mut meta) = write_clip(cut, &path, target, since)?;
    meta.bookmarks = offsets(bookmarks, saved.start, saved.duration);
    let highlights = shown(&plan.highlights, saved.start, end);
    let Some(label) = switches.label(&highlights) else {
        let _ = std::fs::remove_file(&path);
        return Ok(AutoSaved::NotSaved(format!(
            "the size limit took the seconds of the highlights of the clip {}",
            plan.label.text()
        )));
    };
    library
        .add_highlight(&meta, label, &marks(&highlights, saved.start))
        .context("the clip is saved, but the library index failed")?;
    let clip = SavedHighlight {
        path,
        bytes: saved.bytes,
        start: saved.start,
        label,
        highlights,
        save_time: saved.save_time,
        over_limit: saved.over_limit,
    };
    Ok(AutoSaved::Saved {
        clip,
        saved: Box::new(saved),
    })
}

#[cfg(test)]
mod tests {
    use fn8_types::highlight::HighlightKind;

    use super::*;
    use crate::save::cut_clip;
    use crate::save::tests::make_quiet_ring_clip;

    fn kill(at: Ticks) -> Highlight {
        Highlight {
            kind: HighlightKind::Kill,
            at,
        }
    }

    fn target(dir: &std::path::Path) -> SaveTarget {
        SaveTarget {
            out_dir: dir.to_path_buf(),
            game_name: "VALORANT".into(),
            seconds: 30,
            limit_bytes: Some(20_000_000),
            normalize: false,
            balance: false,
            long: false,
        }
    }

    /// WP-A8 test 14: the automatic save of Highlights with `audio.balance` on runs the rule
    /// of `Balance` (the same `write_clip` as the save of a key press), and its tracks file
    /// gets the gains.
    #[test]
    fn an_automatic_save_with_balance_runs_the_rule() {
        use fn8_media::read_tracks;
        use fn8_types::tracks::{TrackId, tracks_path};

        use crate::save::BalanceStep;

        let dir = tempfile::tempdir().unwrap();
        let library = Library::open(&dir.path().join("lib.db"), dir.path()).unwrap();
        let (ring, tracks, last) = make_quiet_ring_clip(4);
        let switches = Switches {
            kill: true,
            ..Switches::default()
        };
        let plan = ClipPlan {
            start: last - Ticks::from_secs(30),
            end: last,
            label: HighlightLabel::Kill,
            highlights: vec![kill(last - Ticks::from_secs(2))],
        };
        let cut = cut_clip(&ring, &tracks, plan.end, plan.end - plan.start).unwrap();
        let target = SaveTarget {
            balance: true,
            ..target(dir.path())
        };
        let AutoSaved::Saved { saved, .. } =
            save_highlight(cut, &plan, &switches, &library, &target, last, &[]).unwrap()
        else {
            panic!("no clip");
        };
        let Some(BalanceStep::Ran(outcome)) = &saved.balance else {
            panic!("{:?}", saved.balance);
        };
        assert!(outcome.applied, "{}", outcome.report);
        assert!(saved.loudness.is_none());
        let game = outcome
            .report
            .gain_db(TrackId::Game)
            .expect("the game track");
        assert!(saved.balance_line().unwrap().starts_with("Balance: Game "));
        saved.write_tracks(&library).unwrap().unwrap();
        let gains = read_tracks(&tracks_path(&saved.path)).unwrap().gains;
        assert!((gains.mix_db() - outcome.report.mix.gain_db).abs() < 0.006);
        assert!((gains.track_db(TrackId::Game).unwrap() - game).abs() < 0.006);
    }

    /// A plan whose clip starts before the buffer: the file starts at the first keyframe of
    /// the ring, its marks count from that frame, and its label counts only the highlights
    /// that it shows (WP-AC7, part 2.2). The presses of the mark key count the same way
    /// (WP-MD6): only those inside the file, from its first frame.
    #[test]
    fn the_label_and_the_marks_describe_the_file_that_exists() {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::open(&dir.path().join("lib.db"), dir.path()).unwrap();
        let (ring, tracks, last) = make_quiet_ring_clip(6);
        let first = last - Ticks::from_millis(5_966);
        let switches = Switches {
            kill: true,
            ..Switches::default()
        };
        // 3 kills: 1 before the buffer, 2 in it. The clip of 30 s ends at the last frame.
        let plan = ClipPlan {
            start: last - Ticks::from_secs(30),
            end: last,
            label: HighlightLabel::Kills { count: 3 },
            highlights: vec![
                kill(first - Ticks::from_secs(3)),
                kill(first + Ticks::from_secs(2)),
                kill(first + Ticks::from_millis(4_500)),
            ],
        };
        let cut = cut_clip(&ring, &tracks, plan.end, plan.end - plan.start).unwrap();
        let since = last;
        // 2 presses of the mark key: 1 before the file (in the plan, not in the buffer), 1 in it.
        let presses = [
            first - Ticks::from_secs(5),
            first + Ticks::from_millis(3_250),
        ];
        let AutoSaved::Saved { clip, .. } = save_highlight(
            cut,
            &plan,
            &switches,
            &library,
            &target(dir.path()),
            since,
            &presses,
        )
        .unwrap() else {
            panic!("no clip");
        };
        assert_eq!(clip.label, HighlightLabel::Kills { count: 2 });
        assert_eq!(clip.highlights, plan.highlights[1..]);
        assert!(clip.path.starts_with(library.highlights_folder()));
        let data = library.highlights(&clip.path).unwrap().unwrap();
        assert!(data.listed);
        assert_eq!(data.label, Some(HighlightLabel::Kills { count: 2 }));
        let at: Vec<u32> = data.marks.iter().map(|m| m.at_ms).collect();
        let want = [
            (plan.highlights[1].at - clip.start).as_millis() as u32,
            (plan.highlights[2].at - clip.start).as_millis() as u32,
        ];
        assert_eq!(at, want);
        // The file starts at the first frame of the ring (a keyframe each second).
        assert!(
            (clip.start - first).as_millis().abs() <= 40,
            "{:?}",
            clip.start - first
        );
        let row = library.get(&clip.path).unwrap().unwrap();
        assert_eq!(
            row.bookmarks,
            [(presses[1] - clip.start).as_millis() as u32]
        );
    }

    /// A file that shows no highlight of the plan gives no clip and leaves no file.
    #[test]
    fn a_file_that_shows_no_highlight_gives_no_clip() {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::open(&dir.path().join("lib.db"), dir.path()).unwrap();
        let (ring, tracks, last) = make_quiet_ring_clip(4);
        let plan = ClipPlan {
            start: last - Ticks::from_secs(30),
            end: last,
            label: HighlightLabel::Kill,
            highlights: vec![kill(last - Ticks::from_secs(20))],
        };
        let switches = Switches {
            kill: true,
            ..Switches::default()
        };
        let cut = cut_clip(&ring, &tracks, plan.end, plan.end - plan.start).unwrap();
        let saved = save_highlight(
            cut,
            &plan,
            &switches,
            &library,
            &target(dir.path()),
            last,
            &[],
        )
        .unwrap();
        assert!(matches!(saved, AutoSaved::NotSaved(_)), "{saved:?}");
        assert!(!library.highlights_folder().exists());
        assert!(library.all_highlights().unwrap().is_empty());
    }
}
