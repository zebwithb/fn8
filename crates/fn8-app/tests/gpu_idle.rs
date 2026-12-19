//! `gpu_idle`: the cost of the Settings screen at 2560 x 1440 while it is idle, with the
//! method of `docs/research/cpui-spike.md` section 2. It needs the GPU, so it runs only with
//! `--ignored`:
//!
//! `scripts/low.cmd cargo test -p fn8-app --release --test gpu_idle -- --ignored`
//!
//! The limit of the CPU time is for a release build: a debug build costs about 2 times more.
//!
//! The window is hidden (`show: false`): Windows sends no paint message to a hidden window, so
//! the test sends one each 16 ms itself (`shell::paint_hidden_windows`), as Windows does for a
//! visible window on each vertical blank of a 60 Hz screen; GPUI draws a frame only when a view
//! changed. The test draws 1 frame on the GPU (the time from the start of the process to the
//! end of that frame), then waits 13 s and reads each second: the frames that the window
//! drew, private memory, working set and CPU time of the process. The first 3 s do not count.
//! A hidden PowerShell reads the counter `\GPU Engine(pid_<pid>_*)\Utilization Percentage` in
//! the same seconds. The backend is the mock: the test touches no file of the user.
//!
//! The run fails above the limits [`MAX_FRAMES`], [`MAX_PRIVATE_MB`] and [`MAX_CPU_MS`].

mod common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use fn8_app::model::{AppModel, Startup, quiet_app};
use fn8_app::shell::{self, AppView, Route};
use fn8_app::{icons, kit};
use fn8_ui::Backend;
use gpui::{
    AnyWindowHandle, App, AppContext as _, Bounds, Point, QuitMode, WindowBounds, WindowHandle,
    WindowOptions, px, size,
};
use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX};
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

const WIDTH: u32 = 2560;
const HEIGHT: u32 = 1440;
/// The seconds that do not count, then the seconds that do.
const WARM_UP: u64 = 3;
const SAMPLES: u64 = 10;
/// The frames of an idle window in the 10 s: none.
const MAX_FRAMES: u64 = 0;
/// The private memory of the process: 123 MB in the release and the debug build on
/// 2026-12-19. The limit fails at about 2 times the measure.
const MAX_PRIVATE_MB: f64 = 250.0;
/// The CPU time of the process in 1 s, on average, in a release build: 10.9 ms on 2026-12-19
/// with the paint messages of the test (7 steps of the 15.6 ms clock of `GetProcessTimes` in
/// 10 s). The limit fails at about 2 times the measure: 20 ms is 2 % of 1 core.
const MAX_CPU_MS: f64 = 20.0;

/// The memory of this process: (private bytes, working set bytes).
fn memory() -> (u64, u64) {
    let mut counters = PROCESS_MEMORY_COUNTERS_EX::default();
    // SAFETY: the pseudo handle of this process; `counters` lives for the call and its size
    // is given.
    unsafe {
        GetProcessMemoryInfo(
            GetCurrentProcess(),
            (&raw mut counters).cast(),
            size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
        )
    }
    .expect("the memory of the process");
    (counters.PrivateUsage as u64, counters.WorkingSetSize as u64)
}

fn ticks(time: FILETIME) -> u64 {
    (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
}

/// The creation time of the process in 100 ns ticks.
fn created() -> u64 {
    let (mut created, mut exited, mut kernel, mut user) = Default::default();
    // SAFETY: the pseudo handle of this process; each FILETIME lives for the call.
    unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &mut created,
            &mut exited,
            &mut kernel,
            &mut user,
        )
    }
    .expect("the times of the process");
    ticks(created)
}

fn now() -> u64 {
    // SAFETY: no arguments; it returns the system time.
    ticks(unsafe { GetSystemTimeAsFileTime() })
}

/// Start a hidden PowerShell that reads the GPU engine counter of `pid` each second for
/// `samples` seconds and prints the sum over the engines of each sample.
fn gpu_counter(pid: u32, samples: u64) -> std::process::Child {
    use std::os::windows::process::CommandExt as _;
    /// No console window for the child.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let script = format!(
        "$ErrorActionPreference='SilentlyContinue'; \
         $s = Get-Counter -Counter '\\GPU Engine(pid_{pid}_*)\\Utilization Percentage' \
         -SampleInterval 1 -MaxSamples {samples}; \
         foreach ($x in $s) {{ $n = $x.CounterSamples.Count; \
         $v = ($x.CounterSamples | Measure-Object -Property CookedValue -Sum).Sum; \
         Write-Output \"$n $v\" }}"
    );
    std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("powershell")
}

/// 1 second of the measure: the frames, the memory and the CPU time.
struct Second {
    frames: u64,
    private: u64,
    working: u64,
    cpu_ms: f64,
}

