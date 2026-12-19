//! The checks of the look on the element tree and on the painted scene of the gallery and of
//! Settings, dark and light, on the test platform of GPUI (no GPU): no corner that is not
//! square, no border with a hue, no visible text of more than 6 words that is not data, and
//! no control with no name. The pixel check runs on the GPU pictures (`gpu_shot`).

mod common;

use std::sync::Arc;

use fn8_app::gallery::Gallery;
use fn8_app::model::AppModel;
use fn8_app::shell::{AppView, SETTINGS};
use fn8_app::shot;
use fn8_app::theme::Theme;
use fn8_ui::Backend;
use gpui::{AppContext as _, TestAppContext, VisualTestContext};

fn check(name: &str, cx: &mut VisualTestContext) {
    cx.simulate_accessibility_activation();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let tree = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("an accessibility tree");
    let quads = cx.update(|window, _| window.painted_quads());
    assert!(
        quads.len() > 20,
        "{name}: the scene has {} quads",
        quads.len()
    );
    let failures: Vec<String> = shot::tree_failures(&tree)
        .into_iter()
        .chain(shot::corner_failures(&quads))
        .collect();
    assert!(failures.is_empty(), "{name}: {failures:#?}");
}

fn init(dark: bool, cx: &mut TestAppContext) {
    cx.update(|cx| {
        fn8_app::kit::init(cx);
        fn8_app::shell::init(cx);
        Theme::set(dark, cx);
    });
}

#[gpui::test]
fn gallery_dark_and_light(cx: &mut TestAppContext) {
    for dark in [true, false] {
        init(dark, cx);
        let (_, window) = cx.add_window_view(Gallery::new);
        check(
            if dark {
                "gallery dark"
            } else {
                "gallery light"
            },
            window,
        );
    }
}

#[gpui::test]
fn settings_dark_and_light(cx: &mut TestAppContext) {
    for dark in [true, false] {
        init(dark, cx);
        let backend: Arc<dyn Backend> = Arc::new(common::themed_mock(dark));
        let model = cx.new(|cx| AppModel::new(backend, cx));
        let (_, window) = cx.add_window_view(move |window, cx| {
            AppView::new(model, SETTINGS, Some("capture".into()), window, cx)
        });
        check(
            if dark {
                "settings dark"
            } else {
                "settings light"
            },
            window,
        );
        let shown = window.update(|_, cx| fn8_app::theme::theme(cx).dark);
        assert_eq!(shown, dark, "the window follows ui.theme of the config");
    }
}

#[gpui::test]
fn the_checks_fail_on_a_round_corner(cx: &mut TestAppContext) {
    use gpui::{IntoElement, ParentElement as _, Render, Styled as _, div, px};
    struct Round;
    impl Render for Round {
        fn render(
            &mut self,
            _: &mut gpui::Window,
            _: &mut gpui::Context<Self>,
        ) -> impl IntoElement {
            div()
                .size(px(100.0))
                .child(div().size(px(40.0)).bg(gpui::white()).rounded(px(4.0)))
        }
    }
    let (_, window) = cx.add_window_view(|_, _| Round);
    window.run_until_parked();
    let quads = window.update(|window, _| window.painted_quads());
    assert!(
        !shot::corner_failures(&quads).is_empty(),
        "the self-test finds the round corner"
    );
}
