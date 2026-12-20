//! The app with no window library: [`AppState`] has 1 call for each command of the window, the
//! app rules, and the events for the window ([`AppEvent`]). The Tauri app (feature `webview`,
//! `crate::commands`) and the GPUI app call it in the same way.
//!
//! Most calls return [`AppResult`]: the error is the text that the window shows. It is the text
//! of the command result of the Tauri app, so the window can compare it (for example `clip not
//! found`).
//!
//! # Threads
//!
//! Call [`AppState`] from a background thread, never from the thread of the window, as the
//! Tauri commands do. Some calls block: `test_hotkey` waits for a key, `install_update` for the
//! whole download, `pc_check`, `export_logs` and [`AppState::shutdown`] for their work, and
//! [`AppState::pick_folder`] and [`AppState::pick_program`] until the user closes the dialog,
//! which needs the thread of its owner window free. The exceptions, made for the thread of the
//! window: [`AppState::close_requested`], [`AppState::window_hidden`],
//! [`AppState::window_focused`] and [`AppState::window_minimized`].

use std::path::{Path, PathBuf};
use std::process::ChildStdin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use fn8_subtitles::{ModelState, VoiceInfo};
use fn8_types::config::{BufferMode, Config};
use fn8_types::edit::{ClipEdits, Transcript};
use fn8_types::ipc::{Screen, Status};
use fn8_types::tracks::TrackId;
use windows::Win32::Foundation::HWND;

use crate::backend::{Backend, EventSink};
use crate::close_rule::{CloseAction, CloseRule};
use crate::error::BackendError;
use crate::export_queue::ExportQueue;
use crate::highlights::{HighlightGame, HighlightsUsage};
use crate::log_export::LogExportError;
use crate::mic_level::{MicWatch, wanted_microphone};
use crate::pc_check::{PcCheck, PcChecks, WindowsSettingsPage};
use crate::types::{
    AppInfo, ClipCopy, ClipFilter, DeletedClip, ExportPrediction, ExportPredictionRequest,
    ExportRequest, ExportTarget, GameProgram, GameScan, GpuInfo, HotkeyTestResult, InputDevice,
    JobKind, LibraryClip, LogExport, QueuedExport, RunningProgram, SpeakerChange, SpeakerEdit,
    StorageUsage, SubtitlesRequest, SubtitlesStart, TestKey, TrackAudio, UiEvent, UpdateInfo,
};

/// The result of a call of [`AppState`]: the error is the text that the window shows.
pub type AppResult<T> = Result<T, String>;

fn text<T>(result: Result<T, BackendError>) -> AppResult<T> {
    result.map_err(|err| err.to_string())
}

/// The version of a development build: the version of this crate. `app_info` and the log export
/// show it when the app has no `version.json`. It is also the version of `tauri.conf.json`.
pub const DEV_VERSION: &str = env!("CARGO_PKG_VERSION");

/// What the app sends to its window shell ([`AppState::start`]).
// One event for each change, never in a hot loop, as [`UiEvent`]: a `Box` would only change
// the patterns.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug)]
pub enum AppEvent {
    /// An event for the window. The Tauri app sends it to the page as `UI_EVENT`.
    Ui(UiEvent),
    /// Bring the window to the front: show it when a close hid it, restore it when it is
    /// minimized, give it the focus, and open `screen` when it names one. The tray of the
    /// recorder gave the right to take the focus (`AllowSetForegroundWindow`).
    ShowWindow {
        /// The screen to open, or `None` to keep the current screen.
        screen: Option<Screen>,
    },
    /// Hide the window: export jobs run or wait, and the app exits after the last job.
    HideWindow,
    /// The app exits now. The shell closes the window and then calls [`AppState::shutdown`].
    Exit,
}

/// The shell of the window: it gets each [`AppEvent`]. The app calls it from any thread (the
/// export worker, the reader of the recorder pipe, the mic meter, the PC check) and, inside
/// [`AppState::window_hidden`], from the thread of the window. It must not block: hand the
/// event to the thread of the window and return.
pub type AppSink = Arc<dyn Fn(AppEvent) + Send + Sync>;

/// Sends `event` to the shell, when [`AppState::start`] gave one. An order for the window with
/// no shell is lost, so the log names it.
fn send(shell: &OnceLock<AppSink>, event: AppEvent) {
    match shell.get() {
        Some(sink) => sink(event),
        None if !matches!(event, AppEvent::Ui(_)) => {
            tracing::warn!("the app has no window shell yet: {event:?} is lost");
        }
        None => {}
    }
}

/// The state of the app: the active [`Backend`], its export queue, the version of a finished
/// update, the running update download, the last scan of the games, the close rule, the PC
/// checks, the mic meter and the shell of the window.
pub struct AppState {
    backend: Arc<dyn Backend>,
    exports: ExportQueue,
    updated: Mutex<Option<String>>,
    /// The stdin of the running `fn8-update --download`, for its cancel.
    download: Mutex<Option<ChildStdin>>,
    /// The last scan of `scan_games`, for the menu `Add game`.
    games: Mutex<Option<fn8_games::Scan>>,
    /// True when the last `Remove` of the speech model turned `Auto subtitles` off, so its
    /// `Undo` turns it on again.
    auto_before_remove: Mutex<bool>,
    close: CloseRule,
    checks: Arc<PcChecks>,
    mic: MicWatch,
    /// True after the first folder scan started ([`AppState::scan_library_once`]).
    scanned: AtomicBool,
    shell: Arc<OnceLock<AppSink>>,
}

