//! Settings > Subtitles (`Settings.svelte`, `current === "Subtitles"`, and
//! `VoicesSection.svelte`; `design/v2/spec.md` sections 18.10, 18.11 and 22.10): `Auto
//! subtitles`, the row `Model` of the speech model, the row `Voice model`, `Remember voices`
//! and the list `Voices`.
//!
//! The 2 models run on this PC only. A download starts only after a click, with its size
//! shown. `Remove` of the speech model turns `Auto subtitles` off (the backend writes the
//! config, so the section reads it again) and shows `Model removed` with `Undo` for 8 s, also
//! by Ctrl+Z ([`Section::key`]). The cross of a voice and `Remove all` show a snackbar with
//! `Undo` for 8 s.

use std::rc::Rc;
use std::time::Instant;

use fn8_subtitles::{DownloadFailure, ModelState, REMOVE_UNDO, VoiceInfo};
use fn8_ui::{AppResult, AppState};
use fn8_view::format::{date_text, day_label, gb};
use fn8_view::subtitles::{download_percent, failed_tip};
use gpui::{
    AnyElement, App, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    KeyDownEvent, ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, Task, Window, div, prelude::FluentBuilder as _, px,
};

use super::{Section, row, spaced_bar};
use crate::icons::IconName;
use crate::kit::bars::ProgressBar;
use crate::kit::{
    self, Button, Help, Icon, IconButton, InfoBar, Look, Mark, MarkKind, MenuButton, MenuItem,
    StyleExt as _, Switch, data, text,
};
use crate::model::{AppModel, ModelKind, PartKind, Snack, SnackAction, local_now};
use crate::shell::AppView;
use crate::theme::{font, size, theme};

/// The help of `Auto subtitles` with the model on the disk.
pub const TIP_AUTO: &str =
    "After each save, fn8 makes the subtitles when no game records and no export runs.";
/// The help of `Auto subtitles` with no model on the disk.
pub const TIP_AUTO_NO_MODEL: &str =
    "Download the model first, because automatic subtitles need it.";
/// The help of the row `Model` with the model on the disk.
pub const TIP_MODEL_READY: &str =
    "The speech model runs on this PC, and Remove gives the disk space back.";
/// The help of the row `Voice model` with the model on the disk.
pub const TIP_VOICE_MODEL_READY: &str =
    "The voice model runs on this PC, and Remove gives the disk space back.";
/// The help of `Remember voices`.
pub const TIP_REMEMBER: &str =
    "fn8 keeps a voice print for each speaker with a name on this PC, and no voice leaves it.";
/// The help of `Voices`.
pub const TIP_VOICES: &str =
    "A voice gives a speaker its name in the next clip, and Remove deletes its voice print.";

/// The help of the row `Model` while the model is not on the disk.
pub fn tip_model(bytes: u64) -> String {
    format!(
        "The speech model is a file of {} GB, and fn8 downloads it only after a click.",
        gb(bytes)
    )
}

/// The help of the row `Voice model` while the model is not on the disk.
pub fn tip_voice_model(bytes: u64) -> String {
    format!(
        "The voice model is a file of {} MB that finds who speaks, and fn8 downloads it after a click.",
        tenth_mb(bytes)
    )
}

/// The tooltip of `Download failed` of the speech model: a full disk names the free space
/// that the model needs (`Settings.svelte` line 1140), else the reason of `fn8_view`.
pub fn tip_model_failed(reason: DownloadFailure, disk_bytes: u64) -> String {
    match reason {
        DownloadFailure::DiskFull => format!(
            "The disk has less than {} GB free, so make room and try again.",
            gb(disk_bytes)
        ),
        _ => failed_tip(reason).to_owned(),
    }
}

/// MB with 1 decimal (`tenthMb` of `VoicesSection.svelte`).
fn tenth_mb(bytes: u64) -> String {
    format!("{:.1}", bytes as f64 / 1_000_000.0)
}

