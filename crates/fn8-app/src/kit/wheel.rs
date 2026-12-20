//! The color control of the subtitles and its color wheel (`ColorControl.svelte`,
//! `ColorWheel.svelte`, `design/v2/spec.md` sections 18.8, 22.9 and 22.19): the swatches (a
//! radio group), the button `Wheel` at the end of the swatches that opens the wheel, and the
//! hex field below them.
//!
//! The wheel is a popover with 24 hues in 6 rings of lightness and White in the middle
//! (`fn8_view::wheel`), the preview square, the value and `Done`. A click on a cell or an
//! arrow key sets the color at once (Shift: 3 hues); Esc, Enter and `Done` close it and give
//! the focus back to `Wheel`; a press outside closes it. It opens and closes with the shutter
//! of a menu (`.wheel-pop`, spec section 23 place 3). The hex field shows capitals.
//!
//! The fill of a swatch, the cells of the wheel and the preview square are the only parts of
//! the window with a hue: each is a declared picture area ([`super::picture_area`]). The
//! frames, the words and the buttons are gray.
//!
//! The file also holds [`OpenMenu`], a menu button whose open state its screen holds (a thin
//! wrapper over [`super::MenuButton`] with a [`super::MenuHandle`]).

use std::rc::Rc;
use std::time::Instant;

use fn8_types::edit::parse_hex_color;
use fn8_view::motion::MotionToken;
use fn8_view::wheel::{
    Arrow, HUES, RINGS, WheelCell, cell_color, cell_of, cell_shape, cell_text, cells, move_cell,
    nearest_cell,
};
use gpui::{
    Anchor, AnchoredPositionMode, AnimationExt as _, App, AppContext as _, Bounds, Context,
    ElementId, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement as _, IntoElement,
    MouseButton, ParentElement as _, PathBuilder, Pixels, Point, Render, RenderOnce, Rgba, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Toggled, Window,
    anchored, canvas, deferred, div, point, prelude::FluentBuilder as _, px, rgb,
};

use super::menu::{MenuButton, MenuHandle, MenuItem};
use super::motion::{animation, motion_on, running};
use super::{
    Button, ButtonSize, KEY_CAPTURE, PRESS, StyleExt as _, TextInput, TextInputEvent, child_id,
    data, focus_ring, key, picture_area, tip_view, use_focus,
};
use crate::theme::{font, size, theme};

/// The side of the wheel (`.wheel-face`).
pub const FACE: f32 = 168.0;
/// The side of the preview square (`.wheel-preview`).
const PREVIEW: f32 = 48.0;
/// The width of a swatch (`.sub-swatch`).
const SWATCH_W: f32 = 16.0;
/// The height of a swatch and of the button `Wheel`.
const SWATCH_H: f32 = 20.0;
/// The width of the hex field (`.sub-hex`): 64 px with the caption type
/// ([`super::InputLook::Caption`]) show `#RRGGBB` whole.
const HEX_W: f32 = 64.0;
/// The radius of the white middle and the width of a ring, as parts of the wheel radius (the
/// shapes of `fn8_view::wheel::cell_shape`).
const MIDDLE: f64 = 0.16;
const RING: f64 = (1.0 - MIDDLE) / RINGS.len() as f64;

/// The color of `#RRGGBB` (`None` for another text).
pub fn hex_color(hex: &str) -> Option<Rgba> {
    parse_hex_color(hex).map(|[r, g, b]| rgb(u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)))
}

/// The cell of the wheel under the point `x`, `y` of a box of 100 x 100 (`None`: outside the
/// wheel). The hit area of each cell is the ring and the hue sector of its shape.
pub fn cell_at(x: f64, y: f64) -> Option<WheelCell> {
    let (dx, dy) = (x - 50.0, 50.0 - y);
    let radius = dx.hypot(dy) / 50.0;
    if radius > 1.0 {
        return None;
    }
    if radius < MIDDLE {
        return Some(fn8_view::wheel::WHITE);
    }
    let ring = (((radius - MIDDLE) / RING) as usize).min(RINGS.len() - 1);
    let angle = dx.atan2(dy).to_degrees().rem_euclid(360.0);
    let step = 360.0 / HUES as f64;
    let hue = ((angle / step).round() as usize) % HUES;
    Some(WheelCell {
        hue,
        ring: Some(ring),
    })
}