impl AppState {
    /// The state of the app on `backend`, with the mic meter on the real microphone. `updated`:
    /// the version that `fn8-update.exe` just installed (`--updated <version>`). It sends no
    /// event before [`AppState::start`].
    pub fn new(backend: Arc<dyn Backend>, updated: Option<String>) -> Arc<Self> {
        Self::with_mic(backend, updated, MicWatch::real)
    }

    /// [`AppState::new`] with the mic meter that `mic` builds from the function that sends its
    /// events to the window. A test or a demo on a [`crate::MockBackend`] gives a
    /// [`MicWatch::new`] that opens no microphone.
    pub fn with_mic(
        backend: Arc<dyn Backend>,
        updated: Option<String>,
        mic: impl FnOnce(Box<dyn Fn(UiEvent) + Send + Sync>) -> MicWatch,
    ) -> Arc<Self> {
        let shell: Arc<OnceLock<AppSink>> = Arc::new(OnceLock::new());
        let mic_shell = Arc::clone(&shell);
        Arc::new(Self {
            exports: ExportQueue::new(Arc::clone(&backend)),
            backend,
            updated: Mutex::new(updated),
            download: Mutex::new(None),
            games: Mutex::new(None),
            auto_before_remove: Mutex::new(false),
            close: CloseRule::default(),
            checks: Arc::new(PcChecks::default()),
            mic: mic(Box::new(move |event| send(&mic_shell, AppEvent::Ui(event)))),
            scanned: AtomicBool::new(false),
            shell,
        })
    }

    /// The active [`Backend`].
    pub fn backend(&self) -> &dyn Backend {
        self.backend.as_ref()
    }

    /// The export queue of the app.
    pub fn exports(&self) -> &ExportQueue {
        &self.exports
    }

    /// The start of the app, when its window exists: [`AppState::connect`], then the automatic
    /// subtitles jobs that a closed app left join the queue, and a PC check runs in the
    /// background. Call it once.
    pub fn start(self: &Arc<Self>, shell: AppSink) {
        if !self.connect(shell) {
            return;
        }
        if let Err(err) = self.exports.resume_auto_subtitles() {
            tracing::warn!("cannot add the automatic subtitles jobs: {err}");
        }
        self.pc_check_in_background();
    }

    /// Each later event goes to `shell`. The recorder events of the backend and the events of
    /// the export queue pass the app rules first: a new recorder state wakes the queue (`Wait
    /// for game`) and runs a PC check at a game start, a saved clip adds the automatic
    /// subtitles job, the end of the last job exits the app when a close hid the window, and
    /// the tray of the recorder shows the window or exits the app ([`AppEvent::ShowWindow`],
    /// [`AppEvent::Exit`]: the window never gets `UiEvent::ShowWindow` or `UiEvent::Exit`).
    /// [`AppState::start`] calls it; a test calls it alone, so it runs no PC check of the real
    /// PC. False: the app had a shell already, and nothing changed.
    pub fn connect(self: &Arc<Self>, shell: AppSink) -> bool {
        if self.shell.set(shell).is_err() {
            tracing::warn!("the app started twice: the second start changes nothing");
            return false;
        }
        let app = Arc::downgrade(self);
        let sink: EventSink = Arc::new(move |event: UiEvent| {
            if let Some(app) = app.upgrade() {
                app.on_event(event);
            }
        });
        self.backend.subscribe(Arc::clone(&sink));
        self.exports.subscribe(sink);
        true
    }

    /// The app rules for one event of the backend or the export queue, then the event to the
    /// window.
    fn on_event(&self, event: UiEvent) {
        match &event {
            // The tray of the recorder: the app handles it, the window never gets it.
            UiEvent::ShowWindow { screen } => {
                send(&self.shell, AppEvent::ShowWindow { screen: *screen });
            }
            UiEvent::Exit => self.exit_from_tray(),
            // A new recorder state: `Wait for game` can let a job start.
            UiEvent::Status { status } => {
                self.exports.wake();
                if self.checks.new_game(status.as_ref()) {
                    self.pc_check_in_background();
                }
            }
            // `Auto subtitles` after a save with F8.
            UiEvent::ClipSaved { path, .. } => {
                if let Err(err) = self.exports.clip_saved(path) {
                    tracing::warn!("cannot add the automatic subtitles job: {err}");
                }
            }
            UiEvent::Exports { jobs } => {
                // An automatic subtitles job does not keep the app open.
                let unfinished = jobs
                    .iter()
                    .any(|job| !job.state.is_finished() && job.kind != JobKind::AutoSubtitles);
                if self.close.on_queue_change(unfinished) {
                    // The window hid for the exports, and the last job ended.
                    send(&self.shell, AppEvent::Exit);
                }
            }
            _ => {}
        }
        if event.is_for_the_app() {
            return;
        }
        send(&self.shell, AppEvent::Ui(event));
    }

    /// `Exit` in the tray of the recorder: the app closes. With export jobs that run or wait,
    /// the window hides and the app ends after the last job (rule 9 of `design/v2/spec.md`
    /// section 15.8, section 21.8).
    fn exit_from_tray(&self) {
        let unfinished = self.exports.has_unfinished();
        if self.close.on_close(unfinished) == CloseAction::Exit {
            tracing::info!("Exit in the tray of the recorder: the app closes");
            send(&self.shell, AppEvent::Exit);
            return;
        }
        tracing::info!("Exit in the tray of the recorder: the app closes after its export jobs");
        self.mic.stop();
        self.hide_for_exports();
    }