/// Whole MB (`Math.round(bytes / 1_000_000)` of `Settings.svelte`).
fn whole_mb(bytes: u64) -> u64 {
    (bytes + 500_000) / 1_000_000
}

/// The section Subtitles.
pub struct SubtitlesSection {
    model: Entity<AppModel>,
    /// The time of the last `Remove` of the speech model: `Undo` and Ctrl+Z bring it back
    /// within 8 s (`modelRemovedAt` of `Settings.svelte`).
    removed_at: Option<Instant>,
    /// The list `Voices`, read each time the section shows.
    voices: Vec<VoiceInfo>,
    /// The focus of each row of the list: 1 Tab stop, then Up and Down.
    rows: Vec<FocusHandle>,
    /// The row of the list with the keyboard focus.
    active: usize,
    /// The count of the calls that give the list `Voices` (a read, a remove, an `Undo`): only
    /// the reply of the newest call sets the list, so an older list never puts a removed voice
    /// back.
    voice_reads: u64,
    /// The help glyph of `Voices`: it takes the focus when Del removed the last voice.
    voices_help: FocusHandle,
    _observe: [Subscription; 2],
}

impl Section for SubtitlesSection {
    fn new(
        model: Entity<AppModel>,
        _app: Entity<AppView>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let config = AppModel::observe(&model, PartKind::Config, cx, |_, cx| cx.notify());
        let models = AppModel::observe(&model, PartKind::Models, cx, |_, cx| cx.notify());
        Self {
            model,
            removed_at: None,
            voices: Vec::new(),
            rows: Vec::new(),
            active: 0,
            voice_reads: 0,
            voices_help: cx.focus_handle(),
            _observe: [config, models],
        }
    }

    fn shown(&mut self, shown: bool, _window: &mut Window, cx: &mut Context<Self>) {
        // `onMount` of `VoicesSection.svelte`: the list is read each time the section opens.
        if shown {
            self.read_voices(cx);
        }
    }

    fn key(
        &mut self,
        event: &KeyDownEvent,
        typing: bool,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        // Ctrl+Z after `Remove` (`onUndoKey` of `Settings.svelte`): not while a text input
        // has the focus, and only within 8 s of a `Remove`. After the 8 s the key is free.
        let keystroke = &event.keystroke;
        let ctrl_z = keystroke.modifiers.control
            && !keystroke.modifiers.alt
            && !keystroke.modifiers.shift
            && keystroke.key.eq_ignore_ascii_case("z");
        if !ctrl_z || typing || !self.undo_open(cx) {
            return false;
        }
        self.undo_remove_model(cx);
        true
    }
}

impl SubtitlesSection {
    /// The 8 s of `Undo` after `Remove` of the speech model run. After them `removed_at` is
    /// cleared: `Undo` restores nothing, and Ctrl+Z is free again.
    fn undo_open(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(at) = self.removed_at else {
            return false;
        };
        let now = cx.background_executor().now();
        if now.saturating_duration_since(at) > REMOVE_UNDO {
            self.removed_at = None;
            return false;
        }
        true
    }

    /// Run the call `job` of the model `which` through [`AppModel::model_action`]: the model
    /// takes the state that the call gives back, unless a newer backend event of that model
    /// came. The task gives the error of the call.
    fn model_action(
        &self,
        which: ModelKind,
        job: impl FnOnce(&AppState) -> AppResult<ModelState> + Send + 'static,
        cx: &mut Context<Self>,
    ) -> Task<AppResult<()>> {
        self.model
            .update(cx, |model, cx| model.model_action(which, cx, job))
    }

    /// [`Self::model_action`]; a failure shows `Failed` (`modelAction` of `Settings.svelte`).
    fn run_model_action(
        &self,
        which: ModelKind,
        job: impl FnOnce(&AppState) -> AppResult<ModelState> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let task = self.model_action(which, job, cx);
        cx.spawn(async move |this, cx| {
            if let Err(error) = task.await {
                this.update(cx, |this, cx| this.failed(&error, cx)).ok();
            }
        })
        .detach();
    }

