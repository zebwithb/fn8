//! The model and the shell with `MockBackend` on the test platform of GPUI (no GPU): the
//! writes of the config, the parts of the state, the order of the status replies, the top bar,
//! the keys of the shell, the kept screens and the demo.

mod common;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use common::{
    EditorApp, app, app_on, click, count_nodes, editor_app, editor_state, focused_name, keys, tree,
};
use fn8_app::model::{AppModel, PartKind};
use fn8_app::shell::{AppView, Route, ScreenId};
use fn8_types::config::BufferMode;
use fn8_types::events::RecorderState;
use fn8_types::ipc::Status;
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
fn tab_reaches_the_screen_and_the_keys_list_opens(cx: &mut TestAppContext) {
    let (_, model, _, cx) = settings(cx);
    // The open screen has the focus: the first Tab stop is in the screen (its section list),
    // and Shift+Tab goes back to the top bar.
    keys(cx, "tab");
    assert_eq!(
        focused_name(cx).as_deref(),
        Some("Capture"),
        "the first Tab stop of the screen"
    );
    keys(cx, "shift-tab");
    assert!(
        focused_name(cx).is_some(),
        "Shift+Tab reaches a control before it"
    );
    keys(cx, "?");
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

// ---------- WP-GP0G: the second fix round ----------

use fn8_app::gallery::Gallery;
use fn8_app::kit::{ScrollArea, TextInput, TextInputEvent};
use fn8_app::model::{RealCall, ScreenData, Startup, quiet_app, ungated_methods};
use fn8_app::screens::editor::{EditorEvent, EditorState};
use fn8_app::screens::settings::{
    SaveSection, Section, SectionEntry, SectionOrder, SettingsView, fill_list, use_sections,
};
use fn8_app::shell;
use gpui::{Focusable as _, ScrollDelta, ScrollEvent, point, px, size};

/// Navigate the window of `view` to `route`.
fn go(cx: &mut VisualTestContext, view: &Entity<AppView>, route: Route) {
    cx.update(|window, cx| view.update(cx, |app, cx| app.navigate(route, window, cx)));
    cx.run_until_parked();
}

/// The text of the open snackbar and its detail.
fn snack_text(cx: &mut VisualTestContext, model: &Entity<AppModel>) -> Option<(String, String)> {
    model.read_with(cx, |model, cx| {
        model.snack(cx).map(|snack| {
            (
                snack.text.to_string(),
                snack.detail.clone().unwrap_or_default().to_string(),
            )
        })
    })
}

#[gpui::test]
fn the_first_theme_applies_the_frame_dark_and_light(cx: &mut TestAppContext) {
    for dark in [true, false] {
        // The app sets the font first: the global theme is dark before the window follows
        // the config.
        cx.update(|cx| fn8_app::theme::Theme::set_font("Consolas".into(), cx));
        let mock = Arc::new(common::themed_mock(dark));
        let (_, _, view, cx) = app_on(cx, mock, Route::settings(Some("capture")), false);
        let (frame, applies) = view.read_with(cx, |view, _| view.frame_style());
        assert_eq!(
            frame,
            Some(dark),
            "the frame of the first theme (dark: {dark})"
        );
        assert!(applies >= 1, "the frame was applied");
        // A config with the same theme applies no frame again.
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |view, _| view.frame_style().1), applies);
    }
}

/// The gallery of a demo window of 2560 x 4000, with the motion off.
fn kit(
    cx: &mut TestAppContext,
) -> (
    Entity<AppModel>,
    Entity<AppView>,
    Entity<Gallery>,
    &mut VisualTestContext,
) {
    kit_with(cx, false)
}

/// The gallery of a demo window of 2560 x 4000, with the motion on (as Windows has it for the
/// owner) or off.
fn kit_with(
    cx: &mut TestAppContext,
    motion: bool,
) -> (
    Entity<AppModel>,
    Entity<AppView>,
    Entity<Gallery>,
    &mut VisualTestContext,
) {
    let (_, model, view, cx) = app(cx, Route::Kit, true);
    cx.simulate_resize(size(px(2560.0), px(4000.0)));
    cx.update(|_, cx| cx.set_reduce_motion(!motion));
    cx.run_until_parked();
    let gallery = view
        .read_with(cx, |view, _| view.screen_view(ScreenId::Kit).cloned())
        .expect("the gallery")
        .downcast::<Gallery>()
        .expect("a gallery view");
    (model, view, gallery, cx)
}

/// Let a motion of the kit (a shutter, a pill, a snackbar) end and draw.
fn settle(cx: &mut VisualTestContext) {
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

#[gpui::test]
fn no_control_of_the_demo_opens_by_itself(cx: &mut TestAppContext) {
    let (_, _, _, cx) = kit(cx);
    assert_eq!(count_nodes(cx, "Menu", None), 0, "no menu is open");
    assert_eq!(count_nodes(cx, "Tooltip", None), 0, "no tip is open");
    // A press outside and a second frame keep it so.
    let at = common::center(cx, "b-copy");
    cx.simulate_click(point(at.x + px(600.0), at.y), gpui::Modifiers::none());
    cx.run_until_parked();
    assert_eq!(count_nodes(cx, "Menu", None), 0);
}

#[gpui::test]
fn each_live_control_of_the_kit_reacts(cx: &mut TestAppContext) {
    let (model, _, gallery, cx) = kit_with(cx, true);
    let values = |cx: &mut VisualTestContext| gallery.read_with(cx, |g, _| g.values().clone());
    let start = values(cx);
    click(cx, "s-desktop");
    assert!(values(cx).desktop, "the switch switches");
    click(cx, "g-buffer-segment-2");
    assert_ne!(values(cx).buffer, start.buffer, "the segment selects");
    click(cx, "sel-length");
    settle(cx);
    click(cx, "sel-length-menu-item-1");
    settle(cx);
    assert_eq!(values(cx).length, 60, "the select selects");
    assert_eq!(count_nodes(cx, "Menu", None), 0, "the menu closed");
    // The long list with the motion on: a letter goes to the next item with it, Enter
    // chooses it.
    click(cx, "sel-game");
    settle(cx);
    keys(cx, "m enter");
    settle(cx);
    assert_eq!(
        fn8_app::gallery::GAMES[values(cx).game],
        "Marvel Rivals",
        "a letter in the list"
    );
    click(cx, "sl-volume");
    keys(cx, "right");
    assert_ne!(values(cx).volume, start.volume, "the slider moves");
    click(cx, "lists-tab-1");
    assert_eq!(values(cx).list, "highlights", "the list tabs change");
    click(cx, "more-button");
    settle(cx);
    click(cx, "more-menu-item-0");
    settle(cx);
    assert_eq!(
        snack_text(cx, &model).map(|(text, _)| text).as_deref(),
        Some("Rename"),
        "a menu item shows a snackbar with its name"
    );
    // Each button of the live rows shows a snackbar with its name.
    for (id, name) in [
        ("b-copy", "Copy"),
        ("b-icon", "Save"),
        ("b-primary", "Export"),
        ("b-quiet", "Cancel"),
        ("b-large", "Start"),
        ("b-small", "Keys"),
        ("i-star", "Favorite"),
        ("i-quiet", "Close"),
    ] {
        click(cx, id);
        assert_eq!(
            snack_text(cx, &model).map(|(text, _)| text).as_deref(),
            Some(name),
            "the button {id} shows a snackbar with its name"
        );
    }
    click(cx, "in-search");
    cx.simulate_input("Ascent");
    let typed = gallery.read_with(cx, |g, cx| g.inputs().0.read(cx).text().to_string());
    assert_eq!(typed, "Ascent", "the text input takes text");
}

#[gpui::test]
fn the_keys_work_after_a_change_of_the_screen(cx: &mut TestAppContext) {
    let (_, model, view, cx) = app(cx, Route::settings(Some("capture")), true);
    click(cx, "section-audio");
    keys(cx, "ctrl-1");
    assert_eq!(
        view.read_with(cx, |view, _| view.route().clone()),
        Route::Library
    );
    keys(cx, "?");
    assert!(
        model.read_with(cx, |model, cx| model.popups(cx).keys),
        "? after Ctrl+1 opens the Keys list"
    );
    keys(cx, "escape ctrl-, q");
    assert!(
        model.read_with(cx, |model, cx| model.popups(cx).queue),
        "Q after Ctrl+, opens the queue"
    );
    keys(cx, "q");
    // From a focused text input of the tab Kit.
    go(cx, &view, Route::Kit);
    cx.simulate_resize(size(px(2560.0), px(4000.0)));
    cx.run_until_parked();
    click(cx, "in-search");
    keys(cx, "ctrl-,");
    assert!(matches!(
        view.read_with(cx, |view, _| view.route().clone()),
        Route::Settings { .. }
    ));
    keys(cx, "?");
    assert!(
        model.read_with(cx, |model, cx| model.popups(cx).keys),
        "? after Ctrl+, from a text input"
    );
    keys(cx, "escape tab");
    assert!(focused_name(cx).is_some(), "Tab reaches a control");
}

#[gpui::test]
fn each_screen_has_the_focus_when_it_opens(cx: &mut TestAppContext) {
    let (_, model, view, cx) = app(cx, Route::Library, true);
    let routes = [
        Route::settings(Some("capture")),
        Route::Editor {
            path: "C:/Users/Sam/Videos/fn8/Valorant.mp4".into(),
        },
        Route::Kit,
        Route::Library,
    ];
    for route in routes {
        let screen = route.screen();
        go(cx, &view, route);
        let focused = cx.update(|window, cx| {
            view.read(cx)
                .screen_focus(screen)
                .is_some_and(|focus| focus.is_focused(window))
        });
        assert!(focused, "{screen:?} has the focus");
        keys(cx, "?");
        assert!(
            model.read_with(cx, |model, cx| model.popups(cx).keys),
            "{screen:?}: the keys reach the screen and the shell"
        );
        keys(cx, "escape");
    }
}

#[gpui::test]
fn esc_closes_the_keys_list_before_the_tip_of_a_help_glyph(cx: &mut TestAppContext) {
    let (_, model, _, cx) = settings(cx);
    keys(cx, "?");
    let mut found = false;
    for _ in 0..40 {
        keys(cx, "tab");
        if focused_name(cx).is_some_and(|name| name.starts_with("Help:")) {
            found = true;
            break;
        }
    }
    assert!(found, "Tab reaches a help glyph");
    assert_eq!(count_nodes(cx, "Tooltip", None), 1, "its tip shows");
    // `App.svelte` line 64 takes Esc on the window before the glyph: the Keys list closes
    // first.
    keys(cx, "escape");
    assert!(
        !model.read_with(cx, |model, cx| model.popups(cx).keys),
        "the first Esc closes the Keys list"
    );
    assert_eq!(count_nodes(cx, "Tooltip", None), 1, "the tip stays");
    keys(cx, "escape");
    assert_eq!(
        count_nodes(cx, "Tooltip", None),
        0,
        "the next Esc hides the tip"
    );
    let glyph = focused_name(cx);
    keys(cx, "tab");
    assert_ne!(focused_name(cx), glyph, "Tab leaves the glyph");
}

#[gpui::test]
fn esc_and_a_press_outside_close_the_queue(cx: &mut TestAppContext) {
    let (_, model, _, cx) = settings(cx);
    let open = |cx: &mut VisualTestContext| model.read_with(cx, |model, cx| model.popups(cx).queue);
    keys(cx, "q");
    assert!(open(cx), "Q opens the queue");
    keys(cx, "escape");
    assert!(!open(cx), "Esc closes the queue");
    keys(cx, "q");
    // A press on the status bar leaves it to the Queue button there.
    click(cx, "statusbar");
    assert!(open(cx), "a press on the status bar keeps the queue");
    click(cx, "section-audio");
    assert!(!open(cx), "a press outside closes the queue");
}

#[gpui::test]
fn a_close_writes_the_newest_config(cx: &mut TestAppContext) {
    common::init(cx);
    let mock = Arc::new(MockBackend::new());
    let app = quiet_app(Arc::clone(&mock));
    let model = cx.new(|cx| AppModel::new(Arc::clone(&app), Startup::Quiet, cx));
    cx.run_until_parked();
    let flush = model.read_with(cx, |model, _| model.config_flush());
    // A: its write is in flight and has not run; B waits for it.
    cx.update(|cx| {
        model.update(cx, |model, cx| {
            model.update_config(|c| c.capture.desktop = true, cx);
            model.update_config(|c| c.capture.max_fps = 30, cx);
        });
    });
    assert!(
        !mock.read_config().expect("config").capture.desktop,
        "A did not run yet"
    );
    // The window closes now: the shell ends the app.
    shell::end_app(&app, Some(&flush), None);
    let stored = mock.read_config().expect("config");
    assert!(stored.capture.desktop, "A is stored");
    assert_eq!(stored.capture.max_fps, 30, "B is stored");
    // The write of A that was in flight ends later and does not go back.
    cx.run_until_parked();
    let stored = mock.read_config().expect("config");
    assert_eq!(stored.capture.max_fps, 30, "B stays");
}

#[gpui::test]
fn a_close_during_a_slow_write_waits_for_it_and_writes_the_newest_config(cx: &mut TestAppContext) {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Instant;
    common::init(cx);
    let mock = Arc::new(MockBackend::new());
    let app = quiet_app(Arc::clone(&mock));
    let model = cx.new(|cx| AppModel::new(Arc::clone(&app), Startup::Quiet, cx));
    cx.run_until_parked();
    let flush = model.read_with(cx, |model, _| model.config_flush());
    // A: its write starts and is slow; B waits for it.
    cx.update(|cx| {
        model.update(cx, |model, cx| {
            model.update_config(|c| c.capture.desktop = true, cx);
            model.update_config(|c| c.capture.max_fps = 30, cx);
        });
    });
    // Another job of the backend holds the backend for 300 ms (the mock calls the progress of
    // an export with its lock held), so the write of A waits inside the backend: a slow disk.
    let clip = mock
        .list_clips(&fn8_ui::ClipFilter::default())
        .expect("the mock clips")
        .remove(0)
        .meta;
    let task = fn8_ui::ExportTask {
        request: fn8_ui::ExportRequest {
            clip_path: clip.path.clone(),
            edits: fn8_types::edit::ClipEdits::new(clip.duration_ms),
            target: ExportTarget::Fit20Mb,
            copy_to_clipboard: false,
            keyframe_copy: false,
            output: ExportOutput::Save,
        },
        settings: mock.read_config().expect("the config"),
    };
    let held = Arc::new(AtomicBool::new(false));
    let released: Arc<std::sync::Mutex<Option<Instant>>> = Arc::default();
    let slow = {
        let (mock, held, released) = (Arc::clone(&mock), Arc::clone(&held), Arc::clone(&released));
        std::thread::spawn(move || {
            let progress = |done: f32| {
                if done == 0.0 {
                    held.store(true, Ordering::SeqCst);
                    std::thread::sleep(Duration::from_millis(300));
                    *released.lock().expect("a lock") = Some(Instant::now());
                }
            };
            mock.run_export(&task, &progress, &AtomicBool::new(false))
                .expect("the export");
        })
    };
    while !held.load(Ordering::SeqCst) {
        std::thread::yield_now();
    }
    // The window closes 100 ms into the write of A: the end of the app writes the newest
    // config on its thread (`ConfigFlush::flush`, the config part of `shell::end_app`).
    let close = {
        let (app, flush) = (Arc::clone(&app), Arc::clone(&flush));
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            flush.flush(&app);
            Instant::now()
        })
    };
    // The thread of the window runs the write of A now; it waits inside the backend.
    cx.run_until_parked();
    let closed = close.join().expect("the close");
    slow.join().expect("the slow job");
    let released = released.lock().expect("a lock").expect("the hold ended");
    assert!(
        closed >= released,
        "the close did not wait for the slow write"
    );
    cx.run_until_parked();
    let stored = mock.read_config().expect("config");
    assert!(stored.capture.desktop, "A is stored");
    assert_eq!(stored.capture.max_fps, 30, "B is stored after the slow A");
    let shown = model.read_with(cx, |model, cx| model.config(cx).cloned());
    assert_eq!(
        shown.map(|c| c.capture.max_fps),
        Some(30),
        "the window went back"
    );
}

