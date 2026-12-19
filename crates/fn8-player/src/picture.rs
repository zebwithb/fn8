//! The decoded picture as a GPUI image.
//!
//! GPUI 0.3.0 makes a `RenderImage` from `image::Frame`s and uploads their bytes as BGRA.
//! So the scaler writes BGRA straight into a new buffer for each frame, and that buffer
//! becomes the frame of the image: no second copy and no swap of red and blue.
//! `docs/research/gpui-player.md` measures the cost before and after this change.

use std::sync::Arc;

use gpui::RenderImage;
use image::{Frame, RgbaImage};
use rsmpeg::ffi;

/// The pixel format that the scaler writes: BGRA, the byte order of a GPUI image.
pub(crate) const PIXEL_FORMAT: ffi::AVPixelFormat = ffi::AV_PIX_FMT_BGRA;

/// A new buffer for one `width` x `height` picture: rows of `width * 4` bytes.
pub(crate) fn new_pixels(width: u32, height: u32) -> Vec<u8> {
    vec![0; width as usize * height as usize * 4]
}

/// Makes `pixels` (BGRA, `width` x `height`, from [`new_pixels`]) a GPUI image, with no copy.
pub(crate) fn make_image(width: u32, height: u32, pixels: Vec<u8>) -> Arc<RenderImage> {
    let buffer = RgbaImage::from_raw(width, height, pixels)
        .expect("new_pixels gives a buffer of the exact size");
    Arc::new(RenderImage::new([Frame::new(buffer)]))
}

#[cfg(test)]
mod tests {
    use super::{make_image, new_pixels};

    #[test]
    fn the_buffer_becomes_the_image_with_no_copy() {
        for size in [(4u32, 2u32), (6, 4)] {
            let mut pixels = new_pixels(size.0, size.1);
            for px in pixels.as_chunks_mut::<4>().0 {
                px.copy_from_slice(&[30, 20, 10, 255]);
            }
            let address = pixels.as_ptr();
            let image = make_image(size.0, size.1, pixels);
            let bytes = image.as_bytes(0).unwrap();
            assert_eq!(bytes.as_ptr(), address, "the same buffer, no copy");
            assert_eq!(&bytes[..4], &[30, 20, 10, 255], "BGRA in, BGRA out");
            let got = image.size(0);
            assert_eq!((got.width.0 as u32, got.height.0 as u32), size);
        }
    }
}