    /// The snackbar `Failed` of a model or a voice action (the error goes to the log).
    fn failed(&self, error: &str, cx: &mut Context<Self>) {
        tracing::warn!("{error}");
        self.model.update(cx, |model, cx| {
            model.show_snack(Snack::new(Some(IconName::Cross), "Failed"), cx);
        });
    }

    /// `Download` and `Retry` of a model.
    fn download(&self, which: ModelKind, cx: &mut Context<Self>) {
        self.run_model_action(
            which,
            move |app| {
                Ok(match which {
                    ModelKind::Speech => app.download_subtitle_model(),
                    ModelKind::Voice => app.download_voice_model(),
                })
            },
            cx,
        );
    }

    /// `Cancel` of a download: the `.part` files go away.
    fn cancel(&self, which: ModelKind, cx: &mut Context<Self>) {
        self.run_model_action(
            which,
            move |app| {
                Ok(match which {
                    ModelKind::Speech => {
                        app.cancel_subtitle_model_download();
                        app.subtitle_model()
                    }
                    ModelKind::Voice => {
                        app.cancel_voice_model_download();
                        app.voice_model()
                    }
                })
            },
            cx,
        );
    }

    /// `Remove` of the voice model: no `Undo` (`VoicesSection.svelte` line 121).
    fn remove_voice_model(&self, cx: &mut Context<Self>) {
        self.run_model_action(ModelKind::Voice, |app| app.remove_voice_model(), cx);
    }

