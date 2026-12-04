//! The bench window: a popup that covers the primary monitor, or a hidden tool window.

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::{
    HPOWERNOTIFY, POWERBROADCAST_SETTING, RegisterPowerSettingNotification,
    UnregisterPowerSettingNotification,
};
use windows::Win32::System::RemoteDesktop::{
    NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification, WTSUnRegisterSessionNotification,
};
use windows::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE;
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DEVICE_NOTIFY_WINDOW_HANDLE, DefWindowProcW,
    DestroyWindow, DispatchMessageW, IDC_ARROW, LoadCursorW, MSG, PBT_POWERSETTINGCHANGE,
    PM_REMOVE, PeekMessageW, RegisterClassExW, SW_SHOW, SW_SHOWNOACTIVATE, ShowWindow, WM_CLOSE,
    WM_POWERBROADCAST, WM_WTSSESSION_CHANGE, WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP, WTS_SESSION_LOCK,
};
use windows::core::w;

use super::guard::request_stop;
use super::{BenchError, Context};
use crate::report::InterruptReason;

/// Where the window goes.
#[derive(Clone, Copy, Debug)]
pub enum Placement {
    /// Topmost, over the whole primary monitor. It watches session lock and display off.
    Cover(RECT),
    /// 256 x 256 at (-32000, -32000), never activated (`--smoke-hidden`).
    Hidden,
}

/// The bench window. Drop unregisters the notifications and destroys the window.
pub struct Window {
    hwnd: HWND,
    power: Option<HPOWERNOTIFY>,
    session: bool,
}

/// The primary monitor in physical pixels (the process is per-monitor DPI aware).
pub fn primary_monitor_rect() -> Result<RECT, BenchError> {
    // SAFETY: plain monitor queries; `info` has cbSize set.
    unsafe {
        let monitor = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return Err(BenchError::Unsupported(
                "GetMonitorInfoW failed for the primary monitor".into(),
            ));
        }
        Ok(info.rcMonitor)
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_WTSSESSION_CHANGE => {
            if wparam.0 as u32 == WTS_SESSION_LOCK {
                request_stop(InterruptReason::SessionLocked);
            }
            LRESULT(0)
        }
        WM_POWERBROADCAST if wparam.0 as u32 == PBT_POWERSETTINGCHANGE && lparam.0 != 0 => {
            // SAFETY: for PBT_POWERSETTINGCHANGE, lParam points to a POWERBROADCAST_SETTING.
            let setting = unsafe { &*(lparam.0 as *const POWERBROADCAST_SETTING) };
            // Display state: 0 off, 1 on, 2 dimmed.
            if setting.PowerSetting == GUID_CONSOLE_DISPLAY_STATE
                && setting.DataLength >= 1
                && setting.Data[0] == 0
            {
                request_stop(InterruptReason::DisplayOff);
            }
            LRESULT(1)
        }
        WM_CLOSE => {
            request_stop(InterruptReason::WindowClosed);
            LRESULT(0)
        }
        // SAFETY: default handling of a message for our own window.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

impl Window {
    /// Creates and shows the window.
    pub fn create(placement: Placement) -> Result<Window, BenchError> {
        // SAFETY: every call gets valid arguments; the class name and title are static
        // strings; the window procedure lives for the whole process.
        unsafe {
            let instance = GetModuleHandleW(None).ctx("GetModuleHandleW")?;
            let class = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(window_proc),
                hInstance: instance.into(),
                hCursor: LoadCursorW(None, IDC_ARROW).ctx("LoadCursorW")?,
                lpszClassName: w!("fn8-bench"),
                ..Default::default()
            };
            // A second registration fails harmlessly; CreateWindowExW reports a real problem.
            RegisterClassExW(&class);

            let (ex_style, rect) = match placement {
                Placement::Cover(rect) => (WS_EX_TOPMOST | WS_EX_TOOLWINDOW, rect),
                Placement::Hidden => (
                    WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                    RECT {
                        left: -32000,
                        top: -32000,
                        right: -32000 + 256,
                        bottom: -32000 + 256,
                    },
                ),
            };
            let hwnd = CreateWindowExW(
                ex_style,
                w!("fn8-bench"),
                w!("fn8-bench"),
                WS_POPUP,
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                None,
                None,
                Some(instance.into()),
                None,
            )
            .ctx("CreateWindowExW")?;
            let mut window = Window {
                hwnd,
                power: None,
                session: false,
            };
            if let Placement::Cover(_) = placement {
                window.session =
                    WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION).is_ok();
                window.power = RegisterPowerSettingNotification(
                    hwnd.into(),
                    &GUID_CONSOLE_DISPLAY_STATE,
                    DEVICE_NOTIFY_WINDOW_HANDLE,
                )
                .ok();
                if !window.session || window.power.is_none() {
                    return Err(BenchError::Unsupported(
                        "cannot watch session lock and display off".into(),
                    ));
                }
                let _ = ShowWindow(hwnd, SW_SHOW);
            } else {
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            }
            pump();
            Ok(window)
        }
    }

    /// The window handle.
    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: the handles belong to this window and are released once.
        unsafe {
            if let Some(power) = self.power.take() {
                let _ = UnregisterPowerSettingNotification(power);
            }
            if self.session {
                let _ = WTSUnRegisterSessionNotification(self.hwnd);
            }
            let _ = DestroyWindow(self.hwnd);
        }
        pump();
    }
}

/// Handles every waiting message of this thread.
pub fn pump() {
    let mut msg = MSG::default();
    // SAFETY: `msg` is a valid MSG; DispatchMessageW gets the message PeekMessageW filled in.
    unsafe {
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&msg);
        }
    }
}
