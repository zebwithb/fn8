//! The icons of the window: the small icon, which the title bar shows, and the
//! large icon, for each part of Windows that asks the window for one. Both are
//! loaded at the true size from the icon resource.
//!
//! Tauri gives the window one RGBA picture of the large size as its small
//! icon, so Windows shrinks it: at 100% scale the title bar showed the 32 px
//! picture at 16 px. [`WindowIcons::apply`] loads the picture of each exact
//! size from the icon resource instead, for a DPI value.
//!
//! The taskbar of Windows 11 does not ask the window when the program has a
//! shortcut in the Start menu. It takes the icon of the shortcut at the large
//! size and shrinks it to 3/4 (measured for fn8: the 32 px picture at 24 px).

use windows::Win32::Foundation::{HMODULE, HWND, LPARAM, WPARAM};
use windows::Win32::UI::HiDpi::GetSystemMetricsForDpi;
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, HICON, ICON_BIG, ICON_SMALL, IMAGE_ICON, LR_DEFAULTCOLOR, LoadImageW, SM_CXICON,
    SM_CXSMICON, SM_CYICON, SM_CYSMICON, SYSTEM_METRICS_INDEX, SendMessageW, WM_SETICON,
};
use windows::core::PCWSTR;

/// The resource ID of the app icon (the ID that tauri-build gives it, `IDI_APPLICATION`). A
/// program without tauri-build must put its icon at this ID.
pub const APP_ICON_RESOURCE_ID: u16 = 32512;

// The Tauri app gets its icon from tauri-build at its ID.
#[cfg(feature = "webview")]
const _: () = assert!(APP_ICON_RESOURCE_ID == tauri::utils::platform::WINDOWS_APP_ICON_RESOURCE_ID);

/// The icons that [`apply_app_icons`] loaded for the window of the app.
static APP_ICONS: std::sync::Mutex<WindowIcons> = std::sync::Mutex::new(WindowIcons::new());

/// Give the window `hwnd` of the app the small and large icon of the icon resource of this
/// program at the DPI of the window. Call it when the window opens and when its DPI changes. A
/// failure writes 1 warning and keeps the current icon.
pub fn apply_app_icons(hwnd: HWND) {
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::HiDpi::GetDpiForWindow;

    // SAFETY: a null name gives the handle of the program; `hwnd` is the live window.
    let (module, dpi) = unsafe { (GetModuleHandleW(None), GetDpiForWindow(hwnd)) };
    let result = module.and_then(|module| {
        let mut icons = APP_ICONS.lock().unwrap_or_else(|p| p.into_inner());
        icons.apply(hwnd, module, dpi)
    });
    if let Err(err) = result {
        tracing::warn!("cannot set the window icons: {err}");
    }
}

/// The small and the large icon that this module loaded and gave to a window.
///
/// It destroys its old icons only after the window has the new ones, and it
/// never destroys an icon that it did not load. On drop it destroys its icons:
/// drop it only after the window is gone or has other icons.
#[derive(Debug, Default)]
pub struct WindowIcons {
    small: isize,
    big: isize,
}

impl WindowIcons {
    /// No icons loaded yet.
    pub const fn new() -> Self {
        Self { small: 0, big: 0 }
    }

    /// Load the small and the large icon for `dpi` from the icon resource
    /// [`APP_ICON_RESOURCE_ID`] of `module`, and set them on `hwnd` with
    /// `WM_SETICON` (`ICON_SMALL` and `ICON_BIG`).
    ///
    /// On an error the window keeps its current icons.
    pub fn apply(&mut self, hwnd: HWND, module: HMODULE, dpi: u32) -> windows::core::Result<()> {
        let small = load(module, dpi, SM_CXSMICON, SM_CYSMICON)?;
        let big = match load(module, dpi, SM_CXICON, SM_CYICON) {
            Ok(big) => big,
            Err(err) => {
                destroy(small);
                return Err(err);
            }
        };
        for (kind, icon) in [(ICON_SMALL, small), (ICON_BIG, big)] {
            // SAFETY: `hwnd` is a window handle of the caller; WM_SETICON takes
            // the icon handle as LPARAM and returns the previous icon.
            unsafe {
                SendMessageW(
                    hwnd,
                    WM_SETICON,
                    Some(WPARAM(kind as usize)),
                    Some(LPARAM(icon.0 as isize)),
                );
            }
        }
        destroy(HICON(self.small as _));
        destroy(HICON(self.big as _));
        self.small = small.0 as isize;
        self.big = big.0 as isize;
        Ok(())
    }
}

impl Drop for WindowIcons {
    fn drop(&mut self) {
        destroy(HICON(self.small as _));
        destroy(HICON(self.big as _));
    }
}

/// Load the icon resource of `module` at the size of the metrics `cx`, `cy` for `dpi`.
fn load(
    module: HMODULE,
    dpi: u32,
    cx: SYSTEM_METRICS_INDEX,
    cy: SYSTEM_METRICS_INDEX,
) -> windows::core::Result<HICON> {
    // SAFETY: GetSystemMetricsForDpi only reads system values.
    let (w, h) = unsafe {
        (
            GetSystemMetricsForDpi(cx, dpi),
            GetSystemMetricsForDpi(cy, dpi),
        )
    };
    // SAFETY: the name is an integer resource ID (MAKEINTRESOURCE), and
    // `module` is a module handle of the caller. Without LR_SHARED the icon
    // belongs to this module, which destroys it with DestroyIcon.
    let handle = unsafe {
        LoadImageW(
            Some(module.into()),
            PCWSTR(usize::from(APP_ICON_RESOURCE_ID) as *const u16),
            IMAGE_ICON,
            w,
            h,
            LR_DEFAULTCOLOR,
        )
    }?;
    Ok(HICON(handle.0))
}

/// Destroy an icon that this module loaded. A null handle does nothing.
fn destroy(icon: HICON) {
    if icon.is_invalid() {
        return;
    }
    // SAFETY: `icon` came from LoadImageW without LR_SHARED, and no window uses it now.
    if let Err(err) = unsafe { DestroyIcon(icon) } {
        tracing::warn!("DestroyIcon failed: {err}");
    }
}
