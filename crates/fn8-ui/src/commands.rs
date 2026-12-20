//! Tauri commands (feature `webview`). Each one is 1 call of [`AppState`] (or of the window
//! calls [`crate::window`] and [`crate::drag`]): the arguments in, the result out.
//!
//! The commands run on the async runtime (`async` attribute), not on the
//! window thread, so a slow call never freezes the window. Only the
//! drag-out runs on the window thread, because Windows needs it there.

use std::path::PathBuf;
use std::sync::Arc;

use fn8_subtitles::{ModelState, VoiceInfo};
use fn8_types::config::Config;
use fn8_types::edit::{ClipEdits, Transcript};
use fn8_types::ipc::Status;
use fn8_types::tracks::TrackId;
use tauri::ipc::Response;
use tauri::{Manager, State, WebviewWindow};

use crate::app::{AppResult, AppState};
use crate::highlights::{HighlightGame, HighlightsUsage};
use crate::log_export::LogExportError;
use crate::pc_check::{PcCheck, WindowsSettingsPage};
use crate::types::{
    AppInfo, ClipCopy, ClipFilter, DeletedClip, ExportPrediction, ExportPredictionRequest,
    ExportRequest, ExportTarget, GameProgram, GameScan, GpuInfo, HotkeyTestResult, InputDevice,
    LibraryClip, LogExport, QueuedExport, RunningProgram, SpeakerChange, SpeakerEdit, StorageUsage,
    SubtitlesRequest, SubtitlesStart, TestKey, UpdateInfo,
};

/// The state of the commands.
type App<'a> = State<'a, Arc<AppState>>;

/// The handle of `window`, for the window calls.
fn hwnd(window: &WebviewWindow) -> AppResult<windows::Win32::Foundation::HWND> {
    window.hwnd().map_err(|err| err.to_string())
}

/// Current recorder status. `null`: the recorder is not running.
#[tauri::command(async)]
pub fn get_status(state: App<'_>) -> AppResult<Option<Status>> {
    state.get_status()
}

/// Turn the ring buffer on or off.
#[tauri::command(async)]
pub fn set_buffer(state: App<'_>, on: bool) -> AppResult<Status> {
    state.set_buffer(on)
}

/// Select the state of the buffer: `off`, `auto` or `on` (`Request::SetBufferMode`).
#[tauri::command(async)]
pub fn set_buffer_mode(state: App<'_>, mode: fn8_types::config::BufferMode) -> AppResult<Status> {
    state.set_buffer_mode(mode)
}

/// Save a clip now.
#[tauri::command(async)]
pub fn save_now(state: App<'_>) -> AppResult<()> {
    state.save_now()
}

/// Wait for one press of `key`: the save key, the long key, the push-to-talk key or the mark
/// key. The recorder does not save or mark on it.
#[tauri::command(async)]
pub fn test_hotkey(state: App<'_>, key: TestKey) -> AppResult<HotkeyTestResult> {
    state.test_hotkey(key)
}

/// True if the first-run screen must show.
#[tauri::command(async)]
pub fn is_first_run(state: App<'_>) -> AppResult<bool> {
    state.is_first_run()
}

/// Finish the first run with the chosen size limit in bytes.
#[tauri::command(async)]
pub fn complete_first_run(state: App<'_>, limit_bytes: u64) -> AppResult<Config> {
    state.complete_first_run(limit_bytes)
}

/// Clips that match `filter`, in its sort order: one card for each clip.
#[tauri::command(async)]
pub fn list_clips(state: App<'_>, filter: Option<ClipFilter>) -> AppResult<Vec<LibraryClip>> {
    state.list_clips(filter)
}

/// One clip card by its path, or `null` when the clip is not in the library.
#[tauri::command(async)]
pub fn get_clip(state: App<'_>, path: PathBuf) -> AppResult<Option<LibraryClip>> {
    state.get_clip(&path)
}

/// Clip folder usage and storage cap.
#[tauri::command(async)]
pub fn get_storage_usage(state: App<'_>) -> AppResult<StorageUsage> {
    state.get_storage_usage()
}

/// Set or clear the favorite flag of a clip.
#[tauri::command(async)]
pub fn set_favorite(state: App<'_>, path: PathBuf, favorite: bool) -> AppResult<LibraryClip> {
    state.set_favorite(&path, favorite)
}

/// Set or clear the title of a clip.
#[tauri::command(async)]
pub fn set_title(state: App<'_>, path: PathBuf, title: Option<String>) -> AppResult<LibraryClip> {
    state.set_title(&path, title)
}

