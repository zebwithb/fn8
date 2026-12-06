//! Below-normal priority for the threads of the speech model (`design/v2/spec.md` section
//! 18.10 rule 8). ONNX Runtime makes its worker threads when a session opens, and a new thread
//! does not take the priority of the thread that made it. So the engine lowers the threads
//! that appeared during the load, and the job thread lowers itself while it runs.

use std::collections::HashSet;

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, GetCurrentThread, GetThreadPriority, OpenThread, SetThreadPriority,
    THREAD_PRIORITY, THREAD_PRIORITY_BELOW_NORMAL, THREAD_SET_LIMITED_INFORMATION,
};

/// The IDs of the threads of this process.
pub(crate) fn snapshot() -> HashSet<u32> {
    let mut ids = HashSet::new();
    // SAFETY: a thread snapshot of the system; the handle is closed below. `entry` has its
    // size set as Thread32First needs.
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) else {
            return ids;
        };
        let pid = GetCurrentProcessId();
        let mut entry = THREADENTRY32 {
            dwSize: size_of::<THREADENTRY32>() as u32,
            ..Default::default()
        };
        let mut more = Thread32First(snap, &mut entry).is_ok();
        while more {
            if entry.th32OwnerProcessID == pid {
                ids.insert(entry.th32ThreadID);
            }
            more = Thread32Next(snap, &mut entry).is_ok();
        }
        let _ = CloseHandle(snap);
    }
    ids
}

/// Gives each thread of this process that is not in `before` the below-normal priority.
/// Returns the IDs of those threads.
pub(crate) fn lower_new(before: &HashSet<u32>) -> Vec<u32> {
    let new: Vec<u32> = snapshot().difference(before).copied().collect();
    for &id in &new {
        // SAFETY: `OpenThread` gives a handle that is closed below, or an error for a thread
        // that ended.
        unsafe {
            if let Ok(thread) = OpenThread(THREAD_SET_LIMITED_INFORMATION, false, id) {
                if let Err(err) = SetThreadPriority(thread, THREAD_PRIORITY_BELOW_NORMAL) {
                    tracing::warn!("cannot lower the priority of thread {id}: {err}");
                }
                let _ = CloseHandle(thread);
            }
        }
    }
    new
}

/// The priority of the thread `id`, or `None` when it cannot be read.
#[cfg(test)]
pub(crate) fn priority(id: u32) -> Option<i32> {
    // SAFETY: the handle is closed below.
    unsafe {
        let access = windows::Win32::System::Threading::THREAD_QUERY_LIMITED_INFORMATION;
        let thread = OpenThread(access, false, id).ok()?;
        let value = GetThreadPriority(thread);
        let _ = CloseHandle(thread);
        Some(value)
    }
}

/// Sets the calling thread to below-normal priority until the guard drops.
pub(crate) struct BelowNormal {
    thread: HANDLE,
    before: i32,
}

impl BelowNormal {
    pub(crate) fn new() -> Self {
        // SAFETY: the pseudo handle of the calling thread needs no close.
        unsafe {
            let thread = GetCurrentThread();
            let before = GetThreadPriority(thread);
            if let Err(err) = SetThreadPriority(thread, THREAD_PRIORITY_BELOW_NORMAL) {
                tracing::warn!("cannot lower the priority of the subtitles job: {err}");
            }
            BelowNormal { thread, before }
        }
    }
}

impl Drop for BelowNormal {
    fn drop(&mut self) {
        // SAFETY: the guard lives on the thread that made it (it is not Send), so the pseudo
        // handle names that thread.
        unsafe {
            let _ = SetThreadPriority(self.thread, THREAD_PRIORITY(self.before));
        }
    }
}
