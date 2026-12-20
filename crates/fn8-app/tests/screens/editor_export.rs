//! The tests of the editor: the tab `Export`, `Keep` and `Copy` (WP-GP7). Each test opens the
//! editor on a clip of the mock (`common::editor_app`, `MockBackend::add_listed_clip`) and
//! gives the orders of the keys through the shared state (`EditorState::order`), as the keys of
//! WP-GP6 do. The rules come from `fn8_view::versions` and `fn8_view::format`.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use fn8_app::model::AppModel;
use fn8_app::screens::editor::panel::{self, Kind, PanelPart};
use fn8_app::screens::editor::save::{SavePart, copy_title};
use fn8_app::screens::editor::{EditorOrder, EditorState, EditorView};
use fn8_app::shell::{AppView, Route, ScreenId};
use fn8_types::config::BufferMode;
use fn8_types::edit::{ClipEdits, Speed};
use fn8_ui::types::{
    ClipCopy, ExportOutput, ExportPredictionRequest, ExportRequest, ExportState, ExportTarget,
    QueuedExport,
};
use fn8_ui::{AppEvent, Backend, ExportTask, MockBackend, UiEvent};
use fn8_view::edits::{set_handles, set_speed};
use fn8_view::versions::{Copies, SaveState, copies_for};
use gpui::{
    AppContext as _, Entity, Focusable as _, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent,
    PlatformInput, TestAppContext, VisualTestContext, px, size,
};

use crate::common;

/// The window of the editor on `path` of `mock`, tall enough for each part of the stacked
/// layout of the base.
fn editor_on<'a>(
    cx: &'a mut TestAppContext,
    mock: Arc<MockBackend>,
    path: &Path,
) -> (
    Arc<MockBackend>,
    Entity<AppModel>,
    Entity<AppView>,
    Entity<EditorState>,
    &'a mut VisualTestContext,
) {
    let (mock, model, view, cx) = common::app_on(
        cx,
        mock,
        Route::Editor {
            path: path.to_path_buf(),
        },
        false,
    );
    cx.simulate_resize(size(px(1280.0), px(1600.0)));
    cx.run_until_parked();
    let state = common::editor_state(cx, &view);
    (mock, model, view, state, cx)
}

/// The path of the sample clip whose file name starts with `name`.
fn clip_path(mock: &MockBackend, name: &str) -> PathBuf {
    mock.list_clips(&fn8_ui::ClipFilter::default())
        .expect("the mock clips")
        .into_iter()
        .map(|clip| clip.meta.path)
        .find(|path| {
            path.file_name()
                .is_some_and(|file| file.to_string_lossy().starts_with(name))
        })
        .expect("a sample clip")
}

/// The first sample clip: Valorant, 30 s, 18.4 of 20 MB.
const FIRST: &str = "Valorant 2026-12-04 21-30-33";
/// A sample clip over its limit: Counter-Strike 2, 30 s, 21.3 of 20 MB.
const OVER: &str = "Counter-Strike 2 2026-12-04 20-47-33";

/// The export panel of the editor of `view`.
fn panel_of(cx: &mut VisualTestContext, view: &Entity<AppView>) -> Entity<PanelPart> {
    view.read_with(cx, |view, _| view.screen_view(ScreenId::Editor).cloned())
        .expect("the editor")
        .downcast::<EditorView>()
        .expect("an editor view")
        .read_with(cx, |editor, _| editor.parts().panel.clone())
        .downcast::<PanelPart>()
        .expect("the export panel")
}

/// Commit a trim to `start`..`end` ms as a drag does (the key `handles`).
fn trim(cx: &mut VisualTestContext, state: &Entity<EditorState>, start: f64, end: f64) {
    cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            let next = set_handles(state.edits().expect("the edits"), start, end);
            state.commit(next, Some("handles"), cx);
        })
    });
}

/// Give the order of a key of the editor.
fn order(cx: &mut VisualTestContext, state: &Entity<EditorState>, order: EditorOrder) {
    cx.update(|_, cx| state.update(cx, |state, cx| state.order(order, cx)));
    cx.run_until_parked();
}

/// The jobs of the export queue.
fn jobs(cx: &mut VisualTestContext, model: &Entity<AppModel>) -> Vec<QueuedExport> {
    model.read_with(cx, |model, cx| model.jobs(cx).to_vec())
}

/// The text of the open snackbar.
fn snack(cx: &mut VisualTestContext, model: &Entity<AppModel>) -> Option<String> {
    model.read_with(cx, |model, cx| model.snack(cx).map(|s| s.text.to_string()))
}

/// The state of `Save` now.
fn save_state(
    cx: &mut VisualTestContext,
    model: &Entity<AppModel>,
    state: &Entity<EditorState>,
) -> SaveState {
    let jobs = jobs(cx, model);
    state
        .read_with(cx, |state, _| panel::main_state(state, &jobs))
        .expect("the state of Save")
        .state
}

/// Store the edits that wait for their store now.
fn flush(cx: &mut VisualTestContext, state: &Entity<EditorState>) {
    let task = cx.update(|_, cx| state.update(cx, |state, cx| state.flush(cx)));
    cx.update(|_, cx| cx.background_spawn(task).detach());
    cx.run_until_parked();
}

/// Send a list of the queue to the model, as the queue does.
fn send_jobs(cx: &mut VisualTestContext, model: &Entity<AppModel>, jobs: Vec<QueuedExport>) {
    cx.update(|_, cx| {
        model.update(cx, |model, cx| {
            model.handle_event(AppEvent::Ui(UiEvent::Exports { jobs }), cx)
        })
    });
    cx.run_until_parked();
}

/// The number of the last frame that the window drew.
fn frame_number(cx: &mut VisualTestContext) -> u64 {
    let json = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("an accessibility tree");
    let tree: serde_json::Value = serde_json::from_str(&json).expect("JSON");
    tree["frame"]["frame_number"]
        .as_u64()
        .expect("a frame number")
}

/// The prediction that the backend gives for `edits` of `path` to `target`.
fn predicted(
    mock: &MockBackend,
    path: &Path,
    edits: &ClipEdits,
    target: ExportTarget,
) -> fn8_ui::types::ExportPrediction {
    let clip = mock
        .list_clips(&fn8_ui::ClipFilter::default())
        .expect("the mock clips")
        .into_iter()
        .find(|clip| clip.meta.path == path)
        .expect("the clip")
        .meta;
    let config = mock.read_config().expect("the config");
    mock.predict_export(&ExportPredictionRequest {
        source_width: clip.width,
        source_height: clip.height,
        source_fps: clip.fps,
        source_bytes: clip.bytes,
        source_duration_ms: clip.duration_ms,
        edits: edits.clone(),
        target,
        audio_bitrate: config.clip_encode().audio_bitrate,
        keyframe_copy: false,
    })
    .expect("a prediction")
}

/// The part `Keep` and `Copy` of the editor of `view`.
fn save_part_of(cx: &mut VisualTestContext, view: &Entity<AppView>) -> Entity<SavePart> {
    view.read_with(cx, |view, _| view.screen_view(ScreenId::Editor).cloned())
        .expect("the editor")
        .downcast::<EditorView>()
        .expect("an editor view")
        .read_with(cx, |editor, _| editor.parts().save.clone())
        .downcast::<SavePart>()
        .expect("the part Keep and Copy")
}

/// Open `route` as a click or a key of the user does.
fn navigate(cx: &mut VisualTestContext, view: &Entity<AppView>, route: Route) {
    cx.update(|window, cx| view.update(cx, |app, cx| app.navigate(route, window, cx)));
    cx.run_until_parked();
}

/// What `copy_clip` of the backend gives for `path` and `target` now.
fn backend_copy(
    cx: &mut VisualTestContext,
    model: &Entity<AppModel>,
    path: &Path,
    target: ExportTarget,
) -> ClipCopy {
    let path = path.to_path_buf();
    let task = model.read_with(cx, |m, cx| {
        m.call(cx, move |app| app.copy_clip(&path, Some(target)))
    });
    let out = Rc::new(RefCell::new(None));
    let put = Rc::clone(&out);
    cx.update(|_, cx| {
        cx.spawn(async move |_| *put.borrow_mut() = Some(task.await))
            .detach();
    });
    cx.run_until_parked();
    out.take().expect("a reply").expect("a copy")
}

/// Give the clip at `path` of `mock` an edited version of its first 20 s.
fn edited_version(mock: &MockBackend, path: &Path) {
    let duration = mock.clip(path).expect("the clip").meta.duration_ms;
    let mut edits = ClipEdits::new(duration);
    edits.end_ms = 20_000;
    mock.set_clip_edits(path, Some(&edits)).expect("edits");
    let task = ExportTask {
        request: ExportRequest {
            clip_path: path.to_path_buf(),
            edits,
            target: ExportTarget::Fit20Mb,
            copy_to_clipboard: false,
            keyframe_copy: false,
            output: ExportOutput::Save,
        },
        settings: mock.read_config().expect("the config"),
    };
    mock.run_export(&task, &|_| {}, &std::sync::atomic::AtomicBool::new(false))
        .expect("an edited version");
}

/// A click of the user at `at` that runs in the current update, with no wait for the replies
/// of the calls that it starts.
fn press(window: &mut gpui::Window, cx: &mut gpui::App, at: gpui::Point<gpui::Pixels>) {
    window.dispatch_event(
        PlatformInput::MouseDown(MouseDownEvent {
            button: MouseButton::Left,
            position: at,
            modifiers: Modifiers::none(),
            click_count: 1,
            first_mouse: false,
        }),
        cx,
    );
    window.dispatch_event(
        PlatformInput::MouseUp(MouseUpEvent {
            button: MouseButton::Left,
            position: at,
            modifiers: Modifiers::none(),
            click_count: 1,
        }),
        cx,
    );
}

/// The accessibility tree while the pointer rests on the element `selector`: its tooltip
/// shows. The pointer then leaves.
fn hover_tip(cx: &mut VisualTestContext, selector: &'static str) -> String {
    let at = common::center(cx, selector);
    cx.simulate_mouse_move(at, None, gpui::Modifiers::none());
    cx.executor().advance_clock(Duration::from_secs(1));
    let tree = common::tree(cx);
    cx.simulate_mouse_move(gpui::point(px(1.0), px(1.0)), None, gpui::Modifiers::none());
    cx.run_until_parked();
    tree
}