/// Give a clip file a new name (without extension).
#[tauri::command(async)]
pub fn rename_clip(state: App<'_>, path: PathBuf, new_stem: String) -> AppResult<LibraryClip> {
    state.rename_clip(&path, &new_stem)
}

/// Send a clip to the recycler.
#[tauri::command(async)]
pub fn delete_clip(state: App<'_>, path: PathBuf) -> AppResult<DeletedClip> {
    state.delete_clip(&path)
}

/// Restore the clip that `delete_clip` removed.
#[tauri::command(async)]
pub fn undo_delete(state: App<'_>, path: PathBuf) -> AppResult<LibraryClip> {
    state.undo_delete(&path)
}

/// Put clip files on the clipboard: each clip as its current version.
#[tauri::command(async)]
pub fn copy_to_clipboard(state: App<'_>, paths: Vec<PathBuf>) -> AppResult<()> {
    state.copy_to_clipboard(&paths)
}

/// `Copy` of the editor (Ctrl+C), [`AppState::copy_clip`].
#[tauri::command(async)]
pub fn copy_clip(
    state: App<'_>,
    path: PathBuf,
    target: Option<ExportTarget>,
) -> AppResult<ClipCopy> {
    state.copy_clip(&path, target)
}

/// `Original`, [`AppState::revert_to_original`].
#[tauri::command(async)]
pub fn revert_to_original(state: App<'_>, path: PathBuf) -> AppResult<LibraryClip> {
    state.revert_to_original(&path)
}

/// Start an OS drag-out of clip files. The frontend calls this from
/// `dragstart` while the mouse button is down. The files come from [`AppState::start_drag`];
/// the drag loop ([`crate::drag::drag_files`]) runs on the window thread and ends when the user
/// drops or cancels.
#[tauri::command(async)]
pub fn start_drag(window: WebviewWindow, state: App<'_>, paths: Vec<PathBuf>) -> AppResult<()> {
    let files = state.start_drag(&paths)?;
    // The raw handle crosses to the window thread as an integer, because
    // `HWND` holds a pointer and is not `Send`.
    let hwnd = hwnd(&window)?.0 as isize;
    window
        .run_on_main_thread(move || {
            let hwnd = windows::Win32::Foundation::HWND(hwnd as *mut _);
            if let Err(err) = crate::drag::drag_files(hwnd, &files) {
                tracing::warn!("drag-out of {} file(s) failed: {err}", files.len());
            }
        })
        .map_err(|err| err.to_string())
}

/// Show `path` (a folder, or a file in its folder) in File Explorer.
#[tauri::command(async)]
pub fn open_folder(state: App<'_>, path: PathBuf) -> AppResult<()> {
    state.open_folder(&path)
}

/// The cap meter and `Expires next` of the list `Highlights`.
#[tauri::command(async)]
pub fn highlights_usage(state: App<'_>) -> AppResult<HighlightsUsage> {
    state.highlights_usage()
}

/// `Keep` (K), [`AppState::keep_clip`].
#[tauri::command(async)]
pub fn keep_clip(state: App<'_>, path: PathBuf) -> AppResult<LibraryClip> {
    state.keep_clip(&path)
}

/// `Undo` of `Keep`, [`AppState::unkeep_clip`].
#[tauri::command(async)]
pub fn unkeep_clip(state: App<'_>, path: PathBuf) -> AppResult<LibraryClip> {
    state.unkeep_clip(&path)
}

/// The user selected a clip, [`AppState::touch_clip`].
#[tauri::command(async)]
pub fn touch_clip(state: App<'_>, path: PathBuf) -> AppResult<()> {
    state.touch_clip(&path)
}

/// The editor opens a clip, [`AppState::hold_clip`].
#[tauri::command(async)]
pub fn hold_clip(state: App<'_>, path: PathBuf) -> AppResult<()> {
    state.hold_clip(&path)
}

/// The editor closed a clip: end its hold.
#[tauri::command(async)]
pub fn release_clip(state: App<'_>, path: PathBuf) {
    state.release_clip(&path);
}

/// The games with a detector and the kinds that each detector gives.
#[tauri::command(async)]
pub fn highlight_games(state: App<'_>) -> Vec<HighlightGame> {
    state.highlight_games()
}

/// Read the config.
#[tauri::command(async)]
pub fn read_config(state: App<'_>) -> AppResult<Config> {
    state.read_config()
}

