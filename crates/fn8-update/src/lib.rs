//! `fn8-update.exe`: the install folder, the `fn8` shortcut and the in-app update of fn8
//! (work package WP-UP1, `docs/workplan/WP-UP1.md`, `docs/install.md`).
//!
//! The update channel is a local folder that `scripts/publish.ps1` fills on this PC: no
//! network calls. The updater never ends a process by force.
//!
//! # API
//!
//! - [`manifest`]: `manifest.json` of a package ([`Manifest`]: version, sha, built_at,
//!   notes, each file with its SHA-256 and size), `version.json` of the install folder
//!   ([`VersionInfo`]), the build order ([`VersionInfo::is_newer_than`]: the higher
//!   `major.minor.patch`, then the later build time) and [`manifest::utc_now`].
//! - [`package`]: [`package::write_manifest`] (publish), [`package::verify`] (each file
//!   exists with its size and SHA-256), [`package::find_update`] (the newest complete
//!   package that is newer than the installed one).
//! - [`layout::Layout`]: the folders `app`, `app.new`, `app.old`, `app.failed` of the install
//!   root. `install(package, before_step)` copies to `app.new` and swaps with two renames,
//!   `recover()` repairs a crash between the steps, `rollback()` puts `app.old` back,
//!   `finish()` deletes `app.old`.
//! - [`shortcut`]: `make_shortcuts(dirs, target, working_dir)` writes `fn8.lnk` and deletes
//!   the old shortcuts into a `scratch\fn8-test` folder; `default_shortcut_dirs()` is the
//!   Desktop and the Start menu.
//! - [`process`]: the processes that run from a folder, the wait for their end, the hidden
//!   start of a program.
//! - [`recorder`]: `send_quit` (`Request::Quit`) and `answers_status` (`Request::GetStatus`)
//!   on the recorder pipe.
//! - [`update`]: the jobs. [`update::install`] (first install and shortcuts),
//!   [`update::check`] (the JSON of `--check` for the app: [`update::CheckResult`]) and
//!   [`update::update`] (Quit, wait at most 15 s, swap, new recorder, `GetStatus` within
//!   10 s or rollback, then the app with `--updated <version>`).
//! - [`paths::Paths`]: the default folders under `%LOCALAPPDATA%` and the environment
//!   overrides `FN8_INSTALL_ROOT`, `FN8_UPDATES_DIR`, `FN8_SHORTCUT_DIRS`, `FN8_LOG_DIR`.
//! - [`cli`]: the flags of `fn8-update.exe`.

#[cfg(not(windows))]
compile_error!("fn8-update is a Windows program: it needs the Windows shell and process list");

pub mod cli;
pub mod layout;
pub mod manifest;
pub mod package;
pub mod paths;
pub mod process;
pub mod recorder;
pub mod sha256;
pub mod shortcut;
pub mod update;

pub use manifest::{Manifest, VersionInfo};
