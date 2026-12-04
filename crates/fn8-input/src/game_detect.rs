//! Foreground game detection, fullscreen checks, arming rules, and elevation checks.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::size_of;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crossbeam_channel::Sender;
use fn8_types::config::GamesConfig;
use fn8_types::events::{ForegroundWindow, GameEvent};
use windows::Win32::Foundation::{HWND, RECT, WAIT_OBJECT_0};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::System::Threading::{
    INFINITE, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    CHILDID_SELF, DispatchMessageW, EVENT_SYSTEM_FOREGROUND, GetForegroundWindow, GetWindowRect,
    GetWindowThreadProcessId, IsIconic, MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx,
    OBJID_WINDOW, PM_REMOVE, PeekMessageW, QS_ALLINPUT, TranslateMessage, WINEVENT_OUTOFCONTEXT,
    WINEVENT_SKIPOWNPROCESS,
};
use windows::core::Error as WinError;

use crate::InputError;
use crate::win_util::{
    EventHandle, OwnedHandle, extract_exe_name, is_process_exited, query_process_info,
};

/// How often the watcher checks whether previously focused processes have exited.
const PID_CHECK_INTERVAL: Duration = Duration::from_millis(250);

/// Built-in lowercase executable names that never auto-arm the replay buffer, even
/// when running fullscreen (unless the user explicitly adds them to `GamesConfig::allow`).
pub const NON_GAME_EXES: &[&str] = &[
    // fn8 itself
    "fn8.exe",
    "fn8-ui.exe",
    // Windows shell and system UI
    "dwm.exe",
    "explorer.exe",
    "lockapp.exe",
    "mstsc.exe",
    "screenclippinghost.exe",
    "searchapp.exe",
    "searchhost.exe",
    "shellexperiencehost.exe",
    "snippingtool.exe",
    "startmenuexperiencehost.exe",
    "systemsettings.exe",
    "taskmgr.exe",
    // Web browsers
    "arc.exe",
    "brave.exe",
    "chrome.exe",
    "firefox.exe",
    "floorp.exe",
    "helium.exe",
    "iexplore.exe",
    "librewolf.exe",
    "msedge.exe",
    "opera.exe",
    "opera_gx.exe",
    "thorium.exe",
    "vivaldi.exe",
    "waterfox.exe",
    "zen.exe",
    // Video and media players
    "jellyfinmediaplayer.exe",
    "kodi.exe",
    "microsoft.media.player.exe",
    "mpc-be.exe",
    "mpc-be64.exe",
    "mpc-hc.exe",
    "mpc-hc64.exe",
    "mpv.exe",
    "plex.exe",
    "potplayermini.exe",
    "potplayermini64.exe",
    "spotify.exe",
    "video.ui.exe",
    "vlc.exe",
    "wmplayer.exe",
    // Chat, productivity, editors, terminals, launchers
    "acrobat.exe",
    "acrord32.exe",
    "cmd.exe",
    "code.exe",
    "devenv.exe",
    "discord.exe",
    "discordcanary.exe",
    "discordptb.exe",
    "excel.exe",
    "ms-teams.exe",
    "notepad++.exe",
    "notepad.exe",
    "obs32.exe",
    "obs64.exe",
    "photos.exe",
    "photosapp.exe",
    "powerpnt.exe",
    "powershell.exe",
    "pwsh.exe",
    "slack.exe",
    "steam.exe",
    "steamwebhelper.exe",
    "teams.exe",
    "telegram.exe",
    "vesktop.exe",
    "windowsterminal.exe",
    "winword.exe",
    "zoom.exe",
];

/// Screen-coordinate rectangle (`left`, `top`, `right`, `bottom`) in virtual desktop pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    /// Left edge X coordinate (inclusive).
    pub left: i32,
    /// Top edge Y coordinate (inclusive).
    pub top: i32,
    /// Right edge X coordinate (exclusive).
    pub right: i32,
    /// Bottom edge Y coordinate (exclusive).
    pub bottom: i32,
}

impl Rect {
    /// Creates a new rectangle from its edges.
    pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }
}

impl From<RECT> for Rect {
    fn from(r: RECT) -> Self {
        Self {
            left: r.left,
            top: r.top,
            right: r.right,
            bottom: r.bottom,
        }
    }
}

