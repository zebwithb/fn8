use std::ffi::c_void;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use fn8_types::Ticks;
use windows::Foundation::Metadata::ApiInformation;
use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Graphics::Capture::{
    Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
use windows::Win32::Graphics::Gdi::{HMONITOR, MONITOR_DEFAULTTOPRIMARY, MonitorFromPoint};
use windows::Win32::System::WinRT::Direct3D11::IDirect3DDxgiInterfaceAccess;
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows_core::{AgileReference, HSTRING, IInspectable, Interface};

use crate::{CaptureError, GpuDevice};

/// Buffers in the WGC frame pool. One can wait for the pacer while WGC fills the other.
const POOL_BUFFERS: i32 = 2;
const PIXEL_FORMAT: DirectXPixelFormat = DirectXPixelFormat::B8G8R8A8UIntNormalized;
const SESSION_CLASS: &str = "Windows.Graphics.Capture.GraphicsCaptureSession";

/// What to capture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureTarget {
    /// A monitor, by its `HMONITOR` value.
    Monitor(isize),
    /// A window, by its `HWND` value. Fails in exclusive fullscreen.
    Window(isize),
}

impl CaptureTarget {
    /// The primary monitor.
    pub fn primary_monitor() -> CaptureTarget {
        // SAFETY: plain query; MONITOR_DEFAULTTOPRIMARY always returns a monitor.
        let monitor = unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) };
        CaptureTarget::Monitor(monitor.0 as isize)
    }

    /// The size of the target in physical pixels. This creates a capture item but
    /// does not start a capture.
    pub fn source_size(&self) -> Result<(u32, u32), CaptureError> {
        let size = self.item()?.Size()?;
        Ok((size.Width.max(0) as u32, size.Height.max(0) as u32))
    }

    fn item(&self) -> Result<GraphicsCaptureItem, CaptureError> {
        if *self == CaptureTarget::Monitor(0) {
            // CreateForMonitor with a null HMONITOR captures the whole desktop.
            return Err(CaptureError::InvalidArgument(
                "null monitor handle (it would capture all monitors)".into(),
            ));
        }
        init_winrt();
        let interop = windows_core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
        // SAFETY: the handle values come from the caller. A stale handle makes the call fail.
        let item = unsafe {
            match *self {
                CaptureTarget::Monitor(h) => interop.CreateForMonitor(HMONITOR(h as *mut c_void)),
                CaptureTarget::Window(h) => interop.CreateForWindow(HWND(h as *mut c_void)),
            }
        }?;
        Ok(item)
    }
}

/// Ratio of WGC `MinUpdateInterval` to the output frame interval (`1 / output_fps`).
///
/// The default is `1 / 2` (half the output frame interval, e.g. 8.33 ms at 60 fps).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UpdateIntervalRatio {
    /// Numerator of the ratio (must be non-zero).
    pub num: u32,
    /// Denominator of the ratio (must be non-zero).
    pub den: u32,
}

impl UpdateIntervalRatio {
    /// Default ratio: half of the output frame interval (`1 / 2`).
    pub const DEFAULT: Self = Self { num: 1, den: 2 };

    /// Creates a ratio `num / den`, returning `None` when either value is zero.
    pub const fn new(num: u32, den: u32) -> Option<Self> {
        if num == 0 || den == 0 {
            None
        } else {
            Some(Self { num, den })
        }
    }

    /// Computes `MinUpdateInterval` in 100 ns ticks for `output_fps`.
    pub fn interval_ticks(self, output_fps: u32) -> i64 {
        (i128::from(Ticks::PER_SECOND) * i128::from(self.num)
            / (i128::from(output_fps) * i128::from(self.den))) as i64
    }
}

