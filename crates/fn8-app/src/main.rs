//! `fn8-ui.exe`: the fn8 app, the GPUI window on the backend of `fn8_ui`. The tray of `fn8.exe`,
//! the updater and the `fn8` shortcut start it by this file name.
//!
//! - `--screen library|settings`: the screen to open (the tray of `fn8.exe`).
//! - `--updated <version>`: the version that `fn8-update.exe` installed.
//! - `--demo`: the mock backend with sample clips (no file of the user, no recorder start, no
//!   real call, no single-instance claim) and the tab `Kit` with each control of the kit. No
//!   real setting changes. It never touches `fn8-ui.log`.
//! - `--stats`: 1 log line each second with the frames drawn, the CPU time, the private memory
//!   and the size of the window. With `--demo`, the lines go to `fn8-demo.log` in the temp
//!   folder of the user, a new file at each run.
//! - `--smoke`: the release check on the real data of this PC in a hidden window, with no
//!   recorder start, no single-instance claim and no setting change; it ends by itself with
//!   exit code 0 or the code of its failure (`fn8_app::shell::smoke`). With `--stats`, also
//!   the numbers of an idle window. Its log is `fn8-smoke.log` in the log folder of fn8.

#![cfg_attr(not(test), windows_subsystem = "windows")]

use fn8_app::shell::{self, Launch, LogStart};

/// A panic writes 1 line with its message and place to the log of the app, then runs the
/// default hook: the release build has no console, so the default message on stderr alone
/// reaches nobody.
fn log_panics() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        tracing::error!("panic: {info}");
        default(info);
    }));
}

fn main() {
    log_panics();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let stats = args.iter().any(|arg| arg == "--stats");
    if args.iter().any(|arg| arg == "--smoke") {
        std::process::exit(shell::smoke::run(stats));
    }
    let launch = Launch {
        demo: args.iter().any(|arg| arg == "--demo"),
        stats,
        flags: fn8_ui::Flags::parse(args.into_iter()),
    };
    // The real app claims the single instance (a second start brings this window to the front)
    // and starts its log; the demo claims nothing and never touches the log of the app.
    let _guard = match shell::start_log(&launch, &std::env::temp_dir()) {
        LogStart::Second => return,
        start => start,
    };
    shell::run(launch);
}
