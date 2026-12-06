use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_SUBRESOURCE_DATA,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, ID3D11DeviceContext1, ID3D11RenderTargetView,
    ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows_core::Interface;

use crate::{CaptureError, GpuDevice};

/// Textures in the rotation, as in a WGC frame pool.
const TEXTURES: usize = 2;

/// What a [`SyntheticSource`] draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyntheticMode {
    /// Color bars, a moving white square and the frame number as 16 blocks. Compresses well.
    Pattern,
    /// New random noise in every frame. The worst case for the encoder bitrate.
    Noise,
    /// One still noise picture (drawn once) under the moving square and the frame counter of
    /// `Pattern`. Each keyframe carries the full detail and the other frames little, so the
    /// file size follows the encoder quality without reaching a bitrate cap.
    Detail,
}

/// Draws test frames into BGRA textures on a [`GpuDevice`]. It needs no window and no screen.
pub struct SyntheticSource {
    context: ID3D11DeviceContext1,
    width: u32,
    height: u32,
    mode: SyntheticMode,
    textures: Vec<(ID3D11Texture2D, ID3D11RenderTargetView)>,
    frame: u64,
    rng: u64,
    noise: Vec<u64>,
    /// The still noise picture of [`SyntheticMode::Detail`].
    still: Option<ID3D11Texture2D>,
}

impl SyntheticSource {
    /// A source of `width` x `height` frames (both even, at least 32).
    pub fn new(
        device: &GpuDevice,
        width: u32,
        height: u32,
        mode: SyntheticMode,
    ) -> Result<SyntheticSource, CaptureError> {
        if width < 32 || height < 32 || !width.is_multiple_of(2) || !height.is_multiple_of(2) {
            return Err(CaptureError::InvalidArgument(format!(
                "synthetic size must be even, at least 32: {width} x {height}"
            )));
        }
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
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let mut textures = Vec::with_capacity(TEXTURES);
        for _ in 0..TEXTURES {
            let mut texture = None;
            let mut rtv = None;
            // SAFETY: `desc` is valid; the out pointers are valid.
            unsafe {
                device
                    .device()
                    .CreateTexture2D(&desc, None, Some(&mut texture))?;
                let texture_ref = texture.as_ref().ok_or(CaptureError::Unsupported(
                    "CreateTexture2D returned no texture",
                ))?;
                device
                    .device()
                    .CreateRenderTargetView(texture_ref, None, Some(&mut rtv))?;
            }
            let texture = texture.ok_or(CaptureError::Unsupported(
                "CreateTexture2D returned no texture",
            ))?;
            let rtv = rtv.ok_or(CaptureError::Unsupported(
                "CreateRenderTargetView returned no view",
            ))?;
            textures.push((texture, rtv));
        }
        let mut source = SyntheticSource {
            context: device.context().cast()?,
            width,
            height,
            mode,
            textures,
            frame: 0,
            rng: 0x9E37_79B9_7F4A_7C15,
            noise: Vec::new(),
            still: None,
        };
        match mode {
            SyntheticMode::Noise => source.noise = vec![0u64; width as usize * height as usize / 2],
            SyntheticMode::Detail => {
                source.noise = vec![0u64; width as usize * height as usize / 2];
                source.fill_noise();
                let data = D3D11_SUBRESOURCE_DATA {
                    pSysMem: source.noise.as_ptr().cast(),
                    SysMemPitch: width * 4,
                    SysMemSlicePitch: 0,
                };
                let still_desc = D3D11_TEXTURE2D_DESC {
                    BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
                    ..desc
                };
                let mut still = None;
                // SAFETY: `noise` holds width * height * 4 bytes with rows of width * 4 bytes,
                // the size of the texture; the out pointer is valid.
                unsafe {
                    device
                        .device()
                        .CreateTexture2D(&still_desc, Some(&data), Some(&mut still))?;
                }
                source.still = Some(still.ok_or(CaptureError::Unsupported(
                    "CreateTexture2D returned no texture",
                ))?);
                source.noise = Vec::new();
            }
            SyntheticMode::Pattern => {}
        }
        Ok(source)
    }

