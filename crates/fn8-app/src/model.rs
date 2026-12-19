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
//!    [`AppModel::window_focused`], [`AppModel::window_minimized`]).
//! 4. Change the config with [`AppModel::update_config`]: the window shows the change at once.
//!    1 write runs at a time; the newest config replaces the one that waits; a reply changes
//!    the shown config only when no newer local change exists. A failed write sets
//!    [`ConfigState::not_saved`].
//! 5. Show an error with [`AppModel::fail`] (the snackbar `Failed` or `Not running`), and any
//!    other short message with [`AppModel::show_snack`].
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
pub use shared::{ModelsState, PcState, QueueNames, ScreenData, UpdateState};

use std::pin::Pin;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::task::{Context as TaskContext, Poll, Waker};
use std::time::{Duration, Instant};

use fn8_types::config::{BufferMode, Config};
use fn8_types::ipc::Status;
use fn8_ui::mic_level::MicWatch;
use fn8_ui::{AppEvent, AppResult, AppSink, AppState, Backend, CloseAction, QueuedExport, UiEvent};
use fn8_view::navigation::{LibraryViewState, Step, neighbor_path};
use fn8_view::update_check::{CheckTrigger, DownloadState, UPDATE_CHECK_MS, UpdateChecker};
use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, SharedString, Subscription, Task, Window,
};

use crate::icons::IconName;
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
}

/// The config and the state of its last write.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ConfigState {
    /// The config, or `None` until the first read ends.
    pub config: Option<Config>,
    /// The last write of the config failed (the info bar `Settings not saved`).
    pub not_saved: bool,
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

/// The newest config of the window and the writes of the config file. The shell keeps it and
/// writes the newest config at the end of the app ([`ConfigFlush::flush`]), so a close with a
/// write in flight or waiting loses no change.
#[derive(Debug, Default)]
pub struct ConfigFlush {
    state: Mutex<FlushState>,
}

#[derive(Debug, Default)]
struct FlushState {
    /// The newest local change and its generation.
    newest: Option<(u64, Config)>,
    /// The generation of the last config that a write stored.
    written: u64,
}

impl ConfigFlush {
    fn lock(&self) -> std::sync::MutexGuard<'_, FlushState> {
        self.state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    fn changed(&self, generation: u64, config: &Config) {
        self.lock().newest = Some((generation, config.clone()));
    }

    /// Write the config of `generation`, unless a newer one is stored already. The lock holds
    /// while the file is written, so 2 writes never cross.
    fn write(&self, app: &AppState, generation: u64, config: &Config) -> AppResult<Config> {
        let mut state = self.lock();
        if generation <= state.written {
            return Ok(config.clone());
        }
        let written = app.write_config(config)?;
        state.written = generation;
        Ok(written)
    }

