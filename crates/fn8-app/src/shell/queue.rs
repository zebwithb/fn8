//! The list of the export queue (`Queue.svelte`): the popup above the status bar that the Queue
//! button and `Q` open.
//!
//! # The contract of the popup
//!
//! 1. The shell builds the view at the first open ([`QueuePopup::new`]) and keeps it. `new`
//!    runs inside an update of the [`AppView`]: do not read or update `app` there.
//! 2. The shell calls [`QueuePopup::shown`] at each open (`true`) and each close (`false`). At
//!    an open the popup takes the focus (`Queue.svelte` line 168: the first job, else the
//!    first button of the head, else the popup); the base gives it to the root of the popup.
//!    `shown` also runs inside an update of the [`AppView`]: do not read or update `app` there.
//! 3. Esc and `Q` (the keys of the shell) close it, and so does a press outside it above the
//!    status bar. A press on the status bar does not: the Queue button there closes it with
//!    its click.
//! 4. At a close the shell moves the focus, not the popup: to the Queue button when the
//!    button had the focus at the open, the focus is in the popup and a key closed the queue
//!    (the rule of this app), else to the open screen.
//! 5. After a close the shell keeps the popup for its close motion (`Queue.svelte` line 194,
//!    `out:shutter`), then removes it. The popup draws then with `shown(false)`: it takes no
//!    pointer and no focus. While `!is_open()`, draw no click handler and no Tab stop. The
//!    open has the shutter too.
//! 6. The popup is outside the key context `Popup` of the screen: `Q`, `?`, Esc, Ctrl+1 and
//!    Ctrl+, act in it. It sets no `kit::KEY_CAPTURE`; a row that moves with the arrows sets
//!    `kit::CONTROL`.
//! 7. A done job opens the editor from a handler of the popup (`Queue.svelte` line 82):
//!    `self.app.update(cx, |app, cx| app.navigate(Route::Editor { path }, window, cx))`.
//!
//! Slot of WP-GP13: until that package fills it, the popup shows its title only.

use gpui::{
    App, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, px,
};

use crate::kit::{StyleExt as _, text};
use crate::model::AppModel;
use crate::shell::AppView;
use crate::theme::{font, size, theme};

/// The popup of the export queue.
pub struct QueuePopup {
    model: Entity<AppModel>,
    _app: Entity<AppView>,
    focus: FocusHandle,
    /// The queue is open (not its close motion).
    open: bool,
}

impl QueuePopup {
    /// The popup of the queue of `model` in the window of `app`. It runs inside an update of
    /// the app view: do not read or update `app` here.
    pub fn new(
        model: Entity<AppModel>,
        app: Entity<AppView>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            model,
            _app: app,
            focus: cx.focus_handle(),
            open: false,
        }
    }

    /// The queue opens (`true`: take the focus) or closes (`false`: the close motion follows,
    /// and the shell moves the focus).
    pub fn shown(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.open = open;
        if open {
            window.focus(&self.focus, cx);
        }
        cx.notify();
    }

    /// The queue is open (not its close motion).
    pub fn is_open(&self) -> bool {
        self.open
    }
}

impl Focusable for QueuePopup {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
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
            .when(self.open, |el| {
                el.track_focus(&self.focus)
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
