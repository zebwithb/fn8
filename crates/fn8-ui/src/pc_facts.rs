//! The PC facts of the log export (`system.txt`): Windows version, GPUs with their driver
//! version, monitors with size and refresh rate, and the fn8 version. Also the Downloads
//! folder and the local time zone of the export. Each call reads only: no device opens, no
//! window shows.

use std::path::PathBuf;

use crate::log_export::Stamp;

/// The Windows version from the registry.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WindowsVersion {
    /// `ProductName`, for example `Windows 10 Pro` (Windows 11 also says 10 here).
    pub product: String,
    /// `DisplayVersion`, for example `24H2`.
    pub display_version: String,
    /// `CurrentBuild`, for example `26100`.
    pub build: String,
    /// `UBR`, the update number of the build.
    pub ubr: Option<u32>,
}

/// One graphics adapter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gpu {
    /// For example `NVIDIA GeForce RTX 4070`.
    pub name: String,
    /// The user-mode driver version, for example `32.0.15.6094`.
    pub driver: Option<String>,
    /// Dedicated video memory in bytes.
    pub memory: u64,
    /// True for a software adapter (Microsoft Basic Render Driver).
    pub software: bool,
}

/// One monitor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Monitor {
    /// The Windows device name, for example `\\.\DISPLAY1`.
    pub device: String,
    pub width: u32,
    pub height: u32,
    /// The refresh rate in Hz.
    pub hz: u32,
    /// The display scale in percent, for example 125.
    pub scale: u32,
    pub primary: bool,
}

/// The facts of `system.txt`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PcFacts {
    /// The fn8 version, for example `0.1.0 (abc1234)`.
    pub version: String,
    pub windows: Option<WindowsVersion>,
    pub gpus: Vec<Gpu>,
    pub monitors: Vec<Monitor>,
}

impl PcFacts {
    /// The facts of this PC.
    pub fn read(version: String) -> Self {
        Self {
            version,
            windows: windows_version(),
            gpus: gpus(),
            monitors: monitors(),
        }
    }

    /// The text of `system.txt`.
    pub fn text(&self) -> String {
        let mut out = format!("fn8 version: {}\n", self.version);
        match &self.windows {
            Some(w) => {
                let build: u32 = w.build.parse().unwrap_or(0);
                // Windows 11 keeps "Windows 10" in `ProductName`; its builds start at 22000.
                let product = if build >= 22_000 {
                    w.product.replacen("Windows 10", "Windows 11", 1)
                } else {
                    w.product.clone()
                };
                let ubr = w.ubr.map(|ubr| format!(".{ubr}")).unwrap_or_default();
                out.push_str(&format!(
                    "Windows: {product}, version {}, build {}{ubr}\n",
                    w.display_version, w.build
                ));
            }
            None => out.push_str("Windows: unknown\n"),
        }
        if self.gpus.is_empty() {
            out.push_str("GPU: none found\n");
        }
        for (index, gpu) in self.gpus.iter().enumerate() {
            let driver = gpu.driver.as_deref().unwrap_or("unknown");
            let software = if gpu.software { ", software" } else { "" };
            out.push_str(&format!(
                "GPU {}: {}, driver {driver}, {} MB video memory{software}\n",
                index + 1,
                gpu.name,
                gpu.memory / 1_000_000
            ));
        }
        if self.monitors.is_empty() {
            out.push_str("Monitor: none found\n");
        }
        for (index, m) in self.monitors.iter().enumerate() {
            let primary = if m.primary { ", primary" } else { "" };
            out.push_str(&format!(
                "Monitor {}: {}, {}x{}, {} Hz, scale {}%{primary}\n",
                index + 1,
                m.device,
                m.width,
                m.height,
                m.hz,
                m.scale
            ));
        }
        out
    }
}

/// A NUL-terminated UTF-16 buffer as text.
fn wide(text: &[u16]) -> String {
    let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
    String::from_utf16_lossy(&text[..end])
}

