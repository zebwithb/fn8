//! The menu (`.menu`) that a button opens: the `...` menu ([`MenuButton`]) and the list of a
//! [`super::Select`]. The item with the focus is inverse. Up and Down move, Home and End jump,
//! Enter and Space choose, Esc and Tab close, a press outside closes. A long list (`list`)
//! scrolls in 264 px with the square scroll bar, keeps the active item in view, and a letter
//! goes to the next item that starts with it.
//!
//! The menu has the key context [`super::KEY_CAPTURE`]: each key reaches it before the keys of
//! the shell. Each close gives the focus back to the opener (unless a press outside put the
//! focus on another control) and ends a preview (`on_active(None)`). The menu opens below its
//! opener, or above it when the window has no room below, with the shutter of
//! `design/v2/spec.md` section 23.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

use fn8_view::motion::MotionToken;
use gpui::{
    Anchor, AnchoredPositionMode, AnimationExt as _, App, AppContext as _, Bounds, Div, ElementId,
    Entity, EntityId, FocusHandle, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, RenderOnce, Role, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Toggled, Window, anchored, canvas,
    deferred, div, point, prelude::FluentBuilder as _, px,
};

use super::button::OnClick;
use super::motion::{animation, motion_on, running};
use super::{
    Icon, IconButton, KEY_CAPTURE, ScrollArea, StyleExt as _, child_id, data, key, text, use_focus,
};
use crate::icons::IconName;
use crate::theme::{font, size, theme};

/// The narrowest menu (`.menu`: `min-width: 168px`).
pub(crate) const MENU_MIN_WIDTH: f32 = 168.0;
/// The widest menu: a menu is as wide as its longest item up to the widest column of the
/// design (`--settings-max-width`); a longer item is cut.
pub(crate) const MENU_MAX_WIDTH: f32 = size::SETTINGS_MAX_WIDTH;
/// The highest list before it scrolls (`.menu--list`).
pub(crate) const LIST_MAX_HEIGHT: f32 = 264.0;
/// The height of a separator: the line and its margins.
const SEPARATOR: f32 = size::LINE + 2.0 * size::SPACE_1;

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
    /// A tooltip of the item, for example the whole path of a program.
    pub title: Option<SharedString>,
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
            title: None,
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

    /// A tooltip of the item (the whole path of a program of `Add game`).
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }
}

/// The open state of a menu: whether it shows, the item with the focus, and the bounds of its
/// opener.
#[derive(Clone, Default)]
pub(crate) struct MenuState {
    pub(crate) open: bool,
    pub(crate) active: usize,
    /// The current press started on the opener of the open menu.
    pub(crate) opener_down: bool,
    /// The last open or close: the shutter runs from it.
    pub(crate) changed: Option<Instant>,
    /// The bounds of the opener in the last frame: the menu opens next to them.
    pub(crate) opener: Rc<Cell<Bounds<Pixels>>>,
    /// The scroll position of a long list.
    pub(crate) scroll: ScrollHandle,
    /// The opener asked for 1 more frame because it had no bounds yet.
    pub(crate) asked: bool,
    /// A picture opened the menu by force once ([`super::Select::open`]).
    pub(crate) forced: bool,
    /// Code opened the menu ([`MenuHandle::open`]): the next frame puts the focus on the
    /// first item of the items of that frame.
    pub(crate) reset: bool,
}

impl MenuState {
    /// The menu closed a moment ago and its shutter still runs.
    pub(crate) fn closing(&self, cx: &App) -> bool {
        !self.open
            && motion_on(cx)
            && running(
                self.changed,
                MotionToken::Exit,
                cx.background_executor().now(),
            )
    }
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
    let now = cx.background_executor().now();
    state.update(cx, |state, cx| {
        state.open = true;
        state.active = active;
        state.opener_down = false;
        state.changed = Some(now);
        state.scroll.scroll_to_item(active);
        cx.notify();
    });
    window.focus(menu_focus, cx);
}

/// A close callback: `true` after an item ran, `false` after Esc, Tab, a press outside or a
/// click on the opener.
pub(crate) type OnClose = Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// The ways to the opener and the preview that a close needs.
#[derive(Clone)]
pub(crate) struct Closer {
    pub(crate) state: Entity<MenuState>,
    pub(crate) menu_focus: FocusHandle,
    pub(crate) opener: FocusHandle,
    pub(crate) on_active: Option<OnActive>,
    pub(crate) on_close: Option<OnClose>,
}

