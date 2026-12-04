//! Calls to Windows that the screens need and that are not clip data:
//! File Explorer, the folder and program pickers, the list of running
//! programs, the recorder start and the save sound preview.
//!
//! Each call starts only on a user action in the window. Tests do not call
//! the parts that open a window or play a sound.

use std::path::{Path, PathBuf};

use crate::error::BackendError;
use crate::types::RunningProgram;

/// The save sound of the recorder, for the Play button of the volume setting.
static SAVED_WAV: &[u8] = include_bytes!("../../../assets/sounds/saved.wav");
/// The error sound of the recorder. `fn8_shell::Sounds` needs both sounds.
static ERROR_WAV: &[u8] = include_bytes!("../../../assets/sounds/error.wav");

/// Show `path` in File Explorer: a folder opens, a file opens its folder
/// with the file selected.
pub fn show_in_explorer(path: &Path) -> Result<(), BackendError> {
    use std::os::windows::process::CommandExt;

    let mut command = std::process::Command::new("explorer.exe");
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

/// Start `fn8.exe` from the folder of `fn8-ui.exe`.
pub fn start_recorder() -> Result<(), BackendError> {
    let exe = std::env::current_exe()?.with_file_name("fn8.exe");
    if !exe.is_file() {
        return Err(BackendError::NotFound(exe.display().to_string()));
    }
    std::process::Command::new(&exe).spawn()?;
    Ok(())
}

/// Play the save sound at `volume` (0 to 100), as the recorder plays it.
pub fn play_save_sound(volume: u8) {
    static SOUNDS: std::sync::LazyLock<fn8_shell::Sounds> =
        std::sync::LazyLock::new(|| fn8_shell::Sounds::new(SAVED_WAV, ERROR_WAV));
    SOUNDS.play_saved(volume.min(100));
}

/// The programs that run now, by executable name, sorted, without
/// duplicates. `window` is true when one of its processes has a visible
/// top-level window with a title.
pub fn running_programs() -> Result<Vec<RunningProgram>, BackendError> {
    use std::collections::{BTreeMap, HashSet};

    use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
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

/// What the picker of [`pick`] chooses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickKind {
    /// A folder (the clip folder).
    Folder,
    /// A program file (`*.exe`) for the Always and Never lists.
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
