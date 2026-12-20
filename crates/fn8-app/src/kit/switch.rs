//! The switch with 2 cells (`.switch`) and the segmented control (`.segmented`).

use std::rc::Rc;

use gpui::{
    App, ElementId, FocusHandle, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Toggled, Window, div, prelude::FluentBuilder as _, px,
};

use super::motion::pill;
use super::{Help, Look, StyleExt as _, child_id, focus_ring, key, text, use_focus};
use crate::theme::{font, size, theme};

/// A change callback.
type OnChange<T> = Rc<dyn Fn(&T, &mut Window, &mut App)>;

/// A switch with the 2 cells `Off` and `On`. The cell of the current state is inverse. A
/// click, Space or Enter changes it.
#[derive(IntoElement)]
pub struct Switch {
    id: ElementId,
    aria: SharedString,
    checked: bool,
    label: Option<SharedString>,
    disabled: bool,
    locked: bool,
    tab_stop: bool,
    focus: Option<FocusHandle>,
    on_change: Option<OnChange<bool>>,
    look: Look,
}

impl Switch {
    /// A switch in the state `checked` with the name `aria` for a screen reader.
    pub fn new(id: impl Into<ElementId>, aria: impl Into<SharedString>, checked: bool) -> Self {
        Self {
            id: id.into(),
            aria: aria.into(),
            checked,
            label: None,
            disabled: false,
            locked: false,
            tab_stop: true,
            focus: None,
            on_change: None,
            look: Look::Rest,
        }
    }

    /// A visible word before the cells.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// A disabled switch takes no click and no focus.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// A locked switch keeps the focus and its place in the keys of a list, takes no click and
    /// has the dim look (`aria-disabled="true"` of Svelte: the switch of a game that the
    /// scan found while `Auto start` is off). A disabled switch takes no focus.
    pub fn locked(mut self, locked: bool) -> Self {
        self.locked = locked;
        self
    }

    /// `false`: the switch takes no Tab stop (`tabindex="-1"`). For a switch in a row of a
    /// list that is 1 Tab stop: the keys of the list move the focus.
    pub fn tab_stop(mut self, tab_stop: bool) -> Self {
        self.tab_stop = tab_stop;
        self
    }

    /// Use `focus` as the focus handle: a list gives the focus to the switch of a row from
    /// code and sees which row has it.
    pub fn with_focus(mut self, focus: FocusHandle) -> Self {
        self.focus = Some(focus);
        self
    }

    /// A state of the gallery (the focus ring) with no key.
    pub fn look(mut self, look: Look) -> Self {
        self.look = look;
        self
    }

    /// The new state after a change.
    pub fn on_change(mut self, f: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for Switch {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = theme(cx).colors;
        let focus = self
            .focus
            .clone()
            .unwrap_or_else(|| use_focus(&self.id, window, cx));
        let ring = focus_ring(&focus, 0.0, self.look, window, cx);
        let dim = self.disabled || self.locked;
        let current = (!dim).then_some(usize::from(self.checked));
        let mut pill = pill(&self.id, current, c.inv, window, cx);
        let pill_element = pill.element.take();
        let cell = |name: &'static str, on: bool| {
            let active = on == self.checked && !dim;
            div()
                .relative()
                .flex()
                .items_center()
                .justify_center()
                .min_w(px(36.0))
                .h(px(24.0))
                .px(px(size::SPACE_2))
                .border(px(size::LINE))
                .when(on, |el| el.border_l_0())
                .type_style(font::CAPTION)
                .map(|el| {
                    if dim {
                        el.border_color(c.stroke).text_color(c.text_disabled)
                    } else if active {
                        el.border_color(c.inv)
                            .when(!pill.sliding, |el| el.bg(c.inv))
                            .text_color(c.on_inv)
                            .font_weight(FontWeight::BOLD)
                    } else {
                        el.border_color(c.stroke_control)
                            .text_color(c.text_tertiary)
                    }
                })
                .child(pill.measure(usize::from(on)))
                .child(name)
        };
        let checked = self.checked;
        let cells = div()
            .relative()
            .flex()
            .child(pill.measure_container())
            .children(pill_element)
            .child(cell("Off", false))
            .child(cell("On", true))
            .children(ring);
        div()
            .id(self.id.clone())
            .debug_selector(|| self.id.to_string())
            .role(Role::Switch)
            .aria_label(self.aria.clone())
            .aria_toggled(if checked {
                Toggled::True
            } else {
                Toggled::False
            })
            .flex()
            .flex_none()
            .items_center()
            .gap(px(size::SPACE_2))
            .when(!self.disabled, |el| {
                let on_change = self.on_change.clone().filter(|_| !self.locked);
                el.key_context(super::PRESS)
                    .track_focus(&focus.tab_stop(self.tab_stop))
                    .when(!self.locked, |el| el.cursor_pointer())
                    .when_some(on_change, |el, on_change| {
                        el.on_click(move |_, window, cx| on_change(&!checked, window, cx))
                    })
            })
            .when_some(self.label.clone(), |el, label| {
                el.child(text(child_id(&self.id, "label"), label))
            })
            .child(cells)
    }
}

