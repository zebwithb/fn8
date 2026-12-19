//! The list of the export queue (`Queue.svelte`): the popup above the status bar that the Queue
//! button and `Q` open. The shell builds the view once and draws it while the queue is open.
//!
//! Slot of WP-GP13: until that package fills it, the popup shows its title only.

use gpui::{
    Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Render, Role,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

use crate::kit::{StyleExt as _, text};
use crate::model::AppModel;
use crate::theme::{font, size, theme};

/// The popup of the export queue.
pub struct QueuePopup {
    _model: Entity<AppModel>,
}

impl QueuePopup {
    /// The popup of the queue of `model`.
    pub fn new(model: Entity<AppModel>, _window: &mut Window, _cx: &mut Context<Self>) -> Self {
        Self { _model: model }
    }
}

impl Render for QueuePopup {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme(cx).colors;
        div()
            .id("queue")
            .role(Role::Dialog)
            .aria_label("Queue")
            .occlude()
            .flex()
            .flex_col()
            .min_w(px(320.0))
            .py(px(size::SPACE_2))
            .px(px(size::SPACE_3))
            .border(px(size::LINE))
            .border_color(c.stroke_control)
            .bg(c.surface_raised)
            .text_color(c.text_secondary)
            .type_style(font::CAPTION_STRONG)
            .child(text("queue-title", "QUEUE"))
    }
}
