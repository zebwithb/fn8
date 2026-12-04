//! GPU device, screen capture, frame pacing and NV12 conversion.
//!
//! Work package WP-V1 (`docs/workplan/WP-V1.md`), together with `fn8-encode`. Windows only.
//!
//! # API to deliver
//!
//! - `GpuDevice::new_high_performance() -> Result<GpuDevice, CaptureError>`: D3D11 device on the
//!   adapter from `IDXGIFactory6::EnumAdapterByGpuPreference`, flags `BGRA_SUPPORT | VIDEO_SUPPORT`,
//!   `SetMultithreadProtected(TRUE)`. Exposes the device, context, adapter name and LUID.
//! - `CaptureTarget::{Monitor(isize), Window(isize)}` (`HMONITOR` or `HWND` value).
//! - `CaptureSession::start(device, target, options, on_frame) -> Result<CaptureSession, CaptureError>`:
//!   free-threaded frame pool with 2 buffers, border off, cursor from options,
//!   `MinUpdateInterval` = half the output frame interval when the property exists.
//!   `on_frame` gets the BGRA texture and its QPC `Ticks`. Handles a size change with `Recreate`.
//! - `Pacer`: QPC ticks at the output fps. For each tick: encode the newest frame, or repeat
//!   the last one when no new frame arrived.
//! - `Nv12Converter`: `ID3D11VideoProcessor` blit from a BGRA texture of any size into an NV12
//!   texture of the `OutputFormat` size. Keeps the aspect ratio with black bars. BT.709 limited range.
//! - `SyntheticSource`: draws a moving test pattern, or random noise, into BGRA textures on the
//!   `GpuDevice` without a window. Tests and the spike use it.

#![cfg(windows)]
