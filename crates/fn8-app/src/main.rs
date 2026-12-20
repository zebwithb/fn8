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
//! - `--smoke`: the release check in a hidden window, on the profile of the environment
//!   (`APPDATA`, `LOCALAPPDATA`, `USERPROFILE`), through the start path of the app. It asks no
//!   recorder (its backend has a pipe of its own), starts none, claims no single instance,
//!   presses nothing and changes no setting; it ends by itself with exit code 0 or the code of
//!   its failure (`fn8_app::shell::smoke`). It takes `--updated <version>` and
//!   `--screen library|settings` as a start does; with `--stats`, also the numbers of an idle
//!   window. Its log is `fn8-smoke.log` in the log folder of fn8.
//!
//! The exit code is 1 when the backend or the window did not open; a window that cannot open
//! also shows a message box, as does a panic on the main thread before the screen opened.

#![cfg_attr(not(test), windows_subsystem = "windows")]

use fn8_app::shell::{self, Launch, LogStart};

/// A panic writes 1 line with its message and place to the log of the app, then runs the
/// default hook: the release build has no console, so the default message on stderr alone
/// reaches nobody. A panic on the main thread before the screen of the app opened shows the
/// message box of the start (`shell::show_start_failure`, never in the smoke run).
fn log_panics() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        tracing::error!("panic: {info}");
        if std::thread::current().name() == Some("main") {
            shell::show_start_failure();
        }
        default(info);
    }));
}

fn main() {
    log_panics();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let smoke = args.iter().any(|arg| arg == "--smoke");
    let launch = Launch {
        demo: !smoke && args.iter().any(|arg| arg == "--demo"),
        stats: args.iter().any(|arg| arg == "--stats"),
        flags: fn8_ui::Flags::parse(args.into_iter()),
    };
    if smoke {
        std::process::exit(shell::smoke::run(launch));
    }
    // The real app claims the single instance (a second start brings this window to the front)
    // and starts its log; the demo claims nothing and never touches the log of the app.
    let guard = match shell::start_log(&launch, &std::env::temp_dir()) {
        LogStart::Second => return,
        start => start,
    };
    let code = shell::run(launch);
    drop(guard);
    if code != 0 {
        std::process::exit(code);
    }
}