/// The Windows version from `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion`.
fn windows_version() -> Option<WindowsVersion> {
    use windows::Win32::System::Registry::{
        HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW,
    };
    use windows::core::{HSTRING, w};

    let key = w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
    let text = |name: &str| -> Option<String> {
        let mut buffer = [0u16; 256];
        let mut size = std::mem::size_of_val(&buffer) as u32;
        // SAFETY: `buffer` has `size` bytes and lives for the call; the names are
        // NUL-terminated strings.
        let result = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                key,
                &HSTRING::from(name),
                RRF_RT_REG_SZ,
                None,
                Some(buffer.as_mut_ptr().cast()),
                Some(&mut size),
            )
        };
        result.is_ok().then(|| wide(&buffer))
    };
    let mut ubr = 0u32;
    let mut size = std::mem::size_of::<u32>() as u32;
    // SAFETY: `ubr` has `size` bytes and lives for the call.
    let ubr_ok = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key,
            w!("UBR"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut ubr).cast()),
            Some(&mut size),
        )
    }
    .is_ok();
    Some(WindowsVersion {
        product: text("ProductName")?,
        display_version: text("DisplayVersion").unwrap_or_default(),
        build: text("CurrentBuild").unwrap_or_default(),
        ubr: ubr_ok.then_some(ubr),
    })
}

/// The graphics adapters of DXGI with their driver versions. No device opens.
fn gpus() -> Vec<Gpu> {
    use windows::Win32::Graphics::Dxgi::{
        CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIDevice, IDXGIFactory1,
    };
    use windows::core::Interface;

    // SAFETY: plain factory creation.
    let Ok(factory) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else {
        return Vec::new();
    };
    let mut list = Vec::new();
    for index in 0.. {
        // SAFETY: plain enumeration; an error ends the list.
        let Ok(adapter) = (unsafe { factory.EnumAdapters1(index) }) else {
            break;
        };
        // SAFETY: reads the description of a live adapter.
        let Ok(desc) = (unsafe { adapter.GetDesc1() }) else {
            continue;
        };
        // SAFETY: asks for the user-mode driver version; no device is made.
        let driver = unsafe { adapter.CheckInterfaceSupport(&IDXGIDevice::IID) }
            .ok()
            .map(|version| {
                let v = version as u64;
                format!(
                    "{}.{}.{}.{}",
                    v >> 48,
                    (v >> 32) & 0xFFFF,
                    (v >> 16) & 0xFFFF,
                    v & 0xFFFF
                )
            });
        list.push(Gpu {
            name: wide(&desc.Description),
            driver,
            memory: desc.DedicatedVideoMemory as u64,
            software: desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0,
        });
    }
    list
}

/// The monitors with their current mode and scale.
fn monitors() -> Vec<Monitor> {
    use windows::Win32::Foundation::{LPARAM, RECT};
    use windows::Win32::Graphics::Gdi::{
        DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplayMonitors, EnumDisplaySettingsW,
        GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
    };
    use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    use windows::core::{BOOL, PCWSTR};

    unsafe extern "system" fn collect(
        monitor: HMONITOR,
        _: HDC,
        _: *mut RECT,
        list: LPARAM,
    ) -> BOOL {
        // SAFETY: `list` is the `Vec` that `monitors` passes for the time of the call.
        let list = unsafe { &mut *(list.0 as *mut Vec<HMONITOR>) };
        list.push(monitor);
        true.into()
    }

    let mut handles: Vec<HMONITOR> = Vec::new();
    // SAFETY: the callback runs inside this call and gets a pointer to `handles`.
    let _ = unsafe {
        EnumDisplayMonitors(None, None, Some(collect), LPARAM(&raw mut handles as isize))
    };
    let mut list = Vec::new();
    for monitor in handles {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        // SAFETY: `info` is a MONITORINFOEXW with its size set, which the call accepts as
        // MONITORINFO.
        if !unsafe { GetMonitorInfoW(monitor, (&raw mut info).cast::<MONITORINFO>()) }.as_bool() {
            continue;
        }
        let mut mode = DEVMODEW {
            dmSize: std::mem::size_of::<DEVMODEW>() as u16,
            ..DEVMODEW::default()
        };
        // SAFETY: `szDevice` is the NUL-terminated device name; `mode` has its size set.
        let has_mode = unsafe {
            EnumDisplaySettingsW(
                PCWSTR(info.szDevice.as_ptr()),
                ENUM_CURRENT_SETTINGS,
                &mut mode,
            )
        }
        .as_bool();
        let (mut dpi_x, mut dpi_y) = (96u32, 96u32);
        // SAFETY: `monitor` is a live monitor handle; the outputs live for the call.
        let _ = unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) };
        let rect = info.monitorInfo.rcMonitor;
        let (width, height, hz) = if has_mode {
            (mode.dmPelsWidth, mode.dmPelsHeight, mode.dmDisplayFrequency)
        } else {
            (
                (rect.right - rect.left).unsigned_abs(),
                (rect.bottom - rect.top).unsigned_abs(),
                0,
            )
        };
        list.push(Monitor {
            device: wide(&info.szDevice),
            width,
            height,
            hz,
            scale: dpi_x * 100 / 96,
            primary: info.monitorInfo.dwFlags & 1 != 0,
        });
    }
    list
}