#[gpui::test]
fn the_screen_opens(cx: &mut TestAppContext) {
    let (_, _, _, cx) = common::app(
        cx,
        fn8_app::shell::Route::Editor {
            path: "C:/Users/Sam/Videos/fn8/Valorant.mp4".into(),
        },
        false,
    );
    assert!(common::tree(cx).contains("\"EDITOR\""));
}

#[gpui::test]
fn the_panel_shows_each_target_with_its_predicted_size(cx: &mut TestAppContext) {
    let mock = Arc::new(MockBackend::new());
    let path = clip_path(&mock, FIRST);
    let (mock, _, view, state, cx) = editor_on(cx, mock, &path);
    let tree = common::tree(cx);
    for kind in Kind::ALL {
        assert!(tree.contains(&format!("\"{}\"", kind.name())), "{kind:?}");
    }
    for kind in Kind::ALL {
        assert_eq!(
            common::count_nodes(cx, "RadioButton", Some(kind.name())),
            1,
            "{kind:?}"
        );
    }
    assert_eq!(
        common::count_nodes(cx, "RadioGroup", Some("Export target")),
        1
    );
    // The first target of a clip with no export: the Fit target of its limit (spec 16.4).
    assert_eq!(
        state.read_with(cx, |s, _| s.target().copied()),
        Some(ExportTarget::Fit20Mb)
    );
    let edits = state.read_with(cx, |s, _| s.edits().cloned().expect("the edits"));
    let fit = predicted(&mock, &path, &edits, ExportTarget::Fit20Mb);
    let source = predicted(&mock, &path, &edits, ExportTarget::Original);
    let panel = panel_of(cx, &view);
    let shown = panel.read_with(cx, |panel, _| panel.predicted_bytes());
    assert_eq!(shown[0], Some(source.predicted_bytes));
    assert_eq!(shown[1], Some(fit.predicted_bytes));
    // The badge of each target: the text of `fn8_view::format`; Custom shows none until it is
    // selected.
    let badge = fn8_view::format::size_badge(fit.predicted_bytes, 20_000_000);
    assert!(tree.contains(&badge.text), "{}", badge.text);
    assert!(!tree.contains("target-size-3"));
    // The prediction of the selected target goes to the state for `Copy`.
    assert_eq!(
        state.read_with(cx, |s, _| s.versions().prediction),
        Some(fit)
    );
    // The size meter: the figure and the limit, the format line.
    assert!(tree.contains("PREDICTED"));
    assert!(tree.contains(&format!(
        "\"{}\"",
        fn8_view::format::mb(fit.predicted_bytes)
    )));
    assert!(tree.contains("\"/20 MB\""));
}

#[gpui::test]
fn the_keys_1_to_4_a_click_and_the_arrows_select_a_target(cx: &mut TestAppContext) {
    let mock = Arc::new(MockBackend::new());
    let path = clip_path(&mock, FIRST);
    let (_, _, _, state, cx) = editor_on(cx, mock, &path);
    let target = |cx: &mut VisualTestContext| state.read_with(cx, |s, _| s.target().copied());
    order(cx, &state, EditorOrder::Target(2));
    assert_eq!(target(cx), Some(ExportTarget::Fit50Mb));
    order(cx, &state, EditorOrder::Target(0));
    assert_eq!(target(cx), Some(ExportTarget::Original));
    order(cx, &state, EditorOrder::Target(3));
    assert!(matches!(
        target(cx),
        Some(ExportTarget::Custom {
            limit_bytes: 20_000_000,
            ..
        })
    ));
    common::click(cx, "target-1");
    assert_eq!(target(cx), Some(ExportTarget::Fit20Mb));
    // The group is 1 Tab stop: the arrows move the selection and the focus.
    common::keys(cx, "down");
    assert_eq!(target(cx), Some(ExportTarget::Fit50Mb));
    assert_eq!(common::focused_name(cx).as_deref(), Some("Fit 50 MB"));
    common::keys(cx, "up up");
    assert_eq!(target(cx), Some(ExportTarget::Original));
    assert_eq!(common::focused_name(cx).as_deref(), Some("Source"));
}

#[gpui::test]
fn save_adds_1_job_that_does_not_copy(cx: &mut TestAppContext) {
    let mock = Arc::new(MockBackend::new());
    let path = clip_path(&mock, FIRST);
    let (_, model, _, state, cx) = editor_on(cx, mock, &path);
    trim(cx, &state, 2000.0, 20_000.0);
    cx.run_until_parked();
    assert_eq!(save_state(cx, &model, &state), SaveState::Save);
    common::click(cx, "save");
    let all = jobs(cx, &model);
    assert_eq!(all.len(), 1, "{all:?}");
    assert_eq!(all[0].output, ExportOutput::Save);
    assert_eq!(all[0].target, ExportTarget::Fit20Mb);
    assert_eq!(
        save_state(cx, &model, &state),
        SaveState::Queued,
        "the job of exactly these edits waits"
    );
    let tree = common::tree(cx);
    assert!(tree.contains("Save: queued"), "the name of the main button");
    // Ctrl+S again with the same edits adds nothing.
    order(cx, &state, EditorOrder::Save);
    assert_eq!(jobs(cx, &model).len(), 1);
    // `Save` does not copy (spec section 16.4): its job has no copy, so a copy of these edits
    // to the same target needs a job of its own (`pending_save` takes only a job with a copy).
    let target = state
        .read_with(cx, |s, _| s.target().copied())
        .expect("a target");
    match backend_copy(cx, &model, &path, target) {
        ClipCopy::Queued { id } => assert_ne!(id, all[0].id, "the Save has no copy"),
        other => panic!("a Save with a copy, not {other:?}"),
    }
    // A new edit gives `Save` again (rule 2).
    trim(cx, &state, 3000.0, 20_000.0);
    cx.run_until_parked();
    assert_eq!(save_state(cx, &model, &state), SaveState::Save);
}

#[gpui::test]
fn ctrl_c_on_unsaved_edits_queues_1_save_with_a_copy(cx: &mut TestAppContext) {
    let mock = Arc::new(MockBackend::new());
    let path = clip_path(&mock, FIRST);
    let (mock, model, _, state, cx) = editor_on(cx, mock, &path);
    trim(cx, &state, 2000.0, 20_000.0);
    cx.run_until_parked();
    assert_eq!(copies_for(save_state(cx, &model, &state)), Copies::Save);
    assert!(hover_tip(cx, "copy").contains(copy_title(Copies::Save)));
    order(cx, &state, EditorOrder::Copy);
    let all = jobs(cx, &model);
    assert_eq!(all.len(), 1, "{all:?}");
    assert_eq!(all[0].output, ExportOutput::Save);
    assert!(
        mock.audit_log().copied_paths.is_empty(),
        "no copy before the job"
    );
    assert_eq!(snack(cx, &model).as_deref(), Some("Copy queued"));
    let action = model.read_with(cx, |m, cx| {
        m.snack(cx)
            .and_then(|s| s.action.as_ref())
            .map(|a| a.label.to_string())
    });
    assert_eq!(action.as_deref(), Some("Cancel"));
    assert!(common::tree(cx).contains("Copy: waits for the Save, queued"));
    // Ctrl+C while the copy waits adds no second job.
    order(cx, &state, EditorOrder::Copy);
    assert_eq!(jobs(cx, &model).len(), 1);
    // The job of Ctrl+C has the copy: a copy of these edits to the same target waits for it
    // and adds no job (`pending_save` takes only a job with a copy).
    let target = state
        .read_with(cx, |s, _| s.target().copied())
        .expect("a target");
    match backend_copy(cx, &model, &path, target) {
        ClipCopy::Queued { id } => assert_eq!(id, all[0].id, "the job of Ctrl+C copies"),
        other => panic!("the Save with a copy, not {other:?}"),
    }
    assert_eq!(jobs(cx, &model).len(), 1);
    // The job ends with its copy: `Copied`, and the button copies the edited version.
    let mut done = all[0].clone();
    let card = mock.clip(&path).expect("the card");
    done.state = ExportState::Done {
        clip: Box::new(card),
        copied: true,
    };
    send_jobs(cx, &model, vec![done]);
    assert_eq!(snack(cx, &model).as_deref(), Some("Copied"));
    assert_eq!(state.read_with(cx, |s, _| s.versions().copy_wait), None);
}

#[gpui::test]
fn copy_waits_for_a_save_that_runs_and_shows_a_failure_with_retry(cx: &mut TestAppContext) {
    let mock = Arc::new(MockBackend::new());
    let path = clip_path(&mock, FIRST);
    let (_, model, _, state, cx) = editor_on(cx, mock, &path);
    trim(cx, &state, 2000.0, 20_000.0);
    cx.run_until_parked();
    common::click(cx, "save");
    let mut job = jobs(cx, &model).remove(0);
    job.state = ExportState::Running {
        done_ms: 9000,
        total_ms: 18_000,
        step: None,
    };
    send_jobs(cx, &model, vec![job.clone()]);
    assert_eq!(save_state(cx, &model, &state), SaveState::Running);
    assert!(common::tree(cx).contains("Save: running, 50%"));
    // Copy during the Save of these edits: no second job, the window copies at its end.
    order(cx, &state, EditorOrder::Copy);
    assert_eq!(jobs(cx, &model).len(), 1);
    assert_eq!(
        state.read_with(cx, |s, _| s.versions().copy_wait.map(|w| (w.id, w.window))),
        Some((job.id, true))
    );
    assert!(common::tree(cx).contains("Copy: waits for the Save, 50%"));
    job.state = ExportState::Failed {
        error: "disk full: no room".into(),
    };
    send_jobs(cx, &model, vec![job]);
    assert_eq!(snack(cx, &model).as_deref(), Some("Disk full"));
    let action = model.read_with(cx, |m, cx| {
        m.snack(cx)
            .and_then(|s| s.action.as_ref())
            .map(|a| a.label.to_string())
    });
    assert_eq!(action.as_deref(), Some("Retry"));
    assert_eq!(state.read_with(cx, |s, _| s.versions().copy_wait), None);
}

#[gpui::test]
fn the_window_copies_a_save_with_no_copy_of_its_own_at_its_end(cx: &mut TestAppContext) {
    let mock = Arc::new(MockBackend::new());
    let path = clip_path(&mock, FIRST);
    let (mock, model, _, state, cx) = editor_on(cx, mock, &path);
    trim(cx, &state, 2000.0, 20_000.0);
    cx.run_until_parked();
    order(cx, &state, EditorOrder::Save);
    order(cx, &state, EditorOrder::Copy);
    let mut job = jobs(cx, &model).remove(0);
    job.state = ExportState::Done {
        clip: Box::new(mock.clip(&path).expect("the card")),
        copied: false,
    };
    send_jobs(cx, &model, vec![job]);
    assert_eq!(mock.clipboard(), Some(vec![path]), "the window copied");
    assert_eq!(snack(cx, &model).as_deref(), Some("Copied"));
}