    /// `Remove` of the speech model: `Auto subtitles` goes off (the backend writes the config,
    /// so the section reads it again), and the snackbar `Model removed` has `Undo` for 8 s.
    fn remove_model(&mut self, cx: &mut Context<Self>) {
        // The backend reads, changes and writes the config file: the newest config of the
        // window goes to the file first, so a write in flight cannot put `auto` back later.
        let flush = self.model.read(cx).config_flush();
        let task = self.model_action(
            ModelKind::Speech,
            move |app| {
                flush.flush(app);
                app.remove_subtitle_model()
            },
            cx,
        );
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| match result {
                Ok(()) => {
                    this.model.update(cx, |model, cx| model.reload_config(cx));
                    this.removed_at = Some(cx.background_executor().now());
                    let section = cx.entity().downgrade();
                    let mut undo = SnackAction::new(
                        "Undo",
                        Rc::new(move |_, cx: &mut App| {
                            section
                                .update(cx, |section, cx| {
                                    if section.undo_open(cx) {
                                        section.undo_remove_model(cx);
                                    }
                                })
                                .ok();
                        }),
                    );
                    undo.hint = Some("Ctrl+Z".into());
                    let mut snack = Snack::new(None, "Model removed");
                    snack.undo = true;
                    snack.action = Some(undo);
                    this.model
                        .update(cx, |model, cx| model.show_snack(snack, cx));
                }
                Err(error) => this.failed(&error, cx),
            })
            .ok();
        })
        .detach();
    }

    /// `Undo` of `Remove` within 8 s ([`Self::undo_open`]): the model comes back, and `Auto
    /// subtitles` too when `Remove` turned it off (the backend writes the config).
    fn undo_remove_model(&mut self, cx: &mut Context<Self>) {
        self.removed_at = None;
        let flush = self.model.read(cx).config_flush();
        let task = self.model_action(
            ModelKind::Speech,
            move |app| {
                flush.flush(app);
                app.undo_remove_subtitle_model()
            },
            cx,
        );
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| match result {
                Ok(()) => this.model.update(cx, |model, cx| model.reload_config(cx)),
                Err(error) => tracing::warn!("{error}"),
            })
            .ok();
        })
        .detach();
    }

    /// The next call that gives the list `Voices`: its reply sets the list only while no newer
    /// call started.
    fn next_voice_read(&mut self) -> u64 {
        self.voice_reads += 1;
        self.voice_reads
    }

    /// Read the list `Voices` (`read` of `VoicesSection.svelte`).
    fn read_voices(&mut self, cx: &mut Context<Self>) {
        let read = self.next_voice_read();
        let task = self.model.read(cx).call(cx, |app| app.list_voices());
        cx.spawn(async move |this, cx| {
            let voices = task.await;
            this.update(cx, |this, cx| this.set_voices(read, voices, cx))
                .ok();
        })
        .detach();
    }

    /// The list of the call `read`; the list of an older call changes nothing.
    fn set_voices(&mut self, read: u64, voices: Vec<VoiceInfo>, cx: &mut Context<Self>) {
        if read != self.voice_reads {
            return;
        }
        self.active = self.active.min(voices.len().saturating_sub(1));
        // A row keeps its focus handle by its place, so the focus stays in the list after Del.
        self.rows.truncate(voices.len());
        while self.rows.len() < voices.len() {
            self.rows.push(cx.focus_handle());
        }
        if self.voices != voices {
            self.voices = voices;
            cx.notify();
        }
    }

    /// The cross of a voice and Del in the list: the snackbar `Voice removed` with the name and
    /// `Undo` for 8 s (spec section 22.13).
    fn remove_voice(&mut self, voice: &VoiceInfo, window: &mut Window, cx: &mut Context<Self>) {
        let id = voice.id.clone();
        let name = voice.name.clone();
        let read = self.next_voice_read();
        let task = self.model.read(cx).call(cx, move |app| {
            app.remove_voice(id).map(|_| app.list_voices())
        });
        self.voices_changed(read, task, "Voice removed", Some(name), window, cx);
    }

    /// `Remove all`: each voice, also the voice of the owner. The snackbar `Voices removed` has
    /// the count and `Undo` for 8 s.
    fn remove_all_voices(&mut self, cx: &mut Context<Self>) {
        let read = self.next_voice_read();
        let task = self.model.read(cx).call(cx, |app| {
            app.remove_all_voices()
                .map(|count| (count, app.list_voices()))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| match result {
                Ok((count, voices)) => {
                    this.set_voices(read, voices, cx);
                    this.undo_snack("Voices removed", count.to_string(), cx);
                }
                Err(error) => this.failed(&error, cx),
            })
            .ok();
        })
        .detach();
    }

    /// The list after a remove of `task`, then the snackbar `text` with `detail` and `Undo`.
    fn voices_changed(
        &mut self,
        read: u64,
        task: gpui::Task<Result<Vec<VoiceInfo>, String>>,
        text: &'static str,
        detail: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |this, window, cx| match result {
                Ok(voices) => {
                    this.set_voices_in_focus(read, voices, window, cx);
                    this.undo_snack(text, detail.unwrap_or_default(), cx);
                }
                Err(error) => this.failed(&error, cx),
            })
            .ok();
        })
        .detach();
    }

    /// [`Self::set_voices`] after a remove. When the focus was in a row that is gone (the last
    /// row), the new last row takes it: the focus stays in the list; with no row left, the help
    /// glyph of `Voices` takes it. A reply that comes while the focus is elsewhere (another
    /// section, another screen) moves no focus.
    fn set_voices_in_focus(
        &mut self,
        read: u64,
        voices: Vec<VoiceInfo>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let focused = self
            .rows
            .iter()
            .position(|row| row.contains_focused(window, cx));
        self.set_voices(read, voices, cx);
        if !focused.is_some_and(|index| index >= self.rows.len()) {
            return;
        }
        match self.rows.last() {
            Some(last) => {
                self.active = self.rows.len() - 1;
                window.focus(last, cx);
            }
            None => window.focus(&self.voices_help, cx),
        }
    }

    /// The snackbar of a removed voice: `Undo` (Ctrl+Z is its hint) for 8 s.
    fn undo_snack(&self, text: &'static str, detail: String, cx: &mut Context<Self>) {
        let section = cx.entity().downgrade();
        let mut undo = SnackAction::new(
            "Undo",
            Rc::new(move |_, cx: &mut App| {
                section
                    .update(cx, |section, cx| section.undo_voices(cx))
                    .ok();
            }),
        );
        undo.hint = Some("Ctrl+Z".into());
        let mut snack = Snack::new(None, text);
        snack.detail = Some(detail.into());
        snack.undo = true;
        snack.action = Some(undo);
        self.model
            .update(cx, |model, cx| model.show_snack(snack, cx));
    }

    /// `Undo` of the last remove of voices.
    fn undo_voices(&mut self, cx: &mut Context<Self>) {
        let read = self.next_voice_read();
        let task = self.model.read(cx).call(cx, |app| {
            app.undo_remove_voices().map(|_| app.list_voices())
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| match result {
                Ok(voices) => this.set_voices(read, voices, cx),
                Err(error) => tracing::warn!("{error}"),
            })
            .ok();
        })
        .detach();
    }

    /// Up and Down move in the list, Del removes the voice of the row with the focus (spec
    /// section 22.10 rule 6). The row with the focus is the active one, also when its cross
    /// has the focus after a click on it.
    fn list_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.voices.len();
        if count == 0 {
            return;
        }
        if let Some(index) = self
            .rows
            .iter()
            .position(|row| row.contains_focused(window, cx))
        {
            self.active = index;
        }
        match kit::key(event) {
            Some("down") => self.active = (self.active + 1).min(count - 1),
            Some("up") => self.active = self.active.saturating_sub(1),
            // A held Del is 1 remove: Windows repeats the key, the focus stays on the row of
            // the place, and each repeat would remove the next voice (the undo keeps only
            // the last one).
            Some("delete") if event.is_held => {
                cx.stop_propagation();
                return;
            }
            Some("delete") => {
                let voice = self.voices[self.active.min(count - 1)].clone();
                self.remove_voice(&voice, window, cx);
                cx.stop_propagation();
                return;
            }
            _ => return,
        }
        cx.stop_propagation();
        window.focus(&self.rows[self.active], cx);
        cx.notify();
    }

    /// The row of a model: `Model` or `Voice model` (spec sections 18.11 and 22.10).
    fn model_row(&self, which: ModelKind, state: ModelState, cx: &mut Context<Self>) -> AnyElement {
        let (id, name, ready_tip) = match which {
            ModelKind::Speech => ("model", "Model", TIP_MODEL_READY),
            ModelKind::Voice => ("voice-model", "Voice model", TIP_VOICE_MODEL_READY),
        };
        let size = |bytes: u64| match which {
            ModelKind::Speech => format!("{} GB", gb(bytes)),
            ModelKind::Voice => format!("{} MB", tenth_mb(bytes)),
        };
        let mb = |bytes: u64| match which {
            ModelKind::Speech => whole_mb(bytes).to_string(),
            ModelKind::Voice => tenth_mb(bytes),
        };
        let tip = match state {
            ModelState::Ready { .. } => ready_tip.to_owned(),
            ModelState::Downloading { total_bytes, .. } => match which {
                ModelKind::Speech => tip_model(total_bytes),
                ModelKind::Voice => tip_voice_model(total_bytes),
            },
            ModelState::None { download_bytes, .. } | ModelState::Failed { download_bytes, .. } => {
                match which {
                    ModelKind::Speech => tip_model(download_bytes),
                    ModelKind::Voice => tip_voice_model(download_bytes),
                }
            }
        };
        let this = cx.entity();
        let control = div().flex().items_center().gap(px(6.0));
        let control = match state {
            ModelState::Downloading {
                done_bytes,
                total_bytes,
            } => control
                .child(
                    ProgressBar::new(
                        format!("{id}-progress"),
                        "Download progress",
                        download_percent(&state) as f64,
                    )
                    // `.model-progress`
                    .w(px(160.0)),
                )
                .child(data(
                    format!("{id}-bytes"),
                    format!("{}/{} MB", mb(done_bytes), mb(total_bytes)),
                ))
                .child(
                    Button::new(format!("{id}-cancel"), "Cancel").on_click(move |_, _, cx| {
                        this.update(cx, |section, cx| section.cancel(which, cx));
                    }),
                ),
            ModelState::Ready { disk_bytes } => control
                .child(Mark::new(format!("{id}-ready"), MarkKind::Ok))
                .child(data(format!("{id}-disk"), format!("{} MB", mb(disk_bytes))))
                .child(
                    Button::new(format!("{id}-remove"), "Remove").on_click(move |_, _, cx| {
                        this.update(cx, |section, cx| match which {
                            ModelKind::Speech => section.remove_model(cx),
                            ModelKind::Voice => section.remove_voice_model(cx),
                        });
                    }),
                ),
            ModelState::None { download_bytes, .. } | ModelState::Failed { download_bytes, .. } => {
                control
                    .child(data(format!("{id}-size"), size(download_bytes)))
                    .child(Button::new(format!("{id}-download"), "Download").on_click(
                        move |_, _, cx| {
                            this.update(cx, |section, cx| section.download(which, cx));
                        },
                    ))
            }
        };
        let row = row(id, name, &tip, control, cx);
        let ModelState::Failed {
            reason, disk_bytes, ..
        } = state
        else {
            return row;
        };
        let tip = match which {
            ModelKind::Speech => tip_model_failed(reason, disk_bytes),
            ModelKind::Voice => failed_tip(reason).to_owned(),
        };
        let this = cx.entity();
        div()
            .flex()
            .flex_col()
            .debug_selector(|| format!("{id}-block"))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .debug_selector(|| format!("{id}-row-box"))
                    .child(row),
            )
            .child(spaced_bar(
                format!("{id}-failed-box"),
                InfoBar::new(format!("{id}-failed"), MarkKind::Error, "Download failed")
                    .tip(tip)
                    .action(Button::new(format!("{id}-retry"), "Retry").on_click(
                        move |_, _, cx| {
                            this.update(cx, |section, cx| section.download(which, cx));
                        },
                    )),
            ))
            .into_any_element()
    }

    /// The head of the list `Voices`: the name, the help glyph, the count and `More`.
    fn voices_head(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme(cx).colors;
        let this = cx.entity();
        div()
            .id("voices-head")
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
                    .child(text("voices-name", "Voices"))
                    .child(
                        Help::new("voices-help", "Voices", TIP_VOICES)
                            .with_focus(self.voices_help.clone()),
                    )
                    .child(
                        div()
                            .text_color(c.text_secondary)
                            .type_style(font::CAPTION)
                            .child(data("voices-count", self.voices.len().to_string())),
                    ),
            )
            .when(!self.voices.is_empty(), |el| {
                el.child(
                    MenuButton::new(
                        "voices-more",
                        "More",
                        vec![Some(MenuItem::new("Remove all", move |_, cx| {
                            this.update(cx, |section, cx| section.remove_all_voices(cx));
                        }))],
                    )
                    .end(),
                )
            })
    }

    /// The list `Voices`, or `No voices`.
    fn voices_list(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let c = theme(cx).colors;
        if self.voices.is_empty() {
            return div()
                .flex()
                .items_center()
                .h(px(44.0))
                .px(px(size::SPACE_2))
                .border_b(px(size::LINE))
                .border_color(c.stroke)
                .text_color(c.text_secondary)
                .child(text("voices-empty", "No voices"))
                .into_any_element();
        }
        if let Some(index) = self
            .rows
            .iter()
            .position(|row| row.contains_focused(window, cx))
        {
            self.active = index;
        }
        let (now, offset) = local_now();
        let rows = self.voices.iter().enumerate().map(|(index, voice)| {
            let focus = self.rows[index].clone().tab_stop(index == self.active);
            let count = format!(
                "{} {}",
                voice.clips,
                if voice.clips == 1 { "clip" } else { "clips" }
            );
            let day = if day_label(voice.last_unix_ms, now, offset) == "Today" {
                "Today".to_owned()
            } else {
                date_text(voice.last_unix_ms, now, offset)
            };
            // A row has the ID of its place: its focus handle is kept by its place too.
            let id = SharedString::from(format!("voice-{index}"));
            let this = cx.entity();
            let removed = voice.clone();
            let remove_name = format!("Remove {}", voice.name);
            div()
                .id(id.clone())
                .debug_selector(|| id.to_string())
                .role(Role::ListItem)
                .aria_label(SharedString::from(format!("{}, {count}", voice.name)))
                .track_focus(&focus)
                .relative()
                .flex()
                .items_center()
                .gap(px(size::SPACE_3))
                .h(px(32.0))
                .px(px(size::SPACE_2))
                .border_b(px(size::LINE))
                .border_color(c.stroke)
                .hover(|s| s.bg(c.surface_hover))
                .when(focus.contains_focused(window, cx), |el| {
                    el.bg(c.surface_hover)
                })
                .child(Icon::new(IconName::Voice, c.text_secondary).size(12.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .child(data(format!("{id}-name"), voice.name.clone())),
                )
                .child(
                    div()
                        .flex_none()
                        .whitespace_nowrap()
                        .text_color(c.text_tertiary)
                        .type_style(font::CAPTION)
                        .child(data(format!("{id}-data"), format!("{count} · {day}"))),
                )
                .child(
                    IconButton::new(format!("{id}-remove"), IconName::Cross, remove_name.clone())
                        .quiet()
                        .title(remove_name)
                        // `tabindex="-1"` (`VoicesSection.svelte` line 175): the list is 1 Tab
                        // stop.
                        .tab_stop(false)
                        .on_click(move |_, window, cx| {
                            this.update(cx, |section, cx| {
                                section.remove_voice(&removed, window, cx);
                            });
                        }),
                )
                .children(kit::focus_ring(&focus, 0.0, Look::Rest, window, cx))
        });
        div()
            .id("voice-list")
            .role(Role::List)
            .aria_label("Voices")
            .key_context(kit::CONTROL)
            .flex()
            .flex_col()
            .on_key_down(cx.listener(Self::list_key))
            .children(rows)
            .into_any_element()
    }
}

