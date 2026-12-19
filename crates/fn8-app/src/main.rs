//! `fn8-app.exe`: the GPUI window of fn8.
//!
//! - `--screen library|settings`: the screen to open (the tray of `fn8.exe`).
//! - `--updated <version>`: the version that `fn8-update.exe` installed.
//! - `--demo`: the mock backend with sample clips (no file of the user, no recorder start, no
//!   single-instance claim) and the tab `Kit` with each control of the kit. No real setting
//!   changes.
//! - `--stats`: 1 log line each second with the frames drawn and the CPU time of the process.

#![cfg_attr(not(test), windows_subsystem = "windows")]

use fn8_app::shell::{self, Launch};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let launch = Launch {
        demo: args.iter().any(|arg| arg == "--demo"),
        stats: args.iter().any(|arg| arg == "--stats"),
        flags: fn8_ui::Flags::parse(args.into_iter()),
    };
    // The real app claims the single instance (a second start brings this window to the front)
    // and starts its log; the demo claims nothing.
    let _guard = if launch.demo {
        fn8_ui::app_log::init();
        None
    } else {
        match fn8_ui::claim_instance() {
            Some(guard) => Some(guard),
            None => return,
        }
    };
    shell::run(launch);
}
