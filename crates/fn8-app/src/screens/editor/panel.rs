//! The part of the editor for the tab `Export` of the right panel (`Editor.svelte` lines 2127
//! to 2313, `design/v2/spec.md` sections 6.4 to 6.6, 15.7 and 16.4 to 16.7): the 4 targets with
//! their predicted sizes, the fields of `Custom`, `Smooth`, the predicted size with its meter,
//! the info bars, and the buttons `Save`, `Save as new`, `Original` and `Quick cut`.
//!
//! The panel owns the prediction: 1 call of the backend (the 4 targets, and the copy of `Quick
//! cut` for edits of cuts) after each change of the edits, the target or the audio bitrate. The
//! first call of a clip runs at once; each later call waits [`PREDICT_DELAY`] after the last
//! change, so a drag of a trim gives 1 call when it rests (`PREDICT_DELAY_MS` of
//! `Editor.svelte`). A reply of an older call changes nothing, so the size shown never goes back
//! to an older value. The prediction of the selected target and `alreadyFits` go to
//! [`EditorState::versions`], where `Copy` of the header ([`super::save`]) reads them.
//!
//! The shell keeps the editor after the user leaves it. While the editor does not show
//! ([`EditorState::shown`]), no observer, timer or prediction of the panel acts; a reply of a
//! call that the user started on another clip (another open, [`EditorState::opens`]) changes
//! nothing of the clip that shows now.
//!
//! The rules of the versions of a clip that the panel and `Copy` share are the free functions
//! of this file: [`main_state`] (`saveState` of `Editor.svelte`), [`after_flush`] (each call
//! after the stored edits, `flushEdits`), [`keep_now`], [`queue_save`] and [`copied_snack`].
//! The texts and the rules come from `fn8_view` (`versions`, `format`, `edits`, `budget`).

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::task::{Poll, Waker};
use std::time::Duration;

use fn8_types::clip::ClipMeta;
use fn8_types::edit::{ClipEdits, Speed};
use fn8_types::events::RecorderState;
use fn8_ui::types::{
    ExportOutput, ExportPrediction, ExportPredictionRequest, ExportRequest, ExportState,
    ExportTarget, QueuedExport, has_edits,
};
use fn8_ui::{AppResult, AppState};
use fn8_view::budget::snap_segments;
use fn8_view::edits::{for_export, speed_parts, truncate_output};
use fn8_view::exports::{ExportFollower, FollowUpdate};
use fn8_view::format::{
    approx_time, clip_length, duration, export_failure, format, limit_mb, mb, plain_size, seconds,
    size_badge,
};
use fn8_view::versions::{JobState, RenderKey, SaveFacts, SaveState, render_key, save_state};
use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, FontWeight, Global,
    InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Render, Role,
    ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Task,
    Toggled, Window, div, point, prelude::FluentBuilder as _, px, relative,
};

use super::{EditorEvent, EditorOrder, EditorPart, EditorState};
use crate::icons::IconName;
use crate::kit::bars::Meter;
use crate::kit::hatch::Hatch;
use crate::kit::number::{NumberField, NumberFieldEvent, NumberSpec};
use crate::kit::{
    Button, ButtonKind, ButtonSize, Help, InfoBar, Look, Mark, MarkKind, ScrollArea, Segment,
    Segmented, Select, SizeBadge, Slider, StyleExt as _, Switch, data, text,
};
use crate::model::{AppModel, PartKind, Snack, SnackAction, SnackBadge};
use crate::shell::AppView;
use crate::theme::{font, motion, size, theme};

/// A later prediction waits this long after the last change (`PREDICT_DELAY_MS`).
pub const PREDICT_DELAY: Duration = Duration::from_millis(50);
/// The search of the longest selection that fits waits this long after a prediction
/// (`LONGEST_DELAY_MS`).
pub const LONGEST_DELAY: Duration = Duration::from_millis(200);
/// The height of a row of the targets (`.target`).
const TARGET_HEIGHT: f32 = 36.0;

/// The tooltips of the main button in each state (spec section 16.11, `SAVE_TIPS`).
pub const TIP_SAVE: &str =
    "Save adds a job that makes the edited version of this clip, and the original stays.";
/// The tooltip of the main button with nothing to save.
pub const TIP_SAVE_NONE: &str =
    "This clip has no edit and fits the target, so there is nothing to save.";
/// The tooltip of the main button while its job waits or runs.
pub const TIP_SAVE_PENDING: &str = "This Save is in the queue, and a later edit needs a new Save.";
/// The tooltip of the main button in the state `Saved`.
pub const TIP_SAVE_SAVED: &str =
    "The edited version has each edit, so change an edit or the target to save again.";
/// The tooltip of `Save as new`.
pub const TIP_SAVE_AS_NEW: &str =
    "Save as new adds a job that makes a separate clip, and this clip does not change.";
/// The tooltip of `Original` for a clip with no edited version.
pub const TIP_ORIGINAL_NONE: &str = "This clip is the original, because it has no edited version.";
/// The tooltip of `Smooth`.
pub const TIP_SMOOTH: &str =
    "Smooth blends extra frames for fluid motion, and the export takes longer.";
/// The tooltip of `Smooth` with no helper files.
pub const TIP_SMOOTH_MISSING: &str = "Smooth needs the helper files.";
/// The tooltip of `Quick cut` for the whole clip.
pub const TIP_QUICK_WHOLE: &str = "Move a handle first, because this is the whole clip.";
/// The tooltip of `No limit` for a Quality target.
pub const TIP_NO_LIMIT_QUALITY: &str =
    "Quality sets no size limit, and the size depends on the picture.";
/// The tooltip of `No limit` for `Source` of a clip with no limit.
pub const TIP_NO_LIMIT_SOURCE: &str =
    "This clip has no size limit, so compare the size with the limit of Discord.";
/// The tooltip of `No limit` for a Bitrate target.
pub const TIP_NO_LIMIT_BITRATE: &str =
    "A bitrate sets no size limit, so compare the size with the limit of Discord.";
/// The tooltip of the info bar `Low quality` for a target with no limit.
pub const TIP_LOW_QUALITY_NO_LIMIT: &str =
    "This bitrate is low for the picture, so use a smaller resolution or a higher bitrate.";
/// The tooltip of the info bar `Game running`.
pub const TIP_GAME_RUNNING: &str =
    "An export uses the graphics card and can lower the FPS of the game.";

/// The tooltip of the main button in `state`.
pub fn save_tip(state: SaveState) -> &'static str {
    match state {
        SaveState::Save => TIP_SAVE,
        SaveState::Nothing => TIP_SAVE_NONE,
        SaveState::Queued | SaveState::Running => TIP_SAVE_PENDING,
        SaveState::Saved => TIP_SAVE_SAVED,
    }
}

/// The 4 targets of the panel (`TARGETS` of `Editor.svelte`). The keys 1 to 4 pick them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// `Source`: the clip as it is.
    Original,
    /// `Fit 20 MB`.
    Fit20,
    /// `Fit 50 MB`.
    Fit50,
    /// `Custom`: a limit, or with `Advanced` a bitrate or a quality, with a resolution and an
    /// FPS.
    Custom,
}

impl Kind {
    /// The targets in their order.
    pub const ALL: [Kind; 4] = [Kind::Original, Kind::Fit20, Kind::Fit50, Kind::Custom];

    /// The name of the target on the screen.
    pub const fn name(self) -> &'static str {
        match self {
            Kind::Original => "Source",
            Kind::Fit20 => "Fit 20 MB",
            Kind::Fit50 => "Fit 50 MB",
            Kind::Custom => "Custom",
        }
    }

    /// The kind of an export target: `Custom`, `Bitrate` and `Quality` are the target `Custom`.
    pub const fn of(target: &ExportTarget) -> Self {
        match target {
            ExportTarget::Original => Kind::Original,
            ExportTarget::Fit20Mb => Kind::Fit20,
            ExportTarget::Fit50Mb => Kind::Fit50,
            ExportTarget::Custom { .. }
            | ExportTarget::Bitrate { .. }
            | ExportTarget::Quality { .. } => Kind::Custom,
        }
    }

    const fn index(self) -> usize {
        match self {
            Kind::Original => 0,
            Kind::Fit20 => 1,
            Kind::Fit50 => 2,
            Kind::Custom => 3,
        }
    }
}

/// The size mode of the Custom target with `Advanced` on (spec section 15.7).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CustomMode {
    /// A size limit in MB.
    #[default]
    Limit,
    /// A video bitrate in Mbps.
    Bitrate,
    /// A quality of 1 to 100.
    Quality,
}

/// The fields of the Custom target (`customMode`, `customMb`, `customMbps`, `customQuality`,
/// `customHeight`, `customFps` of `Editor.svelte`).
#[derive(Clone, Debug, PartialEq)]
struct Custom {
    mode: CustomMode,
    mb: f64,
    mbps: f64,
    quality: u8,
    height: Option<u32>,
    fps: Option<u32>,
}

impl Default for Custom {
    fn default() -> Self {
        Self {
            mode: CustomMode::Limit,
            mb: 25.0,
            mbps: 20.0,
            quality: 80,
            height: None,
            fps: None,
        }
    }
}

/// The highest value of the field `Limit` in MB: 50, or 10000 with `Advanced` on.
pub fn max_custom_mb(advanced: bool) -> f64 {
    if advanced { 10_000.0 } else { 50.0 }
}

/// The spec of the field `Limit` (`max={maxCustomMb}`, `Editor.svelte` line 2182).
fn limit_spec(advanced: bool) -> NumberSpec {
    NumberSpec::new("Limit in MB", "MB")
        .range(1.0, Some(max_custom_mb(advanced)))
        .fallback(1.0)
        .decimals(2)
}

/// The spec of the field `Bitrate` (1 to 200 Mbps, whole numbers).
fn bitrate_spec() -> NumberSpec {
    NumberSpec::new("Bitrate in Mbps", "Mbps")
        .range(1.0, Some(200.0))
        .fallback(1.0)
}

/// The facts of the source of a prediction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Source {
    width: u32,
    height: u32,
    fps: u32,
    bytes: u64,
    duration_ms: u32,
}

impl Source {
    fn request(
        self,
        edits: &ClipEdits,
        target: ExportTarget,
        audio_bitrate: u32,
        keyframe_copy: bool,
    ) -> ExportPredictionRequest {
        ExportPredictionRequest {
            source_width: self.width,
            source_height: self.height,
            source_fps: self.fps,
            source_bytes: self.bytes,
            source_duration_ms: self.duration_ms,
            edits: edits.clone(),
            target,
            audio_bitrate,
            keyframe_copy,
        }
    }
}

/// What a prediction asks: when it equals the last ask, no call runs.
#[derive(Clone, Debug, PartialEq)]
struct Ask {
    source: Source,
    edits: ClipEdits,
    custom: ExportTarget,
    kind: Kind,
    audio_bitrate: u32,
    valid: bool,
}

