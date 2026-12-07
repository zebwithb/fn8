//! System tray icon, context menu, and 1-second save flash for the recorder.
//!
//! The menu is [`MENU`] (`design/v2/spec.md` section 21.8): the title `fn8`, `Open fn8` (the
//! default item, bold), the group `Buffer` with the radio items `Off`, `Auto` and `On`,
//! `Settings`, `Restart` and `Exit`. While `Save highlights` is on, the gray line of the
//! highlights ([`MenuLine::Highlights`], section 20.9) is line 2, below the title
//! ([`menu_lines`], [`Tray::set_highlights_line`]). A left click and a double click on the icon
//! send [`TrayCommand::OpenApp`]; a right click opens the menu.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Once};

use crossbeam_channel::Sender;
use fn8_types::events::RecorderState;
use muda::{CheckMenuItem, ContextMenu, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIconFromResourceEx, CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_USERDATA,
    GetSystemMetrics, GetWindowLongPtrW, HMENU, HWND_MESSAGE, KillTimer, LR_DEFAULTCOLOR,
    MENUITEMINFOW, MFT_RADIOCHECK, MIIM_FTYPE, RegisterClassW, SM_CXSMICON, SM_CYSMICON,
    SetMenuDefaultItem, SetMenuItemInfoW, SetTimer, SetWindowLongPtrW, WINDOW_EX_STYLE,
    WINDOW_STYLE, WM_TIMER, WNDCLASSW,
};
use windows::core::{PCWSTR, w};

use crate::error::ShellError;

/// Duration of the saving-icon flash in milliseconds.
const FLASH_DURATION_MS: u32 = 1_000;

/// Win32 timer identifier used on the hidden message-only window for `Tray::flash`.
const FLASH_TIMER_ID: usize = 1;

/// The title of the menu: only the name. Long state text goes to the tooltip.
pub const MENU_TITLE: &str = "fn8";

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

pub use fn8_types::config::BufferMode;

/// Commands sent from the tray to the recorder.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TrayCommand {
    /// `Open fn8`, a left click or a double click on the icon: the window of `fn8-ui.exe`.
    OpenApp,
    /// `Off`, `Auto` or `On` under `Buffer`.
    SetBuffer(BufferMode),
    /// `Settings`: the window on Settings.
    OpenSettings,
    /// `Restart`: the recorder starts again; the window stays.
    Restart,
    /// `Exit`: the recorder and the window end.
    Exit,
}

/// One line of the tray menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuLine {
    /// A line that takes no click.
    Label(&'static str),
    /// The line of the highlights (`design/v2/spec.md` section 20.9): gray, no click. The
    /// recorder sets its text ([`Tray::set_highlights_line`]). It is line 2, below the title,
    /// only while `Save highlights` is on ([`menu_lines`]).
    Highlights,
    /// A separator line.
    Separator,
    /// An item that sends its command.
    Item {
        /// The ID of the menu item.
        id: &'static str,
        /// The text.
        text: &'static str,
        /// The command of a click.
        command: TrayCommand,
    },
    /// One of the 3 states of the buffer: it has a check mark while the buffer is in it.
    Mode {
        /// The ID of the menu item.
        id: &'static str,
        /// The text.
        text: &'static str,
        /// The state.
        mode: BufferMode,
    },
}

/// The tray menu, top first.
pub const MENU: [MenuLine; 12] = [
    MenuLine::Label(MENU_TITLE),
    MenuLine::Separator,
    MenuLine::Item {
        id: "fn8.open",
        text: "Open fn8",
        command: TrayCommand::OpenApp,
    },
    MenuLine::Separator,
    MenuLine::Label("Buffer"),
    MenuLine::Mode {
        id: "fn8.buffer.off",
        text: "Off",
        mode: BufferMode::Off,
    },
    MenuLine::Mode {
        id: "fn8.buffer.auto",
        text: "Auto",
        mode: BufferMode::Auto,
    },
    MenuLine::Mode {
        id: "fn8.buffer.on",
        text: "On",
        mode: BufferMode::On,
    },
    MenuLine::Separator,
    MenuLine::Item {
        id: "fn8.settings",
        text: "Settings",
        command: TrayCommand::OpenSettings,
    },
    MenuLine::Item {
        id: "fn8.restart",
        text: "Restart",
        command: TrayCommand::Restart,
    },
    MenuLine::Item {
        id: "fn8.exit",
        text: "Exit",
        command: TrayCommand::Exit,
    },
];

