//! The list of the export queue (`Queue.svelte`): the popup above the status bar that the Queue
//! button and `Q` open.
//!
//! # The contract of the popup
//!
//! 1. The shell builds the view at the first open ([`QueuePopup::new`]) and keeps it. `new`
//!    runs inside an update of the [`AppView`]: do not read or update `app` there.
//! 2. The shell calls [`QueuePopup::shown`] at each open (`true`) and each close (`false`). At
//!    an open the popup takes the focus (`Queue.svelte` line 168: the first job, else the
//!    first button of the head, else the popup). `shown` also runs inside an update of the
//!    [`AppView`]: do not read or update `app` there.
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

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::Instant;

use fn8_types::events::RecorderState;
use fn8_ui::{ExportOutput, ExportState, JobKind, QueuedExport};
use fn8_view::format::{export_failure, plain_size, size_badge, target_text};
use fn8_view::motion::MotionToken;
use fn8_view::subtitles::SUBTITLES_FAILED;
use gpui::{
    AnimationExt as _, AnyElement, AnyView, App, AppContext as _, Context, ElementId, Entity,
    FocusHandle, Focusable, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _,
    Render, Role, ScrollHandle, SharedString, StatefulInteractiveElement as _, StyleRefinement,
    Styled as _, Subscription, Task, WeakEntity, Window, div, point, prelude::FluentBuilder as _,
    px,
};

use crate::icons::IconName;
use crate::kit::bars::ProgressBar;
use crate::kit::{
    self, Button, ButtonSize, Help, IconButton, InfoBar, KindTag, Mark, MarkKind, ScrollArea,
    SizeBadge, StyleExt as _, Switch, data, text, tip_view, transparent,
};
use crate::model::{AppModel, PartKind};
use crate::shell::{AppView, Route};
use crate::theme::{self, font, size, theme};

/// Width of the queue popup (`design/v2/components.css`, `.queue`).
const QUEUE_WIDTH: f32 = 640.0;
/// Height of the queue header (`.queue-head`).
const HEAD_HEIGHT: f32 = 36.0;
/// Height of one job row (`.job`).
const ROW_HEIGHT: f32 = 32.0;
/// Height of the empty state (`.queue-empty`).
const EMPTY_HEIGHT: f32 = 96.0;
/// Height of the `Waiting` info bar plus its vertical margins (`.queue > .infobar`).
const WAITING_BAR_SPACE: f32 = 36.0 + size::SPACE_2 * 2.0;
/// Width of the target column (`.job`, spec section 16.10).
const TARGET_WIDTH: f32 = 120.0;
/// Minimum width of the end column (`.job`, spec section 16.10).
const END_WIDTH: f32 = 272.0;
/// Width of the percent label (`.job-percent`).
const PERCENT_WIDTH: f32 = 32.0;
/// Tooltip of `Wait for game` (`Queue.svelte` line 202, spec section 15.9).
pub const TIP_WAIT_FOR_GAME: &str =
    "The queue waits while a game records, so an export never lowers the FPS.";
/// Tooltip of the `Waiting` info bar (`Queue.svelte` line 209, spec section 15.9).
pub const TIP_WAITING: &str = "The queue starts again when the game closes.";

/// Whole-percent progress of a running job (`Queue.svelte` line 53).
pub fn job_percent(job: &QueuedExport) -> u32 {
    match job.state {
        ExportState::Running {
            done_ms, total_ms, ..
        } if total_ms > 0 => ((f64::from(done_ms) / f64::from(total_ms)) * 100.0).round() as u32,
        _ => 0,
    }
}

/// Target label of a subtitles job (`Queue.svelte` line 64, spec sections 18.12 and 22.11).
pub const fn subtitles_target(kind: JobKind) -> &'static str {
    match kind {
        JobKind::AutoSubtitles => "Auto subtitles",
        JobKind::SplitVoices => "Split voices",
        JobKind::Subtitles | JobKind::Export => "Subtitles",
    }
}

/// Target label of any job (`Queue.svelte` lines 237 to 243).
pub fn job_target_text(job: &QueuedExport) -> String {
    if job.kind != JobKind::Export {
        subtitles_target(job.kind).to_owned()
    } else {
        target_text(job.target, job.keyframe_copy)
    }
}

/// State word of a job for `data-state` and its accessible name (`Queue.svelte` line 57).
pub const fn job_state_word(state: &ExportState) -> &'static str {
    match state {
        ExportState::Running { .. } => "running",
        ExportState::Queued => "queued",
        ExportState::Done { .. } | ExportState::Transcribed { .. } => "done",
        ExportState::Failed { .. } => "failed",
        ExportState::Cancelled => "cancelled",
    }
}

/// Accessible name of a job row: clip, action, target and state (`Queue.svelte` lines 56 to 61,
/// spec sections 16.10 rule 7 and 18.12 rule 2).
pub fn job_accessible_name(job: &QueuedExport, name: &str) -> String {
    let state = job_state_word(&job.state);
    let action = if job.kind == JobKind::Export {
        let verb = if job.output == ExportOutput::Save {
            "Save"
        } else {
            "Save as new"
        };
        format!("{verb}, {}", target_text(job.target, job.keyframe_copy))
    } else {
        subtitles_target(job.kind).to_owned()
    };
    let base = format!("{name}, {action}, {state}");
    if matches!(job.state, ExportState::Running { .. }) {
        format!("{base}, {}%", job_percent(job))
    } else {
        base
    }
}

