//! Small Windows helpers: the one-copy lock, the WinRT apartment, CPU time, memory use,
//! local time and Ctrl+C.

use std::sync::{Once, OnceLock};
use std::time::Duration;

use anyhow::Context;
use crossbeam_channel::Sender;
use fn8_library::LocalStamp;
use windows::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, FILETIME, GetLastError, HANDLE,
};
use windows::Win32::System::Com::CoIncrementMTAUsage;
use windows::Win32::System::Console::{
    CTRL_BREAK_EVENT, CTRL_C_EVENT, CTRL_CLOSE_EVENT, SetConsoleCtrlHandler,
};
use windows::Win32::System::ProcessStatus::{
    EmptyWorkingSet, GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::{
    CreateMutexW, GetCurrentProcess, GetProcessTimes, OpenProcess, PROCESS_SYNCHRONIZE,
    WaitForSingleObject,
};
use windows::core::{BOOL, PCWSTR};

/// The one-copy lock of fn8: a named mutex in the Windows session of the user. Only one
/// recorder runs for each key (the pipe name). The lock ends when the value is dropped or
/// the process ends.
pub struct InstanceLock(HANDLE);

impl InstanceLock {
    /// Takes the lock for `key`. `Ok(None)`: another fn8 holds it.
    pub fn acquire(key: &str) -> anyhow::Result<Option<InstanceLock>> {
        let name: Vec<u16> = format!("Local\\fn8-recorder-{key}")
            .encode_utf16()
            .chain(Some(0))
            .collect();
        // SAFETY: `name` is a NUL-terminated UTF-16 string that lives for the whole call.
        let handle = unsafe { CreateMutexW(None, false, PCWSTR(name.as_ptr())) }
            .context("cannot create the one-copy lock")?;
        // SAFETY: reads the last error of this thread, set by `CreateMutexW` just before.
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            // SAFETY: `handle` came from `CreateMutexW` and is closed once, here.
            let _ = unsafe { CloseHandle(handle) };
            return Ok(None);
        }
        Ok(Some(InstanceLock(handle)))
    }
}

impl Drop for InstanceLock {
    fn drop(&mut self) {
        // SAFETY: `self.0` came from `CreateMutexW` and is closed once, here.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Working set and peak working set of this process in bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MemoryUse {
    /// Current working set.
    pub working_set: u64,
    /// Largest working set since the start.
    pub peak_working_set: u64,
}

/// The memory use of this process. Zero values if the query fails.
pub fn memory_use() -> MemoryUse {
    let mut counters = PROCESS_MEMORY_COUNTERS {
        cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        ..Default::default()
    };
    // SAFETY: the pseudo handle of this process is always valid; `counters` is a valid out
    // buffer of the size given in `cb`.
    let ok = unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, counters.cb) };
    if ok.is_err() {
        return MemoryUse::default();
    }
    MemoryUse {
        working_set: counters.WorkingSetSize as u64,
        peak_working_set: counters.PeakWorkingSetSize as u64,
    }
}

/// Removes all pages from the working set of this process. Startup touches many pages that
/// the running buffer never uses again (driver, NVENC and FFmpeg setup code). Windows moves
/// them to the standby list; pages that the buffer still uses come back on their next use
/// as soft faults, without a disk read. Call it once, after the buffer runs.
pub fn trim_working_set() {
    // SAFETY: the pseudo handle of this process is always valid.
    if let Err(e) = unsafe { EmptyWorkingSet(GetCurrentProcess()) } {
        tracing::debug!("EmptyWorkingSet: {e}");
    }
}

/// The local wall-clock time for a clip file name.
pub fn local_stamp() -> LocalStamp {
    // SAFETY: plain query without arguments.
    let t = unsafe { GetLocalTime() };
    LocalStamp {
        year: t.wYear,
        month: t.wMonth as u8,
        day: t.wDay as u8,
        hour: t.wHour as u8,
        minute: t.wMinute as u8,
        second: t.wSecond as u8,
    }
}