    /// Hides the window for the export jobs after `Exit` in the tray: the shell gets
    /// [`AppEvent::HideWindow`].
    fn hide_for_exports(&self) {
        send(&self.shell, AppEvent::HideWindow);
        self.window_hidden();
    }

    /// The user closes the window. The mic meter closes its stream. [`CloseAction::Exit`]: the
    /// shell closes the window and then calls [`AppState::shutdown`], as for
    /// [`AppEvent::Exit`]. [`CloseAction::Hide`]: export jobs run or wait, so the shell keeps
    /// the window, hides it, and then calls [`AppState::window_hidden`]; the app exits after
    /// the last job ([`CloseRule`]). This call sends no event.
    pub fn close_requested(&self) -> CloseAction {
        self.mic.stop();
        self.close.on_close(self.exports.has_unfinished())
    }

    /// The shell hid the window for [`CloseAction::Hide`]. The last job can end between the
    /// check and the hide: then the app exits now ([`AppEvent::Exit`]).
    pub fn window_hidden(&self) {
        if self.close.on_queue_change(self.exports.has_unfinished()) {
            send(&self.shell, AppEvent::Exit);
        }
    }

    /// The window has the focus: a second start showed the hidden window, so the app stays
    /// open after the last job.
    pub fn window_focused(&self) {
        self.close.on_focus();
    }

    /// The window is minimized: it shows no page, so the mic meter closes its stream (spec
    /// section 25.7 rule 7). The page asks again when the window comes back.
    pub fn window_minimized(&self) {
        self.mic.stop();
    }

    /// The window shows its first page: the first folder scan starts on a background thread.
    /// Only the first call starts it.
    pub fn scan_library_once(&self) {
        if !self.scanned.swap(true, Ordering::AcqRel) {
            self.backend.scan_library_in_background();
        }
    }

    /// The app exits: the export jobs stop (the running export deletes its `.part` file and
    /// this call waits for it), the mic meter closes, and the model downloads stop.
    pub fn shutdown(&self) {
        self.exports.shutdown();
        self.mic.stop();
        self.backend.shutdown_subtitle_model();
    }

    /// Current recorder status. `None`: the recorder is not running.
    pub fn get_status(&self) -> AppResult<Option<Status>> {
        text(self.backend.status())
    }

    /// Turn the ring buffer on or off.
    pub fn set_buffer(&self, on: bool) -> AppResult<Status> {
        let status = text(self.backend.set_buffer(on))?;
        self.exports.wake();
        Ok(status)
    }

    /// Select the state of the buffer: `off`, `auto` or `on` (`Request::SetBufferMode`).
    pub fn set_buffer_mode(&self, mode: BufferMode) -> AppResult<Status> {
        let status = text(self.backend.set_buffer_mode(mode))?;
        self.exports.wake();
        Ok(status)
    }

    /// Save a clip now.
    pub fn save_now(&self) -> AppResult<()> {
        text(self.backend.save_now())
    }

    /// Wait for one press of the save key, the long key or the push-to-talk key (`key`). The
    /// recorder does not save on it.
    pub fn test_hotkey(&self, key: TestKey) -> AppResult<HotkeyTestResult> {
        text(self.backend.test_hotkey(key))
    }

    /// True if the first-run screen must show.
    pub fn is_first_run(&self) -> AppResult<bool> {
        text(self.backend.is_first_run())
    }

    /// Finish the first run with the chosen size limit in bytes.
    pub fn complete_first_run(&self, limit_bytes: u64) -> AppResult<Config> {
        text(self.backend.complete_first_run(limit_bytes))
    }

    /// Clips that match `filter`, in its sort order: one card for each clip.
    pub fn list_clips(&self, filter: Option<ClipFilter>) -> AppResult<Vec<LibraryClip>> {
        text(self.backend.list_clips(&filter.unwrap_or_default()))
    }

    /// One clip card by its path, or `None` when the clip is not in the library.
    pub fn get_clip(&self, path: &Path) -> AppResult<Option<LibraryClip>> {
        match self.backend.clip(path) {
            Ok(clip) => Ok(Some(clip)),
            Err(BackendError::NotFound(_)) => Ok(None),
            Err(err) => Err(err.to_string()),
        }
    }

    /// Clip folder usage and storage cap.
    pub fn get_storage_usage(&self) -> AppResult<StorageUsage> {
        text(self.backend.storage_usage())
    }

    /// Set or clear the favorite flag of a clip.
    pub fn set_favorite(&self, path: &Path, favorite: bool) -> AppResult<LibraryClip> {
        text(self.backend.set_favorite(path, favorite))
    }

    /// Set or clear the title of a clip.
    pub fn set_title(&self, path: &Path, title: Option<String>) -> AppResult<LibraryClip> {
        text(self.backend.set_title(path, title))
    }

    /// Give a clip file a new name (without extension).
    pub fn rename_clip(&self, path: &Path, new_stem: &str) -> AppResult<LibraryClip> {
        text(self.backend.rename_clip(path, new_stem))
    }

    /// Send a clip to the recycler.
    pub fn delete_clip(&self, path: &Path) -> AppResult<DeletedClip> {
        text(self.backend.delete_clip(path))
    }

    /// Restore the clip that `delete_clip` removed.
    pub fn undo_delete(&self, path: &Path) -> AppResult<LibraryClip> {
        text(self.backend.undo_delete(path))
    }

