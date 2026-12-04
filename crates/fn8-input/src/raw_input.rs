//! Save hotkey listener using Win32 Raw Input (`RIDEV_INPUTSINK`) on a message-only window.
//!
//! Raw Input observes keyboard events passively without swallowing them, so the active game
//! still receives F8 (or whichever save key is configured).

use std::ffi::c_void;
use std::mem::{MaybeUninit, size_of};
use std::sync::Arc;
use std::sync::atomic::{AtomicU16, AtomicU64, Ordering};
use std::thread::{self, JoinHandle};

use crossbeam_channel::Sender;
use fn8_types::events::InputEvent;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::{
    GetRawInputData, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RAWKEYBOARD, RID_INPUT,
    RIDEV_INPUTSINK, RIDEV_REMOVE, RIM_TYPEKEYBOARD, RegisterRawInputDevices,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GWLP_USERDATA, GetMessageW,
    GetWindowLongPtrW, HWND_MESSAGE, MSG, PostMessageW, PostQuitMessage, RI_KEY_BREAK, RI_KEY_E0,
    RI_KEY_E1, RegisterClassExW, SetWindowLongPtrW, TranslateMessage, UnregisterClassW,
    WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_INPUT, WNDCLASSEXW,
};
use windows::core::{Error as WinError, PCWSTR};

use crate::InputError;
use crate::win_util::qpc_now;

/// USB HID Generic Desktop Controls usage page.
const HID_USAGE_PAGE_GENERIC: u16 = 0x01;
/// USB HID Keyboard usage ID.
const HID_USAGE_GENERIC_KEYBOARD: u16 = 0x06;
/// Custom window message posted by [`HotkeyListener::stop`] to end the message loop.
const WM_APP_STOP: u32 = WM_APP + 1;
/// Sentinel `VKey` value Windows emits for keyboard overrun or discarded prefix records.
const VK_SENTINEL_NONE: u16 = 0x00;
/// Sentinel `VKey` value (`0xFF`) Windows emits for fake/prefix or overrun records.
const VK_SENTINEL_OVERRUN: u16 = 0xFF;
/// Win32 `KEYBOARD_OVERRUN_MAKE_CODE` (`0xFF` in `WinUser.h`).
const KEYBOARD_OVERRUN_MAKE_CODE: u16 = 0xFF;

static CLASS_COUNTER: AtomicU64 = AtomicU64::new(1);

/// Parsed keyboard transition from one Win32 [`RAWKEYBOARD`] record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RawKeyEvent {
    /// Key was pressed (`RI_KEY_BREAK` is not set).
    Down {
        /// Windows virtual-key code (`RAWKEYBOARD.VKey`).
        vk: u16,
        /// Hardware scan make code (`RAWKEYBOARD.MakeCode`).
        make_code: u16,
        /// `true` if the `RI_KEY_E0` extended-key prefix flag is set.
        e0: bool,
        /// `true` if the `RI_KEY_E1` prefix flag is set (for example, Pause).
        e1: bool,
    },
    /// Key was released (`RI_KEY_BREAK` is set).
    Up {
        /// Windows virtual-key code (`RAWKEYBOARD.VKey`).
        vk: u16,
        /// Hardware scan make code (`RAWKEYBOARD.MakeCode`).
        make_code: u16,
        /// `true` if the `RI_KEY_E0` extended-key prefix flag is set.
        e0: bool,
        /// `true` if the `RI_KEY_E1` prefix flag is set.
        e1: bool,
    },
}

