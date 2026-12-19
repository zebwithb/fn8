//! Tauri commands. Each one calls the active [`Backend`] or a Windows call
//! of [`crate::system`].
//!
//! The commands run on the async runtime (`async` attribute), not on the
//! window thread, so a slow call never freezes the window. Only the
//! drag-out runs on the window thread, because Windows needs it there.

use std::path::PathBuf;
use std::process::ChildStdin;
use std::sync::{Arc, Mutex, PoisonError};

use fn8_subtitles::{ModelState, VoiceInfo};
use fn8_types::config::Config;
use fn8_types::edit::{ClipEdits, Transcript};
use fn8_types::ipc::Status;
use fn8_types::tracks::TrackId;
use tauri::ipc::Response;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

use crate::backend::Backend;
use crate::error::BackendError;
use crate::export_queue::ExportQueue;
use crate::highlights::{HighlightGame, HighlightsUsage};
use crate::log_export::LogExportError;
use crate::mic_level::{MicWatch, wanted_microphone};
use crate::pc_check::{PcCheck, PcChecks, WindowsSettingsPage};
use crate::types::{
    AppInfo, ClipCopy, ClipFilter, DeletedClip, ExportPrediction, ExportPredictionRequest,
    ExportRequest, ExportTarget, GameProgram, GameScan, GpuInfo, HotkeyTestResult, InputDevice,
    LibraryClip, LogExport, QueuedExport, RunningProgram, SpeakerChange, SpeakerEdit, StorageUsage,
    SubtitlesRequest, SubtitlesStart, TestKey, UI_EVENT, UiEvent, UpdateInfo,
};

/// Tauri state that holds the active [`Backend`], its export queue, the version of a finished
/// update, the running update download, and the last scan of the games.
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
}

impl AppState {
    /// Wrap a [`Backend`] for Tauri state management. `updated`: the version
    /// that `fn8-update.exe` just installed (`--updated <version>`).
    pub fn new(backend: Arc<dyn Backend>, updated: Option<String>) -> Self {
        Self {
            exports: ExportQueue::new(Arc::clone(&backend)),
            backend,
            updated: Mutex::new(updated),
            download: Mutex::new(None),
            games: Mutex::new(None),
            auto_before_remove: Mutex::new(false),
        }
    }

    /// The active [`Backend`].
    pub fn backend(&self) -> &dyn Backend {
        self.backend.as_ref()
    }

    /// The export queue of the app.
    pub fn exports(&self) -> &ExportQueue {
        &self.exports
    }

    /// The installed version of a finished update, once; then `None`.
    pub fn take_updated(&self) -> Option<String> {
        self.updated
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }
}

/// Command result: the frontend receives the error text.
type CommandResult<T> = Result<T, String>;

fn text<T>(result: Result<T, BackendError>) -> CommandResult<T> {
    result.map_err(|err| err.to_string())
}

/// Current recorder status. `null`: the recorder is not running.
#[tauri::command(async)]
pub fn get_status(state: State<'_, AppState>) -> CommandResult<Option<Status>> {
    text(state.backend().status())
}

/// Turn the ring buffer on or off.
#[tauri::command(async)]
pub fn set_buffer(state: State<'_, AppState>, on: bool) -> CommandResult<Status> {
    let status = text(state.backend().set_buffer(on))?;
    state.exports().wake();
    Ok(status)
}

/// Select the state of the buffer: `off`, `auto` or `on` (`Request::SetBufferMode`).
#[tauri::command(async)]
pub fn set_buffer_mode(
    state: State<'_, AppState>,
    mode: fn8_types::config::BufferMode,
) -> CommandResult<Status> {
    let status = text(state.backend().set_buffer_mode(mode))?;
    state.exports().wake();
    Ok(status)
}

/// Save a clip now.
#[tauri::command(async)]
pub fn save_now(state: State<'_, AppState>) -> CommandResult<()> {
    text(state.backend().save_now())
}

/// Wait for one press of `key`: the save key, the long key, the push-to-talk key or the mark
/// key. The recorder does not save or mark on it.
#[tauri::command(async)]
pub fn test_hotkey(state: State<'_, AppState>, key: TestKey) -> CommandResult<HotkeyTestResult> {
    text(state.backend().test_hotkey(key))
}