    /// Put clip files on the clipboard: each clip as its current version.
    pub fn copy_to_clipboard(&self, paths: &[PathBuf]) -> AppResult<()> {
        text(self.backend.copy_to_clipboard(paths))
    }

    /// `Copy` of the editor (Ctrl+C): the clip in its current state goes to the clipboard at
    /// once, or a `Save` of its edits with a copy joins the export queue (the job ID).
    /// `target`: the target that the editor shows, for that `Save`; `None`: the target of the
    /// last export.
    pub fn copy_clip(&self, path: &Path, target: Option<ExportTarget>) -> AppResult<ClipCopy> {
        text(self.exports.copy_clip(path, target))
    }

    /// `Original`: the `Save` jobs of the clip stop, its edited version goes to the recycler,
    /// and the clipboard follows the clip; the edits stay.
    pub fn revert_to_original(&self, path: &Path) -> AppResult<LibraryClip> {
        text(self.exports.revert_to_original(path))
    }

    /// The first part of a drag-out of clip files: the file of the current version of each
    /// clip (each clip is touched first). The second part, [`crate::drag::drag_files`], runs
    /// the drag loop on the window thread.
    pub fn start_drag(&self, paths: &[PathBuf]) -> AppResult<Vec<PathBuf>> {
        text(self.backend.start_drag(paths))
    }

    /// Show `path` (a folder, or a file in its folder) in File Explorer.
    pub fn open_folder(&self, path: &Path) -> AppResult<()> {
        text(self.backend.open_folder(path))
    }

    /// The cap meter and `Expires next` of the list `Highlights`.
    pub fn highlights_usage(&self) -> AppResult<HighlightsUsage> {
        text(self.backend.highlights_usage())
    }

    /// `Keep` (K): the clip moves from the list `Highlights` to the list `Clips`. The card at
    /// its new path.
    pub fn keep_clip(&self, path: &Path) -> AppResult<LibraryClip> {
        text(self.backend.keep_clip(path))
    }

    /// `Undo` of `Keep`: the clip goes back into the list `Highlights`. The card at its new
    /// path.
    pub fn unkeep_clip(&self, path: &Path) -> AppResult<LibraryClip> {
        text(self.backend.unkeep_clip(path))
    }

    /// The user selected a clip: no newer clip replaces it. `clip not found`: the clip is gone.
    pub fn touch_clip(&self, path: &Path) -> AppResult<()> {
        text(self.backend.touch_clip(path))
    }

    /// The editor opens a clip: touch it and hold its file until `release_clip`.
    pub fn hold_clip(&self, path: &Path) -> AppResult<()> {
        text(self.backend.hold_clip(path))
    }

    /// The editor closed a clip: end its hold.
    pub fn release_clip(&self, path: &Path) {
        self.backend.release_clip(path);
    }

    /// The games with a detector and the kinds that each detector gives.
    pub fn highlight_games(&self) -> Vec<HighlightGame> {
        self.backend.highlight_games()
    }

    /// Read the config.
    pub fn read_config(&self) -> AppResult<Config> {
        text(self.backend.read_config())
    }

    /// Write the config. The export queue looks at `Wait for game` again. The Tauri app then
    /// adds the clip folder to the scope of its asset protocol.
    pub fn write_config(&self, config: &Config) -> AppResult<Config> {
        let saved = text(self.backend.write_config(config))?;
        self.exports.wake();
        Ok(saved)
    }

    /// Predicted size and output format of an export.
    pub fn predict_export(&self, request: &ExportPredictionRequest) -> AppResult<ExportPrediction> {
        text(self.backend.predict_export(request))
    }

    /// Add an export (a re-encode to a size target, or a keyframe copy) to the export queue and
    /// return its job ID at once. A request that fails its check joins no queue: the error text.
    pub fn queue_export(&self, request: ExportRequest) -> AppResult<u64> {
        text(self.exports.add(request))
    }

    /// The jobs of the export queue, oldest first.
    pub fn export_jobs(&self) -> Vec<QueuedExport> {
        self.exports.list()
    }

    /// Cancel one export job: a queued job never runs, a running job stops within 1 s.
    pub fn cancel_export_job(&self, id: u64) {
        self.exports.cancel(id);
    }

    /// Remove the finished export jobs. The running and the queued jobs stay.
    pub fn clear_finished_exports(&self) {
        self.exports.clear_finished();
    }

    /// `Retry` of a failed or cancelled job: the same request with the config of its first add
    /// joins the end of the queue as a new job. Returns the new job ID.
    pub fn retry_export_job(&self, id: u64) -> AppResult<u64> {
        text(self.exports.retry(id))
    }

    /// `Run now`: the jobs that wait now start in their turn, also while a game records with
    /// `Wait for game` on.
    pub fn run_exports_now(&self) {
        self.exports.run_now();
    }

    /// True when the Smooth export can run (its helper files are present).
    pub fn smooth_available(&self) -> bool {
        self.backend.smooth_available()
    }

    /// The state of the speech model (WP-SB2): `none`, `downloading`, `failed` or `ready`.
    pub fn subtitle_model(&self) -> ModelState {
        self.backend.subtitle_model()
    }

    /// `Download` or `Retry` of the speech model. Its progress comes as the event
    /// `subtitle_model`.
    pub fn download_subtitle_model(&self) -> ModelState {
        self.backend.download_subtitle_model()
    }