/// Write the config ([`AppState::write_config`]). A new clip folder joins the asset protocol
/// scope, so the player can load clips from it.
#[tauri::command(async)]
pub fn write_config(window: WebviewWindow, state: App<'_>, config: Config) -> AppResult<Config> {
    let saved = state.write_config(&config)?;
    window
        .asset_protocol_scope()
        .allow_directory(state.backend().clip_folder(), true)
        .map_err(|err| err.to_string())?;
    Ok(saved)
}

/// Predicted size and output format of an export.
#[tauri::command(async)]
pub fn predict_export(
    state: App<'_>,
    request: ExportPredictionRequest,
) -> AppResult<ExportPrediction> {
    state.predict_export(&request)
}

/// Add an export to the export queue, [`AppState::queue_export`].
#[tauri::command(async)]
pub fn queue_export(state: App<'_>, request: ExportRequest) -> AppResult<u64> {
    state.queue_export(request)
}

/// The jobs of the export queue, oldest first.
#[tauri::command(async)]
pub fn export_jobs(state: App<'_>) -> Vec<QueuedExport> {
    state.export_jobs()
}

/// Cancel one export job, [`AppState::cancel_export_job`].
#[tauri::command(async)]
pub fn cancel_export_job(state: App<'_>, id: u64) {
    state.cancel_export_job(id);
}

/// Remove the finished export jobs.
#[tauri::command(async)]
pub fn clear_finished_exports(state: App<'_>) {
    state.clear_finished_exports();
}

/// `Retry` of a failed or cancelled job, [`AppState::retry_export_job`].
#[tauri::command(async)]
pub fn retry_export_job(state: App<'_>, id: u64) -> AppResult<u64> {
    state.retry_export_job(id)
}

/// `Run now`, [`AppState::run_exports_now`].
#[tauri::command(async)]
pub fn run_exports_now(state: App<'_>) {
    state.run_exports_now();
}

/// True when the Smooth export can run (its helper files are present).
#[tauri::command(async)]
pub fn smooth_available(state: App<'_>) -> bool {
    state.smooth_available()
}

/// The state of the speech model (WP-SB2).
#[tauri::command(async)]
pub fn subtitle_model(state: App<'_>) -> ModelState {
    state.subtitle_model()
}

/// `Download` or `Retry` of the speech model.
#[tauri::command(async)]
pub fn download_subtitle_model(state: App<'_>) -> ModelState {
    state.download_subtitle_model()
}

/// `Cancel` of the model download.
#[tauri::command(async)]
pub fn cancel_subtitle_model_download(state: App<'_>) {
    state.cancel_subtitle_model_download();
}

/// `Remove` of the speech model, [`AppState::remove_subtitle_model`].
#[tauri::command(async)]
pub fn remove_subtitle_model(state: App<'_>) -> AppResult<ModelState> {
    state.remove_subtitle_model()
}

/// `Undo` of `Remove` of the speech model, [`AppState::undo_remove_subtitle_model`].
#[tauri::command(async)]
pub fn undo_remove_subtitle_model(state: App<'_>) -> AppResult<ModelState> {
    state.undo_remove_subtitle_model()
}

/// `Start` of the tab `Subtitles` (U), [`AppState::start_subtitles`].
#[tauri::command(async)]
pub fn start_subtitles(state: App<'_>, request: SubtitlesRequest) -> AppResult<SubtitlesStart> {
    state.start_subtitles(request)
}

/// The transcript of a clip, or `null`.
#[tauri::command(async)]
pub fn clip_transcript(state: App<'_>, path: PathBuf) -> AppResult<Option<Transcript>> {
    state.clip_transcript(&path)
}

/// The state of the voice model (WP-SB4).
#[tauri::command(async)]
pub fn voice_model(state: App<'_>) -> ModelState {
    state.voice_model()
}

/// `Download` or `Retry` of the voice model.
#[tauri::command(async)]
pub fn download_voice_model(state: App<'_>) -> ModelState {
    state.download_voice_model()
}

/// `Cancel` of the voice model download.
#[tauri::command(async)]
pub fn cancel_voice_model_download(state: App<'_>) {
    state.cancel_voice_model_download();
}

/// `Remove` of the voice model.
#[tauri::command(async)]
pub fn remove_voice_model(state: App<'_>) -> AppResult<ModelState> {
    state.remove_voice_model()
}

