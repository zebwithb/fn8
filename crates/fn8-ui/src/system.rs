//! Calls to Windows that the screens need and that are not clip data:
//! File Explorer, the folder and program pickers, the list of running
//! programs, the recorder start, the save sound preview, and the update
//! check, download and install through `fn8-update.exe`.
//!
//! Each call starts only on a user action in the window, except the update
//! check at the start and once an hour. Tests do not call the parts that open
//! a window or play a sound.

use std::io::{BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, Command, Stdio};
use std::sync::{Mutex, PoisonError};

use fn8_types::config::UpdatesConfig;
use serde::Deserialize;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

use crate::error::BackendError;
use crate::pc_check::WindowsSettingsPage;
use crate::types::{GameProgram, RunningProgram, UpdateInfo};

/// The program that installs updates, next to `fn8-ui.exe`.
const UPDATER_EXE: &str = "fn8-update.exe";
/// The install root for `fn8-update.exe` (it defaults to `%LOCALAPPDATA%\Programs\fn8`).
const INSTALL_ROOT_ENV: &str = "FN8_INSTALL_ROOT";

/// The save sound of the recorder, for the Play button of the volume setting.
static SAVED_WAV: &[u8] = include_bytes!("../../../assets/sounds/saved.wav");
/// The error sound of the recorder. `fn8_shell::Sounds` needs both sounds.
static ERROR_WAV: &[u8] = include_bytes!("../../../assets/sounds/error.wav");

/// Show `path` in File Explorer: a folder opens, a file opens its folder
/// with the file selected.
pub fn show_in_explorer(path: &Path) -> Result<(), BackendError> {
    let mut command = Command::new("explorer.exe");
    if path.is_dir() {
        command.arg(path);
    } else {
        // `/select,` must be one argument with the quoted path after the comma.
        command.raw_arg(format!("/select,\"{}\"", path.display()));
    }
    command.spawn()?;
    Ok(())
}

/// Open `path` with the program that Windows uses for its file type.
pub fn open_with_default_program(path: &Path) -> Result<(), BackendError> {
    if !path.exists() {
        return Err(BackendError::NotFound(path.display().to_string()));
    }
    std::process::Command::new("explorer.exe")
        .arg(path)
        .spawn()?;
    Ok(())
}

/// Opens one fixed page of the Windows settings (`Open` of a PC check finding). The address
/// comes from the fixed list of [`WindowsSettingsPage`], never from the window.
pub fn open_windows_settings(page: WindowsSettingsPage) -> Result<(), BackendError> {
    std::process::Command::new("explorer.exe")
        .arg(page.address())
        .spawn()?;
    Ok(())
}

/// Starts `fn8.exe` from the folder of `fn8-ui.exe`: no console window, and
/// the install root as its folder, so the update can rename `app`. The
/// recorder runs on when the window closes.
pub fn start_recorder() -> Result<(), BackendError> {
    let exe = std::env::current_exe()?.with_file_name("fn8.exe");
    if !exe.is_file() {
        return Err(BackendError::NotFound(exe.display().to_string()));
    }
    let cwd = exe
        .parent()
        .and_then(Path::parent)
        .unwrap_or_else(|| Path::new("."));
    Command::new(&exe)
        .current_dir(cwd)
        .creation_flags(CREATE_NO_WINDOW.0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    Ok(())
}

/// True if the recorder pipe `name` exists, also while another app holds it.
pub fn recorder_pipe_exists(name: &str) -> bool {
    use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, GetLastError};
    use windows::Win32::System::Pipes::WaitNamedPipeW;
    use windows::core::HSTRING;

    let path = HSTRING::from(format!(r"\\.\pipe\{name}"));
    // SAFETY: `path` is a NUL-terminated string that lives for the call. The wait is 1 ms.
    if unsafe { WaitNamedPipeW(&path, 1) }.as_bool() {
        return true;
    }
    // SAFETY: reads the last error of this thread, set by `WaitNamedPipeW` just before.
    let error = unsafe { GetLastError() };
    error != ERROR_FILE_NOT_FOUND
}

/// The bytes free for this user on the disk of `folder`, or `None` when Windows cannot tell.
/// A folder that does not exist yet gives the space of its nearest existing parent.
pub fn free_bytes(folder: &Path) -> Option<u64> {
    use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    use windows::core::HSTRING;

    let existing = folder.ancestors().find(|dir| dir.is_dir())?;
    let mut free = 0u64;
    // SAFETY: the path is a NUL-terminated string that lives for the call; `free` is a valid
    // output location.
    unsafe {
        GetDiskFreeSpaceExW(
            &HSTRING::from(existing.as_os_str()),
            Some(&mut free),
            None,
            None,
        )
    }
    .ok()?;
    Some(free)
}

