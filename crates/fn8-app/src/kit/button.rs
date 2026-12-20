//! Buttons (`.btn`, `.icon-btn`) and the symbol (`.ico`).

use std::rc::Rc;

use gpui::{
    AnyElement, AnyView, App, AppContext as _, ClickEvent, ElementId, FocusHandle,
    InteractiveElement as _, IntoElement, ParentElement as _, Pixels, RenderOnce, Rgba, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Toggled, Window, div,
    prelude::FluentBuilder as _, px, relative, svg,
};

use super::{Look, StyleExt as _, Tip, child_id, data, focus_ring, text, use_focus};

use crate::icons::IconName;
use crate::theme::{font, size, theme};

/// A click callback.
pub(crate) type OnClick = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// A symbol of the design in one color, 16 px by default.
#[derive(IntoElement)]
pub struct Icon {
    name: IconName,
    color: Rgba,
    size: f32,
}

impl Icon {
    /// The symbol `name` in `color` (a symbol takes the text color of its control).
    pub fn new(name: IconName, color: Rgba) -> Self {
        Self {
            name,
            color,
            size: size::ICON,
        }
    }

    /// The size in px: 12 in a mark or a badge.
    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }
}

impl RenderOnce for Icon {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        svg()
            .path(self.name.asset())
            .flex_none()
            .size(px(self.size))
            .text_color(self.color)
    }
}

/// The look of a [`Button`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonKind {
    /// A frame in `--stroke-control`.
    #[default]
    Default,
    /// Inverse fill: the primary action.
    Primary,
    /// No frame until hover.
    Quiet,
}

/// The height of a [`Button`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonSize {
    /// `--control-height`, 28 px.
    #[default]
    Normal,
    /// `--control-height-large`, 36 px.
    Large,
    /// 20 px with the caption type: the buttons of the status bar.
    Small,
}

/// The height of a compact button or icon button (`.card-foot .btn`, `.queue .btn`,
/// `.job .icon-btn`): 24 px in place of 28 px (or 20 px of [`ButtonSize::Small`]).
pub const COMPACT_HEIGHT: f32 = 24.0;
/// The padding of a compact button of the normal size (`.card-foot .btn`: `0 10px`).
const COMPACT_PAD: f32 = 10.0;
/// The symbol of a state button (`.save-btn .btn-state .ico`): 12 px.
const STATE_ICON: f32 = 12.0;
/// The description of a busy button for a screen reader: GPUI 0.3.0 has no `aria-busy`.
pub const BUSY_DESCRIPTION: &str = "Busy";
/// The side of a cell button on a picture (`.thumb-cell`).
const CELL_SIDE: f32 = 22.0;
/// The hover group of a cell button: its symbol turns `--on-inv` on hover.
const CELL_GROUP: &str = "icon-btn-cell";

/// A button with a word, and an optional symbol and key hint.
#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: SharedString,
    icon: Option<IconName>,
    hint: Option<SharedString>,
    kind: ButtonKind,
    size: ButtonSize,
    pressed: Option<bool>,
    disabled: bool,
    block: bool,
    title: Option<SharedString>,
    aria: Option<SharedString>,
    expanded: Option<bool>,
    extra: Vec<AnyElement>,
    look: Look,
    on_click: Option<OnClick>,
    focus: Option<FocusHandle>,
    tab_stop: bool,
    busy: bool,
    min_width: Option<Pixels>,
    state: bool,
    compact: bool,
    heading: bool,
}

