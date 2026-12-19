//! `gpu_idle`: the cost of the Settings screen at 2560 x 1440 while it is idle, with the
//! method of `docs/research/cpui-spike.md` section 2. It needs the GPU, so it runs only with
//! `--ignored`:
//!
//! `scripts/low.cmd cargo test -p fn8-app --release --test gpu_idle -- --ignored`
//!
//! The window is hidden (`show: false`): Windows sends no paint message to a hidden window, so
//! GPUI draws it only when the test asks. The test draws 1 frame on the GPU (the time from the
//! start of the process to the end of that frame), then waits 13 s and reads each second:
//! private memory, working set and CPU time of the process. The first 3 s do not count. A
//! hidden PowerShell reads the counter `\GPU Engine(pid_<pid>_*)\Utilization Percentage` in the
//! same seconds. The backend is the mock: the test touches no file of the user.

mod common;

use std::sync::Arc;
use std::time::Duration;

use fn8_app::model::AppModel;
use fn8_app::shell::{self, AppView, SETTINGS};
use fn8_app::{icons, kit};
use fn8_ui::Backend;
use gpui::{
    AnyWindowHandle, App, AppContext as _, Bounds, Point, QuitMode, WindowBounds, WindowOptions,
    px, size,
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

/// (creation time, kernel + user CPU time) in 100 ns ticks.
fn times() -> (u64, u64) {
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
    (ticks(created), ticks(kernel) + ticks(user))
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
                // `AnyWindowHandle`: its update does not hold the root view, which the draw
                // renders.
                let window: AnyWindowHandle = cx
                    .update(|cx| {
                        let model = cx.new(|cx| AppModel::new(backend, cx));
                        cx.open_window(options, move |window, cx| {
                            cx.new(|cx| {
                                AppView::new(model, SETTINGS, Some("capture".into()), window, cx)
                            })
                        })
                    })
                    .await
                    .expect("the hidden window")
                    .into();
                assert_eq!(shell::size_hidden_windows(WIDTH, HEIGHT), 1);
                // The first frame: layout, text, and the draw on the GPU.
                let image = window
                    .update(cx, |_, window, cx| {
                        window.draw(cx).clear(cx);
                        window.render_to_image()
                    })
                    .expect("the window")
                    .expect("a frame");
                let (created, _) = times();
                let first_frame_ms = (now() - created) / 10_000;
                assert_eq!((image.width(), image.height()), (WIDTH, HEIGHT));
                drop(image);

                let counter = gpu_counter(std::process::id(), WARM_UP + SAMPLES);
                let mut rows = Vec::new();
                let (_, mut cpu_before) = times();
                for second in 0..WARM_UP + SAMPLES {
                    cx.background_executor().timer(Duration::from_secs(1)).await;
                    let (_, cpu) = times();
                    let (private, working) = memory();
                    if second >= WARM_UP {
                        rows.push((private, working, (cpu - cpu_before) as f64 / 10_000.0));
                    }
                    cpu_before = cpu;
                }
                let gpu = counter.wait_with_output().expect("the counter");
                let gpu = String::from_utf8_lossy(&gpu.stdout).into_owned();
                let mb = |bytes: u64| bytes as f64 / 1e6;
                let average = |f: &dyn Fn(&(u64, u64, f64)) -> f64| {
                    rows.iter().map(f).sum::<f64>() / rows.len() as f64
                };
                println!("gpu_idle: Settings, hidden, {WIDTH} x {HEIGHT}, mock backend");
                println!("first frame from process start: {first_frame_ms} ms");
                println!(
                    "private memory: {:.1} MB average, {:.1} MB max",
                    average(&|r| mb(r.0)),
                    rows.iter().map(|r| mb(r.0)).fold(0.0, f64::max)
                );
                println!(
                    "working set: {:.1} MB average, {:.1} MB max",
                    average(&|r| mb(r.1)),
                    rows.iter().map(|r| mb(r.1)).fold(0.0, f64::max)
                );
                println!(
                    "CPU time per second: {:.2} ms average, {:.2} ms max",
                    average(&|r| r.2),
                    rows.iter().map(|r| r.2).fold(0.0, f64::max)
                );
                println!("GPU engine samples (instances, sum of percent), 1 each second:");
                for line in gpu.lines() {
                    println!("  {line}");
                }
                std::process::exit(0);
            })
            .detach();
        });
}
