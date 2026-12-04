use std::mem::ManuallyDrop;

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_TEX2D_ARRAY_VPOV, D3D11_TEX2D_VPIV, D3D11_TEX2D_VPOV, D3D11_TEXTURE2D_DESC,
    D3D11_VIDEO_COLOR, D3D11_VIDEO_COLOR_0, D3D11_VIDEO_COLOR_YCbCrA,
    D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE, D3D11_VIDEO_PROCESSOR_CONTENT_DESC,
    D3D11_VIDEO_PROCESSOR_FORMAT_SUPPORT_INPUT, D3D11_VIDEO_PROCESSOR_FORMAT_SUPPORT_OUTPUT,
    D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC, D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC_0,
    D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC, D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC_0,
    D3D11_VIDEO_PROCESSOR_STREAM, D3D11_VIDEO_USAGE_OPTIMAL_SPEED, D3D11_VPIV_DIMENSION_TEXTURE2D,
    D3D11_VPOV_DIMENSION_TEXTURE2D, D3D11_VPOV_DIMENSION_TEXTURE2DARRAY, ID3D11Texture2D,
    ID3D11VideoContext1, ID3D11VideoDevice, ID3D11VideoProcessor, ID3D11VideoProcessorEnumerator,
    ID3D11VideoProcessorInputView, ID3D11VideoProcessorOutputView,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709, DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709,
    DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_NV12, DXGI_RATIONAL,
};
use windows_core::Interface;

use crate::{CaptureError, GpuDevice};

/// Input views kept per processor. WGC uses 2 pool textures; a recreated pool adds 2 more.
const MAX_INPUT_VIEWS: usize = 8;
/// Output views kept. FFmpeg makes one texture per pool frame; NVENC keeps some in flight.
const MAX_OUTPUT_VIEWS: usize = 64;

/// A rectangle in pixels. `right` and `bottom` are exclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    /// First column.
    pub left: u32,
    /// First row.
    pub top: u32,
    /// Column after the last column.
    pub right: u32,
    /// Row after the last row.
    pub bottom: u32,
}

impl Rect {
    /// Width in pixels.
    pub fn width(&self) -> u32 {
        self.right - self.left
    }

    /// Height in pixels.
    pub fn height(&self) -> u32 {
        self.bottom - self.top
    }

    fn to_win32(self) -> RECT {
        RECT {
            left: self.left as i32,
            top: self.top as i32,
            right: self.right as i32,
            bottom: self.bottom as i32,
        }
    }
}

/// The largest rectangle with the aspect ratio of the source that fits the destination, centered.
///
/// All edges are on even pixels, because NV12 stores one chroma sample per 2 x 2 pixels.
/// The rest of the destination becomes black bars.
pub fn letterbox(source_width: u32, source_height: u32, dest_width: u32, dest_height: u32) -> Rect {
    let (sw, sh, dw, dh) = (
        u64::from(source_width),
        u64::from(source_height),
        u64::from(dest_width),
        u64::from(dest_height),
    );
    if sw == 0 || sh == 0 {
        return Rect {
            left: 0,
            top: 0,
            right: dest_width,
            bottom: dest_height,
        };
    }
    // `round_even(n, d)` is n / d rounded to the nearest even number, at least 2.
    let round_even = |n: u64, d: u64| (((n + d) / (2 * d)) * 2).max(2) as u32;
    let even = |v: u64| (v / 2 * 2) as u32;
    if sw * dh > dw * sh {
        // Wider than the destination: bars at the top and the bottom.
        let height = round_even(dw * sh, sw).min(dest_height);
        let top = even((dh - u64::from(height)) / 2);
        Rect {
            left: 0,
            top,
            right: dest_width,
            bottom: top + height,
        }
    } else {
        // Narrower or equal: bars at the left and the right.
        let width = round_even(dh * sw, sh).min(dest_width);
        let left = even((dw - u64::from(width)) / 2);
        Rect {
            left,
            top: 0,
            right: left + width,
            bottom: dest_height,
        }
    }
}

struct Processor {
    input_width: u32,
    input_height: u32,
    enumerator: ID3D11VideoProcessorEnumerator,
    processor: ID3D11VideoProcessor,
    input_views: Vec<(usize, ID3D11VideoProcessorInputView)>,
    output_views: Vec<(usize, u32, ID3D11VideoProcessorOutputView)>,
    source: Option<(u32, u32)>,
}

