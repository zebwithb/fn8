//! The state of the app that more than one screen reads, and the one way to call the app.
//!
//! [`AppModel`] is a GPUI entity on [`fn8_ui::AppState`] (the app with no window library). Its
//! state is in 5 parts, each a small entity of its own ([`Part`]): the recorder status, the
//! config, the jobs of the export queue, the snackbar and the open popups. A part notifies its
//! observers only when its value changes, so a percent step of an export draws only the views
//! that observe the jobs. The model itself never notifies.
//!
//! # The rules for a screen
//!
//! 1. Read state with `model.read(cx)`: [`AppModel::status`], [`AppModel::config`],
//!    [`AppModel::jobs`], [`AppModel::snack`], [`AppModel::popups`].
//! 2. Draw again after a change of a part: [`AppModel::observe`] once, in the constructor of
//!    the view, for each part that the view reads.
//! 3. Call the app with [`AppModel::call`]: the call runs on the background executor, never on
//!    the thread of the window. Await the task in `cx.spawn`. There is no other way to the
//!    app or the backend; the calls that `fn8_ui::AppState` makes for the thread of the window
//!    are methods of the model ([`AppModel::close_requested`], [`AppModel::window_hidden`],
//!    [`AppModel::window_focused`], [`AppModel::set_window_shown`]).
//! 4. Change the config with [`AppModel::update_config`]: the window shows the change at once.
//!    1 write runs at a time; the newest config replaces the one that waits; a reply changes
//!    the shown config only when no newer local change exists. No call on the thread of the
//!    window waits for a write ([`ConfigFlush`]). A failed write sets
//!    [`ConfigState::not_saved`] and shows the config of the file again. After a backend call
//!    that writes the config itself, [`AppModel::reload_config`] reads it again.
//! 5. Show an error with [`AppModel::fail`] (the snackbar `Failed` or `Not running`), and any
//!    other short message with [`AppModel::show_snack`]. The model shows the snackbar of each
//!    export or subtitles job that ended, unless the queue is open or a screen claimed the job
//!    ([`AppModel::claim_job`]).
//! 6. Get the events with `cx.subscribe(&model, |this, _, event: &AppEvent, cx| ...)`:
//!    [`AppEvent::Ui`] for each event of the recorder and the queue. The shell handles the
//!    window orders ([`AppEvent::ShowWindow`], [`AppEvent::HideWindow`], [`AppEvent::Exit`]).
//! 7. A call that reaches the real PC and not the backend (the updater, a sound, File Explorer,
//!    a picker, the drag-out, the programs of the PC: [`RealCall`]) goes through
//!    [`AppModel::real`], never [`AppModel::call`]. A quiet model (a test, a picture,
//!    `--demo`) runs none of them: it shows the snackbar `Not in demo` with the name of the
//!    action. The pickers and the drag have their own methods ([`AppModel::choose_folder`],
//!    [`AppModel::choose_program`], [`AppModel::drag_out`]), which take the window.
//! 8. A screen sets its data item of the status bar and its Keys list with
//!    [`AppModel::set_screen_data`] and [`AppModel::set_screen_keys`], also in its `new`.
//!
//! Besides the 5 parts of the base, the model has the parts that 2 or more screens read
//! ([`shared`]): the update, the 2 models, the PC check, the Library state with the order of
//! Prev and Next, the names of the clips of the queue, and the data of each screen.

mod real;
pub mod shared;

pub use real::{REAL_READS, RealCall, gate_failures, ungated_methods};
pub use shared::{ModelKind, ModelsState, PcState, QueueNames, ScreenData, UpdateState};

use std::collections::HashSet;
use std::path::PathBuf;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::task::{Context as TaskContext, Poll, Waker};
use std::time::{Duration, Instant};

use fn8_types::config::{BufferMode, Config};
use fn8_types::events::RecorderState;
use fn8_types::ipc::Status;
use fn8_ui::mic_level::MicWatch;
use fn8_ui::{
    AppEvent, AppResult, AppSink, AppState, CloseAction, ExportOutput, ExportState, JobKind,
    LibraryClip, MockBackend, QueuedExport, UiEvent,
};
use fn8_view::navigation::{LibraryViewState, Step, neighbor_path};
use fn8_view::update_check::{CheckTrigger, DownloadState, UpdateChecker};
use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, SharedString, Subscription, Task, Window,
};

use crate::icons::IconName;
use crate::screens::editor::state::EditsFlush;
use crate::shell::ScreenId;
use crate::theme;

/// How often the model asks for the status while the recorder does not run.
pub const STATUS_POLL: Duration = Duration::from_secs(3);
/// After the recorder left with no `Exit`, the top bar shows `Restarting` this long
/// (`design/v2/spec.md` section 21.7 rule 8).
pub const RESTART_WAIT: Duration = Duration::from_secs(15);
/// The text of a failed call when the recorder does not run (the error text of
/// `BackendError::RecorderNotRunning`).
const NOT_RUNNING: &str = "the recorder is not running";

/// The action of the button of a snackbar.
pub type SnackRun = Rc<dyn Fn(&mut Window, &mut App)>;

/// The button of a snackbar.
#[derive(Clone)]
pub struct SnackAction {
    /// The word of the button, for example `Undo`.
    pub label: SharedString,
    /// A key hint after the word, for example `Ctrl+Z`.
    pub hint: Option<SharedString>,
    /// An inverse button.
    pub primary: bool,
    /// The tooltip: what the button does.
    pub title: Option<SharedString>,
    /// The action. The snackbar closes first.
    pub run: SnackRun,
}

impl SnackAction {
    /// A button with the word `label` that runs `run`.
    pub fn new(label: impl Into<SharedString>, run: SnackRun) -> Self {
        Self {
            label: label.into(),
            hint: None,
            primary: false,
            title: None,
            run,
        }
    }
}

/// The size badge of a snackbar (`Snackbar.svelte`, `snack.badge`): the text comes from the
/// view logic (`fn8-view`), for example `18.4/20 MB`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SnackBadge {
    /// The size against the limit.
    pub text: SharedString,
    /// `Some(true)`: over the limit; `Some(false)`: fits; `None`: no limit.
    pub over: Option<bool>,
    /// The file is the edited version of a clip.
    pub edited: bool,
}

impl SnackBadge {
    /// The badge of a file of `bytes` against `limit` (`None`: no limit), as `SizeBadge.svelte`
    /// shows it (`fn8_view::format`).
    pub fn of(bytes: u64, limit: Option<u64>, edited: bool) -> Self {
        let (text, over) = match limit {
            Some(limit) => {
                let badge = fn8_view::format::size_badge(bytes, limit);
                (badge.text, Some(badge.over))
            }
            None => (fn8_view::format::plain_size(bytes, false), None),
        };
        Self {
            text: text.into(),
            over,
            edited,
        }
    }
}

/// One snackbar: a symbol, 1 or 2 words, data, keys or a badge, 1 button. A new one replaces
/// the old one.
#[derive(Clone, Default)]
pub struct Snack {
    /// The symbol at the left.
    pub icon: Option<IconName>,
    /// 1 or 2 words.
    pub text: SharedString,
    /// Data after the text, for example the name of a game.
    pub detail: Option<SharedString>,
    /// Keys after the text, for example `["Ctrl", "V"]`.
    pub keys: Vec<SharedString>,
    /// The kind tag after the text, for example `New` (`.kind-tag`).
    pub tag: Option<SharedString>,
    /// The size badge after the text.
    pub badge: Option<SnackBadge>,
    /// The button.
    pub action: Option<SnackAction>,
    /// 8 s instead of 4 s.
    pub undo: bool,
}

impl Snack {
    /// A snackbar with a symbol and a text.
    pub fn new(icon: Option<IconName>, text: impl Into<SharedString>) -> Self {
        Self {
            icon,
            text: text.into(),
            ..Self::default()
        }
    }
}

/// The text of a failed call for the snackbar: `Not running` when the recorder does not run,
/// else `Failed` (the rule of `TopBar.svelte` and `Settings.svelte`).
pub fn failure_text(error: &str) -> &'static str {
    if error == NOT_RUNNING {
        "Not running"
    } else {
        "Failed"
    }
}

/// The snackbar of a done job (`doneSnack`, spec section 16.9): `Copied` with `Folder` when
/// the clipboard has the result, else `Saved` (`New` for a new clip) with `Copy`. The model
/// shows it for each job that no screen claimed; a screen that claimed a job
/// ([`AppModel::claim_job`]) and shows its end itself takes it from here.
pub fn done_snack(
    job: &QueuedExport,
    made: &LibraryClip,
    copied: bool,
    model: &Entity<AppModel>,
) -> Snack {
    let badge = SnackBadge::of(
        made.meta.bytes,
        made.meta.limit_bytes,
        made.edited.is_some(),
    );
    let model = model.clone();
    if copied {
        let folder = made
            .edited
            .as_ref()
            .map_or_else(|| made.meta.path.clone(), |edited| edited.path.clone());
        let mut snack = Snack::new(Some(IconName::Check), "Copied");
        snack.keys = vec!["Ctrl".into(), "V".into()];
        snack.badge = Some(badge);
        snack.action = Some(SnackAction::new(
            "Folder",
            Rc::new(move |_, cx| {
                let folder = folder.clone();
                run_and_report(&model, cx, move |app| app.open_folder(&folder), |_| None);
            }),
        ));
        return snack;
    }
    let path = made.meta.path.clone();
    let mut snack = Snack::new(Some(IconName::Check), "Saved");
    if job.output != ExportOutput::Save {
        snack.tag = Some("New".into());
    }
    snack.badge = Some(badge);
    snack.action = Some(SnackAction::new(
        "Copy",
        Rc::new(move |_, cx| {
            let path = path.clone();
            run_and_report(
                &model,
                cx,
                move |app| app.copy_to_clipboard(std::slice::from_ref(&path)),
                |_| {
                    let mut copied = Snack::new(Some(IconName::Check), "Copied");
                    copied.keys = vec!["Ctrl".into(), "V".into()];
                    Some(copied)
                },
            );
        }),
    ));
    snack
}

/// Run `job` with the app of `model` on the background executor; show the snackbar of `done`
/// for its result, or `Failed` for an error.
fn run_and_report<T: Send + 'static>(
    model: &Entity<AppModel>,
    cx: &mut App,
    job: impl FnOnce(&AppState) -> AppResult<T> + Send + 'static,
    done: impl FnOnce(T) -> Option<Snack> + 'static,
) {
    let task = model.read(cx).call(cx, job);
    let model = model.clone();
    cx.spawn(async move |cx| {
        let result = task.await;
        model.update(cx, |model, cx| match result {
            Ok(value) => {
                if let Some(snack) = done(value) {
                    model.show_snack(snack, cx);
                }
            }
            Err(error) => model.fail(&error, cx),
        });
    })
    .detach();
}

/// One part of the state: an entity that notifies its observers only when its value changes.
pub struct Part<T> {
    value: T,
}

impl<T: PartialEq + 'static> Part<T> {
    fn new(value: T) -> Self {
        Self { value }
    }

    /// The value.
    pub fn get(&self) -> &T {
        &self.value
    }

    /// Replace the value; notify only when it differs.
    fn set(&mut self, value: T, cx: &mut Context<Self>) {
        if self.value != value {
            self.value = value;
            cx.notify();
        }
    }
}

/// The parts of the state, for [`AppModel::observe`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartKind {
    /// [`StatusState`].
    Status,
    /// [`ConfigState`].
    Config,
    /// The jobs of the export queue.
    Jobs,
    /// [`SnackState`].
    Snack,
    /// [`Popups`].
    Popups,
    /// [`UpdateState`].
    Update,
    /// [`ModelsState`].
    Models,
    /// [`PcState`].
    Pc,
    /// The state of the Library that outlives the screen ([`LibraryViewState`]): the list,
    /// the filter, the search, the order of the clips for Prev and Next of the editor.
    Library,
    /// [`QueueNames`].
    QueueNames,
    /// [`ScreenData`].
    Screens,
}

/// Run `$body` with `$part` bound to the entity of the part `$kind` of `$parts`.
macro_rules! with_part {
    ($parts:expr, $kind:expr, $part:ident => $body:expr) => {
        match $kind {
            PartKind::Status => {
                let $part = $parts.status.clone();
                $body
            }
            PartKind::Config => {
                let $part = $parts.config.clone();
                $body
            }
            PartKind::Jobs => {
                let $part = $parts.jobs.clone();
                $body
            }
            PartKind::Snack => {
                let $part = $parts.snack.clone();
                $body
            }
            PartKind::Popups => {
                let $part = $parts.popups.clone();
                $body
            }
            PartKind::Update => {
                let $part = $parts.update.clone();
                $body
            }
            PartKind::Models => {
                let $part = $parts.models.clone();
                $body
            }
            PartKind::Pc => {
                let $part = $parts.pc.clone();
                $body
            }
            PartKind::Library => {
                let $part = $parts.library.clone();
                $body
            }
            PartKind::QueueNames => {
                let $part = $parts.names.clone();
                $body
            }
            PartKind::Screens => {
                let $part = $parts.screens.clone();
                $body
            }
        }
    };
}

/// The recorder status and the restart wait.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StatusState {
    /// `None`: not read yet. `Some(None)`: the recorder does not run.
    pub status: Option<Option<Status>>,
    /// The recorder left with no `Exit`, and a new recorder starts: the top bar shows
    /// `Restarting` for [`RESTART_WAIT`].
    pub restarts: bool,
    /// The time (ms since 1970, UTC) when the recorder last went into the state `error`
    /// (`app.errorAt`): the info bar of the Library shows it (`Library.svelte` line 874).
    pub error_at: Option<i64>,
}

/// The config and the state of its last write.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ConfigState {
    /// The config, or `None` until the first read ends.
    pub config: Option<Config>,
    /// The last write of the config failed (the info bar `Settings not saved`).
    pub not_saved: bool,
    /// A change that restarts the buffer was written while the recorder buffered: Settings
    /// shows the info bar `Buffer restarts` for [`RESTART_NOTICE`]
    /// ([`AppModel::update_config_restarting`], `restarts` of `Settings.svelte`).
    pub restarts: bool,
}

