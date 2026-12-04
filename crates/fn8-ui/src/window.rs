//! The look of the native window frame: square corners and a title bar in
//! the theme color (design v2, section 3.1).

use tauri::WebviewWindow;

/// Set square corners, the dark or light title bar, and the caption color
/// `--bg` (black or white) on `window`.
///
/// Windows 11 rounds the corners of each window unless the window asks for
/// `DWMWCP_DONOTROUND`. Older Windows versions ignore the attributes that
/// they do not know, so a failure is logged and not returned.
pub fn apply_frame_style(window: &WebviewWindow, dark: bool) -> Result<(), String> {
    use windows::Win32::Foundation::{COLORREF, HWND};
    use windows::Win32::Graphics::Dwm::{
        DWMWA_CAPTION_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
        DWMWCP_DONOTROUND, DWMWINDOWATTRIBUTE, DwmSetWindowAttribute,
    };
    use windows::core::BOOL;

    let hwnd: HWND = window.hwnd().map_err(|err| err.to_string())?;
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
    Ok(())
}
