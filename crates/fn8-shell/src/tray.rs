//! System tray icon, context menu, and 1-second save flash for the recorder.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Once};

use crossbeam_channel::Sender;
use fn8_types::events::RecorderState;
use muda::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIconFromResourceEx, CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_USERDATA,
    GetSystemMetrics, GetWindowLongPtrW, HWND_MESSAGE, KillTimer, LR_DEFAULTCOLOR, RegisterClassW,
    SM_CXSMICON, SM_CYSMICON, SetTimer, SetWindowLongPtrW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_TIMER,
    WNDCLASSW,
};
use windows::core::{PCWSTR, w};

use crate::error::ShellError;

/// Duration of the saving-icon flash in milliseconds.
const FLASH_DURATION_MS: u32 = 1_000;

/// Win32 timer identifier used on the hidden message-only window for `Tray::flash`.
const FLASH_TIMER_ID: usize = 1;

const MENU_ID_STATUS: &str = "fn8.status";
const MENU_ID_SAVE_NOW: &str = "fn8.save_now";
const MENU_ID_TOGGLE_BUFFER: &str = "fn8.toggle_buffer";
const MENU_ID_OPEN_LIBRARY: &str = "fn8.open_library";
const MENU_ID_OPEN_SETTINGS: &str = "fn8.open_settings";
const MENU_ID_QUIT: &str = "fn8.quit";

const TIMER_WINDOW_CLASS: PCWSTR = w!("fn8_shell_tray_timer");

/// Embedded ICO file bytes for each [`RecorderState`].
#[derive(Clone, Copy, Debug)]
pub struct TrayIcons {
    /// Icon shown when the buffer is off and no game starts it (an empty frame).
    pub off: &'static [u8],
    /// Icon shown while the buffer is off and fn8 waits for a game (the 4 corners of `off`).
    pub auto: &'static [u8],
    /// Icon shown while the buffer is active (green dot).
    pub buffering: &'static [u8],
    /// Icon shown briefly during a clip save flash (white).
    pub saving: &'static [u8],
    /// Icon shown when the recorder is in an error state (red).
    pub error: &'static [u8],
}

impl TrayIcons {
    /// Returns the ICO bytes corresponding to `state`.
    pub const fn for_state(&self, state: RecorderState) -> &'static [u8] {
        match state {
            RecorderState::Off => self.off,
            RecorderState::Buffering => self.buffering,
            RecorderState::Saving => self.saving,
            RecorderState::Error => self.error,
        }
    }
}

/// Commands sent from the tray context menu to the recorder.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TrayCommand {
    /// Save a clip immediately ("Save clip (F8)").
    SaveNow,
    /// Toggle buffering on or off ("Buffer on").
    ToggleBuffer,
    /// Launch or focus the clip library UI ("Open library").
    OpenLibrary,
    /// Launch or focus the settings UI ("Settings").
    OpenSettings,
    /// Exit the recorder ("Quit").
    Quit,
}

/// One image directory entry parsed from a Windows `.ico` file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IcoEntry {
    /// Width in pixels (1 to 256).
    pub width: u32,
    /// Height in pixels (1 to 256).
    pub height: u32,
    /// Color depth in bits per pixel (may be 0 when inferred from PNG/DIB header).
    pub bit_count: u16,
    /// Byte offset of the image payload inside the `.ico` buffer.
    pub offset: usize,
    /// Byte length of the image payload.
    pub len: usize,
}

