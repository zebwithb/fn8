//! `gpu_shot`: pictures of each screen and each section of Settings (the lists `SCREENS` and
//! `SECTIONS`, with the gallery `Kit` of the demo) with no visible window, and the checks of the
//! look on each picture. It needs the GPU (GPUI draws with Direct3D 11), so it runs only with
//! `--ignored`:
//!
//! `scripts/low.cmd cargo test -p fn8-app --test gpu_shot -- --ignored 1280` (then `2560 dark`
//! and `2560 light`: 1 size and 1 theme for each run keep each run under 60 s; with no
//! argument, all)
//!
//! For each size and theme, 1 hidden window (`show: false`, no focus, no taskbar button) of the
//! size of the picture in device pixels opens each route in turn. It waits until the model
//! has the config, draws until 2 frames in a row paint the same scene, reads the picture back
//! from the GPU (`Window::render_to_image`) and checks the pixels (a hue, an empty picture) and
//! the scene (a radius, a fill or a border with a hue). The accessibility tree of a real window
//! stays off until a screen reader asks, so the tree checks run on the test platform
//! (`tests/look.rs`) at the same sizes. Self-tests: a red text, a red icon and an empty view
//! must fail the pixel checks. The files go to
//! `scratch/gpui/<route>-<width>x<height>-<theme>.png`. The run fails on each failure.

mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use fn8_app::icons::IconName;
use fn8_app::kit::{self, Icon};
use fn8_app::model::{AppModel, Startup, quiet_app};
use fn8_app::screens::settings::{SECTIONS, slug};
use fn8_app::shell::{self, AppView, Route, SCREENS, ScreenId};
use fn8_app::theme::{self, Theme};
use fn8_app::{icons, shot};
use gpui::{
    AnyWindowHandle, App, AppContext as _, AsyncApp, Bounds, IntoElement, ParentElement as _,
    Point, QuitMode, Render, Styled as _, WindowBounds, WindowHandle, WindowOptions, div, px, size,
};

/// The sizes of the pictures in device pixels.
const SIZES: [(u32, u32); 2] = [(1280, 800), (2560, 1440)];
/// The longest run: the GPU rule of the owner is under 60 s.
const BUDGET: Duration = Duration::from_secs(50);

fn out_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scratch/gpui")
}

/// Each route of the lists, with the name of its pictures.
fn routes() -> Vec<(String, Route)> {
    let mut routes: Vec<(String, Route)> = SCREENS
        .iter()
        .filter(|entry| entry.id != ScreenId::Settings)
        .map(|entry| {
            (
                format!("{:?}", entry.id).to_lowercase(),
                Route::of(entry.id),
            )
        })
        .collect();
    routes.extend(SECTIONS.iter().map(|section| {
        (
            format!("settings-{}", slug(section.name)),
            Route::settings(Some(&slug(section.name))),
        )
    }));
    routes
}

fn main() {
    if !std::env::args().any(|arg| arg == "--ignored") {
        println!("gpu_shot: ignored (it needs the GPU; run it with -- --ignored)");
        return;
    }
    // `-- --ignored 1280` or `-- --ignored 2560 dark`: 1 size (and 1 theme), so each run stays
    // under 60 s.
    let only: Option<u32> = std::env::args().find_map(|arg| arg.parse().ok());
    let theme_only: Option<bool> = std::env::args().find_map(|arg| match arg.as_str() {
        "dark" => Some(true),
        "light" => Some(false),
        _ => None,
    });
    std::fs::create_dir_all(out_dir()).expect("scratch/gpui");
    let start = Instant::now();
    gpui_platform::application()
        .with_assets(icons::Assets)
        // The run closes each picture window before it opens the next one.
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx: &mut App| {
            kit::init(cx);
            kit::record_picture_areas(cx);
            shell::init(cx);
            let names = cx.text_system().all_font_names();
            Theme::set_font(theme::pick_font(&names), cx);
            // The pictures show the forced open states of the gallery (the demo never does).
            fn8_app::gallery::show_open_states(cx);
            cx.spawn(async move |cx| {
                let mut failures = Vec::new();
                let mut pictures = 0;
                failures.extend(self_tests(cx).await);
                let sizes = SIZES
                    .into_iter()
                    .filter(|(width, _)| only.is_none_or(|only| only == *width));
                for (width, height) in sizes {
                    for dark in [true, false]
                        .into_iter()
                        .filter(|dark| theme_only.is_none_or(|only| only == *dark))
                    {
                        match shoot_all(width, height, dark, start, &mut pictures, cx).await {
                            Ok(found) => failures.extend(found),
                            Err(error) => failures.push(format!("{width}x{height}: {error:#}")),
                        }
                    }
                }
                for failure in &failures {
                    eprintln!("FAIL {failure}");
                }
                println!(
                    "gpu_shot: {pictures} pictures, 4 self-tests, {} failures, {:.1} s",
                    failures.len(),
                    start.elapsed().as_secs_f32()
                );
                std::process::exit(i32::from(!failures.is_empty()));
            })
            .detach();
        });
}