/// A mock backend with a config file in a new temp folder `name`, and the file.
fn mock_with_file(name: &str) -> (Arc<MockBackend>, std::path::PathBuf) {
    let folder = std::env::temp_dir().join(format!("fn8-app-{name}-{}", std::process::id()));
    std::fs::remove_dir_all(&folder).ok();
    std::fs::create_dir_all(&folder).expect("the temp folder");
    let file = folder.join("config.toml");
    let mock = Arc::new(MockBackend::with_config_path(
        file.clone(),
        Arc::new(fn8_ui::RecordingRecycler::new()),
    ));
    let config = mock.read_config().expect("the default config");
    mock.write_config(&config).expect("the first file");
    (mock, file)
}

#[gpui::test]
fn a_failed_write_is_taken_back_and_a_close_does_not_write_it(cx: &mut TestAppContext) {
    common::init(cx);
    let (mock, file) = mock_with_file("failed-write");
    let app = quiet_app(Arc::clone(&mock));
    let model = cx.new(|cx| AppModel::new(Arc::clone(&app), Startup::Quiet, cx));
    cx.run_until_parked();
    let flush = model.read_with(cx, |model, _| model.config_flush());
    let before = mock.read_config().expect("config");
    // Another program holds the file: the write of the config fails (its `.part` file is a
    // folder), and a read still works.
    let part = file.with_extension("toml.part");
    std::fs::create_dir_all(&part).expect("a folder in the way");
    cx.update(|cx| {
        model.update(cx, |model, cx| {
            model.update_config(|c| c.capture.desktop = !before.capture.desktop, cx)
        })
    });
    cx.run_until_parked();
    let (shown, not_saved) = model.read_with(cx, |model, cx| {
        (model.config(cx).cloned(), model.config_not_saved(cx))
    });
    assert!(not_saved, "Settings not saved");
    assert_eq!(
        shown.as_ref(),
        Some(&before),
        "the window took the file back"
    );
    // The other program lets the file go, and the user closes fn8.
    std::fs::remove_dir_all(&part).expect("the folder goes");
    shell::end_app(&app, Some(&flush), None);
    let stored = mock.read_config().expect("config");
    std::fs::remove_dir_all(file.parent().expect("the folder")).ok();
    assert_eq!(
        stored, before,
        "the close wrote the change that the window took back"
    );
}

#[gpui::test]
fn a_read_of_the_config_keeps_a_change_of_the_backend(cx: &mut TestAppContext) {
    let (mock, model, _, cx) = settings(cx);
    // The backend changes a value by itself (`Remove` of the speech model turns `Auto
    // subtitles` off), and the model reads the config again.
    let mut config = mock.read_config().expect("config");
    config.subtitles.auto = !config.subtitles.auto;
    let auto = config.subtitles.auto;
    mock.write_config(&config).expect("the backend writes");
    cx.update(|_, cx| model.update(cx, |model, cx| model.reload_config(cx)));
    cx.run_until_parked();
    let shown = model.read_with(cx, |m, cx| m.config(cx).map(|c| c.subtitles.auto));
    assert_eq!(
        shown,
        Some(auto),
        "the window shows the value of the backend"
    );
    // The next change does not write the old value back.
    change(cx, &model, |c| c.capture.desktop = true);
    cx.run_until_parked();
    let stored = mock.read_config().expect("config");
    assert_eq!(stored.subtitles.auto, auto, "the old value came back");
    assert!(stored.capture.desktop);
    // A read behind a write in flight: it comes after the write.
    change(cx, &model, |c| c.capture.max_fps = 30);
    cx.update(|_, cx| model.update(cx, |model, cx| model.reload_config(cx)));
    cx.run_until_parked();
    let shown = model.read_with(cx, |m, cx| m.config(cx).cloned());
    let stored = mock.read_config().expect("config");
    assert_eq!(stored.capture.max_fps, 30);
    assert_eq!(
        shown,
        Some(stored),
        "the read shows the file after the write"
    );
}

#[gpui::test]
fn the_demo_makes_no_real_call(cx: &mut TestAppContext) {
    let (_, model, _, cx) = app(cx, Route::Library, true);
    let ran = Arc::new(std::sync::atomic::AtomicBool::new(false));
    for call in RealCall::ALL {
        let flag = Arc::clone(&ran);
        let before = model.read_with(cx, |model, cx| model.snack_id(cx));
        let task = cx.update(|_, cx| {
            model.update(cx, |model, cx| {
                model.real(call, cx, move |_| {
                    flag.store(true, std::sync::atomic::Ordering::SeqCst)
                })
            })
        });
        assert!(task.is_none(), "{call:?} runs in the demo");
        if call.is_read() {
            // A read that a screen makes when it opens shows no snackbar.
            assert_eq!(
                model.read_with(cx, |model, cx| model.snack_id(cx)),
                before,
                "{call:?} showed a snackbar"
            );
            continue;
        }
        assert_eq!(
            snack_text(cx, &model),
            Some(("Not in demo".to_owned(), call.label().to_owned())),
            "{call:?} names its action"
        );
    }
    cx.run_until_parked();
    assert!(!ran.load(std::sync::atomic::Ordering::SeqCst));
    // The reads give the sample data of the demo, with no snackbar.
    let before = model.read_with(cx, |model, cx| model.snack_id(cx));
    let reads = cx.update(|_, cx| {
        model.update(cx, |model, cx| {
            (
                model.scan_games(cx),
                model.game_programs(cx),
                model.running_programs(cx),
                model.log_folder(cx),
            )
        })
    });
    /// The counts of the sample reads: games, programs, running programs, the log folder.
    type Reads = Option<(usize, usize, usize, bool)>;
    let got: Rc<RefCell<Reads>> = Rc::default();
    let put = Rc::clone(&got);
    cx.update(|_, cx| {
        cx.spawn(async move |_| {
            let (games, programs, running, logs) = reads;
            let games = games.await.map_or(0, |scan| scan.games.len());
            let programs = programs.await.map_or(0, |list| list.len());
            let running = running.await.map_or(0, |list| list.len());
            let logs = logs.await.is_ok_and(|folder| folder.ends_with("logs"));
            *put.borrow_mut() = Some((games, programs, running, logs));
        })
        .detach()
    });
    cx.run_until_parked();
    let (games, programs, running, logs) = got.borrow().expect("the reads ended");
    assert_eq!((games, programs), (10, 3), "the sample games and programs");
    assert!(running > 0 && logs, "the sample programs and log folder");
    assert_eq!(
        model.read_with(cx, |model, cx| model.snack_id(cx)),
        before,
        "a read showed a snackbar"
    );
    cx.run_until_parked();
    assert!(!ran.load(std::sync::atomic::Ordering::SeqCst));
    // The pickers and the drag take the window and also stop.
    let picked = cx.update(|window, cx| {
        model.update(cx, |model, cx| {
            model.choose_folder(None, window, cx).is_some()
                || model.choose_program(window, cx).is_some()
        })
    });
    assert!(!picked, "no picker in the demo");
    cx.update(|window, cx| {
        model.update(cx, |model, cx| model.drag_out(Vec::new(), window, cx));
    });
    assert_eq!(
        snack_text(cx, &model).map(|(_, detail)| detail).as_deref(),
        Some("Drag")
    );
    let checks = cx.update(|_, cx| model.update(cx, |model, cx| model.start_update_checks(cx)));
    assert!(!checks, "the demo never checks for an update");
    // The marks of the window stay in memory: a quiet model has no file for them.
    assert_eq!(
        model.read_with(cx, |model, _| model.marks_file().map(|f| f.to_path_buf())),
        None
    );
}

#[gpui::test]
fn a_quiet_model_gives_an_empty_game_list_or_a_scan_error_on_request(cx: &mut TestAppContext) {
    let (_, model, _, cx) = app(cx, Route::Library, true);
    let scan = |cx: &mut VisualTestContext| {
        let task = cx.update(|_, cx| model.update(cx, |model, cx| model.scan_games(cx)));
        let got: Rc<RefCell<Option<Result<usize, String>>>> = Rc::default();
        let put = Rc::clone(&got);
        cx.update(|_, cx| {
            cx.spawn(async move |_| {
                *put.borrow_mut() = Some(task.await.map(|scan| scan.games.len()));
            })
            .detach()
        });
        cx.run_until_parked();
        got.borrow_mut().take().expect("the scan ended")
    };
    assert_eq!(scan(cx), Ok(10), "the sample games");
    let empty = fn8_ui::GameScan {
        games: Vec::new(),
        missing_folders: Vec::new(),
    };
    cx.update(|_, cx| model.update(cx, |model, _| model.set_sample_games(Ok(empty))));
    assert_eq!(scan(cx), Ok(0), "an empty list");
    cx.update(|_, cx| {
        model.update(cx, |model, _| {
            model.set_sample_games(Err("Steam is locked".to_owned()))
        })
    });
    assert_eq!(scan(cx), Err("Steam is locked".to_owned()), "a scan error");
}

#[gpui::test]
fn each_call_of_the_app_that_reaches_the_pc_is_gated(_: &mut TestAppContext) {
    let app = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../fn8-ui/src/app.rs"),
    )
    .expect("the source of AppState");
    assert!(
        app.contains("pub fn install_update"),
        "the reader finds the methods"
    );
    let ungated = ungated_methods(&app);
    assert!(
        ungated.is_empty(),
        "add these to RealCall or REAL_READS: {ungated:?}"
    );
}

/// The section Save of the Settings of `view`.
fn save_section(cx: &mut VisualTestContext, view: &Entity<AppView>) -> Entity<SaveSection> {
    view.read_with(cx, |view, cx| {
        view.screen_view(ScreenId::Settings)
            .cloned()
            .and_then(|settings| settings.downcast::<SettingsView>().ok())
            .and_then(|settings| settings.read(cx).section_of("Save").cloned())
    })
    .expect("the section Save")
    .downcast::<SaveSection>()
    .expect("a SaveSection")
}

#[gpui::test]
fn a_section_gets_each_order_of_its_route_once(cx: &mut TestAppContext) {
    let (_, _, view, cx) = app(cx, Route::settings(Some("save")), false);
    let save = save_section(cx, &view);
    assert!(save.read_with(cx, |s, _| s.orders().is_empty()));
    assert!(
        save.read_with(cx, |s, _| s.is_shown()),
        "the open section shows"
    );
    go(cx, &view, Route::Library);
    assert!(
        !save.read_with(cx, |s, _| s.is_shown()),
        "it hides when the user leaves"
    );
    let order = |test, change| Route::Settings {
        section: Some("save".into()),
        test,
        change,
    };
    go(cx, &view, order(true, false));
    go(cx, &view, order(false, true));
    go(cx, &view, order(false, false));
    assert_eq!(
        save.read_with(cx, |s, _| s.orders().to_vec()),
        vec![SectionOrder::Test, SectionOrder::Change],
        "each order once, also when the section exists"
    );
    assert!(save.read_with(cx, |s, _| s.is_shown()));
    click(cx, "section-capture");
    assert!(
        !save.read_with(cx, |s, _| s.is_shown()),
        "another section hides it"
    );
}

#[gpui::test]
fn a_kept_screen_keeps_its_scroll_position(cx: &mut TestAppContext) {
    let (_, view, gallery, cx) = kit(cx);
    cx.simulate_resize(size(px(1280.0), px(800.0)));
    cx.run_until_parked();
    let at = common::center(cx, "b-copy");
    cx.simulate_event(ScrollEvent {
        position: at,
        delta: ScrollDelta::Pixels(point(px(0.0), px(-300.0))),
        ..Default::default()
    });
    cx.run_until_parked();
    let scrolled = gallery.read_with(cx, |g, _| g.scroll().offset().y);
    assert!(scrolled < px(0.0), "the wheel scrolled the tab");
    go(cx, &view, Route::settings(Some("capture")));
    go(cx, &view, Route::Kit);
    let again = gallery.read_with(cx, |g, _| g.scroll().offset().y);
    assert_eq!(again, scrolled, "the tab Kit kept its place");
}

#[gpui::test]
fn the_status_poll_runs_only_while_the_recorder_is_absent(cx: &mut TestAppContext) {
    let (_, model, _, cx) = settings(cx);
    let polls = |cx: &mut VisualTestContext| model.read_with(cx, |m, _| m.polls());
    assert!(!polls(cx), "the mock recorder runs: no poll");
    let send = |cx: &mut VisualTestContext, status| {
        cx.update(|_, cx| {
            model.update(cx, |model, cx| {
                model.handle_event(AppEvent::Ui(UiEvent::Status { status }), cx)
            });
        });
    };
    send(cx, None);
    assert!(polls(cx), "no recorder: the poll runs");
    send(cx, Some(fn8_ui::backend::sample_status()));
    assert!(!polls(cx), "the recorder is back: the poll stops");
}

