//! `fn8.exe`: see the `fn8` library crate and `docs/clip-test.md`.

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
            eprintln!("fn8: {message}");
            return ExitCode::from(2);
        }
    };
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_max_level(tracing::Level::INFO)
        .with_target(false)
        .init();
    match fn8::app::run(args) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("fn8: {e:#}");
            ExitCode::FAILURE
        }
    }
}
