//! The model and the shell with `MockBackend` on the test platform of GPUI (no GPU): a change
//! of Settings > Capture reaches `write_config`, a `Status` event changes the top bar, a cell
//! of the top bar asks the backend, and the section list moves with the arrow keys.

mod common;

use std::sync::Arc;

use common::{click, focused_name, keys, tree};
use fn8_types::config::BufferMode;
use fn8_types::events::RecorderState;
use fn8_ui::{Backend, MockBackend, UiEvent};
use gpui::{AppContext as _, Entity, TestAppContext, VisualTestContext};
use std::time::Duration;

use fn8_app::model::AppModel;
use fn8_app::shell::{AppView, SETTINGS};

/// Open the window on Settings > Capture with a mock backend.
fn settings(
    cx: &mut TestAppContext,
) -> (Arc<MockBackend>, Entity<AppModel>, &mut VisualTestContext) {
    cx.update(|cx| {
        fn8_app::kit::init(cx);
        fn8_app::shell::init(cx);
    });
    let mock = Arc::new(MockBackend::new());
    let backend: Arc<dyn Backend> = mock.clone();
    let model = cx.new(|cx| AppModel::new(backend, cx));
    let view_model = model.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        AppView::new(view_model, SETTINGS, Some("capture".into()), window, cx)
    });
    cx.run_until_parked();
    (mock, model, cx)
}

#[gpui::test]
fn a_capture_change_reaches_write_config(cx: &mut TestAppContext) {
    let (mock, model, cx) = settings(cx);
    assert!(!mock.read_config().expect("config").capture.desktop);
    click(cx, "desktop");
    assert!(
        mock.read_config().expect("config").capture.desktop,
        "the click on Desktop wrote the config"
    );
    assert!(
        model.read_with(cx, |model, _| model
            .config()
            .expect("config")
            .capture
            .desktop),
        "the model shows the written config"
    );
    // The keys: Tab to the switch Pointer, then Space.
    click(cx, "pointer");
    assert!(!mock.read_config().expect("config").capture.cursor);
    keys(cx, "space");
    assert!(
        mock.read_config().expect("config").capture.cursor,
        "Space on the focused switch"
    );
}

#[gpui::test]
fn a_status_event_changes_the_top_bar(cx: &mut TestAppContext) {
    let (_, model, cx) = settings(cx);
    assert!(
        tree(cx).contains("Buffering: Valorant"),
        "the status of the mock"
    );
    let mut status = fn8_ui::backend::sample_status();
    status.state = RecorderState::Off;
    status.game = None;
    status.buffer_mode = BufferMode::Off;
    cx.update(|_, cx| {
        model.update(cx, |model, cx| {
            model.handle_event(
                UiEvent::Status {
                    status: Some(status),
                },
                cx,
            )
        });
    });
    cx.run_until_parked();
    let shown = tree(cx);
    assert!(
        shown.contains("Off. The buffer stays off until you select Auto or On."),
        "{shown}"
    );
    cx.update(|_, cx| {
        model.update(cx, |model, cx| {
            model.handle_event(UiEvent::Status { status: None }, cx)
        });
    });
    cx.run_until_parked();
    assert!(
        tree(cx).contains("fn8 starts the recorder again."),
        "a recorder that leaves shows Restarting"
    );
}

#[gpui::test]
fn a_cell_of_the_top_bar_asks_the_backend(cx: &mut TestAppContext) {
    let (mock, _, cx) = settings(cx);
    click(cx, "buffer-mode-segment-2");
    assert_eq!(
        mock.status().expect("status").expect("running").buffer_mode,
        BufferMode::On
    );
    click(cx, "buffer-mode-segment-0");
    let shown = tree(cx);
    assert!(
        shown.contains("Off. The buffer stays off until you select Auto or On."),
        "the cell moved with the reply: {shown}"
    );
}

#[gpui::test]
fn the_section_list_moves_with_the_arrow_keys(cx: &mut TestAppContext) {
    let (_, _, cx) = settings(cx);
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
    let (_, model, cx) = settings(cx);
    keys(cx, "tab");
    assert_eq!(
        focused_name(cx).as_deref(),
        Some("Settings"),
        "the first Tab stop is the tab"
    );
    keys(cx, "shift-/");
    assert!(
        model.read_with(cx, |model, _| model.keys_open()),
        "? opens the Keys list"
    );
    assert!(tree(cx).contains("\"Keys\""));
    keys(cx, "escape");
    assert!(
        !model.read_with(cx, |model, _| model.keys_open()),
        "Esc closes it"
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
    let (_, model, cx) = settings(cx);
    cx.simulate_accessibility_activation();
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
    cx.update(|_, cx| model.update(cx, |_, cx| cx.notify()));
    cx.run_until_parked();
    assert_eq!(frame_number(cx), before + 1, "a change draws 1 frame");
}
