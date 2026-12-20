//! The checks of the look on the element tree and on the painted scene of each screen and each
//! section of Settings (the lists `SCREENS` and `SECTIONS`: a new screen is checked with no edit
//! here), dark and light, at 1280 x 800 and 2560 x 1440, on the test platform of GPUI (no GPU):
//! no corner that is not square, no fill, border or underline with a hue, no visible text of
//! more than 6 words that is not data, no control with no name, and no Tab stop that is no
//! named control. The source check reads each file of the crate. Each check has a self-test
//! with 1 bad input. The pixel check runs on the GPU pictures (`gpu_shot`).

mod common;

use std::path::Path;

use common::themed_mock;
use fn8_app::screens::settings::{SECTIONS, slug};
use fn8_app::shell::{Route, SCREENS, ScreenId};
use fn8_app::shot;
use fn8_app::theme::Theme;
use gpui::{
    IntoElement, ParentElement as _, Render, Styled as _, TestAppContext, VisualTestContext, div,
    px, size,
};

/// The sizes of the checks.
const SIZES: [(f32, f32); 2] = [(1280.0, 800.0), (2560.0, 1440.0)];

/// The failures of the tree and the scene of the window, and with `walk`, of each Tab stop. The
/// picture areas that a screen declares (`kit::picture_area`) may have color.
fn failures(name: &str, walk: bool, cx: &mut VisualTestContext) -> Vec<String> {
    let tree = common::tree(cx);
    let (quads, underlines, areas) = scene(cx);
    let (width, height) = device_size(cx);
    let mut failures: Vec<String> = shot::tree_failures(&tree)
        .into_iter()
        .chain(shot::scene_failures_in(&quads, &underlines, &areas))
        .chain(shot::area_failures(&areas, width, height))
        .collect();
    // The top bar and the status bar draw at least 3 quads: fewer is an empty view.
    if quads.len() < 3 {
        failures.push(format!("the scene has {} quads", quads.len()));
    }
    if walk {
        let stops: serde_json::Value = serde_json::from_str(&tree).expect("JSON");
        let count = stops["frame"]["tab_stop_count"].as_u64().unwrap_or(0);
        for _ in 0..count.min(80) {
            common::keys(cx, "tab");
            failures.extend(shot::focus_failures(&common::tree(cx)));
        }
    }
    failures
        .into_iter()
        .map(|failure| format!("{name}: {failure}"))
        .collect()
}

/// Each route of the lists: each screen of `SCREENS` (the demo has `Kit`), and Settings on
/// each section of `SECTIONS`.
fn routes() -> Vec<(String, Route)> {
    let mut routes: Vec<(String, Route)> = SCREENS
        .iter()
        .filter(|entry| entry.id != ScreenId::Settings)
        .map(|entry| (format!("{:?}", entry.id), Route::of(entry.id)))
        .collect();
    routes.extend(SECTIONS.iter().map(|section| {
        (
            format!("Settings {}", section.name),
            Route::settings(Some(&slug(section.name))),
        )
    }));
    routes
}

#[gpui::test]
fn each_screen_passes_the_checks(cx: &mut TestAppContext) {
    common::init(cx);
    cx.update(fn8_app::kit::record_picture_areas);
    let mut all = Vec::new();
    for dark in [true, false] {
        cx.update(|cx| {
            Theme::set(dark, cx);
        });
        for (name, route) in routes() {
            for (width, height) in SIZES {
                let mock = std::sync::Arc::new(themed_mock(dark));
                let (_, _, _, window) = common::app_on(cx, mock, route.clone(), true);
                window.simulate_resize(size(px(width), px(height)));
                window.run_until_parked();
                let theme = if dark { "dark" } else { "light" };
                // Each Tab stop once for each screen: dark, 1280 x 800.
                let walk = dark && width < 2000.0;
                all.extend(failures(
                    &format!("{name} {width}x{height} {theme}"),
                    walk,
                    window,
                ));
                let shown = window.update(|_, cx| fn8_app::theme::theme(cx).dark);
                assert_eq!(shown, dark, "the window follows ui.theme of the config");
            }
        }
    }
    assert!(all.is_empty(), "{all:#?}");
}

/// A view that draws 1 element of a closure.
struct Bad(fn() -> gpui::AnyElement);

