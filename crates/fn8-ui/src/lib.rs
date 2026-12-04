//! Tauri 2 desktop UI for `fn8` (`fn8-ui.exe`).
//!
//! Work package WP-U1 (`docs/workplan/WP-U1.md`).
//! The UI process starts on request and exits when the main window closes,
//! keeping zero tray icons or hidden windows during gameplay.
//!
//! # Public API contract
//!
//! - [`Backend`]: trait encapsulating every operation required by the UI screens
//!   (status, buffer toggle, save now, hotkey test, first run, clip list, storage usage,
//!   favorite, title, rename, delete through [`Recycler`], undo delete, copy to clipboard,
//!   start drag, open folder, read/write config with `toml_edit`, export prediction, export).
//! - [`MockBackend`], [`Recycler`], [`RecordingRecycler`]: Wave 1 mock backend and fake recycler.
//! - [`config_store`]: `toml_edit` config reader/writer that preserves comments and unknown keys.
//! - [`single_instance::SingleInstanceGuard`]: single-instance guard for `fn8-ui.exe` only.
//! - [`types`]: serializable request/response structs and [`types::predict_export_budget`].
//! - [`run_with_backend`] / [`run`]: Tauri application entrypoints.

pub mod backend;
pub mod commands;
pub mod config_store;
pub mod error;
pub mod single_instance;
pub mod types;

use std::sync::Arc;

use tauri::Manager;

pub use backend::{Backend, MockAuditLog, MockBackend, RecordingRecycler, Recycler};
pub use commands::AppState;
pub use error::BackendError;
pub use single_instance::{SingleInstanceGuard, UI_INSTANCE_MUTEX};
pub use types::{
    ClipFilter, DeletedClip, ExportPrediction, ExportPredictionRequest, ExportRequest,
    ExportTarget, HotkeyTestResult, StorageUsage, predict_export_budget, vk_to_label,
};

/// Run the Tauri UI window with the default Wave 1 [`MockBackend`].
pub fn run() -> Result<(), tauri::Error> {
    run_with_backend(Arc::new(MockBackend::new()))
}

/// Run the Tauri UI window with the provided [`Backend`] implementation.
///
/// The window exits cleanly when closed; no tray icon or hidden webview is retained.
pub fn run_with_backend(backend: Arc<dyn Backend>) -> Result<(), tauri::Error> {
    let app_state = AppState::new(Arc::clone(&backend));

    tauri::Builder::default()
        .plugin(tauri_plugin_drag::init())
        .manage(app_state)
        .setup(move |app| {
            if let Ok(usage) = backend.storage_usage() {
                let _ = app
                    .asset_protocol_scope()
                    .allow_directory(&usage.clip_folder, true);
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_status,
            commands::set_buffer,
            commands::save_now,
            commands::test_hotkey,
            commands::is_first_run,
            commands::complete_first_run,
            commands::list_clips,
            commands::get_storage_usage,
            commands::set_favorite,
            commands::set_title,
            commands::rename_clip,
            commands::delete_clip,
            commands::undo_delete,
            commands::copy_to_clipboard,
            commands::start_drag,
            commands::open_folder,
            commands::read_config,
            commands::write_config,
            commands::predict_export,
            commands::export_clip,
        ])
        .run(tauri::generate_context!())
}
