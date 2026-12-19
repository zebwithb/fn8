//! The frame of the window on Windows: square corners (`DWMWCP_DONOTROUND`), the title bar in
//! the theme color, and the small and large icon of the exact size (the calls of
//! `crates/fn8-ui/src/window.rs` and `window_icon.rs` for the Tauri app).
//!
//! GPUI 0.3.0 gives no window handle without the `raw-window-handle` crate, so the frame finds
//! its windows on the thread of the window by the window class of GPUI.

use gpui::Window;

/// Set the frame of the GPUI windows of this thread: square corners, the dark or light
/// title bar in `--bg`, and the icons. A failure is logged: older Windows versions ignore
/// attributes that they do not know.
pub fn apply(_window: &Window, dark: bool) {
    #[cfg(windows)]
    for hwnd in windows_impl::thread_windows() {
        windows_impl::style(hwnd, dark);
        windows_impl::icons(hwnd);
    }
    #[cfg(not(windows))]
    let _ = dark;
}

/// Give each hidden GPUI window of this thread a client area of `width` x `height` device
/// pixels, for a picture of it (`tests/gpu_shot.rs`). GPUI 0.3.0 applies the size of a hidden
/// window only when it shows it, and its own resize may activate the window; this call never
/// shows, activates or moves a window, and it skips each visible window. Returns the count of
/// windows that it sized.
///
/// Call it outside an update of the app: the size message reaches GPUI at once.
pub fn size_hidden_windows(width: u32, height: u32) -> usize {
    #[cfg(windows)]
    {
        windows_impl::thread_windows()
            .into_iter()
            .filter(|hwnd| windows_impl::size_hidden(*hwnd, width, height))
            .count()
    }
    #[cfg(not(windows))]
    {
        let _ = (width, height);
        0
    }
}

#[cfg(windows)]
mod windows_impl {
    use std::cell::RefCell;

    use fn8_ui::window_icon::WindowIcons;
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Foundation::{COLORREF, HWND, LPARAM};
    use windows::Win32::Graphics::Dwm::{
        DWMWA_CAPTION_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
        DWMWCP_DONOTROUND, DWMWINDOWATTRIBUTE, DwmSetWindowAttribute,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::HiDpi::GetDpiForWindow;
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumThreadWindows, GetClassNameW, GetClientRect, GetWindowRect, IsWindowVisible,
        SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOZORDER, SetWindowPos,
    };
    use windows::core::BOOL;

    /// The window class of GPUI on Windows (`gpui_platform_windows`, `WINDOW_CLASS_NAME`).
    const GPUI_CLASS: &str = "Zed::Window";

    thread_local! {
        /// The icons of the window: they live as long as the thread of the window.
        static ICONS: RefCell<WindowIcons> = const { RefCell::new(WindowIcons::new()) };
    }

    /// The GPUI windows of the current thread.
    pub(super) fn thread_windows() -> Vec<HWND> {
        unsafe extern "system" fn collect(hwnd: HWND, found: LPARAM) -> BOOL {
            let mut class = [0u16; 64];
            // SAFETY: `hwnd` comes from EnumThreadWindows and `class` is a buffer of 64 u16.
            let length = unsafe { GetClassNameW(hwnd, &mut class) };
            let name = String::from_utf16_lossy(&class[..length.max(0) as usize]);
            if name == GPUI_CLASS {
                // SAFETY: `found` is the address of the Vec of `thread_windows`, which lives
                // for the call of EnumThreadWindows.
                let found = unsafe { &mut *(found.0 as *mut Vec<HWND>) };
                found.push(hwnd);
            }
            BOOL::from(true)
        }
        let mut found: Vec<HWND> = Vec::new();
        // SAFETY: the callback only reads the class name and pushes into `found`, which lives
        // until EnumThreadWindows returns.
        unsafe {
            let _ = EnumThreadWindows(
                GetCurrentThreadId(),
                Some(collect),
                LPARAM(&raw mut found as isize),
            );
        }
        found
    }

    /// Set the client area of the hidden window `hwnd` to `width` x `height` with no show, no
    /// activation and no move. `false`: the window is visible, or a call failed.
    pub(super) fn size_hidden(hwnd: HWND, width: u32, height: u32) -> bool {
        // SAFETY: `hwnd` is a live window of this thread.
        if unsafe { IsWindowVisible(hwnd) }.as_bool() {
            return false;
        }
        let mut outer = RECT::default();
        let mut client = RECT::default();
        // SAFETY: `hwnd` is a live window of this thread; the rects live for the calls.
        let read = unsafe { GetWindowRect(hwnd, &mut outer).and(GetClientRect(hwnd, &mut client)) };
        if read.is_err() {
            return false;
        }
        let frame_x = (outer.right - outer.left) - (client.right - client.left);
        let frame_y = (outer.bottom - outer.top) - (client.bottom - client.top);
        // SAFETY: `hwnd` is a live hidden window of this thread. Without SWP_SHOWWINDOW it
        // stays hidden; SWP_NOACTIVATE keeps the focus where it is.
        unsafe {
            SetWindowPos(
                hwnd,
                None,
                0,
                0,
                width as i32 + frame_x,
                height as i32 + frame_y,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOOWNERZORDER,
            )
        }
        .is_ok()
    }

    /// Square corners, the dark or light title bar, and the caption in `--bg`.
    pub(super) fn style(hwnd: HWND, dark: bool) {
        let set = |attribute: DWMWINDOWATTRIBUTE, value: *const core::ffi::c_void, size: usize| {
            let result =
                // SAFETY: `hwnd` is a live window of this thread, and `value` points to `size`
                // bytes of the type that `attribute` expects, which live for the call.
                unsafe { DwmSetWindowAttribute(hwnd, attribute, value, size as u32) };
            if let Err(error) = result {
                tracing::warn!("DwmSetWindowAttribute({}) failed: {error}", attribute.0);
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

    /// The small and the large icon at the exact size for the DPI of the window.
    pub(super) fn icons(hwnd: HWND) {
        // SAFETY: a null name gives the handle of the program file of this process.
        let Ok(module) = (unsafe { GetModuleHandleW(None) }) else {
            return;
        };
        // SAFETY: `hwnd` is a live window of this thread.
        let dpi = unsafe { GetDpiForWindow(hwnd) };
        ICONS.with(|icons| {
            if let Err(error) = icons.borrow_mut().apply(hwnd, module, dpi) {
                tracing::warn!("cannot set the window icons: {error}");
            }
        });
    }
}
