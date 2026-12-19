//! The decoded picture as a GPUI image.
//!
//! GPUI 0.3.0 makes a `RenderImage` only from an `image::Frame`, and the root `Cargo.toml`
//! has no `image` dependency. So the decoder thread writes the pixels into a PAM file in
//! memory (a Netpbm header and the raw RGBA pixels), and `gpui::Image::to_image_data`
//! reads it: a copy of the pixels and a swap to BGRA. The bytes of the file are reused for
//! the next frame. `docs/research/gpui-player.md` measures this copy.

use std::sync::Arc;

use gpui::{Image, ImageFormat, RenderImage, SvgRenderer};
use rsmpeg::ffi;

use crate::PlayerError;

/// The pixel format that the scaler writes: RGBA, because GPUI swaps a decoded image to BGRA.
pub(crate) const PIXEL_FORMAT: ffi::AVPixelFormat = ffi::AV_PIX_FMT_RGBA;

/// A PAM file in memory that holds one picture, reused from frame to frame.
pub(crate) struct Picture {
    bytes: Vec<u8>,
    header: usize,
    size: (u32, u32),
    svg: SvgRenderer,
}

impl Picture {
    /// An empty picture.
    pub(crate) fn new() -> Self {
        Self {
            bytes: Vec::new(),
            header: 0,
            size: (0, 0),
            // The renderer is only an argument of `Image::to_image_data`; a PAM file never
            // reaches it, and it loads no fonts until an SVG needs them.
            svg: SvgRenderer::new(Arc::new(())),
        }
    }

    /// The pixels of a `width` x `height` picture: rows of `width * 4` bytes of RGBA.
    pub(crate) fn pixels_mut(&mut self, width: u32, height: u32) -> &mut [u8] {
        if self.size != (width, height) {
            let header = format!(
                "P7\nWIDTH {width}\nHEIGHT {height}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n"
            );
            self.header = header.len();
            self.bytes.clear();
            self.bytes.extend_from_slice(header.as_bytes());
            self.bytes
                .resize(self.header + width as usize * height as usize * 4, 0);
            self.size = (width, height);
        }
        &mut self.bytes[self.header..]
    }

    /// The picture as a GPUI image (BGRA).
    pub(crate) fn make_image(&mut self) -> Result<Arc<RenderImage>, PlayerError> {
        let image = Image {
            format: ImageFormat::Pnm,
            bytes: std::mem::take(&mut self.bytes),
            // The id is the key of the asset cache, which this image never enters.
            id: 0,
        };
        let result = image.to_image_data(self.svg.clone());
        self.bytes = image.bytes;
        result.map_err(|e| PlayerError::Ffmpeg {
            what: "make the GPUI image",
            detail: e.to_string(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::Picture;

    #[test]
    fn a_picture_becomes_a_bgra_image_of_its_size() {
        let mut picture = Picture::new();
        for size in [(4u32, 2u32), (6, 4)] {
            let pixels = picture.pixels_mut(size.0, size.1);
            for px in pixels.as_chunks_mut::<4>().0 {
                px.copy_from_slice(&[10, 20, 30, 255]);
            }
            let image = picture.make_image().unwrap();
            let bytes = image.as_bytes(0).unwrap();
            assert_eq!(bytes.len(), (size.0 * size.1 * 4) as usize);
            assert_eq!(&bytes[..4], &[30, 20, 10, 255], "RGBA in, BGRA out");
            let got = image.size(0);
            assert_eq!((got.width.0 as u32, got.height.0 as u32), size);
        }
    }
}