/// Parses the `ICONDIR` header and `ICONDIRENTRY` table of a Windows `.ico` file.
pub fn parse_ico_entries(ico: &[u8]) -> Result<Vec<IcoEntry>, ShellError> {
    if ico.len() < 6 {
        return Err(ShellError::InvalidIcon(
            "ICO data is shorter than the 6-byte header".into(),
        ));
    }
    let reserved = u16::from_le_bytes([ico[0], ico[1]]);
    let resource_type = u16::from_le_bytes([ico[2], ico[3]]);
    let count = usize::from(u16::from_le_bytes([ico[4], ico[5]]));

    if reserved != 0 || resource_type != 1 {
        return Err(ShellError::InvalidIcon(format!(
            "unexpected ICO header (reserved={reserved}, type={resource_type})"
        )));
    }
    if count == 0 {
        return Err(ShellError::InvalidIcon("ICO contains no images".into()));
    }

    let table_end = 6usize
        .checked_add(count.saturating_mul(16))
        .ok_or_else(|| ShellError::InvalidIcon("ICO directory size overflow".into()))?;
    if table_end > ico.len() {
        return Err(ShellError::InvalidIcon(
            "ICO directory extends past end of buffer".into(),
        ));
    }

    let mut entries = Vec::with_capacity(count);
    for i in 0..count {
        let base = 6 + i * 16;
        let width = if ico[base] == 0 {
            256
        } else {
            u32::from(ico[base])
        };
        let height = if ico[base + 1] == 0 {
            256
        } else {
            u32::from(ico[base + 1])
        };
        let bit_count = u16::from_le_bytes([ico[base + 6], ico[base + 7]]);
        let len = u32::from_le_bytes([ico[base + 8], ico[base + 9], ico[base + 10], ico[base + 11]])
            as usize;
        let offset = u32::from_le_bytes([
            ico[base + 12],
            ico[base + 13],
            ico[base + 14],
            ico[base + 15],
        ]) as usize;

        if len == 0 {
            return Err(ShellError::InvalidIcon(format!(
                "ICO entry {i} has zero length"
            )));
        }
        let end = offset
            .checked_add(len)
            .ok_or_else(|| ShellError::InvalidIcon(format!("ICO entry {i} offset overflow")))?;
        if end > ico.len() {
            return Err(ShellError::InvalidIcon(format!(
                "ICO entry {i} extends past end of buffer"
            )));
        }

        entries.push(IcoEntry {
            width,
            height,
            bit_count,
            offset,
            len,
        });
    }

    Ok(entries)
}

/// Selects the best ICO image entry for a square tray icon of `target_size` pixels.
///
/// Prefers the closest size, preferring downscaling (`>= target_size`) over upscaling on a tie,
/// and preferring higher bit depth when sizes match.
pub fn select_best_ico_entry(entries: &[IcoEntry], target_size: u32) -> Option<&IcoEntry> {
    entries.iter().min_by_key(|entry| {
        let size = entry.width.min(entry.height);
        let diff = size.abs_diff(target_size);
        let smaller_penalty = u8::from(size < target_size);
        let bpp_rank = u16::MAX - entry.bit_count;
        (diff, smaller_penalty, bpp_rank)
    })
}

/// Maps a tray menu item ID string to its corresponding [`TrayCommand`].
pub(crate) fn menu_id_to_command(id: &str) -> Option<TrayCommand> {
    match id {
        MENU_ID_SAVE_NOW => Some(TrayCommand::SaveNow),
        MENU_ID_TOGGLE_BUFFER => Some(TrayCommand::ToggleBuffer),
        MENU_ID_OPEN_LIBRARY => Some(TrayCommand::OpenLibrary),
        MENU_ID_OPEN_SETTINGS => Some(TrayCommand::OpenSettings),
        MENU_ID_QUIT => Some(TrayCommand::Quit),
        _ => None,
    }
}

/// Default status line label when a caller passes an empty tooltip.
pub(crate) const fn default_status_text(state: RecorderState) -> &'static str {
    match state {
        RecorderState::Off => "Off",
        RecorderState::Buffering => "Buffering",
        RecorderState::Saving => "Saving clip...",
        RecorderState::Error => "Error",
    }
}

/// Returns whether the "Buffer on" menu check item should be checked for `state`.
pub(crate) const fn is_buffer_checked(state: RecorderState) -> bool {
    matches!(state, RecorderState::Buffering | RecorderState::Saving)
}