/// Split and order `jobs` as `Queue.svelte` lines 35 to 48: running, queued (non-auto), queued
/// auto subtitles, then finished (newest first, hiding replaced or reverted done `Save` rows).
/// Returns `(ordered, open_count, finished_count)`.
pub fn order_jobs<'a>(
    jobs: &'a [QueuedExport],
    reverted_through: &HashMap<PathBuf, u64>,
) -> (Vec<&'a QueuedExport>, usize, usize) {
    let gone = |job: &QueuedExport| {
        job.output == ExportOutput::Save
            && matches!(job.state, ExportState::Done { .. })
            && (job.id <= reverted_through.get(&job.clip_path).copied().unwrap_or(0)
                || jobs.iter().any(|later| {
                    later.id > job.id
                        && later.output == ExportOutput::Save
                        && later.clip_path == job.clip_path
                        && matches!(later.state, ExportState::Done { .. })
                }))
    };
    let mut ordered = Vec::with_capacity(jobs.len());
    ordered.extend(
        jobs.iter()
            .filter(|job| matches!(job.state, ExportState::Running { .. })),
    );
    ordered.extend(jobs.iter().filter(|job| {
        matches!(job.state, ExportState::Queued) && job.kind != JobKind::AutoSubtitles
    }));
    ordered.extend(jobs.iter().filter(|job| {
        matches!(job.state, ExportState::Queued) && job.kind == JobKind::AutoSubtitles
    }));
    let open_count = ordered.len();
    ordered.extend(
        jobs.iter()
            .filter(|job| job.state.is_finished() && !gone(job))
            .rev(),
    );
    let finished_count = ordered.len() - open_count;
    (ordered, open_count, finished_count)
}

/// Render data for one job row: a row view notifies only when this changes.
#[derive(Clone, Debug, PartialEq)]
struct RowData {
    job: QueuedExport,
    name: SharedString,
    /// True when the row is the active item of the list (`tabindex=0`).
    active: bool,
    /// True while the row's `Copy` button shows `Copied`.
    copied: bool,
    /// True for the last open job when finished jobs follow (`.job--last:not(:last-child)`).
    divider_strong: bool,
    /// True for the last row in the list (no bottom border).
    is_last: bool,
    /// True while the popup is open (false during close motion: no click handlers or Tab stops).
    open: bool,
}

/// Motion state for one job row: entrance wipe (`queueRowIn`) and vertical reorder slide (FLIP).
#[derive(Clone, Debug, Default)]
struct RowMotion {
    /// Generation of the entrance animation (`Some`: row entered while the queue was open).
    enter_gen: Option<u64>,
    /// Vertical offset in px to slide from on reorder (`0.0`: no active slide).
    move_from_dy: f32,
    /// Generation of the reorder slide animation.
    move_gen: u64,
}

/// One row of the export queue, cached independently so a percent step of 1 job draws only its
/// own row.
struct JobRowView {
    data: RowData,
    motion: RowMotion,
    focus: FocusHandle,
    popup: WeakEntity<QueuePopup>,
    /// Count of `render` calls on this row (measured by tests).
    draws: u32,
    _subscriptions: Vec<Subscription>,
}

impl JobRowView {
    fn new(
        data: RowData,
        enter_gen: Option<u64>,
        popup: WeakEntity<QueuePopup>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        let focus_popup = popup.clone();
        let subscriptions = vec![
            cx.on_focus_in(&focus, window, move |this, _, cx| {
                if !this.data.open {
                    return;
                }
                if !this.data.active {
                    let id = this.data.job.id;
                    let popup = focus_popup.clone();
                    // Defer to avoid re-entering `QueuePopup` if focus changed inside `shown`.
                    cx.defer(move |cx| {
                        popup.update(cx, |popup, cx| popup.set_active(id, cx)).ok();
                    });
                }
                cx.notify();
            }),
            cx.on_focus_out(&focus, window, |this, _, _, cx| {
                if this.data.open {
                    cx.notify();
                }
            }),
        ];
        Self {
            data,
            motion: RowMotion {
                enter_gen,
                move_from_dy: 0.0,
                move_gen: 0,
            },
            focus,
            popup,
            draws: 0,
            _subscriptions: subscriptions,
        }
    }

    /// Update the row data; notify only when the visible data or motion changed.
    fn update_row(&mut self, next: RowData, move_dy: Option<f32>, cx: &mut Context<Self>) {
        let mut changed = false;
        if self.data != next {
            self.data = next;
            changed = true;
        }
        if let Some(dy) = move_dy
            && dy.abs() > 0.5
        {
            self.motion.move_from_dy = dy;
            self.motion.move_gen += 1;
            changed = true;
        }
        if changed {
            cx.notify();
        }
    }

    fn clear_motion(&mut self) {
        self.motion.enter_gen = None;
        self.motion.move_from_dy = 0.0;
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.data.open {
            return;
        }
        let mods = event.keystroke.modifiers;
        let key = event.keystroke.key.as_str();
        let plain = !mods.control && !mods.alt && !mods.platform && !mods.shift;
        let id = self.data.job.id;
        let popup = self.popup.clone();
        if plain && key == "down" {
            cx.stop_propagation();
            window.defer(cx, move |window, cx| {
                popup
                    .update(cx, |popup, cx| popup.move_active(1, window, cx))
                    .ok();
            });
        } else if plain && key == "up" {
            cx.stop_propagation();
            window.defer(cx, move |window, cx| {
                popup
                    .update(cx, |popup, cx| popup.move_active(-1, window, cx))
                    .ok();
            });
        } else if plain && key == "enter" && self.focus.is_focused(window) {
            // Enter opens the clip only when the row itself has focus, not a child button.
            cx.stop_propagation();
            window.defer(cx, move |window, cx| {
                popup
                    .update(cx, |popup, cx| popup.open_job(id, window, cx))
                    .ok();
            });
        } else if mods.control && !mods.alt && !mods.platform && !mods.shift && key == "c" {
            cx.stop_propagation();
            window.defer(cx, move |_, cx| {
                popup.update(cx, |popup, cx| popup.copy_job(id, cx)).ok();
            });
        } else if plain && key == "o" {
            cx.stop_propagation();
            window.defer(cx, move |_, cx| {
                popup
                    .update(cx, |popup, cx| popup.open_job_folder(id, cx))
                    .ok();
            });
        } else if plain && key == "r" {
            cx.stop_propagation();
            window.defer(cx, move |window, cx| {
                popup
                    .update(cx, |popup, cx| popup.retry_job(id, window, cx))
                    .ok();
            });
        } else if plain && key == "delete" {
            cx.stop_propagation();
            window.defer(cx, move |_, cx| {
                popup.update(cx, |popup, cx| popup.cancel_job(id, cx)).ok();
            });
        }
    }

