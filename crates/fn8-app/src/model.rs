//! The state of the app that more than one screen reads, and the one way to call the backend.
//!
//! [`AppModel`] is a GPUI entity. It holds the recorder status, the config, the jobs of the
//! export queue, the snackbar, and the open state of the Keys list and of the queue. It gets
//! the events of the backend ([`fn8_ui::UiEvent`]) and sends each one again to its
//! subscribers (`cx.subscribe(&model, ...)`).
//!
//! # The rules for a screen
//!
//! 1. Read state with `model.read(cx)`: [`AppModel::status`], [`AppModel::config`],
//!    [`AppModel::jobs`]. Call `cx.observe(&model, ...)` once, in the constructor of the
//!    screen, to draw again after a change.
//! 2. Call the backend with [`AppModel::call`]. The call runs on the background executor,
//!    never on the thread of the window. Await the task in `cx.spawn`.
//! 3. Change the config with [`AppModel::update_config`]: it shows the change at once and
//!    writes it with `Backend::write_config`. A failed write reads the config again and sets
//!    [`AppModel::config_not_saved`].
//! 4. Show an error with [`AppModel::fail`] (the snackbar `Failed` or `Not running`), and
//!    any other short message with [`AppModel::show_snack`].
//! 5. Get the events with `cx.subscribe(&model, |this, _, event: &UiEvent, cx| ...)`.

use std::pin::Pin;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::task::{Context as TaskContext, Poll, Waker};
use std::time::{Duration, Instant};

use fn8_types::config::BufferMode;
use fn8_types::config::Config;
use fn8_types::ipc::Status;
use fn8_ui::{Backend, BackendError, EventSink, QueuedExport, UiEvent};
use gpui::{App, AppContext as _, Context, EventEmitter, SharedString, Task, Window};

use crate::icons::IconName;
use crate::theme;

/// How often the model asks for the status while the recorder does not run.
pub const STATUS_POLL: Duration = Duration::from_secs(3);
/// After the recorder left with no `Exit`, the top bar shows `Restarting` this long
/// (`design/v2/spec.md` section 21.7 rule 8).
pub const RESTART_WAIT: Duration = Duration::from_secs(15);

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

/// One snackbar: a symbol, 1 or 2 words, data, keys, 1 button. A new one replaces the old one.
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
pub fn failure_text(error: &BackendError) -> &'static str {
    match error {
        BackendError::RecorderNotRunning => "Not running",
        _ => "Failed",
    }
}

/// The state of the app for each screen. See the module doc for the rules.
pub struct AppModel {
    backend: Arc<dyn Backend>,
    /// `None`: not read yet. `Some(None)`: the recorder does not run.
    status: Option<Option<Status>>,
    config: Option<Config>,
    config_not_saved: bool,
    jobs: Vec<QueuedExport>,
    snack: Option<Snack>,
    snack_id: u64,
    snack_deadline: Option<Instant>,
    snack_left: Option<Duration>,
    keys_open: bool,
    queue_open: bool,
    recorder_restarts: bool,
    config_write: Option<Task<()>>,
    snack_timer: Option<Task<()>>,
    restart_timer: Option<Task<()>>,
    tasks: Vec<Task<()>>,
}

impl EventEmitter<UiEvent> for AppModel {}

impl AppModel {
    /// A model of `backend`. It reads the status and the config on the background executor,
    /// subscribes to the events of the backend and asks for the status every 3 s while the
    /// recorder does not run.
    pub fn new(backend: Arc<dyn Backend>, cx: &mut Context<Self>) -> Self {
        let mut model = Self {
            backend,
            status: None,
            config: None,
            config_not_saved: false,
            jobs: Vec::new(),
            snack: None,
            snack_id: 0,
            snack_deadline: None,
            snack_left: None,
            keys_open: false,
            queue_open: false,
            recorder_restarts: false,
            config_write: None,
            snack_timer: None,
            restart_timer: None,
            tasks: Vec::new(),
        };
        model.listen(cx);
        model.load(cx);
        model
    }

    /// The backend. Call it only through [`Self::call`].
    pub fn backend(&self) -> &Arc<dyn Backend> {
        &self.backend
    }

    /// The recorder status. `None`: not read yet. `Some(None)`: the recorder does not run.
    pub fn status(&self) -> Option<Option<&Status>> {
        self.status.as_ref().map(Option::as_ref)
    }

    /// The config, or `None` until the first read ends.
    pub fn config(&self) -> Option<&Config> {
        self.config.as_ref()
    }

    /// The last write of the config failed (the info bar `Settings not saved`).
    pub fn config_not_saved(&self) -> bool {
        self.config_not_saved
    }

    /// The jobs of the export queue, oldest first (the event `Exports`).
    pub fn jobs(&self) -> &[QueuedExport] {
        &self.jobs
    }