    /// `Cancel` of the model download: its `.part` files are deleted.
    pub fn cancel_subtitle_model_download(&self) {
        self.backend.cancel_subtitle_model_download();
    }

    /// `Remove` of the speech model (Settings > Subtitles): the model goes away, its files
    /// after 8 s, and `Auto subtitles` goes off (section 18.10 rule 7).
    pub fn remove_subtitle_model(&self) -> AppResult<ModelState> {
        let backend = self.backend();
        let model = text(backend.remove_subtitle_model())?;
        let mut config = text(backend.read_config())?;
        let was_on = config.subtitles.auto;
        if was_on {
            config.subtitles.auto = false;
            text(backend.write_config(&config))?;
        }
        *self
            .auto_before_remove
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = was_on;
        Ok(model)
    }

    /// `Undo` of `Remove` within 8 s: the model is ready again, and `Auto subtitles` is on
    /// again when `Remove` turned it off.
    pub fn undo_remove_subtitle_model(&self) -> AppResult<ModelState> {
        let backend = self.backend();
        let model = text(backend.undo_remove_subtitle_model())?;
        let was_on = std::mem::take(
            &mut *self
                .auto_before_remove
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
        );
        if was_on && matches!(model, ModelState::Ready { .. }) {
            let mut config = text(backend.read_config())?;
            config.subtitles.auto = true;
            text(backend.write_config(&config))?;
        }
        Ok(model)
    }

    /// `Start` of the tab `Subtitles` (U): the lines of the stored transcript at once, or a
    /// subtitles job in the export queue.
    pub fn start_subtitles(&self, request: SubtitlesRequest) -> AppResult<SubtitlesStart> {
        text(self.exports.start_subtitles(request))
    }

    /// The transcript of a clip, kept outside its edits. `None`: no subtitles job ended for it.
    /// With the voice split (WP-SB4): `split` has the speakers, their speech segments and the
    /// count of the voices found.
    pub fn clip_transcript(&self, path: &Path) -> AppResult<Option<Transcript>> {
        text(self.backend.transcript(path))
    }

    /// The state of the voice model (WP-SB4): `none`, `downloading`, `failed` or `ready`.
    pub fn voice_model(&self) -> ModelState {
        self.backend.voice_model()
    }

    /// `Download` or `Retry` of the voice model. Its progress comes as the event `voice_model`.
    pub fn download_voice_model(&self) -> ModelState {
        self.backend.download_voice_model()
    }

    /// `Cancel` of the voice model download: its `.part` files are deleted.
    pub fn cancel_voice_model_download(&self) {
        self.backend.cancel_voice_model_download();
    }

    /// `Remove` of the voice model (Settings > Subtitles): it goes away, its files after 8 s.
    /// Each clip keeps its speakers; a subtitles job then makes the lines with no voice split.
    pub fn remove_voice_model(&self) -> AppResult<ModelState> {
        text(self.backend.remove_voice_model())
    }

    /// `Undo` of `Remove` of the voice model within 8 s.
    pub fn undo_remove_voice_model(&self) -> AppResult<ModelState> {
        text(self.backend.undo_remove_voice_model())
    }

    /// `Split voices`: the voice split of the clip again, as a job of the queue (kind
    /// `split_voices`). Returns the job ID. Errors: no voice model, no subtitles, no `Discord`
    /// or `Mix` track.
    pub fn split_voices(&self, request: SubtitlesRequest) -> AppResult<u64> {
        text(self.exports.split_voices(request))
    }

    /// One change of the speakers (the keys 1 to 7, `New`, `Merge into`, `Split`, a name, `Not
    /// Mira`, `Hide`, `Show only`, a color). Returns the new edits and the line to select;
    /// stores nothing: the editor stores the edits as 1 step of `Undo` with `set_clip_edits`.
    pub fn edit_speakers(
        &self,
        path: &Path,
        edits: ClipEdits,
        change: SpeakerChange,
    ) -> AppResult<SpeakerEdit> {
        text(crate::speakers::edit_speakers(
            self.backend(),
            path,
            edits,
            change,
        ))
    }

    /// The list `Voices` (Settings > Subtitles, and the names below a name that the user
    /// types): the owner first, then A to Z. No voice prints.
    pub fn list_voices(&self) -> Vec<VoiceInfo> {
        self.backend.voices().list()
    }

    /// A new name for a stored voice. Returns false when the voice does not exist.
    pub fn rename_voice(&self, id: &str, name: &str) -> AppResult<bool> {
        let name = text(fn8_subtitles::speakers::clean_name(name).map_err(BackendError::from))?
            .ok_or_else(|| "a voice needs a name".to_string())?;
        text(
            self.backend
                .voices()
                .rename(id, &name)
                .map_err(BackendError::from),
        )
    }

    /// The cross of a row of `Voices`: the voice and its prints go away. `Undo` within 8 s:
    /// `undo_remove_voices`. Each clip keeps the names of its speakers. Returns the count.
    pub fn remove_voice(&self, id: String) -> AppResult<usize> {
        text(
            self.backend
                .voices()
                .remove(&[id])
                .map_err(BackendError::from),
        )
    }

    /// `Remove all` of the list `Voices`: each voice, also the owner's. Returns the count.
    pub fn remove_all_voices(&self) -> AppResult<usize> {
        text(
            self.backend
                .voices()
                .remove(&[])
                .map_err(BackendError::from),
        )
    }