impl Render for SubtitlesSection {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let section = div().flex().flex_col();
        let Some(config) = self.model.read(cx).config(cx).cloned() else {
            return section;
        };
        let models = self.model.read(cx).models(cx);
        let ready = matches!(models.speech, Some(ModelState::Ready { .. }));
        let mut rows: Vec<AnyElement> = Vec::with_capacity(6);

        let m = self.model.clone();
        rows.push(row(
            "auto-subtitles",
            "Auto subtitles",
            if ready { TIP_AUTO } else { TIP_AUTO_NO_MODEL },
            Switch::new(
                "auto-subtitles",
                "Auto subtitles",
                ready && config.subtitles.auto,
            )
            .disabled(!ready)
            .on_change(move |on, _, cx| {
                let on = *on;
                m.update(cx, |m, cx| m.update_config(|c| c.subtitles.auto = on, cx));
            }),
            cx,
        ));
        if let Some(speech) = models.speech {
            rows.push(self.model_row(ModelKind::Speech, speech, cx));
        }
        if let Some(voice) = models.voice {
            rows.push(self.model_row(ModelKind::Voice, voice, cx));
        }

        let m = self.model.clone();
        rows.push(row(
            "remember-voices",
            "Remember voices",
            TIP_REMEMBER,
            Switch::new(
                "remember-voices",
                "Remember voices",
                config.subtitles.remember_voices,
            )
            .on_change(move |on, _, cx| {
                let on = *on;
                m.update(cx, |m, cx| {
                    m.update_config(|c| c.subtitles.remember_voices = on, cx);
                });
            }),
            cx,
        ));
        rows.push(self.voices_head(cx).into_any_element());
        rows.push(self.voices_list(window, cx));
        section.children(rows)
    }
}

