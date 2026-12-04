//! The Windows part: window, swap chain, GPU load, owner protection.

mod display;
mod gpu;
mod guard;
mod window;

use std::time::{Duration, Instant};

use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

use crate::calibrate::{self, Calibrator};
use crate::options::{Load, PresentMode, RunOptions};
use crate::report::{BenchReport, DisplayCheck, SmokeReport};
use crate::restore::RestoreGuard;
use crate::stats::FrameStats;
use display::ExclusiveRestore;
use gpu::{Gpu, OffscreenSurface, SwapSurface};
use window::{Placement, Window};

/// Seconds that the watchdog allows after the planned end of a run.
const WATCHDOG_SLACK_SECONDS: u64 = 10;
/// Presents of `--smoke-hidden`.
const SMOKE_PRESENTS: u32 = 60;

/// A failed run.
#[derive(Debug, thiserror::Error)]
pub enum BenchError {
    /// A Windows call failed.
    #[error("{call}: {source}")]
    Windows {
        /// The failed call.
        call: &'static str,
        /// The error.
        source: windows::core::Error,
    },
    /// The PC lacks something that the bench needs.
    #[error("{0}")]
    Unsupported(String),
    /// The HLSL did not compile.
    #[error("shader compile failed: {0}")]
    Shader(String),
}