/// One segment of a [`Segmented`] control.
#[derive(Clone, Debug)]
pub struct Segment<T> {
    /// The value of the segment.
    pub value: T,
    /// Its word.
    pub label: SharedString,
    /// Its tooltip.
    pub title: Option<SharedString>,
    /// The sentence of a help glyph after the cell ([`Segment::help`]).
    pub help: Option<SharedString>,
}

impl<T> Segment<T> {
    /// A segment `label` for `value`.
    pub fn new(value: T, label: impl Into<SharedString>) -> Self {
        Self {
            value,
            label: label.into(),
            title: None,
            help: None,
        }
    }

    /// The tooltip of the segment.
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// A help glyph after the cell with the sentence `tip` (`Profile` of Settings > Clip,
    /// `Settings.svelte` lines 691 to 710): the glyph is its own Tab stop, as each `Help` of
    /// the Svelte control is a button. A control with a help glyph has a gap between its cells
    /// (`.profile-options`: `--space-2`; `.profile-option`: `--space-1` to its glyph).
    pub fn help(mut self, tip: impl Into<SharedString>) -> Self {
        self.help = Some(tip.into());
        self
    }
}

/// One value of a few. The active segment is inverse. The arrow keys move the value; the
/// group is 1 Tab stop (the active segment).
#[derive(IntoElement)]
pub struct Segmented<T: Clone + PartialEq + 'static> {
    id: ElementId,
    aria: SharedString,
    options: Vec<Segment<T>>,
    value: Option<T>,
    disabled: bool,
    on_change: Option<OnChange<T>>,
    look: Look,
    block: bool,
}

impl<T: Clone + PartialEq + 'static> Segmented<T> {
    /// Segments with the active `value` (`None`: no segment is active) and the name `aria`
    /// of the group.
    pub fn new(
        id: impl Into<ElementId>,
        aria: impl Into<SharedString>,
        options: Vec<Segment<T>>,
        value: Option<T>,
    ) -> Self {
        Self {
            id: id.into(),
            aria: aria.into(),
            options,
            value,
            disabled: false,
            on_change: None,
            look: Look::Rest,
            block: false,
        }
    }

    /// The group fills its row and each cell has the same width, with its word in the center
    /// (`.custom-fields > .segmented .segment`: `Limit`, `Bitrate`, `Quality` of the export
    /// panel).
    pub fn block(mut self) -> Self {
        self.block = true;
        self
    }

    /// Disabled segments take no click and no focus.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// A state of the gallery (the focus ring on the active segment) with no key.
    pub fn look(mut self, look: Look) -> Self {
        self.look = look;
        self
    }

    /// The new value after a click or an arrow key.
    pub fn on_change(mut self, f: impl Fn(&T, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }
}

