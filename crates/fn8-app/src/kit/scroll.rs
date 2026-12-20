//! A vertical scroll area with the square scroll bar of the design (`::-webkit-scrollbar`):
//! 10 px wide, always visible, a thumb in `--stroke-control` with a 2 px edge in `--bg`, and
//! the text color on hover. A press on the track jumps there; the thumb drags.
//!
//! Page Up, Page Down, Home and End scroll the area while the focus is in it and the focused
//! control does not use the key. After Tab, the area scrolls the focused control into view.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, DispatchPhase, ElementId, EntityId, HitboxBehavior,
    InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement, Pixels, RenderOnce, Role, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, canvas, div, fill, point,
    prelude::FluentBuilder as _, px, size as area,
};

use super::{FocusReveal, Look, child_id, focus_ring, key, use_focus};
use crate::theme::{size, theme};

/// The shortest thumb.
const MIN_THUMB: f32 = 20.0;

/// The place of the thumb on a track of `track` px for a view of `view` px of a content that
/// scrolls `max` px, at the scroll position `scrolled` px. `None`: nothing to scroll.
pub(crate) fn thumb(track: f32, view: f32, max: f32, scrolled: f32) -> Option<(f32, f32)> {
    if max <= 0.5 || view <= 0.0 || track <= 0.0 {
        return None;
    }
    let height = (track * view / (view + max)).clamp(MIN_THUMB.min(track), track);
    let top = (scrolled / max).clamp(0.0, 1.0) * (track - height);
    Some((top, height))
}

/// What a scroll bar reads and sets: the view, the scroll range and the scroll position.
pub(crate) trait Scrolled: Clone + 'static {
    /// The bounds of the visible part in the last layout.
    fn view(&self) -> Bounds<Pixels>;
    /// How far the content scrolls, in px.
    fn max(&self) -> f32;
    /// The scroll position from the top, in px.
    fn scrolled(&self) -> f32;
    /// Scroll to `y` px from the top (clamped).
    fn scroll_to(&self, y: f32);
}

impl Scrolled for ScrollHandle {
    fn view(&self) -> Bounds<Pixels> {
        self.bounds()
    }

    fn max(&self) -> f32 {
        f32::from(self.max_offset().y)
    }

    fn scrolled(&self) -> f32 {
        -f32::from(self.offset().y)
    }

    fn scroll_to(&self, y: f32) {
        let y = y.clamp(0.0, Scrolled::max(self).max(0.0));
        let offset = self.offset();
        self.set_offset(point(offset.x, px(-y)));
    }
}

/// The new scroll position for a key of a scroll area: Page Up and Page Down by the view less
/// 1 line, Home and End to the ends. `None`: not a key of the area.
pub(crate) fn key_scroll(key: &str, scrolled: f32, view: f32, max: f32) -> Option<f32> {
    let page = (view - size::CONTROL_HEIGHT).max(size::CONTROL_HEIGHT);
    let next = match key {
        "pageup" => scrolled - page,
        "pagedown" => scrolled + page,
        "home" => 0.0,
        "end" => max,
        _ => return None,
    };
    Some(next.clamp(0.0, max.max(0.0)))
}

/// The scroll position that shows `rect` in a view of `view` at `scrolled`, or `None` when it
/// shows already.
pub(crate) fn reveal(view: Bounds<Pixels>, rect: Bounds<Pixels>, scrolled: f32) -> Option<f32> {
    let above = f32::from(view.top() - rect.top());
    let below = f32::from(rect.bottom() - view.bottom());
    if above > 0.0 {
        Some(scrolled - above)
    } else if below > 0.0 {
        Some(scrolled + below.min(-above))
    } else {
        None
    }
}

/// A scroll area with the always visible bar. The content goes in with `child` and
/// `children`.
///
/// The wheel moves the innermost area that can move: an area that moved takes the wheel event,
/// and an area at its end passes it to the area around it.
///
/// The scroll position lives in the element state while the area is drawn. An area of a
/// screen that must keep its position while another screen shows needs a handle that the view
/// keeps ([`ScrollArea::track`]).
#[derive(IntoElement)]
pub struct ScrollArea {
    id: ElementId,
    handle: Option<ScrollHandle>,
    fit_width: bool,
    bar_when_scrolls: bool,
    name: SharedString,
    children: Vec<AnyElement>,
}