/// Adds the call name to a Windows error.
trait Context<T> {
    fn ctx(self, call: &'static str) -> Result<T, BenchError>;
}

impl<T> Context<T> for windows::core::Result<T> {
    fn ctx(self, call: &'static str) -> Result<T, BenchError> {
        self.map_err(|source| BenchError::Windows { call, source })
    }
}

/// A finished (or interrupted) measurement run.
pub struct RunOutput {
    /// The `--out` report.
    pub report: BenchReport,
    /// Every measured present-to-present time in milliseconds.
    pub frame_times: Vec<f64>,
}

fn dpi_aware() {
    // SAFETY: plain process setting. It fails when already set, which is fine.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

/// The surface of a run.
enum Surface {
    Swap(SwapSurface),
    Offscreen(OffscreenSurface),
}

impl Surface {
    fn size(&self) -> (u32, u32) {
        match self {
            Surface::Swap(s) => s.size,
            Surface::Offscreen(s) => s.size,
        }
    }

    /// Pumps window messages, draws and presents one frame.
    fn frame(&mut self, gpu: &Gpu, load: Load, loops: u32, time: f32) -> Result<(), BenchError> {
        window::pump();
        match self {
            Surface::Swap(s) => s.frame(gpu, load, loops, time).map(|_| ()),
            Surface::Offscreen(s) => s.frame(gpu, load, loops, time),
        }
    }
}

/// What the render loop measured.
struct Measured {
    loops: u32,
    frame_times: Vec<f64>,
    measured_seconds: f64,
    fullscreen_kept: Option<bool>,
}

/// Runs the bench: window and swap chain (or texture), calibration, warmup, measurement.
/// Every exit path closes the window and leaves exclusive fullscreen before it returns.
pub fn run(options: &RunOptions) -> Result<RunOutput, BenchError> {
    dpi_aware();
    guard::install_handlers();
    let calibration = if options.calibrates() {
        calibrate::SECONDS
    } else {
        0
    };
    let planned = calibration + u64::from(options.warmup) + u64::from(options.seconds);
    guard::start_monitor(
        options.present.covers_screen(),
        Duration::from_secs(planned + WATCHDOG_SLACK_SECONDS),
    );
    let _awake = guard::ExecutionState::hold();

    let gpu = Gpu::new()?;
    let result = render(&gpu, options);
    // The window is closed and the display restored here.
    guard::mark_done();
    let (measured, size, refresh_hz, tearing) = result?;
    let reason = guard::stop_reason();
    let report = BenchReport {
        tool: "fn8-bench",
        present: options.present.name(),
        load: options.load.name(),
        width: size.0,
        height: size.1,
        refresh_hz,
        adapter: gpu.adapter_name.clone(),
        tearing,
        loops: measured.loops,
        calibrated: options.calibrates(),
        target_fps: options.target_fps,
        warmup_seconds: options.warmup,
        seconds: options.seconds,
        measured_seconds: measured.measured_seconds,
        stats: FrameStats::from_frame_times_ms(&measured.frame_times),
        fullscreen_kept: measured.fullscreen_kept,
        interrupted: reason.is_some(),
        interrupt_reason: reason,
        stop_latency_ms: guard::input_latency_ms(),
    };
    Ok(RunOutput {
        report,
        frame_times: measured.frame_times,
    })
}

/// The part of [`run`] that owns the window and the fullscreen state.
fn render(
    gpu: &Gpu,
    options: &RunOptions,
) -> Result<(Measured, (u32, u32), u32, bool), BenchError> {
    let monitor = window::primary_monitor_rect()?;
    let monitor_size = (
        (monitor.right - monitor.left) as u32,
        (monitor.bottom - monitor.top) as u32,
    );
    let desktop = display::current();

    // Declaration order matters on an early return or a panic: locals drop in reverse, so
    // the surface goes first, then the restore guard leaves fullscreen (it holds its own
    // swap chain reference), then the window closes.
    let window = match options.present {
        PresentMode::Offscreen => None,
        _ => Some(Window::create(Placement::Cover(monitor))?),
    };
    let mut exclusive_guard = None;
    let mut surface = match (options.present, &window) {
        (PresentMode::Exclusive { resolution }, Some(window)) => {
            let mut swap = SwapSurface::new(gpu, window.hwnd(), monitor_size, true)?;
            display::arm();
            exclusive_guard = Some(RestoreGuard::new(ExclusiveRestore {
                swap_chain: swap.swap_chain.clone(),
            }));
            let refresh = match resolution {
                Some(_) => 0,
                None => desktop.map_or(0, |m| m.refresh_hz),
            };
            swap.enter_exclusive(gpu, resolution.unwrap_or(monitor_size), refresh)?;
            Surface::Swap(swap)
        }
        (_, Some(window)) => {
            Surface::Swap(SwapSurface::new(gpu, window.hwnd(), monitor_size, false)?)
        }
        (_, None) => Surface::Offscreen(OffscreenSurface::new(gpu, monitor_size)?),
    };
    let tearing = matches!(&surface, Surface::Swap(s) if s.tearing());
    let refresh_hz = display::current().map_or(0, |m| m.refresh_hz);

    let measured = render_loop(gpu, &mut surface, options)?;
    let fullscreen_kept = match (&surface, exclusive_guard.is_some()) {
        (Surface::Swap(s), true) => Some(s.is_fullscreen()),
        _ => None,
    };
    let size = surface.size();
    if let Some(guard) = exclusive_guard.as_mut() {
        guard.restore_now();
    }
    drop(surface);
    drop(window);
    Ok((
        Measured {
            fullscreen_kept,
            ..measured
        },
        size,
        refresh_hz,
        tearing,
    ))
}

fn render_loop(
    gpu: &Gpu,
    surface: &mut Surface,
    options: &RunOptions,
) -> Result<Measured, BenchError> {
    let start = Instant::now();
    let time = || start.elapsed().as_secs_f32();
    let load = options.load;
    let mut loops = match load {
        Load::Heavy => options.loops.unwrap_or(calibrate::START_LOOPS),
        Load::Light => 0,
    };
    let stopped = || guard::stop_reason().is_some();
    let empty = |loops| Measured {
        loops,
        frame_times: Vec::new(),
        measured_seconds: 0.0,
        fullscreen_kept: None,
    };

    if options.calibrates() {
        let mut calibrator = Calibrator::new(options.target_fps);
        for step_seconds in calibrate::STEP_SECONDS {
            let step = Instant::now();
            let mut frames = 0u32;
            while step.elapsed().as_secs_f64() < step_seconds {
                if stopped() {
                    return Ok(empty(calibrator.loops()));
                }
                surface.frame(gpu, load, calibrator.loops(), time())?;
                frames += 1;
            }
            calibrator.update(f64::from(frames) / step.elapsed().as_secs_f64());
        }
        loops = calibrator.loops();
    }

    let warmup_end = Instant::now() + Duration::from_secs(u64::from(options.warmup));
    let mut last = Instant::now();
    while last < warmup_end {
        if stopped() {
            return Ok(empty(loops));
        }
        surface.frame(gpu, load, loops, time())?;
        last = Instant::now();
    }

    let seconds = Duration::from_secs(u64::from(options.seconds));
    let expected = (options.seconds as usize) * (options.target_fps as usize) * 2;
    let mut frame_times = Vec::with_capacity(expected);
    let measure_start = last;
    while last - measure_start < seconds && !stopped() {
        surface.frame(gpu, load, loops, time())?;
        let now = Instant::now();
        frame_times.push((now - last).as_secs_f64() * 1000.0);
        last = now;
    }
    Ok(Measured {
        loops,
        frame_times,
        measured_seconds: (last - measure_start).as_secs_f64(),
        fullscreen_kept: None,
    })
}

/// `--smoke-hidden`: the window and swap chain code with a hidden 256 x 256 tool window at
/// (-32000, -32000) that never activates, for 60 presents of the light load.
pub fn smoke_hidden() -> Result<SmokeReport, BenchError> {
    dpi_aware();
    guard::install_handlers();
    guard::start_monitor(false, Duration::from_secs(WATCHDOG_SLACK_SECONDS));
    // SAFETY: GetForegroundWindow has no preconditions.
    let foreground = unsafe { GetForegroundWindow() };
    let start = Instant::now();
    let gpu = Gpu::new()?;
    let window = Window::create(Placement::Hidden)?;
    let surface = SwapSurface::new(&gpu, window.hwnd(), (256, 256), false)?;
    let mut occluded = 0;
    let mut foreground_changed = false;
    for i in 0..SMOKE_PRESENTS {
        window::pump();
        if surface.frame(&gpu, Load::Light, 0, i as f32 / 60.0)? {
            occluded += 1;
        }
        // SAFETY: GetForegroundWindow has no preconditions.
        foreground_changed |= unsafe { GetForegroundWindow() } != foreground;
    }
    let seconds = start.elapsed().as_secs_f64();
    let tearing = surface.tearing();
    drop(surface);
    drop(window);
    guard::mark_done();
    Ok(SmokeReport {
        presents: SMOKE_PRESENTS,
        occluded,
        tearing,
        seconds,
        foreground_changed,
    })
}

/// `--restore-display`: resets the primary display to its registry mode if it differs.
pub fn restore_display() -> Result<DisplayCheck, BenchError> {
    dpi_aware();
    display::restore_display().map_err(BenchError::Unsupported)
}