impl Default for UpdateIntervalRatio {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Capture settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CaptureOptions {
    /// Draw the mouse cursor into the frames.
    pub cursor: bool,
    /// The output frame rate.
    pub output_fps: u32,
    /// Ratio of WGC `MinUpdateInterval` to the output frame interval. Defaults to `1 / 2`.
    pub min_update_interval_ratio: UpdateIntervalRatio,
}

impl CaptureOptions {
    /// Default capture options for `output_fps` (`MinUpdateInterval` = half the frame interval).
    pub const fn new(cursor: bool, output_fps: u32) -> Self {
        Self {
            cursor,
            output_fps,
            min_update_interval_ratio: UpdateIntervalRatio::DEFAULT,
        }
    }
}

/// One frame from Windows.Graphics.Capture.
///
/// The texture is a buffer of the WGC frame pool. WGC cannot reuse it until this value
/// drops, so drop it soon after the GPU work that reads it is queued.
pub struct CapturedFrame {
    frame: Direct3D11CaptureFrame,
    texture: ID3D11Texture2D,
    time: Ticks,
    width: u32,
    height: u32,
}

impl CapturedFrame {
    /// The BGRA texture. It can be larger than [`CapturedFrame::content_size`].
    pub fn texture(&self) -> &ID3D11Texture2D {
        &self.texture
    }

    /// The QPC time when the frame was composed (`SystemRelativeTime`).
    pub fn time(&self) -> Ticks {
        self.time
    }

    /// The width and the height of the picture in the texture, from the top left.
    pub fn content_size(&self) -> (u32, u32) {
        (self.width, self.height)
    }
}

impl Drop for CapturedFrame {
    fn drop(&mut self) {
        // Returns the buffer to the pool. An error here means the pool is already closed.
        let _ = self.frame.Close();
    }
}

struct HandlerState<F> {
    on_frame: F,
    pool_size: SizeInt32,
}

/// A running Windows.Graphics.Capture session. Capture stops when it drops.
pub struct CaptureSession {
    item: GraphicsCaptureItem,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    frame_token: i64,
    closed_token: i64,
    closed: Arc<AtomicBool>,
}

impl CaptureSession {
    /// Starts capture of `target`. `on_frame` runs on a WGC thread-pool thread for each frame.
    /// Keep it short: store the frame and return.
    pub fn start<F>(
        device: &GpuDevice,
        target: CaptureTarget,
        options: CaptureOptions,
        on_frame: F,
    ) -> Result<CaptureSession, CaptureError>
    where
        F: FnMut(CapturedFrame) + Send + 'static,
    {
        if options.output_fps == 0 {
            return Err(CaptureError::InvalidArgument(
                "output fps must not be zero".into(),
            ));
        }
        if options.min_update_interval_ratio.num == 0 || options.min_update_interval_ratio.den == 0
        {
            return Err(CaptureError::InvalidArgument(
                "min_update_interval_ratio must have non-zero numerator and denominator".into(),
            ));
        }
        let item = target.item()?;
        let winrt_device = device.winrt_device()?;
        let size = item.Size()?;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &winrt_device,
            PIXEL_FORMAT,
            POOL_BUFFERS,
            size,
        )?;
        let session = pool.CreateCaptureSession(&item)?;

        if property_present("IsBorderRequired")
            && let Err(e) = session.SetIsBorderRequired(false)
        {
            tracing::warn!("capture border stays on: {e}");
        }
        if property_present("IsCursorCaptureEnabled") {
            session.SetIsCursorCaptureEnabled(options.cursor)?;
        }
        if property_present("MinUpdateInterval") {
            let interval = options
                .min_update_interval_ratio
                .interval_ticks(options.output_fps);
            session.SetMinUpdateInterval(TimeSpan { Duration: interval })?;
        } else {
            tracing::info!("MinUpdateInterval is not available (Windows build before 26100)");
        }

        let state = Mutex::new(HandlerState {
            on_frame,
            pool_size: size,
        });
        // IDirect3DDevice is not Send; the agile reference carries it to the WGC thread.
        let winrt_device = AgileReference::new(&winrt_device)?;
        let handler =
            TypedEventHandler::<Direct3D11CaptureFramePool, IInspectable>::new(move |pool, _| {
                let Some(pool) = pool.as_ref() else {
                    return Ok(());
                };
                if let Err(e) = on_frame_arrived(pool, &winrt_device, &state) {
                    tracing::warn!("capture frame skipped: {e}");
                }
                Ok(())
            });
        let frame_token = pool.FrameArrived(&handler)?;