/// The predictions of the panel (`predictions`, `copyPrediction`, `fitsSeconds`,
/// `keeps60Seconds`).
#[derive(Clone, Debug, Default)]
struct Found {
    by_kind: [Option<ExportPrediction>; 4],
    copy: Option<ExportPrediction>,
    fits_seconds: Option<u32>,
    keeps60_seconds: Option<u32>,
}

/// The state of the main button and the Save job that it shows.
#[derive(Clone, Debug)]
pub struct Main {
    /// The state of `Save` (spec section 16.4).
    pub state: SaveState,
    /// The last Save job of the clip that waits or runs.
    pub save_job: Option<QueuedExport>,
}

/// The job waits or runs.
fn pending(job: &QueuedExport) -> Option<JobState> {
    match job.state {
        ExportState::Queued => Some(JobState::Queued),
        ExportState::Running { .. } => Some(JobState::Running),
        _ => None,
    }
}

/// The key of a Save job of the clip: the edits and the target of its click, or the stored
/// edits for a job of another screen (`jobKey`).
pub fn job_key(state: &EditorState, job: &QueuedExport) -> RenderKey {
    let versions = state.versions();
    versions.job_keys.get(&job.id).cloned().unwrap_or_else(|| {
        render_key(
            versions.loaded_edits.as_ref(),
            state.duration_ms(),
            job.target,
        )
    })
}

/// The state of the main button (`mainState` of `Editor.svelte`) and the last Save job of the
/// clip that waits or runs. `None` before the clip, its edits and its target are known.
pub fn main_state(state: &EditorState, jobs: &[QueuedExport]) -> Option<Main> {
    let path = state.path()?;
    let edits = state.edits()?;
    let target = *state.target()?;
    let duration = state.duration_ms();
    let export = for_export(edits);
    let current = render_key(Some(&export), duration, target);
    let save_job = jobs
        .iter()
        .rev()
        .find(|job| {
            job.output == ExportOutput::Save && &job.clip_path == path && pending(job).is_some()
        })
        .cloned();
    let pending_key = save_job
        .as_ref()
        .and_then(|job| pending(job).map(|state_of| (state_of, job_key(state, job))));
    let versions = state.versions();
    let edited = has_edits(&export, duration);
    let facts = SaveFacts {
        current: &current,
        pending: pending_key.as_ref().map(|(job, key)| (*job, key)),
        rendered: versions.rendered.as_ref(),
        has_version: state.card().is_some_and(|card| card.edited.is_some()),
        edited,
        as_is: !edited && (target == ExportTarget::Original || versions.already_fits),
    };
    Some(Main {
        state: save_state(&facts),
        save_job,
    })
}

/// The percent of a job that runs (`percentOf`): 0 for a job that waits.
pub fn percent_of(job: Option<&QueuedExport>) -> u32 {
    match job.map(|job| &job.state) {
        Some(ExportState::Running {
            done_ms, total_ms, ..
        }) if *total_ms > 0 => (f64::from(*done_ms) / f64::from(*total_ms) * 100.0).round() as u32,
        _ => 0,
    }
}

/// The jobs of a clip as the panel and `Copy` show them: the ID, the output, the state and the
/// percent of each job of the clip.
pub type ClipJobs = Vec<(u64, ExportOutput, std::mem::Discriminant<ExportState>, u32)>;

/// The jobs of the clip at `path` ([`ClipJobs`]): a percent step of a job of another clip
/// gives the same value, so the editor compares it before it reads its edits again.
pub fn clip_jobs(jobs: &[QueuedExport], path: Option<&PathBuf>) -> ClipJobs {
    jobs.iter()
        .filter(|job| Some(&job.clip_path) == path)
        .map(|job| {
            (
                job.id,
                job.output,
                std::mem::discriminant(&job.state),
                percent_of(Some(job)),
            )
        })
        .collect()
}

/// The edits of the screen are valid for the clip.
fn valid(state: &EditorState) -> bool {
    state.clip().is_some()
        && state
            .edits()
            .is_some_and(|edits| for_export(edits).validate(state.duration_ms()).is_ok())
}

/// The request of a Save or a Save as new of the edits and the target that the editor shows
/// now (`exportRequest`): `None` with no prediction, no video bitrate, or edits that are not
/// valid.
pub fn export_request(
    state: &EditorState,
    output: ExportOutput,
    copy: bool,
) -> Option<ExportRequest> {
    let prediction = state.versions().prediction?;
    prediction.video_bitrate?;
    if !valid(state) {
        return None;
    }
    Some(ExportRequest {
        clip_path: state.path()?.clone(),
        edits: for_export(state.edits()?).into_owned(),
        target: *state.target()?,
        copy_to_clipboard: copy,
        keyframe_copy: false,
        output,
    })
}

/// Store the edits that wait for their store, then run `job` with the app (`flushEdits`, then
/// the backend call): each call of the panel and of `Copy` sees the edits of the screen. A
/// failed store is logged, as `pendingSave` of `Editor.svelte` does, and the call runs.
pub fn after_flush<T: Send + 'static>(
    model: &Entity<AppModel>,
    state: &Entity<EditorState>,
    cx: &mut App,
    job: impl FnOnce(&AppState) -> AppResult<T> + Send + 'static,
) -> Task<AppResult<T>> {
    let flush = state.update(cx, |state, cx| state.flush(cx));
    let model = model.clone();
    cx.spawn(async move |cx| {
        if let Err(error) = flush.await {
            tracing::warn!("cannot store the edits: {error}");
        }
        let call = cx.update(|cx| model.read(cx).call(cx, job));
        call.await
    })
}

/// Show `snack` through the model.
pub fn show(model: &Entity<AppModel>, snack: Snack, cx: &mut App) {
    model.update(cx, |model, cx| model.show_snack(snack, cx));
}

/// The snackbar of a failed export call: a cross and the title of the error.
pub fn failure_snack(error: &str) -> Snack {
    Snack::new(Some(IconName::Cross), export_failure(error).title)
}

/// The clip is in the list Highlights (`isListed`).
pub fn listed(state: &EditorState) -> bool {
    state
        .card()
        .and_then(|card| card.highlight.as_ref())
        .is_some_and(|highlight| highlight.listed)
}

/// The keeps of the listed clips that run now, by path: a second `Keep` of the same clip (K,
/// then Ctrl+S before the reply) waits for the first one and moves no file a second time.
#[derive(Default)]
struct Keeps(HashMap<PathBuf, Rc<KeepRun>>);

impl Global for Keeps {}

/// 1 keep that runs: its result, and the waits for it.
#[derive(Default)]
struct KeepRun {
    done: std::cell::Cell<Option<bool>>,
    waits: std::cell::RefCell<Vec<Waker>>,
}

impl KeepRun {
    /// The end of the keep: each wait goes on with `kept`.
    fn end(&self, kept: bool) {
        self.done.set(Some(kept));
        for wait in self.waits.take() {
            wait.wake();
        }
    }

    /// Wait for the end of the keep.
    async fn wait(self: Rc<Self>) -> bool {
        std::future::poll_fn(move |cx| match self.done.get() {
            Some(kept) => Poll::Ready(kept),
            None => {
                self.waits.borrow_mut().push(cx.waker().clone());
                Poll::Pending
            }
        })
        .await
    }
}

/// `Keep` (K, spec sections 20.5 and 20.7, `keepNow`): the clip moves to the list Clips, after
/// the stored edits, and the state follows it to its new path ([`EditorState::moved`]). `true`
/// for a clip that is not listed and after the move of the clip that the state still has;
/// `false` after a failure (the snackbar `Failed` while the editor shows the open of the call)
/// and when the state has another clip at the reply (the move of the file stays, the state of
/// the other clip does not change). A keep of the clip while 1 runs gives the result of the
/// one that runs (1 guard for K and for `Save`).
pub fn keep_now(model: &Entity<AppModel>, state: &Entity<EditorState>, cx: &mut App) -> Task<bool> {
    let (true, Some(path)) = (listed(state.read(cx)), state.read(cx).path().cloned()) else {
        return Task::ready(true);
    };
    if let Some(run) = cx.default_global::<Keeps>().0.get(&path).cloned() {
        return cx.spawn(async move |_| run.wait().await);
    }
    let run = Rc::new(KeepRun::default());
    cx.default_global::<Keeps>()
        .0
        .insert(path.clone(), Rc::clone(&run));
    let from = path.clone();
    let opens = state.read(cx).opens();
    let keep = after_flush(model, state, cx, move |app| app.keep_clip(&path));
    let (model, state) = (model.clone(), state.clone());
    cx.spawn(async move |cx| {
        let kept = match keep.await {
            Ok(kept) => cx.update(|cx| {
                state.update(cx, |state, cx| {
                    if state.path() != Some(&from) {
                        return false;
                    }
                    state.moved(&from, kept, cx);
                    true
                })
            }),
            Err(error) => {
                tracing::warn!("{error}");
                cx.update(|cx| {
                    let state = state.read(cx);
                    if state.shown() && state.opens() == opens {
                        show(&model, Snack::new(Some(IconName::Cross), "Failed"), cx);
                    }
                });
                false
            }
        };
        cx.update(|cx| {
            cx.default_global::<Keeps>().0.remove(&from);
        });
        run.end(kept);
        kept
    })
}

/// Add a Save job of the edits and the target of the editor, after the stored edits
/// (`queueSave`). `copy`: the job copies its result. Its ID, or `None` when the export cannot
/// run. The editor keeps the key of the job while it still has the clip of the job.
pub fn queue_save(
    model: &Entity<AppModel>,
    state: &Entity<EditorState>,
    copy: bool,
    cx: &mut App,
) -> Task<AppResult<Option<u64>>> {
    let read = state.read(cx);
    let Some(request) = export_request(read, ExportOutput::Save, copy) else {
        return Task::ready(Ok(None));
    };
    let key = render_key(Some(&request.edits), read.duration_ms(), request.target);
    let path = request.clip_path.clone();
    let add = after_flush(model, state, cx, move |app| app.queue_export(request));
    let state = state.clone();
    cx.spawn(async move |cx| {
        let id = add.await?;
        cx.update(|cx| {
            state.update(cx, |state, cx| {
                if state.path() == Some(&path) {
                    state.update_versions(|versions| drop(versions.job_keys.insert(id, key)), cx);
                }
            });
        });
        Ok(Some(id))
    })
}