    /// The app ends: write the newest config when no write stored it. Waits for a write in
    /// flight. `true`: it wrote.
    pub fn flush(&self, app: &AppState) -> bool {
        let mut state = self.lock();
        let Some((generation, config)) = state.newest.clone() else {
            return false;
        };
        if generation <= state.written {
            return false;
        }
        match app.write_config(&config) {
            Ok(_) => {
                state.written = generation;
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
    _events: Task<()>,
}

impl EventEmitter<AppEvent> for AppModel {}

/// The app of a test, a picture or `--demo` on `backend`: the mic meter opens no microphone
/// (`COMMON.md` section 2.2). Each app that is not the real one is built here.
pub fn quiet_app(backend: Arc<dyn Backend>) -> Arc<AppState> {
    AppState::with_mic(backend, None, |_emit| {
        MicWatch::new(Box::new(|_, _| {
            Err("no microphone in a test or the demo".to_owned())
        }))
    })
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

    /// Set the data item of the status bar of `screen` (`None`: no data).
    pub fn set_screen_data(
        &mut self,
        screen: ScreenId,
        data: Option<SharedString>,
        cx: &mut Context<Self>,
    ) {
        let mut next = self.screens.read(cx).get().clone();
        match data {
            Some(data) => next.data.insert(screen, data),
            None => next.data.remove(&screen),
        };
        self.screens.update(cx, |part, cx| part.set(next, cx));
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

    /// The automatic update check of the shell: now and each hour
    /// (`fn8_view::update_check`). A quiet model never checks. `false`: it did not start.
    pub fn start_update_checks(&mut self, cx: &mut Context<Self>) -> bool {
        if self.startup == Startup::Quiet || self.check_timer.is_some() {
            return false;
        }
        let now = cx.background_executor().now();
        self.checks_from = Some(now);
        let trigger = self.checker.start(0);
        self.check_timer = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(UPDATE_CHECK_MS))
                    .await;
                let ticked = this.update(cx, |model, cx| {
                    let now = model.check_clock(cx);
                    if let Some(trigger) = model.checker.tick(now) {
                        model.run_update_check(trigger, cx);
                    }
                });
                if ticked.is_err() {
                    return;
                }
            }
        }));
        if let Some(trigger) = trigger {
            self.run_update_check(trigger, cx);
        }
        true
    }

    /// `Check` of Settings > App: a manual update check.
    pub fn check_update_now(&mut self, cx: &mut Context<Self>) {
        if self.blocks(RealCall::CheckUpdate, cx) {
            return;
        }
        let now = self.check_clock(cx);
        if let Some(trigger) = self.checker.check_now(now) {
            self.run_update_check(trigger, cx);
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

    /// The update part from the rules of the checker.
    fn show_update(&mut self, cx: &mut Context<Self>) {
        let mut next = self.update.read(cx).get().clone();
        next.found = self.checker.update().cloned();
        next.check = self.checker.state().clone();
        self.update.update(cx, |part, cx| part.set(next, cx));
    }

    /// `Install` of the update bar ([`RealCall::InstallUpdate`]): the download shows its
    /// progress; the app exits when the updater starts. A failure shows `Failed`.
    pub fn install(&mut self, online: bool, cx: &mut Context<Self>) {
        let Some(task) = self.real(RealCall::InstallUpdate, cx, move |app| {
            app.install_update(online)
        }) else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |model, cx| {
                let mut next = model.update.read(cx).get().clone();
                next.download = None;
                model.update.update(cx, |part, cx| part.set(next, cx));
                if let Err(error) = result {
                    model.fail(&error, cx);
                }
            })
            .ok();
        })
        .detach();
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
    /// reads the window state after it read the config.
    pub fn watch_mic(&self, on: bool, cx: &App) -> Task<AppResult<()>> {
        let shown = Arc::clone(&self.shown);
        self.call(cx, move |app| {
            app.watch_mic(on, move || shown.load(Ordering::Acquire))
        })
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
    /// the action.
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

    /// A quiet model blocks each real call: it shows `Not in demo` with the name of the
    /// action. `true`: blocked.
    fn blocks(&mut self, call: RealCall, cx: &mut Context<Self>) -> bool {
        if self.startup == Startup::Real {
            return false;
        }
        tracing::info!("the demo makes no real call: {}", call.method());
        let mut snack = Snack::new(Some(IconName::Info), "Not in demo");
        snack.detail = Some(call.label().into());
        self.show_snack(snack, cx);
        true
    }

    /// The folder picker of Windows, owned by `window`, from `start` ([`RealCall::PickFolder`]).
    /// It runs on the background executor, not on the thread of the window. `None` in a quiet
    /// model; the task gives `None` when the user cancelled.
    pub fn choose_folder(
        &mut self,
        start: Option<std::path::PathBuf>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<Task<AppResult<Option<std::path::PathBuf>>>> {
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
        let owner = crate::shell::window_handle(window);
        self.real(RealCall::PickProgram, cx, move |app| {
            app.pick_program(fn8_ui::HWND(owner as *mut _))
        })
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
        let task = self.call(cx, move |app| app.start_drag(&paths));
        cx.spawn_in(window, async move |this, cx| {
            let files = task.await;
            this.update_in(cx, |model, window, cx| match files {
                Ok(files) => {
                    let owner = crate::shell::window_handle(window);
                    if let Err(error) =
                        fn8_ui::drag::drag_files(fn8_ui::HWND(owner as *mut _), &files)
                    {
                        model.fail(&error.to_string(), cx);
                    }
                }
                Err(error) => model.fail(&error, cx),
            })
            .ok();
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
                    not_saved: state.not_saved,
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

    /// The newest config and the writes, for the end of the app: the shell writes the newest
    /// config before `AppState::shutdown` ([`ConfigFlush::flush`]).
    pub fn config_flush(&self) -> Arc<ConfigFlush> {
        Arc::clone(&self.flush)
    }

    fn write_config(&mut self, (generation, config): (u64, Config), cx: &mut Context<Self>) {
        let flush = Arc::clone(&self.flush);
        let task = self.call(cx, move |app| match flush.write(app, generation, &config) {
            Ok(written) => Ok(written),
            Err(error) => Err((error, app.read_config().ok().map(Box::new))),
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
                    state.config = Some(*current);
                }
            }
        }
        self.config.update(cx, |part, cx| part.set(state, cx));
        if let Some(next) = next {
            self.write_config(next, cx);
        }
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
                UiEvent::Exports { jobs } => {
                    let jobs = jobs.clone();
                    if self.names.read(cx).get().misses(&jobs) {
                        self.read_names(cx);
                    }
                    self.jobs.update(cx, |part, cx| part.set(jobs, cx));
                }
                UiEvent::UpdateProgress {
                    done_bytes,
                    total_bytes,
                } => {
                    let mut next = self.update.read(cx).get().clone();
                    next.download = Some(DownloadState {
                        done_bytes: *done_bytes,
                        total_bytes: *total_bytes,
                    });
                    self.update.update(cx, |part, cx| part.set(next, cx));
                }
                UiEvent::SubtitleModel { model } => {
                    let next = ModelsState {
                        speech: Some(*model),
                        ..self.models(cx)
                    };
                    self.models.update(cx, |part, cx| part.set(next, cx));
                }
                UiEvent::VoiceModel { model } => {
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
        self.status.update(cx, |part, cx| {
            part.set(
                StatusState {
                    status: Some(status),
                    restarts,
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
        let seq = self.next_status_seq();
        let task = self.call(cx, |app| app.get_status());
        cx.spawn(async move |this, cx| {
            let status = task.await.unwrap_or(None);
            this.update(cx, |model, cx| model.take_status(seq, status, cx))
                .ok();
        })
        .detach();
    }

    /// The first read of the status and the config.
    fn load(&mut self, cx: &mut Context<Self>) {
        let config = self.call(cx, |app| app.read_config());
        cx.spawn(async move |this, cx| {
            let config = config.await;
            this.update(cx, |model, cx| match config {
                Ok(config) => {
                    let not_saved = model.config_not_saved(cx);
                    model.config.update(cx, |part, cx| {
                        part.set(
                            ConfigState {
                                config: Some(config),
                                not_saved,
                            },
                            cx,
                        );
                    });
                }
                Err(error) => model.fail(&error, cx),
            })
            .ok();
        })
        .detach();
        self.refresh_status(cx);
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
}

/// The offset of the local time from UTC in minutes, for the time of a clip name.
fn local_offset_min() -> i32 {
    fn8_ui::pc_facts::now_and_offset().1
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