impl Closer {
    /// The ways of a menu with no preview and no close callback.
    pub(crate) fn new(
        state: Entity<MenuState>,
        menu_focus: FocusHandle,
        opener: FocusHandle,
    ) -> Self {
        Self {
            state,
            menu_focus,
            opener,
            on_active: None,
            on_close: None,
        }
    }

    /// Close the menu, end a preview, and give the focus back to the opener when the focus is
    /// still in the menu (a press outside can put it on another control). The close callback
    /// hears `false`.
    pub(crate) fn close(&self, window: &mut Window, cx: &mut App) {
        if self.shut(window, cx)
            && let Some(on_close) = self.on_close.as_ref()
        {
            on_close(false, window, cx);
        }
    }

    /// Close the menu and run the action of an item. The close callback hears `true`, unless
    /// the action opened the menu again (`Merge into` shows its own items in its place).
    pub(crate) fn run_item(&self, run: &Run, window: &mut Window, cx: &mut App) {
        self.shut(window, cx);
        run(window, cx);
        if !self.state.read(cx).open
            && let Some(on_close) = self.on_close.as_ref()
        {
            on_close(true, window, cx);
        }
    }

    /// Close the menu with no callback: `false` when it was closed.
    fn shut(&self, window: &mut Window, cx: &mut App) -> bool {
        if !self.state.read(cx).open {
            return false;
        }
        let now = cx.background_executor().now();
        self.state.update(cx, |state, cx| {
            state.open = false;
            state.opener_down = false;
            state.changed = Some(now);
            cx.notify();
        });
        if let Some(on_active) = self.on_active.as_ref() {
            on_active(None, window, cx);
        }
        if window.focused(cx).is_none() || self.menu_focus.contains_focused(window, cx) {
            window.focus(&self.opener, cx);
        }
        true
    }
}

/// A click on the opener of a menu: it opens the menu, or closes an open one.
pub(crate) fn toggle_menu(closer: &Closer, active: usize, window: &mut Window, cx: &mut App) {
    if closer.state.read(cx).open {
        closer.close(window, cx);
    } else {
        open_menu(&closer.state, &closer.menu_focus, active, window, cx);
    }
}

/// The bounds of the opener for the place of its menu. Before the first measure (a menu that
/// shows open in its first frame), the opener asks once for 1 more frame: the measure of this
/// frame then places it.
pub(crate) fn opener_place(
    state: &Entity<MenuState>,
    shown: bool,
    window: &Window,
    cx: &mut App,
) -> Bounds<Pixels> {
    let (bounds, asked) = {
        let state = state.read(cx);
        (state.opener.get(), state.asked)
    };
    if shown && bounds.size.width <= px(0.0) && !asked {
        state.update(cx, |state, _| state.asked = true);
        let view = window.current_view();
        cx.defer(move |cx| cx.notify(view));
    }
    bounds
}

/// The area of an opener: a press on it does not count as a press outside the open menu,
/// so the click of the opener can close the menu. It keeps the bounds of the opener.
pub(crate) fn opener_area(
    area: gpui::Stateful<Div>,
    state: &Entity<MenuState>,
    cx: &App,
) -> gpui::Stateful<Div> {
    let down = state.clone();
    let bounds = Rc::clone(&state.read(cx).opener);
    area.capture_any_mouse_down(move |_, _, cx| {
        down.update(cx, |state, _| state.opener_down = state.open);
    })
    .child(
        canvas(move |area, _, _| bounds.set(area), |_, _, _, _| {})
            .absolute()
            .size_full(),
    )
}

/// The height of the menu body of `items`: the rows, the padding and the border.
fn body_height(items: &[Option<MenuItem>], list: bool) -> f32 {
    let rows: f32 = items
        .iter()
        .map(|item| {
            if item.is_some() {
                size::CONTROL_HEIGHT
            } else {
                SEPARATOR
            }
        })
        .sum();
    let rows = if list {
        rows.min(LIST_MAX_HEIGHT)
    } else {
        rows
    };
    rows + 2.0 * size::SPACE_1 + 2.0 * size::LINE
}

/// A menu. It is drawn by its opener ([`super::Select`], [`MenuButton`]) while it is open, and
/// for the time of its shutter after it closed.
#[derive(IntoElement)]
pub struct Menu {
    id: ElementId,
    aria: SharedString,
    items: Vec<Option<MenuItem>>,
    list: bool,
    closer: Closer,
}