/// The snackbar of a copy of the original (`copiedSnack`): `Over N MB` with `Fit` when it is
/// larger than its limit, else `Copied` with Ctrl+V. `Fit` sets the target only while the
/// editor shows the open `opens` of the copy: it changes no other clip.
pub fn copied_snack(
    state: &Entity<EditorState>,
    opens: u64,
    bytes: u64,
    limit: Option<u64>,
) -> Snack {
    match limit {
        Some(limit) if bytes > limit => {
            let mut snack = Snack::new(
                Some(IconName::Cross),
                format!("Over {} MB", limit_mb(limit)),
            );
            let state = state.clone();
            let target = if limit == 50_000_000 {
                ExportTarget::Fit50Mb
            } else {
                ExportTarget::Fit20Mb
            };
            let mut fit = SnackAction::new(
                "Fit",
                Rc::new(move |_, cx| {
                    state.update(cx, |state, cx| {
                        if state.shown() && state.opens() == opens {
                            state.set_target(target, cx);
                        }
                    });
                }),
            );
            fit.primary = true;
            snack.action = Some(fit);
            snack
        }
        _ => copied(),
    }
}

/// The snackbar `Copied` with Ctrl+V.
pub fn copied() -> Snack {
    let mut snack = Snack::new(Some(IconName::Check), "Copied");
    snack.keys = vec!["Ctrl".into(), "V".into()];
    snack
}

/// Put `paths` on the clipboard (`copy` of `Editor.svelte`): the snackbar of the copy, or
/// `Failed`. `opens`: the open of the editor that the copy belongs to (the `Fit` of its
/// snackbar).
fn copy_files(
    model: &Entity<AppModel>,
    state: &Entity<EditorState>,
    opens: u64,
    paths: Vec<std::path::PathBuf>,
    bytes: u64,
    limit: Option<u64>,
    cx: &mut App,
) {
    let task = model
        .read(cx)
        .call(cx, move |app| app.copy_to_clipboard(&paths));
    let (model, state) = (model.clone(), state.clone());
    cx.spawn(async move |cx| {
        let snack = match task.await {
            Ok(()) => copied_snack(&state, opens, bytes, limit),
            Err(_) => Snack::new(Some(IconName::Cross), "Failed"),
        };
        cx.update(|cx| show(&model, snack, cx));
    })
    .detach();
}

/// The longest whole-second export length of `edits` to `target` for which `ok` is true
/// (`longest`): `None` when no length helps or a newer prediction started.
fn longest(
    app: &AppState,
    ask: &Ask,
    target: ExportTarget,
    ok: impl Fn(&ExportPrediction) -> bool,
    run: &AtomicU64,
    id: u64,
) -> Option<u32> {
    let mut low = 0u32;
    let mut high = ask.edits.output_ms() / 1000;
    while low < high {
        if run.load(Ordering::SeqCst) != id {
            return None;
        }
        let middle = (low + high).div_ceil(2);
        let edits = truncate_output(&ask.edits, f64::from(middle) * 1000.0)
            .unwrap_or_else(|| ask.edits.clone());
        let request = ask.source.request(&edits, target, ask.audio_bitrate, false);
        match app.predict_export(&request) {
            Ok(prediction) if ok(&prediction) => low = middle,
            Ok(_) => high = middle - 1,
            Err(error) => {
                tracing::warn!("{error}");
                return None;
            }
        }
    }
    (low > 0).then_some(low)
}

/// The names of the edits that need `Save` for the tooltip of `Quick cut` (spec section 6.6).
fn quick_cut_needs(edits: &ClipEdits, export: &ClipEdits) -> String {
    let needs: Vec<&str> = [
        (!speed_parts(edits).is_empty(), "speed"),
        (edits.crop_9x16.is_some(), "crop"),
        (!export.texts.is_empty(), "text"),
        (
            edits.tracks.iter().any(|t| t.gain_db != 0 || t.muted)
                || edits.mix_gain_db != 0
                || edits.mix_muted,
            "track volume",
        ),
        (edits.smooth, "Smooth"),
        (edits.subtitles.is_some(), "subtitles"),
    ]
    .into_iter()
    .filter_map(|(on, name)| on.then_some(name))
    .collect();
    let list = match needs.as_slice() {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    };
    let mut chars = list.chars();
    let subject = chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect::<String>())
        .unwrap_or_default();
    let verb = if needs.len() > 1 || needs.first() == Some(&"subtitles") {
        "need"
    } else {
        "needs"
    };
    format!("{subject} {verb} Save, because Quick cut does not encode the video.")
}

/// The first start and the last end of a keyframe copy of `edits`: the kept ranges snapped to
/// the keyframes (`snapSegments` with the 1 s keyframes of fn8 clips, `quickCutTip`).
fn snapped_range(edits: &ClipEdits, duration_ms: u32) -> Option<(u32, u32)> {
    let snapped = snap_segments(&edits.kept_segments(), &[], duration_ms);
    Some((snapped.first()?.start_ms, snapped.last()?.end_ms))
}

/// The tooltip of `Quick cut` (spec sections 6.6 and 16.7, `quickCutTip`).
fn quick_cut_tip(edits: &ClipEdits, duration_ms: u32, copy: Option<&ExportPrediction>) -> String {
    let export = for_export(edits);
    if !export.is_cuts_only() {
        return quick_cut_needs(edits, &export);
    }
    if whole(edits, duration_ms) {
        return TIP_QUICK_WHOLE.to_owned();
    }
    let size = copy.map_or_else(|| "?".to_owned(), |p| mb(p.predicted_bytes));
    if edits.parts.iter().any(|part| part.removed) {
        return format!(
            "Save as new with no encode: instant, same quality, each part starts on a whole second ({size} MB)."
        );
    }
    let (start, end) = snapped_range(edits, duration_ms).unwrap_or((0, 0));
    format!(
        "Save as new with no encode: instant, same quality, cuts on whole seconds ({} to {}, {size} MB).",
        duration(start),
        duration(end)
    )
}

/// The edits keep the whole clip (`whole`).
fn whole(edits: &ClipEdits, duration_ms: u32) -> bool {
    match edits.kept_segments().as_slice() {
        [only] => only.start_ms == 0 && only.end_ms == duration_ms,
        _ => false,
    }
}

/// `Quick cut` is off: the whole clip, an edit that needs an encode, or edits that are not
/// valid (`disabled` of the button, `Editor.svelte` line 2305).
fn quick_off(state: &EditorState) -> bool {
    state.edits().is_none_or(|edits| {
        whole(edits, state.duration_ms()) || !for_export(edits).is_cuts_only() || !valid(state)
    })
}

/// The tooltip of a size over the limit (spec section 6.5, `overTip`).
fn over_tip(
    edits: &ClipEdits,
    clip_limit: Option<u64>,
    prediction: Option<&ExportPrediction>,
    limit: Option<u64>,
    fits_seconds: Option<u32>,
) -> String {
    let fit_limit = clip_limit.unwrap_or(20_000_000);
    let slow = edits.parts.iter().any(|p| {
        !p.removed
            && p.speed == Speed::Half
            && p.end_ms > edits.start_ms
            && p.start_ms < edits.end_ms
    });
    if let (true, Some(prediction), Some(limit)) = (slow, prediction, limit) {
        let over = prediction.predicted_bytes.saturating_sub(limit) as f64;
        let part = over / prediction.predicted_bytes.max(1) as f64;
        let remove = (part * (f64::from(edits.output_ms()) / 100.0)).ceil() / 10.0;
        return format!(
            "Slow motion makes the clip longer, so use Fit {} MB or remove {remove:.1} s.",
            limit_mb(fit_limit)
        );
    }
    let shorter = match fits_seconds {
        Some(secs) if secs >= 1 => format!(" or a selection of {secs} s or less"),
        _ => String::new(),
    };
    format!(
        "Discord rejects this file, so use Fit {} MB{shorter}.",
        limit_mb(fit_limit)
    )
}

/// An info bar of the panel (`notice`).
#[derive(Clone, Debug, PartialEq)]
struct Notice {
    kind: MarkKind,
    title: &'static str,
    tip: String,
}

/// What the main button shows: its state and the percent of its job.
type MainShown = Option<(SaveState, u32)>;

/// The part of the editor for the tab `Export` of the right panel.
pub struct PanelPart {
    model: Entity<AppModel>,
    state: Entity<EditorState>,
    /// The fields of the clip were set from its card and the config.
    ready: bool,
    custom: Custom,
    limit: Entity<NumberField>,
    bitrate: Entity<NumberField>,
    /// The focus of each row of the targets.
    targets: [FocusHandle; 4],
    found: Found,
    /// The ID of the newest prediction: a reply of an older one changes nothing.
    run: Arc<AtomicU64>,
    asked: Option<Ask>,
    predicted: bool,
    calls: u64,
    /// The asks of a prediction so far, each a copy of the edits.
    asks: u64,
    predict: Option<Task<()>>,
    longest: Option<Task<()>>,
    smooth_available: bool,
    /// A Save or a Save as new waits for its reply: a second key adds no second job.
    saving: bool,
    saving_new: bool,
    /// The Save job of the last Ctrl+S before it is in the list of the queue.
    save_job: Option<u64>,
    /// `Save as new` shows `Queued` for 2 s after a click (spec section 16.4 rule 4).
    new_shown: bool,
    new_timer: Option<Task<()>>,
    quick_cut: FocusHandle,
    /// The pointer and the keyboard focus on `Quick cut`: the timeline shows its range while
    /// either is on and `Quick cut` is on.
    quick_cut_hover: bool,
    quick_cut_focus: bool,
    /// The jobs of `Quick cut` whose end the panel shows, also after another clip opened, each
    /// with the open of its click.
    quick_jobs: Vec<(ExportFollower, u64)>,
    /// The done Save jobs of the clip that the panel took.
    seen_done: HashSet<u64>,
    advanced: Option<bool>,
    /// The info bar `Game running` would show: the panel draws again only when it changes.
    game_running: bool,
    /// What the main button showed at the last draw: a step of another job draws nothing.
    main_shown: MainShown,
    /// The jobs of the clip at the last list of the queue ([`clip_jobs`]): a percent step of a
    /// job of another clip copies no list and no edits.
    jobs_seen: Option<ClipJobs>,
    /// The lists of the queue that the panel read in full (a change of a job of the clip).
    job_reads: u64,
    scroll: ScrollHandle,
    draws: u64,
    _subscriptions: Vec<Subscription>,
}

