//! The D3D11 frames of an export: the `d3d11va` device of the adapter, NV12 frame pools, and
//! the crop and scale on the D3D11 video processor.
//!
//! FFmpeg's `scale_d3d11` cannot do this job: its output pool asks for
//! `D3D11_BIND_VIDEO_ENCODER`, which the NVIDIA driver refuses (the filter fails to configure),
//! it ignores the crop of a frame, and it reads the size of the texture (decoder textures can
//! be taller than the picture). The [`Scaler`] sets the source rectangle (the crop), the BT.709
//! limited range color space on both sides, and turns off the processing of the driver.

use std::collections::HashMap;
use std::ffi::{CString, c_void};
use std::mem::ManuallyDrop;
use std::ptr;

use rsmpeg::ffi;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_TEX2D_VPIV, D3D11_TEX2D_VPOV,
    D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE, D3D11_VIDEO_PROCESSOR_CONTENT_DESC,
    D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC, D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC_0,
    D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC, D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC_0,
    D3D11_VIDEO_PROCESSOR_STREAM, D3D11_VIDEO_USAGE_OPTIMAL_QUALITY,
    D3D11_VPIV_DIMENSION_TEXTURE2D, D3D11_VPOV_DIMENSION_TEXTURE2D, ID3D11Texture2D,
    ID3D11VideoContext, ID3D11VideoContext1, ID3D11VideoDevice, ID3D11VideoProcessor,
    ID3D11VideoProcessorEnumerator, ID3D11VideoProcessorInputView, ID3D11VideoProcessorOutputView,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709, DXGI_RATIONAL,
};
use windows::core::{BOOL, Interface};

use crate::av::{BufferRef, Frame, check, no_memory};
use crate::{CropArea, ExportError};

/// `AVD3D11VADeviceContext` of `libavutil/hwcontext_d3d11va.h` (not in the `rsmpeg` bindings).
#[repr(C)]
struct DeviceContext {
    device: *mut c_void,
    device_context: *mut c_void,
    video_device: *mut c_void,
    video_context: *mut c_void,
    lock: Option<unsafe extern "C" fn(*mut c_void)>,
    unlock: Option<unsafe extern "C" fn(*mut c_void)>,
    lock_ctx: *mut c_void,
}

/// `AVD3D11VAFramesContext` of `libavutil/hwcontext_d3d11va.h`.
#[repr(C)]
struct FramesContext {
    texture: *mut c_void,
    bind_flags: u32,
    misc_flags: u32,
    texture_infos: *mut c_void,
}

fn d3d_error(what: &'static str, err: windows::core::Error) -> ExportError {
    ExportError::Ffmpeg {
        op: what,
        code: err.code().0,
        message: err.message(),
    }
}

/// A `d3d11va` device on the DXGI adapter `index` (`None`: the default adapter). FFmpeg
/// creates it with video support and multithread protection, and with a lock that the
/// decoder, the encoder, the transfers and the [`Scaler`] share.
pub(crate) fn device(index: Option<u32>) -> Result<BufferRef, ExportError> {
    let name = index.map(|i| CString::new(i.to_string()).expect("digits have no NUL"));
    let mut device: *mut ffi::AVBufferRef = ptr::null_mut();
    // SAFETY: creates a new device context; on success `device` owns one reference. The
    // device name is a valid C string or null.
    let ret = unsafe {
        ffi::av_hwdevice_ctx_create(
            &raw mut device,
            ffi::AV_HWDEVICE_TYPE_D3D11VA,
            name.as_ref().map_or(ptr::null(), |n| n.as_ptr()),
            ptr::null_mut(),
            0,
        )
    };
    check("av_hwdevice_ctx_create(d3d11va)", ret)?;
    Ok(BufferRef(device))
}

/// The size of the D3D11 textures of `width` x `height` frames: both padded to multiples of
/// 16, so no NV12 texture has an odd chroma width or height (810 x 1440 has a chroma width of
/// 405). The frames keep their own size inside the texture.
pub(crate) const fn padded(width: u32, height: u32) -> (u32, u32) {
    (width.next_multiple_of(16), height.next_multiple_of(16))
}

/// The source columns `[left, right)` of the crop `crop` of an `in_width` wide picture on the
/// D3D11 video processor: both on multiples of 4 (even in chroma), the left one rounded
/// down, the right one rounded up, inside the picture. `None`: the whole width.
pub(crate) fn crop_columns(crop: Option<CropArea>, in_width: u32) -> (u32, u32) {
    match crop {
        Some(c) => {
            let left = c.x & !3;
            let right = (c.x + c.width).next_multiple_of(4).min(in_width);
            (left, right.max(left + 2))
        }
        None => (0, in_width),
    }
}