/// The options of a hidden window of `width` x `height` device pixels.
fn hidden(width: u32, height: u32) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds {
            origin: Point::default(),
            size: size(px(width as f32), px(height as f32)),
        })),
        show: false,
        // No caption: Windows clamps a window with a caption to the screen size plus the
        // frame, so a picture of 2560 x 1440 on a screen of 1440 px would lose 19 px.
        titlebar: None,
        focus: false,
        ..Default::default()
    }
}

/// A settled picture: the pixels, the painted quads and underlines, and the picture areas that
/// the views declared (`kit::picture_area`, device px).
type Picture = (
    image::RgbaImage,
    Vec<gpui::Quad>,
    Vec<gpui::Underline>,
    Vec<shot::Area>,
);

/// Draw `window` until 2 frames in a row paint the same quads (at most 8 frames), draw 1 frame
/// in which each view draws again (so the picture areas of cached views are in the list), then
/// read the picture back.
async fn settled_picture(window: AnyWindowHandle, cx: &mut AsyncApp) -> gpui::Result<Picture> {
    let mut last: Option<Vec<Bounds<gpui::ScaledPixels>>> = None;
    for _ in 0..8 {
        cx.background_executor()
            .timer(Duration::from_millis(16))
            .await;
        let quads: Vec<_> = window.update(cx, |_, window, cx| {
            window.draw(cx).clear(cx);
            window
                .painted_quads()
                .iter()
                .map(|quad| quad.bounds)
                .collect()
        })?;
        if last.as_ref() == Some(&quads) {
            break;
        }
        last = Some(quads);
    }
    let (image, quads, underlines, areas) = window.update(cx, |_, window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
        (
            window.render_to_image(),
            window.painted_quads(),
            window.painted_underlines(),
            kit::picture_areas(window, cx),
        )
    })?;
    Ok((image?, quads, underlines, areas))
}

/// Each route in 1 hidden window of `width` x `height` with the theme `dark`.
async fn shoot_all(
    width: u32,
    height: u32,
    dark: bool,
    start: Instant,
    pictures: &mut usize,
    cx: &mut AsyncApp,
) -> gpui::Result<Vec<String>> {
    let theme_name = if dark { "dark" } else { "light" };
    cx.update(|cx| {
        Theme::set(dark, cx);
    });
    let backend = Arc::new(common::themed_mock(dark));
    let window: WindowHandle<AppView> = cx
        .update(|cx| {
            let model = cx.new(|cx| AppModel::new(quiet_app(backend), Startup::Quiet, cx));
            cx.open_window(hidden(width, height), move |window, cx| {
                cx.new(|cx| AppView::new(model, Route::Library, true, window, cx))
            })
        })
        .await?;
    let any: AnyWindowHandle = window.into();
    let mut failures = Vec::new();
    let sized = shell::size_hidden_windows(width, height);
    if sized != 1 {
        failures.push(format!("{sized} hidden windows took the size, not 1"));
    }
    // The model reads the config on the background executor: wait for it (at most 3 s).
    for _ in 0..100 {
        let ready = window.update(cx, |view, _, cx| view.model().read(cx).config(cx).is_some())?;
        if ready {
            break;
        }
        cx.background_executor()
            .timer(Duration::from_millis(30))
            .await;
    }
    for (name, route) in routes() {
        if start.elapsed() > BUDGET {
            failures.push(format!("{width}x{height}: the run took too long"));
            break;
        }
        window.update(cx, |view, window, cx| view.navigate(route, window, cx))?;
        let (image, quads, underlines, areas) = settled_picture(any, cx).await?;
        let picture = format!("{name}-{width}x{height}-{theme_name}");
        image.save(out_dir().join(format!("{picture}.png")))?;
        *pictures += 1;
        let found: Vec<String> =
            shot::hue_failures(image.as_raw(), image.width(), image.height(), &areas)
                .into_iter()
                .chain(shot::picture_failures(image.as_raw()))
                .chain(shot::scene_failures_in(&quads, &underlines, &areas))
                .chain(shot::area_failures(&areas, image.width(), image.height()))
                .chain(
                    ((image.width(), image.height()) != (width, height))
                        .then(|| format!("the picture is {} x {}", image.width(), image.height())),
                )
                .map(|failure| format!("{picture}: {failure}"))
                .collect();
        println!("{picture}: {} quads, {} failures", quads.len(), found.len());
        failures.extend(found);
    }
    any.update(cx, |_, window, _| window.remove_window())?;
    Ok(failures)
}

