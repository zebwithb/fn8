//! Settings > PC check (`Settings.svelte`, `current === "PC check"`; `design/v2/spec.md`
//! section 21.4): the row `Last run` with `Run`, the row `Found` with the count of each level,
//! and the list of the findings, the worst first. A run cannot fail (`AppState::pc_check`
//! gives a check), so the info bar `PC check failed` of the spec never shows.
//!
//! The model holds the check (`PartKind::Pc`): `Run` calls
//! `AppModel::run_pc_check`, which is a real call of the PC (`Not in demo` in the demo). The
//! button of a finding opens Settings > Save on the change of the key, or a page of the
//! Windows settings through the gate.

use fn8_ui::PcCheck;
use fn8_view::logs::press_time;
use fn8_view::pc_check::{
    FindingAction, LEVELS, TIP_FOUND, TIP_LAST_RUN, TITLE_RUN, count_findings,
};
use gpui::{
    AnyElement, App, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Window,
    div, prelude::FluentBuilder as _, px,
};

use super::{Section, row};
use crate::kit::findings::{Findings, mark_kind};
use crate::kit::{Button, Help, Mark, MarkKind, data, text, tip_view};
use crate::model::{AppModel, PartKind, RealCall, local_now};
use crate::shell::{AppView, Route};
use crate::theme::{size, theme};

/// The width of `Run` and `Running` (`.pc-run`): the time at its left does not move.
pub const RUN_WIDTH: f32 = 80.0;

/// The state of the row `Last run` (`data-pc-run`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunState {
    /// At rest: `Run`.
    Idle,
    /// A run is in progress, and an older result exists: `Running`.
    Running,
    /// The first run after the start of the app is in progress: `Running`, no time.
    First,
}

impl RunState {
    /// The state of the check `check` with a run in progress or not.
    pub fn of(check: Option<&PcCheck>, running: bool) -> Self {
        match (check, running) {
            (None, _) => RunState::First,
            (Some(_), true) => RunState::Running,
            (Some(_), false) => RunState::Idle,
        }
    }
}

/// The section PC check.
pub struct PcCheckSection {
    model: Entity<AppModel>,
    app: Entity<AppView>,
    _observe: Subscription,
}

impl Section for PcCheckSection {
    fn new(
        model: Entity<AppModel>,
        app: Entity<AppView>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let observe = AppModel::observe(&model, PartKind::Pc, cx, |_, cx| cx.notify());
        Self {
            model,
            app,
            _observe: observe,
        }
    }
}

/// `Run` and `Retry`: one run at a time; a click on `Running` does nothing.
fn run(model: &Entity<AppModel>, cx: &mut App) {
    let pc = model.read(cx).pc(cx);
    if RunState::of(pc.check.as_ref(), pc.running) == RunState::Idle {
        model.update(cx, |model, cx| model.run_pc_check(cx));
    }
}

impl PcCheckSection {
    /// The button of a finding: `Change key` opens Settings > Save with the row `Key` in the
    /// state of `Change`; `Open` opens the page of the Windows settings.
    fn act(&self, action: &FindingAction, window: &mut Window, cx: &mut App) {
        match *action {
            FindingAction::Key { .. } => {
                let route = Route::Settings {
                    section: Some("save".into()),
                    test: false,
                    change: true,
                };
                self.app
                    .update(cx, |app, cx| app.navigate(route, window, cx));
            }
            FindingAction::Windows { page, .. } => {
                // A failure changes nothing on the screen (`PcFindings.svelte` line 21).
                self.model.update(cx, |model, cx| {
                    let task = model.real(RealCall::OpenWindowsSettings, cx, move |app| {
                        app.open_windows_settings(page)
                    });
                    if let Some(task) = task {
                        cx.spawn(async move |_, _| {
                            if let Err(error) = task.await {
                                tracing::warn!("{error}");
                            }
                        })
                        .detach();
                    }
                });
            }
        }
    }

