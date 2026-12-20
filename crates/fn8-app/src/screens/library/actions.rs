//! The actions of a card and of a selection (`Library.svelte` lines 229 to 503): open in the
//! editor, copy, favorite, delete and undo, rename, Fit and its cancel, `Save as new`,
//! `Original`, keep and its undo, the folder, the drag out of the window, and the handlers of
//! the keys of the screen. Each backend call runs through the model, on the background
//! executor. A reply that comes after the leave of the screen changes its data only: no
//! notice, no timer, no focus.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use fn8_ui::{ClipList, ExportOutput, ExportRequest, ExportTarget, LibraryClip, QueuedExport};
use fn8_view::edits::new_edits;
use fn8_view::exports::{ExportFollower, FollowUpdate};
use fn8_view::format::limit_mb;
use gpui::{App, Context, Focusable as _, SharedString, WeakEntity, Window};

use super::{
    ClearSelection, Copy, Delete, Edit, Favorite, FitJob, Keep, LibraryView, Move, MoveDown,
    MoveFirst, MoveLast, MoveLeft, MoveRight, MoveUp, OpenMenu, PageDown, PageUp, Rename, Search,
    SelectAll, SelectDown, SelectFirst, SelectLast, SelectLeft, SelectRight, SelectUp, SwitchList,
    ToggleSelect, Undo, on_view,
};
use crate::icons::IconName;
use crate::kit::MenuItem;
use crate::kit::card::{is_listed, is_over};
use crate::model::{Snack, SnackAction, SnackBadge, done_snack};
use crate::shell::Route;

impl LibraryView {
    /// Show a snackbar.
    fn snack(&self, snack: Snack, cx: &mut Context<Self>) {
        self.model
            .update(cx, |model, cx| model.show_snack(snack, cx));
    }

    /// The snackbar `Failed`.
    fn failed(&self, cx: &mut Context<Self>) {
        self.snack(Snack::new(Some(IconName::Cross), "Failed"), cx);
    }

    /// Touched (spec section 20.3 rule 7): a selected clip of the list Highlights is safe from
    /// a replace. A clip that the recorder deleted at the same moment gives `clip not found`:
    /// its card goes.
    pub(super) fn touch(&mut self, clip: &LibraryClip, cx: &mut Context<Self>) {
        if !is_listed(clip) {
            return;
        }
        let path = clip.path.clone();
        let task = self
            .model
            .read(cx)
            .call(cx, move |app| app.touch_clip(&path));
        cx.spawn(async move |this, cx| {
            if task.await.is_err() {
                this.update(cx, |this, cx| {
                    this.later(cx, |this, window, cx| {
                        this.refresh(Vec::new(), None, window, cx)
                    })
                })
                .ok();
            }
        })
        .detach();
    }

    /// Open the clip of `path` in the editor, with the order of the grid for Prev and Next
    /// (`edit`, `openClipFromList`).
    pub fn edit(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let order: Vec<PathBuf> = self.shown.iter().map(|clip| clip.path.clone()).collect();
        let path = path.to_path_buf();
        self.model
            .update(cx, |model, cx| model.open_clip_from_list(&path, order, cx));
        self.app.update(cx, |app, cx| {
            app.navigate(Route::Editor { path }, window, cx)
        });
    }

