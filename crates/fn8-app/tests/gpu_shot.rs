//! `gpu_shot`: pictures of the gallery and of Settings with no visible window, and the checks
//! of the look on each picture. It needs the GPU (GPUI draws with Direct3D 11), so it runs
//! only with `--ignored`:
//!
//! `scripts/low.cmd cargo test -p fn8-app --test gpu_shot -- --ignored`
//!
//! Each picture is a hidden window (`show: false`, no focus, no taskbar button) of the size of
//! the picture in device pixels, drawn once and read back from the GPU
//! (`Window::render_to_image`). The files go to `scratch/gpui/<view>-<width>x<height>-<theme>.png`.
//! The run fails when a check of the look fails on a picture.

mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use fn8_app::gallery::Gallery;
use fn8_app::model::AppModel;
use fn8_app::shell::{self, AppView, SETTINGS};
use fn8_app::theme::Theme;
use fn8_app::{icons, kit, shot};
use fn8_ui::Backend;
use gpui::{
    AnyWindowHandle, App, AppContext as _, AsyncApp, Bounds, Point, QuitMode, WindowBounds,
    WindowOptions, px, size,
};

/// The sizes of the pictures in device pixels.
const SIZES: [(u32, u32); 2] = [(1280, 800), (2560, 1440)];
/// The views of the pictures.
const VIEWS: [&str; 2] = ["gallery", "settings"];

fn out_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scratch/gpui")
}

fn main() {
    if !std::env::args().any(|arg| arg == "--ignored") {
        println!("gpu_shot: ignored (it needs the GPU; run it with -- --ignored)");
        return;
    }
    std::fs::create_dir_all(out_dir()).expect("scratch/gpui");
    gpui_platform::application()
        .with_assets(icons::Assets)
        // The run closes each picture window before it opens the next one.
        .with_quit_mode(QuitMode::Explicit)
        .run(|cx: &mut App| {
            kit::init(cx);
            shell::init(cx);
            cx.spawn(async move |cx| {
                let mut failures = Vec::new();
                for view in VIEWS {
                    for (width, height) in SIZES {
                        for dark in [true, false] {
                            match shoot(view, width, height, dark, cx).await {
                                Ok(found) => failures.extend(found),
                                Err(error) => failures.push(format!("{view}: {error:#}")),
                            }
                        }
                    }
                }
                println!(
                    "gpu_shot: {} pictures, {} failures",
                    VIEWS.len() * SIZES.len() * 2,
                    failures.len()
                );
                std::process::exit(i32::from(!failures.is_empty()));
            })
            .detach();
        });
}

/// One picture: open the hidden window, wait for the data of the view, draw, read back, save,
/// check.
async fn shoot(
    view: &str,
    width: u32,
    height: u32,
    dark: bool,
    cx: &mut AsyncApp,
) -> gpui::Result<Vec<String>> {
    let theme = if dark { "dark" } else { "light" };
    let name = format!("{view}-{width}x{height}-{theme}");
    cx.update(|cx| {
        Theme::set(dark, cx);
    });
    let options = WindowOptions {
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
    };
    let window = open(view, dark, options, cx).await?;
    // GPUI keeps the size of a hidden window until it shows it: size it with no show.
    let sized = shell::size_hidden_windows(width, height);
    if sized != 1 {
        window.update(cx, |_, window, _| window.remove_window())?;
        return Ok(vec![format!(
            "{name}: {sized} hidden windows took the size, not 1"
        )]);
    }
    let scale = window.update(cx, |_, window, _| window.scale_factor())?;
    // The mock backend answers on the background executor: the config and the status.
    cx.background_executor()
        .timer(Duration::from_millis(300))
        .await;
    let image = window.update(cx, |_, window, cx| {
        window.draw(cx).clear(cx);
        window.render_to_image()
    })??;
    let quads = window.update(cx, |_, window, _| window.painted_quads())?;
    window.update(cx, |_, window, _| window.remove_window())?;
    let path = out_dir().join(format!("{name}.png"));
    image.save(&path)?;
    let mut failures: Vec<String> =
        shot::hue_failures(image.as_raw(), image.width(), image.height(), &[])
            .into_iter()
            .chain(shot::corner_failures(&quads))
            .map(|failure| format!("{name}: {failure}"))
            .collect();
    if (image.width(), image.height()) != (width, height) {
        failures.push(format!(
            "{name}: the picture is {} x {}, not {width} x {height}",
            image.width(),
            image.height()
        ));
    }
    for failure in &failures {
        eprintln!("FAIL {failure}");
    }
    println!(
        "{name}: scale {scale}, {} ({} failures)",
        path.display(),
        failures.len()
    );
    Ok(failures)
}

/// Open the hidden window of `view`. Settings follows `ui.theme` of its config, as the app
/// does: the mock config gets the theme of the picture.
async fn open(
    view: &str,
    dark: bool,
    options: WindowOptions,
    cx: &mut AsyncApp,
) -> gpui::Result<AnyWindowHandle> {
    let handle = if view == "gallery" {
        cx.update(|cx| cx.open_window(options, |window, cx| cx.new(|cx| Gallery::new(window, cx))))
            .await?
            .into()
    } else {
        let backend: Arc<dyn Backend> = Arc::new(common::themed_mock(dark));
        cx.update(|cx| {
            let model = cx.new(|cx| AppModel::new(backend, cx));
            cx.open_window(options, move |window, cx| {
                cx.new(|cx| AppView::new(model, SETTINGS, Some("capture".into()), window, cx))
            })
        })
        .await?
        .into()
    };
    Ok(handle)
}
