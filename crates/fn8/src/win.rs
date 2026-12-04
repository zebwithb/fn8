//! Small Windows helpers: process lookup, memory use, local time and Ctrl+C.

use std::sync::OnceLock;
use std::time::Duration;

use crossbeam_channel::Sender;
use fn8_library::LocalStamp;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Console::{
    CTRL_BREAK_EVENT, CTRL_C_EVENT, CTRL_CLOSE_EVENT, SetConsoleCtrlHandler,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::ProcessStatus::{
    EmptyWorkingSet, GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
};
use windows::core::BOOL;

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

/// The ID of a running process whose executable name is `exe` (case-insensitive), or
/// `None`. If several match, the one with the lowest ID is returned, so the result is stable.
pub fn find_process(exe: &str) -> Option<u32> {
    // SAFETY: plain snapshot of the process list; the handle is closed below.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }.ok()?;
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut found: Option<u32> = None;
    // SAFETY: `snapshot` is a valid snapshot handle and `entry` has `dwSize` set.
    let mut more = unsafe { Process32FirstW(snapshot, &mut entry) }.is_ok();
    while more {
        let len = entry
            .szExeFile
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(entry.szExeFile.len());
        let name = String::from_utf16_lossy(&entry.szExeFile[..len]);
        if name.eq_ignore_ascii_case(exe) {
            found = Some(found.map_or(entry.th32ProcessID, |f| f.min(entry.th32ProcessID)));
        }
        // SAFETY: as above.
        more = unsafe { Process32NextW(snapshot, &mut entry) }.is_ok();
    }
    // SAFETY: `snapshot` is a handle that this function opened.
    let _ = unsafe { CloseHandle(snapshot) };
    found
}

/// A handle that tells when one process ends. It asks only for `SYNCHRONIZE` access.
pub struct ProcessWatch {
    handle: HANDLE,
}

// SAFETY: a process handle can be used and closed from any thread.
unsafe impl Send for ProcessWatch {}

impl ProcessWatch {
    /// Opens process `pid`. `None` if it already ended or access is denied.
    pub fn open(pid: u32) -> Option<ProcessWatch> {
        // SAFETY: plain open with the smallest access right; the handle is closed in `Drop`.
        let handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) }.ok()?;
        Some(ProcessWatch { handle })
    }

    /// True after the process ended.
    pub fn has_exited(&self) -> bool {
        // SAFETY: `handle` is a valid process handle with SYNCHRONIZE access; timeout 0.
        let result = unsafe { WaitForSingleObject(self.handle, 0) };
        result == WAIT_OBJECT_0
    }
}

impl Drop for ProcessWatch {
    fn drop(&mut self) {
        // SAFETY: `handle` was opened by `ProcessWatch::open` and is closed once.
        let _ = unsafe { CloseHandle(self.handle) };
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_this_process_by_exe_name() {
        let exe = std::env::current_exe().unwrap();
        let name = exe.file_name().unwrap().to_string_lossy().to_uppercase();
        let pid = find_process(&name).expect("this test process is in the list");
        let watch = ProcessWatch::open(pid).unwrap();
        assert!(!watch.has_exited());
        assert_eq!(find_process("no-such-process-fn8.exe"), None);
    }
}
