//! The screens of the app. Each screen is a view in its own module (or folder) and joins the
//! window with 1 line in [`crate::shell::SCREENS`]. WP-GP0F made each file of phase 1 with its
//! slot: a screen package fills only its own files (`docs/workplan/GPUI-KIT.md`).

pub mod editor;
pub mod first_run;
pub mod library;
pub mod settings;

use gpui::{App, IntoElement, ParentElement as _, SharedString, Styled as _, div, px};

use crate::kit::{StyleExt as _, text};
use crate::theme::{font, size, theme};

/// The title of a slot that no package filled yet: 1 word in capitals.
pub fn slot_title(id: &str, title: &str, cx: &App) -> impl IntoElement {
    let c = theme(cx).colors;
    div()
        .px(px(size::SPACE_6))
        .py(px(size::SPACE_3))
        .text_color(c.text_secondary)
        .type_style(font::CAPTION_STRONG)
        .child(text(
            SharedString::from(format!("{id}-title")),
            title.to_uppercase(),
        ))
}
