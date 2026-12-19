//! The GPU harness of the player: the real GPUI platform with a hidden window, driven at the
//! rate of the compositor, and the numbers of one run. `examples/bench.rs` and `tests/gpu.rs`
//! share it. It needs the owner's yes for GPUI on the GPU (`docs/workplan/GPUI.md` section 4
//! rule 8).
//!
//! The window never shows: `show: false`. A hidden window gets no `WM_PAINT` from Windows,
//! so a thread posts one after each frame of the compositor (`DwmFlush`), as the vsync
//! thread of GPUI does for a visible window.

#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use fn8_player::{PlayStats, Player, video};
use gpui::{
    AppContext as _, Bounds, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _,
    TitlebarOptions, Window, WindowBounds, WindowOptions, black, div, point, px, size,
};
use windows::Win32::Foundation::{FILETIME, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, DXGI_QUERY_VIDEO_MEMORY_INFO,
    IDXGIAdapter3, IDXGIFactory1,
};
use windows::Win32::System::Performance::{
    PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PdhAddEnglishCounterW, PdhCloseQuery,
    PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW,
};
use windows::Win32::System::ProcessStatus::{
    GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, GetCurrentThreadId, GetProcessTimes,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumThreadWindows, GetClientRect, GetWindowTextW, PostMessageW, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOOWNERZORDER, SWP_NOZORDER, SetWindowPos, WM_PAINT,
};
use windows::core::{BOOL, HSTRING, Interface as _};

#[path = "../../src/testclip.rs"]
#[allow(dead_code)]
mod testclip;

use testclip::{ClipSpec, TestCodec};

/// The title of the hidden window; the driver finds the window by it.
const TITLE: &str = "fn8-player-bench";

/// One clip in one picture area.
#[derive(Clone, Copy, Debug)]
pub struct Case {
    /// The name in the report.
    pub name: &'static str,
    /// The test clip.
    pub spec: ClipSpec,
    /// The picture area in device pixels.
    pub area: (u32, u32),
}

/// The cases of the table of `docs/workplan/WP-GP1.md`.
pub fn cases() -> Vec<Case> {
    let spec = |width, height, codec, bitrate| ClipSpec {
        width,
        height,
        fps: 60,
        seconds: 30,
        codec,
        bitrate,
    };
    let clips = [
        ("900p60 H.264", spec(1600, 900, TestCodec::H264, 6_000_000)),
        ("900p60 AV1", spec(1600, 900, TestCodec::Av1, 6_000_000)),
        (
            "1440p60 H.264",
            spec(2560, 1440, TestCodec::H264, 12_000_000),
        ),
    ];
    let mut out = Vec::new();
    for area in [(1110, 625), (2200, 1238)] {
        for (name, spec) in clips {
            out.push(Case { name, spec, area });
        }
    }
    out
}

/// The test clip of `case`, made in `scratch/gpui` when it is not there.
pub fn clip_path(case: &Case) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scratch/gpui");
    testclip::clip(&dir, &case.spec)
}

/// The file of the picture that a run of `case` saves.
fn frame_path(case: &Case, play: bool) -> PathBuf {
    let name = case.spec.file_name().replace(".mp4", "");
    let state = if play { "playing" } else { "paused" };
    Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../scratch/gpui/frame-{name}-in-{}x{}-{state}.png",
        case.area.0, case.area.1
    ))
}

/// The numbers of one run.
#[derive(Clone, Debug, Default)]
pub struct Report {
    /// The measured time in seconds.
    pub seconds: f64,
    /// Frames shown for each second.
    pub shown_per_second: f64,
    /// Dropped frames in percent of the frames due.
    pub dropped_percent: f64,
    /// CPU time of the process for each second, in ms.
    pub cpu_ms_per_second: f64,
    /// The use of each GPU engine type of the process in percent (`GPU Engine` counters).
    pub gpu_engines: Vec<(String, f64)>,
    /// Private memory of the process at the end, in MB.
    pub private_mb: f64,
    /// GPU memory of the process (local segment) after the warm-up, in MB.
    pub gpu_mb_start: f64,
    /// GPU memory of the process at the end, in MB.
    pub gpu_mb_end: f64,
    /// Dedicated GPU memory of the process (`GPU Process Memory` counter) after the
    /// warm-up, the highest value during the run, and at the end, in MB.
    pub dedicated_mb: (f64, f64, f64),
    /// The bytes of one picture.
    pub picture_bytes: u64,
    /// The counts of the player at the end.
    pub stats: PlayStats,
    /// `WM_PAINT` messages posted by the driver for each second.
    pub posts_per_second: f64,
    /// Drawn frames of the window for each second.
    pub renders_per_second: f64,
}