/// The install root when `fn8-ui.exe` runs from `<root>\app\`, else `None`
/// (a development build: it shows no update).
pub fn install_root() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let app = exe.parent()?;
    if !app.file_name()?.eq_ignore_ascii_case("app") {
        return None;
    }
    app.parent().map(Path::to_path_buf)
}

/// `version.json` next to `fn8-ui.exe` (written by `fn8-update.exe`).
#[derive(Deserialize)]
struct VersionFile {
    version: String,
    sha: String,
}

/// The installed version and git commit from `version.json` next to
/// `fn8-ui.exe`, or `None` for a development build.
pub fn installed_version() -> Option<(String, String)> {
    let path = std::env::current_exe().ok()?.with_file_name("version.json");
    let file: VersionFile = serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
    Some((file.version, file.sha))
}

/// True if an update check goes online: always on a click of `Check`
/// (`manual`); at the start and each hour only with `check_online` and while
/// no game runs, so the recorder never shares the PC with update work.
pub fn online_check(manual: bool, updates: &UpdatesConfig, game_runs: bool) -> bool {
    manual || (updates.check_online && !game_runs)
}

/// The JSON line of `fn8-update --check`.
#[derive(Deserialize)]
struct CheckOutput {
    update: Option<UpdateInfo>,
    error: Option<String>,
}

/// The update of a `fn8-update --check` line. Without an update, a failed
/// online check is an error.
fn parse_check(stdout: &[u8]) -> Result<Option<UpdateInfo>, BackendError> {
    let check: CheckOutput = serde_json::from_slice(stdout)
        .map_err(|err| BackendError::Update(format!("{UPDATER_EXE} --check: {err}")))?;
    match (check.update, check.error) {
        (Some(update), _) => Ok(Some(update)),
        (None, Some(error)) => Err(BackendError::Update(error)),
        (None, None) => Ok(None),
    }
}

/// `fn8-update.exe` next to `fn8-ui.exe`, with the install root of this app
/// and no window.
fn updater(root: &Path) -> Result<Command, BackendError> {
    let mut command = Command::new(std::env::current_exe()?.with_file_name(UPDATER_EXE));
    command
        .env(INSTALL_ROOT_ENV, root)
        .creation_flags(CREATE_NO_WINDOW.0);
    Ok(command)
}

/// Runs `fn8-update.exe --check`: the newest complete package in the local
/// update and download folders that is newer than the installed version, and
/// with `online` also the newest signed release on GitHub. `None` for a
/// development build or without a newer version. Without `online`, no network.
pub fn check_update(online: bool) -> Result<Option<UpdateInfo>, BackendError> {
    let Some(root) = install_root() else {
        return Ok(None);
    };
    let mut command = updater(&root)?;
    command.arg("--check");
    if online {
        command.arg("--online");
    }
    let output = command
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()?;
    if !output.status.success() {
        return Err(BackendError::Update(format!(
            "{UPDATER_EXE} --check ended with {}",
            output.status
        )));
    }
    parse_check(&output.stdout)
}

/// One JSON line of `fn8-update --download`.
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum DownloadLine {
    Progress { done_bytes: u64, total_bytes: u64 },
    Done { package: PathBuf },
    Failed { error: String },
    Cancelled,
}

/// Reads the lines of `fn8-update --download` until its result. `progress`
/// gets each progress line.
fn read_download(
    stdout: impl std::io::Read,
    mut progress: impl FnMut(u64, u64),
) -> Result<PathBuf, BackendError> {
    for line in BufReader::new(stdout).lines() {
        let line = line?;
        let parsed: DownloadLine = serde_json::from_str(&line)
            .map_err(|err| BackendError::Update(format!("{UPDATER_EXE} --download: {err}")))?;
        match parsed {
            DownloadLine::Progress {
                done_bytes,
                total_bytes,
            } => progress(done_bytes, total_bytes),
            DownloadLine::Done { package } => return Ok(package),
            DownloadLine::Failed { error } => return Err(BackendError::Update(error)),
            DownloadLine::Cancelled => return Err(BackendError::Cancelled),
        }
    }
    Err(BackendError::Update(format!(
        "{UPDATER_EXE} --download ended without a result"
    )))
}