/// Sets the D3D11 layout of the frames context `frames` (allocated, not yet initialized,
/// with the frame size set): the texture size of [`padded`], textures that the video
/// processor can write and every encoder can read, and one texture per frame (the pool grows
/// as needed). Frames from the pool have the padded size: the user sets their own size.
///
/// # Safety
/// `frames` must be an allocated, not yet initialized `AVHWFramesContext` of a `d3d11va` device.
pub(crate) unsafe fn set_frame_layout(frames: *mut ffi::AVHWFramesContext) {
    // SAFETY: the caller guarantees a d3d11va frames context, whose `hwctx` is an
    // `AVD3D11VAFramesContext`.
    unsafe {
        let (width, height) = padded((*frames).width as u32, (*frames).height as u32);
        (*frames).width = width as i32;
        (*frames).height = height as i32;
        (*frames).initial_pool_size = 0;
        let hw = (*frames).hwctx.cast::<FramesContext>();
        (*hw).bind_flags = D3D11_BIND_RENDER_TARGET.0 as u32;
        (*hw).misc_flags = 0;
    }
}

/// A pool of NV12 D3D11 textures for `width` x `height` frames on `device`, with the layout
/// of [`set_frame_layout`].
fn pool(device: &BufferRef, width: u32, height: u32) -> Result<BufferRef, ExportError> {
    // SAFETY: `device.0` is a valid d3d11va device; the frames context takes its own reference.
    // The fields are set before `av_hwframe_ctx_init`, as the API requires.
    unsafe {
        let ctx = ffi::av_hwframe_ctx_alloc(device.0);
        if ctx.is_null() {
            return Err(no_memory("av_hwframe_ctx_alloc"));
        }
        let pool = BufferRef(ctx);
        let frames = (*ctx).data.cast::<ffi::AVHWFramesContext>();
        (*frames).format = ffi::AV_PIX_FMT_D3D11;
        (*frames).sw_format = ffi::AV_PIX_FMT_NV12;
        (*frames).width = width as i32;
        (*frames).height = height as i32;
        set_frame_layout(frames);
        check("av_hwframe_ctx_init(d3d11)", ffi::av_hwframe_ctx_init(ctx))?;
        Ok(pool)
    }
}

/// The texture and the array index of a D3D11 frame.
///
/// # Safety
/// `frame` must be a valid `AV_PIX_FMT_D3D11` frame.
unsafe fn texture_of(frame: &Frame) -> Result<(ID3D11Texture2D, u32), ExportError> {
    // SAFETY: a D3D11 frame holds the texture in `data[0]` and the array index in `data[1]`;
    // the clone takes its own COM reference.
    unsafe {
        let raw = (*frame.0).data[0].cast::<c_void>();
        let texture = ID3D11Texture2D::from_raw_borrowed(&raw)
            .cloned()
            .ok_or_else(|| ExportError::InvalidJob("a D3D11 frame without a texture".into()))?;
        Ok((texture, (*frame.0).data[1] as usize as u32))
    }
}

/// The crop and scale of D3D11 frames on the video processor of the GPU, into NV12 frames of
/// its own pool. The output frames keep the properties of the input frames.
pub(crate) struct Scaler {
    pool: BufferRef,
    device: *mut DeviceContext,
    video_device: ID3D11VideoDevice,
    video_context: ID3D11VideoContext1,
    enumerator: ID3D11VideoProcessorEnumerator,
    processor: ID3D11VideoProcessor,
    width: u32,
    height: u32,
    /// Input views by texture and array index: the decoder reuses a fixed set of textures.
    inputs: HashMap<(usize, u32), ID3D11VideoProcessorInputView>,
    /// Output views by texture: the pool reuses its textures.
    outputs: HashMap<usize, ID3D11VideoProcessorOutputView>,
}

