//! The window frame through DWM: square corners (`DWMWCP_DONOTROUND`) and a title bar that
//! matches the theme (design v2 section 3.1). CPUI does not expose the window handle, so this
//! finds the top-level windows of this process.

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CAPTION_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_DONOTROUND, DwmSetWindowAttribute,
};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId};
use windows::core::BOOL;

unsafe extern "system" fn collect(hwnd: HWND, list: LPARAM) -> BOOL {
    let mut pid = 0;
    // SAFETY: `hwnd` comes from `EnumWindows`; `pid` is a live local.
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    // SAFETY: `list` is the address of the `Vec` that `style_windows` passed; it outlives
    // the enumeration.
    let list = unsafe { &mut *(list.0 as *mut Vec<HWND>) };
    // SAFETY: plain query without arguments.
    if pid == unsafe { GetCurrentProcessId() } {
        list.push(hwnd);
    }
    BOOL(1)
}

/// Sets square corners, the dark or light title bar, and the caption color `--bg` on each
/// top-level window of this process. Returns the number of windows changed.
pub fn style_windows(dark: bool) -> usize {
    let mut list: Vec<HWND> = Vec::new();
    // SAFETY: `collect` only reads `list` during the call.
    let _ = unsafe { EnumWindows(Some(collect), LPARAM(&mut list as *mut _ as isize)) };
    let corner = DWMWCP_DONOTROUND;
    let dark_mode = BOOL::from(dark);
    let caption = COLORREF(if dark { 0x0000_0000 } else { 0x00ff_ffff });
    for &hwnd in &list {
        // SAFETY: each pointer points to a live local of the size passed.
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &corner as *const _ as *const _,
                size_of_val(&corner) as u32,
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &dark_mode as *const _ as *const _,
                size_of_val(&dark_mode) as u32,
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_CAPTION_COLOR,
                &caption as *const _ as *const _,
                size_of_val(&caption) as u32,
            );
        }
    }
    list.len()
}