    /// Build the static visual row (`RowData` with optional interactivity).
    fn render_content(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let c = theme(cx).colors;
        let job = &self.data.job;
        let id = job.id;
        let open = self.data.open;
        let name = self.data.name.clone();
        let row_label = job_accessible_name(job, &name);
        let cancelled = matches!(job.state, ExportState::Cancelled);
        let focused_self = open && self.focus.is_focused(window);
        let focused_within = open && self.focus.contains_focused(window, cx);
        let show_ring = focused_self && window.last_input_was_keyboard();

        let mark_kind = match job.state {
            ExportState::Running { .. } => MarkKind::Run,
            ExportState::Queued => MarkKind::Wait,
            ExportState::Done { .. } | ExportState::Transcribed { .. } => MarkKind::Ok,
            ExportState::Failed { .. } => MarkKind::Fail,
            ExportState::Cancelled => MarkKind::Cancelled,
        };

        let name_el: AnyElement = match &job.state {
            ExportState::Done { .. } | ExportState::Transcribed { .. } if open => {
                let popup = self.popup.clone();
                let open_id = format!("job-{id}-open");
                div()
                    .id(ElementId::from(open_id.clone()))
                    .debug_selector(move || open_id.clone())
                    .role(Role::Button)
                    .aria_label(name.clone())
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .bg(transparent())
                    .text_color(c.text)
                    .cursor_pointer()
                    .hover(|s| s.underline())
                    .tooltip(|_, cx| tip_view("Edit (Enter)".into(), cx))
                    .on_click(move |_, window, cx| {
                        popup
                            .update(cx, |popup, cx| popup.open_job(id, window, cx))
                            .ok();
                    })
                    .child(data(format!("job-{id}-name"), name.clone()))
                    .into_any_element()
            }
            _ => div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .text_color(if cancelled { c.text_tertiary } else { c.text })
                .child(data(format!("job-{id}-name"), name.clone()))
                .into_any_element(),
        };

        let target_str = job_target_text(job);
        let target_el = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.0))
            .w(px(TARGET_WIDTH))
            .overflow_hidden()
            .text_color(c.text_tertiary)
            .type_style(font::CAPTION)
            .whitespace_nowrap()
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(data(format!("job-{id}-target"), target_str)),
            )
            .when(
                job.kind == JobKind::Export && job.output == ExportOutput::SaveAsNew,
                |el| el.child(KindTag::new(format!("job-{id}-new"), "New")),
            );

        let end_el = self.render_end(cx);

        let border_color = if self.data.divider_strong {
            c.stroke_control
        } else {
            c.stroke
        };
        let row_selector = format!("job-{id}");
        let row = div()
            .id(ElementId::from(row_selector.clone()))
            .debug_selector(move || row_selector.clone())
            .role(Role::ListItem)
            .aria_label(row_label)
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(size::SPACE_2))
            .w_full()
            .h(px(ROW_HEIGHT))
            .pl(px(size::SPACE_3))
            .pr(px(size::SPACE_2))
            .when(!self.data.is_last, |el| {
                el.border_b(px(size::LINE)).border_color(border_color)
            })
            .bg(if focused_within {
                c.surface_hover
            } else {
                c.surface_raised
            })
            .when(open, |el| {
                el.key_context(kit::CONTROL)
                    .track_focus(&self.focus.clone().tab_stop(self.data.active))
                    .hover(|s| s.bg(c.surface_hover))
                    .on_key_down(cx.listener(Self::on_key_down))
            })
            .child(Mark::new(format!("job-{id}-mark"), mark_kind))
            .child(name_el)
            .child(target_el)
            .child(end_el)
            .when(show_ring, |el| {
                // Inset focus ring (`.job:focus-visible { outline-offset: -2px }`).
                el.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .bottom_0()
                        .border(px(size::LINE_STRONG))
                        .border_color(c.focus),
                )
            });

        let motion = kit::motion_on(cx);
        let row: AnyElement = if motion && let Some(enter_gen) = self.motion.enter_gen {
            div()
                .w_full()
                .overflow_hidden()
                .child(row)
                .with_animation(
                    ElementId::NamedInteger("job-enter".into(), enter_gen),
                    kit::motion_animation(MotionToken::Enter, false),
                    |el, t| el.opacity(t).h(px(ROW_HEIGHT * t)),
                )
                .into_any_element()
        } else {
            row.into_any_element()
        };

        if motion && self.motion.move_from_dy.abs() > 0.5 {
            let dy = self.motion.move_from_dy;
            div()
                .relative()
                .w_full()
                .bg(c.surface_raised)
                .child(row)
                .with_animation(
                    ElementId::NamedInteger("job-move".into(), self.motion.move_gen),
                    kit::motion_animation(MotionToken::Move, false),
                    move |el, t| el.top(px(dy * (1.0 - t))),
                )
                .into_any_element()
        } else {
            row
        }
    }

    fn render_end(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = theme(cx).colors;
        let job = &self.data.job;
        let id = job.id;
        let open = self.data.open;
        let name = self.data.name.clone();
        let is_running = matches!(job.state, ExportState::Running { .. });
        let is_done = matches!(job.state, ExportState::Done { .. });

        let mut end = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_end()
            .gap(px(6.0))
            .min_w(px(END_WIDTH))
            .when(!is_done, |el| el.w(px(END_WIDTH)));

        match &job.state {
            ExportState::Running { .. } => {
                let percent = job_percent(job);
                let progress_name = if job.kind == JobKind::Export {
                    "Export progress"
                } else {
                    "Subtitles progress"
                };
                end = end
                    .child(div().flex_1().min_w_0().child(ProgressBar::new(
                        format!("job-{id}-progress"),
                        progress_name,
                        f64::from(percent),
                    )))
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .justify_end()
                            .w(px(PERCENT_WIDTH))
                            .text_color(c.text_secondary)
                            .type_style(font::CAPTION)
                            .child(data(format!("job-{id}-percent"), format!("{percent}%"))),
                    );
            }
            ExportState::Queued => {
                end = end.child(
                    div()
                        .text_color(c.text_tertiary)
                        .type_style(font::CAPTION)
                        .child(text(format!("job-{id}-state"), "Queued")),
                );
            }
            ExportState::Transcribed { lines, .. } => {
                let label: AnyElement = if *lines == 0 {
                    text(format!("job-{id}-state"), "No speech").into_any_element()
                } else {
                    let word = if *lines == 1 { "line" } else { "lines" };
                    data(format!("job-{id}-state"), format!("{lines} {word}")).into_any_element()
                };
                end = end.child(
                    div()
                        .text_color(c.text_tertiary)
                        .type_style(font::CAPTION)
                        .child(label),
                );
            }
            ExportState::Done { clip, .. } => {
                let edited = job.output == ExportOutput::Save && clip.edited.is_some();
                let (badge_text, over) = match clip.meta.limit_bytes {
                    Some(limit) => {
                        let badge = size_badge(clip.meta.bytes, limit);
                        (badge.text, Some(badge.over))
                    }
                    None => (plain_size(clip.meta.bytes, false), None),
                };
                let copy_popup = self.popup.clone();
                let folder_popup = self.popup.clone();
                // CCR 1: row buttons use kit Button (`tab_stop(false)` and 24 px height requested).
                let copy_btn = if self.data.copied {
                    Button::new(format!("job-{id}-copy"), "Copied").icon(IconName::Check)
                } else {
                    Button::new(format!("job-{id}-copy"), "Copy")
                }
                .size(ButtonSize::Small)
                .title("Copy (Ctrl+C)")
                .disabled(!open)
                .on_click(move |_, _, cx| {
                    copy_popup
                        .update(cx, |popup, cx| popup.copy_job(id, cx))
                        .ok();
                });
                let folder_btn = Button::new(format!("job-{id}-folder"), "Folder")
                    .size(ButtonSize::Small)
                    .title("Folder (O)")
                    .disabled(!open)
                    .on_click(move |_, _, cx| {
                        folder_popup
                            .update(cx, |popup, cx| popup.open_job_folder(id, cx))
                            .ok();
                    });
                end = end
                    .child(
                        SizeBadge::new(format!("job-{id}-size"), badge_text, over).edited(edited),
                    )
                    .child(copy_btn)
                    .child(folder_btn);
            }
            ExportState::Failed { error } => {
                let (title, tip) = if job.kind == JobKind::Export {
                    let failure = export_failure(error);
                    (failure.title, failure.tip)
                } else {
                    ("Subtitles failed", SUBTITLES_FAILED)
                };
                let retry_popup = self.popup.clone();
                let retry_btn = Button::new(format!("job-{id}-retry"), "Retry")
                    .size(ButtonSize::Small)
                    .title("Retry (R)")
                    .disabled(!open)
                    .on_click(move |_, window, cx| {
                        retry_popup
                            .update(cx, |popup, cx| popup.retry_job(id, window, cx))
                            .ok();
                    });
                end = end
                    .child(
                        div()
                            .id(format!("job-{id}-error"))
                            .min_w_0()
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .type_style(font::CAPTION_STRONG)
                            .tooltip(move |_, cx| tip_view(tip.into(), cx))
                            .child(text(format!("job-{id}-error-text"), title)),
                    )
                    .child(retry_btn);
            }
            ExportState::Cancelled => {
                let retry_popup = self.popup.clone();
                let retry_btn = Button::new(format!("job-{id}-retry"), "Retry")
                    .size(ButtonSize::Small)
                    .title("Retry (R)")
                    .disabled(!open)
                    .on_click(move |_, window, cx| {
                        retry_popup
                            .update(cx, |popup, cx| popup.retry_job(id, window, cx))
                            .ok();
                    });
                end = end
                    .child(
                        div()
                            .text_color(c.text_tertiary)
                            .type_style(font::CAPTION)
                            .child(text(format!("job-{id}-state"), "Cancelled")),
                    )
                    .child(retry_btn);
            }
        }

        if is_running || matches!(job.state, ExportState::Queued) {
            let cancel_popup = self.popup.clone();
            // CCR 1: Cancel uses kit IconButton (`tab_stop(false)` and 24 px size requested).
            let cancel_btn = IconButton::new(
                format!("job-{id}-cancel"),
                IconName::Cross,
                format!("Cancel {name}"),
            )
            .quiet()
            .title("Cancel (Del)")
            .disabled(!open)
            .on_click(move |_, _, cx| {
                cancel_popup
                    .update(cx, |popup, cx| popup.cancel_job(id, cx))
                    .ok();
            });
            end = end.child(cancel_btn);
        }

        end.into_any_element()
    }
}