struct Host {
    player: Entity<Player>,
}

impl Render for Host {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        RENDERS.fetch_add(1, Ordering::Relaxed);
        div().size_full().bg(black()).child(video(&self.player))
    }
}

/// Plays `case` in a hidden window (or leaves it paused on its first frame when `play` is
/// false): `warmup` seconds, then `seconds` measured. Returns the numbers after the window
/// closed.
pub fn run(case: Case, warmup: f64, seconds: f64, play: bool) -> Report {
    let path = clip_path(&case);
    let (tx, rx) = mpsc::channel();
    // Every run is bounded: the process ends itself when the run does not finish in time.
    let limit = Duration::from_secs_f64(warmup + seconds + 15.0);
    std::thread::spawn(move || {
        std::thread::sleep(limit);
        eprintln!("the run did not finish in {} s: stop", limit.as_secs());
        std::process::exit(3);
    });
    fn stage(name: &str) {
        if std::env::var_os("FN8_BENCH_TRACE").is_some() {
            eprintln!("bench: {name} at {:?}", std::time::SystemTime::now());
        }
    }
    gpui_platform::application().run(move |cx| {
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds {
                origin: point(px(0.0), px(0.0)),
                size: size(px(case.area.0 as f32), px(case.area.1 as f32)),
            })),
            titlebar: Some(TitlebarOptions {
                title: Some(TITLE.into()),
                ..Default::default()
            }),
            focus: false,
            show: false,
            // A hidden window is inactive; GPUI would draw it at 30 fps at most.
            inactive_frame_interval: None,
            ..Default::default()
        };
        let area = case.area;
        let window = cx.open_window(options, move |window, cx| {
            // The window size is in logical pixels. A resize here would call `SetWindowPos`
            // with no `SWP_NOACTIVATE`, so the bench keeps the size of the options; at a
            // scale other than 1.0 the element measures a larger area, and the report says so.
            if window.scale_factor() != 1.0 {
                eprintln!(
                    "display scale {}: the area is scaled",
                    window.scale_factor()
                );
            }
            let player = Player::open(&path, area, window, cx).expect("open the clip");
            cx.new(|_| Host { player })
        });
        cx.spawn(async move |cx| {
            let window = window.await.expect("open the hidden window");
            let hwnd = find_window().expect("find the hidden window");
            // A hidden GPUI window has a client area of 0 x 0 (`CW_USEDEFAULT` with a style
            // that is not overlapped), so its renderer draws 1 x 1 pixel. Give it the size of
            // the area. `SetWindowPos` with no `SWP_SHOWWINDOW` keeps it hidden.
            let client = size_hidden_window(hwnd, area);
            cx.background_executor()
                .timer(Duration::from_millis(100))
                .await;
            if client != area {
                eprintln!("the hidden window has a client area of {client:?}, not {area:?}");
            }
            let stop = Arc::new(AtomicBool::new(false));
            let driver = {
                let stop = Arc::clone(&stop);
                std::thread::spawn(move || drive(hwnd, &stop))
            };
            let player = window
                .update(cx, |host, _, _| host.player.clone())
                .expect("the window");
            if play {
                player.update(cx, |p, cx| p.play(cx));
            }
            stage("playing");
            cx.background_executor()
                .timer(Duration::from_secs_f64(warmup))
                .await;
            // The counter thread opens its queries during the last part of the warm-up.
            let (counters_stop, counters_out) = counters_thread();
            cx.background_executor()
                .timer(Duration::from_millis(300))
                .await;
            let start = Snapshot::take(&player, cx);
            stage("start snapshot");
            cx.background_executor()
                .timer(Duration::from_secs_f64(seconds))
                .await;
            let end = Snapshot::take(&player, cx);
            stage("end snapshot");
            let _ = counters_stop.send(());
            // One picture of the hidden window, drawn off screen with no present.
            let picture = window
                .update(cx, |_, window, _| window.render_to_image())
                .ok()
                .and_then(Result::ok);
            if let Some(picture) = picture {
                let file = frame_path(&case, play);
                if let Err(e) = picture.save(&file) {
                    eprintln!("the picture was not saved: {e}");
                }
            }
            stop.store(true, Ordering::Release);
            let _ = driver.join();
            let picture_bytes = player.read_with(cx, |p, _| {
                let info = p.info();
                let (w, h) = fn8_player::fit(info.width, info.height, area.0, area.1);
                u64::from(w) * u64::from(h) * 4
            });
            stage("driver stopped");
            let gpu = counters_out.recv().unwrap_or_default();
            stage("counters read");
            let _ = tx.send(end.report(&start, picture_bytes, gpu));
            cx.update(|cx| cx.quit());
            stage("quit");
        })
        .detach();
    });
    rx.recv().expect("the run reported")
}