#[gpui::test]
fn the_shared_parts_follow_their_events_and_notify_alone(cx: &mut TestAppContext) {
    let (mock, model, _, cx) = settings(cx);
    let counts: Rc<RefCell<Vec<PartKind>>> = Rc::default();
    let observer = model.clone();
    let seen = Rc::clone(&counts);
    let _watch = cx.update(|_, cx| {
        cx.new(|cx| {
            let subscriptions = [
                PartKind::Update,
                PartKind::Models,
                PartKind::Pc,
                PartKind::Library,
                PartKind::QueueNames,
                PartKind::Screens,
            ]
            .into_iter()
            .map(|kind| {
                let seen = Rc::clone(&seen);
                AppModel::observe(&observer, kind, cx, move |_: &mut Watches, _| {
                    seen.borrow_mut().push(kind)
                })
            })
            .collect();
            Watches(subscriptions)
        })
    });
    let send = |cx: &mut VisualTestContext, event: UiEvent| {
        cx.update(|_, cx| {
            model.update(cx, |model, cx| model.handle_event(AppEvent::Ui(event), cx))
        });
        cx.run_until_parked();
    };
    send(
        cx,
        UiEvent::UpdateProgress {
            done_bytes: 5,
            total_bytes: 10,
        },
    );
    assert!(
        counts.borrow().is_empty(),
        "a progress with no download of Install changes nothing"
    );
    assert_eq!(model.read_with(cx, |m, cx| m.update(cx).download), None);
    let ready = fn8_subtitles::ModelState::Ready { disk_bytes: 7 };
    send(cx, UiEvent::VoiceModel { model: ready });
    assert_eq!(counts.borrow().last(), Some(&PartKind::Models));
    assert_eq!(model.read_with(cx, |m, cx| m.models(cx).voice), Some(ready));
    let check = fn8_ui::PcCheck {
        at_ms: 1,
        findings: Vec::new(),
    };
    send(
        cx,
        UiEvent::PcCheck {
            check: check.clone(),
        },
    );
    assert_eq!(
        model.read_with(cx, |m, cx| m.pc(cx).check.clone()),
        Some(check)
    );
    // The queue gets the names of its clips from the library.
    let clips = mock
        .list_clips(&fn8_ui::ClipFilter::default())
        .expect("the mock clips");
    let path = clips[0].meta.path.clone();
    let mut queued = job(40);
    queued.id = 5;
    queued.clip_path = path.clone();
    send(cx, UiEvent::Exports { jobs: vec![queued] });
    assert!(
        model.read_with(cx, |m, cx| m.queue_names(cx).names.contains_key(&path)),
        "the name of the clip of a job"
    );
    cx.update(|_, cx| model.update(cx, |m, cx| m.mark_reverted(&path, cx)));
    assert_eq!(
        model.read_with(cx, |m, cx| m
            .queue_names(cx)
            .reverted_through
            .get(&path)
            .copied()),
        Some(5)
    );
    // Prev and Next of the editor walk the order of the Library.
    let order: Vec<std::path::PathBuf> = clips.iter().map(|c| c.meta.path.clone()).collect();
    assert!(order.len() >= 2, "the mock has 2 clips or more");
    let next = cx.update(|_, cx| {
        model.update(cx, |m, cx| {
            m.open_clip_from_list(&order[0], order.clone(), cx);
            m.step_clip(fn8_view::navigation::Step::Next, cx)
        })
    });
    assert_eq!(next.as_ref(), Some(&order[1]));
    // The place of the open clip follows: the Library focuses the card at that place when the
    // clip left the list.
    assert_eq!(
        model.read_with(cx, |m, cx| m.library(cx).return_index),
        Some(1)
    );
    // The same keys twice notify once.
    let before = counts.borrow().len();
    cx.update(|_, cx| {
        model.update(cx, |m, cx| {
            let keys = Some(vec![("K".into(), "Keep".into())]);
            m.set_screen_keys(ScreenId::Library, keys.clone(), cx);
            m.set_screen_keys(ScreenId::Library, keys, cx);
        });
    });
    cx.run_until_parked();
    let screens = counts.borrow()[before..]
        .iter()
        .filter(|kind| **kind == PartKind::Screens)
        .count();
    assert_eq!(screens, 1, "an equal list notifies nobody");
    let data: ScreenData = model.read_with(cx, |m, cx| m.screen_data(cx).clone());
    assert_eq!(data.keys[&ScreenId::Library].len(), 1);
}

/// An entity that keeps subscriptions for a test.
struct Watches(#[allow(dead_code)] Vec<gpui::Subscription>);

/// A part of the editor in a test: it keeps the events that it hears.
struct Part {
    heard: Vec<EditorEvent>,
    _subscription: gpui::Subscription,
}

#[gpui::test]
fn a_change_of_1_editor_part_reaches_the_others_and_undoes(cx: &mut TestAppContext) {
    let (mock, model, _, cx) = settings(cx);
    let clip = mock
        .list_clips(&fn8_ui::ClipFilter::default())
        .expect("the mock clips")
        .remove(0)
        .meta;
    let state = cx.update(|_, cx| cx.new(|cx| EditorState::new(model.clone(), cx)));
    let listen = |cx: &mut VisualTestContext| {
        let state = state.clone();
        cx.update(|_, cx| {
            cx.new(|cx| Part {
                heard: Vec::new(),
                _subscription: cx.subscribe(&state, |part: &mut Part, _, event, _| {
                    part.heard.push(event.clone())
                }),
            })
        })
    };
    let timeline = listen(cx);
    let panel = listen(cx);
    cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            state.open(clip.path.clone(), cx);
            state.set_clip(clip.clone(), cx);
            state.set_loaded(&clip.path, None, cx);
        });
    });
    cx.run_until_parked();
    let duration = f64::from(clip.duration_ms);
    // The panel trims the clip: 1 change is 1 undo step, and the timeline hears it.
    let changed = cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            let next = fn8_view::edits::set_handles(
                state.edits().expect("the edits"),
                1000.0,
                duration - 1000.0,
            );
            state.commit(next, Some("handles"), cx)
        })
    });
    assert!(changed);
    cx.run_until_parked();
    assert!(timeline.read_with(cx, |p, _| p.heard.contains(&EditorEvent::Edits)));
    assert!(panel.read_with(cx, |p, _| p.heard.contains(&EditorEvent::Edits)));
    let start = |cx: &mut VisualTestContext| {
        state.read_with(cx, |s, _| s.edits().expect("the edits").start_ms)
    };
    assert_eq!(start(cx), 1000);
    // A second drag step with the same key joins the same undo step.
    cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            let next = fn8_view::edits::set_handles(
                state.edits().expect("the edits"),
                2000.0,
                duration - 1000.0,
            );
            state.commit(next, Some("handles"), cx)
        })
    });
    assert_eq!(start(cx), 2000);
    assert!(cx.update(|_, cx| state.update(cx, |s, cx| s.undo(cx))));
    assert_eq!(start(cx), 0, "1 undo step for the drag");
    assert!(!state.read_with(cx, |s, _| s.can_undo()));
    assert!(cx.update(|_, cx| state.update(cx, |s, cx| s.redo(cx))));
    assert_eq!(start(cx), 2000, "redo");
    // The seek order of 1 part reaches the player of another, clamped to the clip.
    cx.update(|_, cx| state.update(cx, |s, cx| s.seek(duration + 5000.0, cx)));
    cx.run_until_parked();
    assert!(
        timeline.read_with(cx, |p, _| p.heard.contains(&EditorEvent::Seek(duration))),
        "the seek reaches the player"
    );
    // The stored edits follow 400 ms after the last change.
    cx.executor()
        .advance_clock(fn8_app::screens::editor::state::SAVE_DELAY + Duration::from_millis(50));
    cx.run_until_parked();
    let stored = mock.clip_edits(&clip.path).expect("the stored edits");
    assert_eq!(stored.map(|edits| edits.start_ms), Some(2000));
    // An undo that ends a selection: the parts hear `Edits` before `Selection`. A part that
    // keeps a measure of the edits then never reads the new edits with an old index.
    cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            let (next, index) = fn8_view::edits::add_text(
                state.edits().expect("the edits"),
                3000.0,
                clip.width,
                clip.height,
                clip.duration_ms,
            )
            .expect("a free place for a text item");
            assert!(state.commit(Some(next), None, cx));
            state.select(Selection::Text(index), cx);
        });
    });
    cx.run_until_parked();
    timeline.update(cx, |part, _| part.heard.clear());
    assert!(cx.update(|_, cx| state.update(cx, |s, cx| s.undo(cx))));
    cx.run_until_parked();
    let heard = timeline.read_with(cx, |part, _| part.heard.clone());
    let edits = heard.iter().position(|event| *event == EditorEvent::Edits);
    let selection = heard
        .iter()
        .position(|event| *event == EditorEvent::Selection);
    assert!(edits.is_some() && selection.is_some(), "{heard:?}");
    assert!(edits < selection, "Edits comes before Selection: {heard:?}");
    // Another clip opens while the workspace `Subtitles` shows: the workspace starts again at
    // `Export`, and the parts hear `Workspace` (the tabs of the panel draw only for it).
    cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            state.set_workspace(fn8_app::screens::editor::Workspace::Subtitles, cx);
        });
    });
    cx.run_until_parked();
    timeline.update(cx, |part, _| part.heard.clear());
    cx.update(|_, cx| state.update(cx, |state, cx| state.open(clip.path.clone(), cx)));
    cx.run_until_parked();
    let heard = timeline.read_with(cx, |part, _| part.heard.clone());
    assert!(
        heard.contains(&EditorEvent::Workspace),
        "a new clip sets the workspace back and says so: {heard:?}"
    );
}

#[gpui::test]
fn the_demo_log_never_touches_the_log_of_the_app(_: &mut TestAppContext) {
    use fn8_app::shell::{DEMO_LOG, Launch, LogPlan, LogStart, log_plan, start_log};
    let temp = std::env::temp_dir().join(format!("fn8-app-log-{}", std::process::id()));
    std::fs::create_dir_all(&temp).expect("the temp folder");
    let launch = |demo, stats| Launch {
        demo,
        stats,
        ..Launch::default()
    };
    assert_eq!(log_plan(&launch(false, false), &temp), LogPlan::App);
    assert_eq!(log_plan(&launch(false, true), &temp), LogPlan::App);
    assert_eq!(
        log_plan(&launch(true, false), &temp),
        LogPlan::None,
        "no file"
    );
    // The start of `main` with `--demo --stats`: a new file of the demo, no claim of the app.
    let path = temp.join(DEMO_LOG);
    std::fs::write(&path, "the last run").expect("an old log");
    let started = start_log(&launch(true, true), &temp);
    assert!(
        matches!(&started, LogStart::Demo(Some(file)) if *file == path),
        "the demo log of the plan"
    );
    let text = std::fs::read_to_string(&path).expect("the demo log");
    std::fs::remove_dir_all(&temp).ok();
    assert!(!text.contains("the last run"), "a new file at each run");
    // `main` starts the log of the plan, and only through `start_log`.
    let main = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/main.rs"),
    )
    .expect("the source of main");
    assert!(
        main.contains("shell::start_log(&launch"),
        "main ignores the log plan"
    );
    assert!(
        !main.contains("claim_instance") && !main.contains("tracing_subscriber"),
        "main starts a log of its own"
    );
}

#[gpui::test]
fn a_stats_line_has_the_frames_the_cpu_the_memory_and_the_size(_: &mut TestAppContext) {
    assert_eq!(
        shell::stats_header("0.1.0", true),
        "stats: fn8-ui 0.1.0 demo"
    );
    assert_eq!(
        shell::stats_line(
            3,
            Duration::from_micros(12_340),
            123_400_000,
            1707.0,
            960.0,
            1.5
        ),
        "stats: 3 frames, 12.3 ms CPU, 123.4 MB private, 1707x960 at 150 %"
    );
}

// ---------- WP-GP0H: the third fix round ----------

use fn8_app::screens::editor::{EditorView, Selection};

/// A job of the queue with `id`, `kind` and `state`.
fn job_in(id: u64, kind: JobKind, state: ExportState) -> QueuedExport {
    QueuedExport {
        id,
        kind,
        state,
        ..job(0)
    }
}

#[gpui::test]
fn the_end_of_a_job_shows_its_snackbar_also_with_the_queue_never_open(cx: &mut TestAppContext) {
    let (mock, model, _, cx) = settings(cx);
    let clip = mock
        .list_clips(&fn8_ui::ClipFilter::default())
        .expect("the mock clips")
        .remove(0);
    let running = || ExportState::Running {
        done_ms: 10,
        total_ms: 100,
        step: None,
    };
    let send = |cx: &mut VisualTestContext, jobs: Vec<QueuedExport>| {
        cx.update(|_, cx| {
            model.update(cx, |model, cx| {
                model.close_snack(cx);
                model.handle_event(AppEvent::Ui(UiEvent::Exports { jobs }), cx);
            })
        });
        cx.run_until_parked();
    };
    let snack = |cx: &mut VisualTestContext| {
        model.read_with(cx, |model, cx| {
            model.snack(cx).map(|snack| {
                (
                    snack.text.to_string(),
                    snack.tag.as_ref().map(ToString::to_string),
                    snack.action.as_ref().map(|action| action.label.to_string()),
                )
            })
        })
    };
    let done = ExportState::Done {
        clip: Box::new(clip.clone()),
        copied: false,
    };
    // A Save as new ends: `Saved`, the tag `New` and `Copy`.
    send(cx, vec![job_in(1, JobKind::Export, running())]);
    assert_eq!(snack(cx), None, "a running job shows nothing");
    send(cx, vec![job_in(1, JobKind::Export, done.clone())]);
    assert_eq!(
        snack(cx),
        Some(("Saved".into(), Some("New".into()), Some("Copy".into())))
    );
    // A job that a screen claimed shows nothing.
    cx.update(|_, cx| model.update(cx, |model, _| model.claim_job(2)));
    send(cx, vec![job_in(2, JobKind::Export, running())]);
    send(cx, vec![job_in(2, JobKind::Export, done.clone())]);
    assert_eq!(snack(cx), None, "a claimed job");
    // A failed export: the title of its error and `Retry`.
    send(cx, vec![job_in(3, JobKind::Export, running())]);
    let failed = ExportState::Failed {
        error: "the disk is full".into(),
    };
    send(cx, vec![job_in(3, JobKind::Export, failed)]);
    let title = fn8_view::format::export_failure("the disk is full").title;
    assert_eq!(snack(cx), Some((title.into(), None, Some("Retry".into()))));
    // Subtitles of a clip that the editor does not show: `Subtitles ready` with `Edit`.
    let transcribed = ExportState::Transcribed {
        lines: 3,
        written: true,
        split: None,
    };
    send(cx, vec![job_in(4, JobKind::Subtitles, running())]);
    send(cx, vec![job_in(4, JobKind::Subtitles, transcribed.clone())]);
    assert_eq!(
        snack(cx),
        Some(("Subtitles ready".into(), None, Some("Edit".into())))
    );
    // The editor shows the clip: no snackbar.
    let path = job(0).clip_path;
    cx.update(|_, cx| model.update(cx, |model, _| model.set_editor_clip(Some(path))));
    send(cx, vec![job_in(5, JobKind::Subtitles, running())]);
    send(cx, vec![job_in(5, JobKind::Subtitles, transcribed)]);
    assert_eq!(snack(cx), None, "the editor shows the clip");
    // The open queue shows the end itself.
    cx.update(|_, cx| model.update(cx, |model, cx| model.toggle_queue(cx)));
    send(cx, vec![job_in(6, JobKind::Export, running())]);
    send(cx, vec![job_in(6, JobKind::Export, done)]);
    assert_eq!(snack(cx), None, "the queue is open");
}