fn load_icon_from_ico(ico: &[u8]) -> Result<Icon, ShellError> {
    let entries = parse_ico_entries(ico)?;

    // SAFETY: `GetSystemMetrics` is a thread-safe Win32 query with no pointer arguments.
    let cx = unsafe { GetSystemMetrics(SM_CXSMICON) };
    // SAFETY: `GetSystemMetrics` is a thread-safe Win32 query with no pointer arguments.
    let cy = unsafe { GetSystemMetrics(SM_CYSMICON) };
    let desired_w = if cx > 0 { cx } else { 16 };
    let desired_h = if cy > 0 { cy } else { 16 };
    let target = desired_w.max(desired_h) as u32;

    let entry = select_best_ico_entry(&entries, target)
        .ok_or_else(|| ShellError::InvalidIcon("ICO contains no selectable image".into()))?;
    let image_bytes = &ico[entry.offset..entry.offset + entry.len];

    // SAFETY: `image_bytes` is a validated slice from the `.ico` buffer. Version `0x00030000`
    // is the standard Win32 icon format version required by `CreateIconFromResourceEx`.
    // The returned `HICON` is immediately transferred to `tray_icon::Icon::from_handle`, which
    // owns the handle and calls `DestroyIcon` on drop.
    let hicon = unsafe {
        CreateIconFromResourceEx(
            image_bytes,
            true,
            0x0003_0000,
            desired_w,
            desired_h,
            LR_DEFAULTCOLOR,
        )
    }?;

    Ok(Icon::from_handle(hicon.0 as isize))
}

struct DecodedIcons {
    off: Icon,
    auto: Icon,
    buffering: Icon,
    saving: Icon,
    error: Icon,
}

impl DecodedIcons {
    fn from_bytes(icons: TrayIcons) -> Result<Self, ShellError> {
        Ok(Self {
            off: load_icon_from_ico(icons.off)?,
            auto: load_icon_from_ico(icons.auto)?,
            buffering: load_icon_from_ico(icons.buffering)?,
            saving: load_icon_from_ico(icons.saving)?,
            error: load_icon_from_ico(icons.error)?,
        })
    }

    /// The icon of `state`; `auto` selects the icon of `Auto` for an `Off`.
    fn for_state(&self, state: RecorderState, auto: bool) -> Icon {
        match state {
            RecorderState::Off if auto => self.auto.clone(),
            RecorderState::Off => self.off.clone(),
            RecorderState::Buffering => self.buffering.clone(),
            RecorderState::Saving => self.saving.clone(),
            RecorderState::Error => self.error.clone(),
        }
    }
}

struct TrayState {
    tray_icon: TrayIcon,
    icons: DecodedIcons,
    status_item: MenuItem,
    buffer_item: CheckMenuItem,
    current_state: RecorderState,
    /// The steady `Off` is the state `Auto`: fn8 waits for a game.
    auto: bool,
}

impl TrayState {
    fn apply_icon(&self, state: RecorderState) {
        if let Err(err) = self
            .tray_icon
            .set_icon(Some(self.icons.for_state(state, self.auto)))
        {
            tracing::warn!(%err, ?state, "failed to update tray icon");
        }
    }
}

fn ensure_timer_window_class(hinstance: HINSTANCE) {
    static REGISTER: Once = Once::new();
    REGISTER.call_once(|| {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(timer_wnd_proc),
            hInstance: hinstance,
            lpszClassName: TIMER_WINDOW_CLASS,
            ..Default::default()
        };
        // SAFETY: `wc` is a valid `WNDCLASSW` with a static class name and `extern "system"` wndproc.
        unsafe {
            let _ = RegisterClassW(&wc);
        }
    });
}