/// The state of the process and the player at one time.
struct Snapshot {
    at: Instant,
    cpu: Duration,
    stats: PlayStats,
    gpu_bytes: u64,
    posts: u64,
    renders: u64,
}

impl Snapshot {
    fn take(player: &Entity<Player>, cx: &mut gpui::AsyncApp) -> Self {
        Self {
            at: Instant::now(),
            cpu: cpu_time(),
            stats: player.read_with(cx, |p, _| p.stats()),
            gpu_bytes: gpu_memory(),
            posts: POSTS.load(Ordering::Relaxed),
            renders: RENDERS.load(Ordering::Relaxed),
        }
    }

    fn report(self, start: &Snapshot, picture_bytes: u64, gpu: GpuCounters) -> Report {
        let seconds = (self.at - start.at).as_secs_f64();
        let shown = (self.stats.shown - start.stats.shown) as f64;
        let dropped = (self.stats.dropped - start.stats.dropped) as f64;
        let (first, peak, last) = gpu.memory;
        Report {
            seconds,
            shown_per_second: shown / seconds,
            dropped_percent: 100.0 * dropped / (shown + dropped).max(1.0),
            cpu_ms_per_second: (self.cpu - start.cpu).as_secs_f64() * 1000.0 / seconds,
            gpu_engines: gpu.engines,
            private_mb: private_bytes() as f64 / 1e6,
            gpu_mb_start: start.gpu_bytes as f64 / 1e6,
            gpu_mb_end: self.gpu_bytes as f64 / 1e6,
            dedicated_mb: (first / 1e6, peak / 1e6, last / 1e6),
            picture_bytes,
            posts_per_second: (self.posts - start.posts) as f64 / seconds,
            renders_per_second: (self.renders - start.renders) as f64 / seconds,
            stats: self.stats,
        }
    }
}

/// Reads the GPU counters on a thread of its own, so that the slow counter calls never
/// block the window thread. Returns the stop signal and the result.
fn counters_thread() -> (mpsc::Sender<()>, mpsc::Receiver<GpuCounters>) {
    let (stop_tx, stop_rx) = mpsc::channel();
    let (out_tx, out_rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = out_tx.send(gpu_counters(&stop_rx));
    });
    (stop_tx, out_rx)
}

/// `WM_PAINT` messages that the driver posted.
static POSTS: AtomicU64 = AtomicU64::new(0);
/// Renders of the host view (one for each drawn frame of the window).
static RENDERS: AtomicU64 = AtomicU64::new(0);

/// Posts `WM_PAINT` to the hidden window after each frame of the compositor.
fn drive(hwnd: isize, stop: &AtomicBool) {
    let hwnd = HWND(hwnd as *mut _);
    while !stop.load(Ordering::Acquire) {
        // SAFETY: plain calls; the window belongs to this process and lives until the
        // driver stops.
        unsafe {
            if DwmFlush().is_err() {
                std::thread::sleep(Duration::from_millis(16));
            }
            let _ = PostMessageW(Some(hwnd), WM_PAINT, WPARAM(0), LPARAM(0));
        }
        POSTS.fetch_add(1, Ordering::Relaxed);
    }
}