/// Trim the start of the clip of `state` to `start` ms: 1 commit.
fn trim(cx: &mut VisualTestContext, state: &Entity<EditorState>, start: f64, duration: f64) {
    let changed = cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            let next = fn8_view::edits::set_handles(
                state.edits().expect("the edits"),
                start,
                duration - 1000.0,
            );
            state.commit(next, Some("handles"), cx)
        })
    });
    assert!(changed, "the trim changed the edits");
}

#[gpui::test]
fn the_edits_are_stored_when_the_user_leaves_and_when_the_app_ends(cx: &mut TestAppContext) {
    let EditorApp {
        mock,
        app,
        model,
        view,
        state,
        path,
        duration,
        cx,
    } = editor_app(cx);
    let stored = |mock: &MockBackend| {
        mock.clip_edits(&path)
            .expect("the stored edits")
            .map(|edits| edits.start_ms)
    };
    assert!(state.read_with(cx, |s, _| s.card().is_some()), "the card");
    // `flush` stores now and its task ends when the edits are on the disk.
    trim(cx, &state, 1000.0, duration);
    let task = cx.update(|_, cx| state.update(cx, |state, cx| state.flush(cx)));
    let ended: Rc<Cell<Option<bool>>> = Rc::default();
    let end = Rc::clone(&ended);
    cx.update(|_, cx| {
        cx.spawn(async move |_| end.set(Some(task.await.is_ok())))
            .detach()
    });
    cx.run_until_parked();
    assert_eq!(ended.get(), Some(true), "the task of flush ended");
    assert_eq!(stored(&mock), Some(1000), "Save waits for these edits");
    // The user leaves the editor within the 400 ms of the store.
    trim(cx, &state, 2000.0, duration);
    go(cx, &view, Route::Library);
    assert_eq!(
        stored(&mock),
        Some(2000),
        "the edits are stored when the user leaves"
    );
    // Back to the clip; the window closes within the 400 ms.
    go(cx, &view, Route::Editor { path: path.clone() });
    trim(cx, &state, 3000.0, duration);
    let edits = model.read_with(cx, |model, _| model.edits_flush());
    assert_eq!(edits.waiting(), 1, "1 change waits for its store");
    shell::end_app(&app, None, Some(&edits));
    assert_eq!(
        stored(&mock),
        Some(3000),
        "the end of the app stores the edits"
    );
}

#[gpui::test]
fn the_store_waits_while_a_subtitles_job_writes_its_lines(cx: &mut TestAppContext) {
    let EditorApp {
        mock,
        state,
        path,
        duration,
        cx,
        ..
    } = editor_app(cx);
    trim(cx, &state, 1000.0, duration);
    cx.update(|_, cx| state.update(cx, |state, _| state.hold_store(true)));
    cx.executor().advance_clock(Duration::from_secs(2));
    cx.run_until_parked();
    assert_eq!(
        mock.clip_edits(&path).expect("the stored edits"),
        None,
        "no store during the hold"
    );
    cx.update(|_, cx| state.update(cx, |state, _| state.hold_store(false)));
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    assert_eq!(
        mock.clip_edits(&path)
            .expect("the stored edits")
            .map(|edits| edits.start_ms),
        Some(1000)
    );
}

#[gpui::test]
fn a_read_of_a_clip_that_is_no_longer_open_changes_nothing(cx: &mut TestAppContext) {
    let (mock, model, _, cx) = settings(cx);
    let clips = mock
        .list_clips(&fn8_ui::ClipFilter::default())
        .expect("the mock clips");
    let (a, b) = (clips[0].meta.clone(), clips[1].meta.clone());
    let state = cx.update(|_, cx| cx.new(|cx| EditorState::new(model.clone(), cx)));
    let mut stored_a = fn8_view::edits::new_edits(a.duration_ms, &[]);
    stored_a.start_ms = 1000;
    cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            // A opens, then B opens before the slow read of A ends.
            state.open(a.path.clone(), cx);
            state.open(b.path.clone(), cx);
            state.set_clip(b.clone(), cx);
            state.set_loaded(&a.path, Some(stored_a), cx);
        })
    });
    assert!(
        state.read_with(cx, |s, _| s.edits().is_none()),
        "the edits of A landed on B"
    );
    cx.update(|_, cx| state.update(cx, |state, cx| state.set_loaded(&b.path, None, cx)));
    assert_eq!(
        state.read_with(cx, |s, _| s.edits().map(|e| e.start_ms)),
        Some(0)
    );
}

#[gpui::test]
fn a_part_that_does_not_draw_the_playhead_draws_no_frame_while_a_clip_plays(
    cx: &mut TestAppContext,
) {
    let (mock, model, _, cx) = settings(cx);
    let clip = mock
        .list_clips(&fn8_ui::ClipFilter::default())
        .expect("the mock clips")
        .remove(0)
        .meta;
    let state = cx.update(|_, cx| cx.new(|cx| EditorState::new(model.clone(), cx)));
    cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            state.open(clip.path.clone(), cx);
            state.set_clip(clip.clone(), cx);
            state.set_loaded(&clip.path, None, cx);
        })
    });
    let (panel, timeline) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
    let (seen_panel, seen_timeline) = (Rc::clone(&panel), Rc::clone(&timeline));
    let playhead = state.read_with(cx, |s, _| s.playhead().clone());
    let watched = state.clone();
    let _watch = cx.update(|_, cx| {
        cx.new(|cx| {
            Watches(vec![
                cx.observe(&watched, move |_: &mut Watches, _, _| {
                    seen_panel.set(seen_panel.get() + 1)
                }),
                cx.observe(&playhead, move |_: &mut Watches, _, _| {
                    seen_timeline.set(seen_timeline.get() + 1)
                }),
            ])
        })
    });
    // 60 frames of the player.
    for frame in 1..=60 {
        cx.update(|_, cx| {
            state.update(cx, |state, cx| {
                state.set_playhead(f64::from(frame) * 16.0, cx)
            })
        });
    }
    cx.run_until_parked();
    assert_eq!(panel.get(), 0, "a part with no playhead heard each frame");
    assert!(timeline.get() > 0, "the part of the playhead hears it");
    assert_eq!(state.read_with(cx, |s, cx| s.playhead_ms(cx)), 960.0);
    // A selection is a change of the state: the panel hears it.
    cx.update(|_, cx| state.update(cx, |state, cx| state.select(Selection::Text(0), cx)));
    cx.run_until_parked();
    assert_eq!(panel.get(), 1);
}

gpui::actions!(fn8_keys_test, [Play, Seek]);

/// A screen `Test` with the keys Space (play) and Left (seek), a button and a slider.
struct KeysScreen {
    focus: gpui::FocusHandle,
    played: Rc<Cell<u32>>,
    seeks: Rc<Cell<u32>>,
    clicks: Rc<Cell<u32>>,
    volume: Rc<Cell<u8>>,
}

impl gpui::Render for KeysScreen {
    fn render(
        &mut self,
        window: &mut gpui::Window,
        cx: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        use gpui::{InteractiveElement as _, ParentElement as _};
        let (played, seeks) = (Rc::clone(&self.played), Rc::clone(&self.seeks));
        let (clicks, volume) = (Rc::clone(&self.clicks), Rc::clone(&self.volume));
        fn8_app::kit::root("root", window, cx).child(
            shell::screen_root("Test", &self.focus)
                .on_action(move |_: &Play, _, _| played.set(played.get() + 1))
                .on_action(move |_: &Seek, _, _| seeks.set(seeks.get() + 1))
                .child(
                    fn8_app::kit::Button::new("copy", "Copy")
                        .on_click(move |_, _, _| clicks.set(clicks.get() + 1)),
                )
                .child(
                    fn8_app::kit::Slider::new("volume", "Volume", volume.get())
                        .on_change(move |value, _, _| volume.set(*value)),
                ),
        )
    }
}

#[gpui::test]
fn a_key_of_a_screen_never_takes_the_key_of_a_focused_control(cx: &mut TestAppContext) {
    common::init(cx);
    cx.update(|cx| {
        cx.bind_keys([
            shell::screen_key("space", Play, "Test"),
            shell::screen_key("left", Seek, "Test"),
        ]);
    });
    let counts = (
        Rc::new(Cell::new(0)),
        Rc::new(Cell::new(0)),
        Rc::new(Cell::new(0)),
        Rc::new(Cell::new(40)),
    );
    let (played, seeks, clicks, volume) = counts.clone();
    let (view, cx) = cx.add_window_view(move |_, cx| KeysScreen {
        focus: cx.focus_handle(),
        played,
        seeks,
        clicks,
        volume,
    });
    let (played, seeks, clicks, volume) = counts;
    let focus_screen = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            let focus = view.read(cx).focus.clone();
            window.focus(&focus, cx);
        });
        cx.run_until_parked();
    };
    // The focus on the screen: Space and Left are the keys of the screen.
    focus_screen(cx);
    keys(cx, "space left");
    assert_eq!(
        (played.get(), seeks.get()),
        (1, 1),
        "the keys of the screen"
    );
    // Space on the focused button clicks the button.
    keys(cx, "tab");
    assert_eq!(focused_name(cx).as_deref(), Some("Copy"));
    keys(cx, "space");
    assert_eq!(clicks.get(), 1, "Space clicks the focused button");
    assert_eq!(played.get(), 1, "Space on a button reached the screen");
    // A button only presses: Left on it seeks, as `Editor.svelte` line 1353 does.
    keys(cx, "left");
    assert_eq!(seeks.get(), 2, "Left on a button did not reach the screen");
    // Left on the focused slider moves the slider.
    keys(cx, "tab left");
    assert_eq!(volume.get(), 39, "Left moves the focused slider");
    assert_eq!(seeks.get(), 2, "Left on a slider reached the screen");
    // A plain letter of a screen still works with a button in focus (`screen_keys`).
    assert_eq!(
        shell::screen_keys("Test", "f"),
        "Test && !TextInput && !KeyCapture && !Popup"
    );
    assert_eq!(
        shell::screen_keys("Test", "shift-enter"),
        "Test && !TextInput && !KeyCapture && !Popup",
        "Shift+Enter acts also on a focused control (`Editor.svelte` line 1357)"
    );
    assert_eq!(
        shell::screen_keys("Test", "pagedown"),
        "Test && !TextInput && !KeyCapture && !Popup && !Control"
    );
    assert_eq!(
        shell::screen_keys("Test", "ctrl-c"),
        "Test && !KeyCapture && !Popup"
    );
}

#[gpui::test]
fn keep_moves_the_editor_its_store_and_its_hold_to_the_new_path(cx: &mut TestAppContext) {
    let mock = Arc::new(MockBackend::new());
    let listed = mock.add_listed_clip();
    let (mock, _, view, cx) = app_on(
        cx,
        mock,
        Route::Editor {
            path: listed.clone(),
        },
        false,
    );
    let state = editor_state(cx, &view);
    assert_eq!(
        mock.audit_log().held_paths,
        vec![listed.clone()],
        "the editor holds the clip of the list Highlights"
    );
    // A change waits for its store, then `Keep` (what WP-GP7 does: the backend call, then
    // `moved` with the card at the new path).
    trim(cx, &state, 1000.0, 30_000.0);
    let kept = mock.keep_clip(&listed).expect("the mock keeps the clip");
    let kept_path = kept.meta.path.clone();
    cx.update(|_, cx| state.update(cx, |state, cx| state.moved(&listed, kept, cx)));
    cx.run_until_parked();
    assert_eq!(
        state.read_with(cx, |s, _| s.path().cloned()),
        Some(kept_path.clone())
    );
    assert_eq!(
        view.read_with(cx, |view, _| view.route().clone()),
        Route::Editor {
            path: kept_path.clone()
        },
        "the route follows the clip"
    );
    let stored = |mock: &MockBackend| {
        mock.clip_edits(&kept_path)
            .expect("the stored edits")
            .map(|edits| edits.start_ms)
    };
    let flush = |cx: &mut VisualTestContext| {
        let task = cx.update(|_, cx| state.update(cx, |state, cx| state.flush(cx)));
        cx.update(|_, cx| cx.background_spawn(task).detach());
        cx.run_until_parked();
    };
    flush(cx);
    assert_eq!(
        stored(&mock),
        Some(1000),
        "the waiting change went to the new path"
    );
    // A change after Keep is stored at the new path; the undo steps stay.
    trim(cx, &state, 2000.0, 30_000.0);
    flush(cx);
    assert_eq!(stored(&mock), Some(2000));
    assert!(
        state.read_with(cx, |s, _| s.can_undo()),
        "the undo steps stay"
    );
    // `Favorite` changes the card and the clip, so a second `F` sets the other value.
    let card = mock.set_favorite(&kept_path, true).expect("a card");
    cx.update(|_, cx| state.update(cx, |state, cx| state.update_card(card, cx)));
    assert_eq!(
        state.read_with(cx, |s, _| s.clip().map(|clip| clip.favorite)),
        Some(true)
    );
    // The leave ends the hold of the new path.
    go(cx, &view, Route::Library);
    assert!(
        mock.audit_log().held_paths.is_empty(),
        "the editor still holds {:?}",
        mock.audit_log().held_paths
    );
}

#[gpui::test]
fn a_load_takes_the_rendered_version_from_the_card(cx: &mut TestAppContext) {
    use fn8_ui::{ExportRequest, ExportTask};
    let mock = Arc::new(MockBackend::new());
    let source = mock
        .list_clips(&fn8_ui::ClipFilter::default())
        .expect("the mock clips")
        .remove(4)
        .meta;
    let mut edits = fn8_types::edit::ClipEdits::new(source.duration_ms);
    edits.end_ms = source.duration_ms - 10_000;
    mock.set_clip_edits(&source.path, Some(&edits))
        .expect("stored edits");
    let task = ExportTask {
        request: ExportRequest {
            clip_path: source.path.clone(),
            edits,
            target: ExportTarget::Fit20Mb,
            copy_to_clipboard: false,
            keyframe_copy: false,
            output: ExportOutput::Save,
        },
        settings: mock.read_config().expect("the config"),
    };
    mock.run_export(&task, &|_| {}, &std::sync::atomic::AtomicBool::new(false))
        .expect("a Save makes an edited version");
    let (_, _, view, cx) = app_on(
        cx,
        mock,
        Route::Editor {
            path: source.path.clone(),
        },
        false,
    );
    let versions = editor_state(cx, &view).read_with(cx, |s, _| s.versions().clone());
    assert_eq!(
        versions.rendered,
        Some(fn8_view::versions::render_key(
            versions.loaded_edits.as_ref(),
            source.duration_ms,
            ExportTarget::Fit20Mb
        )),
        "the edited version that is up to date is the rendered one"
    );
}

gpui::actions!(fn8_popup_test, [Favorite, Back]);

/// The counts of the test actions `Favorite` (F) and `Back` (Esc) of the Library.
fn library_keys(cx: &mut TestAppContext) -> (Rc<Cell<u32>>, Rc<Cell<u32>>) {
    let (favorites, backs) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
    let (f, b) = (Rc::clone(&favorites), Rc::clone(&backs));
    cx.update(|cx| {
        cx.bind_keys([
            shell::screen_key("x", Favorite, "Library"),
            shell::screen_key("escape", Back, "Library"),
        ]);
        cx.on_action(move |_: &Favorite, _| f.set(f.get() + 1));
        cx.on_action(move |_: &Back, _| b.set(b.get() + 1));
    });
    (favorites, backs)
}