/// Scales and converts BGRA textures to NV12 with `ID3D11VideoProcessor`, on the GPU.
///
/// The input is full-range sRGB (BT.709 primaries). The output is BT.709 limited range,
/// the format that `fn8-encode` tags on the stream. The source keeps its aspect ratio;
/// the rest of the output is black.
pub struct Nv12Converter {
    video_device: ID3D11VideoDevice,
    video_context: ID3D11VideoContext1,
    output_width: u32,
    output_height: u32,
    processor: Option<Processor>,
}

impl Nv12Converter {
    /// A converter into NV12 textures of `output_width` x `output_height` (both even).
    pub fn new(
        device: &GpuDevice,
        output_width: u32,
        output_height: u32,
    ) -> Result<Nv12Converter, CaptureError> {
        if output_width == 0
            || output_height == 0
            || !output_width.is_multiple_of(2)
            || !output_height.is_multiple_of(2)
        {
            return Err(CaptureError::InvalidArgument(format!(
                "NV12 output size must be even and not zero: {output_width} x {output_height}"
            )));
        }
        Ok(Nv12Converter {
            video_device: device.device().cast()?,
            video_context: device.context().cast()?,
            output_width,
            output_height,
            processor: None,
        })
    }

    /// The output size in pixels.
    pub fn output_size(&self) -> (u32, u32) {
        (self.output_width, self.output_height)
    }

    /// Queues one blit on the GPU: the `source_width` x `source_height` top-left part of
    /// `input` (BGRA) into slice `output_index` of `output` (NV12, output size).
    ///
    /// The source size can be smaller than the texture, for example a WGC pool texture
    /// before `Recreate`. It is clipped to the texture size.
    pub fn blit(
        &mut self,
        input: &ID3D11Texture2D,
        source_width: u32,
        source_height: u32,
        output: &ID3D11Texture2D,
        output_index: u32,
    ) -> Result<(), CaptureError> {
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: `desc` is a valid out pointer.
        unsafe { input.GetDesc(&mut desc) };
        if desc.Format != DXGI_FORMAT_B8G8R8A8_UNORM {
            return Err(CaptureError::InvalidArgument(format!(
                "input format {:?} is not BGRA",
                desc.Format
            )));
        }
        let needs_new = self
            .processor
            .as_ref()
            .is_none_or(|p| (p.input_width, p.input_height) != (desc.Width, desc.Height));
        if needs_new {
            self.processor = Some(self.create_processor(desc.Width, desc.Height)?);
        }
        let processor = self.processor.as_mut().expect("processor was just created");

        let source = (source_width.min(desc.Width), source_height.min(desc.Height));
        if processor.source != Some(source) {
            let src = Rect {
                left: 0,
                top: 0,
                right: source.0,
                bottom: source.1,
            }
            .to_win32();
            let dst =
                letterbox(source.0, source.1, self.output_width, self.output_height).to_win32();
            // SAFETY: the processor is valid and stream 0 exists.
            unsafe {
                self.video_context.VideoProcessorSetStreamSourceRect(
                    &processor.processor,
                    0,
                    true,
                    Some(&src),
                );
                self.video_context.VideoProcessorSetStreamDestRect(
                    &processor.processor,
                    0,
                    true,
                    Some(&dst),
                );
            }
            processor.source = Some(source);
        }

        let input_view = processor.input_view(&self.video_device, input)?;
        let output_view = processor.output_view(&self.video_device, output, output_index)?;
        let mut stream = D3D11_VIDEO_PROCESSOR_STREAM {
            Enable: true.into(),
            pInputSurface: ManuallyDrop::new(Some(input_view)),
            ..Default::default()
        };
        // SAFETY: the views belong to this processor's enumerator; the stream array has one entry.
        let result = unsafe {
            self.video_context.VideoProcessorBlt(
                &processor.processor,
                &output_view,
                0,
                std::slice::from_ref(&stream),
            )
        };
        // SAFETY: releases the reference that `stream` holds; `stream` is not used again.
        unsafe { ManuallyDrop::drop(&mut stream.pInputSurface) };
        result?;
        Ok(())
    }

