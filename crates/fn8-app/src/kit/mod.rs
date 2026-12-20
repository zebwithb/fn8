//! The shared controls of the screens. A screen never draws its own button, switch or menu:
//! it takes the control from here. Each control has the states of `design/v2/components.css`
//! (rest, hover, press, focus, disabled, selected), works with a click, with Tab and with its
//! keys, shows the focus ring after keyboard input, and has a name for a screen reader.
//!
//! The controls are `RenderOnce` elements with a builder API, except [`TextInput`] (an entity).
//! A callback gets `(&value, &mut Window, &mut App)`.
//!
//! # The state of a control
//!
//! A control keeps its state (its focus, an open menu, a drag) under its
//! [`gpui::ElementId`] and the IDs of its ancestors. So the ID of a control must be unique in
//! the nearest ancestor that has an ID: a control in a list item never shares its state with
//! the other items only when each item has its own ID ([`VirtualGrid`] gives each cell one).
//!
//! # The keys
//!
//! A control that takes keys for itself (a menu, the list of a select, the key recorder of a
//! later package) sets the key context [`KEY_CAPTURE`]. The bindings of the shell and Tab of
//! the kit exclude it, so `q`, `?`, Esc and Tab reach the control first. A text input has the
//! context `TextInput`: the plain keys of the shell skip it, and Tab moves the focus.
//!
//! The other controls that take a key while they have the focus are of 2 kinds
//! (`Editor.svelte` lines 1329 to 1355):
//!
//! - A control that only presses (a button, an icon button, a help glyph, a switch) sets the
//!   key context [`PRESS`]. A binding of a screen for Space, Enter, Up or Down skips it; Left,
//!   Right, Home, End, Page Up and Page Down reach the screen.
//! - A control that takes the arrows too (a segmented control, a slider, a select, the list
//!   tabs, the number field, and a control of a screen package that moves with the arrows)
//!   sets the key context [`CONTROL`]: a binding of a screen for Space, Enter, an arrow, Home,
//!   End, Page Up or Page Down skips it (`shell::screen_key`).
//!
//! # The motion
//!
//! The kit follows `design/v2/spec.md` section 23 (the times of [`fn8_view::motion`]): the
//! pill of a switch and of a segmented control slides, a menu opens with a shutter, the
//! snackbar slides in and out. [`motion_on`] is false when `ui.motion` is off or Windows
//! reduces motion (the shell sets `App::set_reduce_motion`); then each change is instant. A
//! motion that ended asks for no frame.
//!
//! # API
//!
//! - [`init`]: the key bindings of the kit. Call it once at the start of the app.
//! - [`root`]: the root element of a window: the font, the colors and the Tab order.
//! - [`text`], [`data`]: a visible text. `data` marks a name, a number or a path (the check of
//!   the words skips it). [`StyleExt::type_style`]: a step of the type scale.
//! - [`Button`], [`IconButton`], [`Icon`], [`Help`], [`Switch`], [`Segmented`], [`Select`],
//!   [`Menu`] with [`MenuButton`] and [`MenuHandle`], [`Slider`], [`TextInput`],
//!   [`ScrollArea`], [`ListTabs`], [`PanelTabs`], [`SnackbarView`], [`InfoBar`], [`SizeBadge`],
//!   [`Mark`], [`KeysList`], [`KindTag`].
//! - [`VirtualGrid`], [`Thumb`], [`ThumbCache`]: a grid with sections that draws only the rows
//!   in view, and the thumbnail pictures in a cache that follows the visible cards.
//! - The modules that the screen packages fill: [`card`] (WP-GP5), [`wheel`] (WP-GP8),
//!   [`level`] (WP-GP9). The shared controls that 2 or more screen packages use are the work
//!   of WP-GP0K: [`hatch`], [`bars`], [`keycap`], [`number`], [`findings`], [`update_bar`],
//!   [`lost_bar`], [`speaker_name`] (`docs/workplan/GPUI-KIT.md`).

mod button;
mod grid;
mod help;
mod info;
mod input;
mod menu;
mod motion;
mod scroll;
mod select;
mod slider;
mod switch;
mod tabs;

pub mod bars;
pub mod card;
pub mod findings;
pub mod hatch;
pub mod key_recorder;
pub mod keycap;
pub mod level;
pub mod lost_bar;
pub mod number;
pub mod speaker_name;
pub mod update_bar;
pub mod wheel;

pub use button::{
    BUSY_DESCRIPTION, Button, ButtonKind, ButtonSize, COMPACT_HEIGHT, Icon, IconButton,
};
pub(crate) use button::{tip_view, transparent};
pub use grid::{
    GridHandle, GridSection, THUMB_CACHE_BYTES, THUMB_CACHE_SIZE, Thumb, ThumbCache, VirtualGrid,
    grid_columns,
};
pub use help::{Help, Placement, Tip};
pub use info::{InfoBar, KeysList, KindTag, Mark, MarkKind, SizeBadge, SnackbarView};
pub use input::{Backspace, Delete, InputLook, TextInput, TextInputEvent};
pub use menu::{Menu, MenuButton, MenuHandle, MenuItem};
pub use motion::motion_on;
pub(crate) use motion::{animation as motion_animation, duration as motion_duration};
pub use scroll::ScrollArea;
pub use select::{ListTabs, Select};
pub use slider::Slider;
pub use switch::{Segment, Segmented, Switch};
pub use tabs::PanelTabs;