#[gpui::test]
fn with_the_keys_list_open_no_key_of_the_screen_acts_and_esc_closes_it_first(
    cx: &mut TestAppContext,
) {
    let (favorites, backs) = library_keys(cx);
    let (_, model, _, cx) = app(cx, Route::Library, false);
    keys(cx, "x");
    assert_eq!(favorites.get(), 1, "X is a key of the Library");
    keys(cx, "?");
    assert!(model.read_with(cx, |model, cx| model.popups(cx).keys));
    keys(cx, "x");
    assert_eq!(favorites.get(), 1, "F acted behind the Keys list");
    keys(cx, "escape");
    assert!(
        !model.read_with(cx, |model, cx| model.popups(cx).keys),
        "Esc closes the Keys list"
    );
    assert_eq!(backs.get(), 0, "the Esc of the screen ran first");
    keys(cx, "escape");
    assert_eq!(backs.get(), 1, "the next Esc is the key of the screen");
    // The same with the queue.
    keys(cx, "q");
    assert!(model.read_with(cx, |model, cx| model.popups(cx).queue));
    keys(cx, "x");
    assert_eq!(favorites.get(), 1, "F acted behind the queue");
}

#[gpui::test]
fn the_keys_go_on_after_a_control_goes_away_and_after_a_click_in_a_bar(cx: &mut TestAppContext) {
    let (favorites, _) = library_keys(cx);
    let (_, model, _, cx) = app(cx, Route::Library, false);
    // A button of a snackbar has the focus; its click closes the snackbar.
    let ran = Rc::new(Cell::new(0));
    let run = Rc::clone(&ran);
    cx.update(|_, cx| {
        model.update(cx, |model, cx| {
            let mut snack = fn8_app::model::Snack::new(None, "Kept");
            snack.action = Some(fn8_app::model::SnackAction::new(
                "Undo",
                Rc::new(move |_, _| run.set(run.get() + 1)),
            ));
            model.show_snack(snack, cx);
        })
    });
    cx.run_until_parked();
    let id = model.read_with(cx, |model, cx| model.snack_id(cx));
    let selector: &'static str = format!("snackbar-{id}-action").leak();
    click(cx, selector);
    assert_eq!(ran.get(), 1, "the button ran");
    assert!(model.read_with(cx, |model, cx| model.snack(cx).is_none()));
    // The screen has the focus again: its keys and the keys of the shell act.
    keys(cx, "x");
    assert_eq!(
        favorites.get(),
        1,
        "F did nothing after the focused button went away"
    );
    keys(cx, "?");
    assert!(
        model.read_with(cx, |model, cx| model.popups(cx).keys),
        "? did nothing after the focused button went away"
    );
    keys(cx, "escape");
    // A click on a cell of the top bar, then a key of the screen.
    click(cx, "buffer-mode-segment-1");
    keys(cx, "x");
    assert_eq!(
        favorites.get(),
        2,
        "F did nothing after a click in the top bar"
    );
    // A click on the Keys button of the status bar, then a key of the screen.
    click(cx, "keys");
    keys(cx, "escape x");
    assert_eq!(
        favorites.get(),
        3,
        "F did nothing after a click in the status bar"
    );
}

#[gpui::test]
fn the_status_bar_shows_the_word_and_the_folder_of_a_screen(cx: &mut TestAppContext) {
    let (mock, model, _, cx) = app(cx, Route::Library, false);
    let folder = std::path::PathBuf::from(r"C:\Users\Sam\Videos\fn8");
    cx.update(|_, cx| {
        model.update(cx, |model, cx| {
            model.set_screen_folder(ScreenId::Library, Some(folder.clone()), cx);
            model.set_screen_mode(ScreenId::Library, Some("Select".into()), cx);
        })
    });
    cx.run_until_parked();
    let shown = tree(cx);
    assert!(
        shown.contains("\"SELECT\""),
        "the word of the screen: {shown}"
    );
    assert!(shown.contains(r"C:\\Users\\Sam\\Videos\\fn8"), "{shown}");
    assert_eq!(count_nodes(cx, "Button", Some("Open folder")), 1);
    click(cx, "statusbar-folder");
    assert_eq!(mock.audit_log().opened_folders, vec![folder]);
    // Plain data and the word of the entry again.
    cx.update(|_, cx| {
        model.update(cx, |model, cx| {
            model.set_screen_data(ScreenId::Library, Some("12 clips".into()), cx);
            model.set_screen_mode(ScreenId::Library, None, cx);
        })
    });
    cx.run_until_parked();
    assert_eq!(count_nodes(cx, "Button", Some("Open folder")), 0);
    assert!(tree(cx).contains("\"LIBRARY\""));
}

#[gpui::test]
fn the_status_keeps_the_time_when_the_recorder_went_into_an_error(cx: &mut TestAppContext) {
    let (_, model, _, cx) = settings(cx);
    let status = |state: RecorderState| {
        let mut status = fn8_ui::backend::sample_status();
        status.state = state;
        status.error = (state == RecorderState::Error).then(|| "Encoder stopped".to_owned());
        AppEvent::Ui(UiEvent::Status {
            status: Some(status),
        })
    };
    let error_at = |cx: &mut VisualTestContext| model.read_with(cx, |model, cx| model.error_at(cx));
    assert_eq!(error_at(cx), None);
    cx.update(|_, cx| {
        model.update(cx, |model, cx| {
            model.handle_event(status(RecorderState::Error), cx)
        })
    });
    let first = error_at(cx).expect("the time of the error");
    assert!(first > 1_700_000_000_000, "ms since 1970: {first}");
    // A second status in the error keeps the time.
    cx.update(|_, cx| {
        model.update(cx, |model, cx| {
            model.handle_event(status(RecorderState::Error), cx)
        })
    });
    assert_eq!(error_at(cx), Some(first));
}

#[gpui::test]
fn the_same_clip_opened_again_reads_its_card_its_edits_and_a_delete(cx: &mut TestAppContext) {
    let EditorApp {
        mock,
        view,
        state,
        path,
        cx,
        ..
    } = editor_app(cx);
    // Back in the Library, the user renames the clip and stores other edits for it.
    go(cx, &view, Route::Library);
    mock.set_title(&path, Some("Ace on Haven".to_owned()))
        .expect("a title");
    let mut stored = state
        .read_with(cx, |s, _| s.edits().cloned())
        .expect("the edits");
    stored.start_ms = 4000;
    mock.set_clip_edits(&path, Some(&stored)).expect("stored");
    go(cx, &view, Route::Editor { path: path.clone() });
    let (title, start) = state.read_with(cx, |s, _| {
        (
            s.card().and_then(|card| card.meta.title.clone()),
            s.edits().map(|edits| edits.start_ms),
        )
    });
    assert_eq!(
        title.as_deref(),
        Some("Ace on Haven"),
        "the card was not read again"
    );
    assert_eq!(start, Some(4000), "the edits were not read again");
    // The clip goes while the user is in the Library: the editor shows it as gone.
    go(cx, &view, Route::Library);
    mock.delete_clip(&path).expect("a delete");
    go(cx, &view, Route::Editor { path: path.clone() });
    let editor = view
        .read_with(cx, |view, _| view.screen_view(ScreenId::Editor).cloned())
        .expect("the editor")
        .downcast::<EditorView>()
        .expect("an editor view");
    assert!(
        editor.read_with(cx, |editor, _| editor.missing()),
        "a gone clip shows"
    );
}

#[gpui::test]
fn a_hold_of_the_store_also_holds_the_store_at_the_leave_and_at_the_end(cx: &mut TestAppContext) {
    let EditorApp {
        mock,
        app,
        model,
        view,
        state,
        path,
        duration,
        cx,
    } = editor_app(cx);
    // The job wrote its lines (here: no edits), and the editor holds its store while it reads
    // them; an older change waits.
    trim(cx, &state, 1000.0, duration);
    cx.update(|_, cx| state.update(cx, |state, _| state.hold_store(true)));
    go(cx, &view, Route::Library);
    assert_eq!(
        mock.clip_edits(&path).expect("the stored edits"),
        None,
        "the leave wrote older edits over the lines of the job"
    );
    let edits = model.read_with(cx, |model, _| model.edits_flush());
    shell::end_app(&app, None, Some(&edits));
    assert_eq!(
        mock.clip_edits(&path).expect("the stored edits"),
        None,
        "the end of the app wrote older edits over the lines of the job"
    );
    // The hold ends: the change that waits is stored again.
    cx.update(|_, cx| state.update(cx, |state, _| state.hold_store(false)));
    edits.flush(&app);
    assert_eq!(
        mock.clip_edits(&path)
            .expect("the stored edits")
            .map(|edits| edits.start_ms),
        Some(1000)
    );
}

/// Run `navigate(route)` inside an update of the view `V` of `screen`: what a key or a click
/// of that screen does (`cx.listener`).
fn navigate_from<V: 'static>(
    cx: &mut VisualTestContext,
    view: &Entity<AppView>,
    screen: ScreenId,
    route: Route,
) {
    cx.update(|window, cx| {
        let screen = view
            .read(cx)
            .screen_view(screen)
            .cloned()
            .expect("the screen")
            .downcast::<V>()
            .unwrap_or_else(|_| panic!("the view of the screen"));
        let app = view.clone();
        screen.update(cx, |_, cx| {
            app.update(cx, |app, cx| app.navigate(route, window, cx));
        });
    });
    cx.run_until_parked();
}

#[gpui::test]
fn a_screen_navigates_from_its_own_handler(cx: &mut TestAppContext) {
    use fn8_app::screens::library::LibraryView;
    let mock = Arc::new(MockBackend::new());
    let clips = mock
        .list_clips(&fn8_ui::ClipFilter::default())
        .expect("the mock clips");
    let (a, b) = (clips[0].meta.path.clone(), clips[1].meta.path.clone());
    let (_, model, view, cx) = app_on(cx, mock, Route::Library, false);
    let route = |cx: &mut VisualTestContext| view.read_with(cx, |view, _| view.route().clone());
    // Enter on a card of the Library: the order of the grid for Prev and Next, then the editor.
    let order = vec![a.clone(), b.clone()];
    cx.update(|_, cx| model.update(cx, |m, cx| m.open_clip_from_list(&a, order, cx)));
    navigate_from::<LibraryView>(
        cx,
        &view,
        ScreenId::Library,
        Route::Editor { path: a.clone() },
    );
    assert_eq!(route(cx), Route::Editor { path: a.clone() });
    let state = editor_state(cx, &view);
    assert_eq!(state.read_with(cx, |s, _| s.path().cloned()), Some(a));
    // Page Down of the editor: the next clip, and the same screen opens again.
    cx.update(|window, cx| {
        let editor = view
            .read(cx)
            .screen_view(ScreenId::Editor)
            .cloned()
            .expect("the editor")
            .downcast::<EditorView>()
            .expect("an editor view");
        let (app, model) = (view.clone(), model.clone());
        editor.update(cx, |_, cx| {
            let next = model
                .update(cx, |m, cx| {
                    m.step_clip(fn8_view::navigation::Step::Next, cx)
                })
                .expect("a next clip");
            app.update(cx, |app, cx| {
                app.navigate(Route::Editor { path: next }, window, cx)
            });
        });
    });
    cx.run_until_parked();
    assert_eq!(route(cx), Route::Editor { path: b.clone() });
    assert_eq!(state.read_with(cx, |s, _| s.path().cloned()), Some(b));
    // Esc of the editor: the Library, with the focus. The Library may put it on a card inside
    // its root (`focusCard` of `Library.svelte`).
    navigate_from::<EditorView>(cx, &view, ScreenId::Editor, Route::Library);
    assert_eq!(route(cx), Route::Library);
    let focused = cx.update(|window, cx| {
        view.read(cx)
            .screen_focus(ScreenId::Library)
            .is_some_and(|focus| focus.contains_focused(window, cx))
    });
    assert!(focused, "the Library has the focus");
}

#[gpui::test]
fn the_queue_takes_the_focus_at_each_open_and_gives_it_back(cx: &mut TestAppContext) {
    let (favorites, _) = library_keys(cx);
    let (_, model, _, cx) = app(cx, Route::Library, false);
    let open = |cx: &mut VisualTestContext| model.read_with(cx, |m, cx| m.popups(cx).queue);
    // `Q`: the popup takes the focus. Esc closes it, and the screen has the focus again.
    keys(cx, "q");
    assert_eq!(
        focused_name(cx).as_deref(),
        Some("Queue"),
        "Q: the popup has the focus"
    );
    keys(cx, "escape");
    assert!(!open(cx));
    keys(cx, "x");
    assert_eq!(
        favorites.get(),
        1,
        "F after the close of a queue that Q opened"
    );
    // The Queue button: the popup takes the focus at its second open, also after the release
    // over the status bar; Esc gives the focus back to the button.
    click(cx, "queue");
    assert!(open(cx), "the button opens the queue");
    assert_eq!(
        focused_name(cx).as_deref(),
        Some("Queue"),
        "the button: the popup has the focus"
    );
    keys(cx, "escape");
    assert!(!open(cx));
    assert_eq!(
        focused_name(cx).as_deref(),
        Some("Queue: no exports"),
        "the focus went back to the Queue button"
    );
}

#[gpui::test]
fn the_keys_of_the_screen_act_after_each_close_of_the_queue(cx: &mut TestAppContext) {
    let (favorites, _) = library_keys(cx);
    let (_, model, _, cx) = app(cx, Route::Library, false);
    let open = |cx: &mut VisualTestContext| model.read_with(cx, |m, cx| m.popups(cx).queue);
    // A press on the status bar with the queue open, then Esc: the screen has the focus.
    keys(cx, "q");
    click(cx, "statusbar");
    assert!(open(cx), "a press on the status bar keeps the queue");
    keys(cx, "escape");
    assert!(!open(cx));
    keys(cx, "x");
    assert_eq!(
        favorites.get(),
        1,
        "F after a press on the status bar and a close of the queue"
    );
    // The Queue button opens the queue, then a key opens a route of the open screen: the
    // focus goes to the screen, not back to the button.
    click(cx, "queue");
    assert!(open(cx));
    keys(cx, "ctrl-1");
    assert!(!open(cx), "a route closes the queue");
    assert_ne!(
        focused_name(cx).as_deref(),
        Some("Queue: no exports"),
        "the focus went to the Queue button after a route from the queue"
    );
    keys(cx, "x");
    assert_eq!(favorites.get(), 2, "F after a route from the queue");
}