/// True if the first-run screen must show.
#[tauri::command(async)]
pub fn is_first_run(state: State<'_, AppState>) -> CommandResult<bool> {
    text(state.backend().is_first_run())
}

/// Finish the first run with the chosen size limit in bytes.
#[tauri::command(async)]
pub fn complete_first_run(state: State<'_, AppState>, limit_bytes: u64) -> CommandResult<Config> {
    text(state.backend().complete_first_run(limit_bytes))
}

/// Clips that match `filter`, in its sort order: one card for each clip.
#[tauri::command(async)]
pub fn list_clips(
    state: State<'_, AppState>,
    filter: Option<ClipFilter>,
) -> CommandResult<Vec<LibraryClip>> {
    text(state.backend().list_clips(&filter.unwrap_or_default()))
}

/// One clip card by its path, or `null` when the clip is not in the library.
#[tauri::command(async)]
pub fn get_clip(state: State<'_, AppState>, path: PathBuf) -> CommandResult<Option<LibraryClip>> {
    match state.backend().clip(&path) {
        Ok(clip) => Ok(Some(clip)),
        Err(BackendError::NotFound(_)) => Ok(None),
        Err(err) => Err(err.to_string()),
    }
}

/// Clip folder usage and storage cap.
#[tauri::command(async)]
pub fn get_storage_usage(state: State<'_, AppState>) -> CommandResult<StorageUsage> {
    text(state.backend().storage_usage())
}

/// Set or clear the favorite flag of a clip.
#[tauri::command(async)]
pub fn set_favorite(
    state: State<'_, AppState>,
    path: PathBuf,
    favorite: bool,
) -> CommandResult<LibraryClip> {
    text(state.backend().set_favorite(&path, favorite))
}

/// Set or clear the title of a clip.
#[tauri::command(async)]
pub fn set_title(
    state: State<'_, AppState>,
    path: PathBuf,
    title: Option<String>,
) -> CommandResult<LibraryClip> {
    text(state.backend().set_title(&path, title))
}

/// Give a clip file a new name (without extension).
#[tauri::command(async)]
pub fn rename_clip(
    state: State<'_, AppState>,
    path: PathBuf,
    new_stem: String,
) -> CommandResult<LibraryClip> {
    text(state.backend().rename_clip(&path, &new_stem))
}

/// Send a clip to the recycler.
#[tauri::command(async)]
pub fn delete_clip(state: State<'_, AppState>, path: PathBuf) -> CommandResult<DeletedClip> {
    text(state.backend().delete_clip(&path))
}

/// Restore the clip that `delete_clip` removed.
#[tauri::command(async)]
pub fn undo_delete(state: State<'_, AppState>, path: PathBuf) -> CommandResult<LibraryClip> {
    text(state.backend().undo_delete(&path))
}

/// Put clip files on the clipboard: each clip as its current version.
#[tauri::command(async)]
pub fn copy_to_clipboard(state: State<'_, AppState>, paths: Vec<PathBuf>) -> CommandResult<()> {
    text(state.backend().copy_to_clipboard(&paths))
}

/// `Copy` of the editor (Ctrl+C): the clip in its current state goes to the clipboard at once,
/// or a `Save` of its edits with a copy joins the export queue (the job ID). `target`: the
/// target that the editor shows, for that `Save`; `null`: the target of the last export.
#[tauri::command(async)]
pub fn copy_clip(
    state: State<'_, AppState>,
    path: PathBuf,
    target: Option<ExportTarget>,
) -> CommandResult<ClipCopy> {
    text(state.exports().copy_clip(&path, target))
}

/// `Original`: the `Save` jobs of the clip stop, its edited version goes to the recycler, and
/// the clipboard follows the clip; the edits stay.
#[tauri::command(async)]
pub fn revert_to_original(state: State<'_, AppState>, path: PathBuf) -> CommandResult<LibraryClip> {
    text(state.exports().revert_to_original(&path))
}

/// Start an OS drag-out of clip files. The frontend calls this from
/// `dragstart` while the mouse button is down.
#[tauri::command(async)]
pub fn start_drag(
    window: WebviewWindow,
    state: State<'_, AppState>,
    paths: Vec<PathBuf>,
) -> CommandResult<()> {
    let files = text(state.backend().start_drag(&paths))?;
    crate::drag::start(&window, files)
}