/// Runs `fn8-update.exe --download`: the newest signed release from GitHub
/// into the download folder, only the files that differ from the installed
/// app. `progress` gets the bytes. While it runs, `cancel` holds its stdin:
/// [`cancel_download`] stops it. A failed or cancelled download changes
/// nothing.
pub fn download_update(
    cancel: &Mutex<Option<ChildStdin>>,
    progress: impl FnMut(u64, u64),
) -> Result<PathBuf, BackendError> {
    let root = install_root().ok_or_else(|| {
        BackendError::NotFound("an installed fn8 (this is a development build)".into())
    })?;
    let mut child = updater(&root)?
        .arg("--download")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    *cancel.lock().unwrap_or_else(PoisonError::into_inner) = child.stdin.take();
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| BackendError::Update("no output of the download".into()))?;
    let result = read_download(stdout, progress);
    cancel.lock().unwrap_or_else(PoisonError::into_inner).take();
    let _ = child.wait();
    result
}

/// Asks the running download of [`download_update`] to stop. No download: nothing happens.
pub fn cancel_download(cancel: &Mutex<Option<ChildStdin>>) {
    if let Some(stdin) = cancel
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_mut()
    {
        let _ = writeln!(stdin, "cancel").and_then(|()| stdin.flush());
    }
}

/// Starts the updater of the newest complete local package (`<package>\fn8-update.exe
/// --update <package>`), after the installed updater verified it. The caller exits
/// next: the updater waits for the app and the recorder to end, replaces the files
/// and starts the new version.
pub fn install_update() -> Result<UpdateInfo, BackendError> {
    let root = install_root().ok_or_else(|| {
        BackendError::NotFound("an installed fn8 (this is a development build)".into())
    })?;
    let update = check_update(false)?;
    let (update, package) = update
        .and_then(|update| update.package.clone().map(|package| (update, package)))
        .ok_or_else(|| BackendError::NotFound("a newer complete package".into()))?;
    Command::new(package.join(UPDATER_EXE))
        .arg("--update")
        .arg(&package)
        .env(INSTALL_ROOT_ENV, &root)
        .current_dir(&root)
        .creation_flags(CREATE_NO_WINDOW.0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    Ok(update)
}

/// Play the save sound at `volume` (0 to 100), as the recorder plays it.
pub fn play_save_sound(volume: u8) {
    static SOUNDS: std::sync::LazyLock<fn8_shell::Sounds> =
        std::sync::LazyLock::new(|| fn8_shell::Sounds::new(SAVED_WAV, ERROR_WAV));
    SOUNDS.play_saved(volume.min(100));
}

/// Lower the calling thread to below-normal Windows priority so UI background work stays behind
/// a running game.
pub fn set_below_normal(name: &str) {
    use windows::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
    };

    // SAFETY: `GetCurrentThread` returns the pseudo-handle of the calling thread, which needs no close.
    let result = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
    if let Err(err) = result {
        tracing::warn!("cannot lower the priority of {name}: {err}");
    }
}

/// The Windows thread priority of the calling thread.
#[cfg(test)]
pub fn current_thread_priority() -> i32 {
    use windows::Win32::System::Threading::{GetCurrentThread, GetThreadPriority};

    // SAFETY: `GetCurrentThread` returns the pseudo-handle of the calling thread.
    unsafe { GetThreadPriority(GetCurrentThread()) }
}

/// The programs that run now, by executable name, sorted, without
/// duplicates. `window` is true when one of its processes has a visible
/// top-level window with a title.
pub fn running_programs() -> Result<Vec<RunningProgram>, BackendError> {
    use std::collections::BTreeMap;

    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };

    let windowed = windowed_processes()?;

    // SAFETY: a process snapshot has no input pointers. `CloseHandle` below closes it.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)? };
    let mut programs: BTreeMap<String, RunningProgram> = BTreeMap::new();
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    // SAFETY: `snapshot` is a valid process snapshot and `entry.dwSize` is set.
    let mut next = unsafe { Process32FirstW(snapshot, &mut entry) };
    while next.is_ok() {
        let len = entry
            .szExeFile
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(entry.szExeFile.len());
        let exe = String::from_utf16_lossy(&entry.szExeFile[..len]);
        let window = windowed.contains(&entry.th32ProcessID);
        let program = programs
            .entry(exe.to_lowercase())
            .or_insert_with(|| RunningProgram { exe, window });
        program.window |= window;
        // SAFETY: as for `Process32FirstW`.
        next = unsafe { Process32NextW(snapshot, &mut entry) };
    }
    // SAFETY: `snapshot` is a valid handle that this function owns.
    unsafe { CloseHandle(snapshot)? };
    Ok(programs.into_values().collect())
}