#[gpui::test]
fn the_queue_stays_for_its_close_motion_then_goes(cx: &mut TestAppContext) {
    let (_, model, _, cx) = app(cx, Route::Library, false);
    cx.update(|_, cx| cx.set_reduce_motion(false));
    keys(cx, "q");
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    assert!(tree(cx).contains("\"QUEUE\""));
    keys(cx, "q");
    assert!(!model.read_with(cx, |m, cx| m.popups(cx).queue));
    assert!(
        tree(cx).contains("\"QUEUE\""),
        "the popup shows for its close motion"
    );
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    assert!(
        !tree(cx).contains("\"QUEUE\""),
        "the popup goes after its close motion"
    );
}

#[gpui::test]
fn a_clip_opened_twice_in_a_short_time_is_held_once(cx: &mut TestAppContext) {
    let mock = Arc::new(MockBackend::new());
    let listed = mock.add_listed_clip();
    let (mock, _, view, cx) = app_on(cx, mock, Route::Library, false);
    // Open, leave and open the clip again before the first reply: 2 opens of 1 path in flight.
    let editor = Route::Editor {
        path: listed.clone(),
    };
    for route in [editor.clone(), Route::Library, editor] {
        cx.update(|window, cx| view.update(cx, |app, cx| app.navigate(route, window, cx)));
    }
    cx.run_until_parked();
    assert_eq!(
        mock.audit_log().held_paths,
        vec![listed],
        "2 opens of 1 path in flight end with 1 hold"
    );
    go(cx, &view, Route::Library);
    assert!(
        mock.audit_log().held_paths.is_empty(),
        "the leave released the hold: {:?}",
        mock.audit_log().held_paths
    );
}

#[gpui::test]
fn a_release_over_a_bar_gives_the_focus_back_only_after_a_press_in_that_bar(
    cx: &mut TestAppContext,
) {
    use gpui::{Modifiers, MouseButton};
    let (model, view, gallery, cx) = kit(cx);
    let input = gallery.read_with(cx, |gallery, _| gallery.inputs().0.clone());
    let blurs = Rc::new(Cell::new(0));
    let blurred = Rc::clone(&blurs);
    cx.update(|_, cx| {
        cx.subscribe(&input, move |_, event: &TextInputEvent, _| {
            if matches!(event, TextInputEvent::Blurred(_)) {
                blurred.set(blurred.get() + 1);
            }
        })
        .detach();
    });
    click(cx, "in-search");
    assert_eq!(focused_name(cx).as_deref(), Some("Search"));
    // A drag that selects in the field and ends over the top bar keeps the focus in the field.
    let from = common::center(cx, "in-search");
    let bar = gpui::point(px(1200.0), px(10.0));
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(bar, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(bar, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(
        focused_name(cx).as_deref(),
        Some("Search"),
        "a release over the top bar took the focus"
    );
    assert_eq!(blurs.get(), 0, "the field lost its focus");
    // A press and a release in the top bar: the screen has the focus again.
    cx.simulate_click(bar, Modifiers::none());
    cx.run_until_parked();
    let screen = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            view.read(cx)
                .screen_focus(ScreenId::Kit)
                .is_some_and(|focus| focus.is_focused(window))
        })
    };
    assert!(
        screen(cx),
        "a click in the top bar gives the focus to the screen"
    );
    // With the queue open, a click on the status bar gives no focus to the screen behind the
    // queue, and the queue stays open.
    keys(cx, "q");
    click(cx, "statusbar");
    assert!(
        !screen(cx),
        "a click on the status bar gave the focus to the screen behind the open queue"
    );
    assert!(
        model.read_with(cx, |model, cx| model.popups(cx).queue),
        "the queue stays open"
    );
}

gpui::actions!(fn8_split_test, [Split]);

#[gpui::test]
fn shift_enter_of_a_screen_acts_also_while_a_button_has_the_focus(cx: &mut TestAppContext) {
    let splits = Rc::new(Cell::new(0));
    let split = Rc::clone(&splits);
    cx.update(|cx| {
        cx.bind_keys([shell::screen_key("shift-enter", Split, "Kit")]);
        cx.on_action(move |_: &Split, _| split.set(split.get() + 1));
    });
    let (_, _, _, cx) = kit(cx);
    click(cx, "b-copy");
    keys(cx, "shift-enter");
    assert_eq!(
        splits.get(),
        1,
        "Shift+Enter did nothing while a button had the focus (`Editor.svelte` line 1357)"
    );
}

/// A section of a test: it keeps each key that its hook gets with `typing`, and takes `a`
/// while no text input has the focus. `FILL`: 8 rows, then a list of 40 rows in `fill_list`.
struct TestSection<const FILL: bool> {
    keys: Vec<(String, bool)>,
    input: Entity<TextInput>,
}

const ALPHA_KEYS: &[(&str, &str)] = &[("A", "Add"), ("Q", "Queue")];
const BETA_KEYS: &[(&str, &str)] = &[("A", "Add game")];

impl<const FILL: bool> Section for TestSection<FILL> {
    const KEYS: Option<&'static [(&'static str, &'static str)]> =
        Some(if FILL { BETA_KEYS } else { ALPHA_KEYS });
    const FILL: bool = FILL;

    fn new(
        _: Entity<AppModel>,
        _: Entity<AppView>,
        _: &mut gpui::Window,
        cx: &mut gpui::Context<Self>,
    ) -> Self {
        Self {
            keys: Vec::new(),
            input: cx.new(|cx| TextInput::new("Name", cx)),
        }
    }

    fn key(
        &mut self,
        event: &gpui::KeyDownEvent,
        typing: bool,
        _: &mut gpui::Window,
        _: &mut gpui::Context<Self>,
    ) -> bool {
        self.keys.push((event.keystroke.key.clone(), typing));
        event.keystroke.key == "a" && !typing
    }
}

impl<const FILL: bool> gpui::Render for TestSection<FILL> {
    fn render(
        &mut self,
        _: &mut gpui::Window,
        _: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        use gpui::{InteractiveElement as _, IntoElement as _, ParentElement as _, Styled as _};
        if !FILL {
            return gpui::div().child(self.input.clone()).into_any_element();
        }
        let rows = (0..8).map(|index| {
            gpui::div()
                .flex_none()
                .h(px(36.0))
                .child(gpui::SharedString::from(format!("Row {index}")))
        });
        let list = (0..40).map(|index| {
            gpui::div()
                .h(px(28.0))
                .child(gpui::SharedString::from(format!("Game {index}")))
        });
        gpui::div()
            .flex()
            .flex_col()
            .flex_1()
            .children(rows)
            .child(
                fill_list(ScrollArea::new("beta-list").child(gpui::div().children(list)))
                    .debug_selector(|| "beta-list".into()),
            )
            .into_any_element()
    }
}

const TEST_SECTIONS: &[SectionEntry] = &[
    SectionEntry::of::<TestSection<false>>("Alpha"),
    SectionEntry::of::<TestSection<true>>("Beta"),
];

/// The keys that the test section `name` of the window `view` got.
fn section_keys<const FILL: bool>(
    cx: &mut VisualTestContext,
    view: &Entity<AppView>,
    name: &str,
) -> Vec<(String, bool)> {
    view.read_with(cx, |view, cx| {
        view.screen_view(ScreenId::Settings)
            .cloned()
            .and_then(|settings| settings.downcast::<SettingsView>().ok())
            .and_then(|settings| settings.read(cx).section_of(name).cloned())
    })
    .map(|section| {
        section
            .downcast::<TestSection<FILL>>()
            .expect("a test section")
            .read_with(cx, |section, _| section.keys.clone())
    })
    .unwrap_or_default()
}

#[gpui::test]
fn only_the_shown_section_gets_its_keys_and_the_keys_list_shows_them(cx: &mut TestAppContext) {
    cx.update(|cx| use_sections(TEST_SECTIONS, cx));
    let (_, _, view, cx) = app(cx, Route::settings(Some("alpha")), false);
    let count = |keys: &[(String, bool)]| keys.iter().filter(|(key, _)| key == "a").count();
    keys(cx, "a");
    assert_eq!(
        section_keys::<false>(cx, &view, "Alpha"),
        vec![("a".to_owned(), false)]
    );
    keys(cx, "?");
    assert!(tree(cx).contains("\"Add\""), "the Keys list of Alpha");
    keys(cx, "a");
    assert_eq!(
        count(&section_keys::<false>(cx, &view, "Alpha")),
        1,
        "a key reached the section behind the Keys list"
    );
    keys(cx, "escape");
    // A text input of the section: the key comes with `typing`, and the input keeps it.
    let input = view.read_with(cx, |view, cx| {
        view.screen_view(ScreenId::Settings)
            .cloned()
            .and_then(|settings| settings.downcast::<SettingsView>().ok())
            .and_then(|settings| settings.read(cx).section_of("Alpha").cloned())
            .and_then(|section| section.downcast::<TestSection<false>>().ok())
            .map(|section| section.read(cx).input.clone())
            .expect("the input of Alpha")
    });
    cx.update(|window, cx| window.focus(&input.focus_handle(cx), cx));
    keys(cx, "a");
    assert_eq!(
        section_keys::<false>(cx, &view, "Alpha").last(),
        Some(&("a".to_owned(), true)),
        "the hook got the key with `typing`"
    );
    assert_eq!(
        input.read_with(cx, |input, _| input.text().to_string()),
        "a"
    );
    // The 2 sections take the same key: only the shown one gets it.
    click(cx, "section-beta");
    keys(cx, "a");
    assert_eq!(count(&section_keys::<true>(cx, &view, "Beta")), 1);
    assert_eq!(
        count(&section_keys::<false>(cx, &view, "Alpha")),
        2,
        "the hidden section got the key"
    );
    keys(cx, "?");
    assert!(tree(cx).contains("\"Add game\""), "the Keys list of Beta");
}

#[gpui::test]
fn a_fill_section_takes_the_pane_and_the_pane_scrolls_in_a_low_window(cx: &mut TestAppContext) {
    cx.update(|cx| use_sections(TEST_SECTIONS, cx));
    let (_, _, _, cx) = app(cx, Route::settings(Some("beta")), false);
    let bounds = |cx: &mut VisualTestContext| {
        cx.update(|window, _| window.refresh());
        (
            common::center(cx, "beta-list"),
            cx.debug_bounds("beta-list").expect("the list"),
            cx.debug_bounds("statusbar").expect("the status bar"),
        )
    };
    cx.simulate_resize(size(px(1280.0), px(800.0)));
    let (_, list, bar) = bounds(cx);
    let gap = f32::from(bar.top() - list.bottom());
    assert!(
        (0.0..=9.0).contains(&gap),
        "the list ends {gap} px above the status bar"
    );
    assert!(list.size.height > px(160.0), "the list fills the pane");
    // 800 x 500: the list keeps its 160 px, and the pane scrolls.
    cx.simulate_resize(size(px(800.0), px(500.0)));
    let (_, list, bar) = bounds(cx);
    assert!(
        (f32::from(list.size.height) - 160.0).abs() < 1.0,
        "the list has {:?}",
        list.size.height
    );
    assert!(
        list.bottom() > bar.top(),
        "the pane has more than its height"
    );
    cx.simulate_event(ScrollEvent {
        position: point(px(300.0), px(150.0)),
        delta: ScrollDelta::Pixels(point(px(0.0), px(-200.0))),
        ..Default::default()
    });
    cx.run_until_parked();
    let (_, moved, _) = bounds(cx);
    assert!(
        moved.top() < list.top(),
        "the wheel did not scroll the pane"
    );
}

#[gpui::test]
fn a_reply_of_a_model_call_that_is_older_than_an_event_changes_nothing(cx: &mut TestAppContext) {
    use fn8_app::model::ModelKind;
    use fn8_subtitles::ModelState;
    let (_, model, _, cx) = settings(cx);
    cx.run_until_parked();
    let speech = |cx: &mut VisualTestContext| model.read_with(cx, |m, cx| m.models(cx).speech);
    let voice_before = model.read_with(cx, |m, cx| m.models(cx).voice);
    let downloading = ModelState::Downloading {
        done_bytes: 0,
        total_bytes: 10,
    };
    let failed_fast = ModelState::None {
        download_bytes: 10,
        disk_bytes: 20,
    };
    // The real backend sends its events while the call runs: the call gives `Downloading`
    // back, and the newer event of a fast end arrives before that reply.
    cx.update(|_, cx| {
        model.update(cx, |m, cx| {
            m.model_action(ModelKind::Speech, cx, move |_| Ok(downloading))
                .detach();
            m.handle_event(
                AppEvent::Ui(UiEvent::SubtitleModel { model: failed_fast }),
                cx,
            );
        });
    });
    cx.run_until_parked();
    assert_eq!(speech(cx), Some(failed_fast), "the newer event stays");
    // With no event during the call (the mock sends none), the reply is the state.
    cx.update(|_, cx| {
        model.update(cx, |m, cx| {
            m.model_action(ModelKind::Speech, cx, move |_| Ok(downloading))
                .detach();
        });
    });
    cx.run_until_parked();
    assert_eq!(speech(cx), Some(downloading));
    // An event of the other model does not hide the reply, and the other model keeps its state.
    cx.update(|_, cx| {
        model.update(cx, |m, cx| {
            m.model_action(ModelKind::Speech, cx, move |_| Ok(failed_fast))
                .detach();
            if let Some(voice) = voice_before {
                m.handle_event(AppEvent::Ui(UiEvent::VoiceModel { model: voice }), cx);
            }
        });
    });
    cx.run_until_parked();
    assert_eq!(speech(cx), Some(failed_fast));
    assert_eq!(
        model.read_with(cx, |m, cx| m.models(cx).voice),
        voice_before
    );
}

// ---------- WP-GP18: the base round after the screens ----------

use fn8_app::model::{PcState, UpdateState};
use fn8_app::screens::settings::{KeyNotice, KeyRowsState, RowHelp, row_with, spaced_bar};
use fn8_ui::backend::MockKeyTest;

/// The value of `task` after the executor ran it.
fn ended<T: 'static>(cx: &mut VisualTestContext, task: gpui::Task<T>) -> Option<T> {
    let got: Rc<RefCell<Option<T>>> = Rc::default();
    let put = Rc::clone(&got);
    cx.update(|_, cx| {
        cx.spawn(async move |_| {
            *put.borrow_mut() = Some(task.await);
        })
        .detach()
    });
    cx.run_until_parked();
    got.borrow_mut().take()
}

#[gpui::test]
fn a_quiet_model_shows_the_pc_check_and_the_update_that_a_test_sets(cx: &mut TestAppContext) {
    let (_, model, _, cx) = app(cx, Route::Library, false);
    let older = fn8_ui::pc_check::sample_pc_check();
    let running = PcState {
        read: true,
        check: Some(older.clone()),
        running: true,
        error: None,
    };
    cx.update(|_, cx| model.update(cx, |m, cx| m.set_sample_pc(running.clone(), cx)));
    let pc = model.read_with(cx, |m, cx| m.pc(cx).clone());
    assert!(
        pc.running,
        "the run of the mockup `settings-pc-check-running`"
    );
    assert_eq!(pc.check, Some(older), "the older result stays");
    let found = fn8_ui::UpdateInfo {
        version: "0.2.0".into(),
        sha: "abc1234".into(),
        built_at: "2026-12-20".into(),
        notes: vec!["Faster export".into()],
        package: None,
    };
    let update = UpdateState {
        found: Some(found.clone()),
        ..UpdateState::default()
    };
    cx.update(|_, cx| model.update(cx, |m, cx| m.set_sample_update(update, cx)));
    assert_eq!(
        model.read_with(cx, |m, cx| m.update(cx).found.clone()),
        Some(found)
    );
}

