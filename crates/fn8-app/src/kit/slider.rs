//! The slider (`.slider`): a value from `min` (0 by default) to 100. A press on the slider
//! starts a drag with pointer capture: the drag follows the pointer outside the slider until
//! the button goes up, and a drag that started on another element never changes it.
//!
//! [`Slider::gain`] is the same slider with the options of the volume of a sound lane
//! (`GainSlider.svelte`, spec section 6.13 rule 3): -24 to +12 dB, a mark at 0 dB, a double
//! click sets 0 dB, the Page keys step 6 dB.

use std::cell::Cell;
use std::rc::Rc;

use fn8_types::edit::{GAIN_DB_MAX, GAIN_DB_MIN};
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
/// A gain slider: 20 px high, a thumb of 8 x 12 px, a mark of 1 x 12 px at 0 dB.
const GAIN_HEIGHT: f32 = 20.0;
const GAIN_THUMB_HEIGHT: f32 = 12.0;
/// The step of the Page keys: 10 on a slider of 0 to 100, 6 dB on a gain slider.
const PAGE: i32 = 10;
const GAIN_PAGE: i32 = 6;

/// The range and the keys of a slider: the ends of the track, the lowest value, the step of
/// the Page keys, the place of the mark and the value of a double click.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Range {
    /// The value at the left end of the track.
    pub(crate) start: i32,
    /// The value at the right end of the track (End).
    pub(crate) end: i32,
    /// The lowest value (Home): `start` or more.
    pub(crate) min: i32,
    /// The step of Page Up and Page Down.
    pub(crate) page: i32,
    /// A mark on the track at this value.
    pub(crate) mark: Option<i32>,
    /// The value of a double click.
    pub(crate) reset: Option<i32>,
}

impl Range {
    /// 0 to 100 with the lowest value `min`.
    fn percent(min: u8) -> Self {
        Self {
            start: 0,
            end: 100,
            min: i32::from(min.min(100)),
            page: PAGE,
            mark: None,
            reset: None,
        }
    }

    /// -24 to +12 dB with a mark at 0 dB; a double click sets 0 dB.
    fn gain() -> Self {
        Self {
            start: i32::from(GAIN_DB_MIN),
            end: i32::from(GAIN_DB_MAX),
            min: i32::from(GAIN_DB_MIN),
            page: GAIN_PAGE,
            mark: Some(0),
            reset: Some(0),
        }
    }

    /// The place of `value` on the track, from 0 to 1.
    fn share(self, value: i32) -> f32 {
        let span = (self.end - self.start).max(1) as f32;
        ((value - self.start) as f32 / span).clamp(0.0, 1.0)
    }
}

/// The value of a key: arrows 1, the Page keys the page step, Home the lowest value, End the
/// highest. `None`: not a key of the slider.
pub(crate) fn key_value(key: &str, value: i32, range: Range) -> Option<i32> {
    let next = match key {
        "right" | "up" => value + 1,
        "left" | "down" => value - 1,
        "pageup" => value + range.page,
        "pagedown" => value - range.page,
        "home" => range.min,
        "end" => range.end,
        _ => return None,
    };
    Some(next.clamp(range.min, range.end))
}

/// The value of a pointer at `x` on a track of `bounds`, rounded, at least the lowest value.
fn pointer_value(x: Pixels, bounds: Bounds<Pixels>, range: Range) -> i32 {
    let width = f32::from(bounds.size.width).max(1.0);
    let share = (f32::from(x - bounds.origin.x) / width).clamp(0.0, 1.0);
    let value = range.start as f32 + share * (range.end - range.start) as f32;
    (value.round() as i32).clamp(range.min, range.end)
}

/// A change callback.
type OnChange = Rc<dyn Fn(i32, &mut Window, &mut App)>;

/// The drag of a slider: the press started on it, and the last value that it sent.
#[derive(Default)]
struct Drag {
    grab: Cell<bool>,
    last: Cell<i32>,
}

