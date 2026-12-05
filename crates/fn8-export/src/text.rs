//! Text items on the video (`design/v2/spec.md` section 6.12): Cascadia Mono Bold, white,
//! with a black edge, drawn with DirectWrite into a coverage mask once per item, then blended
//! into the NV12 frames that show the item.
//!
//! FFmpeg `drawtext` is in the LGPL build, but it loads a font file at face index 0, and the
//! Windows 11 font `CascadiaMono.ttf` is a variable font whose default instance is Regular.
//! DirectWrite selects the Bold instance by weight.

use std::mem::ManuallyDrop;

use fn8_types::edit::TextItem;
use rsmpeg::ffi;
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_ISOLATED, DWRITE_FONT_METRICS, DWRITE_FONT_STRETCH_NORMAL,
    DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT, DWRITE_FONT_WEIGHT_BOLD, DWRITE_GLYPH_METRICS,
    DWRITE_GLYPH_RUN, DWRITE_GRID_FIT_MODE_DISABLED, DWRITE_MEASURING_MODE_NATURAL,
    DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC, DWRITE_TEXT_ANTIALIAS_MODE_GRAYSCALE,
    DWRITE_TEXTURE_ALIASED_1x1, DWriteCreateFactory, IDWriteFactory2,
};
use windows::core::{BOOL, w};

use crate::ExportError;
use crate::av::{Frame, check};

/// The font family of the text items (the UI font).
const FAMILY: &str = "Cascadia Mono";
/// The width of the black edge as a part of the em size.
const EDGE_FRACTION: f64 = 0.06;
/// Black and white in limited-range BT.709 luma, and gray chroma.
const Y_BLACK: u32 = 16;
const Y_WHITE: u32 = 235;
const UV_GRAY: u32 = 128;

fn text_error(what: &str, err: windows::core::Error) -> ExportError {
    ExportError::Text(format!("{what}: {err}"))
}

/// The glyph coverage of one line of text: 0 to 255 for each pixel of a box at `left`, `top`
/// in picture pixels.
struct Coverage {
    left: i32,
    top: i32,
    width: usize,
    height: usize,
    alpha: Vec<u8>,
}

