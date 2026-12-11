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
//! - `game_window(pid, current) -> Option<isize>`: the current main window of a game process
//!   for the window capture (`current` while it is still one, else the largest visible
//!   top-level window that is not a tool window). `choose_game_window(&[WindowInfo], pid,
//!   current)` is the rule, `top_windows()` the list of the desktop.
//! - `CaptureSession::start(device, target, options, on_frame) -> Result<CaptureSession, CaptureError>`:
//!   free-threaded frame pool with 2 buffers, border off, cursor from options,
//!   `MinUpdateInterval` = half the output frame interval when the property exists.
//!   `on_frame` gets a [`CapturedFrame`]: the BGRA texture, its QPC `Ticks` and its content size.
//!   Handles a size change with `Recreate`.
//! - `Pacer`: QPC ticks at the output fps. For each tick: encode the newest frame, or repeat
//!   the last one when no new frame arrived.
//! - `Nv12Converter`: `ID3D11VideoProcessor` blit from a BGRA texture of any size into an NV12
//!   texture of the `OutputFormat` size. Keeps the aspect ratio with black bars. BT.709 limited range.
//! - `SyntheticSource`: draws a moving test pattern, random noise, a still noise picture
//!   with motion (`SyntheticMode::Detail`), a kill feed of Valorant on a script of frame
//!   numbers (`SyntheticMode::KillFeed`, WP-AC7: `SyntheticSource::KILL_FEED_SCRIPT`,
//!   `KILL_FEED_PERIOD`, `KILL_FEED_FPS`, and `kill_feed_fills` for the rectangles of a frame),
//!   or the 2 parts of the picture of Overwatch 2 on a script of frame numbers
//!   (`SyntheticMode::Overwatch`, WP-AC19: `SyntheticSource::OVERWATCH_SCRIPT` of
//!   `OverwatchRow = (from, to, OverwatchSign)` with `OverwatchSign::{Line(level), DeathBox,
//!   View}`, `OVERWATCH_PERIOD`, and `overwatch_fills` for the rectangles of the 2 parts of a
//!   frame), each drawn with `ClearView` only, into BGRA textures on the `GpuDevice` without a
//!   window. Tests, the spike and `fn8.exe --self-test` use it.
//! - `RegionReader::new(&GpuDevice) -> RegionReader`: reads a rectangle of a captured BGRA
//!   frame into memory, as a plain GPU copy (`CopySubresourceRegion` into a BGRA staging
//!   texture of the rectangle size, then `Map`). No video processor, shader or scale.
//!   `reader.copy(&texture, rect: Rect, time: Ticks) -> Result<(), CaptureError>` queues the
//!   copy and returns at once; a copy that was not read is replaced.
//!   `reader.read(&mut RegionPicture) -> Result<bool, CaptureError>` maps with
//!   `D3D11_MAP_FLAG_DO_NOT_WAIT`: `true` when the picture of the last copy is in the
//!   caller's buffer, `false` when no copy waits or the GPU has not finished it (call again
//!   at the next frame). `RegionPicture { bgra, width, height, stride, time }`: row `y`
//!   starts at byte `y * stride`; `time` is the capture time given to `copy`. Errors (empty
//!   rectangle, rectangle not inside the texture, not `B8G8R8A8_UNORM`, texture of another
//!   device, lost device) never panic; the reader works again after them.

#![cfg(windows)]

mod capture;
mod clock;
mod convert;
mod device;
mod error;
mod monitor;
mod pacer;
mod region;
mod synthetic;
mod window;

pub use capture::{
    CaptureOptions, CaptureSession, CaptureTarget, CapturedFrame, UpdateIntervalRatio,
};
pub use clock::qpc_now;
pub use convert::{Nv12Converter, Rect, letterbox};
pub use device::{
    AdapterInfo, DeviceLock, GPU_THREAD_PRIORITY_MAX, GPU_THREAD_PRIORITY_MIN, GpuDevice, adapters,
};
pub use error::CaptureError;
pub use monitor::{
    MonitorChoice, MonitorInfo, ScreenRect, choose_monitor, monitor_of_window, monitors,
};
pub use pacer::{FrameDecision, Pacer, Tick, TickAction};
pub use region::{RegionPicture, RegionReader};
pub use synthetic::{OverwatchRow, OverwatchSign, SyntheticMode, SyntheticSource};
pub use window::{WindowInfo, choose_game_window, game_window, top_windows};
