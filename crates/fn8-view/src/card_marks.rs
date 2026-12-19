//! The status mark of a clip card (WP-MD3, `ui/src/lib/card_marks.ts`).
//!
//! One short word in a corner of the thumbnail from state the app already has (`Broken`,
//! `Export 40%`, `Queued`, `Edited`). No mark for a plain clip.

use std::path::Path;

use fn8_ui::{ExportState, JobKind, QueuedExport};

/// The export of a card in the export queue: waiting, or running with progress `part` in `[0, 1]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum QueueState {
    /// Export job is waiting in the queue.
    Queued,
    /// Export job is currently running (`part` is between `0.0` and `1.0`).
    Running {
        /// Fraction of the export done (`0.0` to `1.0`).
        part: f64,
    },
}

/// The status mark shown in the corner of a clip card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardMark {
    /// The file is missing or failed to play.
    Broken,
    /// An export job for the clip is running at `percent` (0 to 100).
    Export {
        /// Rounded percentage complete.
        percent: u8,
    },
    /// An export job for the clip is queued.
    Queued,
    /// The clip has an edited version.
    Edited,
}

/// Inputs used to determine a clip card's status mark.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CardMarkFacts {
    /// True when the clip's media failed to open or play.
    pub broken: bool,
    /// Active or queued export state for this clip.
    pub queue: Option<QueueState>,
    /// True when the clip has an edited version.
    pub edited: bool,
}

/// The export of the clip `path` in the queue: the running job first, else a waiting job.
/// Only export jobs count (subtitles and voice-split jobs are ignored).
pub fn queue_state(path: &Path, jobs: &[QueuedExport]) -> Option<QueueState> {
    let mut queued = false;
    for job in jobs {
        if job.clip_path != path || job.kind != JobKind::Export {
            continue;
        }
        match job.state {
            ExportState::Running {
                done_ms, total_ms, ..
            } => {
                let part = if total_ms > 0 {
                    (f64::from(done_ms) / f64::from(total_ms)).min(1.0)
                } else {
                    0.0
                };
                return Some(QueueState::Running { part });
            }
            ExportState::Queued => queued = true,
            ExportState::Done { .. }
            | ExportState::Failed { .. }
            | ExportState::Cancelled
            | ExportState::Transcribed { .. } => {}
        }
    }
    queued.then_some(QueueState::Queued)
}

/// The mark of a card. Priority order: `Broken`, running export, queued export, `Edited`.
pub fn card_mark(facts: CardMarkFacts) -> Option<CardMark> {
    if facts.broken {
        return Some(CardMark::Broken);
    }
    if let Some(QueueState::Running { part }) = facts.queue {
        let percent = (part * 100.0).round().clamp(0.0, 100.0) as u8;
        return Some(CardMark::Export { percent });
    }
    if matches!(facts.queue, Some(QueueState::Queued)) {
        return Some(CardMark::Queued);
    }
    if facts.edited {
        return Some(CardMark::Edited);
    }
    None
}

/// The visible word of a mark: `"Queued"`, `"Export 40%"`, `"Edited"`, `"Broken"`.
pub fn mark_text(mark: CardMark) -> String {
    match mark {
        CardMark::Broken => "Broken".to_owned(),
        CardMark::Export { percent } => format!("Export {percent}%"),
        CardMark::Queued => "Queued".to_owned(),
        CardMark::Edited => "Edited".to_owned(),
    }
}

