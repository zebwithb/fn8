//! The JSON files that `fn8-bench` writes.

use std::io::Write;
use std::path::Path;

use serde::Serialize;

use crate::stats::FrameStats;

/// Why a run stopped early.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum InterruptReason {
    /// Keyboard or mouse input after the start (`GetLastInputInfo`).
    OwnerInput,
    /// The session locked.
    SessionLocked,
    /// The display turned off.
    DisplayOff,
    /// Ctrl+C, Ctrl+Break or a console close.
    CtrlC,
    /// The window got `WM_CLOSE`.
    WindowClosed,
}

/// The `--out` report of a measurement run.
#[derive(Clone, Debug, Serialize)]
pub struct BenchReport {
    /// Always `fn8-bench`.
    pub tool: &'static str,
    /// `borderless`, `exclusive` or `offscreen`.
    pub present: &'static str,
    /// `heavy` or `light`.
    pub load: &'static str,
    /// Render size in pixels (the display mode size in exclusive fullscreen).
    pub width: u32,
    /// Render size in pixels.
    pub height: u32,
    /// The refresh rate of the primary display while the bench ran, in Hz.
    pub refresh_hz: u32,
    /// The GPU name.
    pub adapter: String,
    /// True when `Present` used `DXGI_PRESENT_ALLOW_TEARING` (sync interval 0 in every mode).
    pub tearing: bool,
    /// Shader loop count of the heavy load (0 for the light load).
    pub loops: u32,
    /// True when this run found `loops` with the 3 s calibration.
    pub calibrated: bool,
    /// The frame rate that the calibration aims at.
    pub target_fps: u32,
    /// Warmup seconds before the measurement.
    pub warmup_seconds: u32,
    /// Requested measurement seconds.
    pub seconds: u32,
    /// Seconds from the first to the last measured present.
    pub measured_seconds: f64,
    /// Present-to-present statistics, or `None` when no frame was measured.
    pub stats: Option<FrameStats>,
    /// In exclusive mode: true when the swap chain was still fullscreen at the end.
    pub fullscreen_kept: Option<bool>,
    /// True when the owner or Ctrl+C stopped the run (exit code 3).
    pub interrupted: bool,
    /// Why the run stopped early.
    pub interrupt_reason: Option<InterruptReason>,
    /// Milliseconds from the owner's input to the closed window, on an owner-input stop.
    pub stop_latency_ms: Option<u32>,
}

impl BenchReport {
    /// Writes the report as pretty JSON.
    pub fn write_json(&self, path: &Path) -> std::io::Result<()> {
        let json = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        create_parent(path)?;
        std::fs::write(path, json + "\n")
    }
}

/// The `--smoke-hidden` result.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct SmokeReport {
    /// Presents done.
    pub presents: u32,
    /// Presents that returned `DXGI_STATUS_OCCLUDED`.
    pub occluded: u32,
    /// True when `Present` used `DXGI_PRESENT_ALLOW_TEARING`.
    pub tearing: bool,
    /// Seconds from the window creation to the last present.
    pub seconds: f64,
    /// True when the foreground window changed while the smoke test ran.
    pub foreground_changed: bool,
}

/// The result of `--restore-display`.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct DisplayCheck {
    /// The current mode before the check: width, height, refresh rate in Hz.
    pub before: (u32, u32, u32),
    /// The registry mode: width, height, refresh rate in Hz.
    pub registry: (u32, u32, u32),
    /// True when the check reset the display to the registry mode.
    pub reset: bool,
}

fn create_parent(path: &Path) -> std::io::Result<()> {
    match path.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => std::fs::create_dir_all(dir),
        _ => Ok(()),
    }
}

/// Writes frame times as one JSON array of milliseconds with 4 decimals.
pub fn write_frame_times(path: &Path, times_ms: &[f64]) -> std::io::Result<()> {
    create_parent(path)?;
    let mut out = std::io::BufWriter::new(std::fs::File::create(path)?);
    out.write_all(b"[")?;
    for (i, t) in times_ms.iter().enumerate() {
        if i > 0 {
            out.write_all(b",")?;
        }
        write!(out, "{t:.4}")?;
    }
    out.write_all(b"]\n")?;
    out.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_times_are_a_json_array() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sub").join("frames.json");
        write_frame_times(&path, &[6.94444, 7.0, 12.5]).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let parsed: Vec<f64> = serde_json::from_str(&text).unwrap();
        assert_eq!(parsed, vec![6.9444, 7.0, 12.5]);
    }
}
