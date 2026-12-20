//! Buttons (`.btn`, `.icon-btn`) and the symbol (`.ico`).

use std::rc::Rc;

use gpui::{
    AnyElement, AnyView, App, AppContext as _, ClickEvent, ElementId, FocusHandle,
    InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Rgba, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Toggled, Window, div,
    prelude::FluentBuilder as _, px, svg,
};

use super::{Look, StyleExt as _, Tip, child_id, focus_ring, text, use_focus};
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
        let hover_text = if self.kind == ButtonKind::Quiet && !self.disabled {
            c.text
        } else {
            colors.text
        };
        let (border, bg, fg) = match self.look {
            Look::Hover if !self.disabled => (colors.hover_border, colors.hover_bg, hover_text),
            Look::Press if !self.disabled => (colors.press_border, colors.press_bg, hover_text),
            _ => (colors.border, colors.bg, colors.text),
        };
        div()
            .id(self.id.clone())
            .debug_selector(|| self.id.to_string())
            .role(Role::Button)
            .aria_label(name)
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
            .when(self.block, |el| el.flex_1().w_full().justify_between())
            .when(!self.block, |el| el.justify_center())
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
                    .cursor_pointer()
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
            .when_some(self.title.clone(), |el, title| {
                el.tooltip(move |_, cx| tip_view(title.clone(), cx))
            })
            .when_some(self.icon, |el, icon| el.child(Icon::new(icon, colors.text)))
            .child(text(label_id, self.label))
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
        } else if self.look == Look::Hover {
            (c.text, c.control_hover, c.text)
        } else if self.look == Look::Press {
            (c.stroke_control, c.control_press, c.text)
        } else if self.quiet {
            (transparent(), transparent(), c.text_secondary)
        } else {
            (c.stroke_control, c.control, c.text)
        };
        let ring = focus_ring(&focus, size::LINE, self.look, window, cx);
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
            .min_w(px(size::CONTROL_HEIGHT))
            .h(px(size::CONTROL_HEIGHT))
            .px(px(6.0))
            .border(px(size::LINE))
            .border_color(border)
            .bg(bg)
            .when(!self.disabled, |el| {
                let on_click = self.on_click.clone();
                el.key_context(super::PRESS)
                    .track_focus(&focus.tab_stop(self.tab_stop))
                    .cursor_pointer()
                    .when(!on, |el| {
                        el.hover(|s| s.border_color(c.text).bg(c.control_hover))
                            .active(|s| s.bg(c.control_press))
                    })
                    .when_some(on_click, |el, on_click| {
                        el.on_click(move |event, window, cx| on_click(event, window, cx))
                    })
            })
            .when_some(self.title.clone(), |el, title| {
                el.tooltip(move |_, cx| tip_view(title.clone(), cx))
            })
            .child(Icon::new(self.icon, fg))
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