/// A new color of a [`ColorControl`]: `#RRGGBB`, and the key of its undo step (`hex-<name>`
/// for the hex field, `wheel-<name>` for the wheel; `None` for a swatch).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColorChange {
    /// The color.
    pub hex: String,
    /// The key that joins changes into 1 undo step.
    pub key: Option<String>,
}

/// The color control: the swatches, `Wheel` and its popover, and the hex field. See the
/// module doc. The screen sets the value ([`Self::set_value`]) and hears [`ColorChange`].
pub struct ColorControl {
    id: SharedString,
    /// The name of the radio group: `Color`, `Highlight`.
    name: SharedString,
    /// The name of the color in the popover: `Color of Mira`.
    hex_name: SharedString,
    palette: Vec<(SharedString, SharedString)>,
    value: String,
    disabled: bool,
    open: bool,
    /// The last open or close of the wheel: its shutter runs from then.
    changed: Option<Instant>,
    /// The current press started on `Wheel`: its click closes the open wheel.
    opener_down: bool,
    wheel: FocusHandle,
    face: FocusHandle,
    hex: Entity<TextInput>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<ColorChange> for ColorControl {}

impl Focusable for ColorControl {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.wheel.clone()
    }
}

impl ColorControl {
    /// The control `id` with the radio group `name`, the popover name `hex_name`, the swatches
    /// `palette` (name, `#RRGGBB`) and the color `value`.
    pub fn new(
        id: impl Into<SharedString>,
        name: impl Into<SharedString>,
        hex_name: impl Into<SharedString>,
        palette: Vec<(SharedString, SharedString)>,
        value: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let name = name.into();
        let aria = format!("{name} as a hex value");
        let hex = cx.new(|cx| {
            let mut input = TextInput::new(aria, cx);
            input.set_max_chars(7);
            input.set_text(value.to_uppercase(), cx);
            input.set_look(super::InputLook::Caption, cx);
            input
        });
        let subscriptions = vec![cx.subscribe_in(&hex, window, |this, _, event, _, cx| {
            match event {
                // A valid value applies at once. The field shows capitals (`.sub-hex`:
                // `text-transform: uppercase`): a letter typed at the end shows as a capital.
                TextInputEvent::Changed(text) => {
                    let typed = text.trim().to_uppercase();
                    let at_end = this.hex.read(cx).selection().start == text.len();
                    if at_end && text.as_ref() != text.to_uppercase() {
                        let upper = text.to_uppercase();
                        this.hex.update(cx, |input, cx| input.set_text(upper, cx));
                    }
                    if parse_hex_color(&typed).is_some() {
                        let key = format!("hex-{}", this.name);
                        this.change(typed, Some(key), cx);
                    }
                }
                // Another value shows the last color again when the field loses the focus.
                TextInputEvent::Blurred(_) => {
                    let value = this.value.clone();
                    this.hex.update(cx, |input, cx| input.set_text(value, cx));
                }
                TextInputEvent::Submitted(_) | TextInputEvent::Cancelled => {}
            }
        })];
        Self {
            id: id.into(),
            name,
            hex_name: hex_name.into(),
            palette,
            value: value.to_uppercase(),
            disabled: false,
            open: false,
            changed: None,
            opener_down: false,
            wheel: cx.focus_handle(),
            face: cx.focus_handle().tab_stop(true),
            hex,
            _subscriptions: subscriptions,
        }
    }

    /// Show the color `value` (from the edits). The hex field follows when it has no focus.
    pub fn set_value(&mut self, value: &str, window: &Window, cx: &mut Context<Self>) {
        let upper = value.to_uppercase();
        if upper == self.value {
            return;
        }
        self.value = upper;
        if !self.hex.focus_handle(cx).is_focused(window) {
            let text = self.value.clone();
            self.hex.update(cx, |input, cx| input.set_text(text, cx));
        }
        cx.notify();
    }

    /// The name of the color in the popover (`Color of Mira`).
    pub fn set_hex_name(&mut self, hex_name: impl Into<SharedString>, cx: &mut Context<Self>) {
        let hex_name = hex_name.into();
        if hex_name != self.hex_name {
            self.hex_name = hex_name;
            cx.notify();
        }
    }

    /// A disabled control (`Highlight` in the style `Line`) takes no click; the wheel closes.
    pub fn set_disabled(&mut self, disabled: bool, window: &mut Window, cx: &mut Context<Self>) {
        if disabled == self.disabled {
            return;
        }
        self.disabled = disabled;
        if disabled {
            self.shut(cx);
        }
        self.hex
            .update(cx, |input, cx| input.set_disabled(disabled, window, cx));
        cx.notify();
    }