use std::sync::Arc;

use gpui::{
    App, Bounds, Div, Element, ElementId, FocusHandle, GlobalElementId, InspectorElementId,
    InteractiveElement as _, IntoElement, KeyBinding, LayoutId, ParentElement as _, Pixels,
    SharedString, Stateful, Styled, Text, TextRenderingMode, Window, actions, canvas, div, px,
};

use crate::theme::{TypeStyle, font, theme};

actions!(
    fn8_kit,
    [
        /// Move the focus to the next control (Tab).
        FocusNext,
        /// Move the focus to the previous control (Shift+Tab).
        FocusPrev,
        /// Esc on a help glyph: hide its tip (the next Esc goes on).
        HideTip,
    ]
);

/// The key context of a control that takes each key first (a menu, a key recorder).
pub const KEY_CAPTURE: &str = "KeyCapture";

/// The key context of a focused control that takes Space, Enter, the arrows, Home, End, Page Up
/// or Page Down (`shell::CONTROL_KEYS`): a key of a screen for one of them skips the control.
/// A slider, a segmented control, a select, the list tabs, the number field; a control of a
/// screen package that moves with the arrows sets the same string.
pub const CONTROL: &str = "Control";

/// The key context of a focused control that only presses (a button, an icon button, a help
/// glyph, a switch): a key of a screen for Space, Enter, Up or Down (`shell::PRESS_KEYS`)
/// skips it, and the other keys of [`CONTROL`] reach the screen (Left seeks while `Play` has
/// the focus, as in `Editor.svelte`).
pub const PRESS: &str = "Press";

/// The key context that the shell puts around the open screen while the Keys list or the
/// queue is open (`App.svelte` line 64, `Editor.svelte` line 1312, `Library.svelte` line 612):
/// no key of the screen and no Esc of a text input acts then, so Esc closes the popup first.
pub const POPUP: &str = "Popup";

/// The key bindings of the kit: Tab and Shift+Tab move the focus outside a [`KEY_CAPTURE`]
/// control, and the keys of [`TextInput`]. Call it once at the start of the app (and of each
/// test).
pub fn init(cx: &mut App) {
    let free = Some("!KeyCapture");
    cx.bind_keys([
        KeyBinding::new("tab", FocusNext, free),
        KeyBinding::new("shift-tab", FocusPrev, free),
        // With the Keys list or the queue open, Esc closes the popup first (`App.svelte` line
        // 64 takes Esc on the window before the glyph): the binding does not match then.
        KeyBinding::new(
            "escape",
            HideTip,
            Some(&format!("{} && !{POPUP}", help::HELP_CONTEXT)),
        ),
    ]);
    // Gray text only: ClearType gives each glyph color fringes (the rule of the gray look).
    cx.set_text_rendering_mode(TextRenderingMode::Grayscale);
    input::bind_keys(cx);
}

/// The control that Tab focused asks the nearest [`ScrollArea`] to scroll it into view: the
/// bounds of its focus ring in this frame.
#[derive(Default)]
pub(crate) struct FocusReveal {
    pub(crate) pending: bool,
    pub(crate) rect: Option<Bounds<Pixels>>,
}

impl gpui::Global for FocusReveal {}

/// The areas of each window that a screen declared as a picture in the last frame that drew
/// them ([`picture_area`]), in logical px. The global exists only in a test or a picture run
/// ([`record_picture_areas`]).
#[derive(Default)]
struct PictureAreas(std::collections::HashMap<gpui::WindowId, Vec<Bounds<Pixels>>>);

impl gpui::Global for PictureAreas {}

/// A test or a picture run keeps the picture areas of each frame ([`picture_areas`]). Call it
/// before the first frame. The app never calls it, so the shipped app keeps no list.
pub fn record_picture_areas(cx: &mut App) {
    cx.set_global(PictureAreas::default());
}