impl Render for Bad {
    fn render(
        &mut self,
        window: &mut gpui::Window,
        cx: &mut gpui::Context<Self>,
    ) -> impl IntoElement {
        fn8_app::kit::root("bad", window, cx).child((self.0)())
    }
}

/// The painted scene of a frame that drew each view again, and the picture areas of it.
fn scene(cx: &mut VisualTestContext) -> (Vec<gpui::Quad>, Vec<gpui::Underline>, Vec<shot::Area>) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.update(|window, cx| {
        (
            window.painted_quads(),
            window.painted_underlines(),
            fn8_app::kit::picture_areas(window, cx),
        )
    })
}

/// The size of the window in device px.
fn device_size(cx: &mut VisualTestContext) -> (u32, u32) {
    cx.update(|window, _| {
        let size = window.viewport_size();
        let scale = window.scale_factor();
        (
            (f32::from(size.width) * scale) as u32,
            (f32::from(size.height) * scale) as u32,
        )
    })
}

/// The failures of the scene, the tree and the Tab stops of a view of `bad`.
fn bad_failures(cx: &mut TestAppContext, bad: fn() -> gpui::AnyElement) -> Vec<String> {
    common::init(cx);
    cx.update(fn8_app::kit::record_picture_areas);
    let (_, window) = cx.add_window_view(move |_, _| Bad(bad));
    window.run_until_parked();
    let tree = common::tree(window);
    let (quads, underlines, areas) = scene(window);
    let (width, height) = device_size(window);
    let mut failures: Vec<String> = shot::tree_failures(&tree)
        .into_iter()
        .chain(shot::scene_failures_in(&quads, &underlines, &areas))
        .chain(shot::area_failures(&areas, width, height))
        .collect();
    failures.extend(shot::focus_failures(&common::tree(window)));
    failures
}

#[gpui::test]
fn a_picture_area_counts_its_visible_part_and_never_the_whole_window(cx: &mut TestAppContext) {
    // A picture of 100 px in a box of 40 px that clips it: only the 40 px count.
    common::init(cx);
    cx.update(fn8_app::kit::record_picture_areas);
    let (_, window) = cx.add_window_view(|_, _| {
        Bad(|| {
            div()
                .h(px(40.0))
                .w(px(80.0))
                .overflow_hidden()
                .child(
                    div()
                        .relative()
                        .w(px(80.0))
                        .h(px(100.0))
                        .child(fn8_app::kit::picture_area()),
                )
                .into_any_element()
        })
    });
    let (_, _, areas) = scene(window);
    let scale = window.update(|window, _| window.scale_factor());
    assert_eq!(areas.len(), 1, "{areas:?}");
    assert!(
        f64::from(areas[0].3) <= f64::from(40.0 * scale) + 1.0,
        "the hidden part of the picture counts: {areas:?}"
    );
    // A screen that declares its whole window as a picture fails the checks.
    let failures = bad_failures(cx, || {
        div()
            .relative()
            .size_full()
            .child(div().size_full().bg(gpui::red()))
            .child(fn8_app::kit::picture_area())
            .into_any_element()
    });
    assert!(
        failures
            .iter()
            .any(|f| f.contains("covers most of the window")),
        "{failures:?}"
    );
}

#[gpui::test]
fn the_app_keeps_no_picture_area_outside_a_test_or_a_picture_run(cx: &mut TestAppContext) {
    common::init(cx);
    let (_, window) = cx.add_window_view(|_, _| {
        Bad(|| {
            div()
                .relative()
                .size(px(40.0))
                .child(fn8_app::kit::picture_area())
                .into_any_element()
        })
    });
    let (_, _, areas) = scene(window);
    assert!(areas.is_empty(), "the app keeps a list: {areas:?}");
}

#[gpui::test]
fn the_checks_fail_on_a_round_corner(cx: &mut TestAppContext) {
    let failures = bad_failures(cx, || {
        div()
            .size(px(40.0))
            .bg(gpui::white())
            .rounded(px(4.0))
            .into_any_element()
    });
    assert!(
        failures.iter().any(|f| f.contains("not square")),
        "{failures:?}"
    );
}

#[gpui::test]
fn the_checks_fail_on_a_fill_with_a_hue(cx: &mut TestAppContext) {
    let failures = bad_failures(cx, || {
        div().size(px(40.0)).bg(gpui::red()).into_any_element()
    });
    assert!(
        failures.iter().any(|f| f.contains("fill has a hue")),
        "{failures:?}"
    );
}

