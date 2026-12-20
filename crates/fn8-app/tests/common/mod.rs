//! The harness of the tests on the test platform of GPUI (no GPU, no window on the screen).
//! Each app of a test comes from `model::quiet_app`: its mic meter opens no microphone.

#![allow(dead_code)]

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use fn8_app::model::{AppModel, Startup, quiet_app};
use fn8_app::screens::editor::{EditorState, EditorView};
use fn8_app::shell::{AppView, Route, ScreenId};
use fn8_ui::{Backend, MockBackend};
use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, IntoElement, KeyUpEvent, Keystroke,
    Modifiers, OperatingSystem, ParentElement as _, Point, Render, TestAppContext,
    VisualTestContext, Window,
};

/// The function that draws the element of a test.
type Draw = Box<dyn Fn(&mut Window, &mut App) -> AnyElement>;

/// A view that draws one element of a closure in the root of the kit.
pub struct Harness {
    draw: Draw,
}

impl Render for Harness {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let draw = (self.draw)(window, cx);
        fn8_app::kit::root("root", window, cx).child(draw)
    }
}

/// The keys of the kit and the shell. The motion is off (`App::reduce_motion`), so a menu
/// takes a click in its first frame; the test of the motion turns it on. The app sets the
/// motion again at each change of the config, from `ui.motion` and the answer of Windows:
/// that answer is pinned to "no reduced motion", so a test runs the same on each PC.
pub fn init(cx: &mut TestAppContext) {
    fn8_app::shell::pin_windows_motion(Some(false));
    cx.update(|cx| {
        fn8_app::kit::init(cx);
        fn8_app::shell::init(cx);
        cx.set_reduce_motion(true);
    });
}

/// Open a test window that draws `draw`, with the keys of the kit and the shell.
pub fn open(
    cx: &mut TestAppContext,
    draw: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
) -> &mut VisualTestContext {
    init(cx);
    let (_, cx) = cx.add_window_view(move |_, _| Harness {
        draw: Box::new(draw),
    });
    cx
}

/// A quiet model of `mock`.
pub fn model(cx: &mut TestAppContext, mock: Arc<MockBackend>) -> Entity<AppModel> {
    cx.new(|cx| AppModel::new(quiet_app(mock), Startup::Quiet, cx))
}

/// The window of the app on `route` with a mock backend. `demo`: the app of `--demo`.
pub fn app(
    cx: &mut TestAppContext,
    route: Route,
    demo: bool,
) -> (
    Arc<MockBackend>,
    Entity<AppModel>,
    Entity<AppView>,
    &mut VisualTestContext,
) {
    app_on(cx, Arc::new(MockBackend::new()), route, demo)
}

/// The window of the app on `route` with `mock`.
pub fn app_on(
    cx: &mut TestAppContext,
    mock: Arc<MockBackend>,
    route: Route,
    demo: bool,
) -> (
    Arc<MockBackend>,
    Entity<AppModel>,
    Entity<AppView>,
    &mut VisualTestContext,
) {
    init(cx);
    let model = model(cx, Arc::clone(&mock));
    let view_model = model.clone();
    let (view, cx) =
        cx.add_window_view(move |window, cx| AppView::new(view_model, route, demo, window, cx));
    cx.run_until_parked();
    (mock, model, view, cx)
}

/// The center of the element with the debug selector `selector`.
pub fn center(cx: &mut VisualTestContext, selector: &'static str) -> Point<gpui::Pixels> {
    cx.run_until_parked();
    cx.debug_bounds(selector)
        .unwrap_or_else(|| panic!("no element {selector}"))
        .center()
}

/// Click the center of the element `selector`.
pub fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let at = center(cx, selector);
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
}

/// Press and release each key of `keys` (for example `"tab enter"`), as Windows sends them:
/// a click of the keyboard fires on the key-up.
pub fn keys(cx: &mut VisualTestContext, keys: &str) {
    for key in keys.split(' ') {
        cx.simulate_keystrokes(key);
        let keystroke = Keystroke::parse_with_os(key, OperatingSystem::Windows)
            .unwrap_or_else(|_| panic!("a key: {key}"));
        cx.simulate_event(KeyUpEvent { keystroke });
        cx.run_until_parked();
    }
}

