//! The live facts of a PC check. Each call reads only: no window, no registry write, no
//! network, no admin rights, no device or encoder opens. The save key probe registers the key
//! on a thread of its own and releases it at once.

use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, REG_ROUTINE_FLAGS, RRF_RT_REG_DWORD,
    RRF_RT_REG_SZ, RegGetValueW,
};
use windows::core::HSTRING;

use fn8_types::config::{KeyChord, MOD_ALT, MOD_CTRL, MOD_SHIFT, MOD_WIN};

use super::{DiskFacts, Facts, GameFacts, GpuFacts, PowerFacts, RunInput, parse_driver_date};

/// The Xbox Game Bar key of the user.
const GAME_DVR: &str = r"Software\Microsoft\Windows\CurrentVersion\GameDVR";
/// The compatibility flags of programs, under HKCU and HKLM.
const LAYERS: &str = r"Software\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Layers";
/// The display adapter class key: one numbered subkey for each adapter driver.
const DISPLAY_CLASS: &str =
    r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
/// The numbered subkeys of [`DISPLAY_CLASS`] that fn8 reads.
const DISPLAY_SUBKEYS: u32 = 32;

/// Reads every fact of a run.
pub(super) fn gather(input: &RunInput) -> Facts {
    let processes = processes();
    let find = |exe: &str| {
        processes
            .iter()
            .find(|(_, name)| name.eq_ignore_ascii_case(exe))
            .map(|(pid, _)| *pid)
    };
    let status = input.status.as_ref().and_then(Option::as_ref);
    let fn8_elevated = match find("fn8.exe") {
        Some(pid) => elevated(pid),
        None => own_elevation(),
    };
    let game = status.and_then(|status| {
        let name = status.game.clone()?;
        let path = status.game_path.as_deref();
        let exe = path
            .and_then(Path::file_name)
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let pid = (!exe.is_empty()).then(|| find(&exe)).flatten();
        Some(GameFacts {
            name,
            elevated: pid.and_then(elevated),
            exclusive_fullscreen: pid.and_then(exclusive_fullscreen),
            compat_layers: path.and_then(compat_layers),
            exe,
        })
    });
    let save_key_taken = save_key_taken(input.save_key);
    Facts {
        game_bar_background: reg_dword(HKEY_CURRENT_USER, GAME_DVR, "HistoricalCaptureEnabled"),
        obs_replay_buffer: obs_replay_buffer(),
        save_key: input.save_key.label(),
        save_key_taken,
        recorder_runs: input.status.as_ref().map(Option::is_some),
        encoder_line: status.map(|s| s.encoder.clone()).unwrap_or_default(),
        fn8_elevated,
        game,
        gpus: gpus(),
        disk: free_bytes(&input.clip_folder).map(|free_bytes| DiskFacts {
            folder: input.clip_folder.clone(),
            free_bytes,
        }),
        power: power(),
        now_unix_s: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64),
        processes: processes.into_iter().map(|(_, exe)| exe).collect(),
    }
}

/// The running processes: `(process ID, executable name)`.
fn processes() -> Vec<(u32, String)> {
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };

    // SAFETY: a process snapshot has no input pointers. `CloseHandle` below closes it.
    let Ok(snapshot) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        tracing::warn!("PC check: no process list");
        return Vec::new();
    };
    let mut list = Vec::new();
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    // SAFETY: `snapshot` is a valid process snapshot and `entry.dwSize` is set.
    let mut next = unsafe { Process32FirstW(snapshot, &mut entry) };
    while next.is_ok() {
        list.push((entry.th32ProcessID, wide(&entry.szExeFile)));
        // SAFETY: as for `Process32FirstW`.
        next = unsafe { Process32NextW(snapshot, &mut entry) };
    }
    // SAFETY: `snapshot` is a valid handle that this function owns.
    let _ = unsafe { CloseHandle(snapshot) };
    list
}

/// A NUL-terminated UTF-16 buffer as text.
fn wide(text: &[u16]) -> String {
    let len = text.iter().position(|&c| c == 0).unwrap_or(text.len());
    String::from_utf16_lossy(&text[..len])
}

/// `TokenElevation` of the process `pid`. `None` when the process refuses the query.
fn elevated(pid: u32) -> Option<bool> {
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

    // SAFETY: opens a handle with the least access right. `CloseHandle` below closes it.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let result = token_elevation(process);
    // SAFETY: `process` is a valid handle that this function owns.
    let _ = unsafe { CloseHandle(process) };
    result
}

/// `TokenElevation` of this process.
fn own_elevation() -> Option<bool> {
    use windows::Win32::System::Threading::GetCurrentProcess;

    // SAFETY: the pseudo handle of this process needs no close.
    token_elevation(unsafe { GetCurrentProcess() })
}