#[cfg(test)]
mod tests {
    //! Ctrl+Z after the 8 s of `Undo`: the key is free again (`Section::key` gives `false`).

    use std::sync::Arc;
    use std::time::Duration;

    use gpui::{AppContext as _, Keystroke, TestAppContext, VisualTestContext};

    use super::*;
    use crate::model::{Startup, quiet_app};
    use crate::screens::settings::SettingsView;
    use crate::shell::{Route, ScreenId};

    fn section(cx: &mut TestAppContext) -> (Entity<SubtitlesSection>, &mut VisualTestContext) {
        cx.update(|cx| {
            crate::kit::init(cx);
            crate::shell::init(cx);
            cx.set_reduce_motion(false);
        });
        let model =
            cx.new(|cx| AppModel::new(quiet_app(Arc::new(Default::default())), Startup::Quiet, cx));
        let (view, cx) = cx.add_window_view(move |window, cx| {
            AppView::new(model, Route::settings(Some("subtitles")), false, window, cx)
        });
        cx.run_until_parked();
        let section = cx.update(|_, cx| {
            view.read(cx)
                .screen_view(ScreenId::Settings)
                .cloned()
                .and_then(|view| view.downcast::<SettingsView>().ok())
                .and_then(|settings| settings.read(cx).section_of("Subtitles").cloned())
                .and_then(|view| view.downcast::<SubtitlesSection>().ok())
                .expect("the section Subtitles")
        });
        (section, cx)
    }

