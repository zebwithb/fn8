//! The tests of the export queue (WP-GP13, fix round WP-GP13F).

use std::cell::Cell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use fn8_app::kit;
use fn8_app::model::{AppModel, Startup, quiet_app};
use fn8_app::shell::queue::{
    QueuePopup, TIP_WAIT_FOR_GAME, TIP_WAITING, job_accessible_name, job_percent, job_target_text,
    order_jobs, subtitles_target,
};
use fn8_app::shell::{self, AppView, Route, ScreenId};
use fn8_app::shot;
use fn8_app::theme::{self, Theme};
use fn8_subtitles::JobStep;
use fn8_types::clip::ClipMeta;
use fn8_types::config::BufferMode;
use fn8_types::edit::{ClipEdits, VoiceTrack};
use fn8_types::events::RecorderState;
use fn8_types::ipc::Status;
use fn8_ui::{
    AppEvent, Backend as _, EditedVersion, ExportOutput, ExportRequest, ExportState, ExportTarget,
    FileFacts, JobKind, LibraryClip, MockBackend, QueuedExport, SubtitlesStep, UiEvent,
};
use fn8_view::format::{export_failure, plain_size, size_badge, target_text};
use fn8_view::motion::{MotionToken, quick_duration_ms};
use fn8_view::subtitles::SUBTITLES_FAILED;
use gpui::{
    AnyWindowHandle, App, AppContext as _, AsyncApp, Bounds, Context, Entity, IntoElement,
    Keystroke, ParentElement as _, Pixels, Point, QuitMode, Render, TestAppContext,
    VisualTestContext, Window, WindowBounds, WindowHandle, WindowOptions, px, size,
};
use serde_json::Value;

use crate::common::{self, click, focused_name, keys, themed_mock, tree};

/// Sample clip card for mock queue jobs.
fn sample_clip(
    path: &str,
    game: &str,
    title: Option<&str>,
    bytes: u64,
    limit: Option<u64>,
    edited: bool,
) -> LibraryClip {
    let mut clip = LibraryClip::from(ClipMeta {
        path: PathBuf::from(path),
        game: game.into(),
        created_unix_ms: 1_796_417_052_000,
        duration_ms: 30_000,
        bytes,
        limit_bytes: limit,
        width: 1600,
        height: 900,
        fps: 60,
        favorite: false,
        title: title.map(str::to_owned),
        tracks: Vec::new(),
        bookmarks: Vec::new(),
    });
    if edited {
        clip.edited = Some(EditedVersion {
            path: PathBuf::from(format!("{path}.edit.mp4")),
            up_to_date: true,
            original: FileFacts {
                bytes: bytes + 5_000_000,
                duration_ms: 30_000,
                width: 1600,
                height: 900,
                fps: 60,
                limit_bytes: limit,
            },
            target: Some(ExportTarget::Fit20Mb),
        });
    }
    clip
}

/// Build a mock `QueuedExport`.
fn make_job(
    id: u64,
    clip_path: &str,
    kind: JobKind,
    output: ExportOutput,
    target: ExportTarget,
    keyframe_copy: bool,
    state: ExportState,
) -> QueuedExport {
    QueuedExport {
        id,
        clip_path: PathBuf::from(clip_path),
        target,
        keyframe_copy,
        output,
        state,
        added_unix_ms: id as i64 * 1000,
        run_now: false,
        kind,
    }
}

/// Push a list of jobs into `model` via `UiEvent::Exports`.
fn send_jobs(cx: &mut VisualTestContext, model: &Entity<AppModel>, jobs: Vec<QueuedExport>) {
    cx.update(|_, cx| {
        model.update(cx, |model, cx| {
            model.handle_event(AppEvent::Ui(UiEvent::Exports { jobs }), cx);
        });
    });
    cx.run_until_parked();
}

/// Push a recorder status into `model` via `UiEvent::Status`.
fn send_status(cx: &mut VisualTestContext, model: &Entity<AppModel>, status: Option<Status>) {
    cx.update(|_, cx| {
        model.update(cx, |model, cx| {
            model.handle_event(AppEvent::Ui(UiEvent::Status { status }), cx);
        });
    });
    cx.run_until_parked();
}

/// A buffering recorder status for `game`.
fn buffering_status(game: Option<&str>) -> Status {
    Status {
        state: RecorderState::Buffering,
        buffer_mode: BufferMode::Auto,
        game: game.map(str::to_owned),
        ..Status::default()
    }
}

/// Accessibility tree nodes in DFS document order.
fn tree_nodes(cx: &mut VisualTestContext) -> Vec<Value> {
    let parsed: Value = serde_json::from_str(&tree(cx)).expect("a11y JSON");
    let Some(nodes) = parsed["nodes"].as_object() else {
        return Vec::new();
    };
    let Some(root) = parsed["root"].as_str() else {
        return nodes.values().cloned().collect();
    };
    let mut out = Vec::with_capacity(nodes.len());
    let mut stack = vec![root.to_owned()];
    while let Some(key) = stack.pop() {
        let Some(node) = nodes.get(&key) else {
            continue;
        };
        out.push(node.clone());
        if let Some(children) = node["children"].as_array() {
            for child in children.iter().rev() {
                if let Some(child_key) = child.as_str() {
                    stack.push(child_key.to_owned());
                }
            }
        }
    }
    out
}

/// Find all nodes with `role` and optional exact `label` in visual document order.
fn find_nodes(cx: &mut VisualTestContext, role: &str, label: Option<&str>) -> Vec<Value> {
    tree_nodes(cx)
        .into_iter()
        .filter(|node| {
            node["aria"]["role"].as_str() == Some(role)
                && label.is_none_or(|wanted| node["aria"]["label"].as_str() == Some(wanted))
        })
        .collect()
}

/// Visible label texts in the window.
fn label_texts(cx: &mut VisualTestContext) -> Vec<String> {
    find_nodes(cx, "Label", None)
        .into_iter()
        .filter_map(|node| node["aria"]["value"].as_str().map(str::to_owned))
        .collect()
}

/// Frame number of the test window without forcing a refresh (for idle-frame checks).
fn frame_number(cx: &mut VisualTestContext) -> u64 {
    let json = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("a11y tree");
    let parsed: Value = serde_json::from_str(&json).expect("a11y JSON");
    parsed["frame"]["frame_number"].as_u64().unwrap_or(0)
}

/// First sample clip of `mock`.
fn first_clip(mock: &MockBackend) -> LibraryClip {
    mock.list_clips(&fn8_ui::ClipFilter::default())
        .expect("sample clips")
        .remove(0)
}

/// Wait until `pred` returns true. The thread of the export queue hands each change to the
/// executor of the test, which parks between them: the wait ends on the change, not on a
/// limit of the real clock (a loaded PC makes it slower, not failed). GPUI ends a park with no
/// change at all after 15 s, so a lost change still fails the test.
fn wait_until(
    cx: &mut VisualTestContext,
    mut pred: impl FnMut(&mut VisualTestContext) -> bool,
) -> bool {
    loop {
        cx.run_until_parked();
        if pred(cx) {
            return true;
        }
        // A future that is pending once: the executor parks until work comes from another
        // thread (or a timer), then the predicate runs again.
        let mut polled = false;
        cx.foreground_executor()
            .block_test(std::future::poll_fn(move |_| {
                if std::mem::replace(&mut polled, true) {
                    std::task::Poll::Ready(())
                } else {
                    std::task::Poll::Pending
                }
            }));
    }
}

// ---------- 1. Empty state, open/close, focus & screen keys ----------

#[gpui::test]
fn q_opens_the_queue(cx: &mut TestAppContext) {
    let (_, model, _, cx) = common::app(cx, Route::Library, false);
    keys(cx, "q");
    assert!(model.read_with(cx, |m, cx| m.popups(cx).queue));
    let texts = label_texts(cx);
    assert!(texts.iter().any(|t| t == "QUEUE"), "{texts:?}");
    assert!(texts.iter().any(|t| t == "0"), "{texts:?}");
    assert!(texts.iter().any(|t| t == "WAIT FOR GAME"), "{texts:?}");
    assert!(texts.iter().any(|t| t == "No exports"), "{texts:?}");
    // Dialog and Help names.
    assert_eq!(find_nodes(cx, "Dialog", Some("Queue")).len(), 1);
    let help = find_nodes(cx, "Button", Some("Help: Wait for game"));
    assert_eq!(help.len(), 1);
    assert_eq!(
        help[0]["aria"]["description"].as_str(),
        Some(TIP_WAIT_FOR_GAME)
    );
    assert_eq!(find_nodes(cx, "Switch", Some("Wait for game")).len(), 1);
    assert_eq!(find_nodes(cx, "Image", Some("Info")).len(), 1);
    // Focus goes to the dialog root when empty.
    assert_eq!(focused_name(cx).as_deref(), Some("Queue"));
    // Esc closes it, and a key of the shell acts after close.
    keys(cx, "escape");
    assert!(!model.read_with(cx, |m, cx| m.popups(cx).queue));
    keys(cx, "ctrl-,");
    // Press outside closes; press on status bar keeps open.
    keys(cx, "q");
    assert!(model.read_with(cx, |m, cx| m.popups(cx).queue));
    click(cx, "statusbar");
    assert!(model.read_with(cx, |m, cx| m.popups(cx).queue));
    click(cx, "section-audio");
    assert!(!model.read_with(cx, |m, cx| m.popups(cx).queue));
}

// ---------- 2. Every job kind, state, target and accessible name ----------