/// Returns `true` if `window_rect` completely covers `monitor_rect`
/// (exclusive fullscreen, borderless fullscreen, or a window larger than the monitor).
///
/// Returns `false` if `monitor_rect` is empty/degenerate or if any edge of `window_rect`
/// fails to reach the corresponding edge of `monitor_rect`.
pub fn is_fullscreen(window_rect: Rect, monitor_rect: Rect) -> bool {
    if monitor_rect.right <= monitor_rect.left || monitor_rect.bottom <= monitor_rect.top {
        return false;
    }
    window_rect.left <= monitor_rect.left
        && window_rect.top <= monitor_rect.top
        && window_rect.right >= monitor_rect.right
        && window_rect.bottom >= monitor_rect.bottom
}

/// Returns `true` if `exe` matches an entry in [`NON_GAME_EXES`] (case-insensitive).
pub fn is_non_game_exe(exe: &str) -> bool {
    let name = extract_exe_name(exe);
    NON_GAME_EXES
        .iter()
        .any(|non_game| non_game.eq_ignore_ascii_case(name))
}

/// Decides whether the recorder should arm the replay buffer for `window`.
///
/// Precedence:
/// 1. `config.deny` (case-insensitive) always returns `false` and wins over `allow`.
/// 2. `config.allow` (case-insensitive) always returns `true`, even if windowed or
///    `config.auto_arm` is `false`.
/// 3. If `!config.auto_arm`, returns `false`.
/// 4. If `!window.fullscreen`, returns `false`.
/// 5. If `window.exe` is empty or in [`NON_GAME_EXES`] (case-insensitive), returns `false`.
/// 6. Otherwise returns `true`.
pub fn should_arm(window: &ForegroundWindow, config: &GamesConfig) -> bool {
    let exe = extract_exe_name(&window.exe);
    if exe.is_empty() {
        return false;
    }
    if list_contains_exe(&config.deny, exe) {
        return false;
    }
    if list_contains_exe(&config.allow, exe) {
        return true;
    }
    if !config.auto_arm || !window.fullscreen {
        return false;
    }
    !is_non_game_exe(exe)
}

fn list_contains_exe(list: &[String], exe: &str) -> bool {
    list.iter()
        .any(|entry| extract_exe_name(entry).eq_ignore_ascii_case(exe))
}

/// Returns whether the process with `pid` is running with an elevated (administrator) token.
///
/// Opens the process with `PROCESS_QUERY_LIMITED_INFORMATION` only. Returns `None` when
/// Windows denies access (which normally happens when a non-elevated `fn8.exe` queries an
/// elevated game) or when `pid` does not exist.
pub fn is_elevated(pid: u32) -> Option<bool> {
    if pid == 0 {
        return None;
    }
    // SAFETY: Opening a process with `PROCESS_QUERY_LIMITED_INFORMATION` is read-only.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()? };
    let process = OwnedHandle::new(process);

    let mut token_raw = windows::Win32::Foundation::HANDLE::default();
    // SAFETY: `process.raw()` is a valid process handle; `TOKEN_QUERY` is read-only.
    unsafe { OpenProcessToken(process.raw(), TOKEN_QUERY, &mut token_raw).ok()? };
    let token = OwnedHandle::new(token_raw);

    let mut elevation = TOKEN_ELEVATION::default();
    let mut returned_len: u32 = 0;
    // SAFETY: `token.raw()` is a valid token handle with `TOKEN_QUERY`, and `elevation`
    // is a properly aligned `TOKEN_ELEVATION` buffer of size `size_of::<TOKEN_ELEVATION>()`.
    unsafe {
        GetTokenInformation(
            token.raw(),
            TokenElevation,
            Some((&mut elevation as *mut TOKEN_ELEVATION).cast::<c_void>()),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut returned_len,
        )
        .ok()?;
    }

    Some(elevation.TokenIsElevated != 0)
}

/// Foreground window and process-exit watcher backed by Win32 `SetWinEventHook`.
///
/// Uses `EVENT_SYSTEM_FOREGROUND` with `WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS`
/// on its own message thread so idle CPU cost is near zero.
pub struct GameWatcher {
    stop_flag: Arc<AtomicBool>,
    stop_event: Arc<EventHandle>,
    thread: Option<JoinHandle<()>>,
}