impl<T: Clone + PartialEq + 'static> RenderOnce for Segmented<T> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = theme(cx).colors;
        let count = self.options.len();
        let group = div()
            .id(self.id.clone())
            .role(Role::RadioGroup)
            .aria_label(self.aria.clone())
            .relative()
            .flex()
            .when(!self.block, |el| el.flex_none())
            .when(self.block, |el| el.w_full())
            .type_style(font::BODY);
        if count == 0 {
            return group;
        }
        let current = self
            .value
            .as_ref()
            .and_then(|value| self.options.iter().position(|o| &o.value == value));
        let values: Rc<Vec<T>> = Rc::new(self.options.iter().map(|o| o.value.clone()).collect());
        let focuses: Vec<_> = (0..count)
            .map(|index| use_focus(&child_id(&self.id, format!("segment-{index}")), window, cx))
            .collect();
        // The focus follows the checked segment: an arrow key asks for a value, and the focus
        // moves when the value changed (also after a slow reply), never to an unchecked cell.
        if let Some(checked) = current
            && !self.disabled
            && focuses
                .iter()
                .enumerate()
                .any(|(index, focus)| index != checked && focus.is_focused(window))
        {
            let target = focuses[checked].clone();
            window.defer(cx, move |window, cx| window.focus(&target, cx));
        }
        let mut pill = pill(
            &self.id,
            current.filter(|_| !self.disabled),
            c.inv,
            window,
            cx,
        );
        let pill_element = pill.element.take();
        let spaced = self.options.iter().any(|option| option.help.is_some());
        let segments: Vec<_> = self
            .options
            .into_iter()
            .enumerate()
            .map(|(index, option)| {
                let id = child_id(&self.id, format!("segment-{index}"));
                let focus = focuses[index].clone();
                let checked = Some(index) == current;
                let stop = checked || (current.is_none() && index == 0);
                let look = if checked { self.look } else { Look::Rest };
                let ring = focus_ring(&focus, size::LINE, look, window, cx);
                let on_change = self.on_change.clone();
                let arrows = on_change.clone();
                let values = Rc::clone(&values);
                let help = option.help.clone().map(|tip| {
                    Help::new(
                        child_id(&self.id, format!("help-{index}")),
                        option.label.clone(),
                        tip,
                    )
                });
                let cell = div()
                    .id(id.clone())
                    .debug_selector(|| id.to_string())
                    .role(Role::RadioButton)
                    .aria_label(option.label.clone())
                    .aria_toggled(if checked {
                        Toggled::True
                    } else {
                        Toggled::False
                    })
                    .aria_position_in_set(index + 1)
                    .aria_size_of_set(count)
                    .relative()
                    .flex()
                    .items_center()
                    .when(self.block, |el| el.flex_1().min_w_0().justify_center())
                    .h(px(size::CONTROL_HEIGHT))
                    .px(px(size::SPACE_3))
                    .when(index > 0 && !spaced, |el| el.ml(px(-size::LINE)))
                    .border(px(size::LINE))
                    .map(|el| {
                        if self.disabled {
                            el.border_color(c.stroke)
                                .bg(c.control)
                                .text_color(c.text_disabled)
                                .when(checked, |el| el.font_weight(FontWeight::BOLD))
                        } else if checked {
                            el.border_color(c.inv)
                                .when(!pill.sliding, |el| el.bg(c.inv))
                                .text_color(c.on_inv)
                                .font_weight(FontWeight::BOLD)
                        } else {
                            el.border_color(c.stroke_control)
                                .when(!pill.sliding, |el| el.bg(c.control))
                                .text_color(c.text_secondary)
                                .hover(|s| s.bg(c.control_hover).text_color(c.text))
                        }
                    })
                    .when(!self.disabled, |el| {
                        let value = values[index].clone();
                        el.key_context(super::CONTROL)
                            .track_focus(&focus.tab_stop(stop))
                            .cursor_pointer()
                            .when_some(on_change, move |el, on_change| {
                                el.on_click(move |_, window, cx| on_change(&value, window, cx))
                            })
                            .on_key_down(move |event, window, cx| {
                                let step: isize = match key(event) {
                                    Some("right" | "down") => 1,
                                    Some("left" | "up") => -1,
                                    _ => return,
                                };
                                cx.stop_propagation();
                                let from = current.unwrap_or(index) as isize;
                                let next = (from + step).rem_euclid(count as isize) as usize;
                                if let Some(on_change) = arrows.as_ref() {
                                    on_change(&values[next], window, cx);
                                }
                            })
                    })
                    .when_some(option.title, |el, title| {
                        el.tooltip(move |_, cx| super::button::tip_view(title.clone(), cx))
                    })
                    .child(pill.measure(index))
                    .child(text(child_id(&id, "label"), option.label))
                    .children(ring);
                match help {
                    Some(help) => div()
                        .flex()
                        .items_center()
                        .gap(px(size::SPACE_1))
                        .child(cell)
                        .child(help)
                        .into_any_element(),
                    None => cell.into_any_element(),
                }
            })
            .collect();
        group
            .when(spaced, |el| el.gap(px(size::SPACE_2)))
            .child(pill.measure_container())
            .children(pill_element)
            .children(segments)
    }
}
