//! Save hotkey listener using Win32 Raw Input (`RIDEV_INPUTSINK`) on a message-only window.
//!
//! Raw Input observes keyboard events passively without swallowing them, so the active game
//! still receives F8 (or whichever save key is configured). The mouse is read the same way,
//! and only while a key of fn8 is a mouse side button.

use std::ffi::c_void;
use std::mem::{MaybeUninit, size_of};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread::{self, JoinHandle};

use crossbeam_channel::Sender;
use fn8_types::events::InputEvent;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::{
    GetRawInputData, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RAWKEYBOARD, RAWMOUSE,
    RID_INPUT, RIDEV_INPUTSINK, RIDEV_REMOVE, RIM_TYPEKEYBOARD, RIM_TYPEMOUSE,
    RegisterRawInputDevices,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GWLP_USERDATA, GetMessageW,
    GetWindowLongPtrW, HWND_MESSAGE, MSG, PostMessageW, PostQuitMessage, RI_KEY_BREAK, RI_KEY_E0,
    RI_KEY_E1, RegisterClassExW, SetWindowLongPtrW, TranslateMessage, UnregisterClassW,
    WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_INPUT, WNDCLASSEXW,
};
use windows::core::{Error as WinError, PCWSTR};

use crate::InputError;
use crate::chord::{ChordMatcher, HotkeyKeys, KeyRole};
use crate::win_util::qpc_now;

/// USB HID Generic Desktop Controls usage page.
const HID_USAGE_PAGE_GENERIC: u16 = 0x01;
/// USB HID Mouse usage ID.
const HID_USAGE_GENERIC_MOUSE: u16 = 0x02;
/// USB HID Keyboard usage ID.
const HID_USAGE_GENERIC_KEYBOARD: u16 = 0x06;
/// Custom window message posted by [`HotkeyListener::stop`] to end the message loop.
const WM_APP_STOP: u32 = WM_APP + 1;
/// Custom window message posted by [`HotkeyListener::set_keys`]: read the new keys.
const WM_APP_KEYS: u32 = WM_APP + 2;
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

/// Passive Raw Input save-hotkey listener running on its own Win32 message thread.
///
/// Uses `RegisterRawInputDevices` with `RIDEV_INPUTSINK` on an invisible message-only
/// window (`HWND_MESSAGE`). Never uses `RegisterHotKey`, `WH_KEYBOARD_LL`,
/// `RIDEV_NOLEGACY`, or `RIDEV_NOHOTKEYS`, so the active game still receives the key and the
/// click.
pub struct HotkeyListener {
    keys: Arc<AtomicU64>,
    hwnd_raw: isize,
    thread: Option<JoinHandle<()>>,
}