#[gpui::test]
fn the_panel_shows_the_first_info_bar_that_applies(cx: &mut TestAppContext) {
    let mock = Arc::new(MockBackend::new());
    let path = clip_path(&mock, FIRST);
    let (_, _, _, state, cx) = editor_on(cx, mock, &path);
    // Fit 20 MB of a clip of 18.4 MB that the encode would not change: `Already fits`.
    let fits = state.read_with(cx, |s, _| s.versions().already_fits);
    assert!(fits, "the clip already fits 20 MB");
    let tree = common::tree(cx);
    assert!(tree.contains("\"Already fits\""));
    assert!(tree.contains("This clip already fits 20 MB, so Copy is enough."));
    // Source: the mock records Valorant, so `Game running`.
    order(cx, &state, EditorOrder::Target(0));
    let tree = common::tree(cx);
    assert!(!tree.contains("\"Already fits\""));
    assert!(tree.contains("\"Game running\""));
    assert!(tree.contains(panel::TIP_GAME_RUNNING));
}

#[gpui::test]
fn a_clip_that_fits_is_copied_with_no_job(cx: &mut TestAppContext) {
    let mock = Arc::new(MockBackend::new());
    let path = clip_path(&mock, FIRST);
    let (mock, model, _, state, cx) = editor_on(cx, mock, &path);
    order(cx, &state, EditorOrder::Target(0));
    assert_eq!(save_state(cx, &model, &state), SaveState::Nothing);
    assert!(hover_tip(cx, "copy").contains(copy_title(Copies::Original)));
    order(cx, &state, EditorOrder::Copy);
    assert!(jobs(cx, &model).is_empty(), "no job");
    assert_eq!(mock.clipboard(), Some(vec![path]));
    assert_eq!(snack(cx, &model).as_deref(), Some("Copied"));
}

#[gpui::test]
fn a_copy_of_a_clip_over_its_limit_offers_fit(cx: &mut TestAppContext) {
    let mock = Arc::new(MockBackend::new());
    let path = clip_path(&mock, OVER);
    let (_, model, _, state, cx) = editor_on(cx, mock, &path);
    order(cx, &state, EditorOrder::Target(0));
    // Source is over the limit of the clip: the cross, the amount and the help glyph.
    let tree = common::tree(cx);
    assert!(
        tree.contains("Help: Over the limit"),
        "the help of the size"
    );
    assert!(tree.contains("\"+1.3 MB\""), "the amount over the limit");
    order(cx, &state, EditorOrder::Copy);
    assert_eq!(snack(cx, &model).as_deref(), Some("Over 20 MB"));
    let run = model.read_with(cx, |m, cx| {
        m.snack(cx)
            .and_then(|s| s.action.as_ref())
            .map(|a| (a.label.to_string(), a.primary, a.run.clone()))
    });
    let (label, primary, run) = run.expect("the button Fit");
    assert_eq!((label.as_str(), primary), ("Fit", true));
    cx.update(|window, cx| run(window, cx));
    cx.run_until_parked();
    assert_eq!(
        state.read_with(cx, |s, _| s.target().copied()),
        Some(ExportTarget::Fit20Mb)
    );
}

#[gpui::test]
fn each_call_comes_after_the_stored_edits(cx: &mut TestAppContext) {
    let mock = Arc::new(MockBackend::new());
    let path = clip_path(&mock, FIRST);
    let (mock, model, _, state, cx) = editor_on(cx, mock, &path);
    // Stored edits with a trim, then an undo that waits for its store.
    trim(cx, &state, 2000.0, 20_000.0);
    flush(cx, &state);
    assert!(mock.clip_edits(&path).expect("edits").is_some());
    cx.update(|_, cx| state.update(cx, |s, cx| s.undo(cx)));
    order(cx, &state, EditorOrder::Target(0));
    assert_eq!(save_state(cx, &model, &state), SaveState::Nothing);
    // Copy stores the undo first: `copy_clip` sees no edits and copies at once. With the old
    // stored trim, it would add a Save job.
    order(cx, &state, EditorOrder::Copy);
    assert_eq!(mock.clip_edits(&path).expect("edits"), None);
    assert!(jobs(cx, &model).is_empty(), "{:?}", jobs(cx, &model));
    assert_eq!(mock.clipboard(), Some(vec![path.clone()]));
    // Save as new stores a change that waits before its job.
    order(cx, &state, EditorOrder::Target(1));
    trim(cx, &state, 4000.0, 20_000.0);
    cx.run_until_parked();
    order(cx, &state, EditorOrder::SaveAsNew);
    assert_eq!(
        mock.clip_edits(&path)
            .expect("edits")
            .map(|edits| edits.start_ms),
        Some(4000)
    );
    assert_eq!(jobs(cx, &model).len(), 1);
}

#[gpui::test]
fn save_as_new_shows_queued_for_2_s_and_adds_1_job(cx: &mut TestAppContext) {
    let mock = Arc::new(MockBackend::new());
    let path = clip_path(&mock, FIRST);
    let (_, model, _, state, cx) = editor_on(cx, mock, &path);
    trim(cx, &state, 2000.0, 20_000.0);
    cx.run_until_parked();
    common::click(cx, "save-as-new");
    order(cx, &state, EditorOrder::SaveAsNew);
    let all = jobs(cx, &model);
    assert_eq!(all.len(), 1, "a double click makes 1 job");
    assert_eq!(all[0].output, ExportOutput::SaveAsNew);
    assert!(!all[0].keyframe_copy);
    assert_eq!(common::count_nodes(cx, "Button", Some("Queued")), 1);
    cx.executor().advance_clock(Duration::from_millis(2100));
    cx.run_until_parked();
    assert_eq!(common::count_nodes(cx, "Button", Some("Save as new")), 1);
    // The state `Nothing` disables Save as new: the new clip would be a copy.
    cx.update(|_, cx| state.update(cx, |s, cx| s.undo(cx)));
    order(cx, &state, EditorOrder::Target(0));
    order(cx, &state, EditorOrder::SaveAsNew);
    assert_eq!(jobs(cx, &model).len(), 1);
}

#[gpui::test]
fn keep_moves_the_clip_and_the_next_store_and_save_use_the_new_path(cx: &mut TestAppContext) {
    let mock = Arc::new(MockBackend::new());
    let listed = mock.add_listed_clip();
    let (mock, model, _, state, cx) = editor_on(cx, mock, &listed);
    assert_eq!(common::count_nodes(cx, "Button", Some("Keep")), 1);
    assert!(hover_tip(cx, "keep").contains("Keep this clip (K)"));
    trim(cx, &state, 1000.0, 20_000.0);
    order(cx, &state, EditorOrder::Keep);
    let kept = state
        .read_with(cx, |s, _| s.path().cloned())
        .expect("a path");
    assert_ne!(kept, listed, "Keep moved the clip");
    assert_eq!(common::count_nodes(cx, "Button", Some("Kept")), 1);
    // The change that waited went to the new path with the store before the move.
    assert_eq!(
        mock.clip_edits(&kept).expect("edits").map(|e| e.start_ms),
        Some(1000)
    );
    // The next store and the next Save use the new path.
    trim(cx, &state, 2000.0, 20_000.0);
    cx.run_until_parked();
    order(cx, &state, EditorOrder::Save);
    let all = jobs(cx, &model);
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].clip_path, kept);
    assert_eq!(
        mock.clip_edits(&kept).expect("edits").map(|e| e.start_ms),
        Some(2000)
    );
}

#[gpui::test]
fn save_keeps_a_listed_clip_first(cx: &mut TestAppContext) {
    let mock = Arc::new(MockBackend::new());
    let listed = mock.add_listed_clip();
    let (_, model, _, state, cx) = editor_on(cx, mock, &listed);
    trim(cx, &state, 1000.0, 20_000.0);
    cx.run_until_parked();
    order(cx, &state, EditorOrder::Save);
    let kept = state
        .read_with(cx, |s, _| s.path().cloned())
        .expect("a path");
    assert_ne!(kept, listed);
    let all = jobs(cx, &model);
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].clip_path, kept, "the Save job has the new path");
}

#[gpui::test]
fn the_maximum_of_the_limit_follows_advanced(cx: &mut TestAppContext) {
    let mock = Arc::new(MockBackend::new());
    let path = clip_path(&mock, FIRST);
    let (_, model, view, state, cx) = editor_on(cx, mock, &path);
    let advanced = |cx: &mut VisualTestContext, on: bool| {
        cx.update(|_, cx| {
            model.update(cx, |m, cx| m.update_config(|c| c.advanced.enabled = on, cx))
        });
        cx.run_until_parked();
    };
    advanced(cx, false);
    order(cx, &state, EditorOrder::Target(3));
    let field = panel_of(cx, &view).read_with(cx, |panel, _| panel.limit_field().clone());
    let typed = |cx: &mut VisualTestContext, value: &str| {
        let focus = field.read_with(cx, |field, cx| field.focus_handle(cx));
        cx.update(|window, cx| window.focus(&focus, cx));
        common::keys(cx, "ctrl-a");
        cx.simulate_input(value);
        common::keys(cx, "enter");
        state.read_with(cx, |s, _| s.target().and_then(|t| t.limit_bytes()))
    };
    assert_eq!(typed(cx, "80"), Some(50_000_000), "50 MB at most");
    advanced(cx, true);
    assert!(common::tree(cx).contains("\"Size\""), "the size modes");
    assert_eq!(typed(cx, "80"), Some(80_000_000), "10000 MB at most");
    assert_eq!(
        typed(cx, "12.5"),
        Some(12_500_000),
        "a limit with a decimal"
    );
    advanced(cx, false);
    assert_eq!(
        state.read_with(cx, |s, _| s.target().and_then(|t| t.limit_bytes())),
        Some(12_500_000)
    );
    assert_eq!(typed(cx, "900"), Some(50_000_000));
}