/// The Downloads folder of the user (`FOLDERID_Downloads`, `KF_FLAG_DONT_VERIFY`).
pub fn downloads_folder() -> Option<PathBuf> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{
        FOLDERID_Downloads, KF_FLAG_DONT_VERIFY, SHGetKnownFolderPath,
    };

    // SAFETY: returns a string that the shell allocates; it is freed below.
    let path =
        unsafe { SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DONT_VERIFY, None) }.ok()?;
    // SAFETY: `path` is a valid NUL-terminated string until it is freed.
    let text = unsafe { path.to_string() };
    // SAFETY: frees the string of `SHGetKnownFolderPath` once.
    unsafe { CoTaskMemFree(Some(path.0 as *const _)) };
    text.ok().map(PathBuf::from)
}

/// The time now, seconds since 1970 UTC, and the local time zone in minutes east of UTC.
pub fn now_and_offset() -> (i64, i32) {
    use windows::Win32::Foundation::SYSTEMTIME;
    use windows::Win32::System::SystemInformation::{GetLocalTime, GetSystemTime};

    let stamp = |t: SYSTEMTIME| Stamp {
        year: i64::from(t.wYear),
        month: u32::from(t.wMonth),
        day: u32::from(t.wDay),
        hour: u32::from(t.wHour),
        minute: u32::from(t.wMinute),
        second: u32::from(t.wSecond),
    };
    // SAFETY: both calls only fill the returned structures.
    let (utc, local) = unsafe { (GetSystemTime(), GetLocalTime()) };
    let utc = stamp(utc).to_unix();
    let local = stamp(local).to_unix();
    let offset = ((local - utc) as f64 / 60.0).round() as i32;
    (utc, offset)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_text_names_windows_11_and_each_gpu_and_monitor() {
        let facts = PcFacts {
            version: "0.1.0 (abc1234)".into(),
            windows: Some(WindowsVersion {
                product: "Windows 10 Pro".into(),
                display_version: "24H2".into(),
                build: "26100".into(),
                ubr: Some(2605),
            }),
            gpus: vec![Gpu {
                name: "NVIDIA GeForce RTX 4070".into(),
                driver: Some("32.0.15.6094".into()),
                memory: 12_282_000_000,
                software: false,
            }],
            monitors: vec![Monitor {
                device: r"\\.\DISPLAY1".into(),
                width: 2560,
                height: 1440,
                hz: 165,
                scale: 125,
                primary: true,
            }],
        };
        assert_eq!(
            facts.text(),
            concat!(
                "fn8 version: 0.1.0 (abc1234)\n",
                "Windows: Windows 11 Pro, version 24H2, build 26100.2605\n",
                "GPU 1: NVIDIA GeForce RTX 4070, driver 32.0.15.6094, 12282 MB video memory\n",
                "Monitor 1: \\\\.\\DISPLAY1, 2560x1440, 165 Hz, scale 125%, primary\n",
            )
        );
    }
}
