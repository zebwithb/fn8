//! The help glyph `?` and its tooltip (`.help`, `.tip`): the only place for an explanation.

use gpui::{
    Anchor, App, Context, Div, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, RenderOnce, Role, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _,
    Window, anchored, deferred, div, prelude::FluentBuilder as _, px,
};

use super::{Look, StyleExt as _, child_id, focus_ring, key, use_focus};
use crate::theme::{font, size, theme};

/// The widest tooltip.
const TIP_MAX_WIDTH: f32 = 280.0;
/// The room between the glyph and its tooltip.
const TIP_GAP: f32 = 6.0;
/// The side of the glyph.
const GLYPH: f32 = 16.0;

/// The box of a tooltip: the text of the help in a frame of the text color.
fn tip_box(text: SharedString, lines: Vec<SharedString>, cx: &App) -> Stateful<Div> {
    let c = theme(cx).colors;
    let theme = theme(cx);
    div()
        .id("tip")
        .role(Role::Tooltip)
        .aria_label(if lines.is_empty() {
            text.clone()
        } else {
            lines.join(" ").into()
        })
        .flex()
        .flex_col()
        .max_w(px(TIP_MAX_WIDTH))
        .px(px(size::SPACE_2))
        .py(px(size::SPACE_1))
        .border(px(size::LINE))
        .border_color(c.text)
        .bg(c.surface_raised)
        .text_color(c.text)
        .font_family(theme.font.clone())
        .type_style(font::CAPTION)
        .when(lines.is_empty(), |el| el.child(text))
        .children(lines)
}

/// The tooltip of a `title` of a button: a view for `gpui`'s tooltip.
pub struct Tip {
    text: SharedString,
}

impl Tip {
    /// A tooltip with `text`.
    pub fn new(text: SharedString) -> Self {
        Self { text }
    }
}

impl Render for Tip {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        tip_box(self.text.clone(), Vec::new(), cx)
    }
}

/// The open state of a help glyph.
#[derive(Clone, Copy, Debug, Default)]
struct HelpState {
    hovered: bool,
    /// Esc closed the tooltip; it opens again after the pointer or the focus leaves.
    closed: bool,
}

/// The help glyph `?` with its tooltip. The tooltip shows on hover and on focus, Esc hides it
/// and keeps the focus. Near the right or the bottom edge, it opens to the left or upward.
#[derive(IntoElement)]
pub struct Help {
    id: ElementId,
    subject: SharedString,
    text: SharedString,
    lines: Vec<SharedString>,
    end: bool,
    force_open: bool,
}

impl Help {
    /// The help of `subject` (the name for a screen reader is `Help: <subject>`) with the
    /// sentence `text`.
    pub fn new(
        id: impl Into<ElementId>,
        subject: impl Into<SharedString>,
        text: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            subject: subject.into(),
            text: text.into(),
            lines: Vec::new(),
            end: false,
            force_open: false,
        }
    }

    /// A tooltip of data lines (the notes of an update) instead of a sentence.
    pub fn lines(mut self, lines: Vec<SharedString>) -> Self {
        self.lines = lines;
        self
    }

    /// The gallery: the tooltip shows with no pointer and no focus.
    pub fn open(mut self) -> Self {
        self.force_open = true;
        self
    }

    /// The tooltip opens to the left of the glyph (a glyph at the right edge).
    pub fn end(mut self) -> Self {
        self.end = true;
        self
    }
}

impl RenderOnce for Help {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = theme(cx).colors;
        let focus = use_focus(&self.id, window, cx);
        let state =
            window.use_keyed_state(child_id(&self.id, "state"), cx, |_, _| HelpState::default());
        let focused = focus.is_focused(window);
        let current = *state.read(cx);
        if current.closed && !focused && !current.hovered {
            state.update(cx, |state, _| state.closed = false);
        }
        let open = (current.hovered || focused || self.force_open) && !state.read(cx).closed;
        let description = if self.lines.is_empty() {
            self.text.clone()
        } else {
            self.lines.join(" ").into()
        };
        let ring = focus_ring(&focus, size::LINE, Look::Rest, window, cx);
        let (glyph_bg, glyph_fg, glyph_border) = if open || focused {
            (c.inv, c.on_inv, c.inv)
        } else {
            (
                super::button::transparent(),
                c.text_tertiary,
                c.stroke_control,
            )
        };
        let hover_state = state.clone();
        let key_state = state.clone();
        let glyph = div()
            .id(self.id.clone())
            .debug_selector(|| self.id.to_string())
            .role(Role::Button)
            .aria_label(SharedString::from(format!("Help: {}", self.subject)))
            .aria_description(description)
            .track_focus(&focus.tab_stop(true))
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(GLYPH))
            .border(px(size::LINE))
            .border_color(glyph_border)
            .bg(glyph_bg)
            .text_color(glyph_fg)
            .type_style(font::CAPTION)
            .hover(|s| s.border_color(c.inv).bg(c.inv).text_color(c.on_inv))
            .on_hover(move |hovered, _, cx| {
                hover_state.update(cx, |state, cx| {
                    state.hovered = *hovered;
                    if !*hovered {
                        state.closed = false;
                    }
                    cx.notify();
                });
            })
            .on_key_down(move |event, _, cx| {
                if key(event) == Some("escape") && !key_state.read(cx).closed {
                    key_state.update(cx, |state, cx| {
                        state.closed = true;
                        cx.notify();
                    });
                    cx.stop_propagation();
                }
            })
            .child("?")
            .children(ring);
        let tip = open.then(|| {
            let anchor = div()
                .absolute()
                .top(px(GLYPH + TIP_GAP))
                .when(self.end, |el| el.right_0())
                .when(!self.end, |el| el.left_0());
            let tip = tip_box(self.text.clone(), self.lines.clone(), cx);
            let corner = if self.end {
                Anchor::TopRight
            } else {
                Anchor::TopLeft
            };
            let tip = anchored().anchor(corner).snap_to_window().child(tip);
            anchor.child(deferred(tip).with_priority(2))
        });
        div()
            .relative()
            .flex()
            .flex_none()
            .child(glyph)
            .children(tip)
    }
}
