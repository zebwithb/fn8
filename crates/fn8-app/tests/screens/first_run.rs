//! The tests of the first run (WP-GP12).

use gpui::TestAppContext;

use crate::common;

#[gpui::test]
fn the_screen_opens(cx: &mut TestAppContext) {
    let (_, _, _, cx) = common::app(cx, fn8_app::shell::Route::Setup { step: 1 }, false);
    assert!(common::tree(cx).contains("\"SETUP\""));
}
