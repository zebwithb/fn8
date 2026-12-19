//! Save hotkey listener using Win32 Raw Input (`RIDEV_INPUTSINK`) on a message-only window.
//!
//! Raw Input observes keyboard events passively without swallowing them, so the active game
//! still receives F8 (or whichever save key is configured). The mouse is read the same way,
//! and only while a key of fn8 is a mouse side button.

use std::ffi::c_void;
use std::mem::{MaybeUninit, size_of};
use std::ptr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread::{self, JoinHandle};

use crossbeam_channel::Sender;
use fn8_types::events::InputEvent;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::Sleep;
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows::Win32::UI::Input::{
    GetRawInputBuffer, GetRawInputData, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER,
    RAWKEYBOARD, RAWMOUSE, RID_INPUT, RIDEV_INPUTSINK, RIDEV_REMOVE, RIM_TYPEKEYBOARD,
    RIM_TYPEMOUSE, RegisterRawInputDevices,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GWLP_USERDATA, GetMessageW,
    GetWindowLongPtrW, HWND_MESSAGE, KillTimer, MSG, PostMessageW, PostQuitMessage, RI_KEY_BREAK,
    RI_KEY_E0, RI_KEY_E1, RegisterClassExW, SetTimer, SetWindowLongPtrW, TranslateMessage,
    UnregisterClassW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_INPUT, WM_TIMER, WNDCLASSEXW,
};
use windows::core::{Error as WinError, PCWSTR};