impl Focusable for JobRowView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for JobRowView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.draws += 1;
        self.render_content(window, cx)
    }
}

/// A removed row shown briefly while its exit motion (`queueRowOut`) runs: non-interactive.
struct LeavingRow {
    id: u64,
    generation: u64,
    name: SharedString,
    target: SharedString,
    is_new: bool,
    mark: MarkKind,
    started: Instant,
}

/// The popup of the export queue.
pub struct QueuePopup {
    model: Entity<AppModel>,
    app: Entity<AppView>,
    focus: FocusHandle,
    scroll: ScrollHandle,
    /// The queue is open (not its close motion).
    open: bool,
    /// Ordered IDs of the visible jobs.
    ordered: Vec<u64>,
    /// Number of running + queued jobs at the start of `ordered`.
    open_count: usize,
    /// Number of finished jobs at the end of `ordered`.
    finished_count: usize,
    /// Cached row views keyed by job ID so a percent step draws only the running row.
    rows: HashMap<u64, Entity<JobRowView>>,
    /// The ID of the job with the focus of the list.
    active: Option<u64>,
    /// A new job ID returned by `retry_export_job` waiting to arrive in `UiEvent::Exports`.
    pending_retry: Option<u64>,
    /// The done job whose `Copy` button shows `Copied`.
    copied_id: Option<u64>,
    copied_gen: u64,
    _copied_timer: Option<Task<()>>,
    /// Snapshot of header/bar state so `QueuePopup` only notifies itself when structure changes.
    wait_for_game: bool,
    waiting_game: Option<SharedString>,
    /// Monotonic counter for row entrance animations.
    motion_gen: u64,
    /// Rows leaving with `queueRowOut` while motion is on.
    leaving: Vec<LeavingRow>,
    _leaving_timer: Option<Task<()>>,
    /// Count of `QueuePopup::render` calls (for performance and closed-idle tests).
    draws: u32,
    _subscriptions: Vec<Subscription>,
}