#[gpui::test]
fn custom_with_advanced_has_the_bitrate_and_the_quality(cx: &mut TestAppContext) {
    let mock = Arc::new(MockBackend::new());
    let path = clip_path(&mock, FIRST);
    let (_, model, _, state, cx) = editor_on(cx, mock, &path);
    cx.update(|_, cx| {
        model.update(cx, |m, cx| {
            m.update_config(|c| c.advanced.enabled = true, cx)
        })
    });
    cx.run_until_parked();
    order(cx, &state, EditorOrder::Target(3));
    common::click(cx, "size-mode-segment-1");
    assert!(matches!(
        state.read_with(cx, |s, _| s.target().copied()),
        Some(ExportTarget::Bitrate { .. })
    ));
    let tree = common::tree(cx);
    assert!(tree.contains("Bitrate in Mbps"));
    assert!(tree.contains("Help: No limit"), "a bitrate has no limit");
    common::click(cx, "size-mode-segment-2");
    assert!(matches!(
        state.read_with(cx, |s, _| s.target().copied()),
        Some(ExportTarget::Quality { .. })
    ));
    let tree = common::tree(cx);
    assert!(tree.contains("\"~"), "the size of Quality is an estimate");
    // Advanced off: the Custom target is a limit again.
    cx.update(|_, cx| {
        model.update(cx, |m, cx| {
            m.update_config(|c| c.advanced.enabled = false, cx)
        })
    });
    cx.run_until_parked();
    assert!(matches!(
        state.read_with(cx, |s, _| s.target().copied()),
        Some(ExportTarget::Custom { .. })
    ));
}

#[gpui::test]
fn a_drag_of_40_steps_gives_1_prediction_when_it_rests(cx: &mut TestAppContext) {
    let mock = Arc::new(MockBackend::new());
    let path = clip_path(&mock, FIRST);
    let (mock, _, view, state, cx) = editor_on(cx, mock, &path);
    let panel = panel_of(cx, &view);
    let calls = |cx: &mut VisualTestContext| panel.read_with(cx, |p, _| p.prediction_calls());
    assert_eq!(
        calls(cx),
        1,
        "the first prediction of the clip runs at once"
    );
    // The rule: a later prediction waits 50 ms after the last change. A drag with a step each
    // 16 ms (a frame at 60 Hz) gives 1 call when it rests.
    for step in 0..40 {
        trim(cx, &state, 1000.0 + f64::from(step) * 250.0, 30_000.0);
        cx.executor().advance_clock(Duration::from_millis(16));
    }
    cx.executor().advance_clock(panel::PREDICT_DELAY);
    cx.run_until_parked();
    assert_eq!(calls(cx), 2, "40 steps gave 1 call");
    // The size shown is the size of the last edits.
    let edits = state.read_with(cx, |s, _| s.edits().cloned().expect("edits"));
    let fit = predicted(&mock, &path, &edits, ExportTarget::Fit20Mb);
    assert_eq!(
        panel.read_with(cx, |p, _| p.predicted_bytes()[1]),
        Some(fit.predicted_bytes)
    );
    assert_eq!(
        state.read_with(cx, |s, _| s.versions().prediction),
        Some(fit)
    );
}

#[gpui::test]
fn a_clip_with_an_edited_version_is_saved_and_original_deletes_the_render(cx: &mut TestAppContext) {
    let mock = Arc::new(MockBackend::new());
    let path = clip_path(&mock, FIRST);
    let mut edits = ClipEdits::new(30_000);
    edits.end_ms = 20_000;
    mock.set_clip_edits(&path, Some(&edits)).expect("edits");
    let task = ExportTask {
        request: ExportRequest {
            clip_path: path.clone(),
            edits,
            target: ExportTarget::Fit20Mb,
            copy_to_clipboard: false,
            keyframe_copy: false,
            output: ExportOutput::Save,
        },
        settings: mock.read_config().expect("the config"),
    };
    mock.run_export(&task, &|_| {}, &std::sync::atomic::AtomicBool::new(false))
        .expect("an edited version");
    let (mock, model, _, state, cx) = editor_on(cx, mock, &path);
    assert_eq!(save_state(cx, &model, &state), SaveState::Saved);
    let tree = common::tree(cx);
    assert!(hover_tip(cx, "copy").contains(copy_title(Copies::Edited)));
    assert!(tree.contains("\"Saved\""));
    assert!(tree.contains("Original deletes the edited version"));
    common::click(cx, "original");
    assert!(mock.clip(&path).expect("the card").edited.is_none());
    assert_eq!(snack(cx, &model).as_deref(), Some("Original"));
    assert_eq!(
        state.read_with(cx, |s, _| s.versions().rendered.clone()),
        None
    );
    assert_eq!(save_state(cx, &model, &state), SaveState::Save);
    assert!(common::tree(cx).contains(panel::TIP_ORIGINAL_NONE));
}

#[gpui::test]
fn a_done_save_is_the_new_edited_version(cx: &mut TestAppContext) {
    let mock = Arc::new(MockBackend::new());
    let path = clip_path(&mock, FIRST);
    let (mock, model, _, state, cx) = editor_on(cx, mock, &path);
    trim(cx, &state, 2000.0, 20_000.0);
    cx.run_until_parked();
    order(cx, &state, EditorOrder::Save);
    let mut job = jobs(cx, &model).remove(0);
    let task = ExportTask {
        request: ExportRequest {
            clip_path: path.clone(),
            edits: state.read_with(cx, |s, _| s.edits().cloned().expect("edits")),
            target: ExportTarget::Fit20Mb,
            copy_to_clipboard: false,
            keyframe_copy: false,
            output: ExportOutput::Save,
        },
        settings: mock.read_config().expect("the config"),
    };
    let card = mock
        .run_export(&task, &|_| {}, &std::sync::atomic::AtomicBool::new(false))
        .expect("an edited version");
    job.state = ExportState::Done {
        clip: Box::new(card),
        copied: false,
    };
    send_jobs(cx, &model, vec![job]);
    assert_eq!(save_state(cx, &model, &state), SaveState::Saved);
    assert!(state.read_with(cx, |s, _| s.card().is_some_and(|c| c.edited.is_some())));
    assert_eq!(copies_for(save_state(cx, &model, &state)), Copies::Edited);
}

#[gpui::test]
fn quick_cut_makes_a_new_clip_and_shows_its_end(cx: &mut TestAppContext) {
    let mock = Arc::new(MockBackend::new());
    let path = clip_path(&mock, FIRST);
    let (mock, model, _, state, cx) = editor_on(cx, mock, &path);
    let tree = common::tree(cx);
    assert!(tree.contains(panel::TIP_QUICK_WHOLE), "the whole clip");
    trim(cx, &state, 12_300.0, 25_400.0);
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();
    let tree = common::tree(cx);
    assert!(
        tree.contains("cuts on whole seconds (0:12 to 0:26, "),
        "the range of the copy"
    );
    // The pointer on Quick cut shows its range on the timeline.
    let at = common::center(cx, "quick-cut");
    cx.simulate_mouse_move(at, None, gpui::Modifiers::none());
    cx.run_until_parked();
    assert!(state.read_with(cx, |s, _| s.quick_cut_shown()));
    common::click(cx, "quick-cut");
    let all = jobs(cx, &model);
    assert_eq!(all.len(), 1);
    assert!(all[0].keyframe_copy);
    assert_eq!(all[0].target, ExportTarget::Original);
    assert_eq!(all[0].output, ExportOutput::SaveAsNew);
    let mut job = all[0].clone();
    let made = mock.clip(&path).expect("a card");
    job.state = ExportState::Done {
        clip: Box::new(made),
        copied: false,
    };
    send_jobs(cx, &model, vec![job]);
    let shown = model.read_with(cx, |m, cx| {
        m.snack(cx).map(|s| {
            (
                s.text.to_string(),
                s.tag.as_ref().map(ToString::to_string),
                s.action.as_ref().map(|a| a.label.to_string()),
            )
        })
    });
    assert_eq!(
        shown,
        Some((
            "Saved".to_owned(),
            Some("New".to_owned()),
            Some("Copy".to_owned())
        ))
    );
    // A speed edit disables Quick cut and names the edit in its tooltip.
    cx.update(|_, cx| {
        state.update(cx, |s, cx| {
            let next = set_speed(s.edits().expect("edits"), 15_000.0, Speed::Double);
            s.commit(next, None, cx);
        })
    });
    cx.run_until_parked();
    assert!(
        common::tree(cx).contains("Speed needs Save, because Quick cut does not encode the video.")
    );
}

#[gpui::test]
fn smooth_is_an_edit_of_the_clip(cx: &mut TestAppContext) {
    let mock = Arc::new(MockBackend::new());
    let path = clip_path(&mock, FIRST);
    let (_, _, _, state, cx) = editor_on(cx, mock, &path);
    assert!(common::tree(cx).contains(panel::TIP_SMOOTH));
    common::click(cx, "smooth");
    assert_eq!(
        state.read_with(cx, |s, _| s.edits().map(|e| e.smooth)),
        Some(true)
    );
    assert!(state.read_with(cx, |s, _| s.can_undo()), "1 undo step");
}

#[gpui::test]
fn an_idle_editor_draws_no_frame_in_10_s(cx: &mut TestAppContext) {
    let mock = Arc::new(MockBackend::new());
    let path = clip_path(&mock, FIRST);
    let (_, _, _, state, cx) = editor_on(cx, mock, &path);
    cx.simulate_accessibility_activation();
    // A change, its prediction and the search of the longest selection end first.
    trim(cx, &state, 2000.0, 20_000.0);
    cx.executor().advance_clock(Duration::from_secs(10));
    cx.run_until_parked();
    let before = frame_number(cx);
    cx.executor().advance_clock(Duration::from_secs(10));
    cx.run_until_parked();
    assert_eq!(frame_number(cx), before, "an idle editor drew frames");
}

#[gpui::test]
fn the_parts_pass_the_checks_of_the_look(cx: &mut TestAppContext) {
    let mock = Arc::new(MockBackend::new());
    let listed = mock.add_listed_clip();
    let (_, model, _, state, cx) = editor_on(cx, mock, &listed);
    cx.update(|_, cx| {
        model.update(cx, |m, cx| {
            m.update_config(|c| c.advanced.enabled = true, cx)
        })
    });
    order(cx, &state, EditorOrder::Target(3));
    let failures = fn8_app::shot::tree_failures(&common::tree(cx));
    assert!(failures.is_empty(), "{failures:#?}");
    // Each Tab stop of the window has a role and a name.
    let tree: serde_json::Value = serde_json::from_str(&common::tree(cx)).expect("JSON");
    let stops = tree["frame"]["tab_stop_count"].as_u64().unwrap_or(0);
    assert!(stops > 10, "{stops} Tab stops");
    for _ in 0..stops {
        common::keys(cx, "tab");
        let failures = fn8_app::shot::focus_failures(&common::tree(cx));
        assert!(failures.is_empty(), "{failures:#?}");
    }
}

