//! The menu (`.menu`) that a button opens: the `...` menu ([`MenuButton`]) and the list of a
//! [`super::Select`]. The item with the focus is inverse. Up and Down move, Home and End jump,
//! Enter and Space choose, Esc and Tab close, a click outside closes. A long list (`list`)
//! scrolls, and a letter goes to the next item that starts with it.

use std::rc::Rc;

use gpui::{
    Anchor, App, Div, ElementId, Entity, FocusHandle, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, RenderOnce, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Toggled, Window, anchored, deferred, div,
    prelude::FluentBuilder as _, px,
};

use super::button::OnClick;
use super::{Icon, IconButton, StyleExt as _, child_id, data, key, text, use_focus};
use crate::icons::IconName;
use crate::theme::{font, size, theme};

/// The highest list before it scrolls (`.menu--list`).
const LIST_MAX_HEIGHT: f32 = 320.0;

/// An action of a menu item.
pub(crate) type Run = Rc<dyn Fn(&mut Window, &mut App)>;
/// Called with the item that gets the pointer or the focus, and with `None` on close.
pub(crate) type OnActive = Rc<dyn Fn(Option<usize>, &mut Window, &mut App)>;

/// One item of a [`Menu`].
#[derive(Clone)]
pub struct MenuItem {
    /// The word of the item.
    pub label: SharedString,
    /// A key hint at the right, for example `Ctrl+C`.
    pub hint: Option<SharedString>,
    /// A check mark at the right: the current value of a select. `None`: no radio item.
    pub checked: Option<bool>,
    /// Data: the label is data, and this detail follows it in the hint color.
    pub detail: Option<SharedString>,
    /// The user cannot select the item: gray, skipped by the keys.
    pub disabled: bool,
    /// The action of the item. The menu closes first.
    pub run: Run,
}

impl MenuItem {
    /// An item `label` with the action `run`.
    pub fn new(
        label: impl Into<SharedString>,
        run: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            label: label.into(),
            hint: None,
            checked: None,
            detail: None,
            disabled: false,
            run: Rc::new(run),
        }
    }

    /// A key hint at the right.
    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// A radio item: a check mark when `checked`.
    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = Some(checked);
        self
    }

    /// The label is data with `detail` after it.
    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// The item cannot be selected.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// The open state of a menu: whether it shows, and the item with the focus.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct MenuState {
    pub(crate) open: bool,
    pub(crate) active: usize,
    /// The current press started on the opener of the open menu.
    pub(crate) opener_down: bool,
}

/// The indexes of the items that the keys reach: no separator, no disabled item.
fn reachable(items: &[Option<MenuItem>]) -> Vec<usize> {
    items
        .iter()
        .enumerate()
        .filter_map(|(index, item)| item.as_ref().filter(|item| !item.disabled).map(|_| index))
        .collect()
}

/// The item that has the focus when the menu opens: the checked one, else the first one.
pub(crate) fn first_active(items: &[Option<MenuItem>]) -> usize {
    items
        .iter()
        .position(|item| item.as_ref().is_some_and(|item| item.checked == Some(true)))
        .or_else(|| reachable(items).first().copied())
        .unwrap_or(0)
}

/// Open the menu of `state`: the focus goes to the menu.
pub(crate) fn open_menu(
    state: &Entity<MenuState>,
    menu_focus: &FocusHandle,
    active: usize,
    window: &mut Window,
    cx: &mut App,
) {
    state.update(cx, |state, cx| {
        state.open = true;
        state.active = active;
        state.opener_down = false;
        cx.notify();
    });
    window.focus(menu_focus, cx);
}

/// A click on the opener of a menu: it opens the menu, or closes an open one.
pub(crate) fn toggle_menu(
    state: &Entity<MenuState>,
    menu_focus: &FocusHandle,
    active: usize,
    window: &mut Window,
    cx: &mut App,
) {
    if state.read(cx).open {
        state.update(cx, |state, cx| {
            state.open = false;
            state.opener_down = false;
            cx.notify();
        });
    } else {
        open_menu(state, menu_focus, active, window, cx);
    }
}

/// The area of an opener: a press on it does not count as a press outside the open menu,
/// so the click of the opener can close the menu.
pub(crate) fn opener_area(
    area: gpui::Stateful<Div>,
    state: &Entity<MenuState>,
) -> gpui::Stateful<Div> {
    let state = state.clone();
    area.capture_any_mouse_down(move |_, _, cx| {
        state.update(cx, |state, _| state.opener_down = state.open);
    })
}

/// A menu. It is drawn by its opener ([`super::Select`], [`MenuButton`]) while it is open.
#[derive(IntoElement)]
pub struct Menu {
    id: ElementId,
    aria: SharedString,
    items: Vec<Option<MenuItem>>,
    list: bool,
    state: Entity<MenuState>,
    focus: FocusHandle,
    opener: FocusHandle,
    on_active: Option<OnActive>,
}