impl QueuePopup {
    /// The popup of the queue of `model` in the window of `app`. It runs inside an update of
    /// the app view: do not read or update `app` here.
    pub fn new(
        model: Entity<AppModel>,
        app: Entity<AppView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscriptions = [
            PartKind::Jobs,
            PartKind::Config,
            PartKind::Status,
            PartKind::QueueNames,
        ]
        .into_iter()
        .map(|kind| {
            AppModel::observe_in(&model, kind, window, cx, |this: &mut Self, window, cx| {
                if !this.open {
                    return;
                }
                this.sync(true, window, cx);
            })
        })
        .collect();
        let mut popup = Self {
            model,
            app,
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            open: false,
            ordered: Vec::new(),
            open_count: 0,
            finished_count: 0,
            rows: HashMap::new(),
            active: None,
            pending_retry: None,
            copied_id: None,
            copied_gen: 0,
            _copied_timer: None,
            wait_for_game: false,
            waiting_game: None,
            motion_gen: 0,
            leaving: Vec::new(),
            _leaving_timer: None,
            draws: 0,
            _subscriptions: subscriptions,
        };
        popup.sync(false, window, cx);
        popup
    }

    /// The queue opens (`true`: take the focus) or closes (`false`: the close motion follows,
    /// and the shell moves the focus).
    pub fn shown(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.open = open;
        self.leaving.clear();
        self._leaving_timer = None;
        if !open {
            self.copied_id = None;
            self._copied_timer = None;
            self.pending_retry = None;
            for row in self.rows.values() {
                row.update(cx, |row, cx| {
                    row.clear_motion();
                    let mut next = row.data.clone();
                    next.open = false;
                    next.copied = false;
                    row.update_row(next, None, cx);
                });
            }
            cx.notify();
            return;
        }
        // Clear any stale row animations from before the popup opened (spec 23.2 rule 1).
        for row in self.rows.values() {
            row.update(cx, |row, _| row.clear_motion());
        }
        self.sync(false, window, cx);
        self.active = self.ordered.first().copied();
        self.sync_active_flags(cx);
        if let Some(first_id) = self.active
            && let Some(row) = self.rows.get(&first_id)
        {
            let handle = row.read(cx).focus_handle(cx);
            window.focus(&handle, cx);
        } else {
            window.focus(&self.focus, cx);
        }
        cx.notify();
    }

    /// The queue is open (not its close motion).
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Count of `render` calls on the cached row of job `id` (for performance tests).
    pub fn row_draws(&self, id: u64, cx: &App) -> Option<u32> {
        self.rows.get(&id).map(|row| row.read(cx).draws)
    }

    /// Count of `render` calls on the popup container itself (for performance and idle tests).
    pub fn popup_draws(&self) -> u32 {
        self.draws
    }

    /// Synchronize rows and header state with `AppModel`. Notifies `QueuePopup` itself only
    /// when the popup layout/header/order changes, so a percent step of 1 job notifies only
    /// that job's [`JobRowView`].
    fn sync(&mut self, live: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (wait_for_game, game, raw_jobs, queue_names) = {
            let model = self.model.read(cx);
            let wait = model
                .config(cx)
                .is_some_and(|config| config.ui.wait_for_game);
            let game = match model.status(cx) {
                Some(Some(status))
                    if matches!(
                        status.state,
                        RecorderState::Buffering | RecorderState::Saving
                    ) =>
                {
                    status.game.clone().map(SharedString::from)
                }
                _ => None,
            };
            let jobs = model.jobs(cx).to_vec();
            let names = model.queue_names(cx).clone();
            (wait, game, jobs, names)
        };

        let (ordered_refs, open_count, finished_count) =
            order_jobs(&raw_jobs, &queue_names.reverted_through);
        let next_ids: Vec<u64> = ordered_refs.iter().map(|job| job.id).collect();
        let has_queued_waiting = ordered_refs
            .iter()
            .take(open_count)
            .any(|job| matches!(job.state, ExportState::Queued) && !job.run_now);
        let has_running = ordered_refs
            .iter()
            .take(open_count)
            .any(|job| matches!(job.state, ExportState::Running { .. }));
        let waiting_game = if wait_for_game && has_queued_waiting && !has_running {
            game
        } else {
            None
        };

        let prev_positions: HashMap<u64, usize> = self
            .ordered
            .iter()
            .enumerate()
            .map(|(i, &id)| (id, i))
            .collect();
        let next_set: HashSet<u64> = next_ids.iter().copied().collect();

        // Check if a retried job has arrived and should become active.
        let mut focus_new_active = false;
        if let Some(retry_id) = self.pending_retry
            && next_set.contains(&retry_id)
        {
            self.active = Some(retry_id);
            self.pending_retry = None;
            focus_new_active = true;
        }

        // The focus of the list follows the jobs: a gone job gives it to the first job.
        if let Some(active) = self.active
            && !next_set.contains(&active)
        {
            let was_in_list = self
                .rows
                .get(&active)
                .is_some_and(|row| row.read(cx).focus.contains_focused(window, cx));
            self.active = next_ids.first().copied();
            if was_in_list && self.open {
                focus_new_active = true;
            }
        } else if self.active.is_none() && !next_ids.is_empty() {
            self.active = next_ids.first().copied();
        }

        let animate = live && self.open && kit::motion_on(cx);
        let mut structure_changed = self.ordered != next_ids
            || self.open_count != open_count
            || self.finished_count != finished_count
            || self.wait_for_game != wait_for_game
            || self.waiting_game != waiting_game;

        // Capture leaving rows for `queueRowOut` before dropping them.
        if animate {
            let now = cx.background_executor().now();
            let mut added_leaving = false;
            for &old_id in &self.ordered {
                if !next_set.contains(&old_id)
                    && let Some(row) = self.rows.get(&old_id)
                {
                    let data = &row.read(cx).data;
                    let mark = match data.job.state {
                        ExportState::Running { .. } => MarkKind::Run,
                        ExportState::Queued => MarkKind::Wait,
                        ExportState::Done { .. } | ExportState::Transcribed { .. } => MarkKind::Ok,
                        ExportState::Failed { .. } => MarkKind::Fail,
                        ExportState::Cancelled => MarkKind::Cancelled,
                    };
                    self.motion_gen += 1;
                    self.leaving.push(LeavingRow {
                        id: old_id,
                        generation: self.motion_gen,
                        name: data.name.clone(),
                        target: job_target_text(&data.job).into(),
                        is_new: data.job.kind == JobKind::Export
                            && data.job.output == ExportOutput::SaveAsNew,
                        mark,
                        started: now,
                    });
                    added_leaving = true;
                }
            }
            if added_leaving {
                structure_changed = true;
                self.schedule_leaving_cleanup(cx);
            }
        }

        self.rows.retain(|id, _| next_set.contains(id));

        let weak = cx.entity().downgrade();
        let total = ordered_refs.len();
        for (index, job) in ordered_refs.into_iter().enumerate() {
            let id = job.id;
            let row_data = RowData {
                job: job.clone(),
                name: queue_names.job_name(&job.clip_path),
                active: self.active == Some(id),
                copied: self.copied_id == Some(id),
                divider_strong: open_count > 0 && finished_count > 0 && index + 1 == open_count,
                is_last: index + 1 == total,
                open: self.open,
            };
            if let Some(row) = self.rows.get(&id).cloned() {
                let move_dy = if animate
                    && let Some(&old_index) = prev_positions.get(&id)
                    && old_index != index
                {
                    Some((old_index as f32 - index as f32) * ROW_HEIGHT)
                } else {
                    None
                };
                row.update(cx, |row, cx| row.update_row(row_data, move_dy, cx));
            } else {
                let enter_gen = if animate {
                    self.motion_gen += 1;
                    Some(self.motion_gen)
                } else {
                    None
                };
                let weak = weak.clone();
                let entity = cx.new(|cx| JobRowView::new(row_data, enter_gen, weak, window, cx));
                self.rows.insert(id, entity);
            }
        }

        self.ordered = next_ids;
        self.open_count = open_count;
        self.finished_count = finished_count;
        self.wait_for_game = wait_for_game;
        self.waiting_game = waiting_game;

        if focus_new_active && self.open {
            if let Some(active_id) = self.active
                && let Some(row) = self.rows.get(&active_id)
            {
                let handle = row.read(cx).focus_handle(cx);
                window.focus(&handle, cx);
            } else {
                window.focus(&self.focus, cx);
            }
        }

        if structure_changed {
            cx.notify();
        }
    }

