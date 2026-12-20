//! Follow one job of the export queue (WP-X4, `ui/src/lib/exports.ts`).
//!
//! Pure helpers for reading the original clip facts of a card and tracking a single queued
//! export across `UiEvent::Exports` snapshots without losing early events or accepting stale
//! `export_jobs` snapshots.

use fn8_types::clip::ClipMeta;
use fn8_ui::{ExportState, LibraryClip, QueuedExport};

/// The clip metadata with the facts of its original file (WP-L2): a card shows its current
/// version, while the editor and exports work on the original.
pub fn original_meta(clip: &LibraryClip) -> ClipMeta {
    let original = clip.original();
    ClipMeta {
        bytes: original.bytes,
        duration_ms: original.duration_ms,
        width: original.width,
        height: original.height,
        fps: original.fps,
        limit_bytes: original.limit_bytes,
        ..clip.meta.clone()
    }
}

/// Update produced by [`ExportFollower`] when feeding a queue snapshot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FollowUpdate {
    /// Job is currently running (`done_ms` of `total_ms`).
    Progress {
        /// Encoded milliseconds so far.
        done_ms: u32,
        /// Total output milliseconds.
        total_ms: u32,
    },
    /// Job finished and produced `clip`.
    Done {
        /// Resulting clip card.
        clip: Box<LibraryClip>,
    },
    /// Job failed with `error`.
    Failed {
        /// Error message from the export engine.
        error: String,
    },
    /// Job was cancelled or replaced by a newer `Save` of the same clip.
    Cancelled,
}

/// Pure state machine for `followExport` (`ui/src/lib/exports.ts`).
///
/// The caller subscribes to `UiEvent::Exports` first, queues the job, calls
/// [`ExportFollower::set_id`], and optionally passes an initial `export_jobs` snapshot via
/// [`ExportFollower::apply_initial_jobs`] if the job has not been seen yet.
#[derive(Clone, Debug, Default)]
pub struct ExportFollower {
    id: Option<u64>,
    early: Option<Vec<QueuedExport>>,
    seen: bool,
    ended: bool,
}

impl ExportFollower {
    /// Create a follower before the job ID is known.
    pub const fn new() -> Self {
        Self {
            id: None,
            early: None,
            seen: false,
            ended: false,
        }
    }

    /// The followed job ID, once known.
    pub const fn id(&self) -> Option<u64> {
        self.id
    }

    /// True after at least one snapshot contained the job.
    pub const fn is_seen(&self) -> bool {
        self.seen
    }

    /// True once the job reached a terminal state (`Done`, `Failed`, `Cancelled`).
    pub const fn is_ended(&self) -> bool {
        self.ended
    }

    /// Bind the job ID returned by `queue_export` and immediately apply the most recent early
    /// snapshot that arrived before the ID was known.
    pub fn set_id(&mut self, id: u64) -> Option<FollowUpdate> {
        self.id = Some(id);
        let early = self.early.take()?;
        self.apply_jobs(&early)
    }

    /// Apply a live `UiEvent::Exports` snapshot. If the job ID is not set yet, keeps the latest
    /// snapshot so [`ExportFollower::set_id`] can process it immediately.
    pub fn apply_jobs(&mut self, jobs: &[QueuedExport]) -> Option<FollowUpdate> {
        let Some(id) = self.id else {
            self.early = Some(jobs.to_vec());
            return None;
        };
        if self.ended {
            return None;
        }
        let Some(job) = jobs.iter().find(|j| j.id == id) else {
            // A newer Save of the same clip replaced the waiting job (WP-L2): it never runs.
            if self.seen {
                self.ended = true;
                return Some(FollowUpdate::Cancelled);
            }
            return None;
        };
        self.seen = true;
        match &job.state {
            ExportState::Queued => None,
            ExportState::Running {
                done_ms, total_ms, ..
            } => Some(FollowUpdate::Progress {
                done_ms: *done_ms,
                total_ms: *total_ms,
            }),
            ExportState::Done { clip, .. } => {
                self.ended = true;
                Some(FollowUpdate::Done { clip: clip.clone() })
            }
            ExportState::Failed { error } => {
                self.ended = true;
                Some(FollowUpdate::Failed {
                    error: error.clone(),
                })
            }
            ExportState::Cancelled | ExportState::Transcribed { .. } => {
                self.ended = true;
                Some(FollowUpdate::Cancelled)
            }
        }
    }