impl Menu {
    pub(crate) fn new(
        id: ElementId,
        aria: SharedString,
        items: Vec<Option<MenuItem>>,
        closer: Closer,
    ) -> Self {
        Self {
            id,
            aria,
            items,
            list: false,
            closer,
        }
    }

    /// A long list that scrolls; a letter goes to an item.
    pub(crate) fn list(mut self, list: bool) -> Self {
        self.list = list;
        self
    }
}

impl RenderOnce for Menu {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = theme(cx).colors;
        let state = self.closer.state.read(cx).clone();
        let closing = !state.open;
        let active = state.active;
        let height = body_height(&self.items, self.list);
        let items = Rc::new(self.items);
        let reach = reachable(&items);
        let rows: Vec<_> = items
            .iter()
            .enumerate()
            .map(|(index, item)| {
                let Some(item) = item else {
                    return div()
                        .id(child_id(&self.id, format!("separator-{index}")))
                        .flex_none()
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
                let closer = self.closer.clone();
                let hover_state = self.closer.state.clone();
                let hover_active = self.closer.on_active.clone();
                let run = item.run.clone();
                let disabled = item.disabled;
                div()
                    .id(id.clone())
                    .debug_selector(|| id.to_string())
                    .when(!closing, |el| {
                        el.role(if item.checked.is_some() {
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
                        .when(is_active, |el| el.aria_active_descendant())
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
                    .when(!disabled && !closing, |el| {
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
                                closer.run_item(&run, window, cx);
                            })
                    })
                    .when_some(item.title.clone().filter(|_| !closing), |el, title| {
                        el.tooltip(move |_, cx| super::tip_view(title.clone(), cx))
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
            })
            .collect();
        let key_state = self.closer.state.clone();
        let key_items = Rc::clone(&items);
        let key_closer = self.closer.clone();
        let out_closer = self.closer.clone();
        let list = self.list;
        let scroll = state.scroll.clone();
        let body = div()
            .id(self.id.clone())
            .when(!closing, |el| {
                el.role(Role::Menu)
                    .aria_label(self.aria.clone())
                    .key_context(KEY_CAPTURE)
                    .track_focus(&self.closer.menu_focus)
                    .on_mouse_down_out(move |_, window, cx| {
                        let opener_down = out_closer.state.read(cx).opener_down;
                        if opener_down {
                            // The press is on the opener: its click closes the menu.
                            out_closer
                                .state
                                .update(cx, |state, _| state.opener_down = false);
                        } else {
                            out_closer.close(window, cx);
                        }
                    })
                    .on_key_down(move |event, window, cx| {
                        let Some(pressed) = key(event) else {
                            return;
                        };
                        cx.stop_propagation();
                        let next = match pressed {
                            "escape" | "tab" => {
                                key_closer.close(window, cx);
                                return;
                            }
                            _ if reach.is_empty() => return,
                            "enter" | "space" => {
                                if let Some(Some(item)) = key_items.get(active)
                                    && !item.disabled
                                {
                                    let run = item.run.clone();
                                    key_closer.run_item(&run, window, cx);
                                }
                                return;
                            }
                            moving => {
                                let at = reach.iter().position(|&i| i == active).unwrap_or(0);
                                let count = reach.len();
                                match moving {
                                    "down" => reach[(at + 1) % count],
                                    "up" => reach[(at + count - 1) % count],
                                    "home" => reach[0],
                                    "end" => reach[count - 1],
                                    letter if list && letter.chars().count() == 1 => {
                                        let letter = letter.to_lowercase();
                                        let found = reach[at + 1..]
                                            .iter()
                                            .chain(&reach[..=at])
                                            .copied()
                                            .find(|&i| {
                                                key_items[i].as_ref().is_some_and(|item| {
                                                    item.label.to_lowercase().starts_with(&letter)
                                                })
                                            });
                                        match found {
                                            Some(found) => found,
                                            None => return,
                                        }
                                    }
                                    _ => return,
                                }
                            }
                        };
                        key_state.update(cx, |state, cx| {
                            state.active = next;
                            state.scroll.scroll_to_item(next);
                            cx.notify();
                        });
                        if let Some(on_active) = key_closer.on_active.as_ref() {
                            on_active(Some(next), window, cx);
                        }
                    })
            })
            .occlude()
            .flex()
            .flex_col()
            .min_w(px(MENU_MIN_WIDTH))
            .max_w(px(MENU_MAX_WIDTH))
            .py(px(size::SPACE_1))
            .border(px(size::LINE))
            .border_color(c.stroke_control)
            .bg(c.surface_raised)
            .text_color(c.text)
            .font_family(theme(cx).font.clone())
            .type_style(font::BODY)
            .map(|el| {
                if list {
                    el.h(px(height)).child(
                        ScrollArea::new(child_id(&self.id, "list"))
                            .track(&scroll)
                            .fit_width()
                            .children(rows),
                    )
                } else {
                    el.children(rows)
                }
            });
        if !motion_on(cx) {
            return body.into_any_element();
        }
        // The shutter: the menu shows from its top edge down (and back up as it closes). An
        // open menu keeps the same element path after its shutter ended (a finished animation
        // asks for no frame), so a press during the shutter and its release after it is 1
        // click.
        div()
            .h(px(height))
            .child(div().overflow_hidden().child(body).with_animation(
                child_id(&self.id, if closing { "shutter-out" } else { "shutter-in" }),
                animation(
                    if closing {
                        MotionToken::Exit
                    } else {
                        MotionToken::Enter
                    },
                    closing,
                ),
                move |el, t| {
                    let shown = if closing { 1.0 - t } else { t };
                    el.h(px(height * shown)).opacity(shown)
                },
            ))
            .into_any_element()
    }
}

/// The popup place of a menu next to its opener of `opener` bounds: below it, at its left
/// edge, or at its right edge with `end`; above it when the window has no room below.
///
/// The place comes from the layout of the opener area in the same frame (`Menu.svelte` puts
/// the menu in the box of its opener): when the opener moves (the page scrolls), the menu
/// moves in that frame. Only the size of the opener comes from the frame before.
pub(crate) fn below(opener: Bounds<Pixels>, end: bool, menu: Menu) -> impl IntoElement {
    let (corner, anchor) = if end {
        (Anchor::BottomRight, Anchor::TopRight)
    } else {
        (Anchor::BottomLeft, Anchor::TopLeft)
    };
    div().absolute().top_0().left_0().size_0().child(
        deferred(
            anchored()
                .position_mode(AnchoredPositionMode::Local)
                .attach(Bounds::new(point(px(0.0), px(0.0)), opener.size), corner)
                .anchor(anchor)
                .offset(point(px(0.0), px(size::SPACE_1)))
                .child(menu),
        )
        .with_priority(1),
    )
}

/// The open state of a menu that the screen keeps ([`MenuButton::track`]): the screen opens
/// the menu from code (Shift+F10, the ContextMenu key, a right click on a row, a key such as
/// `A`), asks whether it is open, and gives the focus to its opener. Create it once, in the
/// `new` of the view.
#[derive(Clone)]
pub struct MenuHandle {
    state: Entity<MenuState>,
    opener: FocusHandle,
    menu_focus: FocusHandle,
}

impl MenuHandle {
    /// A closed menu.
    pub fn new(cx: &mut App) -> Self {
        Self {
            state: cx.new(|_| MenuState::default()),
            opener: cx.focus_handle(),
            menu_focus: cx.focus_handle(),
        }
    }

    /// Open the menu with the focus on its first item (the checked one, else the first that is
    /// not disabled) of the items of the next frame. A menu that is open opens again with the
    /// items of the next frame: an item that replaces the items (`Merge into`) calls it in its
    /// action. Call it outside a draw (a key, a click, a task).
    pub fn open(&self, window: &mut Window, cx: &mut App) {
        let now = cx.background_executor().now();
        self.state.update(cx, |state, cx| {
            state.open = true;
            state.reset = true;
            state.opener_down = false;
            state.changed = Some(now);
            cx.notify();
        });
        window.focus(&self.menu_focus, cx);
    }

    /// [`Self::open`] during a draw: the menu shows in this frame, and the focus moves to it
    /// after the frame (a focus during a draw does not hold).
    pub(crate) fn open_in_draw(&self, window: &mut Window, cx: &mut App) {
        let now = cx.background_executor().now();
        self.state.update(cx, |state, _| {
            state.open = true;
            state.reset = true;
            state.opener_down = false;
            state.changed = Some(now);
        });
        let focus = self.menu_focus.clone();
        window.defer(cx, move |window, cx| window.focus(&focus, cx));
    }

    /// Close the menu from code, with no close callback. The focus goes back to the opener
    /// when it is in the menu.
    pub fn close(&self, window: &mut Window, cx: &mut App) {
        Closer::new(
            self.state.clone(),
            self.menu_focus.clone(),
            self.opener.clone(),
        )
        .shut(window, cx);
    }

    /// The menu is open (its close motion does not count).
    pub fn is_open(&self, cx: &App) -> bool {
        self.state.read(cx).open
    }

    /// The focus handle of the opener (the `...`, the word button or the select).
    pub fn opener(&self) -> &FocusHandle {
        &self.opener
    }
}

/// The opener of a [`MenuButton`].
enum Opener {
    /// The `...` button (`.icon-btn`), or with `cell` the `...` of a card (`.thumb-cell`).
    Icon { cell: bool },
    /// A select (`.select`) that shows this value.
    Select(SharedString),
    /// A button with words (`Add game`).
    Word(Box<super::Button>),
}

/// The `...` button of a card or a toolbar, with its menu; or, with [`MenuButton::select`], a
/// button with the look of a select whose menu has separators, data with a detail and
/// disabled items (Settings > Clip > GPU, `Settings.svelte` lines 805 to 824); or, with
/// [`MenuButton::word`], a button with words (`Add game` of Settings > Games).
#[derive(IntoElement)]
pub struct MenuButton {
    id: ElementId,
    aria: SharedString,
    menu_name: Option<SharedString>,
    items: Vec<Option<MenuItem>>,
    icon: IconName,
    end: bool,
    disabled: bool,
    opener: Opener,
    handle: Option<MenuHandle>,
    on_close: Option<OnClose>,
    on_toggle: Option<OnClose>,
    open_with: Option<Run>,
    tab_stop: bool,
    quiet: bool,
    title: Option<SharedString>,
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
            menu_name: None,
            items,
            icon: IconName::More,
            end: false,
            disabled: false,
            opener: Opener::Icon { cell: false },
            handle: None,
            on_close: None,
            on_toggle: None,
            open_with: None,
            tab_stop: true,
            quiet: false,
            title: None,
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

    /// The button has the look and the keys of a select (`.select`, a combo box): `value` as
    /// data and the arrow down; Up and Down open the menu on the checked item. The items keep
    /// their check marks, details, separators and disabled state. The menu opens above the
    /// button when the window has no room below it.
    pub fn select(mut self, value: impl Into<SharedString>) -> Self {
        self.opener = Opener::Select(value.into());
        self
    }

    /// The opener is `button`, a button with words (`Add game` with its symbol, its hint and
    /// its tooltip). The menu sets its focus handle, `aria-expanded`, the pressed look while
    /// the menu is open, and its click, which opens or closes the menu; a click of the button
    /// itself is replaced. The name of the menu is the name `aria` of [`MenuButton::new`].
    pub fn word(mut self, button: super::Button) -> Self {
        self.opener = Opener::Word(Box::new(button));
        self
    }

    /// The `...` has the look of a cell on a picture (`.thumb-cell`: 22 px, the scrim fill,
    /// no frame): the `...` of a Library card.
    pub fn cell(mut self) -> Self {
        if let Opener::Icon { .. } = self.opener {
            self.opener = Opener::Icon { cell: true };
        }
        self
    }

    /// The `...` has no frame until the pointer or the focus is on it (`IconButton::quiet`):
    /// the `...` of a row of a list.
    pub fn quiet(mut self) -> Self {
        self.quiet = true;
        self
    }

    /// The tooltip of the `...` (`More (Shift+F10)`).
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// The name of the menu for a screen reader when it is not the name of the button (the
    /// menu of `More` of a speaker is `Speaker 2: Mira`, then `Merge into`).
    pub fn menu_name(mut self, name: impl Into<SharedString>) -> Self {
        self.menu_name = Some(name.into());
        self
    }

    /// The open state lives in `handle`, which the screen keeps: it opens the menu from code
    /// ([`MenuHandle::open`]) and reads [`MenuHandle::is_open`]. The items may change while
    /// the menu is open: each frame shows the items of that frame.
    pub fn track(mut self, handle: &MenuHandle) -> Self {
        self.handle = Some(handle.clone());
        self
    }

    /// Called once after each close of the menu: `true` after an item ran (unless the item
    /// opened the menu again), `false` after Esc, Tab, a press outside or a click on the
    /// opener. A close by code ([`MenuHandle::close`]) calls nothing. The focus is on the
    /// opener then (after a press outside: where the press put it).
    pub fn on_close(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_close = Some(Rc::new(f));
        self
    }

    /// A click on the closed opener calls `f` in place of opening the menu: the screen reads
    /// its items first (the programs of `Add game`) and then opens it with
    /// [`MenuHandle::open`]. A click on the open opener still closes it.
    pub fn open_with(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.open_with = Some(Rc::new(f));
        self
    }

    /// `false`: the opener takes no Tab stop (`tabindex="-1"`); its click stays.
    pub fn tab_stop(mut self, tab_stop: bool) -> Self {
        self.tab_stop = tab_stop;
        self
    }

    /// After each click on the opener: `true` when it opened the menu, `false` when it closed
    /// it ([`super::wheel::OpenMenu`]).
    pub(crate) fn on_toggle(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for MenuButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let button_id = child_id(&self.id, "button");
        let (state, opener, menu_focus) = match self.handle.as_ref() {
            Some(handle) => (
                handle.state.clone(),
                handle.opener.clone(),
                handle.menu_focus.clone(),
            ),
            None => (
                window.use_keyed_state(child_id(&self.id, "menu-state"), cx, |_, _| {
                    MenuState::default()
                }),
                use_focus(&button_id, window, cx),
                use_focus(&child_id(&self.id, "menu"), window, cx),
            ),
        };
        if self.handle.is_some() {
            // A handle of the screen is no keyed state: the view that draws the menu draws
            // again at each change of it (an open from code, a key in the menu, a close). The
            // element can track another handle in a later frame (a card that shows another
            // clip after a delete): the watch follows the handle of this frame.
            let watch = window.use_keyed_state(child_id(&self.id, "menu-watch"), cx, |_, _| {
                None::<(EntityId, Subscription)>
            });
            let of = state.entity_id();
            if watch.read(cx).as_ref().map(|(id, _)| *id) != Some(of) {
                let view = window.current_view();
                let subscription = cx.observe(&state, move |_, cx| cx.notify(view));
                watch.update(cx, |watch, _| *watch = Some((of, subscription)));
            }
        }
        let mut closer = Closer::new(state.clone(), menu_focus, opener.clone());
        closer.on_close = self.on_close.clone();
        let first = first_active(&self.items);
        // Code opened the menu, or its items changed under it: the focus goes to the first
        // item of the items of this frame.
        let count = self.items.len();
        if state.read(cx).reset || (state.read(cx).open && state.read(cx).active >= count) {
            state.update(cx, |state, _| {
                state.reset = false;
                state.active = first;
                state.scroll.scroll_to_item(first);
            });
        }
        let open = state.read(cx).open && !self.disabled;
        let shown = open || state.read(cx).closing(cx);
        let click_closer = closer.clone();
        let open_with = self.open_with.clone();
        let on_toggle = self.on_toggle.clone();
        let on_click: OnClick = Rc::new(move |_, window, cx| {
            let opening = !click_closer.state.read(cx).open;
            match open_with.as_ref() {
                Some(open_with) if opening => open_with(window, cx),
                _ => toggle_menu(&click_closer, first, window, cx),
            }
            if let Some(on_toggle) = on_toggle.as_ref() {
                on_toggle(opening, window, cx);
            }
        });
        let opener_bounds = opener_place(&state, shown, window, cx);
        let menu_name = self.menu_name.clone().unwrap_or_else(|| self.aria.clone());
        let button = match self.opener {
            Opener::Select(value) => super::select::select_button(
                &self.id,
                self.aria.clone(),
                value,
                open,
                self.disabled,
                super::Look::Rest,
                &opener,
                self.tab_stop,
                &closer,
                first,
                window,
                cx,
            )
            .into_any_element(),
            Opener::Word(button) => button
                .with_focus(opener)
                .tab_stop(self.tab_stop)
                .pressed(open)
                .expanded(open)
                .disabled(self.disabled)
                .on_click(move |event, window, cx| on_click(event, window, cx))
                .into_any_element(),
            Opener::Icon { cell } => IconButton::new(button_id, self.icon, self.aria.clone())
                .with_focus(opener)
                .tab_stop(self.tab_stop)
                .expanded(open)
                .disabled(self.disabled)
                .when(cell, IconButton::cell)
                .when(self.quiet, IconButton::quiet)
                .when_some(self.title, IconButton::title)
                .on_click(move |event, window, cx| on_click(event, window, cx))
                .into_any_element(),
        };
        let menu =
            shown.then(|| Menu::new(child_id(&self.id, "menu"), menu_name, self.items, closer));
        opener_area(div().id(self.id.clone()), &state, cx)
            .relative()
            .flex_none()
            .child(button)
            .children(menu.map(|menu| below(opener_bounds, self.end, menu)))
    }
}