        let closed = Arc::new(AtomicBool::new(false));
        let closed_flag = Arc::clone(&closed);
        let closed_token = item.Closed(
            &TypedEventHandler::<GraphicsCaptureItem, IInspectable>::new(move |_, _| {
                closed_flag.store(true, Ordering::Release);
                Ok(())
            }),
        )?;

        session.StartCapture()?;
        tracing::info!(width = size.Width, height = size.Height, "capture started");
        Ok(CaptureSession {
            item,
            pool,
            session,
            frame_token,
            closed_token,
            closed,
        })
    }

    /// True after the target is gone, for example a closed window or an unplugged monitor.
    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Acquire)
    }
}

impl Drop for CaptureSession {
    fn drop(&mut self) {
        // Errors here mean the objects are already closed.
        let _ = self.pool.RemoveFrameArrived(self.frame_token);
        let _ = self.item.RemoveClosed(self.closed_token);
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

fn on_frame_arrived<F>(
    pool: &Direct3D11CaptureFramePool,
    winrt_device: &AgileReference<IDirect3DDevice>,
    state: &Mutex<HandlerState<F>>,
) -> Result<(), CaptureError>
where
    F: FnMut(CapturedFrame),
{
    let frame = pool.TryGetNextFrame()?;
    let content = frame.ContentSize()?;
    let time = Ticks(frame.SystemRelativeTime()?.Duration);
    let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
    // SAFETY: a WGC surface is always backed by an ID3D11Texture2D.
    let texture: ID3D11Texture2D = unsafe { access.GetInterface() }?;

    let mut state = state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if content != state.pool_size && content.Width > 0 && content.Height > 0 {
        // The next frames come in buffers of the new size. This frame keeps its old buffer.
        pool.Recreate(
            &winrt_device.resolve()?,
            PIXEL_FORMAT,
            POOL_BUFFERS,
            content,
        )?;
        state.pool_size = content;
        tracing::info!(
            width = content.Width,
            height = content.Height,
            "capture size changed"
        );
    }
    let captured = CapturedFrame {
        frame,
        texture,
        time,
        width: content.Width.max(0) as u32,
        height: content.Height.max(0) as u32,
    };
    (state.on_frame)(captured);
    Ok(())
}

fn property_present(property: &str) -> bool {
    ApiInformation::IsPropertyPresent(&HSTRING::from(SESSION_CLASS), &HSTRING::from(property))
        .unwrap_or(false)
}

/// Joins the multithreaded WinRT apartment on this thread if the thread has none yet.
fn init_winrt() {
    // SAFETY: plain apartment initialization. A thread that is already in an apartment
    // returns an error, which is fine: WGC works from any apartment.
    if let Err(e) = unsafe { RoInitialize(RO_INIT_MULTITHREADED) } {
        tracing::debug!("RoInitialize: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_interval_ratio_defaults_to_half_and_computes_ticks() {
        assert_eq!(UpdateIntervalRatio::default(), UpdateIntervalRatio::DEFAULT);
        assert_eq!(
            UpdateIntervalRatio::DEFAULT,
            UpdateIntervalRatio { num: 1, den: 2 }
        );
        assert_eq!(UpdateIntervalRatio::new(0, 2), None);
        assert_eq!(UpdateIntervalRatio::new(1, 0), None);
        assert_eq!(
            UpdateIntervalRatio::DEFAULT.interval_ticks(60),
            Ticks::PER_SECOND / 60 / 2
        );
        assert_eq!(
            UpdateIntervalRatio::new(3, 4).unwrap().interval_ticks(60),
            125_000
        );
        assert_eq!(
            UpdateIntervalRatio::new(4, 5).unwrap().interval_ticks(60),
            133_333
        );
        let opts = CaptureOptions::new(true, 144);
        assert_eq!(opts.min_update_interval_ratio, UpdateIntervalRatio::DEFAULT);
    }
}