#[gpui::test]
fn each_job_kind_and_state_renders_exact_text_and_a11y_names(cx: &mut TestAppContext) {
    let (_, model, _, cx) = common::app(cx, Route::Library, false);
    let jobs = vec![
        // Running export (Save, Fit 20 MB, 62%)
        make_job(
            1,
            r"C:\Users\Sam\Videos\fn8\Elden Ring\Malenia.mp4",
            JobKind::Export,
            ExportOutput::Save,
            ExportTarget::Fit20Mb,
            false,
            ExportState::Running {
                done_ms: 18_600,
                total_ms: 30_000,
                step: None,
            },
        ),
        // Queued export (SaveAsNew, Quality 80 -> shows NEW tag)
        make_job(
            2,
            r"C:\Users\Sam\Videos\fn8\Valorant\Clutch.mp4",
            JobKind::Export,
            ExportOutput::SaveAsNew,
            ExportTarget::Quality {
                quality: 80,
                max_height: None,
                max_fps: None,
            },
            false,
            ExportState::Queued,
        ),
        // Queued Quick cut (keyframe copy)
        make_job(
            3,
            r"C:\Users\Sam\Videos\fn8\Valorant\Quick.mp4",
            JobKind::Export,
            ExportOutput::Save,
            ExportTarget::Original,
            true,
            ExportState::Queued,
        ),
        // Queued Auto subtitles (must appear after non-auto queued jobs)
        make_job(
            4,
            r"C:\Users\Sam\Videos\fn8\Rocket League\Ceiling.mp4",
            JobKind::AutoSubtitles,
            ExportOutput::Save,
            ExportTarget::Fit20Mb,
            false,
            ExportState::Queued,
        ),
        // Done Save (edited pencil, fits 20 MB)
        make_job(
            5,
            r"C:\Users\Sam\Videos\fn8\Valorant\Edited.mp4",
            JobKind::Export,
            ExportOutput::Save,
            ExportTarget::Fit20Mb,
            false,
            ExportState::Done {
                clip: Box::new(sample_clip(
                    r"C:\Users\Sam\Videos\fn8\Valorant\Edited.mp4",
                    "Valorant",
                    Some("Edited"),
                    16_900_000,
                    Some(20_000_000),
                    true,
                )),
                copied: false,
            },
        ),
        // Done SaveAsNew (no limit -> plain_size, no pencil, NEW tag)
        make_job(
            6,
            r"C:\Users\Sam\Videos\fn8\Valorant\Big.mp4",
            JobKind::Export,
            ExportOutput::SaveAsNew,
            ExportTarget::Bitrate {
                video_bitrate: 20_000_000,
                max_height: None,
                max_fps: None,
            },
            false,
            ExportState::Done {
                clip: Box::new(sample_clip(
                    r"C:\Users\Sam\Videos\fn8\Valorant\Big.mp4",
                    "Valorant",
                    Some("Big"),
                    212_000_000,
                    None,
                    false,
                )),
                copied: false,
            },
        ),
        // Transcribed with 7 lines
        make_job(
            7,
            r"C:\Users\Sam\Videos\fn8\Valorant\Lines7.mp4",
            JobKind::Subtitles,
            ExportOutput::Save,
            ExportTarget::Fit20Mb,
            false,
            ExportState::Transcribed {
                lines: 7,
                written: true,
                split: None,
            },
        ),
        // Transcribed with 1 line
        make_job(
            8,
            r"C:\Users\Sam\Videos\fn8\Valorant\Line1.mp4",
            JobKind::SplitVoices,
            ExportOutput::Save,
            ExportTarget::Fit20Mb,
            false,
            ExportState::Transcribed {
                lines: 1,
                written: true,
                split: None,
            },
        ),
        // Transcribed with No speech
        make_job(
            9,
            r"C:\Users\Sam\Videos\fn8\Valorant\Silent.mp4",
            JobKind::AutoSubtitles,
            ExportOutput::Save,
            ExportTarget::Fit20Mb,
            false,
            ExportState::Transcribed {
                lines: 0,
                written: false,
                split: None,
            },
        ),
        // Failed export (Smooth missing)
        make_job(
            10,
            r"C:\Users\Sam\Videos\fn8\CS2\Ace.mp4",
            JobKind::Export,
            ExportOutput::Save,
            ExportTarget::Custom {
                limit_bytes: 100_000_000,
                max_height: None,
                max_fps: None,
            },
            false,
            ExportState::Failed {
                error: "Smooth is not available: rife missing".into(),
            },
        ),
        // Failed subtitles
        make_job(
            11,
            r"C:\Users\Sam\Videos\fn8\CS2\SubFail.mp4",
            JobKind::Subtitles,
            ExportOutput::Save,
            ExportTarget::Fit20Mb,
            false,
            ExportState::Failed {
                error: "whisper error".into(),
            },
        ),
        // Cancelled export
        make_job(
            12,
            r"C:\Users\Sam\Videos\fn8\CS2\Stopped.mp4",
            JobKind::Export,
            ExportOutput::Save,
            ExportTarget::Fit50Mb,
            false,
            ExportState::Cancelled,
        ),
    ];
    send_jobs(cx, &model, jobs.clone());
    keys(cx, "q");

    // Verify all accessible row names match `job_accessible_name` and Svelte spec.
    let items = find_nodes(cx, "ListItem", None);
    assert_eq!(items.len(), jobs.len(), "all 12 jobs shown");
    let labels: Vec<&str> = items
        .iter()
        .filter_map(|node| node["aria"]["label"].as_str())
        .collect();
    assert_eq!(labels[0], "Malenia, Save, Fit 20 MB, running, 62%");
    assert_eq!(labels[1], "Clutch, Save as new, Quality 80, queued");
    assert_eq!(labels[2], "Quick, Save, Quick cut, queued");
    assert_eq!(labels[3], "Ceiling, Auto subtitles, queued");
    // Finished rows are reversed (newest first: 12 down to 5).
    assert_eq!(labels[4], "Stopped, Save, Fit 50 MB, cancelled");
    assert_eq!(labels[5], "SubFail, Subtitles, failed");
    assert_eq!(labels[6], "Ace, Save, 100 MB, failed");
    assert_eq!(labels[7], "Silent, Auto subtitles, done");
    assert_eq!(labels[8], "Line1, Split voices, done");
    assert_eq!(labels[9], "Lines7, Subtitles, done");
    assert_eq!(labels[10], "Big, Save as new, 20 Mbps, done");
    assert_eq!(labels[11], "Edited, Save, Fit 20 MB, done");

    // Progress bar for running job only, with exact label and value (the Library behind the
    // queue has its own bar `Storage`).
    let bars = find_nodes(cx, "ProgressIndicator", Some("Export progress"));
    assert_eq!(bars.len(), 1);
    assert_eq!(bars[0]["aria"]["label"].as_str(), Some("Export progress"));
    assert_eq!(bars[0]["aria"]["numeric_value"].as_f64(), Some(62.0));

    // Cancel buttons exist ONLY for running & queued jobs (4 of them) and name each clip.
    for clip_name in ["Malenia", "Clutch", "Quick", "Ceiling"] {
        assert_eq!(
            find_nodes(cx, "Button", Some(&format!("Cancel {clip_name}"))).len(),
            1,
            "Cancel button for {clip_name}"
        );
    }
    for clip_name in ["Edited", "Big", "Lines7", "Ace", "Stopped"] {
        assert_eq!(
            find_nodes(cx, "Button", Some(&format!("Cancel {clip_name}"))).len(),
            0,
            "finished job {clip_name} must have no Cancel button"
        );
    }

    // Texts compared against `fn8_view::format` and `fn8_view::subtitles`.
    let texts = label_texts(cx);
    let expected_badge = size_badge(16_900_000, 20_000_000).text;
    let expected_plain = plain_size(212_000_000, false);
    let expected_smooth_err = export_failure("Smooth is not available: rife missing").title;
    for expected in [
        "12",
        "62%",
        "Queued",
        "NEW",
        expected_badge.as_str(),
        expected_plain.as_str(),
        "7 lines",
        "1 line",
        "No speech",
        expected_smooth_err,
        "Subtitles failed",
        "Cancelled",
        &target_text(ExportTarget::Fit20Mb, false),
        &target_text(ExportTarget::Fit50Mb, false),
        &target_text(
            ExportTarget::Quality {
                quality: 80,
                max_height: None,
                max_fps: None,
            },
            false,
        ),
        &target_text(ExportTarget::Original, true),
        subtitles_target(JobKind::Subtitles),
        subtitles_target(JobKind::AutoSubtitles),
        subtitles_target(JobKind::SplitVoices),
    ] {
        assert!(
            texts.iter().any(|t| t == expected),
            "missing expected text `{expected}` in {texts:?}"
        );
    }
    // Check SizeBadge aria-labels for edited vs plain (no limit).
    assert_eq!(
        find_nodes(
            cx,
            "Status",
            Some(&format!("Edited, fits: {expected_badge}"))
        )
        .len(),
        1
    );
    assert_eq!(
        find_nodes(cx, "Status", Some(&format!("Size: {expected_plain}"))).len(),
        1
    );
    // Check subtitles progress label when a subtitles job runs (both steps).
    for step in [JobStep::Transcribing, JobStep::Splitting] {
        let sub_running = make_job(
            20,
            r"C:\Users\Sam\Videos\fn8\Valorant\Flick.mp4",
            JobKind::Subtitles,
            ExportOutput::Save,
            ExportTarget::Fit20Mb,
            false,
            ExportState::Running {
                done_ms: if step == JobStep::Transcribing {
                    12_000
                } else {
                    24_000
                },
                total_ms: 30_000,
                step: Some(SubtitlesStep {
                    step,
                    track: VoiceTrack::Discord,
                    done_ms: 12_000,
                    total_ms: 30_000,
                }),
            },
        );
        send_jobs(cx, &model, vec![sub_running.clone()]);
        let bars = find_nodes(cx, "ProgressIndicator", Some("Subtitles progress"));
        assert_eq!(bars.len(), 1);
        assert_eq!(
            bars[0]["aria"]["numeric_value"].as_f64(),
            Some(f64::from(job_percent(&sub_running)))
        );
        assert_eq!(
            find_nodes(
                cx,
                "ListItem",
                Some(&job_accessible_name(&sub_running, "Flick"))
            )
            .len(),
            1
        );
    }
    // Verify SUBTITLES_FAILED constant is non-empty and matches spec.
    assert!(SUBTITLES_FAILED.contains("speech model"));
}

// ---------- 3. Ordering & gone-Save filtering ----------

#[gpui::test]
fn ordering_and_gone_save_filtering_match_svelte(cx: &mut TestAppContext) {
    let clip_a = r"C:\Users\Sam\Videos\fn8\Valorant\a.mp4";
    let clip_b = r"C:\Users\Sam\Videos\fn8\Valorant\b.mp4";
    let done_clip = |p: &str| {
        Box::new(sample_clip(
            p,
            "Valorant",
            Some("A"),
            15_000_000,
            Some(20_000_000),
            true,
        ))
    };
    let jobs = vec![
        // 1: old done Save of clip_a -> replaced by 4
        make_job(
            1,
            clip_a,
            JobKind::Export,
            ExportOutput::Save,
            ExportTarget::Fit20Mb,
            false,
            ExportState::Done {
                clip: done_clip(clip_a),
                copied: false,
            },
        ),
        // 2: queued auto subtitles -> goes after normal queued jobs
        make_job(
            2,
            clip_a,
            JobKind::AutoSubtitles,
            ExportOutput::Save,
            ExportTarget::Fit20Mb,
            false,
            ExportState::Queued,
        ),
        // 3: done Save of clip_b -> will be reverted
        make_job(
            3,
            clip_b,
            JobKind::Export,
            ExportOutput::Save,
            ExportTarget::Fit20Mb,
            false,
            ExportState::Done {
                clip: done_clip(clip_b),
                copied: false,
            },
        ),
        // 4: newer done Save of clip_a -> stays
        make_job(
            4,
            clip_a,
            JobKind::Export,
            ExportOutput::Save,
            ExportTarget::Fit20Mb,
            false,
            ExportState::Done {
                clip: done_clip(clip_a),
                copied: false,
            },
        ),
        // 5: done SaveAsNew of clip_b -> NOT hidden by revert
        make_job(
            5,
            clip_b,
            JobKind::Export,
            ExportOutput::SaveAsNew,
            ExportTarget::Fit50Mb,
            false,
            ExportState::Done {
                clip: done_clip(clip_b),
                copied: false,
            },
        ),
        // 6: queued export
        make_job(
            6,
            clip_a,
            JobKind::Export,
            ExportOutput::Save,
            ExportTarget::Original,
            false,
            ExportState::Queued,
        ),
        // 7: running export
        make_job(
            7,
            clip_b,
            JobKind::Export,
            ExportOutput::Save,
            ExportTarget::Fit20Mb,
            false,
            ExportState::Running {
                done_ms: 5_000,
                total_ms: 10_000,
                step: None,
            },
        ),
    ];
    let mut reverted = HashMap::new();
    reverted.insert(PathBuf::from(clip_b), 3u64);
    let (ordered, open_count, finished_count) = order_jobs(&jobs, &reverted);
    let ids: Vec<u64> = ordered.iter().map(|j| j.id).collect();
    assert_eq!(ids, vec![7, 6, 2, 5, 4]);
    assert_eq!(open_count, 3);
    assert_eq!(finished_count, 2);

    // Also verify live UI honors `model.mark_reverted`.
    let (_, model, _, cx) = common::app(cx, Route::Library, false);
    send_jobs(cx, &model, jobs);
    cx.update(|_, cx| {
        model.update(cx, |m, cx| m.mark_reverted(Path::new(clip_b), cx));
    });
    cx.run_until_parked();
    keys(cx, "q");
    // Both 1 (replaced) and 3 (reverted) are hidden; 5 (SaveAsNew) stays -> 5 rows total.
    assert_eq!(find_nodes(cx, "ListItem", None).len(), 5);
    assert!(label_texts(cx).iter().any(|t| t == "5"));
    assert_eq!(
        job_target_text(&make_job(
            1,
            clip_a,
            JobKind::Export,
            ExportOutput::Save,
            ExportTarget::Original,
            false,
            ExportState::Queued
        )),
        "Source"
    );
}

// ---------- 4. Wait for game, Waiting info bar, Run now ----------

