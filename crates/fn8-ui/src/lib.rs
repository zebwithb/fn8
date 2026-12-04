//! Tauri 2 desktop UI of fn8 (`fn8-ui.exe`). Work package WP-U1.
//!
//! The UI process starts on request and exits when its window closes. It
//! never keeps a tray icon or a hidden window, so it costs nothing during play.
//!
//! # API contract
//!
//! - [`Backend`]: every operation the screens need: status, buffer on/off,
//!   save now, hotkey test, first run, clip list, storage usage, favorite,
//!   title, rename, delete through a [`Recycler`], undo delete, copy to
//!   clipboard, drag-out, open folder, read and write config, export
//!   prediction and export.
//! - [`MockBackend`] with sample clips, and [`RecordingRecycler`], a fake
//!   recycler. The real backend (IPC, library, clipboard) comes in wave 2.
//! - [`config_store`]: `config.toml` through `toml_edit`. Writes keep comments
//!   and unknown keys.
//! - [`types`]: request and response types of the commands, and
//!   [`predict_export_budget`], which uses `fn8_types::budget`.
//! - [`SingleInstanceGuard`]: one `fn8-ui.exe` per user session. It does not
//!   touch `fn8.exe`.
//! - [`run`] and [`run_with_backend`]: start the window.
//!
//! The frontend lives in `ui/`. `ui/src/lib/types.ts` mirrors the JSON of
//! these types, and `tests/contract.rs` writes the fixtures that its tests read.

pub mod backend;
pub mod commands;
pub mod config_store;
mod drag;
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
    ExportTarget, HotkeyTestResult, StorageUsage, predict_export_budget, snap_to_seconds,
    vk_to_label,
};

/// Start the window with the wave 1 [`MockBackend`].
pub fn run() -> Result<(), tauri::Error> {
    run_with_backend(Arc::new(MockBackend::new()))
}

/// Start the window with `backend`. Returns when the window closes.
///
/// The asset protocol serves only the clip folder (`$VIDEO/fn8` from
/// `tauri.conf.json`, plus the configured folder added here).
pub fn run_with_backend(backend: Arc<dyn Backend>) -> Result<(), tauri::Error> {
    let app_state = AppState::new(Arc::clone(&backend));

    tauri::Builder::default()
        .manage(app_state)
        .setup(move |app| {
            let folder = backend.storage_usage()?.clip_folder;
            app.asset_protocol_scope().allow_directory(&folder, true)?;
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
