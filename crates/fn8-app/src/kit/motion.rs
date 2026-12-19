//! The motion of the kit (`design/v2/spec.md` section 23, `ui/src/lib/motion.ts`): the slide
//! of the inverse pill of a switch or a segmented control, and the times and curves for the
//! shutter of a menu and the snackbar. The times and the curves come from
//! [`fn8_view::motion`].

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use fn8_view::motion::{MotionToken, ease_in, ease_out, quick_duration_ms};
use gpui::{
    Animation, AnimationExt as _, AnyElement, App, Bounds, Div, ElementId, IntoElement, Pixels,
    Rgba, Styled as _, Window, canvas, div, px,
};

use super::child_id;

/// Motion is on: `ui.motion` is on and Windows does not reduce motion (the shell sets
/// `App::set_reduce_motion` from both).
pub fn motion_on(cx: &App) -> bool {
    !cx.reduce_motion()
}

/// The time of `token` of the Quick variant.
pub(crate) fn duration(token: MotionToken) -> Duration {
    Duration::from_millis(u64::from(quick_duration_ms(token)))
}

/// An animation of `token` with `--ease-out` (an entry) or `--ease-in` (an exit).
pub(crate) fn animation(token: MotionToken, exit: bool) -> Animation {
    let animation = Animation::new(duration(token));
    if exit {
        animation.with_easing(|t| ease_in(f64::from(t)) as f32)
    } else {
        animation.with_easing(|t| ease_out(f64::from(t)) as f32)
    }
}

/// `true` while a motion of `token` that started at `since` still runs at `now`.
pub(crate) fn running(since: Option<Instant>, token: MotionToken, now: Instant) -> bool {
    since.is_some_and(|since| now.saturating_duration_since(since) < duration(token))
}

/// The state of the slide of a pill between the cells of one control.
#[derive(Default)]
pub(crate) struct Slide {
    /// The cell of the last frame, and the current one.
    from: Option<usize>,
    to: Option<usize>,
    /// The start of the slide, and its number (a new slide restarts the animation).
    started: Option<Instant>,
    generation: u64,
    /// The bounds of the container and of each cell in the last frame.
    container: Rc<RefCell<Bounds<Pixels>>>,
    cells: Rc<RefCell<Vec<Bounds<Pixels>>>>,
}

/// The pill of one frame: whether it slides, and the parts that the control draws.
pub(crate) struct Pill {
    /// The pill slides now: the active cell draws no fill of its own.
    pub(crate) sliding: bool,
    /// The pill (the first child of the container), or nothing.
    pub(crate) element: Option<AnyElement>,
    cells: Rc<RefCell<Vec<Bounds<Pixels>>>>,
    container: Rc<RefCell<Bounds<Pixels>>>,
}

impl Pill {
    /// The measure of cell `index`: a child of the cell that keeps its bounds for the next
    /// slide.
    pub(crate) fn measure(&self, index: usize) -> impl IntoElement {
        let cells = Rc::clone(&self.cells);
        canvas(
            move |bounds, _, _| {
                let mut cells = cells.borrow_mut();
                if cells.len() <= index {
                    cells.resize(index + 1, Bounds::default());
                }
                cells[index] = bounds;
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full()
    }

    /// The measure of the container: its first child.
    pub(crate) fn measure_container(&self) -> impl IntoElement {
        let container = Rc::clone(&self.container);
        canvas(
            move |bounds, _, _| *container.borrow_mut() = bounds,
            |_, _, _, _| {},
        )
        .absolute()
        .size_full()
    }
}

/// The pill of the control `id` with the active cell `current` and the fill `fill`. It slides
/// from the cell of the last change to `current` for `--dur-move` when motion is on.
pub(crate) fn pill(
    id: &ElementId,
    current: Option<usize>,
    fill: Rgba,
    window: &mut Window,
    cx: &mut App,
) -> Pill {
    let state = window.use_keyed_state(child_id(id, "slide"), cx, |_, _| Slide::default());
    let now = cx.background_executor().now();
    let on = motion_on(cx);
    state.update(cx, |slide, _| {
        if slide.to != current {
            slide.from = slide.to;
            slide.to = current;
            slide.generation += 1;
            slide.started = (on && slide.from.is_some() && current.is_some()).then_some(now);
        }
        if !on {
            slide.started = None;
        }
    });
    let slide = state.read(cx);
    let cells = slide.cells.borrow().clone();
    let container = *slide.container.borrow();
    let rect = |index: Option<usize>| index.and_then(|index| cells.get(index).copied());
    let sliding = running(slide.started, MotionToken::Move, now)
        && rect(slide.from).is_some()
        && rect(slide.to).is_some();
    let element = sliding.then(|| {
        let from = rect(slide.from).unwrap_or_default();
        let to = rect(slide.to).unwrap_or_default();
        let origin = container.origin;
        let left = |b: Bounds<Pixels>| f32::from(b.origin.x - origin.x);
        let width = |b: Bounds<Pixels>| f32::from(b.size.width);
        let (from_x, to_x, from_w, to_w) = (left(from), left(to), width(from), width(to));
        let top = f32::from(to.origin.y - origin.y);
        let height = f32::from(to.size.height);
        let base: Div = div().absolute().top(px(top)).h(px(height)).bg(fill);
        // The animation starts with its first frame: the frame of the change.
        base.with_animation(
            child_id(id, format!("pill-{}", slide.generation)),
            animation(MotionToken::Move, false),
            move |el, t| {
                el.left(px(from_x + (to_x - from_x) * t))
                    .w(px(from_w + (to_w - from_w) * t))
            },
        )
        .into_any_element()
    });
    Pill {
        sliding,
        element,
        cells: Rc::clone(&slide.cells),
        container: Rc::clone(&slide.container),
    }
}
