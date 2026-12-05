//! `fn8-setup.exe`: the one file that a friend downloads from the release page.
//!
//! It downloads the newest signed release from GitHub into the download folder, verifies
//! the signature and each file, installs it into `%LOCALAPPDATA%\Programs\fn8\app` with the
//! `fn8` shortcut (the code of `fn8-update --install`), deletes the download and starts fn8.
//! A console window shows the progress and, on an error, one line and a wait for Enter.
//!
//! The folders and the release URL come from the same environment variables as
//! `fn8-update.exe` (tests). The log goes to `%LOCALAPPDATA%\fn8\logs\fn8-update.log`.

use std::io::{IsTerminal, Write};
use std::process::ExitCode;
use std::sync::atomic::AtomicBool;

use fn8_update::layout::Layout;
use fn8_update::online::{OnlineError, Progress};
use fn8_update::package::PackageError;
use fn8_update::paths::Paths;
use fn8_update::update::{self, APP_EXE, SetupOutcome, UpdateError};
use fn8_update::{logging, process, shortcut};

fn main() -> ExitCode {
    println!("fn8 setup");
    let code = match run() {
        Ok(message) => {
            println!("{message}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            tracing::error!("setup failed: {message}");
            eprintln!("fn8 setup failed: {message}");
            ExitCode::FAILURE
        }
    };
    // Double-clicked: keep the window open so the error can be read.
    if code != ExitCode::SUCCESS && std::io::stdin().is_terminal() {
        eprint!("Press Enter to close.");
        let _ = std::io::stdin().read_line(&mut String::new());
    }
    code
}

fn run() -> Result<String, String> {
    let paths = Paths::from_process().ok_or("LOCALAPPDATA is not set")?;
    logging::init(false, &paths.logs);
    let layout = Layout::new(&paths.install_root);
    let dirs = match &paths.shortcut_dirs {
        Some(dirs) => dirs.clone(),
        None => shortcut::default_shortcut_dirs().map_err(|e| e.to_string())?,
    };
    println!("Looking for the newest release.");
    let mut shown = 0u64;
    let progress = |p: Progress| {
        // About 1 line per 5 %.
        if p.total > 0 && (p.done == p.total || p.done >= shown + p.total / 20) {
            shown = p.done;
            print!("\rDownloading {} of {} MB  ", mb(p.done), mb(p.total));
            let _ = std::io::stdout().flush();
            if p.done == p.total {
                println!();
            }
        }
    };
    let outcome = update::setup(
        &layout,
        &paths.downloads,
        &paths.release_url,
        &dirs,
        progress,
        &AtomicBool::new(false),
    )
    .map_err(|e| one_line(&e))?;
    let (version, message) = match outcome {
        SetupOutcome::Installed(report) => {
            tracing::info!("setup installed {}", report.version.package_name());
            let message = format!("fn8 {} is installed. Starting fn8.", report.version.version);
            (report.version, message)
        }
        SetupOutcome::Current { version, .. } => {
            let message = format!(
                "fn8 {} is installed already. Starting fn8.",
                version.version
            );
            (version, message)
        }
    };
    tracing::info!("starting fn8 {}", version.version);
    process::start_hidden(&layout.app().join(APP_EXE), [] as [&str; 0], layout.root())
        .map_err(|e| format!("cannot start fn8: {e}"))?;
    Ok(message)
}

/// The error as one clear line.
fn one_line(error: &UpdateError) -> String {
    match error {
        UpdateError::Online(OnlineError::Network(detail)) => {
            format!("no internet connection. Check the connection and run setup again ({detail}).")
        }
        UpdateError::Online(OnlineError::Package(
            PackageError::BadSignature(_) | PackageError::NoSignature(_),
        )) => "the release signature is invalid. Nothing was installed.".into(),
        UpdateError::Online(OnlineError::Changed(file)) => {
            format!("the download of {file} is damaged. Nothing was installed.")
        }
        other => other.to_string(),
    }
}

/// Bytes as megabytes with one decimal (1 MB = 1,000,000 bytes).
fn mb(bytes: u64) -> String {
    format!("{:.1}", bytes as f64 / 1_000_000.0)
}
