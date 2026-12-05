//! The jobs of `fn8-update.exe` and `fn8-setup.exe`: the first install, the update check of
//! the app (local folders and GitHub Releases), the download of a release, the update
//! itself, and the setup from GitHub.

use std::io;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::layout::Layout;
use crate::manifest::VersionInfo;
use crate::online::{self, OnlineError, Progress, Release};
use crate::package::{self, Package, PackageError};
use crate::process::{self, Running};
use crate::recorder;
use crate::shortcut::{self, ShortcutReport};

/// The longest wait for the recorder and the app to exit before the swap.
pub const EXIT_WAIT: Duration = Duration::from_secs(15);
/// The longest wait for the new recorder to answer `GetStatus`.
pub const ANSWER_WAIT: Duration = Duration::from_secs(10);
/// The longest wait for a failed new recorder to exit before the rollback.
pub const ROLLBACK_EXIT_WAIT: Duration = Duration::from_secs(2);

/// The recorder program in `app`.
pub const RECORDER_EXE: &str = "fn8.exe";
/// The app program in `app`.
pub const APP_EXE: &str = "fn8-ui.exe";
/// The flag that tells the app which version the update installed.
pub const UPDATED_FLAG: &str = "--updated";

/// Why a job failed.
#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    /// The package is incomplete or invalid.
    #[error(transparent)]
    Package(#[from] PackageError),
    /// The package is not newer than the installed version.
    #[error("{package} is not newer than the installed {installed}")]
    NotNewer {
        /// The package version.
        package: String,
        /// The installed version.
        installed: String,
    },
    /// Programs of the install folder run (first install only).
    #[error("fn8 runs ({}). Use Install in the app, or quit fn8 first", names(.0))]
    Running(Vec<Running>),
    /// The online channel failed (network, signature, download).
    #[error(transparent)]
    Online(#[from] OnlineError),
    /// GitHub has no release of fn8 yet.
    #[error("there is no fn8 release yet")]
    NoRelease,
    /// A file operation failed.
    #[error(transparent)]
    Io(#[from] io::Error),
}

fn names(running: &[Running]) -> String {
    running
        .iter()
        .map(|r| {
            r.exe
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// What [`install`] did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstallReport {
    /// The installed version.
    pub version: VersionInfo,
    /// The shortcuts.
    pub shortcuts: ShortcutReport,
}

/// First install (or a direct install while fn8 does not run): copies the package into
/// `app`, then writes the `fn8` shortcut to the installed `fn8-ui.exe` in each of
/// `shortcut_dirs` and deletes the shortcuts of the old test build there.
pub fn install(
    layout: &Layout,
    package_dir: &Path,
    shortcut_dirs: &[PathBuf],
) -> Result<InstallReport, UpdateError> {
    layout.recover()?;
    let package = package::verify(package_dir)?;
    let running = process::running_in(&layout.app())?;
    if !running.is_empty() {
        return Err(UpdateError::Running(running));
    }
    std::fs::create_dir_all(layout.root())?;
    if let Err(e) = layout.install(&package, |_| Ok(())) {
        layout.recover()?;
        return Err(e.into());
    }
    layout.finish()?;
    let shortcuts =
        shortcut::make_shortcuts(shortcut_dirs, &layout.app().join(APP_EXE), layout.root())?;
    tracing::info!(
        "installed {} into {}",
        package.manifest.info().package_name(),
        layout.app().display()
    );
    Ok(InstallReport {
        version: package.manifest.info(),
        shortcuts,
    })
}

/// A newer version for the app: a complete package in a local folder, or the newest
/// release on GitHub.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateInfo {
    /// The version, for example `0.1.413`.
    pub version: String,
    /// The short git commit.
    pub sha: String,
    /// The build time in UTC.
    pub built_at: String,
    /// The subjects of the merge commits since the previous package.
    pub notes: Vec<String>,
    /// The package folder. `None`: the release on GitHub, which `--download` fetches first.
    pub package: Option<PathBuf>,
}

impl UpdateInfo {
    fn new(info: VersionInfo, notes: Vec<String>, package: Option<PathBuf>) -> UpdateInfo {
        UpdateInfo {
            version: info.version,
            sha: info.sha,
            built_at: info.built_at,
            notes,
            package,
        }
    }
}

/// The answer of `fn8-update --check`: one JSON line on stdout.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckResult {
    /// The installed version, or `None`.
    pub installed: Option<VersionInfo>,
    /// The newest newer version, or `None`.
    pub update: Option<UpdateInfo>,
    /// Why the online check failed, or `None`.
    pub error: Option<String>,
}

/// Looks in the folders `local` for a complete package that is newer than the version in
/// `layout`, and with `online` (a release URL) also at the newest signed release. The newer
/// one wins; at the same version, the local package (no download). Writes nothing: the
/// check runs while the app is open. Without `online`, no network.
pub fn check(layout: &Layout, local: &[&Path], online: Option<&str>) -> CheckResult {
    let installed = layout.installed();
    let mut update: Option<(VersionInfo, UpdateInfo)> = local
        .iter()
        .filter_map(|dir| package::find_update(dir, installed.as_ref()))
        .max_by(|a, b| a.manifest.info().order(&b.manifest.info()))
        .map(|Package { dir, manifest }| {
            let info = manifest.info();
            (
                info.clone(),
                UpdateInfo::new(info, manifest.notes, Some(dir)),
            )
        });
    let mut error = None;
    match online.map(online::fetch_latest) {
        None | Some(Ok(None)) => {}
        Some(Ok(Some(release))) => {
            let info = release.manifest.info();
            let newer_than_local = update
                .as_ref()
                .is_none_or(|(local, _)| info.is_newer_than(Some(local)));
            if info.is_newer_than(installed.as_ref()) && newer_than_local {
                let notes = release.manifest.notes;
                update = Some((info.clone(), UpdateInfo::new(info, notes, None)));
            }
        }
        Some(Err(e)) => {
            tracing::warn!("online check failed: {e}");
            error = Some(e.to_string());
        }
    }
    CheckResult {
        installed,
        update: update.map(|(_, info)| info),
        error,
    }
}

/// The newest signed release below `base` when it is newer than the installed version.
fn newer_release(layout: &Layout, base: &str) -> Result<Release, UpdateError> {
    let release = online::fetch_latest(base)?.ok_or(UpdateError::NoRelease)?;
    let installed = layout.installed();
    let info = release.manifest.info();
    if !info.is_newer_than(installed.as_ref()) {
        return Err(UpdateError::NotNewer {
            package: info.package_name(),
            installed: installed.map_or_else(String::new, |i| i.package_name()),
        });
    }
    Ok(release)
}

/// Downloads the newest signed release below `base` into `downloads` (see
/// [`online::download`]): only the files that differ from the installed app. The result is
/// a verified package for [`update`]. Fails when the release is not newer than the installed
/// version.
pub fn download(
    layout: &Layout,
    downloads: &Path,
    base: &str,
    progress: impl FnMut(Progress),
    cancel: &AtomicBool,
) -> Result<Package, UpdateError> {
    let release = newer_release(layout, base)?;
    tracing::info!(
        "downloading {} from {base}",
        release.manifest.info().package_name()
    );
    Ok(online::download(
        &release, layout, downloads, progress, cancel,
    )?)
}

/// One JSON line of `fn8-update --download` on stdout.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DownloadLine {
    /// Bytes downloaded so far, of all bytes to download.
    Progress {
        /// Bytes downloaded.
        done_bytes: u64,
        /// Bytes to download in all.
        total_bytes: u64,
    },
    /// The verified package, ready for `--update`.
    Done {
        /// The package folder.
        package: PathBuf,
    },
    /// The download failed: nothing changed.
    Failed {
        /// Why.
        error: String,
    },
    /// The download was cancelled: nothing changed.
    Cancelled,
}

/// What [`setup`] did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SetupOutcome {
    /// The release was installed.
    Installed(InstallReport),
    /// The newest release is installed already; the shortcuts were written again.
    Current {
        /// The installed version.
        version: VersionInfo,
        /// The shortcuts.
        shortcuts: ShortcutReport,
    },
}