    fn schedule_leaving_cleanup(&mut self, cx: &mut Context<Self>) {
        let wait = kit::motion_duration(MotionToken::Exit);
        self._leaving_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            this.update(cx, |popup, cx| {
                if !popup.open {
                    return;
                }
                let now = cx.background_executor().now();
                let before = popup.leaving.len();
                popup
                    .leaving
                    .retain(|row| now.saturating_duration_since(row.started) < wait);
                if popup.leaving.len() != before {
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    fn sync_active_flags(&mut self, cx: &mut Context<Self>) {
        for (&id, row) in &self.rows {
            let active = self.active == Some(id);
            row.update(cx, |row, cx| {
                if row.data.active != active {
                    let mut next = row.data.clone();
                    next.active = active;
                    row.update_row(next, None, cx);
                }
            });
        }
    }

    fn set_active(&mut self, id: u64, cx: &mut Context<Self>) {
        if !self.open || self.active == Some(id) {
            return;
        }
        self.active = Some(id);
        self.sync_active_flags(cx);
    }

    fn move_active(&mut self, step: isize, window: &mut Window, cx: &mut Context<Self>) {
        if !self.open || self.ordered.is_empty() {
            return;
        }
        let current = self
            .active
            .and_then(|id| self.ordered.iter().position(|&item| item == id))
            .unwrap_or(0) as isize;
        let next_index = (current + step).clamp(0, self.ordered.len() as isize - 1) as usize;
        let next_id = self.ordered[next_index];
        self.active = Some(next_id);
        self.sync_active_flags(cx);
        if let Some(row) = self.rows.get(&next_id) {
            let handle = row.read(cx).focus_handle(cx);
            window.focus(&handle, cx);
        }
        self.reveal_index(next_index);
    }

    /// Scroll `self.scroll` just enough so row `index` is visible inside the scroll viewport.
    fn reveal_index(&self, index: usize) {
        let view_h = f32::from(self.scroll.bounds().size.height);
        let max_scroll = f32::from(self.scroll.max_offset().y);
        if view_h <= 0.0 || max_scroll <= 0.5 {
            return;
        }
        let top = index as f32 * ROW_HEIGHT;
        let bottom = top + ROW_HEIGHT;
        let current = -f32::from(self.scroll.offset().y);
        let target = if top < current {
            top
        } else if bottom > current + view_h {
            bottom - view_h
        } else {
            return;
        };
        let clamped = target.clamp(0.0, max_scroll.max(0.0));
        self.scroll.set_offset(point(px(0.0), px(-clamped)));
    }

    fn job_by_id(&self, id: u64, cx: &App) -> Option<QueuedExport> {
        self.model
            .read(cx)
            .jobs(cx)
            .iter()
            .find(|job| job.id == id)
            .cloned()
    }

    fn open_job(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        if !self.open {
            return;
        }
        let Some(job) = self.job_by_id(id, cx) else {
            return;
        };
        let path = match &job.state {
            ExportState::Done { clip, .. } => clip.meta.path.clone(),
            ExportState::Transcribed { .. } => job.clip_path.clone(),
            _ => return,
        };
        self.model.update(cx, |model, cx| {
            if model.popups(cx).queue {
                model.toggle_queue(cx);
            }
        });
        self.app.update(cx, |app, cx| {
            app.navigate(Route::Editor { path }, window, cx)
        });
    }

    fn copy_job(&mut self, id: u64, cx: &mut Context<Self>) {
        if !self.open {
            return;
        }
        let Some(job) = self.job_by_id(id, cx) else {
            return;
        };
        let ExportState::Done { clip, .. } = job.state else {
            return;
        };
        let path = clip.meta.path;
        let task = self.model.read(cx).call(cx, move |app| {
            app.copy_to_clipboard(std::slice::from_ref(&path))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |popup, cx| {
                if !popup.open {
                    return;
                }
                match result {
                    Ok(()) => popup.mark_copied(id, cx),
                    Err(error) => popup.model.update(cx, |model, cx| model.fail(&error, cx)),
                }
            })
            .ok();
        })
        .detach();
    }

    fn mark_copied(&mut self, id: u64, cx: &mut Context<Self>) {
        if !self.open {
            return;
        }
        let prev = self.copied_id;
        self.copied_id = Some(id);
        self.copied_gen += 1;
        let copied_gen = self.copied_gen;
        self.sync_copied_flag(prev, cx);
        self.sync_copied_flag(Some(id), cx);
        self._copied_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(theme::motion::CONFIRM).await;
            this.update(cx, |popup, cx| {
                if !popup.open {
                    return;
                }
                if popup.copied_gen == copied_gen {
                    let old = popup.copied_id.take();
                    popup.sync_copied_flag(old, cx);
                }
            })
            .ok();
        }));
    }