    /// Apply the fallback `export_jobs()` snapshot only if no event has seen the job yet (a
    /// later reply to `export_jobs()` can be older than an event that already arrived).
    pub fn apply_initial_jobs(&mut self, jobs: &[QueuedExport]) -> Option<FollowUpdate> {
        if self.seen {
            return None;
        }
        self.apply_jobs(jobs)
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use fn8_ui::{EditedVersion, ExportOutput, ExportTarget, FileFacts, JobKind};

    use super::*;

    fn clip(path: &str, bytes: u64) -> LibraryClip {
        LibraryClip::from(ClipMeta {
            path: PathBuf::from(path),
            game: "Valorant".into(),
            created_unix_ms: 1_796_417_052_000,
            duration_ms: 30_000,
            bytes,
            limit_bytes: Some(20_000_000),
            width: 1600,
            height: 900,
            fps: 60,
            favorite: false,
            title: None,
            tracks: Vec::new(),
            bookmarks: Vec::new(),
        })
    }

    fn job(id: u64, state: ExportState) -> QueuedExport {
        QueuedExport {
            id,
            clip_path: PathBuf::from(r"C:\Users\Sam\Videos\fn8\Valorant\a.mp4"),
            target: ExportTarget::Fit20Mb,
            keyframe_copy: false,
            output: ExportOutput::Save,
            state,
            added_unix_ms: 0,
            run_now: false,
            kind: JobKind::Export,
        }
    }

    #[test]
    fn original_meta_returns_clip_unchanged_without_edited_version() {
        let plain = clip(r"C:\Users\Sam\Videos\fn8\Valorant\a.mp4", 18_420_000);
        assert_eq!(original_meta(&plain), plain.meta);
    }

    #[test]
    fn original_meta_restores_original_facts_when_edited_version_exists() {
        let mut edited = clip(r"C:\Users\Sam\Videos\fn8\Valorant\a.mp4", 12_000_000);
        edited.meta.duration_ms = 15_000;
        edited.meta.width = 1280;
        edited.meta.height = 720;
        edited.meta.fps = 30;
        edited.meta.limit_bytes = Some(20_000_000);
        edited.edited = Some(EditedVersion {
            path: PathBuf::from(r"C:\Users\Sam\Videos\fn8\Valorant\a.edit.mp4"),
            up_to_date: true,
            original: FileFacts {
                bytes: 47_000_000,
                duration_ms: 30_000,
                width: 1920,
                height: 1080,
                fps: 60,
                limit_bytes: Some(50_000_000),
            },
            target: Some(ExportTarget::Fit20Mb),
        });
        let orig = original_meta(&edited);
        assert_eq!(orig.bytes, 47_000_000);
        assert_eq!(orig.duration_ms, 30_000);
        assert_eq!((orig.width, orig.height, orig.fps), (1920, 1080, 60));
        assert_eq!(orig.limit_bytes, Some(50_000_000));
    }

    #[test]
    fn follow_reports_progress_then_done_clip() {
        let mut follower = ExportFollower::new();
        assert_eq!(follower.set_id(1), None);
        assert_eq!(follower.apply_jobs(&[job(1, ExportState::Queued)]), None);
        assert!(follower.is_seen());
        assert_eq!(
            follower.apply_jobs(&[job(
                1,
                ExportState::Running {
                    done_ms: 15_000,
                    total_ms: 30_000,
                    step: None,
                }
            )]),
            Some(FollowUpdate::Progress {
                done_ms: 15_000,
                total_ms: 30_000,
            })
        );
        let result = clip(
            r"C:\Users\Sam\Videos\fn8\Valorant\a (20 MB).mp4",
            19_000_000,
        );
        assert_eq!(
            follower.apply_jobs(&[job(
                1,
                ExportState::Done {
                    clip: Box::new(result.clone()),
                    copied: true,
                }
            )]),
            Some(FollowUpdate::Done {
                clip: Box::new(result),
            })
        );
        assert!(follower.is_ended());
    }

    #[test]
    fn follow_reports_failed_error_text() {
        let mut follower = ExportFollower::new();
        follower.set_id(2);
        assert_eq!(
            follower.apply_jobs(&[job(
                2,
                ExportState::Failed {
                    error: "Smooth is not available: rife missing".into(),
                }
            )]),
            Some(FollowUpdate::Failed {
                error: "Smooth is not available: rife missing".into(),
            })
        );
        assert!(follower.is_ended());
    }

    #[test]
    fn follow_reports_cancelled_state() {
        let mut follower = ExportFollower::new();
        follower.set_id(3);
        assert_eq!(
            follower.apply_jobs(&[job(3, ExportState::Cancelled)]),
            Some(FollowUpdate::Cancelled)
        );
        assert!(follower.is_ended());
    }

    #[test]
    fn early_events_before_set_id_are_applied_immediately_when_id_arrives() {
        let mut follower = ExportFollower::new();
        let done_clip = clip(
            r"C:\Users\Sam\Videos\fn8\Valorant\a (20 MB).mp4",
            18_000_000,
        );
        assert_eq!(
            follower.apply_jobs(&[job(
                7,
                ExportState::Done {
                    clip: Box::new(done_clip.clone()),
                    copied: false,
                }
            )]),
            None
        );
        assert_eq!(
            follower.set_id(7),
            Some(FollowUpdate::Done {
                clip: Box::new(done_clip),
            })
        );
        assert!(follower.is_ended());
    }

    #[test]
    fn job_disappearing_after_being_seen_cancels_the_follower() {
        let mut follower = ExportFollower::new();
        follower.set_id(4);
        assert_eq!(follower.apply_jobs(&[]), None);
        assert!(!follower.is_seen());
        assert_eq!(follower.apply_jobs(&[job(4, ExportState::Queued)]), None);
        assert!(follower.is_seen());
        // A newer Save of the same clip replaced the waiting job.
        assert_eq!(follower.apply_jobs(&[]), Some(FollowUpdate::Cancelled));
        assert!(follower.is_ended());
    }

    #[test]
    fn stale_initial_snapshot_and_post_end_events_are_ignored() {
        let mut follower = ExportFollower::new();
        follower.set_id(5);
        assert_eq!(
            follower.apply_jobs(&[job(
                5,
                ExportState::Running {
                    done_ms: 20_000,
                    total_ms: 30_000,
                    step: None,
                }
            )]),
            Some(FollowUpdate::Progress {
                done_ms: 20_000,
                total_ms: 30_000,
            })
        );
        // An older export_jobs() snapshot arrives after the event already saw the job.
        assert_eq!(
            follower.apply_initial_jobs(&[job(
                5,
                ExportState::Running {
                    done_ms: 5_000,
                    total_ms: 30_000,
                    step: None,
                }
            )]),
            None
        );
        assert_eq!(
            follower.apply_jobs(&[job(5, ExportState::Cancelled)]),
            Some(FollowUpdate::Cancelled)
        );
        // Any further event after completion is ignored.
        assert_eq!(
            follower.apply_jobs(&[job(
                5,
                ExportState::Failed {
                    error: "late".into(),
                }
            )]),
            None
        );
    }
}
