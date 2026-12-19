//! Drag-out of clip files to other programs (Discord, File Explorer).
//!
//! fn8 uses the shell drag loop (`SHDoDragDrop`) with the shell data object
//! of the files, so the drop target gets a normal file drop (`CF_HDROP` and
//! shell IDs). The drag only offers "copy": a drop never moves a clip out
//! of the library. A drag of a multi-select carries all selected files.
//!
//! `tauri-plugin-drag` 2.1.1 does not build next to Tauri 2.13 (both link
//! `gdk-3`, at different versions), so fn8 calls the shell directly.

use std::path::PathBuf;

use windows::Win32::Foundation::HWND;

/// Item ID lists of the files. Each list is freed on drop.
struct IdLists(Vec<*mut windows::Win32::UI::Shell::Common::ITEMIDLIST>);

impl Drop for IdLists {
    fn drop(&mut self) {
        for pidl in self.0.drain(..) {
            // SAFETY: `SHParseDisplayName` allocated `pidl`, and this is its only owner.
            unsafe { windows::Win32::UI::Shell::ILFree(Some(pidl)) };
        }
    }
}

/// The OS drag of `files` (from [`crate::AppState::start_drag`]) from the window `hwnd`. Call
/// it on the thread of the window, which must be an OLE thread (`OleInitialize`). It blocks
/// until the user drops or cancels.
pub fn drag_files(hwnd: HWND, files: &[PathBuf]) -> windows::core::Result<()> {
    use windows::Win32::System::Com::IDataObject;
    use windows::Win32::System::Ole::{DROPEFFECT_COPY, IDropSource};
    use windows::Win32::UI::Shell::{
        BHID_DataObject, IShellItemArray, SHCreateShellItemArrayFromIDLists, SHDoDragDrop,
        SHParseDisplayName,
    };
    use windows::core::HSTRING;

    let mut lists = IdLists(Vec::with_capacity(files.len()));
    for file in files {
        let path = HSTRING::from(file.as_os_str());
        let mut pidl = std::ptr::null_mut();
        // SAFETY: `path` is a valid, null-terminated wide string for the call,
        // and `pidl` receives a new ID list that `IdLists` frees.
        unsafe { SHParseDisplayName(&path, None, &mut pidl, 0, None)? };
        lists.0.push(pidl);
    }
    let constant: Vec<_> = lists.0.iter().map(|&pidl| pidl.cast_const()).collect();
    // SAFETY: each entry is a valid absolute ID list that lives until `lists` drops.
    let items: IShellItemArray = unsafe { SHCreateShellItemArrayFromIDLists(&constant)? };
    // SAFETY: `items` is a valid shell item array. `BHID_DataObject` asks for
    // its `IDataObject`, the type of the result. The window thread is an OLE
    // thread (the contract of the caller; tao calls `OleInitialize`), which the data object
    // needs.
    let data: IDataObject = unsafe { items.BindToHandler(None, &BHID_DataObject)? };
    // SAFETY: `hwnd` is the live window that started the drag, and `data`
    // is a valid data object. A null drop source makes the shell use its
    // default one. The call blocks until the drop or the cancel.
    unsafe { SHDoDragDrop(Some(hwnd), &data, None::<&IDropSource>, DROPEFFECT_COPY)? };
    Ok(())
}