impl Menu {
    pub(crate) fn new(
        id: ElementId,
        aria: SharedString,
        items: Vec<Option<MenuItem>>,
        state: Entity<MenuState>,
        focus: FocusHandle,
        opener: FocusHandle,
    ) -> Self {
        Self {
            id,
            aria,
            items,
            list: false,
            state,
            focus,
            opener,
            on_active: None,
        }
    }

    /// A long list that scrolls; a letter goes to an item.
    pub(crate) fn list(mut self, list: bool) -> Self {
        self.list = list;
        self
    }

    /// Called with the item that gets the pointer or the focus, and with `None` on close.
    pub(crate) fn on_active(mut self, f: Option<OnActive>) -> Self {
        self.on_active = f;
        self
    }
}

/// Close the menu of `state` and give the focus back to its opener.
fn close(
    state: &Entity<MenuState>,
    opener: &FocusHandle,
    on_active: Option<&OnActive>,
    window: &mut Window,
    cx: &mut App,
) {
    state.update(cx, |state, cx| {
        state.open = false;
        cx.notify();
    });
    if let Some(on_active) = on_active {
        on_active(None, window, cx);
    }
    window.focus(opener, cx);
}

impl RenderOnce for Menu {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = theme(cx).colors;
        let active = self.state.read(cx).active;
        let items = Rc::new(self.items);
        let reach = reachable(&items);
        let rows = items.iter().enumerate().map(|(index, item)| {
            let Some(item) = item else {
                return div()
                    .id(child_id(&self.id, format!("separator-{index}")))
                    .role(Role::Splitter)
                    .h(px(size::LINE))
                    .my(px(size::SPACE_1))
                    .bg(c.stroke)
                    .into_any_element();
            };
            let id = child_id(&self.id, format!("item-{index}"));
            let is_active = index == active && !item.disabled;
            let fg = if item.disabled {
                c.text_disabled
            } else if is_active {
                c.on_inv
            } else {
                c.text
            };
            let hint_fg = if item.disabled {
                c.text_disabled
            } else if is_active {
                c.on_inv
            } else {
                c.text_tertiary
            };
            let state = self.state.clone();
            let hover_state = self.state.clone();
            let opener = self.opener.clone();
            let run = item.run.clone();
            let on_active = self.on_active.clone();
            let hover_active = self.on_active.clone();
            let disabled = item.disabled;
            div()
                .id(id.clone())
                .debug_selector(|| id.to_string())
                .role(if item.checked.is_some() {
                    Role::MenuItemRadio
                } else {
                    Role::MenuItem
                })
                .aria_label(item.label.clone())
                .when_some(item.checked, |el, checked| {
                    el.aria_toggled(if checked {
                        Toggled::True
                    } else {
                        Toggled::False
                    })
                })
                .flex()
                .flex_none()
                .items_center()
                .justify_between()
                .gap(px(size::SPACE_6))
                .h(px(size::CONTROL_HEIGHT))
                .px(px(size::SPACE_3))
                .whitespace_nowrap()
                .text_color(fg)
                .when(is_active, |el| el.bg(c.inv))
                .when(item.checked == Some(true), |el| {
                    el.font_weight(FontWeight::BOLD)
                })
                .when(!disabled, |el| {
                    el.cursor_pointer()
                        .on_hover(move |hovered, window, cx| {
                            if *hovered {
                                hover_state.update(cx, |state, cx| {
                                    state.active = index;
                                    cx.notify();
                                });
                                if let Some(on_active) = hover_active.as_ref() {
                                    on_active(Some(index), window, cx);
                                }
                            }
                        })
                        .on_click(move |_, window, cx| {
                            close(&state, &opener, on_active.as_ref(), window, cx);
                            run(window, cx);
                        })
                })
                .map(|el| match &item.detail {
                    Some(detail) => el
                        .child(data(child_id(&id, "label"), item.label.clone()))
                        .child(
                            div()
                                .text_color(hint_fg)
                                .type_style(font::CAPTION)
                                .child(data(child_id(&id, "detail"), detail.clone())),
                        ),
                    None => el
                        .child(text(child_id(&id, "label"), item.label.clone()))
                        .when(item.checked == Some(true), |el| {
                            el.child(Icon::new(IconName::Check, fg))
                        })
                        .when(item.checked != Some(true), |el| {
                            el.when_some(item.hint.clone(), |el, hint| {
                                el.child(
                                    div()
                                        .text_color(hint_fg)
                                        .type_style(font::CAPTION)
                                        .child(text(child_id(&id, "hint"), hint)),
                                )
                            })
                        }),
                })
                .into_any_element()
        });
        let key_state = self.state.clone();
        let key_items = Rc::clone(&items);
        let key_opener = self.opener.clone();
        let key_active = self.on_active.clone();
        let out_state = self.state.clone();
        let list = self.list;
        div()
            .id(self.id.clone())
            .role(Role::Menu)
            .aria_label(self.aria)
            .track_focus(&self.focus)
            .occlude()
            .flex()
            .flex_col()
            .min_w(px(168.0))
            .py(px(size::SPACE_1))
            .border(px(size::LINE))
            .border_color(c.stroke_control)
            .bg(c.surface_raised)
            .text_color(c.text)
            .font_family(theme(cx).font.clone())
            .type_style(font::BODY)
            .when(list, |el| el.max_h(px(LIST_MAX_HEIGHT)).overflow_y_scroll())
            .on_mouse_down_out(move |_, _, cx| {
                out_state.update(cx, |state, cx| {
                    if state.opener_down {
                        // The press is on the opener: its click closes the menu.
                        state.opener_down = false;
                    } else {
                        state.open = false;
                        cx.notify();
                    }
                });
            })
            .on_key_down(move |event, window, cx| {
                let Some(pressed) = key(event) else {
                    return;
                };
                let at = reach.iter().position(|&i| i == active).unwrap_or(0);
                let count = reach.len().max(1);
                let next = match pressed {
                    "down" => reach.get((at + 1) % count).copied(),
                    "up" => reach.get((at + count - 1) % count).copied(),
                    "home" => reach.first().copied(),
                    "end" => reach.last().copied(),
                    "enter" | "space" => {
                        cx.stop_propagation();
                        if let Some(Some(item)) = key_items.get(active)
                            && !item.disabled
                        {
                            let run = item.run.clone();
                            close(&key_state, &key_opener, key_active.as_ref(), window, cx);
                            run(window, cx);
                        }
                        return;
                    }
                    "escape" | "tab" => {
                        cx.stop_propagation();
                        close(&key_state, &key_opener, key_active.as_ref(), window, cx);
                        return;
                    }
                    letter if list && letter.chars().count() == 1 => {
                        let letter = letter.to_lowercase();
                        reach[at + 1..]
                            .iter()
                            .chain(&reach[..=at.min(reach.len().saturating_sub(1))])
                            .copied()
                            .find(|&i| {
                                key_items[i].as_ref().is_some_and(|item| {
                                    item.label.to_lowercase().starts_with(&letter)
                                })
                            })
                    }
                    _ => return,
                };
                cx.stop_propagation();
                if let Some(next) = next {
                    key_state.update(cx, |state, cx| {
                        state.active = next;
                        cx.notify();
                    });
                    if let Some(on_active) = key_active.as_ref() {
                        on_active(Some(next), window, cx);
                    }
                }
            })
            .children(rows)
    }
}