/// The element of a self-test.
type DrawProbe = fn(&App) -> gpui::AnyElement;

/// A view of 1 element of a closure, for the self-tests.
struct Probe(DrawProbe);

impl Render for Probe {
    fn render(
        &mut self,
        window: &mut gpui::Window,
        cx: &mut gpui::Context<Self>,
    ) -> impl IntoElement {
        kit::root("probe", window, cx).child((self.0)(cx))
    }
}

/// The self-tests of the pixel checks on the GPU: a red text and a red icon must fail the hue
/// check, an empty view must fail the check of an empty picture, and a red picture in a
/// declared picture area passes the hue check only with its area.
async fn self_tests(cx: &mut AsyncApp) -> Vec<String> {
    let probes: [(&str, DrawProbe, bool); 3] = [
        (
            "red text",
            |_| {
                div()
                    .p(px(20.0))
                    .text_color(gpui::red())
                    .text_size(px(24.0))
                    .child("Red")
                    .into_any_element()
            },
            true,
        ),
        (
            "red icon",
            |_| {
                div()
                    .p(px(20.0))
                    .child(Icon::new(IconName::Star, gpui::red().into()).size(32.0))
                    .into_any_element()
            },
            true,
        ),
        ("empty view", |_| div().into_any_element(), false),
    ];
    let mut failures = Vec::new();
    for (name, probe, hue) in probes {
        let opened = cx
            .update(|cx| cx.open_window(hidden(200, 100), move |_, cx| cx.new(|_| Probe(probe))))
            .await;
        let window: AnyWindowHandle = match opened {
            Ok(window) => window.into(),
            Err(error) => {
                failures.push(format!("self-test {name}: {error:#}"));
                continue;
            }
        };
        shell::size_hidden_windows(200, 100);
        let found = match settled_picture(window, cx).await {
            Ok((image, _, _, _)) => {
                if hue {
                    shot::hue_failures(image.as_raw(), image.width(), image.height(), &[])
                } else {
                    shot::picture_failures(image.as_raw())
                }
            }
            Err(error) => vec![format!("{error:#}")],
        };
        if found.is_empty() {
            failures.push(format!("self-test {name}: the check did not fail"));
        } else {
            println!(
                "self-test {name}: the check fails as it must ({} findings)",
                found.len()
            );
        }
        window
            .update(cx, |_, window, _| window.remove_window())
            .ok();
    }
    failures.extend(picture_area_self_test(cx).await);
    failures
}

/// A red picture inside `kit::picture_area`: the hue check passes with the declared area and
/// fails without it.
async fn picture_area_self_test(cx: &mut AsyncApp) -> Vec<String> {
    let probe: DrawProbe = |_| {
        div()
            .p(px(20.0))
            .child(
                div()
                    .relative()
                    .size(px(40.0))
                    .child(div().size_full().bg(gpui::red()))
                    .child(kit::picture_area()),
            )
            .into_any_element()
    };
    let opened = cx
        .update(|cx| cx.open_window(hidden(200, 100), move |_, cx| cx.new(|_| Probe(probe))))
        .await;
    let window: AnyWindowHandle = match opened {
        Ok(window) => window.into(),
        Err(error) => return vec![format!("self-test picture area: {error:#}")],
    };
    shell::size_hidden_windows(200, 100);
    let failures = match settled_picture(window, cx).await {
        Ok((image, _, _, areas)) => {
            let (w, h) = (image.width(), image.height());
            let with = shot::hue_failures(image.as_raw(), w, h, &areas);
            let without = shot::hue_failures(image.as_raw(), w, h, &[]);
            if areas.len() == 1 && with.is_empty() && !without.is_empty() {
                println!(
                    "self-test picture area: the area passes, the same picture fails without it"
                );
                Vec::new()
            } else {
                vec![format!(
                    "self-test picture area: {} areas, {} findings with it, {} without",
                    areas.len(),
                    with.len(),
                    without.len()
                )]
            }
        }
        Err(error) => vec![format!("self-test picture area: {error:#}")],
    };
    window
        .update(cx, |_, window, _| window.remove_window())
        .ok();
    failures
}
