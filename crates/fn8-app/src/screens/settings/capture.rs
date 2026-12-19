//! Settings > Capture (`Settings.svelte`, `current === "Capture"`): Desktop, Source, Max FPS
//! (while Advanced is off) and Pointer. Each change writes the config.

use fn8_types::config::CaptureMode;
use gpui::{AnyElement, App, Entity, Window};

use super::row;
use crate::kit::{Segment, Segmented, Select, Switch};
use crate::model::AppModel;

/// The help of the row Desktop.
pub const TIP_DESKTOP: &str =
    "fn8 records the desktop while no game runs, so the buffer and the microphone stay on.";
/// The help of the row Source.
pub const TIP_SOURCE: &str =
    "Window shows only the game, and fn8 uses the monitor if the window gives no frames for 3 s.";
/// The help of the row Max FPS.
pub const TIP_MAX_FPS: &str = "fn8 uses 30 fps when a long clip needs it to stay sharp.";
/// The help of the row Pointer.
pub const TIP_POINTER: &str = "Shows the mouse pointer in the clip.";

/// The rows of the section.
pub fn rows(model: &Entity<AppModel>, _window: &mut Window, cx: &mut App) -> Vec<AnyElement> {
    let Some(config) = model.read(cx).config().cloned() else {
        return Vec::new();
    };
    let capture = &config.capture;
    let mut rows = Vec::with_capacity(4);

    let m = model.clone();
    rows.push(row(
        "desktop",
        "Desktop",
        TIP_DESKTOP,
        Switch::new("desktop", "Desktop", capture.desktop).on_change(move |on, _, cx| {
            let on = *on;
            m.update(cx, |model, cx| {
                model.update_config(|c| c.capture.desktop = on, cx)
            });
        }),
        cx,
    ));

    let m = model.clone();
    rows.push(row(
        "source",
        "Source",
        TIP_SOURCE,
        Segmented::new(
            "source",
            "Source",
            vec![
                Segment::new(CaptureMode::Window, "Window"),
                Segment::new(CaptureMode::Monitor, "Monitor"),
            ],
            Some(capture.mode),
        )
        .on_change(move |mode, _, cx| {
            let mode = *mode;
            m.update(cx, |model, cx| {
                model.update_config(|c| c.capture.mode = mode, cx)
            });
        }),
        cx,
    ));

    // With Advanced on, the row Max FPS of the group Advanced sets the same field (spec
    // section 15.4).
    if !config.advanced.enabled {
        let m = model.clone();
        rows.push(row(
            "max-fps",
            "Max FPS",
            TIP_MAX_FPS,
            Select::new(
                "max-fps",
                "Max FPS",
                vec![(60u32, "60".into()), (30u32, "30".into())],
                capture.max_fps.min(60),
            )
            .on_change(move |fps, _, cx| {
                let fps = *fps;
                m.update(cx, |model, cx| {
                    model.update_config(|c| c.capture.max_fps = fps, cx)
                });
            }),
            cx,
        ));
    }

    let m = model.clone();
    rows.push(row(
        "pointer",
        "Pointer",
        TIP_POINTER,
        Switch::new("pointer", "Pointer", capture.cursor).on_change(move |on, _, cx| {
            let on = *on;
            m.update(cx, |model, cx| {
                model.update_config(|c| c.capture.cursor = on, cx)
            });
        }),
        cx,
    ));
    rows
}
