//! Single-instance guard for `fn8-ui.exe` only.
//!
//! Ensures at most one UI window process runs for the current Windows user
//! without touching the recorder process (`fn8.exe`). A second start brings
//! the open window to the front ([`focus_running_window`]) and exits.

/// Default Windows session-local mutex name for the `fn8-ui` process.
pub const UI_INSTANCE_MUTEX: &str = "Local\\fn8-ui-single-instance";

/// RAII handle that holds the single-instance lock for the lifetime of `fn8-ui.exe`.
#[derive(Debug)]
pub struct SingleInstanceGuard {
    #[cfg(windows)]
    handle: windows::Win32::Foundation::HANDLE,
    #[cfg(not(windows))]
    _marker: (),
}

// SAFETY: A Windows mutex HANDLE owned exclusively by `SingleInstanceGuard` is safe to
// transfer between threads; `Drop` closes the handle once.
unsafe impl Send for SingleInstanceGuard {}

impl SingleInstanceGuard {
    /// Attempt to acquire a named single-instance lock.
    ///
    /// Returns `Ok(Some(guard))` when this process is the first instance, or
    /// `Ok(None)` when another instance already owns the lock.
    #[cfg(windows)]
    pub fn acquire(name: &str) -> Result<Option<Self>, std::io::Error> {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError};
        use windows::Win32::System::Threading::CreateMutexW;
        use windows::core::PCWSTR;

        let wide: Vec<u16> = OsStr::new(name)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();

        // SAFETY: `wide` is null-terminated and lives for the duration of `CreateMutexW`.
        let handle = unsafe { CreateMutexW(None, false, PCWSTR(wide.as_ptr())) }
            .map_err(std::io::Error::other)?;

        // SAFETY: `GetLastError` reads the calling thread's last-error code immediately
        // after `CreateMutexW`.
        let last_err = unsafe { GetLastError() };
        if last_err == ERROR_ALREADY_EXISTS {
            // SAFETY: `handle` is a valid handle returned by `CreateMutexW` that we close
            // immediately because another instance already created the mutex.
            let _ = unsafe { CloseHandle(handle) };
            return Ok(None);
        }

        Ok(Some(Self { handle }))
    }

    /// Fallback single-instance acquisition on non-Windows platforms.
    #[cfg(not(windows))]
    pub fn acquire(_name: &str) -> Result<Option<Self>, std::io::Error> {
        Ok(Some(Self { _marker: () }))
    }
}

#[cfg(windows)]
impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        use windows::Win32::Foundation::CloseHandle;
        // SAFETY: `self.handle` was created by `CreateMutexW` in `acquire` and is closed once here.
        let _ = unsafe { CloseHandle(self.handle) };
    }
}

/// Brings the window of the app that already runs to the front ([`crate::window::show`]). It
/// restores the window when it is minimized, and shows it when a close hid it
/// while exports ran or waited (`crate::close_rule`). A second start calls this
/// before it exits. The app is `fn8-ui.exe` or, until the cutover, the GPUI app
/// `fn8-app.exe`: both hold [`UI_INSTANCE_MUTEX`], so a start of one shows the window of the
/// other. Returns `false` when no such window is found.
#[cfg(windows)]
pub fn focus_running_window() -> bool {
    use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        QueryFullProcessImageNameW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextW, GetWindowThreadProcessId,
    };
    use windows::core::{BOOL, PWSTR};

    /// The title of the library window (`tauri.conf.json`, and the window of the GPUI app).
    const TITLE: &str = "fn8";
    /// The programs of the app, besides the program of this process (a test program).
    const APP_PROGRAMS: [&str; 2] = ["fn8-ui.exe", "fn8-app.exe"];

    struct Search {
        own_pid: u32,
        exe_name: String,
        found: Option<HWND>,
    }

    /// The file name of the program of process `pid`.
    fn exe_name(pid: u32) -> Option<String> {
        // SAFETY: a query-only handle, closed below.
        let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
        let mut buffer = [0u16; 1024];
        let mut len = buffer.len() as u32;
        // SAFETY: `buffer` holds `len` UTF-16 units and lives for the call.
        let ok = unsafe {
            QueryFullProcessImageNameW(
                process,
                PROCESS_NAME_WIN32,
                PWSTR(buffer.as_mut_ptr()),
                &mut len,
            )
        };
        // SAFETY: `process` came from `OpenProcess` and is closed once, here.
        let _ = unsafe { CloseHandle(process) };
        ok.ok()?;
        let path = String::from_utf16_lossy(&buffer[..len as usize]);
        path.rsplit('\\').next().map(str::to_owned)
    }

    unsafe extern "system" fn visit(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: `lparam` is the `Search` of `focus_running_window`, which outlives
        // `EnumWindows`, and only this callback uses it during the call.
        let search = unsafe { &mut *(lparam.0 as *mut Search) };
        let mut title = [0u16; 16];
        // SAFETY: `hwnd` comes from `EnumWindows`; `title` is a valid buffer.
        let len = unsafe { GetWindowTextW(hwnd, &mut title) };
        // A hidden window counts too: a close with exports hides the window of the app.
        if String::from_utf16_lossy(&title[..len.max(0) as usize]) != TITLE {
            return BOOL::from(true);
        }
        let mut pid = 0u32;
        // SAFETY: `pid` is a valid out pointer for the call.
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        let same_program = exe_name(pid).is_some_and(|name| {
            name.eq_ignore_ascii_case(&search.exe_name)
                || APP_PROGRAMS
                    .iter()
                    .any(|program| name.eq_ignore_ascii_case(program))
        });
        if pid != search.own_pid && same_program {
            search.found = Some(hwnd);
            return BOOL::from(false);
        }
        BOOL::from(true)
    }

    let Some(exe) = std::env::current_exe().ok().and_then(|exe| {
        exe.file_name()
            .map(|name| name.to_string_lossy().into_owned())
    }) else {
        return false;
    };
    let mut search = Search {
        own_pid: std::process::id(),
        exe_name: exe,
        found: None,
    };
    // SAFETY: `visit` reads `search` only during this call. The error of an early stop is
    // expected and ignored.
    let _ = unsafe { EnumWindows(Some(visit), LPARAM(&raw mut search as isize)) };
    let Some(hwnd) = search.found else {
        return false;
    };
    crate::window::show(hwnd)
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn second_guard_is_refused_until_the_first_drops() {
        let name = format!("Local\\fn8-ui-test-{}", std::process::id());
        let first = SingleInstanceGuard::acquire(&name).unwrap();
        assert!(first.is_some());
        assert!(SingleInstanceGuard::acquire(&name).unwrap().is_none());
        drop(first);
        assert!(SingleInstanceGuard::acquire(&name).unwrap().is_some());
    }
}