#[gpui::test]
fn a_declared_picture_area_may_have_color_and_nothing_else(cx: &mut TestAppContext) {
    // A red quad inside a picture area (a thumbnail, the video, the color wheel) passes, a blue
    // quad next to it fails, and a radius inside the area still fails.
    let failures = bad_failures(cx, || {
        div()
            .flex()
            .child(
                div()
                    .relative()
                    .size(px(40.0))
                    .child(div().size_full().bg(gpui::red()))
                    .child(fn8_app::kit::picture_area()),
            )
            .child(div().size(px(40.0)).bg(gpui::blue()))
            .child(
                div()
                    .relative()
                    .size(px(40.0))
                    .child(div().size_full().bg(gpui::white()).rounded(px(4.0)))
                    .child(fn8_app::kit::picture_area()),
            )
            .into_any_element()
    });
    let hues: Vec<&String> = failures.iter().filter(|f| f.contains("hue")).collect();
    assert_eq!(hues.len(), 1, "only the quad outside fails: {failures:?}");
    assert!(
        failures.iter().any(|f| f.contains("not square")),
        "{failures:?}"
    );
}

#[gpui::test]
fn the_checks_fail_on_a_border_with_a_hue(cx: &mut TestAppContext) {
    let failures = bad_failures(cx, || {
        div()
            .size(px(40.0))
            .border(px(1.0))
            .border_color(gpui::blue())
            .into_any_element()
    });
    assert!(
        failures.iter().any(|f| f.contains("border")),
        "{failures:?}"
    );
}

#[gpui::test]
fn the_checks_fail_on_a_sentence(cx: &mut TestAppContext) {
    let failures = bad_failures(cx, || {
        fn8_app::kit::text("sentence", "one two three four five six seven").into_any_element()
    });
    assert!(
        failures.iter().any(|f| f.contains("7 words")),
        "{failures:?}"
    );
}

/// A clickable element that takes the focus with Tab but has no role and no name.
struct Nameless(gpui::FocusHandle);

impl Render for Nameless {
    fn render(
        &mut self,
        window: &mut gpui::Window,
        cx: &mut gpui::Context<Self>,
    ) -> impl IntoElement {
        use gpui::{InteractiveElement as _, StatefulInteractiveElement as _};
        fn8_app::kit::root("bad", window, cx).child(
            div()
                .id("click")
                .size(px(40.0))
                .track_focus(&self.0)
                .on_click(|_, _, _| {}),
        )
    }
}

#[gpui::test]
fn the_checks_fail_on_a_clickable_element_with_no_role(cx: &mut TestAppContext) {
    common::init(cx);
    let (_, window) = cx.add_window_view(|_, cx| Nameless(cx.focus_handle().tab_stop(true)));
    common::keys(window, "tab");
    let failures = shot::focus_failures(&common::tree(window));
    assert!(
        failures.iter().any(|f| f.contains("Tab stop")),
        "a clickable element with focus but no role: {failures:?}"
    );
}

/// Each `.rs` file under `folder`.
fn sources(folder: &Path, files: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(folder)
        .expect("a source folder")
        .flatten()
    {
        let path = entry.path();
        if path.is_dir() {
            sources(&path, files);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            files.push(path);
        }
    }
}

#[gpui::test]
fn the_source_has_no_sentence_and_no_round_corner_and_no_real_microphone(_: &mut TestAppContext) {
    let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    sources(&crate_dir.join("src"), &mut files);
    sources(&crate_dir.join("tests"), &mut files);
    assert!(files.len() > 20, "the sources: {}", files.len());
    let mut failures = Vec::new();
    for file in &files {
        let source = std::fs::read_to_string(file).expect("a source file");
        let name = file
            .strip_prefix(crate_dir)
            .unwrap_or(file)
            .display()
            .to_string()
            .replace('\\', "/");
        if name.starts_with("src/") {
            failures.extend(shot::source_failures(&name, &source));
            failures.extend(fn8_app::model::gate_failures(&name, &source));
        }
        failures.extend(shot::quiet_app_failures(&name, &source, "src/shell/mod.rs"));
    }
    assert!(failures.is_empty(), "{failures:#?}");
}
