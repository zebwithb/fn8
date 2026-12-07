use fn8_types::Ticks;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BOX, D3D11_CPU_ACCESS_READ, D3D11_MAP_FLAG_DO_NOT_WAIT, D3D11_MAP_READ,
    D3D11_MAPPED_SUBRESOURCE, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::DXGI_ERROR_WAS_STILL_DRAWING;
use windows_core::Interface;

use crate::{CaptureError, GpuDevice, Rect};

/// A BGRA picture of a rectangle of a captured frame, in memory. The caller owns it and
/// gives it to [`RegionReader::read`] again, so the buffer is reused.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RegionPicture {
    /// The pixels, row after row, 4 bytes (B, G, R, A) for each pixel. Row `y` starts at
    /// byte `y * stride`. The buffer holds `(height - 1) * stride + width * 4` bytes; the
    /// bytes after `width * 4` in a row are padding.
    pub bgra: Vec<u8>,
    /// The width in pixels.
    pub width: u32,
    /// The height in pixels.
    pub height: u32,
    /// The bytes from the start of one row to the start of the next row (`width * 4` or more).
    pub stride: usize,
    /// The capture time of the frame that the picture comes from.
    pub time: Ticks,
}

/// The staging texture that receives the copy. It has the size of the rectangle.
struct Staging {
    texture: ID3D11Texture2D,
    width: u32,
    height: u32,
}

/// Reads a rectangle of a BGRA texture into memory without a wait for the GPU.
///
/// [`RegionReader::copy`] queues a `CopySubresourceRegion` into a staging texture and returns
/// at once. [`RegionReader::read`] maps the staging texture with `D3D11_MAP_FLAG_DO_NOT_WAIT`:
/// it gives the picture when the GPU has finished the copy, and `false` when not. The caller
/// tries again later, for example at its next frame. One picture waits at a time: a new copy
/// replaces a copy that was not read.
///
/// The GPU work is a plain copy: no video processor, no shader, no scale, no colour
/// conversion.
pub struct RegionReader {
    device: GpuDevice,
    staging: Option<Staging>,
    /// The capture time of the copy that waits in the staging texture.
    pending: Option<Ticks>,
}

impl RegionReader {
    /// Makes a reader on `device`. The staging texture comes with the first copy.
    pub fn new(device: &GpuDevice) -> RegionReader {
        RegionReader {
            device: device.clone(),
            staging: None,
            pending: None,
        }
    }

    /// Queues the copy of `rect` of `texture` (`DXGI_FORMAT_B8G8R8A8_UNORM`, one sample, a
    /// texture of the device of the reader) and remembers `time` as its capture time. Returns
    /// without a wait for the GPU. A copy that was not read is replaced.
    ///
    /// Errors: an empty rectangle, a rectangle that is not inside the texture, a texture of
    /// another format or another device, a lost device. An error does not change the state
    /// of the reader, except a lost device, which also drops the waiting copy.
    pub fn copy(
        &mut self,
        texture: &ID3D11Texture2D,
        rect: Rect,
        time: Ticks,
    ) -> Result<(), CaptureError> {
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: `texture` is a valid texture and `desc` a valid out pointer.
        unsafe { texture.GetDesc(&mut desc) };
        if desc.Format != DXGI_FORMAT_B8G8R8A8_UNORM || desc.SampleDesc.Count != 1 {
            return Err(CaptureError::InvalidArgument(format!(
                "region copy needs a BGRA texture with 8 bits and 1 sample, got format {} with {} samples",
                desc.Format.0, desc.SampleDesc.Count
            )));
        }
        if rect.right <= rect.left || rect.bottom <= rect.top {
            return Err(CaptureError::InvalidArgument(format!(
                "region {rect:?} is empty"
            )));
        }
        if rect.right > desc.Width || rect.bottom > desc.Height {
            return Err(CaptureError::InvalidArgument(format!(
                "region {rect:?} is not inside the texture of {}x{}",
                desc.Width, desc.Height
            )));
        }
        // SAFETY: `texture` is a valid texture; GetDevice returns a new reference.
        let owner = unsafe { texture.GetDevice() }?;
        if owner.as_raw() != self.device.device().as_raw() {
            return Err(CaptureError::InvalidArgument(
                "region copy needs a texture of the device of the reader".into(),
            ));
        }
        // SAFETY: a plain query of the device state.
        if let Err(error) = unsafe { self.device.device().GetDeviceRemovedReason() } {
            self.pending = None;
            return Err(error.into());
        }

        let (width, height) = (rect.width(), rect.height());
        let staging = match &self.staging {
            Some(staging) if staging.width == width && staging.height == height => {
                staging.texture.clone()
            }
            _ => {
                // The old staging texture may hold a copy of the old size: drop both.
                self.pending = None;
                self.staging = None;
                let texture = staging_texture(&self.device, width, height)?;
                self.staging = Some(Staging {
                    texture: texture.clone(),
                    width,
                    height,
                });
                texture
            }
        };
        let source = D3D11_BOX {
            left: rect.left,
            top: rect.top,
            front: 0,
            right: rect.right,
            bottom: rect.bottom,
            back: 1,
        };
        let _lock = self.device.lock();
        // SAFETY: both textures belong to this device and have the format B8G8R8A8_UNORM with
        // 1 sample. `source` is inside `texture` and has the size of `staging`. The device
        // lock serializes the immediate context with the other threads. Flush only submits
        // the queued commands (no wait), so the copy is done by the next `read` even when no
        // other work of the device submits it.
        unsafe {
            let context = self.device.context();
            context.CopySubresourceRegion(&staging, 0, 0, 0, 0, texture, 0, Some(&source));
            context.Flush();
        }
        self.pending = Some(time);
        Ok(())
    }