impl Drag {
    /// Send the value of the pointer at `x` when it differs from the last one.
    fn send(
        &self,
        x: Pixels,
        area: Bounds<Pixels>,
        range: Range,
        on_change: Option<&OnChange>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let next = pointer_value(x, area, range);
        if next != self.last.get() {
            self.last.set(next);
            if let Some(on_change) = on_change {
                on_change(next, window, cx);
            }
        }
    }
}

/// The pointer of a slider of `area`: a press on its hitbox grabs it (pointer capture and the
/// focus); while it is grabbed, each move outside the slider still sets the value; the release
/// ends the drag. A double click sets the value of the double click of `range`, if any.
fn listen(
    area: Bounds<Pixels>,
    hitbox: &Hitbox,
    drag: &Rc<Drag>,
    range: Range,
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
        window.focus(&focus, cx);
        if let Some(reset) = range.reset
            && event.click_count >= 2
        {
            down_drag.last.set(reset);
            if let Some(on_change) = down_change.as_ref() {
                on_change(reset, window, cx);
            }
            return;
        }
        down_drag.grab.set(true);
        window.capture_pointer(down_hitbox.id);
        down_drag.send(
            event.position.x,
            area,
            range,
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
        move_drag.send(
            event.position.x,
            area,
            range,
            on_change.as_ref(),
            window,
            cx,
        );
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
/// Home and End. [`Slider::gain`]: the volume of a sound lane in dB.
#[derive(IntoElement)]
pub struct Slider {
    id: ElementId,
    aria: SharedString,
    value: i32,
    range: Range,
    small: bool,
    gain: bool,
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
            value: i32::from(value.min(100)),
            range: Range::percent(0),
            small: false,
            gain: false,
            disabled: false,
            on_change: None,
            look: Look::Rest,
        }
    }

    /// The volume of a sound lane at `db` (`GainSlider.svelte`, spec section 6.13 rule 3):
    /// -24 to +12 dB in steps of 1 dB with a mark at 0 dB; a double click sets 0 dB; the arrow
    /// keys step 1 dB, Page Up and Page Down 6 dB, Home and End go to the ends. It fills the
    /// width of its row (at least 0), 20 px high with a thumb of 8 x 12 px; the fill runs from
    /// the left end. The value comes with [`Self::on_gain`].
    pub fn gain(id: impl Into<ElementId>, aria: impl Into<SharedString>, db: i8) -> Self {
        let range = Range::gain();
        Self {
            id: id.into(),
            aria: aria.into(),
            value: i32::from(db).clamp(range.min, range.end),
            range,
            small: false,
            gain: true,
            disabled: false,
            on_change: None,
            look: Look::Rest,
        }
    }

    /// The lowest value of a slider of [`Slider::new`].
    pub fn min(mut self, min: u8) -> Self {
        if !self.gain {
            self.range = Range::percent(min);
        }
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

    /// The new value of a slider of [`Slider::new`].
    pub fn on_change(mut self, f: impl Fn(&u8, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(move |value, window, cx| {
            f(&(value.clamp(0, 100) as u8), window, cx);
        }));
        self
    }

    /// The new value of a gain slider ([`Slider::gain`]) in dB. A key and a double click call
    /// it also when the value stays (Home at the lowest value).
    pub fn on_gain(mut self, f: impl Fn(&i8, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(move |value, window, cx| {
            let db = value.clamp(i32::from(i8::MIN), i32::from(i8::MAX)) as i8;
            f(&db, window, cx);
        }));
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
        let range = self.range;
        drag.last.set(value);
        let share = relative(range.share(value));
        let (fill, thumb) = if self.disabled {
            (c.text_disabled, c.text_disabled)
        } else {
            (c.text, c.text)
        };
        let (height, thumb_height) = if self.gain {
            (GAIN_HEIGHT, GAIN_THUMB_HEIGHT)
        } else {
            (size::CONTROL_HEIGHT, THUMB_HEIGHT)
        };
        let track_top = (height - TRACK) / 2.0;
        let thumb_top = (height - thumb_height) / 2.0;
        let on_key = self.on_change.clone();
        let pointer = (!self.disabled).then(|| (self.on_change.clone(), focus.clone()));
        div()
            .id(self.id.clone())
            .debug_selector(|| self.id.to_string())
            .role(Role::Slider)
            .aria_label(self.aria.clone())
            .aria_numeric_value(f64::from(value))
            .aria_min_numeric_value(f64::from(range.min))
            .aria_max_numeric_value(f64::from(range.end))
            .relative()
            .map(|el| {
                if self.gain {
                    el.flex_1().min_w_0()
                } else {
                    el.flex_none()
                        .w(px(if self.small { WIDTH_SMALL } else { WIDTH }))
                }
            })
            .h(px(height))
            .when(!self.disabled, |el| {
                el.key_context(super::CONTROL)
                    .track_focus(&focus.tab_stop(true))
                    .cursor_pointer()
                    .on_key_down(move |event, window, cx| {
                        let Some(next) = key(event).and_then(|k| key_value(k, value, range)) else {
                            return;
                        };
                        cx.stop_propagation();
                        if let Some(on_change) = on_key.as_ref() {
                            on_change(next, window, cx);
                        }
                    })
            })
            .child(
                canvas(
                    |area, window, _| window.insert_hitbox(area, HitboxBehavior::Normal),
                    move |area, hitbox, window, _| {
                        if let Some((on_change, focus)) = pointer {
                            listen(area, &hitbox, &drag, range, on_change, focus, window);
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
                    .top(px(track_top))
                    .h(px(TRACK))
                    .border(px(size::LINE))
                    .border_color(c.stroke_control)
                    .bg(c.sunken),
            )
            .children(range.mark.map(|mark| {
                // The mark at 0 dB: 1 px across the track, as high as the thumb.
                div()
                    .absolute()
                    .top(px(thumb_top))
                    .left(relative(range.share(mark)))
                    .w(px(size::LINE))
                    .h(px(thumb_height))
                    .bg(c.stroke_control)
            }))
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top(px(track_top))
                    .h(px(TRACK))
                    .w(share)
                    .bg(fill),
            )
            .child(
                div()
                    .absolute()
                    .left(share)
                    .ml(px(-THUMB_WIDTH / 2.0))
                    .top(px(thumb_top))
                    .w(px(THUMB_WIDTH))
                    .h(px(thumb_height))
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
        let percent = Range::percent(0);
        assert_eq!(key_value("right", 50, percent), Some(51));
        assert_eq!(key_value("left", 0, percent), Some(0));
        assert_eq!(key_value("pageup", 95, percent), Some(100));
        assert_eq!(key_value("pagedown", 15, Range::percent(10)), Some(10));
        assert_eq!(key_value("home", 70, Range::percent(1)), Some(1));
        assert_eq!(key_value("end", 70, Range::percent(1)), Some(100));
        assert_eq!(key_value("a", 70, Range::percent(1)), None);
    }

    #[test]
    fn the_keys_of_a_gain_slider_step_1_and_6_db() {
        let gain = Range::gain();
        assert_eq!(key_value("right", 0, gain), Some(1));
        assert_eq!(key_value("pageup", 0, gain), Some(6));
        assert_eq!(key_value("pageup", 10, gain), Some(12));
        assert_eq!(key_value("pagedown", -20, gain), Some(-24));
        assert_eq!(key_value("home", 3, gain), Some(-24));
        assert_eq!(key_value("end", 3, gain), Some(12));
    }

    #[test]
    fn pointer_maps_the_track() {
        let bounds = Bounds::new(
            gpui::point(px(10.0), px(0.0)),
            gpui::size(px(100.0), px(28.0)),
        );
        assert_eq!(pointer_value(px(10.0), bounds, Range::percent(0)), 0);
        assert_eq!(pointer_value(px(60.0), bounds, Range::percent(0)), 50);
        assert_eq!(pointer_value(px(500.0), bounds, Range::percent(0)), 100);
        assert_eq!(pointer_value(px(0.0), bounds, Range::percent(5)), 5);
        // A gain slider maps -24 dB to the left end, +12 dB to the right end.
        assert_eq!(pointer_value(px(10.0), bounds, Range::gain()), -24);
        assert_eq!(pointer_value(px(110.0), bounds, Range::gain()), 12);
        assert_eq!(pointer_value(px(76.67), bounds, Range::gain()), 0);
    }
}