fn create_timer_window(
    state: &Rc<RefCell<TrayState>>,
) -> Result<(HWND, *mut Rc<RefCell<TrayState>>), ShellError> {
    // SAFETY: Passing `None` returns the current executable's module handle without incrementing
    // any reference count.
    let hmodule = unsafe { GetModuleHandleW(None) }?;
    let hinstance = HINSTANCE(hmodule.0);
    ensure_timer_window_class(hinstance);

    // SAFETY: Creates a hidden message-only window (`HWND_MESSAGE`) on the current thread for
    // receiving `WM_TIMER` callbacks inside the recorder's Win32 message loop.
    let hwnd = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            TIMER_WINDOW_CLASS,
            PCWSTR::null(),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(hinstance),
            None,
        )
    }?;

    let ctx_ptr = Box::into_raw(Box::new(Rc::clone(state)));
    // SAFETY: `hwnd` was just created on this thread; storing `ctx_ptr` in `GWLP_USERDATA` lets
    // `timer_wnd_proc` restore the icon on `WM_TIMER`. `Drop` clears `GWLP_USERDATA` and reclaims
    // `ctx_ptr` before calling `DestroyWindow`.
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, ctx_ptr as isize);
    }

    Ok((hwnd, ctx_ptr))
}

unsafe extern "system" fn timer_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_TIMER && wparam.0 == FLASH_TIMER_ID {
        // SAFETY: `hwnd` is our message-only timer window; stopping the one-shot timer is valid.
        let _ = unsafe { KillTimer(Some(hwnd), FLASH_TIMER_ID) };

        // SAFETY: `GWLP_USERDATA` is either 0 (during teardown) or a valid pointer to a boxed
        // `Rc<RefCell<TrayState>>` living on this same thread.
        let raw = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) };
        if raw != 0 {
            // SAFETY: `raw` is non-null and owned by `Tray` on this thread until `Drop` zeroes
            // `GWLP_USERDATA`.
            let state_rc = unsafe { &*(raw as *const Rc<RefCell<TrayState>>) };
            if let Ok(state) = state_rc.try_borrow() {
                state.apply_icon(state.current_state);
            }
        }
        return LRESULT(0);
    }

    // SAFETY: Standard Win32 default message processing for unhandled messages.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// System tray icon and native menu for the fn8 recorder.
///
/// Must be created and used on the recorder main thread that runs a Win32 message loop.
pub struct Tray {
    state: Rc<RefCell<TrayState>>,
    timer_hwnd: HWND,
    timer_ctx_ptr: *mut Rc<RefCell<TrayState>>,
}

