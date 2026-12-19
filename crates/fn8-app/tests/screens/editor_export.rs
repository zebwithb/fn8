//! The tests of the editor: the export panel and the save (WP-GP7).

use gpui::TestAppContext;

use crate::common;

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
