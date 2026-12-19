//! `fn8-app.exe`: the GPUI window of fn8.
//!
//! - `--screen library|settings`: the screen to open (the tray of `fn8.exe`).
//! - `--updated <version>`: the version that `fn8-update.exe` installed.
//! - `--demo`: the mock backend with sample clips (no file of the user, no recorder start, no
//!   real call, no single-instance claim) and the tab `Kit` with each control of the kit. No
//!   real setting changes. It never touches `fn8-ui.log`.
//! - `--stats`: 1 log line each second with the frames drawn, the CPU time, the private memory
//!   and the size of the window. With `--demo`, the lines go to `fn8-demo.log` in the temp
//!   folder of the user, a new file at each run.

#![cfg_attr(not(test), windows_subsystem = "windows")]

use std::sync::Mutex;

use fn8_app::shell::{self, Launch, LogPlan};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let launch = Launch {
        demo: args.iter().any(|arg| arg == "--demo"),
        stats: args.iter().any(|arg| arg == "--stats"),
        flags: fn8_ui::Flags::parse(args.into_iter()),
    };
    // The real app claims the single instance (a second start brings this window to the front)
    // and starts its log; the demo claims nothing and never touches the log of the app.
    let _guard = match shell::log_plan(&launch, &std::env::temp_dir()) {
        LogPlan::App => match fn8_ui::claim_instance() {
            Some(guard) => Some(guard),
            None => return,
        },
        LogPlan::Demo(path) => {
            match shell::open_demo_log(&path) {
                Ok(file) => tracing_subscriber::fmt()
                    .with_max_level(tracing::Level::INFO)
                    .with_ansi(false)
                    .with_writer(Mutex::new(file))
                    .init(),
                Err(_) => fn8_ui::app_log::init_stderr(),
            }
            None
        }
        LogPlan::None => {
            fn8_ui::app_log::init_stderr();
            None
        }
    };
    shell::run(launch);
}
