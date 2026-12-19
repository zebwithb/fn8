//! A vertical scroll area with the square scroll bar of the design (`::-webkit-scrollbar`):
//! 10 px wide, always visible, a thumb in `--stroke-control` with a 2 px edge in `--bg`, and
//! the text color on hover. A press on the track jumps there; the thumb drags.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, DispatchPhase, ElementId, HitboxBehavior, InteractiveElement as _,
    IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels,
    RenderOnce, ScrollHandle, StatefulInteractiveElement as _, Styled as _, Window, canvas, div,
    fill, point, px, size as area,
};

use super::child_id;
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

/// A scroll area with the always visible bar. The content goes in with `child` and
/// `children`.
#[derive(IntoElement)]
pub struct ScrollArea {
    id: ElementId,
    handle: Option<ScrollHandle>,
    children: Vec<AnyElement>,
}

impl ScrollArea {
    /// An empty scroll area.
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            handle: None,
            children: Vec::new(),
        }
    }

    /// Use `handle` (a screen that scrolls to an item keeps the handle).
    pub fn track(mut self, handle: &ScrollHandle) -> Self {
        self.handle = Some(handle.clone());
        self
    }
}

impl ParentElement for ScrollArea {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

/// The drag of the thumb: the distance of the pointer from the top of the thumb.
type Grab = Rc<Cell<Option<f32>>>;

impl RenderOnce for ScrollArea {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let handle = match self.handle {
            Some(handle) => handle,
            None => window
                .use_keyed_state(child_id(&self.id, "scroll"), cx, |_, _| ScrollHandle::new())
                .read(cx)
                .clone(),
        };
        let bar = bar(&self.id, handle.clone(), window, cx);
        div()
            .id(self.id.clone())
            .flex()
            .flex_row()
            .flex_1()
            .min_h_0()
            .size_full()
            .child(
                div()
                    .id(child_id(&self.id, "content"))
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_y_scroll()
                    .track_scroll(&handle)
                    .children(self.children),
            )
            .child(bar)
    }
}

/// The scroll bar of `handle`: a canvas of 10 px that draws the track and the thumb at paint
/// time, so it shows the scroll position of the same frame. `id` keeps the drag state.
pub(crate) fn bar(
    id: &ElementId,
    handle: ScrollHandle,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let grab: Grab = window
        .use_keyed_state(child_id(id, "grab"), cx, |_, _| Rc::new(Cell::new(None)))
        .read(cx)
        .clone();
    let c = theme(cx).colors;
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |bounds, hitbox, window, _| {
            paint_bar(bounds, &hitbox, &handle, &grab, c, window);
        },
    )
    .flex_none()
    .w(px(size::SCROLLBAR))
    .h_full()
}

/// Paint the track and the thumb, and listen for the press, the drag and the hover.
fn paint_bar(
    bounds: Bounds<Pixels>,
    hitbox: &gpui::Hitbox,
    handle: &ScrollHandle,
    grab: &Grab,
    c: crate::theme::Palette,
    window: &mut Window,
) {
    window.paint_quad(fill(bounds, c.bg));
    let view = f32::from(handle.bounds().size.height);
    let max = f32::from(handle.max_offset().y);
    let scrolled = -f32::from(handle.offset().y);
    let track = f32::from(bounds.size.height);
    let Some((top, height)) = thumb(track, view, max, scrolled) else {
        return;
    };
    let thumb_bounds = Bounds::new(
        point(bounds.origin.x, bounds.origin.y + px(top)),
        area(bounds.size.width, px(height)),
    );
    let hot = grab.get().is_some() || thumb_bounds.contains(&window.mouse_position());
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

    let range = (track - height).max(1.0);
    let set = move |thumb_top: f32, handle: &ScrollHandle, window: &mut Window| {
        let share = (thumb_top / range).clamp(0.0, 1.0);
        let offset = handle.offset();
        handle.set_offset(point(offset.x, px(-share * max)));
        window.refresh();
    };

    let down_hitbox = hitbox.clone();
    let down_handle = handle.clone();
    let down_grab = Rc::clone(grab);
    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, _| {
        if phase != DispatchPhase::Bubble
            || event.button != MouseButton::Left
            || !down_hitbox.is_hovered(window)
        {
            return;
        }
        let y = f32::from(event.position.y - bounds.origin.y);
        if (top..top + height).contains(&y) {
            down_grab.set(Some(y - top));
        } else {
            // A press on the track: the thumb centers on the pointer.
            set(y - height / 2.0, &down_handle, window);
            down_grab.set(Some(height / 2.0));
        }
    });
    let move_handle = handle.clone();
    let move_grab = Rc::clone(grab);
    let was_hot = hot;
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, _| {
        if phase != DispatchPhase::Bubble {
            return;
        }
        if let Some(at) = move_grab.get() {
            if event.pressed_button == Some(MouseButton::Left) {
                let y = f32::from(event.position.y - bounds.origin.y);
                set(y - at, &move_handle, window);
            } else {
                move_grab.set(None);
                window.refresh();
            }
        } else if thumb_bounds.contains(&event.position) != was_hot {
            window.refresh();
        }
    });
    let up_grab = Rc::clone(grab);
    window.on_mouse_event(move |_: &MouseUpEvent, phase, window, _| {
        if phase == DispatchPhase::Bubble && up_grab.take().is_some() {
            window.refresh();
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
}