    /// The color now.
    pub fn value(&self) -> &str {
        &self.value
    }

    /// The wheel is open.
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Open the wheel: the wheel takes the focus.
    pub fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.disabled || self.open {
            return;
        }
        self.open = true;
        self.changed = Some(cx.background_executor().now());
        window.focus(&self.face, cx);
        cx.notify();
    }

    /// Close the wheel. `refocus`: `Wheel` takes the focus back (Esc, Enter, `Done`).
    pub fn close(&mut self, refocus: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.open {
            return;
        }
        self.shut(cx);
        if refocus {
            window.focus(&self.wheel, cx);
        }
        cx.notify();
    }

    /// The wheel closes: its shutter starts.
    fn shut(&mut self, cx: &App) {
        if self.open {
            self.open = false;
            self.changed = Some(cx.background_executor().now());
        }
    }

    /// The wheel closed a moment ago and its shutter still runs.
    fn closing(&self, cx: &App) -> bool {
        !self.open
            && motion_on(cx)
            && running(
                self.changed,
                MotionToken::Exit,
                cx.background_executor().now(),
            )
    }

    fn change(&mut self, hex: String, key: Option<String>, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
        cx.emit(ColorChange { hex, key });
    }

    /// The cell of the arrow keys: the cell of the color, else the nearest cell.
    fn focus_cell(&self) -> WheelCell {
        cell_of(&self.value).unwrap_or_else(|| nearest_cell(&self.value))
    }

    fn face_key(
        &mut self,
        event: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let arrow = match key(event) {
            Some("escape" | "enter") => {
                cx.stop_propagation();
                self.close(true, window, cx);
                return;
            }
            Some("left") => Arrow::Left,
            Some("right") => Arrow::Right,
            Some("up") => Arrow::Up,
            Some("down") => Arrow::Down,
            _ => return,
        };
        cx.stop_propagation();
        let steps = if event.keystroke.modifiers.shift {
            3
        } else {
            1
        };
        if let Some(next) = move_cell(self.focus_cell(), arrow, steps) {
            let key = format!("wheel-{}", self.name);
            self.change(cell_color(next), Some(key), cx);
        }
    }

    fn swatches(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme(cx).colors;
        let disabled = self.disabled;
        let cells: Vec<_> = self
            .palette
            .iter()
            .enumerate()
            .map(|(index, (name, hex))| {
                let checked = self.value == hex.as_ref();
                let fill = hex_color(hex).unwrap_or(c.text);
                let title: SharedString = format!("{name} · {hex}").into();
                let pick = hex.to_string();
                let press = hex.to_string();
                let id: ElementId =
                    SharedString::from(format!("{}-swatch-{index}", self.id)).into();
                let swatch_focus = use_focus(&id, window, cx);
                div()
                    .id(id)
                    .debug_selector({
                        let id = self.id.clone();
                        move || format!("{id}-swatch-{index}")
                    })
                    .role(Role::RadioButton)
                    .aria_label(name.clone())
                    .aria_toggled(if checked {
                        Toggled::True
                    } else {
                        Toggled::False
                    })
                    .relative()
                    .flex_none()
                    .w(px(SWATCH_W))
                    .h(px(SWATCH_H))
                    .border(px(size::LINE))
                    .border_color(if checked { c.bg } else { c.stroke_control })
                    .bg(c.control)
                    .tooltip(move |_, cx| tip_view(title.clone(), cx))
                    .when(!disabled, |el| {
                        el.key_context(PRESS)
                            .track_focus(&swatch_focus.tab_stop(true))
                            .cursor_pointer()
                            .hover(|s| s.border_color(c.text))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.change(pick.clone(), None, cx);
                            }))
                            .on_key_down(cx.listener(move |this, event, _, cx| {
                                if matches!(key(event), Some("enter" | "space")) {
                                    cx.stop_propagation();
                                    this.change(press.clone(), None, cx);
                                }
                            }))
                    })
                    // The fill is content of the video: the only hue of the swatch.
                    .child(div().relative().size_full().bg(fill).child(picture_area()))
                    .when(checked, |el| {
                        el.child(
                            div()
                                .absolute()
                                .top(px(-size::LINE_STRONG))
                                .left(px(-size::LINE_STRONG))
                                .right(px(-size::LINE_STRONG))
                                .bottom(px(-size::LINE_STRONG))
                                .border(px(size::LINE_STRONG))
                                .border_color(c.text),
                        )
                    })
            })
            .collect();
        div()
            .id(SharedString::from(format!("{}-swatches", self.id)))
            .role(Role::RadioGroup)
            .aria_label(self.name.clone())
            .flex()
            .gap(px(size::SPACE_1))
            .when(disabled, |el| el.opacity(0.35))
            .children(cells)
    }

    /// The popover of the wheel, below `Wheel` at its right edge.
    fn popover(
        &mut self,
        closing: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let c = theme(cx).colors;
        let current = cell_of(&self.value);
        let focus = self.focus_cell();
        let value = self.value.clone();
        let preview = hex_color(&value).unwrap_or(c.text);
        let ring = focus_ring(&self.face, size::LINE, super::Look::Rest, window, cx);
        let face_bounds = Rc::new(std::cell::Cell::new(Bounds::<Pixels>::default()));
        let measure = Rc::clone(&face_bounds);
        let face = div()
            .id("wheel-face")
            .debug_selector(|| "wheel-face".to_owned())
            .role(Role::Slider)
            .aria_label("Hue and lightness")
            .aria_min_numeric_value(0.0)
            .aria_max_numeric_value(345.0)
            .aria_numeric_value((focus.hue * 15) as f64)
            .aria_value(SharedString::from(cell_text(focus)))
            .key_context(super::CONTROL)
            .track_focus(&self.face)
            .relative()
            .flex_none()
            .size(px(FACE))
            .cursor_pointer()
            .on_key_down(cx.listener(Self::face_key))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _: &gpui::MouseDownEvent, window, cx| {
                    window.focus(&this.face, cx);
                }),
            )
            // A click: the cell under the pointer is the color.
            .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
                let Some(at) = cell_at_point(face_bounds.get(), event.position()) else {
                    return;
                };
                let key = format!("wheel-{}", this.name);
                this.change(cell_color(at), Some(key), cx);
            }))
            .child(
                canvas(
                    move |area, _, _| measure.set(area),
                    move |bounds, _, window, cx| paint_wheel(bounds, current, window, cx),
                )
                .size_full(),
            )
            .child(picture_area())
            .children(ring);
        let side = div()
            .flex()
            .flex_col()
            .items_end()
            .gap(px(size::SPACE_2))
            .child(
                div()
                    .relative()
                    .size(px(PREVIEW))
                    .border(px(size::LINE))
                    .border_color(c.stroke_control)
                    .child(
                        div()
                            .id("wheel-preview")
                            .role(Role::Image)
                            .aria_label("Preview")
                            .relative()
                            .size_full()
                            .bg(preview)
                            .child(picture_area()),
                    ),
            )
            .child(
                div()
                    .text_color(c.text_secondary)
                    .type_style(font::CAPTION)
                    .whitespace_nowrap()
                    .child(data("wheel-value", value.clone()))
                    .when_some(current, |el, cell| {
                        el.child(data("wheel-cell", cell_text(cell)))
                    }),
            )
            .child(div().flex_1())
            .child(
                Button::new("wheel-done", "Done")
                    .title("Close the wheel (Enter)")
                    .on_click(cx.listener(|this, _, window, cx| this.close(true, window, cx))),
            );
        let pop = div()
            .id("wheel-pop")
            .debug_selector(|| "wheel-pop".to_owned())
            // A closing popover is no dialog for a screen reader (its shutter still draws it).
            .when(!closing, |el| {
                el.role(Role::Dialog)
                    .aria_label(SharedString::from(format!("Wheel: {}", self.hex_name)))
            })
            .key_context(KEY_CAPTURE)
            .occlude()
            .flex()
            .gap(px(size::SPACE_3))
            .p(px(size::SPACE_3))
            .border(px(size::LINE))
            .border_color(c.stroke_control)
            .bg(c.surface_raised)
            .text_color(c.text)
            .font_family(theme(cx).font.clone())
            .type_style(font::BODY)
            // The keys of the popover: Esc closes it from each control; Tab moves inside it
            // (the Tab of the kit skips a control that takes each key).
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                match key(event) {
                    Some("escape") => {
                        cx.stop_propagation();
                        this.close(true, window, cx);
                    }
                    Some("tab") => {
                        cx.stop_propagation();
                        if event.keystroke.modifiers.shift {
                            window.focus_prev(cx);
                        } else {
                            window.focus_next(cx);
                        }
                    }
                    _ => {}
                }
            }))
            .on_mouse_down_out(cx.listener(|this, _, window, cx| {
                if std::mem::take(&mut this.opener_down) {
                    // The press is on `Wheel`: its click closes the wheel.
                    return;
                }
                this.close(false, window, cx);
            }))
            .child(face)
            .child(side);
        // The shutter of a menu (`.wheel-pop`, spec section 23 place 3): the popover shows from
        // its top edge down, and back up as it closes. A finished shutter asks for no frame.
        let pop = if motion_on(cx) {
            let height = FACE + 2.0 * size::SPACE_3 + 2.0 * size::LINE;
            let (token, word) = if closing {
                (MotionToken::Exit, "out")
            } else {
                (MotionToken::Enter, "in")
            };
            div()
                .h(px(height))
                .child(
                    div()
                        .debug_selector(|| "wheel-shutter".to_owned())
                        .overflow_hidden()
                        .child(pop)
                        .with_animation(
                            SharedString::from(format!("{}-wheel-shutter-{word}", self.id)),
                            animation(token, closing),
                            move |el, t| {
                                let shown = if closing { 1.0 - t } else { t };
                                el.h(px(height * shown)).opacity(shown)
                            },
                        ),
                )
                .into_any_element()
        } else {
            pop.into_any_element()
        };
        // `.wheel-pop` has `right: 0`: the right edge of the popover is at the right edge of
        // `Wheel`.
        div().absolute().top_0().right_0().size_0().child(
            deferred(
                anchored()
                    .position_mode(AnchoredPositionMode::Local)
                    .attach(
                        Bounds::new(point(px(0.0), px(0.0)), gpui::size(px(0.0), px(SWATCH_H))),
                        Anchor::BottomRight,
                    )
                    .anchor(Anchor::TopRight)
                    .offset(point(px(0.0), px(size::SPACE_1)))
                    .child(pop),
            )
            .with_priority(1),
        )
    }
}

