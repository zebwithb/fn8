//! The calls of the app that reach the real PC and not the backend: the gate of the demo.
//!
//! Most calls of `fn8_ui::AppState` go to its backend, and a test, a picture or `--demo` has the
//! mock backend. The calls of [`RealCall`] do not: they start the updater, play a sound, open
//! File Explorer, a Windows settings page or a picker, read the programs and the folders of the
//! PC, or write the clipboard. A screen makes each of them through
//! [`super::AppModel::real`] with its [`RealCall`]. A quiet model (a test, a picture,
//! `--demo`) never runs the job: it shows the snackbar `Not in demo` with the name of the
//! action.
//!
//! `tests/model.rs` reads `crates/fn8-ui/src/app.rs`: a public method of `AppState` that
//! reaches the PC and is neither in [`RealCall::ALL`] nor in [`REAL_READS`] fails the test, and
//! a source file that names the method of a [`RealCall`] with no `RealCall::<name>` of it
//! fails the source check ([`gate_failures`]).

/// A call of the app that reaches the real PC. See the module doc.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RealCall {
    /// `check_update`: runs `fn8-update.exe` and can go online.
    CheckUpdate,
    /// `install_update`: downloads the update and starts `fn8-update.exe`, then the app exits.
    InstallUpdate,
    /// `cancel_update`: stops the download of `Install`.
    CancelUpdate,
    /// `open_config`: opens the config file in another program.
    OpenConfig,
    /// `log_folder`: the log folder of the user.
    LogFolder,
    /// `open_log_folder`: opens File Explorer.
    OpenLogFolder,
    /// `export_logs`: writes a zip into Downloads and puts it on the clipboard.
    ExportLogs,
    /// `start_recorder`: starts `fn8.exe`.
    StartRecorder,
    /// `play_save_sound`: plays a sound.
    PlaySaveSound,
    /// `running_programs`: the programs that run on the PC.
    RunningPrograms,
    /// `pc_check`: the PC check of the real PC.
    PcCheck,
    /// `open_windows_settings`: opens a page of the Windows settings.
    OpenWindowsSettings,
    /// `scan_games`: the game folders of the PC.
    ScanGames,
    /// `game_programs`: the programs with a window.
    GamePrograms,
    /// `check_game_folder`: the game folders of the PC.
    CheckGameFolder,
    /// `pick_folder`: the folder picker of Windows.
    PickFolder,
    /// `pick_program`: the file picker of Windows.
    PickProgram,
    /// `drag_files` (`fn8_ui::drag`): the drag of clip files out of the window.
    DragFiles,
}

impl RealCall {
    /// Each real call.
    pub const ALL: [RealCall; 18] = [
        RealCall::CheckUpdate,
        RealCall::InstallUpdate,
        RealCall::CancelUpdate,
        RealCall::OpenConfig,
        RealCall::LogFolder,
        RealCall::OpenLogFolder,
        RealCall::ExportLogs,
        RealCall::StartRecorder,
        RealCall::PlaySaveSound,
        RealCall::RunningPrograms,
        RealCall::PcCheck,
        RealCall::OpenWindowsSettings,
        RealCall::ScanGames,
        RealCall::GamePrograms,
        RealCall::CheckGameFolder,
        RealCall::PickFolder,
        RealCall::PickProgram,
        RealCall::DragFiles,
    ];

    /// The method of `fn8_ui::AppState` (or of `fn8_ui::drag`) that makes the call.
    pub const fn method(self) -> &'static str {
        match self {
            RealCall::CheckUpdate => "check_update",
            RealCall::InstallUpdate => "install_update",
            RealCall::CancelUpdate => "cancel_update",
            RealCall::OpenConfig => "open_config",
            RealCall::LogFolder => "log_folder",
            RealCall::OpenLogFolder => "open_log_folder",
            RealCall::ExportLogs => "export_logs",
            RealCall::StartRecorder => "start_recorder",
            RealCall::PlaySaveSound => "play_save_sound",
            RealCall::RunningPrograms => "running_programs",
            RealCall::PcCheck => "pc_check",
            RealCall::OpenWindowsSettings => "open_windows_settings",
            RealCall::ScanGames => "scan_games",
            RealCall::GamePrograms => "game_programs",
            RealCall::CheckGameFolder => "check_game_folder",
            RealCall::PickFolder => "pick_folder",
            RealCall::PickProgram => "pick_program",
            RealCall::DragFiles => "drag_files",
        }
    }

    /// The name of the variant, as a screen writes it after `RealCall::`.
    pub const fn name(self) -> &'static str {
        match self {
            RealCall::CheckUpdate => "CheckUpdate",
            RealCall::InstallUpdate => "InstallUpdate",
            RealCall::CancelUpdate => "CancelUpdate",
            RealCall::OpenConfig => "OpenConfig",
            RealCall::LogFolder => "LogFolder",
            RealCall::OpenLogFolder => "OpenLogFolder",
            RealCall::ExportLogs => "ExportLogs",
            RealCall::StartRecorder => "StartRecorder",
            RealCall::PlaySaveSound => "PlaySaveSound",
            RealCall::RunningPrograms => "RunningPrograms",
            RealCall::PcCheck => "PcCheck",
            RealCall::OpenWindowsSettings => "OpenWindowsSettings",
            RealCall::ScanGames => "ScanGames",
            RealCall::GamePrograms => "GamePrograms",
            RealCall::CheckGameFolder => "CheckGameFolder",
            RealCall::PickFolder => "PickFolder",
            RealCall::PickProgram => "PickProgram",
            RealCall::DragFiles => "DragFiles",
        }
    }

    /// The word of the action in the snackbar of the demo, for example `Install`.
    pub const fn label(self) -> &'static str {
        match self {
            RealCall::CheckUpdate => "Check",
            RealCall::InstallUpdate => "Install",
            RealCall::CancelUpdate => "Cancel",
            RealCall::OpenConfig => "Config file",
            RealCall::LogFolder => "Logs",
            RealCall::OpenLogFolder => "Log folder",
            RealCall::ExportLogs => "Export logs",
            RealCall::StartRecorder => "Start",
            RealCall::PlaySaveSound => "Play",
            RealCall::RunningPrograms => "Programs",
            RealCall::PcCheck => "PC check",
            RealCall::OpenWindowsSettings => "Open",
            RealCall::ScanGames => "Games",
            RealCall::GamePrograms => "Add game",
            RealCall::CheckGameFolder => "Game folder",
            RealCall::PickFolder => "Folder",
            RealCall::PickProgram => "Program",
            RealCall::DragFiles => "Drag",
        }
    }
}