/// Draws `text` in Cascadia Mono of `weight` at `em` pixels with the center of its line box at
/// `center_x`, `center_y`. Grayscale anti-aliasing, no hinting.
fn coverage(
    text: &str,
    weight: DWRITE_FONT_WEIGHT,
    em: f32,
    center_x: f32,
    center_y: f32,
) -> Result<Coverage, ExportError> {
    // SAFETY: plain DirectWrite calls. Every pointer passed in points to a live local buffer
    // of the stated length. The font face reference in the glyph run is released after use.
    unsafe {
        let factory: IDWriteFactory2 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_ISOLATED)
            .map_err(|e| text_error("DWriteCreateFactory", e))?;
        let mut collection = None;
        factory
            .GetSystemFontCollection(&mut collection, false)
            .map_err(|e| text_error("GetSystemFontCollection", e))?;
        let collection =
            collection.ok_or_else(|| ExportError::Text("no system font collection".into()))?;
        let mut index = 0u32;
        let mut exists = BOOL(0);
        collection
            .FindFamilyName(w!("Cascadia Mono"), &mut index, &mut exists)
            .map_err(|e| text_error("FindFamilyName", e))?;
        if !exists.as_bool() {
            return Err(ExportError::Text(format!(
                "the font {FAMILY} is not installed"
            )));
        }
        let font = collection
            .GetFontFamily(index)
            .and_then(|family| {
                family.GetFirstMatchingFont(
                    weight,
                    DWRITE_FONT_STRETCH_NORMAL,
                    DWRITE_FONT_STYLE_NORMAL,
                )
            })
            .map_err(|e| text_error("GetFirstMatchingFont", e))?;
        let face = font
            .CreateFontFace()
            .map_err(|e| text_error("CreateFontFace", e))?;
        let mut metrics = DWRITE_FONT_METRICS::default();
        face.GetMetrics(&mut metrics);
        let units = f32::from(metrics.designUnitsPerEm.max(1));
        let scale = em / units;

        let codepoints: Vec<u32> = text.chars().map(u32::from).collect();
        let count = codepoints.len();
        let mut glyphs = vec![0u16; count];
        face.GetGlyphIndices(codepoints.as_ptr(), count as u32, glyphs.as_mut_ptr())
            .map_err(|e| text_error("GetGlyphIndices", e))?;
        let mut glyph_metrics = vec![DWRITE_GLYPH_METRICS::default(); count];
        face.GetDesignGlyphMetrics(
            glyphs.as_ptr(),
            count as u32,
            glyph_metrics.as_mut_ptr(),
            false,
        )
        .map_err(|e| text_error("GetDesignGlyphMetrics", e))?;
        let advances: Vec<f32> = glyph_metrics
            .iter()
            .map(|m| m.advanceWidth as f32 * scale)
            .collect();
        let width: f32 = advances.iter().sum();
        let ascent = f32::from(metrics.ascent) * scale;
        let descent = f32::from(metrics.descent) * scale;
        let origin_x = center_x - width / 2.0;
        let baseline_y = center_y - (ascent + descent) / 2.0 + ascent;

        let mut run = DWRITE_GLYPH_RUN {
            fontFace: ManuallyDrop::new(Some(face)),
            fontEmSize: em,
            glyphCount: count as u32,
            glyphIndices: glyphs.as_ptr(),
            glyphAdvances: advances.as_ptr(),
            glyphOffsets: std::ptr::null(),
            isSideways: BOOL(0),
            bidiLevel: 0,
        };
        let analysis = factory.CreateGlyphRunAnalysis(
            &run,
            None,
            DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC,
            DWRITE_MEASURING_MODE_NATURAL,
            DWRITE_GRID_FIT_MODE_DISABLED,
            DWRITE_TEXT_ANTIALIAS_MODE_GRAYSCALE,
            origin_x,
            baseline_y,
        );
        ManuallyDrop::drop(&mut run.fontFace);
        let analysis = analysis.map_err(|e| text_error("CreateGlyphRunAnalysis", e))?;
        let bounds = analysis
            .GetAlphaTextureBounds(DWRITE_TEXTURE_ALIASED_1x1)
            .map_err(|e| text_error("GetAlphaTextureBounds", e))?;
        let width = (bounds.right - bounds.left).max(0) as usize;
        let height = (bounds.bottom - bounds.top).max(0) as usize;
        let mut alpha = vec![0u8; width * height];
        if !alpha.is_empty() {
            analysis
                .CreateAlphaTexture(DWRITE_TEXTURE_ALIASED_1x1, &bounds, &mut alpha)
                .map_err(|e| text_error("CreateAlphaTexture", e))?;
        }
        Ok(Coverage {
            left: bounds.left,
            top: bounds.top,
            width,
            height,
            alpha,
        })
    }
}