/// Show `path` (a folder, or a file in its folder) in File Explorer.
#[tauri::command(async)]
pub fn open_folder(state: State<'_, AppState>, path: PathBuf) -> CommandResult<()> {
    text(state.backend().open_folder(&path))
}

/// The cap meter and `Expires next` of the list `Highlights`.
#[tauri::command(async)]
pub fn highlights_usage(state: State<'_, AppState>) -> CommandResult<HighlightsUsage> {
    text(state.backend().highlights_usage())
}

/// `Keep` (K): the clip moves from the list `Highlights` to the list `Clips`. The card at its
/// new path.
#[tauri::command(async)]
pub fn keep_clip(state: State<'_, AppState>, path: PathBuf) -> CommandResult<LibraryClip> {
    text(state.backend().keep_clip(&path))
}

/// `Undo` of `Keep`: the clip goes back into the list `Highlights`. The card at its new path.
#[tauri::command(async)]
pub fn unkeep_clip(state: State<'_, AppState>, path: PathBuf) -> CommandResult<LibraryClip> {
    text(state.backend().unkeep_clip(&path))
}

/// The user selected a clip: no newer clip replaces it. `clip not found`: the clip is gone.
#[tauri::command(async)]
pub fn touch_clip(state: State<'_, AppState>, path: PathBuf) -> CommandResult<()> {
    text(state.backend().touch_clip(&path))
}

/// The editor opens a clip: touch it and hold its file until `release_clip`.
#[tauri::command(async)]
pub fn hold_clip(state: State<'_, AppState>, path: PathBuf) -> CommandResult<()> {
    text(state.backend().hold_clip(&path))
}

/// The editor closed a clip: end its hold.
#[tauri::command(async)]
pub fn release_clip(state: State<'_, AppState>, path: PathBuf) {
    state.backend().release_clip(&path);
}

/// The games with a detector and the kinds that each detector gives.
#[tauri::command(async)]
pub fn highlight_games(state: State<'_, AppState>) -> Vec<HighlightGame> {
    state.backend().highlight_games()
}

/// Read the config.
#[tauri::command(async)]
pub fn read_config(state: State<'_, AppState>) -> CommandResult<Config> {
    text(state.backend().read_config())
}

/// Write the config. A new clip folder joins the asset protocol scope, so
/// the player can load clips from it. The export queue looks at `Wait for game` again.
#[tauri::command(async)]
pub fn write_config(
    window: WebviewWindow,
    state: State<'_, AppState>,
    config: Config,
) -> CommandResult<Config> {
    let saved = text(state.backend().write_config(&config))?;
    state.exports().wake();
    let folder = state.backend().clip_folder();
    window
        .asset_protocol_scope()
        .allow_directory(&folder, true)
        .map_err(|err| err.to_string())?;
    Ok(saved)
}

/// Predicted size and output format of an export.
#[tauri::command(async)]
pub fn predict_export(
    state: State<'_, AppState>,
    request: ExportPredictionRequest,
) -> CommandResult<ExportPrediction> {
    text(state.backend().predict_export(&request))
}

/// Add an export (a re-encode to a size target, or a keyframe copy) to the export queue and
/// return its job ID at once. A request that fails its check joins no queue: the error text.
#[tauri::command(async)]
pub fn queue_export(state: State<'_, AppState>, request: ExportRequest) -> CommandResult<u64> {
    text(state.exports().add(request))
}

/// The jobs of the export queue, oldest first.
#[tauri::command(async)]
pub fn export_jobs(state: State<'_, AppState>) -> Vec<QueuedExport> {
    state.exports().list()
}

/// Cancel one export job: a queued job never runs, a running job stops within 1 s.
#[tauri::command(async)]
pub fn cancel_export_job(state: State<'_, AppState>, id: u64) {
    state.exports().cancel(id);
}

/// Remove the finished export jobs. The running and the queued jobs stay.
#[tauri::command(async)]
pub fn clear_finished_exports(state: State<'_, AppState>) {
    state.exports().clear_finished();
}

