//! Tauri commands. Each one calls the active [`Backend`].
//!
//! The commands run on the async runtime (`async` attribute), not on the
//! window thread, so a slow backend call never freezes the window. Only the
//! drag-out runs on the window thread, because Windows needs it there.

use std::path::PathBuf;
use std::sync::Arc;

use fn8_types::clip::ClipMeta;
use fn8_types::config::Config;
use fn8_types::ipc::Status;
use tauri::{Manager, State, WebviewWindow};

use crate::backend::Backend;
use crate::error::BackendError;
use crate::types::{
    ClipFilter, DeletedClip, ExportPrediction, ExportPredictionRequest, ExportRequest,
    HotkeyTestResult, StorageUsage,
};

/// Tauri state that holds the active [`Backend`].
pub struct AppState {
    backend: Arc<dyn Backend>,
}

impl AppState {
    /// Wrap a [`Backend`] for Tauri state management.
    pub fn new(backend: Arc<dyn Backend>) -> Self {
        Self { backend }
    }

    /// The active [`Backend`].
    pub fn backend(&self) -> &dyn Backend {
        self.backend.as_ref()
    }
}

/// Command result: the frontend receives the error text.
type CommandResult<T> = Result<T, String>;

fn text<T>(result: Result<T, BackendError>) -> CommandResult<T> {
    result.map_err(|err| err.to_string())
}

/// Current recorder status.
#[tauri::command(async)]
pub fn get_status(state: State<'_, AppState>) -> CommandResult<Status> {
    text(state.backend().status())
}

/// Turn the ring buffer on or off.
#[tauri::command(async)]
pub fn set_buffer(state: State<'_, AppState>, on: bool) -> CommandResult<Status> {
    text(state.backend().set_buffer(on))
}

/// Save a clip now.
#[tauri::command(async)]
pub fn save_now(state: State<'_, AppState>) -> CommandResult<()> {
    text(state.backend().save_now())
}

/// Wait for one press of the save key. The recorder does not save on it.
#[tauri::command(async)]
pub fn test_hotkey(state: State<'_, AppState>) -> CommandResult<HotkeyTestResult> {
    text(state.backend().test_hotkey())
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

/// Clips that match `filter`, newest first.
#[tauri::command(async)]
pub fn list_clips(
    state: State<'_, AppState>,
    filter: Option<ClipFilter>,
) -> CommandResult<Vec<ClipMeta>> {
    text(state.backend().list_clips(&filter.unwrap_or_default()))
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
) -> CommandResult<ClipMeta> {
    text(state.backend().set_favorite(&path, favorite))
}

/// Set or clear the title of a clip.
#[tauri::command(async)]
pub fn set_title(
    state: State<'_, AppState>,
    path: PathBuf,
    title: Option<String>,
) -> CommandResult<ClipMeta> {
    text(state.backend().set_title(&path, title))
}

/// Give a clip file a new name (without extension).
#[tauri::command(async)]
pub fn rename_clip(
    state: State<'_, AppState>,
    path: PathBuf,
    new_stem: String,
) -> CommandResult<ClipMeta> {
    text(state.backend().rename_clip(&path, &new_stem))
}

/// Send a clip to the recycler.
#[tauri::command(async)]
pub fn delete_clip(state: State<'_, AppState>, path: PathBuf) -> CommandResult<DeletedClip> {
    text(state.backend().delete_clip(&path))
}

/// Restore the clip that `delete_clip` removed.
#[tauri::command(async)]
pub fn undo_delete(state: State<'_, AppState>, path: PathBuf) -> CommandResult<ClipMeta> {
    text(state.backend().undo_delete(&path))
}

/// Put a clip file on the clipboard.
#[tauri::command(async)]
pub fn copy_to_clipboard(state: State<'_, AppState>, path: PathBuf) -> CommandResult<()> {
    text(state.backend().copy_to_clipboard(&path))
}

/// Start an OS drag-out of a clip file. The frontend calls this from
/// `dragstart` while the mouse button is down.
#[tauri::command(async)]
pub fn start_drag(
    window: WebviewWindow,
    state: State<'_, AppState>,
    path: PathBuf,
) -> CommandResult<()> {
    let file = text(state.backend().start_drag(&path))?;
    crate::drag::start(&window, file)
}

/// Show `path` (a folder, or a file in its folder) in File Explorer.
#[tauri::command(async)]
pub fn open_folder(state: State<'_, AppState>, path: PathBuf) -> CommandResult<()> {
    text(state.backend().open_folder(&path))
}

/// Read the config.
#[tauri::command(async)]
pub fn read_config(state: State<'_, AppState>) -> CommandResult<Config> {
    text(state.backend().read_config())
}

/// Write the config. A new clip folder joins the asset protocol scope, so
/// the player can load clips from it.
#[tauri::command(async)]
pub fn write_config(
    window: WebviewWindow,
    state: State<'_, AppState>,
    config: Config,
) -> CommandResult<Config> {
    let saved = text(state.backend().write_config(&config))?;
    let folder = text(state.backend().storage_usage())?.clip_folder;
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

/// Export a trimmed clip: a keyframe copy or a re-encode to a size target.
#[tauri::command(async)]
pub fn export_clip(state: State<'_, AppState>, request: ExportRequest) -> CommandResult<ClipMeta> {
    text(state.backend().export_clip(&request))
}