/// The black edge: the glyph coverage grown by `radius` pixels with a soft border, in a box
/// that is `radius` (rounded up) larger on each side. Returns the edge and the glyph coverage
/// in that box.
fn edge(glyphs: &Coverage, radius: f64) -> (Coverage, Vec<u8>) {
    let pad = radius.ceil() as usize + 1;
    let width = glyphs.width + 2 * pad;
    let height = glyphs.height + 2 * pad;
    let mut text = vec![0u8; width * height];
    for y in 0..glyphs.height {
        let src = &glyphs.alpha[y * glyphs.width..(y + 1) * glyphs.width];
        text[(y + pad) * width + pad..(y + pad) * width + pad + glyphs.width].copy_from_slice(src);
    }
    // Disk offsets with the weight of their distance: 1 inside the radius, a linear border of
    // 1 pixel outside it.
    let mut offsets = Vec::new();
    let reach = pad as i64;
    for dy in -reach..=reach {
        for dx in -reach..=reach {
            let d = ((dx * dx + dy * dy) as f64).sqrt();
            let weight = (radius + 1.0 - d).clamp(0.0, 1.0);
            if weight > 0.0 {
                offsets.push((dx, dy, (weight * 256.0).round() as u32));
            }
        }
    }
    let mut grown = vec![0u8; width * height];
    for y in 0..height as i64 {
        for x in 0..width as i64 {
            let mut best = 0u32;
            for &(dx, dy, weight) in &offsets {
                let (sx, sy) = (x + dx, y + dy);
                if sx < 0 || sy < 0 || sx >= width as i64 || sy >= height as i64 {
                    continue;
                }
                let value = (u32::from(text[sy as usize * width + sx as usize]) * weight) >> 8;
                best = best.max(value);
            }
            grown[y as usize * width + x as usize] = best.min(255) as u8;
        }
    }
    (
        Coverage {
            left: glyphs.left - pad as i32,
            top: glyphs.top - pad as i32,
            width,
            height,
            alpha: grown,
        },
        text,
    )
}

/// One text item, ready to blend into NV12 frames of one size.
pub(crate) struct TextOverlay {
    /// Clip time of the start, in milliseconds.
    start_ms: u32,
    /// Clip time of the end (exclusive).
    end_ms: u32,
    /// The luma box in picture pixels, inside the picture.
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
    /// For each luma pixel of the box: `y = (y * keep + add) / 255`.
    keep_y: Vec<u8>,
    add_y: Vec<u16>,
    /// For each chroma sample of the box (from `x0 / 2`, `y0 / 2`):
    /// `uv = (uv * keep + 128 * (255 - keep)) / 255`.
    keep_uv: Vec<u8>,
}