/// `TokenElevation` of the token of `process`.
fn token_elevation(process: HANDLE) -> Option<bool> {
    use windows::Win32::Security::{
        GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation,
    };
    use windows::Win32::System::Threading::OpenProcessToken;

    let mut token = HANDLE::default();
    // SAFETY: `process` is valid for the call; `token` gets a handle that is closed below.
    unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) }.ok()?;
    let mut elevation = TOKEN_ELEVATION::default();
    let mut size = 0u32;
    // SAFETY: `elevation` has the size that the call gets, and lives for the call.
    let read = unsafe {
        GetTokenInformation(
            token,
            TokenElevation,
            Some((&raw mut elevation).cast()),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut size,
        )
    };
    // SAFETY: `token` is a valid handle that this function owns.
    let _ = unsafe { CloseHandle(token) };
    read.ok().map(|()| elevation.TokenIsElevated != 0)
}

/// `Some(true)` when the game process `pid` has the focus and Windows reports a Direct3D
/// exclusive fullscreen app; `Some(false)` when it has the focus without it; `None` when
/// another program has the focus.
fn exclusive_fullscreen(pid: u32) -> Option<bool> {
    use windows::Win32::UI::Shell::{QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState};
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

    let mut focus = 0u32;
    // SAFETY: reads the focus window; `focus` is a valid output location.
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut focus)) };
    if focus != pid {
        return None;
    }
    // SAFETY: no input; reads the notification state of the session.
    let state = unsafe { SHQueryUserNotificationState() }.ok()?;
    Some(state == QUNS_RUNNING_D3D_FULL_SCREEN)
}

/// The compatibility flags of the program `path`: the value of the user, else of the PC.
fn compat_layers(path: &Path) -> Option<String> {
    let name = path.to_string_lossy();
    reg_string(HKEY_CURRENT_USER, LAYERS, &name)
        .or_else(|| reg_string(HKEY_LOCAL_MACHINE, LAYERS, &name))
}

/// Reads a registry value of `kind` into `data`. Returns the bytes written, or `None`.
fn reg_read(
    root: HKEY,
    key: &str,
    value: &str,
    kind: REG_ROUTINE_FLAGS,
    data: &mut [u8],
) -> Option<u32> {
    let mut size = data.len() as u32;
    // SAFETY: `data` has `size` bytes and lives for the call; the names are NUL-terminated.
    unsafe {
        RegGetValueW(
            root,
            &HSTRING::from(key),
            &HSTRING::from(value),
            kind,
            None,
            Some(data.as_mut_ptr().cast()),
            Some(&mut size),
        )
    }
    .is_ok()
    .then_some(size)
}

/// A `REG_DWORD` value.
fn reg_dword(root: HKEY, key: &str, value: &str) -> Option<u32> {
    let mut data = [0u8; 4];
    reg_read(root, key, value, RRF_RT_REG_DWORD, &mut data)?;
    Some(u32::from_le_bytes(data))
}

/// A `REG_SZ` value of at most 1023 characters.
fn reg_string(root: HKEY, key: &str, value: &str) -> Option<String> {
    let mut data = [0u8; 2048];
    let size = reg_read(root, key, value, RRF_RT_REG_SZ, &mut data)? as usize;
    let (pairs, _) = data[..size.min(data.len())].as_chunks::<2>();
    let units: Vec<u16> = pairs.iter().map(|pair| u16::from_le_bytes(*pair)).collect();
    Some(wide(&units))
}

/// True when a profile of OBS Studio has the replay buffer on: `RecRB=true` in
/// `%APPDATA%\obs-studio\basic\profiles\<profile>\basic.ini`.
fn obs_replay_buffer() -> bool {
    let Some(appdata) = std::env::var_os("APPDATA") else {
        return false;
    };
    let profiles = PathBuf::from(appdata).join(r"obs-studio\basic\profiles");
    let Ok(entries) = std::fs::read_dir(profiles) else {
        return false;
    };
    entries.flatten().any(|entry| {
        std::fs::read_to_string(entry.path().join("basic.ini")).is_ok_and(|text| {
            text.lines()
                .any(|line| line.trim().eq_ignore_ascii_case("RecRB=true"))
        })
    })
}

