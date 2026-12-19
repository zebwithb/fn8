//! The start of the app process, before its window: the flags of the updater and of the tray
//! of the recorder, the single instance, the log, and the recorder.
//!
//! The order of a start: [`Flags::parse`], [`claim_instance`] (a second start brings the open
//! window to the front and exits), [`open_backend`], then the window.

use fn8_types::ipc::Screen;

use crate::real::RealBackend;
use crate::single_instance::{SingleInstanceGuard, UI_INSTANCE_MUTEX, focus_running_window};

/// The flags of a start of the app.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Flags {
    /// `--updated <version>` (from `fn8-update.exe`): the version that the update installed.
    /// The window opens Settings > App with the snackbar `Updated`.
    pub updated: Option<String>,
    /// `--screen library|settings` (from the tray of `fn8.exe`): the screen to open.
    pub screen: Option<Screen>,
}

impl Flags {
    /// The values of `--updated <version>` and `--screen library|settings`. Other arguments
    /// are ignored.
    pub fn parse(mut args: impl Iterator<Item = String>) -> Flags {
        let mut flags = Flags::default();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--updated" => flags.updated = args.next(),
                "--screen" => {
                    flags.screen = match args.next().as_deref() {
                        Some("library") => Some(Screen::Library),
                        Some("settings") => Some(Screen::Settings),
                        _ => None,
                    }
                }
                _ => {}
            }
        }
        flags
    }
}

/// One copy per user: the guard of this copy, which must live until the app exits. Then the log
/// of the app starts (`fn8-ui.log`, [`crate::app_log`]). `None`: the app must exit now, because
/// another copy runs (its window came to the front) or the guard failed; the log then goes to
/// stderr only.
pub fn claim_instance() -> Option<SingleInstanceGuard> {
    match SingleInstanceGuard::acquire(UI_INSTANCE_MUTEX) {
        Ok(Some(guard)) => {
            crate::app_log::init();
            Some(guard)
        }
        Ok(None) => {
            crate::app_log::init_stderr();
            if !focus_running_window() {
                tracing::info!("fn8-ui is already running, but its window was not found");
            }
            None
        }
        Err(err) => {
            crate::app_log::init_stderr();
            tracing::warn!("could not acquire single-instance guard: {err}");
            None
        }
    }
}

/// The [`RealBackend`] of the current Windows user, before the window opens. After an update
/// (`updated`), Windows Explorer loads each icon again first, so the taskbar button of the
/// window gets the icon of this version. When the recorder pipe is absent, it starts `fn8.exe`
/// from its own folder, hidden. (A recorder of another version starts again through the
/// backend, once: `Status.version`.)
pub fn open_backend(updated: bool) -> Result<RealBackend, Box<dyn std::error::Error>> {
    if updated {
        crate::shell_icons::reload();
    }
    let backend = RealBackend::open_default()?;
    if !crate::system::recorder_pipe_exists(&fn8_ipc::pipe_name())
        && let Err(err) = crate::system::start_recorder()
    {
        tracing::warn!("cannot start the recorder: {err}");
    }
    Ok(backend)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The flags of the updater and of the tray of the recorder (`fn8::app::tray::app_args`).
    #[test]
    fn the_flags_of_the_updater_and_the_tray_parse() {
        let parse = |line: &str| {
            let flags = Flags::parse(line.split_whitespace().map(str::to_owned));
            (flags.updated, flags.screen)
        };
        assert_eq!(parse(""), (None, None));
        assert_eq!(parse("--updated 0.1.240"), (Some("0.1.240".into()), None));
        assert_eq!(parse("--screen settings"), (None, Some(Screen::Settings)));
        assert_eq!(parse("--screen library"), (None, Some(Screen::Library)));
        assert_eq!(parse("--screen nope"), (None, None));
    }
}