impl Button {
    /// A button with the word `label`.
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            hint: None,
            kind: ButtonKind::Default,
            size: ButtonSize::Normal,
            pressed: None,
            disabled: false,
            block: false,
            title: None,
            aria: None,
            on_click: None,
            focus: None,
            tab_stop: true,
            expanded: None,
            extra: Vec::new(),
            look: Look::Rest,
            busy: false,
            min_width: None,
            state: false,
            compact: false,
            heading: false,
        }
    }

    /// A symbol before the word.
    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// A key hint after the word, for example `Q`.
    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// The look: default, primary or quiet.
    pub fn kind(mut self, kind: ButtonKind) -> Self {
        self.kind = kind;
        self
    }

    /// The height: normal, large or small.
    pub fn size(mut self, size: ButtonSize) -> Self {
        self.size = size;
        self
    }

    /// A toggle button: `aria-pressed`, and the selected look when `true`.
    pub fn pressed(mut self, pressed: bool) -> Self {
        self.pressed = Some(pressed);
        self
    }

    /// A disabled button takes no click and no focus.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// The full width of its row: the word at the left, the hint at the right.
    pub fn block(mut self) -> Self {
        self.block = true;
        self
    }

    /// The tooltip: what the button does, with its key.
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// The name for a screen reader when the word is not enough (`aria-label`).
    pub fn aria(mut self, aria: impl Into<SharedString>) -> Self {
        self.aria = Some(aria.into());
        self
    }

    /// A state of the gallery (hover, press, focus) with no pointer.
    pub fn look(mut self, look: Look) -> Self {
        self.look = look;
        self
    }

    /// Data after the word and before the hint, for example the count and the meter of the
    /// Queue button.
    pub fn extra(mut self, element: impl IntoElement) -> Self {
        self.extra.push(element.into_any_element());
        self
    }

    /// The button opens a popup or a list: `aria-expanded`.
    pub fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = Some(expanded);
        self
    }

    /// The action of a click, Enter or Space.
    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(f));
        self
    }

    /// Use `focus` as the focus handle: the screen sees the keyboard focus on the button
    /// (`Quick cut` shows its range while it has the focus) and can focus it from code.
    pub fn with_focus(mut self, focus: FocusHandle) -> Self {
        self.focus = Some(focus);
        self
    }

    /// `false`: the button takes no Tab stop (`tabindex="-1"`). It keeps its click, and it can
    /// still take the focus from a pointer press or from code. For a button in a row of a list
    /// that is 1 Tab stop: the keys of the list act on the row.
    pub fn tab_stop(mut self, tab_stop: bool) -> Self {
        self.tab_stop = tab_stop;
        self
    }

    /// The button of a job that runs (`aria-busy="true"`: `.log-export`, `.pc-run`,
    /// `.copy-btn`): the look of a selected item, no hover look, the default cursor; it takes
    /// no click and keeps its focus and its Tab stop, so the keyboard stays on it while the
    /// job runs. GPUI 0.3.0 has no busy state for a screen reader: the button gets the
    /// description [`BUSY_DESCRIPTION`].
    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }

    /// The least width (`min-width`): a label that changes (`Run` to `Running`) does not move
    /// the row. The word stays in the center, as in `.btn`.
    pub fn min_width(mut self, width: Pixels) -> Self {
        self.min_width = Some(width);
        self
    }

    /// A state, not an action (`.btn-state` in a `.save-btn` with `aria-disabled`: `Saved`,
    /// `Queued`, the percent of a Save job): the full width of its row, the symbol of 12 px
    /// next to the word at the left, the extras ([`Self::extra`], a meter) and the hint at
    /// the right. No hover look, the default cursor, and no click; it keeps its focus.
    pub fn state(mut self) -> Self {
        self.state = true;
        self.block = true;
        self
    }

    /// 24 px high in place of 28 px (or 20 px of [`ButtonSize::Small`]), with the same type
    /// and the key hint: the foot buttons of a Library card (`.card-foot .btn`, normal size,
    /// padding 10 px) and the row buttons of the queue (`.queue .btn`, the small size: the
    /// caption type, padding 8 px).
    pub fn compact(mut self) -> Self {
        self.compact = true;
        self
    }

    /// A heading that is a button (`.editor-title-btn`): the label as data in the subtitle
    /// type, the text color of its parent, no frame, no fill, no padding, at most 60 % of its
    /// row with an ellipsis, an underline on hover and on keyboard focus.
    pub fn heading(mut self) -> Self {
        self.heading = true;
        self
    }
}

/// The colors of one state of a button: border, background, text.
struct Colors {
    border: Rgba,
    bg: Rgba,
    text: Rgba,
    hover_border: Rgba,
    hover_bg: Rgba,
    press_border: Rgba,
    press_bg: Rgba,
    hint: Rgba,
}