impl TextOverlay {
    /// The overlay of `item` on a `width` x `height` export picture: em size
    /// `TextSize::height_fraction` of the height, the center of the line at `x`, `y`.
    pub(crate) fn new(item: &TextItem, width: u32, height: u32) -> Result<Self, ExportError> {
        let em = item.size.height_fraction() * f64::from(height);
        let glyphs = coverage(
            &item.text,
            DWRITE_FONT_WEIGHT_BOLD,
            em as f32,
            (item.x * f64::from(width)) as f32,
            (item.y * f64::from(height)) as f32,
        )?;
        let (edge, text) = edge(&glyphs, (em * EDGE_FRACTION).max(1.0));
        let x0 = edge.left.clamp(0, width as i32) as usize;
        let y0 = edge.top.clamp(0, height as i32) as usize;
        let x1 = (edge.left + edge.width as i32).clamp(0, width as i32) as usize;
        let y1 = (edge.top + edge.height as i32).clamp(0, height as i32) as usize;
        let at = |x: usize, y: usize| {
            let mx = (x as i32 - edge.left) as usize;
            let my = (y as i32 - edge.top) as usize;
            let i = my * edge.width + mx;
            (u32::from(edge.alpha[i]), u32::from(text[i]))
        };
        let keep = |e: u32, c: u32| (255 - e) * (255 - c) / 255;
        let mut keep_y = Vec::with_capacity((x1 - x0) * (y1 - y0));
        let mut add_y = Vec::with_capacity(keep_y.capacity());
        for y in y0..y1 {
            for x in x0..x1 {
                let (e, c) = at(x, y);
                keep_y.push(keep(e, c) as u8);
                add_y.push((Y_BLACK * e * (255 - c) / 255 + Y_WHITE * c) as u16);
            }
        }
        let (cx0, cy0) = (x0 / 2, y0 / 2);
        let (cx1, cy1) = (x1.div_ceil(2), y1.div_ceil(2));
        let mut keep_uv = Vec::with_capacity((cx1 - cx0) * (cy1 - cy0));
        for cy in cy0..cy1 {
            for cx in cx0..cx1 {
                let mut sum = 0;
                for (x, y) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let (lx, ly) = (2 * cx + x, 2 * cy + y);
                    sum += if (x0..x1).contains(&lx) && (y0..y1).contains(&ly) {
                        let (e, c) = at(lx, ly);
                        keep(e, c)
                    } else {
                        255
                    };
                }
                keep_uv.push((sum / 4) as u8);
            }
        }
        Ok(TextOverlay {
            start_ms: item.start_ms,
            end_ms: item.end_ms,
            x0,
            y0,
            x1,
            y1,
            keep_y,
            add_y,
            keep_uv,
        })
    }

    /// True if a frame that shows the source time `source_ms` shows this item.
    pub(crate) fn shows(&self, source_ms: f64) -> bool {
        source_ms >= f64::from(self.start_ms) && source_ms < f64::from(self.end_ms)
    }

    /// Blends the item into the NV12 frame `frame` in memory.
    pub(crate) fn blend(&self, frame: &Frame) -> Result<(), ExportError> {
        // SAFETY: `frame.0` is a valid NV12 frame in memory of at least the picture size that
        // the overlay was made for (checked below). `av_frame_make_writable` gives this
        // frame its own buffers, so the writes go to memory that only it uses. Every index
        // stays inside the box, which is inside the picture.
        unsafe {
            let f = frame.0;
            if (*f).format != ffi::AV_PIX_FMT_NV12
                || ((*f).width as usize) < self.x1
                || ((*f).height as usize) < self.y1
            {
                return Err(ExportError::InvalidJob(
                    "a text item does not fit the frame".into(),
                ));
            }
            check("av_frame_make_writable", ffi::av_frame_make_writable(f))?;
            let box_w = self.x1 - self.x0;
            let stride = (*f).linesize[0] as isize;
            for (row, y) in (self.y0..self.y1).enumerate() {
                let line = (*f).data[0].offset(y as isize * stride).add(self.x0);
                let pixels = std::slice::from_raw_parts_mut(line, box_w);
                let keep = &self.keep_y[row * box_w..(row + 1) * box_w];
                let add = &self.add_y[row * box_w..(row + 1) * box_w];
                for ((p, &k), &a) in pixels.iter_mut().zip(keep).zip(add) {
                    *p = ((u32::from(*p) * u32::from(k) + u32::from(a)) / 255) as u8;
                }
            }
            let (cx0, cy0) = (self.x0 / 2, self.y0 / 2);
            let (cx1, cy1) = (self.x1.div_ceil(2), self.y1.div_ceil(2));
            let chroma_w = cx1 - cx0;
            let stride = (*f).linesize[1] as isize;
            for (row, cy) in (cy0..cy1).enumerate() {
                let line = (*f).data[1].offset(cy as isize * stride).add(2 * cx0);
                let samples = std::slice::from_raw_parts_mut(line, 2 * chroma_w);
                let keep = &self.keep_uv[row * chroma_w..(row + 1) * chroma_w];
                for (pair, &k) in samples.as_chunks_mut::<2>().0.iter_mut().zip(keep) {
                    let k = u32::from(k);
                    for s in pair {
                        *s = ((u32::from(*s) * k + UV_GRAY * (255 - k)) / 255) as u8;
                    }
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use fn8_types::edit::TextSize;

    use super::*;

    fn item(text: &str, size: TextSize) -> TextItem {
        TextItem {
            start_ms: 1_000,
            end_ms: 4_000,
            text: text.into(),
            x: 0.5,
            y: 0.7,
            size,
        }
    }

    /// The number of mostly covered pixels of `text` at 100 px in `weight`.
    fn ink(text: &str, weight: DWRITE_FONT_WEIGHT) -> usize {
        let c = coverage(text, weight, 100.0, 400.0, 200.0).unwrap();
        c.alpha.iter().filter(|&&a| a > 128).count()
    }

    #[test]
    fn text_is_centered_with_the_size_of_its_class() {
        for size in [TextSize::S, TextSize::M, TextSize::L] {
            let overlay = TextOverlay::new(&item("FINALLY", size), 1600, 900).unwrap();
            let em = size.height_fraction() * 900.0;
            let center_x = (overlay.x0 + overlay.x1) as f64 / 2.0;
            let center_y = (overlay.y0 + overlay.y1) as f64 / 2.0;
            // The ink box follows the side bearings of the first and last letter.
            assert!(
                (center_x - 800.0).abs() <= 0.1 * em,
                "{size:?}: x {center_x}"
            );
            assert!(
                (center_y - 630.0).abs() <= em * 0.25,
                "{size:?}: y {center_y}"
            );
            // 7 monospace letters of about 0.6 em, plus the edge.
            let box_w = (overlay.x1 - overlay.x0) as f64;
            assert!(
                box_w > 7.0 * 0.5 * em && box_w < 7.0 * 0.7 * em,
                "{size:?}: {box_w}"
            );
            let box_h = (overlay.y1 - overlay.y0) as f64;
            assert!(box_h > 0.6 * em && box_h < 1.4 * em, "{size:?}: {box_h}");
        }
    }

    #[test]
    fn the_font_is_the_bold_instance_of_cascadia_mono() {
        // The variable font has a Regular default instance. Bold strokes cover clearly more.
        let regular = ink(
            "HHHH",
            windows::Win32::Graphics::DirectWrite::DWRITE_FONT_WEIGHT_NORMAL,
        );
        let bold = ink("HHHH", DWRITE_FONT_WEIGHT_BOLD);
        assert!(
            bold as f64 > regular as f64 * 1.2,
            "bold {bold}, regular {regular}"
        );
    }

    #[test]
    fn blend_draws_white_text_with_a_black_edge_only_inside_the_box() {
        let (width, height) = (640usize, 360usize);
        let overlay =
            TextOverlay::new(&item("GG", TextSize::L), width as u32, height as u32).unwrap();
        let frame = Frame::new().unwrap();
        // SAFETY: a new frame gets its own NV12 buffers of the set size.
        unsafe {
            (*frame.0).format = ffi::AV_PIX_FMT_NV12;
            (*frame.0).width = width as i32;
            (*frame.0).height = height as i32;
            check("av_frame_get_buffer", ffi::av_frame_get_buffer(frame.0, 0)).unwrap();
            for plane in 0..2 {
                let lines = if plane == 0 { height } else { height / 2 };
                let stride = (*frame.0).linesize[plane] as usize;
                std::ptr::write_bytes(
                    (*frame.0).data[plane],
                    if plane == 0 { 100 } else { 90 },
                    stride * lines,
                );
            }
        }
        overlay.blend(&frame).unwrap();
        let (mut white, mut black) = (0, 0);
        // SAFETY: reads inside the planes of the frame filled above.
        unsafe {
            let stride = (*frame.0).linesize[0] as usize;
            for y in 0..height {
                for x in 0..width {
                    let v = *(*frame.0).data[0].add(y * stride + x);
                    let inside = (overlay.x0..overlay.x1).contains(&x)
                        && (overlay.y0..overlay.y1).contains(&y);
                    if !inside {
                        assert_eq!(v, 100, "changed pixel at {x},{y}");
                    }
                    white += usize::from(v >= 230);
                    black += usize::from(v <= 20);
                }
            }
            let corner = *(*frame.0).data[1];
            assert_eq!(corner, 90, "chroma outside the box changed");
        }
        assert!(white > 100, "white pixels: {white}");
        assert!(black > 50, "black pixels: {black}");
        assert!(overlay.shows(1_000.0) && overlay.shows(3_999.0));
        assert!(!overlay.shows(999.0) && !overlay.shows(4_000.0));
    }
}