/// The programs that have a visible top-level window with a title now, with their full path,
/// for the menu `Add game`. A process whose path Windows does not give (a protected process)
/// is left out. One item for each process: the caller removes the doubles.
pub fn window_programs() -> Result<Vec<GameProgram>, BackendError> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        QueryFullProcessImageNameW,
    };
    use windows::core::PWSTR;

    let mut programs = Vec::new();
    for pid in windowed_processes()? {
        // SAFETY: opens a handle with the least access right. `CloseHandle` below closes it.
        let Ok(process) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) })
        else {
            continue;
        };
        let mut buffer = [0u16; 1024];
        let mut len = buffer.len() as u32;
        // SAFETY: `process` is valid, `buffer` holds `len` characters, and `len` gets the count.
        let named = unsafe {
            QueryFullProcessImageNameW(
                process,
                PROCESS_NAME_WIN32,
                PWSTR(buffer.as_mut_ptr()),
                &mut len,
            )
        };
        // SAFETY: `process` is a valid handle that this function owns.
        let _ = unsafe { CloseHandle(process) };
        if named.is_err() {
            continue;
        }
        let path = PathBuf::from(String::from_utf16_lossy(&buffer[..len as usize]));
        let Some(exe) = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
        else {
            continue;
        };
        programs.push(GameProgram { exe, path });
    }
    Ok(programs)
}

/// The process IDs that have a visible top-level window with a title and no owner.
fn windowed_processes() -> Result<std::collections::HashSet<u32>, BackendError> {
    use std::collections::HashSet;

    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GW_OWNER, GetWindow, GetWindowTextLengthW, GetWindowThreadProcessId,
        IsWindowVisible,
    };
    use windows::core::BOOL;

    unsafe extern "system" fn collect(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: `lparam` is the address of the `HashSet` below, which lives
        // until `EnumWindows` returns. Windows calls this function on the same thread.
        let pids = unsafe { &mut *(lparam.0 as *mut HashSet<u32>) };
        // SAFETY: `hwnd` is a valid window handle for the time of this call.
        let shown = unsafe {
            IsWindowVisible(hwnd).as_bool()
                && GetWindowTextLengthW(hwnd) > 0
                && GetWindow(hwnd, GW_OWNER).is_err()
        };
        if shown {
            let mut pid = 0u32;
            // SAFETY: `hwnd` is valid and `pid` is a valid output location.
            unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
            pids.insert(pid);
        }
        BOOL(1)
    }

    let mut windowed: HashSet<u32> = HashSet::new();
    // SAFETY: `collect` matches `WNDENUMPROC`, and the set outlives the call.
    unsafe {
        EnumWindows(
            Some(collect),
            LPARAM(&mut windowed as *mut HashSet<u32> as isize),
        )?
    };
    Ok(windowed)
}

/// What the picker of [`pick`] chooses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickKind {
    /// A folder (the clip folder, a game folder).
    Folder,
    /// A program file (`*.exe`) for `Add game`.
    Program,
}

/// Show the Windows picker for a folder or a program, owned by the window
/// `owner`. `None`: the user cancelled.
///
/// The dialog runs on its own COM thread, so the window thread stays free.
pub fn pick(
    owner: isize,
    kind: PickKind,
    start: Option<PathBuf>,
) -> Result<Option<PathBuf>, BackendError> {
    std::thread::Builder::new()
        .name("fn8-ui-picker".into())
        .spawn(move || pick_on_this_thread(owner, kind, start.as_deref()))?
        .join()
        .map_err(|_| BackendError::InvalidInput("the picker thread stopped".into()))?
}