/// Parses one Win32 [`RAWKEYBOARD`] record into a key-down or key-up event.
///
/// Returns `None` for keyboard overrun and sentinel prefix records (`VKey == 0`,
/// `VKey == 0xFF`, or `MakeCode == KEYBOARD_OVERRUN_MAKE_CODE`).
pub fn parse_raw_keyboard(raw: &RAWKEYBOARD) -> Option<RawKeyEvent> {
    if raw.VKey == VK_SENTINEL_NONE
        || raw.VKey == VK_SENTINEL_OVERRUN
        || raw.MakeCode == KEYBOARD_OVERRUN_MAKE_CODE
    {
        return None;
    }

    let flags = u32::from(raw.Flags);
    let is_up = (flags & RI_KEY_BREAK) != 0;
    let e0 = (flags & RI_KEY_E0) != 0;
    let e1 = (flags & RI_KEY_E1) != 0;

    if is_up {
        Some(RawKeyEvent::Up {
            vk: raw.VKey,
            make_code: raw.MakeCode,
            e0,
            e1,
        })
    } else {
        Some(RawKeyEvent::Down {
            vk: raw.VKey,
            make_code: raw.MakeCode,
            e0,
            e1,
        })
    }
}

/// Tracks key-down state for one target virtual-key code so held-key auto-repeat
/// events do not trigger multiple save events.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HotkeyState {
    target_vk: u16,
    is_down: bool,
}

impl HotkeyState {
    /// Creates a new state tracker watching `target_vk`.
    pub const fn new(target_vk: u16) -> Self {
        Self {
            target_vk,
            is_down: false,
        }
    }

    /// Returns the currently watched virtual-key code.
    pub const fn target_vk(&self) -> u16 {
        self.target_vk
    }

    /// Updates the watched virtual-key code and clears any held-down state if it changed.
    pub fn set_target_vk(&mut self, vk: u16) {
        if self.target_vk != vk {
            self.target_vk = vk;
            self.is_down = false;
        }
    }

    /// Feeds one [`RAWKEYBOARD`] record into the tracker.
    ///
    /// Returns `true` only when the target key transitions from up to down.
    /// Key-up, auto-repeat while held, other keys, and overrun sentinel records
    /// all return `false`.
    pub fn process_raw_keyboard(&mut self, raw: &RAWKEYBOARD) -> bool {
        let Some(event) = parse_raw_keyboard(raw) else {
            return false;
        };
        match event {
            RawKeyEvent::Down { vk, .. } if vk == self.target_vk => {
                if self.is_down {
                    false
                } else {
                    self.is_down = true;
                    true
                }
            }
            RawKeyEvent::Up { vk, .. } if vk == self.target_vk => {
                self.is_down = false;
                false
            }
            _ => false,
        }
    }
}

/// Passive Raw Input save-hotkey listener running on its own Win32 message thread.
///
/// Uses `RegisterRawInputDevices` with `RIDEV_INPUTSINK` on an invisible message-only
/// window (`HWND_MESSAGE`). Never uses `RegisterHotKey`, `WH_KEYBOARD_LL`,
/// `RIDEV_NOLEGACY`, or `RIDEV_NOHOTKEYS`, so the active game still receives the key.
pub struct HotkeyListener {
    target_vk: Arc<AtomicU16>,
    hwnd_raw: isize,
    thread: Option<JoinHandle<()>>,
}