    fn sync_copied_flag(&self, id: Option<u64>, cx: &mut Context<Self>) {
        let Some(id) = id else {
            return;
        };
        if let Some(row) = self.rows.get(&id) {
            let copied = self.copied_id == Some(id);
            row.update(cx, |row, cx| {
                if row.data.copied != copied {
                    let mut next = row.data.clone();
                    next.copied = copied;
                    row.update_row(next, None, cx);
                }
            });
        }
    }

    fn open_job_folder(&mut self, id: u64, cx: &mut Context<Self>) {
        if !self.open {
            return;
        }
        let Some(job) = self.job_by_id(id, cx) else {
            return;
        };
        let ExportState::Done { clip, .. } = job.state else {
            return;
        };
        self.model
            .update(cx, |model, cx| model.open_folder(clip.meta.path, cx));
    }

    fn retry_job(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        if !self.open {
            return;
        }
        let Some(job) = self.job_by_id(id, cx) else {
            return;
        };
        if !matches!(
            job.state,
            ExportState::Failed { .. } | ExportState::Cancelled
        ) {
            return;
        }
        let task = self
            .model
            .read(cx)
            .call(cx, move |app| app.retry_export_job(id));
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |popup, window, cx| {
                if !popup.open {
                    return;
                }
                match result {
                    Ok(new_id) => {
                        if let Some(row) = popup.rows.get(&new_id).cloned() {
                            popup.active = Some(new_id);
                            popup.pending_retry = None;
                            popup.sync_active_flags(cx);
                            let handle = row.read(cx).focus_handle(cx);
                            window.focus(&handle, cx);
                        } else {
                            popup.pending_retry = Some(new_id);
                        }
                    }
                    Err(error) => tracing::warn!("retry export job failed: {error}"),
                }
            })
            .ok();
        })
        .detach();
    }

    fn cancel_job(&mut self, id: u64, cx: &mut Context<Self>) {
        if !self.open {
            return;
        }
        let Some(job) = self.job_by_id(id, cx) else {
            return;
        };
        if !matches!(job.state, ExportState::Running { .. } | ExportState::Queued) {
            return;
        }
        self.model
            .read(cx)
            .call(cx, move |app| app.cancel_export_job(id))
            .detach();
    }

    fn clear_finished(&mut self, cx: &mut Context<Self>) {
        if !self.open {
            return;
        }
        self.model
            .read(cx)
            .call(cx, |app| app.clear_finished_exports())
            .detach();
    }

    fn run_now(&mut self, cx: &mut Context<Self>) {
        if !self.open {
            return;
        }
        self.model
            .read(cx)
            .call(cx, |app| app.run_exports_now())
            .detach();
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        if !self.open {
            return;
        }
        let mods = event.keystroke.modifiers;
        if event.keystroke.key == "delete"
            && mods.shift
            && !mods.control
            && !mods.alt
            && !mods.platform
        {
            cx.stop_propagation();
            self.clear_finished(cx);
        }
    }

    /// Inert `?` glyph rendered only during the close motion (`!self.open`) so no Tab stop or
    /// pointer handler exists while closing.
    // CCR 2: `Help::inert(bool)` requested so close motion uses `Help` directly with no Tab stop.
    fn inert_help(cx: &App) -> AnyElement {
        let c = theme(cx).colors;
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(16.0))
            .border(px(size::LINE))
            .border_color(c.stroke_control)
            .text_color(c.text_tertiary)
            .type_style(font::CAPTION)
            .child("?")
            .into_any_element()
    }

    /// Leaving row visual (`queueRowOut`: rightward 8 px slide + fade over `--dur-exit`).
    fn render_leaving(&self, row: &LeavingRow, cx: &App) -> AnyElement {
        let c = theme(cx).colors;
        let id = row.id;
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(size::SPACE_2))
            .w_full()
            .h(px(ROW_HEIGHT))
            .pr(px(size::SPACE_2))
            .bg(c.surface_raised)
            .child(Mark::new(format!("job-out-{id}-mark"), row.mark))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .text_color(c.text_tertiary)
                    .child(data(format!("job-out-{id}-name"), row.name.clone())),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(6.0))
                    .w(px(TARGET_WIDTH))
                    .overflow_hidden()
                    .text_color(c.text_tertiary)
                    .type_style(font::CAPTION)
                    .child(data(format!("job-out-{id}-target"), row.target.clone()))
                    .when(row.is_new, |el| {
                        el.child(KindTag::new(format!("job-out-{id}-new"), "New"))
                    }),
            )
            .child(div().flex_none().w(px(END_WIDTH)))
            .with_animation(
                ElementId::NamedInteger("job-exit".into(), row.generation),
                kit::motion_animation(MotionToken::Exit, true),
                |el, t| el.opacity(1.0 - t).pl(px(size::SPACE_3 + 8.0 * t)),
            )
            .into_any_element()
    }
}

impl Focusable for QueuePopup {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for QueuePopup {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.draws += 1;
        let c = theme(cx).colors;
        let open = self.open;
        let model_out = self.model.clone();
        let model_wait = self.model.clone();
        let this_clear = cx.entity();
        let this_run = cx.entity();