#[gpui::test]
fn a_quiet_model_gives_the_programs_and_the_picks_that_a_test_sets(cx: &mut TestAppContext) {
    let (_, model, _, cx) = app(cx, Route::Library, true);
    let medal = fn8_ui::RunningProgram {
        exe: "medal.exe".into(),
        window: true,
    };
    cx.update(|_, cx| {
        model.update(cx, |m, _| {
            m.set_sample_running_programs(Ok(vec![medal.clone()]));
            m.set_sample_game_programs(Ok(Vec::new()));
        })
    });
    let running = cx.update(|_, cx| model.update(cx, |m, cx| m.running_programs(cx)));
    assert_eq!(ended(cx, running), Some(Ok(vec![medal])));
    let programs = cx.update(|_, cx| model.update(cx, |m, cx| m.game_programs(cx)));
    assert_eq!(ended(cx, programs).map(|p| p.map(|p| p.len())), Some(Ok(0)));

    // A pick that a test set: both pickers give it, with no `Not in demo` and no picker.
    let before = model.read_with(cx, |m, cx| m.snack_id(cx));
    let folder = std::path::PathBuf::from(r"D:\Games");
    cx.update(|_, cx| model.update(cx, |m, _| m.set_sample_pick(Some(folder.clone()))));
    let pick = cx.update(|window, cx| model.update(cx, |m, cx| m.choose_folder(None, window, cx)));
    let pick = pick.expect("a task with the pick");
    assert_eq!(ended(cx, pick), Some(Ok(Some(folder.clone()))));
    let program = cx.update(|window, cx| model.update(cx, |m, cx| m.choose_program(window, cx)));
    assert_eq!(
        ended(cx, program.expect("a task with the pick")),
        Some(Ok(Some(folder)))
    );
    // A cancel.
    cx.update(|_, cx| model.update(cx, |m, _| m.set_sample_pick(None)));
    let cancel =
        cx.update(|window, cx| model.update(cx, |m, cx| m.choose_folder(None, window, cx)));
    assert_eq!(ended(cx, cancel.expect("a task")), Some(Ok(None)));
    assert_eq!(
        model.read_with(cx, |m, cx| m.snack_id(cx)),
        before,
        "a pick of a test shows no snackbar"
    );
}

#[gpui::test]
fn the_demo_shows_sample_voices_and_a_test_has_none(cx: &mut TestAppContext) {
    let (_, model, _, cx) = app(cx, Route::Library, false);
    let voices = |cx: &mut VisualTestContext| {
        let task = model.read_with(cx, |m, cx| m.call(cx, |app| app.list_voices()));
        ended(cx, task).expect("the voices")
    };
    assert!(voices(cx).is_empty(), "a test keeps no voice");
    cx.update(|_, cx| model.update(cx, |m, cx| m.show_demo_samples(cx)));
    cx.run_until_parked();
    let shown = voices(cx);
    assert_eq!(shown.len(), 3, "{shown:?}");
    assert!(shown.iter().all(|v| v.clips > 0 && v.last_unix_ms > 0));
    assert!(model.read_with(cx, |m, cx| m.pc(cx).check.is_some()));
}

#[gpui::test]
fn a_held_key_test_waits_and_the_mock_gives_each_answer(cx: &mut TestAppContext) {
    let (mock, model, _, cx) = app(cx, Route::Library, false);
    let test = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| model.update(cx, |m, cx| m.test_key(fn8_ui::TestKey::Save, cx)))
    };
    // Held: the task waits (`Waiting` of the first run) until the test lets it go.
    cx.update(|_, cx| model.update(cx, |m, _| m.hold_key_tests(true)));
    let waiting = test(cx);
    let got: Rc<RefCell<Option<bool>>> = Rc::default();
    let put = Rc::clone(&got);
    cx.update(|_, cx| {
        cx.spawn(async move |_| {
            *put.borrow_mut() = Some(waiting.await.is_ok_and(|r| r.pressed));
        })
        .detach()
    });
    cx.run_until_parked();
    assert_eq!(*got.borrow(), None, "a held test has no answer");
    cx.update(|_, cx| model.update(cx, |m, _| m.hold_key_tests(false)));
    cx.run_until_parked();
    assert_eq!(*got.borrow(), Some(true), "the test ran after the hold");
    // The answers of the mock.
    mock.set_key_test(MockKeyTest::NotPressed);
    let missed = test(cx);
    assert_eq!(
        ended(cx, missed).map(|r| r.map(|r| r.pressed)),
        Some(Ok(false))
    );
    mock.set_key_test(MockKeyTest::Held);
    let held = test(cx);
    assert!(
        matches!(ended(cx, held), Some(Err(_))),
        "another program holds the key"
    );
}

#[gpui::test]
fn a_key_test_writes_the_newest_config_first(cx: &mut TestAppContext) {
    let (_, model, _, cx) = app(cx, Route::Library, false);
    // A change that waits behind a write in flight: the test reads the new key from the file.
    change(cx, &model, |c| c.capture.desktop = !c.capture.desktop);
    change(cx, &model, |c| {
        c.hotkey.save_vk = 0x78;
        c.hotkey.save_mods = 0;
    });
    let test = cx.update(|_, cx| model.update(cx, |m, cx| m.test_key(fn8_ui::TestKey::Save, cx)));
    let name = ended(cx, test).map(|r| r.map(|r| r.key_name));
    assert_eq!(name, Some(Ok("F9".to_owned())));
}

#[gpui::test]
fn update_config_task_tells_whether_the_write_landed(cx: &mut TestAppContext) {
    let (mock, file) = mock_with_file("config-task");
    let (_, model, _, cx) = app_on(cx, Arc::clone(&mock), Route::Library, false);
    let before = mock.read_config().expect("config").capture.desktop;
    let task = cx.update(|_, cx| {
        model.update(cx, |m, cx| {
            m.update_config_task(|c| c.capture.desktop = !before, cx)
        })
    });
    assert_eq!(ended(cx, task), Some(true), "a good write");
    assert_eq!(mock.read_config().expect("config").capture.desktop, !before);
    // Another program holds the file: the write fails, and the window shows the file again.
    let part = file.with_extension("toml.part");
    std::fs::create_dir_all(&part).expect("a folder in the way");
    let task = cx.update(|_, cx| {
        model.update(cx, |m, cx| {
            m.update_config_task(|c| c.capture.desktop = before, cx)
        })
    });
    assert_eq!(ended(cx, task), Some(false), "a failed write");
    assert_eq!(
        model.read_with(cx, |m, cx| m.config(cx).map(|c| c.capture.desktop)),
        Some(!before),
        "the window took the file back"
    );
    std::fs::remove_dir_all(file.parent().expect("the folder")).ok();
}

/// A section of Settings for the tests of the frame: it counts its leaves and keeps the key
/// rows that Settings gave it.
struct FrameSection {
    lefts: u32,
    rows: Option<Entity<KeyRowsState>>,
}

impl Section for FrameSection {
    fn new(
        _: Entity<AppModel>,
        _: Entity<AppView>,
        _: &mut gpui::Window,
        _: &mut gpui::Context<Self>,
    ) -> Self {
        Self {
            lefts: 0,
            rows: None,
        }
    }

    fn left(&mut self, _: &mut gpui::Window, _: &mut gpui::Context<Self>) {
        self.lefts += 1;
    }

    fn key_rows(&mut self, rows: Entity<KeyRowsState>, _: &mut gpui::Context<Self>) {
        self.rows = Some(rows);
    }
}

impl gpui::Render for FrameSection {
    fn render(
        &mut self,
        _: &mut gpui::Window,
        _: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        gpui::div()
    }
}

const FRAME_SECTIONS: &[SectionEntry] = &[
    SectionEntry::of::<FrameSection>("Alpha"),
    SectionEntry::of::<FrameSection>("Beta"),
];

/// The test section `name` of the window `view`.
fn frame_section(
    cx: &mut VisualTestContext,
    view: &Entity<AppView>,
    name: &str,
) -> Entity<FrameSection> {
    view.read_with(cx, |view, cx| {
        view.screen_view(ScreenId::Settings)
            .cloned()
            .and_then(|settings| settings.downcast::<SettingsView>().ok())
            .and_then(|settings| settings.read(cx).section_of(name).cloned())
    })
    .expect("the section")
    .downcast::<FrameSection>()
    .expect("a test section")
}

#[gpui::test]
fn each_section_hears_a_leave_of_settings_and_not_a_change_of_section(cx: &mut TestAppContext) {
    cx.update(|cx| use_sections(FRAME_SECTIONS, cx));
    let (_, _, view, cx) = app(cx, Route::settings(Some("alpha")), false);
    click(cx, "section-beta");
    let lefts = |cx: &mut VisualTestContext| {
        (
            frame_section(cx, &view, "Alpha").read_with(cx, |s, _| s.lefts),
            frame_section(cx, &view, "Beta").read_with(cx, |s, _| s.lefts),
        )
    };
    assert_eq!(lefts(cx), (0, 0), "a change of section is no leave");
    go(cx, &view, Route::Library);
    assert_eq!(lefts(cx), (1, 1), "each built section hears the leave");
    go(cx, &view, Route::settings(Some("alpha")));
    assert_eq!(lefts(cx), (1, 1));
}

#[gpui::test]
fn the_sections_share_1_state_of_the_key_rows_and_a_leave_clears_its_notices(
    cx: &mut TestAppContext,
) {
    use fn8_view::format::KeyRole;
    cx.update(|cx| use_sections(FRAME_SECTIONS, cx));
    let (_, _, view, cx) = app(cx, Route::settings(Some("alpha")), false);
    click(cx, "section-beta");
    let alpha = frame_section(cx, &view, "Alpha").read_with(cx, |s, _| s.rows.clone());
    let beta = frame_section(cx, &view, "Beta").read_with(cx, |s, _| s.rows.clone());
    let rows = alpha.expect("the key rows of Alpha");
    assert_eq!(
        Some(rows.entity_id()),
        beta.map(|rows| rows.entity_id()),
        "1 state for both sections"
    );
    let notice = || KeyNotice {
        kind: fn8_app::kit::MarkKind::Ok,
        title: "F8 works".into(),
        detail: None,
        tip: String::new(),
        retry: false,
    };
    // 1 test at a time.
    let visit = cx.update(|_, cx| rows.update(cx, |r, cx| r.start(KeyRole::Save, cx)));
    let second = cx.update(|_, cx| rows.update(cx, |r, cx| r.start(KeyRole::Talk, cx)));
    assert!(visit.is_some() && second.is_none(), "a second test waits");
    cx.update(|_, cx| {
        rows.update(cx, |r, cx| {
            r.end(KeyRole::Save, visit.unwrap_or(0), Some(notice()), cx)
        })
    });
    assert!(rows.read_with(cx, |r, _| r.notice(KeyRole::Save).is_some()));
    // A test that ends after a leave shows nothing, and the leave clears the notices.
    let late = cx.update(|_, cx| rows.update(cx, |r, cx| r.start(KeyRole::Long, cx)));
    go(cx, &view, Route::Library);
    assert!(rows.read_with(cx, |r, _| r.notice(KeyRole::Save).is_none()));
    cx.update(|_, cx| {
        rows.update(cx, |r, cx| {
            r.end(KeyRole::Long, late.unwrap_or(0), Some(notice()), cx)
        })
    });
    assert!(rows.read_with(cx, |r, _| {
        r.notice(KeyRole::Long).is_none() && r.testing().is_none()
    }));
}

#[gpui::test]
fn a_spaced_bar_has_8_px_above_and_below(cx: &mut TestAppContext) {
    use gpui::{InteractiveElement as _, IntoElement as _, ParentElement as _, Styled as _};
    let cx = common::open(cx, |_, _| {
        gpui::div()
            .flex()
            .flex_col()
            .child(gpui::div().h(px(20.0)).debug_selector(|| "above".into()))
            .child(spaced_bar("bar", gpui::div().h(px(30.0))))
            .child(gpui::div().h(px(20.0)).debug_selector(|| "below".into()))
            .into_any_element()
    });
    cx.run_until_parked();
    let above = cx.debug_bounds("above").expect("above");
    let bar = cx.debug_bounds("bar").expect("the bar");
    let below = cx.debug_bounds("below").expect("below");
    assert_eq!(f32::from(bar.top() - above.bottom()), 8.0);
    assert_eq!(f32::from(below.top() - bar.bottom()), 8.0);
}

#[gpui::test]
fn a_row_with_a_focus_handle_opens_its_tip_from_code(cx: &mut TestAppContext) {
    let handle: Rc<RefCell<Option<gpui::FocusHandle>>> = Rc::default();
    let made = Rc::clone(&handle);
    let cx = common::open(cx, move |_, cx| {
        let focus = made
            .borrow_mut()
            .get_or_insert_with(|| cx.focus_handle())
            .clone();
        row_with(
            "reads",
            "Reads",
            RowHelp::Focus("fn8 reads the kill feed.", &focus),
            fn8_app::kit::text("reads-value", "Own recording only"),
            cx,
        )
    });
    assert!(!tree(cx).contains("\"Tooltip\""), "no tip at rest");
    let focus = handle.borrow().clone().expect("the handle");
    cx.update(|window, cx| window.focus(&focus, cx));
    cx.run_until_parked();
    assert_eq!(focused_name(cx).as_deref(), Some("Help: Reads"));
    assert!(
        tree(cx).contains("\"Tooltip\""),
        "a focus from code opens the tip of the row"
    );
}

#[gpui::test]
fn the_editor_state_tells_its_leave_and_counts_each_change_of_the_edits(cx: &mut TestAppContext) {
    let EditorApp {
        view,
        state,
        duration,
        cx,
        ..
    } = editor_app(cx);
    let heard = cx.update(|_, cx| {
        let state = state.clone();
        cx.new(|cx| Part {
            heard: Vec::new(),
            _subscription: cx.subscribe(&state, |part: &mut Part, _, event, _| {
                part.heard.push(event.clone())
            }),
        })
    });
    assert!(
        state.read_with(cx, |s, _| s.shown()),
        "the open editor shows"
    );
    let revision = |cx: &mut VisualTestContext| state.read_with(cx, |s, _| s.edits_revision());
    let loaded = revision(cx);
    trim(cx, &state, 1000.0, duration);
    assert_eq!(revision(cx), loaded + 1, "a commit");
    cx.update(|_, cx| state.update(cx, |s, cx| s.undo(cx)));
    assert_eq!(revision(cx), loaded + 2, "an undo");
    cx.update(|_, cx| state.update(cx, |s, cx| s.redo(cx)));
    assert_eq!(revision(cx), loaded + 3, "a redo");
    // The leave: `shown` is false, the parts hear `Left` once.
    go(cx, &view, Route::Library);
    assert!(!state.read_with(cx, |s, _| s.shown()));
    let lefts = heard.read_with(cx, |p, _| {
        p.heard.iter().filter(|e| **e == EditorEvent::Left).count()
    });
    assert_eq!(lefts, 1, "the parts heard the leave");
    // A new open shows again and changes the revision.
    let path = state
        .read_with(cx, |s, _| s.path().cloned())
        .expect("the clip");
    go(cx, &view, Route::Editor { path });
    assert!(state.read_with(cx, |s, _| s.shown()));
    assert!(revision(cx) > loaded + 3, "an open");
}