impl HotkeyListener {
    /// Starts the Raw Input listener thread watching virtual-key code `vk`.
    ///
    /// Sends [`InputEvent::SaveKey`] on `tx` when `vk` transitions from up to down.
    pub fn start(vk: u16, tx: Sender<InputEvent>) -> Result<Self, InputError> {
        let target_vk = Arc::new(AtomicU16::new(vk));
        let worker_vk = Arc::clone(&target_vk);
        let (ready_tx, ready_rx) = crossbeam_channel::bounded::<Result<isize, InputError>>(1);

        let thread = thread::Builder::new()
            .name("fn8-hotkey".to_owned())
            .spawn(move || hotkey_thread_main(worker_vk, tx, ready_tx))
            .map_err(InputError::ThreadSpawn)?;

        match ready_rx.recv() {
            Ok(Ok(hwnd_raw)) => Ok(Self {
                target_vk,
                hwnd_raw,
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

    /// Returns the currently watched virtual-key code.
    pub fn key(&self) -> u16 {
        self.target_vk.load(Ordering::Acquire)
    }

    /// Changes the watched virtual-key code while the listener is running.
    pub fn set_key(&self, vk: u16) {
        self.target_vk.store(vk, Ordering::Release);
    }

    /// Stops the listener thread, unregisters Raw Input, destroys the message-only
    /// window, and waits for the thread to exit.
    pub fn stop(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        if let Some(handle) = self.thread.take() {
            let hwnd = HWND(self.hwnd_raw as *mut c_void);
            if !hwnd.0.is_null() {
                // SAFETY: `PostMessageW` is thread-safe and `hwnd` remains alive until
                // the worker thread receives `WM_APP_STOP` and exits its message loop.
                let _ = unsafe { PostMessageW(Some(hwnd), WM_APP_STOP, WPARAM(0), LPARAM(0)) };
            }
            let _ = handle.join();
        }
    }
}

impl Drop for HotkeyListener {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Per-window state accessed only from the hotkey worker thread's `wndproc`.
struct WndState {
    target_vk: Arc<AtomicU16>,
    hotkey: HotkeyState,
    tx: Sender<InputEvent>,
}

fn hotkey_thread_main(
    target_vk: Arc<AtomicU16>,
    tx: Sender<InputEvent>,
    ready_tx: Sender<Result<isize, InputError>>,
) {
    // SAFETY: Passing `None` returns the module handle of the current executable.
    let hmodule = match unsafe { GetModuleHandleW(None) } {
        Ok(m) => m,
        Err(err) => {
            let _ = ready_tx.send(Err(InputError::Win32 {
                action: "GetModuleHandleW",
                source: err,
            }));
            return;
        }
    };
    let hinstance = HINSTANCE::from(hmodule);

    let class_id = CLASS_COUNTER.fetch_add(1, Ordering::Relaxed);
    let class_name: Vec<u16> = format!("fn8_raw_input_hotkey_{class_id}\0")
        .encode_utf16()
        .collect();

    let wc = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(hotkey_wnd_proc),
        hInstance: hinstance,
        lpszClassName: PCWSTR(class_name.as_ptr()),
        ..Default::default()
    };

    // SAFETY: `wc` is properly initialized with a valid NUL-terminated UTF-16 class name
    // and `cbSize == size_of::<WNDCLASSEXW>()`.
    let atom = unsafe { RegisterClassExW(&wc) };
    if atom == 0 {
        let _ = ready_tx.send(Err(InputError::Win32 {
            action: "RegisterClassExW",
            source: WinError::from_thread(),
        }));
        return;
    }

    // SAFETY: Creating a message-only window (`HWND_MESSAGE`) produces no visible UI,
    // takes no focus, and uses the class just registered on this module.
    let hwnd = match unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            PCWSTR(class_name.as_ptr()),
            PCWSTR::null(),
            WINDOW_STYLE::default(),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(hinstance),
            None,
        )
    } {
        Ok(h) => h,
        Err(err) => {
            // SAFETY: The class was registered above and no window exists for it.
            let _ = unsafe { UnregisterClassW(PCWSTR(class_name.as_ptr()), Some(hinstance)) };
            let _ = ready_tx.send(Err(InputError::Win32 {
                action: "CreateWindowExW",
                source: err,
            }));
            return;
        }
    };

    let initial_vk = target_vk.load(Ordering::Acquire);
    let mut state = WndState {
        target_vk,
        hotkey: HotkeyState::new(initial_vk),
        tx,
    };

    // SAFETY: `state` lives on this thread's stack for the entire lifetime of the
    // message loop and `GWLP_USERDATA` is cleared to `0` before `DestroyWindow`.
    unsafe {
        SetWindowLongPtrW(
            hwnd,
            GWLP_USERDATA,
            (&mut state as *mut WndState).cast::<c_void>() as isize,
        );
    }

    // Strictly `RIDEV_INPUTSINK` only: never `RIDEV_NOLEGACY` or `RIDEV_NOHOTKEYS`.
    let device = RAWINPUTDEVICE {
        usUsagePage: HID_USAGE_PAGE_GENERIC,
        usUsage: HID_USAGE_GENERIC_KEYBOARD,
        dwFlags: RIDEV_INPUTSINK,
        hwndTarget: hwnd,
    };

    // SAFETY: `device` points to a valid `RAWINPUTDEVICE` targeting our message-only window.
    let reg_result =
        unsafe { RegisterRawInputDevices(&[device], size_of::<RAWINPUTDEVICE>() as u32) };
    if let Err(err) = reg_result {
        // SAFETY: Clear user data before destroying the window and unregistering the class.
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            let _ = DestroyWindow(hwnd);
            let _ = UnregisterClassW(PCWSTR(class_name.as_ptr()), Some(hinstance));
        }
        let _ = ready_tx.send(Err(InputError::Win32 {
            action: "RegisterRawInputDevices",
            source: err,
        }));
        return;
    }

    if ready_tx.send(Ok(hwnd.0 as isize)).is_err() {
        cleanup_hotkey_window(hwnd, &class_name, hinstance);
        return;
    }

    let mut msg = MSG::default();
    loop {
        // SAFETY: `GetMessageW` blocks until a message arrives for this thread's queue.
        // Returns >0 for normal messages, 0 for `WM_QUIT`, and -1 on error.
        let status = unsafe { GetMessageW(&mut msg, None, 0, 0).0 };
        if status <= 0 {
            break;
        }
        // SAFETY: `msg` was just filled by `GetMessageW`.
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    cleanup_hotkey_window(hwnd, &class_name, hinstance);
}

fn cleanup_hotkey_window(hwnd: HWND, class_name: &[u16], hinstance: HINSTANCE) {
    // SAFETY: Clear `GWLP_USERDATA` before destroying the window so `wndproc` never
    // touches stack state during teardown. `RIDEV_REMOVE` requires `hwndTarget == NULL`.
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        let remove = RAWINPUTDEVICE {
            usUsagePage: HID_USAGE_PAGE_GENERIC,
            usUsage: HID_USAGE_GENERIC_KEYBOARD,
            dwFlags: RIDEV_REMOVE,
            hwndTarget: HWND::default(),
        };
        let _ = RegisterRawInputDevices(&[remove], size_of::<RAWINPUTDEVICE>() as u32);
        let _ = DestroyWindow(hwnd);
        let _ = UnregisterClassW(PCWSTR(class_name.as_ptr()), Some(hinstance));
    }
}

unsafe extern "system" fn hotkey_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_APP_STOP => {
            // SAFETY: Posts `WM_QUIT` to this thread's own message queue to exit `GetMessageW`.
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        WM_INPUT => {
            handle_wm_input(hwnd, lparam);
            // SAFETY: Win32 requires calling `DefWindowProcW` for `WM_INPUT` so the OS
            // can perform internal Raw Input cleanup.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        _ => {
            // SAFETY: Standard fallback message handling for unhandled window messages.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
    }
}

fn handle_wm_input(hwnd: HWND, lparam: LPARAM) {
    // SAFETY: `GWLP_USERDATA` is either `0` or a valid pointer to `WndState` on this
    // thread's stack, set before `RegisterRawInputDevices` and cleared before `DestroyWindow`.
    let state_ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut WndState };
    if state_ptr.is_null() {
        return;
    }