/// `Undo` of `Remove` of the voice model within 8 s.
#[tauri::command(async)]
pub fn undo_remove_voice_model(state: App<'_>) -> AppResult<ModelState> {
    state.undo_remove_voice_model()
}

/// `Split voices`, [`AppState::split_voices`].
#[tauri::command(async)]
pub fn split_voices(state: App<'_>, request: SubtitlesRequest) -> AppResult<u64> {
    state.split_voices(request)
}

/// One change of the speakers, [`AppState::edit_speakers`].
#[tauri::command(async)]
pub fn edit_speakers(
    state: App<'_>,
    path: PathBuf,
    edits: ClipEdits,
    change: SpeakerChange,
) -> AppResult<SpeakerEdit> {
    state.edit_speakers(&path, edits, change)
}

/// The list `Voices`.
#[tauri::command(async)]
pub fn list_voices(state: App<'_>) -> Vec<VoiceInfo> {
    state.list_voices()
}

/// A new name for a stored voice. Returns false when the voice does not exist.
#[tauri::command(async)]
pub fn rename_voice(state: App<'_>, id: String, name: String) -> AppResult<bool> {
    state.rename_voice(&id, &name)
}

/// The cross of a row of `Voices`, [`AppState::remove_voice`].
#[tauri::command(async)]
pub fn remove_voice(state: App<'_>, id: String) -> AppResult<usize> {
    state.remove_voice(id)
}

/// `Remove all` of the list `Voices`.
#[tauri::command(async)]
pub fn remove_all_voices(state: App<'_>) -> AppResult<usize> {
    state.remove_all_voices()
}

/// `Undo` of the last `Remove` or `Remove all` of voices within 8 s.
#[tauri::command(async)]
pub fn undo_remove_voices(state: App<'_>) -> AppResult<usize> {
    state.undo_remove_voices()
}

/// The font families of Windows, A to Z, each with `bold`, for the select `Font`.
#[tauri::command(async)]
pub fn font_families(state: App<'_>) -> AppResult<Vec<fn8_export::FontFamily>> {
    state.font_families()
}

/// The version, the git commit and the config file, for the Settings screen.
#[tauri::command(async)]
pub fn app_info(state: App<'_>) -> AppInfo {
    state.app_info()
}

/// The stored edits of a clip, or `null`, [`AppState::get_clip_edits`].
#[tauri::command(async)]
pub fn get_clip_edits(state: App<'_>, path: PathBuf) -> AppResult<Option<ClipEdits>> {
    state.get_clip_edits(&path)
}

/// Store the edits of a clip (`null`: no edits), [`AppState::set_clip_edits`].
#[tauri::command(async)]
pub fn set_clip_edits(state: App<'_>, path: PathBuf, edits: Option<ClipEdits>) -> AppResult<()> {
    state.set_clip_edits(&path, edits.as_ref())
}

/// The waveform of one track: `columns` pairs `[peak_db, rms_db]`.
#[tauri::command(async)]
pub fn track_levels(
    state: App<'_>,
    path: PathBuf,
    track: TrackId,
    columns: usize,
) -> AppResult<Vec<(f32, f32)>> {
    state.track_levels(&path, track, columns)
}

/// The waveform of the mixed audio inside an older clip without a tracks file.
#[tauri::command(async)]
pub fn mix_levels(state: App<'_>, path: PathBuf, columns: usize) -> AppResult<Vec<(f32, f32)>> {
    state.mix_levels(&path, columns)
}

/// The decoded sound of one track as raw bytes ([`crate::TrackAudio::to_bytes`]): the
/// frontend receives an `ArrayBuffer`.
#[tauri::command(async)]
pub fn decode_track(state: App<'_>, path: PathBuf, track: TrackId) -> AppResult<Response> {
    state
        .decode_track(&path, track)
        .map(|audio| Response::new(audio.to_bytes()))
}

/// The update check, [`AppState::check_update`].
#[tauri::command(async)]
pub fn check_update(state: App<'_>, manual: bool) -> AppResult<Option<UpdateInfo>> {
    state.check_update(manual)
}

/// `Install` of the info bar `Update ready`, [`AppState::install_update`]. The app exits
/// after it.
#[tauri::command(async)]
pub fn install_update(state: App<'_>, online: bool) -> AppResult<()> {
    state.install_update(online)
}

/// `Cancel` of the download of `Install`.
#[tauri::command(async)]
pub fn cancel_update(state: App<'_>) {
    state.cancel_update();
}

/// The version that the update installed, once.
#[tauri::command(async)]
pub fn take_updated(state: App<'_>) -> Option<String> {
    state.take_updated()
}

