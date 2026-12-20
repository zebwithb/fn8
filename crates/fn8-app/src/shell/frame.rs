//! The frame of the window on Windows: square corners and the title bar in the theme color
//! (`fn8_ui::window::apply_frame_style`), the small and large icon of the exact size, the hide
//! and the show for the export queue and the tray, the reduced motion of Windows, and the CPU
//! time of the process for `--stats`.
//!
//! GPUI 0.3.0 gives no window handle without the `raw-window-handle` crate, so the frame finds
//! its windows on the thread of the window by the window class of GPUI. The app has 1 window.

use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Duration;

use fn8_types::config::Config;
use gpui::{App, Window};

/// Set the frame of the GPUI windows of this thread: square corners, the dark or light
/// title bar in `--bg`, and the icons. A failure is logged: older Windows versions ignore
/// attributes that they do not know.
pub fn apply(_window: &Window, dark: bool) {
    for hwnd in windows_impl::thread_windows() {
        fn8_ui::window::apply_frame_style(hwnd, dark);
        windows_impl::icons(hwnd);
    }
}

/// Hide the window (`AppEvent::HideWindow`, `CloseAction::Hide`); it stays alive. On the thread
/// of the window.
pub fn hide(_window: &Window) {
    if let Some(hwnd) = windows_impl::thread_windows().first() {
        fn8_ui::window::hide(*hwnd);
    }
}

/// Show the window, restore it and give it the focus (`AppEvent::ShowWindow`). On the thread
/// of the window. GPUI 0.3.0 cannot show a hidden window on Windows.
pub fn show(_window: &Window) {
    if let Some(hwnd) = windows_impl::thread_windows().first()
        && !fn8_ui::window::show(*hwnd)
    {
        tracing::info!("Windows did not give the focus to the window");
    }
}

/// The answer of Windows to "do you reduce motion" that the tests pin: 0 asks Windows, 1 is
/// "no", 2 is "yes".
static WINDOWS_MOTION: AtomicU8 = AtomicU8::new(0);

/// Pin the answer of Windows to "do you reduce motion" for this process (`None`: ask Windows
/// again). Only for the tests: a test of the app must not follow the setting "Animation
/// effects" of the PC that runs it. The app never calls it.
#[doc(hidden)]
pub fn pin_windows_motion(reduced: Option<bool>) {
    let pin = match reduced {
        None => 0,
        Some(false) => 1,
        Some(true) => 2,
    };
    WINDOWS_MOTION.store(pin, Ordering::Relaxed);
}

/// Motion is reduced when `ui.motion` is off (`setting` false) or Windows reduces motion:
/// the pinned answer, else the answer of `windows`.
fn reduces_motion(setting: bool, pin: u8, windows: impl FnOnce() -> bool) -> bool {
    !setting
        || match pin {
            1 => false,
            2 => true,
            _ => windows(),
        }
}

/// Motion is off when `ui.motion` is off or Windows reduces motion (the setting "Animation
/// effects", `SPI_GETCLIENTAREAANIMATION`): the kit reads it from `App::reduce_motion`.
pub fn follow_reduced_motion(config: Option<&Config>, cx: &mut App) {
    let setting = config.is_none_or(|config| config.ui.motion);
    let pin = WINDOWS_MOTION.load(Ordering::Relaxed);
    cx.set_reduce_motion(reduces_motion(
        setting,
        pin,
        windows_impl::windows_reduces_motion,
    ));
}

/// The CPU time of this process: kernel and user, all threads.
pub fn process_cpu_time() -> Duration {
    windows_impl::process_cpu_time()
}

/// The private memory of this process in bytes (0 when Windows does not give it).
pub fn private_bytes() -> u64 {
    windows_impl::private_bytes()
}

/// The handle of the window of this thread as a number, or 0 (the test platform has no
/// Windows window). The app has 1 window.
pub fn handle(_window: &Window) -> isize {
    windows_impl::thread_windows()
        .first()
        .map_or(0, |hwnd| hwnd.0 as isize)
}

/// Give each hidden GPUI window of this thread a client area of `width` x `height` device
/// pixels, for a picture of it (`tests/gpu_shot.rs`). GPUI 0.3.0 applies the size of a hidden
/// window only when it shows it, and its own resize may activate the window; this call never
/// shows, activates or moves a window, and it skips each visible window. Returns the count of
/// windows that it sized.
///
/// Call it outside an update of the app: the size message reaches GPUI at once.
pub fn size_hidden_windows(width: u32, height: u32) -> usize {
    windows_impl::thread_windows()
        .into_iter()
        .filter(|hwnd| windows_impl::size_hidden(*hwnd, width, height))
        .count()
}

