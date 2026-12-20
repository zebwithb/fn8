//! The select (`.select`): a button with the current value that opens a menu of the values;
//! and the list tabs of the library (`.list-tabs`).

use std::rc::Rc;

use gpui::{
    App, Div, ElementId, FocusHandle, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, Role, SharedString, Stateful, StatefulInteractiveElement as _,
    Styled as _, Window, div, prelude::FluentBuilder as _, px,
};

use super::menu::{
    Closer, Menu, MenuItem, MenuState, OnActive, below, first_active, open_menu, opener_area,
    opener_place, toggle_menu,
};
use super::{Icon, Look, StyleExt as _, child_id, data, focus_ring, key, text, use_focus};
use crate::icons::IconName;
use crate::theme::{font, size, theme};

/// The button of a select (`.select`): the value `label` as data and the arrow down, the key
/// context `CONTROL`. A click opens or closes the menu of `closer`, Up and Down open it on the
/// item `first`. A [`Select`] and a [`super::MenuButton::select`] draw it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn select_button(
    id: &ElementId,
    aria: SharedString,
    label: SharedString,
    open: bool,
    disabled: bool,
    look: Look,
    focus: &FocusHandle,
    tab_stop: bool,
    closer: &Closer,
    first: usize,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let c = theme(cx).colors;
    let ring = focus_ring(focus, size::LINE, look, window, cx);
    let (border, fg) = if disabled {
        (c.stroke, c.text_disabled)
    } else {
        (c.stroke_control, c.text)
    };
    let click_closer = closer.clone();
    let key_state = closer.state.clone();
    let key_focus = closer.menu_focus.clone();
    let selector = id.to_string();
    div()
        .id(child_id(id, "button"))
        .debug_selector(|| selector)
        .role(Role::ComboBox)
        .aria_label(aria)
        .aria_value(label.clone())
        .aria_expanded(open)
        .relative()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(size::SPACE_2))
        .min_w(px(88.0))
        .h(px(size::CONTROL_HEIGHT))
        .px(px(size::SPACE_2))
        .border(px(size::LINE))
        .border_color(border)
        .bg(c.control)
        .text_color(fg)
        .type_style(font::BODY)
        .whitespace_nowrap()
        .when(!disabled, |el| {
            el.key_context(super::CONTROL)
                .track_focus(&focus.clone().tab_stop(tab_stop))
                .cursor_pointer()
                .hover(|s| s.border_color(c.text))
                .on_click(move |_, window, cx| {
                    toggle_menu(&click_closer, first, window, cx);
                })
                .on_key_down(move |event, window, cx| {
                    if matches!(key(event), Some("up" | "down")) {
                        cx.stop_propagation();
                        open_menu(&key_state, &key_focus, first, window, cx);
                    }
                })
        })
        .child(data(child_id(id, "value"), label))
        .child(Icon::new(IconName::Down, fg))
        .children(ring)
}

/// A change callback.
type OnChange<T> = Rc<dyn Fn(&T, &mut Window, &mut App)>;

/// A select: a button with the label of `value` that opens a menu of the options. A click or
/// Up or Down opens the menu.
#[derive(IntoElement)]
pub struct Select<T: Clone + PartialEq + 'static> {
    id: ElementId,
    aria: SharedString,
    options: Vec<(T, SharedString)>,
    value: T,
    disabled: bool,
    end: bool,
    list: bool,
    on_change: Option<OnChange<T>>,
    on_preview: Option<OnChange<Option<T>>>,
    look: Look,
    force_open: bool,
    focus: Option<FocusHandle>,
}