/// The open snackbar and its ID: a new snackbar gets a new ID.
#[derive(Clone, Default)]
pub struct SnackState {
    /// The open snackbar.
    pub snack: Option<Snack>,
    /// The ID of the last snackbar.
    pub id: u64,
}

impl PartialEq for SnackState {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && self.snack.is_some() == other.snack.is_some()
    }
}

/// The popups of the shell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Popups {
    /// The Keys list is open.
    pub keys: bool,
    /// The list of the export queue is open.
    pub queue: bool,
}

/// How the model starts the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Startup {
    /// The real app: `AppState::start` (the automatic subtitles jobs of a closed app, a PC
    /// check), and `Start` can start the recorder.
    Real,
    /// A test, a picture or `--demo`: `AppState::connect` only. No PC check of the real PC,
    /// and no recorder start.
    Quiet,
}

/// The writes of the config: 1 write in flight, the newest change waits, and the generation
/// of each write tells whether its reply is still the newest state.
#[derive(Debug, Default)]
struct ConfigWrites {
    /// The generation of the shown config: each local change adds 1.
    local: u64,
    /// The generation of the write in flight.
    in_flight: Option<u64>,
    /// The newest change that waits for the write in flight.
    waiting: Option<(u64, Config)>,
    /// The count of the writes that started.
    started: u64,
}

impl ConfigWrites {
    /// A local change to `config`: the write to start now, or `None` when it waits.
    fn change(&mut self, config: Config) -> Option<(u64, Config)> {
        self.local += 1;
        if self.in_flight.is_some() {
            self.waiting = Some((self.local, config));
            return None;
        }
        self.in_flight = Some(self.local);
        self.started += 1;
        Some((self.local, config))
    }

    /// The write of generation `generation` ended: whether its reply is the newest state, and
    /// the write to start next.
    fn ended(&mut self, generation: u64) -> (bool, Option<(u64, Config)>) {
        self.in_flight = None;
        let newest = generation == self.local;
        let next = self.waiting.take();
        if let Some((next_generation, _)) = &next {
            self.in_flight = Some(*next_generation);
            self.started += 1;
        }
        (newest, next)
    }
}

/// The changes that restart the buffer and that no write stored yet
/// ([`AppModel::update_config_restarting`]): the oldest and the newest generation. A write has
/// the whole config, so the write of a generation stores each change up to it, and the write
/// after it is the newest local change at its start.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct RestartChanges {
    oldest: Option<u64>,
    newest: Option<u64>,
}

impl RestartChanges {
    /// A change of `generation` restarts the buffer.
    fn changed(&mut self, generation: u64) {
        self.oldest.get_or_insert(generation);
        self.newest = Some(generation);
    }

    /// The write of `generation` stored the config: `true` when it stored a change that
    /// restarts the buffer. A newer change that restarts it waits for its own write, which
    /// shows `Buffer restarts` again: the notice follows the newest change.
    fn written(&mut self, generation: u64) -> bool {
        if self.oldest.is_none_or(|oldest| oldest > generation) {
            return false;
        }
        match self.newest {
            Some(newest) if newest > generation => self.oldest = Some(newest),
            _ => *self = Self::default(),
        }
        true
    }

    /// The newest write failed and the window took the config of the file back: no change
    /// that restarts the buffer waits. A failed write with a newer write after it keeps them:
    /// the newer write has them too.
    fn taken_back(&mut self) {
        *self = Self::default();
    }
}

/// The newest config of the window and the writes of the config file. The shell keeps it and
/// writes the newest config at the end of the app ([`ConfigFlush::flush`]), so a close with a
/// write in flight or waiting loses no change.
///
/// It has 2 locks. The state (the newest change and the generation that a write stored) is held
/// only for a copy, never across a write: the thread of the window takes only this one
/// ([`AppModel::update_config`]), so it never waits for the disk. The write lock is held around
/// each write of the file, on the background executor and at the end of the app, so 2 writes
/// never cross.
#[derive(Debug, Default)]
pub struct ConfigFlush {
    state: Mutex<FlushState>,
    io: Mutex<()>,
}

#[derive(Debug, Default)]
struct FlushState {
    /// The newest local change that a close must write, and its generation.
    newest: Option<(u64, Config)>,
    /// The generation of the last config that a write stored.
    written: u64,
}

/// Lock `mutex`, also after a panic of another holder.
fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poison| poison.into_inner())
}

impl ConfigFlush {
    /// A local change of `generation` (the thread of the window): it holds no lock of a write.
    fn changed(&self, generation: u64, config: &Config) {
        lock(&self.state).newest = Some((generation, config.clone()));
    }

    /// The write of `generation` failed and the window shows the config of the file again: a
    /// close writes no change that the window took back. A newer change stays.
    fn taken_back(&self, generation: u64) {
        let mut state = lock(&self.state);
        if state
            .newest
            .as_ref()
            .is_some_and(|(newest, _)| *newest <= generation)
        {
            state.newest = None;
        }
    }

    /// Write the config of `generation` with `write`, unless a newer one is stored already
    /// (the background executor).
    fn write_with(
        &self,
        generation: u64,
        config: &Config,
        write: impl FnOnce(&Config) -> AppResult<Config>,
    ) -> AppResult<Config> {
        let _io = lock(&self.io);
        if generation <= lock(&self.state).written {
            return Ok(config.clone());
        }
        let written = write(config)?;
        let mut state = lock(&self.state);
        state.written = state.written.max(generation);
        Ok(written)
    }

    /// The app ends: write the newest config when no write stored it. Waits for a write in
    /// flight. `true`: it wrote.
    pub fn flush(&self, app: &AppState) -> bool {
        self.flush_with(|config| app.write_config(config))
    }

    /// [`Self::flush`] with the write `write`.
    fn flush_with(&self, write: impl FnOnce(&Config) -> AppResult<Config>) -> bool {
        let _io = lock(&self.io);
        let newest = {
            let state = lock(&self.state);
            state
                .newest
                .clone()
                .filter(|(generation, _)| *generation > state.written)
        };
        let Some((generation, config)) = newest else {
            return false;
        };
        match write(&config) {
            Ok(_) => {
                let mut state = lock(&self.state);
                state.written = state.written.max(generation);
                true
            }
            Err(error) => {
                tracing::warn!("cannot write the config at the end: {error}");
                false
            }
        }
    }
}

/// The state of the app for each screen. See the module doc for the rules.
pub struct AppModel {
    app: Arc<AppState>,
    startup: Startup,
    status: Entity<Part<StatusState>>,
    config: Entity<Part<ConfigState>>,
    jobs: Entity<Part<Vec<QueuedExport>>>,
    snack: Entity<Part<SnackState>>,
    popups: Entity<Part<Popups>>,
    update: Entity<Part<UpdateState>>,
    models: Entity<Part<ModelsState>>,
    pc: Entity<Part<PcState>>,
    library: Entity<Part<LibraryViewState>>,
    names: Entity<Part<QueueNames>>,
    screens: Entity<Part<ScreenData>>,
    writes: ConfigWrites,
    flush: Arc<ConfigFlush>,
    /// The sequence of the status requests and events, and the one that the status shows.
    status_seq: u64,
    status_shown: u64,
    /// The count of the backend events of the speech model and of the voice model: a reply of
    /// a model call that is older than an event changes nothing ([`Self::model_action`]).
    model_events: [u64; 2],
    /// A buffer mode request runs; the newest one that waits.
    mode_busy: bool,
    mode_waiting: Option<BufferMode>,
    /// The window is visible and not minimized (for the mic meter).
    shown: Arc<AtomicBool>,
    snack_deadline: Option<Instant>,
    snack_left: Option<Duration>,
    snack_timer: Option<Task<()>>,
    restart_timer: Option<Task<()>>,
    poll: Option<Task<()>>,
    /// The rules of the update check and the start of its clock.
    checker: UpdateChecker,
    checks_from: Option<Instant>,
    check_timer: Option<Task<()>>,
    /// A read of the names of the clips of the queue runs.
    names_busy: bool,
    /// The jobs whose end a screen shows itself ([`AppModel::claim_job`]).
    claimed: HashSet<u64>,
    /// A read of the config waits for the write in flight ([`AppModel::reload_config`]).
    reload_waiting: bool,
    /// `Cancel` of the download of `Install` was asked ([`AppModel::cancel_install`]).
    cancel_requested: bool,
    /// The clip that the editor shows ([`AppModel::set_editor_clip`]).
    editor_clip: Option<PathBuf>,
    /// The stored edits of the editor that the end of the app writes.
    edits_flush: Arc<EditsFlush>,
    /// The changes that restart the buffer and that no write stored yet
    /// ([`AppModel::update_config_restarting`]).
    restart_changes: RestartChanges,
    /// The game scan of a quiet model ([`AppModel::set_sample_games`]); `None`: the sample
    /// games of the mock.
    sample_games: Option<AppResult<fn8_ui::GameScan>>,
    /// The programs that run, of a quiet model ([`AppModel::set_sample_running_programs`]);
    /// `None`: the sample programs of the mock.
    sample_running: Option<AppResult<Vec<fn8_ui::RunningProgram>>>,
    /// The items of `Add game` of a quiet model ([`AppModel::set_sample_game_programs`]);
    /// `None`: the sample programs of the mock.
    sample_game_programs: Option<AppResult<Vec<fn8_ui::GameProgram>>>,
    /// The answer of the pickers of a quiet model ([`AppModel::set_sample_pick`]). `None`: no
    /// answer was set, and the gate blocks the picker; `Some(None)`: the user cancelled.
    sample_pick: Option<Option<PathBuf>>,
    /// The key tests of a quiet model wait ([`AppModel::hold_key_tests`]): the tests that wait.
    held_key_tests: Option<Vec<OneshotSender<()>>>,
    /// The tasks of [`AppModel::update_config_task`]: the generation that each one waits for.
    write_waiters: Vec<(u64, OneshotSender<bool>)>,
    /// The timer that ends the info bar `Buffer restarts`.
    restart_notice: Option<Task<()>>,
    /// The marks of the window that outlive the app ([`AppModel::first_time`]).
    marks: UiMarks,
    _events: Task<()>,
}

impl EventEmitter<AppEvent> for AppModel {}

/// The app of a test, a picture or `--demo` on the mock backend `backend`: the mic meter opens
/// no microphone (`COMMON.md` section 2.2). Each app that is not the real one is built here.
///
/// It takes only [`MockBackend`]: the mock sends no recorder event to the app
/// (`Backend::subscribe` drops the sink), so no status with a new game reaches the rule of
/// `fn8_ui::AppState` that starts a PC check of the real PC
/// (the test `a_quiet_app_takes_only_the_mock_that_sends_no_event`).
pub fn quiet_app(backend: Arc<MockBackend>) -> Arc<AppState> {
    AppState::with_mic(backend, None, |_emit| {
        MicWatch::new(Box::new(|_, _| {
            Err("no microphone in a test or the demo".to_owned())
        }))
    })
}

/// [`quiet_app`] on a new mock with the sample clips and config: the app of a test of a screen
/// file, which names no item of `fn8_ui` outside the list of the gate.
pub fn quiet_sample_app() -> Arc<AppState> {
    quiet_app(Arc::new(MockBackend::new()))
}

impl AppModel {
    /// The model of `app`: it starts the app ([`Startup`]), reads the status and the config on
    /// the background executor, gets the events of the app, and asks for the status every 3 s
    /// while the recorder does not run.
    pub fn new(app: Arc<AppState>, startup: Startup, cx: &mut Context<Self>) -> Self {
        let (sink, mut events) = event_channel();
        match startup {
            Startup::Real => app.start(sink),
            Startup::Quiet => {
                app.connect(sink);
            }
        }
        let listen = cx.spawn(async move |this, cx| {
            while let Some(event) = events.next().await {
                if this
                    .update(cx, |model, cx| model.handle_event(event, cx))
                    .is_err()
                {
                    return;
                }
            }
        });
        let mut model = Self {
            app,
            startup,
            status: cx.new(|_| Part::new(StatusState::default())),
            config: cx.new(|_| Part::new(ConfigState::default())),
            jobs: cx.new(|_| Part::new(Vec::new())),
            snack: cx.new(|_| Part::new(SnackState::default())),
            popups: cx.new(|_| Part::new(Popups::default())),
            update: cx.new(|_| Part::new(UpdateState::default())),
            models: cx.new(|_| Part::new(ModelsState::default())),
            pc: cx.new(|_| Part::new(PcState::default())),
            library: cx.new(|_| Part::new(LibraryViewState::default())),
            names: cx.new(|_| Part::new(QueueNames::default())),
            screens: cx.new(|_| Part::new(ScreenData::default())),
            writes: ConfigWrites::default(),
            flush: Arc::default(),
            status_seq: 0,
            status_shown: 0,
            model_events: [0; 2],
            mode_busy: false,
            mode_waiting: None,
            shown: Arc::new(AtomicBool::new(true)),
            snack_deadline: None,
            snack_left: None,
            snack_timer: None,
            restart_timer: None,
            poll: None,
            checker: UpdateChecker::new(),
            checks_from: None,
            check_timer: None,
            names_busy: false,
            claimed: HashSet::new(),
            reload_waiting: false,
            cancel_requested: false,
            editor_clip: None,
            edits_flush: Arc::default(),
            restart_changes: RestartChanges::default(),
            sample_games: None,
            sample_running: None,
            sample_game_programs: None,
            sample_pick: None,
            held_key_tests: None,
            write_waiters: Vec::new(),
            restart_notice: None,
            marks: UiMarks::new(startup),
            _events: listen,
        };
        model.load(cx);
        model
    }