/// Sizes the hidden window so that its client area is `area` (device pixels), without
/// showing, activating, moving or raising it. Returns the client size that it got.
fn size_hidden_window(hwnd: isize, area: (u32, u32)) -> (u32, u32) {
    let hwnd = HWND(hwnd as *mut _);
    let flags = SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOMOVE | SWP_NOOWNERZORDER;
    let client = || {
        let mut rect = RECT::default();
        // SAFETY: a window of this process and an out parameter.
        let _ = unsafe { GetClientRect(hwnd, &mut rect) };
        (rect.right - rect.left, rect.bottom - rect.top)
    };
    let (mut w, mut h) = (area.0 as i32, area.1 as i32);
    for _ in 0..3 {
        // SAFETY: a window of this process; no flag shows or activates it.
        let _ = unsafe { SetWindowPos(hwnd, None, 0, 0, w, h, flags) };
        let (cw, ch) = client();
        if (cw, ch) == (area.0 as i32, area.1 as i32) {
            break;
        }
        // The frame takes the rest: grow the window by the difference.
        w += area.0 as i32 - cw;
        h += area.1 as i32 - ch;
    }
    let (cw, ch) = client();
    (cw.max(0) as u32, ch.max(0) as u32)
}

/// The hidden window of this thread with the title [`TITLE`].
fn find_window() -> Option<isize> {
    unsafe extern "system" fn each(hwnd: HWND, found: LPARAM) -> BOOL {
        let mut text = [0u16; 64];
        // SAFETY: `hwnd` comes from `EnumThreadWindows`; `found` points to the `isize` of
        // `find_window`, which outlives the enumeration.
        unsafe {
            let n = GetWindowTextW(hwnd, &mut text);
            if String::from_utf16_lossy(&text[..n.max(0) as usize]) == TITLE {
                *(found.0 as *mut isize) = hwnd.0 as isize;
                return BOOL(0);
            }
        }
        BOOL(1)
    }
    let mut found: isize = 0;
    // SAFETY: the callback writes only to `found` during the call.
    unsafe {
        let _ = EnumThreadWindows(
            GetCurrentThreadId(),
            Some(each),
            LPARAM(&raw mut found as isize),
        );
    }
    (found != 0).then_some(found)
}

fn filetime(t: FILETIME) -> Duration {
    Duration::from_nanos(((u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)) * 100)
}

/// The CPU time (user and kernel) of this process.
fn cpu_time() -> Duration {
    let (mut create, mut exit, mut kernel, mut user) = Default::default();
    // SAFETY: the pseudo handle of this process and four out parameters.
    unsafe {
        let _ = GetProcessTimes(
            GetCurrentProcess(),
            &mut create,
            &mut exit,
            &mut kernel,
            &mut user,
        );
    }
    filetime(kernel) + filetime(user)
}

/// The private bytes of this process.
fn private_bytes() -> u64 {
    let mut counters = PROCESS_MEMORY_COUNTERS_EX::default();
    // SAFETY: an out struct of the size passed.
    unsafe {
        let _ = GetProcessMemoryInfo(
            GetCurrentProcess(),
            (&raw mut counters).cast::<PROCESS_MEMORY_COUNTERS>(),
            size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
        );
    }
    counters.PrivateUsage as u64
}

/// The GPU memory (local segment) that this process uses, on all adapters.
pub fn gpu_memory() -> u64 {
    // SAFETY: DXGI calls on objects that this function owns; this creates no device.
    unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else {
            return 0;
        };
        let mut total = 0;
        let mut i = 0;
        while let Ok(adapter) = factory.EnumAdapters1(i) {
            i += 1;
            let Ok(adapter) = adapter.cast::<IDXGIAdapter3>() else {
                continue;
            };
            let mut info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
            if adapter
                .QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut info)
                .is_ok()
            {
                total += info.CurrentUsage;
            }
        }
        total
    }
}

/// The formatted values of each instance of the wildcard counter `counter`.
///
/// # Safety
/// `counter` belongs to a query that collected data at least once (twice for a rate).
unsafe fn counter_values(
    counter: windows::Win32::System::Performance::PDH_HCOUNTER,
) -> Vec<(String, f64)> {
    let mut out = Vec::new();
    // SAFETY: the buffer has the size that PDH asked for, and the items point into it.
    unsafe {
        let (mut bytes, mut count) = (0u32, 0u32);
        PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut bytes, &mut count, None);
        let mut buffer = vec![0u64; (bytes as usize).div_ceil(8).max(1)];
        let items = buffer.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
        if PdhGetFormattedCounterArrayW(
            counter,
            PDH_FMT_DOUBLE,
            &mut bytes,
            &mut count,
            Some(items),
        ) == 0
        {
            for item in std::slice::from_raw_parts(items, count as usize) {
                let name = item.szName.to_string().unwrap_or_default();
                out.push((name, item.FmtValue.Anonymous.doubleValue));
            }
        }
    }
    out
}

