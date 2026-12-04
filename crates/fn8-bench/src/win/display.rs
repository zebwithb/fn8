//! The primary display mode: save, compare, reset.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Graphics::Dxgi::IDXGISwapChain1;
use windows::Win32::Graphics::Gdi::{
    CDS_TYPE, ChangeDisplaySettingsExW, DEVMODEW, DISP_CHANGE_SUCCESSFUL, DM_BITSPERPEL,
    DM_DISPLAYFREQUENCY, DM_PELSHEIGHT, DM_PELSWIDTH, ENUM_CURRENT_SETTINGS,
    ENUM_DISPLAY_SETTINGS_MODE, ENUM_REGISTRY_SETTINGS, EnumDisplaySettingsW,
};
use windows::core::PCWSTR;

use crate::report::DisplayCheck;
use crate::restore::Restore;

/// A display mode of the primary display.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mode {
    pub width: u32,
    pub height: u32,
    pub refresh_hz: u32,
    pub bits: u32,
}

impl Mode {
    fn triple(self) -> (u32, u32, u32) {
        (self.width, self.height, self.refresh_hz)
    }
}

/// The mode before exclusive fullscreen. The emergency reset returns to it.
static SAVED: OnceLock<Mode> = OnceLock::new();
/// True while exclusive fullscreen may have changed the mode.
static ARMED: AtomicBool = AtomicBool::new(false);

fn read(which: ENUM_DISPLAY_SETTINGS_MODE) -> Option<Mode> {
    let mut dm = DEVMODEW {
        dmSize: size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };
    // SAFETY: `dm` is a valid DEVMODEW with dmSize set. A null name means the primary display.
    let ok = unsafe { EnumDisplaySettingsW(PCWSTR::null(), which, &mut dm) };
    ok.as_bool().then_some(Mode {
        width: dm.dmPelsWidth,
        height: dm.dmPelsHeight,
        refresh_hz: dm.dmDisplayFrequency,
        bits: dm.dmBitsPerPel,
    })
}

/// The current mode of the primary display.
pub fn current() -> Option<Mode> {
    read(ENUM_CURRENT_SETTINGS)
}

/// Saves the current mode and arms the emergency reset. Call before exclusive fullscreen.
pub fn arm() {
    if let Some(mode) = current() {
        let _ = SAVED.set(mode);
        ARMED.store(true, Ordering::SeqCst);
    }
}

/// Sets the primary display to the saved mode if exclusive fullscreen left it in another
/// mode. Safe from any thread: the panic hook, the console handler and the watchdog call it.
pub fn emergency_reset() {
    if !ARMED.load(Ordering::SeqCst) {
        return;
    }
    let (Some(saved), Some(now)) = (SAVED.get().copied(), current()) else {
        return;
    };
    if now == saved {
        return;
    }
    let dm = DEVMODEW {
        dmSize: size_of::<DEVMODEW>() as u16,
        dmFields: DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY | DM_BITSPERPEL,
        dmPelsWidth: saved.width,
        dmPelsHeight: saved.height,
        dmDisplayFrequency: saved.refresh_hz,
        dmBitsPerPel: saved.bits,
        ..Default::default()
    };
    // SAFETY: `dm` is a valid DEVMODEW. Flags 0 change the mode for this session only.
    let result =
        unsafe { ChangeDisplaySettingsExW(PCWSTR::null(), Some(&dm), None, CDS_TYPE(0), None) };
    if result != DISP_CHANGE_SUCCESSFUL {
        eprintln!("fn8-bench: display reset failed ({})", result.0);
    }
}

/// Leaves exclusive fullscreen, then checks the display mode.
pub struct ExclusiveRestore {
    pub swap_chain: IDXGISwapChain1,
}

impl Restore for ExclusiveRestore {
    fn restore(&mut self) {
        // SAFETY: leaving fullscreen is valid in any state of the swap chain.
        if let Err(e) = unsafe { self.swap_chain.SetFullscreenState(false, None) } {
            eprintln!("fn8-bench: SetFullscreenState(FALSE) failed: {e}");
        }
        emergency_reset();
        ARMED.store(false, Ordering::SeqCst);
    }
}

/// `--restore-display`: resets the primary display to its registry mode when the current
/// mode differs. A crashed exclusive run that the OS did not clean up leaves such a mode.
pub fn restore_display() -> Result<DisplayCheck, String> {
    let before = current().ok_or("cannot read the current display mode")?;
    let registry = read(ENUM_REGISTRY_SETTINGS).ok_or("cannot read the registry display mode")?;
    let reset = before.triple() != registry.triple();
    if reset {
        // SAFETY: a null mode with flags 0 returns every display to its registry mode.
        let result =
            unsafe { ChangeDisplaySettingsExW(PCWSTR::null(), None, None, CDS_TYPE(0), None) };
        if result != DISP_CHANGE_SUCCESSFUL {
            return Err(format!("ChangeDisplaySettingsExW failed ({})", result.0));
        }
    }
    Ok(DisplayCheck {
        before: before.triple(),
        registry: registry.triple(),
        reset,
    })
}
