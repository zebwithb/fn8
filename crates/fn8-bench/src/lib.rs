//! Synthetic game for the automatic FPS A/B test.
//!
//! Work package WP-T2 (`docs/workplan/WP-T2.md`). `scripts/auto-fps-ab.ps1` runs the
//! `fn8-bench` binary with and without the recorder and compares the frame times.
//! See `docs/auto-tests.md`.
//!
//! # API
//!
//! - [`Command::parse`]: the command line ([`USAGE`]).
//! - `run(&RunOptions) -> Result<RunOutput, BenchError>` (Windows): D3D11 with a
//!   `DXGI_SWAP_EFFECT_FLIP_DISCARD` swap chain, sync interval 0, `DXGI_PRESENT_ALLOW_TEARING`
//!   when the system supports it (not in exclusive fullscreen). Present modes:
//!   - `borderless`: a topmost `WS_POPUP` tool window over the primary monitor.
//!   - `exclusive`: `SetFullscreenState(TRUE)` on the primary output, at the current mode or
//!     at `--resolution`. A [`RestoreGuard`] leaves fullscreen on every exit path.
//!   - `offscreen`: a texture with 3 frames in flight. For development only.
//!
//!   Loads: `heavy` (a pixel shader loop; a 3 s calibration finds the loop count for
//!   `--target-fps` unless `--loops` fixes it) and `light` (a trivial shader, no cap).
//!   It measures the QPC time of each present for `--seconds` after `--warmup` seconds.
//! - Owner protection (Windows): in the screen-covering modes the run stops within 100 ms on
//!   new keyboard or mouse input (`GetLastInputInfo`), a session lock or display off, and the
//!   exit code is [`EXIT_INTERRUPTED`]. Ctrl+C stops every mode the same way.
//!   `SetThreadExecutionState(ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED)` holds
//!   while it runs. A watchdog thread resets the display and exits with [`EXIT_WATCHDOG`] at
//!   calibration + warmup + seconds + 10 s. A panic hook and the console handler reset the
//!   display mode too.
//! - `smoke_hidden() -> Result<SmokeReport, BenchError>` (Windows): the same window and
//!   swap chain code in a hidden 256 x 256 tool window at (-32000, -32000) that never
//!   activates, for 60 presents.
//! - `restore_display() -> Result<DisplayCheck, BenchError>` (Windows): resets the primary
//!   display to its registry mode if the current mode differs.
//! - [`BenchReport`] (`--out`), [`write_frame_times`] (`--frame-times`, a JSON array in ms),
//!   [`FrameStats`] (the `scripts/perf-ab.ps1` definitions of average FPS and 1% low),
//!   [`Calibrator`], [`RestoreGuard`].

pub mod calibrate;
pub mod options;
pub mod report;
pub mod restore;
pub mod stats;
#[cfg(windows)]
mod win;

pub use calibrate::Calibrator;
pub use options::{Command, Load, PresentMode, RunOptions, USAGE, UsageError};
pub use report::{BenchReport, DisplayCheck, InterruptReason, SmokeReport, write_frame_times};
pub use restore::{Restore, RestoreGuard};
pub use stats::FrameStats;
#[cfg(windows)]
pub use win::{BenchError, RunOutput, restore_display, run, smoke_hidden};

/// Exit code: an error.
pub const EXIT_ERROR: u8 = 1;
/// Exit code: a wrong command line.
pub const EXIT_USAGE: u8 = 2;
/// Exit code: the owner (input, lock, display off) or Ctrl+C stopped the run.
pub const EXIT_INTERRUPTED: u8 = 3;
/// Exit code: the watchdog ended the run.
pub const EXIT_WATCHDOG: u8 = 4;
