//! The slider (`.slider`): a value from `min` (0 by default) to 100. A press on the slider
//! starts a drag with pointer capture: the drag follows the pointer outside the slider until
//! the button goes up, and a drag that started on another element never changes it.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    App, Bounds, DispatchPhase, ElementId, FocusHandle, Hitbox, HitboxBehavior,
    InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement as _, Pixels, RenderOnce, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, canvas, div, prelude::FluentBuilder as _,
    px, relative,
};

use super::{Look, child_id, focus_ring, key, use_focus};
use crate::theme::{size, theme};

/// The width of a slider, and of a small one.
const WIDTH: f32 = 144.0;
const WIDTH_SMALL: f32 = 72.0;
/// The thumb: 8 x 16 px.
const THUMB_WIDTH: f32 = 8.0;
const THUMB_HEIGHT: f32 = 16.0;
/// The track: 4 px high.
const TRACK: f32 = 4.0;

/// The value of a key: arrows 1, Page keys 10, Home `min`, End 100. `None`: not a key of
/// the slider.
pub(crate) fn key_value(key: &str, value: u8, min: u8) -> Option<u8> {
    let next = match key {
        "right" | "up" => i32::from(value) + 1,
        "left" | "down" => i32::from(value) - 1,
        "pageup" => i32::from(value) + 10,
        "pagedown" => i32::from(value) - 10,
        "home" => i32::from(min),
        "end" => 100,
        _ => return None,
    };
    Some(next.clamp(i32::from(min), 100) as u8)
}

/// The value of a pointer at `x` on a track of `bounds`, rounded, at least `min`.
fn pointer_value(x: Pixels, bounds: Bounds<Pixels>, min: u8) -> u8 {
    let width = f32::from(bounds.size.width).max(1.0);
    let share = (f32::from(x - bounds.origin.x) / width).clamp(0.0, 1.0);
    ((share * 100.0).round() as u8).max(min)
}

/// A change callback.
type OnChange = Rc<dyn Fn(&u8, &mut Window, &mut App)>;

/// The drag of a slider: the press started on it, and the last value that it sent.
#[derive(Default)]
struct Drag {
    grab: Cell<bool>,
    last: Cell<u8>,
}

impl Drag {
    /// Send the value of the pointer at `x` when it differs from the last one.
    fn send(
        &self,
        x: Pixels,
        area: Bounds<Pixels>,
        min: u8,
        on_change: Option<&OnChange>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let next = pointer_value(x, area, min);
        if next != self.last.get() {
            self.last.set(next);
            if let Some(on_change) = on_change {
                on_change(&next, window, cx);
            }
        }
    }
}

/// The pointer of a slider of `area`: a press on its hitbox grabs it (pointer capture and the
/// focus); while it is grabbed, each move outside the slider still sets the value; the release
/// ends the drag.
fn listen(
    area: Bounds<Pixels>,
    hitbox: &Hitbox,
    drag: &Rc<Drag>,
    min: u8,
    on_change: Option<OnChange>,
    focus: FocusHandle,
    window: &mut Window,
) {
    let down_hitbox = hitbox.clone();
    let down_drag = Rc::clone(drag);
    let down_change = on_change.clone();
    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble
            || event.button != MouseButton::Left
            || !down_hitbox.is_hovered(window)
        {
            return;
        }
        down_drag.grab.set(true);
        window.capture_pointer(down_hitbox.id);
        window.focus(&focus, cx);
        down_drag.send(
            event.position.x,
            area,
            min,
            down_change.as_ref(),
            window,
            cx,
        );
    });
    let move_drag = Rc::clone(drag);
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble || !move_drag.grab.get() {
            return;
        }
        if event.pressed_button != Some(MouseButton::Left) {
            move_drag.grab.set(false);
            window.release_pointer();
            return;
        }
        move_drag.send(event.position.x, area, min, on_change.as_ref(), window, cx);
    });
    let up_drag = Rc::clone(drag);
    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, _| {
        if phase == DispatchPhase::Bubble && event.button == MouseButton::Left && up_drag.grab.get()
        {
            up_drag.grab.set(false);
            window.release_pointer();
        }
    });
}

/// A slider from `min` to 100. Pointer press and drag, the arrow keys (1), the Page keys (10),
/// Home and End.
#[derive(IntoElement)]
pub struct Slider {
    id: ElementId,
    aria: SharedString,
    value: u8,
    min: u8,
    small: bool,
    disabled: bool,
    on_change: Option<OnChange>,
    look: Look,
}