    /// The frame size in pixels.
    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// Frames drawn so far.
    pub fn frames_drawn(&self) -> u64 {
        self.frame
    }

    /// Draws the next frame and returns its texture. The texture stays valid until the
    /// call after the next one, because the source rotates 2 textures.
    pub fn next_frame(&mut self) -> &ID3D11Texture2D {
        let slot = (self.frame % TEXTURES as u64) as usize;
        match self.mode {
            SyntheticMode::Pattern => self.draw_pattern(slot),
            SyntheticMode::Noise => self.draw_noise(slot),
            SyntheticMode::Detail => self.draw_detail(slot),
        }
        self.frame += 1;
        &self.textures[slot].0
    }

    fn draw_pattern(&self, slot: usize) {
        let (w, h) = (self.width as i32, self.height as i32);
        let rtv = &self.textures[slot].1;
        const BARS: [[f32; 4]; 8] = [
            [0.75, 0.75, 0.75, 1.0],
            [0.75, 0.75, 0.0, 1.0],
            [0.0, 0.75, 0.75, 1.0],
            [0.0, 0.75, 0.0, 1.0],
            [0.75, 0.0, 0.75, 1.0],
            [0.75, 0.0, 0.0, 1.0],
            [0.0, 0.0, 0.75, 1.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        // SAFETY: `rtv` is a render target view of this device; all rects are inside the texture.
        unsafe {
            self.context.ClearView(rtv, &[0.1, 0.1, 0.1, 1.0], None);
            for (i, color) in BARS.iter().enumerate() {
                let i = i as i32;
                self.context.ClearView(
                    rtv,
                    color,
                    Some(&[rect(w * i / 8, 0, w * (i + 1) / 8, h * 6 / 10)]),
                );
            }
        }
        self.draw_marks(rtv);
    }

    fn draw_detail(&self, slot: usize) {
        let (texture, rtv) = &self.textures[slot];
        if let Some(still) = &self.still {
            // SAFETY: both textures belong to this device and have the same size and format.
            unsafe { self.context.CopyResource(texture, still) };
        }
        self.draw_marks(rtv);
    }

    /// The moving white square and the frame number as 16 blocks.
    fn draw_marks(&self, rtv: &ID3D11RenderTargetView) {
        let (w, h) = (self.width as i32, self.height as i32);
        let square = h / 6;
        let travel = (w - square).max(1) as u64;
        let x = ((self.frame * 8) % travel) as i32;
        let y = h * 7 / 10 - square / 2;
        let block = w / 32;
        let counter: Vec<RECT> = (0..16)
            .filter(|bit| self.frame >> bit & 1 == 1)
            .map(|bit| rect(bit * block * 2, h - h / 20, bit * block * 2 + block, h))
            .collect();
        // SAFETY: `rtv` is a render target view of this device; all rects are inside the texture.
        unsafe {
            self.context.ClearView(
                rtv,
                &[1.0, 1.0, 1.0, 1.0],
                Some(&[rect(x, y, x + square, y + square)]),
            );
            if !counter.is_empty() {
                self.context
                    .ClearView(rtv, &[1.0, 1.0, 1.0, 1.0], Some(&counter));
            }
        }
    }

    /// New random values in `noise`. xorshift64*: fast and good enough that the encoder
    /// cannot predict it.
    fn fill_noise(&mut self) {
        let mut state = self.rng;
        for value in &mut self.noise {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            *value = state.wrapping_mul(0x2545_F491_4F6C_DD1D);
        }
        self.rng = state;
    }

    fn draw_noise(&mut self, slot: usize) {
        self.fill_noise();
        // SAFETY: `noise` holds width * height * 4 bytes with rows of width * 4 bytes, which
        // matches the whole BGRA texture.
        unsafe {
            self.context.UpdateSubresource(
                &self.textures[slot].0,
                0,
                None,
                self.noise.as_ptr().cast(),
                self.width * 4,
                0,
            );
        }
    }
}

fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
    RECT {
        left,
        top,
        right,
        bottom,
    }
}
