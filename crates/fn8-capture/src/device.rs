use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Win32::Foundation::{HMODULE, LUID};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_UNKNOWN, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_VIDEO_SUPPORT, D3D11_SDK_VERSION,
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Multithread,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory2, DXGI_CREATE_FACTORY_FLAGS, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE,
    IDXGIAdapter1, IDXGIDevice, IDXGIFactory6,
};
use windows::Win32::System::WinRT::Direct3D11::CreateDirect3D11DeviceFromDXGIDevice;
use windows_core::Interface;

use crate::CaptureError;

/// The D3D11 device that capture, conversion and NVENC share.
///
/// Clones share the same device (COM reference counting). The immediate context is
/// multithread protected, so any thread may use it. Code that needs several context calls
/// without other threads in between takes [`GpuDevice::lock`].
#[derive(Clone)]
pub struct GpuDevice {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    multithread: ID3D11Multithread,
    adapter_name: String,
    adapter_luid: LUID,
}

impl GpuDevice {
    /// Creates the device on the high-performance adapter (the discrete GPU on hybrid laptops).
    pub fn new_high_performance() -> Result<GpuDevice, CaptureError> {
        // SAFETY: plain factory creation without flags.
        let factory: IDXGIFactory6 = unsafe { CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)) }?;
        // SAFETY: index 0 is the first adapter in high-performance order.
        let adapter: IDXGIAdapter1 =
            unsafe { factory.EnumAdapterByGpuPreference(0, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE) }?;
        // SAFETY: `adapter` is a valid adapter.
        let desc = unsafe { adapter.GetDesc1() }?;
        let name_len = desc
            .Description
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(desc.Description.len());
        let adapter_name = String::from_utf16_lossy(&desc.Description[..name_len]);

        let mut device = None;
        let mut context = None;
        // SAFETY: the out pointers are valid. The driver type must be UNKNOWN when an adapter is given.
        unsafe {
            D3D11CreateDevice(
                &adapter,
                D3D_DRIVER_TYPE_UNKNOWN,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
                Some(&[D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0]),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
        }?;
        let device: ID3D11Device = device.ok_or(CaptureError::Unsupported(
            "D3D11CreateDevice returned no device",
        ))?;
        let context: ID3D11DeviceContext = context.ok_or(CaptureError::Unsupported(
            "D3D11CreateDevice returned no context",
        ))?;
        let multithread: ID3D11Multithread = context.cast()?;
        // SAFETY: `multithread` belongs to the new device. The return value is the old state.
        unsafe {
            let _ = multithread.SetMultithreadProtected(true);
        }
        tracing::info!(adapter = %adapter_name, "D3D11 device created");
        Ok(GpuDevice {
            device,
            context,
            multithread,
            adapter_name,
            adapter_luid: desc.AdapterLuid,
        })
    }

    /// The D3D11 device.
    pub fn device(&self) -> &ID3D11Device {
        &self.device
    }

    /// The immediate context of the device.
    pub fn context(&self) -> &ID3D11DeviceContext {
        &self.context
    }

    /// The multithread lock of the device. FFmpeg uses it as its D3D11 lock.
    pub fn multithread(&self) -> &ID3D11Multithread {
        &self.multithread
    }

    /// The adapter description, for example "NVIDIA GeForce RTX 4070".
    pub fn adapter_name(&self) -> &str {
        &self.adapter_name
    }

    /// The locally unique id of the adapter.
    pub fn adapter_luid(&self) -> LUID {
        self.adapter_luid
    }

    /// Takes the device lock (`ID3D11Multithread::Enter`) until the guard drops (`Leave`).
    /// The lock is recursive on one thread.
    pub fn lock(&self) -> DeviceLock<'_> {
        // SAFETY: Enter is always paired with Leave in `DeviceLock::drop`.
        unsafe { self.multithread.Enter() };
        DeviceLock {
            multithread: &self.multithread,
        }
    }

    /// The WinRT wrapper of the device for Windows.Graphics.Capture.
    pub(crate) fn winrt_device(&self) -> Result<IDirect3DDevice, CaptureError> {
        let dxgi: IDXGIDevice = self.device.cast()?;
        // SAFETY: `dxgi` is the DXGI view of a valid D3D11 device.
        let inspectable = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi) }?;
        Ok(inspectable.cast()?)
    }
}

/// Holds the device lock. See [`GpuDevice::lock`].
pub struct DeviceLock<'a> {
    multithread: &'a ID3D11Multithread,
}

impl Drop for DeviceLock<'_> {
    fn drop(&mut self) {
        // SAFETY: pairs the Enter in `GpuDevice::lock`.
        unsafe { self.multithread.Leave() };
    }
}