/// `fn8-setup.exe`: downloads the newest signed release below `base` into `downloads`,
/// verifies it, installs it with [`install`] (the shortcuts too) and deletes the download.
/// When that release is installed already, only the shortcuts are written again.
pub fn setup(
    layout: &Layout,
    downloads: &Path,
    base: &str,
    shortcut_dirs: &[PathBuf],
    progress: impl FnMut(Progress),
    cancel: &AtomicBool,
) -> Result<SetupOutcome, UpdateError> {
    layout.recover()?;
    let running = process::running_in(&layout.app())?;
    if !running.is_empty() {
        return Err(UpdateError::Running(running));
    }
    let release = match newer_release(layout, base) {
        Ok(release) => release,
        Err(UpdateError::NotNewer { .. }) => {
            let version = layout.installed().ok_or(UpdateError::NoRelease)?;
            let shortcuts = shortcut::make_shortcuts(
                shortcut_dirs,
                &layout.app().join(APP_EXE),
                layout.root(),
            )?;
            return Ok(SetupOutcome::Current { version, shortcuts });
        }
        Err(e) => return Err(e),
    };
    let package = online::download(&release, layout, downloads, progress, cancel)?;
    let report = install(layout, &package.dir, shortcut_dirs);
    if let Err(e) = std::fs::remove_dir_all(&package.dir) {
        tracing::warn!("the download {} stays: {e}", package.dir.display());
    }
    Ok(SetupOutcome::Installed(report?))
}