#[gpui::test]
fn wait_for_game_and_run_now_drive_the_model(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (mock, model, _, cx) = common::app(cx, Route::Library, false);
    // Start with wait_for_game off (and motion off so the shutter settles on frame 1).
    cx.update(|_, cx| {
        model.update(cx, |m, cx| {
            m.update_config(
                |c| {
                    c.ui.wait_for_game = false;
                    c.ui.motion = false;
                },
                cx,
            );
        });
    });
    cx.run_until_parked();
    send_status(cx, &model, Some(buffering_status(Some("Valorant"))));
    let clip = first_clip(&mock);
    let queued = make_job(
        1,
        &clip.meta.path.to_string_lossy(),
        JobKind::Export,
        ExportOutput::Save,
        ExportTarget::Fit20Mb,
        false,
        ExportState::Queued,
    );
    send_jobs(cx, &model, vec![queued]);
    keys(cx, "q");

    // With wait_for_game off, Waiting info bar is hidden.
    assert_eq!(find_nodes(cx, "Status", Some("Waiting")).len(), 0);

    // Click Wait for game switch -> config updates and Waiting info bar appears.
    click(cx, "queue-wait");
    assert!(
        mock.read_config().expect("config").ui.wait_for_game,
        "Switch wrote ui.wait_for_game = true"
    );
    assert_eq!(find_nodes(cx, "Status", Some("Waiting")).len(), 1);
    assert!(label_texts(cx).iter().any(|t| t == "Valorant"));
    let help = find_nodes(cx, "Button", Some("Help: Waiting"));
    assert_eq!(help.len(), 1);
    assert_eq!(help[0]["aria"]["description"].as_str(), Some(TIP_WAITING));
    assert_eq!(find_nodes(cx, "Button", Some("Run now")).len(), 1);

    // Drop the fake job first: the poll below then sees only the job of the backend, and
    // `Run now` cannot run before that job is in the queue (no race with the fake job 1).
    send_jobs(cx, &model, Vec::new());
    assert_eq!(find_nodes(cx, "Button", Some("Run now")).len(), 0);
    // Queue a real job in the backend while Valorant buffers so Run now actually starts it.
    let path = clip.meta.path.clone();
    let duration = clip.meta.duration_ms;
    cx.update(|_, cx| {
        model.read(cx).call(cx, move |app| {
            app.queue_export(ExportRequest {
                clip_path: path,
                edits: ClipEdits::new(duration),
                target: ExportTarget::Fit20Mb,
                copy_to_clipboard: false,
                keyframe_copy: false,
                output: ExportOutput::Save,
            })
        })
    })
    .detach();
    assert!(
        wait_until(cx, |cx| {
            model.read_with(cx, |m, cx| {
                m.jobs(cx)
                    .iter()
                    .any(|j| matches!(j.state, ExportState::Queued) && !j.run_now)
            })
        }),
        "backend queued job arrived"
    );
    assert_eq!(find_nodes(cx, "Button", Some("Run now")).len(), 1);
    // Click Run now -> backend starts the waiting export and finishes it.
    click(cx, "queue-run-now");
    assert!(
        wait_until(cx, |cx| {
            model.read_with(cx, |m, cx| {
                m.jobs(cx)
                    .iter()
                    .any(|j| matches!(j.state, ExportState::Done { .. }))
            })
        }),
        "Run now started and finished the waiting job"
    );
}

// ---------- 5. Cancel, Retry, Clear, Copy (with Copied timer), Folder, Open Editor ----------

#[gpui::test]
fn cancel_retry_clear_copy_folder_and_open_editor_work_by_click(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (mock, model, view, cx) = common::app(cx, Route::Library, false);
    // Keep wait_for_game = true with Valorant buffering so real queued jobs stay queued.
    cx.update(|_, cx| {
        model.update(cx, |m, cx| {
            m.update_config(
                |c| {
                    c.ui.wait_for_game = true;
                    c.ui.motion = false;
                },
                cx,
            );
        });
    });
    cx.run_until_parked();
    let clip = first_clip(&mock);
    let clip_path = clip.meta.path.clone();
    let duration = clip.meta.duration_ms;

    // Queue a real export in the backend.
    cx.update(|_, cx| {
        let path = clip_path.clone();
        model
            .read(cx)
            .call(cx, move |app| {
                app.queue_export(ExportRequest {
                    clip_path: path,
                    edits: ClipEdits::new(duration),
                    target: ExportTarget::Fit20Mb,
                    copy_to_clipboard: false,
                    keyframe_copy: false,
                    output: ExportOutput::Save,
                })
            })
            .detach();
    });
    assert!(wait_until(cx, |cx| {
        model.read_with(cx, |m, cx| {
            m.jobs(cx)
                .iter()
                .any(|j| matches!(j.state, ExportState::Queued))
        })
    }));
    let job_id = model.read_with(cx, |m, cx| m.jobs(cx)[0].id);

    keys(cx, "q");

    // Click Cancel -> job becomes Cancelled.
    let cancel_sel: &'static str = Box::leak(format!("job-{job_id}-cancel").into_boxed_str());
    click(cx, cancel_sel);
    assert!(
        wait_until(cx, |cx| {
            model.read_with(cx, |m, cx| {
                m.jobs(cx)
                    .iter()
                    .any(|j| j.id == job_id && matches!(j.state, ExportState::Cancelled))
            })
        }),
        "Cancel moved job to Cancelled"
    );

    // Click Retry -> old job disappears, new job joins queue.
    let retry_sel: &'static str = Box::leak(format!("job-{job_id}-retry").into_boxed_str());
    click(cx, retry_sel);
    assert!(
        wait_until(cx, |cx| {
            model.read_with(cx, |m, cx| {
                m.jobs(cx).iter().all(|j| j.id != job_id)
                    && m.jobs(cx).iter().any(|j| j.id > job_id)
            })
        }),
        "Retry replaced cancelled row with new job"
    );
    let new_id = model.read_with(cx, |m, cx| m.jobs(cx)[0].id);
    // Cancel the retried job, then click Clear -> list becomes empty.
    let cancel_sel2: &'static str = Box::leak(format!("job-{new_id}-cancel").into_boxed_str());
    click(cx, cancel_sel2);
    assert!(wait_until(cx, |cx| {
        model.read_with(cx, |m, cx| {
            m.jobs(cx)
                .iter()
                .any(|j| j.id == new_id && matches!(j.state, ExportState::Cancelled))
        })
    }));
    click(cx, "queue-clear");
    assert!(
        wait_until(cx, |cx| {
            model.read_with(cx, |m, cx| m.jobs(cx).is_empty())
        }),
        "Clear emptied finished jobs"
    );
    assert!(label_texts(cx).iter().any(|t| t == "No exports"));

    // Now test Copy, Folder and Open Editor on Done & Transcribed jobs.
    let done_job = make_job(
        50,
        &clip_path.to_string_lossy(),
        JobKind::Export,
        ExportOutput::Save,
        ExportTarget::Fit20Mb,
        false,
        ExportState::Done {
            clip: Box::new(clip.clone()),
            copied: false,
        },
    );
    let sub_job = make_job(
        51,
        &clip_path.to_string_lossy(),
        JobKind::Subtitles,
        ExportOutput::Save,
        ExportTarget::Fit20Mb,
        false,
        ExportState::Transcribed {
            lines: 4,
            written: true,
            split: None,
        },
    );
    send_jobs(cx, &model, vec![done_job, sub_job]);

    // Click Copy -> audit_log records copy, button shows Copied for 2 s then reverts to Copy.
    // The cards of the Library behind the queue have `Copy` buttons of their own.
    let copies = find_nodes(cx, "Button", Some("Copy")).len();
    click(cx, "job-50-copy");
    assert_eq!(mock.audit_log().copied_paths.last(), Some(&clip_path));
    assert_eq!(find_nodes(cx, "Button", Some("Copied")).len(), 1);
    assert_eq!(find_nodes(cx, "Button", Some("Copy")).len(), copies - 1);
    cx.executor()
        .advance_clock(theme::motion::CONFIRM + Duration::from_millis(50));
    cx.run_until_parked();
    assert_eq!(find_nodes(cx, "Button", Some("Copied")).len(), 0);
    assert_eq!(find_nodes(cx, "Button", Some("Copy")).len(), copies);

    // Click Folder -> audit_log records opened folder.
    click(cx, "job-50-folder");
    assert_eq!(mock.audit_log().opened_folders.last(), Some(&clip_path));

    // Click done job name -> closes queue and navigates to Editor for clip_path.
    click(cx, "job-50-open");
    assert!(!model.read_with(cx, |m, cx| m.popups(cx).queue));
    assert_eq!(
        view.read_with(cx, |v, _| v.route().clone()),
        Route::Editor {
            path: clip_path.clone()
        }
    );

    // Reopen queue and click transcribed job name -> opens Editor too.
    cx.update(|window, cx| {
        view.update(cx, |app, cx| app.navigate(Route::Library, window, cx));
    });
    cx.run_until_parked();
    keys(cx, "q");
    click(cx, "job-51-open");
    assert!(!model.read_with(cx, |m, cx| m.popups(cx).queue));
    assert_eq!(
        view.read_with(cx, |v, _| v.route().clone()),
        Route::Editor { path: clip_path }
    );
}

// ---------- 6. Keyboard navigation, row shortcuts and shell keys ----------

#[gpui::test]
fn keyboard_navigation_row_shortcuts_and_shell_keys(cx: &mut TestAppContext) {
    let (mock, model, view, cx) = common::app(cx, Route::Library, false);
    let clip = first_clip(&mock);
    let clip_path = clip.meta.path.clone();
    let jobs = vec![
        make_job(
            1,
            &clip_path.to_string_lossy(),
            JobKind::Export,
            ExportOutput::Save,
            ExportTarget::Fit20Mb,
            false,
            ExportState::Done {
                clip: Box::new(clip.clone()),
                copied: false,
            },
        ),
        make_job(
            2,
            r"C:\Users\Sam\Videos\fn8\Valorant\Second.mp4",
            JobKind::Export,
            ExportOutput::SaveAsNew,
            ExportTarget::Fit50Mb,
            false,
            ExportState::Done {
                clip: Box::new(sample_clip(
                    r"C:\Users\Sam\Videos\fn8\Valorant\Second.mp4",
                    "Valorant",
                    Some("Second"),
                    18_000_000,
                    Some(50_000_000),
                    false,
                )),
                copied: false,
            },
        ),
    ];
    send_jobs(cx, &model, jobs);
    keys(cx, "q");

    // Opening with jobs focuses the FIRST row (newest finished first: id 2, then id 1).
    let first_focus = focused_name(cx).expect("first row focused");
    assert!(
        first_focus.starts_with("Second, Save as new, Fit 50 MB, done"),
        "got {first_focus}"
    );

    // ArrowDown moves to row 2 (id 1); ArrowUp moves back to row 1 (id 2).
    keys(cx, "down");
    let second_focus = focused_name(cx).expect("second row focused");
    assert!(
        second_focus.contains("Save, Fit 20 MB, done"),
        "got {second_focus}"
    );
    // A click gives a row button the focus; Enter on it copies and does not open the editor.
    // (A click in the same instant as the keys before it does not reach the button on the
    // test platform: let the clock run first.)
    settle(cx);
    click(cx, "job-1-copy");
    assert_eq!(mock.audit_log().copied_paths.len(), 1, "the click copies");
    assert_eq!(focused_name(cx).as_deref(), Some("Copied"));
    let copies_before = mock.audit_log().copied_paths.len();
    keys(cx, "enter");
    assert_eq!(
        mock.audit_log().copied_paths.len(),
        copies_before + 1,
        "Enter on focused Copy button copies"
    );
    assert_eq!(
        view.read_with(cx, |v, _| v.route().clone()),
        Route::Library,
        "Enter on child Copy button does not navigate to Editor"
    );
    // The keys of a row act from its buttons too. Ctrl+C copies the done job (id 1).
    keys(cx, "ctrl-c");
    assert_eq!(mock.audit_log().copied_paths.len(), copies_before + 2);
    assert_eq!(mock.audit_log().copied_paths.last(), Some(&clip_path));
    // O opens the folder of the focused done job (id 1).
    keys(cx, "o");
    assert_eq!(mock.audit_log().opened_folders.last(), Some(&clip_path));
    // Up returns to first row (id 2).
    keys(cx, "up");
    assert!(
        focused_name(cx)
            .as_deref()
            .is_some_and(|n| n.starts_with("Second"))
    );

    // Shell key `?` still works from a focused row: opens Keys list and closes queue. Windows
    // gives Shift+/ as the key `?` with no Shift.
    keys(cx, "?");
    assert!(!model.read_with(cx, |m, cx| m.popups(cx).queue));
    assert!(model.read_with(cx, |m, cx| m.popups(cx).keys));

    // Reopen queue, click outside above the status bar -> closes queue.
    keys(cx, "shift-q");
    assert!(model.read_with(cx, |m, cx| m.popups(cx).queue));
    cx.simulate_click(gpui::point(px(40.0), px(80.0)), gpui::Modifiers::none());
    cx.run_until_parked();
    assert!(
        !model.read_with(cx, |m, cx| m.popups(cx).queue),
        "click outside above status bar closes the queue"
    );

    // The row buttons are no Tab stop (`tabindex="-1"`): Tab leaves the list after 1 stop.
    keys(cx, "q");
    keys(cx, "down");
    keys(cx, "tab");
    let after_tab = focused_name(cx).unwrap_or_default();
    assert!(
        !["Copy", "Folder"].contains(&after_tab.as_str()) && !after_tab.contains(", done"),
        "Tab from a row leaves the list, got {after_tab:?}"
    );
    keys(cx, "escape");
    assert!(!model.read_with(cx, |m, cx| m.popups(cx).queue));

    // Enter on a row opens its clip in the editor.
    keys(cx, "q");
    keys(cx, "down");
    keys(cx, "enter");
    assert!(!model.read_with(cx, |m, cx| m.popups(cx).queue));
    assert_eq!(
        view.read_with(cx, |v, _| v.route().clone()),
        Route::Editor { path: clip_path }
    );
}

