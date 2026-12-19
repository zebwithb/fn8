//! The harness of the tests on the test platform of GPUI (no GPU, no window on the screen).

#![allow(dead_code)]

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, IntoElement, KeyUpEvent, Keystroke, Modifiers, OperatingSystem,
    ParentElement as _, Point, Render, TestAppContext, VisualTestContext, Window,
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

/// Open a test window that draws `draw`, with the keys of the kit and the shell.
pub fn open(
    cx: &mut TestAppContext,
    draw: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
) -> &mut VisualTestContext {
    cx.update(|cx| {
        fn8_app::kit::init(cx);
        fn8_app::shell::init(cx);
    });
    let (_, cx) = cx.add_window_view(move |_, _| Harness {
        draw: Box::new(draw),
    });
    cx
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

/// Whether the element with the focus is the one of `selector`: its bounds contain the
/// bounds of the focused element. GPUI gives no name for a focus handle, so the test
/// compares the debug bounds with the bounds of the focused hitbox.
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

/// A mock backend whose config has the dark or the light theme (`ui.theme`): the window
/// follows it, as the app does.
pub fn themed_mock(dark: bool) -> fn8_ui::MockBackend {
    use fn8_ui::Backend as _;
    let mock = fn8_ui::MockBackend::new();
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