/// Square corners and the title bar colors for the dark or the light theme.
#[tauri::command]
pub fn set_frame_theme(window: WebviewWindow, dark: bool) -> AppResult<()> {
    crate::window::apply_frame_style(hwnd(&window)?, dark);
    Ok(())
}

/// Open the config file in the program that Windows uses for `.toml`.
#[tauri::command(async)]
pub fn open_config(state: App<'_>) -> AppResult<()> {
    state.open_config()
}

/// The log folder of fn8, for the row `Logs` of Settings > App.
#[tauri::command(async)]
pub fn log_folder(state: App<'_>) -> AppResult<PathBuf> {
    state.log_folder()
}

/// Open the log folder in File Explorer.
#[tauri::command(async)]
pub fn open_log_folder(state: App<'_>) -> AppResult<()> {
    state.open_log_folder()
}

/// `Export` of the row `Logs`, [`AppState::export_logs`].
#[tauri::command(async)]
pub fn export_logs(state: App<'_>) -> Result<LogExport, LogExportError> {
    state.export_logs()
}

/// Start `fn8.exe`, on the `Start` button of the status "not running".
#[tauri::command(async)]
pub fn start_recorder(state: App<'_>) -> AppResult<()> {
    state.start_recorder()
}

/// Play the save sound at `volume`, on the Play button of the volume setting.
#[tauri::command(async)]
pub fn play_save_sound(state: App<'_>, volume: u8) {
    state.play_save_sound(volume);
}

/// The programs that run now, for the warning `F8 clash`.
#[tauri::command(async)]
pub fn running_programs(state: App<'_>) -> AppResult<Vec<RunningProgram>> {
    state.running_programs()
}

/// `Run` of Settings > `PC check`, [`AppState::pc_check`].
#[tauri::command(async)]
pub fn pc_check(state: App<'_>) -> PcCheck {
    state.pc_check()
}

/// The result of the last PC check, or `null` before the first run ends.
#[tauri::command(async)]
pub fn last_pc_check(state: App<'_>) -> Option<PcCheck> {
    state.last_pc_check()
}

/// `Open` of a PC check finding, [`AppState::open_windows_settings`].
#[tauri::command(async)]
pub fn open_windows_settings(state: App<'_>, page: WindowsSettingsPage) -> AppResult<()> {
    state.open_windows_settings(page)
}

/// The scan for the index of Settings > Games, [`AppState::scan_games`].
#[tauri::command(async)]
pub fn scan_games(state: App<'_>) -> AppResult<GameScan> {
    state.scan_games()
}

/// The items of the menu `Add game`, [`AppState::game_programs`].
#[tauri::command(async)]
pub fn game_programs(state: App<'_>) -> AppResult<Vec<GameProgram>> {
    state.game_programs()
}

/// True if `path` can be an entry of `games.folders`.
#[tauri::command(async)]
pub fn check_game_folder(state: App<'_>, path: PathBuf) -> bool {
    state.check_game_folder(&path)
}

/// The active microphones, for the `Mic device` setting. Opens no microphone.
#[tauri::command(async)]
pub fn list_input_devices(state: App<'_>) -> AppResult<Vec<InputDevice>> {
    state.list_input_devices()
}

/// The row `Mic level` of Settings > Audio, [`AppState::watch_mic`]. The window shows when it
/// is visible and not minimized.
#[tauri::command(async)]
pub fn watch_mic(window: WebviewWindow, state: App<'_>, on: bool) -> AppResult<()> {
    state.watch_mic(on, || {
        window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(true)
    })
}

/// The graphics cards of the PC with their encoders, for the row `GPU`. Opens no encoder.
#[tauri::command(async)]
pub fn list_gpus(state: App<'_>) -> AppResult<Vec<GpuInfo>> {
    state.list_gpus()
}

/// The Windows folder picker. `null`: the user cancelled.
#[tauri::command(async)]
pub fn pick_folder(
    window: WebviewWindow,
    state: App<'_>,
    start: Option<PathBuf>,
) -> AppResult<Option<PathBuf>> {
    state.pick_folder(hwnd(&window)?, start)
}

/// The Windows file picker for a program (`*.exe`). `null`: the user cancelled.
#[tauri::command(async)]
pub fn pick_program(window: WebviewWindow, state: App<'_>) -> AppResult<Option<PathBuf>> {
    state.pick_program(hwnd(&window)?)
}