impl<T: Clone + PartialEq + 'static> Select<T> {
    /// A select of `options` (value, label) with the current `value` and the name `aria`.
    pub fn new(
        id: impl Into<ElementId>,
        aria: impl Into<SharedString>,
        options: Vec<(T, SharedString)>,
        value: T,
    ) -> Self {
        Self {
            id: id.into(),
            aria: aria.into(),
            options,
            value,
            disabled: false,
            end: false,
            list: false,
            on_change: None,
            on_preview: None,
            look: Look::Rest,
            force_open: false,
            focus: None,
        }
    }

    /// Use `focus` as the focus handle of the button: the screen focuses the select from code
    /// (`GameSettings.svelte` gives the focus to `Length` when the panel of a game opens). The
    /// menu gives the focus back to it when it closes.
    pub fn with_focus(mut self, focus: FocusHandle) -> Self {
        self.focus = Some(focus);
        self
    }

    /// A disabled select opens no menu and takes no focus.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// The menu lines up with the right edge of the button.
    pub fn end(mut self) -> Self {
        self.end = true;
        self
    }

    /// A long list that scrolls; a letter goes to an item.
    pub fn list(mut self) -> Self {
        self.list = true;
        self
    }

    /// A state of the gallery (the focus ring) with no key.
    pub fn look(mut self, look: Look) -> Self {
        self.look = look;
        self
    }

    /// A picture of the gallery: the menu shows open with no click, once; a close keeps it
    /// closed.
    pub fn open(mut self) -> Self {
        self.force_open = true;
        self
    }

    /// The value that the user chose.
    pub fn on_change(mut self, f: impl Fn(&T, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    /// The value under the pointer or the keyboard focus while the menu is open, and `None`
    /// when it closes (a preview).
    pub fn on_preview(mut self, f: impl Fn(&Option<T>, &mut Window, &mut App) + 'static) -> Self {
        self.on_preview = Some(Rc::new(f));
        self
    }
}

impl<T: Clone + PartialEq + 'static> RenderOnce for Select<T> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(child_id(&self.id, "menu-state"), cx, |_, _| {
            MenuState::default()
        });
        let focus = match self.focus.clone() {
            Some(focus) => focus,
            None => use_focus(&child_id(&self.id, "button"), window, cx),
        };
        let menu_focus = use_focus(&child_id(&self.id, "menu"), window, cx);
        let label = self
            .options
            .iter()
            .find(|(value, _)| *value == self.value)
            .map(|(_, label)| label.clone())
            .unwrap_or_default();
        let items: Vec<Option<MenuItem>> = self
            .options
            .iter()
            .map(|(value, label)| {
                let checked = *value == self.value;
                let value = value.clone();
                let on_change = self.on_change.clone();
                Some(
                    MenuItem::new(label.clone(), move |window, cx| {
                        if let Some(on_change) = on_change.as_ref() {
                            on_change(&value, window, cx);
                        }
                    })
                    .checked(checked),
                )
            })
            .collect();
        let first = first_active(&items);
        if self.force_open && !state.read(cx).forced {
            // A picture: the menu shows as after a click, on the checked item, once.
            state.update(cx, |state, _| {
                state.forced = true;
                state.open = true;
                state.active = first;
                state.scroll.scroll_to_item(first);
            });
        }
        let open = state.read(cx).open && !self.disabled;
        let shown = open || (!self.disabled && state.read(cx).closing(cx));
        let values: Rc<Vec<T>> = Rc::new(self.options.iter().map(|(v, _)| v.clone()).collect());
        let on_active = self.on_preview.clone().map(|preview| {
            let values = Rc::clone(&values);
            Rc::new(
                move |index: Option<usize>, window: &mut Window, cx: &mut App| {
                    let value = index.and_then(|index| values.get(index).cloned());
                    preview(&value, window, cx);
                },
            ) as OnActive
        });
        let mut closer = Closer::new(state.clone(), menu_focus.clone(), focus.clone());
        closer.on_active = on_active;
        let opener_bounds = opener_place(&state, shown, window, cx);
        let menu = shown.then(|| {
            Menu::new(
                child_id(&self.id, "menu"),
                self.aria.clone(),
                items,
                closer.clone(),
            )
            .list(self.list)
        });
        let button = select_button(
            &self.id,
            self.aria.clone(),
            label,
            open,
            self.disabled,
            self.look,
            &focus,
            true,
            &closer,
            first,
            window,
            cx,
        );
        opener_area(div().id(self.id.clone()), &state, cx)
            .relative()
            .flex_none()
            .child(button)
            .children(menu.map(|menu| below(opener_bounds, self.end, menu)))
    }
}

/// The tabs of the lists of the library (`Clips`, `Highlights`), each with its count. One
/// Tab stop: Left and Right change the tab.
#[derive(IntoElement)]
pub struct ListTabs<T: Clone + PartialEq + 'static> {
    id: ElementId,
    tabs: Vec<(T, SharedString, SharedString)>,
    value: T,
    on_select: Option<OnChange<T>>,
    look: Look,
}