    /// `Undo` of the last `Remove` or `Remove all` of voices within 8 s. Returns the count of
    /// voices that came back.
    pub fn undo_remove_voices(&self) -> AppResult<usize> {
        text(
            self.backend
                .voices()
                .undo_remove()
                .map_err(BackendError::from),
        )
    }

    /// The font families of Windows, A to Z, each with `bold`, for the select `Font`.
    pub fn font_families(&self) -> AppResult<Vec<fn8_export::FontFamily>> {
        fn8_export::font_families().map_err(|err| err.to_string())
    }

    /// The version, the git commit and the config file, for the Settings screen.
    /// An installed app reads them from its `version.json`; a development build shows
    /// [`DEV_VERSION`].
    pub fn app_info(&self) -> AppInfo {
        let (version, sha) = match crate::system::installed_version() {
            Some((version, sha)) => (version, Some(sha)),
            None => (DEV_VERSION.to_owned(), None),
        };
        AppInfo {
            version,
            sha,
            config_path: self.backend.config_path(),
        }
    }

    /// The stored edits of a clip, or `None`. A speaker with no line goes away (the editor
    /// closed the clip, `design/v2/spec.md` section 22.6 rule 3), except the owner.
    pub fn get_clip_edits(&self, path: &Path) -> AppResult<Option<ClipEdits>> {
        text(crate::speakers::edits_for_editor(self.backend(), path))
    }

    /// Store the edits of a clip (`None`: no edits). The editor saves them while the user
    /// edits. With `Remember voices` on, the voices get the prints of the named speakers of
    /// the clip.
    pub fn set_clip_edits(&self, path: &Path, edits: Option<&ClipEdits>) -> AppResult<()> {
        text(crate::speakers::store_edits(self.backend(), path, edits))
    }

    /// The waveform of one track: `columns` pairs `[peak_db, rms_db]`.
    pub fn track_levels(
        &self,
        path: &Path,
        track: TrackId,
        columns: usize,
    ) -> AppResult<Vec<(f32, f32)>> {
        text(self.backend.track_levels(path, track, columns))
    }

    /// The waveform of the mixed audio inside an older clip without a tracks file: `columns`
    /// pairs `[peak_db, rms_db]`.
    pub fn mix_levels(&self, path: &Path, columns: usize) -> AppResult<Vec<(f32, f32)>> {
        text(self.backend.mix_levels(path, columns))
    }

    /// The decoded sound of one track. The Tauri app sends it as raw bytes
    /// ([`TrackAudio::to_bytes`]).
    pub fn decode_track(&self, path: &Path, track: TrackId) -> AppResult<TrackAudio> {
        text(self.backend.decode_track(path, track))
    }

    /// The decoded mixed sound of the clip file itself, for the player of a clip with no
    /// tracks file ([`crate::Backend::decode_mix`]).
    pub fn decode_mix(&self, path: &Path) -> AppResult<TrackAudio> {
        text(self.backend.decode_mix(path))
    }

    /// The newest version that is newer than the installed one, or `None`: a complete package
    /// in the local update or download folder, and when the check goes online
    /// ([`crate::system::online_check`]) the newest signed release on GitHub. The window asks
    /// at the start and once an hour (`manual` false) and on a click of `Check` (`manual`
    /// true). Automatic checks run no update work while a game runs.
    pub fn check_update(&self, manual: bool) -> AppResult<Option<UpdateInfo>> {
        text(check_update_with(
            self.backend(),
            manual,
            crate::system::check_update,
        ))
    }

    /// `Install` of the info bar `Update ready`. `online` (the release on GitHub): first
    /// downloads the changed files, with the event [`UiEvent::UpdateProgress`]; a failed or
    /// cancelled download changes nothing. Then it starts `fn8-update.exe` for the newest
    /// verified package and sends [`AppEvent::Exit`], so the updater can replace the files.
    pub fn install_update(&self, online: bool) -> AppResult<()> {
        if online {
            let package = text(crate::system::download_update(
                &self.download,
                |done_bytes, total_bytes| {
                    let event = UiEvent::UpdateProgress {
                        done_bytes,
                        total_bytes,
                    };
                    send(&self.shell, AppEvent::Ui(event));
                },
            ))?;
            tracing::info!("downloaded and verified {}", package.display());
        }
        let update = text(crate::system::install_update())?;
        tracing::info!(
            "fn8-update installs {} and starts fn8 again",
            update.version
        );
        send(&self.shell, AppEvent::Exit);
        Ok(())
    }

    /// `Cancel` of the download of `Install`: the download stops and changes nothing.
    pub fn cancel_update(&self) {
        crate::system::cancel_download(&self.download);
    }

    /// The version that the update installed (`fn8-ui.exe --updated <version>`), once; then
    /// `None`. The window opens Settings > App with the snackbar `Updated`.
    pub fn take_updated(&self) -> Option<String> {
        self.updated
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }

    /// Open the config file in the program that Windows uses for `.toml`.
    pub fn open_config(&self) -> AppResult<()> {
        let path = self
            .backend
            .config_path()
            .ok_or_else(|| "this backend has no config file".to_string())?;
        text(crate::system::open_with_default_program(&path))
    }

    /// The log folder of fn8 (`%LOCALAPPDATA%\fn8\logs`), for the row `Logs` of Settings >
    /// App. The path is not scrubbed: it is for the screen of the user.
    pub fn log_folder(&self) -> AppResult<PathBuf> {
        crate::app_log::folder().ok_or_else(|| "LOCALAPPDATA is not set".to_string())
    }