impl RenderOnce for Button {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = theme(cx).colors;
        let focus = match self.focus.clone() {
            Some(focus) => focus,
            None => use_focus(&self.id, window, cx),
        };
        if self.heading {
            return self.render_heading(focus, window, cx);
        }
        // A busy or a state button shows its state: it takes no click and has no hover look.
        let inert = (self.busy || self.state) && !self.disabled;
        let colors = if self.disabled {
            Colors {
                border: c.stroke,
                bg: c.control,
                text: c.text_disabled,
                hover_border: c.stroke,
                hover_bg: c.control,
                press_border: c.stroke,
                press_bg: c.control,
                hint: c.text_disabled,
            }
        } else if self.busy {
            Colors {
                border: c.text,
                bg: c.selected,
                text: c.text,
                hover_border: c.text,
                hover_bg: c.selected,
                press_border: c.text,
                press_bg: c.selected,
                hint: c.text_tertiary,
            }
        } else if self.state {
            Colors {
                border: c.stroke_control,
                bg: c.control,
                text: c.text,
                hover_border: c.stroke_control,
                hover_bg: c.control,
                press_border: c.stroke_control,
                press_bg: c.control,
                hint: c.text_tertiary,
            }
        } else {
            match (self.kind, self.pressed) {
                (ButtonKind::Primary, _) => Colors {
                    border: c.inv,
                    bg: c.inv,
                    text: c.on_inv,
                    hover_border: c.inv_hover,
                    hover_bg: c.inv_hover,
                    press_border: c.inv_press,
                    press_bg: c.inv_press,
                    hint: c.on_inv,
                },
                (_, Some(true)) => Colors {
                    border: c.text,
                    bg: c.selected,
                    text: c.text,
                    hover_border: c.text,
                    hover_bg: c.selected,
                    press_border: c.text,
                    press_bg: c.control_press,
                    hint: c.text_tertiary,
                },
                (ButtonKind::Quiet, _) => Colors {
                    border: transparent(),
                    bg: transparent(),
                    text: c.text_secondary,
                    hover_border: c.stroke_control,
                    hover_bg: transparent(),
                    press_border: c.stroke_control,
                    press_bg: c.control_press,
                    hint: c.text_tertiary,
                },
                (ButtonKind::Default, _) => Colors {
                    border: c.stroke_control,
                    bg: c.control,
                    text: c.text,
                    hover_border: c.text,
                    hover_bg: c.control_hover,
                    press_border: c.text,
                    press_bg: c.control_press,
                    hint: c.text_tertiary,
                },
            }
        };
        let (height, pad, style) = match self.size {
            ButtonSize::Normal => (size::CONTROL_HEIGHT, size::SPACE_3, font::BODY),
            ButtonSize::Large => (size::CONTROL_HEIGHT_LARGE, size::SPACE_4, font::BODY),
            ButtonSize::Small => (20.0, size::SPACE_2, font::CAPTION),
        };
        let (height, pad) = match (self.compact, self.size) {
            (false, _) => (height, pad),
            (true, ButtonSize::Normal) => (COMPACT_HEIGHT, COMPACT_PAD),
            (true, _) => (COMPACT_HEIGHT, pad),
        };
        let style = if self.kind == ButtonKind::Primary && !self.disabled {
            crate::theme::TypeStyle {
                weight: gpui::FontWeight::BOLD,
                ..style
            }
        } else {
            style
        };
        let ring = focus_ring(&focus, size::LINE, self.look, window, cx);
        let label_id = child_id(&self.id, "label");
        let hint_id = child_id(&self.id, "hint");
        let name = self.aria.clone().unwrap_or_else(|| self.label.clone());
        let hover_text = if self.kind == ButtonKind::Quiet && !self.disabled && !inert {
            c.text
        } else {
            colors.text
        };
        let (border, bg, fg) = match self.look {
            Look::Hover if !self.disabled => (colors.hover_border, colors.hover_bg, hover_text),
            Look::Press if !self.disabled => (colors.press_border, colors.press_bg, hover_text),
            _ => (colors.border, colors.bg, colors.text),
        };
        let icon_size = if self.state { STATE_ICON } else { size::ICON };
        div()
            .id(self.id.clone())
            .debug_selector(|| self.id.to_string())
            .role(Role::Button)
            .aria_label(name)
            .when_some(self.expanded, |el, expanded| el.aria_expanded(expanded))
            .when(self.busy && !self.disabled, |el| {
                el.aria_description(BUSY_DESCRIPTION)
            })
            .when_some(self.pressed, |el, pressed| {
                el.aria_toggled(if pressed {
                    Toggled::True
                } else {
                    Toggled::False
                })
            })
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .when(self.block && !self.state, |el| {
                el.flex_1().w_full().justify_between()
            })
            .when(self.state, |el| el.flex_1().w_full().justify_start())
            .when(!self.block, |el| el.justify_center())
            .when_some(self.min_width, |el, width| el.min_w(width))
            .gap(px(size::SPACE_2))
            .h(px(height))
            .px(px(pad))
            .border(px(size::LINE))
            .border_color(border)
            .bg(bg)
            .text_color(fg)
            .type_style(style)
            .whitespace_nowrap()
            .when(!self.disabled, |el| {
                let on_click = self.on_click.clone();
                el.key_context(super::PRESS)
                    .track_focus(&focus.tab_stop(self.tab_stop))
                    .when(!inert, |el| {
                        el.cursor_pointer()
                            .hover(|s| {
                                s.border_color(colors.hover_border)
                                    .bg(colors.hover_bg)
                                    .text_color(hover_text)
                            })
                            .active(|s| s.border_color(colors.press_border).bg(colors.press_bg))
                            .when_some(on_click, |el, on_click| {
                                el.on_click(move |event, window, cx| on_click(event, window, cx))
                            })
                    })
            })
            .when_some(self.title.clone(), |el, title| {
                el.tooltip(move |_, cx| tip_view(title.clone(), cx))
            })
            .when_some(self.icon, |el, icon| {
                el.child(Icon::new(icon, colors.text).size(icon_size))
            })
            .child(text(label_id, self.label))
            // A state: the symbol and the word at the left, the extras and the hint at the
            // right (`.btn-state`, then the meter).
            .when(self.state, |el| el.child(div().flex_1()))
            .children(self.extra)
            .when_some(self.hint, |el, hint| {
                el.child(
                    div()
                        .text_color(colors.hint)
                        .type_style(font::CAPTION)
                        .font_weight(gpui::FontWeight::NORMAL)
                        .child(text(hint_id, hint)),
                )
            })
            .children(ring)
            .into_any_element()
    }
}