/// The cell under `position` in the wheel of `area` (window px).
fn cell_at_point(area: Bounds<Pixels>, position: Point<Pixels>) -> Option<WheelCell> {
    let side = f32::from(area.size.width).min(f32::from(area.size.height));
    if side <= 0.0 {
        return None;
    }
    let x = f64::from(f32::from(position.x - area.origin.x) / side * 100.0);
    let y = f64::from(f32::from(position.y - area.origin.y) / side * 100.0);
    cell_at(x, y)
}

/// Paint each cell of the wheel in `bounds`, and the frame of the cell of the color now.
fn paint_wheel(bounds: Bounds<Pixels>, current: Option<WheelCell>, window: &mut Window, cx: &App) {
    let scale = f32::from(bounds.size.width.min(bounds.size.height)) / 100.0;
    let at = |[x, y]: [f64; 2]| {
        point(
            bounds.origin.x + px(x as f32 * scale),
            bounds.origin.y + px(y as f32 * scale),
        )
    };
    let shape = |builder: &mut PathBuilder, corners: &[[f64; 2]]| {
        if let Some((first, rest)) = corners.split_first() {
            builder.move_to(at(*first));
            for corner in rest {
                builder.line_to(at(*corner));
            }
            builder.close();
        }
    };
    for cell in cells() {
        let mut builder = PathBuilder::fill();
        shape(&mut builder, &cell_shape(cell));
        if let (Ok(path), Some(color)) = (builder.build(), hex_color(&cell_color(cell))) {
            window.paint_path(path, color);
        }
    }
    if let Some(cell) = current {
        let mut builder = PathBuilder::stroke(px(2.0));
        shape(&mut builder, &cell_shape(cell));
        if let Ok(path) = builder.build() {
            window.paint_path(path, theme(cx).colors.text);
        }
    }
}