    /// Give the section Ctrl+Z: `true` when it took the key.
    fn ctrl_z(section: &Entity<SubtitlesSection>, cx: &mut VisualTestContext) -> bool {
        let event = KeyDownEvent {
            keystroke: Keystroke::parse("ctrl-z").expect("a key"),
            is_held: false,
            prefer_character_input: false,
        };
        let taken = cx.update(|window, cx| {
            section.update(cx, |section, cx| {
                Section::key(section, &event, false, window, cx)
            })
        });
        cx.run_until_parked();
        taken
    }

    #[gpui::test]
    fn after_the_8_s_of_undo_ctrl_z_is_free_again(cx: &mut TestAppContext) {
        let (section, cx) = section(cx);
        cx.update(|_, cx| section.update(cx, |section, cx| section.remove_model(cx)));
        cx.run_until_parked();
        assert!(
            cx.update(|_, cx| section.read(cx).removed_at.is_some()),
            "Remove ended"
        );
        cx.executor().advance_clock(Duration::from_millis(8_100));
        cx.run_until_parked();
        assert!(!ctrl_z(&section, cx), "the key goes on");
        assert!(cx.update(|_, cx| section.read(cx).removed_at.is_none()));
        assert!(!ctrl_z(&section, cx), "also the next time");
    }