fn main() {
    if !std::env::args().any(|arg| arg == "--ignored") {
        println!("gpu_idle: ignored (it needs the GPU; run it with -- --ignored)");
        return;
    }
    gpui_platform::application()
        .with_assets(icons::Assets)
        .with_quit_mode(QuitMode::Explicit)
        .run(|cx: &mut App| {
            kit::init(cx);
            shell::init(cx);
            cx.spawn(async move |cx| {
                let backend: Arc<dyn Backend> = Arc::new(common::themed_mock(true));
                let options = WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds {
                        origin: Point::default(),
                        size: size(px(WIDTH as f32), px(HEIGHT as f32)),
                    })),
                    show: false,
                    focus: false,
                    titlebar: None,
                    ..Default::default()
                };
                let window: WindowHandle<AppView> = cx
                    .update(|cx| {
                        let model =
                            cx.new(|cx| AppModel::new(quiet_app(backend), Startup::Quiet, cx));
                        cx.open_window(options, move |window, cx| {
                            cx.new(|cx| {
                                AppView::new(
                                    model,
                                    Route::settings(Some("capture")),
                                    false,
                                    window,
                                    cx,
                                )
                            })
                        })
                    })
                    .await
                    .expect("the hidden window");
                let any: AnyWindowHandle = window.into();
                assert_eq!(shell::size_hidden_windows(WIDTH, HEIGHT), 1);
                // The first frame: layout, text, and the draw on the GPU.
                let image = any
                    .update(cx, |_, window, cx| {
                        window.draw(cx).clear(cx);
                        window.render_to_image()
                    })
                    .expect("the window")
                    .expect("a frame");
                let first_frame_ms = (now() - created()) / 10_000;
                assert_eq!((image.width(), image.height()), (WIDTH, HEIGHT));
                drop(image);

                let frames = |cx: &mut gpui::AsyncApp| {
                    window
                        .update(cx, |view, _, _| view.frames())
                        .expect("the window")
                };
                let counter = gpu_counter(std::process::id(), WARM_UP + SAMPLES);
                let mut rows: Vec<Second> = Vec::new();
                let mut cpu_before = shell_cpu();
                let mut frames_before = frames(cx);
                for second in 0..WARM_UP + SAMPLES {
                    let end = Instant::now() + Duration::from_secs(1);
                    while Instant::now() < end {
                        shell::paint_hidden_windows();
                        cx.background_executor()
                            .timer(Duration::from_millis(16))
                            .await;
                    }
                    let cpu = shell_cpu();
                    let (private, working) = memory();
                    let drawn = frames(cx);
                    if second >= WARM_UP {
                        rows.push(Second {
                            frames: drawn - frames_before,
                            private,
                            working,
                            cpu_ms: (cpu - cpu_before).as_secs_f64() * 1000.0,
                        });
                    }
                    cpu_before = cpu;
                    frames_before = drawn;
                }
                let gpu = counter.wait_with_output().expect("the counter");
                let gpu = String::from_utf8_lossy(&gpu.stdout).into_owned();
                let mb = |bytes: u64| bytes as f64 / 1e6;
                let average = |f: &dyn Fn(&Second) -> f64| {
                    rows.iter().map(f).sum::<f64>() / rows.len() as f64
                };
                let frames_total: u64 = rows.iter().map(|row| row.frames).sum();
                let private_max = rows.iter().map(|r| mb(r.private)).fold(0.0, f64::max);
                let cpu_average = average(&|r| r.cpu_ms);
                println!("gpu_idle: Settings, hidden, {WIDTH} x {HEIGHT}, mock backend");
                println!("first frame from process start: {first_frame_ms} ms");
                println!("frames in {SAMPLES} s with a paint message each 16 ms: {frames_total}");
                println!(
                    "private memory: {:.1} MB average, {private_max:.1} MB max",
                    average(&|r| mb(r.private)),
                );
                println!(
                    "working set: {:.1} MB average, {:.1} MB max",
                    average(&|r| mb(r.working)),
                    rows.iter().map(|r| mb(r.working)).fold(0.0, f64::max)
                );
                println!(
                    "CPU time per second: {cpu_average:.2} ms average, {:.2} ms max",
                    rows.iter().map(|r| r.cpu_ms).fold(0.0, f64::max)
                );
                println!("GPU engine samples (instances, sum of percent), 1 each second:");
                for line in gpu.lines() {
                    println!("  {line}");
                }
                let mut failures = Vec::new();
                if frames_total > MAX_FRAMES {
                    failures.push(format!("{frames_total} frames, limit {MAX_FRAMES}"));
                }
                if private_max > MAX_PRIVATE_MB {
                    failures.push(format!("{private_max:.1} MB, limit {MAX_PRIVATE_MB} MB"));
                }
                if cpu_average > MAX_CPU_MS {
                    failures.push(format!("{cpu_average:.2} ms CPU, limit {MAX_CPU_MS} ms"));
                }
                // The GPU while idle: each sample after the warm-up must be 0 %.
                let busy: Vec<f64> = gpu
                    .lines()
                    .skip(WARM_UP as usize)
                    .filter_map(|line| line.split_whitespace().nth(1))
                    .filter_map(|value| value.replace(',', ".").parse::<f64>().ok())
                    .collect();
                if busy.is_empty() {
                    failures.push("no GPU sample after the warm-up".to_owned());
                } else if busy.iter().any(|percent| *percent > 0.0) {
                    failures.push(format!("the GPU worked while idle: {busy:?} %"));
                }
                for failure in &failures {
                    eprintln!("FAIL {failure}");
                }
                println!("gpu_idle: {} failures", failures.len());
                std::process::exit(i32::from(!failures.is_empty()));
            })
            .detach();
        });
}

/// The CPU time of the process.
fn shell_cpu() -> Duration {
    fn8_app::shell::process_cpu_time()
}
