//! After an update, Windows Explorer shows the icon of the old version.
//!
//! An update replaces `fn8-ui.exe` at the same path. Explorer keeps the pictures of an icon
//! by the path of its file, so the taskbar and the `fn8` shortcuts keep the old pictures.
//! Measured on Windows 11 after the update from 0.1.178 to 0.1.188, which had a new icon:
//! the title bar showed the new icon, and the taskbar and the Desktop shortcut showed the
//! old one. The notices for one file (`SHUpdateImage`, and `SHCNE_UPDATEITEM` for the
//! program and for each shortcut) did not change that.
//!
//! [`reload`] sends the notice that installers send after they replace a program:
//! `SHCNE_ASSOCCHANGED`. Explorer then loads each icon again. The icons of the Desktop can
//! blink one time.

use windows::Win32::UI::Shell::{
    SHCNE_ASSOCCHANGED, SHCNF_FLUSHNOWAIT, SHCNF_IDLIST, SHChangeNotify,
};

/// Ask Windows Explorer to load each icon again. Returns at once: Explorer does the work.
pub fn reload() {
    // SAFETY: this event has no item, so the 2 item pointers are null, as its contract asks.
    unsafe {
        SHChangeNotify(
            SHCNE_ASSOCCHANGED,
            SHCNF_IDLIST | SHCNF_FLUSHNOWAIT,
            None,
            None,
        )
    };
}