#[gpui::test]
fn keyboard_delete_r_and_shift_delete_act_on_live_queue(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (mock, model, _, cx) = common::app(cx, Route::Library, false);
    cx.update(|_, cx| {
        model.update(cx, |m, cx| {
            m.update_config(|c| c.ui.wait_for_game = true, cx)
        });
    });
    cx.run_until_parked();
    let clip = first_clip(&mock);
    let path = clip.meta.path.clone();
    let duration = clip.meta.duration_ms;
    cx.update(|_, cx| {
        model
            .read(cx)
            .call(cx, move |app| {
                app.queue_export(ExportRequest {
                    clip_path: path,
                    edits: ClipEdits::new(duration),
                    target: ExportTarget::Fit20Mb,
                    copy_to_clipboard: false,
                    keyframe_copy: false,
                    output: ExportOutput::Save,
                })
            })
            .detach();
    });
    assert!(wait_until(cx, |cx| {
        model.read_with(cx, |m, cx| {
            m.jobs(cx)
                .iter()
                .any(|j| matches!(j.state, ExportState::Queued))
        })
    }));
    let first_id = model.read_with(cx, |m, cx| m.jobs(cx)[0].id);

    keys(cx, "q");
    // Delete cancels the focused queued job.
    keys(cx, "delete");
    assert!(wait_until(cx, |cx| {
        model.read_with(cx, |m, cx| {
            m.jobs(cx)
                .iter()
                .any(|j| j.id == first_id && matches!(j.state, ExportState::Cancelled))
        })
    }));
    // R retries the focused cancelled job -> new job gets focus.
    keys(cx, "r");
    assert!(wait_until(cx, |cx| {
        model.read_with(cx, |m, cx| {
            m.jobs(cx).iter().any(|j| j.id > first_id)
                && m.jobs(cx).iter().all(|j| j.id != first_id)
        })
    }));
    // Cancel the retried job with Delete, then Shift+Delete clears finished jobs.
    keys(cx, "delete");
    assert!(wait_until(cx, |cx| {
        model.read_with(cx, |m, cx| {
            m.jobs(cx)
                .iter()
                .any(|j| matches!(j.state, ExportState::Cancelled))
        })
    }));
    keys(cx, "shift-delete");
    assert!(wait_until(cx, |cx| {
        model.read_with(cx, |m, cx| m.jobs(cx).is_empty())
    }));
}

// ---------- 7. Acceptance 2: 20 rows, 10 percent steps -> 0 draws of unchanged rows ----------

/// Harness that mounts `QueuePopup` directly so tests can read `row_draws`.
struct PopupHarness {
    popup: Entity<QueuePopup>,
}

impl Render for PopupHarness {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        kit::root("popup-harness", window, cx).child(self.popup.clone())
    }
}

#[gpui::test]
fn twenty_row_queue_draws_only_the_running_row_on_10_percent_steps(cx: &mut TestAppContext) {
    let (_, model, app_view, _) = common::app(cx, Route::Library, false);
    // Build 20 jobs: job 1 running, jobs 2..=20 queued.
    let make_twenty = |percent: u32| -> Vec<QueuedExport> {
        let mut jobs = Vec::with_capacity(20);
        jobs.push(make_job(
            1,
            r"C:\Users\Sam\Videos\fn8\Valorant\Job1.mp4",
            JobKind::Export,
            ExportOutput::Save,
            ExportTarget::Fit20Mb,
            false,
            ExportState::Running {
                done_ms: percent * 300,
                total_ms: 30_000,
                step: None,
            },
        ));
        for i in 2..=20u64 {
            jobs.push(make_job(
                i,
                &format!(r"C:\Users\Sam\Videos\fn8\Valorant\Job{i}.mp4"),
                JobKind::Export,
                ExportOutput::Save,
                ExportTarget::Fit20Mb,
                false,
                ExportState::Queued,
            ));
        }
        jobs
    };

    let m = model.clone();
    let a = app_view.clone();
    let (harness, cx) = cx.add_window_view(move |window, cx| {
        let popup = cx.new(|cx| QueuePopup::new(m, a, window, cx));
        popup.update(cx, |p, cx| p.shown(true, window, cx));
        PopupHarness { popup }
    });
    cx.run_until_parked();
    let popup = harness.read_with(cx, |h, _| h.popup.clone());

    send_jobs(cx, &model, make_twenty(10));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();

    let before_popup = popup.read_with(cx, |p, _| p.popup_draws());
    let before: Vec<u32> = (1..=20)
        .map(|id| popup.read_with(cx, |p, cx| p.row_draws(id, cx).expect("row")))
        .collect();

    // Deliver 10 percent steps on job 1 (20%, 30%, ..., 100%).
    for step in [20, 30, 40, 50, 60, 70, 80, 90, 95, 100] {
        send_jobs(cx, &model, make_twenty(step));
    }

    let after_popup = popup.read_with(cx, |p, _| p.popup_draws());
    let after: Vec<u32> = (1..=20)
        .map(|id| popup.read_with(cx, |p, cx| p.row_draws(id, cx).expect("row")))
        .collect();

    let popup_delta = after_popup - before_popup;
    let running_delta = after[0] - before[0];
    let unchanged_deltas: Vec<u32> = (1..20).map(|i| after[i] - before[i]).collect();
    println!(
        "20-row 10-step draws: running={running_delta}, unchanged_max={}, popup={popup_delta}",
        unchanged_deltas.iter().copied().max().unwrap_or(0)
    );
    assert_eq!(
        running_delta, 10,
        "running row should draw once per percent step (before={}, after={})",
        before[0], after[0]
    );
    assert!(
        unchanged_deltas.iter().all(|&d| d == 0),
        "unchanged rows must draw 0 times during 10 percent steps: {unchanged_deltas:?}"
    );
    // The popup container draws once per step: GPUI draws each ancestor of a changed view.
    assert_eq!(popup_delta, 10, "the popup container draws once per step");
}

#[gpui::test]
fn closed_queue_ignores_events_and_draws_zero_frames(cx: &mut TestAppContext) {
    // Part A: full AppView — closing the queue keeps it dormant across jobs/status/config events.
    let (mock, model, app_view, window) = common::app(cx, Route::Library, false);
    let initial = vec![make_job(
        1,
        r"C:\Users\Sam\Videos\fn8\Valorant\One.mp4",
        JobKind::Export,
        ExportOutput::Save,
        ExportTarget::Fit20Mb,
        false,
        ExportState::Running {
            done_ms: 5_000,
            total_ms: 30_000,
            step: None,
        },
    )];
    send_jobs(window, &model, initial);
    keys(window, "q");
    assert!(model.read_with(window, |m, cx| m.popups(cx).queue));
    keys(window, "escape");
    assert!(!model.read_with(window, |m, cx| m.popups(cx).queue));
    window.executor().advance_clock(Duration::from_secs(1));
    window.run_until_parked();

    let focus_before = window.update(|window, cx| window.focused(cx));
    let route_before = app_view.read_with(window, |v, _| v.route().clone());
    let copied_before = mock.audit_log().copied_paths.len();
    let folders_before = mock.audit_log().opened_folders.len();

    // Send a burst of jobs & status updates while closed: nothing in the popup may act.
    send_status(window, &model, Some(buffering_status(Some("Valorant"))));
    send_jobs(
        window,
        &model,
        vec![
            make_job(
                2,
                r"C:\Users\Sam\Videos\fn8\Valorant\Two.mp4",
                JobKind::Export,
                ExportOutput::Save,
                ExportTarget::Fit50Mb,
                false,
                ExportState::Queued,
            ),
            make_job(
                3,
                r"C:\Users\Sam\Videos\fn8\Valorant\Three.mp4",
                JobKind::Subtitles,
                ExportOutput::Save,
                ExportTarget::Fit20Mb,
                false,
                ExportState::Cancelled,
            ),
        ],
    );
    window.executor().advance_clock(Duration::from_secs(1));
    window.run_until_parked();

    assert_eq!(window.update(|window, cx| window.focused(cx)), focus_before);
    assert_eq!(
        app_view.read_with(window, |v, _| v.route().clone()),
        route_before
    );
    assert!(!model.read_with(window, |m, cx| m.popups(cx).queue));
    assert_eq!(mock.audit_log().copied_paths.len(), copied_before);
    assert_eq!(mock.audit_log().opened_folders.len(), folders_before);

    // Part B: isolated kept QueuePopup — after `shown(false)`, events draw 0 frames and 0 renders.
    let m = model.clone();
    let a = app_view.clone();
    let (harness, popup_cx) = cx.add_window_view(move |window, cx| {
        let popup = cx.new(|cx| QueuePopup::new(m, a, window, cx));
        popup.update(cx, |p, cx| p.shown(true, window, cx));
        PopupHarness { popup }
    });
    popup_cx.simulate_accessibility_activation();
    popup_cx.run_until_parked();
    let popup = harness.read_with(popup_cx, |h, _| h.popup.clone());

    popup_cx.update(|window, cx| {
        popup.update(cx, |p, cx| p.shown(false, window, cx));
    });
    popup_cx.run_until_parked();

    let frames_before = frame_number(popup_cx);
    let popup_draws_before = popup.read_with(popup_cx, |p, _| p.popup_draws());
    let row_draws_before = popup.read_with(popup_cx, |p, cx| p.row_draws(2, cx).unwrap_or(0));
    let focus_isolated = popup_cx.update(|window, cx| window.focused(cx));

    // Deliver jobs, status and config events while closed: must draw 0 frames.
    send_jobs(
        popup_cx,
        &model,
        vec![make_job(
            99,
            r"C:\Users\Sam\Videos\fn8\Valorant\NewWhileClosed.mp4",
            JobKind::Export,
            ExportOutput::Save,
            ExportTarget::Fit20Mb,
            false,
            ExportState::Running {
                done_ms: 15_000,
                total_ms: 30_000,
                step: None,
            },
        )],
    );
    send_status(popup_cx, &model, Some(buffering_status(Some("CS2"))));
    popup_cx.executor().advance_clock(Duration::from_secs(2));
    popup_cx.run_until_parked();

    assert_eq!(
        frame_number(popup_cx),
        frames_before,
        "closed kept QueuePopup must draw 0 frames on jobs/status events"
    );
    assert_eq!(
        popup.read_with(popup_cx, |p, _| p.popup_draws()),
        popup_draws_before
    );
    assert_eq!(
        popup.read_with(popup_cx, |p, cx| p.row_draws(2, cx).unwrap_or(0)),
        row_draws_before
    );
    assert_eq!(
        popup_cx.update(|window, cx| window.focused(cx)),
        focus_isolated
    );
    assert_eq!(mock.audit_log().copied_paths.len(), copied_before);
    assert_eq!(mock.audit_log().opened_folders.len(), folders_before);

    // Reopening catches up cleanly to the latest jobs (id 99).
    popup_cx.update(|window, cx| {
        popup.update(cx, |p, cx| p.shown(true, window, cx));
    });
    popup_cx.run_until_parked();
    assert!(popup.read_with(popup_cx, |p, cx| p.row_draws(99, cx).is_some()));
}

// ---------- 8. Acceptance 3: idle open queue draws 0 frames in 10 s (with motion on) ----------

