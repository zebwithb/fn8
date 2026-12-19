//! Binary entrypoint for `fn8-ui.exe` (feature `webview`).
//!
//! One copy per user: a second start brings the open window to the front and
//! exits. Then it starts its log (`fn8-ui.log`, [`fn8_ui::app_log`]), the recorder
//! when it does not run, and the window. `--updated <version>` (from
//! `fn8-update.exe`) opens Settings > App with the snackbar `Updated`.
//! `--screen library|settings` (from the tray of `fn8.exe`) opens that screen.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use fn8_ui::{Flags, claim_instance};

fn main() {
    let flags = Flags::parse(std::env::args().skip(1));
    let Some(_instance_guard) = claim_instance() else {
        return;
    };

    if let Err(err) = fn8_ui::run(flags.updated, flags.screen) {
        tracing::error!("fn8-ui exited with error: {err}");
        std::process::exit(1);
    }
}
