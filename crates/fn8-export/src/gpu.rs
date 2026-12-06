//! The GPU of an export: the DXGI adapter (`ExportSettings::gpu`), its vendor, the device
//! type of the vendor (CUDA on NVIDIA, D3D11 on AMD), and the video encoder of the vendor
//! (NVENC on NVIDIA, AMF on AMD).

use std::ffi::{CStr, c_void};

use fn8_types::media::VideoCodec;
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIAdapter1, IDXGIFactory1,
};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::core::{PCSTR, w};

use crate::ExportError;

/// PCI vendor IDs of the DXGI adapter description.
const VENDOR_NVIDIA: u32 = 0x10DE;
const VENDOR_AMD: u32 = 0x1002;
const VENDOR_AMD_ALT: u32 = 0x1022;

/// The maker of a GPU, which sets the encoder family.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Vendor {
    /// NVENC (`h264_nvenc`, `av1_nvenc`).
    Nvidia,
    /// AMF (`h264_amf`, `av1_amf`), the VCN encoder that AMD ReLive uses.
    Amd,
    /// No encoder in fn8 (Intel QSV is not supported).
    Other,
}

impl Vendor {
    /// The vendor of a PCI vendor ID.
    pub(crate) const fn from_id(id: u32) -> Vendor {
        match id {
            VENDOR_NVIDIA => Vendor::Nvidia,
            VENDOR_AMD | VENDOR_AMD_ALT => Vendor::Amd,
            _ => Vendor::Other,
        }
    }

    const fn has_encoder(self) -> bool {
        !matches!(self, Vendor::Other)
    }
}

/// The FFmpeg hardware device of an export.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DeviceKind {
    /// CUDA: NVDEC decode, `crop` and `scale_cuda`, NVENC.
    Cuda,
    /// D3D11: `d3d11va` decode, the D3D11 video processor, AMF.
    D3d11,
}

/// The device of `vendor`. NVIDIA always takes CUDA, the path that the GPU tests cover; the
/// D3D11 path is only for AMD (`docs/research/export-speed.md` section 5). A vendor without
/// an encoder gives [`ExportError::NoEncoder`] with the adapter description `gpu`.
pub(crate) fn device_kind(vendor: Vendor, gpu: &str) -> Result<DeviceKind, ExportError> {
    match vendor {
        Vendor::Nvidia => Ok(DeviceKind::Cuda),
        Vendor::Amd => Ok(DeviceKind::D3d11),
        Vendor::Other => Err(no_encoder(gpu)),
    }
}

fn no_encoder(gpu: &str) -> ExportError {
    let gpu = if gpu.is_empty() { "this PC" } else { gpu };
    ExportError::NoEncoder(format!("{gpu} has no NVIDIA or AMD video encoder"))
}

/// A hardware DXGI adapter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Adapter {
    /// The index of `IDXGIFactory1::EnumAdapters1`, which the FFmpeg `d3d11va` device takes.
    pub(crate) index: u32,
    /// The adapter description, for example `NVIDIA GeForce RTX 4070`.
    pub(crate) name: String,
    pub(crate) vendor: Vendor,
    /// The locally unique ID of the adapter: the CUDA device of the same GPU has it too.
    pub(crate) luid: [u8; 8],
}

/// `cuInit`, `cuDeviceGetCount`, `cuDeviceGet`: `CUresult (*)(...)` of the CUDA driver API.
type CuInit = unsafe extern "system" fn(u32) -> i32;
type CuDeviceGetCount = unsafe extern "system" fn(*mut i32) -> i32;
type CuDeviceGet = unsafe extern "system" fn(*mut i32, i32) -> i32;
/// `cuDeviceGetLuid(char *luid, unsigned int *deviceNodeMask, CUdevice dev)`.
type CuDeviceGetLuid = unsafe extern "system" fn(*mut u8, *mut u32, i32) -> i32;