        let viewport_h = f32::from(window.viewport_size().height);
        let max_popup_h = (viewport_h * 0.6)
            .min(viewport_h - size::TOPBAR_HEIGHT - size::STATUSBAR_HEIGHT - size::SPACE_4)
            .max(HEAD_HEIGHT + EMPTY_HEIGHT + size::LINE * 2.0);
        let waiting_space = if self.waiting_game.is_some() {
            WAITING_BAR_SPACE
        } else {
            0.0
        };
        let max_list_h =
            (max_popup_h - HEAD_HEIGHT - size::LINE * 2.0 - waiting_space).max(ROW_HEIGHT);

        let wait_help: AnyElement = if open {
            Help::new("queue-wait-help", "Wait for game", TIP_WAIT_FOR_GAME)
                .end()
                .into_any_element()
        } else {
            Self::inert_help(cx)
        };

        let head = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(size::SPACE_2))
            .h(px(HEAD_HEIGHT))
            .pl(px(size::SPACE_3))
            .pr(px(size::SPACE_2))
            .border_b(px(size::LINE))
            .border_color(c.stroke_control)
            .child(
                div()
                    .text_color(c.text)
                    .type_style(font::CAPTION_STRONG)
                    .child(text("queue-title", "QUEUE")),
            )
            .child(
                div()
                    .text_color(c.text_tertiary)
                    .type_style(font::CAPTION)
                    .child(data("queue-total", self.ordered.len().to_string())),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(size::SPACE_2))
                    .ml_auto()
                    .child(
                        div()
                            .text_color(c.text_secondary)
                            .type_style(font::CAPTION_STRONG)
                            .child(text("queue-wait-label", "WAIT FOR GAME")),
                    )
                    .child(wait_help)
                    .child(
                        Switch::new("queue-wait", "Wait for game", self.wait_for_game)
                            .disabled(!open)
                            .on_change(move |on, _, cx| {
                                let on = *on;
                                model_wait.update(cx, |model, cx| {
                                    model.update_config(|c| c.ui.wait_for_game = on, cx);
                                });
                            }),
                    )
                    .child(
                        Button::new("queue-clear", "Clear")
                            .size(ButtonSize::Small)
                            .title("Remove the finished exports (Shift+Del)")
                            .disabled(!open || self.finished_count == 0)
                            .on_click(move |_, _, cx| {
                                this_clear.update(cx, |popup, cx| popup.clear_finished(cx));
                            }),
                    ),
            );

        let waiting_bar = self.waiting_game.clone().map(|game| {
            let mut bar = InfoBar::new("queue-waiting", MarkKind::Info, "Waiting").detail(game);
            if open {
                // CCR 2: omit tip during close motion so Help does not create a Tab stop.
                bar = bar.tip(TIP_WAITING);
            }
            let run_btn = Button::new("queue-run-now", "Run now")
                .size(ButtonSize::Small)
                .disabled(!open)
                .on_click(move |_, _, cx| {
                    this_run.update(cx, |popup, cx| popup.run_now(cx));
                });
            div()
                .flex_none()
                .m(px(size::SPACE_2))
                .child(bar.action(run_btn))
        });

        let body: AnyElement = if self.ordered.is_empty() && self.leaving.is_empty() {
            div()
                .id("queue-empty")
                .debug_selector(|| "queue-empty".into())
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .gap(px(size::SPACE_2))
                .h(px(EMPTY_HEIGHT))
                .text_color(c.text_secondary)
                .child(Mark::new("queue-empty-mark", MarkKind::Info))
                .child(text("queue-empty-text", "No exports"))
                .into_any_element()
        } else {
            let row_elements: Vec<AnyElement> = self
                .ordered
                .iter()
                .filter_map(|id| self.rows.get(id))
                .map(|row| {
                    AnyView::from(row.clone())
                        .cached(
                            StyleRefinement::default()
                                .flex_none()
                                .w_full()
                                .h(px(ROW_HEIGHT)),
                        )
                        .into_any_element()
                })
                .collect();
            let leaving_elements: Vec<AnyElement> = self
                .leaving
                .iter()
                .map(|row| self.render_leaving(row, cx))
                .collect();
            let total_rows = row_elements.len() + leaving_elements.len();
            let content_h = total_rows as f32 * ROW_HEIGHT;
            let list = div()
                .id("queue-list")
                .debug_selector(|| "queue-list".into())
                .role(Role::List)
                .aria_label("Exports")
                .flex()
                .flex_col()
                .w_full()
                .children(row_elements)
                .children(leaving_elements);
            if content_h > max_list_h {
                if open {
                    div()
                        .flex_none()
                        .w_full()
                        .h(px(max_list_h))
                        .child(
                            ScrollArea::new("queue-scroll")
                                .track(&self.scroll)
                                .child(list),
                        )
                        .into_any_element()
                } else {
                    div()
                        .flex_none()
                        .w_full()
                        .h(px(max_list_h))
                        .overflow_hidden()
                        .child(list)
                        .into_any_element()
                }
            } else {
                list.into_any_element()
            }
        };

        div()
            .id("queue-popup")
            .debug_selector(|| "queue-popup".into())
            .role(Role::Dialog)
            .aria_label("Queue")
            .when(open, |el| {
                el.track_focus(&self.focus)
                    .occlude()
                    .on_key_down(cx.listener(Self::on_key_down))
                    .on_mouse_down_out(move |event, window, cx| {
                        let bar = window.viewport_size().height - px(size::STATUSBAR_HEIGHT);
                        if event.position.y >= bar {
                            return;
                        }
                        model_out.update(cx, |model, cx| {
                            if model.popups(cx).queue {
                                model.toggle_queue(cx);
                            }
                        });
                    })
            })
            .flex()
            .flex_col()
            .w(px(QUEUE_WIDTH))
            .max_h(px(max_popup_h))
            .border(px(size::LINE))
            .border_color(c.text)
            .bg(c.surface_raised)
            .text_color(c.text)
            .type_style(font::BODY)
            .child(head)
            .children(waiting_bar)
            .child(body)
    }
}