    /// Open the log folder in File Explorer. It is made first when it does not exist.
    pub fn open_log_folder(&self) -> AppResult<()> {
        let folder = self.log_folder()?;
        std::fs::create_dir_all(&folder).map_err(|err| err.to_string())?;
        text(crate::system::show_in_explorer(&folder))
    }

    /// `Export` of the row `Logs`: writes `fn8-logs-<YYYY-MM-DD-HHMMSS>.zip` into the Downloads
    /// folder (`crate::log_export`; the user name and the PC name become `<user>` and `<pc>`),
    /// puts it on the clipboard as a file, and returns its path and size. A clipboard that
    /// does not take the zip is no failure: `copied` is `false`. A failed export leaves no part
    /// of a zip, does not touch the clipboard, and names its kind ([`LogExportError`]). It also
    /// works while the recorder does not run (`status.json` is `null`). It runs a PC check for
    /// the section `PC check` of `summary.txt` and `pc_check.json`, and sends its event
    /// `pc_check`.
    pub fn export_logs(&self) -> Result<LogExport, LogExportError> {
        let log_dir = crate::app_log::folder();
        let downloads = crate::pc_facts::downloads_folder().ok_or(LogExportError::NoAccess)?;
        let version = match crate::system::installed_version() {
            Some((version, sha)) => format!("{version} ({sha})"),
            None => format!("{DEV_VERSION} (development build)"),
        };
        // The recorder may not run: the zip then says so.
        let status = self.backend.status().unwrap_or_else(|err| {
            tracing::warn!("log export: no recorder status: {err}");
            None
        });
        let config_path = self.backend.config_path();
        let (now_unix_s, offset_min) = crate::pc_facts::now_and_offset();
        let input = crate::log_export::ExportInput {
            log_dir: log_dir.as_deref(),
            config_path: config_path.as_deref(),
            system: crate::pc_facts::PcFacts::read(version.clone()).text(),
            status,
            pc_check: Some(self.pc_check()),
            version,
            now_unix_s,
            offset_min,
            scrubber: crate::log_export::Scrubber::from_env(
                &self
                    .backend
                    .read_config()
                    .map(|config| config.subtitles.own_name)
                    .unwrap_or_default(),
            ),
        };
        let (path, bytes) = crate::log_export::export(&input, &downloads).inspect_err(|err| {
            tracing::warn!("log export failed: {err}");
        })?;
        let copied = match crate::clipboard::copy_files(std::slice::from_ref(&path)) {
            Ok(()) => true,
            Err(err) => {
                tracing::warn!("log export: the zip is not on the clipboard: {err}");
                false
            }
        };
        tracing::info!("log export: {} ({bytes} bytes)", path.display());
        Ok(LogExport {
            path,
            bytes,
            copied,
        })
    }

    /// Start `fn8.exe`, on the `Start` button of the status "not running".
    pub fn start_recorder(&self) -> AppResult<()> {
        text(crate::system::start_recorder())
    }

    /// Play the save sound at `volume`, on the Play button of the volume setting.
    pub fn play_save_sound(&self, volume: u8) {
        crate::system::play_save_sound(volume);
    }

    /// The programs that run now, for the warning `F8 clash`.
    pub fn running_programs(&self) -> AppResult<Vec<RunningProgram>> {
        text(crate::system::running_programs())
    }

    /// `Run` of Settings > `PC check`: runs the PC check (`crate::pc_check`, within 2 s; after
    /// the run that runs now), keeps it as the last result, sends the event `pc_check` and
    /// returns it.
    pub fn pc_check(&self) -> PcCheck {
        let check = self.checks.run(self.backend());
        send(
            &self.shell,
            AppEvent::Ui(UiEvent::PcCheck {
                check: check.clone(),
            }),
        );
        check
    }

    /// The result of the last PC check (the run at the start of the app, at a game start, or
    /// of `pc_check`), or `None` before the first run ends.
    pub fn last_pc_check(&self) -> Option<PcCheck> {
        self.checks.last()
    }

    /// Runs a PC check on a thread of its own when no check runs, then sends the event
    /// `pc_check`. For the start of the app and a game start.
    fn pc_check_in_background(&self) {
        let shell = Arc::clone(&self.shell);
        crate::pc_check::run_in_background(
            Arc::clone(&self.checks),
            Arc::clone(&self.backend),
            move |event| send(&shell, AppEvent::Ui(event)),
        );
    }

    /// `Open` of a PC check finding: opens one fixed page of the Windows settings
    /// ([`WindowsSettingsPage`]). The user makes the change there; fn8 changes nothing.
    pub fn open_windows_settings(&self, page: WindowsSettingsPage) -> AppResult<()> {
        text(crate::system::open_windows_settings(page))
    }

    /// The scan for the index of Settings > Games: the installed games and the missing folders
    /// of `games.folders`, with the settings of the config file. The screen asks for it when
    /// the section opens and after each change of `games.folders`.
    pub fn scan_games(&self) -> AppResult<GameScan> {
        let config = text(self.backend.read_config())?.games;
        let (scan, view) = crate::games::scan_games(&config, &fn8_games::PcFolders::of_this_pc());
        *self.games.lock().unwrap_or_else(PoisonError::into_inner) = Some(scan);
        Ok(view)
    }

