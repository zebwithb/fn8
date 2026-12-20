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
//! source check of `tests/look.rs` runs [`gate_failures`] on each source file: each use of the
//! method of a [`RealCall`] (also by path or as a function value) needs its `RealCall::<name>`
//! in the same statement, and a file of a screen, of the kit or of the queue names only the
//! items of `fn8_ui` of [`FN8_UI_ALLOWED`], calls no free function of `fn8_ui` that reaches
//! the PC ([`FREE_CALLS`]) and no call of GPUI that reaches the PC or shows something
//! ([`GPUI_CALLS`]; the text input of the kit may use the clipboard). A comment and the text
//! of a string count for nothing.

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

/// The items of `fn8_ui` that a screen, the kit and the queue may name (`fn8_ui::<item>`, also
/// in a `use fn8_ui::{..}` group): the data types, the errors, the pure rules of `types`, and
/// `AppState` for the closure of a call (its methods are gated by name). Each other item (a
/// module such as `drag`, `window`, `log_export`, `games`, `system`, or a function such as
/// `claim_instance`) may reach the PC, so a screen does not name it.
pub const FN8_UI_ALLOWED: &[&str] = &[
    "types",
    "AppEvent",
    "AppResult",
    "AppState",
    "UiEvent",
    "DEV_VERSION",
    "BackendError",
    "ClipHighlight",
    "ClipList",
    "HighlightGame",
    "HighlightsUsage",
    "FindingGroup",
    "FindingLevel",
    "PcCheck",
    "PcFinding",
    "WindowsSettingsPage",
    "LogExportError",
    "AppInfo",
    "ClipCopy",
    "ClipFilter",
    "ClipSort",
    "DeletedClip",
    "EditedVersion",
    "ExportOutput",
    "ExportPrediction",
    "ExportPredictionRequest",
    "ExportRequest",
    "ExportState",
    "ExportTarget",
    "FileFacts",
    "GameProgram",
    "GameScan",
    "GpuInfo",
    "HotkeyTestResult",
    "InputDevice",
    "JobKind",
    "LibraryClip",
    "LogExport",
    "MicHealth",
    "QueuedExport",
    "RunningProgram",
    "SpeakerChange",
    "SpeakerEdit",
    "SplitSummary",
    "StorageUsage",
    "SubtitlesRequest",
    "SubtitlesStart",
    "SubtitlesStep",
    "TestKey",
    "TrackAudio",
    "UpdateInfo",
    "edits_match",
    "has_edits",
    "predict_export_budget",
    "profile_encoding",
];

