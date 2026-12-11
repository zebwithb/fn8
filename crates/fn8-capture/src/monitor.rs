//! The choice of 1 monitor for the monitor capture of a game window.
//!
//! `IGraphicsCaptureItemInterop::CreateForMonitor` with a null `HMONITOR` captures the whole
//! desktop (all monitors side by side). `MonitorFromWindow` returns null for a window handle
//! that is not valid any more, also with `MONITOR_DEFAULTTONEAREST`. So fn8 never passes the
//! result of `MonitorFromWindow` on without a check: [`monitor_of_window`] always gives 1 real
//! monitor.

use std::ffi::c_void;

use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONULL, MONITORINFO,
    MonitorFromWindow,
};
use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, MONITORINFOF_PRIMARY};
use windows_core::BOOL;

use crate::CaptureTarget;

/// A rectangle in virtual-desktop pixels: `right` and `bottom` are exclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScreenRect {
    /// Left edge.
    pub left: i32,
    /// Top edge.
    pub top: i32,
    /// Right edge (exclusive).
    pub right: i32,
    /// Bottom edge (exclusive).
    pub bottom: i32,
}

impl ScreenRect {
    /// Width in pixels (0 for an empty rectangle).
    pub fn width(&self) -> u32 {
        (i64::from(self.right) - i64::from(self.left)).max(0) as u32
    }

    /// Height in pixels (0 for an empty rectangle).
    pub fn height(&self) -> u32 {
        (i64::from(self.bottom) - i64::from(self.top)).max(0) as u32
    }

    /// The area that this rectangle and `other` share, in pixels.
    pub fn overlap(&self, other: &ScreenRect) -> u64 {
        let w =
            (i64::from(self.right.min(other.right)) - i64::from(self.left.max(other.left))).max(0);
        let h =
            (i64::from(self.bottom.min(other.bottom)) - i64::from(self.top.max(other.top))).max(0);
        (w * h) as u64
    }
}

/// One monitor of the desktop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MonitorInfo {
    /// The `HMONITOR` value (never 0).
    pub handle: isize,
    /// The rectangle of the monitor on the virtual desktop.
    pub rect: ScreenRect,
    /// True for the primary monitor.
    pub primary: bool,
}

/// How [`choose_monitor`] found the monitor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MonitorChoice {
    /// Windows named the monitor of the window.
    OfWindow,
    /// The monitor that shows the largest part of the window rectangle.
    LargestPart,
    /// The primary monitor: the window gave no monitor and no rectangle on a monitor.
    Primary,
}

/// Chooses 1 monitor from `monitors` for a window.
///
/// Order: `from_window` (the answer of `MonitorFromWindow`) if it is a known monitor, else
/// the monitor with the largest part of `window` (the first one on a tie), else the primary
/// monitor, else the first monitor. `None` only when `monitors` is empty.
pub fn choose_monitor(
    monitors: &[MonitorInfo],
    from_window: Option<isize>,
    window: Option<ScreenRect>,
) -> Option<(MonitorInfo, MonitorChoice)> {
    if let Some(h) = from_window.filter(|&h| h != 0)
        && let Some(m) = monitors.iter().find(|m| m.handle == h)
    {
        return Some((*m, MonitorChoice::OfWindow));
    }
    if let Some(window) = window {
        let mut best: Option<(&MonitorInfo, u64)> = None;
        for m in monitors {
            let area = m.rect.overlap(&window);
            if area > 0 && best.is_none_or(|(_, a)| area > a) {
                best = Some((m, area));
            }
        }
        if let Some((m, _)) = best {
            return Some((*m, MonitorChoice::LargestPart));
        }
    }
    monitors
        .iter()
        .find(|m| m.primary)
        .or(monitors.first())
        .map(|m| (*m, MonitorChoice::Primary))
}

/// All monitors of the desktop.
pub fn monitors() -> Vec<MonitorInfo> {
    unsafe extern "system" fn add(m: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
        // SAFETY: `data` is the `&mut Vec` that `monitors` passes; the call is synchronous.
        let list = unsafe { &mut *(data.0 as *mut Vec<MonitorInfo>) };
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        // SAFETY: `m` comes from the enumeration; `info` has its size set.
        if !m.is_invalid() && unsafe { GetMonitorInfoW(m, &mut info) }.as_bool() {
            let r = info.rcMonitor;
            list.push(MonitorInfo {
                handle: m.0 as isize,
                rect: ScreenRect {
                    left: r.left,
                    top: r.top,
                    right: r.right,
                    bottom: r.bottom,
                },
                primary: info.dwFlags & MONITORINFOF_PRIMARY != 0,
            });
        }
        BOOL(1)
    }
    let mut list: Vec<MonitorInfo> = Vec::new();
    // SAFETY: the callback only runs during this call and writes to `list`.
    let _ = unsafe {
        EnumDisplayMonitors(
            None,
            None,
            Some(add),
            LPARAM(&mut list as *mut Vec<MonitorInfo> as isize),
        )
    };
    list
}

