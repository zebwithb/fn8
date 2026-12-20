//! `fn8-ui.exe` (the bin of this crate) has the icon, the version info and the manifest of the
//! app (WP-GP25), and the window gets the small and the large icon of the icon file at the
//! true size and pixels (WP-U5). The window of these tests is never shown.

use fn8_ui::window_icon::{APP_ICON_RESOURCE_ID, WindowIcons};
use windows::Win32::Foundation::{FreeLibrary, HMODULE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits,
    GetObjectW, HGDIOBJ, ReleaseDC,
};
use windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
};
use windows::Win32::System::LibraryLoader::{
    FindResourceW, LOAD_LIBRARY_AS_DATAFILE, LOAD_LIBRARY_AS_IMAGE_RESOURCE, LoadLibraryExW,
    LoadResource, LockResource, SizeofResource,
};
use windows::Win32::System::Threading::{
    GR_GDIOBJECTS, GR_USEROBJECTS, GetCurrentProcess, GetGuiResources,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyWindow, GetIconInfo, HICON, ICON_BIG,
    ICON_SMALL, ICONINFO, IMAGE_ICON, LR_DEFAULTCOLOR, LoadImageW, RegisterClassW, SendMessageW,
    WINDOW_EX_STYLE, WM_GETICON, WM_SETICON, WNDCLASSW, WS_OVERLAPPED,
};
use windows::core::{HSTRING, PCWSTR, w};

/// A picture: width, height and top-down BGRA bytes.
#[derive(Debug, PartialEq)]
struct Picture {
    width: u32,
    height: u32,
    bgra: Vec<u8>,
}

/// Read the 32-bit BMP picture of `size` px from the icon file.
fn ico_picture(size: u32) -> Picture {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../fn8-ui/icons/icon.ico");
    let data = std::fs::read(path).expect("read icon.ico");
    let u16_at = |o: usize| u16::from_le_bytes([data[o], data[o + 1]]);
    let u32_at = |o: usize| u32::from_le_bytes(data[o..o + 4].try_into().unwrap());
    for i in 0..usize::from(u16_at(4)) {
        let entry = 6 + 16 * i;
        let width = if data[entry] == 0 {
            256
        } else {
            u32::from(data[entry])
        };
        if width != size {
            continue;
        }
        let offset = u32_at(entry + 12) as usize;
        assert_eq!(u32_at(offset), 40, "the {size} px picture is not a BMP");
        assert_eq!(
            u16_at(offset + 14),
            32,
            "the {size} px picture is not 32-bit"
        );
        let row = size as usize * 4;
        let pixels = &data[offset + 40..offset + 40 + row * size as usize];
        let bgra = pixels.chunks(row).rev().flatten().copied().collect();
        return Picture {
            width: size,
            height: size,
            bgra,
        };
    }
    panic!("icon.ico has no picture of {size} px");
}

