//! Low-level Win32 helpers shared by hotkey listening and game detection.

use std::sync::OnceLock;

use fn8_types::Ticks;
use windows::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_INSUFFICIENT_BUFFER, FILETIME, GetLastError, HANDLE,
    STILL_ACTIVE,
};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::Threading::{
    CreateEventW, GetExitCodeProcess, GetProcessTimes, OpenProcess, PROCESS_NAME_FORMAT,
    PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW, SetEvent,
};
use windows::core::PWSTR;

/// RAII wrapper around a Win32 `HANDLE` that closes it on drop.
pub(crate) struct OwnedHandle(HANDLE);

impl OwnedHandle {
    /// Takes ownership of a valid Win32 handle.
    pub(crate) fn new(handle: HANDLE) -> Self {
        Self(handle)
    }

    /// Returns the raw Win32 handle.
    pub(crate) fn raw(&self) -> HANDLE {
        self.0
    }
}

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() && !self.0.0.is_null() {
            // SAFETY: `self.0` is an owned, valid Win32 handle that has not been closed yet.
            let _ = unsafe { CloseHandle(self.0) };
        }
    }
}

/// Thread-safe manual-reset Win32 event handle used to wake a worker thread on shutdown.
pub(crate) struct EventHandle(HANDLE);

// SAFETY: Win32 kernel event handles may be waited on and signaled from any thread.
unsafe impl Send for EventHandle {}
// SAFETY: Win32 kernel event handles may be waited on and signaled concurrently across threads.
unsafe impl Sync for EventHandle {}

impl EventHandle {
    /// Creates an unnamed, initially unsignaled manual-reset Win32 event.
    pub(crate) fn new_manual_reset() -> windows::core::Result<Self> {
        // SAFETY: Passing `None` for security attributes and name creates a standard
        // unnamed manual-reset event object owned by this process.
        let handle = unsafe { CreateEventW(None, true, false, None)? };
        Ok(Self(handle))
    }

    /// Returns the raw Win32 event handle.
    pub(crate) fn raw(&self) -> HANDLE {
        self.0
    }

    /// Signals the event, waking any thread waiting on it.
    pub(crate) fn signal(&self) {
        // SAFETY: `self.0` is a valid event handle owned by `EventHandle` until drop.
        let _ = unsafe { SetEvent(self.0) };
    }
}

impl Drop for EventHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() && !self.0.0.is_null() {
            // SAFETY: `self.0` is an owned event handle that has not been closed yet.
            let _ = unsafe { CloseHandle(self.0) };
        }
    }
}

/// Converts a raw `QueryPerformanceCounter` reading and `QueryPerformanceFrequency`
/// value into [`Ticks`] (100 ns units).
pub fn qpc_to_ticks(counter: i64, frequency: i64) -> Ticks {
    if frequency <= 0 {
        return Ticks::ZERO;
    }
    if frequency == Ticks::PER_SECOND {
        return Ticks(counter);
    }
    let ticks = (i128::from(counter) * i128::from(Ticks::PER_SECOND)) / i128::from(frequency);
    Ticks(ticks as i64)
}

/// Reads the current QueryPerformanceCounter timestamp in 100 ns [`Ticks`].
pub fn qpc_now() -> Ticks {
    static QPF: OnceLock<i64> = OnceLock::new();
    let freq = *QPF.get_or_init(|| {
        let mut f = 0i64;
        // SAFETY: `QueryPerformanceFrequency` writes an `i64` to the provided pointer
        // and never fails on Windows XP and later.
        let _ = unsafe { QueryPerformanceFrequency(&mut f) };
        f
    });

    let mut counter = 0i64;
    // SAFETY: `QueryPerformanceCounter` writes an `i64` to the provided pointer
    // and never fails on Windows XP and later.
    let _ = unsafe { QueryPerformanceCounter(&mut counter) };
    qpc_to_ticks(counter, freq)
}

/// Basic metadata queried for a process using `PROCESS_QUERY_LIMITED_INFORMATION` only.
pub(crate) struct ProcessInfo {
    /// Executable file name (e.g. `cs2.exe`), or empty if Windows denied access.
    pub(crate) exe: String,
    /// Full path of the executable, or empty if Windows denied access.
    pub(crate) path: String,
    /// Process creation time as a 64-bit `FILETIME`, if readable.
    pub(crate) creation_time: Option<u64>,
}

/// Queries the executable path, its file name and the creation time of `pid`.
///
/// Opens the process with `PROCESS_QUERY_LIMITED_INFORMATION` only and closes the handle
/// before returning. Returns `None` if the process no longer exists. Returns `Some` with
/// an empty `exe` and `path` if Windows denied access (for example, a protected process).
pub(crate) fn query_process_info(pid: u32) -> Option<ProcessInfo> {
    // SAFETY: Opening a process with `PROCESS_QUERY_LIMITED_INFORMATION` is read-only
    // and does not inject into or modify the target process.
    let handle = match unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) } {
        Ok(h) => OwnedHandle::new(h),
        Err(err) => {
            if err.code() == ERROR_ACCESS_DENIED.to_hresult() {
                return Some(ProcessInfo {
                    exe: String::new(),
                    path: String::new(),
                    creation_time: None,
                });
            }
            return None;
        }
    };

    let path = query_image_path_from_handle(handle.raw()).unwrap_or_default();
    let exe = extract_exe_name(&path).to_owned();
    let creation_time = query_creation_time_from_handle(handle.raw());
    Some(ProcessInfo {
        exe,
        path,
        creation_time,
    })
}