impl ScrollArea {
    /// An empty scroll area.
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            handle: None,
            fit_width: false,
            bar_when_scrolls: false,
            name: SharedString::default(),
            children: Vec::new(),
        }
    }

    /// Use `handle`: a screen that scrolls to an item, or that keeps its position while
    /// another screen shows, keeps the handle in its view.
    pub fn track(mut self, handle: &ScrollHandle) -> Self {
        self.handle = Some(handle.clone());
        self
    }

    /// The area is as wide as its content (a list menu); by default it fills its parent and
    /// its content gets the width that is left.
    pub fn fit_width(mut self) -> Self {
        self.fit_width = true;
        self
    }

    /// The bar shows, and the area is a Tab stop with a focus ring and the name `name` for a
    /// screen reader, only while its content is higher than its box (`overflow-y: auto` of the
    /// export panel and of the list of the queue); a content that fits gets the full width.
    /// The content keeps 1 element path in both cases, so no control inside loses its state.
    /// The area reads the scroll range of the last layout; when it starts or stops to scroll,
    /// it draws its view again once. It asks for no frame while nothing changes.
    pub fn bar_when_scrolls(mut self, name: impl Into<SharedString>) -> Self {
        self.bar_when_scrolls = true;
        self.name = name.into();
        self
    }
}