impl Button {
    /// The heading look of [`Button::heading`] (`.editor-title-btn`).
    fn render_heading(self, focus: FocusHandle, window: &mut Window, cx: &mut App) -> AnyElement {
        let ring = focus_ring(&focus, 0.0, self.look, window, cx);
        let keyboard = focus.is_focused(window) && window.last_input_was_keyboard();
        let underline = keyboard || matches!(self.look, Look::Hover | Look::Focus);
        let name = self.aria.clone().unwrap_or_else(|| self.label.clone());
        let on_click = self.on_click.clone();
        div()
            .id(self.id.clone())
            .debug_selector(|| self.id.to_string())
            .role(Role::Button)
            .aria_label(name)
            .relative()
            .flex_none()
            .max_w(relative(0.6))
            .overflow_hidden()
            .text_ellipsis()
            .whitespace_nowrap()
            .type_style(font::SUBTITLE)
            .when(underline, |el| el.underline())
            .when(!self.disabled, |el| {
                el.key_context(super::PRESS)
                    .track_focus(&focus.tab_stop(self.tab_stop))
                    .cursor_pointer()
                    .hover(|style| style.underline())
                    .when_some(on_click, |el, on_click| {
                        el.on_click(move |event, window, cx| on_click(event, window, cx))
                    })
            })
            .when_some(self.title.clone(), |el, title| {
                el.tooltip(move |_, cx| tip_view(title.clone(), cx))
            })
            .child(data(child_id(&self.id, "label"), self.label))
            .children(ring)
            .into_any_element()
    }
}

/// A button with a symbol and no word. It must have a name for a screen reader.
#[derive(IntoElement)]
pub struct IconButton {
    id: ElementId,
    icon: IconName,
    aria: SharedString,
    quiet: bool,
    pressed: Option<bool>,
    disabled: bool,
    title: Option<SharedString>,
    on_click: Option<OnClick>,
    focus: Option<FocusHandle>,
    expanded: Option<bool>,
    look: Look,
    tab_stop: bool,
    compact: bool,
    cell: bool,
}