    let mut raw = MaybeUninit::<RAWINPUT>::zeroed();
    let mut size = size_of::<RAWINPUT>() as u32;
    let hrawinput = HRAWINPUT(lparam.0 as *mut c_void);

    // SAFETY: `raw` is properly aligned and sized for `RAWINPUT`; `GetRawInputData`
    // writes at most `size` bytes into it.
    let bytes = unsafe {
        GetRawInputData(
            hrawinput,
            RID_INPUT,
            Some(raw.as_mut_ptr().cast::<c_void>()),
            &mut size,
            size_of::<RAWINPUTHEADER>() as u32,
        )
    };

    let min_keyboard_bytes = size_of::<RAWINPUTHEADER>() + size_of::<RAWKEYBOARD>();
    if bytes == u32::MAX || (bytes as usize) < min_keyboard_bytes {
        return;
    }

    // SAFETY: `GetRawInputData` succeeded and wrote at least header + `RAWKEYBOARD` bytes.
    let raw = unsafe { raw.assume_init() };
    if raw.header.dwType != RIM_TYPEKEYBOARD.0 {
        return;
    }

    // SAFETY: `raw.header.dwType == RIM_TYPEKEYBOARD.0`, so the `keyboard` union field is active.
    let keyboard = unsafe { raw.data.keyboard };