    /// The open snackbar.
    pub fn snack(&self) -> Option<&Snack> {
        self.snack.as_ref()
    }

    /// The ID of the open snackbar: a new snackbar gets a new ID.
    pub fn snack_id(&self) -> u64 {
        self.snack_id
    }

    /// The Keys list is open.
    pub fn keys_open(&self) -> bool {
        self.keys_open
    }

    /// The list of the export queue is open.
    pub fn queue_open(&self) -> bool {
        self.queue_open
    }

    /// The recorder left with no `Exit`, and a new recorder starts: the top bar shows
    /// `Restarting` for [`RESTART_WAIT`].
    pub fn recorder_restarts(&self) -> bool {
        self.recorder_restarts
    }

    /// Run `job` with the backend on the background executor. Await the task in `cx.spawn`.
    pub fn call<T, F>(&self, cx: &App, job: F) -> Task<Result<T, BackendError>>
    where
        T: Send + 'static,
        F: FnOnce(&dyn Backend) -> Result<T, BackendError> + Send + 'static,
    {
        let backend = Arc::clone(&self.backend);
        cx.background_spawn(async move { job(backend.as_ref()) })
    }

    /// Change the config: the window shows the change at once, and the write of
    /// `Backend::write_config` follows on the background executor, one write after the other.
    /// The config of the backend's reply replaces the shown one. A failed write reads the
    /// config again and sets [`Self::config_not_saved`].
    pub fn update_config(&mut self, change: impl FnOnce(&mut Config), cx: &mut Context<Self>) {
        let Some(mut next) = self.config.clone() else {
            return;
        };
        change(&mut next);
        if self.config.as_ref() == Some(&next) {
            return;
        }
        self.config = Some(next.clone());
        cx.notify();
        let previous = self.config_write.take();
        let backend = Arc::clone(&self.backend);
        self.config_write = Some(cx.spawn(async move |this, cx| {
            if let Some(previous) = previous {
                previous.await;
            }
            let result = cx
                .background_spawn(async move {
                    match backend.write_config(&next) {
                        Ok(config) => Ok(config),
                        Err(error) => Err((error.to_string(), backend.read_config().ok())),
                    }
                })
                .await;
            this.update(cx, |model, cx| {
                match result {
                    Ok(config) => {
                        model.config = Some(config);
                        model.config_not_saved = false;
                    }
                    Err((error, current)) => {
                        tracing::warn!("cannot write the config: {error}");
                        if let Some(current) = current {
                            model.config = Some(current);
                        }
                        model.config_not_saved = true;
                    }
                }
                cx.notify();
            })
            .ok();
        }));
    }

    /// Show the snackbar of a failed call: `Not running` or `Failed`, with a cross.
    pub fn fail(&mut self, error: &BackendError, cx: &mut Context<Self>) {
        tracing::warn!("{error}");
        self.show_snack(Snack::new(Some(IconName::Cross), failure_text(error)), cx);
    }

    /// Show `snack` for 4 s (8 s with Undo). It replaces the open one.
    pub fn show_snack(&mut self, snack: Snack, cx: &mut Context<Self>) {
        let life = theme::snackbar_life(snack.undo);
        self.snack = Some(snack);
        self.snack_id += 1;
        self.start_snack_timer(life, cx);
        cx.notify();
    }

    /// Close the snackbar.
    pub fn close_snack(&mut self, cx: &mut Context<Self>) {
        if self.snack.take().is_some() {
            self.snack_timer = None;
            self.snack_deadline = None;
            self.snack_left = None;
            cx.notify();
        }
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
        if let Some(left) = self.snack_left.take()
            && self.snack.is_some()
        {
            self.start_snack_timer(left, cx);
        }
    }

