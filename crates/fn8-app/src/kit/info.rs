//! The parts that give a state: the mark (`.mark`), the info bar (`.infobar`), the size badge
//! (`.badge-size`), the snackbar (`.snackbar`) and the Keys list (`.keys-list`).

use gpui::{
    AnyElement, App, ElementId, Entity, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, Rgba, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div, prelude::FluentBuilder as _, px,
};

use super::{Button, ButtonKind, Help, Icon, IconButton, StyleExt as _, child_id, data, text};
use crate::icons::IconName;
use crate::model::AppModel;
use crate::theme::{font, size, theme};

/// The kinds of mark: a state as a symbol (`design/v2/spec.md` section 3.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkKind {
    /// A check: done, fits.
    Ok,
    /// A cross on inverse fill: failed, over the limit.
    Fail,
    /// The error triangle on inverse fill.
    Error,
    /// `!` on the mid gray fill.
    Warning,
    /// `i`.
    Info,
    /// `...` in a dashed frame: in progress.
    Wait,
    /// A play symbol: running.
    Run,
    /// A minus: cancelled.
    Cancelled,
}

impl MarkKind {
    /// The symbol and the name for a screen reader (`Mark.svelte`).
    pub fn parts(self) -> (IconName, &'static str) {
        match self {
            MarkKind::Ok => (IconName::Check, "OK"),
            MarkKind::Fail => (IconName::Cross, "Failed"),
            MarkKind::Error => (IconName::StateError, "Error"),
            MarkKind::Warning => (IconName::Bang, "Warning"),
            MarkKind::Info => (IconName::Info, "Info"),
            MarkKind::Wait => (IconName::More, "Waiting"),
            MarkKind::Run => (IconName::Play, "Running"),
            MarkKind::Cancelled => (IconName::Minus, "Cancelled"),
        }
    }
}

/// A state as a symbol in a cell of 20 px.
#[derive(IntoElement)]
pub struct Mark {
    id: ElementId,
    kind: MarkKind,
    stretch: bool,
}

impl Mark {
    /// The mark of `kind`.
    pub fn new(id: impl Into<ElementId>, kind: MarkKind) -> Self {
        Self {
            id: id.into(),
            kind,
            stretch: false,
        }
    }

    /// The mark of an info bar: 36 px wide, the height of the bar, a line at the right only.
    fn stretch(mut self) -> Self {
        self.stretch = true;
        self
    }
}

impl RenderOnce for Mark {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = theme(cx).colors;
        let (icon, name) = self.kind.parts();
        let (border, bg, fg) = match self.kind {
            MarkKind::Fail | MarkKind::Error => (c.inv, Some(c.inv), c.on_inv),
            MarkKind::Warning => (c.mid, Some(c.mid), c.on_mid),
            MarkKind::Wait => (c.stroke_control, None, c.text_tertiary),
            _ => (c.stroke_control, None, c.text),
        };
        div()
            .id(self.id)
            .role(Role::Image)
            .aria_label(name)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .border_color(border)
            .when(self.kind == MarkKind::Wait, |el| el.border_dashed())
            .when_some(bg, |el, bg| el.bg(bg))
            .map(|el| {
                if self.stretch {
                    el.self_stretch()
                        .w(px(36.0))
                        .mr(px(size::SPACE_1))
                        .border_r(px(size::LINE))
                } else {
                    el.size(px(20.0)).border(px(size::LINE))
                }
            })
            .child(Icon::new(icon, fg).size(12.0))
    }
}

/// One line: a mark, a title of 1 to 3 words, data, a help glyph, buttons.
#[derive(IntoElement)]
pub struct InfoBar {
    id: ElementId,
    kind: MarkKind,
    title: SharedString,
    title_is_data: bool,
    detail: Option<SharedString>,
    tip: Option<SharedString>,
    actions: Vec<AnyElement>,
}

impl InfoBar {
    /// An info bar of `kind` with `title`.
    pub fn new(id: impl Into<ElementId>, kind: MarkKind, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            kind,
            title: title.into(),
            title_is_data: false,
            detail: None,
            tip: None,
            actions: Vec::new(),
        }
    }

    /// Data after the title, for example a path or a game.
    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// The sentence of the help glyph at the end of the line.
    pub fn tip(mut self, tip: impl Into<SharedString>) -> Self {
        self.tip = Some(tip.into());
        self
    }

    /// The title is data, for example the error text of the recorder.
    pub fn title_is_data(mut self) -> Self {
        self.title_is_data = true;
        self
    }

    /// A button at the right end.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }
}