// ---------- The fix round WP-GP7F ----------

#[gpui::test]
fn a_kept_editor_copies_nothing_after_the_leave(cx: &mut TestAppContext) {
    let mock = Arc::new(MockBackend::new());
    let path = clip_path(&mock, FIRST);
    let (mock, model, view, state, cx) = editor_on(cx, mock, &path);
    trim(cx, &state, 2000.0, 20_000.0);
    cx.run_until_parked();
    // Ctrl+S, then Ctrl+C: the window copies at the end of the Save.
    order(cx, &state, EditorOrder::Save);
    order(cx, &state, EditorOrder::Copy);
    assert_eq!(
        state.read_with(cx, |s, _| s.versions().copy_wait.map(|w| w.window)),
        Some(true)
    );
    // The user leaves; the shell keeps the editor. The Save ends after the leave.
    navigate(cx, &view, Route::Library);
    let mut job = jobs(cx, &model).remove(0);
    job.state = ExportState::Done {
        clip: Box::new(mock.clip(&path).expect("the card")),
        copied: false,
    };
    send_jobs(cx, &model, vec![job]);
    assert_eq!(mock.clipboard(), None, "the clipboard did not change");
    assert_ne!(snack(cx, &model).as_deref(), Some("Copied"));
}

#[gpui::test]
fn the_parts_catch_up_after_a_return_to_the_clip(cx: &mut TestAppContext) {
    let mock = Arc::new(MockBackend::new());
    let path = clip_path(&mock, FIRST);
    let (mock, model, view, state, cx) = editor_on(cx, mock, &path);
    trim(cx, &state, 2000.0, 20_000.0);
    cx.run_until_parked();
    order(cx, &state, EditorOrder::Save);
    order(cx, &state, EditorOrder::Copy);
    let edits = state.read_with(cx, |s, _| s.edits().cloned().expect("edits"));
    // The user leaves, and the Save ends while the Library shows.
    navigate(cx, &view, Route::Library);
    let mut job = jobs(cx, &model).remove(0);
    let task = ExportTask {
        request: ExportRequest {
            clip_path: path.clone(),
            edits,
            target: ExportTarget::Fit20Mb,
            copy_to_clipboard: false,
            keyframe_copy: false,
            output: ExportOutput::Save,
        },
        settings: mock.read_config().expect("the config"),
    };
    let card = mock
        .run_export(&task, &|_| {}, &std::sync::atomic::AtomicBool::new(false))
        .expect("an edited version");
    job.state = ExportState::Done {
        clip: Box::new(card),
        copied: false,
    };
    send_jobs(cx, &model, vec![job]);
    assert_eq!(mock.clipboard(), None, "the clipboard did not change");
    // The same clip opens again: no guard of the leave stops a part.
    navigate(cx, &view, Route::Editor { path: path.clone() });
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    assert_eq!(save_state(cx, &model, &state), SaveState::Saved);
    let predicted = panel_of(cx, &view).read_with(cx, |p, _| p.predicted_bytes());
    assert!(predicted.iter().any(Option::is_some), "a prediction");
    assert_eq!(
        state.read_with(cx, |s, _| s.versions().copy_wait.map(|w| w.window)),
        None,
        "the copy of before the leave waits no more"
    );
    order(cx, &state, EditorOrder::Copy);
    assert!(mock.clipboard().is_some(), "Ctrl+C copies after the return");
    assert_eq!(snack(cx, &model).as_deref(), Some("Copied"));
}

#[gpui::test]
fn a_hidden_editor_starts_no_prediction(cx: &mut TestAppContext) {
    let mock = Arc::new(MockBackend::new());
    let path = clip_path(&mock, FIRST);
    let (_, model, view, state, cx) = editor_on(cx, mock, &path);
    cx.update(|_, cx| {
        model.update(cx, |m, cx| {
            m.update_config(|c| c.advanced.enabled = true, cx)
        })
    });
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    let panel = panel_of(cx, &view);
    let calls = |cx: &mut VisualTestContext| panel.read_with(cx, |p, _| p.prediction_calls());
    let before = calls(cx);
    // A change, and the leave before its prediction waited 50 ms.
    trim(cx, &state, 2000.0, 20_000.0);
    navigate(cx, &view, Route::Library);
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    assert_eq!(calls(cx), before, "a prediction after the leave");
    // 10 changes of the audio bitrate in Settings: the export of the editor depends on it.
    let asks = panel.read_with(cx, |p, _| p.prediction_asks());
    for step in 0..10u32 {
        cx.update(|_, cx| {
            model.update(cx, |m, cx| {
                m.update_config(|c| c.audio.bitrate = 96_000 + step * 8_000, cx)
            })
        });
        cx.executor().advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
    }
    assert_eq!(calls(cx), before, "predictions for the config of Settings");
    assert_eq!(
        panel.read_with(cx, |p, _| p.prediction_asks()),
        asks,
        "copies of the edits for the config of Settings"
    );
}

// The order of the reply of `Original` and the reads of the next clip depends on the executor:
// 30 seeds give both orders.
#[gpui::test(iterations = 30)]
fn a_late_original_changes_nothing_of_the_next_clip(cx: &mut TestAppContext) {
    let mock = Arc::new(MockBackend::new());
    let first = clip_path(&mock, FIRST);
    let next = clip_path(&mock, OVER);
    edited_version(&mock, &first);
    edited_version(&mock, &next);
    let (mock, model, view, state, cx) = editor_on(cx, mock, &first);
    assert_eq!(save_state(cx, &model, &state), SaveState::Saved);
    // `Original` on the first clip, and the next clip opens before its reply.
    let at = common::center(cx, "original");
    cx.update(|window, cx| {
        press(window, cx, at);
        view.update(cx, |app, cx| {
            app.navigate(Route::Editor { path: next.clone() }, window, cx)
        });
    });
    cx.run_until_parked();
    assert!(
        mock.clip(&first).expect("the card").edited.is_none(),
        "the first clip is the original again"
    );
    assert_eq!(state.read_with(cx, |s, _| s.path().cloned()), Some(next));
    assert!(
        state.read_with(cx, |s, _| s.versions().rendered.is_some()),
        "the next clip keeps its edited version"
    );
    assert_eq!(save_state(cx, &model, &state), SaveState::Saved);
}

#[gpui::test]
fn a_second_ctrl_c_before_the_reply_adds_no_job(cx: &mut TestAppContext) {
    let mock = Arc::new(MockBackend::new());
    let path = clip_path(&mock, FIRST);
    let (_, model, _, state, cx) = editor_on(cx, mock, &path);
    trim(cx, &state, 2000.0, 20_000.0);
    cx.run_until_parked();
    cx.update(|_, cx| {
        state.update(cx, |s, cx| {
            s.order(EditorOrder::Copy, cx);
            s.order(EditorOrder::Copy, cx);
        })
    });
    cx.run_until_parked();
    // 1 job with the first ID: a second Save with a copy would replace it with a newer ID.
    let ids: Vec<u64> = jobs(cx, &model).iter().map(|job| job.id).collect();
    assert_eq!(ids, [1]);
    assert_eq!(
        state.read_with(cx, |s, _| s.versions().copy_wait.map(|w| w.id)),
        Some(1)
    );
}

#[gpui::test]
fn a_second_save_before_the_reply_adds_no_job(cx: &mut TestAppContext) {
    let mock = Arc::new(MockBackend::new());
    let path = clip_path(&mock, FIRST);
    let (_, model, _, state, cx) = editor_on(cx, mock, &path);
    trim(cx, &state, 2000.0, 20_000.0);
    cx.run_until_parked();
    for twice in [EditorOrder::Save, EditorOrder::SaveAsNew] {
        cx.update(|_, cx| {
            state.update(cx, |s, cx| {
                s.order(twice, cx);
                s.order(twice, cx);
            })
        });
        cx.run_until_parked();
    }
    // The first 2 IDs: a second Save would replace the first one with a newer ID.
    let added: Vec<_> = jobs(cx, &model)
        .iter()
        .map(|job| (job.id, job.output))
        .collect();
    assert_eq!(
        added,
        [(1, ExportOutput::Save), (2, ExportOutput::SaveAsNew)]
    );
}

#[gpui::test]
fn a_second_k_before_the_reply_moves_the_clip_once(cx: &mut TestAppContext) {
    let mock = Arc::new(MockBackend::new());
    let listed = mock.add_listed_clip();
    let (_, model, _, state, cx) = editor_on(cx, mock, &listed);
    cx.update(|_, cx| {
        state.update(cx, |s, cx| {
            s.order(EditorOrder::Keep, cx);
            s.order(EditorOrder::Keep, cx);
        })
    });
    cx.run_until_parked();
    assert_ne!(state.read_with(cx, |s, _| s.path().cloned()), Some(listed));
    assert_eq!(common::count_nodes(cx, "Button", Some("Kept")), 1);
    assert_ne!(
        snack(cx, &model).as_deref(),
        Some("Failed"),
        "a second move of the moved clip"
    );
}

