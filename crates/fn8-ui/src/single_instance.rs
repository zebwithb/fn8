//! Single-instance guard for `fn8-ui.exe` only.
//!
//! Ensures at most one UI window process runs for the current Windows user
//! without touching the recorder process (`fn8.exe`).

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