/// The settings of one update.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdatePlan {
    /// The install root.
    pub layout: Layout,
    /// The package folder.
    pub package_dir: PathBuf,
    /// The recorder pipe ([`fn8_ipc::pipe_name`], or a test pipe).
    pub pipe: String,
    /// Flags for the started recorder (tests: `--synthetic`, `--pipe` and others).
    pub recorder_args: Vec<String>,
}

/// What [`update`] did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateOutcome {
    /// The new version runs and answered `GetStatus`.
    Updated {
        /// The new version.
        version: String,
    },
    /// The new recorder failed: the old version runs again.
    RolledBack {
        /// The new version that failed.
        version: String,
        /// Why.
        reason: String,
    },
    /// The programs did not exit within [`EXIT_WAIT`]: nothing changed.
    NotReplaced {
        /// The programs that still ran.
        running: Vec<Running>,
    },
}

/// The update: `Quit` to the recorder, a wait (at most [`EXIT_WAIT`]) until no program of
/// `app` runs, the swap, then the new recorder. When it answers `GetStatus` within
/// [`ANSWER_WAIT`], `app.old` is deleted and the app starts with `--updated <version>`.
/// Otherwise the old version comes back and starts. On an error before the swap, the old
/// version starts again. No process is ended by force.
pub fn update(plan: &UpdatePlan) -> Result<UpdateOutcome, UpdateError> {
    let layout = &plan.layout;
    let result = replace(plan);
    match &result {
        Ok(UpdateOutcome::Updated { .. } | UpdateOutcome::RolledBack { .. }) => {}
        Ok(UpdateOutcome::NotReplaced { running }) => {
            tracing::warn!("not replaced: {} still run", names(running));
            start_programs(plan);
        }
        Err(e) => {
            tracing::error!("update failed: {e}");
            if let Err(e) = layout.recover() {
                tracing::error!("recover failed: {e}");
            }
            start_programs(plan);
        }
    }
    result
}

