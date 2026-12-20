//! The line at the bottom of each screen (`.statusbar`): the screen name, one data item, the
//! Queue button and the Keys button (`StatusBar.svelte`, `design/v2/spec.md` section 15.8). A
//! data item with a folder is a button that opens the folder (`Library.svelte` line 992).

use std::path::PathBuf;

use fn8_types::events::RecorderState;
use fn8_ui::{ExportState, QueuedExport};
use gpui::{
    AnyElement, App, Context, Entity, FocusHandle, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, Window, div, prelude::FluentBuilder as _, px,
};

use crate::icons::IconName;
use crate::kit::{
    self, Button, ButtonKind, ButtonSize, Icon, Look, StyleExt as _, data, text, tip_view,
    transparent,
};
use crate::model::{AppModel, PartKind};
use crate::theme::{font, size, theme};

/// The state of the Queue button: what runs or waits, else the failed or the done jobs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QueueView {
    /// Nothing in the queue.
    None,
    /// Jobs run or wait: their count and the percent of the running job.
    Todo { count: usize, percent: u32 },
    /// Jobs wait for the game to end (`Wait for game`).
    Waiting { count: usize },
    /// Failed jobs.
    Failed { count: usize },
    /// Done jobs.
    Done { count: usize },
}

impl QueueView {
    /// The view of `jobs`. `waiting`: `Wait for game` is on and a game records.
    pub fn of(jobs: &[QueuedExport], waiting: bool) -> Self {
        let running: Vec<_> = jobs
            .iter()
            .filter(|job| matches!(job.state, ExportState::Running { .. }))
            .collect();
        let count = |f: fn(&ExportState) -> bool| jobs.iter().filter(|job| f(&job.state)).count();
        let queued = count(|state| matches!(state, ExportState::Queued));
        let failed = count(|state| matches!(state, ExportState::Failed { .. }));
        let done = count(|state| {
            matches!(
                state,
                ExportState::Done { .. } | ExportState::Transcribed { .. }
            )
        });
        let percent = match running.first().map(|job| &job.state) {
            Some(ExportState::Running {
                done_ms, total_ms, ..
            }) if *total_ms > 0 => ((*done_ms as f64 / *total_ms as f64) * 100.0).round() as u32,
            _ => 0,
        };
        if running.is_empty() && queued > 0 && waiting {
            QueueView::Waiting { count: queued }
        } else if running.len() + queued > 0 {
            QueueView::Todo {
                count: running.len() + queued,
                percent,
            }
        } else if failed > 0 {
            QueueView::Failed { count: failed }
        } else if done > 0 {
            QueueView::Done { count: done }
        } else {
            QueueView::None
        }
    }

    /// The name of the Queue button for a screen reader.
    pub fn name(&self, running: usize) -> String {
        match self {
            QueueView::None => "Queue: no exports".into(),
            QueueView::Todo { count, percent } => {
                format!(
                    "Queue: {running} running, {} queued, {percent}%",
                    count - running
                )
            }
            QueueView::Waiting { count } => {
                format!("Queue: {count} queued, waiting for the game")
            }
            QueueView::Failed { count } => format!("Queue: {count} failed"),
            QueueView::Done { count } => format!("Queue: {count} done"),
        }
    }
}