impl Render for ColorControl {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let open = self.open && !self.disabled;
        let anchor_id = SharedString::from(format!("{}-wheel-anchor", self.id));
        let button_id = SharedString::from(format!("{}-wheel", self.id));
        let press = cx.listener(
            |this: &mut Self, _: &gpui::MouseDownEvent, _: &mut Window, _: &mut Context<Self>| {
                this.opener_down = this.open;
            },
        );
        let toggle = cx.listener(
            |this: &mut Self, _: &gpui::ClickEvent, window: &mut Window, cx: &mut Context<Self>| {
                if this.open {
                    this.close(false, window, cx);
                } else {
                    this.open(window, cx);
                }
            },
        );
        let button = Button::new(button_id, "Wheel")
            .size(ButtonSize::Small)
            .title("Any color on a wheel")
            .expanded(open)
            .disabled(self.disabled)
            .with_focus(self.wheel.clone())
            .on_click(toggle);
        let closing = !open && self.closing(cx);
        let pop = if open || closing {
            Some(self.popover(closing, window, cx))
        } else {
            None
        };
        let wheel = div()
            .id(anchor_id)
            .relative()
            .flex_none()
            .capture_any_mouse_down(press)
            .child(button)
            .children(pop);
        let swatches = self.swatches(window, cx);
        div()
            .flex()
            .flex_col()
            .items_end()
            .gap(px(size::SPACE_1))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(size::SPACE_2))
                    .child(swatches)
                    .child(wheel),
            )
            .child(div().w(px(HEX_W)).child(self.hex.clone()))
    }
}