    /// The items of the menu `Add game`: the programs that have a window now and that fn8 does
    /// not record (`fn8_games::GameIndex::offers_to_add`), without the programs of fn8.
    pub fn game_programs(&self) -> AppResult<Vec<GameProgram>> {
        let config = text(self.backend.read_config())?.games;
        let pc = fn8_games::PcFolders::of_this_pc();
        let cached = self
            .games
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let scan = cached.unwrap_or_else(|| crate::games::scan_games(&config, &pc).0);
        let running = text(crate::system::window_programs())?;
        let own = std::env::current_exe().ok();
        Ok(crate::games::add_menu(
            &config,
            scan,
            pc,
            running,
            own.as_deref().and_then(std::path::Path::parent),
        ))
    }

    /// True if `path` can be an entry of `games.folders` (`fn8_games::can_be_library`). The app
    /// refuses another folder with `Not a game folder` and writes nothing.
    pub fn check_game_folder(&self, path: &Path) -> bool {
        fn8_games::can_be_library(&path.to_string_lossy(), &fn8_games::PcFolders::of_this_pc())
    }

    /// The active microphones, for the `Mic device` setting. Opens no microphone.
    pub fn list_input_devices(&self) -> AppResult<Vec<InputDevice>> {
        text(self.backend.list_input_devices())
    }

    /// The row `Mic level` of Settings > Audio asks for the level of the microphone (`on:
    /// true`, every 5 s while the page shows) or stops it (`on: false`). `shown`: the window
    /// is visible and not minimized; the app asks it after it read the config, right before
    /// the meter starts. With the window hidden or minimized, or `Microphone` off,
    /// the stream closes ([`crate::mic_level`]).
    pub fn watch_mic(&self, on: bool, shown: impl FnOnce() -> bool) -> AppResult<()> {
        if !on {
            self.mic.stop();
            return Ok(());
        }
        let audio = match self.backend.read_config() {
            Ok(config) => config.audio,
            Err(err) => {
                self.mic.stop();
                return Err(err.to_string());
            }
        };
        self.mic.ask(
            wanted_microphone(on, shown(), &audio),
            std::time::Instant::now(),
        );
        Ok(())
    }

    /// The graphics cards of the PC with their encoders, for the row `GPU`. Opens no encoder.
    pub fn list_gpus(&self) -> AppResult<Vec<GpuInfo>> {
        text(self.backend.list_gpus())
    }

    /// The Windows folder picker, owned by the window `owner`. `None`: the user cancelled.
    pub fn pick_folder(&self, owner: HWND, start: Option<PathBuf>) -> AppResult<Option<PathBuf>> {
        text(crate::system::pick(
            owner.0 as isize,
            crate::system::PickKind::Folder,
            start,
        ))
    }

    /// The Windows file picker for a program (`*.exe`), owned by the window `owner`. Returns
    /// the full path, for example `D:\Games\osu!\osu!.exe`. `None`: the user cancelled.
    pub fn pick_program(&self, owner: HWND) -> AppResult<Option<PathBuf>> {
        text(crate::system::pick(
            owner.0 as isize,
            crate::system::PickKind::Program,
            None,
        ))
    }
}

/// Run `check_update` through `run(online)`, skipping completely (no `fn8-update.exe` process)
/// when the check is automatic and a game runs.
fn check_update_with(
    backend: &dyn Backend,
    manual: bool,
    run: impl FnOnce(bool) -> Result<Option<UpdateInfo>, BackendError>,
) -> Result<Option<UpdateInfo>, BackendError> {
    let game_runs = !manual
        && backend
            .status()
            .ok()
            .flatten()
            .is_some_and(|status| status.game.is_some());
    if game_runs {
        return Ok(None);
    }
    let updates = backend.read_config()?.updates;
    let online = crate::system::online_check(manual, &updates, false);
    run(online)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};

    use super::*;
    use crate::backend::MockBackend;

    #[test]
    fn automatic_check_update_starts_no_updater_while_a_game_runs() {
        let mock = MockBackend::new();
        // The default mock status has a running game (`Valorant`).
        assert!(mock.status().unwrap().unwrap().game.is_some());

        let spawned = AtomicBool::new(false);
        let result = check_update_with(&mock, false, |_online| {
            spawned.store(true, Ordering::SeqCst);
            Ok(None)
        })
        .unwrap();
        assert!(result.is_none());
        assert!(
            !spawned.load(Ordering::SeqCst),
            "automatic check must not start fn8-update.exe during a game"
        );

        // Manual click on Check still runs online even while a game runs.
        let mut saw_online = None;
        check_update_with(&mock, true, |online| {
            saw_online = Some(online);
            Ok(None)
        })
        .unwrap();
        assert_eq!(saw_online, Some(true));

        // When no game runs, automatic check runs with the configured online setting.
        mock.set_buffer(false).unwrap();
        assert!(mock.status().unwrap().unwrap().game.is_none());
        let mut auto_online = None;
        check_update_with(&mock, false, |online| {
            auto_online = Some(online);
            Ok(None)
        })
        .unwrap();
        assert_eq!(
            auto_online,
            Some(mock.read_config().unwrap().updates.check_online)
        );
    }

    /// `app_info` and the log export of a development build show [`DEV_VERSION`], where the
    /// Tauri app showed the version of `tauri.conf.json`. The two must stay the same.
    #[cfg(feature = "webview")]
    #[test]
    fn the_dev_version_is_the_version_of_tauri_conf() {
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(conf["version"].as_str(), Some(DEV_VERSION));
    }
}
