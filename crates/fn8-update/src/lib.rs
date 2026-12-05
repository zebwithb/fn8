//! `fn8-update.exe` and `fn8-setup.exe`: the install folder, the `fn8` shortcut and the
//! in-app update of fn8 (work packages WP-UP1 and WP-UP3, `docs/install.md`).
//!
//! There are two update channels. The local channel is a folder that `scripts/publish.ps1`
//! fills on the PC of the integrator. The online channel is GitHub Releases
//! (`scripts/release.ps1`): only this crate makes network calls, only for updates, and sends
//! no user data. Every package of both channels is signed: the updater installs only files
//! listed in a manifest with a valid Ed25519 signature of a key in [`sign::TRUSTED_KEYS`].
//! The updater never ends a process by force.
//!
//! # API
//!
//! - [`manifest`]: `manifest.json` of a package ([`Manifest`]: version, sha, built_at,
//!   notes, each file with its SHA-256 and size), `version.json` of the install folder
//!   ([`VersionInfo`]), the build order ([`VersionInfo::is_newer_than`]: the higher
//!   `major.minor.patch`, then the later build time) and [`manifest::utc_now`].
//! - [`sign`]: the release key ([`sign::generate_key`], a file only the user can read),
//!   [`sign::sign`] and [`sign::verify`] of the manifest bytes, [`sign::TRUSTED_KEYS`].
//! - [`package`]: [`package::write_manifest`] (publish, signed with a key),
//!   [`package::verify`] (the signature first, then each file with its size and SHA-256),
//!   [`package::find_update`] (the newest complete package that is newer than the installed
//!   one).
//! - [`online`]: the newest signed release ([`online::fetch_latest`]: 2 requests) and its
//!   download ([`online::download`]: only the files that differ from the installed app, into
//!   a `.part` folder, verified, then renamed).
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
//!   [`update::check`] (the JSON of `--check` for the app: [`update::CheckResult`], local
//!   folders and, with `--online`, the release), [`update::download`] (the JSON lines of
//!   `--download`: [`update::DownloadLine`]), [`update::update`] (Quit, wait at most 15 s,
//!   swap, new recorder, `GetStatus` within 10 s or rollback, then the app with
//!   `--updated <version>`) and [`update::setup`] (`fn8-setup.exe`).
//! - [`paths::Paths`]: the default folders under `%LOCALAPPDATA%`, the release URL, and the
//!   environment overrides `FN8_INSTALL_ROOT`, `FN8_UPDATES_DIR`, `FN8_DOWNLOADS_DIR`,
//!   `FN8_SHORTCUT_DIRS`, `FN8_LOG_DIR`, `FN8_RELEASE_URL`.
//! - [`cli`]: the flags of `fn8-update.exe`. [`logging`]: its log file.

#[cfg(not(windows))]
compile_error!("fn8-update is a Windows program: it needs the Windows shell and process list");

pub mod cli;
pub mod layout;
pub mod logging;
pub mod manifest;
pub mod online;
pub mod package;
pub mod paths;
pub mod process;
pub mod recorder;
pub mod sha256;
pub mod shortcut;
pub mod sign;
pub mod update;

pub use manifest::{Manifest, VersionInfo};
