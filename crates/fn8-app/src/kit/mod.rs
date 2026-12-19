//! The shared controls of the screens. A screen never draws its own button, switch or menu:
//! it takes the control from here. Each control has the states of `design/v2/components.css`
//! (rest, hover, press, focus, disabled, selected), works with a click, with Tab and with its
//! keys, shows the focus ring after keyboard input, and has a name for a screen reader.
//!
//! The controls are `RenderOnce` elements with a builder API. Each one takes an
//! [`gpui::ElementId`] that is unique among its siblings, and its callbacks get
//! `(&value, &mut Window, &mut App)`.
//!
//! # API
//!
//! - [`init`]: the key bindings of the kit (Tab, Shift+Tab, the keys of a text input). Call it
//!   once at the start of the app.
//! - [`root`]: the root element of a window: the font, the colors and the Tab order.
//! - [`text`], [`data`]: a visible text. `data` marks a name, a number or a path (the check of
//!   the words skips it). [`StyleExt::type_style`]: a step of the type scale.
//! - [`Button`]: text, icon with text, primary, quiet, large, small; pressed and disabled.
//! - [`IconButton`]: a symbol with no word and a name for a screen reader.
//! - [`Icon`]: a symbol of [`crate::icons::IconName`].
//! - [`Help`]: the help glyph `?`. Its tooltip shows on hover and on keyboard focus.
//! - [`Switch`]: the 2 cells `Off` and `On`.
//! - [`Segmented`]: one value of a few, with the arrow keys.
//! - [`Select`]: a button with the value that opens a [`Menu`] of the values.
//! - [`Menu`]: the `...` menu and the list of a select. [`MenuButton`] opens one.
//! - [`Slider`]: 0 to 100, with the arrow, Page, Home and End keys and the pointer.
//! - [`TextInput`]: one line of text with a caret, a selection, copy, cut and paste.
//! - [`ScrollArea`]: a vertical scroll area with the square 10 px bar that is always visible.
//! - [`ListTabs`]: the tabs `Clips` and `Highlights` of the library sidebar.
//! - [`SnackbarView`]: the snackbar of [`crate::model::Snack`].
//! - [`InfoBar`]: one line with a mark, a title, data, a help glyph and buttons.
//! - [`SizeBadge`]: the size of a clip against its limit.
//! - [`Mark`]: a state as a symbol in a small cell.
//! - [`KeysList`]: the list of the keys of a screen.
//! - [`VirtualGrid`], [`Thumb`], [`ThumbCache`]: a grid that draws only the visible rows, and
//!   thumbnail pictures in a bounded cache.

mod button;
mod grid;
mod help;
mod info;
mod input;
mod menu;
mod scroll;
mod select;
mod slider;
mod switch;

pub use button::{Button, ButtonKind, ButtonSize, Icon, IconButton};
pub(crate) use button::{tip_view, transparent};
pub use grid::{THUMB_CACHE_SIZE, Thumb, ThumbCache, VirtualGrid, grid_columns};
pub use help::{Help, Tip};
pub use info::{InfoBar, KeysList, Mark, MarkKind, SizeBadge, SnackbarView};
pub use input::{TextInput, TextInputEvent};
pub use menu::{Menu, MenuButton, MenuItem};
pub use scroll::ScrollArea;
pub use select::{ListTabs, Select};
pub use slider::Slider;
pub use switch::{Segment, Segmented, Switch};

use std::sync::Arc;

use gpui::{
    App, Div, ElementId, FocusHandle, InteractiveElement as _, KeyBinding, SharedString, Stateful,
    Styled, Text, TextRenderingMode, Window, actions, div, px,
};

use crate::theme::{TypeStyle, font, theme};

actions!(
    fn8_kit,
    [
        /// Move the focus to the next control (Tab).
        FocusNext,
        /// Move the focus to the previous control (Shift+Tab).
        FocusPrev,
    ]
);

/// The key bindings of the kit: Tab and Shift+Tab move the focus, and the keys of
/// [`TextInput`]. Call it once at the start of the app (and of each test).
pub fn init(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("tab", FocusNext, None),
        KeyBinding::new("shift-tab", FocusPrev, None),
    ]);
    // Gray text only: ClearType gives each glyph color fringes (the rule of the gray look).
    cx.set_text_rendering_mode(TextRenderingMode::Grayscale);
    input::bind_keys(cx);
}