    /// Call `f` on each change of the part `kind`, for the view or entity of `cx` (for example
    /// `|_, cx| cx.notify()`). Keep the subscription in the view.
    pub fn observe<V: 'static>(
        model: &Entity<AppModel>,
        kind: PartKind,
        cx: &mut Context<V>,
        mut f: impl FnMut(&mut V, &mut Context<V>) + 'static,
    ) -> Subscription {
        let parts = model.read(cx);
        with_part!(parts, kind, part => cx.observe(&part, move |view, _, cx| f(view, cx)))
    }

    /// [`Self::observe`] with the window of the view: `f` gets it too.
    pub fn observe_in<V: 'static>(
        model: &Entity<AppModel>,
        kind: PartKind,
        window: &mut Window,
        cx: &mut Context<V>,
        mut f: impl FnMut(&mut V, &mut Window, &mut Context<V>) + 'static,
    ) -> Subscription {
        let parts = model.read(cx);
        with_part!(parts, kind, part => cx.observe_in(&part, window, move |view, _, window, cx| {
            f(view, window, cx)
        }))
    }

    /// The recorder status. `None`: not read yet. `Some(None)`: the recorder does not run.
    pub fn status<'a>(&self, cx: &'a App) -> Option<Option<&'a Status>> {
        self.status
            .read(cx)
            .get()
            .status
            .as_ref()
            .map(Option::as_ref)
    }

    /// The recorder left with no `Exit`, and a new recorder starts.
    pub fn recorder_restarts(&self, cx: &App) -> bool {
        self.status.read(cx).get().restarts
    }

    /// The time (ms since 1970, UTC) when the recorder last went into the state `error`
    /// (`app.errorAt`), for the info bar of the Library.
    pub fn error_at(&self, cx: &App) -> Option<i64> {
        self.status.read(cx).get().error_at
    }

    /// The info bar `Buffer restarts` shows ([`Self::update_config_restarting`]).
    pub fn buffer_restarts(&self, cx: &App) -> bool {
        self.config.read(cx).get().restarts
    }

    /// The config, or `None` until the first read ends.
    pub fn config<'a>(&self, cx: &'a App) -> Option<&'a Config> {
        self.config.read(cx).get().config.as_ref()
    }

    /// The last write of the config failed (the info bar `Settings not saved`).
    pub fn config_not_saved(&self, cx: &App) -> bool {
        self.config.read(cx).get().not_saved
    }

    /// The model asks for the status every [`STATUS_POLL`]: only while the recorder does not
    /// run.
    pub fn polls(&self) -> bool {
        self.poll.is_some()
    }

    /// The count of the config writes that started since the model exists.
    pub fn config_writes(&self) -> u64 {
        self.writes.started
    }

    /// The jobs of the export queue, oldest first (the event `Exports`).
    pub fn jobs<'a>(&self, cx: &'a App) -> &'a [QueuedExport] {
        self.jobs.read(cx).get()
    }

    /// The open snackbar.
    pub fn snack<'a>(&self, cx: &'a App) -> Option<&'a Snack> {
        self.snack.read(cx).get().snack.as_ref()
    }

    /// The ID of the open snackbar: a new snackbar gets a new ID.
    pub fn snack_id(&self, cx: &App) -> u64 {
        self.snack.read(cx).get().id
    }

    /// The open popups of the shell.
    pub fn popups(&self, cx: &App) -> Popups {
        *self.popups.read(cx).get()
    }

    /// The update: the found update, the state of the last check, the download.
    pub fn update<'a>(&self, cx: &'a App) -> &'a UpdateState {
        self.update.read(cx).get()
    }

    /// The 2 models (speech and voices).
    pub fn models(&self, cx: &App) -> ModelsState {
        *self.models.read(cx).get()
    }

    /// The PC check.
    pub fn pc<'a>(&self, cx: &'a App) -> &'a PcState {
        self.pc.read(cx).get()
    }

    /// The state of the Library that outlives the screen, with the order of Prev and Next.
    pub fn library<'a>(&self, cx: &'a App) -> &'a LibraryViewState {
        self.library.read(cx).get()
    }

    /// The names of the clips of the queue and `revertedThrough`.
    pub fn queue_names<'a>(&self, cx: &'a App) -> &'a QueueNames {
        self.names.read(cx).get()
    }

    /// The data item and the Keys list of each screen.
    pub fn screen_data<'a>(&self, cx: &'a App) -> &'a ScreenData {
        self.screens.read(cx).get()
    }

    /// Set the data item of the status bar of `screen` (`None`: no data). The item is plain
    /// data: a folder of [`Self::set_screen_folder`] goes.
    pub fn set_screen_data(
        &mut self,
        screen: ScreenId,
        data: Option<SharedString>,
        cx: &mut Context<Self>,
    ) {
        let mut next = self.screens.read(cx).get().clone();
        next.folders.remove(&screen);
        match data {
            Some(data) => next.data.insert(screen, data),
            None => next.data.remove(&screen),
        };
        self.screens.update(cx, |part, cx| part.set(next, cx));
    }

    /// Make the data item of the status bar of `screen` the folder `folder`: its path as data,
    /// and a click (or Enter, Space) opens it in File Explorer through the backend (the clip
    /// folder of the Library, `Library.svelte` line 992). `None`: no data item.
    pub fn set_screen_folder(
        &mut self,
        screen: ScreenId,
        folder: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        let mut next = self.screens.read(cx).get().clone();
        match folder {
            Some(folder) => {
                next.data
                    .insert(screen, folder.display().to_string().into());
                next.folders.insert(screen, folder);
            }
            None => {
                next.data.remove(&screen);
                next.folders.remove(&screen);
            }
        }
        self.screens.update(cx, |part, cx| part.set(next, cx));
    }

    /// Set the word of `screen` in the status bar while its state changes it (`Select` in the
    /// Library with a selection, `Subtitles` in the workspace of the editor). `None`: the word
    /// of its entry ([`crate::shell::ScreenEntry::mode`]).
    pub fn set_screen_mode(
        &mut self,
        screen: ScreenId,
        mode: Option<SharedString>,
        cx: &mut Context<Self>,
    ) {
        let mut next = self.screens.read(cx).get().clone();
        match mode {
            Some(mode) => next.modes.insert(screen, mode),
            None => next.modes.remove(&screen),
        };
        self.screens.update(cx, |part, cx| part.set(next, cx));
    }

    /// Open `folder` in File Explorer through the backend (`openFolder`); a failure shows
    /// `Failed`. The mock of a test and of the demo only records it.
    pub fn open_folder(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        let task = self.call(cx, move |app| app.open_folder(&folder));
        cx.spawn(async move |this, cx| {
            if let Err(error) = task.await {
                this.update(cx, |model, cx| model.fail(&error, cx)).ok();
            }
        })
        .detach();
    }

    /// Set the keys of the Keys list of `screen` while its state changes them (`None`: the
    /// keys of its entry). A list that did not change notifies nobody.
    pub fn set_screen_keys(
        &mut self,
        screen: ScreenId,
        keys: Option<Vec<(SharedString, SharedString)>>,
        cx: &mut Context<Self>,
    ) {
        let mut next = self.screens.read(cx).get().clone();
        match keys {
            Some(keys) => next.keys.insert(screen, keys),
            None => next.keys.remove(&screen),
        };
        self.screens.update(cx, |part, cx| part.set(next, cx));
    }

    /// Change the state of the Library that outlives the screen.
    pub fn update_library(
        &mut self,
        change: impl FnOnce(&mut LibraryViewState),
        cx: &mut Context<Self>,
    ) {
        let mut next = self.library.read(cx).get().clone();
        change(&mut next);
        self.library.update(cx, |part, cx| part.set(next, cx));
    }

    /// The Library opens `path` in the editor from the grid `order` (`openClipFromList`): Prev
    /// and Next of the editor walk that order.
    pub fn open_clip_from_list(
        &mut self,
        path: &std::path::Path,
        order: Vec<std::path::PathBuf>,
        cx: &mut Context<Self>,
    ) {
        let index = order.iter().position(|item| item == path);
        self.update_library(
            |library| {
                library.editor_order = order;
                library.editor_index = index;
                library.return_path = Some(path.to_path_buf());
                // The place of the card: the Library focuses the card at this place when the
                // clip left the list (a Keep in the editor), `app.svelte.ts` line 101.
                library.return_index = index;
            },
            cx,
        );
    }

    /// Prev or Next of the editor: the clip to open, which becomes the current one. `None` at
    /// an end or with no order.
    pub fn step_clip(&mut self, step: Step, cx: &mut Context<Self>) -> Option<std::path::PathBuf> {
        let library = self.library.read(cx).get();
        let next = neighbor_path(&library.editor_order, library.editor_index, step)?.clone();
        self.update_library(
            |library| {
                library.editor_index = library.editor_order.iter().position(|p| *p == next);
                library.return_path = Some(next.clone());
                library.return_index = library.editor_index;
            },
            cx,
        );
        Some(next)
    }

    /// `Original` of a clip: the done Save rows of the clip up to its newest job have no file
    /// any more (`markReverted`).
    pub fn mark_reverted(&mut self, path: &std::path::Path, cx: &mut Context<Self>) {
        let newest = self
            .jobs(cx)
            .iter()
            .filter(|job| job.clip_path == path)
            .map(|job| job.id)
            .max()
            .unwrap_or(0);
        let mut next = self.names.read(cx).get().clone();
        next.reverted_through.insert(path.to_path_buf(), newest);
        self.names.update(cx, |part, cx| part.set(next, cx));
    }

    /// `Run` or `Retry` of the PC check ([`RealCall::PcCheck`]): the result comes with the
    /// event `pc_check`.
    pub fn run_pc_check(&mut self, cx: &mut Context<Self>) {
        // 1 run at a time (`runPcCheck` of `app.svelte.ts`).
        if self.pc(cx).running {
            return;
        }
        let Some(task) = self.real(RealCall::PcCheck, cx, |app| app.pc_check()) else {
            return;
        };
        self.set_pc(|pc| pc.running = true, cx);
        cx.spawn(async move |this, cx| {
            let check = task.await;
            this.update(cx, |model, cx| {
                model.set_pc(
                    |pc| {
                        pc.read = true;
                        pc.running = false;
                        pc.error = None;
                        pc.check = Some(check);
                    },
                    cx,
                );
            })
            .ok();
        })
        .detach();
    }

    fn set_pc(&mut self, change: impl FnOnce(&mut PcState), cx: &mut Context<Self>) {
        let mut next = self.pc.read(cx).get().clone();
        change(&mut next);
        self.pc.update(cx, |part, cx| part.set(next, cx));
    }

    /// The automatic update check of the shell: now, then at the time that the checker gives
    /// (`fn8_view::update_check`: each hour, an hour after a manual check). A quiet model never
    /// checks. `false`: it did not start.
    pub fn start_update_checks(&mut self, cx: &mut Context<Self>) -> bool {
        if self.startup == Startup::Quiet || self.check_timer.is_some() {
            return false;
        }
        let now = cx.background_executor().now();
        self.checks_from = Some(now);
        let trigger = self.checker.start(0);
        self.check_timer = Some(self.update_timer(cx));
        if let Some(trigger) = trigger {
            self.run_update_check(trigger, cx);
        }
        true
    }

    /// The timer of the automatic checks: it sleeps until the next check of the checker, and
    /// a wake before that time sleeps the rest ([`update_step`]), so no hour is skipped.
    fn update_timer(&mut self, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            loop {
                let wait = this.update(cx, |model, cx| {
                    let now = model.check_clock(cx);
                    let (trigger, wait) = update_step(&mut model.checker, now);
                    if let Some(trigger) = trigger {
                        model.run_update_check(trigger, cx);
                    }
                    wait
                });
                let Ok(Some(wait)) = wait else {
                    return;
                };
                cx.background_executor()
                    .timer(Duration::from_millis(wait))
                    .await;
            }
        })
    }

    /// `Check` of Settings > App: a manual update check. The next automatic check comes an
    /// hour after it, as in the Svelte app.
    pub fn check_update_now(&mut self, cx: &mut Context<Self>) {
        if self.blocks(RealCall::CheckUpdate, cx) {
            return;
        }
        let now = self.check_clock(cx);
        if let Some(trigger) = self.checker.check_now(now) {
            self.run_update_check(trigger, cx);
        }
        if self.check_timer.is_some() {
            self.check_timer = Some(self.update_timer(cx));
        }
        self.show_update(cx);
    }

    /// The ms since the update checks started.
    fn check_clock(&self, cx: &App) -> u64 {
        let now = cx.background_executor().now();
        self.checks_from.map_or(0, |from| {
            now.saturating_duration_since(from).as_millis() as u64
        })
    }

    fn run_update_check(&mut self, trigger: CheckTrigger, cx: &mut Context<Self>) {
        let manual = trigger.manual;
        let Some(task) = self.real(RealCall::CheckUpdate, cx, move |app| {
            app.check_update(manual)
        }) else {
            return;
        };
        self.show_update(cx);
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |model, cx| {
                let next = model.checker.finish(result);
                model.show_update(cx);
                if let Some(next) = next {
                    model.run_update_check(next, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// The update part from the rules of the checker. A running download keeps its found
    /// update (`app.svelte.ts`).
    fn show_update(&mut self, cx: &mut Context<Self>) {
        let mut next = self.update.read(cx).get().clone();
        if next.download.is_none() {
            next.found = self.checker.update().cloned();
        }
        next.check = self.checker.state().clone();
        self.update.update(cx, |part, cx| part.set(next, cx));
    }

    /// `Install` of the update bar ([`RealCall::InstallUpdate`]). `online` (the release on
    /// GitHub): the download state exists at once and shows the progress. The app exits when
    /// the updater starts. [`UpdateState::installing`] is true from the call to its failure or
    /// its cancel, and a second call while it is true does nothing. A failure shows
    /// `Update failed`; a cancel ([`Self::cancel_install`]) shows nothing.
    pub fn install(&mut self, online: bool, cx: &mut Context<Self>) {
        if self.update(cx).installing {
            return;
        }
        let Some(task) = self.real(RealCall::InstallUpdate, cx, move |app| {
            app.install_update(online)
        }) else {
            return;
        };
        self.install_started(online, task, cx);
    }

    /// The install of `task` started.
    fn install_started(&mut self, online: bool, task: Task<AppResult<()>>, cx: &mut Context<Self>) {
        self.cancel_requested = false;
        let mut next = self.update.read(cx).get().clone();
        next.installing = true;
        if online {
            next.download = Some(DownloadState::default());
        }
        self.update.update(cx, |part, cx| part.set(next, cx));
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |model, cx| model.install_ended(result, cx))
                .ok();
        })
        .detach();
    }

    /// The install ended with `result` (it failed or was cancelled: a started updater ends
    /// the app).
    fn install_ended(&mut self, result: AppResult<()>, cx: &mut Context<Self>) {
        let cancelled = std::mem::take(&mut self.cancel_requested);
        let mut next = self.update.read(cx).get().clone();
        next.download = None;
        // A good start of the updater keeps `Install` off until the app exits
        // (`UpdateBar.svelte` line 18).
        next.installing = result.is_ok();
        self.update.update(cx, |part, cx| part.set(next, cx));
        if let Err(error) = result
            && !cancelled
        {
            tracing::warn!("{error}");
            self.show_snack(Snack::new(Some(IconName::Cross), "Update failed"), cx);
        }
    }

    /// `Cancel` of the download of `Install` ([`RealCall::CancelUpdate`]): the download stops,
    /// and [`Self::install`] shows no `Failed`.
    pub fn cancel_install(&mut self, cx: &mut Context<Self>) {
        let Some(task) = self.real(RealCall::CancelUpdate, cx, |app| app.cancel_update()) else {
            return;
        };
        self.cancel_requested = true;
        task.detach();
    }

    /// Run `job` with the app on the background executor. Await the task in `cx.spawn`.
    pub fn call<T, F>(&self, cx: &App, job: F) -> Task<T>
    where
        T: Send + 'static,
        F: FnOnce(&AppState) -> T + Send + 'static,
    {
        let app = Arc::clone(&self.app);
        cx.background_spawn(async move { job(app.as_ref()) })
    }

    /// The model is a quiet one (a test, a picture, `--demo`): it reaches no real PC.
    pub fn is_quiet(&self) -> bool {
        self.startup == Startup::Quiet
    }

    /// Run a call of the speech or the voice model (`Download`, `Cancel`, `Remove`, `Undo`):
    /// `job` gives the state of the model after the call. The model takes that state, unless
    /// a backend event of the same model came while the call ran: the real backend sends
    /// `Downloading` as an event and then gives the same state back, and a fast failure sends
    /// `Failed` before that reply arrives. The newer event stays. The task gives the error of
    /// the call (the screen shows `Failed`). Keep or detach the task.
    pub fn model_action<F>(
        &mut self,
        which: ModelKind,
        cx: &mut Context<Self>,
        job: F,
    ) -> Task<fn8_ui::AppResult<()>>
    where
        F: FnOnce(&AppState) -> fn8_ui::AppResult<fn8_subtitles::ModelState> + Send + 'static,
    {
        let seen = self.model_events[which as usize];
        let task = self.call(cx, job);
        cx.spawn(async move |this, cx| {
            let state = task.await?;
            this.update(cx, |model, cx| {
                if model.model_events[which as usize] != seen {
                    return;
                }
                let mut next = model.models(cx);
                match which {
                    ModelKind::Speech => next.speech = Some(state),
                    ModelKind::Voice => next.voice = Some(state),
                }
                model.models.update(cx, |part, cx| part.set(next, cx));
            })
            .ok();
            Ok(())
        })
    }

    /// `--demo`: the sample data of the demo ([`Self::show_demo_samples`]). The shell calls it;
    /// it switches to [`Self::show_demo_samples`] in its round.
    pub fn show_sample_pc_check(&mut self, cx: &mut Context<Self>) {
        self.show_demo_samples(cx);
    }

    /// `--demo`: the PC check shows the sample result when the backend has none, so the
    /// section `PC check` of Settings is not a run with no end, and the section `Subtitles`
    /// shows sample voices with clips and a day (`fn8_ui::backend::add_sample_voices`) when
    /// the mock has none. A test keeps no result and no voice unless it sets them. A real
    /// model changes nothing.
    pub fn show_demo_samples(&mut self, cx: &mut Context<Self>) {
        if !self.is_quiet() {
            return;
        }
        self.set_pc(
            |pc| {
                pc.read = true;
                pc.check
                    .get_or_insert_with(fn8_ui::pc_check::sample_pc_check);
            },
            cx,
        );
        self.call(cx, |app| {
            if let Err(error) = fn8_ui::backend::add_sample_voices(app.backend().voices()) {
                tracing::warn!("no sample voices: {error}");
            }
        })
        .detach();
    }

    /// A test or a picture of a quiet model sets the PC check part: for example an older
    /// result with `running` (the mockup `settings-pc-check-running`), which only the real
    /// [`Self::run_pc_check`] reaches. A real model changes nothing.
    pub fn set_sample_pc(&mut self, pc: PcState, cx: &mut Context<Self>) {
        if self.is_quiet() {
            self.pc.update(cx, |part, cx| part.set(pc, cx));
        }
    }

    /// A test or a picture of a quiet model sets the update part: `Update ready` (a found
    /// update) or `Downloading` (a download of `Install`), which only the real checker and the
    /// real updater reach. A real model changes nothing.
    pub fn set_sample_update(&mut self, update: UpdateState, cx: &mut Context<Self>) {
        if self.is_quiet() {
            self.update.update(cx, |part, cx| part.set(update, cx));
        }
    }

    /// The user closes the window (the thread of the window): see
    /// `fn8_ui::AppState::close_requested`.
    pub fn close_requested(&self) -> CloseAction {
        self.app.close_requested()
    }

    /// The shell hid the window for [`CloseAction::Hide`] (the thread of the window).
    pub fn window_hidden(&self) {
        self.app.window_hidden();
    }

    /// The window has the focus (the thread of the window).
    pub fn window_focused(&self) {
        self.app.window_focused();
    }

    /// The window is visible and not minimized, or not: the mic meter asks it
    /// ([`Self::watch_mic`]). A hidden or minimized window closes the stream at once.
    pub fn set_window_shown(&self, shown: bool) {
        self.shown.store(shown, Ordering::Release);
        if !shown {
            self.app.window_minimized();
        }
    }

    /// The row `Mic level` asks for the level of the microphone (`on`), or stops it. The app
    /// reads the window state after it read the config. An ask writes the newest config first
    /// (a change of `Microphone`, `Mic device` or `Noise filter` that waits for its write), so
    /// the meter opens the microphone that the window shows.
    pub fn watch_mic(&self, on: bool, cx: &App) -> Task<AppResult<()>> {
        let shown = Arc::clone(&self.shown);
        let flush = self.config_flush();
        self.call(cx, move |app| {
            if on {
                flush.flush(app);
            }
            app.watch_mic(on, move || shown.load(Ordering::Acquire))
        })
    }

    /// The key test of the row of `key` (`testKey` of `Settings.svelte`, `check` of
    /// `FirstRun.svelte`): the backend writes the newest config (the backend reads the key from
    /// the file), then waits for the next press of the key. While a test of a quiet model
    /// holds the key tests ([`Self::hold_key_tests`]), the task waits (`Waiting` of the first
    /// run). The answer of the mock comes from `MockBackend::set_key_test`.
    pub fn test_key(
        &mut self,
        key: fn8_ui::TestKey,
        cx: &mut Context<Self>,
    ) -> Task<AppResult<fn8_ui::HotkeyTestResult>> {
        let flush = self.config_flush();
        let run = move |app: &AppState| {
            flush.flush(app);
            app.test_hotkey(key)
        };
        let Some(held) = self.held_key_tests.as_mut() else {
            return self.call(cx, run);
        };
        let (sender, receiver) = oneshot();
        held.push(sender);
        cx.spawn(async move |this, cx| {
            receiver.await;
            let task = this
                .update(cx, |model, cx| model.call(cx, run))
                .map_err(|_| "the window closed".to_owned())?;
            task.await
        })
    }

    /// A test or a picture of a quiet model holds each key test (`true`): [`Self::test_key`]
    /// gives a task that waits, so the first run stays in `Waiting`. `false` lets the tests
    /// that wait run. A real model never holds them.
    pub fn hold_key_tests(&mut self, hold: bool) {
        if !self.is_quiet() {
            return;
        }
        if hold {
            self.held_key_tests.get_or_insert_with(Vec::new);
        } else if let Some(waiting) = self.held_key_tests.take() {
            for sender in waiting {
                sender.send(());
            }
        }
    }

    /// Start the recorder (`Start` of the top bar), then read the status. A quiet model
    /// starts no program ([`RealCall::StartRecorder`]).
    pub fn launch_recorder(&mut self, cx: &mut Context<Self>) {
        let Some(task) = self.real(RealCall::StartRecorder, cx, |app| app.start_recorder()) else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |model, cx| {
                if result.is_err() {
                    model.show_snack(Snack::new(Some(IconName::Cross), "Failed"), cx);
                }
                model.refresh_status(cx);
            })
            .ok();
        })
        .detach();
    }

    /// Run the real call `call` with `job` on the background executor (module doc, rule 7).
    /// `None` in a quiet model: the job does not run, and the snackbar `Not in demo` names
    /// the action. A read that a screen makes when it opens ([`RealCall::is_read`]) shows no
    /// snackbar; its method of the model ([`Self::scan_games`] and the others) gives the
    /// sample data of the demo.
    pub fn real<T, F>(&mut self, call: RealCall, cx: &mut Context<Self>, job: F) -> Option<Task<T>>
    where
        T: Send + 'static,
        F: FnOnce(&AppState) -> T + Send + 'static,
    {
        if self.blocks(call, cx) {
            return None;
        }
        Some(self.call(cx, job))
    }

    /// A read of the real PC: `job` in the real app, `sample` in a quiet model (no snackbar).
    fn real_read<T, F>(
        &mut self,
        call: RealCall,
        sample: T,
        cx: &mut Context<Self>,
        job: F,
    ) -> Task<T>
    where
        T: Send + 'static,
        F: FnOnce(&AppState) -> T + Send + 'static,
    {
        match self.real(call, cx, job) {
            Some(task) => task,
            None => Task::ready(sample),
        }
    }

    /// The scan of the index of Settings > Games ([`RealCall::ScanGames`]); the sample games in
    /// a quiet model, or the scan that a test set ([`Self::set_sample_games`]). The real scan
    /// reads `games.folders` from the file, so it writes the newest config first: a folder
    /// that the user just added or removed is in the scan.
    pub fn scan_games(&mut self, cx: &mut Context<Self>) -> Task<AppResult<fn8_ui::GameScan>> {
        let sample = self
            .sample_games
            .clone()
            .unwrap_or_else(|| Ok(fn8_ui::backend::sample_game_scan()));
        let flush = self.config_flush();
        self.real_read(RealCall::ScanGames, sample, cx, move |app| {
            flush.flush(app);
            app.scan_games()
        })
    }

    /// A test of a quiet model sets what [`Self::scan_games`] gives: a scan with no game or a
    /// scan error (`Err(text)`). The real app reads the PC and never uses it.
    pub fn set_sample_games(&mut self, scan: AppResult<fn8_ui::GameScan>) {
        self.sample_games = Some(scan);
    }

    /// The items of the menu `Add game` ([`RealCall::GamePrograms`]); sample programs in a
    /// quiet model, or the programs that a test set ([`Self::set_sample_game_programs`]). The
    /// real read writes the newest config first, as [`Self::scan_games`].
    pub fn game_programs(
        &mut self,
        cx: &mut Context<Self>,
    ) -> Task<AppResult<Vec<fn8_ui::GameProgram>>> {
        let sample = self
            .sample_game_programs
            .clone()
            .unwrap_or_else(|| Ok(fn8_ui::backend::sample_game_programs()));
        let flush = self.config_flush();
        self.real_read(RealCall::GamePrograms, sample, cx, move |app| {
            flush.flush(app);
            app.game_programs()
        })
    }

    /// A test of a quiet model sets what [`Self::game_programs`] gives: other programs, none,
    /// or an error (`Err(text)`). A real model changes nothing: it reads the PC.
    pub fn set_sample_game_programs(&mut self, programs: AppResult<Vec<fn8_ui::GameProgram>>) {
        if self.is_quiet() {
            self.sample_game_programs = Some(programs);
        }
    }

    /// The programs that run, for `F8 clash` ([`RealCall::RunningPrograms`]); sample programs
    /// with no clash in a quiet model, or the programs that a test set
    /// ([`Self::set_sample_running_programs`]).
    pub fn running_programs(
        &mut self,
        cx: &mut Context<Self>,
    ) -> Task<AppResult<Vec<fn8_ui::RunningProgram>>> {
        let sample = self
            .sample_running
            .clone()
            .unwrap_or_else(|| Ok(fn8_ui::backend::sample_running_programs()));
        self.real_read(RealCall::RunningPrograms, sample, cx, |app| {
            app.running_programs()
        })
    }

    /// A test of a quiet model sets what [`Self::running_programs`] gives (for example
    /// `medal.exe` for `F8 clash`, or an error). A real model changes nothing: it reads the PC.
    pub fn set_sample_running_programs(
        &mut self,
        programs: AppResult<Vec<fn8_ui::RunningProgram>>,
    ) {
        if self.is_quiet() {
            self.sample_running = Some(programs);
        }
    }

    /// The log folder of the row `Logs` ([`RealCall::LogFolder`]); the folder of the sample
    /// user in a quiet model.
    pub fn log_folder(&mut self, cx: &mut Context<Self>) -> Task<AppResult<PathBuf>> {
        let sample = Ok(fn8_ui::backend::sample_log_folder());
        self.real_read(RealCall::LogFolder, sample, cx, |app| app.log_folder())
    }

    /// A quiet model blocks each real call: it shows `Not in demo` with the name of the
    /// action, except for a read ([`RealCall::is_read`]). `true`: blocked.
    fn blocks(&mut self, call: RealCall, cx: &mut Context<Self>) -> bool {
        if self.startup == Startup::Real {
            return false;
        }
        tracing::info!("the demo makes no real call: {}", call.method());
        if !call.is_read() {
            let mut snack = Snack::new(Some(IconName::Info), "Not in demo");
            snack.detail = Some(call.label().into());
            self.show_snack(snack, cx);
        }
        true
    }

    /// `true` the first time that the window asks for `mark` (for example
    /// `highlights.introduced`: the first use of `Save highlights` opens the tooltip of
    /// `Reads`, `HighlightsSection.svelte` line 24): it is set from then on, also after a
    /// restart of the app (`localStorage` of the Svelte app). The real app keeps the marks in
    /// [`UiMarks::FILE`] in the data folder of fn8; a quiet model keeps them in memory only.
    /// Before the first read of the file ends it gives `false` and sets nothing.
    pub fn first_time(&mut self, mark: &str, cx: &mut Context<Self>) -> bool {
        let Some(write) = self.marks.set(mark) else {
            return false;
        };
        if let Some(write) = write {
            cx.background_spawn(async move { write.run() }).detach();
        }
        true
    }

    /// The file of the marks of the window ([`UiMarks::FILE`]): `None` in a quiet model, which
    /// keeps the marks in memory only.
    pub fn marks_file(&self) -> Option<&std::path::Path> {
        self.marks.path.as_deref()
    }

    /// The folder picker of Windows, owned by `window`, from `start` ([`RealCall::PickFolder`]).
    /// It runs on the background executor, not on the thread of the window. `None` in a quiet
    /// model, unless a test set the answer ([`Self::set_sample_pick`]); the task gives `None`
    /// when the user cancelled.
    pub fn choose_folder(
        &mut self,
        start: Option<std::path::PathBuf>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<Task<AppResult<Option<std::path::PathBuf>>>> {
        if let Some(pick) = self.sample_pick_task() {
            return Some(pick);
        }
        let owner = crate::shell::window_handle(window);
        self.real(RealCall::PickFolder, cx, move |app| {
            app.pick_folder(fn8_ui::HWND(owner as *mut _), start)
        })
    }

    /// The file picker of Windows for a program (`*.exe`), owned by `window`
    /// ([`RealCall::PickProgram`]). As [`Self::choose_folder`].
    pub fn choose_program(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<Task<AppResult<Option<std::path::PathBuf>>>> {
        if let Some(pick) = self.sample_pick_task() {
            return Some(pick);
        }
        let owner = crate::shell::window_handle(window);
        self.real(RealCall::PickProgram, cx, move |app| {
            app.pick_program(fn8_ui::HWND(owner as *mut _))
        })
    }

    /// A test of a quiet model sets the answer of both pickers: `Some(path)` (the user picked
    /// it) or `None` (the user cancelled). [`Self::choose_folder`] and
    /// [`Self::choose_program`] then give a task with that answer and show no `Not in demo`;
    /// no picker opens. A real model never uses it.
    pub fn set_sample_pick(&mut self, pick: Option<PathBuf>) {
        if self.is_quiet() {
            self.sample_pick = Some(pick);
        }
    }

    /// The answer that a test set for a picker of a quiet model.
    fn sample_pick_task(&self) -> Option<Task<AppResult<Option<PathBuf>>>> {
        let pick = self.sample_pick.clone().filter(|_| self.is_quiet())?;
        Some(Task::ready(Ok(pick)))
    }

    /// The drag of the files of `paths` out of `window` ([`RealCall::DragFiles`]): the files of
    /// the current versions come from the background executor (`start_drag`), then the drag
    /// loop runs on the thread of the window, which it blocks until the drop. A quiet model
    /// starts no drag.
    pub fn drag_out(
        &mut self,
        paths: Vec<std::path::PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.blocks(RealCall::DragFiles, cx) {
            return;
        }
        self.drag_with(paths, window, cx, |owner, files| {
            fn8_ui::drag::drag_files(fn8_ui::HWND(owner as *mut _), files)
                .map_err(|error| error.to_string())
        });
    }

    /// The steps of the drag-out with the drag `drag` (the handle of the window, the files).
    /// The Windows drag loop pumps messages, and the tasks of the window run inside it: a task
    /// that updates an entity would panic inside an update. So the drag runs in the body of the
    /// task, between 2 short updates: 1 reads the handle of the window, 2 shows a failure.
    fn drag_with(
        &mut self,
        paths: Vec<std::path::PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
        drag: impl FnOnce(isize, &[std::path::PathBuf]) -> Result<(), String> + 'static,
    ) {
        let task = self.call(cx, move |app| app.start_drag(&paths));
        cx.spawn_in(window, async move |this, cx| {
            let files = match task.await {
                Ok(files) => files,
                Err(error) => {
                    this.update(cx, |model, cx| model.fail(&error, cx)).ok();
                    return;
                }
            };
            let Ok(owner) = cx.update(|window, _| crate::shell::window_handle(window)) else {
                return;
            };
            let dragged = drag(owner, &files);
            if let Err(error) = dragged {
                this.update(cx, |model, cx| model.fail(&error, cx)).ok();
            }
        })
        .detach();
    }

    /// Change the config: the window shows the change at once; see the module doc, rule 4.
    pub fn update_config(&mut self, change: impl FnOnce(&mut Config), cx: &mut Context<Self>) {
        let state = self.config.read(cx).get().clone();
        let Some(mut next) = state.config.clone() else {
            return;
        };
        change(&mut next);
        if state.config.as_ref() == Some(&next) {
            return;
        }
        self.config.update(cx, |part, cx| {
            part.set(
                ConfigState {
                    config: Some(next.clone()),
                    ..state
                },
                cx,
            );
        });
        let write = self.writes.change(next.clone());
        self.flush.changed(self.writes.local, &next);
        if let Some(write) = write {
            self.write_config(write, cx);
        }
    }

    /// [`Self::update_config`] for a change that restarts the buffer (`update(change, true)` of
    /// `Settings.svelte`: the length, the resolution, the encoder, the games): when the write
    /// of the change ends well while the recorder buffers, [`ConfigState::restarts`] is true
    /// for [`RESTART_NOTICE`] (the info bar `Buffer restarts` of Settings > Clip and Games).
    pub fn update_config_restarting(
        &mut self,
        change: impl FnOnce(&mut Config),
        cx: &mut Context<Self>,
    ) {
        let before = self.writes.local;
        self.update_config(change, cx);
        if self.writes.local != before {
            self.restart_changes.changed(self.writes.local);
        }
    }

    /// [`Self::update_config`] with the result of its write (`save` of `Settings.svelte`
    /// returns `false` on a failed write): the task gives `true` when the config with this
    /// change is on the disk, and `false` when the write failed (the window shows the config of
    /// the file then, as after [`Self::update_config`]) or no config was read yet. A change
    /// that changes nothing gives the result of the write that runs or waits. Keep or await
    /// the task; a dropped task changes nothing.
    pub fn update_config_task(
        &mut self,
        change: impl FnOnce(&mut Config),
        cx: &mut Context<Self>,
    ) -> Task<bool> {
        if self.config(cx).is_none() {
            return Task::ready(false);
        }
        self.update_config(change, cx);
        self.newest_write(cx)
    }

    /// The result of the write of the newest config that the window shows: `true` when it is
    /// on the disk, `false` when its write failed or no config was read. For a change of
    /// [`Self::update_config_restarting`]: call it right after the change.
    pub fn newest_write(&mut self, cx: &mut Context<Self>) -> Task<bool> {
        if self.writes.in_flight.is_none() {
            // No write runs: the disk has the config of the window unless its last write
            // failed (the window then keeps its own values).
            return Task::ready(self.config(cx).is_some() && !self.config_not_saved(cx));
        }
        let (sender, receiver) = oneshot();
        self.write_waiters.push((self.writes.local, sender));
        cx.spawn(async move |_, _| receiver.await.unwrap_or(false))
    }

    /// A write stored a change that restarts the buffer: show `Buffer restarts` for
    /// [`RESTART_NOTICE`] from now while the recorder buffers (a newer one starts the time
    /// again).
    fn restart_written(&mut self, cx: &mut Context<Self>) {
        let buffering = matches!(
            self.status(cx),
            Some(Some(status)) if status.state == RecorderState::Buffering
        );
        if !buffering {
            return;
        }
        self.set_restarts(true, cx);
        self.restart_notice = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(RESTART_NOTICE).await;
            this.update(cx, |model, cx| model.set_restarts(false, cx))
                .ok();
        }));
    }

    fn set_restarts(&mut self, restarts: bool, cx: &mut Context<Self>) {
        let mut next = self.config.read(cx).get().clone();
        next.restarts = restarts;
        self.config.update(cx, |part, cx| part.set(next, cx));
    }

    /// The newest config and the writes, for the end of the app: the shell writes the newest
    /// config before `AppState::shutdown` ([`ConfigFlush::flush`]).
    pub fn config_flush(&self) -> Arc<ConfigFlush> {
        Arc::clone(&self.flush)
    }

    fn write_config(&mut self, (generation, config): (u64, Config), cx: &mut Context<Self>) {
        let flush = Arc::clone(&self.flush);
        let task = self.call(cx, move |app| {
            match flush.write_with(generation, &config, |config| app.write_config(config)) {
                Ok(written) => Ok(written),
                Err(error) => Err((error, app.read_config().ok().map(Box::new))),
            }
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |model, cx| model.config_written(generation, result, cx))
                .ok();
        })
        .detach();
    }

    fn config_written(
        &mut self,
        generation: u64,
        result: Result<Config, (String, Option<Box<Config>>)>,
        cx: &mut Context<Self>,
    ) {
        let (newest, next) = self.writes.ended(generation);
        let wrote = result.is_ok();
        let mut state = self.config.read(cx).get().clone();
        match result {
            Ok(written) => {
                state.not_saved = false;
                if newest {
                    state.config = Some(written);
                }
            }
            Err((error, current)) => {
                tracing::warn!("cannot write the config: {error}");
                state.not_saved = true;
                if newest && let Some(current) = current {
                    // The window takes the config of the file back, and so does a close.
                    state.config = Some(*current);
                    self.flush.taken_back(generation);
                }
            }
        }
        self.config.update(cx, |part, cx| part.set(state, cx));
        // The tasks of `update_config_task`: a good write stores each change up to its
        // generation; a failed write with a newer write after it leaves them to that write.
        if wrote || next.is_none() {
            let (ended, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut self.write_waiters)
                .into_iter()
                .partition(|(waits_for, _)| *waits_for <= generation);
            self.write_waiters = waiting;
            for (_, sender) in ended {
                sender.send(wrote);
            }
        }
        if !self.config_not_saved(cx) {
            if self.restart_changes.written(generation) {
                self.restart_written(cx);
            }
        } else if next.is_none() {
            self.restart_changes.taken_back();
        }
        if let Some(next) = next {
            self.write_config(next, cx);
        } else if std::mem::take(&mut self.reload_waiting) {
            self.read_config_now(cx);
        }
    }

    /// Read the config file again (`loadConfig` of the Svelte app), after a backend call that
    /// writes the config itself: `Remove` of the speech model, the end of the first run, the
    /// rows of Settings > App. The read waits behind a write in flight. A local change after
    /// the call wins over the read, so a value never jumps back; the next
    /// [`Self::update_config`] starts from the config that the read gave.
    pub fn reload_config(&mut self, cx: &mut Context<Self>) {
        if self.writes.in_flight.is_some() {
            self.reload_waiting = true;
            return;
        }
        self.read_config_now(cx);
    }

    /// Read the config file now. The reply shows when no local change came after the read.
    fn read_config_now(&mut self, cx: &mut Context<Self>) {
        let generation = self.writes.local;
        let task = self.call(cx, |app| app.read_config());
        cx.spawn(async move |this, cx| {
            let config = task.await;
            this.update(cx, |model, cx| model.config_read(generation, config, cx))
                .ok();
        })
        .detach();
    }

    fn config_read(&mut self, generation: u64, config: AppResult<Config>, cx: &mut Context<Self>) {
        match config {
            Ok(config) => {
                if self.writes.local != generation || self.writes.in_flight.is_some() {
                    return;
                }
                // The file is the newest state: a close writes no older change.
                self.flush.taken_back(generation);
                let state = self.config.read(cx).get().clone();
                self.config.update(cx, |part, cx| {
                    part.set(
                        ConfigState {
                            config: Some(config),
                            ..state
                        },
                        cx,
                    );
                });
            }
            Err(error) => self.fail(&error, cx),
        }
    }

    /// The screen that added the export job `id` shows its end itself (the Fit of the Library,
    /// Quick cut, a Copy of the editor): the model shows no snackbar for it (`claimJob`).
    pub fn claim_job(&mut self, id: u64) {
        self.claimed.insert(id);
    }

    /// The editor shows the clip `path` (`None`: the user left it). The snackbar
    /// `Subtitles ready` shows only for a clip that the editor does not show.
    pub fn set_editor_clip(&mut self, path: Option<PathBuf>) {
        self.editor_clip = path;
    }

    /// The stores of the edits of the editor, for the end of the app: the shell writes each
    /// change that no store wrote ([`EditsFlush::flush`]).
    pub fn edits_flush(&self) -> Arc<EditsFlush> {
        Arc::clone(&self.edits_flush)
    }

    /// Show the snackbar of a failed call: `Not running` or `Failed`, with a cross.
    pub fn fail(&mut self, error: &str, cx: &mut Context<Self>) {
        tracing::warn!("{error}");
        self.show_snack(Snack::new(Some(IconName::Cross), failure_text(error)), cx);
    }

    /// Show `snack` for 4 s (8 s with Undo). It replaces the open one.
    pub fn show_snack(&mut self, snack: Snack, cx: &mut Context<Self>) {
        let life = theme::snackbar_life(snack.undo);
        let id = self.snack.read(cx).get().id + 1;
        self.snack.update(cx, |part, cx| {
            part.set(
                SnackState {
                    snack: Some(snack),
                    id,
                },
                cx,
            );
        });
        self.start_snack_timer(id, life, cx);
    }

    /// Close the snackbar.
    pub fn close_snack(&mut self, cx: &mut Context<Self>) {
        let id = self.snack.read(cx).get().id;
        self.snack_timer = None;
        self.snack_deadline = None;
        self.snack_left = None;
        self.snack
            .update(cx, |part, cx| part.set(SnackState { snack: None, id }, cx));
    }

    /// Stop the timer of the snackbar while the pointer or the focus is on it.
    pub fn pause_snack(&mut self) {
        if let Some(deadline) = self.snack_deadline.take() {
            self.snack_left = Some(deadline.saturating_duration_since(Instant::now()));
            self.snack_timer = None;
        }
    }

    /// Start the timer of the snackbar again with the time that was left.
    pub fn resume_snack(&mut self, cx: &mut Context<Self>) {
        if let Some(left) = self.snack_left.take() {
            let state = self.snack.read(cx).get();
            if state.snack.is_some() {
                let id = state.id;
                self.start_snack_timer(id, left, cx);
            }
        }
    }

    fn start_snack_timer(&mut self, id: u64, life: Duration, cx: &mut Context<Self>) {
        self.snack_deadline = Some(Instant::now() + life);
        self.snack_left = None;
        self.snack_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(life).await;
            this.update(cx, |model, cx| {
                if model.snack.read(cx).get().id == id {
                    model.close_snack(cx);
                }
            })
            .ok();
        }));
    }

    /// Open or close the Keys list. An open Keys list closes the queue.
    pub fn toggle_keys(&mut self, cx: &mut Context<Self>) {
        let popups = self.popups(cx);
        let keys = !popups.keys;
        self.set_popups(
            Popups {
                keys,
                queue: popups.queue && !keys,
            },
            cx,
        );
    }

    /// Open or close the list of the export queue. An open queue closes the Keys list.
    pub fn toggle_queue(&mut self, cx: &mut Context<Self>) {
        let popups = self.popups(cx);
        let queue = !popups.queue;
        self.set_popups(
            Popups {
                keys: popups.keys && !queue,
                queue,
            },
            cx,
        );
    }

    /// Close the Keys list and the queue (a change of the screen).
    pub fn close_popups(&mut self, cx: &mut Context<Self>) {
        self.set_popups(Popups::default(), cx);
    }

    fn set_popups(&mut self, popups: Popups, cx: &mut Context<Self>) {
        self.popups.update(cx, |part, cx| part.set(popups, cx));
    }

    /// Take one event of the app: the status, the queue; then send it to the subscribers.
    pub fn handle_event(&mut self, event: AppEvent, cx: &mut Context<Self>) {
        if let AppEvent::Ui(ui) = &event {
            match ui {
                UiEvent::Status { status } => {
                    let seq = self.next_status_seq();
                    self.take_status(seq, status.clone(), cx);
                }
                UiEvent::Exports { jobs } => self.take_jobs(jobs.clone(), cx),
                UiEvent::UpdateProgress {
                    done_bytes,
                    total_bytes,
                } => {
                    // Only the download of `Install` shows its progress (`app.svelte.ts`).
                    let mut next = self.update.read(cx).get().clone();
                    if next.download.is_some() {
                        next.download = Some(DownloadState {
                            done_bytes: *done_bytes,
                            total_bytes: *total_bytes,
                        });
                        self.update.update(cx, |part, cx| part.set(next, cx));
                    }
                }
                UiEvent::SubtitleModel { model } => {
                    self.model_events[ModelKind::Speech as usize] += 1;
                    let next = ModelsState {
                        speech: Some(*model),
                        ..self.models(cx)
                    };
                    self.models.update(cx, |part, cx| part.set(next, cx));
                }
                UiEvent::VoiceModel { model } => {
                    self.model_events[ModelKind::Voice as usize] += 1;
                    let next = ModelsState {
                        voice: Some(*model),
                        ..self.models(cx)
                    };
                    self.models.update(cx, |part, cx| part.set(next, cx));
                }
                UiEvent::PcCheck { check } => {
                    let check = check.clone();
                    self.set_pc(
                        |pc| {
                            pc.read = true;
                            pc.check = Some(check);
                        },
                        cx,
                    );
                }
                _ => {}
            }
        }
        cx.emit(event);
    }

    /// A new list of the queue (`takeJobs`): the names of new clips, and the snackbar of each
    /// job that just ended.
    fn take_jobs(&mut self, jobs: Vec<QueuedExport>, cx: &mut Context<Self>) {
        if self.names.read(cx).get().misses(&jobs) {
            self.read_names(cx);
        }
        let ended: Vec<QueuedExport> = {
            let before = self.jobs(cx);
            jobs.iter()
                .filter(|job| {
                    let was = before.iter().find(|old| old.id == job.id);
                    was.is_some_and(|old| {
                        matches!(old.state, ExportState::Queued | ExportState::Running { .. })
                    }) && matches!(
                        job.state,
                        ExportState::Done { .. }
                            | ExportState::Transcribed { .. }
                            | ExportState::Failed { .. }
                    )
                })
                .cloned()
                .collect()
        };
        self.jobs.update(cx, |part, cx| part.set(jobs, cx));
        for job in &ended {
            self.snack_for_end(job, cx);
        }
    }

    /// The snackbar of a job that ended while the queue list is closed (`snackForEnd`,
    /// spec sections 15.8 and 16.9): the result of a done job, `Subtitles ready`, or the title
    /// of the error with `Retry`. A job that a screen claimed ([`Self::claim_job`]) shows none.
    fn snack_for_end(&mut self, job: &QueuedExport, cx: &mut Context<Self>) {
        if self.popups(cx).queue || self.claimed.contains(&job.id) {
            return;
        }
        let name = self.names.read(cx).get().job_name(&job.clip_path);
        let model = cx.entity();
        match &job.state {
            ExportState::Done { clip, copied } => {
                let snack = done_snack(job, clip, *copied, &model);
                self.show_snack(snack, cx);
            }
            ExportState::Transcribed { written, .. } => {
                // `Subtitles ready`: a job of the editor wrote its lines, and the editor does
                // not show that clip. An automatic job shows nothing (spec section 18.12).
                if job.kind != JobKind::Subtitles
                    || !*written
                    || self.editor_clip.as_ref() == Some(&job.clip_path)
                {
                    return;
                }
                let path = job.clip_path.clone();
                let mut snack = Snack::new(Some(IconName::Check), "Subtitles ready");
                snack.detail = Some(name);
                snack.action = Some(SnackAction::new(
                    "Edit",
                    Rc::new(move |window, cx| {
                        if let Some(Some(app)) = window.root::<crate::shell::AppView>() {
                            let route = crate::shell::Route::Editor { path: path.clone() };
                            app.update(cx, |app, cx| app.navigate(route, window, cx));
                        }
                    }),
                ));
                self.show_snack(snack, cx);
            }
            ExportState::Failed { error } => {
                let title = if job.kind == JobKind::Export {
                    fn8_view::format::export_failure(error).title
                } else {
                    "Subtitles failed"
                };
                let id = job.id;
                let mut snack = Snack::new(Some(IconName::Cross), title);
                snack.detail = Some(name);
                snack.action = Some(SnackAction::new(
                    "Retry",
                    Rc::new(move |_, cx| {
                        let task = model.read(cx).call(cx, move |app| app.retry_export_job(id));
                        let model = model.clone();
                        cx.spawn(async move |cx| {
                            if let Err(error) = task.await {
                                model.update(cx, |model, cx| model.fail(&error, cx));
                            }
                        })
                        .detach();
                    }),
                ));
                self.show_snack(snack, cx);
            }
            _ => {}
        }
    }

    fn next_status_seq(&mut self) -> u64 {
        self.status_seq += 1;
        self.status_seq
    }

    /// A status of request or event `seq`: a reply older than the shown status changes
    /// nothing. `Restarting` while a recorder that left with no `Exit` starts again; the poll
    /// runs only while the recorder does not run.
    fn take_status(&mut self, seq: u64, status: Option<Status>, cx: &mut Context<Self>) {
        if seq < self.status_shown {
            return;
        }
        self.status_shown = seq;
        let before = self.status.read(cx).get().clone();
        let was_running = matches!(before.status, Some(Some(_)));
        let mut restarts = before.restarts;
        if status.is_none() && was_running {
            restarts = true;
            self.restart_timer = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(RESTART_WAIT).await;
                this.update(cx, |model, cx| {
                    let mut state = model.status.read(cx).get().clone();
                    state.restarts = false;
                    model.status.update(cx, |part, cx| part.set(state, cx));
                })
                .ok();
            }));
        }
        if status.is_some() {
            restarts = false;
            self.restart_timer = None;
            self.poll = None;
        } else if self.poll.is_none() {
            self.poll = Some(cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(STATUS_POLL).await;
                    if this
                        .update(cx, |model, cx| model.refresh_status(cx))
                        .is_err()
                    {
                        return;
                    }
                }
            }));
        }
        let error = matches!(&status, Some(s) if s.state == RecorderState::Error);
        let was_error = matches!(&before.status, Some(Some(s)) if s.state == RecorderState::Error);
        let error_at = if error && !was_error {
            Some(unix_ms_now())
        } else {
            before.error_at
        };
        self.status.update(cx, |part, cx| {
            part.set(
                StatusState {
                    status: Some(status),
                    restarts,
                    error_at,
                },
                cx,
            );
        });
    }

    /// Ask the recorder for the buffer mode `mode` (a cell of the top bar). The cell moves only
    /// when the status of the reply says so. 1 request runs at a time; the newest one waits.
    /// A failure shows a snackbar and reads the status again.
    pub fn set_buffer_mode(&mut self, mode: BufferMode, cx: &mut Context<Self>) {
        if self.mode_busy {
            self.mode_waiting = Some(mode);
            return;
        }
        if matches!(self.status(cx), Some(Some(status)) if status.buffer_mode == mode) {
            return;
        }
        self.mode_busy = true;
        let seq = self.next_status_seq();
        let task = self.call(cx, move |app| app.set_buffer_mode(mode));
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |model, cx| {
                model.mode_busy = false;
                match result {
                    Ok(status) => model.take_status(seq, Some(status), cx),
                    Err(error) => {
                        model.fail(&error, cx);
                        model.refresh_status(cx);
                    }
                }
                if let Some(next) = model.mode_waiting.take() {
                    model.set_buffer_mode(next, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// Read the status now, on the background executor.
    pub fn refresh_status(&mut self, cx: &mut Context<Self>) {
        self.refresh_status_task(cx).detach();
    }

    /// Read the status now. The task ends after the model took the reply, also when the reply
    /// equals the shown status (no part tells its observers then). The reply has the order
    /// number of this call: an older reply never replaces a newer status. A dropped task
    /// reads nothing.
    pub fn refresh_status_task(&mut self, cx: &mut Context<Self>) -> Task<()> {
        let seq = self.next_status_seq();
        let task = self.call(cx, |app| app.get_status());
        cx.spawn(async move |this, cx| {
            let status = task.await.unwrap_or(None);
            this.update(cx, |model, cx| model.take_status(seq, status, cx))
                .ok();
        })
    }

    /// The first read of the status and the config.
    fn load(&mut self, cx: &mut Context<Self>) {
        self.read_config_now(cx);
        self.refresh_status(cx);
        self.read_marks(cx);
        // The models and the last PC check: the backend gives them (the mock in a quiet model).
        let shared = self.call(cx, |app| {
            (app.subtitle_model(), app.voice_model(), app.last_pc_check())
        });
        cx.spawn(async move |this, cx| {
            let (speech, voice, check) = shared.await;
            this.update(cx, |model, cx| {
                let next = ModelsState {
                    speech: Some(speech),
                    voice: Some(voice),
                };
                model.models.update(cx, |part, cx| part.set(next, cx));
                model.set_pc(
                    |pc| {
                        pc.read = true;
                        pc.check = pc.check.take().or(check);
                    },
                    cx,
                );
            })
            .ok();
        })
        .detach();
    }

    /// Read the names of the clips of the queue (`readClipNames`). 1 read at a time.
    fn read_names(&mut self, cx: &mut Context<Self>) {
        if self.names_busy {
            return;
        }
        self.names_busy = true;
        let task = self.call(cx, |app| app.list_clips(None));
        cx.spawn(async move |this, cx| {
            let clips = task.await;
            this.update(cx, |model, cx| {
                model.names_busy = false;
                // The names stay as they are on a failure: the queue shows the file name.
                if let Ok(clips) = clips {
                    let mut next = model.names.read(cx).get().clone();
                    next.names = QueueNames::of(&clips, local_offset_min());
                    model.names.update(cx, |part, cx| part.set(next, cx));
                }
            })
            .ok();
        })
        .detach();
    }

    /// Read the marks of the window from their file (the real app; a quiet model has them at
    /// once).
    fn read_marks(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.marks.path.clone() else {
            return;
        };
        let task = cx.background_spawn(async move { std::fs::read_to_string(path) });
        cx.spawn(async move |this, cx| {
            let text = task.await.unwrap_or_default();
            this.update(cx, |model, _| model.marks.loaded(&text)).ok();
        })
        .detach();
    }
}

/// The info bar `Buffer restarts` shows this long (`RESTART_NOTICE_MS` of `Settings.svelte`).
pub const RESTART_NOTICE: Duration = Duration::from_secs(4);

/// The time now in ms since 1970 (UTC).
fn unix_ms_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as i64)
}

/// The time now in ms since 1970 (UTC) and the offset of the local time from UTC in minutes:
/// what a screen gives to `fn8_view::format` to show a time or a day. A screen may not name
/// `fn8_ui::pc_facts`.
pub fn local_now() -> (i64, i32) {
    (unix_ms_now(), local_offset_min())
}

/// The marks of the window that outlive the app ([`AppModel::first_time`]).
#[derive(Debug, Default)]
pub struct UiMarks {
    /// The file of the real app; `None` in a quiet model (memory only).
    path: Option<PathBuf>,
    /// The file was read (a quiet model: at once).
    ready: bool,
    marks: std::collections::BTreeSet<String>,
    /// The count of the writes of the file that [`Self::set`] made.
    writes: u64,
    /// The newest write that reached the file: an older write that runs after it writes
    /// nothing ([`MarksWrite::run`]).
    written: Arc<Mutex<u64>>,
}

/// 1 write of the whole file of the marks ([`UiMarks::set`]), on the background executor.
#[derive(Debug)]
pub(crate) struct MarksWrite {
    path: PathBuf,
    text: String,
    number: u64,
    written: Arc<Mutex<u64>>,
}

impl MarksWrite {
    /// Write the file, unless a newer write reached it already: 2 marks close together end in
    /// 1 file with both, whatever the order of their writes.
    pub(crate) fn run(self) {
        let mut written = lock(&self.written);
        if *written >= self.number {
            return;
        }
        let result = self
            .path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&self.path, &self.text));
        match result {
            Ok(()) => *written = self.number,
            Err(error) => tracing::warn!("cannot write the marks of the window: {error}"),
        }
    }
}