#[gpui::test]
fn open_queue_is_idle_with_zero_frames_in_10_s_with_motion_on(cx: &mut TestAppContext) {
    let (_, model, _, cx) = common::app(cx, Route::Library, false);
    cx.update(|_, cx| cx.set_reduce_motion(false));
    cx.simulate_accessibility_activation();
    cx.run_until_parked();

    let j1 = make_job(
        1,
        r"C:\Users\Sam\Videos\fn8\Valorant\One.mp4",
        JobKind::Export,
        ExportOutput::Save,
        ExportTarget::Fit20Mb,
        false,
        ExportState::Running {
            done_ms: 15_000,
            total_ms: 30_000,
            step: None,
        },
    );
    let j2 = make_job(
        2,
        r"C:\Users\Sam\Videos\fn8\Valorant\Two.mp4",
        JobKind::Export,
        ExportOutput::Save,
        ExportTarget::Fit50Mb,
        false,
        ExportState::Queued,
    );
    send_jobs(cx, &model, vec![j1.clone(), j2.clone()]);
    keys(cx, "q");

    // Trigger row enter (id 3), reorder (id 1 finishes -> moves below id 2), and exit (id 3 removed).
    let j3 = make_job(
        3,
        r"C:\Users\Sam\Videos\fn8\Valorant\Three.mp4",
        JobKind::Export,
        ExportOutput::Save,
        ExportTarget::Fit20Mb,
        false,
        ExportState::Cancelled,
    );
    send_jobs(cx, &model, vec![j1.clone(), j2.clone(), j3]);
    let j1_done = make_job(
        1,
        r"C:\Users\Sam\Videos\fn8\Valorant\One.mp4",
        JobKind::Export,
        ExportOutput::Save,
        ExportTarget::Fit20Mb,
        false,
        ExportState::Done {
            clip: Box::new(sample_clip(
                r"C:\Users\Sam\Videos\fn8\Valorant\One.mp4",
                "Valorant",
                Some("One"),
                17_000_000,
                Some(20_000_000),
                true,
            )),
            copied: false,
        },
    );
    send_jobs(cx, &model, vec![j1_done, j2]);

    // Let all animations (shutter, enter, FLIP move, exit, progress fill) settle.
    cx.executor().advance_clock(Duration::from_secs(10));
    cx.run_until_parked();

    // The test platform has no frame loop: a motion that never ends shows only as a frame
    // that a view asks for.
    assert_eq!(
        frames_asked(cx),
        0,
        "an open queue with no change asks for no frame"
    );
    let before = frame_number(cx);
    cx.executor().advance_clock(Duration::from_secs(10));
    cx.run_until_parked();
    assert_eq!(
        frame_number(cx),
        before,
        "an open queue with no change must draw 0 frames in 10 s"
    );
}

/// Draw 5 frames, then count the frames that the views ask for after them (the pattern of
/// `tests/kit.rs`).
fn frames_asked(cx: &mut VisualTestContext) -> usize {
    for _ in 0..5 {
        cx.update(|window, cx| {
            window.refresh();
            window.simulate_next_frame(cx);
        });
        cx.run_until_parked();
    }
    cx.update(|window, cx| window.simulate_next_frame(cx))
}

// ---------- 9. Close motion has no Tab stops ----------

#[gpui::test]
fn closing_queue_draws_no_tab_stops(cx: &mut TestAppContext) {
    let (_, model, _, cx) = common::app(cx, Route::Library, false);
    cx.update(|_, cx| cx.set_reduce_motion(false));
    send_status(cx, &model, Some(buffering_status(Some("Valorant"))));
    cx.update(|_, cx| {
        model.update(cx, |m, cx| {
            m.update_config(|c| c.ui.wait_for_game = true, cx)
        });
    });
    cx.run_until_parked();
    send_jobs(
        cx,
        &model,
        vec![make_job(
            1,
            r"C:\Users\Sam\Videos\fn8\Valorant\Wait.mp4",
            JobKind::Export,
            ExportOutput::Save,
            ExportTarget::Fit20Mb,
            false,
            ExportState::Queued,
        )],
    );
    keys(cx, "q");
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    let open_stops =
        serde_json::from_str::<Value>(&tree(cx)).expect("JSON")["frame"]["tab_stop_count"]
            .as_u64()
            .unwrap_or(0);

    // Close queue -> popup stays briefly for exit shutter, but must add 0 Tab stops.
    keys(cx, "q");
    assert!(!model.read_with(cx, |m, cx| m.popups(cx).queue));
    assert!(tree(cx).contains("\"QUEUE\""), "close motion runs");
    let closing_stops =
        serde_json::from_str::<Value>(&tree(cx)).expect("JSON")["frame"]["tab_stop_count"]
            .as_u64()
            .unwrap_or(0);
    assert!(
        closing_stops < open_stops,
        "closing popup dropped its Tab stops (open={open_stops}, closing={closing_stops})"
    );
    // After exit motion ends, the Tab stop count equals the closing count (0 stops from popup).
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    assert!(!tree(cx).contains("\"QUEUE\""));
    let gone_stops =
        serde_json::from_str::<Value>(&tree(cx)).expect("JSON")["frame"]["tab_stop_count"]
            .as_u64()
            .unwrap_or(0);
    assert_eq!(
        closing_stops, gone_stops,
        "closing popup must have 0 Tab stops while its exit shutter runs"
    );
}

// ---------- 10. Fix round WP-GP13F: focus, row motion, scroll, late replies, keys ----------

gpui::actions!(fn8_queue_test, [EditorKey]);

/// A done `Save as new` job of its own clip `Clip <id>`: no done job hides another.
fn done_job(id: u64) -> QueuedExport {
    let path = format!(r"C:\Users\Sam\Videos\fn8\Valorant\Clip {id}.mp4");
    let title = format!("Clip {id}");
    make_job(
        id,
        &path,
        JobKind::Export,
        ExportOutput::SaveAsNew,
        ExportTarget::Fit20Mb,
        false,
        ExportState::Done {
            clip: Box::new(sample_clip(
                &path,
                "Valorant",
                Some(&title),
                12_000_000,
                Some(20_000_000),
                false,
            )),
            copied: false,
        },
    )
}

/// A queued export of the clip `Clip <id>`.
fn queued_job(id: u64) -> QueuedExport {
    make_job(
        id,
        &format!(r"C:\Users\Sam\Videos\fn8\Valorant\Clip {id}.mp4"),
        JobKind::Export,
        ExportOutput::Save,
        ExportTarget::Fit20Mb,
        false,
        ExportState::Queued,
    )
}

/// The debug selector of the row of job `id` (`debug_bounds` takes a `&'static str`).
fn row_selector(id: u64) -> &'static str {
    match id {
        1 => "job-1",
        2 => "job-2",
        3 => "job-3",
        7 => "job-7",
        10 => "job-10",
        40 => "job-40",
        _ => panic!("no row selector for job {id}"),
    }
}

/// The bounds of the row of job `id` in the last frame.
fn row_bounds(cx: &mut VisualTestContext, id: u64) -> Option<Bounds<Pixels>> {
    cx.debug_bounds(row_selector(id))
}

/// Draw a frame now (the clock does not move).
fn draw(cx: &mut VisualTestContext) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

/// Motion on, as for the owner.
fn motion_on(cx: &mut VisualTestContext) {
    cx.update(|_, cx| cx.set_reduce_motion(false));
    cx.run_until_parked();
}

/// Let each motion end, and draw.
fn settle(cx: &mut VisualTestContext) {
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    draw(cx);
}

/// The row of job `id` shows whole in the list of the popup (below the head of 36 px), in the
/// last frame.
fn row_in_view(cx: &mut VisualTestContext, id: u64) -> bool {
    let popup = cx.debug_bounds("queue-popup").expect("the popup");
    row_bounds(cx, id).is_some_and(|row| {
        row.top() >= popup.top() + px(36.0) && row.bottom() <= popup.bottom() + px(1.0)
    })
}

/// F1, N1: a done job that opens the clip of the open editor gives the focus to the editor,
/// so a key of the editor acts (not the Queue button).
#[gpui::test]
fn a_done_job_opened_from_the_editor_gives_the_focus_to_the_editor(cx: &mut TestAppContext) {
    let editor = common::editor_app(cx);
    let (mock, model, view, path, cx) = (
        editor.mock,
        editor.model,
        editor.view,
        editor.path,
        editor.cx,
    );
    let presses = Rc::new(Cell::new(0u32));
    let seen = Rc::clone(&presses);
    cx.update(|_, cx| {
        cx.bind_keys([shell::screen_key("space", EditorKey, "Editor")]);
        cx.on_action(move |_: &EditorKey, _| seen.set(seen.get() + 1));
    });
    let clips = mock
        .list_clips(&fn8_ui::ClipFilter::default())
        .expect("the mock clips");
    let this_clip = clips
        .iter()
        .find(|clip| clip.meta.path == path)
        .cloned()
        .expect("the clip of the editor");
    let other = clips
        .iter()
        .find(|clip| clip.meta.path != path)
        .cloned()
        .expect("another clip");
    let clip_path = path.to_string_lossy().into_owned();
    send_jobs(
        cx,
        &model,
        vec![
            make_job(
                1,
                &clip_path,
                JobKind::Export,
                ExportOutput::Save,
                ExportTarget::Fit20Mb,
                false,
                ExportState::Done {
                    clip: Box::new(this_clip),
                    copied: false,
                },
            ),
            make_job(
                2,
                &clip_path,
                JobKind::Export,
                ExportOutput::SaveAsNew,
                ExportTarget::Fit50Mb,
                false,
                ExportState::Done {
                    clip: Box::new(other),
                    copied: false,
                },
            ),
        ],
    );
    // The Queue button opens the queue; Down goes to job 1 (the clip of the editor).
    click(cx, "queue");
    assert!(model.read_with(cx, |m, cx| m.popups(cx).queue));
    keys(cx, "down");
    keys(cx, "enter");
    assert!(!model.read_with(cx, |m, cx| m.popups(cx).queue), "closed");
    assert_eq!(
        view.read_with(cx, |v, _| v.route().clone()),
        Route::Editor { path }
    );
    let editor_focus = view
        .read_with(cx, |v, _| v.screen_focus(ScreenId::Editor).cloned())
        .expect("the focus of the editor");
    let in_editor = cx.update(|window, cx| editor_focus.contains_focused(window, cx));
    assert!(
        in_editor,
        "the editor has the focus, not {:?}",
        focused_name(cx)
    );
    keys(cx, "space");
    assert_eq!(presses.get(), 1, "Space is a key of the editor again");
}

/// A done `Save as new` job `id` whose output is the first clip of the library of `mock`:
/// the mock copies only a clip of its library.
fn library_done_job(id: u64, mock: &MockBackend) -> QueuedExport {
    let clip = first_clip(mock);
    let path = clip.meta.path.to_string_lossy().into_owned();
    make_job(
        id,
        &path,
        JobKind::Export,
        ExportOutput::SaveAsNew,
        ExportTarget::Fit20Mb,
        false,
        ExportState::Done {
            clip: Box::new(clip),
            copied: false,
        },
    )
}

/// N2, F5: a row that slides keeps the element path of its buttons, so a `Copy` button that
/// a click focused keeps the focus while the row moves.
#[gpui::test]
fn a_row_that_moves_keeps_the_focus_of_its_button(cx: &mut TestAppContext) {
    let (mock, model, _, cx) = common::app(cx, Route::Library, false);
    motion_on(cx);
    // The list order of finished jobs is the reverse of the list: rows 2, 1.
    send_jobs(cx, &model, vec![library_done_job(1, &mock), done_job(2)]);
    keys(cx, "q");
    settle(cx);
    keys(cx, "down");
    click(cx, "job-1-copy");
    assert_eq!(mock.audit_log().copied_paths.len(), 1);
    assert_eq!(focused_name(cx).as_deref(), Some("Copied"));
    let before = row_bounds(cx, 1).expect("row 1");
    // A queued job joins at the top and a done job at the end: the row of job 1 moves.
    send_jobs(
        cx,
        &model,
        vec![
            done_job(9),
            library_done_job(1, &mock),
            done_job(2),
            queued_job(5),
        ],
    );
    draw(cx);
    let during = row_bounds(cx, 1).expect("row 1");
    assert_eq!(
        focused_name(cx).as_deref(),
        Some("Copied"),
        "the Copy button keeps the focus while its row slides"
    );
    settle(cx);
    let after = row_bounds(cx, 1).expect("row 1");
    assert_ne!(during.top(), after.top(), "the row slid");
    assert_eq!(
        during.top(),
        before.top(),
        "the slide starts at its old place"
    );
}

/// N2, F5: a row that entered with the queue open (a retried job, a new job) plays its
/// entrance once: a later slide does not play it again.
#[gpui::test]
fn a_row_that_entered_plays_no_second_entrance_when_it_moves(cx: &mut TestAppContext) {
    let (_, model, _, cx) = common::app(cx, Route::Library, false);
    motion_on(cx);
    send_jobs(cx, &model, vec![done_job(1)]);
    keys(cx, "q");
    settle(cx);
    // Job 7 enters with the queue open: its entrance runs at first.
    send_jobs(cx, &model, vec![queued_job(7), done_job(1)]);
    draw(cx);
    let wipe = cx.debug_bounds("job-7-wipe").expect("the entrance runs");
    assert!(wipe.size.height < px(1.0), "the wipe starts closed");
    settle(cx);
    assert_eq!(cx.debug_bounds("job-7-wipe"), None, "the entrance ended");
    // A done job joins at the end: row 7 slides up, with no second entrance.
    send_jobs(cx, &model, vec![done_job(9), queued_job(7), done_job(1)]);
    draw(cx);
    let moving = row_bounds(cx, 7).expect("row 7");
    assert_eq!(cx.debug_bounds("job-7-wipe"), None, "no second entrance");
    settle(cx);
    assert_ne!(
        row_bounds(cx, 7).expect("row 7").top(),
        moving.top(),
        "the row slid"
    );
}