impl RenderOnce for InfoBar {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = theme(cx).colors;
        let alert = !matches!(self.kind, MarkKind::Ok | MarkKind::Info);
        let strong = matches!(self.kind, MarkKind::Error | MarkKind::Fail);
        let title_id = child_id(&self.id, "title");
        let title = if self.title_is_data {
            data(title_id, self.title.clone())
        } else {
            text(title_id, self.title.clone())
        };
        div()
            .id(self.id.clone())
            .role(if alert { Role::Alert } else { Role::Status })
            .aria_label(self.title.clone())
            .flex()
            .items_center()
            .gap(px(size::SPACE_2))
            .min_h(px(36.0))
            .pr(px(size::SPACE_1))
            .border(px(size::LINE))
            .border_color(if strong { c.text } else { c.stroke_control })
            .bg(c.surface)
            .whitespace_nowrap()
            .child(Mark::new(child_id(&self.id, "mark"), self.kind).stretch())
            .child(div().type_style(font::BODY_STRONG).child(title))
            .when_some(self.detail, |el, detail| {
                el.child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .text_color(c.text_secondary)
                        .child(data(child_id(&self.id, "detail"), detail)),
                )
            })
            .when_some(self.tip, |el, tip| {
                el.child(Help::new(child_id(&self.id, "help"), self.title.clone(), tip).end())
            })
            .when(!self.actions.is_empty(), |el| {
                el.child(
                    div()
                        .flex()
                        .flex_none()
                        .gap(px(size::SPACE_1))
                        .ml_auto()
                        .pl(px(size::SPACE_2))
                        .children(self.actions),
                )
            })
    }
}

/// The size of a clip against its limit: a mark and a text such as `18.4/20 MB`. The text
/// comes from the view logic (`fn8-view`); this control draws it.
#[derive(IntoElement)]
pub struct SizeBadge {
    id: ElementId,
    text: SharedString,
    over: Option<bool>,
    edited: bool,
    title: Option<SharedString>,
}

impl SizeBadge {
    /// A badge with `text`. `over`: `Some(true)` over the limit (inverse, a cross),
    /// `Some(false)` fits (a check), `None` no limit (no mark).
    pub fn new(
        id: impl Into<ElementId>,
        text: impl Into<SharedString>,
        over: Option<bool>,
    ) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
            over,
            edited: false,
            title: None,
        }
    }

    /// The file is the edited version of a clip: the badge starts with the pencil.
    pub fn edited(mut self, edited: bool) -> Self {
        self.edited = edited;
        self
    }

    /// The tooltip of the badge.
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }
}

impl RenderOnce for SizeBadge {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = theme(cx).colors;
        let over = self.over == Some(true);
        let (border, bg, fg, line) = if over {
            (c.inv, Some(c.inv), c.on_inv, c.on_inv)
        } else {
            (c.stroke_control, None, c.text, c.stroke_control)
        };
        let spoken = match (self.over, self.edited) {
            (None, false) => "Size: ",
            (None, true) => "Edited, size: ",
            (Some(true), false) => "Over the limit: ",
            (Some(true), true) => "Edited, over the limit: ",
            (Some(false), false) => "Fits: ",
            (Some(false), true) => "Edited, fits: ",
        };
        let cell = |icon: IconName, line: Rgba| {
            div()
                .flex()
                .items_center()
                .justify_center()
                .w(px(22.0))
                .border_r(px(size::LINE))
                .border_color(line)
                .child(Icon::new(icon, fg).size(12.0))
        };
        div()
            .id(self.id.clone())
            .role(Role::Status)
            .aria_label(SharedString::from(format!("{spoken}{}", self.text)))
            .flex()
            .flex_none()
            .h(px(24.0))
            .border(px(size::LINE))
            .border_color(border)
            .when_some(bg, |el, bg| el.bg(bg))
            .text_color(fg)
            .type_style(font::CAPTION)
            .when(over, |el| el.font_weight(FontWeight::BOLD))
            .whitespace_nowrap()
            .when_some(self.title.clone(), |el, title| {
                el.tooltip(move |_, cx| super::button::tip_view(title.clone(), cx))
            })
            .when(self.edited, |el| el.child(cell(IconName::Edit, line)))
            .when_some(self.over, |el, over| {
                el.child(cell(
                    if over {
                        IconName::Cross
                    } else {
                        IconName::Check
                    },
                    line,
                ))
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .px(px(size::SPACE_2))
                    .child(data(child_id(&self.id, "text"), self.text)),
            )
    }
}

/// The list of the keys of a screen: each key with its action. The Keys button and `?` open
/// it, Esc closes it.
#[derive(IntoElement)]
pub struct KeysList {
    id: ElementId,
    items: Vec<(SharedString, SharedString)>,
}