/// The methods of GPUI that reach the PC, show something outside the window, or change the
/// window or the app (GPUI 0.3.0 `App` and `Window`), as a call `.name(` or by path
/// `Window::name(..)`. The text input of the kit (`kit/input.rs`) may use the 2 calls of the
/// clipboard: Ctrl+C, Ctrl+X and Ctrl+V are the action of the user. `resize` matches a call
/// with 1 argument (`Window::resize(size)`, on any receiver) and `Window::resize`: a
/// `Vec::resize(len, value)` of a screen is no call of GPUI.
pub const GPUI_CALLS: [&str; 37] = [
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
    "remove_window",
    "resize",
    "http_client",
    "screen_capture_sources",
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
/// example `src/screens/library/mod.rs`). The check reads the code with no comment (`//` and
/// `/* */`) and no text of a string or char literal:
///
/// - each use of the method of a [`RealCall`] (a call `.method(`, a call by path
///   `AppState::method(app, ..)`, a method passed as a function `.map(AppState::method)`)
///   needs `RealCall::<name>` in the same statement (the call through
///   [`super::AppModel::real`]). A read of the model is no such use: `m.scan_games(cx)`,
///   `m.game_programs(cx)`, `m.running_programs(cx)` and `m.log_folder(cx)` have the name of
///   the method of `AppState` and 1 argument, and the method of `AppState` has none. The
///   model gates these reads itself;
/// - a file under `src/screens/` or `src/kit/`, and `src/shell/queue.rs`, names no item of
///   `fn8_ui` outside [`FN8_UI_ALLOWED`] (also no `use fn8_ui as ..`), calls no function of
///   [`FREE_CALLS`] and no method of [`GPUI_CALLS`] (`kit/input.rs` may use the clipboard).
///
/// `model.rs` and `model/real.rs` hold the gate and are skipped.
pub fn gate_failures(file: &str, source: &str) -> Vec<String> {
    let file = file.replace('\\', "/");
    if file.ends_with("src/model.rs") || file.ends_with("src/model/real.rs") {
        return Vec::new();
    }
    let code = code_only(source);
    let line_of = |at: usize| code[..at].matches('\n').count() + 1;
    let mut failures = Vec::new();
    for call in RealCall::ALL {
        let named = format!("RealCall::{}", call.name());
        for at in method_uses(&code, call.method()) {
            if call.is_read() && model_read(&code, at, call.method()) {
                continue;
            }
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
    for (at, item) in fn8_ui_items(&code) {
        if !FN8_UI_ALLOWED.contains(&item.as_str()) {
            failures.push(format!(
                "{file}:{}: `fn8_ui` item `{item}` may reach the PC; use the model",
                line_of(at)
            ));
        }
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
        for (at, path) in member_uses(&code, name) {
            let gpui = match (name, path) {
                // `Window::resize(window, size)`; `v.resize(len, value)` has 2 arguments.
                ("resize", Some(owner)) => owner == "Window",
                ("resize", None) => call_arguments(&code, at + name.len()) == Some(1),
                (_, Some(owner)) => owner.starts_with(|c: char| c.is_ascii_uppercase()),
                (_, None) => true,
            };
            if gpui {
                failures.push(format!(
                    "{file}:{}: `{name}` of GPUI reaches the PC or shows something",
                    line_of(at)
                ));
            }
        }
    }
    failures
}

/// The use of `method` at `at` in `code` is the read of the model with that name
/// (`m.scan_games(cx)`): a call on a value with 1 argument. The method of `AppState` has no
/// argument (`app.scan_games()`), and its call by path has no dot (`AppState::scan_games(app)`).
fn model_read(code: &str, at: usize, method: &str) -> bool {
    code[..at].trim_end().ends_with('.') && call_arguments(code, at + method.len()) == Some(1)
}

/// A character of a Rust identifier.
fn ident(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

/// Each use of the member `name` in `code` with its offset: a call `.name(` (also with spaces
/// or a turbofish: `. name (`, `.name::<T>(`), with `None`; and a path `Owner::name` (a call
/// by path, or a function passed as a value), with the last part of the owner (`AppState`;
/// `>` for `<T>::name`). The whole identifier must match.
fn member_uses<'a>(code: &'a str, name: &str) -> Vec<(usize, Option<&'a str>)> {
    let bytes = code.as_bytes();
    let mut uses = Vec::new();
    for (at, _) in code.match_indices(name) {
        let end = at + name.len();
        if at > 0 && ident(bytes[at - 1]) || bytes.get(end).is_some_and(|&c| ident(c)) {
            continue;
        }
        let before = code[..at].trim_end();
        let after = code[end..].trim_start();
        if before.ends_with('.') && !before.ends_with("..") {
            if after.starts_with('(') || after.starts_with("::") {
                uses.push((at, None));
            }
        } else if let Some(path) = before.strip_suffix("::") {
            let path = path.trim_end();
            let owner = if path.ends_with('>') {
                ">"
            } else {
                let start = path
                    .bytes()
                    .rposition(|c| !ident(c))
                    .map_or(0, |before| before + 1);
                &path[start..]
            };
            uses.push((at, Some(owner)));
        }
    }
    uses
}

/// The byte offsets of each use of the method `method` in `code` ([`member_uses`]): a call, and
/// a path on a type (`AppState::method`, `<fn8_ui::AppState>::method`). A path whose owner is
/// a module (snake case, `fn8_view::pc_check`) is no method.
fn method_uses(code: &str, method: &str) -> Vec<usize> {
    member_uses(code, method)
        .into_iter()
        .filter(|(_, owner)| {
            owner.is_none_or(|owner| {
                owner == ">" || owner.starts_with(|c: char| c.is_ascii_uppercase())
            })
        })
        .map(|(at, _)| at)
        .collect()
}

/// The count of the arguments of the call whose name ends at `end` in `code` (the parentheses
/// after it, past a turbofish), or `None` when no call follows.
fn call_arguments(code: &str, end: usize) -> Option<usize> {
    let rest = &code[end..];
    let open = rest.find('(')?;
    let between = rest[..open].trim();
    if !between.is_empty() && !between.starts_with("::<") {
        return None;
    }
    let mut depth = 0usize;
    let mut commas = 0usize;
    let mut empty = true;
    for c in rest[open + 1..].chars() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' if depth == 0 => {
                return Some(if empty { 0 } else { commas + 1 });
            }
            ')' | ']' | '}' => depth -= 1,
            ',' if depth == 0 => commas += 1,
            c if !c.is_whitespace() => empty = false,
            _ => {}
        }
    }
    None
}