/// Ask each hidden GPUI window of this thread for a frame, as Windows does for a visible
/// window on each vertical blank (`WM_PAINT`): GPUI draws only when a view changed. For the
/// idle test (`tests/gpu_idle.rs`); a hidden window gets no paint message from Windows. It
/// skips each visible window. Returns the count of windows that it asked.
///
/// Call it outside an update of the app: the window procedure runs at once.
pub fn paint_hidden_windows() -> usize {
    windows_impl::thread_windows()
        .into_iter()
        .filter(|hwnd| windows_impl::paint_hidden(*hwnd))
        .count()
}

mod windows_impl {
    use std::cell::RefCell;
    use std::time::Duration;

    use fn8_ui::window_icon::WindowIcons;
    use windows::Win32::Foundation::{FILETIME, HWND, LPARAM, RECT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::{
        GetCurrentProcess, GetCurrentThreadId, GetProcessTimes,
    };
    use windows::Win32::UI::HiDpi::GetDpiForWindow;
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumThreadWindows, GetClassNameW, GetClientRect, GetWindowRect, IsWindowVisible,
        SPI_GETCLIENTAREAANIMATION, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOZORDER,
        SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SendMessageW, SetWindowPos, SystemParametersInfoW,
        WM_PAINT,
    };
    use windows::core::BOOL;

    /// The window class of GPUI on Windows (`gpui_platform_windows`, `WINDOW_CLASS_NAME`).
    const GPUI_CLASS: &str = "Zed::Window";

    /// Send `WM_PAINT` to the hidden window `hwnd`. `false`: the window is visible.
    pub(super) fn paint_hidden(hwnd: HWND) -> bool {
        // SAFETY: `hwnd` is a live window of this thread.
        if unsafe { IsWindowVisible(hwnd) }.as_bool() {
            return false;
        }
        // SAFETY: a window of this thread: the window procedure runs at once, on this thread,
        // outside an update of the app.
        unsafe { SendMessageW(hwnd, WM_PAINT, Some(WPARAM(0)), Some(LPARAM(0))) };
        true
    }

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

    /// Windows reduces motion: the setting "Animation effects" is off.
    pub(super) fn windows_reduces_motion() -> bool {
        let mut on = BOOL::from(true);
        // SAFETY: SPI_GETCLIENTAREAANIMATION writes 1 BOOL to the pointer, which lives for the
        // call.
        let read = unsafe {
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                Some((&raw mut on).cast()),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )
        };
        read.is_ok() && !on.as_bool()
    }

    /// The private bytes of this process (`PROCESS_MEMORY_COUNTERS_EX::PrivateUsage`).
    pub(super) fn private_bytes() -> u64 {
        use windows::Win32::System::ProcessStatus::{
            GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX,
        };
        let mut counters = PROCESS_MEMORY_COUNTERS_EX::default();
        // SAFETY: the pseudo handle of this process; `counters` lives for the call and its
        // size is given.
        let read = unsafe {
            GetProcessMemoryInfo(
                GetCurrentProcess(),
                (&raw mut counters).cast(),
                size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
            )
        };
        if read.is_err() {
            return 0;
        }
        counters.PrivateUsage as u64
    }

    /// The kernel and user time of this process.
    pub(super) fn process_cpu_time() -> Duration {
        let ticks =
            |time: FILETIME| (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
        let (mut created, mut exited, mut kernel, mut user) = Default::default();
        // SAFETY: the pseudo handle of this process; each FILETIME lives for the call.
        let read = unsafe {
            GetProcessTimes(
                GetCurrentProcess(),
                &mut created,
                &mut exited,
                &mut kernel,
                &mut user,
            )
        };
        if read.is_err() {
            return Duration::ZERO;
        }
        // FILETIME counts 100 ns steps.
        Duration::from_nanos((ticks(kernel) + ticks(user)) * 100)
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

#[cfg(test)]
mod tests {
    use super::reduces_motion;

    #[test]
    fn a_pinned_answer_of_windows_wins_over_the_real_one() {
        // No pin: the answer of Windows.
        assert!(reduces_motion(true, 0, || true));
        assert!(!reduces_motion(true, 0, || false));
        // A pin: the real answer is not asked.
        assert!(!reduces_motion(true, 1, || panic!("asked Windows")));
        assert!(reduces_motion(true, 2, || panic!("asked Windows")));
        // `ui.motion` off reduces the motion with each answer.
        assert!(reduces_motion(false, 1, || false));
    }
}