impl UiMarks {
    /// The file of the marks in the data folder of fn8 (`%LOCALAPPDATA%\fn8`): 1 mark on each
    /// line.
    pub const FILE: &str = "ui-marks.txt";

    fn new(startup: Startup) -> Self {
        let path = (startup == Startup::Real)
            .then(|| std::env::var_os("LOCALAPPDATA"))
            .flatten()
            .map(|data| PathBuf::from(data).join("fn8").join(Self::FILE));
        Self {
            ready: path.is_none(),
            path,
            ..Self::default()
        }
    }

    /// The text of the file arrived.
    fn loaded(&mut self, text: &str) {
        self.marks.extend(
            text.lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .map(str::to_owned),
        );
        self.ready = true;
    }

    /// Set `mark`: `None` when it was set already or the file was not read yet, else the
    /// write of the whole file (`None` inside: memory only).
    fn set(&mut self, mark: &str) -> Option<Option<MarksWrite>> {
        if !self.ready || !self.marks.insert(mark.to_owned()) {
            return None;
        }
        let text: String = self.marks.iter().map(|mark| format!("{mark}\n")).collect();
        Some(self.path.clone().map(|path| {
            self.writes += 1;
            MarksWrite {
                path,
                text,
                number: self.writes,
                written: Arc::clone(&self.written),
            }
        }))
    }
}