/// The lines of the menu, top first: [`MENU`], with the line of the highlights below the
/// title when `highlights` is true (`Save highlights` is on).
pub fn menu_lines(highlights: bool) -> Vec<MenuLine> {
    let mut lines = MENU.to_vec();
    if highlights {
        lines.insert(1, MenuLine::Highlights);
    }
    lines
}

/// The kinds of the items of `lines` that Windows gets by position: the positions of the
/// radio items (the group `Buffer`) and the position of the default item (`Open fn8`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuStyles {
    /// The positions of the radio items.
    pub radio: Vec<u32>,
    /// The position of the default item, which Windows draws bold.
    pub default: Option<u32>,
}

/// The positions of the radio items and of the default item in `lines`.
pub fn menu_styles(lines: &[MenuLine]) -> MenuStyles {
    let mut styles = MenuStyles {
        radio: Vec::new(),
        default: None,
    };
    for (position, line) in lines.iter().enumerate() {
        match line {
            MenuLine::Mode { .. } => styles.radio.push(position as u32),
            MenuLine::Item {
                command: TrayCommand::OpenApp,
                ..
            } => styles.default = Some(position as u32),
            _ => {}
        }
    }
    styles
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

/// The command of the menu item `id`: an item of [`MENU`], or `None`.
pub(crate) fn menu_id_to_command(id: &str) -> Option<TrayCommand> {
    MENU.iter().find_map(|line| match *line {
        MenuLine::Item {
            id: item, command, ..
        } if item == id => Some(command),
        MenuLine::Mode { id: item, mode, .. } if item == id => Some(TrayCommand::SetBuffer(mode)),
        _ => None,
    })
}

/// The command of a mouse event on the icon: a left click (on release) and a double click
/// open the app. Other buttons and moves send nothing; a right click opens the menu.
pub(crate) fn icon_event_command(event: &TrayIconEvent) -> Option<TrayCommand> {
    match event {
        TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        }
        | TrayIconEvent::DoubleClick {
            button: MouseButton::Left,
            ..
        } => Some(TrayCommand::OpenApp),
        _ => None,
    }
}

/// Default tooltip when a caller passes an empty tooltip.
pub(crate) const fn default_status_text(state: RecorderState) -> &'static str {
    match state {
        RecorderState::Off => "Off",
        RecorderState::Buffering => "Buffering",
        RecorderState::Saving => "Saving clip...",
        RecorderState::Error => "Error",
    }
}

