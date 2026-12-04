//! Live Windows cursor-capture toggle test for [`fn8_capture::CaptureSession`].
//!
//! Captures the primary monitor only when `FN8_ALLOW_LIVE_CAPTURE=1` is set
//! (`docs/workplan/COMMON.md` section 2). Frames stay in memory and are never written to disk.
//!
//! Run with:
//! `FN8_ALLOW_LIVE_CAPTURE=1 cargo test -p fn8-capture --test live_cursor -- --ignored --nocapture`

#![cfg(windows)]

use std::{
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use fn8_capture::{CaptureOptions, CaptureSession, CaptureTarget, CapturedFrame, GpuDevice};
use windows::Win32::{
    Foundation::{ERROR_ACCESS_DENIED, POINT},
    Graphics::{
        Direct3D11::{
            D3D11_BOX, D3D11_CPU_ACCESS_READ, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE,
            D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING, ID3D11Texture2D,
        },
        Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC},
        Gdi::{
            GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTONULL, MONITOR_DEFAULTTOPRIMARY,
            MONITORINFO, MonitorFromPoint,
        },
    },
    UI::{
        HiDpi::{
            DPI_AWARENESS_CONTEXT, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
            SetThreadDpiAwarenessContext,
        },
        WindowsAndMessaging::{CURSOR_SHOWING, CURSORINFO, GetCursorInfo, GetCursorPos},
    },
};

const REGION_SIZE: u32 = 64;
/// Attempts before the test gives up and reports that the screen was not stable.
const MAX_ATTEMPTS: usize = 8;
/// Valid attempts (cursor and screen stable) that must all show the cursor toggle.
const REQUIRED_VALID: usize = 2;
/// Changed pixels allowed between the two captures with the same cursor setting. Raw
/// captures of a stable screen are identical, so this only absorbs single-pixel noise.
const MAX_REFERENCE_CHANGED_PIXELS: usize = 2;
const FRAME_TIMEOUT: Duration = Duration::from_secs(3);

/// Per-channel absolute difference threshold for counting a pixel as changed.
const PIXEL_DIFF_THRESHOLD: u8 = 8;
/// Minimum changed pixels in the 64x64 cursor patch to prove the cursor was drawn.
const MIN_CURSOR_CHANGED_PIXELS: usize = 10;
/// Maximum changed pixels allowed in the 64x64 control patch (~1% of 4,096 pixels).
const MAX_CONTROL_CHANGED_PIXELS: usize = 40;
/// Maximum mean per-channel RGB difference allowed in the control patch.
const MAX_CONTROL_MEAN_DIFF: f64 = 1.0;

struct ThreadDpiGuard {
    previous: DPI_AWARENESS_CONTEXT,
}

impl ThreadDpiGuard {
    fn enter_per_monitor_v2() -> Self {
        // SAFETY: `SetThreadDpiAwarenessContext` sets thread-local DPI awareness and returns the
        // previous context handle (or an invalid handle if unsupported).
        let previous =
            unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        Self { previous }
    }
}

