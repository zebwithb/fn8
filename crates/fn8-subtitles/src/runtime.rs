//! The ONNX Runtime of sherpa-onnx, and the check that the process uses it.
//!
//! Windows 11 has its own `onnxruntime.dll` in `System32` (Windows ML), an other version. The
//! loader looks in the folder of the program first, so `fn8-ui.exe` gets the DLL next to it
//! (`scripts/publish.ps1` ships `sherpa-onnx-c-api.dll` and `onnxruntime.dll` there).
//! [`check`] proves it in the running process: the `onnxruntime.dll` that the process loaded
//! must be the file next to `sherpa-onnx-c-api.dll`. A program that delay-loads sherpa-onnx
//! (the tests of this crate) loads both DLLs by their full path first ([`prepare`]).

use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use windows::Win32::Foundation::{HMODULE, MAX_PATH};
use windows::Win32::System::LibraryLoader::{
    GetModuleFileNameW, GetModuleHandleW, LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW,
};
use windows::core::{HSTRING, PCWSTR};

use crate::error::SubtitleError;

/// The C API of sherpa-onnx.
pub const SHERPA_DLL: &str = "sherpa-onnx-c-api.dll";
/// The ONNX Runtime that sherpa-onnx needs (1.28.2 in sherpa-onnx 2.0.3; the Windows ML copy in
/// `System32` of this PC is 1.17).
pub const ONNXRUNTIME_DLL: &str = "onnxruntime.dll";

/// The full path of the loaded module `name`, or `None` when the process has not loaded it.
pub fn loaded_path(name: &str) -> Option<PathBuf> {
    let name = HSTRING::from(name);
    // SAFETY: `name` is a NUL-terminated wide string that lives for the call. The handle is
    // not freed here: GetModuleHandleW does not add a reference.
    let module = unsafe { GetModuleHandleW(PCWSTR(name.as_ptr())) }.ok()?;
    module_path(module)
}

fn module_path(module: HMODULE) -> Option<PathBuf> {
    let mut buffer = vec![0u16; MAX_PATH as usize * 4];
    // SAFETY: `module` is a loaded module and `buffer` is a writable buffer of its length.
    let len = unsafe { GetModuleFileNameW(Some(module), &mut buffer) } as usize;
    (len > 0 && len < buffer.len()).then(|| PathBuf::from(String::from_utf16_lossy(&buffer[..len])))
}

/// Loads `path` by its full path. Its own imports are searched in its folder first.
fn load(path: &Path) -> Result<(), SubtitleError> {
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: `wide` is a NUL-terminated path that lives for the call. The module stays loaded
    // for the life of the process (no FreeLibrary), as sherpa-onnx needs.
    unsafe { LoadLibraryExW(PCWSTR(wide.as_ptr()), None, LOAD_WITH_ALTERED_SEARCH_PATH) }
        .map(|_| ())
        .map_err(|e| SubtitleError::Model(format!("cannot load {}: {e}", path.display())))
}

/// The folders where the DLLs can be: the folder of the program, and for the unit tests the
/// `PATH` (Cargo puts the folder of the sherpa-onnx libraries there).
fn candidate_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
        .into_iter()
        .collect();
    if cfg!(test) {
        dirs.extend(
            std::env::var_os("PATH")
                .iter()
                .flat_map(std::env::split_paths),
        );
    }
    dirs
}

/// The result of [`prepare`]: computed once for each process.
static PREPARED: LazyLock<Result<PathBuf, String>> = LazyLock::new(|| {
    if loaded_path(SHERPA_DLL).is_none() {
        let dir = candidate_dirs()
            .into_iter()
            .find(|d| d.join(SHERPA_DLL).is_file() && d.join(ONNXRUNTIME_DLL).is_file())
            .ok_or_else(|| {
                format!("{SHERPA_DLL} and {ONNXRUNTIME_DLL} are not next to the program")
            })?;
        load(&dir.join(ONNXRUNTIME_DLL)).map_err(|e| e.to_string())?;
        load(&dir.join(SHERPA_DLL)).map_err(|e| e.to_string())?;
    }
    check().map_err(|e| e.to_string())
});

/// Makes sure that sherpa-onnx and its ONNX Runtime are loaded from the same folder, then
/// [`check`]s it.
pub fn prepare() -> Result<PathBuf, SubtitleError> {
    PREPARED.clone().map_err(SubtitleError::Model)
}

/// The path of the loaded `onnxruntime.dll` when it is the file next to the loaded
/// `sherpa-onnx-c-api.dll`. Any other case (not loaded, the Windows ML copy in `System32`) is
/// an error.
pub fn check() -> Result<PathBuf, SubtitleError> {
    let sherpa = loaded_path(SHERPA_DLL)
        .ok_or_else(|| SubtitleError::Model(format!("{SHERPA_DLL} is not loaded")))?;
    let runtime = loaded_path(ONNXRUNTIME_DLL)
        .ok_or_else(|| SubtitleError::Model(format!("{ONNXRUNTIME_DLL} is not loaded")))?;
    let same = |a: &Path, b: &Path| {
        a.parent().map(|p| p.as_os_str().to_ascii_lowercase())
            == b.parent().map(|p| p.as_os_str().to_ascii_lowercase())
    };
    if same(&sherpa, &runtime) {
        Ok(runtime)
    } else {
        Err(SubtitleError::Model(format!(
            "the process loaded {} instead of the {ONNXRUNTIME_DLL} next to {}",
            runtime.display(),
            sherpa.display()
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Risk 1 of the brief: the process must use the ONNX Runtime of sherpa-onnx, not the
    /// Windows ML copy in `System32`, also when `System32` has one.
    #[test]
    fn the_onnx_runtime_is_the_one_next_to_sherpa_onnx() {
        let runtime = prepare().unwrap();
        let system = std::env::var_os("SystemRoot")
            .map(|r| PathBuf::from(r).join("System32").join(ONNXRUNTIME_DLL))
            .unwrap();
        assert_ne!(
            runtime.to_string_lossy().to_ascii_lowercase(),
            system.to_string_lossy().to_ascii_lowercase()
        );
        let sherpa = loaded_path(SHERPA_DLL).unwrap();
        assert_eq!(runtime.parent(), sherpa.parent());
        // The sherpa-onnx 2.0.3 runtime is the 17.8 MB build, not the 10.7 MB Windows ML one.
        let bytes = std::fs::metadata(&runtime).unwrap().len();
        assert!(
            bytes > 15_000_000,
            "{} has {bytes} bytes",
            runtime.display()
        );
    }
}