#[gpui::test]
fn the_keys_of_the_editor_reach_the_panel_and_a_target_takes_only_up_and_down(
    cx: &mut TestAppContext,
) {
    let mock = Arc::new(MockBackend::new());
    let path = clip_path(&mock, FIRST);
    let next = clip_path(&mock, OVER);
    let (mock, model, view, state, cx) = editor_on(cx, mock, &path);
    let target = |cx: &mut VisualTestContext| state.read_with(cx, |s, _| s.target().copied());
    // The keys 1 to 4 of the editor.
    for (key, chosen) in [
        ("3", ExportTarget::Fit50Mb),
        ("1", ExportTarget::Original),
        ("2", ExportTarget::Fit20Mb),
    ] {
        common::keys(cx, key);
        assert_eq!(target(cx), Some(chosen), "the key {key}");
    }
    // A focused target keeps Up and Down; Right seeks, as with each button.
    common::click(cx, "target-1");
    let at = state.read_with(cx, |s, cx| s.playhead_ms(cx));
    common::keys(cx, "right");
    assert_eq!(
        target(cx),
        Some(ExportTarget::Fit20Mb),
        "Right chose no target"
    );
    assert_eq!(state.read_with(cx, |s, cx| s.playhead_ms(cx)), at + 1000.0);
    common::keys(cx, "down");
    assert_eq!(target(cx), Some(ExportTarget::Fit50Mb));
    assert_eq!(common::focused_name(cx).as_deref(), Some("Fit 50 MB"));
    // The focus follows a target of a key 1 to 4.
    common::keys(cx, "1");
    assert_eq!(target(cx), Some(ExportTarget::Original));
    assert_eq!(common::focused_name(cx).as_deref(), Some("Source"));
    // Ctrl+S, Ctrl+Enter, Ctrl+Shift+S and Ctrl+C with a target focused, each after an edit
    // (a newer Save of the clip replaces the Save that waits, as in the backend).
    common::keys(cx, "2");
    let edit = |cx: &mut VisualTestContext, start: f64| {
        trim(cx, &state, start, 20_000.0);
        cx.executor().advance_clock(Duration::from_millis(300));
        cx.run_until_parked();
        assert_eq!(save_state(cx, &model, &state), SaveState::Save);
    };
    for (key, start) in [("ctrl-s", 2000.0), ("ctrl-enter", 3000.0)] {
        edit(cx, start);
        common::keys(cx, key);
        assert_eq!(
            save_state(cx, &model, &state),
            SaveState::Queued,
            "the key {key}"
        );
    }
    edit(cx, 4000.0);
    common::keys(cx, "ctrl-shift-s");
    assert!(
        jobs(cx, &model)
            .iter()
            .any(|job| job.output == ExportOutput::SaveAsNew),
        "Ctrl+Shift+S"
    );
    edit(cx, 5000.0);
    common::keys(cx, "ctrl-c");
    assert!(
        state.read_with(cx, |s, _| s.versions().copy_wait.is_some()),
        "Ctrl+C waits for its Save"
    );
    // Ctrl+C in the field `Limit` copies its text, not the clip.
    let count = jobs(cx, &model).len();
    common::keys(cx, "4");
    let field = panel_of(cx, &view).read_with(cx, |panel, _| panel.limit_field().clone());
    let focus = field.read_with(cx, |field, cx| field.focus_handle(cx));
    cx.update(|window, cx| window.focus(&focus, cx));
    common::keys(cx, "ctrl-a ctrl-c");
    assert_eq!(jobs(cx, &model).len(), count, "no job of Ctrl+C in a field");
    assert_eq!(mock.clipboard(), None);
    assert_eq!(
        cx.read_from_clipboard().and_then(|item| item.text()),
        Some("20".to_owned())
    );
    // Page Down with a target focused opens the next clip of the Library.
    cx.update(|_, cx| {
        model.update(cx, |m, cx| {
            m.open_clip_from_list(&path, vec![path.clone(), next.clone()], cx)
        })
    });
    common::click(cx, "target-1");
    common::keys(cx, "pagedown");
    assert_eq!(
        view.read_with(cx, |v, _| v.route().clone()),
        Route::Editor { path: next }
    );
}

#[gpui::test]
fn k_keeps_a_listed_clip(cx: &mut TestAppContext) {
    let mock = Arc::new(MockBackend::new());
    let listed = mock.add_listed_clip();
    let (_, _, _, state, cx) = editor_on(cx, mock, &listed);
    common::keys(cx, "k");
    assert_ne!(state.read_with(cx, |s, _| s.path().cloned()), Some(listed));
    assert_eq!(common::count_nodes(cx, "Button", Some("Kept")), 1);
}

#[gpui::test]
fn original_and_quick_cut_are_equal_halves(cx: &mut TestAppContext) {
    let mock = Arc::new(MockBackend::new());
    let path = clip_path(&mock, FIRST);
    let (_, _, _, _, cx) = editor_on(cx, mock, &path);
    let original = cx.debug_bounds("original").expect("Original");
    let quick = cx.debug_bounds("quick-cut").expect("Quick cut");
    let (a, b) = (f32::from(original.size.width), f32::from(quick.size.width));
    assert!((a - b).abs() <= 1.0, "Original {a} px, Quick cut {b} px");
}

#[gpui::test]
fn a_quick_cut_shows_its_end_after_another_clip_and_a_second_click(cx: &mut TestAppContext) {
    let mock = Arc::new(MockBackend::new());
    let path = clip_path(&mock, FIRST);
    let next = clip_path(&mock, OVER);
    let (mock, model, view, state, cx) = editor_on(cx, mock, &path);
    trim(cx, &state, 12_300.0, 25_400.0);
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();
    common::click(cx, "quick-cut");
    common::click(cx, "quick-cut");
    let all = jobs(cx, &model);
    assert_eq!(all.len(), 2, "2 clicks, 2 jobs");
    navigate(cx, &view, Route::Editor { path: next });
    // The first job ends while the next clip shows; the second still runs.
    let mut first = all[0].clone();
    first.state = ExportState::Done {
        clip: Box::new(mock.clip(&path).expect("a card")),
        copied: false,
    };
    let mut second = all[1].clone();
    second.state = ExportState::Running {
        done_ms: 100,
        total_ms: 1000,
        step: None,
    };
    send_jobs(cx, &model, vec![first, second]);
    let shown = model.read_with(cx, |m, cx| {
        m.snack(cx)
            .map(|s| (s.text.to_string(), s.tag.as_ref().map(ToString::to_string)))
    });
    assert_eq!(shown, Some(("Saved".to_owned(), Some("New".to_owned()))));
}

#[gpui::test]
fn the_range_of_quick_cut_follows_the_pointer_and_the_focus_while_it_is_on(
    cx: &mut TestAppContext,
) {
    let mock = Arc::new(MockBackend::new());
    let path = clip_path(&mock, FIRST);
    let (_, _, _, state, cx) = editor_on(cx, mock, &path);
    // Focus events reach their listeners only in the active window.
    cx.update(|window, _| window.activate_window());
    trim(cx, &state, 12_300.0, 25_400.0);
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();
    let shown = |cx: &mut VisualTestContext| state.read_with(cx, |s, _| s.quick_cut_shown());
    // The pointer rests on Quick cut; a speed edit turns Quick cut off under it.
    let at = common::center(cx, "quick-cut");
    cx.simulate_mouse_move(at, None, Modifiers::none());
    assert!(shown(cx));
    cx.update(|_, cx| {
        state.update(cx, |s, cx| {
            let next = set_speed(s.edits().expect("edits"), 15_000.0, Speed::Double);
            s.commit(next, None, cx);
        })
    });
    cx.run_until_parked();
    assert!(!shown(cx), "an edit turned Quick cut off");
    cx.update(|_, cx| state.update(cx, |s, cx| s.undo(cx)));
    cx.run_until_parked();
    // The keyboard focus on Quick cut, and the pointer goes over it and away.
    cx.simulate_mouse_move(gpui::point(px(1.0), px(1.0)), None, Modifiers::none());
    assert!(!shown(cx));
    for _ in 0..80 {
        if common::focused_name(cx).as_deref() == Some("Quick cut") {
            break;
        }
        common::keys(cx, "tab");
    }
    assert_eq!(common::focused_name(cx).as_deref(), Some("Quick cut"));
    assert!(shown(cx), "the focus");
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.simulate_mouse_move(gpui::point(px(1.0), px(1.0)), None, Modifiers::none());
    assert!(shown(cx), "the pointer left, the focus stays");
}

#[gpui::test]
fn the_panel_fits_at_1280_x_800_and_scrolls_with_save_in_view_in_a_lower_window(
    cx: &mut TestAppContext,
) {
    let mock = Arc::new(MockBackend::new());
    let path = clip_path(&mock, FIRST);
    let (_, model, view, state, cx) = editor_on(cx, mock, &path);
    cx.update(|_, cx| {
        model.update(cx, |m, cx| {
            m.update_config(|c| c.advanced.enabled = true, cx)
        })
    });
    cx.run_until_parked();
    order(cx, &state, EditorOrder::Target(3));
    let panel = panel_of(cx, &view);
    let in_view = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        let room = cx.debug_bounds("panel-content").expect("the panel");
        let save = cx.debug_bounds("save").expect("Save");
        let last = cx.debug_bounds("quick-cut").expect("the last row");
        (
            f32::from(room.top()),
            f32::from(room.bottom()),
            f32::from(save.top()),
            f32::from(last.bottom()),
        )
    };
    // Custom with `Advanced` on, the tallest content of the tab, at 1280 x 800.
    cx.simulate_resize(size(px(1280.0), px(800.0)));
    let (top, bottom, save, last) = in_view(cx);
    println!(
        "1280 x 800: the panel {top} to {bottom}, Save at {save}, the last row ends at {last}"
    );
    assert!(
        save >= top && last <= bottom + 0.5,
        "1280 x 800: Save at {save}, the last row ends at {last}, the panel is {top} to {bottom}"
    );
    assert!(
        !panel.read_with(cx, |p, _| p.scrolls()),
        "the content fits the panel of 1280 x 800 with no scroll"
    );
    // A lower window: the content scrolls and the buttons stay in the panel.
    cx.simulate_resize(size(px(800.0), px(500.0)));
    let (top, bottom, save, last) = in_view(cx);
    println!("800 x 500: the panel {top} to {bottom}, Save at {save}, the last row ends at {last}");
    assert!(panel.read_with(cx, |p, _| p.scrolls()), "800 x 500 scrolls");
    assert!(
        save >= top && last <= bottom + 0.5,
        "800 x 500: Save at {save}, the last row ends at {last}, the panel is {top} to {bottom}"
    );
    // The size meter is below the box of the content; the wheel brings it above `Save`.
    let meter = |cx: &mut VisualTestContext| {
        f32::from(cx.debug_bounds("size-meter").expect("the meter").bottom())
    };
    assert!(meter(cx) > save, "the meter is out of view at the start");
    cx.simulate_event(gpui::ScrollEvent {
        position: gpui::point(px(700.0), px(top + 40.0)),
        delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.0), px(-2000.0))),
        ..Default::default()
    });
    cx.run_until_parked();
    assert!(
        meter(cx) <= save,
        "the meter ends at {} after the wheel, Save starts at {save}",
        meter(cx)
    );
    // Back to 1280 x 800: no scroll again.
    cx.simulate_resize(size(px(1280.0), px(800.0)));
    in_view(cx);
    assert!(!panel.read_with(cx, |p, _| p.scrolls()));
}