/// One wake of the timer of the automatic update checks at `now_ms` (ms since the checks
/// started): the check to run when its time came, and the ms to sleep until the next one
/// (`None`: the checker stopped). A wake before the time of the checker runs nothing and
/// sleeps the rest, so a timer that wakes early skips no hour.
fn update_step(checker: &mut UpdateChecker, now_ms: u64) -> (Option<CheckTrigger>, Option<u64>) {
    let trigger = checker.tick(now_ms);
    let wait = checker
        .next_check_at_ms()
        .map(|at| at.saturating_sub(now_ms).max(1));
    (trigger, wait)
}

/// The offset of the local time from UTC in minutes: for the time of a clip name, and for a
/// screen that shows the local time of a stored time ([`local_now`] gives it with the time now).
pub fn local_offset_min() -> i32 {
    fn8_ui::pc_facts::now_and_offset().1
}

/// The offset of the local time from UTC in minutes that was in force at `unix_ms` (ms since
/// 1970, UTC): summer time for a date in summer, winter time for a date in winter, in the time
/// zone of the PC. A screen that shows the local time or the day of a stored time (a card of
/// the Library, `Last F8`) takes the offset of that time, as `new Date(ms)` of the Svelte app;
/// [`local_offset_min`] is the offset of now. A time that Windows cannot convert (before 1601)
/// gives the offset of now.
pub fn local_offset_min_at(unix_ms: i64) -> i32 {
    use windows::Win32::Foundation::SYSTEMTIME;
    use windows::Win32::System::Time::SystemTimeToTzSpecificLocalTime;

    let seconds = unix_ms.div_euclid(1000);
    let (days, of_day) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
    let (year, month, day) = civil_from_days(days);
    let Ok(year) = u16::try_from(year) else {
        return local_offset_min();
    };
    let utc = SYSTEMTIME {
        wYear: year,
        wMonth: month as u16,
        wDayOfWeek: 0,
        wDay: day as u16,
        wHour: (of_day / 3600) as u16,
        wMinute: (of_day / 60 % 60) as u16,
        wSecond: (of_day % 60) as u16,
        wMilliseconds: 0,
    };
    let mut local = SYSTEMTIME::default();
    // SAFETY: both pointers are to live structures of the right type for the call; `None`
    // takes the time zone of the PC. The call only reads `utc` and fills `local`.
    if unsafe { SystemTimeToTzSpecificLocalTime(None, &utc, &mut local) }.is_err() {
        return local_offset_min();
    }
    let local_seconds = days_from_civil(
        i64::from(local.wYear),
        u32::from(local.wMonth),
        u32::from(local.wDay),
    ) * 86_400
        + i64::from(local.wHour) * 3600
        + i64::from(local.wMinute) * 60
        + i64::from(local.wSecond);
    ((local_seconds - seconds) / 60) as i32
}