/// Each item that `code` names in `fn8_ui` (the first part of each path after `fn8_ui::`, each
/// part of a `use fn8_ui::{..}` group), with its offset. `fn8_ui` with no `::` after it (an
/// alias, `self` in a group) gives the item `fn8_ui`, which no list allows.
fn fn8_ui_items(code: &str) -> Vec<(usize, String)> {
    let bytes = code.as_bytes();
    let mut items = Vec::new();
    for (at, _) in code.match_indices("fn8_ui") {
        if at > 0 && ident(bytes[at - 1]) || bytes.get(at + 6).is_some_and(|&c| ident(c)) {
            continue;
        }
        let Some(rest) = code[at + 6..].trim_start().strip_prefix("::") else {
            items.push((at, "fn8_ui".to_owned()));
            continue;
        };
        let rest = rest.trim_start();
        let Some(group) = rest.strip_prefix('{') else {
            let name: String = rest
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            items.push((at, name));
            continue;
        };
        // The top-level parts of the group up to its closing brace.
        let mut depth = 0;
        let mut part = String::new();
        let mut parts = Vec::new();
        for c in group.chars() {
            match c {
                '{' => depth += 1,
                '}' if depth == 0 => break,
                '}' => depth -= 1,
                ',' if depth == 0 => {
                    parts.push(std::mem::take(&mut part));
                    continue;
                }
                _ => {}
            }
            part.push(c);
        }
        parts.push(part);
        for part in parts {
            let name: String = part
                .trim()
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            match name.as_str() {
                "" => {}
                "self" => items.push((at, "fn8_ui".to_owned())),
                _ => items.push((at, name)),
            }
        }
    }
    items
}

