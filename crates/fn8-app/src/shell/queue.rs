//! The list of the export queue (`Queue.svelte`): the popup above the status bar that the Queue
//! button and `Q` open. The shell builds the view once and draws it while the queue is open.
//! Esc closes it (the shell), and so does a press outside it. A press on the status bar does
//! not: the Queue button there closes it with its click.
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
    model: Entity<AppModel>,
}

impl QueuePopup {
    /// The popup of the queue of `model`.
    pub fn new(model: Entity<AppModel>, _window: &mut Window, _cx: &mut Context<Self>) -> Self {
        Self { model }
    }
}

impl Render for QueuePopup {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme(cx).colors;
        let model = self.model.clone();
        div()
            .id("queue")
            .role(Role::Dialog)
            .aria_label("Queue")
            .occlude()
            .on_mouse_down_out(move |event, window, cx| {
                let bar = window.viewport_size().height - px(size::STATUSBAR_HEIGHT);
                if event.position.y >= bar {
                    return;
                }
                model.update(cx, |model, cx| {
                    if model.popups(cx).queue {
                        model.toggle_queue(cx);
                    }
                });
            })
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