/// A PDH query with one wildcard counter of this process.
struct Counter {
    query: windows::Win32::System::Performance::PDH_HQUERY,
    counter: windows::Win32::System::Performance::PDH_HCOUNTER,
}

impl Counter {
    /// Opens `object(pid_<this process>_*)\name` and collects a first sample.
    fn open(object: &str, name: &str) -> Self {
        let path = HSTRING::from(format!(
            "\\{object}(pid_{}_*)\\{name}",
            // SAFETY: a plain call.
            unsafe { GetCurrentProcessId() }
        ));
        let mut query = Default::default();
        let mut counter = Default::default();
        // SAFETY: PDH calls with out parameters; the query closes on drop.
        unsafe {
            PdhOpenQueryW(None, 0, &mut query);
            PdhAddEnglishCounterW(query, &path, 0, &mut counter);
            PdhCollectQueryData(query);
        }
        Self { query, counter }
    }

    /// Collects a sample and returns the value of each instance.
    fn sample(&self) -> Vec<(String, f64)> {
        // SAFETY: the query of `open` collected before.
        unsafe {
            PdhCollectQueryData(self.query);
            counter_values(self.counter)
        }
    }
}

impl Drop for Counter {
    fn drop(&mut self) {
        // SAFETY: the query of `open`, closed once.
        unsafe { PdhCloseQuery(self.query) };
    }
}

/// The GPU counters of one run.
#[derive(Default)]
struct GpuCounters {
    /// The use of each engine type, summed over the engines of a type.
    engines: Vec<(String, f64)>,
    /// Dedicated GPU memory of the process at the start, the highest value and the end.
    memory: (f64, f64, f64),
}

/// Reads the GPU counters until `stop`: the engine use over the whole time, and the
/// dedicated memory every 100 ms.
fn gpu_counters(stop: &mpsc::Receiver<()>) -> GpuCounters {
    let engines = Counter::open("GPU Engine", "Utilization Percentage");
    let memory = Counter::open("GPU Process Memory", "Dedicated Usage");
    let total = |c: &Counter| c.sample().iter().map(|(_, v)| v).sum::<f64>();
    let first = total(&memory);
    let mut peak = first;
    let mut last = first;
    while let Err(mpsc::RecvTimeoutError::Timeout) = stop.recv_timeout(Duration::from_millis(100)) {
        last = total(&memory);
        peak = peak.max(last);
    }
    let mut out: Vec<(String, f64)> = Vec::new();
    for (name, value) in engines.sample() {
        let kind = name.split("engtype_").nth(1).unwrap_or("other").to_string();
        match out.iter_mut().find(|(k, _)| *k == kind) {
            Some(entry) => entry.1 += value,
            None => out.push((kind, value)),
        }
    }
    out.retain(|(k, v)| *v > 0.0 || k == "3D");
    GpuCounters {
        engines: out,
        memory: (first, peak, last),
    }
}

/// One line of the report.
pub fn line(case: &Case, r: &Report) -> String {
    let engines = if r.gpu_engines.is_empty() {
        "no GPU engine".to_string()
    } else {
        r.gpu_engines
            .iter()
            .map(|(k, v)| format!("{k} {v:.1} %"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    format!(
        "{} in {}x{}: {:.1} fps shown, {:.2} % dropped, CPU {:.0} ms/s, GPU {engines}, private {:.0} MB, GPU memory (DXGI) {:.0} -> {:.0} MB, dedicated (PDH) {:.1} -> peak {:.1} -> {:.1} MB, window frames {:.1}/s, paint messages {:.1}/s, picture {:.1} MB, {} shown and {} dropped in all ({:.1} s)",
        case.name,
        case.area.0,
        case.area.1,
        r.shown_per_second,
        r.dropped_percent,
        r.cpu_ms_per_second,
        r.private_mb,
        r.gpu_mb_start,
        r.gpu_mb_end,
        r.dedicated_mb.0,
        r.dedicated_mb.1,
        r.dedicated_mb.2,
        r.renders_per_second,
        r.posts_per_second,
        r.picture_bytes as f64 / 1e6,
        r.stats.shown,
        r.stats.dropped,
        r.seconds
    )
}
