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
    CreateDXGIFactory2, DXGI_ADAPTER_DESC1, DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_CREATE_FACTORY_FLAGS,
    DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE, IDXGIAdapter1, IDXGIDevice, IDXGIFactory6,
};
use windows::Win32::System::WinRT::Direct3D11::CreateDirect3D11DeviceFromDXGIDevice;
use windows_core::Interface;

use crate::CaptureError;

/// One GPU of the PC, for the GPU list of the app (`advanced.gpu`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdapterInfo {
    /// The DXGI adapter description, for example "NVIDIA GeForce RTX 4070". `advanced.gpu`
    /// stores this text.
    pub description: String,
    /// The PCI vendor ID: 0x10DE NVIDIA, 0x1002 AMD, 0x8086 Intel.
    pub vendor_id: u32,
    /// The locally unique ID of the adapter: `HighPart` in the upper 32 bits, `LowPart` in
    /// the lower 32 bits. It changes after a restart of Windows.
    pub luid: u64,
    /// Dedicated video memory in bytes. 0 or small for an integrated GPU.
    pub dedicated_video_memory: u64,
}

impl AdapterInfo {
    fn from_desc(desc: &DXGI_ADAPTER_DESC1) -> AdapterInfo {
        AdapterInfo {
            description: description(desc),
            vendor_id: desc.VendorId,
            luid: (u64::from(desc.AdapterLuid.HighPart as u32) << 32)
                | u64::from(desc.AdapterLuid.LowPart),
            dedicated_video_memory: desc.DedicatedVideoMemory as u64,
        }
    }
}

/// The hardware GPUs of the PC in high-performance order: the first one is the GPU that
/// [`GpuDevice::new_high_performance`] uses. Software adapters (Microsoft Basic Render
/// Driver) are not in the list. An adapter description comes once: `advanced.gpu` names an
/// adapter by its description, and virtual display drivers can enumerate the GPU that renders
/// for them again (measured: 3 entries for 1 GPU on the owner PC). An error of DXGI gives an
/// empty list and one warning.
pub fn adapters() -> Vec<AdapterInfo> {
    match hardware_adapters() {
        Ok(list) => list.into_iter().map(|(_, info)| info).collect(),
        Err(e) => {
            tracing::warn!("cannot list the GPUs: {e}");
            Vec::new()
        }
    }
}

/// The hardware adapters with their descriptions, in high-performance order, each
/// description once (the first, which has the highest preference).
fn hardware_adapters() -> Result<Vec<(IDXGIAdapter1, AdapterInfo)>, CaptureError> {
    // SAFETY: plain factory creation without flags.
    let factory: IDXGIFactory6 = unsafe { CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)) }?;
    let mut list = Vec::new();
    for index in 0.. {
        // SAFETY: plain enumeration; DXGI_ERROR_NOT_FOUND ends the list.
        let Ok(adapter) = (unsafe {
            factory.EnumAdapterByGpuPreference::<IDXGIAdapter1>(
                index,
                DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE,
            )
        }) else {
            break;
        };
        // SAFETY: `adapter` is a valid adapter.
        let desc = unsafe { adapter.GetDesc1() }?;
        if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
            continue;
        }
        let info = AdapterInfo::from_desc(&desc);
        let seen = list
            .iter()
            .any(|(_, known): &(IDXGIAdapter1, AdapterInfo)| {
                known
                    .description
                    .trim()
                    .eq_ignore_ascii_case(info.description.trim())
            });
        if !seen {
            list.push((adapter, info));
        }
    }
    Ok(list)
}

fn description(desc: &DXGI_ADAPTER_DESC1) -> String {
    let len = desc
        .Description
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(desc.Description.len());
    String::from_utf16_lossy(&desc.Description[..len])
}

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
    vendor_id: u32,
}

/// Valid range for DXGI GPU thread priority (`IDXGIDevice::SetGPUThreadPriority`).
pub const GPU_THREAD_PRIORITY_MIN: i32 = -7;
/// Highest valid value for DXGI GPU thread priority (`IDXGIDevice::SetGPUThreadPriority`).
pub const GPU_THREAD_PRIORITY_MAX: i32 = 7;

fn validate_gpu_thread_priority(priority: i32) -> Result<i32, CaptureError> {
    if (GPU_THREAD_PRIORITY_MIN..=GPU_THREAD_PRIORITY_MAX).contains(&priority) {
        Ok(priority)
    } else {
        Err(CaptureError::InvalidArgument(format!(
            "gpu thread priority {priority} must be between {GPU_THREAD_PRIORITY_MIN} and {GPU_THREAD_PRIORITY_MAX}"
        )))
    }
}