/// Keeps the WinRT multithreaded apartment (MTA) alive until the process ends. Capture runs on
/// threads that end when a buffer stops (game switch, window fallback, tray toggle). When the
/// last thread of the apartment ends, Windows tears it down, and the WinRT factories that the
/// `windows` crate caches in statics become invalid: the next capture start crashes. Call it
/// once at the start; later calls do nothing.
pub fn keep_mta_alive() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        // SAFETY: plain call. The cookie is never released, so the apartment lives until the
        // process ends.
        if let Err(e) = unsafe { CoIncrementMTAUsage() } {
            tracing::warn!("CoIncrementMTAUsage: {e}");
        }
    });
}

/// The CPU time (user and kernel) of this process since its start.
pub fn cpu_time() -> Duration {
    let mut creation = FILETIME::default();
    let mut exit = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    // SAFETY: the pseudo handle of this process is always valid; the four out pointers point
    // to local `FILETIME` values.
    let ok = unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &mut creation,
            &mut exit,
            &mut kernel,
            &mut user,
        )
    };
    if ok.is_err() {
        return Duration::ZERO;
    }
    let ticks = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
    Duration::from_nanos((ticks(kernel) + ticks(user)).saturating_mul(100))
}

static CTRL_C: OnceLock<Sender<()>> = OnceLock::new();

unsafe extern "system" fn on_console_ctrl(kind: u32) -> BOOL {
    if kind == CTRL_C_EVENT || kind == CTRL_BREAK_EVENT || kind == CTRL_CLOSE_EVENT {
        if let Some(tx) = CTRL_C.get() {
            let _ = tx.try_send(());
        }
        if kind == CTRL_CLOSE_EVENT {
            // Windows ends the process when this handler returns. Give the main thread time
            // to stop capture and finish a running save.
            std::thread::sleep(Duration::from_secs(4));
        }
        return BOOL::from(true);
    }
    BOOL::from(false)
}

/// Sends `()` on `tx` for Ctrl+C, Ctrl+Break and a closed console window, instead of the
/// default action (end the process). Call it once.
pub fn route_ctrl_c(tx: Sender<()>) -> anyhow::Result<()> {
    anyhow::ensure!(CTRL_C.set(tx).is_ok(), "the Ctrl+C handler is already set");
    // SAFETY: `on_console_ctrl` is a valid handler for the life of the process.
    unsafe { SetConsoleCtrlHandler(Some(on_console_ctrl), true) }?;
    Ok(())
}

/// Waits until process `pid` ended, at most `limit`. A process that is gone, or that fn8
/// cannot open, does not wait.
pub fn wait_for_exit(pid: u32, limit: Duration) {
    // SAFETY: opens the process for waiting only; the handle is closed below.
    let Ok(process) = (unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) }) else {
        return;
    };
    let ms = u32::try_from(limit.as_millis()).unwrap_or(u32::MAX - 1);
    // SAFETY: `process` is a valid handle with `SYNCHRONIZE` for the wait.
    let _ = unsafe { WaitForSingleObject(process, ms) };
    // SAFETY: `process` came from `OpenProcess` and is closed once, here.
    let _ = unsafe { CloseHandle(process) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_time_grows_with_work() {
        let before = cpu_time();
        let mut x = 1u64;
        let start = std::time::Instant::now();
        while start.elapsed() < Duration::from_millis(50) {
            x = x.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        }
        std::hint::black_box(x);
        assert!(cpu_time() > before);
    }

    #[test]
    fn instance_lock_admits_one_holder_per_key() {
        let key = format!("unit-test-{}", std::process::id());
        let first = InstanceLock::acquire(&key).unwrap();
        assert!(first.is_some());
        assert!(InstanceLock::acquire(&key).unwrap().is_none());
        assert!(
            InstanceLock::acquire(&format!("{key}-other"))
                .unwrap()
                .is_some()
        );
        drop(first);
        assert!(InstanceLock::acquire(&key).unwrap().is_some());
    }
}