#[gpui::test]
fn a_frame_of_the_player_a_job_of_another_clip_and_a_status_draw_no_part(cx: &mut TestAppContext) {
    let common::EditorApp {
        model,
        view,
        state,
        cx,
        ..
    } = common::editor_app(cx);
    cx.simulate_accessibility_activation();
    // A job of the queue as the queue lists it, for a job of another clip.
    trim(cx, &state, 2000.0, 20_000.0);
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();
    order(cx, &state, EditorOrder::SaveAsNew);
    let mut other = jobs(cx, &model).remove(0);
    other.id = 900;
    other.clip_path = PathBuf::from("C:/Users/Sam/Videos/fn8/Other.mp4");
    cx.executor().advance_clock(Duration::from_secs(3));
    cx.run_until_parked();
    let (panel, save) = (panel_of(cx, &view), save_part_of(cx, &view));
    let draws = |cx: &mut VisualTestContext| {
        (
            panel.read_with(cx, |p, _| p.draws()),
            save.read_with(cx, |p, _| p.draws()),
        )
    };
    let before = draws(cx);
    // 60 frames of the player.
    for frame in 1..=60 {
        cx.update(|_, cx| {
            state.update(cx, |state, cx| {
                state.set_playhead(1_000.0 + f64::from(frame) * 16.0, cx)
            });
        });
        cx.run_until_parked();
    }
    assert_eq!(draws(cx), before, "the frames of the player drew a part");
    // Each percent step of a job of another clip: no part draws, and the panel reads no
    // state of Save again (no copy of the list and of the edits). The first list also drops
    // the job of this clip (a change of this clip): the steps after it count.
    let mut reads = None;
    for done in [100, 200, 300] {
        other.state = ExportState::Running {
            done_ms: done,
            total_ms: 1000,
            step: None,
        };
        send_jobs(cx, &model, vec![other.clone()]);
        reads.get_or_insert_with(|| panel.read_with(cx, |p, _| p.job_reads()));
    }
    let reads = reads.expect("the reads after the first list");
    assert_eq!(draws(cx), before, "the steps of another job drew a part");
    assert_eq!(
        panel.read_with(cx, |p, _| p.job_reads()),
        reads,
        "a step of a job of another clip read the state of Save"
    );
    // A status with the same `Game running`.
    for mode in [BufferMode::On, BufferMode::Auto, BufferMode::On] {
        let mut status = fn8_ui::backend::sample_status();
        status.buffer_mode = mode;
        cx.update(|_, cx| {
            model.update(cx, |m, cx| {
                m.handle_event(
                    AppEvent::Ui(UiEvent::Status {
                        status: Some(status),
                    }),
                    cx,
                )
            })
        });
        cx.run_until_parked();
    }
    assert_eq!(draws(cx), before, "a status drew a part");
}

#[gpui::test]
fn k_then_ctrl_s_before_the_reply_keeps_once_and_saves(cx: &mut TestAppContext) {
    let mock = Arc::new(MockBackend::new());
    let listed = mock.add_listed_clip();
    let (_, model, _, state, cx) = editor_on(cx, mock, &listed);
    trim(cx, &state, 1000.0, 20_000.0);
    cx.run_until_parked();
    // K, then Ctrl+S before the reply of the Keep (1 guard for both).
    cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            state.order(EditorOrder::Keep, cx);
            state.order(EditorOrder::Save, cx);
        })
    });
    cx.run_until_parked();
    let kept = state
        .read_with(cx, |s, _| s.path().cloned())
        .expect("a path");
    assert_ne!(kept, listed, "Keep moved the clip");
    assert_ne!(snack(cx, &model).as_deref(), Some("Failed"));
    let all = jobs(cx, &model);
    assert_eq!(all.len(), 1, "the Save was lost: {all:?}");
    assert_eq!(all[0].clip_path, kept);
}

#[gpui::test]
fn fit_of_the_snackbar_of_a_copy_changes_no_other_clip(cx: &mut TestAppContext) {
    let mock = Arc::new(MockBackend::new());
    let over = clip_path(&mock, OVER);
    let first = clip_path(&mock, FIRST);
    let (_, model, view, state, cx) = editor_on(cx, mock, &over);
    order(cx, &state, EditorOrder::Target(0));
    order(cx, &state, EditorOrder::Copy);
    assert_eq!(snack(cx, &model).as_deref(), Some("Over 20 MB"));
    let run = model
        .read_with(cx, |m, cx| {
            m.snack(cx)
                .and_then(|s| s.action.as_ref())
                .map(|a| a.run.clone())
        })
        .expect("the button Fit");
    // Another clip opens with its target `Source`; then `Fit` of the old snackbar.
    navigate(cx, &view, Route::Editor { path: first });
    order(cx, &state, EditorOrder::Target(0));
    cx.update(|window, cx| run(window, cx));
    cx.run_until_parked();
    assert_eq!(
        state.read_with(cx, |s, _| s.target().copied()),
        Some(ExportTarget::Original),
        "Fit changed the target of another clip"
    );
}

#[gpui::test]
fn smooth_commits_the_edits_of_the_state_at_the_click(cx: &mut TestAppContext) {
    let mock = Arc::new(MockBackend::new());
    let path = clip_path(&mock, FIRST);
    let (_, _, _, state, cx) = editor_on(cx, mock, &path);
    let switch = common::center(cx, "smooth");
    // A trim and a click in the same update: the switch of the last draw had the edits before
    // the trim.
    cx.update(|window, cx| {
        state.update(cx, |state, cx| {
            let next = set_handles(state.edits().expect("the edits"), 2_000.0, 20_000.0);
            state.commit(next, Some("handles"), cx);
        });
        press(window, cx, switch);
    });
    cx.run_until_parked();
    let edits = state
        .read_with(cx, |s, _| s.edits().cloned())
        .expect("the edits");
    assert!(edits.smooth, "Smooth is on");
    assert_eq!(edits.start_ms, 2_000, "the click lost the trim");
}

#[gpui::test]
fn u_with_the_pointer_on_quick_cut_takes_its_range_off(cx: &mut TestAppContext) {
    let mock = Arc::new(MockBackend::new());
    let path = clip_path(&mock, FIRST);
    let (_, _, _, state, cx) = editor_on(cx, mock, &path);
    trim(cx, &state, 12_300.0, 25_600.0);
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();
    let at = common::center(cx, "quick-cut");
    cx.simulate_mouse_move(at, None, gpui::Modifiers::none());
    cx.run_until_parked();
    assert!(state.read_with(cx, |s, _| s.quick_cut_shown()));
    // U: the tab `Subtitles` takes the place of `Quick cut` under the pointer.
    common::keys(cx, "u");
    assert!(
        !state.read_with(cx, |s, _| s.quick_cut_shown()),
        "the range of Quick cut stayed on the timeline"
    );
}

#[gpui::test]
fn the_tab_starts_at_its_top_for_each_clip(cx: &mut TestAppContext) {
    let mock = Arc::new(MockBackend::new());
    let path = clip_path(&mock, FIRST);
    let over = clip_path(&mock, OVER);
    let (_, model, view, state, cx) = editor_on(cx, mock, &path);
    cx.update(|_, cx| {
        model.update(cx, |m, cx| {
            m.update_config(|c| c.advanced.enabled = true, cx)
        })
    });
    cx.run_until_parked();
    order(cx, &state, EditorOrder::Target(3));
    cx.simulate_resize(size(px(800.0), px(500.0)));
    cx.run_until_parked();
    let panel = panel_of(cx, &view);
    assert!(panel.read_with(cx, |p, _| p.scrolls()), "800 x 500 scrolls");
    // The bar is a Tab stop with the name `Export` only while the tab scrolls.
    assert_eq!(common::count_nodes(cx, "ScrollView", Some("Export")), 1);
    let meter = |cx: &mut VisualTestContext| {
        f32::from(cx.debug_bounds("size-meter").expect("the meter").top())
    };
    let top = meter(cx);
    let room = cx.debug_bounds("panel-content").expect("the panel");
    cx.simulate_event(gpui::ScrollEvent {
        position: room.center(),
        delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.0), px(-2000.0))),
        ..Default::default()
    });
    cx.run_until_parked();
    assert!(meter(cx) < top, "the wheel scrolls the tab");
    // Another clip: the tab starts at its top again.
    navigate(cx, &view, Route::Editor { path: over });
    order(cx, &state, EditorOrder::Target(3));
    assert_eq!(meter(cx), top, "the tab kept the place of the clip before");
}

#[gpui::test]
fn save_with_no_edit_and_source_does_what_original_does(cx: &mut TestAppContext) {
    let mock = Arc::new(MockBackend::new());
    let path = clip_path(&mock, FIRST);
    edited_version(&mock, &path);
    let (_, model, _, state, cx) = editor_on(cx, mock, &path);
    assert!(state.read_with(cx, |s, _| s.card().is_some_and(|c| c.edited.is_some())));
    // No edit and the target `Source`: Save gives the clip as it is, so it deletes the
    // edited version as `Original` does, and adds no job.
    cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            let next = state
                .clip()
                .map(|clip| fn8_view::edits::new_edits(clip.duration_ms, &state.tracks()));
            state.commit(next, None, cx);
        })
    });
    order(cx, &state, EditorOrder::Target(0));
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();
    order(cx, &state, EditorOrder::Save);
    assert_eq!(snack(cx, &model).as_deref(), Some("Original"));
    assert!(jobs(cx, &model).is_empty(), "Save added a job");
    assert!(
        state.read_with(cx, |s, _| s.card().is_some_and(|c| c.edited.is_none())),
        "the edited version is gone"
    );
}

/// The pictures of the tab `Export` and of `Keep` and `Copy` on the GPU, in the real layout of
/// the editor: hidden windows only, under 60 s (the GPU rule of the owner). Each state of the
/// brief, dark and light at 1280 x 800, and the state `save` at 2560 x 1440. The pictures go to
/// `scratch/gpui/editor-export-<state>-<width>x<height>-<theme>.png`.
///
/// `scripts/low.cmd cargo test -p fn8-app --test screens -- --ignored gpu_editor_export`
/// (`FN8_EDITOR_EXPORT_GPU=dark` or `light` draws 1 theme of 1280 x 800, `dark` with the
/// picture of 2560 x 1440).
mod gpu {
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use fn8_app::model::{AppModel, Startup, quiet_app};
    use fn8_app::screens::editor::{EditorOrder, EditorState, EditorView};
    use fn8_app::shell::{self, AppView, Route, ScreenId};
    use fn8_app::theme::{self, Theme};
    use fn8_app::{icons, kit, shot};
    use fn8_ui::types::{ExportOutput, ExportRequest, ExportState, ExportTarget};
    use fn8_ui::{AppEvent, Backend, ExportTask, MockBackend, UiEvent};
    use fn8_view::edits::set_handles;
    use gpui::{
        AnyWindowHandle, App, AppContext as _, AsyncApp, Bounds, Entity, Point, QuitMode,
        WindowBounds, WindowHandle, WindowOptions, px, size,
    };