use crate::InputError;
use crate::chord::{ChordMatcher, HotkeyKeys, KeyRole, SIDE_VKS};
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
/// `VK_CANCEL`: Ctrl+Pause arrives as this code (Ctrl+Break).
const VK_CANCEL: u16 = 0x03;
/// `VK_PAUSE`: the key that Ctrl+Pause names.
const VK_PAUSE: u16 = 0x13;
/// The buffer of [`drain_raw_input`] in 8-byte words: 32 KiB, room for about 680 mouse
/// records of 48 bytes.
const DRAIN_WORDS: usize = 4096;
/// The most `GetRawInputBuffer` calls after one wake, so a flood of records cannot hold the
/// thread.
const DRAIN_ROUNDS: usize = 4;
/// The pause after each `WM_INPUT` while the mouse is read ([`handle_wm_input`]).
const MOUSE_BATCH_PAUSE_MS: u32 = 8;
/// Sentinel `VKey` value (`0xFF`) Windows emits for fake/prefix or overrun records.
const VK_SENTINEL_OVERRUN: u16 = 0xFF;
/// Win32 `KEYBOARD_OVERRUN_MAKE_CODE` (`0xFF` in `WinUser.h`).
const KEYBOARD_OVERRUN_MAKE_CODE: u16 = 0xFF;
/// The id of the timer of the stuck-key check of the push-to-talk key
/// ([`ChordMatcher::check_talk`]).
const TALK_TIMER_ID: usize = 1;
/// The period of the stuck-key check while the push-to-talk key is held.
const TALK_CHECK_MS: u32 = 1_000;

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
/// `VKey == 0xFF`, or `MakeCode == KEYBOARD_OVERRUN_MAKE_CODE`). `VK_CANCEL` (Ctrl+Pause
/// sends Ctrl+Break) becomes `VK_PAUSE`, so the chord `Ctrl+Pause` matches.
pub fn parse_raw_keyboard(raw: &RAWKEYBOARD) -> Option<RawKeyEvent> {
    if raw.VKey == VK_SENTINEL_NONE
        || raw.VKey == VK_SENTINEL_OVERRUN
        || raw.MakeCode == KEYBOARD_OVERRUN_MAKE_CODE
    {
        return None;
    }

    let vk = if raw.VKey == VK_CANCEL {
        VK_PAUSE
    } else {
        raw.VKey
    };
    let flags = u32::from(raw.Flags);
    let is_up = (flags & RI_KEY_BREAK) != 0;
    let e0 = (flags & RI_KEY_E0) != 0;
    let e1 = (flags & RI_KEY_E1) != 0;

    if is_up {
        Some(RawKeyEvent::Up {
            vk,
            make_code: raw.MakeCode,
            e0,
            e1,
        })
    } else {
        Some(RawKeyEvent::Down {
            vk,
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
    /// Sends [`InputEvent::SaveKey`] on a press of the save key, [`InputEvent::LongKey`] on a
    /// press of the long key and [`InputEvent::BookmarkKey`] on a press of the mark key
    /// ([`ChordMatcher`]), and [`InputEvent::TalkDown`] and [`InputEvent::TalkUp`] at the edges
    /// of the push-to-talk key. While that key is held, a check every 1 s closes it when its
    /// key-up was lost ([`ChordMatcher::check_talk`]). Reads the mouse only while a key is a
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
    /// The buffer of [`drain_raw_input`] (8-byte aligned): [`DRAIN_WORDS`] while the mouse is
    /// read, else empty, so a listener without a mouse key holds no buffer.
    drain: Vec<u64>,
    /// The timer of the stuck-key check runs ([`TALK_TIMER_ID`]): only while the push-to-talk
    /// key is held.
    talk_timer: bool,
    tx: Sender<InputEvent>,
}

/// Runs the timer of the stuck-key check while the push-to-talk key is held, and stops it
/// when the key is up.
fn sync_talk_timer(hwnd: HWND, state: &mut WndState) {
    let want = state.matcher.talk_held();
    if want == state.talk_timer {
        return;
    }
    if want {
        // SAFETY: `hwnd` is the window of this thread; the timer posts `WM_TIMER` to it.
        state.talk_timer = unsafe { SetTimer(Some(hwnd), TALK_TIMER_ID, TALK_CHECK_MS, None) } != 0;
    } else {
        // SAFETY: `hwnd` is the window of this thread, and the timer is its own.
        let _ = unsafe { KillTimer(Some(hwnd), TALK_TIMER_ID) };
        state.talk_timer = false;
    }
}

/// The stuck-key check: the key state of the main key of the push-to-talk key now.
fn talk_key_down(matcher: &ChordMatcher) -> bool {
    matcher.keys().talk_key().is_some_and(|chord| {
        // SAFETY: `GetAsyncKeyState` only reads the key state of the input desktop.
        let state = unsafe { GetAsyncKeyState(i32::from(chord.vk)) } as u16;
        state & 0x8000 != 0
    })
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
        Ok(()) => {
            state.mouse = want;
            state.drain = if want {
                vec![0; DRAIN_WORDS]
            } else {
                Vec::new()
            };
        }
        Err(err) => tracing::warn!(?err, want, "the mouse registration of the save key failed"),
    }
}

/// The modifier keys that are down now, from `GetAsyncKeyState` (the bits of
/// `ChordMatcher::sync_sides`). Read only at the press of a watched main key.
fn async_sides() -> u8 {
    SIDE_VKS.iter().enumerate().fold(0, |down, (i, &vk)| {
        // SAFETY: `GetAsyncKeyState` only reads the key state of the input desktop.
        let state = unsafe { GetAsyncKeyState(i32::from(vk)) } as u16;
        if state & 0x8000 != 0 {
            down | (1 << i)
        } else {
            down
        }
    })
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
        drain: Vec::new(),
        talk_timer: false,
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
        // `WM_INPUT` makes no character message, so it skips `TranslateMessage`.
        // SAFETY: `msg` was just filled by `GetMessageW`.
        unsafe {
            if msg.message != WM_INPUT {
                let _ = TranslateMessage(&msg);
            }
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
                let keys = HotkeyKeys::unpack(state.keys.load(Ordering::Acquire));
                // A held push-to-talk key whose key changed ends here, so the gate never
                // keeps a stale key-down.
                if let Some(role) = state.matcher.set_keys(keys) {
                    deliver(&state.tx, role);
                }
                sync_mouse(hwnd, state);
                sync_talk_timer(hwnd, state);
            }
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == TALK_TIMER_ID => {
            if let Some(state) = window_state(hwnd) {
                let key_down = talk_key_down(&state.matcher);
                if let Some(role) = state.matcher.check_talk(key_down) {
                    tracing::info!(
                        "the push-to-talk key reads up without its key-up: the mic closes"
                    );
                    deliver(&state.tx, role);
                }
                sync_talk_timer(hwnd, state);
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

/// Handles one `WM_INPUT`: its record (`GetRawInputData`). While the mouse is read, then the
/// records that queued up meanwhile ([`drain_raw_input`]), and a pause of
/// [`MOUSE_BATCH_PAUSE_MS`], so that the next wake finds a batch of records.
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
    if bytes != u32::MAX {
        let len = (bytes as usize).min(size_of::<RAWINPUT>());
        // SAFETY: `raw` is zeroed `RAWINPUT` memory of at least `len` bytes.
        unsafe {
            read_record(
                &mut state.matcher,
                raw.as_ptr().cast::<u8>(),
                len,
                &mut |role| deliver(&state.tx, role),
            )
        };
    }
    if state.mouse {
        drain_raw_input(state);
        // A fast mouse sends up to 8,000 records each second. Without the pause each record
        // wakes the thread on its own and the queue is empty after it; with it, the next wake
        // reads the records of the pause in one `GetRawInputBuffer` call (about 64 to 125
        // wakes each second). A press is then up to 8 to 16 ms late, which a clip does not
        // show. Without a mouse key the listener never pauses.
        // SAFETY: `Sleep` only suspends this thread.
        unsafe { Sleep(MOUSE_BATCH_PAUSE_MS) };
    }
    sync_talk_timer(hwnd, state);
}

/// Reads the queued Raw Input records with `GetRawInputBuffer`: one call for many records
/// (the records of the pause of [`handle_wm_input`]; [`DRAIN_WORDS`] holds about 85 ms of an
/// 8 kHz mouse). Calls again only after a full buffer, at most [`DRAIN_ROUNDS`] times.
fn drain_raw_input(state: &mut WndState) {
    let buffer_bytes = state.drain.len() * size_of::<u64>();
    for _ in 0..DRAIN_ROUNDS {
        let mut size = buffer_bytes as u32;
        // SAFETY: `state.drain` is an 8-byte aligned buffer of `size` bytes, as
        // `GetRawInputBuffer` requires on 64-bit Windows.
        let count = unsafe {
            GetRawInputBuffer(
                Some(state.drain.as_mut_ptr().cast::<RAWINPUT>()),
                &mut size,
                size_of::<RAWINPUTHEADER>() as u32,
            )
        };
        if count == 0 || count == u32::MAX {
            return;
        }
        let base = state.drain.as_ptr().cast::<u8>();
        let mut offset = 0usize;
        for _ in 0..count {
            if offset + size_of::<RAWINPUTHEADER>() > buffer_bytes {
                break;
            }
            // SAFETY: the header lies inside the buffer (checked above); `read_unaligned`
            // copies it.
            let header: RAWINPUTHEADER = unsafe { ptr::read_unaligned(base.add(offset).cast()) };
            let len = header.dwSize as usize;
            if len < size_of::<RAWINPUTHEADER>() || offset + len > buffer_bytes {
                break;
            }
            // SAFETY: the record of `len` bytes lies inside the buffer (checked above).
            unsafe {
                read_record(&mut state.matcher, base.add(offset), len, &mut |role| {
                    deliver(&state.tx, role)
                })
            };
            // `NEXTRAWINPUTBLOCK`: the next record starts at the next 8-byte boundary.
            offset = (offset + len).next_multiple_of(size_of::<u64>());
        }
        // Room for one more record: the queue is empty, another call would only give 0.
        if offset + size_of::<RAWINPUT>() <= buffer_bytes {
            return;
        }
    }
}

/// Feeds one Raw Input record of `len` bytes at `record` (a header, then a `RAWKEYBOARD` or a
/// `RAWMOUSE`) to `matcher`, and gives each key press or push-to-talk edge to `fired`. One
/// mouse record can give 2 (both side buttons in one report).
///
/// # Safety
///
/// `record` must point to `len` readable bytes.
unsafe fn read_record(
    matcher: &mut ChordMatcher,
    record: *const u8,
    len: usize,
    fired: &mut impl FnMut(KeyRole),
) {
    let header_len = size_of::<RAWINPUTHEADER>();
    // The time of the modifier key-downs (`ChordMatcher::sync_sides`): QPC in ms.
    let now_ms = (qpc_now().0 / 10_000).max(0) as u64;
    if len < header_len {
        return;
    }
    // SAFETY: the caller gives `len` readable bytes, and `len` covers the header.
    let header: RAWINPUTHEADER = unsafe { ptr::read_unaligned(record.cast()) };
    if header.dwType == RIM_TYPEKEYBOARD.0 {
        if len < header_len + size_of::<RAWKEYBOARD>() {
            return;
        }
        // SAFETY: the length check covers the payload, which starts right after the header.
        let keyboard: RAWKEYBOARD = unsafe { ptr::read_unaligned(record.add(header_len).cast()) };
        if let Some(role) = parse_raw_keyboard(&keyboard)
            .and_then(|event| matcher.feed_synced(event, now_ms, &mut async_sides))
        {
            fired(role);
        }
    } else if header.dwType == RIM_TYPEMOUSE.0 {
        if len < header_len + size_of::<RAWMOUSE>() {
            return;
        }
        // SAFETY: the length check covers the payload, which starts right after the header.
        let mouse: RAWMOUSE = unsafe { ptr::read_unaligned(record.add(header_len).cast()) };
        // SAFETY: the button union holds 2 plain integers that each bit pattern makes valid.
        let flags = unsafe { mouse.Anonymous.Anonymous.usButtonFlags };
        matcher.feed_mouse(flags, now_ms, &mut async_sides, fired);
    }
}

/// Sends the event of the press or the push-to-talk edge `role` with the QPC time now.
fn deliver(tx: &Sender<InputEvent>, role: KeyRole) {
    let time = qpc_now();
    let event = match role {
        KeyRole::Save => InputEvent::SaveKey { time },
        KeyRole::Long => InputEvent::LongKey { time },
        KeyRole::TalkDown => InputEvent::TalkDown { time },
        KeyRole::TalkUp => InputEvent::TalkUp { time },
        KeyRole::Bookmark => InputEvent::BookmarkKey { time },
    };
    if let Err(err) = tx.try_send(event) {
        tracing::debug!(?err, "could not deliver the key event");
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
        let mut m = ChordMatcher::new(HotkeyKeys {
            save,
            long: None,
            talk: None,
            bookmark: None,
        });
        let mut feed = |raw: RAWKEYBOARD| parse_raw_keyboard(&raw).and_then(|e| m.feed(e, 0));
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
            talk: None,
            bookmark: None,
        });
        let mut ctrl = raw_key(0x11, RI_KEY_E0);
        ctrl.MakeCode = 0x1D;
        assert_eq!(parse_raw_keyboard(&ctrl).and_then(|e| m.feed(e, 0)), None);
        let feed = |m: &mut ChordMatcher, raw: RAWKEYBOARD| {
            parse_raw_keyboard(&raw).and_then(|e| m.feed(e, 0))
        };
        assert_eq!(feed(&mut m, raw_key(0x2D, RI_KEY_E0)), Some(KeyRole::Save));
        assert_eq!(feed(&mut m, raw_key(0x2D, RI_KEY_E0)), None);
        assert_eq!(feed(&mut m, raw_key(0x2D, RI_KEY_E0 | RI_KEY_BREAK)), None);
        // Rebind to an E1 key (Pause = 0x13) as the long key.
        let _ = m.set_keys(HotkeyKeys {
            save: insert,
            long: Some(KeyChord::new(0x13, MOD_CTRL)),
            talk: None,
            bookmark: None,
        });
        assert_eq!(feed(&mut m, raw_key(0x13, RI_KEY_E1)), Some(KeyRole::Long));
        assert_eq!(feed(&mut m, raw_key(0x13, RI_KEY_E1)), None);
        assert_eq!(feed(&mut m, raw_key(0x13, RI_KEY_E1 | RI_KEY_BREAK)), None);
        assert_eq!(feed(&mut m, raw_key(0x13, RI_KEY_E1)), Some(KeyRole::Long));
    }

    #[test]
    fn ctrl_pause_arrives_as_vk_cancel_and_matches_ctrl_pause() {
        let mut cancel = raw_key(VK_CANCEL, RI_KEY_E0);
        cancel.MakeCode = 0x46;
        assert!(matches!(
            parse_raw_keyboard(&cancel),
            Some(RawKeyEvent::Down { vk: VK_PAUSE, .. })
        ));
        let mut m = ChordMatcher::new(HotkeyKeys {
            save: KeyChord::new(VK_PAUSE, MOD_CTRL),
            long: None,
            talk: None,
            bookmark: None,
        });
        let ctrl = parse_raw_keyboard(&raw_key(0x11, RI_KEY_MAKE)).unwrap();
        assert_eq!(m.feed(ctrl, 0), None);
        let pause = parse_raw_keyboard(&cancel).unwrap();
        assert_eq!(m.feed_synced(pause, 0, &mut || 1), Some(KeyRole::Save));
    }

    /// One record in the layout of `GetRawInputData` and `GetRawInputBuffer`: a header and a
    /// payload, read by `read_record` at any offset (no alignment needed). A mouse record with
    /// 2 side-button changes gives both roles.
    #[test]
    fn read_record_reads_keyboard_and_mouse_records_and_refuses_short_ones() {
        let mut m = ChordMatcher::new(HotkeyKeys {
            save: KeyChord::new(VK_F8, 0),
            long: Some(KeyChord::new(fn8_types::config::VK_XBUTTON2, 0)),
            talk: Some(KeyChord::new(fn8_types::config::VK_XBUTTON1, 0)),
            bookmark: None,
        });
        let header_len = size_of::<RAWINPUTHEADER>();
        let record = |kind: u32, payload: &[u8]| {
            let header = RAWINPUTHEADER {
                dwType: kind,
                dwSize: (header_len + payload.len()) as u32,
                ..RAWINPUTHEADER::default()
            };
            // An odd offset: the reader copies the fields, it never makes a reference.
            let mut bytes = vec![0u8; 1];
            // SAFETY: `RAWINPUTHEADER` is plain data of `header_len` bytes.
            bytes.extend_from_slice(unsafe {
                std::slice::from_raw_parts((&raw const header).cast::<u8>(), header_len)
            });
            bytes.extend_from_slice(payload);
            bytes
        };
        let key = raw_key(VK_F8, RI_KEY_MAKE);
        // SAFETY: `RAWKEYBOARD` is plain data.
        let key_bytes = unsafe {
            std::slice::from_raw_parts((&raw const key).cast::<u8>(), size_of::<RAWKEYBOARD>())
        };
        let f8 = record(RIM_TYPEKEYBOARD.0, key_bytes);
        let read = |m: &mut ChordMatcher, bytes: &[u8], len: usize| {
            assert!(len < bytes.len());
            let mut roles = Vec::new();
            // SAFETY: `bytes[1..]` holds at least `len` readable bytes (asserted above).
            unsafe { read_record(m, bytes.as_ptr().add(1), len, &mut |role| roles.push(role)) };
            roles
        };
        assert!(read(&mut m, &f8, f8.len() - 2).is_empty(), "short record");
        assert_eq!(read(&mut m, &f8, f8.len() - 1), [KeyRole::Save]);
        // Mouse records built in zeroed bytes (no padding read).
        let mouse = |flags: u16| {
            let mut mouse_bytes = [0u8; size_of::<RAWMOUSE>()];
            let flags_at = std::mem::offset_of!(RAWMOUSE, Anonymous);
            mouse_bytes[flags_at..flags_at + 2].copy_from_slice(&flags.to_le_bytes());
            record(RIM_TYPEMOUSE.0, &mouse_bytes)
        };
        // RI_MOUSE_BUTTON_4_DOWN: push to talk opens.
        let open = mouse(0x0040);
        assert_eq!(read(&mut m, &open, open.len() - 1), [KeyRole::TalkDown]);
        // RI_MOUSE_BUTTON_4_UP | RI_MOUSE_BUTTON_5_DOWN: push to talk closes and the long key fires.
        let both = mouse(0x0080 | 0x0100);
        assert_eq!(
            read(&mut m, &both, both.len() - 1),
            [KeyRole::TalkUp, KeyRole::Long]
        );
    }

    /// The CPU cost of the listener thread while it reads the mouse: with a side button bound,
    /// 10 s of mouse movement (move the mouse fast the whole time, an 8 kHz mouse at best) cost
    /// the thread less than 50 ms of CPU time: under 0.5% of one core. Needs real mouse
    /// movement, so the owner runs it:
    /// `cargo test -p fn8-input live_mouse_listener_cpu -- --ignored --nocapture`.
    ///
    /// It counts CPU cycles (`QueryThreadCycleTime`), not `GetThreadTimes`: Windows charges
    /// `GetThreadTimes` in whole clock ticks to the thread that runs at the tick, and a thread
    /// that wakes right after a tick and sleeps again within microseconds reads as 0. A busy
    /// spin of this thread for 200 ms converts cycles to time.
    #[test]
    #[ignore = "live: needs 10 s of real mouse movement"]
    fn live_mouse_listener_cpu_stays_under_the_limit() {
        use std::os::windows::io::AsRawHandle;

        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::System::Threading::GetCurrentThread;
        use windows::Win32::System::WindowsProgramming::QueryThreadCycleTime;

        const RUN: Duration = Duration::from_secs(10);
        const LIMIT: Duration = Duration::from_millis(50);
        let cycles = |handle: HANDLE| {
            let mut count = 0u64;
            // SAFETY: `handle` is a live thread handle (the listener thread, or the pseudo
            // handle of this thread); `count` is a valid `u64` output.
            unsafe { QueryThreadCycleTime(handle, &mut count) }.expect("QueryThreadCycleTime");
            count
        };
        // Cycles per second of this PC: 200 ms of busy spin on this thread.
        // SAFETY: `GetCurrentThread` returns a pseudo handle that needs no close.
        let me = unsafe { GetCurrentThread() };
        let spin = Duration::from_millis(200);
        let (start, c0) = (Instant::now(), cycles(me));
        while start.elapsed() < spin {
            std::hint::spin_loop();
        }
        let per_second = (cycles(me) - c0) as f64 / start.elapsed().as_secs_f64();

        let (tx, _rx) = crossbeam_channel::unbounded();
        let keys = HotkeyKeys {
            save: KeyChord::new(VK_F8, 0),
            long: Some(KeyChord::new(fn8_types::config::VK_XBUTTON1, 0)),
            talk: None,
            bookmark: None,
        };
        let listener = HotkeyListener::start(keys, tx).expect("HotkeyListener must start");
        let thread = HANDLE(
            listener
                .thread
                .as_ref()
                .expect("the listener runs")
                .as_raw_handle(),
        );
        println!("Move the mouse fast for 10 s now.");
        let before = cycles(thread);
        std::thread::sleep(RUN);
        let used = Duration::from_secs_f64((cycles(thread) - before) as f64 / per_second);
        listener.stop();
        println!(
            "listener CPU over {RUN:?} of mouse movement: {used:?} (limit {LIMIT:?}, {per_second:.0} cycles/s)"
        );
        assert!(
            used < LIMIT,
            "the listener used {used:?} of CPU, limit {LIMIT:?}"
        );
    }

    #[test]
    #[ignore = "live Windows Raw Input test; run with --ignored"]
    fn live_hotkey_listener_starts() {
        let (tx, rx) = crossbeam_channel::bounded(16);
        let started = Instant::now();
        let keys = HotkeyKeys {
            save: KeyChord::new(VK_F8, 0),
            long: None,
            talk: None,
            bookmark: None,
        };
        let listener = HotkeyListener::start(keys, tx).expect("HotkeyListener must start");
        // A mouse side button: the listener reads the mouse, then stops again.
        let mouse = HotkeyKeys {
            save: KeyChord::new(VK_F8, 0),
            long: Some(KeyChord::new(fn8_types::config::VK_XBUTTON1, 0)),
            talk: None,
            bookmark: None,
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