impl HotkeyListener {
    /// Starts the Raw Input listener thread watching `keys`.
    ///
    /// Sends [`InputEvent::SaveKey`] on a press of the save key and [`InputEvent::LongKey`]
    /// on a press of the long key ([`ChordMatcher`]). Reads the mouse only while a key is a
    /// mouse side button.
    pub fn start(keys: HotkeyKeys, tx: Sender<InputEvent>) -> Result<Self, InputError> {
        let shared = Arc::new(AtomicU64::new(keys.pack()));
        let worker_keys = Arc::clone(&shared);
        let (ready_tx, ready_rx) = crossbeam_channel::bounded::<Result<isize, InputError>>(1);

        let thread = thread::Builder::new()
            .name("fn8-hotkey".to_owned())
            .spawn(move || hotkey_thread_main(worker_keys, tx, ready_tx))
            .map_err(InputError::ThreadSpawn)?;

        match ready_rx.recv() {
            Ok(Ok(hwnd_raw)) => Ok(Self {
                keys: shared,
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

    /// Returns the keys that the listener watches.
    pub fn keys(&self) -> HotkeyKeys {
        HotkeyKeys::unpack(self.keys.load(Ordering::Acquire))
    }

    /// Changes the watched keys while the listener is running. The listener thread starts or
    /// stops reading the mouse when the need changes.
    pub fn set_keys(&self, keys: HotkeyKeys) {
        self.keys.store(keys.pack(), Ordering::Release);
        let hwnd = HWND(self.hwnd_raw as *mut c_void);
        if !hwnd.0.is_null() {
            // SAFETY: `PostMessageW` is thread-safe and `hwnd` stays alive until the worker
            // thread ends, which only `shutdown` (which takes `&mut self`) waits for.
            let _ = unsafe { PostMessageW(Some(hwnd), WM_APP_KEYS, WPARAM(0), LPARAM(0)) };
        }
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
    keys: Arc<AtomicU64>,
    matcher: ChordMatcher,
    /// The mouse is registered for Raw Input on the window.
    mouse: bool,
    tx: Sender<InputEvent>,
}

/// The Raw Input registration of the mouse for `hwnd` (`RIDEV_INPUTSINK`), or its removal
/// (`hwnd` `None`, `RIDEV_REMOVE`).
fn mouse_device(hwnd: Option<HWND>) -> RAWINPUTDEVICE {
    RAWINPUTDEVICE {
        usUsagePage: HID_USAGE_PAGE_GENERIC,
        usUsage: HID_USAGE_GENERIC_MOUSE,
        dwFlags: if hwnd.is_some() {
            RIDEV_INPUTSINK
        } else {
            RIDEV_REMOVE
        },
        hwndTarget: hwnd.unwrap_or_default(),
    }
}

/// Reads the mouse on `hwnd` when `state.matcher` has a mouse key, and stops reading it when
/// it has none. Strictly `RIDEV_INPUTSINK`: the game keeps each click.
fn sync_mouse(hwnd: HWND, state: &mut WndState) {
    let want = state.matcher.keys().uses_mouse();
    if want == state.mouse {
        return;
    }
    let device = mouse_device(want.then_some(hwnd));
    // SAFETY: `device` is a valid `RAWINPUTDEVICE` for our message-only window (or a removal
    // with a null target, as `RIDEV_REMOVE` requires).
    match unsafe { RegisterRawInputDevices(&[device], size_of::<RAWINPUTDEVICE>() as u32) } {
        Ok(()) => state.mouse = want,
        Err(err) => tracing::warn!(?err, want, "the mouse registration of the save key failed"),
    }
}

fn hotkey_thread_main(
    keys: Arc<AtomicU64>,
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

    let initial = HotkeyKeys::unpack(keys.load(Ordering::Acquire));
    let mut state = WndState {
        keys,
        matcher: ChordMatcher::new(initial),
        mouse: false,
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

    sync_mouse(hwnd, &mut state);

    if ready_tx.send(Ok(hwnd.0 as isize)).is_err() {
        cleanup_hotkey_window(hwnd, &class_name, hinstance, state.mouse);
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

    cleanup_hotkey_window(hwnd, &class_name, hinstance, state.mouse);
}

fn cleanup_hotkey_window(hwnd: HWND, class_name: &[u16], hinstance: HINSTANCE, mouse: bool) {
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
        if mouse {
            let _ =
                RegisterRawInputDevices(&[mouse_device(None)], size_of::<RAWINPUTDEVICE>() as u32);
        }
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
        WM_APP_KEYS => {
            if let Some(state) = window_state(hwnd) {
                state
                    .matcher
                    .set_keys(HotkeyKeys::unpack(state.keys.load(Ordering::Acquire)));
                sync_mouse(hwnd, state);
            }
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

/// The state of the window, or `None` before it is set and during the teardown.
fn window_state<'a>(hwnd: HWND) -> Option<&'a mut WndState> {
    // SAFETY: `GWLP_USERDATA` is either `0` or a valid pointer to `WndState` on the worker
    // thread's stack, set before `RegisterRawInputDevices` and cleared before `DestroyWindow`.
    // Only the worker thread calls this (from its `wndproc`, which is not re-entered while it
    // handles one message), so no second reference exists.
    unsafe { (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut WndState).as_mut() }
}

fn handle_wm_input(hwnd: HWND, lparam: LPARAM) {
    let Some(state) = window_state(hwnd) else {
        return;
    };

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
    if bytes == u32::MAX {
        return;
    }
    let bytes = bytes as usize;
    // SAFETY: `raw` was zeroed, so each byte is initialized, and `RAWINPUT` is plain data.
    let raw = unsafe { raw.assume_init() };
    let mut fired = None;
    if raw.header.dwType == RIM_TYPEKEYBOARD.0 {
        if bytes < size_of::<RAWINPUTHEADER>() + size_of::<RAWKEYBOARD>() {
            return;
        }
        // SAFETY: `dwType == RIM_TYPEKEYBOARD`, so the `keyboard` union field is active.
        let keyboard = unsafe { raw.data.keyboard };
        if let Some(event) = parse_raw_keyboard(&keyboard) {
            fired = state.matcher.feed(event);
        }
    } else if raw.header.dwType == RIM_TYPEMOUSE.0 {
        if bytes < size_of::<RAWINPUTHEADER>() + size_of::<RAWMOUSE>() {
            return;
        }
        // SAFETY: `dwType == RIM_TYPEMOUSE`, so the `mouse` union field is active, and its
        // button union holds 2 plain integers that each bit pattern makes valid.
        let flags = unsafe { raw.data.mouse.Anonymous.Anonymous.usButtonFlags };
        fired = state.matcher.feed_mouse(flags);
    }

    if let Some(role) = fired {
        let time = qpc_now();
        let event = match role {
            KeyRole::Save => InputEvent::SaveKey { time },
            KeyRole::Long => InputEvent::LongKey { time },
        };
        if let Err(err) = state.tx.try_send(event) {
            tracing::debug!(?err, "could not deliver the key event");
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use fn8_types::config::{KeyChord, MOD_CTRL, VK_F8};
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
    fn matcher_fires_once_on_raw_f8_records_and_ignores_repeat() {
        let save = KeyChord::new(VK_F8, 0);
        let mut m = ChordMatcher::new(HotkeyKeys { save, long: None });
        let mut feed = |raw: RAWKEYBOARD| parse_raw_keyboard(&raw).and_then(|e| m.feed(e));
        assert_eq!(feed(raw_key(0x41, RI_KEY_MAKE)), None);
        assert_eq!(feed(raw_key(VK_F8, RI_KEY_MAKE)), Some(KeyRole::Save));
        assert_eq!(feed(raw_key(VK_F8, RI_KEY_MAKE)), None, "auto-repeat");
        assert_eq!(feed(raw_key(VK_F8, RI_KEY_BREAK)), None);
        assert_eq!(feed(raw_key(VK_F8, RI_KEY_MAKE)), Some(KeyRole::Save));
        // An overrun record changes nothing.
        assert_eq!(feed(raw_key(0xFF, RI_KEY_MAKE)), None);
    }

    #[test]
    fn matcher_handles_e0_and_e1_keys_and_rebind() {
        // Extended key (E0): Insert (0x2D), with Right Ctrl (E0) as its modifier.
        let insert = KeyChord::new(0x2D, MOD_CTRL);
        let mut m = ChordMatcher::new(HotkeyKeys {
            save: insert,
            long: None,
        });
        let mut ctrl = raw_key(0x11, RI_KEY_E0);
        ctrl.MakeCode = 0x1D;
        assert_eq!(parse_raw_keyboard(&ctrl).and_then(|e| m.feed(e)), None);
        let feed = |m: &mut ChordMatcher, raw: RAWKEYBOARD| {
            parse_raw_keyboard(&raw).and_then(|e| m.feed(e))
        };
        assert_eq!(feed(&mut m, raw_key(0x2D, RI_KEY_E0)), Some(KeyRole::Save));
        assert_eq!(feed(&mut m, raw_key(0x2D, RI_KEY_E0)), None);
        assert_eq!(feed(&mut m, raw_key(0x2D, RI_KEY_E0 | RI_KEY_BREAK)), None);
        // Rebind to an E1 key (Pause = 0x13) as the long key.
        m.set_keys(HotkeyKeys {
            save: insert,
            long: Some(KeyChord::new(0x13, MOD_CTRL)),
        });
        assert_eq!(feed(&mut m, raw_key(0x13, RI_KEY_E1)), Some(KeyRole::Long));
        assert_eq!(feed(&mut m, raw_key(0x13, RI_KEY_E1)), None);
        assert_eq!(feed(&mut m, raw_key(0x13, RI_KEY_E1 | RI_KEY_BREAK)), None);
        assert_eq!(feed(&mut m, raw_key(0x13, RI_KEY_E1)), Some(KeyRole::Long));
    }

    #[test]
    #[ignore = "live Windows Raw Input test; run with --ignored"]
    fn live_hotkey_listener_starts() {
        let (tx, rx) = crossbeam_channel::bounded(16);
        let started = Instant::now();
        let keys = HotkeyKeys {
            save: KeyChord::new(VK_F8, 0),
            long: None,
        };
        let listener = HotkeyListener::start(keys, tx).expect("HotkeyListener must start");
        // A mouse side button: the listener reads the mouse, then stops again.
        let mouse = HotkeyKeys {
            save: KeyChord::new(VK_F8, 0),
            long: Some(KeyChord::new(fn8_types::config::VK_XBUTTON1, 0)),
        };
        listener.set_keys(mouse);
        assert_eq!(listener.keys(), mouse);
        listener.set_keys(keys);
        assert_eq!(listener.keys(), keys);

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
