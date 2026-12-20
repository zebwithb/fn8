//! The number field (the custom limit, the bitrate, the cap). WP-GP7, WP-GP9 and WP-GP10 use
//! it.
//!
//! It is the `<input type="number">` of `Settings.svelte`, `Editor.svelte` and
//! `HighlightsSection.svelte` with its unit after it (`.input--number`, `.field-unit`), built on
//! [`TextInput`]. Like a text input it is an entity: a screen creates it once and subscribes
//! to its [`NumberFieldEvent`].
//!
//! The rules of the browser field and its `onchange` handlers:
//!
//! - Only digits go in (and 1 decimal point when the field has decimals). A letter, a sign or
//!   a second point is refused: the text, the caret, the selection and the undo list stay
//!   ([`TextInput::set_filter`]).
//! - The number sits at the right edge of the field (`.input--number`).
//! - Enter and the loss of the focus take the value: an empty value or 0 gives the fallback
//!   (`valueAsNumber || 20`), then the value is clamped to the limits and rounded to the step,
//!   and the field shows the taken value. A value above the limit becomes the limit.
//! - Up and Down change the value by the step at once (to the next value on the grid of the
//!   step, inside the limits), as the arrow keys of the browser field do.
//!
//! ```ignore
//! let field = cx.new(|cx| {
//!     NumberField::new(NumberSpec::new("Bitrate in Mbps", "Mbps").range(1.0, Some(200.0)).fallback(20.0), 20.0, window, cx)
//! });
//! cx.subscribe(&field, |this, _, NumberFieldEvent::Changed(mbps), cx| ...).detach();
//! ```

use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString, Styled as _,
    Subscription, Window, div, prelude::FluentBuilder as _, px,
};

use super::{CONTROL, TextInput, TextInputEvent, key, text};
use crate::theme::{size, theme};

/// The width of a number field (`.input--number`).
pub const WIDTH: f32 = 56.0;
/// The width of a wide number field (`.input--wide`, the quality floor).
pub const WIDE_WIDTH: f32 = 72.0;

/// The rules of 1 number field: its name, its unit, its limits, its step and its fallback.
#[derive(Clone, Debug, PartialEq)]
pub struct NumberSpec {
    aria: SharedString,
    unit: SharedString,
    min: f64,
    max: Option<f64>,
    step: f64,
    decimals: usize,
    /// Enter and the loss of the focus round the value to the grid of the step; `false`: to
    /// the decimals only ([`NumberSpec::decimals`]).
    on_grid: bool,
    fallback: f64,
    width: f32,
}

impl NumberSpec {
    /// A field with the name `aria` (for example `Limit in MB`) and the unit `unit` (`MB`): the
    /// limits 1 and none, the step 1, no decimals, the fallback 1.
    pub fn new(aria: impl Into<SharedString>, unit: impl Into<SharedString>) -> Self {
        Self {
            aria: aria.into(),
            unit: unit.into(),
            min: 1.0,
            max: None,
            step: 1.0,
            decimals: 0,
            on_grid: true,
            fallback: 1.0,
            width: WIDTH,
        }
    }

    /// The limits (`min`, `max`); `None`: no upper limit (the cap).
    pub fn range(mut self, min: f64, max: Option<f64>) -> Self {
        self.min = min;
        self.max = max;
        self
    }

    /// The step of Up and Down and of the rounding, with the count of decimals that the field
    /// shows (`0.005` and 3: the quality floor).
    pub fn step(mut self, step: f64, decimals: usize) -> Self {
        self.step = step;
        self.decimals = decimals;
        self.on_grid = true;
        self
    }

    /// The field takes a value with up to `decimals` decimals that is not on the grid of the
    /// step: Up and Down still move by the step (`step="1"` of a browser field whose
    /// `onchange` does not round: the limit of the editor takes `12.5`, `Editor.svelte` line
    /// 2187). The field shows the value with no trailing zero (`12.5`, `20`).
    pub fn decimals(mut self, decimals: usize) -> Self {
        self.decimals = decimals;
        self.on_grid = false;
        self
    }

    /// The value of an empty field or of 0 (`valueAsNumber || fallback`).
    pub fn fallback(mut self, fallback: f64) -> Self {
        self.fallback = fallback;
        self
    }

    /// The wide field (`.input--wide`).
    pub fn wide(mut self) -> Self {
        self.width = WIDE_WIDTH;
        self
    }

    /// The value clamped to the limits and rounded to the step (or to the decimals of a field
    /// of [`NumberSpec::decimals`]).
    pub fn clamp(&self, value: f64) -> f64 {
        let value = value.max(self.min);
        let value = self.max.map_or(value, |max| value.min(max));
        if !self.on_grid {
            return self.round_decimals(value);
        }
        let rounded = (value / self.step).round() * self.step;
        // Rounding can leave the limits by less than 1 step; the limits win.
        let rounded = rounded.max(self.min);
        let rounded = self.max.map_or(rounded, |max| rounded.min(max));
        self.round_decimals(rounded)
    }

