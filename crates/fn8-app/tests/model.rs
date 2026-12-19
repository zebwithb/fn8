//! The model and the shell with `MockBackend` on the test platform of GPUI (no GPU): the
//! writes of the config, the parts of the state, the order of the status replies, the top bar,
//! the keys of the shell, the kept screens and the demo.

mod common;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use common::{app, app_on, click, count_nodes, focused_name, keys, tree};
use fn8_app::model::{AppModel, PartKind};
use fn8_app::shell::{AppView, Route, ScreenId};
use fn8_types::config::BufferMode;
use fn8_types::events::RecorderState;
use fn8_ui::{
    AppEvent, Backend, ExportOutput, ExportState, ExportTarget, JobKind, MockBackend, QueuedExport,
    UiEvent,
};
use gpui::{AppContext as _, Entity, TestAppContext, VisualTestContext};

/// Settings > Capture with a mock backend.
fn settings(
    cx: &mut TestAppContext,
) -> (
    Arc<MockBackend>,
    Entity<AppModel>,
    Entity<AppView>,
    &mut VisualTestContext,
) {
    app(cx, Route::settings(Some("capture")), false)
}

#[gpui::test]
fn a_capture_change_reaches_write_config(cx: &mut TestAppContext) {
    let (mock, model, _, cx) = settings(cx);
    assert!(!mock.read_config().expect("config").capture.desktop);
    click(cx, "desktop");
    assert!(
        mock.read_config().expect("config").capture.desktop,
        "the click on Desktop wrote the config"
    );
    assert!(
        model.read_with(cx, |model, cx| model
            .config(cx)
            .expect("config")
            .capture
            .desktop),
        "the model shows the written config"
    );
    click(cx, "pointer");
    assert!(!mock.read_config().expect("config").capture.cursor);
    keys(cx, "space");
    assert!(
        mock.read_config().expect("config").capture.cursor,
        "Space on the focused switch"
    );
}

/// Change the config of `model` with `change`.
fn change(
    cx: &mut VisualTestContext,
    model: &Entity<AppModel>,
    change: impl FnOnce(&mut fn8_types::config::Config),
) {
    cx.update(|_, cx| model.update(cx, |model, cx| model.update_config(change, cx)));
}

#[gpui::test]
fn a_slow_write_loses_no_change(cx: &mut TestAppContext) {
    let (mock, model, _, cx) = settings(cx);
    // A: in flight. B: waits.
    change(cx, &model, |c| c.capture.desktop = true);
    change(cx, &model, |c| c.capture.cursor = false);
    // The background executor runs only when the test lets it: the write of A ends, and the
    // write of B starts, but B does not end yet.
    while model.read_with(cx, |model, _| model.config_writes()) < 2 {
        assert!(cx.executor().tick(), "the write of A ends");
    }
    // C before B ends.
    change(cx, &model, |c| c.capture.max_fps = 30);
    cx.run_until_parked();
    let stored = mock.read_config().expect("config");
    assert!(stored.capture.desktop, "A is stored");
    assert!(!stored.capture.cursor, "B is stored");
    assert_eq!(stored.capture.max_fps, 30, "C is stored");
    let shown = model.read_with(cx, |model, cx| model.config(cx).cloned().expect("config"));
    assert_eq!(shown, stored, "the window shows the stored config");
}