impl Drop for ThreadDpiGuard {
    fn drop(&mut self) {
        if !self.previous.is_invalid() {
            // SAFETY: `self.previous` was returned by `SetThreadDpiAwarenessContext`.
            let _ = unsafe { SetThreadDpiAwarenessContext(self.previous) };
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct PrimaryMonitorInfo {
    hmon: HMONITOR,
    left: i32,
    top: i32,
    width: i32,
    height: i32,
}

fn query_primary_monitor() -> Result<PrimaryMonitorInfo, String> {
    // SAFETY: `MONITOR_DEFAULTTOPRIMARY` always returns a valid primary monitor handle.
    let hmon = unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) };
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `info.cbSize` is initialized and `hmon` is a valid monitor handle.
    let ok = unsafe { GetMonitorInfoW(hmon, &mut info) }.as_bool();
    if !ok {
        return Err("GetMonitorInfoW failed for primary monitor".to_owned());
    }
    let rc = info.rcMonitor;
    let width = rc.right - rc.left;
    let height = rc.bottom - rc.top;
    if width <= 0 || height <= 0 {
        return Err(format!(
            "invalid primary monitor rect: ({}, {})..({}, {})",
            rc.left, rc.top, rc.right, rc.bottom
        ));
    }
    Ok(PrimaryMonitorInfo {
        hmon,
        left: rc.left,
        top: rc.top,
        width,
        height,
    })
}

enum CursorPosResult {
    Point(POINT),
    AccessDenied,
}

fn read_cursor_pos() -> Result<CursorPosResult, String> {
    let mut pt = POINT::default();
    // SAFETY: `pt` is a valid writable `POINT`.
    match unsafe { GetCursorPos(&mut pt) } {
        Ok(()) => Ok(CursorPosResult::Point(pt)),
        Err(err) if err.code() == ERROR_ACCESS_DENIED.to_hresult() => {
            Ok(CursorPosResult::AccessDenied)
        }
        Err(err) => Err(format!("GetCursorPos failed: {err}")),
    }
}

fn cursor_is_showing() -> bool {
    let mut info = CURSORINFO {
        cbSize: std::mem::size_of::<CURSORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `info.cbSize` is initialized to the struct size.
    match unsafe { GetCursorInfo(&mut info) } {
        Ok(()) => (info.flags.0 & CURSOR_SHOWING.0) != 0,
        Err(_) => true,
    }
}

fn point_is_on_monitor(pt: POINT, monitor: &PrimaryMonitorInfo) -> bool {
    // SAFETY: `MonitorFromPoint` with `MONITOR_DEFAULTTONULL` safely returns null if outside.
    let hmon = unsafe { MonitorFromPoint(pt, MONITOR_DEFAULTTONULL) };
    hmon == monitor.hmon
        && pt.x >= monitor.left
        && pt.x < monitor.left + monitor.width
        && pt.y >= monitor.top
        && pt.y < monitor.top + monitor.height
}

/// CPU-resident BGRA frame copied from a D3D11 staging texture. Never touches disk.
struct CpuFrame {
    width: u32,
    height: u32,
    bgra: Vec<u8>,
}

fn create_staging_texture(device: &GpuDevice, width: u32, height: u32) -> ID3D11Texture2D {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: width,
        Height: height,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_STAGING,
        BindFlags: 0,
        CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
        MiscFlags: 0,
    };
    let mut texture = None;
    // SAFETY: `desc` describes a valid staging texture and `texture` is a valid out-pointer.
    unsafe {
        device
            .device()
            .CreateTexture2D(&desc, None, Some(&mut texture))
    }
    .expect("create BGRA staging texture");
    texture.expect("CreateTexture2D returned None")
}

fn copy_frame_to_cpu(device: &GpuDevice, frame: &CapturedFrame) -> CpuFrame {
    let (width, height) = frame.content_size();
    assert!(
        width >= REGION_SIZE && height >= REGION_SIZE,
        "captured frame too small: {width}x{height}"
    );
    let staging = create_staging_texture(device, width, height);
    let src_box = D3D11_BOX {
        left: 0,
        top: 0,
        front: 0,
        right: width,
        bottom: height,
        back: 1,
    };

    let _lock = device.lock();
    let ctx = device.context();
    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
    let row_bytes = width as usize * 4;
    let mut bgra = vec![0u8; row_bytes * height as usize];

    // SAFETY: `staging` is a `(width, height)` BGRA staging texture on the same device as
    // `frame.texture()`. `src_box` fits inside `content_size()`. Mapping is unmapped before
    // returning, and the device lock serializes immediate-context access.
    unsafe {
        ctx.CopySubresourceRegion(&staging, 0, 0, 0, 0, frame.texture(), 0, Some(&src_box));
        ctx.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
            .expect("map BGRA staging texture");
        let pitch = mapped.RowPitch as usize;
        let src_base = mapped.pData as *const u8;
        for y in 0..height as usize {
            let src_row = std::slice::from_raw_parts(src_base.add(y * pitch), row_bytes);
            let dst_row = &mut bgra[y * row_bytes..(y + 1) * row_bytes];
            dst_row.copy_from_slice(src_row);
        }
        ctx.Unmap(&staging, 0);
    }

    CpuFrame {
        width,
        height,
        bgra,
    }
}

fn capture_one_frame(
    device: &GpuDevice,
    target: CaptureTarget,
    cursor: bool,
) -> Result<CpuFrame, String> {
    let (tx, rx) = mpsc::sync_channel::<CapturedFrame>(1);
    let session = CaptureSession::start(
        device,
        target,
        CaptureOptions {
            cursor,
            output_fps: 60,
        },
        move |frame| {
            let _ = tx.try_send(frame);
        },
    )
    .map_err(|e| format!("CaptureSession::start(cursor={cursor}) failed: {e}"))?;

    let frame = rx
        .recv_timeout(FRAME_TIMEOUT)
        .map_err(|e| format!("timed out waiting for frame (cursor={cursor}): {e}"))?;
    let cpu = copy_frame_to_cpu(device, &frame);
    drop(frame);
    drop(session);
    Ok(cpu)
}

#[derive(Clone, Copy, Debug)]
struct RegionDiff {
    changed_pixels: usize,
    mean_abs_diff: f64,
    max_channel_diff: u8,
}

fn diff_region(a: &CpuFrame, b: &CpuFrame, x0: u32, y0: u32, size: u32) -> RegionDiff {
    assert_eq!((a.width, a.height), (b.width, b.height));
    assert!(x0 + size <= a.width && y0 + size <= a.height);

    let stride = a.width as usize * 4;
    let mut changed_pixels = 0usize;
    let mut total_abs_diff = 0u64;
    let mut max_channel_diff = 0u8;

    for y in y0..(y0 + size) {
        let row_offset = y as usize * stride;
        for x in x0..(x0 + size) {
            let idx = row_offset + x as usize * 4;
            let db = a.bgra[idx].abs_diff(b.bgra[idx]);
            let dg = a.bgra[idx + 1].abs_diff(b.bgra[idx + 1]);
            let dr = a.bgra[idx + 2].abs_diff(b.bgra[idx + 2]);
            let px_max = db.max(dg).max(dr);
            if px_max >= PIXEL_DIFF_THRESHOLD {
                changed_pixels += 1;
            }
            max_channel_diff = max_channel_diff.max(px_max);
            total_abs_diff += u64::from(db) + u64::from(dg) + u64::from(dr);
        }
    }

    let channels = f64::from(size) * f64::from(size) * 3.0;
    RegionDiff {
        changed_pixels,
        mean_abs_diff: total_abs_diff as f64 / channels,
        max_channel_diff,
    }
}

fn map_cursor_to_frame(
    pt: POINT,
    monitor: &PrimaryMonitorInfo,
    frame_w: u32,
    frame_h: u32,
) -> (u32, u32) {
    let rel_x = (pt.x - monitor.left).clamp(0, monitor.width - 1) as u64;
    let rel_y = (pt.y - monitor.top).clamp(0, monitor.height - 1) as u64;
    let px = (rel_x * u64::from(frame_w) / monitor.width as u64) as u32;
    let py = (rel_y * u64::from(frame_h) / monitor.height as u64) as u32;
    (px.min(frame_w - 1), py.min(frame_h - 1))
}

fn pick_regions(
    cursor_px: u32,
    cursor_py: u32,
    frame_w: u32,
    frame_h: u32,
) -> ((u32, u32), (u32, u32)) {
    let cursor_x0 = cursor_px
        .saturating_sub(REGION_SIZE / 2)
        .min(frame_w.saturating_sub(REGION_SIZE));
    let cursor_y0 = cursor_py
        .saturating_sub(REGION_SIZE / 2)
        .min(frame_h.saturating_sub(REGION_SIZE));

    // Place the control patch in the opposite quadrant, staying clear of the bottom taskbar.
    let safe_h = frame_h.saturating_sub(96).max(REGION_SIZE);
    let ctrl_cx = if cursor_px < frame_w / 2 {
        frame_w * 3 / 4
    } else {
        frame_w / 4
    };
    let ctrl_cy = if cursor_py < safe_h / 2 {
        safe_h * 3 / 4
    } else {
        safe_h / 4
    };
    let ctrl_x0 = ctrl_cx
        .saturating_sub(REGION_SIZE / 2)
        .min(frame_w.saturating_sub(REGION_SIZE));
    let ctrl_y0 = ctrl_cy
        .saturating_sub(REGION_SIZE / 2)
        .min(safe_h.saturating_sub(REGION_SIZE));

    ((cursor_x0, cursor_y0), (ctrl_x0, ctrl_y0))
}

fn evaluate_pair(
    frame_a: &CpuFrame,
    frame_b: &CpuFrame,
    cursor_px: u32,
    cursor_py: u32,
) -> (bool, RegionDiff, RegionDiff) {
    let ((cur_x0, cur_y0), (ctrl_x0, ctrl_y0)) =
        pick_regions(cursor_px, cursor_py, frame_a.width, frame_a.height);
    let cursor_diff = diff_region(frame_a, frame_b, cur_x0, cur_y0, REGION_SIZE);
    let control_diff = diff_region(frame_a, frame_b, ctrl_x0, ctrl_y0, REGION_SIZE);

    let cursor_changed = cursor_diff.changed_pixels >= MIN_CURSOR_CHANGED_PIXELS;
    let control_stable = control_diff.changed_pixels <= MAX_CONTROL_CHANGED_PIXELS
        && control_diff.mean_abs_diff < MAX_CONTROL_MEAN_DIFF;
    (cursor_changed && control_stable, cursor_diff, control_diff)
}

fn run_cursor_toggle_check(first_cursor: bool, second_cursor: bool) {
    let _dpi_guard = ThreadDpiGuard::enter_per_monitor_v2();
    let monitor = query_primary_monitor().expect("query primary monitor");
    let initial_pt = match read_cursor_pos().expect("read initial cursor position") {
        CursorPosResult::Point(pt) => pt,
        CursorPosResult::AccessDenied => {
            println!(
                "skipped: GetCursorPos returned ERROR_ACCESS_DENIED (workstation locked or non-input desktop)"
            );
            return;
        }
    };
    if !point_is_on_monitor(initial_pt, &monitor) {
        println!(
            "skipped: cursor not on the primary monitor (pos=({}, {}), primary=({}, {}) {}x{})",
            initial_pt.x, initial_pt.y, monitor.left, monitor.top, monitor.width, monitor.height
        );
        return;
    }

    let device = GpuDevice::new_high_performance().expect("create D3D11 device");
    let target = CaptureTarget::primary_monitor();

    // Each attempt captures A (first setting), B (second setting) and C (first setting again).
    // A and C prove that the cursor and the screen were stable: hover effects, a blinking
    // caret or a moving mouse change the cursor region without a cursor toggle. Only stable
    // attempts count, and each stable attempt must show the toggle between A and B.
    let mut valid = 0usize;
    let mut failed = 0usize;
    let mut summaries = Vec::with_capacity(MAX_ATTEMPTS);

    for attempt in 1..=MAX_ATTEMPTS {
        if valid >= REQUIRED_VALID {
            break;
        }
        let pt_before = match read_cursor_pos().expect("read cursor position before capture") {
            CursorPosResult::Point(pt) => pt,
            CursorPosResult::AccessDenied => {
                println!(
                    "skipped: GetCursorPos returned ERROR_ACCESS_DENIED during attempt {attempt}"
                );
                return;
            }
        };
        if !point_is_on_monitor(pt_before, &monitor) {
            println!(
                "skipped: cursor not on the primary monitor (moved off during attempt {attempt})"
            );
            return;
        }
        let showing = cursor_is_showing();

        let started = Instant::now();
        let frame_a =
            capture_one_frame(&device, target, first_cursor).expect("capture first frame");
        let frame_b =
            capture_one_frame(&device, target, second_cursor).expect("capture second frame");
        let frame_c =
            capture_one_frame(&device, target, first_cursor).expect("capture reference frame");
        let triple_ms = started.elapsed().as_millis();

        let pt_after = match read_cursor_pos().expect("read cursor position after capture") {
            CursorPosResult::Point(pt) => pt,
            CursorPosResult::AccessDenied => pt_before,
        };
        assert!(
            (frame_a.width, frame_a.height) == (frame_b.width, frame_b.height)
                && (frame_a.width, frame_a.height) == (frame_c.width, frame_c.height),
            "monitor resolution changed during an attempt"
        );

        let (cx, cy) = map_cursor_to_frame(pt_before, &monitor, frame_a.width, frame_a.height);
        let (toggle_ok, cursor_diff, control_diff) = evaluate_pair(&frame_a, &frame_b, cx, cy);
        let (_, reference_diff, reference_control) = evaluate_pair(&frame_a, &frame_c, cx, cy);
        let stable = pt_after.x == pt_before.x
            && pt_after.y == pt_before.y
            && reference_diff.changed_pixels <= MAX_REFERENCE_CHANGED_PIXELS
            && reference_control.changed_pixels <= MAX_REFERENCE_CHANGED_PIXELS;
        if stable {
            valid += 1;
            if !toggle_ok {
                failed += 1;
            }
        }

        let summary = format!(
            "attempt {attempt}/{MAX_ATTEMPTS}: stable={stable} toggle_ok={toggle_ok} \
             triple={triple_ms}ms showing={showing} cursor=({cx},{cy}) moved=({},{}) \
             frame={}x{} cursor_region[changed={} mean={:.2} max={}] \
             control_region[changed={} mean={:.2} max={}] reference[changed={}]",
            pt_after.x - pt_before.x,
            pt_after.y - pt_before.y,
            frame_a.width,
            frame_a.height,
            cursor_diff.changed_pixels,
            cursor_diff.mean_abs_diff,
            cursor_diff.max_channel_diff,
            control_diff.changed_pixels,
            control_diff.mean_abs_diff,
            control_diff.max_channel_diff,
            reference_diff.changed_pixels,
        );
        println!("{summary}");
        summaries.push(summary);

        if attempt < MAX_ATTEMPTS {
            thread::sleep(Duration::from_millis(50));
        }
    }

    if valid < REQUIRED_VALID {
        println!(
            "skipped: only {valid} of {MAX_ATTEMPTS} attempts had a stable cursor and screen \
             (need {REQUIRED_VALID}); run again while the mouse is still"
        );
        return;
    }
    assert!(
        failed == 0,
        "cursor toggle missing in {failed} of {valid} stable attempts:\n{}",
        summaries.join("\n")
    );
}

#[test]
#[ignore = "live Windows cursor capture toggle"]
fn live_cursor_capture_toggle() {
    if std::env::var("FN8_ALLOW_LIVE_CAPTURE").as_deref() != Ok("1") {
        println!("skipped: FN8_ALLOW_LIVE_CAPTURE is not 1");
        return;
    }
    run_cursor_toggle_check(true, false);
}

#[test]
fn cursor_dpi_mapping_and_region_comparison() {
    let monitor_150 = PrimaryMonitorInfo {
        hmon: HMONITOR::default(),
        left: 0,
        top: 0,
        width: 1707,
        height: 960,
    };
    let (px, py) = map_cursor_to_frame(POINT { x: 853, y: 480 }, &monitor_150, 2560, 1440);
    assert!((1275..=1285).contains(&px), "px={px}");
    assert_eq!(py, 720);

    // Regions stay in bounds and non-overlapping even when the cursor is in a corner.
    for (cx, cy) in [(0, 0), (2559, 0), (0, 1439), (2559, 1439), (1280, 720)] {
        let ((cur_x, cur_y), (ctrl_x, ctrl_y)) = pick_regions(cx, cy, 2560, 1440);
        assert!(cur_x + REGION_SIZE <= 2560 && cur_y + REGION_SIZE <= 1440);
        assert!(ctrl_x + REGION_SIZE <= 2560 && ctrl_y + REGION_SIZE <= 1440);
        let disjoint = cur_x + REGION_SIZE <= ctrl_x
            || ctrl_x + REGION_SIZE <= cur_x
            || cur_y + REGION_SIZE <= ctrl_y
            || ctrl_y + REGION_SIZE <= cur_y;
        assert!(
            disjoint,
            "regions overlap for cursor ({cx},{cy}): ({cur_x},{cur_y}) vs ({ctrl_x},{ctrl_y})"
        );
    }

    // Synthetic pair: frame with a 10x16 cursor vs frame without passes; identical frames fail.
    let (w, h) = (640u32, 360u32);
    let base = CpuFrame {
        width: w,
        height: h,
        bgra: vec![40u8; w as usize * h as usize * 4],
    };
    let mut with_cursor = CpuFrame {
        width: w,
        height: h,
        bgra: base.bgra.clone(),
    };
    let (cx, cy) = (200u32, 120u32);
    for dy in 0..16u32 {
        for dx in 0..10u32 {
            let idx = ((cy + dy) as usize * w as usize + (cx + dx) as usize) * 4;
            with_cursor.bgra[idx] = 255;
            with_cursor.bgra[idx + 1] = 255;
            with_cursor.bgra[idx + 2] = 255;
        }
    }

    let (ok_toggle, cur_diff, ctrl_diff) = evaluate_pair(&with_cursor, &base, cx, cy);
    assert!(ok_toggle, "cur={cur_diff:?} ctrl={ctrl_diff:?}");
    assert_eq!(cur_diff.changed_pixels, 160);
    assert_eq!(ctrl_diff.changed_pixels, 0);

    let (ok_same, same_cur, _) = evaluate_pair(&base, &base, cx, cy);
    assert!(!ok_same);
    assert_eq!(same_cur.changed_pixels, 0);
}