    /// The value that Enter or the loss of the focus takes from `text`.
    pub fn take(&self, text: &str) -> f64 {
        let parsed = text.parse::<f64>().unwrap_or(0.0);
        let value = if parsed == 0.0 || !parsed.is_finite() {
            self.fallback
        } else {
            parsed
        };
        self.clamp(value)
    }

    /// The value after Up (`up`) or Down from `text`: the next value on the grid of the step
    /// from the low limit, inside the limits. An empty field starts at 0.
    pub fn step_from(&self, text: &str, up: bool) -> f64 {
        let value = text.parse::<f64>().unwrap_or(0.0);
        let at = (value - self.min) / self.step;
        // A small tolerance: a value on the grid moves by exactly 1 step.
        let index = if up {
            (at + 1e-9).floor() + 1.0
        } else {
            (at - 1e-9).ceil() - 1.0
        };
        self.clamp(self.min + index * self.step)
    }

    /// `text` is a text that the field takes while the user types: digits, and 1 point when
    /// the field has decimals.
    pub fn accepts(&self, text: &str) -> bool {
        let mut points = 0;
        text.chars().all(|c| {
            if c == '.' {
                points += 1;
                self.decimals > 0 && points == 1
            } else {
                c.is_ascii_digit()
            }
        })
    }

    /// The text of `value` with the decimals of the field (`0.035`, `20`); a field of
    /// [`NumberSpec::decimals`] drops the trailing zeros (`12.5`, `20`).
    pub fn format(&self, value: f64) -> String {
        let text = format!("{:.*}", self.decimals, value);
        if self.on_grid || !text.contains('.') {
            return text;
        }
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    }

    fn round_decimals(&self, value: f64) -> f64 {
        let scale = 10f64.powi(self.decimals as i32);
        (value * scale).round() / scale
    }
}

/// What a number field tells its screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NumberFieldEvent {
    /// The field took a new value (Enter, the loss of the focus, Up or Down).
    Changed(f64),
}

/// A number with its unit. See the module doc.
pub struct NumberField {
    spec: NumberSpec,
    input: Entity<TextInput>,
    value: f64,
    disabled: bool,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<NumberFieldEvent> for NumberField {}

impl Focusable for NumberField {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.focus_handle(cx)
    }
}

impl NumberField {
    /// A field of `spec` that shows `value`.
    pub fn new(spec: NumberSpec, value: f64, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let value = spec.clamp(value);
        let shown: SharedString = spec.format(value).into();
        let accepts = spec.clone();
        let input = cx.new(|cx| {
            let mut input = TextInput::new(spec.aria.clone(), cx);
            input.set_filter(move |text| accepts.accepts(text));
            input.set_align_end(true);
            input.set_text(shown, cx);
            input
        });
        let focus = input.focus_handle(cx);
        let subscriptions = vec![
            cx.subscribe_in(&input, window, |this, _, event, window, cx| {
                if let TextInputEvent::Submitted(text) = event {
                    let text = text.clone();
                    this.take(&text, window, cx);
                }
            }),
            cx.on_blur(&focus, window, |this, window, cx| {
                let text = this.input.read(cx).text().clone();
                this.take(&text, window, cx);
            }),
        ];
        Self {
            spec,
            input,
            value,
            disabled: false,
            _subscriptions: subscriptions,
        }
    }

    /// The value that the field took last.
    pub fn value(&self) -> f64 {
        self.value
    }

    /// The text that the field shows now.
    pub fn text<'a>(&self, cx: &'a App) -> &'a SharedString {
        self.input.read(cx).text()
    }

    /// Show `value` (a change of the config). Sends no event. The value that the field took
    /// last changes nothing, so the text that the user types now stays (a screen may call it
    /// on each notify).
    pub fn set_value(&mut self, value: f64, cx: &mut Context<Self>) {
        let value = self.spec.clamp(value);
        if value == self.value {
            return;
        }
        self.show(value, cx);
        cx.notify();
    }

    /// Change the rules of the field (a kept view: `Limit in MB` has the maximum 50 or 10,000
    /// with `Advanced`, the fallback of `Floor` follows the profile). The name of the field
    /// stays the name of [`Self::new`]. As the browser field when its `max` changes, the field
    /// keeps the text that it shows: the next Enter, loss of the focus, Up or Down takes it
    /// inside the new limits. A screen that shows a clamped value (the `value` of
    /// `Settings.svelte`, `Math.min(limit, max)`) calls [`Self::set_value`] after it, which
    /// clamps to the new limits. A new count of decimals shows the value with them. An equal
    /// spec changes nothing.
    pub fn set_spec(&mut self, spec: NumberSpec, cx: &mut Context<Self>) {
        if spec == self.spec {
            return;
        }
        let decimals = spec.decimals != self.spec.decimals;
        self.spec = spec;
        let accepts = self.spec.clone();
        self.input.update(cx, |input, _| {
            input.set_filter(move |text| accepts.accepts(text))
        });
        if decimals {
            self.show(self.value, cx);
        }
        cx.notify();
    }

    /// A disabled field takes no text, no key and no focus.
    pub fn set_disabled(&mut self, disabled: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.disabled == disabled {
            return;
        }
        self.disabled = disabled;
        self.input
            .update(cx, |input, cx| input.set_disabled(disabled, window, cx));
        cx.notify();
    }

    /// Enter or the loss of the focus: take the value of `text`.
    fn take(&mut self, text: &str, _window: &mut Window, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
        let value = self.spec.take(text);
        let changed = value != self.value;
        if self.spec.format(value) != text {
            self.show(value, cx);
        }
        self.value = value;
        if changed {
            cx.emit(NumberFieldEvent::Changed(value));
        }
    }

    /// Up or Down.
    fn step(&mut self, up: bool, cx: &mut Context<Self>) {
        let text = self.input.read(cx).text().clone();
        let value = self.spec.step_from(&text, up);
        let changed = value != self.value;
        self.show(value, cx);
        if changed {
            cx.emit(NumberFieldEvent::Changed(value));
        }
    }

    fn show(&mut self, value: f64, cx: &mut Context<Self>) {
        let shown: SharedString = self.spec.format(value).into();
        self.value = value;
        self.input.update(cx, |input, cx| input.set_text(shown, cx));
    }
}