    #[gpui::test]
    fn within_the_8_s_ctrl_z_is_taken_once(cx: &mut TestAppContext) {
        let (section, cx) = section(cx);
        cx.update(|_, cx| section.update(cx, |section, cx| section.remove_model(cx)));
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(7_000));
        cx.run_until_parked();
        assert!(ctrl_z(&section, cx), "Undo");
        assert!(!ctrl_z(&section, cx), "nothing more to undo");
    }

    /// The list of an older call that ends after a newer one (a read of the open that ends
    /// after a remove) puts no removed voice back (AREA review, part A2).
    #[gpui::test]
    fn an_older_list_of_voices_puts_no_removed_voice_back(cx: &mut TestAppContext) {
        let (section, cx) = section(cx);
        let mira = VoiceInfo {
            id: "v1".into(),
            name: "Mira".into(),
            color: "#808080".into(),
            own: false,
            clips: 3,
            last_unix_ms: 0,
        };
        let shown = cx.update(|_, cx| {
            section.update(cx, |section, cx| {
                let read = section.next_voice_read();
                let remove = section.next_voice_read();
                section.set_voices(remove, Vec::new(), cx);
                section.set_voices(read, vec![mira], cx);
                section.voices.len()
            })
        });
        assert_eq!(shown, 0, "the older list put the voice back");
    }
}