/// The text of a mark for a screen reader.
pub fn mark_spoken(mark: CardMark) -> String {
    match mark {
        CardMark::Broken => "broken, the file is missing or does not play".to_owned(),
        CardMark::Export { percent } => format!("export {percent} percent done"),
        CardMark::Queued => "export queued".to_owned(),
        CardMark::Edited => "edited".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use fn8_ui::{ExportOutput, ExportTarget};

    use super::*;

    const PATH: &str = r"C:\Users\Sam\Videos\fn8\Valorant\Valorant 2026-12-04 21-30-33.mp4";
    const OTHER: &str = r"C:\Users\Sam\Videos\fn8\Valorant\Valorant 2026-12-04 21-12-33.mp4";

    fn job(id: u64, state: ExportState, path: &str, kind: JobKind) -> QueuedExport {
        QueuedExport {
            id,
            clip_path: PathBuf::from(path),
            target: ExportTarget::Fit20Mb,
            keyframe_copy: false,
            output: ExportOutput::Save,
            state,
            added_unix_ms: 0,
            run_now: false,
            kind,
        }
    }

    fn running(done_ms: u32, total_ms: u32) -> ExportState {
        ExportState::Running {
            done_ms,
            total_ms,
            step: None,
        }
    }

    #[test]
    fn no_job_of_the_clip_gives_no_state() {
        assert_eq!(queue_state(Path::new(PATH), &[]), None);
        assert_eq!(
            queue_state(
                Path::new(PATH),
                &[job(1, ExportState::Queued, OTHER, JobKind::Export)]
            ),
            None
        );
    }

    #[test]
    fn a_running_export_wins_over_a_waiting_one_with_its_part() {
        let jobs = [
            job(1, ExportState::Queued, PATH, JobKind::Export),
            job(2, running(13_600, 34_000), PATH, JobKind::Export),
        ];
        assert_eq!(
            queue_state(Path::new(PATH), &jobs),
            Some(QueueState::Running { part: 0.4 })
        );
    }

    #[test]
    fn a_waiting_export_gives_queued() {
        let jobs = [job(1, ExportState::Queued, PATH, JobKind::Export)];
        assert_eq!(
            queue_state(Path::new(PATH), &jobs),
            Some(QueueState::Queued)
        );
    }

    #[test]
    fn ended_jobs_and_subtitles_jobs_give_no_state() {
        let ended = [
            job(
                0,
                ExportState::Failed { error: "x".into() },
                PATH,
                JobKind::Export,
            ),
            job(1, ExportState::Cancelled, PATH, JobKind::Export),
        ];
        assert_eq!(queue_state(Path::new(PATH), &ended), None);
        let subs = [
            job(1, running(10_000, 34_000), PATH, JobKind::Subtitles),
            job(2, ExportState::Queued, PATH, JobKind::AutoSubtitles),
        ];
        assert_eq!(queue_state(Path::new(PATH), &subs), None);
    }

    #[test]
    fn a_running_job_without_a_length_is_at_0() {
        let jobs = [job(1, running(0, 0), PATH, JobKind::Export)];
        assert_eq!(
            queue_state(Path::new(PATH), &jobs),
            Some(QueueState::Running { part: 0.0 })
        );
    }

    #[test]
    fn a_plain_clip_has_no_mark() {
        assert_eq!(card_mark(CardMarkFacts::default()), None);
    }

    #[test]
    fn queued_mark_texts() {
        let mark = card_mark(CardMarkFacts {
            queue: Some(QueueState::Queued),
            ..CardMarkFacts::default()
        })
        .unwrap();
        assert_eq!(mark, CardMark::Queued);
        assert_eq!(mark_text(mark), "Queued");
        assert_eq!(mark_spoken(mark), "export queued");
    }

    #[test]
    fn export_percent_mark_texts() {
        let mark = card_mark(CardMarkFacts {
            queue: Some(QueueState::Running { part: 0.4 }),
            ..CardMarkFacts::default()
        })
        .unwrap();
        assert_eq!(mark, CardMark::Export { percent: 40 });
        assert_eq!(mark_text(mark), "Export 40%");
        assert_eq!(mark_spoken(mark), "export 40 percent done");
    }

    #[test]
    fn edited_mark_texts() {
        let mark = card_mark(CardMarkFacts {
            edited: true,
            ..CardMarkFacts::default()
        })
        .unwrap();
        assert_eq!(mark, CardMark::Edited);
        assert_eq!(mark_text(mark), "Edited");
        assert_eq!(mark_spoken(mark), "edited");
    }

    #[test]
    fn broken_mark_texts() {
        let mark = card_mark(CardMarkFacts {
            broken: true,
            ..CardMarkFacts::default()
        })
        .unwrap();
        assert_eq!(mark, CardMark::Broken);
        assert_eq!(mark_text(mark), "Broken");
        assert_eq!(
            mark_spoken(mark),
            "broken, the file is missing or does not play"
        );
    }

    #[test]
    fn mark_priority_order_broken_export_queued_edited() {
        assert_eq!(
            card_mark(CardMarkFacts {
                broken: true,
                queue: Some(QueueState::Running { part: 0.5 }),
                edited: true,
            }),
            Some(CardMark::Broken)
        );
        assert_eq!(
            card_mark(CardMarkFacts {
                broken: false,
                queue: Some(QueueState::Running { part: 0.5 }),
                edited: true,
            }),
            Some(CardMark::Export { percent: 50 })
        );
        assert_eq!(
            card_mark(CardMarkFacts {
                broken: false,
                queue: Some(QueueState::Queued),
                edited: true,
            }),
            Some(CardMark::Queued)
        );
    }

    #[test]
    fn each_visible_mark_has_1_to_2_words() {
        let marks = [
            CardMark::Broken,
            CardMark::Export { percent: 100 },
            CardMark::Queued,
            CardMark::Edited,
        ];
        for mark in marks {
            let words = mark_text(mark).split(' ').count();
            assert!((1..=2).contains(&words), "{mark:?}: {words} words");
        }
    }
}