/// The monitor capture target for window `hwnd`: always 1 monitor, never the whole desktop.
///
/// Logs the chosen monitor and its size. Falls back to [`CaptureTarget::primary_monitor`] when
/// the desktop lists no monitor.
pub fn monitor_of_window(hwnd: isize) -> CaptureTarget {
    let window = HWND(hwnd as *mut c_void);
    // SAFETY: plain query; any handle value is allowed and gives null when no monitor fits.
    let from_window = unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONULL) };
    let mut r = RECT::default();
    // SAFETY: plain query on a possibly stale handle; failure leaves `None`.
    let rect = unsafe { GetWindowRect(window, &mut r) }
        .ok()
        .map(|()| ScreenRect {
            left: r.left,
            top: r.top,
            right: r.right,
            bottom: r.bottom,
        });
    let from_window = (!from_window.is_invalid()).then_some(from_window.0 as isize);
    match choose_monitor(&monitors(), from_window, rect) {
        Some((m, how)) => {
            tracing::info!(
                "monitor capture: monitor {:#x} ({how:?}), {}x{} at {},{}",
                m.handle,
                m.rect.width(),
                m.rect.height(),
                m.rect.left,
                m.rect.top
            );
            CaptureTarget::Monitor(m.handle)
        }
        None => {
            tracing::warn!("monitor capture: no monitor listed; fn8 takes the primary monitor");
            CaptureTarget::primary_monitor()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEFT: MonitorInfo = MonitorInfo {
        handle: 0x101,
        rect: ScreenRect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1200,
        },
        primary: true,
    };
    const RIGHT: MonitorInfo = MonitorInfo {
        handle: 0x202,
        rect: ScreenRect {
            left: 1920,
            top: 0,
            right: 3840,
            bottom: 1080,
        },
        primary: false,
    };

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> Option<ScreenRect> {
        Some(ScreenRect {
            left,
            top,
            right,
            bottom,
        })
    }

    #[test]
    fn window_on_each_monitor_takes_that_monitor() {
        let both = [LEFT, RIGHT];
        let (m, how) = choose_monitor(&both, None, rect(100, 100, 1700, 1000)).unwrap();
        assert_eq!((m.handle, how), (LEFT.handle, MonitorChoice::LargestPart));
        let (m, _) = choose_monitor(&both, None, rect(2000, 0, 3840, 1080)).unwrap();
        assert_eq!(m.handle, RIGHT.handle);
        assert_eq!((m.rect.width(), m.rect.height()), (1920, 1080));
    }

    #[test]
    fn window_across_both_takes_largest_part() {
        let both = [LEFT, RIGHT];
        // 1000 px on the left monitor, 1500 px on the right one.
        let (m, _) = choose_monitor(&both, None, rect(920, 0, 3420, 1000)).unwrap();
        assert_eq!(m.handle, RIGHT.handle);
        // A window that covers the whole desktop still gives 1 monitor, never 3840 wide.
        let (m, _) = choose_monitor(&both, None, rect(0, 0, 3840, 1200)).unwrap();
        assert_eq!(m.handle, LEFT.handle);
        assert!(m.rect.width() <= 1920);
    }

    #[test]
    fn window_without_rect_takes_primary() {
        let both = [RIGHT, LEFT];
        let (m, how) = choose_monitor(&both, None, None).unwrap();
        assert_eq!((m.handle, how), (LEFT.handle, MonitorChoice::Primary));
        // A rectangle off every monitor (a minimized game at -32000) gives the primary too.
        let (m, how) = choose_monitor(&both, None, rect(-32000, -32000, -31840, -31973)).unwrap();
        assert_eq!((m.handle, how), (LEFT.handle, MonitorChoice::Primary));
    }

    #[test]
    fn null_or_unknown_handle_from_windows_is_never_used() {
        let both = [LEFT, RIGHT];
        let (m, _) = choose_monitor(&both, Some(0), rect(2000, 0, 2500, 500)).unwrap();
        assert_eq!(m.handle, RIGHT.handle);
        let (m, _) = choose_monitor(&both, Some(0x999), None).unwrap();
        assert_eq!(m.handle, LEFT.handle);
        let (m, how) = choose_monitor(&both, Some(RIGHT.handle), rect(0, 0, 10, 10)).unwrap();
        assert_eq!((m.handle, how), (RIGHT.handle, MonitorChoice::OfWindow));
        assert_eq!(choose_monitor(&[], Some(0), None), None);
    }
}