impl Render for NumberField {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme(cx).colors;
        let disabled = self.disabled;
        div()
            .id("number-field")
            .key_context(CONTROL)
            .flex()
            .flex_none()
            .items_center()
            .gap(px(size::SPACE_2))
            .when(!disabled, |el| {
                el.on_key_down(cx.listener(|this, event, _, cx| {
                    let up = match key(event) {
                        Some("up") => true,
                        Some("down") => false,
                        _ => return,
                    };
                    cx.stop_propagation();
                    this.step(up, cx);
                }))
            })
            .child({
                let aria = self.spec.aria.clone();
                div()
                    .id("field")
                    .debug_selector(move || format!("number-{aria}"))
                    .w(px(self.spec.width))
                    .child(self.input.clone())
            })
            .child(
                div()
                    .text_color(if disabled {
                        c.text_disabled
                    } else {
                        c.text_secondary
                    })
                    .child(text("unit", self.spec.unit.clone())),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bitrate() -> NumberSpec {
        NumberSpec::new("Bitrate in Mbps", "Mbps")
            .range(1.0, Some(200.0))
            .fallback(20.0)
    }

    fn floor() -> NumberSpec {
        NumberSpec::new("Floor in bits per pixel", "bpp")
            .range(0.005, Some(0.2))
            .step(0.005, 3)
            .fallback(0.035)
            .wide()
    }

    #[test]
    fn the_value_of_enter_is_that_of_the_svelte_handler() {
        // Math.min(Math.max(Math.round(valueAsNumber || 20), 1), 200)
        assert_eq!(bitrate().take(""), 20.0);
        assert_eq!(bitrate().take("0"), 20.0);
        assert_eq!(bitrate().take("450"), 200.0);
        assert_eq!(bitrate().take("12"), 12.0);
        // Math.round(Math.min(Math.max(v || floor, 0.005), 0.2) * 200) / 200
        assert_eq!(floor().take("0.0123"), 0.01);
        assert_eq!(floor().take("0.3"), 0.2);
        assert_eq!(floor().format(floor().take("")), "0.035");
    }

    #[test]
    fn up_and_down_move_on_the_grid_of_the_step_inside_the_limits() {
        assert_eq!(bitrate().step_from("20", true), 21.0);
        assert_eq!(bitrate().step_from("1", false), 1.0);
        assert_eq!(bitrate().step_from("200", true), 200.0);
        assert_eq!(bitrate().step_from("", true), 1.0);
        assert_eq!(floor().step_from("0.0123", true), 0.015);
        assert_eq!(floor().step_from("0.015", false), 0.01);
    }

    #[test]
    fn only_digits_and_1_point_of_a_decimal_field_go_in() {
        assert!(bitrate().accepts("120"));
        assert!(!bitrate().accepts("12a"));
        assert!(!bitrate().accepts("1.5"));
        assert!(!bitrate().accepts("-1"));
        assert!(floor().accepts("0.05"));
        assert!(!floor().accepts("0.0.5"));
    }

    #[test]
    fn the_decimals_of_a_field_are_apart_from_its_step() {
        // The limit of the editor: step 1, and `12.5` stays 12.5 (`Editor.svelte` line 2187).
        let limit = NumberSpec::new("Limit in MB", "MB")
            .range(1.0, Some(50.0))
            .decimals(2)
            .fallback(1.0);
        assert!(limit.accepts("12.5"));
        assert_eq!(limit.take("12.5"), 12.5);
        assert_eq!(limit.take("12.345"), 12.35);
        assert_eq!(limit.format(12.5), "12.5");
        assert_eq!(limit.format(20.0), "20");
        assert_eq!(limit.step_from("12.5", true), 13.0);
        assert_eq!(limit.step_from("12.5", false), 12.0);
        assert_eq!(limit.take("80"), 50.0);
    }
}
