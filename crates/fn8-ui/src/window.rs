//! The look of the native window frame: square corners and a title bar in
//! the theme color (design v2, section 3.1).

use windows::Win32::Foundation::HWND;

/// Set square corners, the dark or light title bar, and the caption color
/// `--bg` (black or white) on the window `hwnd`.
///
/// Windows 11 rounds the corners of each window unless the window asks for
/// `DWMWCP_DONOTROUND`. Older Windows versions ignore the attributes that
/// they do not know, so a failure is logged and not returned.
pub fn apply_frame_style(hwnd: HWND, dark: bool) {
    use windows::Win32::Foundation::COLORREF;
    use windows::Win32::Graphics::Dwm::{
        DWMWA_CAPTION_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
        DWMWCP_DONOTROUND, DWMWINDOWATTRIBUTE, DwmSetWindowAttribute,
    };
    use windows::core::BOOL;

    let set = |attribute: DWMWINDOWATTRIBUTE, value: *const core::ffi::c_void, size: usize| {
        // SAFETY: `hwnd` is the live window of this app, and `value` points to
        // `size` bytes of the type that `attribute` expects, which live for the call.
        if let Err(err) = unsafe { DwmSetWindowAttribute(hwnd, attribute, value, size as u32) } {
            tracing::warn!("DwmSetWindowAttribute({}) failed: {err}", attribute.0);
        }
    };
    let corners = DWMWCP_DONOTROUND;
    set(
        DWMWA_WINDOW_CORNER_PREFERENCE,
        (&raw const corners).cast(),
        size_of_val(&corners),
    );
    let dark_mode = BOOL::from(dark);
    set(
        DWMWA_USE_IMMERSIVE_DARK_MODE,
        (&raw const dark_mode).cast(),
        size_of_val(&dark_mode),
    );
    // COLORREF is 0x00BBGGRR: black for the dark theme, white for the light theme.
    let caption = COLORREF(if dark { 0x0000_0000 } else { 0x00FF_FFFF });
    set(
        DWMWA_CAPTION_COLOR,
        (&raw const caption).cast(),
        size_of_val(&caption),
    );
}

/// Brings the window `hwnd` to the front: shows it when a close hid it for the export queue,
/// restores it when it is minimized, and gives it the focus. A window with no Tauri calls it
/// for [`crate::AppEvent::ShowWindow`], on the thread of the window; a second start of the
/// app calls it for the window of the app that runs. A call from another thread or process
/// waits until the thread of the window handles it, so an [`crate::AppSink`] never calls it
/// directly. Returns `false` when Windows refuses the focus.
pub fn show(hwnd: HWND) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        IsIconic, IsWindowVisible, SW_RESTORE, SW_SHOW, SetForegroundWindow, ShowWindow,
    };

    // SAFETY: each call takes only the window handle; a closed window makes the calls fail.
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_SHOW);
        }
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        SetForegroundWindow(hwnd).as_bool()
    }
}

/// Hides the window `hwnd` and keeps it alive: export jobs run or wait
/// ([`crate::AppEvent::HideWindow`], [`crate::CloseAction::Hide`]). [`show`] brings it back.
/// On the thread of the window: a call from another thread waits for that thread.
pub fn hide(hwnd: HWND) {
    use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, ShowWindow};

    // SAFETY: the call takes only the window handle; a closed window makes it fail.
    let _ = unsafe { ShowWindow(hwnd, SW_HIDE) };
}
