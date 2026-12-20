//! The bars: the disk bar (`DiskBar.svelte`), the cap meter (`CapMeter.svelte`) and the
//! progress bar (`.progress`). WP-GP5, WP-GP10 and WP-GP11 use them.
//!
//! - [`ProgressBar`]: a bar of 12 px that looks like a row of block characters. Its fill moves
//!   to a new value in `--dur-fast` (100 ms, linear) while motion is on, and at once with
//!   motion off (`design/v2/spec.md` section 23). A motion that ended asks for no frame.
//! - [`DiskBar`]: the info bar `Disk low` or `Disk full` of [`fn8_view::disk::disk_bar`], with
//!   the button `Storage`.
//! - [`CapMeter`]: `CAP`, its help glyph, the text of [`fn8_view::highlights::cap_meter`] and a
//!   progress bar with the name `Highlights`. It is the block at the bottom of the sidebar of
//!   the list Highlights (`.storage`).
//! - [`Meter`]: a small meter of 56 x 8 px with no motion (the main button of the export
//!   panel, the `Queue` button of the status bar).

use std::rc::Rc;
use std::time::Instant;

use fn8_view::disk::{DiskBarKind, DiskBarView};
use fn8_view::highlights::{TIP_CAP_METER, cap_meter};
use fn8_view::motion::MotionToken;
use gpui::{
    Animation, AnimationExt as _, App, Bounds, Div, ElementId, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, RenderOnce, Role, SharedString,
    StatefulInteractiveElement as _, StyleRefinement, Styled, Window, canvas, div, fill, point,
    prelude::FluentBuilder as _, px, relative, size as area,
};

use super::motion::{duration, motion_on, running};
use super::{Button, Help, InfoBar, MarkKind, StyleExt as _, child_id, data, text};
use crate::theme::{font, size, theme};

/// A click callback with no value.
type OnClick = Rc<dyn Fn(&mut Window, &mut App)>;

/// The height of a progress bar (`.progress`).
pub const PROGRESS_HEIGHT: f32 = 12.0;
/// The width of 1 block of a progress bar with its gap: 7 px of fill, then 1 px of
/// `--sunken` (`.progress::after`).
pub const BLOCK: f32 = 8.0;

/// The motion of the fill of 1 progress bar.
#[derive(Default)]
struct FillMotion {
    /// The value of the last frame, and the value that the fill moves from.
    to: Option<f64>,
    from: f64,
    started: Option<Instant>,
    generation: u64,
}

/// A progress bar of 0 to 100 %. It takes the width that the caller gives it (default: the
/// full width of its parent; it is [`Styled`]).
#[derive(IntoElement)]
pub struct ProgressBar {
    id: ElementId,
    name: SharedString,
    percent: f64,
    base: Div,
}

impl ProgressBar {
    /// A bar at `percent` (clamped to 0 to 100) with the name `name` for a screen reader, for
    /// example `Export progress`.
    pub fn new(id: impl Into<ElementId>, name: impl Into<SharedString>, percent: f64) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            percent: if percent.is_finite() {
                percent.clamp(0.0, 100.0)
            } else {
                0.0
            },
            base: div().w_full(),
        }
    }
}

impl Styled for ProgressBar {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl RenderOnce for ProgressBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = theme(cx).colors;
        let now = cx.background_executor().now();
        let on = motion_on(cx);
        let percent = self.percent;
        let state =
            window.use_keyed_state(child_id(&self.id, "fill"), cx, |_, _| FillMotion::default());
        state.update(cx, |fill, _| {
            if fill.to != Some(percent) {
                fill.from = fill.to.unwrap_or(percent);
                fill.to = Some(percent);
                fill.generation += 1;
                fill.started = (on && fill.from != percent).then_some(now);
            }
            if !on {
                fill.started = None;
            }
        });
        let motion = state.read(cx);
        let moving = running(motion.started, MotionToken::Fast, now);
        let (from, generation) = (motion.from, motion.generation);
        let bar = div().absolute().top_0().bottom_0().left_0().bg(c.text);
        let fill_element = if moving {
            // Linear, as `--ease-linear`; the animation starts with the frame of the change.
            bar.with_animation(
                child_id(&self.id, format!("fill-{generation}")),
                Animation::new(duration(MotionToken::Fast)),
                move |el, t| {
                    el.w(relative(
                        ((from + (percent - from) * f64::from(t)) / 100.0) as f32,
                    ))
                },
            )
            .into_any_element()
        } else {
            bar.w(relative((percent / 100.0) as f32)).into_any_element()
        };
        let gap = c.sunken;
        self.base
            .id(self.id.clone())
            .role(Role::ProgressIndicator)
            .aria_label(self.name.clone())
            .aria_numeric_value(percent.round())
            .aria_min_numeric_value(0.0)
            .aria_max_numeric_value(100.0)
            .relative()
            .flex_none()
            .h(px(PROGRESS_HEIGHT))
            .border(px(size::LINE))
            .border_color(c.stroke_control)
            .bg(c.sunken)
            .child(
                div()
                    .relative()
                    .size_full()
                    .overflow_hidden()
                    .child(fill_element)
                    // The gaps of the blocks over the fill (`.progress::after`).
                    .child(
                        canvas(
                            |_, _, _| {},
                            move |bounds, _, window, _| paint_gaps(bounds, gap, window),
                        )
                        .absolute()
                        .size_full(),
                    ),
            )
    }
}

