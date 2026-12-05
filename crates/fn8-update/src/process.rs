//! The programs that run from a folder, the wait for their end, and the hidden start of a
//! program. The updater never ends a process by force.

use std::ffi::OsStr;
use std::io;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    CREATE_NO_WINDOW, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows::core::PWSTR;

/// Wait between two looks at the process list.
const POLL: Duration = Duration::from_millis(50);

/// One running process.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Running {
    /// The process ID.
    pub pid: u32,
    /// The full path of its program.
    pub exe: PathBuf,
}

/// The processes whose program file is inside `dir` (this process excluded).
pub fn running_in(dir: &Path) -> io::Result<Vec<Running>> {
    let prefix = folder_prefix(dir);
    let own = std::process::id();
    let mut found = Vec::new();
    // SAFETY: a snapshot of the process list; the handle is closed by `Snapshot`.
    let snapshot = Snapshot(unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }?);
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    // SAFETY: `entry` has its `dwSize` set and lives for the call.
    let mut more = unsafe { Process32FirstW(snapshot.0, &mut entry) }.is_ok();
    while more {
        let pid = entry.th32ProcessID;
        if pid != own
            && let Some(exe) = image_path(pid)
            && exe.to_string_lossy().to_lowercase().starts_with(&prefix)
        {
            found.push(Running { pid, exe });
        }
        // SAFETY: as for `Process32FirstW`.
        more = unsafe { Process32NextW(snapshot.0, &mut entry) }.is_ok();
    }
    Ok(found)
}

/// Waits until no program of `dir` runs, at most until `deadline`. Returns the programs
/// that still run at the deadline (empty: all ended).
pub fn wait_until_none_in(dir: &Path, deadline: Instant) -> io::Result<Vec<Running>> {
    loop {
        let running = running_in(dir)?;
        if running.is_empty() || Instant::now() >= deadline {
            return Ok(running);
        }
        std::thread::sleep(POLL.min(deadline.saturating_duration_since(Instant::now())));
    }
}

/// Starts `exe` with `args` and `cwd` as its folder: no console window, no standard
/// input or output. The started program runs on after this process ends.
pub fn start_hidden<I, S>(exe: &Path, args: I, cwd: &Path) -> io::Result<Child>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    Command::new(exe)
        .args(args)
        .current_dir(cwd)
        .creation_flags(CREATE_NO_WINDOW.0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
}

/// `dir` as a lowercase path that ends with `\`, for a prefix test on program paths.
fn folder_prefix(dir: &Path) -> String {
    let absolute = std::path::absolute(dir).unwrap_or_else(|_| dir.to_owned());
    let mut text = absolute.to_string_lossy().to_lowercase();
    if !text.ends_with('\\') {
        text.push('\\');
    }
    text
}

/// The full program path of process `pid`, or `None` when it cannot be read (the process
/// ended, or it belongs to another user or the system).
fn image_path(pid: u32) -> Option<PathBuf> {
    // SAFETY: opens a query-only handle; it is closed by `Snapshot` (a handle owner).
    let process =
        Snapshot(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?);
    let mut buffer = [0u16; 1024];
    let mut len = buffer.len() as u32;
    // SAFETY: `buffer` holds `len` UTF-16 units and lives for the call.
    unsafe {
        QueryFullProcessImageNameW(
            process.0,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut len,
        )
    }
    .ok()?;
    Some(PathBuf::from(String::from_utf16_lossy(
        &buffer[..len as usize],
    )))
}

/// Closes a Windows handle when dropped.
struct Snapshot(HANDLE);

impl Drop for Snapshot {
    fn drop(&mut self) {
        // SAFETY: the handle came from a Windows call that returned it open, and is closed
        // once, here.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_of_the_folder_is_found_until_it_ends() {
        let dir = tempfile::tempdir().unwrap();
        // A copy of a Windows console program that waits about 2 s and shows nothing.
        let ping = dir.path().join("wait.exe");
        let system = std::env::var_os("SystemRoot")
            .map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
        std::fs::copy(system.join("System32").join("PING.EXE"), &ping).unwrap();
        assert_eq!(running_in(dir.path()).unwrap(), []);

        let mut child = start_hidden(
            &ping,
            ["-n", "3", "127.0.0.1"],
            dir.path().parent().unwrap(),
        )
        .unwrap();
        let running = running_in(dir.path()).unwrap();
        assert_eq!(running.len(), 1, "{running:?}");
        assert_eq!(running[0].pid, child.id());
        // Another folder with the same name start does not count.
        assert_eq!(running_in(&dir.path().with_extension("x")).unwrap(), []);

        let left =
            wait_until_none_in(dir.path(), Instant::now() + Duration::from_secs(10)).unwrap();
        assert_eq!(left, []);
        // A closing program can leave the list a moment before Windows reports its end (seen
        // on a slow CI machine), so wait for that end, with a limit.
        let limit = Instant::now() + Duration::from_secs(5);
        while child.try_wait().unwrap().is_none() {
            assert!(Instant::now() < limit, "the program did not end");
            std::thread::sleep(POLL);
        }
    }

    #[test]
    fn the_wait_returns_the_programs_that_run_at_the_deadline() {
        let dir = tempfile::tempdir().unwrap();
        let ping = dir.path().join("wait.exe");
        let system = std::env::var_os("SystemRoot")
            .map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
        std::fs::copy(system.join("System32").join("PING.EXE"), &ping).unwrap();
        let mut child = start_hidden(
            &ping,
            ["-n", "4", "127.0.0.1"],
            dir.path().parent().unwrap(),
        )
        .unwrap();
        let started = Instant::now();
        let left = wait_until_none_in(dir.path(), started + Duration::from_millis(300)).unwrap();
        assert_eq!(left.len(), 1);
        assert!(started.elapsed() < Duration::from_secs(2));
        let _ = child.wait();
    }
}