/// F6: the slide of a row starts at its old place on the screen. The popup grows from its
/// bottom edge: a job that joins above the finished rows leaves them in place, and moves the
/// rows above it up with a slide.
#[gpui::test]
fn a_slide_starts_at_the_old_place_on_the_screen(cx: &mut TestAppContext) {
    let (_, model, _, cx) = common::app(cx, Route::Library, false);
    motion_on(cx);
    let running = make_job(
        3,
        r"C:\Users\Sam\Videos\fn8\Valorant\Clip 3.mp4",
        JobKind::Export,
        ExportOutput::Save,
        ExportTarget::Fit20Mb,
        false,
        ExportState::Running {
            done_ms: 3_000,
            total_ms: 30_000,
            step: None,
        },
    );
    send_jobs(cx, &model, vec![done_job(1), running.clone()]);
    keys(cx, "q");
    settle(cx);
    let (run_before, done_before) = (
        row_bounds(cx, 3).expect("row 3"),
        row_bounds(cx, 1).expect("row 1"),
    );
    send_jobs(cx, &model, vec![done_job(1), running, queued_job(4)]);
    draw(cx);
    assert_eq!(
        row_bounds(cx, 1).expect("row 1").top(),
        done_before.top(),
        "the finished row keeps its place on the screen, with no slide"
    );
    assert_eq!(
        row_bounds(cx, 3).expect("row 3").top(),
        run_before.top(),
        "the running row starts its slide at its old place"
    );
    settle(cx);
    assert_eq!(
        row_bounds(cx, 3).expect("row 3").top(),
        run_before.top() - px(32.0),
        "the running row ends 1 row higher"
    );
    assert_eq!(row_bounds(cx, 1).expect("row 1").top(), done_before.top());
}

/// F9: the row of a gone job draws in its own place, with its end column, while its exit
/// runs; then the rows close the gap.
#[gpui::test]
fn a_leaving_row_draws_in_its_place_with_its_end_column(cx: &mut TestAppContext) {
    let (_, model, _, cx) = common::app(cx, Route::Library, false);
    motion_on(cx);
    let cancelled = make_job(
        2,
        r"C:\Users\Sam\Videos\fn8\Valorant\Clip 2.mp4",
        JobKind::Export,
        ExportOutput::Save,
        ExportTarget::Fit20Mb,
        false,
        ExportState::Cancelled,
    );
    // Rows 3, 2, 1 (the reverse of the list).
    send_jobs(cx, &model, vec![done_job(1), cancelled, done_job(3)]);
    keys(cx, "q");
    settle(cx);
    let (top_before, gone_before, low_before) = (
        row_bounds(cx, 3).expect("row 3"),
        row_bounds(cx, 2).expect("row 2"),
        row_bounds(cx, 1).expect("row 1"),
    );
    send_jobs(cx, &model, vec![done_job(1), done_job(3)]);
    draw(cx);
    assert_eq!(
        row_bounds(cx, 2),
        Some(gone_before),
        "the leaving row stays in its place"
    );
    assert!(
        label_texts(cx).iter().any(|text| text == "Cancelled"),
        "the leaving row keeps its end column"
    );
    assert_eq!(row_bounds(cx, 1), Some(low_before), "the row below stays");
    settle(cx);
    assert_eq!(row_bounds(cx, 2), None, "the exit ended");
    assert!(!label_texts(cx).iter().any(|text| text == "Cancelled"));
    assert_eq!(row_bounds(cx, 1), Some(low_before));
    assert_eq!(
        row_bounds(cx, 3).expect("row 3").top(),
        top_before.top() + px(32.0),
        "the row above slid down into the gap (the popup shrinks from its top)"
    );
}

/// 40 done jobs: rows 40, 39, ..., 1.
fn forty_done_jobs() -> Vec<QueuedExport> {
    (1..=40).map(done_job).collect()
}

/// F2: the list starts at its top at each open, as Svelte mounts a new list.
#[gpui::test]
fn the_list_starts_at_its_top_at_each_open(cx: &mut TestAppContext) {
    let (_, model, _, cx) = common::app(cx, Route::Library, false);
    send_jobs(cx, &model, forty_done_jobs());
    keys(cx, "q");
    assert!(row_in_view(cx, 40));
    for _ in 0..30 {
        keys(cx, "down");
    }
    assert!(!row_in_view(cx, 40), "the list scrolled");
    keys(cx, "escape");
    keys(cx, "q");
    assert!(row_in_view(cx, 40), "the first row shows after a new open");
}

/// N5: Down on the last row scrolls it back into view after jobs above pushed it out, with
/// no change of the focus (a new offset of the scroll handle draws only with a notify).
#[gpui::test]
fn down_on_the_last_row_scrolls_it_back_into_view(cx: &mut TestAppContext) {
    let (_, model, view, cx) = common::app(cx, Route::Library, false);
    // No motion: with motion on (the Windows setting decides it in a test), a moved row is
    // drawn at its old place until the clock moves, and the clock of this test stands still.
    cx.update(|_, cx| {
        model.update(cx, |m, cx| m.update_config(|c| c.ui.motion = false, cx));
    });
    cx.run_until_parked();
    let done = forty_done_jobs();
    send_jobs(cx, &model, done.clone());
    keys(cx, "q");
    for _ in 0..39 {
        keys(cx, "down");
    }
    assert!(row_in_view(cx, 1), "the last row (job 1) shows");
    // 10 queued jobs join at the top: the open popup draws them with no other event, the
    // last row goes below the view, and keeps the focus.
    let popup = kept_popup(cx, &view);
    let draws = popup.read_with(cx, |p, _| p.popup_draws());
    let mut more: Vec<QueuedExport> = (101..=110).map(queued_job).collect();
    more.extend(done);
    send_jobs(cx, &model, more);
    assert!(
        popup.read_with(cx, |p, _| p.popup_draws()) > draws,
        "the open popup draws the jobs that join"
    );
    assert!(
        !row_in_view(cx, 1),
        "the new jobs pushed the last row out of view"
    );
    assert!(
        focused_name(cx).is_some_and(|name| name.starts_with("Clip 1,")),
        "the last row keeps the focus"
    );
    keys(cx, "down");
    assert!(row_in_view(cx, 1), "Down shows the focused last row");
}

/// N5: when the focused job goes, the focus goes to the first job, and it shows.
#[gpui::test]
fn the_focus_of_a_gone_job_goes_to_the_first_row_in_view(cx: &mut TestAppContext) {
    let (_, model, _, cx) = common::app(cx, Route::Library, false);
    let jobs = forty_done_jobs();
    send_jobs(cx, &model, jobs.clone());
    keys(cx, "q");
    for _ in 0..30 {
        keys(cx, "down");
    }
    assert!(row_in_view(cx, 10), "Down showed row 10");
    assert!(!row_in_view(cx, 40));
    send_jobs(
        cx,
        &model,
        jobs.into_iter().filter(|job| job.id != 10).collect(),
    );
    assert!(row_in_view(cx, 40), "the new focused row shows");
    assert!(
        focused_name(cx)
            .as_deref()
            .is_some_and(|name| name.starts_with("Clip 40")),
        "the first row has the focus"
    );
}

/// N6: the reply of a copy that comes after a close and a new open changes nothing.
#[gpui::test]
fn a_copy_reply_after_a_close_and_a_new_open_changes_nothing(cx: &mut TestAppContext) {
    let (mock, model, _, cx) = common::app(cx, Route::Library, false);
    send_jobs(cx, &model, vec![library_done_job(1, &mock)]);
    keys(cx, "q");
    // Ctrl+C starts the copy; the queue closes and opens again before its reply comes.
    cx.update(|window, cx| {
        window.dispatch_keystroke(Keystroke::parse("ctrl-c").expect("a key"), cx);
    });
    for _ in 0..2 {
        cx.update(|_, cx| model.update(cx, |m, cx| m.toggle_queue(cx)));
    }
    assert!(model.read_with(cx, |m, cx| m.popups(cx).queue));
    cx.run_until_parked();
    assert_eq!(mock.audit_log().copied_paths.len(), 1, "the copy ran");
    assert_eq!(
        find_nodes(cx, "Button", Some("Copied")).len(),
        0,
        "a reply of an earlier open shows no Copied"
    );
}

/// F11: Shift+O, Shift+R and Ctrl+Del act on a row, as in `Queue.svelte` lines 156 to 158.
#[gpui::test]
fn shift_o_shift_r_and_ctrl_delete_act_on_a_row(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (mock, model, _, cx) = common::app(cx, Route::Library, false);
    send_jobs(cx, &model, vec![done_job(1)]);
    keys(cx, "q");
    keys(cx, "shift-o");
    assert_eq!(
        mock.audit_log().opened_folders.last(),
        Some(&PathBuf::from(
            r"C:\Users\Sam\Videos\fn8\Valorant\Clip 1.mp4"
        )),
        "Shift+O opens the folder"
    );
    keys(cx, "escape");
    cx.update(|_, cx| {
        model.update(cx, |m, cx| {
            m.update_config(|c| c.ui.wait_for_game = true, cx)
        });
    });
    cx.run_until_parked();
    let clip = first_clip(&mock);
    let (path, duration) = (clip.meta.path.clone(), clip.meta.duration_ms);
    cx.update(|_, cx| {
        model
            .read(cx)
            .call(cx, move |app| {
                app.queue_export(ExportRequest {
                    clip_path: path,
                    edits: ClipEdits::new(duration),
                    target: ExportTarget::Fit20Mb,
                    copy_to_clipboard: false,
                    keyframe_copy: false,
                    output: ExportOutput::Save,
                })
            })
            .detach();
    });
    assert!(wait_until(cx, |cx| {
        model.read_with(cx, |m, cx| {
            m.jobs(cx)
                .iter()
                .any(|j| matches!(j.state, ExportState::Queued))
        })
    }));
    let first_id = model.read_with(cx, |m, cx| m.jobs(cx)[0].id);
    keys(cx, "q");
    keys(cx, "ctrl-delete");
    assert!(
        wait_until(cx, |cx| {
            model.read_with(cx, |m, cx| {
                m.jobs(cx)
                    .iter()
                    .any(|j| j.id == first_id && matches!(j.state, ExportState::Cancelled))
            })
        }),
        "Ctrl+Del cancels"
    );
    keys(cx, "shift-r");
    assert!(
        wait_until(cx, |cx| {
            model.read_with(cx, |m, cx| {
                m.jobs(cx).iter().any(|j| j.id > first_id)
                    && m.jobs(cx).iter().all(|j| j.id != first_id)
            })
        }),
        "Shift+R retries"
    );
}

// ---------- 10. Look checks on open queue (dark & light, 1280x800 & 2560x1440) ----------

/// Sample jobs covering every state for look checks and GPU pictures.
fn mixed_state_jobs() -> Vec<QueuedExport> {
    vec![
        make_job(
            1,
            r"C:\Users\Sam\Videos\fn8\Elden Ring\Malenia, finally.mp4",
            JobKind::Export,
            ExportOutput::Save,
            ExportTarget::Fit20Mb,
            false,
            ExportState::Running {
                done_ms: 18_600,
                total_ms: 30_000,
                step: None,
            },
        ),
        make_job(
            2,
            r"C:\Users\Sam\Videos\fn8\Counter-Strike 2\Ace on Mirage.mp4",
            JobKind::Export,
            ExportOutput::Save,
            ExportTarget::Fit20Mb,
            false,
            ExportState::Queued,
        ),
        make_job(
            3,
            r"C:\Users\Sam\Videos\fn8\Valorant\Clutch 1v3 on Ascent.mp4",
            JobKind::Export,
            ExportOutput::SaveAsNew,
            ExportTarget::Quality {
                quality: 80,
                max_height: None,
                max_fps: None,
            },
            false,
            ExportState::Queued,
        ),
        make_job(
            4,
            r"C:\Users\Sam\Videos\fn8\Overwatch 2\Widow 4k.mp4",
            JobKind::Export,
            ExportOutput::SaveAsNew,
            ExportTarget::Custom {
                limit_bytes: 100_000_000,
                max_height: None,
                max_fps: None,
            },
            false,
            ExportState::Done {
                clip: Box::new(sample_clip(
                    r"C:\Users\Sam\Videos\fn8\Overwatch 2\Widow 4k.mp4",
                    "Overwatch 2",
                    Some("Widow 4k"),
                    62_500_000,
                    Some(100_000_000),
                    false,
                )),
                copied: false,
            },
        ),
        make_job(
            5,
            r"C:\Users\Sam\Videos\fn8\Rocket League\Ceiling shot.mp4",
            JobKind::Export,
            ExportOutput::Save,
            ExportTarget::Fit20Mb,
            false,
            ExportState::Done {
                clip: Box::new(sample_clip(
                    r"C:\Users\Sam\Videos\fn8\Rocket League\Ceiling shot.mp4",
                    "Rocket League",
                    Some("Ceiling shot"),
                    16_900_000,
                    Some(20_000_000),
                    true,
                )),
                copied: false,
            },
        ),
        make_job(
            6,
            r"C:\Users\Sam\Videos\fn8\Valorant\Flick.mp4",
            JobKind::Export,
            ExportOutput::Save,
            ExportTarget::Fit20Mb,
            false,
            ExportState::Failed {
                error: "export error: encoder closed".into(),
            },
        ),
        make_job(
            7,
            r"C:\Users\Sam\Videos\fn8\Rocket League\Double save.mp4",
            JobKind::Export,
            ExportOutput::Save,
            ExportTarget::Fit50Mb,
            false,
            ExportState::Cancelled,
        ),
    ]
}

