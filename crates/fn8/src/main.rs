//! `fn8.exe`: see the `fn8` library crate and `docs/clip-test.md`.
//!
//! The release build has no console window (`windows_subsystem = "windows"`): it writes its
//! lines to `%LOCALAPPDATA%\fn8\logs\fn8.log`. `--console` prints them as before.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::process::ExitCode;

#[cfg(not(windows))]
fn main() -> ExitCode {
    eprintln!("fn8 runs on Windows only");
    ExitCode::FAILURE
}

#[cfg(windows)]
fn main() -> ExitCode {
    let args = match fn8::cli::parse_args(std::env::args().skip(1)) {
        Ok(args) => args,
        Err(message) => {
            fn8::out::attach_parent_console();
            eprintln!("fn8: {message}");
            return ExitCode::from(2);
        }
    };
    if args.console || args.help || args.self_test {
        fn8::out::attach_parent_console();
    }
    let console = args.console;
    match fn8::app::run(args) {
        Ok(code) => code,
        Err(e) if console => {
            eprintln!("fn8: {e:#}");
            ExitCode::FAILURE
        }
        Err(e) => {
            tracing::error!("fn8 stopped: {e:#}");
            ExitCode::FAILURE
        }
    }
}