/// A list of the values that a callback got.
pub type Calls<T> = Rc<RefCell<Vec<T>>>;

/// A new empty list of calls.
pub fn calls<T>() -> Calls<T> {
    Rc::new(RefCell::new(Vec::new()))
}

/// The accessibility tree of the window as JSON.
pub fn tree(cx: &mut VisualTestContext) -> String {
    cx.simulate_accessibility_activation();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.update(|window, _| window.debug_a11y_tree_json())
        .expect("an accessibility tree")
}

/// The name of the focused node of the accessibility tree.
pub fn focused_name(cx: &mut VisualTestContext) -> Option<String> {
    let tree = tree(cx);
    let tree: serde_json::Value = serde_json::from_str(&tree).ok()?;
    let focus = tree.get("gpui_focus")?.as_str()?.to_owned();
    tree.get("nodes")?
        .get(&focus)?
        .get("aria")?
        .get("label")?
        .as_str()
        .map(str::to_owned)
}

/// The count of nodes of `role` with the label `label` in the tree.
pub fn count_nodes(cx: &mut VisualTestContext, role: &str, label: Option<&str>) -> usize {
    let tree: serde_json::Value = serde_json::from_str(&tree(cx)).expect("JSON");
    tree["nodes"]
        .as_object()
        .into_iter()
        .flat_map(|nodes| nodes.values())
        .filter(|node| {
            node["aria"]["role"].as_str() == Some(role)
                && label.is_none_or(|label| node["aria"]["label"].as_str() == Some(label))
        })
        .count()
}

/// A mock backend whose config has the dark or the light theme (`ui.theme`): the window
/// follows it, as the app does.
pub fn themed_mock(dark: bool) -> MockBackend {
    let mock = MockBackend::new();
    let mut config = mock.read_config().expect("the mock config");
    config.ui.theme = if dark {
        fn8_types::config::Theme::Dark
    } else {
        fn8_types::config::Theme::Light
    };
    mock.write_config(&config)
        .expect("the mock writes its config");
    mock
}

/// The window of the app on the editor of the first clip of the mock: the base of a test of
/// an editor package (WP-GP6, WP-GP7, WP-GP8). `app` ends the app in a test
/// (`shell::end_app`). A mock clip has no video file.
pub struct EditorApp<'a> {
    /// The mock backend.
    pub mock: Arc<MockBackend>,
    /// The app of the model.
    pub app: Arc<fn8_ui::AppState>,
    /// The model.
    pub model: Entity<AppModel>,
    /// The window.
    pub view: Entity<AppView>,
    /// The shared state of the editor.
    pub state: Entity<EditorState>,
    /// The path of the clip.
    pub path: std::path::PathBuf,
    /// The length of the clip in ms.
    pub duration: f64,
    /// The window context.
    pub cx: &'a mut VisualTestContext,
}

/// The editor of a window on the first clip of a new mock ([`EditorApp`]).
pub fn editor_app(cx: &mut TestAppContext) -> EditorApp<'_> {
    init(cx);
    let mock = Arc::new(MockBackend::new());
    let app = quiet_app(Arc::clone(&mock));
    let model = cx.new(|cx| AppModel::new(Arc::clone(&app), Startup::Quiet, cx));
    let clip = mock
        .list_clips(&fn8_ui::ClipFilter::default())
        .expect("the mock clips")
        .remove(0)
        .meta;
    let route = Route::Editor {
        path: clip.path.clone(),
    };
    let view_model = model.clone();
    let (view, cx) =
        cx.add_window_view(move |window, cx| AppView::new(view_model, route, false, window, cx));
    cx.run_until_parked();
    let state = editor_state(cx, &view);
    EditorApp {
        mock,
        app,
        model,
        view,
        state,
        path: clip.path,
        duration: f64::from(clip.duration_ms),
        cx,
    }
}

/// The shared state of the editor of the window `view` (the editor was opened once).
pub fn editor_state(cx: &mut VisualTestContext, view: &Entity<AppView>) -> Entity<EditorState> {
    view.read_with(cx, |view, _| view.screen_view(ScreenId::Editor).cloned())
        .expect("the editor")
        .downcast::<EditorView>()
        .expect("an editor view")
        .read_with(cx, |editor, _| editor.state().clone())
}