    /// `Copy`, Ctrl+C: the files of `paths` go to the clipboard in 1 `CF_HDROP`. 1 clip over
    /// its limit shows `Over 20 MB` with `Fit`; else `Copied` with Ctrl+V. The main button of
    /// the card shows `Copied` for 2 s, only while the screen shows.
    pub fn copy(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        if paths.is_empty() {
            return;
        }
        let one = (paths.len() == 1)
            .then(|| {
                self.clips
                    .iter()
                    .find(|clip| clip.path == paths[0])
                    .cloned()
            })
            .flatten();
        let task = self
            .model
            .read(cx)
            .call(cx, move |app| app.copy_to_clipboard(&paths));
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                if result.is_err() {
                    this.failed(cx);
                    return;
                }
                match &one {
                    Some(clip) if is_over(clip) => {
                        let limit = limit_mb(clip.limit_bytes.unwrap_or(0));
                        let mut snack =
                            Snack::new(Some(IconName::Cross), format!("Over {limit} MB"));
                        let view = cx.weak_entity();
                        let fit = Rc::clone(clip);
                        let mut action = SnackAction::new(
                            "Fit",
                            Rc::new(move |_, cx| {
                                let fit = LibraryClip::clone(&fit);
                                view.update(cx, |this, cx| this.fit(vec![fit], cx)).ok();
                            }),
                        );
                        action.primary = true;
                        snack.action = Some(action);
                        this.snack(snack, cx);
                    }
                    _ => {
                        let mut snack = Snack::new(Some(IconName::Check), "Copied");
                        snack.keys = vec!["Ctrl".into(), "V".into()];
                        this.snack(snack, cx);
                    }
                }
                if let Some(clip) = one
                    && this.shown_now
                {
                    let path = clip.path.clone();
                    this.copied = Some(path.clone());
                    this.copied_task = Some(cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(super::CONFIRM).await;
                        this.update(cx, |this, cx| {
                            if this.copied.as_ref() == Some(&path) {
                                this.copied = None;
                                cx.notify();
                            }
                        })
                        .ok();
                    }));
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Favorite, F: if a clip is not a favorite, each becomes one; else each stops being one.
    pub fn favorite(
        &mut self,
        targets: Vec<LibraryClip>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let on = targets.iter().any(|clip| !clip.favorite);
        let paths: Vec<PathBuf> = targets.iter().map(|clip| clip.path.clone()).collect();
        let task = self.model.read(cx).call(cx, move |app| {
            for path in &paths {
                app.set_favorite(path, on)?;
            }
            Ok::<_, String>(())
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |this, window, cx| {
                if result.is_err() {
                    this.failed(cx);
                }
                this.refresh(Vec::new(), None, window, cx);
            })
            .ok();
        })
        .detach();
    }

    /// Delete, Del: the cards go; 1 snackbar `Deleted` with `Undo` for 8 s. The focus goes to
    /// the next card (`remove`). While a delete runs, another does nothing: a held Del
    /// deletes 1 batch, not card after card.
    pub fn remove(
        &mut self,
        targets: Vec<LibraryClip>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if targets.is_empty() || self.removing {
            return;
        }
        self.removing = true;
        let next = self.next_after(&targets);
        let paths: Vec<PathBuf> = targets.iter().map(|clip| clip.path.clone()).collect();
        let task = self.model.read(cx).call(cx, move |app| {
            paths
                .iter()
                .map(|path| app.delete_clip(path).map(|deleted| deleted.clip.meta.path))
                .collect::<Vec<_>>()
        });
        cx.spawn_in(window, async move |this, cx| {
            let results = task.await;
            this.update_in(cx, |this, window, cx| {
                this.removing = false;
                let mut deleted = Vec::new();
                for result in results {
                    match result {
                        Ok(path) => {
                            this.selected.remove(&path);
                            deleted.push(path);
                        }
                        Err(_) => this.failed(cx),
                    }
                }
                if deleted.is_empty() {
                    return;
                }
                // Ctrl+Z works while the Library shows. The button of the snackbar shows on
                // each screen, so it carries its own paths.
                this.last_deleted = if this.shown_now {
                    deleted.clone()
                } else {
                    Vec::new()
                };
                this.update_library(|library| library.focus_path = next.clone(), cx);
                this.refresh(Vec::new(), None, window, cx);
                let view = cx.weak_entity();
                let mut snack = Snack::new(None, "Deleted");
                snack.undo = true;
                let mut action = SnackAction::new(
                    "Undo",
                    Rc::new(move |window, cx| {
                        view.update(cx, |this, cx| {
                            this.last_deleted.clear();
                            this.undo_deleted(deleted.clone(), window, cx);
                        })
                        .ok();
                    }),
                );
                action.hint = Some("Ctrl+Z".into());
                snack.action = Some(action);
                this.snack(snack, cx);
                this.focus_card(next.clone(), window, cx);
                this.sync_status(cx);
            })
            .ok();
        })
        .detach();
    }

    /// The card after the last of `targets` that is not one of them, else the first such card
    /// before (`next` of `remove` and `keep`).
    fn next_after(&self, targets: &[LibraryClip]) -> Option<PathBuf> {
        let is_target = |clip: &LibraryClip| targets.iter().any(|t| t.path == clip.path);
        let last = targets
            .iter()
            .filter_map(|t| self.shown_at.get(&t.path).copied())
            .max()?;
        self.shown[last + 1..]
            .iter()
            .find(|clip| !is_target(clip))
            .or_else(|| self.shown.iter().find(|clip| !is_target(clip)))
            .map(|clip| clip.path.clone())
    }

    /// Ctrl+Z after `Deleted`: the clips come back.
    pub fn undo_delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let back = std::mem::take(&mut self.last_deleted);
        self.undo_deleted(back, window, cx);
    }

    /// The clips `back` come back from the Recycle Bin (`Undo` of `Deleted`).
    fn undo_deleted(&mut self, back: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let task = self.model.read(cx).call(cx, move |app| {
            back.iter()
                .map(|path| app.undo_delete(path).map(|_| ()))
                .collect::<Vec<_>>()
        });
        cx.spawn_in(window, async move |this, cx| {
            let results = task.await;
            this.update_in(cx, |this, window, cx| {
                if results.iter().any(Result::is_err) {
                    this.failed(cx);
                }
                this.close_snack_of("Deleted", cx);
                this.refresh(Vec::new(), None, window, cx);
            })
            .ok();
        })
        .detach();
    }

    /// Close the snackbar when it shows `text`.
    fn close_snack_of(&self, text: &str, cx: &mut Context<Self>) {
        self.model.update(cx, |model, cx| {
            if model.snack(cx).is_some_and(|snack| snack.text == text) {
                model.close_snack(cx);
            }
        });
    }

    /// F2, `Rename` of the menu: the title of the card becomes a text input with its text
    /// selected.
    pub fn start_rename(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let Some(&at) = self.shown_at.get(path) else {
            return;
        };
        let clip = Rc::clone(&self.shown[at]);
        self.renaming = Some(clip.path.clone());
        let title = clip.title.clone().unwrap_or_default();
        self.rename.update(cx, |input, cx| {
            input.set_placeholder(clip.game.clone());
            input.set_text(title, cx);
            input.select_all(cx);
        });
        let focus = self.rename.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        cx.notify();
    }

    /// The end of a rename: Enter and the loss of the focus save, Esc cancels (`rename`). An
    /// empty title removes it. `refocus`: the focus goes back to the card (Enter, Esc, the
    /// blur of the input in view); a rename that ends because the user went on elsewhere (a
    /// card out of view, another list) leaves the focus where the user put it.
    pub(super) fn finish_rename(
        &mut self,
        save: bool,
        refocus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(path) = self.renaming.take() else {
            return;
        };
        // Also a clip that the filter of now does not list: a new filter can end the rename.
        let clip = self
            .clips
            .iter()
            .chain(&self.all)
            .find(|clip| clip.path == path);
        let text = self.rename.read(cx).text().trim().to_owned();
        let title = (!text.is_empty()).then_some(text);
        let changed = save && clip.is_some_and(|clip| clip.title != title);
        if changed {
            let target = path.clone();
            let task = self
                .model
                .read(cx)
                .call(cx, move |app| app.set_title(&target, title));
            cx.spawn_in(window, async move |this, cx| {
                let result = task.await;
                this.update_in(cx, |this, window, cx| {
                    if result.is_err() {
                        this.failed(cx);
                    }
                    this.refresh(Vec::new(), None, window, cx);
                })
                .ok();
            })
            .detach();
        }
        if refocus {
            self.focus_card(Some(path), window, cx);
        }
        cx.notify();
    }

    /// The stored edits of `clip` that fit its original, else no edits: the edits of a Fit or
    /// a `Save as new` from a card (`storedEdits`).
    fn stored_edits(app: &fn8_ui::AppState, clip: &LibraryClip) -> fn8_types::edit::ClipEdits {
        let duration_ms = clip.original().duration_ms;
        match app.get_clip_edits(&clip.path) {
            Ok(Some(edits)) if edits.validate(duration_ms).is_ok() => edits,
            _ => new_edits(duration_ms, &[]),
        }
    }

    /// `Fit`: the clips go to the export queue in their order, each a `Save` of its stored
    /// edits with the Fit target of its limit (spec section 16.16, question 4). The card shows
    /// its job; the queue shows no snackbar for it.
    pub fn fit(&mut self, targets: Vec<LibraryClip>, cx: &mut Context<Self>) {
        let mut queued = Vec::new();
        for clip in targets {
            if self.fits.contains_key(&clip.path) {
                continue;
            }
            self.fit_error = None;
            self.fits.insert(
                clip.path.clone(),
                FitJob {
                    clip: clip.clone(),
                    id: None,
                    follower: ExportFollower::new(),
                },
            );
            queued.push(clip);
        }
        if queued.is_empty() {
            return;
        }
        // 1 call queues each clip after the one before it (`for` with `await` of `fit`).
        let requests = queued.clone();
        let task = self.model.read(cx).call(cx, move |app| {
            requests
                .iter()
                .map(|clip| {
                    app.queue_export(ExportRequest {
                        clip_path: clip.path.clone(),
                        edits: Self::stored_edits(app, clip),
                        target: ExportTarget::for_limit(clip.limit_bytes),
                        copy_to_clipboard: false,
                        keyframe_copy: false,
                        output: ExportOutput::Save,
                    })
                })
                .collect::<Vec<_>>()
        });
        cx.spawn(async move |this, cx| {
            let results = task.await;
            this.update(cx, |this, cx| {
                for (clip, result) in queued.iter().zip(results) {
                    this.fit_queued(clip, result, cx);
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// The queue took the Fit of `clip` (or refused it: `Export failed`, while the screen
    /// shows).
    fn fit_queued(
        &mut self,
        clip: &LibraryClip,
        result: Result<u64, String>,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok(id) => {
                self.model.update(cx, |model, _| model.claim_job(id));
                let Some(fit) = self.fits.get_mut(&clip.path) else {
                    // `Cancel` during the add: the card has no job any more.
                    let task = self
                        .model
                        .read(cx)
                        .call(cx, move |app| app.cancel_export_job(id));
                    task.detach();
                    return;
                };
                fit.id = Some(id);
                let update = fit.follower.set_id(id);
                let jobs = self.model.read(cx).jobs(cx).to_vec();
                if let Some(update) = update {
                    self.fit_update(&clip.path, update, &jobs, cx);
                }
                self.follow_fits(&jobs, cx);
            }
            Err(error) => {
                tracing::warn!("{error}");
                self.fits.remove(&clip.path);
                if self.shown_now {
                    self.fit_error = Some(clip.clone());
                }
            }
        }
        cx.notify();
    }

    /// Each Fit follows its job in the queue (`followExport`).
    pub(super) fn follow_fits(&mut self, jobs: &[QueuedExport], cx: &mut Context<Self>) {
        let paths: Vec<PathBuf> = self.fits.keys().cloned().collect();
        for path in paths {
            let update = self
                .fits
                .get_mut(&path)
                .and_then(|fit| fit.follower.apply_jobs(jobs));
            if let Some(update) = update {
                self.fit_update(&path, update, jobs, cx);
            }
        }
    }

    /// The Fit of the card of `path` moved on: its end shows the snackbar of the job (`Saved`)
    /// or `Export failed` (while the screen shows).
    fn fit_update(
        &mut self,
        path: &Path,
        update: FollowUpdate,
        jobs: &[QueuedExport],
        cx: &mut Context<Self>,
    ) {
        match update {
            FollowUpdate::Progress { .. } => {}
            FollowUpdate::Done { clip } => {
                let fit = self.fits.remove(path);
                let job = fit
                    .as_ref()
                    .and_then(|fit| fit.id)
                    .and_then(|id| jobs.iter().find(|job| job.id == id));
                if let Some(job) = job {
                    // The Fit swapped the clipboard when the clip was on it: `Copied`.
                    let copied =
                        matches!(job.state, fn8_ui::ExportState::Done { copied: true, .. });
                    let snack = done_snack(job, &clip, copied, &self.model);
                    self.snack(snack, cx);
                }
                if self
                    .over_notice
                    .as_ref()
                    .is_some_and(|over| over.path == path)
                {
                    self.over_notice = None;
                }
            }
            FollowUpdate::Failed { .. } => {
                if let Some(fit) = self.fits.remove(path)
                    && self.shown_now
                {
                    self.fit_error = Some(fit.clip);
                }
            }
            FollowUpdate::Cancelled => {
                self.fits.remove(path);
            }
        }
        cx.notify();
    }

    /// `Cancel` of a Fit in progress.
    pub fn cancel_fit(&mut self, path: &Path, cx: &mut Context<Self>) {
        if let Some(id) = self.fits.remove(path).and_then(|fit| fit.id) {
            self.model
                .read(cx)
                .call(cx, move |app| app.cancel_export_job(id))
                .detach();
        }
        cx.notify();
    }

    /// `Save as new` of a card with an edited version: its stored edits and the target of its
    /// edited version make a new clip (spec section 16.8 rule 5).
    pub fn save_as_new(&mut self, clip: LibraryClip, cx: &mut Context<Self>) {
        let task = self.model.read(cx).call(cx, move |app| {
            let target = clip
                .edited
                .as_ref()
                .and_then(|edited| edited.target)
                .or(clip.last_target)
                .unwrap_or_else(|| ExportTarget::for_limit(clip.limit_bytes));
            app.queue_export(ExportRequest {
                clip_path: clip.path.clone(),
                edits: Self::stored_edits(app, &clip),
                target,
                copy_to_clipboard: false,
                keyframe_copy: false,
                output: ExportOutput::SaveAsNew,
            })
        });
        cx.spawn(async move |this, cx| {
            if let Err(error) = task.await {
                tracing::warn!("{error}");
                this.update(cx, |this, cx| this.failed(cx)).ok();
            }
        })
        .detach();
    }

    /// `Original` of a card: the edited version goes, the edits stay, and the card shows the
    /// original (spec section 16.8 rule 4).
    pub fn revert(&mut self, clip: LibraryClip, window: &mut Window, cx: &mut Context<Self>) {
        let path = clip.path.clone();
        let task = self
            .model
            .read(cx)
            .call(cx, move |app| app.revert_to_original(&path));
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |this, window, cx| match result {
                Ok(back) => {
                    this.model
                        .update(cx, |model, cx| model.mark_reverted(&clip.path, cx));
                    this.refresh(vec![clip.path.clone()], None, window, cx);
                    let mut snack = Snack::new(Some(IconName::Check), "Original");
                    snack.badge = Some(SnackBadge::of(back.bytes, back.limit_bytes, false));
                    this.snack(snack, cx);
                }
                Err(error) => {
                    tracing::warn!("{error}");
                    this.failed(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// `Keep`, K: the clips move to the list Clips; the snackbar `Kept` has `Undo` (spec
    /// section 20.5).
    pub fn keep(&mut self, targets: Vec<LibraryClip>, window: &mut Window, cx: &mut Context<Self>) {
        let listed: Vec<LibraryClip> = targets.into_iter().filter(is_listed).collect();
        if listed.is_empty() {
            return;
        }
        let next = self.next_after(&listed);
        let paths: Vec<PathBuf> = listed.iter().map(|clip| clip.path.clone()).collect();
        let task = self.model.read(cx).call(cx, move |app| {
            paths
                .iter()
                .map(|path| {
                    app.keep_clip(path)
                        .map(|kept| (path.clone(), kept.meta.path))
                })
                .collect::<Vec<_>>()
        });
        cx.spawn_in(window, async move |this, cx| {
            let results = task.await;
            this.update_in(cx, |this, window, cx| {
                let mut kept = Vec::new();
                for result in results {
                    match result {
                        Ok((old, new)) => {
                            this.selected.remove(&old);
                            kept.push(new);
                        }
                        Err(error) => tracing::warn!("{error}"),
                    }
                }
                this.update_library(|library| library.focus_path = next.clone(), cx);
                this.refresh(Vec::new(), None, window, cx);
                if kept.is_empty() {
                    this.failed(cx);
                    return;
                }
                let count = kept.len();
                this.last_kept = if this.shown_now {
                    kept.clone()
                } else {
                    Vec::new()
                };
                let view = cx.weak_entity();
                let mut snack = Snack::new(Some(IconName::Check), "Kept");
                snack.detail = (count > 1).then(|| SharedString::from(format!("{count} clips")));
                snack.undo = true;
                let mut action = SnackAction::new(
                    "Undo",
                    Rc::new(move |window, cx| {
                        view.update(cx, |this, cx| {
                            this.last_kept.clear();
                            this.unkeep_clips(kept.clone(), window, cx);
                        })
                        .ok();
                    }),
                );
                action.hint = Some("Ctrl+Z".into());
                snack.action = Some(action);
                this.snack(snack, cx);
                this.focus_card(next.clone(), window, cx);
                this.sync_status(cx);
            })
            .ok();
        })
        .detach();
    }

    /// Ctrl+Z after `Kept`: the clips are in the list Highlights again, at their old places.
    pub fn unkeep(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let back = std::mem::take(&mut self.last_kept);
        self.unkeep_clips(back, window, cx);
    }

    /// The clips `back` go back to the list Highlights (`Undo` of `Kept`).
    fn unkeep_clips(&mut self, back: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let task = self.model.read(cx).call(cx, move |app| {
            back.iter()
                .map(|path| app.unkeep_clip(path).map(|_| ()))
                .collect::<Vec<_>>()
        });
        cx.spawn_in(window, async move |this, cx| {
            let results = task.await;
            this.update_in(cx, |this, window, cx| {
                if results.iter().any(Result::is_err) {
                    this.failed(cx);
                }
                this.close_snack_of("Kept", cx);
                this.refresh(Vec::new(), None, window, cx);
            })
            .ok();
        })
        .detach();
    }

    /// `Folder` of the menu: the folder of the clip in File Explorer (through the backend; the
    /// mock records it).
    pub fn open_folder_of(&mut self, path: &Path, cx: &mut Context<Self>) {
        let path = path.to_path_buf();
        self.model
            .update(cx, |model, cx| model.open_folder(path, cx));
    }

    /// The drag of a card out of the window: the selected clips when the card is selected,
    /// else the clip of the card (`dragStart`). A quiet model starts no drag.
    pub fn drag(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let paths: Vec<PathBuf> = if self.selected.contains(path) {
            self.selected_clips()
                .map(|clip| clip.meta.path.clone())
                .collect()
        } else {
            vec![path.to_path_buf()]
        };
        self.model
            .update(cx, |model, cx| model.drag_out(paths, window, cx));
    }

    /// The items of the `...` menu of a card (`menuFor`). The items share the clip; an item
    /// copies it when it runs.
    pub(super) fn menu_for(
        clip: &Rc<LibraryClip>,
        view: &WeakEntity<Self>,
    ) -> Vec<Option<MenuItem>> {
        let view = view.clone();
        let item = |label: &str, f: MenuAction| {
            MenuItem::new(
                label.to_owned(),
                on_view(&view, move |this, window, cx| f(this, window, cx)),
            )
        };
        let c = Rc::clone(clip);
        let copy = item(
            "Copy",
            Box::new(move |this, _, cx| this.copy(vec![c.path.clone()], cx)),
        )
        .hint("Ctrl+C");
        let c = Rc::clone(clip);
        let edit = item(
            "Edit",
            Box::new(move |this, window, cx| this.edit(&c.path, window, cx)),
        )
        .hint("Enter");
        let c = Rc::clone(clip);
        let select = item(
            "Select",
            Box::new(move |this, _, cx| this.toggle(&c.path, cx)),
        )
        .hint("Space");
        let c = Rc::clone(clip);
        let rename = item(
            "Rename",
            Box::new(move |this, window, cx| this.start_rename(&c.path, window, cx)),
        )
        .hint("F2");
        let c = Rc::clone(clip);
        let folder = item(
            "Folder",
            Box::new(move |this, _, cx| this.open_folder_of(&c.path, cx)),
        );
        let c = Rc::clone(clip);
        let delete = item(
            "Delete",
            Box::new(move |this, window, cx| this.remove(vec![LibraryClip::clone(&c)], window, cx)),
        )
        .hint("Del");
        // A clip of the list Highlights (spec section 20.5): Keep first, no star.
        if is_listed(clip) {
            let c = Rc::clone(clip);
            let keep = item(
                "Keep",
                Box::new(move |this, window, cx| {
                    this.keep(vec![LibraryClip::clone(&c)], window, cx)
                }),
            )
            .hint("K");
            return vec![
                Some(keep),
                Some(copy),
                Some(edit),
                Some(select),
                Some(rename),
                Some(folder),
                None,
                Some(delete),
            ];
        }
        let c = Rc::clone(clip);
        let favorite = item(
            if clip.favorite {
                "Unfavorite"
            } else {
                "Favorite"
            },
            Box::new(move |this, window, cx| {
                this.favorite(vec![LibraryClip::clone(&c)], window, cx)
            }),
        )
        .hint("F");
        let mut items = Vec::new();
        if is_over(clip) {
            let c = Rc::clone(clip);
            items.push(Some(item(
                "Fit",
                Box::new(move |this, _, cx| this.fit(vec![LibraryClip::clone(&c)], cx)),
            )));
        }
        items.extend([
            Some(copy),
            Some(edit),
            Some(select),
            Some(favorite),
            Some(rename),
            Some(folder),
            None,
        ]);
        if clip.edited.is_some() {
            let c = Rc::clone(clip);
            items.push(Some(item(
                "Save as new",
                Box::new(move |this, _, cx| this.save_as_new(LibraryClip::clone(&c), cx)),
            )));
            let c = Rc::clone(clip);
            items.push(Some(item(
                "Original",
                Box::new(move |this, window, cx| this.revert(LibraryClip::clone(&c), window, cx)),
            )));
            items.push(None);
        }
        items.push(Some(delete));
        items
    }

    // ---------- The keys of the screen ----------

    /// The focused card for a key of the grid (`onGridKey`): none during a rename.
    fn key_card(&self, window: &Window, cx: &App) -> Option<Rc<LibraryClip>> {
        if self.renaming.is_some() {
            return None;
        }
        self.focused_card(window, cx).map(|(_, clip)| clip)
    }

    pub(super) fn on_edit(&mut self, _: &Edit, window: &mut Window, cx: &mut Context<Self>) {
        match self.key_card(window, cx) {
            Some(clip) => self.edit(&clip.path, window, cx),
            None => cx.propagate(),
        }
    }

    pub(super) fn on_toggle(
        &mut self,
        _: &ToggleSelect,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match self.key_card(window, cx) {
            Some(clip) => self.toggle(&clip.path, cx),
            None => cx.propagate(),
        }
    }

    pub(super) fn on_copy(&mut self, _: &Copy, window: &mut Window, cx: &mut Context<Self>) {
        let targets = self.targets(window, cx);
        if targets.is_empty() || self.renaming.is_some() {
            cx.propagate();
            return;
        }
        self.copy(targets.into_iter().map(|clip| clip.meta.path).collect(), cx);
    }

    pub(super) fn on_keep(&mut self, _: &Keep, window: &mut Window, cx: &mut Context<Self>) {
        let targets = self.targets(window, cx);
        // K is a letter: during a rename (also of a card out of view) it is typed text.
        if self.list(cx) != ClipList::Highlights || targets.is_empty() || self.renaming.is_some() {
            cx.propagate();
            return;
        }
        self.keep(targets, window, cx);
    }

    pub(super) fn on_favorite(
        &mut self,
        _: &Favorite,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // F acts on the focused card only, as in `onGridKey`.
        if self.list(cx) != ClipList::Clips || self.key_card(window, cx).is_none() {
            cx.propagate();
            return;
        }
        let targets = self.targets(window, cx);
        self.favorite(targets, window, cx);
    }

    pub(super) fn on_rename(&mut self, _: &Rename, window: &mut Window, cx: &mut Context<Self>) {
        match self.key_card(window, cx) {
            Some(clip) => self.start_rename(&clip.path, window, cx),
            None => cx.propagate(),
        }
    }

    pub(super) fn on_delete(&mut self, _: &Delete, window: &mut Window, cx: &mut Context<Self>) {
        // A held Del repeats: from its press to its release (`on_key_up`), and while the
        // delete of a press runs, a repeat deletes nothing more.
        if self.removing || self.delete_down {
            return;
        }
        let targets = self.targets(window, cx);
        if targets.is_empty() || self.renaming.is_some() {
            cx.propagate();
            return;
        }
        self.delete_down = true;
        self.remove(targets, window, cx);
    }

    /// A key went up: Del was released, the next press deletes again. The key goes on to
    /// its control.
    pub(super) fn on_key_up(&mut self, event: &gpui::KeyUpEvent) {
        if event.keystroke.key == "delete" {
            self.delete_down = false;
        }
    }

    /// Shift+F10 and the ContextMenu key: the `...` menu of the focused card (`menuPath` of
    /// `onGridKey`). A card out of view scrolls into view first.
    pub(super) fn on_open_menu(
        &mut self,
        _: &OpenMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(clip) = self.key_card(window, cx) else {
            cx.propagate();
            return;
        };
        self.set_ring(&clip.path, cx);
        // The menu belongs to this card: the change of the ring that follows keeps it open.
        self.menu_ring = Some(clip.path.clone());
        if self.in_view.borrow().contains(&clip.path) {
            self.menu.open(window, cx);
        } else {
            self.menu_due = true;
            self.focus_card(Some(clip.path.clone()), window, cx);
        }
    }

    pub(super) fn on_select_all(&mut self, _: &SelectAll, _: &mut Window, cx: &mut Context<Self>) {
        self.select_all(cx);
    }

    pub(super) fn on_undo(&mut self, _: &Undo, window: &mut Window, cx: &mut Context<Self>) {
        let kept = self
            .model
            .read(cx)
            .snack(cx)
            .is_some_and(|snack| snack.text == "Kept");
        if !self.last_kept.is_empty() && kept {
            self.unkeep(window, cx);
        } else if !self.last_deleted.is_empty() {
            self.undo_delete(window, cx);
        } else {
            cx.propagate();
        }
    }

    pub(super) fn on_switch_list(
        &mut self,
        _: &SwitchList,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.tabs(cx) {
            cx.propagate();
            return;
        }
        let next = match self.list(cx) {
            ClipList::Clips => ClipList::Highlights,
            ClipList::Highlights => ClipList::Clips,
        };
        self.show_list(next, window, cx);
    }

    pub(super) fn on_search(&mut self, _: &Search, window: &mut Window, cx: &mut Context<Self>) {
        // The selection toolbar has no search field: the key does nothing (`search?.focus()`).
        if !self.selected.is_empty() {
            return;
        }
        let focus = self.search_input(cx).read(cx).focus_handle(cx);
        window.focus(&focus, cx);
    }

    pub(super) fn on_page_up(&mut self, _: &PageUp, _: &mut Window, cx: &mut Context<Self>) {
        if self.grid.scroll_page(false) {
            cx.notify();
        }
    }

    pub(super) fn on_page_down(&mut self, _: &PageDown, _: &mut Window, cx: &mut Context<Self>) {
        if self.grid.scroll_page(true) {
            cx.notify();
        }
    }

    pub(super) fn on_clear(&mut self, _: &ClearSelection, _: &mut Window, cx: &mut Context<Self>) {
        if self.selected.is_empty() {
            cx.propagate();
            return;
        }
        self.clear_selection(cx);
    }

    pub(super) fn on_left(&mut self, _: &MoveLeft, window: &mut Window, cx: &mut Context<Self>) {
        self.move_focus(Move::Left, false, window, cx);
    }

    pub(super) fn on_right(&mut self, _: &MoveRight, window: &mut Window, cx: &mut Context<Self>) {
        self.move_focus(Move::Right, false, window, cx);
    }

    pub(super) fn on_up(&mut self, _: &MoveUp, window: &mut Window, cx: &mut Context<Self>) {
        self.move_focus(Move::Up, false, window, cx);
    }

    pub(super) fn on_down(&mut self, _: &MoveDown, window: &mut Window, cx: &mut Context<Self>) {
        self.move_focus(Move::Down, false, window, cx);
    }

    pub(super) fn on_first(&mut self, _: &MoveFirst, window: &mut Window, cx: &mut Context<Self>) {
        self.move_focus(Move::First, false, window, cx);
    }

    pub(super) fn on_last(&mut self, _: &MoveLast, window: &mut Window, cx: &mut Context<Self>) {
        self.move_focus(Move::Last, false, window, cx);
    }

    pub(super) fn on_select_left(
        &mut self,
        _: &SelectLeft,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.move_focus(Move::Left, true, window, cx);
    }

    pub(super) fn on_select_right(
        &mut self,
        _: &SelectRight,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.move_focus(Move::Right, true, window, cx);
    }

    pub(super) fn on_select_up(
        &mut self,
        _: &SelectUp,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.move_focus(Move::Up, true, window, cx);
    }

    pub(super) fn on_select_down(
        &mut self,
        _: &SelectDown,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.move_focus(Move::Down, true, window, cx);
    }

    pub(super) fn on_select_first(
        &mut self,
        _: &SelectFirst,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.move_focus(Move::First, true, window, cx);
    }

    pub(super) fn on_select_last(
        &mut self,
        _: &SelectLast,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.move_focus(Move::Last, true, window, cx);
    }
}
/// The action of an item of the `...` menu of a card.
type MenuAction = Box<dyn Fn(&mut LibraryView, &mut Window, &mut Context<LibraryView>)>;