    // SAFETY: `state_ptr` points to the live `WndState` on this thread's stack, and
    // `hotkey_wnd_proc` is not re-entered while processing `WM_INPUT`.
    let state = unsafe { &mut *state_ptr };
    let current_vk = state.target_vk.load(Ordering::Acquire);
    state.hotkey.set_target_vk(current_vk);

    if state.hotkey.process_raw_keyboard(&keyboard) {
        let time = qpc_now();
        if let Err(err) = state.tx.try_send(InputEvent::SaveKey { time }) {
            tracing::debug!(?err, "could not deliver SaveKey event");
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use fn8_types::config::VK_F8;
    use windows::Win32::UI::WindowsAndMessaging::RI_KEY_MAKE;

    use super::*;

    fn raw_key(vk: u16, flags: u32) -> RAWKEYBOARD {
        RAWKEYBOARD {
            MakeCode: 0x42, // F8 scan code by default
            Flags: flags as u16,
            Reserved: 0,
            VKey: vk,
            Message: 0,
            ExtraInformation: 0,
        }
    }

    #[test]
    fn raw_keyboard_parser_handles_down_up_e0_e1_and_overrun() {
        let down = raw_key(VK_F8, RI_KEY_MAKE);
        assert_eq!(
            parse_raw_keyboard(&down),
            Some(RawKeyEvent::Down {
                vk: VK_F8,
                make_code: 0x42,
                e0: false,
                e1: false,
            })
        );

        let up = raw_key(VK_F8, RI_KEY_BREAK);
        assert_eq!(
            parse_raw_keyboard(&up),
            Some(RawKeyEvent::Up {
                vk: VK_F8,
                make_code: 0x42,
                e0: false,
                e1: false,
            })
        );

        // Extended key with E0 prefix (e.g. Insert = 0x2D).
        let e0_down = raw_key(0x2D, RI_KEY_E0);
        assert_eq!(
            parse_raw_keyboard(&e0_down),
            Some(RawKeyEvent::Down {
                vk: 0x2D,
                make_code: 0x42,
                e0: true,
                e1: false,
            })
        );
        let e0_up = raw_key(0x2D, RI_KEY_E0 | RI_KEY_BREAK);
        assert_eq!(
            parse_raw_keyboard(&e0_up),
            Some(RawKeyEvent::Up {
                vk: 0x2D,
                make_code: 0x42,
                e0: true,
                e1: false,
            })
        );

        // E1 prefix (e.g. Pause = 0x13).
        let e1_down = raw_key(0x13, RI_KEY_E1);
        assert_eq!(
            parse_raw_keyboard(&e1_down),
            Some(RawKeyEvent::Down {
                vk: 0x13,
                make_code: 0x42,
                e0: false,
                e1: true,
            })
        );
        let e1_up = raw_key(0x13, RI_KEY_E1 | RI_KEY_BREAK);
        assert_eq!(
            parse_raw_keyboard(&e1_up),
            Some(RawKeyEvent::Up {
                vk: 0x13,
                make_code: 0x42,
                e0: false,
                e1: true,
            })
        );

        // Keyboard overrun / sentinel records return None.
        let fake_vk = raw_key(0xFF, RI_KEY_MAKE);
        assert_eq!(parse_raw_keyboard(&fake_vk), None);

        let zero_vk = raw_key(0x00, RI_KEY_MAKE);
        assert_eq!(parse_raw_keyboard(&zero_vk), None);

        let mut overrun_make = raw_key(VK_F8, RI_KEY_MAKE);
        overrun_make.MakeCode = KEYBOARD_OVERRUN_MAKE_CODE;
        assert_eq!(parse_raw_keyboard(&overrun_make), None);
    }

    #[test]
    fn hotkey_state_fires_once_on_down_ignores_repeat_and_other_keys() {
        let mut state = HotkeyState::new(VK_F8);

        // A different key does not fire.
        let other_vk = 0x41; // 'A'
        assert!(!state.process_raw_keyboard(&raw_key(other_vk, RI_KEY_MAKE)));
        assert!(!state.process_raw_keyboard(&raw_key(other_vk, RI_KEY_BREAK)));

        // Target key down fires once.
        assert!(state.process_raw_keyboard(&raw_key(VK_F8, RI_KEY_MAKE)));

        // Auto-repeat while held down does NOT fire.
        assert!(!state.process_raw_keyboard(&raw_key(VK_F8, RI_KEY_MAKE)));
        assert!(!state.process_raw_keyboard(&raw_key(VK_F8, RI_KEY_MAKE)));

        // Another key pressed/released while F8 is held does not reset F8's held state.
        assert!(!state.process_raw_keyboard(&raw_key(other_vk, RI_KEY_MAKE)));
        assert!(!state.process_raw_keyboard(&raw_key(other_vk, RI_KEY_BREAK)));
        assert!(!state.process_raw_keyboard(&raw_key(VK_F8, RI_KEY_MAKE)));

        // Key-up does not fire, and resets held state so the next press fires again.
        assert!(!state.process_raw_keyboard(&raw_key(VK_F8, RI_KEY_BREAK)));
        assert!(state.process_raw_keyboard(&raw_key(VK_F8, RI_KEY_MAKE)));
    }

    #[test]
    fn hotkey_state_handles_e0_and_e1_target_keys_and_rebind() {
        // Extended key (E0): Insert (0x2D).
        let vk_insert = 0x2D;
        let mut state = HotkeyState::new(vk_insert);
        assert!(state.process_raw_keyboard(&raw_key(vk_insert, RI_KEY_E0)));
        assert!(!state.process_raw_keyboard(&raw_key(vk_insert, RI_KEY_E0)));
        assert!(!state.process_raw_keyboard(&raw_key(vk_insert, RI_KEY_E0 | RI_KEY_BREAK)));
        assert!(state.process_raw_keyboard(&raw_key(vk_insert, RI_KEY_E0)));

        // Rebinding to an E1 key (Pause = 0x13) while Insert is held resets held state.
        let vk_pause = 0x13;
        state.set_target_vk(vk_pause);
        assert_eq!(state.target_vk(), vk_pause);
        assert!(state.process_raw_keyboard(&raw_key(vk_pause, RI_KEY_E1)));
        assert!(!state.process_raw_keyboard(&raw_key(vk_pause, RI_KEY_E1)));
        assert!(!state.process_raw_keyboard(&raw_key(vk_pause, RI_KEY_E1 | RI_KEY_BREAK)));
        assert!(state.process_raw_keyboard(&raw_key(vk_pause, RI_KEY_E1)));
    }

    #[test]
    #[ignore = "live Windows Raw Input test; run with --ignored"]
    fn live_hotkey_listener_starts() {
        let (tx, rx) = crossbeam_channel::bounded(16);
        let started = Instant::now();
        let listener = HotkeyListener::start(VK_F8, tx).expect("HotkeyListener must start");
        listener.set_key(VK_F8);

        // Briefly verify no spurious events arrive without key presses.
        let unexpected = rx.recv_timeout(Duration::from_millis(100));
        assert!(
            unexpected.is_err(),
            "received unexpected InputEvent without key press: {unexpected:?}"
        );

        listener.stop();
        let elapsed = started.elapsed();
        println!("live_hotkey_listener_starts elapsed={elapsed:?}");
        assert!(
            elapsed < Duration::from_secs(1),
            "HotkeyListener start+stop took {elapsed:?}, limit is 1 s"
        );
    }
}