impl GameWatcher {
    /// Starts watching foreground window changes and exits of reported processes.
    pub fn start(tx: Sender<GameEvent>) -> Result<Self, InputError> {
        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_event =
            Arc::new(
                EventHandle::new_manual_reset().map_err(|err| InputError::Win32 {
                    action: "CreateEventW",
                    source: err,
                })?,
            );

        let worker_stop_flag = Arc::clone(&stop_flag);
        let worker_stop_event = Arc::clone(&stop_event);
        let (ready_tx, ready_rx) = crossbeam_channel::bounded::<Result<(), InputError>>(1);

        let thread = thread::Builder::new()
            .name("fn8-game-watch".to_owned())
            .spawn(move || {
                watcher_thread_main(tx, worker_stop_flag, worker_stop_event, ready_tx);
            })
            .map_err(InputError::ThreadSpawn)?;

        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Self {
                stop_flag,
                stop_event,
                thread: Some(thread),
            }),
            Ok(Err(err)) => {
                let _ = thread.join();
                Err(err)
            }
            Err(_) => {
                let _ = thread.join();
                Err(InputError::StartupAborted)
            }
        }
    }

    /// Stops the watcher thread, unhooks the WinEvent hook, and waits for the thread to exit.
    pub fn stop(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        if let Some(handle) = self.thread.take() {
            self.stop_flag.store(true, Ordering::Release);
            self.stop_event.signal();
            let _ = handle.join();
        }
    }
}

impl Drop for GameWatcher {
    fn drop(&mut self) {
        self.shutdown();
    }
}

struct WatcherState {
    tx: Sender<GameEvent>,
    /// Processes reported via `GameEvent::Foreground`, mapped to their creation `FILETIME`.
    tracked: HashMap<u32, Option<u64>>,
}

impl WatcherState {
    fn new(tx: Sender<GameEvent>) -> Self {
        Self {
            tx,
            tracked: HashMap::new(),
        }
    }

    fn handle_foreground(&mut self, hwnd: HWND) {
        if let Some((window, creation_time)) = inspect_foreground_window(hwnd) {
            let pid = window.pid;
            match self.tracked.get(&pid).copied() {
                Some(Some(old_ct)) if creation_time.is_some_and(|new_ct| new_ct != old_ct) => {
                    if let Err(err) = self.tx.try_send(GameEvent::Exited { pid }) {
                        tracing::debug!(?err, pid, "could not deliver recycled-PID Exited event");
                    }
                    self.tracked.insert(pid, creation_time);
                }
                None => {
                    self.tracked.insert(pid, creation_time);
                }
                _ => {}
            }
            if let Err(err) = self.tx.try_send(GameEvent::Foreground(window)) {
                tracing::debug!(?err, "could not deliver Foreground event");
            }
        }
    }

    fn poll_exited_processes(&mut self) {
        if self.tracked.is_empty() {
            return;
        }
        let mut exited = Vec::new();
        for (&pid, &creation_time) in &self.tracked {
            if is_process_exited(pid, creation_time) {
                exited.push(pid);
            }
        }
        for pid in exited {
            self.tracked.remove(&pid);
            if let Err(err) = self.tx.try_send(GameEvent::Exited { pid }) {
                tracing::debug!(?err, pid, "could not deliver Exited event");
            }
        }
    }

    fn has_tracked(&self) -> bool {
        !self.tracked.is_empty()
    }
}

thread_local! {
    static WATCHER_STATE: RefCell<Option<WatcherState>> = const { RefCell::new(None) };
}

