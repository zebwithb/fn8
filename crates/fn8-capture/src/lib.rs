//! GPU device, screen capture, frame pacing and NV12 conversion.
//!
//! Work package WP-V1 (`docs/workplan/WP-V1.md`), together with `fn8-encode`. Windows only.
//!
//! # API
//!
//! - `GpuDevice::new_high_performance() -> Result<GpuDevice, CaptureError>`: D3D11 device on the
//!   adapter from `IDXGIFactory6::EnumAdapterByGpuPreference`, flags `BGRA_SUPPORT | VIDEO_SUPPORT`,
//!   `SetMultithreadProtected(TRUE)`. Exposes the device, context, adapter name, LUID and PCI
//!   vendor ID. `GpuDevice::new_on(description) -> Result<Option<GpuDevice>, CaptureError>`:
//!   the same on the adapter with that DXGI description (`advanced.gpu`), `None` when it is
//!   not present.
//! - `adapters() -> Vec<AdapterInfo>`: the hardware GPUs in high-performance order
//!   (`AdapterInfo { description, vendor_id, luid, dedicated_video_memory }`), for the GPU
//!   list of the app.
//! - `CaptureTarget::{Monitor(isize), Window(isize)}` (`HMONITOR` or `HWND` value).
//! - `CaptureSession::start(device, target, options, on_frame) -> Result<CaptureSession, CaptureError>`:
//!   free-threaded frame pool with 2 buffers, border off, cursor from options,
//!   `MinUpdateInterval` = half the output frame interval when the property exists.
//!   `on_frame` gets a [`CapturedFrame`]: the BGRA texture, its QPC `Ticks` and its content size.
//!   Handles a size change with `Recreate`.
//! - `Pacer`: QPC ticks at the output fps. For each tick: encode the newest frame, or repeat
//!   the last one when no new frame arrived.
//! - `Nv12Converter`: `ID3D11VideoProcessor` blit from a BGRA texture of any size into an NV12
//!   texture of the `OutputFormat` size. Keeps the aspect ratio with black bars. BT.709 limited range.
//! - `SyntheticSource`: draws a moving test pattern, random noise, or a still noise picture
//!   with motion (`SyntheticMode::Detail`) into BGRA textures on the `GpuDevice` without a
//!   window. Tests, the spike and `fn8.exe --self-test` use it.

#![cfg(windows)]

mod capture;
mod clock;
mod convert;
mod device;
mod error;
mod pacer;
mod synthetic;

pub use capture::{CaptureOptions, CaptureSession, CaptureTarget, CapturedFrame};
pub use clock::qpc_now;
pub use convert::{Nv12Converter, Rect, letterbox};
pub use device::{AdapterInfo, DeviceLock, GpuDevice, adapters};
pub use error::CaptureError;
pub use pacer::{FrameDecision, Pacer, Tick, TickAction};
pub use synthetic::{SyntheticMode, SyntheticSource};
