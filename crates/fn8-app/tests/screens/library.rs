//! The tests of the Library (WP-GP5).

use gpui::TestAppContext;

use crate::common;

#[gpui::test]
fn the_screen_opens(cx: &mut TestAppContext) {
    let (_, _, _, cx) = common::app(cx, fn8_app::shell::Route::Library, false);
    assert!(common::tree(cx).contains("\"LIBRARY\""));
}