fn watcher_thread_main(
    tx: Sender<GameEvent>,
    stop_flag: Arc<AtomicBool>,
    stop_event: Arc<EventHandle>,
    ready_tx: Sender<Result<(), InputError>>,
) {
    WATCHER_STATE.with(|slot| {
        *slot.borrow_mut() = Some(WatcherState::new(tx));
    });

    // SAFETY: `WINEVENT_OUTOFCONTEXT` delivers callbacks on this thread during message
    // dispatch; `WINEVENT_SKIPOWNPROCESS` ignores our own process.
    let hook = unsafe {
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(win_event_proc),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        )
    };

    if hook.is_invalid() {
        WATCHER_STATE.with(|slot| {
            *slot.borrow_mut() = None;
        });
        let _ = ready_tx.send(Err(InputError::Win32 {
            action: "SetWinEventHook",
            source: WinError::from_thread(),
        }));
        return;
    }

    // Report whichever window is already in the foreground when watching begins.
    // SAFETY: `GetForegroundWindow` is read-only and returns the current foreground HWND.
    let initial_hwnd = unsafe { GetForegroundWindow() };
    if !initial_hwnd.0.is_null() {
        WATCHER_STATE.with(|slot| {
            if let Ok(mut guard) = slot.try_borrow_mut()
                && let Some(state) = guard.as_mut()
            {
                state.handle_foreground(initial_hwnd);
            }
        });
    }

    if ready_tx.send(Ok(())).is_err() {
        cleanup_watcher(hook);
        return;
    }

    let mut last_pid_check = Instant::now();
    let handles = [stop_event.raw()];
    let mut msg = MSG::default();

    while !stop_flag.load(Ordering::Acquire) {
        // Drain all queued Win32 / WinEvent messages before sleeping.
        loop {
            // SAFETY: `PeekMessageW` inspects only this thread's message queue.
            let has_msg = unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() };
            if !has_msg {
                break;
            }
            // SAFETY: `msg` was just retrieved from `PeekMessageW`.
            unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if stop_flag.load(Ordering::Acquire) {
                break;
            }
        }

        if stop_flag.load(Ordering::Acquire) {
            break;
        }

        let has_tracked = WATCHER_STATE.with(|slot| {
            if let Ok(mut guard) = slot.try_borrow_mut()
                && let Some(state) = guard.as_mut()
            {
                if last_pid_check.elapsed() >= PID_CHECK_INTERVAL {
                    state.poll_exited_processes();
                    last_pid_check = Instant::now();
                }
                state.has_tracked()
            } else {
                false
            }
        });

        let timeout_ms = if has_tracked {
            let remaining = PID_CHECK_INTERVAL.saturating_sub(last_pid_check.elapsed());
            remaining.as_millis().clamp(1, u128::from(u32::MAX - 1)) as u32
        } else {
            INFINITE
        };

        // SAFETY: `handles` contains the valid manual-reset `stop_event` handle owned by
        // `Arc<EventHandle>` for the duration of this call.
        let wait = unsafe {
            MsgWaitForMultipleObjectsEx(
                Some(&handles),
                timeout_ms,
                QS_ALLINPUT,
                MWMO_INPUTAVAILABLE,
            )
        };
        if wait == WAIT_OBJECT_0 {
            break;
        }
    }

    cleanup_watcher(hook);
}

fn cleanup_watcher(hook: HWINEVENTHOOK) {
    // SAFETY: `hook` was returned by `SetWinEventHook` on this thread and has not been unhooked.
    let _ = unsafe { UnhookWinEvent(hook) };
    WATCHER_STATE.with(|slot| {
        *slot.borrow_mut() = None;
    });
}

unsafe extern "system" fn win_event_proc(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _event_thread: u32,
    _event_time: u32,
) {
    if event != EVENT_SYSTEM_FOREGROUND
        || hwnd.0.is_null()
        || id_object != OBJID_WINDOW.0
        || id_child != CHILDID_SELF as i32
    {
        return;
    }

    WATCHER_STATE.with(|slot| {
        if let Ok(mut guard) = slot.try_borrow_mut()
            && let Some(state) = guard.as_mut()
        {
            state.handle_foreground(hwnd);
        }
    });
}

fn inspect_foreground_window(hwnd: HWND) -> Option<(ForegroundWindow, Option<u64>)> {
    if hwnd.0.is_null() {
        return None;
    }

    let mut pid: u32 = 0;
    // SAFETY: `GetWindowThreadProcessId` is read-only and accepts any `HWND`.
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    if pid == 0 || pid == std::process::id() {
        return None;
    }

    let info = query_process_info(pid)?;
    let fullscreen = is_hwnd_fullscreen(hwnd);

    let window = ForegroundWindow {
        hwnd: hwnd.0 as isize,
        pid,
        exe: info.exe,
        fullscreen,
    };
    Some((window, info.creation_time))
}