/// The root element of a window or of a test view: the background, the text color, the font
/// of the theme, the body type, and the Tab order of [`FocusNext`] and [`FocusPrev`].
///
/// The root holds the focus while no control has it (it is no Tab stop): GPUI sends a key
/// with no focused element only to the root view, so Tab would reach no handler.
pub fn root(id: impl Into<ElementId>, window: &mut Window, cx: &mut App) -> Stateful<Div> {
    let id = id.into();
    let focus = use_focus(&id, window, cx);
    if window.focused(cx).is_none() {
        window.focus(&focus, cx);
    }
    let theme = theme(cx);
    div()
        .id(id)
        .key_context("Fn8")
        .track_focus(&focus)
        .size_full()
        .relative()
        .flex()
        .flex_col()
        .bg(theme.colors.bg)
        .text_color(theme.colors.text)
        .font_family(theme.font.clone())
        .type_style(font::BODY)
        .on_action(|_: &FocusNext, window, cx| window.focus_next(cx))
        .on_action(|_: &FocusPrev, window, cx| window.focus_prev(cx))
}

/// A step of the type scale on any element.
pub trait StyleExt: Styled + Sized {
    /// Set the size, the line height and the weight of `style`.
    fn type_style(self, style: TypeStyle) -> Self {
        self.text_size(px(style.size))
            .line_height(px(style.line))
            .font_weight(style.weight)
    }
}

impl<E: Styled> StyleExt for E {}

/// A visible text of the design (a label, 1 to 3 words). It is a node of the accessibility
/// tree, so the check of the words reads it. `id` is unique among its siblings.
pub fn text(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Text {
    Text::new(id.into(), text.into())
}

/// A visible text that is data: a name, a number, a path or an error of the recorder. The
/// check of the words skips it.
pub fn data(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Text {
    Text::new(data_id(id.into()), text.into())
}

/// The suffix of the ID of a data text, which the check of the words reads.
pub const DATA_SUFFIX: &str = "data";

fn data_id(id: ElementId) -> ElementId {
    ElementId::NamedChild(Arc::new(id), DATA_SUFFIX.into())
}

/// The focus handle of the control `id`, kept while the control is drawn in each frame.
pub(crate) fn use_focus(id: &ElementId, window: &mut Window, cx: &mut App) -> FocusHandle {
    window
        .use_keyed_state(
            ElementId::NamedChild(Arc::new(id.clone()), "focus".into()),
            cx,
            |_, cx| cx.focus_handle(),
        )
        .read(cx)
        .clone()
}

/// A state that a picture shows with no pointer and no key: the gallery of the kit draws each
/// control in each state with it. A screen never sets it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Look {
    /// The state of the pointer and the focus.
    #[default]
    Rest,
    /// The look of the pointer on the control.
    Hover,
    /// The look of a press.
    Press,
    /// The focus ring.
    Focus,
}

/// The ring of `:focus-visible`: 2 px in `--focus`, 2 px outside the border box of a control
/// with a border of `border` px. Only after keyboard input. The control must be `relative`.
pub(crate) fn focus_ring(
    focus: &FocusHandle,
    border: f32,
    look: Look,
    window: &Window,
    cx: &App,
) -> Option<Div> {
    let keyboard = focus.is_focused(window) && window.last_input_was_keyboard();
    if !(keyboard || look == Look::Focus) {
        return None;
    }
    let out = px(-(border + 4.0));
    Some(
        div()
            .absolute()
            .top(out)
            .left(out)
            .right(out)
            .bottom(out)
            .border(px(2.0))
            .border_color(theme(cx).colors.focus),
    )
}

/// The ID `id` with a child name: the parts of a control.
pub(crate) fn child_id(id: &ElementId, name: impl Into<SharedString>) -> ElementId {
    ElementId::NamedChild(Arc::new(id.clone()), name.into())
}

/// The key of a key event, for the controls that read arrow keys.
pub(crate) fn key(event: &gpui::KeyDownEvent) -> Option<&str> {
    let modifiers = event.keystroke.modifiers;
    (!modifiers.control && !modifiers.alt && !modifiers.platform)
        .then_some(event.keystroke.key.as_str())
}
