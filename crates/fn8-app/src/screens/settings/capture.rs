//! Settings > Capture (`Settings.svelte`, `current === "Capture"`): Desktop, Source, Max FPS
//! (while Advanced is off) and Pointer. Each change writes the config. The pattern of a
//! section: a view that observes the config and draws 1 [`row`] for each setting.

use fn8_types::config::CaptureMode;
use gpui::{
    Context, Entity, IntoElement, ParentElement as _, Render, Styled as _, Subscription, Window,
    div,
};

use super::{Section, row};
use crate::kit::{Segment, Segmented, Select, Switch};
use crate::model::{AppModel, PartKind};
use crate::shell::AppView;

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

/// The section Capture.
pub struct CaptureSection {
    model: Entity<AppModel>,
    _observe: Subscription,
}

impl Section for CaptureSection {
    fn new(
        model: Entity<AppModel>,
        _app: Entity<AppView>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let observe = AppModel::observe(&model, PartKind::Config, cx, |_, cx| cx.notify());
        Self {
            model,
            _observe: observe,
        }
    }
}

impl Render for CaptureSection {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let section = div().flex().flex_col();
        let Some(config) = self.model.read(cx).config(cx).cloned() else {
            return section;
        };
        let capture = &config.capture;
        let mut rows = Vec::with_capacity(4);

        let m = self.model.clone();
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

        let m = self.model.clone();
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
            let m = self.model.clone();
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

        let m = self.model.clone();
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
        section.children(rows)
    }
}