/// `Retry` of a failed or cancelled job: the same request with the config of its first add
/// joins the end of the queue as a new job. Returns the new job ID.
#[tauri::command(async)]
pub fn retry_export_job(state: State<'_, AppState>, id: u64) -> CommandResult<u64> {
    text(state.exports().retry(id))
}

/// `Run now`: the jobs that wait now start in their turn, also while a game records with
/// `Wait for game` on.
#[tauri::command(async)]
pub fn run_exports_now(state: State<'_, AppState>) {
    state.exports().run_now();
}

/// True when the Smooth export can run (its helper files are present).
#[tauri::command(async)]
pub fn smooth_available(state: State<'_, AppState>) -> bool {
    state.backend().smooth_available()
}

/// The state of the speech model (WP-SB2): `none`, `downloading`, `failed` or `ready`.
#[tauri::command(async)]
pub fn subtitle_model(state: State<'_, AppState>) -> ModelState {
    state.backend().subtitle_model()
}

/// `Download` or `Retry` of the speech model. Its progress comes as the event
/// `subtitle_model`.
#[tauri::command(async)]
pub fn download_subtitle_model(state: State<'_, AppState>) -> ModelState {
    state.backend().download_subtitle_model()
}

/// `Cancel` of the model download: its `.part` files are deleted.
#[tauri::command(async)]
pub fn cancel_subtitle_model_download(state: State<'_, AppState>) {
    state.backend().cancel_subtitle_model_download();
}

/// `Remove` of the speech model (Settings > Subtitles): the model goes away, its files after
/// 8 s, and `Auto subtitles` goes off (section 18.10 rule 7).
#[tauri::command(async)]
pub fn remove_subtitle_model(state: State<'_, AppState>) -> CommandResult<ModelState> {
    let backend = state.backend();
    let model = text(backend.remove_subtitle_model())?;
    let mut config = text(backend.read_config())?;
    let was_on = config.subtitles.auto;
    if was_on {
        config.subtitles.auto = false;
        text(backend.write_config(&config))?;
    }
    *state
        .auto_before_remove
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = was_on;
    Ok(model)
}