impl<T: Clone + PartialEq + 'static> ListTabs<T> {
    /// The tabs (value, name, count) with the selected `value`.
    pub fn new(
        id: impl Into<ElementId>,
        tabs: Vec<(T, SharedString, SharedString)>,
        value: T,
    ) -> Self {
        Self {
            id: id.into(),
            tabs,
            value,
            on_select: None,
            look: Look::Rest,
        }
    }

    /// A state of the gallery (the focus ring on the selected tab) with no key.
    pub fn look(mut self, look: Look) -> Self {
        self.look = look;
        self
    }

    /// The tab that the user selected.
    pub fn on_select(mut self, f: impl Fn(&T, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }
}

impl<T: Clone + PartialEq + 'static> RenderOnce for ListTabs<T> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = theme(cx).colors;
        let count = self.tabs.len();
        if count == 0 {
            return div().id(self.id.clone());
        }
        let selected = self
            .tabs
            .iter()
            .position(|(value, _, _)| *value == self.value)
            .unwrap_or(0);
        let values: Rc<Vec<T>> = Rc::new(self.tabs.iter().map(|(v, _, _)| v.clone()).collect());
        let focuses: Rc<Vec<_>> = Rc::new(
            (0..count)
                .map(|index| use_focus(&child_id(&self.id, format!("tab-{index}")), window, cx))
                .collect(),
        );
        let tabs = self
            .tabs
            .into_iter()
            .enumerate()
            .map(|(index, (_, name, number))| {
                let id = child_id(&self.id, format!("tab-{index}"));
                let is_selected = index == selected;
                let focus = focuses[index].clone();
                let look = if is_selected { self.look } else { Look::Rest };
                let ring = focus_ring(&focus, 0.0, look, window, cx);
                let on_select = self.on_select.clone();
                let arrows = self.on_select.clone();
                let values = Rc::clone(&values);
                let click_values = Rc::clone(&values);
                let focuses = Rc::clone(&focuses);
                div()
                    .id(id.clone())
                    .debug_selector(|| id.to_string())
                    .role(Role::Tab)
                    .aria_label(name.clone())
                    .aria_selected(is_selected)
                    .key_context(super::CONTROL)
                    .track_focus(&focus.tab_stop(is_selected))
                    .relative()
                    .flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap(px(size::SPACE_2))
                    .min_w_0()
                    .px(px(size::SPACE_1))
                    .when(index > 0, |el| el.border_l(px(size::LINE)))
                    .border_color(c.stroke)
                    .when(!is_selected, |el| {
                        el.text_color(c.text_secondary)
                            .hover(|s| s.bg(c.surface_hover).text_color(c.text))
                    })
                    .when(is_selected, |el| {
                        el.text_color(c.text).font_weight(FontWeight::BOLD)
                    })
                    .type_style(font::BODY)
                    .whitespace_nowrap()
                    .cursor_pointer()
                    .on_click(move |_, window, cx| {
                        if let Some(on_select) = on_select.as_ref() {
                            on_select(&click_values[index], window, cx);
                        }
                    })
                    .on_key_down(move |event, window, cx| {
                        let step: isize = match key(event) {
                            Some("right") => 1,
                            Some("left") => -1,
                            _ => return,
                        };
                        cx.stop_propagation();
                        let next = (index as isize + step).rem_euclid(count as isize) as usize;
                        if let Some(on_select) = arrows.as_ref() {
                            on_select(&values[next], window, cx);
                        }
                        window.focus(&focuses[next], cx);
                    })
                    .child(text(child_id(&id, "name"), name))
                    .child(
                        div()
                            .text_color(c.text_tertiary)
                            .type_style(font::CAPTION)
                            .child(data(child_id(&id, "count"), number)),
                    )
                    .child(
                        // The line under the selected tab, in the text color.
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .bottom_0()
                            .h(px(size::LINE_STRONG))
                            .when(is_selected, |el| el.bg(c.text)),
                    )
                    .children(ring)
            });
        div()
            .id(self.id.clone())
            .role(Role::TabList)
            .aria_label("Lists")
            .flex()
            .flex_none()
            .w_full()
            .h(px(size::TOOLBAR_HEIGHT))
            .border_b(px(size::LINE))
            .border_color(c.stroke)
            .children(tabs)
    }
}