impl GpuDevice {
    /// Creates the device on the high-performance adapter (the discrete GPU on hybrid laptops).
    pub fn new_high_performance() -> Result<GpuDevice, CaptureError> {
        Self::new_high_performance_with_priority(0)
    }

    /// Creates the device on the high-performance adapter with an optional DXGI GPU thread
    /// priority (`-7..=7`). Value `0` leaves the Windows default unchanged without calling
    /// `IDXGIDevice::SetGPUThreadPriority`.
    pub fn new_high_performance_with_priority(
        gpu_thread_priority: i32,
    ) -> Result<GpuDevice, CaptureError> {
        let priority = validate_gpu_thread_priority(gpu_thread_priority)?;
        // SAFETY: plain factory creation without flags.
        let factory: IDXGIFactory6 = unsafe { CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)) }?;
        // SAFETY: index 0 is the first adapter in high-performance order.
        let adapter: IDXGIAdapter1 =
            unsafe { factory.EnumAdapterByGpuPreference(0, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE) }?;
        Self::on_adapter(&adapter, priority)
    }

    /// Creates the device on the hardware adapter whose description is `description`
    /// (ASCII case and outer spaces do not count), or `None` when no such adapter is present.
    pub fn new_on(description: &str) -> Result<Option<GpuDevice>, CaptureError> {
        Self::new_on_with_priority(description, 0)
    }

    /// Like [`GpuDevice::new_on`], with an optional DXGI GPU thread priority (`-7..=7`).
    /// Value `0` leaves the Windows default unchanged without calling `SetGPUThreadPriority`.
    pub fn new_on_with_priority(
        description: &str,
        gpu_thread_priority: i32,
    ) -> Result<Option<GpuDevice>, CaptureError> {
        let priority = validate_gpu_thread_priority(gpu_thread_priority)?;
        let wanted = description.trim();
        let found = hardware_adapters()?
            .into_iter()
            .find(|(_, info)| info.description.trim().eq_ignore_ascii_case(wanted));
        match found {
            Some((adapter, _)) => Self::on_adapter(&adapter, priority).map(Some),
            None => Ok(None),
        }
    }

    fn on_adapter(
        adapter: &IDXGIAdapter1,
        gpu_thread_priority: i32,
    ) -> Result<GpuDevice, CaptureError> {
        // SAFETY: `adapter` is a valid adapter.
        let desc = unsafe { adapter.GetDesc1() }?;
        let adapter_name = description(&desc);

        let mut device = None;
        let mut context = None;
        // SAFETY: the out pointers are valid. The driver type must be UNKNOWN when an adapter is given.
        unsafe {
            D3D11CreateDevice(
                adapter,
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
        if gpu_thread_priority != 0 {
            match device.cast::<IDXGIDevice>() {
                Ok(dxgi) => {
                    // SAFETY: `dxgi` is a valid DXGI view of the newly created D3D11 device,
                    // and `gpu_thread_priority` was validated to be within `-7..=7`.
                    if let Err(e) = unsafe { dxgi.SetGPUThreadPriority(gpu_thread_priority) } {
                        tracing::warn!(
                            priority = gpu_thread_priority,
                            "SetGPUThreadPriority failed: {e}"
                        );
                    } else {
                        tracing::info!(priority = gpu_thread_priority, "GPU thread priority set");
                    }
                }
                Err(e) => {
                    tracing::warn!(
                        priority = gpu_thread_priority,
                        "cannot cast D3D11 device to IDXGIDevice for priority: {e}"
                    );
                }
            }
        }
        tracing::info!(adapter = %adapter_name, vendor = desc.VendorId, "D3D11 device created");
        Ok(GpuDevice {
            device,
            context,
            multithread,
            adapter_name,
            adapter_luid: desc.AdapterLuid,
            vendor_id: desc.VendorId,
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

    /// The PCI vendor ID of the adapter: 0x10DE NVIDIA, 0x1002 AMD, 0x8086 Intel.
    pub fn vendor_id(&self) -> u32 {
        self.vendor_id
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gpu_thread_priority_range_is_validated() {
        for p in GPU_THREAD_PRIORITY_MIN..=GPU_THREAD_PRIORITY_MAX {
            assert_eq!(validate_gpu_thread_priority(p).unwrap(), p);
        }
        assert!(validate_gpu_thread_priority(GPU_THREAD_PRIORITY_MIN - 1).is_err());
        assert!(validate_gpu_thread_priority(GPU_THREAD_PRIORITY_MAX + 1).is_err());
    }
}