fn replace(plan: &UpdatePlan) -> Result<UpdateOutcome, UpdateError> {
    let layout = &plan.layout;
    layout.recover()?;
    let package = package::verify(&plan.package_dir)?;
    let version = package.manifest.version.clone();
    let installed = layout.installed();
    if !package.manifest.info().is_newer_than(installed.as_ref()) {
        return Err(UpdateError::NotNewer {
            package: package.manifest.info().package_name(),
            installed: installed.map_or_else(String::new, |i| i.package_name()),
        });
    }

    let deadline = Instant::now() + EXIT_WAIT;
    let quit = recorder::send_quit(&plan.pipe, deadline);
    tracing::info!("quit request to the recorder: {quit:?}");
    let running = process::wait_until_none_in(&layout.app(), deadline)?;
    if !running.is_empty() {
        return Ok(UpdateOutcome::NotReplaced { running });
    }

    tracing::info!(
        "replacing the files with {}",
        package.manifest.info().package_name()
    );
    layout.install(&package, |_| Ok(()))?;

    tracing::info!("starting the new recorder {version}");
    let started = Instant::now();
    let reason = match start_recorder(plan) {
        Ok(mut child) => {
            if recorder::answers_status(&plan.pipe, &mut child, ANSWER_WAIT) {
                if let Err(e) = layout.finish() {
                    tracing::warn!("app.old stays: {e}");
                }
                start_app(plan, Some(&version));
                tracing::info!(
                    "updated to {version}: the recorder answered after {} ms",
                    started.elapsed().as_millis()
                );
                return Ok(UpdateOutcome::Updated { version });
            }
            let reason = match child.try_wait() {
                Ok(Some(status)) => format!("the new recorder ended ({status})"),
                _ => format!(
                    "the new recorder did not answer within {} s",
                    ANSWER_WAIT.as_secs()
                ),
            };
            stop_failed_recorder(plan, &mut child);
            reason
        }
        Err(e) => format!("the new recorder did not start: {e}"),
    };
    tracing::warn!("{reason}: rolling back");
    layout.rollback()?;
    start_programs(plan);
    tracing::info!(
        "rolled back {} ms after the start of {version}",
        started.elapsed().as_millis()
    );
    Ok(UpdateOutcome::RolledBack { version, reason })
}

/// Asks a failed new recorder to quit and waits [`ROLLBACK_EXIT_WAIT`] for its end. A
/// recorder that does not end keeps running; the rollback renames its folder anyway.
fn stop_failed_recorder(plan: &UpdatePlan, child: &mut Child) {
    let deadline = Instant::now() + ROLLBACK_EXIT_WAIT;
    if child.try_wait().ok().flatten().is_none() {
        let _ = recorder::send_quit(&plan.pipe, deadline);
    }
    match process::wait_until_none_in(&plan.layout.app(), deadline) {
        Ok(running) if !running.is_empty() => {
            tracing::warn!("{} does not end: it keeps running", names(&running));
        }
        Ok(_) => {}
        Err(e) => tracing::warn!("cannot read the process list: {e}"),
    }
}

fn start_recorder(plan: &UpdatePlan) -> io::Result<Child> {
    process::start_hidden(
        &plan.layout.app().join(RECORDER_EXE),
        &plan.recorder_args,
        plan.layout.root(),
    )
}

fn start_app(plan: &UpdatePlan, updated: Option<&str>) {
    let args: Vec<&str> = updated.map_or_else(Vec::new, |version| vec![UPDATED_FLAG, version]);
    if let Err(e) =
        process::start_hidden(&plan.layout.app().join(APP_EXE), args, plan.layout.root())
    {
        tracing::error!("cannot start {APP_EXE}: {e}");
    }
}

/// Starts the recorder (when no recorder of `app` runs) and the app from `app`, after a
/// failed or refused update.
fn start_programs(plan: &UpdatePlan) {
    let recorder_runs = process::running_in(&plan.layout.app()).is_ok_and(|running| {
        running.iter().any(|r| {
            r.exe
                .file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case(RECORDER_EXE))
        })
    });
    if !recorder_runs && let Err(e) = start_recorder(plan) {
        tracing::error!("cannot start {RECORDER_EXE}: {e}");
    }
    start_app(plan, None);
}