impl ParentElement for ScrollArea {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for ScrollArea {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let handle = match self.handle {
            Some(handle) => handle,
            None => window
                .use_keyed_state(child_id(&self.id, "scroll"), cx, |_, _| ScrollHandle::new())
                .read(cx)
                .clone(),
        };
        let focus = use_focus(&child_id(&self.id, "area"), window, cx);
        // The scroll range of the last layout: the bar of an area that fits does not show.
        let scrolls = Scrolled::max(&handle) > 0.5;
        let shows = !self.bar_when_scrolls || scrolls;
        let bar = shows.then(|| bar(&self.id, handle.clone(), Some(focus.clone()), window, cx));
        let view = window.current_view();
        let keys = handle.clone();
        let wheel = handle.clone();
        // The position after the last layout or the last wheel event of this area.
        let last: Rc<Cell<f32>> = window
            .use_keyed_state(child_id(&self.id, "wheel"), cx, |_, _| {
                Rc::new(Cell::new(0.0))
            })
            .read(cx)
            .clone();
        last.set(handle.scrolled());
        let watch = self.bar_when_scrolls.then(|| {
            // After the layout of the content: a change of the scroll range against the one
            // that this frame drew with draws the view again, once.
            let measured = handle.clone();
            canvas(
                move |_, _, cx| {
                    if (Scrolled::max(&measured) > 0.5) != scrolls {
                        cx.defer(move |cx| cx.notify(view));
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_0()
        });
        let ring = (self.bar_when_scrolls && scrolls)
            .then(|| focus_ring(&focus, -4.0, Look::Rest, window, cx))
            .flatten();
        let tab_stop = self.bar_when_scrolls && scrolls;
        div()
            .id(self.id.clone())
            .track_focus(&focus.tab_stop(tab_stop))
            .when(tab_stop, |el| {
                el.role(Role::ScrollView).aria_label(self.name.clone())
            })
            .when(self.bar_when_scrolls, |el| el.relative())
            .flex()
            .flex_row()
            .flex_1()
            .min_h_0()
            .size_full()
            .on_key_down(move |event, _, cx| {
                let Some(pressed) = key(event) else {
                    return;
                };
                // An area whose content fits scrolls nothing: the key goes on to the screen.
                if Scrolled::max(&keys) <= 0.5 {
                    return;
                }
                let view_height = f32::from(keys.bounds().size.height);
                if let Some(next) =
                    key_scroll(pressed, keys.scrolled(), view_height, Scrolled::max(&keys))
                {
                    cx.stop_propagation();
                    keys.scroll_to(next);
                    cx.notify(view);
                }
            })
            // After the scroll of GPUI on the content (an inner element runs first): an area
            // that moved takes the event; an area at its end gives it to the area around it.
            .on_scroll(move |_, _, cx| {
                let after = wheel.scrolled();
                wheel.scroll_to(after);
                let clamped = wheel.scrolled();
                if (clamped - last.get()).abs() > 0.5 {
                    last.set(clamped);
                    cx.stop_propagation();
                }
            })
            .child(
                div()
                    .id(child_id(&self.id, "content"))
                    .map(|el| {
                        if self.fit_width {
                            el.flex_auto()
                        } else {
                            el.flex_1().min_w_0()
                        }
                    })
                    .h_full()
                    .overflow_y_scroll()
                    .track_scroll(&handle)
                    .children(self.children),
            )
            .children(bar)
            .children(watch)
            .children(ring)
    }
}

/// The scroll bar of `scroll`: a canvas of 10 px that draws the track and the thumb at paint
/// time, so it shows the scroll position of the same frame. `id` keeps the drag state. With
/// `area`, the focus handle of the scroll area, it scrolls a control that Tab focused in the
/// area into view.
pub(crate) fn bar<S: Scrolled>(
    id: &ElementId,
    scroll: S,
    area_focus: Option<gpui::FocusHandle>,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<S> {
    let grab: Grab = window
        .use_keyed_state(child_id(id, "grab"), cx, |_, _| Rc::new(Cell::new(None)))
        .read(cx)
        .clone();
    let c = theme(cx).colors;
    let reveal_scroll = scroll.clone();
    canvas(
        move |bounds, window, cx| {
            if let Some(area_focus) = area_focus.as_ref() {
                reveal_focus(&reveal_scroll, area_focus, window, cx);
            }
            window.insert_hitbox(bounds, HitboxBehavior::Normal)
        },
        move |bounds, hitbox, window, _| {
            paint_bar(bounds, &hitbox, &scroll, &grab, c, window);
        },
    )
    .flex_none()
    .w(px(size::SCROLLBAR))
    .h_full()
}

/// After Tab: the focus ring of the focused control told its bounds; when the control is in
/// this area, scroll so that it shows, and draw again.
fn reveal_focus<S: Scrolled>(
    scroll: &S,
    area_focus: &gpui::FocusHandle,
    window: &mut Window,
    cx: &mut App,
) {
    let Some(rect) = cx
        .try_global::<FocusReveal>()
        .and_then(|reveal| reveal.rect)
    else {
        return;
    };
    if !area_focus.contains_focused(window, cx) {
        return;
    }
    cx.set_global(FocusReveal::default());
    if let Some(next) = reveal(scroll.view(), rect, scroll.scrolled()) {
        scroll.scroll_to(next);
        // A notify in a draw is lost: draw again after this frame.
        let view = window.current_view();
        cx.defer(move |cx| cx.notify(view));
    }
}

/// The drag of the thumb: the distance of the pointer from the top of the thumb.
type Grab = Rc<Cell<Option<f32>>>;

/// Paint the track and the thumb, and listen for the press, the drag and the hover. A popup
/// over the bar takes the hover: the bar reacts only when its own hitbox has the pointer.
fn paint_bar<S: Scrolled>(
    bounds: Bounds<Pixels>,
    hitbox: &gpui::Hitbox,
    scroll: &S,
    grab: &Grab,
    c: crate::theme::Palette,
    window: &mut Window,
) {
    window.paint_quad(fill(bounds, c.bg));
    let view = f32::from(scroll.view().size.height);
    let max = scroll.max();
    let scrolled = scroll.scrolled();
    let track = f32::from(bounds.size.height);
    let Some((top, height)) = thumb(track, view, max, scrolled) else {
        return;
    };
    let thumb_bounds = Bounds::new(
        point(bounds.origin.x, bounds.origin.y + px(top)),
        area(bounds.size.width, px(height)),
    );
    let hot = grab.get().is_some()
        || (hitbox.is_hovered(window) && thumb_bounds.contains(&window.mouse_position()));
    // The 2 px edge in --bg around the thumb.
    let inner = Bounds::new(
        point(
            thumb_bounds.origin.x + px(2.0),
            thumb_bounds.origin.y + px(2.0),
        ),
        area(
            thumb_bounds.size.width - px(4.0),
            (thumb_bounds.size.height - px(4.0)).max(px(0.0)),
        ),
    );
    window.paint_quad(fill(inner, if hot { c.text } else { c.stroke_control }));

    let view_id: EntityId = window.current_view();
    let range = (track - height).max(1.0);
    let set = move |thumb_top: f32, scroll: &S, cx: &mut App| {
        let share = (thumb_top / range).clamp(0.0, 1.0);
        scroll.scroll_to(share * max);
        cx.notify(view_id);
    };

    let down_hitbox = hitbox.clone();
    let down_scroll = scroll.clone();
    let down_grab = Rc::clone(grab);
    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble
            || event.button != MouseButton::Left
            || !down_hitbox.is_hovered(window)
        {
            return;
        }
        let y = f32::from(event.position.y - bounds.origin.y);
        if (top..top + height).contains(&y) {
            down_grab.set(Some(y - top));
            cx.notify(view_id);
        } else {
            // A press on the track: the thumb centers on the pointer.
            set(y - height / 2.0, &down_scroll, cx);
            down_grab.set(Some(height / 2.0));
        }
    });
    let move_hitbox = hitbox.clone();
    let move_scroll = scroll.clone();
    let move_grab = Rc::clone(grab);
    let was_hot = hot;
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble {
            return;
        }
        if let Some(at) = move_grab.get() {
            if event.pressed_button == Some(MouseButton::Left) {
                let y = f32::from(event.position.y - bounds.origin.y);
                set(y - at, &move_scroll, cx);
            } else {
                move_grab.set(None);
                cx.notify(view_id);
            }
        } else if (move_hitbox.is_hovered(window) && thumb_bounds.contains(&event.position))
            != was_hot
        {
            cx.notify(view_id);
        }
    });
    let up_grab = Rc::clone(grab);
    window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
        if phase == DispatchPhase::Bubble && up_grab.take().is_some() {
            cx.notify(view_id);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thumb_shows_the_view() {
        assert_eq!(thumb(100.0, 100.0, 0.0, 0.0), None);
        // Half the content is visible: half the track.
        assert_eq!(thumb(100.0, 100.0, 100.0, 0.0), Some((0.0, 50.0)));
        assert_eq!(thumb(100.0, 100.0, 100.0, 100.0), Some((50.0, 50.0)));
        // A long list keeps a thumb of 20 px.
        assert_eq!(thumb(100.0, 100.0, 100_000.0, 0.0), Some((0.0, 20.0)));
    }

    #[test]
    fn keys_scroll_by_a_page_and_to_the_ends() {
        assert_eq!(key_scroll("pagedown", 0.0, 500.0, 1000.0), Some(472.0));
        assert_eq!(key_scroll("pageup", 100.0, 500.0, 1000.0), Some(0.0));
        assert_eq!(key_scroll("end", 0.0, 500.0, 1000.0), Some(1000.0));
        assert_eq!(key_scroll("home", 700.0, 500.0, 1000.0), Some(0.0));
        assert_eq!(key_scroll("a", 0.0, 500.0, 1000.0), None);
    }

    #[test]
    fn reveal_moves_the_least() {
        let view = Bounds::new(point(px(0.0), px(100.0)), area(px(200.0), px(300.0)));
        let inside = Bounds::new(point(px(0.0), px(150.0)), area(px(50.0), px(30.0)));
        assert_eq!(reveal(view, inside, 0.0), None);
        let below = Bounds::new(point(px(0.0), px(420.0)), area(px(50.0), px(30.0)));
        assert_eq!(reveal(view, below, 0.0), Some(50.0));
        let above = Bounds::new(point(px(0.0), px(80.0)), area(px(50.0), px(30.0)));
        assert_eq!(reveal(view, above, 60.0), Some(40.0));
    }
}