fn pick_on_this_thread(
    owner: isize,
    kind: PickKind,
    start: Option<&Path>,
) -> Result<Option<PathBuf>, BackendError> {
    use windows::Win32::Foundation::{ERROR_CANCELLED, HWND};
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        CoTaskMemFree, CoUninitialize,
    };
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::Win32::UI::Shell::{
        FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog,
        IShellItem, SHCreateItemFromParsingName, SIGDN_FILESYSPATH,
    };
    use windows::core::{HRESULT, HSTRING, w};

    // SAFETY: this thread is new and has no COM apartment yet.
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? };
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            // SAFETY: the matching `CoInitializeEx` call above succeeded.
            unsafe { CoUninitialize() };
        }
    }
    let _apartment = Apartment;

    // SAFETY: `FileOpenDialog` is the class of `IFileOpenDialog`.
    let dialog: IFileOpenDialog =
        unsafe { CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)? };
    // SAFETY: `dialog` is valid. The filter strings are static.
    unsafe {
        match kind {
            PickKind::Folder => dialog.SetOptions(FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)?,
            PickKind::Program => {
                dialog.SetOptions(FOS_FILEMUSTEXIST | FOS_FORCEFILESYSTEM)?;
                dialog.SetFileTypes(&[COMDLG_FILTERSPEC {
                    pszName: w!("Programs"),
                    pszSpec: w!("*.exe"),
                }])?;
            }
        }
    }
    if let Some(start) = start.filter(|p| p.is_dir()) {
        let path = HSTRING::from(start.as_os_str());
        // SAFETY: `path` is a valid wide string. A failure only skips the start folder.
        if let Ok(folder) = unsafe { SHCreateItemFromParsingName::<_, _, IShellItem>(&path, None) }
        {
            // SAFETY: `folder` is a valid shell item.
            unsafe { dialog.SetFolder(&folder)? };
        }
    }
    // SAFETY: `owner` is the live fn8 window. `Show` blocks until the user closes the dialog.
    if let Err(err) = unsafe { dialog.Show(Some(HWND(owner as *mut _))) } {
        if err.code() == HRESULT::from_win32(ERROR_CANCELLED.0) {
            return Ok(None);
        }
        return Err(err.into());
    }
    // SAFETY: `Show` succeeded, so the dialog has a result.
    let item = unsafe { dialog.GetResult()? };
    // SAFETY: `item` is valid. The returned string is freed with `CoTaskMemFree`.
    let path = unsafe {
        let raw = item.GetDisplayName(SIGDN_FILESYSPATH)?;
        let text = raw.to_string();
        CoTaskMemFree(Some(raw.0 as *const _));
        text
    };
    Ok(Some(PathBuf::from(
        path.map_err(|e| BackendError::InvalidInput(e.to_string()))?,
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_click_goes_online_when_the_online_check_is_off_or_a_game_runs() {
        let on = UpdatesConfig { check_online: true };
        let off = UpdatesConfig {
            check_online: false,
        };
        // The start and the hourly check.
        assert!(online_check(false, &on, false));
        assert!(!online_check(false, &off, false));
        assert!(!online_check(false, &on, true));
        // A click on Check.
        assert!(online_check(true, &off, false));
        assert!(online_check(true, &on, true));
    }

    #[test]
    fn a_check_line_gives_the_update_or_the_online_error() {
        let online = br#"{"installed":null,"update":{"version":"0.1.2","sha":"abc1234",
            "built_at":"2026-12-05T10:00:00Z","notes":["a"],"package":null},"error":null}"#;
        let update = parse_check(online).unwrap().unwrap();
        assert_eq!((update.version.as_str(), update.package), ("0.1.2", None));
        let failed = br#"{"installed":null,"update":null,"error":"no internet connection (x)"}"#;
        assert_eq!(
            parse_check(failed).unwrap_err().to_string(),
            "no internet connection (x)"
        );
        let none = br#"{"installed":null,"update":null,"error":null}"#;
        assert_eq!(parse_check(none).unwrap(), None);
    }

    #[test]
    fn download_lines_report_progress_then_the_package_or_the_reason() {
        let mut seen = Vec::new();
        let done = "{\"type\":\"progress\",\"done_bytes\":0,\"total_bytes\":9}\n\
                    {\"type\":\"progress\",\"done_bytes\":9,\"total_bytes\":9}\n\
                    {\"type\":\"done\",\"package\":\"C:\\\\d\\\\0.1.2+abc1234\"}\n";
        let package = read_download(done.as_bytes(), |d, t| seen.push((d, t))).unwrap();
        assert_eq!(package, PathBuf::from(r"C:\d\0.1.2+abc1234"));
        assert_eq!(seen, [(0, 9), (9, 9)]);
        let failed = "{\"type\":\"failed\",\"error\":\"no internet connection (x)\"}\n";
        assert_eq!(
            read_download(failed.as_bytes(), |_, _| {})
                .unwrap_err()
                .to_string(),
            "no internet connection (x)"
        );
        assert!(matches!(
            read_download("{\"type\":\"cancelled\"}\n".as_bytes(), |_, _| {}),
            Err(BackendError::Cancelled)
        ));
        assert!(read_download("".as_bytes(), |_, _| {}).is_err());
    }
}