/// Sample subtitles jobs for step 1 (`Transcribing`) or step 2 (`Splitting`).
fn subtitles_step_jobs(step: JobStep) -> Vec<QueuedExport> {
    let (done_ms, kind, name) = match step {
        JobStep::Transcribing => (11_400, JobKind::Subtitles, "Flick"),
        JobStep::Splitting => (24_100, JobKind::SplitVoices, "Clutch 1v3 on Ascent"),
    };
    vec![
        make_job(
            1,
            &format!(r"C:\Users\Sam\Videos\fn8\Valorant\{name}.mp4"),
            kind,
            ExportOutput::Save,
            ExportTarget::Fit20Mb,
            false,
            ExportState::Running {
                done_ms,
                total_ms: 30_000,
                step: Some(SubtitlesStep {
                    step,
                    track: VoiceTrack::Discord,
                    done_ms,
                    total_ms: 30_000,
                }),
            },
        ),
        make_job(
            2,
            r"C:\Users\Sam\Videos\fn8\Rocket League\Ceiling shot.mp4",
            JobKind::AutoSubtitles,
            ExportOutput::Save,
            ExportTarget::Fit20Mb,
            false,
            ExportState::Queued,
        ),
        make_job(
            3,
            r"C:\Users\Sam\Videos\fn8\Valorant\Ace on Mirage.mp4",
            JobKind::AutoSubtitles,
            ExportOutput::Save,
            ExportTarget::Fit20Mb,
            false,
            ExportState::Transcribed {
                lines: 7,
                written: true,
                split: None,
            },
        ),
        make_job(
            4,
            r"C:\Users\Sam\Videos\fn8\Rocket League\Double save.mp4",
            JobKind::AutoSubtitles,
            ExportOutput::Save,
            ExportTarget::Fit20Mb,
            false,
            ExportState::Transcribed {
                lines: 0,
                written: false,
                split: None,
            },
        ),
        make_job(
            5,
            r"C:\Users\Sam\Videos\fn8\Elden Ring\Malenia, finally.mp4",
            JobKind::Subtitles,
            ExportOutput::Save,
            ExportTarget::Fit20Mb,
            false,
            ExportState::Failed {
                error: "speech error".into(),
            },
        ),
    ]
}

/// Sample jobs waiting for a game (`Wait for game` on).
fn waiting_jobs() -> Vec<QueuedExport> {
    vec![
        make_job(
            1,
            r"C:\Users\Sam\Videos\fn8\Elden Ring\Malenia, finally.mp4",
            JobKind::Export,
            ExportOutput::Save,
            ExportTarget::Fit20Mb,
            false,
            ExportState::Queued,
        ),
        make_job(
            2,
            r"C:\Users\Sam\Videos\fn8\Counter-Strike 2\Ace on Mirage.mp4",
            JobKind::Export,
            ExportOutput::Save,
            ExportTarget::Fit20Mb,
            false,
            ExportState::Queued,
        ),
        make_job(
            3,
            r"C:\Users\Sam\Videos\fn8\Valorant\Clutch 1v3 on Ascent.mp4",
            JobKind::Export,
            ExportOutput::SaveAsNew,
            ExportTarget::Quality {
                quality: 80,
                max_height: None,
                max_fps: None,
            },
            false,
            ExportState::Queued,
        ),
    ]
}

#[gpui::test]
fn open_queue_passes_look_checks_dark_and_light(cx: &mut TestAppContext) {
    common::init(cx);
    let mut all = Vec::new();
    let states: [(&str, Vec<QueuedExport>, bool); 4] = [
        ("empty", Vec::new(), false),
        ("mixed", mixed_state_jobs(), false),
        (
            "subtitles",
            subtitles_step_jobs(JobStep::Transcribing),
            false,
        ),
        ("waiting", waiting_jobs(), true),
    ];
    for dark in [true, false] {
        cx.update(|cx| {
            Theme::set(dark, cx);
        });
        for (width, height) in [(1280.0, 800.0), (2560.0, 1440.0)] {
            for (name, jobs, waiting) in &states {
                let mock = Arc::new(themed_mock(dark));
                let (_, model, _, window) = common::app_on(cx, mock, Route::Library, false);
                window.simulate_resize(size(px(width), px(height)));
                window.run_until_parked();
                if *waiting {
                    window.update(|_, cx| {
                        model.update(cx, |m, cx| {
                            m.update_config(|c| c.ui.wait_for_game = true, cx);
                        });
                    });
                    send_status(window, &model, Some(buffering_status(Some("Valorant"))));
                }
                send_jobs(window, &model, jobs.clone());
                keys(window, "q");
                window.executor().advance_clock(Duration::from_secs(1));
                window.run_until_parked();
                let a11y = tree(window);
                let (quads, underlines) = window.update(|window, _| {
                    window.refresh();
                    (window.painted_quads(), window.painted_underlines())
                });
                let theme_name = if dark { "dark" } else { "light" };
                for failure in shot::tree_failures(&a11y)
                    .into_iter()
                    .chain(shot::scene_failures(&quads, &underlines))
                {
                    all.push(format!("{name} {width}x{height} {theme_name}: {failure}"));
                }
                // Walk a few Tab stops inside the open queue on dark 1280x800.
                if dark && width < 2000.0 {
                    for _ in 0..8 {
                        keys(window, "tab");
                        for failure in shot::focus_failures(&tree(window)) {
                            all.push(format!("{name} tab: {failure}"));
                        }
                    }
                }
            }
        }
    }
    assert!(all.is_empty(), "{all:#?}");
}

// ---------- 11. GPU pictures in hidden windows (Acceptance 6) ----------

fn hidden_options(width: u32, height: u32) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds {
            origin: Point::default(),
            size: size(px(width as f32), px(height as f32)),
        })),
        show: false,
        titlebar: None,
        focus: false,
        ..Default::default()
    }
}

async fn settled_picture(
    window: AnyWindowHandle,
    cx: &mut AsyncApp,
) -> gpui::Result<(image::RgbaImage, Vec<gpui::Quad>, Vec<gpui::Underline>)> {
    let mut last: Option<Vec<Bounds<gpui::ScaledPixels>>> = None;
    for _ in 0..8 {
        cx.background_executor()
            .timer(Duration::from_millis(16))
            .await;
        let quads: Vec<_> = window.update(cx, |_, window, cx| {
            window.draw(cx).clear(cx);
            window
                .painted_quads()
                .iter()
                .map(|quad| quad.bounds)
                .collect()
        })?;
        if last.as_ref() == Some(&quads) {
            break;
        }
        last = Some(quads);
    }
    let (image, quads, underlines) = window.update(cx, |_, window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
        (
            window.render_to_image(),
            window.painted_quads(),
            window.painted_underlines(),
        )
    })?;
    Ok((image?, quads, underlines))
}

async fn shoot_queue_states(
    width: u32,
    height: u32,
    dark: bool,
    only_states: bool,
    start: Instant,
    cx: &mut AsyncApp,
) -> gpui::Result<Vec<String>> {
    let theme_name = if dark { "dark" } else { "light" };
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scratch/gpui");
    std::fs::create_dir_all(&out)?;
    cx.update(|cx| {
        Theme::set(dark, cx);
        cx.set_reduce_motion(true);
    });
    let mock = themed_mock(dark);
    let mut cfg = mock.read_config().expect("mock config");
    cfg.ui.motion = false;
    mock.write_config(&cfg).expect("write mock config");
    let backend = Arc::new(mock);
    let window: WindowHandle<AppView> = cx
        .update(|cx| {
            let model = cx.new(|cx| AppModel::new(quiet_app(backend), Startup::Quiet, cx));
            cx.open_window(hidden_options(width, height), move |window, cx| {
                cx.new(|cx| AppView::new(model, Route::Library, false, window, cx))
            })
        })
        .await?;
    let any: AnyWindowHandle = window.into();
    shell::size_hidden_windows(width, height);
    for _ in 0..100 {
        let ready = window.update(cx, |view, _, cx| view.model().read(cx).config(cx).is_some())?;
        if ready {
            break;
        }
        cx.background_executor()
            .timer(Duration::from_millis(30))
            .await;
    }

    let cases: Vec<(&str, Vec<QueuedExport>, bool)> = if only_states {
        vec![("queue-states", mixed_state_jobs(), false)]
    } else {
        vec![
            ("queue-empty", Vec::new(), false),
            ("queue-states", mixed_state_jobs(), false),
            (
                "queue-subtitles-transcribing",
                subtitles_step_jobs(JobStep::Transcribing),
                false,
            ),
            (
                "queue-subtitles-splitting",
                subtitles_step_jobs(JobStep::Splitting),
                false,
            ),
            ("queue-waiting", waiting_jobs(), true),
        ]
    };

    let mut failures = Vec::new();
    for (name, jobs, waiting) in cases {
        if start.elapsed() > Duration::from_secs(50) {
            failures.push(format!("{name}: GPU budget exceeded"));
            break;
        }
        window.update(cx, |view, _, cx| {
            view.model().update(cx, |model, cx| {
                model.update_config(|c| c.ui.wait_for_game = waiting, cx);
                let status = if waiting {
                    Some(buffering_status(Some("Valorant")))
                } else {
                    // A game records with the highlights on: the top bar shows its tag.
                    let mut status = buffering_status(Some("Valorant"));
                    status.highlights.state = fn8_types::highlight::DetectionState::Watching;
                    Some(status)
                };
                model.handle_event(AppEvent::Ui(UiEvent::Status { status }), cx);
                model.handle_event(AppEvent::Ui(UiEvent::Exports { jobs }), cx);
                if !model.popups(cx).queue {
                    model.toggle_queue(cx);
                }
            });
        })?;
        let (image, quads, underlines) = settled_picture(any, cx).await?;
        let file = format!("{name}-{width}x{height}-{theme_name}.png");
        image.save(out.join(&file))?;
        let found: Vec<String> =
            shot::hue_failures(image.as_raw(), image.width(), image.height(), &[])
                .into_iter()
                .chain(shot::picture_failures(image.as_raw()))
                .chain(shot::scene_failures(&quads, &underlines))
                .map(|failure| format!("{file}: {failure}"))
                .collect();
        println!("{file}: {} quads, {} failures", quads.len(), found.len());
        failures.extend(found);
    }
    any.update(cx, |_, window, _| window.remove_window())?;
    Ok(failures)
}

/// Hidden-window GPU pictures of all queue states (dark & light at 1280x800, plus 2560x1440 dark).
/// Run: `scripts/low.cmd cargo test -p fn8-app --test screens queue::gpu_queue_pictures -- --ignored --nocapture`
#[test]
#[ignore]
fn gpu_queue_pictures() {
    let failures = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let found = Arc::clone(&failures);
    let start = Instant::now();
    gpui_platform::application()
        .with_assets(fn8_app::icons::Assets)
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx: &mut App| {
            kit::init(cx);
            shell::init(cx);
            let names = cx.text_system().all_font_names();
            Theme::set_font(theme::pick_font(&names), cx);
            cx.spawn(async move |cx| {
                let mut all = Vec::new();
                for (width, height, dark, only_states) in [
                    (1280, 800, true, false),
                    (1280, 800, false, false),
                    (2560, 1440, true, true),
                ] {
                    match shoot_queue_states(width, height, dark, only_states, start, cx).await {
                        Ok(more) => all.extend(more),
                        Err(error) => all.push(format!("{width}x{height}: {error:#}")),
                    }
                }
                println!(
                    "gpu_queue_pictures: {:.1} s, {} failures",
                    start.elapsed().as_secs_f32(),
                    all.len()
                );
                found.lock().expect("failures").extend(all);
                cx.update(|cx| cx.quit());
            })
            .detach();
        });
    let failures = failures.lock().expect("failures");
    assert!(failures.is_empty(), "{failures:#?}");
}