/// The CUDA device index of the GPU with `luid`, from `nvcuda.dll`. `None` when the driver
/// or the GPU is not found; the export then opens the default CUDA device.
pub(crate) fn cuda_index(luid: [u8; 8]) -> Option<u32> {
    // SAFETY: `nvcuda.dll` is the CUDA driver of the NVIDIA driver package, which FFmpeg also
    // loads. The names and signatures are those of `cuda.h`; each function pointer is
    // checked before the call, and every out pointer points to a local of the right type.
    // The library stays loaded (FFmpeg uses it too).
    unsafe {
        let lib = LoadLibraryW(w!("nvcuda.dll")).ok()?;
        let get = |name: &CStr| -> Option<*const c_void> {
            GetProcAddress(lib, PCSTR(name.as_ptr().cast())).map(|f| f as *const c_void)
        };
        let init: CuInit = std::mem::transmute(get(c"cuInit")?);
        let count: CuDeviceGetCount = std::mem::transmute(get(c"cuDeviceGetCount")?);
        let device: CuDeviceGet = std::mem::transmute(get(c"cuDeviceGet")?);
        let device_luid: CuDeviceGetLuid = std::mem::transmute(get(c"cuDeviceGetLuid")?);
        if init(0) != 0 {
            return None;
        }
        let mut n = 0;
        if count(&raw mut n) != 0 {
            return None;
        }
        (0..n).find_map(|i| {
            let mut dev = 0;
            let mut id = [0u8; 8];
            let mut mask = 0u32;
            (device(&raw mut dev, i) == 0
                && device_luid(id.as_mut_ptr(), &raw mut mask, dev) == 0
                && id == luid)
                .then_some(i as u32)
        })
    }
}

/// The hardware adapters of this PC in DXGI order (software adapters left out).
pub(crate) fn adapters() -> Vec<Adapter> {
    // SAFETY: plain COM calls; the factory and the adapters are released on drop.
    let factory: IDXGIFactory1 = match unsafe { CreateDXGIFactory1() } {
        Ok(factory) => factory,
        Err(err) => {
            tracing::warn!("CreateDXGIFactory1 failed: {err}");
            return Vec::new();
        }
    };
    let mut found = Vec::new();
    for index in 0.. {
        // SAFETY: valid factory; an index past the end gives an error that ends the loop.
        let adapter: IDXGIAdapter1 = match unsafe { factory.EnumAdapters1(index) } {
            Ok(adapter) => adapter,
            Err(_) => break,
        };
        // SAFETY: valid adapter.
        let Ok(desc) = (unsafe { adapter.GetDesc1() }) else {
            continue;
        };
        if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
            continue;
        }
        let len = desc
            .Description
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(desc.Description.len());
        found.push(Adapter {
            index,
            name: String::from_utf16_lossy(&desc.Description[..len])
                .trim()
                .to_string(),
            vendor: Vendor::from_id(desc.VendorId),
            luid: {
                let mut id = [0u8; 8];
                id[..4].copy_from_slice(&desc.AdapterLuid.LowPart.to_le_bytes());
                id[4..].copy_from_slice(&desc.AdapterLuid.HighPart.to_le_bytes());
                id
            },
        });
    }
    found
}

/// The adapter of an export. `wanted` (`ExportSettings::gpu`) selects an adapter by its
/// description (case and outer spaces do not count). Without it, or when it is not present
/// (one log line), the first adapter with an encoder (NVIDIA or AMD), else the first adapter.
pub(crate) fn pick<'a>(adapters: &'a [Adapter], wanted: Option<&str>) -> Option<&'a Adapter> {
    if let Some(name) = wanted.map(str::trim).filter(|n| !n.is_empty()) {
        if let Some(adapter) = adapters.iter().find(|a| a.name.eq_ignore_ascii_case(name)) {
            return Some(adapter);
        }
        tracing::warn!("the GPU '{name}' is not present; the export uses the default GPU");
    }
    adapters
        .iter()
        .find(|a| a.vendor.has_encoder())
        .or_else(|| adapters.first())
}