/// Gives the menu of Windows the kinds of section 21.8 that `muda` has no word for: the items
/// of the group `Buffer` are radio items (a bullet, not a check mark), and `Open fn8` is the
/// default item (Windows draws it bold). The positions are those of `lines`, the lines that
/// the menu has now ([`menu_lines`]).
fn style_menu(hmenu: HMENU, lines: &[MenuLine]) {
    let styles = menu_styles(lines);
    for position in styles.radio {
        let info = MENUITEMINFOW {
            cbSize: size_of::<MENUITEMINFOW>() as u32,
            fMask: MIIM_FTYPE,
            fType: MFT_RADIOCHECK,
            ..Default::default()
        };
        // SAFETY: `hmenu` is the popup menu of `muda` that this thread made; `info` lives for
        // the call and sets only the type of the item at `position`.
        if let Err(err) = unsafe { SetMenuItemInfoW(hmenu, position, true, &info) } {
            tracing::warn!(%err, position, "cannot make the tray item a radio item");
        }
    }
    if let Some(position) = styles.default {
        // SAFETY: `hmenu` is the popup menu of `muda` on this thread; 1 = by position.
        if let Err(err) = unsafe { SetMenuDefaultItem(hmenu, position, 1) } {
            tracing::warn!(%err, "cannot make Open fn8 the default tray item");
        }
    }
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
    /// The items `Off`, `Auto` and `On`, with their state.
    modes: Vec<(BufferMode, CheckMenuItem)>,
    current_state: RecorderState,
    /// The steady `Off` is the state `Auto`: fn8 waits for a game.
    auto: bool,
    /// The menu, to add and remove the line of the highlights.
    menu: Menu,
    /// The line of the highlights while it shows.
    highlights: Option<MenuItem>,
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
    /// Creates the system tray icon and context menu ([`MENU`]) on the current thread.
    ///
    /// Menu selections and left clicks on the icon are forwarded to `tx` as [`TrayCommand`]
    /// values.
    pub fn new(icons: TrayIcons, tx: Sender<TrayCommand>) -> Result<Self, ShellError> {
        let decoded = DecodedIcons::from_bytes(icons)?;

        let menu = Menu::new();
        let mut modes = Vec::new();
        for line in MENU {
            match line {
                MenuLine::Label(text) => menu.append(&MenuItem::new(text, false, None))?,
                // Never in `MENU`: `Tray::set_highlights_line` adds it.
                MenuLine::Highlights => {}
                MenuLine::Separator => menu.append(&PredefinedMenuItem::separator())?,
                MenuLine::Item { id, text, .. } => {
                    menu.append(&MenuItem::with_id(id, text, true, None))?;
                }
                MenuLine::Mode { id, text, mode } => {
                    let item = CheckMenuItem::with_id(id, text, true, false, None);
                    menu.append(&item)?;
                    modes.push((mode, item));
                }
            }
        }
        style_menu(HMENU(menu.hpopupmenu() as *mut std::ffi::c_void), &MENU);

        let tray_icon = TrayIconBuilder::new()
            .with_icon(decoded.for_state(RecorderState::Off, false))
            .with_tooltip(default_status_text(RecorderState::Off))
            .with_menu(Box::new(menu.clone()))
            .with_menu_on_left_click(false)
            .build()?;

        let state = Rc::new(RefCell::new(TrayState {
            tray_icon,
            icons: decoded,
            modes,
            current_state: RecorderState::Off,
            auto: false,
            menu,
            highlights: None,
        }));

        let (timer_hwnd, timer_ctx_ptr) = create_timer_window(&state)?;

        let send = move |cmd: TrayCommand| {
            if let Err(err) = tx.send(cmd) {
                tracing::debug!(%err, ?cmd, "tray command receiver dropped");
            }
        };
        let menu_send = send.clone();
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            if let Some(cmd) = menu_id_to_command(event.id.as_ref()) {
                menu_send(cmd);
            }
        })));
        TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
            if let Some(cmd) = icon_event_command(&event) {
                send(cmd);
            }
        }));

        Ok(Self {
            state,
            timer_hwnd,
            timer_ctx_ptr,
        })
    }

    /// Updates the tray icon and the tooltip. `auto`: an `Off` shows the icon of `Auto` (fn8
    /// waits for a game). The menu title stays `fn8`.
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
    }

    /// Puts the check mark on the item of `mode` only. A click on a check item changes its
    /// mark by itself, so the caller sets the mode again after each command.
    pub fn set_buffer_mode(&self, mode: BufferMode) {
        for (item_mode, item) in &self.state.borrow().modes {
            item.set_checked(*item_mode == mode);
        }
    }

    /// Shows `text` as the line of the highlights (line 2 of the menu, gray, no click), or
    /// removes the line for `None` (`Save highlights` is off). The radio items and the default
    /// item get their kinds again at their new positions.
    pub fn set_highlights_line(&self, text: Option<&str>) {
        let mut guard = self.state.borrow_mut();
        let inner = &mut *guard;
        let changed = match (text, &inner.highlights) {
            (Some(text), Some(line)) => {
                line.set_text(text);
                false
            }
            (Some(text), None) => {
                let line = MenuItem::new(text, false, None);
                if let Err(err) = inner.menu.insert(&line, 1) {
                    tracing::warn!(%err, "cannot add the line of the highlights to the tray menu");
                    return;
                }
                inner.highlights = Some(line);
                true
            }
            (None, Some(line)) => {
                if let Err(err) = inner.menu.remove(line) {
                    tracing::warn!(%err, "cannot remove the line of the highlights");
                    return;
                }
                inner.highlights = None;
                true
            }
            (None, None) => false,
        };
        if changed {
            let lines = menu_lines(inner.highlights.is_some());
            style_menu(
                HMENU(inner.menu.hpopupmenu() as *mut std::ffi::c_void),
                &lines,
            );
        }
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
        TrayIconEvent::set_event_handler(None::<fn(TrayIconEvent)>);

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
    use tray_icon::TrayIconId;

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

    /// WP-R3, acceptance 5: the menu is exactly the list of the brief, in that order, the
    /// title is `fn8`, and each item sends its own command. No item opens a file.
    #[test]
    fn the_menu_has_the_title_fn8_and_the_items_of_the_brief_in_order() {
        let texts: Vec<&str> = MENU
            .iter()
            .filter_map(|line| match *line {
                MenuLine::Label(text)
                | MenuLine::Item { text, .. }
                | MenuLine::Mode { text, .. } => Some(text),
                MenuLine::Separator | MenuLine::Highlights => None,
            })
            .collect();
        assert_eq!(
            texts,
            [
                "fn8", "Open fn8", "Buffer", "Off", "Auto", "On", "Settings", "Restart", "Exit"
            ]
        );
        assert_eq!(MENU[0], MenuLine::Label(MENU_TITLE));
        assert_eq!(MENU_TITLE, "fn8");

        let commands: Vec<(&str, TrayCommand)> = MENU
            .iter()
            .filter_map(|line| match *line {
                MenuLine::Item { id, .. } | MenuLine::Mode { id, .. } => {
                    Some((id, menu_id_to_command(id).expect("each item has a command")))
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            commands,
            [
                ("fn8.open", TrayCommand::OpenApp),
                ("fn8.buffer.off", TrayCommand::SetBuffer(BufferMode::Off)),
                ("fn8.buffer.auto", TrayCommand::SetBuffer(BufferMode::Auto)),
                ("fn8.buffer.on", TrayCommand::SetBuffer(BufferMode::On)),
                ("fn8.settings", TrayCommand::OpenSettings),
                ("fn8.restart", TrayCommand::Restart),
                ("fn8.exit", TrayCommand::Exit),
            ]
        );
        assert_eq!(menu_id_to_command("fn8"), None);
        assert_eq!(menu_id_to_command("unknown"), None);
    }

    /// WP-AC7 (spec 21.8, row 2): the line of the highlights is line 2, below the title,
    /// only while `Save highlights` is on. Windows gets the kinds of the items by position,
    /// so the radio items and the default item move 1 place down with the line.
    #[test]
    fn the_line_of_the_highlights_is_line_2_and_the_kinds_follow_it() {
        let off = menu_lines(false);
        assert_eq!(off, MENU.to_vec());
        assert!(!off.contains(&MenuLine::Highlights));
        let styles = menu_styles(&off);
        assert_eq!(styles.default, Some(2));
        assert_eq!(styles.radio, [5, 6, 7]);
        assert_eq!(off[2], MENU[2]);

        let on = menu_lines(true);
        assert_eq!(on.len(), MENU.len() + 1);
        assert_eq!(on[0], MenuLine::Label(MENU_TITLE));
        assert_eq!(on[1], MenuLine::Highlights);
        assert_eq!(on[2..], MENU[1..]);
        let styles = menu_styles(&on);
        assert_eq!(styles.default, Some(3));
        assert!(matches!(
            on[3],
            MenuLine::Item {
                command: TrayCommand::OpenApp,
                ..
            }
        ));
        assert_eq!(styles.radio, [6, 7, 8]);
        for position in styles.radio {
            assert!(matches!(on[position as usize], MenuLine::Mode { .. }));
        }
    }

    /// A left click (on release) and a double click on the icon open the app. A right click
    /// and the press of a left click do not.
    #[test]
    fn a_left_click_and_a_double_click_open_the_app() {
        let click = |button, button_state| TrayIconEvent::Click {
            id: TrayIconId::new("fn8"),
            position: tray_icon::dpi::PhysicalPosition::new(0.0, 0.0),
            rect: tray_icon::Rect::default(),
            button,
            button_state,
        };
        let double = |button| TrayIconEvent::DoubleClick {
            id: TrayIconId::new("fn8"),
            position: tray_icon::dpi::PhysicalPosition::new(0.0, 0.0),
            rect: tray_icon::Rect::default(),
            button,
        };
        let open = Some(TrayCommand::OpenApp);
        assert_eq!(
            icon_event_command(&click(MouseButton::Left, MouseButtonState::Up)),
            open
        );
        assert_eq!(icon_event_command(&double(MouseButton::Left)), open);
        assert_eq!(
            icon_event_command(&click(MouseButton::Left, MouseButtonState::Down)),
            None
        );
        assert_eq!(
            icon_event_command(&click(MouseButton::Right, MouseButtonState::Up)),
            None
        );
        assert_eq!(icon_event_command(&double(MouseButton::Right)), None);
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

        assert_eq!(default_status_text(RecorderState::Off), "Off");
        assert_eq!(default_status_text(RecorderState::Buffering), "Buffering");
        assert_eq!(default_status_text(RecorderState::Saving), "Saving clip...");
        assert_eq!(default_status_text(RecorderState::Error), "Error");
    }
}