/// Read the color picture of `icon`.
fn icon_picture(icon: HICON) -> Picture {
    let mut info = ICONINFO::default();
    // SAFETY: `icon` is a live icon; `info` is a valid out pointer.
    unsafe { GetIconInfo(icon, &mut info) }.expect("GetIconInfo");
    let mut bitmap = BITMAP::default();
    // SAFETY: `hbmColor` is a bitmap from GetIconInfo; `bitmap` has the given size.
    let got = unsafe {
        GetObjectW(
            HGDIOBJ(info.hbmColor.0),
            size_of::<BITMAP>() as i32,
            Some((&raw mut bitmap).cast()),
        )
    };
    assert!(got > 0, "GetObjectW failed");
    let (width, height) = (bitmap.bmWidth as u32, bitmap.bmHeight as u32);
    let mut header = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            biHeight: -(height as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bgra = vec![0u8; (width * height * 4) as usize];
    // SAFETY: the screen DC is released below; `bgra` holds `height` top-down
    // rows of 32-bit pixels, as `header` describes; the bitmaps from
    // GetIconInfo belong to the caller and are deleted here.
    unsafe {
        let dc = GetDC(None);
        let rows = GetDIBits(
            dc,
            info.hbmColor,
            0,
            height,
            Some(bgra.as_mut_ptr().cast()),
            &mut header,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, dc);
        let _ = DeleteObject(HGDIOBJ(info.hbmColor.0));
        let _ = DeleteObject(HGDIOBJ(info.hbmMask.0));
        assert_eq!(rows as u32, height, "GetDIBits failed");
    }
    Picture {
        width,
        height,
        bgra,
    }
}

/// The icon of `kind` that the window has now.
fn window_icon(hwnd: HWND, kind: u32) -> HICON {
    // SAFETY: `hwnd` is the live test window.
    let icon = unsafe { SendMessageW(hwnd, WM_GETICON, Some(WPARAM(kind as usize)), None) };
    assert_ne!(icon.0, 0, "the window has no icon of kind {kind}");
    HICON(icon.0 as _)
}

/// Compare the window icon of `kind` with the picture of `size` px of the icon file.
fn compare(hwnd: HWND, kind: u32, size: u32) -> Result<(), String> {
    let got = icon_picture(window_icon(hwnd, kind));
    let want = ico_picture(size);
    if (got.width, got.height) != (want.width, want.height) {
        return Err(format!(
            "size {}x{}, want {size}x{size}",
            got.width, got.height
        ));
    }
    let differ = got
        .bgra
        .iter()
        .zip(&want.bgra)
        .filter(|(a, b)| a != b)
        .count();
    if differ > 0 {
        return Err(format!("{differ} bytes differ at {size} px"));
    }
    Ok(())
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: forwards the message of this window to the default procedure.
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

/// The built program as a resource module, and a window that is never shown.
fn setup() -> (HMODULE, HWND) {
    let exe = HSTRING::from(env!("CARGO_BIN_EXE_fn8-ui"));
    // SAFETY: loads the file only as resource data; no code runs.
    let module = unsafe {
        LoadLibraryExW(
            &exe,
            None,
            LOAD_LIBRARY_AS_IMAGE_RESOURCE | LOAD_LIBRARY_AS_DATAFILE,
        )
    }
    .expect("load fn8-ui.exe as resources");
    let class = w!("fn8-window-icon-test");
    let wc = WNDCLASSW {
        lpfnWndProc: Some(wndproc),
        lpszClassName: class,
        ..Default::default()
    };
    // SAFETY: `wc` is valid; the class name is static. Without WS_VISIBLE and
    // without ShowWindow the window stays hidden.
    let hwnd = unsafe {
        RegisterClassW(&wc);
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class,
            w!("fn8 icon test"),
            WS_OVERLAPPED,
            0,
            0,
            100,
            100,
            None,
            None,
            None,
            None,
        )
    }
    .expect("create hidden window");
    (module, hwnd)
}

fn teardown(module: HMODULE, hwnd: HWND, icons: WindowIcons) {
    // SAFETY: the window and module were made by `setup`; the icons are
    // destroyed only after the window is gone.
    unsafe {
        DestroyWindow(hwnd).expect("DestroyWindow");
        drop(icons);
        FreeLibrary(module).expect("FreeLibrary");
    }
}

fn gui_counts() -> (u32, u32) {
    // SAFETY: reads counters of this process.
    unsafe {
        let process = GetCurrentProcess();
        (
            GetGuiResources(process, GR_USEROBJECTS),
            GetGuiResources(process, GR_GDIOBJECTS),
        )
    }
}

/// The text of the value `name` of the version info of `fn8-ui.exe`.
fn version_text(name: &str) -> Option<String> {
    let exe = HSTRING::from(env!("CARGO_BIN_EXE_fn8-ui"));
    // SAFETY: `exe` is a null-terminated path that lives for the call.
    let size = unsafe { GetFileVersionInfoSizeW(&exe, None) };
    if size == 0 {
        return None;
    }
    let mut data = vec![0u8; size as usize];
    // SAFETY: `data` holds `size` bytes, as the call is told.
    unsafe { GetFileVersionInfoW(&exe, None, size, data.as_mut_ptr().cast()) }.ok()?;
    let key = HSTRING::from(format!(r"\StringFileInfo\040904b0\{name}"));
    let mut value: *mut std::ffi::c_void = std::ptr::null_mut();
    let mut length = 0u32;
    // SAFETY: `data` is the version info block of the call above; `value` then points into it
    // at `length` UTF-16 units (with the closing 0), which live as long as `data`.
    let found = unsafe { VerQueryValueW(data.as_ptr().cast(), &key, &mut value, &mut length) };
    if !found.as_bool() || value.is_null() || length == 0 {
        return None;
    }
    // SAFETY: see above; `length` counts the closing 0.
    let units = unsafe { std::slice::from_raw_parts(value as *const u16, length as usize - 1) };
    Some(String::from_utf16_lossy(units))
}

/// The bytes of the resource `id` of the kind `kind` of `module`, or `None`.
fn resource(module: HMODULE, id: u16, kind: u16) -> Option<Vec<u8>> {
    let name = PCWSTR(usize::from(id) as *const u16);
    let kind = PCWSTR(usize::from(kind) as *const u16);
    // SAFETY: integer resource IDs of a module that is loaded as resource data; the bytes are
    // copied before the module is freed.
    unsafe {
        let info = FindResourceW(Some(module), name, kind);
        if info.is_invalid() {
            return None;
        }
        let size = SizeofResource(Some(module), info) as usize;
        let data = LoadResource(Some(module), info).ok()?;
        let bytes = LockResource(data) as *const u8;
        (!bytes.is_null()).then(|| std::slice::from_raw_parts(bytes, size).to_vec())
    }
}

/// The taskbar, Task Manager and File Explorer show `fn8` for the app: the name of the
/// version info, as the Tauri app had it (`productName` of its config).
#[test]
fn the_app_program_is_named_fn8() {
    for name in ["FileDescription", "ProductName", "CompanyName"] {
        assert_eq!(version_text(name).as_deref(), Some("fn8"), "{name}");
    }
    assert_eq!(
        version_text("ProductVersion").as_deref(),
        Some(env!("CARGO_PKG_VERSION"))
    );
    assert_eq!(
        version_text("OriginalFilename").as_deref(),
        Some("fn8-ui.exe")
    );
}

/// The program has the icon at the 2 IDs (the window class and File Explorer take 1, the
/// window icons of the exact size take [`APP_ICON_RESOURCE_ID`]) and the manifest of GPUI:
/// per-monitor DPI awareness V2 and Common Controls 6, as the Tauri app had them.
#[test]
fn the_app_program_has_the_icon_and_the_manifest() {
    /// `RT_GROUP_ICON` and `RT_MANIFEST`.
    const GROUP_ICON: u16 = 14;
    const MANIFEST: u16 = 24;
    let exe = HSTRING::from(env!("CARGO_BIN_EXE_fn8-ui"));
    // SAFETY: loads the file only as resource data; no code runs.
    let module = unsafe {
        LoadLibraryExW(
            &exe,
            None,
            LOAD_LIBRARY_AS_IMAGE_RESOURCE | LOAD_LIBRARY_AS_DATAFILE,
        )
    }
    .expect("load fn8-ui.exe as resources");
    let icon_1 = resource(module, 1, GROUP_ICON);
    let icon_app = resource(module, APP_ICON_RESOURCE_ID, GROUP_ICON);
    let manifest =
        resource(module, 1, MANIFEST).map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
    // SAFETY: the module of `LoadLibraryExW` above; no pointer into it lives on.
    unsafe { FreeLibrary(module) }.expect("FreeLibrary");
    // The 2 groups list the same pictures; only the IDs of their pictures differ.
    let (icon_1, icon_app) = (
        icon_1.expect("no icon at ID 1"),
        icon_app.expect("no app icon"),
    );
    assert_eq!(icon_1.len(), icon_app.len(), "the 2 icons differ");
    assert_eq!(icon_1[..6], icon_app[..6], "the 2 icons differ");
    let manifest = manifest.expect("no manifest");
    for part in [
        "PerMonitorV2",
        "Microsoft.Windows.Common-Controls",
        "asInvoker",
    ] {
        assert!(
            manifest.contains(part),
            "the manifest lacks {part}:\n{manifest}"
        );
    }
}

#[test]
#[ignore = "live_: makes a hidden window"]
fn live_window_gets_exact_icons_per_dpi() {
    let (module, hwnd) = setup();
    let mut icons = WindowIcons::new();
    for (dpi, small, big) in [(96, 16, 32), (120, 20, 40), (144, 24, 48)] {
        icons.apply(hwnd, module, dpi).expect("apply");
        compare(hwnd, ICON_SMALL, small).unwrap_or_else(|e| panic!("dpi {dpi} small: {e}"));
        compare(hwnd, ICON_BIG, big).unwrap_or_else(|e| panic!("dpi {dpi} big: {e}"));
        println!("dpi {dpi}: ICON_SMALL {small} px, ICON_BIG {big} px, pixels equal");
    }
    teardown(module, hwnd, icons);
}

#[test]
#[ignore = "live_: makes a hidden window"]
fn live_old_way_fails_the_comparison() {
    let (module, hwnd) = setup();
    // The way of today: a 32 px picture as ICON_SMALL.
    // SAFETY: integer resource ID of the resource module; the icon is
    // destroyed after the window is gone.
    let icon = unsafe {
        LoadImageW(
            Some(module.into()),
            PCWSTR(usize::from(APP_ICON_RESOURCE_ID) as *const u16),
            IMAGE_ICON,
            32,
            32,
            LR_DEFAULTCOLOR,
        )
    }
    .expect("load 32 px");
    // SAFETY: `hwnd` is the live test window.
    unsafe {
        SendMessageW(
            hwnd,
            WM_SETICON,
            Some(WPARAM(ICON_SMALL as usize)),
            Some(LPARAM(icon.0 as isize)),
        );
    }
    let result = compare(hwnd, ICON_SMALL, 16);
    println!("old way: {result:?}");
    assert!(result.is_err(), "the comparison must fail for the old way");
    teardown(module, hwnd, WindowIcons::new());
    // SAFETY: the icon was loaded above, and its window is gone.
    unsafe { DestroyIcon(HICON(icon.0)) }.expect("DestroyIcon");
}

#[test]
#[ignore = "live_: makes a hidden window"]
fn live_no_leak_over_200_calls() {
    let (module, hwnd) = setup();
    let mut icons = WindowIcons::new();
    icons.apply(hwnd, module, 96).expect("apply");
    let first = gui_counts();
    for i in 0..200 {
        let dpi = [96, 120, 144][i % 3];
        icons.apply(hwnd, module, dpi).expect("apply");
    }
    let last = gui_counts();
    println!(
        "user objects {} -> {}, GDI objects {} -> {}",
        first.0, last.0, first.1, last.1
    );
    assert!(
        last.0 <= first.0 + 4,
        "user objects grew: {first:?} -> {last:?}"
    );
    assert!(
        last.1 <= first.1 + 4,
        "GDI objects grew: {first:?} -> {last:?}"
    );
    teardown(module, hwnd, icons);
}
