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
//! reaches the PC and is neither in [`RealCall::ALL`] nor in [`REAL_READS`] fails the test. The
//! source check of `tests/look.rs` runs [`gate_failures`] on each source file: each call of the
//! method of a [`RealCall`] needs its `RealCall::<name>` in the same statement, and a file of a
//! screen, of the kit or of the queue calls no free function of `fn8_ui` that reaches the PC
//! ([`FREE_CALLS`]) and no call of GPUI that reaches the PC or shows something
//! ([`GPUI_CALLS`]; the text input of the kit may use the clipboard).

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

    /// A read that a screen makes when it opens (`scan_games`, `game_programs`,
    /// `running_programs`, `log_folder`): a quiet model shows no `Not in demo` for it, and its
    /// method of the model gives sample data (`AppModel::scan_games` and the others).
    pub const fn is_read(self) -> bool {
        matches!(
            self,
            RealCall::ScanGames
                | RealCall::GamePrograms
                | RealCall::RunningPrograms
                | RealCall::LogFolder
        )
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

/// The free functions of `fn8_ui` that reach the PC: a screen uses the methods of the model
/// instead ([`super::AppModel::drag_out`]; the shell opens the backend).
pub const FREE_CALLS: [&str; 2] = ["drag_files(", "open_backend("];

/// The methods of GPUI that reach the PC, show something outside the window, or change the
/// window or the app (GPUI 0.3.0 `App` and `Window`). The text input of the kit
/// (`kit/input.rs`) may use the 2 calls of the clipboard: Ctrl+C, Ctrl+X and Ctrl+V are the
/// action of the user.
pub const GPUI_CALLS: [&str; 33] = [
    "open_url",
    "open_with_system",
    "reveal_path",
    "prompt_for_paths",
    "prompt_for_new_path",
    "prompt",
    "write_to_clipboard",
    "read_from_clipboard",
    "read_from_clipboard_async",
    "write_to_primary",
    "read_from_primary",
    "write_credentials",
    "read_credentials",
    "delete_credentials",
    "register_url_scheme",
    "add_recent_document",
    "update_jump_list",
    "set_dock_menu",
    "set_menus",
    "show_system_notification",
    "prevent_idle_sleep",
    "restart",
    "quit",
    "hide_other_apps",
    "activate",
    "activate_window",
    "open_window",
    "play_system_bell",
    "request_attention",
    "minimize_window",
    "toggle_fullscreen",
    "start_window_move",
    "preview_file",
];

/// The GPUI calls of the clipboard, which `kit/input.rs` may make.
const CLIPBOARD: [&str; 2] = ["write_to_clipboard", "read_from_clipboard"];

/// The failures of the gate in 1 source file `file` (its path from the crate folder, for
/// example `src/screens/library/mod.rs`):
///
/// - each call of the method of a [`RealCall`] (`.method(`) needs `RealCall::<name>` in the
///   same statement (the call through [`super::AppModel::real`]); a comment does not count;
/// - a file under `src/screens/` or `src/kit/`, and `src/shell/queue.rs`, calls no function of
///   [`FREE_CALLS`] and no method of [`GPUI_CALLS`] (`kit/input.rs` may use the clipboard).
///
/// `model.rs` and `model/real.rs` hold the gate and are skipped.
pub fn gate_failures(file: &str, source: &str) -> Vec<String> {
    let file = file.replace('\\', "/");
    if file.ends_with("src/model.rs") || file.ends_with("src/model/real.rs") {
        return Vec::new();
    }
    let code = without_comments(source);
    let line_of = |at: usize| code[..at].matches('\n').count() + 1;
    let mut failures = Vec::new();
    for call in RealCall::ALL {
        let method = format!(".{}(", call.method());
        let named = format!("RealCall::{}", call.name());
        for (at, _) in code.match_indices(&method) {
            if !statement_at(&code, at).contains(&named) {
                failures.push(format!(
                    "{file}:{}: `{}` with no `{named}` in its statement; call it through \
                     AppModel::real",
                    line_of(at),
                    call.method(),
                ));
            }
        }
    }
    let screen = file.contains("src/screens/")
        || file.contains("src/kit/")
        || file.ends_with("src/shell/queue.rs");
    if !screen {
        return failures;
    }
    for name in FREE_CALLS {
        for (at, _) in code.match_indices(name) {
            let free = code[..at]
                .chars()
                .next_back()
                .is_none_or(|c| !(c.is_alphanumeric() || c == '_'));
            if free {
                failures.push(format!(
                    "{file}:{}: `{name}..)` reaches the PC; use the model",
                    line_of(at)
                ));
            }
        }
    }
    for name in GPUI_CALLS {
        if CLIPBOARD.contains(&name) && file.ends_with("src/kit/input.rs") {
            continue;
        }
        for (at, _) in code.match_indices(&format!(".{name}(")) {
            failures.push(format!(
                "{file}:{}: `{name}` of GPUI reaches the PC or shows something",
                line_of(at)
            ));
        }
    }
    failures
}

/// `source` with each `//` comment blanked (not in a string literal), so the line numbers stay.
fn without_comments(source: &str) -> String {
    source
        .lines()
        .map(|line| {
            let mut quoted = false;
            let mut escaped = false;
            let bytes = line.as_bytes();
            for (at, &byte) in bytes.iter().enumerate() {
                match byte {
                    b'\\' if quoted && !escaped => {
                        escaped = true;
                        continue;
                    }
                    b'"' if !escaped => quoted = !quoted,
                    b'/' if !quoted && bytes.get(at + 1) == Some(&b'/') => return &line[..at],
                    _ => {}
                }
                escaped = false;
            }
            line
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The statement of `code` around the byte `at`: back to a `;` or the `{` of a block, and on to
/// a `;` or the `}` of a block, past the parentheses of the expression and the braces of a
/// closure body (`model.real(RealCall::X, cx, move |app| { app.x() })` is 1 statement).
fn statement_at(code: &str, at: usize) -> &str {
    let bytes = code.as_bytes();
    let mut start = 0;
    let mut depth = 0i32;
    for index in (0..at).rev() {
        match bytes[index] {
            b')' | b']' | b'}' => depth += 1,
            b'(' | b'[' => depth = (depth - 1).max(0),
            b'{' if depth == 0 => {
                // The body of a closure (`|app| {`) is part of the statement.
                let before = code[..index].trim_end();
                if before.ends_with('|') {
                    continue;
                }
                start = index + 1;
                break;
            }
            b'{' => depth -= 1,
            b';' if depth == 0 => {
                start = index + 1;
                break;
            }
            _ => {}
        }
    }
    let mut end = code.len();
    let mut depth = 0i32;
    for (index, &byte) in bytes.iter().enumerate().skip(at) {
        match byte {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' => depth = (depth - 1).max(0),
            b'}' if depth == 0 => {
                end = index;
                break;
            }
            b'}' => depth -= 1,
            b';' if depth == 0 => {
                end = index;
                break;
            }
            _ => {}
        }
    }
    &code[start..end]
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
    fn the_gate_wants_the_real_call_in_the_same_statement() {
        let file = "src/screens/settings/app.rs";
        // A second, ungated call in a file that names the real call elsewhere.
        let second = "model.real(RealCall::InstallUpdate, cx, |app| app.install_update(true));\nmodel.call(cx, |app| app.install_update(false));";
        assert_eq!(gate_failures(file, second).len(), 1);
        // A name in a comment does not count.
        let comment = "// RealCall::InstallUpdate\nmodel.call(cx, |app| app.install_update(true));";
        assert_eq!(gate_failures(file, comment).len(), 1);
        // A closure body in braces (rustfmt) is part of the statement.
        let braces = "let task = model.real(RealCall::InstallUpdate, cx, move |app| {\n    app.install_update(online)\n});";
        assert!(gate_failures(file, braces).is_empty());
    }

    #[test]
    fn a_screen_calls_no_free_function_and_no_gpui_call_that_reaches_the_pc() {
        let drag = "fn8_ui::drag::drag_files(hwnd, &files);";
        assert_eq!(gate_failures("src/screens/library/mod.rs", drag).len(), 1);
        let backend = "let backend = fn8_ui::open_backend(false);";
        assert_eq!(gate_failures("src/shell/queue.rs", backend).len(), 1);
        for call in [
            "cx.open_url(URL);",
            "cx.prompt_for_paths(options);",
            "cx.write_to_clipboard(item);",
        ] {
            assert_eq!(gate_failures("src/kit/card.rs", call).len(), 1, "{call}");
        }
        // The text input may use the clipboard; the shell opens the backend.
        assert!(gate_failures("src/kit/input.rs", "cx.write_to_clipboard(item);").is_empty());
        assert!(gate_failures("src/shell/mod.rs", backend).is_empty());
    }

    #[test]
    fn a_method_that_reaches_the_pc_must_be_known() {
        let app = "impl AppState {\n    pub fn read_config(&self) {\n        self.backend.read_config()\n    }\n    pub fn beep(&self) {\n        crate::system::beep();\n    }\n    pub fn install_update(&self) {\n        crate::system::install_update();\n    }\n}\n";
        assert_eq!(ungated_methods(app), vec!["beep".to_owned()]);
    }
}