    use crate::common;

    const BUDGET: Duration = Duration::from_secs(50);

    fn out_dir() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scratch/gpui")
    }

    /// The editor of the window, once the shell built it.
    fn editor(app: &AppView) -> Option<Entity<EditorView>> {
        app.screen_view(ScreenId::Editor)
            .cloned()
            .and_then(|view| view.downcast::<EditorView>().ok())
    }

    fn state(app: &AppView, cx: &App) -> Option<Entity<EditorState>> {
        editor(app).map(|editor| editor.read(cx).state().clone())
    }

    fn hidden(width: u32, height: u32) -> WindowOptions {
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

    /// Draw until 2 frames in a row paint the same quads (at most 12), then read the picture.
    async fn settled(
        window: AnyWindowHandle,
        cx: &mut AsyncApp,
    ) -> gpui::Result<(
        image::RgbaImage,
        Vec<gpui::Quad>,
        Vec<gpui::Underline>,
        Vec<shot::Area>,
    )> {
        let mut last: Option<Vec<Bounds<gpui::ScaledPixels>>> = None;
        for _ in 0..12 {
            cx.background_executor()
                .timer(Duration::from_millis(30))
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
        let (image, quads, underlines, areas) = window.update(cx, |_, window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
            (
                window.render_to_image(),
                window.painted_quads(),
                window.painted_underlines(),
                kit::picture_areas(window, cx),
            )
        })?;
        Ok((image?, quads, underlines, areas))
    }

    /// A step of the setup of a state.
    enum Step {
        /// Open the clip whose file name starts with the text.
        Open(&'static str),
        /// `Advanced` on or off.
        Advanced(bool),
        Order(EditorOrder),
        /// A trim of the selection to 2 s to 20 s.
        Trim,
        /// The Save job of the clip runs at 62 %.
        Running,
    }

    /// The states of the brief: the steps that make each one (in order, on 1 window).
    fn states() -> Vec<(&'static str, Vec<Step>)> {
        use Step::*;
        vec![
            ("fits", vec![Open(super::FIRST)]),
            (
                "none",
                vec![Open(super::FIRST), Order(EditorOrder::Target(0))],
            ),
            (
                "over",
                vec![Open(super::OVER), Order(EditorOrder::Target(0))],
            ),
            (
                "custom",
                vec![Open(super::FIRST), Order(EditorOrder::Target(3))],
            ),
            (
                "custom-advanced",
                vec![Advanced(true), Order(EditorOrder::Target(3))],
            ),
            (
                "save",
                vec![
                    Advanced(false),
                    Open(super::FIRST),
                    Order(EditorOrder::Target(1)),
                    Trim,
                ],
            ),
            ("queued", vec![Order(EditorOrder::Save)]),
            ("running", vec![Running]),
            ("copy-waits", vec![Order(EditorOrder::Copy)]),
            ("saved", vec![Open(EDITED)]),
            ("keep", vec![Open(LISTED)]),
        ]
    }

    /// The clip with an edited version (prepared in the mock).
    const EDITED: &str = "Elden Ring";
    /// The clip of the list Highlights (prepared in the mock).
    const LISTED: &str = "Valorant 2026-12-04 22-05-12";

    /// A mock with an edited version of `EDITED` and a clip of the list Highlights.
    fn mock(dark: bool) -> Arc<MockBackend> {
        let mock = common::themed_mock(dark);
        mock.add_listed_clip();
        let path = super::clip_path(&mock, EDITED);
        let duration = mock.clip(&path).expect("the clip").meta.duration_ms;
        let mut edits = fn8_types::edit::ClipEdits::new(duration);
        edits.end_ms = duration - 20_000;
        mock.set_clip_edits(&path, Some(&edits)).expect("edits");
        let task = ExportTask {
            request: ExportRequest {
                clip_path: path,
                edits,
                target: ExportTarget::Fit20Mb,
                copy_to_clipboard: false,
                keyframe_copy: false,
                output: ExportOutput::Save,
            },
            settings: mock.read_config().expect("the config"),
        };
        mock.run_export(&task, &|_| {}, &std::sync::atomic::AtomicBool::new(false))
            .expect("an edited version");
        Arc::new(mock)
    }

    async fn run_step(
        step: &Step,
        window: WindowHandle<AppView>,
        mock: &MockBackend,
        cx: &mut AsyncApp,
    ) -> gpui::Result<()> {
        window.update(cx, |app, window, cx| {
            let model = app.model().clone();
            match step {
                Step::Open(name) => {
                    let path = super::clip_path(mock, name);
                    app.navigate(Route::Editor { path }, window, cx);
                }
                Step::Advanced(on) => {
                    let on = *on;
                    model.update(cx, |m, cx| m.update_config(|c| c.advanced.enabled = on, cx));
                }
                Step::Order(order) => {
                    if let Some(state) = state(app, cx) {
                        state.update(cx, |s, cx| s.order(*order, cx));
                    }
                }
                Step::Trim => {
                    if let Some(state) = state(app, cx) {
                        state.update(cx, |s, cx| {
                            let next = s
                                .edits()
                                .and_then(|edits| set_handles(edits, 2000.0, 20_000.0));
                            s.commit(next, Some("handles"), cx);
                        });
                    }
                }
                Step::Running => {
                    let mut jobs = model.read(cx).jobs(cx).to_vec();
                    for job in &mut jobs {
                        job.state = ExportState::Running {
                            done_ms: 11_160,
                            total_ms: 18_000,
                            step: None,
                        };
                    }
                    model.update(cx, |m, cx| {
                        m.handle_event(AppEvent::Ui(UiEvent::Exports { jobs }), cx)
                    });
                }
            }
        })?;
        // The reads, the prediction (at once for a new clip, 50 ms for a change) and the
        // search of the longest selection (200 ms) end.
        cx.background_executor()
            .timer(Duration::from_millis(300))
            .await;
        Ok(())
    }

    async fn shoot(
        width: u32,
        height: u32,
        dark: bool,
        only: Option<&str>,
        start: Instant,
        cx: &mut AsyncApp,
    ) -> gpui::Result<Vec<String>> {
        let theme_name = if dark { "dark" } else { "light" };
        cx.update(|cx| {
            Theme::set(dark, cx);
        });
        let mock = mock(dark);
        let backend = Arc::clone(&mock);
        let first = super::clip_path(&mock, super::FIRST);
        let window: WindowHandle<AppView> = cx
            .update(|cx| {
                let model = cx.new(|cx| AppModel::new(quiet_app(backend), Startup::Quiet, cx));
                cx.open_window(hidden(width, height), move |window, cx| {
                    cx.new(|cx| {
                        AppView::new(model, Route::Editor { path: first }, false, window, cx)
                    })
                })
            })
            .await?;
        let any: AnyWindowHandle = window.into();
        let mut failures = Vec::new();
        let sized = shell::size_hidden_windows(width, height);
        if sized != 1 {
            failures.push(format!("{sized} hidden windows took the size, not 1"));
        }
        for _ in 0..100 {
            let ready = window.update(cx, |app, _, cx| {
                app.model().read(cx).config(cx).is_some()
                    && state(app, cx).is_some_and(|state| state.read(cx).card().is_some())
            })?;
            if ready {
                break;
            }
            cx.background_executor()
                .timer(Duration::from_millis(30))
                .await;
        }
        for (name, steps) in states() {
            if start.elapsed() > BUDGET {
                failures.push(format!("{width}x{height}: the run took too long"));
                break;
            }
            for step in &steps {
                run_step(step, window, &mock, cx).await?;
            }
            if only.is_some_and(|only| only != name) {
                continue;
            }
            let (image, quads, underlines, areas) = settled(any, cx).await?;
            let picture = format!("editor-export-{name}-{width}x{height}-{theme_name}");
            image.save(out_dir().join(format!("{picture}.png")))?;
            let found: Vec<String> =
                shot::hue_failures(image.as_raw(), image.width(), image.height(), &areas)
                    .into_iter()
                    .chain(shot::picture_failures(image.as_raw()))
                    .chain(shot::scene_failures_in(&quads, &underlines, &areas))
                    .map(|failure| format!("{picture}: {failure}"))
                    .collect();
            println!("{picture}: {} quads, {} failures", quads.len(), found.len());
            failures.extend(found);
            // A run of 1 state ends after its picture.
            if only.is_some() {
                break;
            }
        }
        any.update(cx, |_, window, _| window.remove_window())?;
        Ok(failures)
    }

    #[test]
    #[ignore]
    fn gpu_editor_export_pictures() {
        std::fs::create_dir_all(out_dir()).expect("scratch/gpui");
        let failures = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let found = Arc::clone(&failures);
        let start = Instant::now();
        let pick = std::env::var("FN8_EDITOR_EXPORT_GPU").unwrap_or_default();
        let runs: Vec<(u32, u32, bool, Option<&'static str>)> = [
            (1280, 800, true, None),
            (1280, 800, false, None),
            (2560, 1440, true, Some("save")),
        ]
        .into_iter()
        .filter(|(_, _, dark, _)| match pick.as_str() {
            "dark" => *dark,
            "light" => !*dark,
            _ => true,
        })
        .collect();
        gpui_platform::application()
            .with_assets(icons::Assets)
            .with_quit_mode(QuitMode::Explicit)
            .run(move |cx: &mut App| {
                kit::init(cx);
                kit::record_picture_areas(cx);
                shell::init(cx);
                let names = cx.text_system().all_font_names();
                Theme::set_font(theme::pick_font(&names), cx);
                cx.spawn(async move |cx| {
                    let mut all = Vec::new();
                    for (width, height, dark, only) in runs {
                        match shoot(width, height, dark, only, start, cx).await {
                            Ok(more) => all.extend(more),
                            Err(error) => all.push(format!("{width}x{height}: {error:#}")),
                        }
                    }
                    println!("gpu run: {:.1} s", start.elapsed().as_secs_f32());
                    found.lock().expect("the failures").extend(all);
                    cx.update(|cx| cx.quit());
                })
                .detach();
            });
        let failures = failures.lock().expect("the failures");
        assert!(failures.is_empty(), "{failures:#?}");
    }
}
