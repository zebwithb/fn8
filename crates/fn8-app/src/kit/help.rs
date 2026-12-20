//! The help glyph `?` and its tooltip (`.help`, `.tip`): the only place for an explanation.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    Anchor, App, Bounds, Context, Div, ElementId, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, Render, RenderOnce, Role, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Window, anchored, canvas, deferred, div, point,
    prelude::FluentBuilder as _, px,
};

use super::{Look, StyleExt as _, child_id, focus_ring, use_focus};
use crate::theme::{font, size, theme};

/// The widest tooltip.
const TIP_MAX_WIDTH: f32 = 280.0;
/// The room between the glyph and its tooltip.
const TIP_GAP: f32 = 6.0;
/// The side of the glyph.
const GLYPH: f32 = 16.0;
/// The key context of a help glyph: Esc hides its tip first ([`super::HideTip`]).
pub(crate) const HELP_CONTEXT: &str = "Help";

/// The box of a tooltip: the text of the help in a frame of the text color.
fn tip_box(id: ElementId, text: SharedString, lines: Vec<SharedString>, cx: &App) -> Stateful<Div> {
    let c = theme(cx).colors;
    let theme = theme(cx);
    div()
        .debug_selector(|| id.to_string())
        .id(id)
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
        tip_box("tip".into(), self.text.clone(), Vec::new(), cx)
    }
}

/// The open state of a help glyph.
#[derive(Clone, Debug, Default)]
struct HelpState {
    hovered: bool,
    /// Esc closed the tooltip; it opens again after the pointer or the focus leaves.
    closed: bool,
    /// The bounds of the glyph in the last frame: the tooltip opens next to them.
    glyph: Rc<Cell<Bounds<Pixels>>>,
    /// The glyph asked for 1 more frame because it had no bounds yet.
    asked: bool,
}

/// The place of a tooltip next to its glyph (`Help.svelte`: `up`, `end`, `center`). When the
/// window has no room on that side, the tooltip goes to the other side: it never covers the
/// glyph.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Placement {
    /// Below the glyph, from its left edge.
    #[default]
    Start,
    /// Below the glyph, to its right edge (a glyph at the right edge).
    End,
    /// Below the glyph, centered on it.
    Center,
}

/// The help glyph `?` with its tooltip. The tooltip shows on hover and on focus, Esc hides it
/// and keeps the focus. A screen opens the tooltip from code with a focus handle of its own
/// ([`Help::with_focus`], then `window.focus(&handle, cx)`: `Reads` of Settings > Highlights at
/// the first use, `HighlightsSection.svelte` line 53).
#[derive(IntoElement)]
pub struct Help {
    id: ElementId,
    subject: SharedString,
    text: SharedString,
    lines: Vec<SharedString>,
    placement: Placement,
    up: bool,
    force_open: bool,
    focus: Option<FocusHandle>,
    inert: bool,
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
            placement: Placement::Start,
            up: false,
            force_open: false,
            focus: None,
            inert: false,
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

    /// The tooltip lines up with the right edge of the glyph (a glyph at the right edge).
    pub fn end(mut self) -> Self {
        self.placement = Placement::End;
        self
    }

    /// The tooltip is centered on the glyph.
    pub fn center(mut self) -> Self {
        self.placement = Placement::Center;
        self
    }

    /// The tooltip opens above the glyph (a glyph at the bottom edge).
    pub fn up(mut self) -> Self {
        self.up = true;
        self
    }

    /// Use `focus` as the focus handle of the glyph: focusing it from code opens the tooltip,
    /// as a focus of the keyboard does.
    pub fn with_focus(mut self, focus: FocusHandle) -> Self {
        self.focus = Some(focus);
        self
    }

    /// `true`: the glyph only draws: no Tab stop, no focus, no tip and no hover look (a popup
    /// that closes keeps its look for its close motion, `shell/queue.rs`). The element path
    /// stays the same, so the glyph keeps its state when the popup opens again.
    pub fn inert(mut self, inert: bool) -> Self {
        self.inert = inert;
        self
    }
}

impl RenderOnce for Help {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = theme(cx).colors;
        if self.inert {
            return div()
                .relative()
                .flex()
                .flex_none()
                .child(
                    div()
                        .id(self.id.clone())
                        .debug_selector(|| self.id.to_string())
                        .relative()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .size(px(GLYPH))
                        .border(px(size::LINE))
                        .border_color(c.stroke_control)
                        .text_color(c.text_tertiary)
                        .type_style(font::CAPTION)
                        .child("?"),
                )
                .into_any_element();
        }
        let focus = match self.focus.clone() {
            Some(focus) => focus,
            None => use_focus(&self.id, window, cx),
        };
        let state =
            window.use_keyed_state(child_id(&self.id, "state"), cx, |_, _| HelpState::default());
        let focused = focus.is_focused(window);
        let current = state.read(cx).clone();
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
        let measure = Rc::clone(&current.glyph);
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
            .key_context({
                // A glyph is a button: a key of a screen for Space, Enter, Up or Down skips it.
                let mut context = gpui::KeyContext::default();
                context.add(HELP_CONTEXT);
                context.add(super::PRESS);
                context
            })
            .on_action(move |_: &super::HideTip, _, cx| {
                // The first Esc hides the tip and keeps the focus; with the tip hidden, Esc goes
                // on to the next binding (the shell closes the Keys list).
                if key_state.read(cx).closed {
                    cx.propagate();
                } else {
                    key_state.update(cx, |state, cx| {
                        state.closed = true;
                        cx.notify();
                    });
                }
            })
            .child(
                canvas(move |bounds, _, _| measure.set(bounds), |_, _, _, _| {})
                    .absolute()
                    .size_full(),
            )
            .child("?")
            .children(ring);
        let glyph_bounds = current.glyph.get();
        if open && glyph_bounds.size.width <= px(0.0) && !current.asked {
            // A tooltip open in the first frame: its place needs 1 more frame, once.
            state.update(cx, |state, _| state.asked = true);
            let view = window.current_view();
            cx.defer(move |cx| cx.notify(view));
        }
        let tip = open.then(|| {
            let (corner, anchor) = match (self.placement, self.up) {
                (Placement::Start, false) => (Anchor::BottomLeft, Anchor::TopLeft),
                (Placement::End, false) => (Anchor::BottomRight, Anchor::TopRight),
                (Placement::Center, false) => (Anchor::BottomCenter, Anchor::TopCenter),
                (Placement::Start, true) => (Anchor::TopLeft, Anchor::BottomLeft),
                (Placement::End, true) => (Anchor::TopRight, Anchor::BottomRight),
                (Placement::Center, true) => (Anchor::TopCenter, Anchor::BottomCenter),
            };
            let gap = if self.up { -TIP_GAP } else { TIP_GAP };
            let tip = tip_box(
                child_id(&self.id, "tip"),
                self.text.clone(),
                self.lines.clone(),
                cx,
            );
            deferred(
                anchored()
                    .attach(glyph_bounds, corner)
                    .anchor(anchor)
                    .offset(point(px(0.0), px(gap)))
                    .child(tip),
            )
            .with_priority(2)
        });
        div()
            .relative()
            .flex()
            .flex_none()
            .child(glyph)
            .children(tip)
            .into_any_element()
    }
}