    /// Gives the picture of the last copy when the GPU has finished it: `Ok(true)`, and
    /// `picture` holds the pixels, the size, the stride and the capture time. `Ok(false)`:
    /// no copy waits, or the GPU has not finished it (the reader keeps it; call again later).
    /// The call never waits for the GPU. A copy is given once.
    ///
    /// Errors: a failed map, for example a lost device. The waiting copy is dropped, and the
    /// next copy works again when the device works.
    pub fn read(&mut self, picture: &mut RegionPicture) -> Result<bool, CaptureError> {
        let (Some(time), Some(staging)) = (self.pending, &self.staging) else {
            return Ok(false);
        };
        let context = self.device.context();
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // Measured on an RTX 4070: the first DO_NOT_WAIT map after a copy says "still
        // drawing" even when the GPU finished the copy long ago (also 50 ms later); an
        // immediate second map then succeeds. So one call tries 2 times. Neither try waits.
        let mut tries = 0;
        loop {
            tries += 1;
            let map = {
                let _lock = self.device.lock();
                // SAFETY: `staging` is a staging texture with CPU read access of this device
                // and `mapped` a valid out pointer. DO_NOT_WAIT makes the call return
                // DXGI_ERROR_WAS_STILL_DRAWING instead of a wait.
                unsafe {
                    context.Map(
                        &staging.texture,
                        0,
                        D3D11_MAP_READ,
                        D3D11_MAP_FLAG_DO_NOT_WAIT.0 as u32,
                        Some(&mut mapped),
                    )
                }
            };
            match map {
                Ok(()) => break,
                Err(error) if error.code() == DXGI_ERROR_WAS_STILL_DRAWING => {
                    if tries == 2 {
                        return Ok(false);
                    }
                }
                Err(error) => {
                    self.pending = None;
                    return Err(error.into());
                }
            }
        }

        let stride = mapped.RowPitch as usize;
        let row = staging.width as usize * 4;
        let len = (staging.height as usize - 1) * stride + row;
        picture.bgra.clear();
        // SAFETY: the map succeeded. A mapped 2D subresource holds `height` rows of
        // `RowPitch` bytes, and the last row has at least `width * 4` bytes, so `len` bytes
        // from `pData` are readable until the Unmap below. No other code maps this texture.
        picture.bgra.extend_from_slice(unsafe {
            std::slice::from_raw_parts(mapped.pData as *const u8, len)
        });
        {
            let _lock = self.device.lock();
            // SAFETY: pairs the successful Map above. The slice above is no longer used.
            unsafe { context.Unmap(&staging.texture, 0) };
        }
        picture.width = staging.width;
        picture.height = staging.height;
        picture.stride = stride;
        picture.time = time;
        self.pending = None;
        Ok(true)
    }
}

/// A BGRA staging texture with CPU read access of `width` x `height`.
fn staging_texture(
    device: &GpuDevice,
    width: u32,
    height: u32,
) -> Result<ID3D11Texture2D, CaptureError> {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: width,
        Height: height,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_STAGING,
        BindFlags: 0,
        CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
        MiscFlags: 0,
    };
    let mut texture = None;
    // SAFETY: `desc` describes a valid staging texture and `texture` is a valid out pointer.
    unsafe {
        device
            .device()
            .CreateTexture2D(&desc, None, Some(&mut texture))
    }?;
    texture.ok_or(CaptureError::Unsupported(
        "CreateTexture2D returned no staging texture",
    ))
}
