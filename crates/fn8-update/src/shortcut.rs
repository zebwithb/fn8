//! The `fn8` shortcut on the Desktop and in the Start menu, and the removal of the old test
//! build shortcuts.

use std::io;
use std::path::{Component, Path, PathBuf};

use windows::Win32::Storage::FileSystem::WIN32_FIND_DATAW;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, CoUninitialize, IPersistFile, STGM_READ,
};
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_Programs, IShellLinkW, KF_FLAG_DEFAULT, SHGetKnownFolderPath,
    ShellLink,
};
use windows::core::{GUID, HSTRING, Interface};

/// The file name of the shortcut.
pub const SHORTCUT_NAME: &str = "fn8.lnk";

/// COM on this thread for the lifetime of the value.
struct Com;

impl Com {
    fn init() -> io::Result<Com> {
        // SAFETY: joins a single-threaded apartment on this thread; `Drop` leaves it.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
            .ok()
            .map_err(io::Error::other)?;
        Ok(Com)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: pairs the successful `CoInitializeEx` of `Com::init`.
        unsafe { CoUninitialize() };
    }
}

/// The Desktop and the Start menu programs folder of the current user.
pub fn default_shortcut_dirs() -> io::Result<Vec<PathBuf>> {
    [FOLDERID_Desktop, FOLDERID_Programs]
        .iter()
        .map(known_folder)
        .collect()
}

fn known_folder(id: &GUID) -> io::Result<PathBuf> {
    // SAFETY: `id` is a known folder ID; the returned string is freed below.
    let path =
        unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None) }.map_err(io::Error::other)?;
    // SAFETY: `path` is a NUL-terminated string from the call above.
    let text = unsafe { path.to_string() }.map_err(io::Error::other);
    // SAFETY: frees the string of `SHGetKnownFolderPath` once.
    unsafe { CoTaskMemFree(Some(path.0 as *const _)) };
    Ok(PathBuf::from(text?))
}

/// What [`make_shortcuts`] changed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ShortcutReport {
    /// The `fn8.lnk` files that were written.
    pub made: Vec<PathBuf>,
    /// The old shortcuts into a `scratch\fn8-test` folder that were deleted.
    pub removed: Vec<PathBuf>,
}

/// In each of `dirs`: deletes the shortcuts whose target is inside a `scratch\fn8-test`
/// folder (the old test build), then writes `fn8.lnk` to `target` with `working_dir` as
/// its start folder and the icon of `target`. Other shortcuts stay.
pub fn make_shortcuts(
    dirs: &[PathBuf],
    target: &Path,
    working_dir: &Path,
) -> io::Result<ShortcutReport> {
    let _com = Com::init()?;
    let mut report = ShortcutReport::default();
    for dir in dirs {
        std::fs::create_dir_all(dir)?;
        for entry in std::fs::read_dir(dir)? {
            let path = entry?.path();
            let is_link = path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"));
            if is_link && read_target(&path).is_ok_and(|t| is_test_build(&t)) {
                std::fs::remove_file(&path)?;
                report.removed.push(path);
            }
        }
        let link = dir.join(SHORTCUT_NAME);
        write_shortcut(&link, target, working_dir)?;
        report.made.push(link);
    }
    Ok(report)
}

/// True if `path` is inside a folder `fn8-test` whose parent is `scratch`.
pub fn is_test_build(path: &Path) -> bool {
    let names: Vec<String> = path
        .components()
        .filter_map(|c| match c {
            Component::Normal(name) => Some(name.to_string_lossy().to_lowercase()),
            _ => None,
        })
        .collect();
    names
        .windows(2)
        .take(names.len().saturating_sub(2))
        .any(|pair| pair[0] == "scratch" && pair[1] == "fn8-test")
}

/// Writes the shortcut `link` to `target`, with `working_dir` as its start folder and the
/// first icon of `target`. An existing file `link` is replaced.
pub fn write_shortcut(link: &Path, target: &Path, working_dir: &Path) -> io::Result<()> {
    let _com = Com::init()?;
    // SAFETY: COM is initialized on this thread (`Com`); the interfaces are released when
    // dropped, and the strings live for each call.
    unsafe {
        let shell: IShellLinkW =
            CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(io::Error::other)?;
        shell
            .SetPath(&HSTRING::from(target.as_os_str()))
            .map_err(io::Error::other)?;
        shell
            .SetWorkingDirectory(&HSTRING::from(working_dir.as_os_str()))
            .map_err(io::Error::other)?;
        shell
            .SetIconLocation(&HSTRING::from(target.as_os_str()), 0)
            .map_err(io::Error::other)?;
        shell
            .SetDescription(&HSTRING::from("fn8"))
            .map_err(io::Error::other)?;
        let file: IPersistFile = shell.cast().map_err(io::Error::other)?;
        file.Save(&HSTRING::from(link.as_os_str()), true)
            .map_err(io::Error::other)
    }
}

/// The target path of the shortcut `link`.
pub fn read_target(link: &Path) -> io::Result<PathBuf> {
    let _com = Com::init()?;
    // SAFETY: COM is initialized on this thread; `buffer` holds its length in UTF-16 units
    // for `GetPath`, and the find data pointer may be null.
    unsafe {
        let shell: IShellLinkW =
            CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(io::Error::other)?;
        let file: IPersistFile = shell.cast().map_err(io::Error::other)?;
        file.Load(&HSTRING::from(link.as_os_str()), STGM_READ)
            .map_err(io::Error::other)?;
        let mut buffer = [0u16; 1024];
        shell
            .GetPath(&mut buffer, std::ptr::null_mut::<WIN32_FIND_DATAW>(), 0)
            .map_err(io::Error::other)?;
        let len = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
        Ok(PathBuf::from(String::from_utf16_lossy(&buffer[..len])))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_paths_inside_scratch_fn8_test_are_the_test_build() {
        assert!(is_test_build(Path::new(
            r"C:\repo\scratch\fn8-test\fn8.exe"
        )));
        assert!(is_test_build(Path::new(
            r"C:\repo\SCRATCH\FN8-TEST\fn8-ui.exe"
        )));
        assert!(!is_test_build(Path::new(
            r"C:\repo\scratch\fn8-test-next\fn8.exe"
        )));
        assert!(!is_test_build(Path::new(r"C:\repo\scratch\fn8-test")));
        assert!(!is_test_build(Path::new(
            r"C:\Users\Sam\AppData\Local\Programs\fn8\app\fn8-ui.exe"
        )));
    }
}