    fn create_processor(
        &self,
        input_width: u32,
        input_height: u32,
    ) -> Result<Processor, CaptureError> {
        let rate = DXGI_RATIONAL {
            Numerator: 60,
            Denominator: 1,
        };
        let content = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
            InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            InputFrameRate: rate,
            InputWidth: input_width,
            InputHeight: input_height,
            OutputFrameRate: rate,
            OutputWidth: self.output_width,
            OutputHeight: self.output_height,
            Usage: D3D11_VIDEO_USAGE_OPTIMAL_SPEED,
        };
        // SAFETY: `content` is a valid description.
        let enumerator = unsafe { self.video_device.CreateVideoProcessorEnumerator(&content) }?;
        // SAFETY: plain capability queries.
        let (input_support, output_support) = unsafe {
            (
                enumerator.CheckVideoProcessorFormat(DXGI_FORMAT_B8G8R8A8_UNORM)?,
                enumerator.CheckVideoProcessorFormat(DXGI_FORMAT_NV12)?,
            )
        };
        if input_support & D3D11_VIDEO_PROCESSOR_FORMAT_SUPPORT_INPUT.0 as u32 == 0 {
            return Err(CaptureError::Unsupported("video processor input BGRA"));
        }
        if output_support & D3D11_VIDEO_PROCESSOR_FORMAT_SUPPORT_OUTPUT.0 as u32 == 0 {
            return Err(CaptureError::Unsupported("video processor output NV12"));
        }
        // SAFETY: `enumerator` is valid; rate conversion index 0 always exists.
        let processor = unsafe { self.video_device.CreateVideoProcessor(&enumerator, 0) }?;
        // Limited-range black. The video processor reads a YCbCr background color in the
        // output color space, so Y = 16 / 255.
        let black = D3D11_VIDEO_COLOR {
            Anonymous: D3D11_VIDEO_COLOR_0 {
                YCbCr: D3D11_VIDEO_COLOR_YCbCrA {
                    Y: 16.0 / 255.0,
                    Cb: 0.5,
                    Cr: 0.5,
                    A: 1.0,
                },
            },
        };
        // SAFETY: `processor` is valid and stream 0 exists.
        unsafe {
            let vc = &self.video_context;
            vc.VideoProcessorSetStreamFrameFormat(
                &processor,
                0,
                D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            );
            vc.VideoProcessorSetStreamAutoProcessingMode(&processor, 0, false);
            vc.VideoProcessorSetStreamColorSpace1(
                &processor,
                0,
                DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709,
            );
            vc.VideoProcessorSetOutputColorSpace1(
                &processor,
                DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709,
            );
            vc.VideoProcessorSetOutputBackgroundColor(&processor, true, &black);
            vc.VideoProcessorSetOutputTargetRect(&processor, false, None);
        }
        tracing::debug!(
            input_width,
            input_height,
            self.output_width,
            self.output_height,
            "video processor created"
        );
        Ok(Processor {
            input_width,
            input_height,
            enumerator,
            processor,
            input_views: Vec::new(),
            output_views: Vec::new(),
            source: None,
        })
    }
}