    fn start_snack_timer(&mut self, life: Duration, cx: &mut Context<Self>) {
        let id = self.snack_id;
        self.snack_deadline = Some(Instant::now() + life);
        self.snack_left = None;
        self.snack_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(life).await;
            this.update(cx, |model, cx| {
                if model.snack_id == id {
                    model.close_snack(cx);
                }
            })
            .ok();
        }));
    }

    /// Open or close the Keys list. An open Keys list closes the queue.
    pub fn toggle_keys(&mut self, cx: &mut Context<Self>) {
        self.keys_open = !self.keys_open;
        if self.keys_open {
            self.queue_open = false;
        }
        cx.notify();
    }

    /// Open or close the list of the export queue. An open queue closes the Keys list.
    pub fn toggle_queue(&mut self, cx: &mut Context<Self>) {
        self.queue_open = !self.queue_open;
        if self.queue_open {
            self.keys_open = false;
        }
        cx.notify();
    }

    /// Close the Keys list and the queue (a change of the screen).
    pub fn close_popups(&mut self, cx: &mut Context<Self>) {
        if self.keys_open || self.queue_open {
            self.keys_open = false;
            self.queue_open = false;
            cx.notify();
        }
    }

    /// Take one event of the backend: the status, the queue; then send it to the
    /// subscribers.
    pub fn handle_event(&mut self, event: UiEvent, cx: &mut Context<Self>) {
        match &event {
            UiEvent::Status { status } => self.take_status(status.clone(), cx),
            UiEvent::Exports { jobs } => {
                self.jobs = jobs.clone();
                cx.notify();
            }
            _ => {}
        }
        cx.emit(event);
    }

    /// A new status: `Restarting` while a recorder that left with no `Exit` starts again.
    fn take_status(&mut self, status: Option<Status>, cx: &mut Context<Self>) {
        let before = self.status.take();
        let was_running = matches!(before, Some(Some(_)));
        if status.is_none() && was_running {
            self.recorder_restarts = true;
            self.restart_timer = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(RESTART_WAIT).await;
                this.update(cx, |model, cx| {
                    model.recorder_restarts = false;
                    cx.notify();
                })
                .ok();
            }));
        }
        if status.is_some() {
            self.recorder_restarts = false;
            self.restart_timer = None;
        }
        let changed = before.as_ref() != Some(&status);
        self.status = Some(status);
        if changed {
            cx.notify();
        }
    }

    /// Ask the recorder for the buffer mode `mode` (a cell of the top bar). The cell moves
    /// only when the status of the reply says so. A failure shows a snackbar and reads the
    /// status again.
    pub fn set_buffer_mode(&mut self, mode: BufferMode, cx: &mut Context<Self>) {
        if matches!(&self.status, Some(Some(status)) if status.buffer_mode == mode) {
            return;
        }
        let task = self.call(cx, move |backend| backend.set_buffer_mode(mode));
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |model, cx| match result {
                Ok(status) => model.take_status(Some(status), cx),
                Err(error) => {
                    model.fail(&error, cx);
                    model.refresh_status(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// Read the status now, on the background executor.
    pub fn refresh_status(&mut self, cx: &mut Context<Self>) {
        let task = self.call(cx, |backend| backend.status());
        cx.spawn(async move |this, cx| {
            let status = task.await.unwrap_or(None);
            this.update(cx, |model, cx| model.take_status(status, cx))
                .ok();
        })
        .detach();
    }

    /// The first read of the status and the config, and the poll of the status while the
    /// recorder does not run.
    fn load(&mut self, cx: &mut Context<Self>) {
        let config = self.call(cx, |backend| backend.read_config());
        self.tasks.push(cx.spawn(async move |this, cx| {
            let config = config.await;
            this.update(cx, |model, cx| match config {
                Ok(config) => {
                    model.config = Some(config);
                    cx.notify();
                }
                Err(error) => model.fail(&error, cx),
            })
            .ok();
        }));
        self.refresh_status(cx);
        self.tasks.push(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(STATUS_POLL).await;
                let Ok(down) = this.update(cx, |model, _| matches!(model.status, Some(None)))
                else {
                    return;
                };
                if down {
                    this.update(cx, |model, cx| model.refresh_status(cx)).ok();
                }
            }
        }));
    }

    /// Subscribe to the events of the backend: each event of any thread reaches
    /// [`Self::handle_event`] on the thread of the window.
    fn listen(&mut self, cx: &mut Context<Self>) {
        let (sink, mut events) = event_channel();
        self.backend.subscribe(sink);
        self.tasks.push(cx.spawn(async move |this, cx| {
            while let Some(event) = events.next().await {
                if this
                    .update(cx, |model, cx| model.handle_event(event, cx))
                    .is_err()
                {
                    return;
                }
            }
        }));
    }
}

/// The shared part of an event channel: the queue and the waker of the receiver.
#[derive(Default)]
struct Shared {
    queue: std::collections::VecDeque<UiEvent>,
    waker: Option<Waker>,
}

/// The receiver of an event channel. It lives on the thread of the window.
struct EventReceiver(Arc<Mutex<Shared>>);

/// A sink for `Backend::subscribe` that wakes the window, and its receiver. The sink works on
/// any thread; it holds no lock while it wakes.
fn event_channel() -> (EventSink, EventReceiver) {
    let shared = Arc::new(Mutex::new(Shared::default()));
    let sender = Arc::clone(&shared);
    let sink: EventSink = Arc::new(move |event| {
        let waker = {
            let mut shared = sender.lock().unwrap_or_else(|poison| poison.into_inner());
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
    /// The next event. Never ends: the sink lives as long as the backend.
    fn next(&mut self) -> Next<'_> {
        Next(self)
    }
}

/// The future of [`EventReceiver::next`].
struct Next<'a>(&'a mut EventReceiver);

impl Future for Next<'_> {
    type Output = Option<UiEvent>;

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
