//! The part of the editor at the end of the header (`Editor.svelte` lines 1693 to 1708,
//! `design/v2/spec.md` sections 16.5 and 20.7): `Keep` of a clip of the list Highlights and
//! `Copy` with what it gives (the original, the edited version, or a Save with a copy). It
//! shares the versions of the clip with the tab `Export` ([`super::panel`]) through
//! [`EditorState::versions`], and the rules of the versions through the free functions of
//! [`super::panel`].
//!
//! `Copy` (Ctrl+C, `copyNow`): with nothing to save or a saved clip, the current version goes
//! to the clipboard at once (`copy_clip`); with edits that are not saved, 1 Save job with a
//! copy; while a Save of these edits waits or runs, no second job: the window copies the clip
//! at its end. While the job of a copy waits or runs, the button shows it and does nothing, and
//! the snackbar `Copy queued` has `Cancel`. The end of that job shows its snackbar here.

use std::rc::Rc;

use fn8_ui::types::{ClipCopy, ExportState, QueuedExport};
use fn8_view::versions::{Copies, SaveState, copies_for};
use gpui::{
    App, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    Styled as _, Subscription, Window, div, prelude::FluentBuilder as _, px,
};

use super::panel::{
    after_flush, copied, copied_snack, failure_snack, keep_now, listed, main_state, percent_of,
    queue_save, show,
};
use super::state::CopyWait;
use super::{EditorEvent, EditorOrder, EditorPart, EditorState};
use crate::icons::IconName;
use crate::kit::Button;
use crate::model::{AppModel, PartKind, Snack, SnackAction, done_snack};
use crate::shell::AppView;
use crate::theme::size;

/// The `title` of `Copy` for what it gives (spec section 16.5, `COPY_TITLES`).
pub fn copy_title(copies: Copies) -> &'static str {
    match copies {
        Copies::Original => "Copy the original (Ctrl+C)",
        Copies::Edited => "Copy the edited version (Ctrl+C)",
        Copies::Save => "Save, then copy (Ctrl+C)",
    }
}

/// The part of the editor for `Keep` and `Copy` at the end of the header.
pub struct SavePart {
    model: Entity<AppModel>,
    _app: Entity<AppView>,
    state: Entity<EditorState>,
    /// `Keep` moved the clip: the button shows `Kept` (spec section 20.7 rule 7).
    kept: bool,
    /// The job that Copy waits for was in the list of the queue once: a job that is gone
    /// after that ended (a job that the list does not have yet still waits).
    wait_seen: bool,
    _subscriptions: Vec<Subscription>,
}

impl EditorPart for SavePart {
    fn new(
        model: Entity<AppModel>,
        app: Entity<AppView>,
        state: Entity<EditorState>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscriptions = vec![
            cx.subscribe(&state, |this, state, event, cx| match event {
                EditorEvent::Clip if state.read(cx).card().is_none() => {
                    this.kept = false;
                    this.wait_seen = false;
                    cx.notify();
                }
                EditorEvent::Moved { .. } => {
                    this.kept = true;
                    cx.notify();
                }
                EditorEvent::Order(EditorOrder::Copy) => this.copy_now(cx),
                EditorEvent::Order(EditorOrder::Keep) => this.keep(cx),
                EditorEvent::Clip
                | EditorEvent::Card
                | EditorEvent::Loaded
                | EditorEvent::Edits
                | EditorEvent::Target
                | EditorEvent::Versions => cx.notify(),
                _ => {}
            }),
            AppModel::observe(&model, PartKind::Jobs, cx, |this, cx| this.on_jobs(cx)),
        ];
        Self {
            model,
            _app: app,
            state,
            kept: false,
            wait_seen: false,
            _subscriptions: subscriptions,
        }
    }
}

