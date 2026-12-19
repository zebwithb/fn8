//! The tests of the export queue (WP-GP13).

use gpui::TestAppContext;

use crate::common;

#[gpui::test]
fn q_opens_the_queue(cx: &mut TestAppContext) {
    let (_, _, _, cx) = common::app(cx, fn8_app::shell::Route::Library, false);
    common::keys(cx, "q");
    assert!(common::tree(cx).contains("\"QUEUE\""));
}
