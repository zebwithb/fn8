//! Process discovery: the process table and the root of each app tree that fn8 captures on
//! its own (Discord for voice chat, the music apps of [`crate::apps`]).
//!
//! Discord spawns a tree of Electron helper processes that all share the same
//! executable name (`Discord.exe`, `DiscordPTB.exe`, or `DiscordCanary.exe`), and browsers
//! and music players do the same. WASAPI process loopback with `include_tree = true`
//! captures an entire tree from its root process, so this module finds each root process
//! (a matching process whose parent has a different executable name or is no longer running).

use std::collections::HashMap;
use std::mem::size_of;

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};

/// Executable names of Discord desktop clients captured for voice chat.
pub const DISCORD_EXES: &[&str] = &["Discord.exe", "DiscordPTB.exe", "DiscordCanary.exe"];

/// Process table entry used by [`find_discord_roots`] and [`find_app_roots`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessInfo {
    /// Windows process ID.
    pub pid: u32,
    /// Parent process ID.
    pub parent_pid: u32,
    /// Executable file name (for example `"Discord.exe"`).
    pub exe: String,
}

/// Root process of one running app tree (a Discord client, a music app or a browser).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppRoot {
    /// Windows process ID of the root process.
    pub pid: u32,
    /// Executable file name as reported by Windows (for example `"Discord.exe"`).
    pub exe: String,
}

/// Returns `true` when `exe` is a supported Discord desktop executable name
/// (ASCII case-insensitive).
pub fn is_discord_exe(exe: &str) -> bool {
    DISCORD_EXES
        .iter()
        .any(|target| exe.eq_ignore_ascii_case(target))
}

/// Finds the root process of each running `Discord.exe`, `DiscordPTB.exe`, and
/// `DiscordCanary.exe` tree in `processes` (see [`find_app_roots`]).
pub fn find_discord_roots(processes: &[ProcessInfo]) -> Vec<AppRoot> {
    find_app_roots(processes, is_discord_exe)
}

/// Finds the root process of each tree of processes whose executable name `is_member`
/// accepts.
///
/// A matching process is a root when its parent PID is absent from `processes`,
/// equals its own PID, or belongs to a process whose executable name differs
/// (ASCII case-insensitively). Results are sorted by `pid`.
pub fn find_app_roots(processes: &[ProcessInfo], is_member: impl Fn(&str) -> bool) -> Vec<AppRoot> {
    let exe_by_pid: HashMap<u32, &str> = processes
        .iter()
        .filter(|p| p.pid != 0)
        .map(|p| (p.pid, p.exe.as_str()))
        .collect();

    let mut roots: Vec<AppRoot> = processes
        .iter()
        .filter(|p| p.pid != 0 && is_member(&p.exe))
        .filter(|p| {
            if p.parent_pid == p.pid {
                return true;
            }
            match exe_by_pid.get(&p.parent_pid) {
                Some(parent_exe) => !parent_exe.eq_ignore_ascii_case(&p.exe),
                None => true,
            }
        })
        .map(|p| AppRoot {
            pid: p.pid,
            exe: p.exe.clone(),
        })
        .collect();

    roots.sort_by_key(|r| r.pid);
    roots.dedup_by_key(|r| r.pid);
    roots
}

struct SnapshotHandle(HANDLE);

impl Drop for SnapshotHandle {
    fn drop(&mut self) {
        // SAFETY: `self.0` was returned by `CreateToolhelp32Snapshot` and is owned uniquely by `Self`.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

fn wide_cstr_to_string(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

/// Enumerates currently running Windows processes via `CreateToolhelp32Snapshot`.
///
/// Read-only metadata snapshot; opens no individual process handles and performs no injection.
pub fn list_running_processes() -> Result<Vec<ProcessInfo>, windows::core::Error> {
    // SAFETY: `CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)` takes a read-only process snapshot.
    let handle = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)? };
    let _guard = SnapshotHandle(handle);

    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };

    let mut processes = Vec::new();
    // SAFETY: `handle` is a valid ToolHelp snapshot handle and `entry.dwSize` is initialized.
    if unsafe { Process32FirstW(handle, &mut entry) }.is_ok() {
        loop {
            processes.push(ProcessInfo {
                pid: entry.th32ProcessID,
                parent_pid: entry.th32ParentProcessID,
                exe: wide_cstr_to_string(&entry.szExeFile),
            });
            // SAFETY: `handle` remains valid and `entry.dwSize` is still initialized.
            if unsafe { Process32NextW(handle, &mut entry) }.is_err() {
                break;
            }
        }
    }

    Ok(processes)
}

/// Enumerates running Windows processes and returns the root process of each
/// active Discord desktop client tree.
pub fn find_running_discord_roots() -> Result<Vec<AppRoot>, windows::core::Error> {
    let processes = list_running_processes()?;
    Ok(find_discord_roots(&processes))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proc_info(pid: u32, parent_pid: u32, exe: &str) -> ProcessInfo {
        ProcessInfo {
            pid,
            parent_pid,
            exe: exe.to_owned(),
        }
    }

    #[test]
    fn finds_discord_and_ptb_together_ignoring_children() {
        let processes = vec![
            proc_info(100, 4, "explorer.exe"),
            // Discord.exe tree (orphaned root whose Update.exe parent exited, plus children and grandchild).
            proc_info(200, 9999, "Discord.exe"),
            proc_info(201, 200, "Discord.exe"),
            proc_info(202, 200, "Discord.exe"),
            proc_info(203, 201, "Discord.exe"),
            // DiscordPTB.exe tree started under explorer.exe.
            proc_info(300, 100, "DiscordPTB.exe"),
            proc_info(301, 300, "DiscordPTB.exe"),
            proc_info(302, 301, "DiscordPTB.exe"),
            // DiscordCanary.exe tree.
            proc_info(400, 100, "DiscordCanary.exe"),
            proc_info(401, 400, "DiscordCanary.exe"),
            // Unrelated app.
            proc_info(500, 100, "overwatch.exe"),
        ];

        let roots = find_discord_roots(&processes);
        assert_eq!(
            roots,
            vec![
                AppRoot {
                    pid: 200,
                    exe: "Discord.exe".to_owned(),
                },
                AppRoot {
                    pid: 300,
                    exe: "DiscordPTB.exe".to_owned(),
                },
                AppRoot {
                    pid: 400,
                    exe: "DiscordCanary.exe".to_owned(),
                },
            ]
        );
    }

    #[test]
    fn finds_lowercase_discord_in_another_tree_as_separate_root() {
        let processes = vec![
            proc_info(100, 4, "explorer.exe"),
            proc_info(200, 100, "Discord.exe"),
            proc_info(201, 200, "discord.exe"),
            // Another process named `discord.exe` under a completely different parent tree.
            proc_info(500, 100, "pwsh.exe"),
            proc_info(600, 500, "discord.exe"),
            proc_info(601, 600, "DISCORD.EXE"),
        ];

        let roots = find_discord_roots(&processes);
        assert_eq!(
            roots,
            vec![
                AppRoot {
                    pid: 200,
                    exe: "Discord.exe".to_owned(),
                },
                AppRoot {
                    pid: 600,
                    exe: "discord.exe".to_owned(),
                },
            ]
        );
    }

    #[test]
    fn returns_empty_when_no_discord_runs() {
        let processes = vec![
            proc_info(0, 0, "[System Process]"),
            proc_info(4, 0, "System"),
            proc_info(100, 4, "explorer.exe"),
            proc_info(200, 100, "DiscordHelper.exe"),
            proc_info(300, 100, "Update.exe"),
        ];

        assert!(find_discord_roots(&processes).is_empty());
        assert!(find_discord_roots(&[]).is_empty());
    }

    #[test]
    fn child_with_case_variant_parent_name_is_not_treated_as_root() {
        let processes = vec![
            proc_info(10, 1, "explorer.exe"),
            proc_info(20, 10, "DiscordPTB.exe"),
            proc_info(21, 20, "discordptb.exe"),
        ];

        let roots = find_discord_roots(&processes);
        assert_eq!(
            roots,
            vec![AppRoot {
                pid: 20,
                exe: "DiscordPTB.exe".to_owned(),
            }]
        );
    }
}