/// Send `status` to `model` as the recorder does.
fn send_status(cx: &mut VisualTestContext, model: &Entity<AppModel>, status: Option<Status>) {
    cx.update(|_, cx| {
        model.update(cx, |m, cx| {
            m.handle_event(AppEvent::Ui(UiEvent::Status { status }), cx);
        });
    });
    cx.run_until_parked();
}

/// Send the jobs of the export queue to `model`.
fn send_jobs(cx: &mut VisualTestContext, model: &Entity<AppModel>, jobs: Vec<QueuedExport>) {
    cx.update(|_, cx| {
        model.update(cx, |m, cx| {
            m.handle_event(AppEvent::Ui(UiEvent::Exports { jobs }), cx)
        });
    });
    cx.run_until_parked();
}

/// Export job `id` of the queue in `state`.
fn export_job(id: u64, state: ExportState) -> QueuedExport {
    job_in(id, JobKind::Export, state)
}

/// The label of the Queue button of the status bar.
fn queue_button_name(cx: &mut VisualTestContext) -> String {
    let tree: serde_json::Value = serde_json::from_str(&tree(cx)).expect("JSON");
    tree["nodes"]
        .as_object()
        .into_iter()
        .flat_map(|nodes| nodes.values())
        .filter_map(|node| node["aria"]["label"].as_str())
        .find(|label| label.starts_with("Queue:"))
        .expect("the Queue button")
        .to_owned()
}

/// The 4 states of the `Queue` button (`StatusBar.svelte`): the count, the meter and the
/// percent while jobs run; waiting for the game; failed; done. The meter has no node: the
/// button says the percent in its own name.
#[gpui::test]
fn the_queue_button_shows_its_4_states(cx: &mut TestAppContext) {
    let (_, model, _, cx) = app(cx, Route::Library, false);
    send_jobs(
        cx,
        &model,
        vec![
            export_job(
                1,
                ExportState::Running {
                    done_ms: 4_000,
                    total_ms: 10_000,
                    step: None,
                },
            ),
            export_job(2, ExportState::Queued),
            export_job(3, ExportState::Queued),
        ],
    );
    assert_eq!(queue_button_name(cx), "Queue: 1 running, 2 queued, 40%");
    let shown = tree(cx);
    assert!(
        shown.contains("\"40%\"") && shown.contains("\"3\""),
        "{shown}"
    );
    assert_eq!(
        count_nodes(cx, "ProgressIndicator", Some("Export progress")),
        0,
        "the meter of the button has no node"
    );

    change(cx, &model, |c| c.ui.wait_for_game = true);
    send_status(cx, &model, Some(fn8_ui::backend::sample_status()));
    send_jobs(cx, &model, vec![export_job(2, ExportState::Queued)]);
    assert_eq!(
        queue_button_name(cx),
        "Queue: 1 queued, waiting for the game"
    );

    let failed = || ExportState::Failed {
        error: "export error: no space".into(),
    };
    send_jobs(
        cx,
        &model,
        vec![export_job(4, failed()), export_job(5, failed())],
    );
    assert_eq!(queue_button_name(cx), "Queue: 2 failed");
    assert!(tree(cx).contains("\"2\""));

    let done = ExportState::Transcribed {
        lines: 3,
        written: true,
        split: None,
    };
    send_jobs(cx, &model, vec![export_job(6, done)]);
    assert_eq!(queue_button_name(cx), "Queue: 1 done");
}

/// The tag of the highlights at the end of the recorder status (`TopBar.svelte` lines 82 and
/// 83): `HIGHLIGHTS` while a game records with the detection on, the warning mark and
/// `NO DETECTION` when it is lost, and the suffix in the name of the status. The game name is
/// its own data, so it alone gets the ellipsis.
#[gpui::test]
fn the_top_bar_shows_the_tag_of_the_highlights(cx: &mut TestAppContext) {
    use fn8_types::highlight::DetectionState;
    let (_, model, _, cx) = app(cx, Route::Library, false);
    let status_name = |cx: &mut VisualTestContext| {
        let tree: serde_json::Value = serde_json::from_str(&tree(cx)).expect("JSON");
        tree["nodes"]
            .as_object()
            .into_iter()
            .flat_map(|nodes| nodes.values())
            .filter(|node| node["aria"]["role"].as_str() == Some("Status"))
            .filter_map(|node| node["aria"]["label"].as_str())
            .find(|label| label.starts_with("Buffering"))
            .map(str::to_owned)
    };
    let mut status = fn8_ui::backend::sample_status();
    status.highlights.state = DetectionState::Off;
    send_status(cx, &model, Some(status.clone()));
    let shown = tree(cx);
    assert!(!shown.contains("HIGHLIGHTS") && !shown.contains("NO DETECTION"));

    status.highlights.state = DetectionState::Watching;
    send_status(cx, &model, Some(status.clone()));
    let shown = tree(cx);
    assert!(shown.contains("\"HIGHLIGHTS\""), "{shown}");
    assert!(
        shown.contains("\"Valorant\""),
        "the game name is its own data"
    );
    let name = status_name(cx).expect("the status");
    assert!(name.ends_with(", highlights on"), "{name}");
    assert_eq!(count_nodes(cx, "Image", Some("Warning")), 0);

    status.highlights.state = DetectionState::Lost;
    send_status(cx, &model, Some(status));
    let shown = tree(cx);
    assert!(shown.contains("\"NO DETECTION\""), "{shown}");
    assert!(!shown.contains("\"HIGHLIGHTS\""));
    let name = status_name(cx).expect("the status");
    assert!(name.ends_with(", no highlight detection"), "{name}");
    assert_eq!(count_nodes(cx, "Image", Some("Warning")), 1);
}

/// In a narrow window with a long game name and the lost detection, only the name of the game
/// gives way: the brand, the tabs and the buffer switch keep the width that they have in a
/// wide window, and the switch stays inside the bar (`.status` has `flex-shrink: 1000`).
#[gpui::test]
fn a_narrow_top_bar_shrinks_only_the_name_of_the_game(cx: &mut TestAppContext) {
    use fn8_types::highlight::DetectionState;
    let (_, model, _, cx) = app(cx, Route::Library, false);
    let mut status = fn8_ui::backend::sample_status();
    status.game = Some("Counter-Strike 2: Global Offensive Championship Edition".into());
    status.highlights.state = DetectionState::Lost;
    let widths = |cx: &mut VisualTestContext| {
        [
            "topbar-brand",
            "tab-library",
            "tab-settings",
            "topbar-buffer",
        ]
        .map(|name| {
            cx.debug_bounds(name)
                .unwrap_or_else(|| panic!("{name}"))
                .size
                .width
        })
    };
    let game_width = |cx: &mut VisualTestContext| {
        cx.debug_bounds("status-game-box")
            .expect("the game")
            .size
            .width
    };
    cx.simulate_resize(size(px(1600.0), px(800.0)));
    send_status(cx, &model, Some(status));
    let wide = widths(cx);
    assert_eq!(wide[0], px(56.0), "the brand");
    let game_wide = game_width(cx);

    cx.simulate_resize(size(px(800.0), px(500.0)));
    cx.run_until_parked();
    assert_eq!(widths(cx), wide, "the brand, the tabs and the switch");
    let buffer = cx.debug_bounds("topbar-buffer").expect("the switch");
    assert!(buffer.right() <= px(800.0), "the switch is in the bar");
    assert!(game_width(cx) < game_wide, "the name of the game gives way");
}

/// The top bar and the status bar draw again only for a value that they show: a change of
/// the config that they do not show, a status event that changes no shown value and a job step
/// that keeps the percent draw neither (`StatusBar.svelte` and `TopBar.svelte` show derived
/// values).
#[gpui::test]
fn the_bars_draw_only_for_a_change_that_they_show(cx: &mut TestAppContext) {
    let (_, model, view, cx) = app(cx, Route::Library, false);
    send_status(cx, &model, Some(fn8_ui::backend::sample_status()));
    send_jobs(cx, &model, vec![job(10)]);
    let draws = |cx: &mut VisualTestContext| view.read_with(cx, |app, cx| app.bar_draws(cx));
    let before = draws(cx);

    change(cx, &model, |c| c.confirm.volume = 37);
    cx.run_until_parked();
    let mut quiet = fn8_ui::backend::sample_status();
    quiet.last_press = None;
    send_status(cx, &model, Some(quiet));
    send_jobs(
        cx,
        &model,
        vec![export_job(
            1,
            ExportState::Running {
                done_ms: 1_004,
                total_ms: 10_000,
                step: None,
            },
        )],
    );
    assert_eq!(draws(cx), before, "no shown value changed");

    send_jobs(cx, &model, vec![job(11)]);
    let after = draws(cx);
    assert_eq!(after.0, before.0, "the top bar shows no job");
    assert_eq!(
        after.1,
        before.1 + 1,
        "the status bar shows the new percent"
    );
}

/// The quiet app of `mock` that `fn8-update.exe` started after it installed `updated`
/// (`--updated <version>`): its mic meter opens no microphone.
fn updated_app(mock: MockBackend, updated: &str) -> Arc<fn8_ui::AppState> {
    fn8_ui::AppState::with_mic(Arc::new(mock), Some(updated.to_owned()), |_emit| {
        fn8_ui::mic_level::MicWatch::new(Box::new(|_, _| Err("no microphone in a test".to_owned())))
    })
}

/// The window of a start with no `--screen` on `app`, through the start path of the app
/// (`shell::open_app_window`: the root `Opening`, the backend and its first run on the
/// background executor, then the app view on the route of `start_route` and its first page).
fn start(cx: &mut TestAppContext, app: Arc<fn8_ui::AppState>) -> gpui::WindowHandle<AppView> {
    common::init(cx);
    let end = Rc::new(shell::AppEnd::default());
    let started = Rc::new(RefCell::new(None));
    let keep = Rc::clone(&started);
    cx.update(|cx| {
        let task = shell::open_app_window(
            &shell::Launch::default(),
            shell::window_options(shell::TITLE, cx),
            Startup::Quiet,
            move || {
                let first = app.is_first_run().expect("the first run");
                Ok((app, first))
            },
            &end,
            cx,
        );
        cx.spawn(async move |_| *keep.borrow_mut() = Some(task.await))
            .detach();
    });
    cx.run_until_parked();
    let started = started.borrow_mut().take().expect("the start ended");
    started.expect("the window of the start")
}

/// The route of `window` and the text of its snackbar.
fn first_page(
    cx: &mut TestAppContext,
    window: gpui::WindowHandle<AppView>,
) -> (Route, Option<String>) {
    cx.update(|cx| {
        window.read(cx).map(|view| {
            let snack = view
                .model()
                .read(cx)
                .snack(cx)
                .map(|snack| snack.text.to_string());
            (view.route().clone(), snack)
        })
    })
    .expect("the app view is the root of the window")
}

#[gpui::test]
fn the_first_page_after_an_update_is_settings_app_with_its_snackbar(cx: &mut TestAppContext) {
    let window = start(cx, updated_app(MockBackend::new(), "0.1.999"));
    let (route, snack) = first_page(cx, window);
    assert_eq!(route, Route::settings(Some("app")));
    assert_eq!(snack.as_deref(), Some("Updated · 0.1.999"));
}

#[gpui::test]
fn a_first_run_after_an_update_opens_setup_with_no_updated_snackbar(cx: &mut TestAppContext) {
    // No config file: a first run (`App.svelte` lines 128 to 133: the first run wins).
    let config = std::env::temp_dir()
        .join(format!("fn8-app-first-run-{}", std::process::id()))
        .join("config.toml");
    let mock = MockBackend::with_config_path(config, Arc::new(fn8_ui::RecordingRecycler::new()));
    let window = start(cx, updated_app(mock, "0.1.999"));
    let (route, snack) = first_page(cx, window);
    assert_eq!(route, Route::Setup { step: 1 });
    assert!(
        !snack
            .as_deref()
            .is_some_and(|text| text.starts_with("Updated")),
        "{snack:?}"
    );
}

#[gpui::test]
fn the_least_size_of_the_window_is_960_by_600(cx: &mut TestAppContext) {
    let options = cx.update(|cx| shell::window_options(shell::TITLE, cx));
    assert_eq!(options.window_min_size, Some(size(px(960.0), px(600.0))));
}

#[gpui::test]
fn the_end_of_the_app_runs_its_steps_once(cx: &mut TestAppContext) {
    let mock = Arc::new(MockBackend::new());
    let app = quiet_app(Arc::clone(&mock));
    let model = cx.new(|cx| AppModel::new(Arc::clone(&app), Startup::Quiet, cx));
    cx.run_until_parked();
    let end = shell::AppEnd::default();
    cx.update(|cx| end.keep(Arc::clone(&app), model.read(cx)));
    let stored = |mock: &MockBackend| mock.read_config().expect("config").capture;
    // A change that no write stored yet: the end writes it.
    let desktop = !stored(&mock).desktop;
    cx.update(|cx| {
        model.update(cx, |m, cx| {
            m.update_config(|c| c.capture.desktop = desktop, cx)
        })
    });
    assert!(end.end(), "the first call runs the steps");
    assert_eq!(stored(&mock).desktop, desktop, "the end wrote the change");
    // A change after the end (the quit callback of GPUI ran it, then `run` returned): a second
    // run of the steps would write it.
    let cursor = !stored(&mock).cursor;
    cx.update(|cx| {
        model.update(cx, |m, cx| {
            m.update_config(|c| c.capture.cursor = cursor, cx)
        })
    });
    assert!(!end.end(), "the second call does nothing");
    assert_ne!(
        stored(&mock).cursor,
        cursor,
        "the second call wrote nothing"
    );
    cx.run_until_parked();
}

#[test]
fn the_box_of_a_window_that_cannot_open_names_the_log() {
    let log = std::path::Path::new(r"C:\Users\Sam\AppData\Local\fn8\logs\fn8-ui.log");
    assert_eq!(
        shell::no_window_text(Some(log)),
        "fn8 cannot open its window. The log has the reason.\n\
         C:\\Users\\Sam\\AppData\\Local\\fn8\\logs\\fn8-ui.log"
    );
    assert_eq!(
        shell::no_window_text(None),
        "fn8 cannot open its window. The log has the reason."
    );
}