/// The popup place of a menu below its opener of `height` px: at the left edge of the opener,
/// or at its right edge with `end`. The menu flips when it would leave the window.
pub(crate) fn below(height: f32, end: bool, menu: Menu) -> Div {
    let corner = if end {
        Anchor::TopRight
    } else {
        Anchor::TopLeft
    };
    div()
        .absolute()
        .top(px(height + size::SPACE_1))
        .when(end, |el| el.right_0())
        .when(!end, |el| el.left_0())
        .child(deferred(anchored().anchor(corner).snap_to_window().child(menu)).with_priority(1))
}

/// The `...` button of a card or a toolbar, with its menu.
#[derive(IntoElement)]
pub struct MenuButton {
    id: ElementId,
    aria: SharedString,
    items: Vec<Option<MenuItem>>,
    icon: IconName,
    end: bool,
    disabled: bool,
}

impl MenuButton {
    /// The button `...` with the name `aria` and its menu `items` (`None`: a separator).
    pub fn new(
        id: impl Into<ElementId>,
        aria: impl Into<SharedString>,
        items: Vec<Option<MenuItem>>,
    ) -> Self {
        Self {
            id: id.into(),
            aria: aria.into(),
            items,
            icon: IconName::More,
            end: false,
            disabled: false,
        }
    }

    /// The menu lines up with the right edge of the button.
    pub fn end(mut self) -> Self {
        self.end = true;
        self
    }

    /// A disabled button opens no menu.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl RenderOnce for MenuButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(child_id(&self.id, "menu-state"), cx, |_, _| {
            MenuState::default()
        });
        let button_id = child_id(&self.id, "button");
        let opener = use_focus(&button_id, window, cx);
        let menu_focus = use_focus(&child_id(&self.id, "menu"), window, cx);
        let open = state.read(cx).open;
        let first = first_active(&self.items);
        let click_state = state.clone();
        let click_focus = menu_focus.clone();
        let on_click: OnClick = Rc::new(move |_, window, cx| {
            toggle_menu(&click_state, &click_focus, first, window, cx);
        });
        let menu = open.then(|| {
            Menu::new(
                child_id(&self.id, "menu"),
                self.aria.clone(),
                self.items,
                state.clone(),
                menu_focus.clone(),
                opener.clone(),
            )
        });
        opener_area(div().id(self.id.clone()), &state)
            .relative()
            .flex_none()
            .child(
                IconButton::new(button_id, self.icon, self.aria.clone())
                    .with_focus(opener)
                    .expanded(open)
                    .disabled(self.disabled)
                    .on_click(move |event, window, cx| on_click(event, window, cx)),
            )
            .children(menu.map(|menu| below(size::CONTROL_HEIGHT, self.end, menu)))
    }
}