fn is_hwnd_fullscreen(hwnd: HWND) -> bool {
    // SAFETY: `IsIconic` is read-only and safe for any `HWND`.
    if unsafe { IsIconic(hwnd).as_bool() } {
        return false;
    }

    let mut win_rect = RECT::default();
    // SAFETY: `GetWindowRect` writes the bounding rectangle of `hwnd` into `win_rect`.
    if unsafe { GetWindowRect(hwnd, &mut win_rect) }.is_err() {
        return false;
    }

    // SAFETY: `MonitorFromWindow` returns the nearest monitor handle or null on failure.
    let hmonitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    if hmonitor.is_invalid() {
        return false;
    }

    let mut monitor_info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `monitor_info.cbSize` is set to `size_of::<MONITORINFO>()` and `hmonitor` is valid.
    if !unsafe { GetMonitorInfoW(hmonitor, &mut monitor_info).as_bool() } {
        return false;
    }

    is_fullscreen(Rect::from(win_rect), Rect::from(monitor_info.rcMonitor))
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    fn fg(exe: &str, fullscreen: bool) -> ForegroundWindow {
        ForegroundWindow {
            hwnd: 0x1234,
            pid: 4242,
            exe: exe.to_owned(),
            fullscreen,
        }
    }

    #[test]
    fn is_fullscreen_exact_monitor_size() {
        let monitor = Rect::new(0, 0, 1920, 1080);
        assert!(is_fullscreen(Rect::new(0, 0, 1920, 1080), monitor));
    }

    #[test]
    fn is_fullscreen_rejects_one_px_offset_or_smaller() {
        let monitor = Rect::new(0, 0, 1920, 1080);
        // Shifted 1 px right, left, down, or up (borderless with 1 px offset).
        assert!(!is_fullscreen(Rect::new(1, 0, 1921, 1080), monitor));
        assert!(!is_fullscreen(Rect::new(-1, 0, 1919, 1080), monitor));
        assert!(!is_fullscreen(Rect::new(0, 1, 1920, 1081), monitor));
        assert!(!is_fullscreen(Rect::new(0, -1, 1920, 1079), monitor));
        // 1 px inset on any edge.
        assert!(!is_fullscreen(Rect::new(1, 0, 1920, 1080), monitor));
        assert!(!is_fullscreen(Rect::new(0, 1, 1920, 1080), monitor));
        assert!(!is_fullscreen(Rect::new(0, 0, 1919, 1080), monitor));
        assert!(!is_fullscreen(Rect::new(0, 0, 1920, 1079), monitor));
        // Maximized window above a 40 px taskbar.
        assert!(!is_fullscreen(Rect::new(-8, -8, 1928, 1048), monitor));
    }

    #[test]
    fn is_fullscreen_multi_monitor_coordinates() {
        // Secondary monitor to the left of primary (negative X).
        let left_monitor = Rect::new(-2560, 0, 0, 1440);
        assert!(is_fullscreen(Rect::new(-2560, 0, 0, 1440), left_monitor));
        assert!(!is_fullscreen(Rect::new(-2559, 0, 1, 1440), left_monitor));

        // Secondary monitor to the right and shifted vertically.
        let right_monitor = Rect::new(1920, -360, 4480, 1080);
        assert!(is_fullscreen(
            Rect::new(1920, -360, 4480, 1080),
            right_monitor
        ));
        // Primary window does not cover right monitor.
        assert!(!is_fullscreen(Rect::new(0, 0, 1920, 1080), right_monitor));
    }

    #[test]
    fn is_fullscreen_window_larger_than_monitor() {
        let monitor = Rect::new(0, 0, 1920, 1080);
        // Oversized borderless / DWM shadow margin.
        assert!(is_fullscreen(Rect::new(-8, -8, 1928, 1088), monitor));
        // Multi-monitor spanning window covers the monitor.
        assert!(is_fullscreen(Rect::new(-1920, 0, 1920, 1080), monitor));
        // Degenerate monitor rectangle never reports fullscreen.
        assert!(!is_fullscreen(
            Rect::new(0, 0, 1920, 1080),
            Rect::new(0, 0, 0, 1080)
        ));
        assert!(!is_fullscreen(
            Rect::new(0, 0, 1920, 1080),
            Rect::new(0, 1080, 1920, 1080)
        ));
    }

    #[test]
    fn should_arm_deny_wins_over_allow() {
        let config = GamesConfig {
            auto_arm: true,
            allow: vec!["cs2.exe".into()],
            deny: vec!["cs2.exe".into()],
        };
        assert!(!should_arm(&fg("cs2.exe", true), &config));
        assert!(!should_arm(&fg("cs2.exe", false), &config));
    }

    #[test]
    fn should_arm_is_case_insensitive() {
        let config = GamesConfig {
            auto_arm: true,
            allow: vec!["CS2.EXE".into()],
            deny: vec!["Valorant-Win64-Shipping.EXE".into()],
        };
        assert!(should_arm(&fg("cs2.exe", false), &config));
        assert!(should_arm(&fg("Cs2.Exe", true), &config));
        assert!(!should_arm(
            &fg("valorant-win64-shipping.exe", true),
            &config
        ));
        assert!(!should_arm(&fg("CHROME.EXE", true), &config));
        assert!(!should_arm(&fg("Explorer.Exe", true), &config));
    }

    #[test]
    fn should_arm_fullscreen_browser_does_not_arm_but_unknown_exe_arms() {
        let config = GamesConfig::default();
        assert!(!should_arm(&fg("chrome.exe", true), &config));
        assert!(!should_arm(&fg("msedge.exe", true), &config));
        assert!(!should_arm(&fg("firefox.exe", true), &config));
        assert!(!should_arm(&fg("vlc.exe", true), &config));
        assert!(!should_arm(&fg("explorer.exe", true), &config));
        assert!(!should_arm(&fg("fn8.exe", true), &config));
        assert!(!should_arm(&fg("fn8-ui.exe", true), &config));

        // Fullscreen unknown executable arms.
        assert!(should_arm(&fg("eldenring.exe", true), &config));
        // Windowed unknown executable does not arm.
        assert!(!should_arm(&fg("eldenring.exe", false), &config));
        // Empty executable name never arms.
        assert!(!should_arm(&fg("", true), &config));
    }

    #[test]
    fn should_arm_auto_arm_false_arms_only_allow_list() {
        let config = GamesConfig {
            auto_arm: false,
            allow: vec!["cs2.exe".into(), "chrome.exe".into()],
            deny: vec!["chrome.exe".into()],
        };
        // Unknown fullscreen game does not arm when auto_arm is false.
        assert!(!should_arm(&fg("eldenring.exe", true), &config));
        // Explicitly allowed game arms whether fullscreen or windowed.
        assert!(should_arm(&fg("cs2.exe", true), &config));
        assert!(should_arm(&fg("cs2.exe", false), &config));
        // Deny still beats allow.
        assert!(!should_arm(&fg("chrome.exe", true), &config));
    }

    #[test]
    fn non_game_exes_constant_is_clean_and_covers_required_categories() {
        let mut seen = HashSet::new();
        for &entry in NON_GAME_EXES {
            assert_eq!(
                entry,
                entry.to_ascii_lowercase(),
                "NON_GAME_EXES entry must be lowercase: {entry}"
            );
            assert!(
                entry.ends_with(".exe"),
                "NON_GAME_EXES entry must end with .exe: {entry}"
            );
            assert!(
                !entry.contains('\\') && !entry.contains('/'),
                "NON_GAME_EXES entry must be a basename: {entry}"
            );
            assert!(
                seen.insert(entry),
                "duplicate entry in NON_GAME_EXES: {entry}"
            );
        }

        // Required examples from WP-I1 brief.
        for required in [
            "explorer.exe",
            "chrome.exe",
            "msedge.exe",
            "firefox.exe",
            "vlc.exe",
            "mpv.exe",
            "fn8.exe",
            "fn8-ui.exe",
        ] {
            assert!(
                is_non_game_exe(required),
                "expected {required} to be in NON_GAME_EXES"
            );
        }
    }

    #[test]
    fn is_elevated_works_for_current_process_and_returns_none_for_invalid_pid() {
        let self_elevated = is_elevated(std::process::id());
        assert!(
            self_elevated.is_some(),
            "is_elevated must return Some(_) for the current process"
        );
        assert_eq!(is_elevated(0), None);
        assert_eq!(is_elevated(u32::MAX - 1), None);
    }

    #[test]
    fn watcher_state_emits_exited_once_for_gone_pid() {
        let (tx, rx) = crossbeam_channel::bounded(8);
        let mut state = WatcherState::new(tx);
        let missing_pid = u32::MAX - 1;
        let self_pid = std::process::id();
        let self_info = query_process_info(self_pid).expect("must query current process");

        state.tracked.insert(missing_pid, None);
        state.tracked.insert(self_pid, self_info.creation_time);

        state.poll_exited_processes();
        assert_eq!(rx.try_recv(), Ok(GameEvent::Exited { pid: missing_pid }));
        assert!(rx.try_recv().is_err());
        assert!(!state.tracked.contains_key(&missing_pid));
        assert!(state.tracked.contains_key(&self_pid));

        // Polling again does not duplicate the Exited event.
        state.poll_exited_processes();
        assert!(rx.try_recv().is_err());
    }

    #[test]
    #[ignore = "live Windows WinEvent hook test; run with --ignored"]
    fn live_game_watcher_starts() {
        let (tx, _rx) = crossbeam_channel::bounded(32);
        let started = Instant::now();
        let watcher = GameWatcher::start(tx).expect("GameWatcher must start");
        watcher.stop();
        let elapsed = started.elapsed();
        println!("live_game_watcher_starts elapsed={elapsed:?}");
        assert!(
            elapsed < Duration::from_secs(1),
            "GameWatcher start+stop took {elapsed:?}, limit is 1 s"
        );
    }
}