/// `Some(true)` when another program holds the save key `chord` (with its modifiers) as a
/// global hotkey. The probe registers the key on a new thread, with no window, and releases
/// it at once. `None` when the probe fails for another reason, and for a mouse side button
/// (a global hotkey cannot hold one).
fn save_key_taken(chord: KeyChord) -> Option<bool> {
    use windows::Win32::Foundation::ERROR_HOTKEY_ALREADY_REGISTERED;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        MOD_ALT as WIN_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT as WIN_SHIFT, MOD_WIN as WIN_WIN,
        RegisterHotKey, UnregisterHotKey,
    };
    use windows::core::HRESULT;

    /// The ID of the probe; any value in 0x0000 to 0xBFFF.
    const PROBE_ID: i32 = 0x0F08;

    if chord.is_mouse() {
        return None;
    }
    let modifiers = [
        (MOD_CTRL, MOD_CONTROL),
        (MOD_ALT, WIN_ALT),
        (MOD_SHIFT, WIN_SHIFT),
        (MOD_WIN, WIN_WIN),
    ]
    .into_iter()
    .filter(|&(bit, _)| chord.mods & bit != 0)
    .fold(MOD_NOREPEAT, |all, (_, win)| all | win);
    let vk = chord.vk;
    let probe = move || {
        // SAFETY: no window: the hotkey belongs to this thread, which ends after the release.
        match unsafe { RegisterHotKey(None, PROBE_ID, modifiers, u32::from(vk)) } {
            Ok(()) => {
                // SAFETY: releases the hotkey that this thread registered just before.
                if let Err(err) = unsafe { UnregisterHotKey(None, PROBE_ID) } {
                    tracing::warn!("PC check: cannot release the key probe: {err}");
                }
                Some(false)
            }
            Err(err) if err.code() == HRESULT::from_win32(ERROR_HOTKEY_ALREADY_REGISTERED.0) => {
                Some(true)
            }
            Err(err) => {
                tracing::warn!("PC check: the key probe failed: {err}");
                None
            }
        }
    };
    std::thread::Builder::new()
        .name("fn8-ui-key-probe".into())
        .spawn(probe)
        .ok()?
        .join()
        .ok()
        .flatten()
}

/// The graphics cards of DXGI (`fn8_capture::adapters`, no device opens), with the driver
/// version and date of the display class key of the same name.
fn gpus() -> Vec<GpuFacts> {
    let drivers: Vec<(String, Option<String>, Option<String>)> = (0..DISPLAY_SUBKEYS)
        .filter_map(|index| {
            let key = format!(r"{DISPLAY_CLASS}\{index:04}");
            let desc = reg_string(HKEY_LOCAL_MACHINE, &key, "DriverDesc")?;
            Some((
                desc,
                reg_string(HKEY_LOCAL_MACHINE, &key, "DriverVersion"),
                reg_string(HKEY_LOCAL_MACHINE, &key, "DriverDate"),
            ))
        })
        .collect();
    fn8_capture::adapters()
        .into_iter()
        .map(|adapter| {
            let driver = drivers
                .iter()
                .find(|(desc, _, _)| desc.trim().eq_ignore_ascii_case(adapter.description.trim()));
            GpuFacts {
                driver_version: driver.and_then(|(_, version, _)| version.clone()),
                driver_date: driver
                    .and_then(|(_, _, date)| date.as_deref())
                    .and_then(parse_driver_date),
                name: adapter.description,
                vendor_id: adapter.vendor_id,
            }
        })
        .collect()
}

/// The bytes free for this user on the disk of `folder`. A folder that does not exist yet
/// gives the space of its nearest existing parent.
fn free_bytes(folder: &Path) -> Option<u64> {
    use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

    let existing = folder.ancestors().find(|dir| dir.is_dir())?;
    let mut free = 0u64;
    // SAFETY: the path is a NUL-terminated string that lives for the call; `free` is a valid
    // output location.
    unsafe {
        GetDiskFreeSpaceExW(
            &HSTRING::from(existing.as_os_str()),
            Some(&mut free),
            None,
            None,
        )
    }
    .ok()?;
    Some(free)
}

/// The active power plan, the battery and Energy saver.
fn power() -> PowerFacts {
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::System::Power::{
        GetSystemPowerStatus, PowerGetActiveScheme, SYSTEM_POWER_STATUS,
    };
    use windows::core::GUID;

    let mut scheme_ptr: *mut GUID = std::ptr::null_mut();
    // SAFETY: `scheme_ptr` gets a GUID that Windows allocates; `LocalFree` frees it below.
    let scheme = if unsafe { PowerGetActiveScheme(None, &mut scheme_ptr) }.is_ok()
        && !scheme_ptr.is_null()
    {
        // SAFETY: the call succeeded, so `scheme_ptr` points to a valid GUID.
        let guid = unsafe { *scheme_ptr };
        // SAFETY: `scheme_ptr` came from `PowerGetActiveScheme` and is freed once.
        unsafe { LocalFree(Some(HLOCAL(scheme_ptr.cast()))) };
        Some(guid_text(&guid))
    } else {
        None
    };
    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: `status` is a valid output location.
    let read = unsafe { GetSystemPowerStatus(&mut status) }.is_ok();
    PowerFacts {
        scheme,
        on_battery: read && status.ACLineStatus == 0,
        energy_saver: read && status.SystemStatusFlag == 1,
    }
}

/// A GUID as `381b4222-f694-41f0-9685-ff5bb260df2e`.
fn guid_text(guid: &windows::core::GUID) -> String {
    let d = guid.data4;
    format!(
        "{:08x}-{:04x}-{:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        guid.data1, guid.data2, guid.data3, d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7]
    )
}
