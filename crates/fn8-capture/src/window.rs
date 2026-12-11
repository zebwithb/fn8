//! The current main window of a game process, for the window capture.
//!
//! A game can make a new window after fn8 took the handle of its window, for example when it
//! goes to exclusive fullscreen at its start. `CreateForWindow` with the old handle then fails
//! with `E_INVALIDARG` (0x80070057). [`game_window`] finds the window that the process shows
//! now.

use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GWL_EXSTYLE, GetWindowLongW, GetWindowRect, GetWindowThreadProcessId,
    IsWindowVisible, WS_EX_TOOLWINDOW,
};
use windows_core::BOOL;

/// One top-level window of the desktop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowInfo {
    /// `HWND` value.
    pub hwnd: isize,
    /// The process that owns the window.
    pub pid: u32,
    /// `IsWindowVisible`.
    pub visible: bool,
    /// The window has `WS_EX_TOOLWINDOW` (a palette or a helper window, not a main window).
    pub tool: bool,
    /// The area of the window rectangle in pixels (0 when the rectangle is not known).
    pub area: u64,
}

impl WindowInfo {
    /// True if the window can be the main window of process `pid`: visible, not a tool
    /// window, and with an area.
    fn is_main_of(&self, pid: u32) -> bool {
        self.pid == pid && self.visible && !self.tool && self.area > 0
    }
}

/// Chooses the window of process `pid` for the window capture from the top-level `windows`
/// (in the order of `EnumWindows`: the top of the z-order first).
///
/// `current` (the handle that fn8 has) stays when it is still a main window of the process.
/// Else the largest main window of the process (the first one on a tie). A main window is
/// visible, is not a tool window and has an area. `None` when the process has no main window.
pub fn choose_game_window(windows: &[WindowInfo], pid: u32, current: isize) -> Option<isize> {
    let mut best: Option<&WindowInfo> = None;
    for w in windows.iter().filter(|w| w.is_main_of(pid)) {
        if w.hwnd == current {
            return Some(current);
        }
        if best.is_none_or(|b| w.area > b.area) {
            best = Some(w);
        }
    }
    best.map(|w| w.hwnd)
}

/// All top-level windows of the desktop, the top of the z-order first.
pub fn top_windows() -> Vec<WindowInfo> {
    unsafe extern "system" fn add(window: HWND, data: LPARAM) -> BOOL {
        // SAFETY: `data` is the `&mut Vec` that `top_windows` passes; the call is synchronous.
        let list = unsafe { &mut *(data.0 as *mut Vec<WindowInfo>) };
        let mut pid = 0u32;
        // SAFETY: plain queries on a handle from the enumeration; `pid` and `r` are locals.
        let (visible, ex_style, rect) = unsafe {
            GetWindowThreadProcessId(window, Some(&mut pid));
            let mut r = RECT::default();
            let rect = GetWindowRect(window, &mut r).ok().map(|()| r);
            (
                IsWindowVisible(window).as_bool(),
                GetWindowLongW(window, GWL_EXSTYLE) as u32,
                rect,
            )
        };
        let area = rect.map_or(0, |r| {
            u64::from((r.right - r.left).max(0).unsigned_abs())
                * u64::from((r.bottom - r.top).max(0).unsigned_abs())
        });
        list.push(WindowInfo {
            hwnd: window.0 as isize,
            pid,
            visible,
            tool: ex_style & WS_EX_TOOLWINDOW.0 != 0,
            area,
        });
        BOOL(1)
    }
    let mut list: Vec<WindowInfo> = Vec::new();
    // SAFETY: the callback only runs during this call and writes to `list`.
    let _ = unsafe {
        EnumWindows(
            Some(add),
            LPARAM(&mut list as *mut Vec<WindowInfo> as isize),
        )
    };
    list
}

/// The current main window of process `pid` ([`choose_game_window`] on [`top_windows`]):
/// `current` while it is still a main window of the process, else the largest one. `None`
/// when the process shows no main window.
pub fn game_window(pid: u32, current: isize) -> Option<isize> {
    choose_game_window(&top_windows(), pid, current)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GAME: u32 = 4100;
    const OTHER: u32 = 900;

    fn window(hwnd: isize, pid: u32, area: u64) -> WindowInfo {
        WindowInfo {
            hwnd,
            pid,
            visible: true,
            tool: false,
            area,
        }
    }

    #[test]
    fn process_with_one_window_keeps_it() {
        let list = [
            window(0x10, OTHER, 4_000_000),
            window(0x20, GAME, 2_073_600),
        ];
        assert_eq!(choose_game_window(&list, GAME, 0x20), Some(0x20));
    }

    #[test]
    fn new_window_after_the_start_replaces_the_stale_handle() {
        // The game destroyed 0x20 and made 0x30 for exclusive fullscreen.
        let list = [
            window(0x10, OTHER, 4_000_000),
            window(0x30, GAME, 2_073_600),
        ];
        assert_eq!(choose_game_window(&list, GAME, 0x20), Some(0x30));
        // The old window still exists but is hidden: the visible new one wins.
        let hidden = WindowInfo {
            visible: false,
            ..window(0x20, GAME, 2_073_600)
        };
        let list = [hidden, window(0x30, GAME, 2_073_600)];
        assert_eq!(choose_game_window(&list, GAME, 0x20), Some(0x30));
    }

    #[test]
    fn tool_window_is_never_the_main_window() {
        let tool = WindowInfo {
            tool: true,
            ..window(0x40, GAME, 8_294_400)
        };
        let list = [
            tool,
            window(0x50, GAME, 2_073_600),
            window(0x60, GAME, 480_000),
        ];
        assert_eq!(choose_game_window(&list, GAME, 0x20), Some(0x50));
        // The current handle as a tool window does not stay either.
        assert_eq!(choose_game_window(&list, GAME, 0x40), Some(0x50));
    }

    #[test]
    fn current_main_window_stays_next_to_a_larger_one() {
        let list = [window(0x70, GAME, 8_294_400), window(0x20, GAME, 2_073_600)];
        assert_eq!(choose_game_window(&list, GAME, 0x20), Some(0x20));
    }

    #[test]
    fn process_with_no_main_window_gives_none() {
        let empty = WindowInfo {
            area: 0,
            ..window(0x80, GAME, 0)
        };
        let hidden = WindowInfo {
            visible: false,
            ..window(0x90, GAME, 2_073_600)
        };
        let list = [window(0x10, OTHER, 4_000_000), empty, hidden];
        assert_eq!(choose_game_window(&list, GAME, 0x20), None);
        assert_eq!(choose_game_window(&[], GAME, 0x20), None);
    }

    #[test]
    fn largest_window_wins_and_a_tie_takes_the_first() {
        let list = [
            window(0xa0, GAME, 1_000),
            window(0xb0, GAME, 2_000),
            window(0xc0, GAME, 2_000),
        ];
        assert_eq!(choose_game_window(&list, GAME, 0x20), Some(0xb0));
    }
}
