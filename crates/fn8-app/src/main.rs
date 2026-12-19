//! `fn8-app.exe`: the GPUI window of fn8 with the real backend. `--screen settings` opens it on
//! Settings (the tray item `Settings` of `fn8.exe` starts the app this way).

#![cfg_attr(not(test), windows_subsystem = "windows")]

use std::sync::Arc;

use fn8_ui::{Backend, RealBackend};

fn main() {
    fn8_ui::app_log::init();
    let backend: Arc<dyn Backend> = match RealBackend::open_default() {
        Ok(backend) => Arc::new(backend),
        Err(error) => {
            tracing::error!("cannot open the backend: {error}");
            std::process::exit(1);
        }
    };
    backend.scan_library_in_background();
    let mut args = std::env::args().skip(1);
    let mut start = fn8_app::shell::SCREENS[0].id;
    while let Some(arg) = args.next() {
        if arg == "--screen"
            && let Some(screen) = args.next()
            && let Some(entry) = fn8_app::shell::SCREENS
                .iter()
                .find(|entry| entry.id == screen)
        {
            start = entry.id;
        }
    }
    fn8_app::shell::run(backend, start, None);
}