/// The 1 px gaps of the blocks: 1 at the end of each 8 px from the left edge.
fn paint_gaps(bounds: Bounds<Pixels>, color: gpui::Rgba, window: &mut Window) {
    let width = f32::from(bounds.size.width);
    let mut x = BLOCK - size::LINE;
    while x < width {
        window.paint_quad(fill(
            Bounds::new(
                point(bounds.origin.x + px(x), bounds.origin.y),
                area(px(size::LINE), bounds.size.height),
            ),
            color,
        ));
        x += BLOCK;
    }
}

/// The width and the height of a [`Meter`].
pub const METER_WIDTH: f32 = 56.0;
pub const METER_HEIGHT: f32 = 8.0;

/// A small meter of 56 x 8 px (0 to 100 %): the fill in the text color on `--sunken` in a
/// frame of `--stroke-control`, with no motion. The percent of a Save job in the main button
/// of the export panel, of the jobs in the `Queue` button of the status bar. It is a progress
/// bar for a screen reader, with its name and its value, unless it is [`Meter::decorative`].
#[derive(IntoElement)]
pub struct Meter {
    id: ElementId,
    name: SharedString,
    percent: f64,
    decorative: bool,
}

impl Meter {
    /// A meter at `percent` (clamped to 0 to 100) with the name `name`, for example
    /// `Save progress`.
    pub fn new(
        id: impl Into<ElementId>,
        name: impl Into<SharedString>,
        percent: impl Into<f64>,
    ) -> Self {
        let percent = percent.into();
        Self {
            id: id.into(),
            name: name.into(),
            percent: if percent.is_finite() {
                percent.clamp(0.0, 100.0)
            } else {
                0.0
            },
            decorative: false,
        }
    }

    /// No role, no name and no value (`aria-hidden` of both meters of the Svelte app): the
    /// button around the meter says the percent in its own name.
    pub fn decorative(mut self) -> Self {
        self.decorative = true;
        self
    }
}

impl RenderOnce for Meter {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = theme(cx).colors;
        div()
            .id(self.id)
            .when(!self.decorative, |el| {
                el.role(Role::ProgressIndicator)
                    .aria_label(self.name)
                    .aria_numeric_value(self.percent.round())
                    .aria_min_numeric_value(0.0)
                    .aria_max_numeric_value(100.0)
            })
            .flex_none()
            .w(px(METER_WIDTH))
            .h(px(METER_HEIGHT))
            .border(px(size::LINE))
            .border_color(c.stroke_control)
            .bg(c.sunken)
            .child(
                div()
                    .h_full()
                    .w(relative((self.percent / 100.0) as f32))
                    .bg(c.text),
            )
    }
}

/// The info bar `Disk low` or `Disk full` (`DiskBar.svelte`): the free space of the drive of
/// the clip folder, and `Storage` (Settings > Storage).
#[derive(IntoElement)]
pub struct DiskBar {
    id: ElementId,
    view: DiskBarView,
    on_storage: OnClick,
}

impl DiskBar {
    /// The bar of `view` (from [`fn8_view::disk::disk_bar`]); `on_storage` opens Settings >
    /// Storage.
    pub fn new(
        id: impl Into<ElementId>,
        view: DiskBarView,
        on_storage: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            view,
            on_storage: Rc::new(on_storage),
        }
    }
}

impl RenderOnce for DiskBar {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let kind = match self.view.kind {
            DiskBarKind::Warning => MarkKind::Warning,
            DiskBarKind::Error => MarkKind::Error,
        };
        let on_storage = self.on_storage;
        InfoBar::new(self.id.clone(), kind, self.view.title)
            .detail(self.view.detail)
            .tip(self.view.tip)
            .action(
                Button::new(child_id(&self.id, "storage"), "Storage")
                    .on_click(move |_, window, cx| on_storage(window, cx)),
            )
    }
}

/// The cap meter at the bottom of the sidebar of the list Highlights (`CapMeter.svelte`,
/// `design/v2/spec.md` section 20.5): the size of the list against the cap, as a text and a
/// bar. It has no state "full" of its own.
#[derive(IntoElement)]
pub struct CapMeter {
    id: ElementId,
    used_bytes: u64,
    cap_bytes: u64,
}

impl CapMeter {
    /// The meter of `used_bytes` against `cap_bytes`.
    pub fn new(id: impl Into<ElementId>, used_bytes: u64, cap_bytes: u64) -> Self {
        Self {
            id: id.into(),
            used_bytes,
            cap_bytes,
        }
    }
}

impl RenderOnce for CapMeter {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = theme(cx).colors;
        let meter = cap_meter(self.used_bytes, self.cap_bytes);
        div()
            .id(self.id.clone())
            .flex()
            .flex_col()
            .gap(px(6.0))
            .mt_auto()
            .px(px(size::SPACE_4))
            .py(px(size::SPACE_3))
            .border_t(px(size::LINE))
            .border_color(c.stroke)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(size::SPACE_2))
                    .text_color(c.text_secondary)
                    .type_style(font::CAPTION_STRONG)
                    .child(text(child_id(&self.id, "label"), "CAP"))
                    .child(Help::new(child_id(&self.id, "help"), "Cap", TIP_CAP_METER).up()),
            )
            .child(data(child_id(&self.id, "text"), meter.text))
            .child(ProgressBar::new(
                child_id(&self.id, "bar"),
                "Highlights",
                meter.percent,
            ))
    }
}
