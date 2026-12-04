//! Binary entrypoint for `fn8-ui.exe`.
//!
//! Enforces single-instance inside the UI only, then launches the Tauri window.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use fn8_ui::{SingleInstanceGuard, UI_INSTANCE_MUTEX};

fn main() {
    tracing_subscriber::fmt::init();

    let _instance_guard = match SingleInstanceGuard::acquire(UI_INSTANCE_MUTEX) {
        Ok(Some(guard)) => guard,
        Ok(None) => {
            tracing::info!("fn8-ui is already running; exiting duplicate instance");
            return;
        }
        Err(err) => {
            tracing::warn!("could not acquire single-instance guard: {err}");
            return;
        }
    };

    if let Err(err) = fn8_ui::run() {
        tracing::error!("fn8-ui exited with error: {err}");
        std::process::exit(1);
    }
}
