//! Binary entrypoint for `fn8-ui.exe`.
//!
//! One copy per user: a second start brings the open window to the front and
//! exits. Then it starts its log (`fn8-ui.log`, [`fn8_ui::app_log`]), the recorder
//! when it does not run, and the window. `--updated <version>` (from
//! `fn8-update.exe`) opens Settings > App with the snackbar `Updated`.
//! `--screen library|settings` (from the tray of `fn8.exe`) opens that screen.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use fn8_types::ipc::Screen;
use fn8_ui::{SingleInstanceGuard, UI_INSTANCE_MUTEX, app_log, focus_running_window};

fn main() {
    let (updated, screen) = flags(std::env::args().skip(1));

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

    if let Err(err) = fn8_ui::run(updated, screen) {
        tracing::error!("fn8-ui exited with error: {err}");
        std::process::exit(1);
    }
}

/// The values of `--updated <version>` and `--screen library|settings`. Other arguments
/// are ignored.
fn flags(mut args: impl Iterator<Item = String>) -> (Option<String>, Option<Screen>) {
    let (mut updated, mut screen) = (None, None);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--updated" => updated = args.next(),
            "--screen" => {
                screen = match args.next().as_deref() {
                    Some("library") => Some(Screen::Library),
                    Some("settings") => Some(Screen::Settings),
                    _ => None,
                }
            }
            _ => {}
        }
    }
    (updated, screen)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The flags of the updater and of the tray of the recorder (`fn8::app::tray::app_args`).
    #[test]
    fn the_flags_of_the_updater_and_the_tray_parse() {
        let parse = |line: &str| flags(line.split_whitespace().map(str::to_owned));
        assert_eq!(parse(""), (None, None));
        assert_eq!(parse("--updated 0.1.240"), (Some("0.1.240".into()), None));
        assert_eq!(parse("--screen settings"), (None, Some(Screen::Settings)));
        assert_eq!(parse("--screen library"), (None, Some(Screen::Library)));
        assert_eq!(parse("--screen nope"), (None, None));
    }
}