impl Tray {
    /// Creates the system tray icon and context menu on the current thread.
    ///
    /// Menu selections are forwarded to `tx` as [`TrayCommand`] values.
    pub fn new(icons: TrayIcons, tx: Sender<TrayCommand>) -> Result<Self, ShellError> {
        let decoded = DecodedIcons::from_bytes(icons)?;

        let status_item = MenuItem::with_id(
            MENU_ID_STATUS,
            default_status_text(RecorderState::Off),
            false,
            None,
        );
        let save_item = MenuItem::with_id(MENU_ID_SAVE_NOW, "Save clip (F8)", true, None);
        let buffer_item =
            CheckMenuItem::with_id(MENU_ID_TOGGLE_BUFFER, "Buffer on", true, false, None);
        let open_library_item = MenuItem::with_id(MENU_ID_OPEN_LIBRARY, "Open library", true, None);
        let settings_item = MenuItem::with_id(MENU_ID_OPEN_SETTINGS, "Settings", true, None);
        let quit_item = MenuItem::with_id(MENU_ID_QUIT, "Quit", true, None);

        let menu = Menu::new();
        menu.append(&status_item)?;
        menu.append(&PredefinedMenuItem::separator())?;
        menu.append(&save_item)?;
        menu.append(&buffer_item)?;
        menu.append(&PredefinedMenuItem::separator())?;
        menu.append(&open_library_item)?;
        menu.append(&settings_item)?;
        menu.append(&PredefinedMenuItem::separator())?;
        menu.append(&quit_item)?;

        let tray_icon = TrayIconBuilder::new()
            .with_icon(decoded.for_state(RecorderState::Off, false))
            .with_tooltip(default_status_text(RecorderState::Off))
            .with_menu(Box::new(menu))
            .build()?;

        let state = Rc::new(RefCell::new(TrayState {
            tray_icon,
            icons: decoded,
            status_item,
            buffer_item,
            current_state: RecorderState::Off,
            auto: false,
        }));

        let (timer_hwnd, timer_ctx_ptr) = create_timer_window(&state)?;

        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            if let Some(cmd) = menu_id_to_command(event.id.as_ref())
                && let Err(err) = tx.send(cmd)
            {
                tracing::debug!(%err, ?cmd, "tray command receiver dropped");
            }
        })));

        Ok(Self {
            state,
            timer_hwnd,
            timer_ctx_ptr,
        })
    }

    /// Updates the tray icon, tooltip, status line, and "Buffer on" check state. `auto`: an
    /// `Off` shows the icon of `Auto` (fn8 waits for a game).
    ///
    /// Cancels any active save flash so the new state is shown immediately.
    pub fn set_state(&self, state: RecorderState, auto: bool, tooltip: &str) {
        // SAFETY: `self.timer_hwnd` is a valid window owned by `self` on this thread.
        let _ = unsafe { KillTimer(Some(self.timer_hwnd), FLASH_TIMER_ID) };

        let mut inner = self.state.borrow_mut();
        inner.current_state = state;
        inner.auto = auto;
        inner.apply_icon(state);

        let label = if tooltip.is_empty() {
            default_status_text(state)
        } else {
            tooltip
        };

        if let Err(err) = inner.tray_icon.set_tooltip(Some(label)) {
            tracing::warn!(%err, "failed to update tray tooltip");
        }
        inner.status_item.set_text(label);
        inner.buffer_item.set_checked(is_buffer_checked(state));
    }

    /// Briefly shows the saving icon for about 1 second, then restores the previous state icon.
    pub fn flash(&self) {
        {
            let inner = self.state.borrow();
            inner.apply_icon(RecorderState::Saving);
        }

        // SAFETY: `self.timer_hwnd` is a valid window owned by `self` on this thread. Calling
        // `SetTimer` with the same `FLASH_TIMER_ID` resets any existing flash timer to 1 second.
        let timer_id = unsafe {
            SetTimer(
                Some(self.timer_hwnd),
                FLASH_TIMER_ID,
                FLASH_DURATION_MS,
                None,
            )
        };
        if timer_id == 0 {
            tracing::warn!("SetTimer failed for tray flash");
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        MenuEvent::set_event_handler(None);

        // SAFETY: `self.timer_hwnd` is owned by `self` on this thread. Clear `GWLP_USERDATA` and
        // kill the timer before destroying the window and reclaiming `self.timer_ctx_ptr`.
        unsafe {
            let _ = KillTimer(Some(self.timer_hwnd), FLASH_TIMER_ID);
            SetWindowLongPtrW(self.timer_hwnd, GWLP_USERDATA, 0);
            let _ = DestroyWindow(self.timer_hwnd);
            drop(Box::from_raw(self.timer_ctx_ptr));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_ico(entries: &[(u8, u8, u16, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        // ICONDIR header: reserved=0, type=1, count
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());

        let mut offset = 6 + entries.len() * 16;
        for &(w, h, bpp, payload) in entries {
            out.push(w);
            out.push(h);
            out.push(0); // color count
            out.push(0); // reserved
            out.extend_from_slice(&1u16.to_le_bytes()); // planes
            out.extend_from_slice(&bpp.to_le_bytes());
            out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
            out.extend_from_slice(&(offset as u32).to_le_bytes());
            offset += payload.len();
        }

        for &(_, _, _, payload) in entries {
            out.extend_from_slice(payload);
        }
        out
    }

    #[test]
    fn ico_parser_reads_multi_size_directory_and_selects_best_entry() {
        let img16 = [1u8; 8];
        let img32_low = [2u8; 12];
        let img32_hi = [3u8; 16];
        let img256 = [4u8; 20];

        let ico = make_ico(&[
            (16, 16, 32, &img16),
            (32, 32, 8, &img32_low),
            (32, 32, 32, &img32_hi),
            (0, 0, 32, &img256), // 0 means 256x256 in ICO format
        ]);

        let parsed = parse_ico_entries(&ico).unwrap();
        assert_eq!(parsed.len(), 4);
        assert_eq!(parsed[0].width, 16);
        assert_eq!(parsed[3].width, 256);
        assert_eq!(parsed[3].height, 256);

        // Exact match for 16px.
        let best16 = select_best_ico_entry(&parsed, 16).unwrap();
        assert_eq!(best16.width, 16);
        assert_eq!(&ico[best16.offset..best16.offset + best16.len], &img16);

        // Exact match for 32px prefers higher bit depth (32bpp over 8bpp).
        let best32 = select_best_ico_entry(&parsed, 32).unwrap();
        assert_eq!(best32.width, 32);
        assert_eq!(best32.bit_count, 32);
        assert_eq!(&ico[best32.offset..best32.offset + best32.len], &img32_hi);

        // Midpoint target (24px) prefers downscaling 32px over upscaling 16px.
        let best24 = select_best_ico_entry(&parsed, 24).unwrap();
        assert_eq!(best24.width, 32);
        assert_eq!(best24.bit_count, 32);
    }

    #[test]
    fn ico_parser_rejects_invalid_headers_and_truncated_data() {
        assert!(matches!(
            parse_ico_entries(&[0, 0, 1]),
            Err(ShellError::InvalidIcon(_))
        ));
        // Cursor type (2) instead of icon (1).
        assert!(matches!(
            parse_ico_entries(&[0, 0, 2, 0, 1, 0]),
            Err(ShellError::InvalidIcon(_))
        ));
        // Zero entries.
        assert!(matches!(
            parse_ico_entries(&[0, 0, 1, 0, 0, 0]),
            Err(ShellError::InvalidIcon(_))
        ));
        // Truncated payload.
        let valid = make_ico(&[(16, 16, 32, &[0xAA; 10])]);
        assert!(matches!(
            parse_ico_entries(&valid[..valid.len() - 1]),
            Err(ShellError::InvalidIcon(_))
        ));
    }

    #[test]
    fn menu_ids_map_to_expected_tray_commands() {
        assert_eq!(
            menu_id_to_command(MENU_ID_SAVE_NOW),
            Some(TrayCommand::SaveNow)
        );
        assert_eq!(
            menu_id_to_command(MENU_ID_TOGGLE_BUFFER),
            Some(TrayCommand::ToggleBuffer)
        );
        assert_eq!(
            menu_id_to_command(MENU_ID_OPEN_LIBRARY),
            Some(TrayCommand::OpenLibrary)
        );
        assert_eq!(
            menu_id_to_command(MENU_ID_OPEN_SETTINGS),
            Some(TrayCommand::OpenSettings)
        );
        assert_eq!(menu_id_to_command(MENU_ID_QUIT), Some(TrayCommand::Quit));
        assert_eq!(menu_id_to_command(MENU_ID_STATUS), None);
        assert_eq!(menu_id_to_command("unknown"), None);
    }

    #[test]
    fn state_helpers_match_recorder_states() {
        static OFF: [u8; 1] = [1];
        static BUF: [u8; 1] = [2];
        static SAV: [u8; 1] = [3];
        static ERR: [u8; 1] = [4];
        let icons = TrayIcons {
            off: &OFF,
            auto: &OFF,
            buffering: &BUF,
            saving: &SAV,
            error: &ERR,
        };
        assert_eq!(icons.for_state(RecorderState::Off), &OFF);
        assert_eq!(icons.for_state(RecorderState::Buffering), &BUF);
        assert_eq!(icons.for_state(RecorderState::Saving), &SAV);
        assert_eq!(icons.for_state(RecorderState::Error), &ERR);

        assert!(!is_buffer_checked(RecorderState::Off));
        assert!(is_buffer_checked(RecorderState::Buffering));
        assert!(is_buffer_checked(RecorderState::Saving));
        assert!(!is_buffer_checked(RecorderState::Error));

        assert_eq!(default_status_text(RecorderState::Off), "Off");
        assert_eq!(default_status_text(RecorderState::Buffering), "Buffering");
        assert_eq!(default_status_text(RecorderState::Saving), "Saving clip...");
        assert_eq!(default_status_text(RecorderState::Error), "Error");
    }
}
