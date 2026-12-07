//! Binary entrypoint for `fn8-ui.exe`.
//!
//! One copy per user: a second start brings the open window to the front and
//! exits. Then it starts its log (`fn8-ui.log`, [`fn8_ui::app_log`]), the recorder
//! when it does not run, and the window. `--updated <version>` (from
//! `fn8-update.exe`) opens Settings > App with the snackbar `Updated`.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use fn8_ui::{SingleInstanceGuard, UI_INSTANCE_MUTEX, app_log, focus_running_window};

fn main() {
    let updated = updated_version(std::env::args().skip(1));

    let _instance_guard = match SingleInstanceGuard::acquire(UI_INSTANCE_MUTEX) {
        Ok(Some(guard)) => guard,
        Ok(None) => {
            app_log::init_stderr();
            if !focus_running_window() {
                tracing::info!("fn8-ui is already running, but its window was not found");
            }
            return;
        }
        Err(err) => {
            app_log::init_stderr();
            tracing::warn!("could not acquire single-instance guard: {err}");
            return;
        }
    };
    app_log::init();

    if let Err(err) = fn8_ui::run(updated) {
        tracing::error!("fn8-ui exited with error: {err}");
        std::process::exit(1);
    }
}

/// The value of `--updated <version>`. Other arguments are ignored.
fn updated_version(mut args: impl Iterator<Item = String>) -> Option<String> {
    while let Some(arg) = args.next() {
        if arg == "--updated" {
            return args.next();
        }
    }
    None
}