/// The FFmpeg encoder of `vendor` for `codec`. A vendor without an encoder gives
/// [`ExportError::NoEncoder`] with the adapter description `gpu`.
pub(crate) fn encoder(
    vendor: Vendor,
    gpu: &str,
    codec: VideoCodec,
) -> Result<&'static CStr, ExportError> {
    match (vendor, codec) {
        (Vendor::Nvidia, VideoCodec::H264) => Ok(c"h264_nvenc"),
        (Vendor::Nvidia, VideoCodec::Av1) => Ok(c"av1_nvenc"),
        (Vendor::Amd, VideoCodec::H264) => Ok(c"h264_amf"),
        (Vendor::Amd, VideoCodec::Av1) => Ok(c"av1_amf"),
        (Vendor::Other, _) => Err(no_encoder(gpu)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn adapter(index: u32, name: &str, vendor: Vendor) -> Adapter {
        Adapter {
            index,
            name: name.into(),
            vendor,
            luid: [index as u8, 0, 0, 0, 0, 0, 0, 0],
        }
    }

    /// NVIDIA never takes the D3D11 path: the default GPU of an NVIDIA PC, an NVIDIA GPU by
    /// name, and the default after a GPU name that is not present all give CUDA.
    #[test]
    fn nvidia_always_takes_cuda_and_d3d11_is_only_for_amd() {
        let kind = |adapters: &[Adapter], wanted| {
            let a = pick(adapters, wanted).unwrap();
            device_kind(a.vendor, &a.name)
        };
        let desktop = [adapter(0, "NVIDIA GeForce RTX 4070", Vendor::Nvidia)];
        for wanted in [
            None,
            Some("NVIDIA GeForce RTX 4070"),
            Some("AMD Radeon RX 7800 XT"),
        ] {
            assert_eq!(
                kind(&desktop, wanted).unwrap(),
                DeviceKind::Cuda,
                "{wanted:?}"
            );
        }
        let both = [
            adapter(0, "AMD Radeon RX 7800 XT", Vendor::Amd),
            adapter(1, "NVIDIA GeForce RTX 4070", Vendor::Nvidia),
        ];
        assert_eq!(kind(&both, None).unwrap(), DeviceKind::D3d11);
        assert_eq!(
            kind(&both, Some("NVIDIA GeForce RTX 4070")).unwrap(),
            DeviceKind::Cuda
        );
        let office = [adapter(0, "Intel(R) UHD Graphics", Vendor::Other)];
        assert!(matches!(
            kind(&office, None),
            Err(ExportError::NoEncoder(_))
        ));
    }

    #[test]
    fn vendor_ids() {
        assert_eq!(Vendor::from_id(0x10DE), Vendor::Nvidia);
        assert_eq!(Vendor::from_id(0x1002), Vendor::Amd);
        assert_eq!(Vendor::from_id(0x1022), Vendor::Amd);
        assert_eq!(Vendor::from_id(0x8086), Vendor::Other);
    }

    #[test]
    fn pick_by_name_else_the_first_gpu_with_an_encoder() {
        let laptop = [
            adapter(0, "Intel(R) UHD Graphics", Vendor::Other),
            adapter(1, "NVIDIA GeForce RTX 4060 Laptop GPU", Vendor::Nvidia),
            adapter(2, "AMD Radeon RX 7800 XT", Vendor::Amd),
        ];
        // Default: the first adapter with an encoder, not the integrated GPU.
        assert_eq!(pick(&laptop, None).unwrap().index, 1);
        assert_eq!(pick(&laptop, Some("")).unwrap().index, 1);
        // By name, without case and outer spaces.
        assert_eq!(
            pick(&laptop, Some(" amd radeon rx 7800 xt "))
                .unwrap()
                .index,
            2
        );
        assert_eq!(
            pick(&laptop, Some("Intel(R) UHD Graphics")).unwrap().index,
            0
        );
        // A GPU that is not present: the default.
        assert_eq!(pick(&laptop, Some("Old GPU")).unwrap().index, 1);
        // Only a GPU without an encoder: that GPU (the export then reports NoEncoder).
        let office = [adapter(0, "Intel(R) UHD Graphics", Vendor::Other)];
        assert_eq!(pick(&office, None).unwrap().index, 0);
        assert!(pick(&[], None).is_none());
    }

    #[test]
    fn encoder_of_each_vendor_with_the_av1_fallback() {
        use fn8_types::config::EncodeProfile;
        let name = |vendor, codec| encoder(vendor, "GPU", codec).unwrap().to_str().unwrap();
        let fluid = EncodeProfile::Fluid;
        assert_eq!(
            name(Vendor::Nvidia, fluid.encoding(true).codec),
            "av1_nvenc"
        );
        assert_eq!(name(Vendor::Nvidia, VideoCodec::H264), "h264_nvenc");
        assert_eq!(name(Vendor::Amd, fluid.encoding(true).codec), "av1_amf");
        assert_eq!(name(Vendor::Amd, VideoCodec::H264), "h264_amf");
        // AMD without AV1 (RDNA 2 and older): `export` plans again with
        // `encoding(false)`, which is H.264 of AMF.
        assert_eq!(name(Vendor::Amd, fluid.encoding(false).codec), "h264_amf");
        assert_eq!(
            name(Vendor::Nvidia, fluid.encoding(false).codec),
            "h264_nvenc"
        );
        // No encoder: one short message.
        let err = encoder(Vendor::Other, "Intel(R) UHD Graphics", VideoCodec::Av1).unwrap_err();
        assert!(matches!(err, ExportError::NoEncoder(_)), "{err:?}");
        assert_eq!(
            err.to_string(),
            "no video encoder: Intel(R) UHD Graphics has no NVIDIA or AMD video encoder"
        );
        let err = encoder(Vendor::Other, "", VideoCodec::H264).unwrap_err();
        assert_eq!(
            err.to_string(),
            "no video encoder: this PC has no NVIDIA or AMD video encoder"
        );
    }
}
