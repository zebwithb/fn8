//! Drag-out of a clip file to other programs (Discord, File Explorer).
//!
//! fn8 uses the shell drag loop (`SHDoDragDrop`) with the shell data object
//! of the file, so the drop target gets a normal file drop (`CF_HDROP` and
//! shell IDs). The drag only offers "copy": a drop never moves the clip out
//! of the library.
//!
//! `tauri-plugin-drag` 2.1.1 does not build next to Tauri 2.13 (both link
//! `gdk-3`, at different versions), so fn8 calls the shell directly.

use std::path::PathBuf;

use tauri::WebviewWindow;

/// Start the OS drag of `file` from `window`. The drag loop runs on the
/// window thread and ends when the user drops or cancels.
#[cfg(windows)]
pub fn start(window: &WebviewWindow, file: PathBuf) -> Result<(), String> {
    // The raw handle crosses to the window thread as an integer, because
    // `HWND` holds a pointer and is not `Send`.
    let hwnd = window.hwnd().map_err(|err| err.to_string())?.0 as isize;
    window
        .run_on_main_thread(move || {
            if let Err(err) = drag_file(hwnd, &file) {
                tracing::warn!("drag-out of {} failed: {err}", file.display());
            }
        })
        .map_err(|err| err.to_string())
}

/// Drag-out needs the Windows shell.
#[cfg(not(windows))]
pub fn start(_window: &WebviewWindow, _file: PathBuf) -> Result<(), String> {
    Err("drag-out is only available on Windows".into())
}

#[cfg(windows)]
fn drag_file(hwnd: isize, file: &std::path::Path) -> windows::core::Result<()> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::IDataObject;
    use windows::Win32::System::Ole::{DROPEFFECT_COPY, IDropSource};
    use windows::Win32::UI::Shell::{
        BHID_DataObject, IShellItem, SHCreateItemFromParsingName, SHDoDragDrop,
    };
    use windows::core::HSTRING;

    let path = HSTRING::from(file.as_os_str());
    // SAFETY: `path` is a valid, null-terminated wide string for the call.
    // The window thread is an OLE thread (tao calls `OleInitialize`), which
    // the shell item and the drag loop need.
    let item: IShellItem = unsafe { SHCreateItemFromParsingName(&path, None)? };
    // SAFETY: `item` is a valid shell item. `BHID_DataObject` asks for its
    // `IDataObject`, the type of the result.
    let data: IDataObject = unsafe { item.BindToHandler(None, &BHID_DataObject)? };
    // SAFETY: `hwnd` is the live window that started the drag, and `data`
    // is a valid data object. A null drop source makes the shell use its
    // default one. The call blocks until the drop or the cancel.
    unsafe {
        SHDoDragDrop(
            Some(HWND(hwnd as *mut _)),
            &data,
            None::<&IDropSource>,
            DROPEFFECT_COPY,
        )?
    };
    Ok(())
}