// ---------- 12. Second round (WP-GP20): cache, shutter, height, slide, Tab stops, cover ----------

/// The height of the window of the test.
fn viewport_h(cx: &mut VisualTestContext) -> f32 {
    cx.update(|window, _| f32::from(window.viewport_size().height))
}

/// The queue popup that the shell keeps.
fn kept_popup(cx: &mut VisualTestContext, view: &Entity<AppView>) -> Entity<QueuePopup> {
    view.read_with(cx, |app, _| app.queue_popup().cloned())
        .expect("the queue popup")
}

/// O4: the queue popup is a cached view. A notify of a view inside the screen (each picture
/// of the player does this) draws the window again, but not the popup.
#[gpui::test]
fn a_notify_inside_the_screen_does_not_draw_the_queue_again(cx: &mut TestAppContext) {
    let (_, model, view, cx) = common::app(cx, Route::Library, false);
    send_jobs(cx, &model, vec![done_job(1), queued_job(2)]);
    keys(cx, "q");
    let popup = kept_popup(cx, &view);
    let screen = view
        .read_with(cx, |app, _| app.screen_view(ScreenId::Library).cloned())
        .expect("the Library");
    let (draws, frames) = (
        popup.read_with(cx, |p, _| p.popup_draws()),
        view.read_with(cx, |app, _| app.frames()),
    );
    for _ in 0..5 {
        cx.update(|_, cx| cx.notify(screen.entity_id()));
        cx.run_until_parked();
    }
    assert!(
        view.read_with(cx, |app, _| app.frames()) > frames,
        "the notifies drew the window"
    );
    assert_eq!(
        popup.read_with(cx, |p, _| p.popup_draws()),
        draws,
        "the popup did not draw again"
    );
}

/// O5: the open shutter grows to the full height of the popup also at the first open, and
/// after the list grew while the queue was closed.
#[gpui::test]
fn the_open_shutter_grows_to_the_full_height_also_at_the_first_open(cx: &mut TestAppContext) {
    let (_, model, view, cx) = common::app(cx, Route::Library, false);
    motion_on(cx);
    let shown_part = |cx: &mut VisualTestContext| {
        cx.executor().advance_clock(Duration::from_millis(60));
        draw(cx);
        let shutter = cx.debug_bounds("queue-shutter").expect("the shutter");
        let vh = viewport_h(cx);
        let full = kept_popup(cx, &view).read_with(cx, |p, _| p.height(vh));
        f32::from(shutter.size.height) / full
    };
    send_jobs(cx, &model, vec![done_job(1)]);
    keys(cx, "q");
    let first = shown_part(cx);
    assert!(
        first > 0.05 && first < 0.95,
        "the first open wipes: {first}"
    );
    keys(cx, "escape");
    settle(cx);
    send_jobs(cx, &model, (1..=10).map(done_job).collect());
    keys(cx, "q");
    let grown = shown_part(cx);
    assert!(
        (grown - first).abs() < 0.05,
        "the same part shows at the same time: {first} and {grown}"
    );
}

/// The height that the shell gives the cached popup is the height of its content: empty,
/// some rows, the `Waiting` info bar, and a list that scrolls.
#[gpui::test]
fn the_height_of_the_popup_is_the_height_of_its_content(cx: &mut TestAppContext) {
    let (_, model, view, cx) = common::app(cx, Route::Library, false);
    let check = |cx: &mut VisualTestContext, case: &str| {
        draw(cx);
        let drawn = f32::from(
            cx.debug_bounds("queue-popup")
                .expect("the popup")
                .size
                .height,
        );
        let vh = viewport_h(cx);
        let height = kept_popup(cx, &view).read_with(cx, |p, _| p.height(vh));
        assert!(
            (drawn - height).abs() < 0.5,
            "{case}: {drawn} drawn, {height}"
        );
    };
    keys(cx, "q");
    check(cx, "empty");
    send_jobs(cx, &model, vec![done_job(1), done_job(2), done_job(3)]);
    check(cx, "3 rows");
    send_jobs(cx, &model, forty_done_jobs());
    check(cx, "40 rows");
    cx.update(|_, cx| {
        model.update(cx, |m, cx| {
            m.update_config(|c| c.ui.wait_for_game = true, cx)
        });
    });
    send_status(cx, &model, Some(buffering_status(Some("Valorant"))));
    send_jobs(cx, &model, vec![queued_job(7)]);
    assert_eq!(find_nodes(cx, "Status", Some("Waiting")).len(), 1);
    check(cx, "Waiting");
}

/// Fable WP-GP13F finding 5: a row slides from its old place on the screen also when the
/// list stops to scroll (a leaving row ends, and the rest fits).
#[gpui::test]
fn a_row_slides_from_its_place_when_the_list_stops_to_scroll(cx: &mut TestAppContext) {
    let (_, model, view, cx) = common::app(cx, Route::Library, false);
    motion_on(cx);
    send_jobs(cx, &model, forty_done_jobs());
    keys(cx, "q");
    let vh = viewport_h(cx);
    let full = kept_popup(cx, &view).read_with(cx, |p, _| p.height(vh));
    // The head (36 px) and the frame (2 px): `count` rows scroll, 1 row less fits.
    let count = ((full - 38.0) / 32.0).floor() as u64 + 1;
    keys(cx, "escape");
    settle(cx);
    send_jobs(cx, &model, (1..=count).map(done_job).collect());
    keys(cx, "q");
    settle(cx);
    let before = row_bounds(cx, 1).expect("row 1");
    // The top row goes: its exit runs, then the list fits and the rows slide.
    send_jobs(cx, &model, (1..count).map(done_job).collect());
    draw(cx);
    cx.executor()
        .advance_clock(Duration::from_millis(u64::from(quick_duration_ms(
            MotionToken::Exit,
        ))));
    cx.run_until_parked();
    draw(cx);
    let start = row_bounds(cx, 1).expect("row 1");
    assert!(
        (f32::from(start.top()) - f32::from(before.top())).abs() < 0.5,
        "the slide starts at the old place: {:?} then {:?}",
        before.top(),
        start.top()
    );
    settle(cx);
    assert_ne!(
        row_bounds(cx, 1).expect("row 1").top(),
        before.top(),
        "the row slid"
    );
}

/// `Retry` and `Cancel` of a row are no Tab stop (`tabindex="-1"`): the list is 1 Tab stop.
#[gpui::test]
fn retry_and_cancel_of_a_row_are_no_tab_stop(cx: &mut TestAppContext) {
    let (_, model, _, cx) = common::app(cx, Route::Library, false);
    let failed = make_job(
        3,
        r"C:\Users\Sam\Videos\fn8\Valorant\Clip 3.mp4",
        JobKind::Export,
        ExportOutput::Save,
        ExportTarget::Fit20Mb,
        false,
        ExportState::Cancelled,
    );
    send_jobs(cx, &model, vec![queued_job(1), failed]);
    keys(cx, "q");
    assert!(focused_name(cx).is_some_and(|name| name.starts_with("Clip 1")));
    for _ in 0..3 {
        keys(cx, "tab");
        let name = focused_name(cx).unwrap_or_default();
        assert!(
            name != "Retry" && !name.starts_with("Cancel "),
            "Tab reached {name}"
        );
    }
    keys(cx, "escape q down");
    assert!(focused_name(cx).is_some_and(|name| name.starts_with("Clip 3")));
    keys(cx, "tab");
    assert_ne!(focused_name(cx).as_deref(), Some("Retry"));
}

/// Fable WP-GP13F finding 4: a leaving row moves 8 px to the right as a whole
/// (`motion.ts` line 135), not only its content.
#[gpui::test]
fn a_leaving_row_moves_8_px_to_the_right(cx: &mut TestAppContext) {
    let (_, model, _, cx) = common::app(cx, Route::Library, false);
    motion_on(cx);
    send_jobs(cx, &model, vec![done_job(1), done_job(2)]);
    keys(cx, "q");
    settle(cx);
    let before = row_bounds(cx, 1).expect("row 1");
    send_jobs(cx, &model, vec![done_job(2)]);
    cx.executor().advance_clock(Duration::from_millis(50));
    draw(cx);
    let during = row_bounds(cx, 1).expect("the leaving row");
    assert!(
        during.left() > before.left() + px(1.0) && during.left() < before.left() + px(8.5),
        "{:?} then {:?}",
        before.left(),
        during.left()
    );
    assert_eq!(
        during.size.width, before.size.width,
        "the row moves, it does not shrink"
    );
}

/// While the close motion runs, the controls keep their look and a cover takes the pointer:
/// a click on `Wait for game` changes nothing.
#[gpui::test]
fn a_click_during_the_close_motion_changes_nothing(cx: &mut TestAppContext) {
    let (mock, model, _, cx) = common::app(cx, Route::Library, false);
    // The config first: the shell sets the motion again at each change of the config, from
    // `ui.motion` and the setting of Windows.
    cx.update(|_, cx| {
        model.update(cx, |m, cx| {
            m.update_config(|c| c.ui.wait_for_game = false, cx)
        });
    });
    cx.run_until_parked();
    motion_on(cx);
    send_jobs(cx, &model, vec![queued_job(1)]);
    keys(cx, "q");
    settle(cx);
    keys(cx, "q");
    assert!(tree(cx).contains("\"QUEUE\""), "the close motion runs");
    click(cx, "queue-wait");
    assert!(!mock.read_config().expect("config").ui.wait_for_game);
}

/// N6 (`Retry`): the reply of a retry that comes after a close and a new open changes
/// nothing: the focus stays on the first row.
#[gpui::test]
fn a_retry_reply_after_a_close_and_a_new_open_changes_nothing(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (mock, model, _, cx) = common::app(cx, Route::Library, false);
    cx.update(|_, cx| {
        model.update(cx, |m, cx| {
            m.update_config(|c| c.ui.wait_for_game = true, cx)
        });
    });
    cx.run_until_parked();
    let clips = mock
        .list_clips(&fn8_ui::ClipFilter::default())
        .expect("sample clips");
    for clip in clips.iter().take(2) {
        let (path, duration) = (clip.meta.path.clone(), clip.meta.duration_ms);
        let task = cx.update(|_, cx| {
            model.read(cx).call(cx, move |app| {
                app.queue_export(ExportRequest {
                    clip_path: path,
                    edits: ClipEdits::new(duration),
                    target: ExportTarget::Fit20Mb,
                    copy_to_clipboard: false,
                    keyframe_copy: false,
                    output: ExportOutput::Save,
                })
            })
        });
        task.detach();
        cx.run_until_parked();
    }
    assert!(wait_until(cx, |cx| {
        model.read_with(cx, |m, cx| m.jobs(cx).len() == 2)
    }));
    let (first, second) =
        model.read_with(cx, |m, cx| (m.jobs(cx)[0].clone(), m.jobs(cx)[1].clone()));
    let cancel = second.id;
    cx.update(|_, cx| {
        model
            .read(cx)
            .call(cx, move |app| app.cancel_export_job(cancel))
    })
    .detach();
    assert!(wait_until(cx, |cx| {
        model.read_with(cx, |m, cx| {
            m.jobs(cx)
                .iter()
                .any(|j| j.id == cancel && matches!(j.state, ExportState::Cancelled))
        })
    }));
    let first_name = model.read_with(cx, |m, cx| m.queue_names(cx).job_name(&first.clip_path));
    keys(cx, "q down");
    // R starts the retry (its call waits for the executor); the queue closes and opens again
    // before its reply comes.
    cx.update(|window, cx| {
        window.dispatch_keystroke(Keystroke::parse("r").expect("a key"), cx);
    });
    for _ in 0..2 {
        cx.update(|_, cx| model.update(cx, |m, cx| m.toggle_queue(cx)));
    }
    assert!(wait_until(cx, |cx| {
        model.read_with(cx, |m, cx| m.jobs(cx).iter().any(|j| j.id > cancel))
    }));
    assert!(model.read_with(cx, |m, cx| m.popups(cx).queue));
    let focused = focused_name(cx).unwrap_or_default();
    assert!(
        focused.starts_with(first_name.as_ref()),
        "the focus stays on the first row: {focused}"
    );
}