impl EditorPart for PanelPart {
    fn new(
        model: Entity<AppModel>,
        _app: Entity<AppView>,
        state: Entity<EditorState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let custom = Custom::default();
        let limit = cx.new(|cx| NumberField::new(limit_spec(false), custom.mb, window, cx));
        let bitrate = cx.new(|cx| NumberField::new(bitrate_spec(), custom.mbps, window, cx));
        let quick_cut = cx.focus_handle();
        let subscriptions = vec![
            cx.subscribe(&state, |this, _, event, cx| this.on_state(event, cx)),
            AppModel::observe(&model, PartKind::Config, cx, |this, cx| this.on_config(cx)),
            AppModel::observe(&model, PartKind::Jobs, cx, |this, cx| this.on_jobs(cx)),
            AppModel::observe(&model, PartKind::Status, cx, |this, cx| this.on_status(cx)),
            cx.subscribe(&limit, |this, _, NumberFieldEvent::Changed(mb), cx| {
                this.custom.mb = *mb;
                this.custom_changed(cx);
            }),
            cx.subscribe(&bitrate, |this, _, NumberFieldEvent::Changed(mbps), cx| {
                this.custom.mbps = *mbps;
                this.custom_changed(cx);
            }),
            cx.on_focus(&quick_cut, window, |this, _, cx| {
                this.quick_cut_focus = true;
                this.sync_quick_cut(cx);
            }),
            cx.on_blur(&quick_cut, window, |this, _, cx| {
                this.quick_cut_focus = false;
                this.sync_quick_cut(cx);
            }),
        ];
        let available = model.read(cx).call(cx, |app| app.smooth_available());
        cx.spawn(async move |this, cx| {
            let available = available.await;
            this.update(cx, |this, cx| {
                if this.smooth_available != available {
                    this.smooth_available = available;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        let game = game_running(&model, cx);
        let mut part = Self {
            model,
            state,
            ready: false,
            custom,
            limit,
            bitrate,
            targets: std::array::from_fn(|_| cx.focus_handle()),
            found: Found::default(),
            run: Arc::new(AtomicU64::new(0)),
            asked: None,
            predicted: false,
            calls: 0,
            asks: 0,
            predict: None,
            longest: None,
            smooth_available: true,
            saving: false,
            saving_new: false,
            save_job: None,
            new_shown: false,
            new_timer: None,
            quick_cut,
            quick_cut_hover: false,
            quick_cut_focus: false,
            quick_jobs: Vec::new(),
            seen_done: HashSet::new(),
            advanced: None,
            game_running: game,
            main_shown: None,
            jobs_seen: None,
            job_reads: 0,
            scroll: ScrollHandle::new(),
            draws: 0,
            _subscriptions: subscriptions,
        };
        // `new` runs inside an update of the app view: only the field `Limit` follows the
        // config here, with no read of the route.
        part.sync_advanced(cx);
        part
    }
}

impl PanelPart {
    /// The field `Limit` of the Custom target (in MB).
    pub fn limit_field(&self) -> &Entity<NumberField> {
        &self.limit
    }

    /// The count of the prediction calls of the backend so far (1 call predicts the 4
    /// targets): a drag of a trim gives 1 call when it rests.
    #[doc(hidden)]
    pub fn prediction_calls(&self) -> u64 {
        self.calls
    }

    /// The asks of a prediction so far (each copies the edits of the clip): a change of the
    /// config while another screen shows asks nothing.
    #[doc(hidden)]
    pub fn prediction_asks(&self) -> u64 {
        self.asks
    }

    /// The predicted size of each target (`None`: no prediction yet), in the order of
    /// [`Kind::ALL`].
    pub fn predicted_bytes(&self) -> [Option<u64>; 4] {
        self.found
            .by_kind
            .map(|prediction| prediction.map(|p| p.predicted_bytes))
    }

    /// The draws of the panel so far: a frame of the player draws none.
    #[doc(hidden)]
    pub fn draws(&self) -> u64 {
        self.draws
    }

    /// The content of the panel is higher than its box and scrolls (the scroll range of the
    /// last layout); the buttons stay in view.
    #[doc(hidden)]
    pub fn scrolls(&self) -> bool {
        self.scroll.max_offset().y > px(0.5)
    }

    /// The lists of the queue that the panel read in full: a step of a job of another clip
    /// reads none.
    #[doc(hidden)]
    pub fn job_reads(&self) -> u64 {
        self.job_reads
    }

    /// The editor shows (between its open and its leave).
    fn shows(&self, cx: &App) -> bool {
        self.state.read(cx).shown()
    }

    /// The selected target, once the clip is known.
    fn kind(&self, cx: &App) -> Option<Kind> {
        self.state.read(cx).target().map(Kind::of)
    }

    fn advanced_on(&self, cx: &App) -> bool {
        self.model
            .read(cx)
            .config(cx)
            .is_some_and(|config| config.advanced.enabled)
    }

    /// The Custom target of the fields (`target` of `Editor.svelte` for `kind === "custom"`).
    fn custom_target(&self, cx: &App) -> ExportTarget {
        let advanced = self.advanced_on(cx);
        let Custom {
            mode,
            mb,
            mbps,
            quality,
            height,
            fps,
        } = self.custom;
        match (advanced, mode) {
            (true, CustomMode::Bitrate) => ExportTarget::Bitrate {
                video_bitrate: (mbps * 1_000_000.0).round() as u32,
                max_height: height,
                max_fps: fps,
            },
            (true, CustomMode::Quality) => ExportTarget::Quality {
                quality,
                max_height: height,
                max_fps: fps,
            },
            _ => ExportTarget::Custom {
                limit_bytes: (mb.clamp(0.1, max_custom_mb(advanced)) * 1_000_000.0).round() as u64,
                max_height: height,
                max_fps: fps,
            },
        }
    }

    /// The limit of the target `kind`: the limit of the clip for `Source`, `None` for a target
    /// with no limit (`limitFor`).
    fn limit_for(&self, kind: Kind, cx: &App) -> Option<u64> {
        match kind {
            Kind::Original => self.state.read(cx).clip().and_then(|clip| clip.limit_bytes),
            Kind::Fit20 => ExportTarget::Fit20Mb.limit_bytes(),
            Kind::Fit50 => ExportTarget::Fit50Mb.limit_bytes(),
            Kind::Custom => self.custom_target(cx).limit_bytes(),
        }
    }

    /// Select the target `kind` (a click, an arrow key, the keys 1 to 4).
    fn set_kind(&mut self, kind: Kind, cx: &mut Context<Self>) {
        let target = match kind {
            Kind::Original => ExportTarget::Original,
            Kind::Fit20 => ExportTarget::Fit20Mb,
            Kind::Fit50 => ExportTarget::Fit50Mb,
            Kind::Custom => self.custom_target(cx),
        };
        self.state
            .update(cx, |state, cx| state.set_target(target, cx));
    }

    /// A field of Custom changed: the Custom target follows it.
    fn custom_changed(&mut self, cx: &mut Context<Self>) {
        if self.kind(cx) == Some(Kind::Custom) {
            self.set_kind(Kind::Custom, cx);
        }
        cx.notify();
    }

    /// A new clip opens: nothing of the last clip stays, and the tab starts at its top. A job
    /// of `Quick cut` keeps its snackbar; a reply of a call of the last clip changes nothing
    /// ([`EditorState::opens`]).
    fn reset(&mut self, cx: &mut Context<Self>) {
        self.ready = false;
        self.found = Found::default();
        self.run.fetch_add(1, Ordering::SeqCst);
        self.asked = None;
        self.predicted = false;
        self.predict = None;
        self.longest = None;
        self.saving = false;
        self.saving_new = false;
        self.save_job = None;
        self.new_shown = false;
        self.new_timer = None;
        self.quick_cut_hover = false;
        self.quick_cut_focus = false;
        self.main_shown = None;
        self.jobs_seen = None;
        self.seen_done.clear();
        self.scroll.set_offset(point(px(0.0), px(0.0)));
        cx.notify();
    }

    /// The user left the editor, or the tab `Subtitles` took the place of the tab: the
    /// pointer and the focus are no longer on `Quick cut` (its range goes from the timeline),
    /// and `Queued` of `Save as new` ends.
    fn hide(&mut self, cx: &mut Context<Self>) {
        self.quick_cut_hover = false;
        self.quick_cut_focus = false;
        self.new_shown = false;
        self.new_timer = None;
        self.sync_quick_cut(cx);
    }

    /// The maximum of `Limit` follows `Advanced` while the panel stays open, and the Custom
    /// target with it.
    fn sync_advanced(&mut self, cx: &mut Context<Self>) {
        let advanced = self.advanced_on(cx);
        if self.advanced == Some(advanced) {
            return;
        }
        self.advanced = Some(advanced);
        self.limit
            .update(cx, |field, cx| field.set_spec(limit_spec(advanced), cx));
        if self.kind(cx) == Some(Kind::Custom) {
            self.set_kind(Kind::Custom, cx);
        }
    }

    /// The card of the clip arrived: the fields of Custom start from the limit of the clip and
    /// the config, then from the first target of the card (`Editor.svelte` lines 1435 to 1454).
    fn start(&mut self, cx: &mut Context<Self>) {
        let state = self.state.read(cx);
        let (Some(clip), Some(first)) = (state.clip().cloned(), state.target().copied()) else {
            return;
        };
        self.ready = true;
        // The config may have changed while another screen showed.
        self.sync_advanced(cx);
        let max = max_custom_mb(self.advanced_on(cx));
        let mut custom = Custom {
            mb: (clip.limit_bytes.unwrap_or(25_000_000) as f64 / 1_000_000.0).min(max),
            ..Custom::default()
        };
        if let Some(config) = self.model.read(cx).config(cx) {
            custom.mbps = f64::from(config.advanced.video_bitrate) / 1_000_000.0;
            custom.quality = config.advanced.quality;
            custom.height = config
                .clip
                .resolution
                .height()
                .filter(|height| *height <= clip.height);
        }
        match first {
            ExportTarget::Custom {
                limit_bytes,
                max_height,
                max_fps,
            } => {
                custom.mode = CustomMode::Limit;
                custom.mb = (limit_bytes as f64 / 1_000_000.0).min(max);
                (custom.height, custom.fps) = (max_height, max_fps);
            }
            ExportTarget::Bitrate {
                video_bitrate,
                max_height,
                max_fps,
            } => {
                custom.mode = CustomMode::Bitrate;
                custom.mbps = f64::from(video_bitrate) / 1_000_000.0;
                (custom.height, custom.fps) = (max_height, max_fps);
            }
            ExportTarget::Quality {
                quality,
                max_height,
                max_fps,
            } => {
                custom.mode = CustomMode::Quality;
                custom.quality = quality;
                (custom.height, custom.fps) = (max_height, max_fps);
            }
            _ => {}
        }
        let (mb, mbps) = (custom.mb, custom.mbps);
        self.custom = custom;
        self.limit.update(cx, |field, cx| field.set_value(mb, cx));
        self.bitrate
            .update(cx, |field, cx| field.set_value(mbps, cx));
        // The done jobs of the queue are older than this editor: they do not change the card.
        let done: Vec<u64> = self
            .model
            .read(cx)
            .jobs(cx)
            .iter()
            .filter(|job| matches!(job.state, ExportState::Done { .. }))
            .map(|job| job.id)
            .collect();
        self.seen_done.extend(done);
        if Kind::of(&first) == Kind::Custom {
            self.set_kind(Kind::Custom, cx);
        }
    }

    fn on_state(&mut self, event: &EditorEvent, cx: &mut Context<Self>) {
        match event {
            EditorEvent::Clip if self.state.read(cx).card().is_none() => self.reset(cx),
            EditorEvent::Order(order) => return self.on_order(*order, cx),
            EditorEvent::Versions => return cx.notify(),
            EditorEvent::Left => return self.hide(cx),
            EditorEvent::Workspace => {
                if self.state.read(cx).workspace() != super::Workspace::Export {
                    self.hide(cx);
                }
                return;
            }
            EditorEvent::Clip
            | EditorEvent::Card
            | EditorEvent::Loaded
            | EditorEvent::Edits
            | EditorEvent::Target
            | EditorEvent::Moved { .. } => {}
            _ => return,
        }
        // A change while another screen shows (a store at the leave, a late Keep): the next
        // open reads the clip again and predicts then.
        if !self.shows(cx) {
            return;
        }
        if !self.ready && self.state.read(cx).card().is_some() {
            self.start(cx);
        }
        if matches!(event, EditorEvent::Target) {
            self.publish(cx);
        }
        // An edit can turn `Quick cut` off under a pointer that does not move.
        self.sync_quick_cut(cx);
        self.ask(cx);
        cx.notify();
    }

    fn on_order(&mut self, order: EditorOrder, cx: &mut Context<Self>) {
        if !self.shows(cx) {
            return;
        }
        match order {
            EditorOrder::Save => self.save(cx),
            EditorOrder::SaveAsNew => self.save_as_new(cx),
            EditorOrder::Target(index) => {
                if let Some(kind) = Kind::ALL.get(index) {
                    self.set_kind(*kind, cx);
                }
            }
            _ => {}
        }
    }

    /// A change of the config: nothing while another screen shows (a drag of a slider in
    /// Settings starts no prediction); the next open reads the config.
    fn on_config(&mut self, cx: &mut Context<Self>) {
        if !self.shows(cx) {
            return;
        }
        self.sync_advanced(cx);
        self.ask(cx);
        cx.notify();
    }

    /// A change of the status: the panel draws again only when `Game running` changes.
    fn on_status(&mut self, cx: &mut Context<Self>) {
        let game = game_running(&self.model, cx);
        if self.game_running != game {
            self.game_running = game;
            cx.notify();
        }
    }

    /// `Quick cut` tells the state that it has the pointer or the focus, while it is on.
    fn sync_quick_cut(&mut self, cx: &mut Context<Self>) {
        let shown =
            (self.quick_cut_hover || self.quick_cut_focus) && !quick_off(self.state.read(cx));
        self.state
            .update(cx, |state, cx| state.set_quick_cut_shown(shown, cx));
    }

    fn on_jobs(&mut self, cx: &mut Context<Self>) {
        // A hidden editor that follows no job copies no list.
        if self.quick_jobs.is_empty() && self.save_job.is_none() && !self.shows(cx) {
            return;
        }
        // The jobs of `Quick cut` show their end also after another clip opened or after a
        // leave (`quickCut` of `Editor.svelte` awaits its job, lines 1187 to 1209): the model
        // shows no snackbar for a claimed job.
        if !self.quick_jobs.is_empty() {
            let jobs: Vec<QueuedExport> = self.model.read(cx).jobs(cx).to_vec();
            let mut ended = Vec::new();
            self.quick_jobs
                .retain_mut(|(follower, opens)| match follower.apply_jobs(&jobs) {
                    Some(FollowUpdate::Progress { .. }) | None => true,
                    Some(update) => {
                        ended.push((update, *opens));
                        false
                    }
                });
            for (update, opens) in ended {
                self.quick_cut_update(update, opens, cx);
            }
        }
        if let Some(id) = self.save_job
            && self.model.read(cx).jobs(cx).iter().any(|job| job.id == id)
        {
            self.save_job = None;
            self.saving = false;
        }
        if !self.shows(cx) {
            return;
        }
        // A step of a job of another clip changes nothing that the panel shows.
        let seen = clip_jobs(self.model.read(cx).jobs(cx), self.state.read(cx).path());
        if self.jobs_seen.as_ref() == Some(&seen) {
            return;
        }
        self.jobs_seen = Some(seen);
        self.job_reads += 1;
        // A done Save of this clip is its new edited version: the card and the state of Save
        // follow it (`seenDone`).
        let path = self.state.read(cx).path().cloned();
        if self.ready
            && let Some(path) = path
        {
            let done: Vec<QueuedExport> = self
                .model
                .read(cx)
                .jobs(cx)
                .iter()
                .filter(|job| {
                    matches!(job.state, ExportState::Done { .. })
                        && job.output == ExportOutput::Save
                        && job.clip_path == path
                        && !self.seen_done.contains(&job.id)
                })
                .cloned()
                .collect();
            for job in done {
                self.seen_done.insert(job.id);
                let ExportState::Done { clip, .. } = &job.state else {
                    continue;
                };
                let clip = (**clip).clone();
                self.state.update(cx, |state, cx| {
                    let key = job_key(state, &job);
                    state.update_card(clip, cx);
                    state.update_versions(|versions| versions.rendered = Some(key), cx);
                });
            }
        }
        // The panel shows the jobs only through the main button.
        if self.main_shown != self.main_now(cx) {
            cx.notify();
        }
    }

    /// The state and the percent of the main button now.
    fn main_now(&self, cx: &App) -> MainShown {
        let main = main_state(self.state.read(cx), self.model.read(cx).jobs(cx))?;
        Some((main.state, percent_of(main.save_job.as_ref())))
    }

    /// Write the prediction of the selected target and `alreadyFits` to the state.
    fn publish(&mut self, cx: &mut Context<Self>) {
        let Some(kind) = self.kind(cx) else {
            return;
        };
        let prediction = self.found.by_kind[kind.index()];
        let limit = self.limit_for(kind, cx);
        let original = self.found.by_kind[Kind::Original.index()];
        let already_fits = match (prediction, limit, original) {
            (Some(prediction), Some(limit), Some(original)) => {
                kind != Kind::Original
                    && original.predicted_bytes <= limit
                    && prediction.video_bitrate == original.video_bitrate
            }
            _ => false,
        };
        self.state.update(cx, |state, cx| {
            state.update_versions(
                |versions| {
                    versions.prediction = prediction;
                    versions.already_fits = already_fits;
                },
                cx,
            );
        });
    }

    /// What a prediction asks now, once the clip, its edits and its target are known.
    fn current_ask(&self, cx: &App) -> Option<Ask> {
        let state = self.state.read(cx);
        let clip = state.clip()?;
        let edits = state.edits()?;
        let kind = Kind::of(state.target()?);
        let audio_bitrate = self
            .model
            .read(cx)
            .config(cx)
            .map_or(fn8_types::budget::DEFAULT_AUDIO_BITRATE, |config| {
                config.clip_encode().audio_bitrate
            });
        Some(Ask {
            source: Source {
                width: clip.width,
                height: clip.height,
                fps: clip.fps,
                bytes: clip.bytes,
                duration_ms: clip.duration_ms,
            },
            edits: for_export(edits).into_owned(),
            custom: self.custom_target(cx),
            kind,
            audio_bitrate,
            valid: valid(state),
        })
    }

    /// New predictions after a change of the edits, the target or the config: at once for the
    /// first of a clip, else [`PREDICT_DELAY`] after the last change.
    fn ask(&mut self, cx: &mut Context<Self>) {
        let Some(ask) = self.current_ask(cx) else {
            return;
        };
        self.asks += 1;
        if self.asked.as_ref() == Some(&ask) {
            return;
        }
        self.asked = Some(ask.clone());
        let id = self.run.fetch_add(1, Ordering::SeqCst) + 1;
        self.predict = None;
        self.longest = None;
        if !ask.valid {
            self.found.by_kind = Default::default();
            self.found.copy = None;
            self.publish(cx);
            return;
        }
        let wait = self.predicted;
        self.predict = Some(cx.spawn(async move |this, cx| {
            if wait {
                cx.background_executor().timer(PREDICT_DELAY).await;
            }
            let request = ask.clone();
            let Ok(Some(call)) = this.update(cx, |this, cx| {
                // The user left during the wait: no call for a hidden editor.
                if !this.shows(cx) {
                    return None;
                }
                this.calls += 1;
                Some(this.model.read(cx).call(cx, move |app| {
                    let custom = request.custom;
                    let mut by_kind = Vec::with_capacity(Kind::ALL.len());
                    for kind in Kind::ALL {
                        let target = match kind {
                            Kind::Original => ExportTarget::Original,
                            Kind::Fit20 => ExportTarget::Fit20Mb,
                            Kind::Fit50 => ExportTarget::Fit50Mb,
                            Kind::Custom => custom,
                        };
                        let one = request.source.request(
                            &request.edits,
                            target,
                            request.audio_bitrate,
                            false,
                        );
                        by_kind.push(app.predict_export(&one)?);
                    }
                    let copy = if request.edits.is_cuts_only() {
                        let one = request.source.request(
                            &request.edits,
                            ExportTarget::Original,
                            request.audio_bitrate,
                            true,
                        );
                        Some(app.predict_export(&one)?)
                    } else {
                        None
                    };
                    AppResult::Ok((by_kind, copy))
                }))
            }) else {
                return;
            };
            let reply = call.await;
            this.update(cx, |this, cx| this.predicted(id, ask, reply, cx))
                .ok();
        }));
    }

    /// The reply of the prediction `id`.
    fn predicted(
        &mut self,
        id: u64,
        ask: Ask,
        reply: AppResult<(Vec<ExportPrediction>, Option<ExportPrediction>)>,
        cx: &mut Context<Self>,
    ) {
        if self.run.load(Ordering::SeqCst) != id || !self.shows(cx) {
            return;
        }
        let (by_kind, copy) = match reply {
            Ok(found) => found,
            Err(error) => return tracing::warn!("{error}"),
        };
        self.predicted = true;
        for (slot, prediction) in self.found.by_kind.iter_mut().zip(by_kind) {
            *slot = Some(prediction);
        }
        self.found.copy = copy;
        self.publish(cx);
        let Some(selected) = self.found.by_kind[ask.kind.index()] else {
            return;
        };
        let limit = self.limit_for(ask.kind, cx);
        let needs_fits = limit.is_some_and(|limit| selected.predicted_bytes > limit);
        let needs_60 = selected.output.fps == 30;
        if !needs_fits {
            self.found.fits_seconds = None;
        }
        if !needs_60 {
            self.found.keeps60_seconds = None;
        }
        cx.notify();
        if !(needs_fits || needs_60) {
            return;
        }
        let run = Arc::clone(&self.run);
        self.longest = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(LONGEST_DELAY).await;
            let Ok(Some(call)) = this.update(cx, |this, cx| {
                if !this.shows(cx) {
                    return None;
                }
                Some(this.model.read(cx).call(cx, move |app| {
                    let target = selected.target;
                    let fits = if needs_fits {
                        let limit = limit.unwrap_or(u64::MAX);
                        longest(app, &ask, target, |p| p.predicted_bytes <= limit, &run, id)
                    } else {
                        None
                    };
                    if run.load(Ordering::SeqCst) != id {
                        return None;
                    }
                    let keeps_60 = if needs_60 {
                        longest(app, &ask, target, |p| p.output.fps >= 60, &run, id)
                    } else {
                        None
                    };
                    Some((fits, keeps_60))
                }))
            }) else {
                return;
            };
            let found = call.await;
            this.update(cx, |this, cx| {
                if let (Some((fits, keeps_60)), true) = (
                    found,
                    this.run.load(Ordering::SeqCst) == id && this.shows(cx),
                ) {
                    this.found.fits_seconds = fits;
                    this.found.keeps60_seconds = keeps_60;
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    /// `Save` (Ctrl+S, spec section 16.4): a clip of the list Highlights is kept first; with
    /// no edit and a target that gives the clip as it is, it does what `Original` does; else 1
    /// Save job with no copy. A second Ctrl+S before the job is in the list adds nothing.
    fn save(&mut self, cx: &mut Context<Self>) {
        let jobs = self.model.read(cx).jobs(cx);
        if self.saving
            || main_state(self.state.read(cx), jobs).map(|main| main.state) != Some(SaveState::Save)
        {
            return;
        }
        self.saving = true;
        let opens = self.state.read(cx).opens();
        let keep = keep_now(&self.model, &self.state, cx);
        cx.spawn(async move |this, cx| {
            let kept = keep.await;
            let Ok(add) = this.update(cx, |this, cx| {
                // Another clip opened during the Keep: nothing of it changes.
                if this.state.read(cx).opens() != opens {
                    return None;
                }
                if !kept {
                    this.saving = false;
                    return None;
                }
                let state = this.state.read(cx);
                let edited = state
                    .edits()
                    .is_some_and(|edits| has_edits(&for_export(edits), state.duration_ms()));
                let as_is = state.target() == Some(&ExportTarget::Original)
                    || state.versions().already_fits;
                if !edited && as_is {
                    this.saving = false;
                    this.revert(cx);
                    return None;
                }
                Some(queue_save(&this.model, &this.state, false, cx))
            }) else {
                return;
            };
            let Some(add) = add else {
                return;
            };
            let added = add.await;
            this.update(cx, |this, cx| {
                if this.state.read(cx).opens() != opens {
                    return;
                }
                // The job is in the list after the next list of the queue: until then the
                // state of Save does not know it, and the key waits.
                let listed = |id| this.model.read(cx).jobs(cx).iter().any(|j| j.id == id);
                match added {
                    Ok(Some(id)) if !listed(id) => this.save_job = Some(id),
                    Ok(_) => {}
                    Err(error) => {
                        if this.shows(cx) {
                            show(&this.model, failure_snack(&error), cx);
                        }
                    }
                }
                this.saving = this.save_job.is_some();
            })
            .ok();
        })
        .detach();
    }

    /// `Save as new` (Ctrl+Shift+S): a job that makes a separate clip; the button shows
    /// `Queued` for 2 s. A second key before the reply adds nothing.
    fn save_as_new(&mut self, cx: &mut Context<Self>) {
        let state = self.state.read(cx);
        let jobs = self.model.read(cx).jobs(cx);
        let nothing = main_state(state, jobs).is_none_or(|main| main.state == SaveState::Nothing);
        let Some(request) = export_request(state, ExportOutput::SaveAsNew, false) else {
            return;
        };
        if self.saving_new || self.new_shown || nothing {
            return;
        }
        self.saving_new = true;
        let opens = self.state.read(cx).opens();
        let add = after_flush(&self.model, &self.state, cx, move |app| {
            app.queue_export(request)
        });
        cx.spawn(async move |this, cx| {
            let added = add.await;
            this.update(cx, |this, cx| {
                // Another clip opened: its button does not show `Queued`.
                if this.state.read(cx).opens() != opens {
                    return;
                }
                this.saving_new = false;
                match added {
                    Ok(_) => {
                        this.new_shown = true;
                        this.new_timer = Some(cx.spawn(async move |this, cx| {
                            cx.background_executor().timer(motion::CONFIRM).await;
                            this.update(cx, |this, cx| {
                                this.new_shown = false;
                                cx.notify();
                            })
                            .ok();
                        }));
                        cx.notify();
                    }
                    Err(error) => {
                        if this.shows(cx) {
                            show(&this.model, failure_snack(&error), cx);
                        }
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    /// `Original` (spec section 16.4 rule 5): the Save jobs of the clip stop, the edited
    /// version goes, and the edits stay. The reply changes the card while the editor has the
    /// clip of the call (also after it opened the clip again); else only the list of the
    /// reverted clips.
    fn revert(&mut self, cx: &mut Context<Self>) {
        let state = self.state.read(cx);
        let (Some(path), true) = (
            state.path().cloned(),
            state.card().is_some_and(|card| card.edited.is_some()),
        ) else {
            return;
        };
        let source = path.clone();
        let task = self
            .model
            .read(cx)
            .call(cx, move |app| app.revert_to_original(&source));
        cx.spawn(async move |this, cx| {
            let back = task.await;
            this.update(cx, |this, cx| {
                let shows = this.shows(cx);
                let back = match back {
                    Ok(back) => back,
                    Err(_) => {
                        if shows {
                            show(&this.model, Snack::new(Some(IconName::Cross), "Failed"), cx);
                        }
                        return;
                    }
                };
                let mut snack = Snack::new(Some(IconName::Check), "Original");
                snack.badge = Some(SnackBadge::of(
                    back.meta.bytes,
                    back.meta.limit_bytes,
                    false,
                ));
                if this.state.read(cx).path() == Some(&path) {
                    this.state.update(cx, |state, cx| {
                        state.update_card(back, cx);
                        state.update_versions(|versions| versions.rendered = None, cx);
                    });
                }
                this.model.update(cx, |model, cx| {
                    model.mark_reverted(&path, cx);
                    if shows {
                        model.show_snack(snack, cx);
                    }
                });
            })
            .ok();
        })
        .detach();
    }

    /// `Quick cut` (spec section 16.7): the instant copy with no encode makes a new clip. The
    /// panel shows its end, not the queue.
    fn quick_cut(&mut self, cx: &mut Context<Self>) {
        let state = self.state.read(cx);
        let (Some(path), Some(edits)) = (state.path().cloned(), state.edits()) else {
            return;
        };
        let duration = state.duration_ms();
        let export = for_export(edits).into_owned();
        if whole(edits, duration) || !export.is_cuts_only() || !valid(state) {
            return;
        }
        let request = ExportRequest {
            clip_path: path,
            edits: export,
            target: ExportTarget::Original,
            copy_to_clipboard: false,
            keyframe_copy: true,
            output: ExportOutput::SaveAsNew,
        };
        let task = self
            .model
            .read(cx)
            .call(cx, move |app| app.queue_export(request));
        let opens = self.state.read(cx).opens();
        cx.spawn(async move |this, cx| {
            let added = task.await;
            this.update(cx, |this, cx| match added {
                Ok(id) => {
                    this.model.update(cx, |model, _| model.claim_job(id));
                    let mut follower = ExportFollower::new();
                    let jobs = this.model.read(cx).jobs(cx).to_vec();
                    let update = follower
                        .apply_jobs(&jobs)
                        .or_else(|| follower.set_id(id))
                        .or_else(|| follower.apply_initial_jobs(&jobs));
                    match update {
                        Some(FollowUpdate::Progress { .. }) | None => {
                            this.quick_jobs.push((follower, opens));
                        }
                        Some(update) => this.quick_cut_update(update, opens, cx),
                    }
                }
                Err(error) => {
                    if this.shows(cx) {
                        show(&this.model, failure_snack(&error), cx);
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    /// A job of `Quick cut` ended: `Saved` with `New` and `Copy`, or the title of its error.
    /// `opens`: the open of the editor of the click (the `Fit` of the snackbar of the copy).
    fn quick_cut_update(&mut self, update: FollowUpdate, opens: u64, cx: &mut Context<Self>) {
        let snack = match update {
            FollowUpdate::Progress { .. } => return,
            FollowUpdate::Done { clip } => {
                let made = clip.meta;
                let mut snack = Snack::new(Some(IconName::Check), "Saved");
                snack.tag = Some("New".into());
                snack.badge = Some(SnackBadge::of(made.bytes, made.limit_bytes, false));
                let (model, state) = (self.model.clone(), self.state.clone());
                snack.action = Some(SnackAction::new(
                    "Copy",
                    Rc::new(move |_, cx| {
                        copy_files(
                            &model,
                            &state,
                            opens,
                            vec![made.path.clone()],
                            made.bytes,
                            made.limit_bytes,
                            cx,
                        );
                    }),
                ));
                snack
            }
            FollowUpdate::Failed { error } => failure_snack(&error),
            FollowUpdate::Cancelled => failure_snack("cancelled"),
        };
        show(&self.model, snack, cx);
    }

    /// The info bar of the panel (`notice`, spec section 6.5): the first that applies.
    fn notice(&self, kind: Kind, limit: Option<u64>, cx: &App) -> Option<Notice> {
        let state = self.state.read(cx);
        let clip = state.clip()?;
        let edits = state.edits()?;
        let prediction = self.found.by_kind[kind.index()]?;
        if limit.is_some_and(|limit| prediction.predicted_bytes > limit) {
            return None;
        }
        let length = (f64::from(edits.output_ms()) / 1000.0).round() as u32;
        if prediction.output.below_quality_floor {
            let tip = match limit {
                None => TIP_LOW_QUALITY_NO_LIMIT.to_owned(),
                Some(limit) => {
                    let fix = if limit < 50_000_000 {
                        "a shorter selection or Fit 50 MB"
                    } else {
                        "a shorter selection"
                    };
                    format!(
                        "{} is long for {} MB, so use {fix}.",
                        clip_length(length),
                        limit_mb(limit)
                    )
                }
            };
            return Some(Notice {
                kind: MarkKind::Warning,
                title: "Low quality",
                tip,
            });
        }
        if kind != Kind::Original
            && prediction.output.fps == 30
            && clip.fps >= 60
            && let Some(secs) = self.found.keeps60_seconds
        {
            return Some(Notice {
                kind: MarkKind::Warning,
                title: "30 fps",
                tip: format!("A selection of {secs} s or less keeps 60 fps."),
            });
        }
        if state.versions().already_fits
            && let Some(limit) = limit
        {
            return Some(Notice {
                kind: MarkKind::Info,
                title: "Already fits",
                tip: format!(
                    "This clip already fits {} MB, so Copy is enough.",
                    limit_mb(limit)
                ),
            });
        }
        game_running(&self.model, cx).then(|| Notice {
            kind: MarkKind::Warning,
            title: "Game running",
            tip: TIP_GAME_RUNNING.to_owned(),
        })
    }
}

/// The recorder buffers beside a game (the info bar `Game running`).
fn game_running(model: &Entity<AppModel>, cx: &App) -> bool {
    model
        .read(cx)
        .status(cx)
        .flatten()
        .is_some_and(|status| status.state == RecorderState::Buffering && status.game.is_some())
}

impl Render for PanelPart {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.draws += 1;
        // The root fills the fixed box of the slot (a cached view): the panel of the editor
        // gives the padding.
        let root = div()
            .id("export-panel")
            .debug_selector(|| "export-panel".into())
            .flex()
            .flex_col()
            .size_full()
            .gap(px(size::SPACE_3));
        let state = self.state.read(cx);
        let (Some(clip), Some(edits), Some(kind)) = (
            state.clip().cloned(),
            state.edits().cloned(),
            state.target().map(Kind::of),
        ) else {
            self.main_shown = None;
            return root;
        };
        let card_edited = state.card().is_some_and(|card| card.edited.is_some());
        let valid = valid(state);
        let duration_ms = state.duration_ms();
        let quick_off = quick_off(state);
        let jobs = self.model.read(cx).jobs(cx);
        let main = main_state(state, jobs);
        let advanced = self.advanced_on(cx);
        let prediction = self.found.by_kind[kind.index()];
        let limit = self.limit_for(kind, cx);
        let estimate =
            matches!(self.custom_target(cx), ExportTarget::Quality { .. }) && kind == Kind::Custom;
        let notice = self.notice(kind, limit, cx);

        // The content above the buttons: it scrolls in a box that is lower than it, and the
        // buttons stay in view below it.
        let mut content = div()
            .relative()
            .flex()
            .flex_none()
            .flex_col()
            .gap(px(size::SPACE_3))
            .child(self.targets_list(kind, estimate, window, cx));
        if kind == Kind::Custom {
            content = content.child(self.custom_fields(&clip, advanced, cx));
        }
        let smooth_tip = if self.smooth_available {
            TIP_SMOOTH
        } else {
            TIP_SMOOTH_MISSING
        };
        let s = self.state.clone();
        content = content.child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(size::SPACE_2))
                .child(label("smooth-label", "Smooth", cx))
                .child(Help::new("help-smooth", "Smooth", smooth_tip).end())
                .child(
                    div().ml_auto().child(
                        Switch::new("smooth", "Smooth", edits.smooth)
                            // Without the helper files the switch can only turn Smooth off.
                            .disabled(!self.smooth_available && !edits.smooth)
                            .on_change(move |on, _, cx| {
                                // The edits of the state at the click, not of the last draw.
                                let on = *on;
                                s.update(cx, |state, cx| {
                                    let next = state.edits().map(|edits| ClipEdits {
                                        smooth: on,
                                        ..edits.clone()
                                    });
                                    state.commit(next, None, cx);
                                });
                            }),
                    ),
                ),
        );
        if let Some(prediction) = prediction {
            content = content.child(self.size_meter(
                &prediction,
                limit,
                kind,
                estimate,
                &edits,
                clip.limit_bytes,
                cx,
            ));
        }
        if let Some(notice) = notice {
            content =
                content.child(InfoBar::new("notice", notice.kind, notice.title).tip(notice.tip));
        }
        // The content scrolls only while it is higher than its box: then the bar shows, and the
        // area is a Tab stop with the name `Export`; a content that fits keeps its full width.
        let upper = div().flex().flex_col().flex_1().min_h_0().child(
            ScrollArea::new("export-scroll")
                .track(&self.scroll)
                .bar_when_scrolls("Export")
                .child(content),
        );

        let can_export = valid
            && prediction.is_some_and(|p| p.video_bitrate.is_some())
            && main
                .as_ref()
                .is_some_and(|main| main.state != SaveState::Nothing);
        let main_state = main.as_ref().map_or(SaveState::Nothing, |main| main.state);
        let percent = percent_of(main.as_ref().and_then(|main| main.save_job.as_ref()));
        self.main_shown = main.as_ref().map(|main| (main.state, percent));
        // `.btn-state`: the symbol and the word at the left, the meter at the right.
        let save_button = match main_state {
            SaveState::Save | SaveState::Nothing => Button::new("save", "Save")
                .kind(ButtonKind::Primary)
                .size(ButtonSize::Large)
                .block()
                .hint("Ctrl+S")
                .disabled(!can_export)
                .on_click(cx.listener(|this, _, _, cx| this.save(cx))),
            SaveState::Saved => Button::new("save", "Saved")
                .size(ButtonSize::Large)
                .state()
                .icon(IconName::Check),
            SaveState::Queued => Button::new("save", "Queued")
                .size(ButtonSize::Large)
                .state()
                .icon(IconName::More)
                .aria("Save: queued"),
            SaveState::Running => Button::new("save", format!("{percent}%"))
                .size(ButtonSize::Large)
                .state()
                .icon(IconName::Play)
                .aria(format!("Save: running, {percent}%"))
                .extra(
                    Meter::new("save-meter", "Export progress", f64::from(percent.min(100)))
                        .decorative(),
                ),
        };
        let new_button = if self.new_shown {
            Button::new("save-as-new", "Queued")
                .state()
                .icon(IconName::Check)
        } else {
            Button::new("save-as-new", "Save as new")
                .block()
                .hint("Ctrl+Shift+S")
                .disabled(!can_export)
                .on_click(cx.listener(|this, _, _, cx| this.save_as_new(cx)))
        };
        let original_tip = if card_edited {
            format!(
                "Original deletes the edited version, so the clip is the original of {} MB again, and the edits stay.",
                mb(clip.bytes)
            )
        } else {
            TIP_ORIGINAL_NONE.to_owned()
        };
        let quick_tip = quick_cut_tip(&edits, duration_ms, self.found.copy.as_ref());
        let row = || div().flex().items_center().gap(px(size::SPACE_2));
        let buttons = div()
            .flex()
            .flex_none()
            .flex_col()
            .gap(px(size::SPACE_2))
            .child(
                row().child(save_button).child(
                    Help::new("help-save", "Save", save_tip(main_state))
                        .end()
                        .up(),
                ),
            )
            .child(
                row().child(new_button).child(
                    Help::new("help-save-as-new", "Save as new", TIP_SAVE_AS_NEW)
                        .end()
                        .up(),
                ),
            )
            .child(
                row()
                    .child(
                        // The 2 buttons are equal halves (spec section 16.4): each sits in an
                        // area of the same style, so both take the same share of the row.
                        div().flex().flex_1().min_w_0().child(
                            Button::new("original", "Original")
                                .block()
                                .disabled(!card_edited)
                                .on_click(cx.listener(|this, _, _, cx| this.revert(cx))),
                        ),
                    )
                    .child(
                        Help::new("help-original", "Original", original_tip)
                            .center()
                            .up(),
                    )
                    .child(
                        div()
                            .id("quick-cut-area")
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                                if this.quick_cut_hover != *hovered {
                                    this.quick_cut_hover = *hovered;
                                    this.sync_quick_cut(cx);
                                }
                            }))
                            .child(
                                Button::new("quick-cut", "Quick cut")
                                    .block()
                                    .disabled(quick_off)
                                    .with_focus(self.quick_cut.clone())
                                    .on_click(cx.listener(|this, _, _, cx| this.quick_cut(cx))),
                            ),
                    )
                    .child(
                        Help::new("help-quick-cut", "Quick cut", quick_tip)
                            .end()
                            .up(),
                    ),
            );
        root.child(upper).child(buttons)
    }
}

/// A label of the panel (`.label`): caption, bold, secondary, upper case.
fn label(id: &'static str, word: &str, cx: &App) -> impl IntoElement {
    div()
        .text_color(theme(cx).colors.text_secondary)
        .type_style(font::CAPTION_STRONG)
        .child(text(id, word.to_uppercase()))
}

impl PanelPart {
    /// The 4 targets (`.targets`, spec section 6.4): a radio group with 1 Tab stop; Up and Down
    /// move the selection, as the radio buttons of the browser do. Left, Right, Home, End, Page
    /// Up and Page Down stay keys of the editor (`preventDefault` of `Editor.svelte` lines 1337
    /// and 1343). The focus follows a target that a key 1 to 4 or `Fit` of a snackbar chose.
    fn targets_list(
        &self,
        kind: Kind,
        estimate: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let c = theme(cx).colors;
        let selected = kind.index();
        if self
            .targets
            .iter()
            .enumerate()
            .any(|(index, focus)| index != selected && focus.is_focused(window))
        {
            let target = self.targets[selected].clone();
            window.defer(cx, move |window, cx| window.focus(&target, cx));
        }
        let rows: Vec<_> = Kind::ALL
            .into_iter()
            .enumerate()
            .map(|(index, row)| {
                let checked = index == selected;
                let focus = self.targets[index].clone();
                let badge = self.found.by_kind[index]
                    .filter(|_| row != Kind::Custom || kind == Kind::Custom)
                    .map(|p| {
                        let id = SharedString::from(format!("target-size-{index}"));
                        match self.limit_for(row, cx) {
                            Some(limit) => {
                                let badge = size_badge(p.predicted_bytes, limit);
                                SizeBadge::new(id, badge.text, Some(badge.over))
                            }
                            None => SizeBadge::new(
                                id,
                                plain_size(p.predicted_bytes, row == Kind::Custom && estimate),
                                None,
                            ),
                        }
                    });
                // The focus ring of the radio mark (`input:focus-visible + .radio-mark`).
                let ring = crate::kit::focus_ring(&focus, size::LINE, Look::Rest, window, cx);
                let id = SharedString::from(format!("target-{index}"));
                let selector = id.to_string();
                div()
                    .id(id)
                    .debug_selector(move || selector.clone())
                    .role(Role::RadioButton)
                    .aria_label(row.name())
                    .aria_toggled(if checked {
                        Toggled::True
                    } else {
                        Toggled::False
                    })
                    .aria_position_in_set(index + 1)
                    .aria_size_of_set(Kind::ALL.len())
                    .key_context(crate::kit::PRESS)
                    .track_focus(&focus.tab_stop(checked))
                    .flex()
                    .items_center()
                    .gap(px(size::SPACE_2))
                    .h(px(TARGET_HEIGHT))
                    .pl(px(size::SPACE_2))
                    .pr(px(6.0))
                    .when(index > 0, |el| el.mt(px(-size::LINE)))
                    .border(px(size::LINE))
                    .border_color(c.stroke)
                    .when(checked, |el| el.bg(c.selected))
                    .cursor_pointer()
                    // The press moves no focus: the click focuses the row and selects it in
                    // 1 change, so a click draws the window once.
                    .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        window.focus(&this.targets[index], cx);
                        this.set_kind(row, cx);
                    }))
                    .on_key_down(cx.listener(
                        move |this, event: &gpui::KeyDownEvent, window, cx| {
                            let step: isize = match crate::kit::key(event) {
                                Some("down") => 1,
                                Some("up") => -1,
                                Some("space") => 0,
                                _ => return,
                            };
                            cx.stop_propagation();
                            let count = Kind::ALL.len() as isize;
                            let next = (index as isize + step).rem_euclid(count) as usize;
                            window.focus(&this.targets[next], cx);
                            this.set_kind(Kind::ALL[next], cx);
                        },
                    ))
                    .child(
                        div()
                            .w(px(12.0))
                            .flex_none()
                            .text_color(c.text_tertiary)
                            .type_style(font::CAPTION)
                            .child(text(
                                SharedString::from(format!("target-key-{index}")),
                                (index + 1).to_string(),
                            )),
                    )
                    .child(
                        div()
                            .relative()
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .size(px(14.0))
                            .border(px(size::LINE))
                            .border_color(if checked { c.text } else { c.stroke_control })
                            .bg(c.control)
                            .when(checked, |el| el.child(div().size(px(6.0)).bg(c.text)))
                            .children(ring),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .when(checked, |el| el.font_weight(FontWeight::BOLD))
                            .child(text(
                                SharedString::from(format!("target-name-{index}")),
                                row.name(),
                            )),
                    )
                    .children(badge)
            })
            .collect();
        // The frame of the selected row over the lines of its neighbors (`z-index: 1`): GPUI
        // has no z-index, so the frame is drawn last. It takes no pointer.
        let frame = div()
            .absolute()
            .left_0()
            .right_0()
            .top(px(selected as f32 * (TARGET_HEIGHT - size::LINE)))
            .h(px(TARGET_HEIGHT))
            .border(px(size::LINE))
            .border_color(c.text);
        div()
            .id("targets")
            .role(Role::RadioGroup)
            .aria_label("Export target")
            .relative()
            .flex()
            .flex_none()
            .flex_col()
            .children(rows)
            .child(frame)
    }

    /// The fields of the Custom target (`.custom-fields`, spec section 15.7): with `Advanced`
    /// the size mode and its value, else `Limit`; then `Resolution` and `FPS`.
    fn custom_fields(&self, clip: &ClipMeta, advanced: bool, cx: &mut Context<Self>) -> gpui::Div {
        let c = theme(cx).colors;
        let custom = self.custom.clone();
        let field = |id: &'static str, name: &'static str, control: gpui::AnyElement| {
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(size::SPACE_2))
                .child(text(id, name))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(size::SPACE_2))
                        .child(control),
                )
        };
        let mut fields = div()
            .flex()
            .flex_none()
            .flex_col()
            .gap(px(6.0))
            .p(px(size::SPACE_2))
            .border(px(size::LINE))
            .border_t_0()
            .border_color(c.text);
        if advanced {
            fields = fields.child(
                Segmented::new(
                    "size-mode",
                    "Size",
                    vec![
                        Segment::new(CustomMode::Limit, "Limit"),
                        Segment::new(CustomMode::Bitrate, "Bitrate"),
                        Segment::new(CustomMode::Quality, "Quality"),
                    ],
                    Some(custom.mode),
                )
                .block()
                .on_change(cx.listener(|this, mode: &CustomMode, _, cx| {
                    this.custom.mode = *mode;
                    this.custom_changed(cx);
                })),
            );
        }
        let mode = if advanced {
            custom.mode
        } else {
            CustomMode::Limit
        };
        fields = fields.child(match mode {
            CustomMode::Bitrate => field(
                "field-bitrate",
                "Bitrate",
                self.bitrate.clone().into_any_element(),
            ),
            CustomMode::Quality => field(
                "field-quality",
                "Quality",
                div()
                    .flex()
                    .items_center()
                    .gap(px(size::SPACE_2))
                    .child(
                        Slider::new("quality", "Quality", custom.quality)
                            .min(1)
                            .small()
                            .on_change(cx.listener(|this, quality: &u8, _, cx| {
                                this.custom.quality = *quality;
                                this.custom_changed(cx);
                            })),
                    )
                    .child(data("quality-value", custom.quality.to_string()))
                    .into_any_element(),
            ),
            CustomMode::Limit => field(
                "field-limit",
                "Limit",
                self.limit.clone().into_any_element(),
            ),
        });
        let mut heights = vec![(0u32, SharedString::from("Auto"))];
        heights.extend(
            [720u32, 1080, 1440, 2160]
                .into_iter()
                .filter(|height| *height <= clip.height)
                .map(|height| {
                    let name = if height == 2160 {
                        "4K".to_owned()
                    } else {
                        format!("{height}p")
                    };
                    (height, SharedString::from(name))
                }),
        );
        let rates: &[u32] = if advanced {
            &[30, 60, 120, 144, 240]
        } else {
            &[30, 60]
        };
        let rates: Vec<(u32, SharedString)> = rates
            .iter()
            .filter(|fps| **fps <= clip.fps)
            .map(|fps| (*fps, SharedString::from(fps.to_string())))
            .collect();
        let settings_fps = self.settings_fps(clip, cx);
        fields
            .child(field(
                "field-resolution",
                "Resolution",
                Select::new(
                    "resolution",
                    "Resolution",
                    heights,
                    custom.height.unwrap_or(0),
                )
                .end()
                .on_change(cx.listener(|this, height: &u32, _, cx| {
                    this.custom.height = (*height != 0).then_some(*height);
                    this.custom_changed(cx);
                }))
                .into_any_element(),
            ))
            .child(field(
                "field-fps",
                "FPS",
                Select::new("fps", "FPS", rates, custom.fps.unwrap_or(settings_fps))
                    .end()
                    .on_change(cx.listener(move |this, fps: &u32, _, cx| {
                        this.custom.fps = (*fps != settings_fps).then_some(*fps);
                        this.custom_changed(cx);
                    }))
                    .into_any_element(),
            ))
    }

    /// The frame rate of the field `FPS` while it follows the settings (`settingsFps`).
    fn settings_fps(&self, clip: &ClipMeta, cx: &App) -> u32 {
        let settings = self
            .model
            .read(cx)
            .config(cx)
            .map_or(60, |config| config.clip_encode().rule.max_fps);
        clip.fps.min(settings)
    }

    /// The predicted size (`.size-meter`, spec sections 6.5 and 15.7): the figure, the bar
    /// with the hatch over the limit (or `No limit`), and the format of the export.
    #[allow(clippy::too_many_arguments)]
    fn size_meter(
        &self,
        prediction: &ExportPrediction,
        limit: Option<u64>,
        kind: Kind,
        estimate: bool,
        edits: &ClipEdits,
        clip_limit: Option<u64>,
        cx: &App,
    ) -> gpui::Stateful<gpui::Div> {
        let c = theme(cx).colors;
        let bytes = prediction.predicted_bytes;
        let output = prediction.output;
        let mut line = format!(
            "{} · {}",
            format(output.width, output.height, output.fps),
            seconds(prediction.output_ms)
        );
        if edits.smooth {
            line = format!("{line} · {}", approx_time(prediction.estimated_ms));
        }
        let figure = |value: String, small: String| {
            div()
                .flex()
                .items_center()
                .gap(px(size::SPACE_2))
                .type_style(font::DISPLAY)
                .child(data("size-figure", value))
                .child(
                    div()
                        .self_end()
                        .mr_auto()
                        .pb(px(6.0))
                        .text_color(c.text_secondary)
                        .type_style(font::SUBTITLE)
                        .font_weight(FontWeight::NORMAL)
                        .child(data("size-limit", small)),
                )
        };
        let format_line = div()
            .flex()
            .items_center()
            .gap(px(size::SPACE_2))
            .text_color(c.text_secondary)
            .type_style(font::CAPTION);
        let meter = div()
            .id("size-meter")
            .debug_selector(|| "size-meter".into())
            .role(Role::Status)
            .aria_label("Predicted")
            .flex()
            .flex_none()
            .flex_col()
            .gap(px(size::SPACE_1))
            .child(label("size-label", "Predicted", cx));
        let Some(limit) = limit else {
            // A target with no limit: the size, and `No limit` in the place of the bar.
            let tip = if estimate {
                TIP_NO_LIMIT_QUALITY
            } else if kind == Kind::Original {
                TIP_NO_LIMIT_SOURCE
            } else {
                TIP_NO_LIMIT_BITRATE
            };
            let value = format!("{}{}", if estimate { "~" } else { "" }, mb(bytes));
            return meter
                .child(figure(value, "MB".to_owned()))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(size::SPACE_2))
                        .h(px(20.0))
                        .text_color(c.text_secondary)
                        .child(Mark::new("no-limit-mark", MarkKind::Info))
                        .child(text("no-limit", "No limit"))
                        .child(
                            div()
                                .ml_auto()
                                .child(Help::new("help-no-limit", "No limit", tip).end()),
                        ),
                )
                .child(format_line.child(data("size-format", line)));
        };
        let over = bytes > limit;
        let fill = if over {
            limit as f64 / bytes as f64
        } else {
            (bytes as f64 / limit as f64).min(1.0)
        } as f32;
        let tick = if over { fill } else { 1.0 };
        let bar = div()
            .relative()
            .h(px(12.0))
            .my(px(size::SPACE_1))
            .border(px(size::LINE))
            .border_color(c.stroke_control)
            .bg(c.sunken)
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left_0()
                    .w(relative(fill))
                    .bg(c.text),
            )
            .when(over, |el| {
                el.child(
                    Hatch::new()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .right_0()
                        .left(relative(fill)),
                )
            })
            // The tick at the limit: 2 px with a line of `--surface` around it.
            .child(
                div()
                    .absolute()
                    .top(px(-5.0))
                    .bottom(px(-5.0))
                    .left(relative(tick))
                    .ml(px(-2.0))
                    .w(px(4.0))
                    .border(px(size::LINE))
                    .border_color(c.surface)
                    .bg(c.text),
            );
        let tip = over_tip(
            edits,
            clip_limit,
            Some(prediction),
            Some(limit),
            self.found.fits_seconds,
        );
        meter
            .child(
                figure(mb(bytes), format!("/{} MB", limit_mb(limit))).child(
                    Mark::new(
                        "size-mark",
                        if over { MarkKind::Fail } else { MarkKind::Ok },
                    )
                    .large(),
                ),
            )
            .child(bar)
            .child(
                format_line
                    .when(over, |el| {
                        el.child(
                            div()
                                .px(px(size::SPACE_1))
                                .bg(c.inv)
                                .text_color(c.on_inv)
                                .type_style(font::CAPTION_STRONG)
                                .child(data("over-by", format!("+{} MB", mb(bytes - limit)))),
                        )
                    })
                    .child(data("size-format", line))
                    .when(over, |el| {
                        el.child(
                            div()
                                .ml_auto()
                                .child(Help::new("help-over", "Over the limit", tip).end()),
                        )
                    }),
            )
    }
}
