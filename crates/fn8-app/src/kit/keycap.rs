//! The keycap (`.keycap`, `.keycap--hero`): the look of a key, normal and hero size, with the
//! listening and the pressed state. WP-GP9 (its key recorder is in a file of its own of WP-GP9)
//! and WP-GP12 use it.
//!
//! It only draws: it takes no focus and no key. The text is data (a key name such as `F8` or
//! `Ctrl+Shift+F8`, from `fn8_types::config::key_label` and `fn8_view::format`), so the check
//! of the words skips it. The states (`KeyRecorder.svelte`, `FirstRun.svelte`):
//!
//! - [`KeycapState::Rest`]: a frame in `--text` with a thick bottom edge, on `--control`.
//! - [`KeycapState::Listening`]: a dashed frame and `--text-secondary` (the recorder waits for
//!   a key, or a key test runs).
//! - [`KeycapState::Pressed`]: inverse (the first run got the key).
//!
//! [`Keycap::dim`] is the `.dim` text of a key that is off or has no effect now.

use gpui::{
    App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, px,
};

use super::{StyleExt as _, child_id, data};
use crate::theme::{font, size, theme};

/// The bottom edge of a normal keycap.
const BOTTOM: f32 = 3.0;
/// The bottom edge of a hero keycap.
const HERO_BOTTOM: f32 = 8.0;
/// The least width of a normal keycap.
const MIN_WIDTH: f32 = 40.0;
/// The least width of a hero keycap.
const HERO_MIN_WIDTH: f32 = 128.0;
/// The height of a hero keycap.
const HERO_HEIGHT: f32 = 96.0;

/// The state of a keycap.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum KeycapState {
    /// The key.
    #[default]
    Rest,
    /// The recorder waits for a key (`.keycap--listening`).
    Listening,
    /// The key came (`.keycap--pressed`).
    Pressed,
}

impl KeycapState {
    /// The word of the state for a screen reader (the description of the keycap).
    pub const fn word(self) -> &'static str {
        match self {
            KeycapState::Rest => "Key",
            KeycapState::Listening => "Listening",
            KeycapState::Pressed => "Pressed",
        }
    }
}

/// The look of a key with its name.
#[derive(IntoElement)]
pub struct Keycap {
    id: ElementId,
    label: SharedString,
    hero: bool,
    state: KeycapState,
    dim: bool,
}

impl Keycap {
    /// A keycap that shows `label`, for example `F8`.
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            hero: false,
            state: KeycapState::Rest,
            dim: false,
        }
    }

    /// The hero size of the first run (`.keycap--hero`): 128 x 96 px, the display type.
    pub fn hero(mut self) -> Self {
        self.hero = true;
        self
    }

    /// The state: rest, listening or pressed.
    pub fn state(mut self, state: KeycapState) -> Self {
        self.state = state;
        self
    }

    /// The dim text (`.dim`): the key is off or has no effect now. A listening keycap is
    /// never dim.
    pub fn dim(mut self, dim: bool) -> Self {
        self.dim = dim;
        self
    }
}

impl RenderOnce for Keycap {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = theme(cx).colors;
        let (border, bg, fg) = match self.state {
            KeycapState::Pressed => (c.inv, c.inv, c.on_inv),
            KeycapState::Listening => (c.text, c.control, c.text_secondary),
            KeycapState::Rest if self.dim => (c.text, c.control, c.text_tertiary),
            KeycapState::Rest => (c.text, c.control, c.text),
        };
        let side = if self.hero {
            size::LINE_STRONG
        } else {
            size::LINE
        };
        div()
            .id(self.id.clone())
            .role(Role::Label)
            .aria_label(self.label.clone())
            .aria_description(self.state.word())
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .px(px(size::SPACE_2))
            .border(px(side))
            .border_color(border)
            .bg(bg)
            .text_color(fg)
            .when(self.state == KeycapState::Listening, |el| {
                el.border_dashed()
            })
            .map(|el| {
                if self.hero {
                    el.min_w(px(HERO_MIN_WIDTH))
                        .h(px(HERO_HEIGHT))
                        .border_b(px(HERO_BOTTOM))
                        .type_style(font::DISPLAY)
                } else {
                    el.min_w(px(MIN_WIDTH))
                        .h(px(size::CONTROL_HEIGHT))
                        .border_b(px(BOTTOM))
                        .type_style(font::BODY_STRONG)
                }
            })
            .child(data(child_id(&self.id, "key"), self.label))
    }
}