/// Reads the full executable path (e.g. `C:\Games\cs2.exe`) from an open process handle.
fn query_image_path_from_handle(handle: HANDLE) -> Option<String> {
    let mut cap = 512usize;
    loop {
        let mut buf = vec![0u16; cap];
        let mut len = buf.len() as u32;
        // SAFETY: `handle` is a valid process handle with `PROCESS_QUERY_LIMITED_INFORMATION`,
        // and `buf` has space for `len` UTF-16 code units.
        let res = unsafe {
            QueryFullProcessImageNameW(
                handle,
                PROCESS_NAME_FORMAT(0),
                PWSTR(buf.as_mut_ptr()),
                &mut len,
            )
        };
        match res {
            Ok(()) => {
                return Some(String::from_utf16_lossy(&buf[..len as usize]));
            }
            Err(_) => {
                // SAFETY: `GetLastError` reads the calling thread's last-error code.
                let last_err = unsafe { GetLastError() };
                if last_err == ERROR_INSUFFICIENT_BUFFER && cap < 32_768 {
                    cap *= 2;
                    continue;
                }
                return None;
            }
        }
    }
}

/// Reads the creation `FILETIME` of an open process handle.
fn query_creation_time_from_handle(handle: HANDLE) -> Option<u64> {
    let mut creation = FILETIME::default();
    let mut exit = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    // SAFETY: `handle` is a valid process handle with `PROCESS_QUERY_LIMITED_INFORMATION`
    // and all four output pointers point to valid local `FILETIME` values.
    unsafe { GetProcessTimes(handle, &mut creation, &mut exit, &mut kernel, &mut user).ok()? };
    Some((u64::from(creation.dwHighDateTime) << 32) | u64::from(creation.dwLowDateTime))
}

/// Checks whether a tracked process has exited (or its PID was recycled by a newer process).
///
/// Opens the process with `PROCESS_QUERY_LIMITED_INFORMATION` only and closes the handle
/// immediately.
pub(crate) fn is_process_exited(pid: u32, expected_creation_time: Option<u64>) -> bool {
    // SAFETY: Opening a process with `PROCESS_QUERY_LIMITED_INFORMATION` is read-only.
    let handle = match unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) } {
        Ok(h) => OwnedHandle::new(h),
        Err(err) => {
            // `ERROR_ACCESS_DENIED` means the PID still exists as a protected/elevated process.
            // Any other failure (such as `ERROR_INVALID_PARAMETER`) means the PID is gone.
            return err.code() != ERROR_ACCESS_DENIED.to_hresult();
        }
    };

    let mut exit_code: u32 = 0;
    // SAFETY: `handle` is valid and `exit_code` is a valid mutable `u32`.
    if unsafe { GetExitCodeProcess(handle.raw(), &mut exit_code) }.is_ok()
        && exit_code != STILL_ACTIVE.0 as u32
    {
        return true;
    }

    if let Some(expected) = expected_creation_time
        && let Some(actual) = query_creation_time_from_handle(handle.raw())
        && actual != expected
    {
        return true;
    }

    false
}

/// Extracts the file name component from a Windows path string.
pub(crate) fn extract_exe_name(path: &str) -> &str {
    path.trim().rsplit(['\\', '/']).next().unwrap_or("").trim()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qpc_conversion_preserves_10mhz_and_scales_other_frequencies() {
        assert_eq!(qpc_to_ticks(123_456_789, 10_000_000), Ticks(123_456_789));
        // 24 MHz clock: 24_000_000 counts = 1 s = 10_000_000 ticks.
        assert_eq!(qpc_to_ticks(24_000_000, 24_000_000), Ticks::from_secs(1));
        // Large counter value (would overflow i64 if multiplied before widening to i128).
        let large_counter = i64::MAX / 100;
        let ticks = qpc_to_ticks(large_counter, 20_000_000);
        assert_eq!(ticks, Ticks(large_counter / 2));
        // Non-positive frequency is handled safely.
        assert_eq!(qpc_to_ticks(1000, 0), Ticks::ZERO);
        assert_eq!(qpc_to_ticks(1000, -1), Ticks::ZERO);
    }

    #[test]
    fn qpc_now_is_monotonic_and_positive() {
        let t1 = qpc_now();
        let t2 = qpc_now();
        assert!(t1.0 > 0);
        assert!(t2 >= t1);
    }

    #[test]
    fn extract_exe_name_handles_paths_and_plain_names() {
        assert_eq!(extract_exe_name(r"C:\Games\CS2\cs2.exe"), "cs2.exe");
        assert_eq!(extract_exe_name("C:/Program Files/App/app.exe"), "app.exe");
        assert_eq!(extract_exe_name("valorant.exe"), "valorant.exe");
        assert_eq!(extract_exe_name("  cs2.exe  "), "cs2.exe");
        assert_eq!(extract_exe_name(""), "");
    }

    #[test]
    fn process_exit_check_distinguishes_self_and_missing_pid() {
        let self_pid = std::process::id();
        let info = query_process_info(self_pid).expect("must be able to query own process");
        assert!(!info.exe.is_empty());
        assert!(
            std::path::Path::new(&info.path).is_absolute(),
            "{}",
            info.path
        );
        assert!(info.path.ends_with(&info.exe));
        assert!(info.creation_time.is_some());
        assert!(!is_process_exited(self_pid, info.creation_time));
        // A different creation time simulates PID reuse after exit.
        assert!(is_process_exited(
            self_pid,
            info.creation_time.map(|t| t.wrapping_add(1))
        ));
        // An impossible PID is reported as exited.
        assert!(is_process_exited(u32::MAX - 1, None));
    }
}