impl KeysList {
    /// The list of (key, action) pairs, for example `("Tab", "Next")`.
    pub fn new(id: impl Into<ElementId>, items: Vec<(SharedString, SharedString)>) -> Self {
        Self {
            id: id.into(),
            items,
        }
    }
}

impl RenderOnce for KeysList {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = theme(cx).colors;
        let rows = self
            .items
            .into_iter()
            .enumerate()
            .map(|(index, (key, action))| {
                div()
                    .flex()
                    .gap(px(size::SPACE_4))
                    .child(
                        div()
                            .w(px(72.0))
                            .text_color(c.text)
                            .font_weight(FontWeight::BOLD)
                            .child(text(child_id(&self.id, format!("key-{index}")), key)),
                    )
                    .child(
                        div()
                            .text_color(c.text_secondary)
                            .child(text(child_id(&self.id, format!("action-{index}")), action)),
                    )
            });
        div()
            .id(self.id.clone())
            .role(Role::List)
            .aria_label("Keys")
            .flex()
            .flex_col()
            .gap(px(size::SPACE_1))
            .py(px(size::SPACE_2))
            .px(px(size::SPACE_3))
            .border(px(size::LINE))
            .border_color(c.stroke_control)
            .bg(c.surface_raised)
            .type_style(font::CAPTION)
            .children(rows)
    }
}

/// The snackbar of the model: a symbol, 1 or 2 words, data, keys, 1 button and a cross. It
/// does not take the focus. The pointer on it stops its timer.
#[derive(IntoElement)]
pub struct SnackbarView {
    model: Entity<AppModel>,
}

impl SnackbarView {
    /// The snackbar of `model`, or nothing when no snackbar is open.
    pub fn new(model: Entity<AppModel>) -> Self {
        Self { model }
    }
}

impl RenderOnce for SnackbarView {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = theme(cx).colors;
        let model = self.model.read(cx);
        let Some(snack) = model.snack().cloned() else {
            return div().into_any_element();
        };
        let id = ElementId::NamedInteger("snackbar".into(), model.snack_id());
        let hover = self.model.clone();
        let close = self.model.clone();
        let keys = snack.keys.iter().enumerate().map(|(index, key)| {
            div()
                .flex()
                .items_center()
                .when(index > 0, |el| el.child("+"))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .min_w(px(20.0))
                        .h(px(18.0))
                        .px(px(size::SPACE_1))
                        .border(px(size::LINE))
                        .border_color(c.stroke_control)
                        .text_color(c.text)
                        .type_style(font::CAPTION)
                        .child(text(child_id(&id, format!("key-{index}")), key.clone())),
                )
        });
        let action = snack.action.clone().map(|action| {
            let model = self.model.clone();
            let run = action.run.clone();
            Button::new(child_id(&id, "action"), action.label.clone())
                .when_some(action.hint.clone(), |b, hint| b.hint(hint))
                .when(action.primary, |b| b.kind(ButtonKind::Primary))
                .when_some(action.title.clone(), |b, title| b.title(title))
                .on_click(move |_, window, cx| {
                    model.update(cx, |model, cx| model.close_snack(cx));
                    run(window, cx);
                })
        });
        div()
            .absolute()
            .bottom(px(size::STATUSBAR_HEIGHT + size::SPACE_4))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(
                div()
                    .id(id.clone())
                    .role(Role::Status)
                    .aria_label(snack.text.clone())
                    .occlude()
                    .flex()
                    .items_center()
                    .gap(px(size::SPACE_2))
                    .py(px(size::SPACE_1))
                    .pr(px(size::SPACE_1))
                    .pl(px(size::SPACE_3))
                    .border(px(size::LINE))
                    .border_color(c.text)
                    .bg(c.surface_raised)
                    .whitespace_nowrap()
                    .on_hover(move |hovered, _, cx| {
                        hover.update(cx, |model, cx| {
                            if *hovered {
                                model.pause_snack();
                            } else {
                                model.resume_snack(cx);
                            }
                        });
                    })
                    .when_some(snack.icon, |el, icon| el.child(Icon::new(icon, c.text)))
                    .child(text(child_id(&id, "text"), snack.text.clone()))
                    .when_some(snack.detail.clone(), |el, detail| {
                        el.child(data(child_id(&id, "detail"), detail))
                    })
                    .when(!snack.keys.is_empty(), |el| {
                        el.child(
                            div()
                                .flex()
                                .items_center()
                                .mx(px(size::SPACE_2))
                                .children(keys),
                        )
                    })
                    .children(action)
                    .child(
                        IconButton::new(child_id(&id, "close"), IconName::Cross, "Close")
                            .quiet()
                            .title("Close")
                            .on_click(move |_, _, cx| {
                                close.update(cx, |model, cx| model.close_snack(cx));
                            }),
                    ),
            )
            .into_any_element()
    }
}