/// An area that may have color (a thumbnail, the video, the color wheel): the checks of the
/// look skip its pixels and its painted quads (`tests/gpu_shot.rs`, `tests/look.rs`). Put it as
/// the last child of the `relative` element that holds the picture: it covers that element and
/// takes no pointer and no key. Each other pixel of a screen stays gray (`GPUI.md` rule 4.2).
/// Only the visible part counts (the part in the content mask: a picture scrolled under a bar
/// frees no pixel of the bar), and an area that covers most of the window fails the checks
/// ([`crate::shot::area_failures`]).
pub fn picture_area() -> impl IntoElement {
    canvas(
        |bounds, window, cx| {
            if !cx.has_global::<PictureAreas>() {
                return;
            }
            let visible = bounds.intersect(&window.content_mask().bounds);
            if visible.size.width <= px(0.0) || visible.size.height <= px(0.0) {
                return;
            }
            let id = window.window_handle().window_id();
            cx.global_mut::<PictureAreas>()
                .0
                .entry(id)
                .or_default()
                .push(visible);
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// The picture areas of `window` in device px (x, y, width, height), for the checks of the
/// look ([`crate::shot::hue_failures`], [`crate::shot::scene_failures_in`]), after
/// [`record_picture_areas`] (else none). The list is complete after a frame that drew each view
/// again (`Window::refresh`, then a draw): a cached view that did not draw keeps its areas out
/// of the list.
pub fn picture_areas(window: &Window, cx: &App) -> Vec<crate::shot::Area> {
    let scale = window.scale_factor();
    let id = window.window_handle().window_id();
    cx.try_global::<PictureAreas>()
        .and_then(|areas| areas.0.get(&id))
        .map(|bounds| {
            bounds
                .iter()
                .map(|b| {
                    let x = (f32::from(b.origin.x) * scale).floor().max(0.0);
                    let y = (f32::from(b.origin.y) * scale).floor().max(0.0);
                    let w = (f32::from(b.size.width) * scale).ceil().max(0.0);
                    let h = (f32::from(b.size.height) * scale).ceil().max(0.0);
                    (x as u32, y as u32, w as u32, h as u32)
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The root element of a window or of a test view: the background, the text color, the font
/// of the theme, the body type, and the Tab order of [`FocusNext`] and [`FocusPrev`].
///
/// The root holds the focus while no control has it (it is no Tab stop): GPUI sends a key
/// with no focused element only to the root view, so Tab would reach no handler. Each frame
/// starts the list of the picture areas of the window ([`picture_area`]) again.
pub fn root(id: impl Into<ElementId>, window: &mut Window, cx: &mut App) -> Stateful<Div> {
    let id = id.into();
    let focus = use_focus(&id, window, cx);
    if window.focused(cx).is_none() {
        window.focus(&focus, cx);
    }
    if cx.has_global::<PictureAreas>() {
        let window_id = window.window_handle().window_id();
        cx.global_mut::<PictureAreas>().0.remove(&window_id);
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
        .on_action(|_: &FocusNext, window, cx| {
            window.focus_next(cx);
            cx.set_global(FocusReveal {
                pending: true,
                rect: None,
            });
        })
        .on_action(|_: &FocusPrev, window, cx| {
            window.focus_prev(cx);
            cx.set_global(FocusReveal {
                pending: true,
                rect: None,
            });
        })
        // At the end of each frame (the paint comes after each prepaint): a reveal that no
        // scroll area took ends.
        .child(
            canvas(
                |_, _, _| {},
                |_, _, _, cx| {
                    if cx.try_global::<FocusReveal>().is_some_and(|r| r.pending) {
                        cx.set_global(FocusReveal::default());
                    }
                },
            )
            .absolute()
            .size_0(),
        )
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
/// tree, so the check of the words reads it. `id` is unique in the nearest ancestor with an ID.
pub fn text(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Text {
    Text::new(id.into(), text.into())
}

/// A visible text that is data: a name, a number, a path or an error of the recorder. Its node
/// has the role description [`DATA_ROLE`], so the check of the words skips it (also in a
/// release build, which has no element IDs in the tree).
pub fn data(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Data {
    Data(Text::new(id.into(), text.into()))
}

/// The role description of a data text in the accessibility tree.
pub const DATA_ROLE: &str = "data";

/// A text that is data ([`data`]).
pub struct Data(Text);

impl Element for Data {
    type RequestLayoutState = <Text as Element>::RequestLayoutState;
    type PrepaintState = <Text as Element>::PrepaintState;

    fn id(&self) -> Option<ElementId> {
        Element::id(&self.0)
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        Element::source_location(&self.0)
    }

    fn a11y_role(&self) -> Option<gpui::Role> {
        Element::a11y_role(&self.0)
    }

    fn write_a11y_info(&self, node: &mut gpui::accesskit::Node) {
        Element::write_a11y_info(&self.0, node);
        node.set_role_description(DATA_ROLE);
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        Element::request_layout(&mut self.0, id, inspector_id, window, cx)
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        Element::prepaint(&mut self.0, id, inspector_id, bounds, layout, window, cx)
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        Element::paint(
            &mut self.0,
            id,
            inspector_id,
            bounds,
            layout,
            prepaint,
            window,
            cx,
        );
    }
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
/// After Tab, the ring asks the nearest [`ScrollArea`] to show it.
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
            .border_color(theme(cx).colors.focus)
            .when(keyboard, |el| {
                el.child(
                    canvas(
                        |bounds, _, cx| {
                            if let Some(reveal) = cx.try_global::<FocusReveal>()
                                && reveal.pending
                            {
                                cx.set_global(FocusReveal {
                                    pending: true,
                                    rect: Some(bounds),
                                });
                            }
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .size_full(),
                )
            }),
    )
}

use gpui::prelude::FluentBuilder as _;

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