/// `Undo` of `Remove` within 8 s: the model is ready again, and `Auto subtitles` is on again
/// when `Remove` turned it off.
#[tauri::command(async)]
pub fn undo_remove_subtitle_model(state: State<'_, AppState>) -> CommandResult<ModelState> {
    let backend = state.backend();
    let model = text(backend.undo_remove_subtitle_model())?;
    let was_on = std::mem::take(
        &mut *state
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
#[tauri::command(async)]
pub fn start_subtitles(
    state: State<'_, AppState>,
    request: SubtitlesRequest,
) -> CommandResult<SubtitlesStart> {
    text(state.exports().start_subtitles(request))
}

/// The transcript of a clip, kept outside its edits. `null`: no subtitles job ended for it.
/// With the voice split (WP-SB4): `split` has the speakers, their speech segments and the
/// count of the voices found.
#[tauri::command(async)]
pub fn clip_transcript(
    state: State<'_, AppState>,
    path: PathBuf,
) -> CommandResult<Option<Transcript>> {
    text(state.backend().transcript(&path))
}

/// The state of the voice model (WP-SB4): `none`, `downloading`, `failed` or `ready`.
#[tauri::command(async)]
pub fn voice_model(state: State<'_, AppState>) -> ModelState {
    state.backend().voice_model()
}

/// `Download` or `Retry` of the voice model. Its progress comes as the event `voice_model`.
#[tauri::command(async)]
pub fn download_voice_model(state: State<'_, AppState>) -> ModelState {
    state.backend().download_voice_model()
}

/// `Cancel` of the voice model download: its `.part` files are deleted.
#[tauri::command(async)]
pub fn cancel_voice_model_download(state: State<'_, AppState>) {
    state.backend().cancel_voice_model_download();
}

/// `Remove` of the voice model (Settings > Subtitles): it goes away, its files after 8 s.
/// Each clip keeps its speakers; a subtitles job then makes the lines with no voice split.
#[tauri::command(async)]
pub fn remove_voice_model(state: State<'_, AppState>) -> CommandResult<ModelState> {
    text(state.backend().remove_voice_model())
}

/// `Undo` of `Remove` of the voice model within 8 s.
#[tauri::command(async)]
pub fn undo_remove_voice_model(state: State<'_, AppState>) -> CommandResult<ModelState> {
    text(state.backend().undo_remove_voice_model())
}

/// `Split voices`: the voice split of the clip again, as a job of the queue (kind
/// `split_voices`). Returns the job ID. Errors: no voice model, no subtitles, no `Discord`
/// or `Mix` track.
#[tauri::command(async)]
pub fn split_voices(state: State<'_, AppState>, request: SubtitlesRequest) -> CommandResult<u64> {
    text(state.exports().split_voices(request))
}

/// One change of the speakers (the keys 1 to 7, `New`, `Merge into`, `Split`, a name, `Not
/// Mira`, `Hide`, `Show only`, a color). Returns the new edits and the line to select;
/// stores nothing: the editor stores the edits as 1 step of `Undo` with `set_clip_edits`.
#[tauri::command(async)]
pub fn edit_speakers(
    state: State<'_, AppState>,
    path: PathBuf,
    edits: ClipEdits,
    change: SpeakerChange,
) -> CommandResult<SpeakerEdit> {
    text(crate::speakers::edit_speakers(
        state.backend(),
        &path,
        edits,
        change,
    ))
}

/// The list `Voices` (Settings > Subtitles, and the names below a name that the user
/// types): the owner first, then A to Z. No voice prints.
#[tauri::command(async)]
pub fn list_voices(state: State<'_, AppState>) -> Vec<VoiceInfo> {
    state.backend().voices().list()
}

/// A new name for a stored voice. Returns false when the voice does not exist.
#[tauri::command(async)]
pub fn rename_voice(state: State<'_, AppState>, id: String, name: String) -> CommandResult<bool> {
    let name = text(fn8_subtitles::speakers::clean_name(&name).map_err(BackendError::from))?
        .ok_or_else(|| "a voice needs a name".to_string())?;
    text(
        state
            .backend()
            .voices()
            .rename(&id, &name)
            .map_err(BackendError::from),
    )
}

/// The cross of a row of `Voices`: the voice and its prints go away. `Undo` within 8 s:
/// `undo_remove_voices`. Each clip keeps the names of its speakers. Returns the count.
#[tauri::command(async)]
pub fn remove_voice(state: State<'_, AppState>, id: String) -> CommandResult<usize> {
    text(
        state
            .backend()
            .voices()
            .remove(&[id])
            .map_err(BackendError::from),
    )
}

/// `Remove all` of the list `Voices`: each voice, also the owner's. Returns the count.
#[tauri::command(async)]
pub fn remove_all_voices(state: State<'_, AppState>) -> CommandResult<usize> {
    text(
        state
            .backend()
            .voices()
            .remove(&[])
            .map_err(BackendError::from),
    )
}

/// `Undo` of the last `Remove` or `Remove all` of voices within 8 s. Returns the count of
/// voices that came back.
#[tauri::command(async)]
pub fn undo_remove_voices(state: State<'_, AppState>) -> CommandResult<usize> {
    text(
        state
            .backend()
            .voices()
            .undo_remove()
            .map_err(BackendError::from),
    )
}

/// The font families of Windows, A to Z, each with `bold`, for the select `Font`.
#[tauri::command(async)]
pub fn font_families() -> CommandResult<Vec<fn8_export::FontFamily>> {
    fn8_export::font_families().map_err(|err| err.to_string())
}

/// The version, the git commit and the config file, for the Settings screen.
/// An installed app reads them from its `version.json`.
#[tauri::command(async)]
pub fn app_info(window: WebviewWindow, state: State<'_, AppState>) -> AppInfo {
    let (version, sha) = match crate::system::installed_version() {
        Some((version, sha)) => (version, Some(sha)),
        None => (window.package_info().version.to_string(), None),
    };
    AppInfo {
        version,
        sha,
        config_path: state.backend().config_path(),
    }
}

/// The stored edits of a clip, or `null`. A speaker with no line goes away (the editor
/// closed the clip, `design/v2/spec.md` section 22.6 rule 3), except the owner.
#[tauri::command(async)]
pub fn get_clip_edits(
    state: State<'_, AppState>,
    path: PathBuf,
) -> CommandResult<Option<ClipEdits>> {
    text(crate::speakers::edits_for_editor(state.backend(), &path))
}

/// Store the edits of a clip (`null`: no edits). The editor saves them while the user edits.
/// With `Remember voices` on, the voices get the prints of the named speakers of the clip.
#[tauri::command(async)]
pub fn set_clip_edits(
    state: State<'_, AppState>,
    path: PathBuf,
    edits: Option<ClipEdits>,
) -> CommandResult<()> {
    text(crate::speakers::store_edits(
        state.backend(),
        &path,
        edits.as_ref(),
    ))
}

/// The waveform of one track: `columns` pairs `[peak_db, rms_db]`.
#[tauri::command(async)]
pub fn track_levels(
    state: State<'_, AppState>,
    path: PathBuf,
    track: TrackId,
    columns: usize,
) -> CommandResult<Vec<(f32, f32)>> {
    text(state.backend().track_levels(&path, track, columns))
}

/// The waveform of the mixed audio inside an older clip without a tracks file: `columns` pairs
/// `[peak_db, rms_db]`.
#[tauri::command(async)]
pub fn mix_levels(
    state: State<'_, AppState>,
    path: PathBuf,
    columns: usize,
) -> CommandResult<Vec<(f32, f32)>> {
    text(state.backend().mix_levels(&path, columns))
}

/// The decoded sound of one track as raw bytes ([`crate::TrackAudio::to_bytes`]): the
/// frontend receives an `ArrayBuffer`.
#[tauri::command(async)]
pub fn decode_track(
    state: State<'_, AppState>,
    path: PathBuf,
    track: TrackId,
) -> CommandResult<Response> {
    let audio = text(state.backend().decode_track(&path, track))?;
    Ok(Response::new(audio.to_bytes()))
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

/// The newest version that is newer than the installed one, or `null`: a
/// complete package in the local update or download folder, and when the
/// check goes online ([`crate::system::online_check`]) the newest signed
/// release on GitHub. The window asks at the start and once an hour
/// (`manual` false) and on a click of `Check` (`manual` true). Automatic
/// checks run no update work while a game runs.
#[tauri::command(async)]
pub fn check_update(state: State<'_, AppState>, manual: bool) -> CommandResult<Option<UpdateInfo>> {
    text(check_update_with(
        state.backend(),
        manual,
        crate::system::check_update,
    ))
}

/// `Install` of the info bar `Update ready`. `online` (the release on GitHub):
/// first downloads the changed files, with the event `update_progress`; a
/// failed or cancelled download changes nothing. Then it starts
/// `fn8-update.exe` for the newest verified package and exits, so the updater
/// can replace the files.
#[tauri::command(async)]
pub fn install_update(
    app: AppHandle,
    state: State<'_, AppState>,
    online: bool,
) -> CommandResult<()> {
    if online {
        let package = text(crate::system::download_update(
            &state.download,
            |done_bytes, total_bytes| {
                let event = UiEvent::UpdateProgress {
                    done_bytes,
                    total_bytes,
                };
                if let Err(err) = app.emit(UI_EVENT, event) {
                    tracing::warn!("cannot send the download progress to the window: {err}");
                }
            },
        ))?;
        tracing::info!("downloaded and verified {}", package.display());
    }
    let update = text(crate::system::install_update())?;
    tracing::info!(
        "fn8-update installs {} and starts fn8 again",
        update.version
    );
    app.exit(0);
    Ok(())
}

/// `Cancel` of the download of `Install`: the download stops and changes nothing.
#[tauri::command(async)]
pub fn cancel_update(state: State<'_, AppState>) {
    crate::system::cancel_download(&state.download);
}

/// The version that the update installed (`fn8-ui.exe --updated <version>`),
/// once: the window opens Settings > App with the snackbar `Updated`.
#[tauri::command(async)]
pub fn take_updated(state: State<'_, AppState>) -> Option<String> {
    state.take_updated()
}

/// Square corners and the title bar colors for the dark or the light theme.
#[tauri::command]
pub fn set_frame_theme(window: WebviewWindow, dark: bool) -> CommandResult<()> {
    crate::window::apply_frame_style(&window, dark)
}

/// Open the config file in the program that Windows uses for `.toml`.
#[tauri::command(async)]
pub fn open_config(state: State<'_, AppState>) -> CommandResult<()> {
    let path = state
        .backend()
        .config_path()
        .ok_or_else(|| "this backend has no config file".to_string())?;
    text(crate::system::open_with_default_program(&path))
}

/// The log folder of fn8 (`%LOCALAPPDATA%\fn8\logs`), for the row `Logs` of Settings > App.
/// The path is not scrubbed: it is for the screen of the user.
#[tauri::command(async)]
pub fn log_folder() -> CommandResult<PathBuf> {
    crate::app_log::folder().ok_or_else(|| "LOCALAPPDATA is not set".to_string())
}

/// Open the log folder in File Explorer. It is made first when it does not exist.
#[tauri::command(async)]
pub fn open_log_folder() -> CommandResult<()> {
    let folder = log_folder()?;
    std::fs::create_dir_all(&folder).map_err(|err| err.to_string())?;
    text(crate::system::show_in_explorer(&folder))
}

/// `Export` of the row `Logs`: writes `fn8-logs-<YYYY-MM-DD-HHMMSS>.zip` into the Downloads
/// folder (`crate::log_export`; the user name and the PC name become `<user>` and `<pc>`),
/// puts it on the clipboard as a file, and returns its path and size. A clipboard that does
/// not take the zip is no failure: `copied` is `false`. A failed export leaves no part of a
/// zip, does not touch the clipboard, and names its kind ([`LogExportError`]). It also works
/// while the recorder does not run (`status.json` is `null`). It runs a PC check for the
/// section `PC check` of `summary.txt` and `pc_check.json`, and sends its event `pc_check`.
#[tauri::command(async)]
pub fn export_logs(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<LogExport, LogExportError> {
    let log_dir = crate::app_log::folder();
    let downloads = crate::pc_facts::downloads_folder().ok_or(LogExportError::NoAccess)?;
    let version = match crate::system::installed_version() {
        Some((version, sha)) => format!("{version} ({sha})"),
        None => format!("{} (development build)", app.package_info().version),
    };
    // The recorder may not run: the zip then says so.
    let status = state.backend().status().unwrap_or_else(|err| {
        tracing::warn!("log export: no recorder status: {err}");
        None
    });
    let config_path = state.backend().config_path();
    let (now_unix_s, offset_min) = crate::pc_facts::now_and_offset();
    let input = crate::log_export::ExportInput {
        log_dir: log_dir.as_deref(),
        config_path: config_path.as_deref(),
        system: crate::pc_facts::PcFacts::read(version.clone()).text(),
        status,
        pc_check: Some(run_pc_check(&app, &state)),
        version,
        now_unix_s,
        offset_min,
        scrubber: crate::log_export::Scrubber::from_env(
            &state
                .backend()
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
#[tauri::command(async)]
pub fn start_recorder() -> CommandResult<()> {
    text(crate::system::start_recorder())
}

/// Play the save sound at `volume`, on the Play button of the volume setting.
#[tauri::command(async)]
pub fn play_save_sound(volume: u8) {
    crate::system::play_save_sound(volume);
}

/// The programs that run now, for the warning `F8 clash`.
#[tauri::command(async)]
pub fn running_programs() -> CommandResult<Vec<RunningProgram>> {
    text(crate::system::running_programs())
}

/// `Run` of Settings > `PC check`: runs the PC check (`crate::pc_check`, within 2 s; after the
/// run that runs now), keeps it as the last result, sends the event `pc_check` and returns it.
#[tauri::command(async)]
pub fn pc_check(app: AppHandle, state: State<'_, AppState>) -> PcCheck {
    run_pc_check(&app, &state)
}

/// The result of the last PC check (the run at the start of the app, at a game start, or of
/// `pc_check`), or `null` before the first run ends.
#[tauri::command(async)]
pub fn last_pc_check(checks: State<'_, PcChecks>) -> Option<PcCheck> {
    checks.last()
}

/// `Open` of a PC check finding: opens one fixed page of the Windows settings
/// ([`WindowsSettingsPage`]). The user makes the change there; fn8 changes nothing.
#[tauri::command(async)]
pub fn open_windows_settings(page: WindowsSettingsPage) -> CommandResult<()> {
    text(crate::system::open_windows_settings(page))
}

/// Runs the PC check, keeps it and sends the event `pc_check`.
fn run_pc_check(app: &AppHandle, state: &AppState) -> PcCheck {
    let check = app.state::<PcChecks>().run(state.backend());
    if let Err(err) = app.emit(
        UI_EVENT,
        UiEvent::PcCheck {
            check: check.clone(),
        },
    ) {
        tracing::warn!("cannot send the PC check to the window: {err}");
    }
    check
}

/// The scan for the index of Settings > Games: the installed games and the missing folders of
/// `games.folders`, with the settings of the config file. The screen asks for it when the
/// section opens and after each change of `games.folders`.
#[tauri::command(async)]
pub fn scan_games(state: State<'_, AppState>) -> CommandResult<GameScan> {
    let config = text(state.backend().read_config())?.games;
    let (scan, view) = crate::games::scan_games(&config, &fn8_games::PcFolders::of_this_pc());
    *state.games.lock().unwrap_or_else(PoisonError::into_inner) = Some(scan);
    Ok(view)
}

/// The items of the menu `Add game`: the programs that have a window now and that fn8 does
/// not record (`fn8_games::GameIndex::offers_to_add`), without the programs of fn8.
#[tauri::command(async)]
pub fn game_programs(state: State<'_, AppState>) -> CommandResult<Vec<GameProgram>> {
    let config = text(state.backend().read_config())?.games;
    let pc = fn8_games::PcFolders::of_this_pc();
    let cached = state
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
#[tauri::command(async)]
pub fn check_game_folder(path: PathBuf) -> bool {
    fn8_games::can_be_library(&path.to_string_lossy(), &fn8_games::PcFolders::of_this_pc())
}

/// The active microphones, for the `Mic device` setting. Opens no microphone.
#[tauri::command(async)]
pub fn list_input_devices(state: State<'_, AppState>) -> CommandResult<Vec<InputDevice>> {
    text(state.backend().list_input_devices())
}

/// The row `Mic level` of Settings > Audio asks for the level of the microphone (`on: true`,
/// every 5 s while the page shows) or stops it (`on: false`). With the window hidden or
/// minimized, or `Microphone` off, the stream closes ([`crate::mic_level`]).
#[tauri::command(async)]
pub fn watch_mic(
    window: WebviewWindow,
    state: State<'_, AppState>,
    mic: State<'_, MicWatch>,
    on: bool,
) -> CommandResult<()> {
    if !on {
        mic.stop();
        return Ok(());
    }
    let audio = match state.backend().read_config() {
        Ok(config) => config.audio,
        Err(err) => {
            mic.stop();
            return Err(err.to_string());
        }
    };
    let shown = window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(true);
    mic.ask(
        wanted_microphone(on, shown, &audio),
        std::time::Instant::now(),
    );
    Ok(())
}

/// The graphics cards of the PC with their encoders, for the row `GPU`. Opens no encoder.
#[tauri::command(async)]
pub fn list_gpus(state: State<'_, AppState>) -> CommandResult<Vec<GpuInfo>> {
    text(state.backend().list_gpus())
}

/// The Windows folder picker. `null`: the user cancelled.
#[tauri::command(async)]
pub fn pick_folder(
    window: WebviewWindow,
    start: Option<PathBuf>,
) -> CommandResult<Option<PathBuf>> {
    let owner = window.hwnd().map_err(|err| err.to_string())?.0 as isize;
    text(crate::system::pick(
        owner,
        crate::system::PickKind::Folder,
        start,
    ))
}

/// The Windows file picker for a program (`*.exe`). Returns the full path,
/// for example `D:\Games\osu!\osu!.exe`. `null`: the user cancelled.
#[tauri::command(async)]
pub fn pick_program(window: WebviewWindow) -> CommandResult<Option<PathBuf>> {
    let owner = window.hwnd().map_err(|err| err.to_string())?.0 as isize;
    text(crate::system::pick(
        owner,
        crate::system::PickKind::Program,
        None,
    ))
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
}