/// The status bar of the window: the word of the screen, one data item, the Queue button and
/// the Keys button. It draws again only when the jobs, the popups, the status or the config
/// change.
pub struct StatusBar {
    model: Entity<AppModel>,
    mode: SharedString,
    data: Option<SharedString>,
    folder: Option<PathBuf>,
    keys: bool,
    /// The focus handle of the Queue button: the shell gives the focus back to it after a
    /// close of the queue that it opened.
    queue_button: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl StatusBar {
    /// The status bar of `model`; `queue_button` is the focus handle of its Queue button.
    pub fn new(model: Entity<AppModel>, queue_button: FocusHandle, cx: &mut Context<Self>) -> Self {
        let subscriptions = [
            PartKind::Jobs,
            PartKind::Popups,
            PartKind::Status,
            PartKind::Config,
        ]
        .into_iter()
        .map(|kind| AppModel::observe(&model, kind, cx, |_, cx| cx.notify()))
        .collect();
        Self {
            model,
            mode: SharedString::default(),
            data: None,
            folder: None,
            keys: true,
            queue_button,
            _subscriptions: subscriptions,
        }
    }

    /// The screen has the Queue and the Keys buttons (`keys`).
    pub fn set_screen(&mut self, keys: bool, cx: &mut Context<Self>) {
        if self.keys != keys {
            self.keys = keys;
            cx.notify();
        }
    }

    /// The word of the screen (for example `Settings`), the data item after it, and the
    /// folder that a click on the data item opens.
    pub fn set_item(
        &mut self,
        mode: SharedString,
        data: Option<SharedString>,
        folder: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        if self.mode != mode || self.data != data || self.folder != folder {
            self.mode = mode;
            self.data = data;
            self.folder = folder;
            cx.notify();
        }
    }

    /// The data item: plain data, or with a folder a button `Open folder` (`.link.path`).
    fn item(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let value = self.data.clone()?;
        let Some(folder) = self.folder.clone() else {
            return Some(data("statusbar-data", value).into_any_element());
        };
        let c = theme(cx).colors;
        let id = gpui::ElementId::from("statusbar-folder");
        let focus = kit::use_focus(&id, window, cx);
        let ring = kit::focus_ring(&focus, 0.0, Look::Rest, window, cx);
        let model = self.model.clone();
        Some(
            div()
                .id(id)
                .debug_selector(|| "statusbar-folder".into())
                .role(Role::Button)
                .aria_label("Open folder")
                .key_context(kit::PRESS)
                .track_focus(&focus.tab_stop(true))
                .relative()
                .flex()
                .items_center()
                .min_w_0()
                .border_b(px(size::LINE))
                .border_color(c.stroke_control)
                .bg(transparent())
                .cursor_pointer()
                .hover(|s| s.border_color(c.text).text_color(c.text))
                .tooltip(|_, cx| tip_view("Open folder".into(), cx))
                .on_click(move |_, _, cx| {
                    let folder = folder.clone();
                    model.update(cx, |model, cx| model.open_folder(folder, cx));
                })
                .child(data("statusbar-data", value))
                .children(ring)
                .into_any_element(),
        )
    }
}

impl Render for StatusBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let item = self.item(window, cx);
        let c = theme(cx).colors;
        let model = self.model.read(cx);
        let wait_for_game = model
            .config(cx)
            .is_some_and(|config| config.ui.wait_for_game);
        let game = matches!(
            model.status(cx),
            Some(Some(status)) if matches!(status.state, RecorderState::Buffering | RecorderState::Saving)
                && status.game.is_some()
        );
        let jobs = model.jobs(cx);
        let queue = QueueView::of(jobs, wait_for_game && game);
        let running = jobs
            .iter()
            .filter(|job| matches!(job.state, ExportState::Running { .. }))
            .count();
        let popups = model.popups(cx);
        let queue_model = self.model.clone();
        let keys_model = self.model.clone();
        let failed = matches!(queue, QueueView::Failed { .. });
        let queue_button = Button::new("queue", "Queue")
            .with_focus(self.queue_button.clone())
            .size(ButtonSize::Small)
            .hint("Q")
            .title("Queue (Q)")
            .aria(queue.name(running))
            .expanded(popups.queue)
            .when(failed, |b| b.kind(ButtonKind::Primary))
            .map(|b| {
                queue_parts(&queue, failed, cx)
                    .into_iter()
                    .fold(b, Button::extra)
            })
            .on_click(move |_, _, cx| queue_model.update(cx, |model, cx| model.toggle_queue(cx)));
        let keys_button = Button::new("keys", "Keys")
            .size(ButtonSize::Small)
            .hint("?")
            .expanded(popups.keys)
            .on_click(move |_, _, cx| keys_model.update(cx, |model, cx| model.toggle_keys(cx)));
        div()
            .id("statusbar")
            .debug_selector(|| "statusbar".into())
            .w_full()
            .role(Role::Status)
            .aria_label(self.mode.clone())
            .flex()
            .flex_none()
            .items_center()
            .gap(px(size::SPACE_4))
            .h(px(size::STATUSBAR_HEIGHT))
            .pr(px(size::SPACE_2))
            .border_t(px(size::LINE))
            .border_color(c.stroke)
            .bg(c.surface)
            .text_color(c.text_secondary)
            .type_style(font::CAPTION)
            .whitespace_nowrap()
            .child(
                div()
                    .flex()
                    .items_center()
                    .self_stretch()
                    .px(px(size::SPACE_3))
                    .bg(c.inv)
                    .text_color(c.on_inv)
                    .type_style(font::CAPTION_STRONG)
                    .font_weight(FontWeight::BOLD)
                    .child(text("statusbar-mode", self.mode.to_uppercase())),
            )
            .children(item)
            .when(self.keys, |el| {
                el.child(
                    div()
                        .flex()
                        .items_center()
                        .ml_auto()
                        .child(queue_button)
                        .child(keys_button),
                )
            })
    }
}

/// The data of the Queue button after its word: the count, the meter and the percent; or a
/// symbol and a count. `inverse`: the button is inverse (a failed job), so the symbol takes
/// `--on-inv`.
fn queue_parts(queue: &QueueView, inverse: bool, cx: &App) -> Vec<AnyElement> {
    let c = theme(cx).colors;
    let count = |n: usize| data("queue-count", n.to_string()).into_any_element();
    let fg = if inverse { c.on_inv } else { c.text };
    let icon = |name: IconName| Icon::new(name, fg).into_any_element();
    match *queue {
        QueueView::None => Vec::new(),
        QueueView::Todo { count: n, percent } => vec![
            count(n),
            div()
                .w(px(56.0))
                .h(px(8.0))
                .border(px(size::LINE))
                .border_color(c.stroke_control)
                .bg(c.sunken)
                .child(
                    div()
                        .h_full()
                        .w(gpui::relative(percent.min(100) as f32 / 100.0))
                        .bg(c.text),
                )
                .into_any_element(),
            data("queue-percent", format!("{percent}%")).into_any_element(),
        ],
        QueueView::Waiting { count: n } => vec![count(n), icon(IconName::More)],
        QueueView::Failed { count: n } => vec![icon(IconName::Cross), count(n)],
        QueueView::Done { count: n } => vec![icon(IconName::Check), count(n)],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_queue() {
        assert_eq!(QueueView::of(&[], false), QueueView::None);
        assert_eq!(QueueView::None.name(0), "Queue: no exports");
    }
}