impl Processor {
    fn input_view(
        &mut self,
        video_device: &ID3D11VideoDevice,
        texture: &ID3D11Texture2D,
    ) -> Result<ID3D11VideoProcessorInputView, CaptureError> {
        // A cached view holds a reference to its texture, so the address cannot be reused
        // by another texture while the entry exists.
        let key = texture.as_raw() as usize;
        if let Some((_, view)) = self.input_views.iter().find(|(k, _)| *k == key) {
            return Ok(view.clone());
        }
        let desc = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
            FourCC: 0,
            ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
            Anonymous: D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC_0 {
                Texture2D: D3D11_TEX2D_VPIV {
                    MipSlice: 0,
                    ArraySlice: 0,
                },
            },
        };
        let mut view = None;
        // SAFETY: `texture` matches the enumerator input size; `view` is a valid out pointer.
        unsafe {
            video_device.CreateVideoProcessorInputView(
                texture,
                &self.enumerator,
                &desc,
                Some(&mut view),
            )
        }?;
        let view = view.ok_or(CaptureError::Unsupported(
            "CreateVideoProcessorInputView returned no view",
        ))?;
        if self.input_views.len() >= MAX_INPUT_VIEWS {
            self.input_views.clear();
        }
        self.input_views.push((key, view.clone()));
        Ok(view)
    }

    fn output_view(
        &mut self,
        video_device: &ID3D11VideoDevice,
        texture: &ID3D11Texture2D,
        index: u32,
    ) -> Result<ID3D11VideoProcessorOutputView, CaptureError> {
        let key = texture.as_raw() as usize;
        if let Some((_, _, view)) = self
            .output_views
            .iter()
            .find(|(k, i, _)| *k == key && *i == index)
        {
            return Ok(view.clone());
        }
        let mut tex_desc = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: `tex_desc` is a valid out pointer.
        unsafe { texture.GetDesc(&mut tex_desc) };
        let desc = if tex_desc.ArraySize > 1 {
            D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
                ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2DARRAY,
                Anonymous: D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC_0 {
                    Texture2DArray: D3D11_TEX2D_ARRAY_VPOV {
                        MipSlice: 0,
                        FirstArraySlice: index,
                        ArraySize: 1,
                    },
                },
            }
        } else {
            D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
                ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D,
                Anonymous: D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC_0 {
                    Texture2D: D3D11_TEX2D_VPOV { MipSlice: 0 },
                },
            }
        };
        let mut view = None;
        // SAFETY: `texture` is an NV12 render target of the output size; `view` is a valid out pointer.
        unsafe {
            video_device.CreateVideoProcessorOutputView(
                texture,
                &self.enumerator,
                &desc,
                Some(&mut view),
            )
        }?;
        let view = view.ok_or(CaptureError::Unsupported(
            "CreateVideoProcessorOutputView returned no view",
        ))?;
        if self.output_views.len() >= MAX_OUTPUT_VIEWS {
            self.output_views.clear();
        }
        self.output_views.push((key, index, view.clone()));
        Ok(view)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: u32, top: u32, right: u32, bottom: u32) -> Rect {
        Rect {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn letterbox_16_9_fills_16_9() {
        assert_eq!(letterbox(1920, 1080, 1600, 900), rect(0, 0, 1600, 900));
        assert_eq!(letterbox(2560, 1440, 1920, 1080), rect(0, 0, 1920, 1080));
        assert_eq!(letterbox(1600, 900, 1600, 900), rect(0, 0, 1600, 900));
    }

    #[test]
    fn letterbox_16_10_gets_side_bars() {
        // 900 * 16 / 10 = 1440 wide, 80 px bars left and right.
        assert_eq!(letterbox(1920, 1200, 1600, 900), rect(80, 0, 1520, 900));
        assert_eq!(letterbox(2560, 1600, 1920, 1080), rect(96, 0, 1824, 1080));
    }

    #[test]
    fn letterbox_21_9_gets_top_and_bottom_bars() {
        // 1600 * 1440 / 3440 = 669.8 -> 670 high, (900 - 670) / 2 = 115 -> 114 (even).
        assert_eq!(letterbox(3440, 1440, 1600, 900), rect(0, 114, 1600, 784));
        // 1920 * 1080 / 2560 = 810 high, 135 -> 134.
        assert_eq!(letterbox(2560, 1080, 1920, 1080), rect(0, 134, 1920, 944));
    }

    #[test]
    fn letterbox_edges_are_even_and_inside() {
        for (sw, sh) in [
            (1920, 1080),
            (1920, 1200),
            (3440, 1440),
            (2560, 1080),
            (1280, 1024),
            (1366, 768),
            (5120, 1440),
        ] {
            for (dw, dh) in [(1600, 900), (1920, 1080), (1280, 720), (2560, 1440)] {
                let r = letterbox(sw, sh, dw, dh);
                for v in [r.left, r.top, r.right, r.bottom] {
                    assert_eq!(v % 2, 0, "{sw}x{sh} -> {dw}x{dh}: {r:?}");
                }
                assert!(
                    r.right <= dw && r.bottom <= dh,
                    "{sw}x{sh} -> {dw}x{dh}: {r:?}"
                );
                let aspect_error = (f64::from(r.width()) / f64::from(r.height())
                    - f64::from(sw) / f64::from(sh))
                .abs();
                assert!(
                    aspect_error < 0.01 * f64::from(sw) / f64::from(sh),
                    "{sw}x{sh} -> {dw}x{dh}: {r:?}"
                );
            }
        }
    }
}