    /// The row `Found`: the name, the help glyph and a cell for each level.
    fn found_head(&self, check: Option<&PcCheck>, cx: &App) -> impl IntoElement {
        let c = theme(cx).colors;
        let levels = check.map(|check| {
            let counts = count_findings(&check.findings);
            let cells = LEVELS.iter().zip(counts).map(|(meta, count)| {
                let id = SharedString::from(format!("pc-level-{}", meta.attr));
                let title = SharedString::from(meta.title);
                let kind = mark_kind(meta);
                // A level with no finding: an empty frame with a gray symbol, and no node (the
                // count and the word next to it say it: `.pc-level[data-count="0"] .mark`).
                let mark = if count > 0 {
                    Mark::new(format!("{id}-mark"), kind).label(meta.word)
                } else {
                    Mark::new(format!("{id}-mark"), kind)
                        .empty(true)
                        .decorative()
                };
                div()
                    .id(id.clone())
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .whitespace_nowrap()
                    .when(count == 0, |el| el.text_color(c.text_tertiary))
                    .tooltip(move |_, cx| tip_view(title.clone(), cx))
                    .child(mark)
                    .child(data(format!("{id}-count"), count.to_string()))
                    .child(text(format!("{id}-word"), meta.word))
            });
            div()
                .id("pc-levels")
                .role(Role::Group)
                .aria_label("Findings by level")
                .flex()
                .flex_none()
                .items_center()
                .gap(px(size::SPACE_4))
                .children(cells)
        });
        div()
            .id("pc-found")
            .flex()
            .items_center()
            .justify_between()
            .gap(px(size::SPACE_6))
            .min_h(px(44.0))
            .border_b(px(size::LINE))
            .border_color(c.stroke_control)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(size::SPACE_2))
                    .child(text("pc-found-name", "Found"))
                    .child(Help::new("pc-found-help", "Found", TIP_FOUND)),
            )
            .children(levels)
    }
}

/// The place of the list with no finding (`.pc-empty`): `Checking` or `Nothing found`.
fn empty_line(kind: MarkKind, word: &'static str, cx: &App) -> AnyElement {
    let c = theme(cx).colors;
    div()
        .id("pc-empty")
        .role(Role::Status)
        .aria_label(word)
        .flex()
        .items_center()
        .gap(px(size::SPACE_3))
        .h(px(44.0))
        .px(px(size::SPACE_2))
        .border_b(px(size::LINE))
        .border_color(c.stroke)
        .text_color(c.text_secondary)
        .child(Mark::new("pc-empty-mark", kind))
        .child(text("pc-empty-text", word))
        .into_any_element()
}

impl Render for PcCheckSection {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme(cx).colors;
        let pc = self.model.read(cx).pc(cx).clone();
        let state = RunState::of(pc.check.as_ref(), pc.running);
        let busy = state != RunState::Idle;
        let (now, offset) = local_now();

        let m = self.model.clone();
        // Not disabled during a run: the focus stays on the button, and the busy button takes
        // no click (spec section 21.4 rule 3); the time at its left does not move.
        let button = Button::new("pc-run", if busy { "Running" } else { "Run" })
            .aria("Run PC check")
            .title(TITLE_RUN)
            .busy(busy)
            .min_width(px(RUN_WIDTH))
            .on_click(move |_, _, cx| run(&m, cx));
        let last_run = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .when_some(pc.check.as_ref(), |el, check| {
                el.child(
                    div()
                        .text_color(c.text_tertiary)
                        .child(data("pc-last-run", press_time(check.at_ms, now, offset))),
                )
            })
            .child(button);

        let list = match pc.check.as_ref() {
            None => empty_line(MarkKind::Wait, "Checking", cx),
            Some(check) if check.findings.is_empty() => {
                empty_line(MarkKind::Ok, "Nothing found", cx)
            }
            Some(check) => {
                let this = cx.entity();
                Findings::new("pc-list", &check.findings)
                    .on_action(move |action, window, cx| {
                        let action = *action;
                        let section = this.clone();
                        section.update(cx, |section, cx| section.act(&action, window, cx));
                    })
                    .into_any_element()
            }
        };

        div()
            .flex()
            .flex_col()
            .child(row("last-run", "Last run", TIP_LAST_RUN, last_run, cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(self.found_head(pc.check.as_ref(), cx))
                    .child(list),
            )
    }
}