impl Scaler {
    /// A scaler on `device` from `in_width` x `in_height` frames, of which it takes `crop`
    /// (full height) or all, to `width` x `height` at `fps`.
    pub(crate) fn new(
        device: &BufferRef,
        in_width: u32,
        in_height: u32,
        crop: Option<CropArea>,
        width: u32,
        height: u32,
        fps: u32,
    ) -> Result<Scaler, ExportError> {
        // SAFETY: `device.0` is a d3d11va device context: its `hwctx` is an
        // `AVD3D11VADeviceContext` with valid video interfaces, of which clones take their
        // own COM references.
        let (dc, video_device, video_context) = unsafe {
            let dc = (*(*device.0).data.cast::<ffi::AVHWDeviceContext>())
                .hwctx
                .cast::<DeviceContext>();
            let video_device = ID3D11VideoDevice::from_raw_borrowed(&(*dc).video_device)
                .cloned()
                .ok_or_else(|| ExportError::InvalidJob("no D3D11 video device".into()))?;
            let video_context = ID3D11VideoContext::from_raw_borrowed(&(*dc).video_context)
                .cloned()
                .ok_or_else(|| ExportError::InvalidJob("no D3D11 video context".into()))?;
            (dc, video_device, video_context)
        };
        let video_context: ID3D11VideoContext1 = video_context
            .cast()
            .map_err(|e| d3d_error("ID3D11VideoContext1", e))?;
        let rate = DXGI_RATIONAL {
            Numerator: fps.max(1),
            Denominator: 1,
        };
        let desc = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
            InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            InputFrameRate: rate,
            InputWidth: in_width,
            InputHeight: in_height,
            OutputFrameRate: rate,
            OutputWidth: padded(width, height).0,
            OutputHeight: padded(width, height).1,
            Usage: D3D11_VIDEO_USAGE_OPTIMAL_QUALITY,
        };
        // SAFETY: valid video device and descriptions.
        let (enumerator, processor) = unsafe {
            let enumerator = video_device
                .CreateVideoProcessorEnumerator(&desc)
                .map_err(|e| d3d_error("CreateVideoProcessorEnumerator", e))?;
            let processor = video_device
                .CreateVideoProcessor(&enumerator, 0)
                .map_err(|e| d3d_error("CreateVideoProcessor", e))?;
            (enumerator, processor)
        };
        let (left, right) = crop_columns(crop, in_width);
        let source = RECT {
            left: left as i32,
            top: 0,
            right: right as i32,
            bottom: in_height as i32,
        };
        let target = RECT {
            left: 0,
            top: 0,
            right: width as i32,
            bottom: height as i32,
        };
        // SAFETY: valid video context and processor; the rectangles live through the calls.
        unsafe {
            let vc = &video_context;
            vc.VideoProcessorSetStreamFrameFormat(
                &processor,
                0,
                D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            );
            vc.VideoProcessorSetStreamAutoProcessingMode(&processor, 0, false);
            vc.VideoProcessorSetStreamColorSpace1(
                &processor,
                0,
                DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709,
            );
            vc.VideoProcessorSetOutputColorSpace1(
                &processor,
                DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709,
            );
            vc.VideoProcessorSetStreamSourceRect(&processor, 0, true, Some(&source));
            vc.VideoProcessorSetStreamDestRect(&processor, 0, true, Some(&target));
            vc.VideoProcessorSetOutputTargetRect(&processor, true, Some(&target));
        }
        Ok(Scaler {
            pool: pool(device, width, height)?,
            device: dc,
            video_device,
            video_context,
            enumerator,
            processor,
            width,
            height,
            inputs: HashMap::new(),
            outputs: HashMap::new(),
        })
    }

    /// The cropped and scaled copy of the D3D11 frame `input`.
    pub(crate) fn process(&mut self, input: &Frame) -> Result<Frame, ExportError> {
        let out = Frame::new()?;
        // SAFETY: the pool is initialized; `out.0` is empty and gets a pool frame.
        check("av_hwframe_get_buffer(scaler)", unsafe {
            ffi::av_hwframe_get_buffer(self.pool.0, out.0, 0)
        })?;
        // SAFETY: both frames are valid D3D11 frames.
        let ((in_tex, slice), (out_tex, out_slice)) =
            unsafe { (texture_of(input)?, texture_of(&out)?) };
        let in_key = (in_tex.as_raw() as usize, slice);
        if !self.inputs.contains_key(&in_key) {
            let desc = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
                FourCC: 0,
                ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
                Anonymous: D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC_0 {
                    Texture2D: D3D11_TEX2D_VPIV {
                        MipSlice: 0,
                        ArraySlice: slice,
                    },
                },
            };
            let mut view = None;
            // SAFETY: valid device, texture, enumerator and description.
            unsafe {
                self.video_device
                    .CreateVideoProcessorInputView(
                        &in_tex,
                        &self.enumerator,
                        &desc,
                        Some(&mut view),
                    )
                    .map_err(|e| d3d_error("CreateVideoProcessorInputView", e))?;
            }
            let view = view.ok_or_else(|| ExportError::InvalidJob("no input view".into()))?;
            self.inputs.insert(in_key, view);
        }
        let out_key = out_tex.as_raw() as usize;
        if !self.outputs.contains_key(&out_key) {
            if out_slice != 0 {
                return Err(ExportError::InvalidJob(
                    "the scaler pool gave a texture array".into(),
                ));
            }
            let desc = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
                ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D,
                Anonymous: D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC_0 {
                    Texture2D: D3D11_TEX2D_VPOV { MipSlice: 0 },
                },
            };
            let mut view = None;
            // SAFETY: valid device, texture, enumerator and description.
            unsafe {
                self.video_device
                    .CreateVideoProcessorOutputView(
                        &out_tex,
                        &self.enumerator,
                        &desc,
                        Some(&mut view),
                    )
                    .map_err(|e| d3d_error("CreateVideoProcessorOutputView", e))?;
            }
            let view = view.ok_or_else(|| ExportError::InvalidJob("no output view".into()))?;
            self.outputs.insert(out_key, view);
        }
        let mut stream = D3D11_VIDEO_PROCESSOR_STREAM {
            Enable: BOOL::from(true),
            pInputSurface: ManuallyDrop::new(self.inputs.get(&in_key).cloned()),
            ..Default::default()
        };
        // SAFETY: valid processor and views. The device lock of FFmpeg serializes the
        // immediate context with the decoder, the encoder and the transfers.
        let blt = unsafe {
            let dc = self.device;
            if let Some(lock) = (*dc).lock {
                lock((*dc).lock_ctx);
            }
            let blt = self.video_context.VideoProcessorBlt(
                &self.processor,
                &self.outputs[&out_key],
                0,
                std::slice::from_ref(&stream),
            );
            if let Some(unlock) = (*dc).unlock {
                unlock((*dc).lock_ctx);
            }
            ManuallyDrop::drop(&mut stream.pInputSurface);
            blt
        };
        blt.map_err(|e| d3d_error("VideoProcessorBlt", e))?;
        // SAFETY: both frames are valid; the properties are plain fields.
        unsafe {
            check(
                "av_frame_copy_props",
                ffi::av_frame_copy_props(out.0, input.0),
            )?;
            (*out.0).width = self.width as i32;
            (*out.0).height = self.height as i32;
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No D3D11 texture has an odd chroma width or height, and each one holds its frame.
    #[test]
    fn textures_are_padded_to_16_and_crops_are_even_in_chroma() {
        assert_eq!(padded(810, 1440), (816, 1440));
        assert_eq!(padded(1920, 1080), (1920, 1088));
        assert_eq!(padded(506, 900), (512, 912));
        assert_eq!(padded(2580, 1080), (2592, 1088));
        for (w, h) in [
            (810, 1440),
            (506, 900),
            (608, 1080),
            (2, 2),
            (1366, 768),
            (3440, 1440),
        ] {
            let (pw, ph) = padded(w, h);
            assert!(pw >= w && ph >= h, "{w}x{h}");
            assert_eq!((pw % 16, ph % 16), (0, 0), "{w}x{h}");
            assert_eq!(((pw / 2) % 2, (ph / 2) % 2), (0, 0), "{w}x{h}: odd chroma");
        }
        // The 9:16 crop of 2560x1440 at the center: columns 876..1686 become 876..1688.
        let crop = crate::crop_area(2560, 1440, 0.5);
        assert_eq!((crop.x, crop.width), (876, 810));
        assert_eq!(crop_columns(Some(crop), 2560), (876, 1688));
        // 1600x900: 548..1054 becomes 548..1056.
        assert_eq!(
            crop_columns(Some(crate::crop_area(1600, 900, 0.5)), 1600),
            (548, 1056)
        );
        for (w, h, p) in [
            (2560, 1440, 0.3),
            (1600, 900, 1.0),
            (1920, 1080, 0.77),
            (3440, 1440, 0.1),
        ] {
            let crop = crate::crop_area(w, h, p);
            let (left, right) = crop_columns(Some(crop), w);
            assert_eq!((left % 4, right % 4), (0, 0), "{w}x{h} at {p}");
            assert!(left <= crop.x && right >= crop.x + crop.width && right <= w);
        }
        assert_eq!(crop_columns(None, 2560), (0, 2560));
    }
}