impl IconButton {
    /// The symbol `icon` with the name `aria` for a screen reader.
    pub fn new(id: impl Into<ElementId>, icon: IconName, aria: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            icon,
            aria: aria.into(),
            quiet: false,
            pressed: None,
            disabled: false,
            title: None,
            on_click: None,
            focus: None,
            tab_stop: true,
            expanded: None,
            look: Look::Rest,
            compact: false,
            cell: false,
        }
    }

    /// No frame until hover (`.icon-btn--quiet`).
    pub fn quiet(mut self) -> Self {
        self.quiet = true;
        self
    }

    /// A toggle button: `aria-pressed`, and the inverse look when `true`.
    pub fn pressed(mut self, pressed: bool) -> Self {
        self.pressed = Some(pressed);
        self
    }

    /// A disabled button takes no click and no focus.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// A state of the gallery (hover, press, focus) with no pointer.
    pub fn look(mut self, look: Look) -> Self {
        self.look = look;
        self
    }

    /// 24 x 24 px with no padding in place of 28 px (`.job .icon-btn`, `.setting-control
    /// .icon-btn`): the cancel cross of a row of the queue, the buttons of a timeline row.
    pub fn compact(mut self) -> Self {
        self.compact = true;
        self
    }

    /// The look of a cell on a picture (`.thumb-cell`, `button.thumb-cell:hover`): at least
    /// 22 x 22 px, no frame, the scrim fill with a symbol of 12 px in `--on-scrim`, inverse on
    /// hover. The `...` of a Library card.
    pub fn cell(mut self) -> Self {
        self.cell = true;
        self
    }

    /// Use `focus` as the focus handle (the opener of a menu gives the focus back to it).
    pub fn with_focus(mut self, focus: FocusHandle) -> Self {
        self.focus = Some(focus);
        self
    }

    /// `false`: the button takes no Tab stop (`tabindex="-1"`). It keeps its click, and it can
    /// still take the focus from a pointer press or from code. For the cross of a row in a list
    /// that is 1 Tab stop.
    pub fn tab_stop(mut self, tab_stop: bool) -> Self {
        self.tab_stop = tab_stop;
        self
    }

    /// The button opens a popup: `aria-expanded`.
    pub fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = Some(expanded);
        self
    }

    /// The tooltip, for example `Close`.
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// The action of a click, Enter or Space.
    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for IconButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = theme(cx).colors;
        let focus = match self.focus.clone() {
            Some(focus) => focus,
            None => use_focus(&self.id, window, cx),
        };
        let on = self.pressed == Some(true);
        let (border, bg, fg) = if self.disabled {
            (c.stroke, c.control, c.text_disabled)
        } else if on {
            (c.inv, c.inv, c.on_inv)
        } else if self.cell {
            if self.look == Look::Hover {
                (c.inv, c.inv, c.on_inv)
            } else {
                (c.scrim, c.scrim, c.on_scrim)
            }
        } else if self.look == Look::Hover {
            (c.text, c.control_hover, c.text)
        } else if self.look == Look::Press {
            (c.stroke_control, c.control_press, c.text)
        } else if self.quiet {
            (transparent(), transparent(), c.text_secondary)
        } else {
            (c.stroke_control, c.control, c.text)
        };
        let (side, pad, border_width, icon_size) = if self.cell {
            (CELL_SIDE, size::SPACE_1, 0.0, STATE_ICON)
        } else if self.compact {
            (COMPACT_HEIGHT, 0.0, size::LINE, size::ICON)
        } else {
            (size::CONTROL_HEIGHT, 6.0, size::LINE, size::ICON)
        };
        let ring = focus_ring(&focus, border_width, self.look, window, cx);
        div()
            .id(self.id.clone())
            .debug_selector(|| self.id.to_string())
            .role(Role::Button)
            .aria_label(self.aria.clone())
            .when_some(self.expanded, |el, expanded| el.aria_expanded(expanded))
            .when_some(self.pressed, |el, pressed| {
                el.aria_toggled(if pressed {
                    Toggled::True
                } else {
                    Toggled::False
                })
            })
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .gap(px(size::SPACE_1))
            .min_w(px(side))
            .h(px(side))
            .px(px(pad))
            .border(px(border_width))
            .border_color(border)
            .bg(bg)
            .when(!self.disabled, |el| {
                let on_click = self.on_click.clone();
                el.key_context(super::PRESS)
                    .track_focus(&focus.tab_stop(self.tab_stop))
                    .cursor_pointer()
                    .when(!on && !self.cell, |el| {
                        el.hover(|s| s.border_color(c.text).bg(c.control_hover))
                            .active(|s| s.bg(c.control_press))
                    })
                    .when(!on && self.cell, |el| {
                        el.group(CELL_GROUP)
                            .hover(|s| s.border_color(c.inv).bg(c.inv))
                    })
                    .when_some(on_click, |el, on_click| {
                        el.on_click(move |event, window, cx| on_click(event, window, cx))
                    })
            })
            .when_some(self.title.clone(), |el, title| {
                el.tooltip(move |_, cx| tip_view(title.clone(), cx))
            })
            .child(
                svg()
                    .path(self.icon.asset())
                    .flex_none()
                    .size(px(icon_size))
                    .text_color(fg)
                    .when(self.cell && !on && !self.disabled, |el| {
                        el.group_hover(CELL_GROUP, |s| s.text_color(c.on_inv))
                    }),
            )
            .children(ring)
    }
}

/// A full transparent color (a quiet button at rest).
pub(crate) fn transparent() -> Rgba {
    Rgba {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.0,
    }
}

/// The tooltip of a `title`: a [`Tip`] in a view.
pub(crate) fn tip_view(text: SharedString, cx: &mut App) -> AnyView {
    cx.new(|_| Tip::new(text)).into()
}
