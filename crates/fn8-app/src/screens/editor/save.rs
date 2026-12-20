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
//!
//! The shell keeps the editor after the user leaves it: as the effect of `Editor.svelte` (lines
//! 1150 to 1165) dies with its screen, no observer of this part acts while the editor does not
//! show ([`EditorState::shown`]: no copy of a window at the end of a Save, no snackbar), and a
//! reply of a call that started on another clip (another [`EditorState::opens`]) changes
//! nothing of the clip that shows now.

use std::rc::Rc;

use fn8_ui::types::{ClipCopy, ExportState, QueuedExport};
use fn8_view::versions::{Copies, SaveState, copies_for};
use gpui::{
    App, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    Styled as _, Subscription, Window, div, prelude::FluentBuilder as _, px,
};

use super::panel::{
    ClipJobs, after_flush, clip_jobs, copied, copied_snack, failure_snack, keep_now, listed,
    main_state, percent_of, queue_save, show,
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

/// What the part shows: the button `Keep` or `Kept`, and the state of `Copy` (the job that it
/// waits for with its percent, or what it gives).
type Shown = (bool, bool, Option<(u64, Option<u32>)>, Copies);

/// The part of the editor for `Keep` and `Copy` at the end of the header.
pub struct SavePart {
    model: Entity<AppModel>,
    state: Entity<EditorState>,
    /// `Keep` moved the clip: the button shows `Kept` (spec section 20.7 rule 7).
    kept: bool,
    /// A Keep or a Copy waits for its reply: a second key moves nothing and adds no job.
    keeping: bool,
    copying: bool,
    /// The job that Copy waits for was in the list of the queue once: a job that is gone
    /// after that ended (a job that the list does not have yet still waits).
    wait_seen: bool,
    /// What the part showed at its last draw: a change of another value draws nothing.
    shown: Option<Shown>,
    /// The jobs of the clip at the last list of the queue: a step of a job of another clip
    /// reads nothing of the edits.
    jobs_seen: Option<ClipJobs>,
    draws: u64,
    _subscriptions: Vec<Subscription>,
}

impl EditorPart for SavePart {
    fn new(
        model: Entity<AppModel>,
        _app: Entity<AppView>,
        state: Entity<EditorState>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscriptions = vec![
            cx.subscribe(&state, |this, state, event, cx| match event {
                EditorEvent::Clip if state.read(cx).card().is_none() => {
                    this.kept = false;
                    this.keeping = false;
                    this.copying = false;
                    this.wait_seen = false;
                    this.shown = None;
                    this.jobs_seen = None;
                    cx.notify();
                }
                EditorEvent::Moved { .. } => {
                    this.kept = true;
                    this.refresh(cx);
                }
                EditorEvent::Order(EditorOrder::Copy) => this.copy_now(cx),
                EditorEvent::Order(EditorOrder::Keep) => this.keep(cx),
                EditorEvent::Clip
                | EditorEvent::Card
                | EditorEvent::Loaded
                | EditorEvent::Edits
                | EditorEvent::Target
                | EditorEvent::Versions => this.refresh(cx),
                _ => {}
            }),
            AppModel::observe(&model, PartKind::Jobs, cx, |this, cx| this.on_jobs(cx)),
        ];
        Self {
            model,
            state,
            kept: false,
            keeping: false,
            copying: false,
            wait_seen: false,
            shown: None,
            jobs_seen: None,
            draws: 0,
            _subscriptions: subscriptions,
        }
    }
}

impl SavePart {
    /// The draws of the part so far: a frame of the player draws none.
    #[doc(hidden)]
    pub fn draws(&self) -> u64 {
        self.draws
    }

    /// The editor shows (between its open and its leave).
    fn shows(&self, cx: &App) -> bool {
        self.state.read(cx).shown()
    }

    /// What the part shows now.
    fn shown_now(&self, cx: &App) -> Option<Shown> {
        let state = self.state.read(cx);
        state.clip()?;
        let wait = self.copy_job(cx).map(|job| {
            let running = matches!(job.state, ExportState::Running { .. });
            (job.id, running.then(|| percent_of(Some(job))))
        });
        let copies = main_state(state, self.model.read(cx).jobs(cx))
            .map_or(Copies::Original, |main| copies_for(main.state));
        Some((self.kept, listed(state), wait, copies))
    }

    /// Draw again when what the part shows changed.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.shown != self.shown_now(cx) {
            cx.notify();
        }
    }

    /// The Save job that Copy waits for, while it waits or runs (`copyJob`).
    fn copy_job<'a>(&self, cx: &'a App) -> Option<&'a QueuedExport> {
        let wait = self.state.read(cx).versions().copy_wait?;
        self.model.read(cx).jobs(cx).iter().find(|job| {
            job.id == wait.id
                && matches!(job.state, ExportState::Queued | ExportState::Running { .. })
        })
    }

    /// `Keep` (K): only for a clip of the list Highlights, 1 move at a time.
    fn keep(&mut self, cx: &mut Context<Self>) {
        if self.keeping || !self.shows(cx) || !listed(self.state.read(cx)) {
            return;
        }
        self.keeping = true;
        let opens = self.state.read(cx).opens();
        let keep = keep_now(&self.model, &self.state, cx);
        cx.spawn(async move |this, cx| {
            keep.await;
            this.update(cx, |this, cx| {
                if this.state.read(cx).opens() == opens {
                    this.keeping = false;
                }
            })
            .ok();
        })
        .detach();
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
        let shows = self.shows(cx);
        self.model.update(cx, |model, cx| {
            model.claim_job(id);
            if shows {
                model.show_snack(snack, cx);
            }
        });
        self.follow_jobs(cx);
    }

    /// `Copy` of the header (Ctrl+C, `copyNow`). A second Ctrl+C before the reply, or before
    /// the job of the copy is in the list of the queue, adds nothing.
    fn copy_now(&mut self, cx: &mut Context<Self>) {
        let waits = self.state.read(cx).versions().copy_wait.is_some() && !self.wait_seen;
        if self.copying || waits || self.copy_job(cx).is_some() || !self.shows(cx) {
            return;
        }
        let state = self.state.read(cx);
        let (Some(source), Some(target)) = (state.clip().cloned(), state.target().copied()) else {
            return;
        };
        let Some(main) = main_state(state, self.model.read(cx).jobs(cx)) else {
            return;
        };
        let opens = self.state.read(cx).opens();
        match (main.state, main.save_job) {
            (SaveState::Saved | SaveState::Nothing, _) => {
                self.copying = true;
                let path = source.path.clone();
                let copy = after_flush(&self.model, &self.state, cx, move |app| {
                    app.copy_clip(&path, Some(target))
                });
                cx.spawn(async move |this, cx| {
                    let done = copy.await;
                    this.update(cx, |this, cx| {
                        if this.state.read(cx).opens() != opens {
                            return;
                        }
                        this.copying = false;
                        match done {
                            Ok(ClipCopy::Queued { id }) => this.wait_for_copy(id, false, cx),
                            Ok(ClipCopy::Copied { path }) if this.shows(cx) => {
                                let snack = if path == source.path {
                                    copied_snack(
                                        &this.state,
                                        opens,
                                        source.bytes,
                                        source.limit_bytes,
                                    )
                                } else {
                                    copied()
                                };
                                show(&this.model, snack, cx);
                            }
                            Err(error) if this.shows(cx) => {
                                show(&this.model, failure_snack(&error), cx);
                            }
                            _ => {}
                        }
                    })
                    .ok();
                })
                .detach();
            }
            (SaveState::Queued | SaveState::Running, Some(job)) => {
                self.wait_for_copy(job.id, true, cx);
            }
            _ => {
                self.copying = true;
                let add = queue_save(&self.model, &self.state, true, cx);
                cx.spawn(async move |this, cx| {
                    let added = add.await;
                    this.update(cx, |this, cx| {
                        if this.state.read(cx).opens() != opens {
                            return;
                        }
                        this.copying = false;
                        match added {
                            Ok(Some(id)) => this.wait_for_copy(id, false, cx),
                            Err(error) if this.shows(cx) => {
                                show(&this.model, failure_snack(&error), cx);
                            }
                            _ => {}
                        }
                    })
                    .ok();
                })
                .detach();
            }
        }
    }

    /// A list of the queue: only a change of a job of this clip (the job that Copy waits for
    /// is a Save of this clip) reads the state of Copy again.
    fn on_jobs(&mut self, cx: &mut Context<Self>) {
        // A kept editor that does not show copies nothing and shows no snackbar (the effect of
        // `Editor.svelte` dies with its screen); the next open starts again.
        if !self.shows(cx) {
            return;
        }
        let seen = clip_jobs(self.model.read(cx).jobs(cx), self.state.read(cx).path());
        if self.jobs_seen.as_ref() == Some(&seen) {
            return;
        }
        self.jobs_seen = Some(seen);
        self.follow_jobs(cx);
    }

    /// The end of the Save job that Copy waits for (spec section 16.5 rule 5): the snackbar of
    /// its result. A job with no copy of its own gets its copy from this window. A failure or a
    /// cancel changes no clipboard.
    fn follow_jobs(&mut self, cx: &mut Context<Self>) {
        if !self.shows(cx) {
            return;
        }
        self.refresh(cx);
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
        self.draws += 1;
        self.shown = self.shown_now(cx);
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