impl SavePart {
    /// The Save job that Copy waits for, while it waits or runs (`copyJob`).
    fn copy_job<'a>(&self, cx: &'a App) -> Option<&'a QueuedExport> {
        let wait = self.state.read(cx).versions().copy_wait?;
        self.model.read(cx).jobs(cx).iter().find(|job| {
            job.id == wait.id
                && matches!(job.state, ExportState::Queued | ExportState::Running { .. })
        })
    }

    /// `Keep` (K): only for a clip of the list Highlights.
    fn keep(&mut self, cx: &mut Context<Self>) {
        if listed(self.state.read(cx)) {
            keep_now(&self.model, &self.state, cx).detach();
        }
    }

    /// Copy waits for the Save job `id` (spec section 16.5 rules 2 and 3, `waitForCopy`): the
    /// button shows the wait, and the snackbar `Copy queued` has `Cancel`. `by_window`: the job
    /// has no copy of its own, so the window copies at its end.
    fn wait_for_copy(&mut self, id: u64, by_window: bool, cx: &mut Context<Self>) {
        self.wait_seen = false;
        self.state.update(cx, |state, cx| {
            state.update_versions(
                |versions| {
                    versions.copy_wait = Some(CopyWait {
                        id,
                        window: by_window,
                    });
                },
                cx,
            );
        });
        let model = self.model.clone();
        let mut snack = Snack::new(Some(IconName::More), "Copy queued");
        snack.action = Some(SnackAction::new(
            "Cancel",
            Rc::new(move |_, cx| {
                model
                    .read(cx)
                    .call(cx, move |app| app.cancel_export_job(id))
                    .detach();
            }),
        ));
        self.model.update(cx, |model, cx| {
            model.claim_job(id);
            model.show_snack(snack, cx);
        });
        self.on_jobs(cx);
    }

    /// `Copy` of the header (Ctrl+C, `copyNow`).
    fn copy_now(&mut self, cx: &mut Context<Self>) {
        if self.copy_job(cx).is_some() {
            return;
        }
        let state = self.state.read(cx);
        let (Some(source), Some(target)) = (state.clip().cloned(), state.target().copied()) else {
            return;
        };
        let Some(main) = main_state(state, self.model.read(cx).jobs(cx)) else {
            return;
        };
        match (main.state, main.save_job) {
            (SaveState::Saved | SaveState::Nothing, _) => {
                let path = source.path.clone();
                let copy = after_flush(&self.model, &self.state, cx, move |app| {
                    app.copy_clip(&path, Some(target))
                });
                cx.spawn(async move |this, cx| {
                    let done = copy.await;
                    this.update(cx, |this, cx| match done {
                        Ok(ClipCopy::Queued { id }) => this.wait_for_copy(id, false, cx),
                        Ok(ClipCopy::Copied { path }) => {
                            let snack = if path == source.path {
                                copied_snack(&this.state, source.bytes, source.limit_bytes)
                            } else {
                                copied()
                            };
                            show(&this.model, snack, cx);
                        }
                        Err(error) => show(&this.model, failure_snack(&error), cx),
                    })
                    .ok();
                })
                .detach();
            }
            (SaveState::Queued | SaveState::Running, Some(job)) => {
                self.wait_for_copy(job.id, true, cx);
            }
            _ => {
                let add = queue_save(&self.model, &self.state, true, cx);
                cx.spawn(async move |this, cx| {
                    let added = add.await;
                    this.update(cx, |this, cx| match added {
                        Ok(Some(id)) => this.wait_for_copy(id, false, cx),
                        Ok(None) => {}
                        Err(error) => show(&this.model, failure_snack(&error), cx),
                    })
                    .ok();
                })
                .detach();
            }
        }
    }

    /// The end of the Save job that Copy waits for (spec section 16.5 rule 5): the snackbar of
    /// its result. A job with no copy of its own gets its copy from this window. A failure or a
    /// cancel changes no clipboard.
    fn on_jobs(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        let Some(wait) = self.state.read(cx).versions().copy_wait else {
            return;
        };
        let job = self
            .model
            .read(cx)
            .jobs(cx)
            .iter()
            .find(|job| job.id == wait.id)
            .cloned();
        match job.as_ref().map(|job| &job.state) {
            Some(ExportState::Queued | ExportState::Running { .. }) => {
                self.wait_seen = true;
                return;
            }
            None if !self.wait_seen => return,
            _ => {}
        }
        self.state.update(cx, |state, cx| {
            state.update_versions(|versions| versions.copy_wait = None, cx);
        });
        let Some(job) = job else {
            return;
        };
        match &job.state {
            ExportState::Done { clip, copied } if wait.window && !copied => {
                let (made, path) = ((**clip).clone(), job.clip_path.clone());
                let task = self.model.read(cx).call(cx, move |app| {
                    app.copy_to_clipboard(std::slice::from_ref(&path))
                });
                cx.spawn(async move |this, cx| {
                    let copy = task.await;
                    this.update(cx, |this, cx| {
                        let snack = match copy {
                            Ok(()) => done_snack(&job, &made, true, &this.model),
                            Err(_) => Snack::new(Some(IconName::Cross), "Failed"),
                        };
                        show(&this.model, snack, cx);
                    })
                    .ok();
                })
                .detach();
            }
            ExportState::Done { clip, copied } => {
                let snack = done_snack(&job, clip, *copied, &self.model);
                show(&self.model, snack, cx);
            }
            ExportState::Failed { error } => {
                let id = job.id;
                let model = self.model.clone();
                let mut snack = failure_snack(error);
                snack.detail = Some(self.model.read(cx).queue_names(cx).job_name(&job.clip_path));
                snack.action = Some(SnackAction::new(
                    "Retry",
                    Rc::new(move |_, cx| {
                        model
                            .read(cx)
                            .call(cx, move |app| app.retry_export_job(id))
                            .detach();
                    }),
                ));
                show(&self.model, snack, cx);
            }
            _ => {}
        }
    }
}

impl Render for SavePart {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let row = div()
            .id("editor-save")
            .flex()
            .flex_none()
            .items_center()
            .gap(px(size::SPACE_2));
        let state = self.state.read(cx);
        if state.clip().is_none() {
            return row;
        }
        let keep = if self.kept {
            Some(Button::new("keep", "Kept").icon(IconName::Check))
        } else if listed(state) {
            Some(
                Button::new("keep", "Keep")
                    .hint("K")
                    .title("Keep this clip (K)")
                    .on_click(cx.listener(|this, _, _, cx| this.keep(cx))),
            )
        } else {
            None
        };
        let copy = match self.copy_job(cx) {
            Some(job) => {
                let running = matches!(job.state, ExportState::Running { .. });
                let wait = if running {
                    format!("{}%", percent_of(Some(job)))
                } else {
                    "queued".to_owned()
                };
                Button::new("copy", "Copy")
                    .icon(if running {
                        IconName::Play
                    } else {
                        IconName::More
                    })
                    .hint(if running {
                        wait.clone()
                    } else {
                        "Queued".to_owned()
                    })
                    .pressed(true)
                    .aria(format!("Copy: waits for the Save, {wait}"))
                    .title("Copy waits for the Save")
            }
            None => {
                let copies = main_state(state, self.model.read(cx).jobs(cx))
                    .map_or(Copies::Original, |main| copies_for(main.state));
                Button::new("copy", "Copy")
                    .when(copies != Copies::Original, |button| {
                        button.icon(IconName::Edit)
                    })
                    .hint("Ctrl+C")
                    .title(copy_title(copies))
                    .on_click(cx.listener(|this, _, _, cx| this.copy_now(cx)))
            }
        };
        row.children(keep).child(copy)
    }
}