/// A menu button whose open state its screen holds: `open` is `Some(generation)` while the
/// menu shows, and a new generation opens it again. The menu closes itself (an item, Esc,
/// Tab, a press outside): `on_toggle(false)` runs once, after the frame.
///
/// A thin wrapper over [`super::MenuButton`] with a [`super::MenuHandle`] (WP-GP17). The tab
/// `Subtitles` keeps the handle itself now (`MenuButton::track(&handle).on_close(..)`), so no
/// screen uses this wrapper.
// CCR 4: delete `OpenMenu` together with `MenuButton::on_toggle` and `MenuHandle::open_in_draw`
// of `kit/menu.rs`, whose only caller it is (deleting it alone leaves 2 dead functions in a
// file of the base, and clippy fails).
#[derive(IntoElement)]
pub struct OpenMenu {
    id: ElementId,
    aria: SharedString,
    menu_aria: SharedString,
    items: Vec<Option<MenuItem>>,
    open: Option<u64>,
    on_toggle: OnToggle,
}

/// The callback of an [`OpenMenu`]: `true` when its button opened it, `false` when it closed.
type OnToggle = Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// The generation of the open menu that the button showed last.
#[derive(Default)]
struct Shown(Option<u64>);

impl OpenMenu {
    /// The button `More` (`aria`) of the menu `menu_aria` with `items`.
    pub fn new(
        id: impl Into<ElementId>,
        aria: impl Into<SharedString>,
        menu_aria: impl Into<SharedString>,
        items: Vec<Option<MenuItem>>,
        open: Option<u64>,
        on_toggle: impl Fn(bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            aria: aria.into(),
            menu_aria: menu_aria.into(),
            items,
            open,
            on_toggle: Rc::new(on_toggle),
        }
    }
}

impl RenderOnce for OpenMenu {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let handle = window
            .use_keyed_state(child_id(&self.id, "menu-handle"), cx, |_, cx| {
                MenuHandle::new(cx)
            })
            .read(cx)
            .clone();
        let shown_gen = window.use_keyed_state(child_id(&self.id, "menu-shown"), cx, |_, _| {
            Shown::default()
        });
        let last = shown_gen.read(cx).0;
        match self.open {
            Some(generation) if last != Some(generation) => {
                shown_gen.update(cx, |shown, _| shown.0 = Some(generation));
                handle.open_in_draw(window, cx);
            }
            Some(_) if !handle.is_open(cx) => {
                // The menu closed itself: the screen hears it once.
                shown_gen.update(cx, |shown, _| shown.0 = None);
                let on_toggle = Rc::clone(&self.on_toggle);
                window.defer(cx, move |window, cx| on_toggle(false, window, cx));
            }
            None => {
                if last.is_some() {
                    shown_gen.update(cx, |shown, _| shown.0 = None);
                }
                if handle.is_open(cx) {
                    handle.close(window, cx);
                }
            }
            Some(_) => {}
        }
        let toggle = Rc::clone(&self.on_toggle);
        MenuButton::new(self.id, self.aria, self.items)
            .menu_name(self.menu_aria)
            .end()
            .track(&handle)
            .on_toggle(move |opening, window, cx| toggle(opening, window, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_of_a_cell_gives_that_cell() {
        for cell in cells() {
            let corners = cell_shape(cell);
            let n = corners.len() as f64;
            let (x, y) = corners
                .iter()
                .fold((0.0, 0.0), |(x, y), [cx, cy]| (x + cx / n, y + cy / n));
            assert_eq!(cell_at(x, y), Some(cell), "the middle of {cell:?}");
        }
        assert_eq!(cell_at(0.0, 0.0), None, "a corner of the box");
    }

    #[test]
    fn a_hex_color_has_its_channels() {
        assert_eq!(hex_color("#FF0080"), Some(rgb(0xFF0080)));
        assert_eq!(hex_color("red"), None);
    }
}