/// `source` with each comment (`//`, `/* */`, also nested) and the text of each string and
/// char literal blanked with spaces; the quotes, the line breaks and the byte offsets stay. So
/// a name in a comment or in a text does not count.
fn code_only(source: &str) -> String {
    let bytes = source.as_bytes();
    let blank = |c: u8| if c == b'\n' { b'\n' } else { b' ' };
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let next = bytes.get(at + 1).copied();
        match bytes[at] {
            b'/' if next == Some(b'/') => {
                while at < bytes.len() && bytes[at] != b'\n' {
                    out.push(b' ');
                    at += 1;
                }
            }
            b'/' if next == Some(b'*') => {
                let mut depth = 0;
                while at < bytes.len() {
                    if bytes[at..].starts_with(b"/*") {
                        depth += 1;
                        out.extend_from_slice(b"  ");
                        at += 2;
                    } else if bytes[at..].starts_with(b"*/") {
                        depth -= 1;
                        out.extend_from_slice(b"  ");
                        at += 2;
                        if depth == 0 {
                            break;
                        }
                    } else {
                        out.push(blank(bytes[at]));
                        at += 1;
                    }
                }
            }
            b'r' if (at == 0 || !ident(bytes[at - 1])) && matches!(next, Some(b'"' | b'#')) => {
                // A raw string: r"..", r#".."#.
                let hashes = bytes[at + 1..].iter().take_while(|&&c| c == b'#').count();
                if bytes.get(at + 1 + hashes) != Some(&b'"') {
                    out.push(b'r');
                    at += 1;
                    continue;
                }
                out.push(b'r');
                out.extend(std::iter::repeat_n(b'#', hashes));
                out.push(b'"');
                at += 2 + hashes;
                let mut end = vec![b'"'];
                end.extend(std::iter::repeat_n(b'#', hashes));
                while at < bytes.len() && !bytes[at..].starts_with(&end) {
                    out.push(blank(bytes[at]));
                    at += 1;
                }
                let close = end.len().min(bytes.len() - at);
                out.extend_from_slice(&bytes[at..at + close]);
                at += close;
            }
            b'"' => {
                out.push(b'"');
                at += 1;
                while at < bytes.len() {
                    match bytes[at] {
                        b'\\' => {
                            out.push(b' ');
                            if let Some(&c) = bytes.get(at + 1) {
                                out.push(blank(c));
                            }
                            at += 2;
                        }
                        b'"' => {
                            out.push(b'"');
                            at += 1;
                            break;
                        }
                        c => {
                            out.push(blank(c));
                            at += 1;
                        }
                    }
                }
            }
            b'\'' if next == Some(b'\\') || bytes.get(at + 2) == Some(&b'\'') => {
                // A char literal ('"', '\n'); a lifetime ('a) has no closing quote.
                out.push(b'\'');
                at += 1;
                while at < bytes.len() && bytes[at] != b'\'' {
                    let step = if bytes[at] == b'\\' { 2 } else { 1 };
                    for _ in 0..step.min(bytes.len() - at) {
                        out.push(blank(bytes[at]));
                        at += 1;
                    }
                }
                if at < bytes.len() {
                    out.push(b'\'');
                    at += 1;
                }
            }
            c => {
                out.push(c);
                at += 1;
            }
        }
    }
    out.truncate(bytes.len());
    String::from_utf8(out).unwrap_or_default()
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
    fn each_allowed_name_is_an_item_of_fn8_ui() {
        // The root of `fn8_ui` names each item that a screen may use (`pub use`, `pub mod`): a
        // name that the root does not have is an item that went (`UI_EVENT`, `screen_hash`).
        let root = include_str!("../../../fn8-ui/src/lib.rs");
        let words: std::collections::HashSet<&str> = root
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .collect();
        let gone: Vec<&str> = FN8_UI_ALLOWED
            .iter()
            .copied()
            .filter(|name| !words.contains(name))
            .collect();
        assert!(gone.is_empty(), "no item of fn8_ui: {gone:?}");
    }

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
    fn the_gate_passes_a_read_of_the_model_and_fails_the_read_of_the_app() {
        let file = "src/screens/settings/games.rs";
        for good in [
            "let task = model.update(cx, |m, cx| m.scan_games(cx));",
            "m.game_programs(cx)",
            "m . running_programs ( cx )",
            "m.log_folder(cx)",
        ] {
            assert!(gate_failures(file, good).is_empty(), "{good}");
        }
        for bad in [
            "model.call(cx, |app| app.scan_games());",
            "model.call(cx, AppState::scan_games);",
            "AppState::scan_games(app);",
            "model.call(cx, |app| app.running_programs());",
            "let folder = app.log_folder();",
        ] {
            assert_eq!(gate_failures(file, bad).len(), 1, "{bad}");
        }
        // Only a read has a method of the model with its name.
        assert_eq!(gate_failures(file, "m.install_update(cx);").len(), 1);
    }

    #[test]
    fn a_screen_calls_no_free_function_and_no_gpui_call_that_reaches_the_pc() {
        // The free function and the item of `fn8_ui` that is not allowed: 2 failures.
        let drag = "fn8_ui::drag::drag_files(hwnd, &files);";
        assert_eq!(gate_failures("src/screens/library/mod.rs", drag).len(), 2);
        let backend = "let backend = fn8_ui::open_backend(false);";
        assert_eq!(gate_failures("src/shell/queue.rs", backend).len(), 2);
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

    #[test]
    fn no_comment_no_path_and_no_text_goes_past_the_gate() {
        let file = "src/screens/library/mod.rs";
        // A block comment and a string do not name the real call.
        for bad in [
            "/* RealCall::InstallUpdate */ model.call(cx, |app| app.install_update(true));",
            "model.call(cx, |app| { let _ = \"RealCall::InstallUpdate\"; app.install_update(true) });",
            // A call by path and a method passed as a function.
            "model.call(cx, |app| fn8_ui::AppState::install_update(app, true));",
            "model.call(cx, |app| AppState::open_log_folder(app));",
            "let open = AppState::open_log_folder;",
        ] {
            assert!(!gate_failures(file, bad).is_empty(), "{bad}");
        }
        // A nested block comment ends where it ends: the call after it counts.
        let nested = "/* a /* b */ c */ model.call(cx, |app| app.open_log_folder());";
        assert_eq!(gate_failures(file, nested).len(), 1);
        // The real call by path in its statement is fine.
        let good = "model.real(RealCall::OpenLogFolder, cx, AppState::open_log_folder);";
        assert!(gate_failures(file, good).is_empty(), "{good}");
    }

    #[test]
    fn a_screen_names_only_the_allowed_items_of_fn8_ui() {
        let file = "src/kit/card.rs";
        for bad in [
            "fn8_ui::window::show(hwnd);",
            "fn8_ui::log_export::export(&folder);",
            "let guard = fn8_ui::claim_instance();",
            "use fn8_ui::{LibraryClip, drag};",
            "use fn8_ui::{self, LibraryClip};",
            "use fn8_ui as ui;",
            "window.remove_window();",
            "window.resize(size);",
            "let client = cx.http_client();",
            "let sources = cx.screen_capture_sources();",
        ] {
            assert!(!gate_failures(file, bad).is_empty(), "{bad}");
        }
        for good in [
            "use fn8_ui::{AppResult, LibraryClip, types::ExportTarget};",
            "let edited = fn8_ui::types::has_edits(&edits, 1000);",
            "let mut columns = Vec::new(); columns.resize(4, 0);",
            "let text = \"fn8_ui::drag\";",
            // A module of the view logic with the name of a real call is no call.
            "use fn8_view::pc_check;",
            "let rows = fn8_view::pc_check::rows(&check);",
        ] {
            assert!(gate_failures(file, good).is_empty(), "{good}");
        }
        // The shell may open the window and the backend.
        assert!(gate_failures("src/shell/mod.rs", "fn8_ui::window::show(hwnd);").is_empty());
    }

    #[test]
    fn the_4_ways_of_the_reviews_do_not_go_past_the_gate() {
        let file = "src/screens/library/mod.rs";
        for bad in [
            // A qualified path `<T>::method` (Fable F10).
            "model.call(cx, |app| <fn8_ui::AppState>::install_update(app, true));",
            // Spaces before `::` of `fn8_ui` (Neon N6 a).
            "fn8_ui :: window::show(hwnd);",
            // A call of GPUI by path (Neon N6 b).
            "gpui::Window::activate_window(w);",
            "App::open_url(cx, URL);",
            // `resize` of GPUI on another receiver (Neon N6 c).
            "w.resize(size);",
            "Window::resize(w, size);",
            // Spaces before the parenthesis of a call.
            "model.call(cx, |app| app . install_update (true));",
        ] {
            assert!(!gate_failures(file, bad).is_empty(), "{bad}");
        }
        for good in [
            "let mut columns = Vec::new(); columns.resize(4, 0);",
            "Vec::resize(&mut columns, 4, 0);",
            "fn install_update(&self) {}",
        ] {
            assert!(gate_failures(file, good).is_empty(), "{good}");
        }
    }
}