impl Slider {
    /// A slider at `value` (0 to 100) with the name `aria`.
    pub fn new(id: impl Into<ElementId>, aria: impl Into<SharedString>, value: u8) -> Self {
        Self {
            id: id.into(),
            aria: aria.into(),
            value: value.min(100),
            min: 0,
            small: false,
            disabled: false,
            on_change: None,
            look: Look::Rest,
        }
    }

    /// The lowest value.
    pub fn min(mut self, min: u8) -> Self {
        self.min = min.min(100);
        self
    }

    /// A slider of 72 px (`.slider--small`).
    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }

    /// A disabled slider takes no input and no focus.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// A state of the gallery (the focus ring) with no key.
    pub fn look(mut self, look: Look) -> Self {
        self.look = look;
        self
    }

    /// The new value.
    pub fn on_change(mut self, f: impl Fn(&u8, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for Slider {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = theme(cx).colors;
        let focus = use_focus(&self.id, window, cx);
        let drag = window
            .use_keyed_state(child_id(&self.id, "drag"), cx, |_, _| {
                Rc::new(Drag::default())
            })
            .read(cx)
            .clone();
        let ring = focus_ring(&focus, 0.0, self.look, window, cx);
        let value = self.value;
        let min = self.min;
        drag.last.set(value);
        let share = relative(f32::from(value) / 100.0);
        let (fill, thumb) = if self.disabled {
            (c.text_disabled, c.text_disabled)
        } else {
            (c.text, c.text)
        };
        let on_key = self.on_change.clone();
        let pointer = (!self.disabled).then(|| (self.on_change.clone(), focus.clone()));
        div()
            .id(self.id.clone())
            .debug_selector(|| self.id.to_string())
            .role(Role::Slider)
            .aria_label(self.aria.clone())
            .aria_numeric_value(f64::from(value))
            .aria_min_numeric_value(f64::from(min))
            .aria_max_numeric_value(100.0)
            .relative()
            .flex_none()
            .w(px(if self.small { WIDTH_SMALL } else { WIDTH }))
            .h(px(size::CONTROL_HEIGHT))
            .when(!self.disabled, |el| {
                el.key_context(super::CONTROL)
                    .track_focus(&focus.tab_stop(true))
                    .cursor_pointer()
                    .on_key_down(move |event, window, cx| {
                        let Some(next) = key(event).and_then(|k| key_value(k, value, min)) else {
                            return;
                        };
                        cx.stop_propagation();
                        if let Some(on_change) = on_key.as_ref() {
                            on_change(&next, window, cx);
                        }
                    })
            })
            .child(
                canvas(
                    |area, window, _| window.insert_hitbox(area, HitboxBehavior::Normal),
                    move |area, hitbox, window, _| {
                        if let Some((on_change, focus)) = pointer {
                            listen(area, &hitbox, &drag, min, on_change, focus, window);
                        }
                    },
                )
                .absolute()
                .size_full(),
            )
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px((size::CONTROL_HEIGHT - TRACK) / 2.0))
                    .h(px(TRACK))
                    .border(px(size::LINE))
                    .border_color(c.stroke_control)
                    .bg(c.sunken),
            )
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top(px((size::CONTROL_HEIGHT - TRACK) / 2.0))
                    .h(px(TRACK))
                    .w(share)
                    .bg(fill),
            )
            .child(
                div()
                    .absolute()
                    .left(share)
                    .ml(px(-THUMB_WIDTH / 2.0))
                    .top(px((size::CONTROL_HEIGHT - THUMB_HEIGHT) / 2.0))
                    .w(px(THUMB_WIDTH))
                    .h(px(THUMB_HEIGHT))
                    .border(px(size::LINE))
                    .border_color(c.bg)
                    .bg(thumb),
            )
            .children(ring)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_step_and_clamp() {
        assert_eq!(key_value("right", 50, 0), Some(51));
        assert_eq!(key_value("left", 0, 0), Some(0));
        assert_eq!(key_value("pageup", 95, 0), Some(100));
        assert_eq!(key_value("pagedown", 15, 10), Some(10));
        assert_eq!(key_value("home", 70, 1), Some(1));
        assert_eq!(key_value("end", 70, 1), Some(100));
        assert_eq!(key_value("a", 70, 1), None);
    }

    #[test]
    fn pointer_maps_the_track() {
        let bounds = Bounds::new(
            gpui::point(px(10.0), px(0.0)),
            gpui::size(px(100.0), px(28.0)),
        );
        assert_eq!(pointer_value(px(10.0), bounds, 0), 0);
        assert_eq!(pointer_value(px(60.0), bounds, 0), 50);
        assert_eq!(pointer_value(px(500.0), bounds, 0), 100);
        assert_eq!(pointer_value(px(0.0), bounds, 5), 5);
    }
}
