//! Tauri IPC commands forwarding frontend calls to the active [`crate::Backend`].

use std::path::PathBuf;
use std::sync::Arc;

use fn8_types::clip::ClipMeta;
use fn8_types::config::Config;
use fn8_types::ipc::Status;
use tauri::{AppHandle, Manager, State};

use crate::backend::Backend;
use crate::types::{
    ClipFilter, DeletedClip, ExportPrediction, ExportPredictionRequest, ExportRequest,
    HotkeyTestResult, StorageUsage,
};

/// Shared application state managed by Tauri.
pub struct AppState {
    backend: Arc<dyn Backend>,
}

impl AppState {
    /// Wrap a [`Backend`] implementation for Tauri state management.
    pub fn new(backend: Arc<dyn Backend>) -> Self {
        Self { backend }
    }

    /// Borrow the active [`Backend`].
    pub fn backend(&self) -> &dyn Backend {
        self.backend.as_ref()
    }
}

/// Return the current recorder status.
#[tauri::command]
pub fn get_status(state: State<'_, AppState>) -> Result<Status, String> {
    state.backend().status().map_err(|e| e.to_string())
}

/// Enable or disable the recorder ring buffer.
#[tauri::command]
pub fn set_buffer(state: State<'_, AppState>, on: bool) -> Result<Status, String> {
    state.backend().set_buffer(on).map_err(|e| e.to_string())
}

/// Trigger an immediate clip save.
#[tauri::command]
pub fn save_now(state: State<'_, AppState>) -> Result<(), String> {
    state.backend().save_now().map_err(|e| e.to_string())
}

/// Run a hotkey test press check.
#[tauri::command]
pub fn test_hotkey(state: State<'_, AppState>) -> Result<HotkeyTestResult, String> {
    state.backend().test_hotkey().map_err(|e| e.to_string())
}

/// Return whether first-run setup is required.
#[tauri::command]
pub fn is_first_run(state: State<'_, AppState>) -> Result<bool, String> {
    state.backend().is_first_run().map_err(|e| e.to_string())
}

/// Complete first-run setup with the chosen Discord upload limit in bytes.
#[tauri::command]
pub fn complete_first_run(
    state: State<'_, AppState>,
    limit_bytes: u64,
) -> Result<Config, String> {
    state
        .backend()
        .complete_first_run(limit_bytes)
        .map_err(|e| e.to_string())
}

/// List clips matching the supplied filter.
#[tauri::command]
pub fn list_clips(
    state: State<'_, AppState>,
    filter: Option<ClipFilter>,
) -> Result<Vec<ClipMeta>, String> {
    let filter = filter.unwrap_or_default();
    state
        .backend()
        .list_clips(&filter)
        .map_err(|e| e.to_string())
}

/// Return clip folder usage and storage cap information.
#[tauri::command]
pub fn get_storage_usage(state: State<'_, AppState>) -> Result<StorageUsage, String> {
    state.backend().storage_usage().map_err(|e| e.to_string())
}

/// Set or clear the favorite flag for a clip.
#[tauri::command]
pub fn set_favorite(
    state: State<'_, AppState>,
    path: PathBuf,
    favorite: bool,
) -> Result<ClipMeta, String> {
    state
        .backend()
        .set_favorite(&path, favorite)
        .map_err(|e| e.to_string())
}

/// Set or clear the display title for a clip.
#[tauri::command]
pub fn set_title(
    state: State<'_, AppState>,
    path: PathBuf,
    title: Option<String>,
) -> Result<ClipMeta, String> {
    state
        .backend()
        .set_title(&path, title)
        .map_err(|e| e.to_string())
}

/// Rename a clip file stem.
#[tauri::command]
pub fn rename_clip(
    state: State<'_, AppState>,
    path: PathBuf,
    new_stem: String,
) -> Result<ClipMeta, String> {
    state
        .backend()
        .rename_clip(&path, &new_stem)
        .map_err(|e| e.to_string())
}

/// Delete a clip through the configured recycler.
#[tauri::command]
pub fn delete_clip(state: State<'_, AppState>, path: PathBuf) -> Result<DeletedClip, String> {
    state
        .backend()
        .delete_clip(&path)
        .map_err(|e| e.to_string())
}

/// Undo a recent clip deletion when supported by the backend.
#[tauri::command]
pub fn undo_delete(state: State<'_, AppState>, path: PathBuf) -> Result<ClipMeta, String> {
    state
        .backend()
        .undo_delete(&path)
        .map_err(|e| e.to_string())
}

/// Copy a clip file path to the OS clipboard.
#[tauri::command]
pub fn copy_to_clipboard(state: State<'_, AppState>, path: PathBuf) -> Result<(), String> {
    state
        .backend()
        .copy_to_clipboard(&path)
        .map_err(|e| e.to_string())
}

/// Notify the backend that a clip drag-out started.
#[tauri::command]
pub fn start_drag(state: State<'_, AppState>, path: PathBuf) -> Result<(), String> {
    state
        .backend()
        .start_drag(&path)
        .map_err(|e| e.to_string())
}

/// Open the folder containing `path` in the OS file explorer.
#[tauri::command]
pub fn open_folder(state: State<'_, AppState>, path: PathBuf) -> Result<(), String> {
    state
        .backend()
        .open_folder(&path)
        .map_err(|e| e.to_string())
}

/// Read the current [`Config`].
#[tauri::command]
pub fn read_config(state: State<'_, AppState>) -> Result<Config, String> {
    state.backend().read_config().map_err(|e| e.to_string())
}

/// Write an updated [`Config`] and update the asset protocol scope if the clip folder changed.
#[tauri::command]
pub fn write_config(
    app: AppHandle,
    state: State<'_, AppState>,
    config: Config,
) -> Result<Config, String> {
    let saved = state
        .backend()
        .write_config(&config)
        .map_err(|e| e.to_string())?;
    if let Some(ref folder) = saved.storage.folder {
        let _ = app.asset_protocol_scope().allow_directory(folder, true);
    }
    Ok(saved)
}

/// Predict export file size and output video format using `fn8_types::budget`.
#[tauri::command]
pub fn predict_export(
    state: State<'_, AppState>,
    request: ExportPredictionRequest,
) -> Result<ExportPrediction, String> {
    state
        .backend()
        .predict_export(&request)
        .map_err(|e| e.to_string())
}

/// Export a trimmed clip (keyframe copy or sized re-encode).
#[tauri::command]
pub fn export_clip(
    state: State<'_, AppState>,
    request: ExportRequest,
) -> Result<ClipMeta, String> {
    state
        .backend()
        .export_clip(&request)
        .map_err(|e| e.to_string())
}
