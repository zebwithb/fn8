//! The tests of Settings > Subtitles, PC check, App (WP-GP11).

use gpui::TestAppContext;

use crate::common;

#[gpui::test]
fn the_sections_open(cx: &mut TestAppContext) {
    for slug in ["subtitles", "pc-check", "app"] {
        let (_, _, _, cx) = common::app(cx, fn8_app::shell::Route::settings(Some(slug)), false);
        let title = slug.replace('-', " ").to_uppercase();
        assert!(common::tree(cx).contains(&format!("\"{title}\"")), "{slug}");
    }
}