/// An entity that keeps 1 subscription for a test.
struct Watch(#[allow(dead_code)] gpui::Subscription);

#[gpui::test]
fn a_drag_of_40_steps_gives_few_writes_and_never_goes_back(cx: &mut TestAppContext) {
    let (mock, model, _, cx) = settings(cx);
    let shown: Rc<RefCell<Vec<u32>>> = Rc::default();
    let seen = Rc::clone(&shown);
    let observer = model.clone();
    let _watch = cx.update(|_, cx| {
        cx.new(|cx| {
            let model = observer.clone();
            Watch(AppModel::observe(
                &observer,
                PartKind::Config,
                cx,
                move |_: &mut Watch, cx| {
                    let fps = model
                        .read(cx)
                        .config(cx)
                        .map_or(0, |config| config.capture.max_fps);
                    seen.borrow_mut().push(fps);
                },
            ))
        })
    });
    let before = model.read_with(cx, |model, _| model.config_writes());
    // 40 changes of 1 drag: the writes of the backend end only between the changes that the
    // executor lets run (each 10th change).
    for fps in 41..=80u32 {
        change(cx, &model, move |c| c.capture.max_fps = fps);
        if fps % 10 == 0 {
            cx.executor().tick();
        }
    }
    cx.run_until_parked();
    let writes = model.read_with(cx, |model, _| model.config_writes()) - before;
    assert!(writes <= 3, "40 changes gave {writes} writes");
    assert_eq!(mock.read_config().expect("config").capture.max_fps, 80);
    let values = shown.borrow();
    assert!(
        values.windows(2).all(|pair| pair[1] >= pair[0]),
        "the shown value went back: {values:?}"
    );
    assert_eq!(values.last(), Some(&80));
}

/// A running job of the export queue at `percent`.
fn job(percent: u32) -> QueuedExport {
    QueuedExport {
        id: 1,
        clip_path: "C:/Users/Sam/Videos/fn8/Valorant.mp4".into(),
        target: ExportTarget::Fit20Mb,
        keyframe_copy: false,
        output: ExportOutput::SaveAsNew,
        state: ExportState::Running {
            done_ms: percent * 100,
            total_ms: 10_000,
            step: None,
        },
        added_unix_ms: 0,
        run_now: false,
        kind: JobKind::Export,
    }
}

#[gpui::test]
fn an_export_step_notifies_only_the_observers_of_the_jobs(cx: &mut TestAppContext) {
    let (_, model, _, cx) = settings(cx);
    let counts: Rc<[Cell<u32>; 5]> = Rc::default();
    let kinds = [
        PartKind::Status,
        PartKind::Config,
        PartKind::Jobs,
        PartKind::Snack,
        PartKind::Popups,
    ];
    let watched = model.clone();
    let seen = Rc::clone(&counts);
    let _watch = cx.update(|_, cx| {
        cx.new(|cx| {
            kinds
                .iter()
                .enumerate()
                .map(|(index, kind)| {
                    let seen = Rc::clone(&seen);
                    AppModel::observe(&watched, *kind, cx, move |_: &mut Vec<_>, _| {
                        seen[index].set(seen[index].get() + 1);
                    })
                })
                .collect::<Vec<_>>()
        })
    });
    let send = |cx: &mut VisualTestContext, jobs: Vec<QueuedExport>| {
        cx.update(|_, cx| {
            model.update(cx, |model, cx| {
                model.handle_event(AppEvent::Ui(UiEvent::Exports { jobs }), cx);
            });
        });
        cx.run_until_parked();
    };
    send(cx, vec![job(10)]);
    send(cx, vec![job(11)]);
    let observed: Vec<u32> = counts.iter().map(Cell::get).collect();
    assert_eq!(
        observed,
        [0, 0, 2, 0, 0],
        "status, config, jobs, snack, popups"
    );
    send(cx, vec![job(11)]);
    assert_eq!(counts[2].get(), 2, "the same jobs notify nobody");
}

#[gpui::test]
fn buffer_mode_clicks_end_in_the_last_one(cx: &mut TestAppContext) {
    let (mock, model, _, cx) = settings(cx);
    for mode in [BufferMode::Off, BufferMode::On, BufferMode::Off] {
        cx.update(|_, cx| model.update(cx, |model, cx| model.set_buffer_mode(mode, cx)));
    }
    cx.run_until_parked();
    assert_eq!(
        mock.status().expect("status").expect("running").buffer_mode,
        BufferMode::Off,
        "the recorder ends in the last mode"
    );
    let shown = model.read_with(cx, |model, cx| {
        model.status(cx).flatten().map(|status| status.buffer_mode)
    });
    assert_eq!(shown, Some(BufferMode::Off), "the top bar shows it");
}

#[gpui::test]
fn a_status_event_changes_the_top_bar(cx: &mut TestAppContext) {
    let (_, model, _, cx) = settings(cx);
    assert!(
        tree(cx).contains("Buffering: Valorant"),
        "the status of the mock"
    );
    let mut status = fn8_ui::backend::sample_status();
    status.state = RecorderState::Off;
    status.game = None;
    status.buffer_mode = BufferMode::Off;
    let send = |cx: &mut VisualTestContext, status| {
        cx.update(|_, cx| {
            model.update(cx, |model, cx| {
                model.handle_event(AppEvent::Ui(UiEvent::Status { status }), cx)
            });
        });
        cx.run_until_parked();
    };
    send(cx, Some(status));
    assert!(tree(cx).contains("Off. The buffer stays off until you select Auto or On."));
    send(cx, None);
    let shown = tree(cx);
    assert!(
        shown.contains("fn8 starts the recorder again."),
        "a recorder that leaves shows Restarting"
    );
    assert_eq!(
        count_nodes(cx, "Button", Some("Start")),
        0,
        "no Start while it restarts"
    );
    // The poll asks for the status while the recorder does not run: the mock runs again.
    cx.executor()
        .advance_clock(fn8_app::model::STATUS_POLL + Duration::from_millis(100));
    cx.run_until_parked();
    assert!(
        tree(cx).contains("Buffering: Valorant"),
        "the poll read the status of the recorder"
    );
}

#[gpui::test]
fn a_cell_of_the_top_bar_asks_the_backend(cx: &mut TestAppContext) {
    let (mock, _, _, cx) = settings(cx);
    click(cx, "buffer-mode-segment-2");
    assert_eq!(
        mock.status().expect("status").expect("running").buffer_mode,
        BufferMode::On
    );
    click(cx, "buffer-mode-segment-0");
    assert!(
        tree(cx).contains("Off. The buffer stays off until you select Auto or On."),
        "the cell moved with the reply"
    );
}

#[gpui::test]
fn the_section_list_moves_with_the_arrow_keys(cx: &mut TestAppContext) {
    let (_, _, _, cx) = settings(cx);
    click(cx, "section-capture");
    keys(cx, "down");
    assert!(
        tree(cx).contains("\"AUDIO\""),
        "Down opens the next section"
    );
    assert_eq!(
        focused_name(cx).as_deref(),
        Some("Audio"),
        "the focus follows"
    );
    keys(cx, "up up");
    assert!(tree(cx).contains("\"CLIP\""));
    keys(cx, "up");
    assert!(tree(cx).contains("\"APP\""), "Up wraps to the last section");
}

#[gpui::test]
fn tab_reaches_the_top_bar_and_the_keys_list_opens(cx: &mut TestAppContext) {
    let (_, model, _, cx) = settings(cx);
    keys(cx, "tab");
    assert_eq!(
        focused_name(cx).as_deref(),
        Some("Library"),
        "the first Tab stop"
    );
    keys(cx, "shift-/");
    assert!(
        model.read_with(cx, |model, cx| model.popups(cx).keys),
        "? opens the Keys list"
    );
    assert!(tree(cx).contains("\"Keys\""));
    keys(cx, "escape");
    assert!(
        !model.read_with(cx, |model, cx| model.popups(cx).keys),
        "Esc closes it"
    );
}

#[gpui::test]
fn the_keys_reach_an_open_menu_first(cx: &mut TestAppContext) {
    let (_, model, _, cx) = settings(cx);
    click(cx, "max-fps");
    assert_eq!(count_nodes(cx, "Menu", None), 1, "the menu is open");
    // Esc closes the menu while the Keys list is open, and the Keys list stays.
    cx.update(|_, cx| model.update(cx, |model, cx| model.toggle_keys(cx)));
    cx.run_until_parked();
    keys(cx, "escape");
    assert_eq!(count_nodes(cx, "Menu", None), 0, "Esc closed the menu");
    assert!(
        model.read_with(cx, |model, cx| model.popups(cx).keys),
        "the Keys list stays"
    );
    // Tab closes the menu and the focus is on the opener.
    keys(cx, "down");
    assert_eq!(count_nodes(cx, "Menu", None), 1, "Down opened the menu");
    keys(cx, "tab");
    assert_eq!(count_nodes(cx, "Menu", None), 0, "Tab closed the menu");
    assert_eq!(
        focused_name(cx).as_deref(),
        Some("Max FPS"),
        "the focus is on the opener"
    );
    // `q` in the menu does not open the queue.
    keys(cx, "down q");
    assert!(
        !model.read_with(cx, |model, cx| model.popups(cx).queue),
        "q reached the menu"
    );
}

#[gpui::test]
fn a_screen_keeps_its_view(cx: &mut TestAppContext) {
    let (_, _, view, cx) = settings(cx);
    let first = view.read_with(cx, |view, _| {
        view.screen_view(ScreenId::Settings)
            .map(|view| view.entity_id())
    });
    click(cx, "section-audio");
    cx.update(|window, cx| view.update(cx, |app, cx| app.navigate(Route::Library, window, cx)));
    cx.update(|window, cx| {
        view.update(cx, |app, cx| {
            app.navigate(Route::settings(None), window, cx)
        })
    });
    cx.run_until_parked();
    let again = view.read_with(cx, |view, _| {
        view.screen_view(ScreenId::Settings)
            .map(|view| view.entity_id())
    });
    assert!(first.is_some());
    assert_eq!(first, again, "the same view of Settings");
    assert!(tree(cx).contains("\"AUDIO\""), "the section that was open");
}

#[gpui::test]
fn the_bars_frame_the_screen(cx: &mut TestAppContext) {
    for route in [Route::settings(Some("capture")), Route::Setup { step: 1 }] {
        let (_, _, _, cx) = app(cx, route.clone(), false);
        cx.simulate_resize(gpui::size(gpui::px(1280.0), gpui::px(800.0)));
        cx.run_until_parked();
        let window = cx.update(|window, _| window.viewport_size());
        let top = cx.debug_bounds("topbar").expect("the top bar");
        let bottom = cx.debug_bounds("statusbar").expect("the status bar");
        assert_eq!(
            top.origin.y,
            gpui::px(0.0),
            "{route:?}: the top bar is at the top"
        );
        assert_eq!(
            top.size.height,
            gpui::px(40.0),
            "{route:?}: the top bar height"
        );
        assert_eq!(top.size.width, window.width, "{route:?}: the top bar width");
        assert_eq!(
            bottom.bottom(),
            window.height,
            "{route:?}: the status bar is at the bottom"
        );
        assert_eq!(
            bottom.size.width, window.width,
            "{route:?}: the status bar width"
        );
    }
}

#[gpui::test]
fn the_first_run_shows_setup_only(cx: &mut TestAppContext) {
    let (_, _, _, cx) = app(cx, Route::Setup { step: 1 }, false);
    let shown = tree(cx);
    assert!(shown.contains("\"Setup\""), "the title Setup");
    assert_eq!(count_nodes(cx, "Link", Some("Settings")), 0, "no tabs");
    assert_eq!(count_nodes(cx, "Button", Some("Keys")), 0, "no Keys button");
}

#[gpui::test]
fn the_demo_has_the_tab_kit(cx: &mut TestAppContext) {
    let (_, _, view, cx) = app(cx, Route::Library, true);
    assert_eq!(
        count_nodes(cx, "Link", Some("Kit")),
        1,
        "the demo has the tab Kit"
    );
    click(cx, "tab-kit");
    assert_eq!(
        view.read_with(cx, |view, _| view.route().clone()),
        Route::Kit
    );
}

#[gpui::test]
fn the_app_has_no_tab_kit(cx: &mut TestAppContext) {
    let (_, _, view, cx) = app(cx, Route::Library, false);
    assert_eq!(count_nodes(cx, "Link", Some("Kit")), 0, "no tab Kit");
    cx.update(|window, cx| view.update(cx, |app, cx| app.navigate(Route::Kit, window, cx)));
    assert_eq!(
        view.read_with(cx, |view, _| view.route().clone()),
        Route::Library,
        "the route Kit does not open"
    );
}

/// The number of the last frame that the window drew (the accessibility tree counts each
/// frame while it is active). It draws nothing itself.
fn frame_number(cx: &mut VisualTestContext) -> u64 {
    let json = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("an accessibility tree");
    let tree: serde_json::Value = serde_json::from_str(&json).expect("JSON");
    tree["frame"]["frame_number"]
        .as_u64()
        .expect("a frame number")
}

#[gpui::test]
fn an_idle_window_draws_no_frame_in_10_s(cx: &mut TestAppContext) {
    let mock = Arc::new(MockBackend::new());
    let (_, model, _, cx) = app_on(cx, mock, Route::settings(Some("capture")), false);
    cx.simulate_accessibility_activation();
    cx.run_until_parked();
    // The snackbar of the first page and its timer end first.
    cx.executor().advance_clock(Duration::from_secs(10));
    cx.run_until_parked();
    let before = frame_number(cx);
    cx.executor().advance_clock(Duration::from_secs(10));
    cx.run_until_parked();
    assert_eq!(
        frame_number(cx),
        before,
        "an idle window drew frames in 10 s"
    );
    // The count sees a frame: a change of the model draws 1.
    cx.update(|_, cx| model.update(cx, |model, cx| model.toggle_keys(cx)));
    cx.run_until_parked();
    assert_eq!(frame_number(cx), before + 1, "a change draws 1 frame");
}

#[gpui::test]
fn the_model_drops_the_events_after_it_ends(cx: &mut TestAppContext) {
    let mock = Arc::new(MockBackend::new());
    let model = common::model(cx, Arc::clone(&mock));
    let weak = model.downgrade();
    drop(model);
    cx.run_until_parked();
    assert!(
        weak.upgrade().is_none(),
        "the sink holds no strong reference to the model"
    );
}