/// The days since 1970-01-01 of a date of the Gregorian calendar.
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year - era * 400;
    let month = i64::from(month);
    let of_year =
        (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + i64::from(day) - 1;
    let of_cycle = of_era * 365 + of_era / 4 - of_era / 100 + of_year;
    era * 146_097 + of_cycle - 719_468
}

/// The date of the Gregorian calendar of the day `days` since 1970-01-01.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let of_era = z - era * 146_097;
    let year_of_era = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let mp = (5 * of_year + 2) / 153;
    let day = (of_year - (153 * mp + 2) / 5 + 1) as u32;
    let month = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// The shared part of an event channel: the queue and the waker of the receiver.
#[derive(Default)]
struct Shared {
    queue: std::collections::VecDeque<AppEvent>,
    waker: Option<Waker>,
}

/// The receiver of an event channel. It lives in the task of the model, on the thread of the
/// window; when the model drops, the sink drops each later event.
struct EventReceiver(Arc<Mutex<Shared>>);

/// A sink for the app that wakes the window, and its receiver. The sink works on any thread,
/// holds only a weak reference to the queue, and holds no lock while it wakes.
fn event_channel() -> (AppSink, EventReceiver) {
    let shared = Arc::new(Mutex::new(Shared::default()));
    let sender: Weak<Mutex<Shared>> = Arc::downgrade(&shared);
    let sink: AppSink = Arc::new(move |event| {
        let Some(shared) = sender.upgrade() else {
            return;
        };
        let waker = {
            let mut shared = shared.lock().unwrap_or_else(|poison| poison.into_inner());
            shared.queue.push_back(event);
            shared.waker.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    });
    (sink, EventReceiver(shared))
}

impl EventReceiver {
    /// The next event.
    fn next(&mut self) -> Next<'_> {
        Next(self)
    }
}