/// The public methods of `fn8_ui::AppState` that read the PC but change nothing, show nothing
/// and write nothing, with the reason: a quiet model may call them.
pub const REAL_READS: &[(&str, &str)] = &[
    ("font_families", "the names of the fonts of Windows"),
    ("app_info", "the version file next to the program"),
    (
        "start",
        "the real start; the model calls it only for Startup::Real",
    ),
];

/// The failures of the gate in 1 source file `file`: each method of a [`RealCall`] that the
/// file calls (`.method(`) needs a `RealCall::<name>` in the same file (the call through
/// [`super::AppModel::real`]). `model.rs` and `model/real.rs` hold the gate and are skipped.
pub fn gate_failures(file: &str, source: &str) -> Vec<String> {
    let file = file.replace('\\', "/");
    if file.ends_with("src/model.rs") || file.ends_with("src/model/real.rs") {
        return Vec::new();
    }
    RealCall::ALL
        .iter()
        .filter(|call| {
            let named = source.contains(&format!(".{}(", call.method()));
            named && !source.contains(&format!("RealCall::{}", call.name()))
        })
        .map(|call| {
            format!(
                "{file}: `{}` with no `RealCall::{}`; call it through AppModel::real",
                call.method(),
                call.name()
            )
        })
        .collect()
}

/// The public methods of `AppState` in the source `app` (the text of
/// `crates/fn8-ui/src/app.rs`) whose body reaches the PC past the backend, and that are neither
/// a [`RealCall`] nor in [`REAL_READS`].
pub fn ungated_methods(app: &str) -> Vec<String> {
    /// The paths of the code of `fn8-ui` and its crates that reach the PC.
    const REACHES: [&str; 11] = [
        "crate::system::",
        "crate::clipboard::",
        "crate::drag::",
        "crate::pc_facts::",
        "crate::app_log::",
        "crate::log_export::",
        "crate::pc_check::",
        "PcFolders::of_this_pc",
        "fn8_export::font_families",
        "self.checks.run",
        "self.pc_check_in_background",
    ];
    let mut ungated = Vec::new();
    let mut rest = app;
    while let Some(at) = rest.find("\n    pub fn ") {
        let body = &rest[at + "\n    pub fn ".len()..];
        let name: String = body
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        // The body ends with the first closing brace at the depth of the method.
        let end = body.find("\n    }").unwrap_or(body.len());
        let text = &body[..end];
        let reaches = REACHES.iter().any(|path| text.contains(path));
        let known = RealCall::ALL.iter().any(|call| call.method() == name)
            || REAL_READS.iter().any(|(read, _)| *read == name);
        if reaches && !known {
            ungated.push(name);
        }
        rest = &body[end..];
    }
    ungated
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gate_finds_a_call_with_no_real_call() {
        let bad = "model.call(cx, |app| app.install_update(true));";
        assert_eq!(gate_failures("src/screens/settings/app.rs", bad).len(), 1);
        let good = "model.real(RealCall::InstallUpdate, cx, |app| app.install_update(true));";
        assert!(gate_failures("src/screens/settings/app.rs", good).is_empty());
    }

    #[test]
    fn a_method_that_reaches_the_pc_must_be_known() {
        let app = "impl AppState {\n    pub fn read_config(&self) {\n        self.backend.read_config()\n    }\n    pub fn beep(&self) {\n        crate::system::beep();\n    }\n    pub fn install_update(&self) {\n        crate::system::install_update();\n    }\n}\n";
        assert_eq!(ungated_methods(app), vec!["beep".to_owned()]);
    }
}
