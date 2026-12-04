//! Tauri 2 desktop UI of fn8 (`fn8-ui.exe`). Work packages WP-U1 and WP-U2.
//!
//! The UI process starts on request and exits when its window closes. It
//! never keeps a tray icon or a hidden window, so it costs nothing during play.
//!
//! # API contract
//!
//! - [`Backend`]: every operation the screens need: status, buffer on/off,
//!   save now, hotkey test, first run, clip list (filter, search, sort),
//!   storage usage, favorite, title, rename, delete through a [`Recycler`],
//!   undo delete, copy to clipboard, drag-out, open folder, read and write
//!   config, export prediction, export and its cancel, the active microphones
//!   ([`Backend::list_input_devices`], WP-A5), and the recorder events.
//! - [`RealBackend`]: the release backend. Clip library (`fn8-library`), the
//!   config file, the clipboard (`fn8-shell`), the Recycle Bin ([`RecycleBin`]),
//!   the recorder pipe (`fn8-ipc`), the export engine (`fn8-export`) and the
//!   microphone list (`fn8_audio::list_input_devices`). Without the recorder,
//!   the status is `None` ("not running"). One export runs at a time;
//!   [`Backend::cancel_export`] stops it.
//! - [`MockBackend`] with sample clips, and [`RecordingRecycler`], a fake
//!   recycler, for tests and development.
//! - [`config_store`]: `config.toml` through `toml_edit`. Writes keep comments
//!   and unknown keys.
//! - [`types`]: request and response types of the commands, the recorder
//!   events ([`UiEvent`]), and [`predict_export_budget`], which uses the rules of
//!   `fn8_export::plan_source`. Export requests carry the kept parts as
//!   segments ([`Segment`]): one segment is a trim, several are cuts.
//! - [`SingleInstanceGuard`]: one `fn8-ui.exe` per user session. It does not
//!   touch `fn8.exe`.
//! - [`run`] and [`run_with_backend`]: start the window. The window has
//!   square corners (`DWMWCP_DONOTROUND`) and a title bar in the theme color.
//!
//! The frontend lives in `ui/`. `ui/src/lib/types.ts` mirrors the JSON of
//! these types, and `tests/contract.rs` writes the fixtures that its tests read.

#[cfg(not(windows))]
compile_error!("fn8-ui is a Windows app: it needs the Windows shell, clipboard and window manager");

pub mod backend;
mod clipboard;
pub mod commands;
pub mod config_store;
mod drag;
pub mod error;
pub mod real;
pub mod single_instance;
mod system;
pub mod types;
mod window;

use std::sync::Arc;

use fn8_types::config::Theme;
use tauri::{Emitter, Manager};

pub use backend::{Backend, EventSink, MockAuditLog, MockBackend, RecordingRecycler, Recycler};
pub use commands::AppState;
pub use error::BackendError;
pub use fn8_export::Segment;
pub use real::{RealBackend, RealPaths, RecycleBin};
pub use single_instance::{SingleInstanceGuard, UI_INSTANCE_MUTEX};
pub use types::{
    AppInfo, ClipFilter, ClipSort, DeletedClip, ExportPrediction, ExportPredictionRequest,
    ExportRequest, ExportTarget, HotkeyTestResult, InputDevice, RunningProgram, StorageUsage,
    UI_EVENT, UiEvent, predict_export_budget, vk_to_label,
};

/// Start the window with the [`RealBackend`] of the current Windows user.
pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let backend = RealBackend::open_default()?;
    run_with_backend(Arc::new(backend))?;
    Ok(())
}

/// Start the window with `backend`. Returns when the window closes.
///
/// The asset protocol serves only the clip folder (`$VIDEO/fn8` from
/// `tauri.conf.json`, plus the configured folder added here). The recorder
/// events of the backend go to the window as the event [`UI_EVENT`].
pub fn run_with_backend(backend: Arc<dyn Backend>) -> Result<(), tauri::Error> {
    let app_state = AppState::new(Arc::clone(&backend));

    tauri::Builder::default()
        .manage(app_state)
        .setup(move |app| {
            let folder = backend.storage_usage()?.clip_folder;
            app.asset_protocol_scope().allow_directory(&folder, true)?;

            let handle = app.handle().clone();
            backend.subscribe(Arc::new(move |event: UiEvent| {
                if let Err(err) = handle.emit(UI_EVENT, event) {
                    tracing::warn!("cannot send a recorder event to the window: {err}");
                }
            }));

            if let Some(window) = app.get_webview_window("main") {
                let dark = match backend.read_config().map(|c| c.ui.theme) {
                    Ok(Theme::Light) => false,
                    Ok(Theme::System) => window.theme().map_or(true, |t| t == tauri::Theme::Dark),
                    Ok(Theme::Dark) | Err(_) => true,
                };
                window::apply_frame_style(&window, dark)?;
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
            commands::cancel_export,
            commands::app_info,
            commands::set_frame_theme,
            commands::open_config,
            commands::start_recorder,
            commands::play_save_sound,
            commands::running_programs,
            commands::list_input_devices,
            commands::pick_folder,
            commands::pick_program,
        ])
        .run(tauri::generate_context!())
}