/// The future of [`EventReceiver::next`].
struct Next<'a>(&'a mut EventReceiver);

impl Future for Next<'_> {
    type Output = Option<AppEvent>;

    fn poll(self: Pin<&mut Self>, cx: &mut TaskContext<'_>) -> Poll<Self::Output> {
        let mut shared = self.0.0.lock().unwrap_or_else(|poison| poison.into_inner());
        match shared.queue.pop_front() {
            Some(event) => Poll::Ready(Some(event)),
            None => {
                shared.waker = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    }
}

/// The 1 value of a [`oneshot`] channel and the waker of its receiver.
struct Slot<T> {
    value: Option<T>,
    closed: bool,
    waker: Option<Waker>,
}

/// The sending half of a [`oneshot`] channel. A drop with no send ends the receiver with
/// `None`.
struct OneshotSender<T>(Arc<Mutex<Slot<T>>>);

/// The receiving half of a [`oneshot`] channel: a future of the value (`None`: the sender
/// dropped with no value).
struct OneshotReceiver<T>(Arc<Mutex<Slot<T>>>);

/// A channel for 1 value: a task waits for an answer that the model gives later (a write of
/// the config, the end of a held key test).
fn oneshot<T>() -> (OneshotSender<T>, OneshotReceiver<T>) {
    let slot = Arc::new(Mutex::new(Slot {
        value: None,
        closed: false,
        waker: None,
    }));
    (OneshotSender(Arc::clone(&slot)), OneshotReceiver(slot))
}

impl<T> OneshotSender<T> {
    /// Give the receiver `value`.
    fn send(self, value: T) {
        lock(&self.0).value = Some(value);
    }
}

impl<T> Drop for OneshotSender<T> {
    fn drop(&mut self) {
        let waker = {
            let mut slot = lock(&self.0);
            slot.closed = true;
            slot.waker.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    }
}

impl<T> Future for OneshotReceiver<T> {
    type Output = Option<T>;

    fn poll(self: Pin<&mut Self>, cx: &mut TaskContext<'_>) -> Poll<Self::Output> {
        let mut slot = lock(&self.0);
        if let Some(value) = slot.value.take() {
            return Poll::Ready(Some(value));
        }
        if slot.closed {
            return Poll::Ready(None);
        }
        slot.waker = Some(cx.waker().clone());
        Poll::Pending
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fn8_ui::Backend as _;

    fn config(cursor: bool, desktop: bool, fps: u32) -> Config {
        let mut config = Config::default();
        config.capture.cursor = cursor;
        config.capture.desktop = desktop;
        config.capture.max_fps = fps;
        config
    }

    #[test]
    fn a_reply_of_an_older_write_is_not_the_newest_state() {
        let mut writes = ConfigWrites::default();
        let a = writes.change(config(false, true, 60)).expect("A starts");
        assert!(writes.change(config(false, false, 60)).is_none(), "B waits");
        let (newest, next) = writes.ended(a.0);
        assert!(!newest, "the reply of A is older than B");
        let b = next.expect("B starts after A");
        assert!(writes.change(config(true, false, 60)).is_none(), "C waits");
        let (newest, next) = writes.ended(b.0);
        assert!(!newest);
        let c = next.expect("C starts after B");
        assert!(writes.ended(c.0).0, "the reply of C is the newest state");
        assert_eq!(writes.started, 3);
    }

    #[test]
    fn the_newest_change_replaces_the_one_that_waits() {
        let mut writes = ConfigWrites::default();
        let first = writes.change(config(true, true, 41)).expect("starts");
        for fps in 42..=80 {
            assert!(writes.change(config(true, true, fps)).is_none());
        }
        let (_, next) = writes.ended(first.0);
        let (_, config) = next.expect("the newest change");
        assert_eq!(config.capture.max_fps, 80);
        assert_eq!(writes.started, 2);
    }

    #[test]
    fn failure_texts() {
        assert_eq!(failure_text(NOT_RUNNING), "Not running");
        assert_eq!(failure_text("disk full"), "Failed");
    }

    #[test]
    fn the_sink_keeps_no_strong_reference_to_the_queue() {
        let (sink, receiver) = event_channel();
        let queue = Arc::downgrade(&receiver.0);
        sink(AppEvent::HideWindow);
        assert_eq!(receiver.0.lock().expect("the queue").queue.len(), 1);
        drop(receiver);
        assert!(
            queue.upgrade().is_none(),
            "the sink keeps the queue alive after the model ended"
        );
        // An event after the end is dropped.
        sink(AppEvent::HideWindow);
    }

    #[test]
    fn a_change_on_the_thread_of_the_window_never_waits_for_a_slow_write() {
        use std::sync::mpsc::channel;
        let flush = Arc::new(ConfigFlush::default());
        flush.changed(1, &config(false, true, 60));
        let (started, wait_started) = channel();
        let (release, wait_release) = channel::<()>();
        let writer = {
            let flush = Arc::clone(&flush);
            std::thread::spawn(move || {
                flush.write_with(1, &config(false, true, 60), |written| {
                    started.send(()).expect("the test waits");
                    // A slow disk: the write ends when the test says so.
                    wait_release.recv().ok();
                    Ok(written.clone())
                })
            })
        };
        wait_started.recv().expect("the write started");
        // The window changes the config while the write is in flight.
        let (done, wait_done) = channel();
        {
            let flush = Arc::clone(&flush);
            std::thread::spawn(move || {
                flush.changed(2, &config(true, true, 30));
                done.send(()).ok();
            });
        }
        assert!(
            wait_done.recv_timeout(Duration::from_secs(2)).is_ok(),
            "the change of the window waited for the write in flight"
        );
        release.send(()).expect("the writer waits");
        writer.join().expect("the writer").expect("the write");
        // The close writes the newest change after the slow write.
        let mut written = Vec::new();
        assert!(flush.flush_with(|config| {
            written.push(config.capture.max_fps);
            Ok(config.clone())
        }));
        assert_eq!(written, vec![30]);
    }

    #[test]
    fn a_close_writes_no_change_that_the_window_took_back() {
        let flush = ConfigFlush::default();
        flush.changed(1, &config(true, true, 60));
        let failed = flush.write_with(1, &config(true, true, 60), |_| Err("locked".to_owned()));
        assert!(failed.is_err());
        // The window shows the config of the file again.
        flush.taken_back(1);
        let mut written = Vec::new();
        let mut write = |config: &Config| {
            written.push(config.capture.max_fps);
            Ok(config.clone())
        };
        assert!(
            !flush.flush_with(&mut write),
            "the failed change is not written"
        );
        // A newer change after the failure is written.
        flush.changed(2, &config(true, true, 30));
        flush.taken_back(1);
        assert!(flush.flush_with(&mut write));
        assert_eq!(written, vec![30]);
    }

    #[test]
    fn an_early_wake_of_the_update_timer_skips_no_hour() {
        const HOUR: u64 = fn8_view::update_check::UPDATE_CHECK_MS;
        let mut checker = UpdateChecker::new();
        assert!(checker.start(0).is_some(), "the check at the start");
        checker.finish(Ok(None));
        // The timer wakes 1 ms early: no check, and it sleeps the rest.
        let (trigger, wait) = update_step(&mut checker, HOUR - 1);
        assert!(trigger.is_none());
        assert_eq!(wait, Some(1));
        let (trigger, wait) = update_step(&mut checker, HOUR);
        assert!(trigger.is_some(), "the check of the hour runs");
        assert_eq!(wait, Some(HOUR));
        checker.finish(Ok(None));
        // A manual check half an hour later moves the next automatic one.
        assert!(checker.check_now(HOUR + HOUR / 2).is_some());
        checker.finish(Ok(None));
        let (trigger, wait) = update_step(&mut checker, 2 * HOUR);
        assert!(trigger.is_none(), "no check at the old time");
        assert_eq!(wait, Some(HOUR / 2));
    }

    /// A quiet model of the mock in a test.
    fn quiet(cx: &mut gpui::TestAppContext) -> (Arc<MockBackend>, Entity<AppModel>) {
        let mock = Arc::new(MockBackend::new());
        let app = quiet_app(Arc::clone(&mock));
        let model = cx.new(|cx| AppModel::new(app, Startup::Quiet, cx));
        cx.run_until_parked();
        (mock, model)
    }

    fn update_info() -> fn8_ui::UpdateInfo {
        fn8_ui::UpdateInfo {
            version: "0.2.0".to_owned(),
            sha: "abc".to_owned(),
            built_at: "2026-12-19".to_owned(),
            notes: Vec::new(),
            package: None,
        }
    }

    #[gpui::test]
    fn an_install_shows_its_download_at_once_and_a_cancel_is_no_failure(
        cx: &mut gpui::TestAppContext,
    ) {
        let (_, model) = quiet(cx);
        // A found update.
        model.update(cx, |model, cx| {
            model.checker.start(0);
            model.checker.finish(Ok(Some(update_info())));
            model.show_update(cx);
        });
        model.update(cx, |model, cx| {
            let task = cx.background_spawn(async { Err("cancelled".to_owned()) });
            model.install_started(true, task, cx);
            assert_eq!(
                model.update(cx).download,
                Some(DownloadState::default()),
                "the download state exists at once"
            );
            assert!(model.update(cx).installing, "Install is off at once");
            // A second Install while one runs does nothing: no snackbar of the gate.
            model.install(true, cx);
            assert!(model.snack(cx).is_none(), "a second install ran");
            // A check during the download finds nothing: the found update stays.
            model.checker.start(1);
            model.checker.finish(Ok(None));
            model.show_update(cx);
            assert_eq!(model.update(cx).found, Some(update_info()));
            // The user cancels (the gate of the quiet model blocks the real call).
            model.cancel_requested = true;
        });
        cx.run_until_parked();
        model.read_with(cx, |model, cx| {
            assert_eq!(model.update(cx).download, None);
            assert!(!model.update(cx).installing, "Install is on again");
            assert!(model.snack(cx).is_none(), "a cancel shows no Failed");
        });
        // A failed install of a local package (no download) shows `Update failed`
        // (`UpdateBar.svelte` line 22), and Install is on again.
        model.update(cx, |model, cx| {
            let task = cx.background_spawn(async { Err("the package is damaged".to_owned()) });
            model.install_started(false, task, cx);
            assert!(model.update(cx).installing);
            assert_eq!(
                model.update(cx).download,
                None,
                "a local package downloads nothing"
            );
        });
        cx.run_until_parked();
        model.read_with(cx, |model, cx| {
            assert!(!model.update(cx).installing, "Install is on again");
            assert_eq!(
                model
                    .snack(cx)
                    .map(|snack| snack.text.to_string())
                    .as_deref(),
                Some("Update failed")
            );
        });
        // A good start of the updater keeps `Install` off until the app exits
        // (`UpdateBar.svelte` line 18).
        model.update(cx, |model, cx| {
            let task = cx.background_spawn(async { Ok(()) });
            model.install_started(true, task, cx);
        });
        cx.run_until_parked();
        model.read_with(cx, |model, cx| {
            assert!(
                model.update(cx).installing,
                "Install stays off after a good start"
            );
            assert_eq!(model.update(cx).download, None);
        });
    }

    /// WP-GP18 item 3.3: an ask of the mic meter writes the newest config first, so the meter
    /// opens the microphone that the window shows, also while the write of that change waits.
    #[gpui::test]
    fn the_mic_meter_opens_the_microphone_of_the_newest_config(cx: &mut gpui::TestAppContext) {
        let asked: Arc<Mutex<Vec<Option<String>>>> = Arc::default();
        let record = Arc::clone(&asked);
        let mock = Arc::new(MockBackend::new());
        let app = AppState::with_mic(Arc::clone(&mock) as _, None, move |_| {
            MicWatch::new(Box::new(move |wanted, _| {
                lock(&record).push(wanted.device);
                Err("no microphone in a test".to_owned())
            }))
        });
        let model = cx.new(|cx| AppModel::new(app, Startup::Quiet, cx));
        cx.run_until_parked();
        // The new microphone is the newest change, and no write stored it yet: the change
        // waits behind a write in flight in the app (here: the flush knows it, the file not).
        let newer = model.read_with(cx, |model, cx| {
            let mut config = model.config(cx).cloned().expect("the config");
            config.audio.microphone = true;
            config.audio.microphone_device = Some("Mic B".to_owned());
            config
        });
        model.update(cx, |model, _| model.flush.changed(1, &newer));
        let task = model.read_with(cx, |model, cx| model.watch_mic(true, cx));
        cx.run_until_parked();
        drop(task);
        assert_eq!(
            lock(&asked).last().cloned(),
            Some(Some("Mic B".to_owned())),
            "the meter opened the microphone of an older config"
        );
        assert_eq!(
            mock.read_config().expect("config").audio.microphone_device,
            Some("Mic B".to_owned())
        );
    }

    /// WP-GP18 item 8: the offset of a time of winter and of summer. In a zone with summer time
    /// they differ by its bias; in each zone the offset of now is that of `local_now`.
    #[test]
    fn the_offset_of_a_stored_time_is_the_offset_of_its_date() {
        use windows::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
        // 2026-01-15 12:00 UTC and 2026-07-15 12:00 UTC.
        let january = 1_768_478_400_000;
        let july = 1_784_116_800_000;
        assert_eq!(
            days_from_civil(2026, 1, 15) * 86_400_000 + 43_200_000,
            january
        );
        assert_eq!(civil_from_days(days_from_civil(2026, 7, 15)), (2026, 7, 15));
        let winter = local_offset_min_at(january);
        let summer = local_offset_min_at(july);
        assert_eq!(
            local_offset_min_at(january),
            winter,
            "the same time, the same offset"
        );
        let mut zone = TIME_ZONE_INFORMATION::default();
        // SAFETY: the call fills `zone`, a live structure of the right type.
        unsafe { GetTimeZoneInformation(&mut zone) };
        let summer_time = zone.DaylightDate.wMonth != 0 && zone.DaylightBias != 0;
        if summer_time {
            // The north has summer time in July, the south in January.
            assert_eq!(
                (summer - winter).abs(),
                -zone.DaylightBias,
                "winter {winter}, summer {summer}"
            );
        } else {
            assert_eq!(summer, winter, "a zone with no summer time");
        }
        let (now, offset) = local_now();
        assert_eq!(local_offset_min_at(now), offset);
    }

    #[gpui::test]
    fn buffer_restarts_shows_after_a_written_change_while_the_recorder_buffers(
        cx: &mut gpui::TestAppContext,
    ) {
        // The sample status of the mock buffers.
        let (_, model) = quiet(cx);
        let restarts = |model: &Entity<AppModel>, cx: &mut gpui::TestAppContext| {
            model.read_with(cx, |model, cx| model.config.read(cx).get().restarts)
        };
        // A change that does not restart the buffer shows nothing.
        model.update(cx, |model, cx| {
            model.update_config(|c| c.capture.cursor = !c.capture.cursor, cx)
        });
        cx.run_until_parked();
        assert!(!restarts(&model, cx));
        model.update(cx, |model, cx| {
            model.update_config_restarting(|c| c.clip.seconds = 60, cx);
            assert!(
                !model.config.read(cx).get().restarts,
                "only after the write"
            );
        });
        cx.run_until_parked();
        assert!(restarts(&model, cx), "Buffer restarts after the write");
        cx.executor().advance_clock(RESTART_NOTICE);
        cx.run_until_parked();
        assert!(!restarts(&model, cx), "it ends after 4 s");
    }

    #[gpui::test]
    fn a_mark_of_the_window_is_new_once(cx: &mut gpui::TestAppContext) {
        let (_, model) = quiet(cx);
        model.update(cx, |model, cx| {
            assert!(model.first_time("highlights.introduced", cx));
            assert!(!model.first_time("highlights.introduced", cx));
            assert!(model.first_time("another.mark", cx));
        });
    }

    #[test]
    fn the_marks_of_the_real_app_come_from_their_file() {
        let mut marks = UiMarks {
            path: Some(PathBuf::from("ui-marks.txt")),
            ..UiMarks::default()
        };
        assert!(marks.set("a").is_none(), "nothing before the read");
        marks.loaded("highlights.introduced\r\n\n");
        assert!(
            marks.set("highlights.introduced").is_none(),
            "set in the file"
        );
        let write = marks.set("b").expect("a new mark").expect("a file");
        assert_eq!(write.text, "b\nhighlights.introduced\n");
    }

    #[test]
    fn two_marks_close_together_end_in_1_file_with_both() {
        let folder = std::env::temp_dir().join(format!("fn8-app-marks-{}", std::process::id()));
        std::fs::remove_dir_all(&folder).ok();
        let file = folder.join(UiMarks::FILE);
        let mut marks = UiMarks {
            path: Some(file.clone()),
            ..UiMarks::default()
        };
        marks.loaded("");
        let first = marks.set("a").expect("a new mark").expect("a file");
        let second = marks.set("b").expect("a new mark").expect("a file");
        // The 2 writes run on the background executor in any order: the second one first.
        second.run();
        first.run();
        let text = std::fs::read_to_string(&file).expect("the file");
        std::fs::remove_dir_all(&folder).ok();
        assert_eq!(text, "a\nb\n", "the older write replaced the newer one");
    }

    #[test]
    fn buffer_restarts_follows_the_newest_change_that_restarts_the_buffer() {
        let mut changes = RestartChanges::default();
        // A (1) restarts the buffer, B (2) too while A writes. A fails and B is written after
        // it: the write of B has both, so it shows the notice.
        changes.changed(1);
        changes.changed(2);
        assert!(
            changes.written(2),
            "B shows Buffer restarts after a failed A"
        );
        assert_eq!(changes, RestartChanges::default());
        // A (3) is written, then B (4): each write shows the notice again, so its 4 s start
        // after the newest change.
        changes.changed(3);
        changes.changed(4);
        assert!(changes.written(3), "A");
        assert!(changes.written(4), "B starts the notice again");
        assert!(
            !changes.written(5),
            "a change that does not restart the buffer"
        );
        // A change that the window took back shows nothing.
        changes.changed(6);
        changes.taken_back();
        assert!(!changes.written(6));
    }

    #[test]
    fn a_close_waits_for_the_write_in_flight() {
        use std::sync::mpsc::channel;
        let flush = Arc::new(ConfigFlush::default());
        let order: Arc<Mutex<Vec<&'static str>>> = Arc::default();
        flush.changed(1, &config(true, true, 60));
        flush.changed(2, &config(true, true, 30));
        let (in_flight, flight) = channel::<()>();
        let (release, released) = channel::<()>();
        let writer = {
            let (flush, order) = (Arc::clone(&flush), Arc::clone(&order));
            std::thread::spawn(move || {
                flush.write_with(1, &config(true, true, 60), |written| {
                    in_flight.send(()).ok();
                    released.recv().ok();
                    lock(&order).push("A");
                    Ok(written.clone())
                })
            })
        };
        flight.recv().expect("the write of A runs");
        // The window closes while A writes: the close waits for A, then writes B.
        let (closed, close) = channel::<()>();
        let closer = {
            let (flush, order) = (Arc::clone(&flush), Arc::clone(&order));
            std::thread::spawn(move || {
                let wrote = flush.flush_with(|written| {
                    lock(&order).push("B");
                    Ok(written.clone())
                });
                closed.send(()).ok();
                wrote
            })
        };
        assert!(
            close.recv_timeout(Duration::from_millis(300)).is_err(),
            "the close did not wait for the write in flight"
        );
        release.send(()).expect("A ends");
        writer.join().expect("the writer").expect("A is written");
        assert!(closer.join().expect("the close"), "the close wrote B");
        assert_eq!(*lock(&order), vec!["A", "B"]);
    }

    #[gpui::test]
    fn the_drag_runs_in_no_update_between_2_short_ones(cx: &mut gpui::TestAppContext) {
        let (mock, model) = quiet(cx);
        let clip = mock
            .list_clips(&fn8_ui::ClipFilter::default())
            .expect("the mock clips")
            .remove(0)
            .meta
            .path;
        let steps: Rc<std::cell::RefCell<Vec<String>>> = Rc::default();
        let seen = Rc::clone(&steps);
        let mut probe = cx.to_async();
        let probe_model = model.clone();
        let window = cx.add_empty_window();
        window.update(|window, cx| {
            model.update(cx, |model, cx| {
                model.drag_with(vec![clip.clone()], window, cx, move |owner, files| {
                    // A task of the window that runs inside the drag loop can update an
                    // entity: no update holds the app (this panics inside an update).
                    probe_model.update(&mut probe, |_, _| ());
                    seen.borrow_mut()
                        .push(format!("drag {owner} {}", files.len()));
                    Err("no drop target".to_owned())
                });
            });
        });
        window.run_until_parked();
        // The real drag (`fn8_ui::drag::drag_files`) is not run in a test.
        assert_eq!(*steps.borrow(), vec!["drag 0 1".to_owned()]);
        assert_eq!(mock.audit_log().dragged_paths, vec![clip]);
        model.read_with(window, |model, cx| {
            assert_eq!(
                model
                    .snack(cx)
                    .map(|snack| snack.text.to_string())
                    .as_deref(),
                Some("Failed"),
                "the result shows in a second update"
            );
        });
    }

    #[test]
    fn a_quiet_app_takes_only_the_mock_that_sends_no_event() {
        // The mock drops the sink of `Backend::subscribe`: no status with a new game reaches
        // the rule of `fn8_ui::AppState::on_event` that starts a PC check of the real PC.
        let source = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../fn8-ui/src/backend.rs"),
        )
        .expect("the source of the mock");
        let mock = source
            .split("impl Backend for MockBackend {")
            .nth(1)
            .expect("the impl of the mock");
        let mock = &mock[..mock.find("\n}").unwrap_or(mock.len())];
        assert!(
            !mock.contains("fn subscribe("),
            "the mock sends events: a quiet app can start a real PC check"
        );
    }
}
