//! The tests of Settings > Storage, Games, Highlights (WP-GP10).

use gpui::TestAppContext;

use crate::common;

#[gpui::test]
fn the_sections_open(cx: &mut TestAppContext) {
    for slug in ["storage", "games", "highlights"] {
        let (_, _, _, cx) = common::app(cx, fn8_app::shell::Route::settings(Some(slug)), false);
        let title = slug.replace('-', " ").to_uppercase();
        assert!(common::tree(cx).contains(&format!("\"{title}\"")), "{slug}");
    }
}
