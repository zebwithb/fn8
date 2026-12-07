//! Text on the video, drawn with DirectWrite into a coverage mask, then blended into the NV12
//! frames that show it.
//!
//! - Text items (`design/v2/spec.md` section 6.12): Cascadia Mono Bold, white, with a black
//!   edge, 1 row ([`TextOverlay`]).
//! - Subtitles (section 18.7, WP-SB2): the style `Line` (1 or 2 rows of a line at a time) or
//!   `Word pop` (1 to 3 large words, the current word in the highlight color), in the text
//!   color of the user, the bold face of any Windows font family, the edge of a text item
//!   (black, or white for a dark text color), at the position of the user
//!   ([`SubtitleOverlay`]). [`font_families`] lists the families for the select `Font`.
//!
//! FFmpeg `drawtext` is in the LGPL build, but it loads a font file at face index 0, and the
//! Windows 11 font `CascadiaMono.ttf` is a variable font whose default instance is Regular.
//! DirectWrite selects the Bold instance by weight.

use std::mem::ManuallyDrop;

use fn8_types::edit::{
    ClipEdits, DEFAULT_SUBTITLE_FONT, SLOT_GAP_EM, Slot, SubtitleKind, SubtitleLine, SubtitleStyle,
    TextItem, parse_hex_color,
};
use rsmpeg::ffi;
use serde::{Deserialize, Serialize};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_ISOLATED, DWRITE_FONT_METRICS, DWRITE_FONT_SIMULATIONS_NONE,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
    DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_GLYPH_METRICS, DWRITE_GLYPH_RUN,
    DWRITE_GRID_FIT_MODE_DISABLED, DWRITE_MEASURING_MODE_NATURAL,
    DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC, DWRITE_TEXT_ANTIALIAS_MODE_GRAYSCALE,
    DWRITE_TEXTURE_ALIASED_1x1, DWriteCreateFactory, IDWriteFactory2, IDWriteFontCollection,
    IDWriteFontFace, IDWriteLocalizedStrings,
};
use windows::core::{BOOL, HSTRING, w};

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

/// A DirectWrite factory and the system fonts.
struct Fonts {
    factory: IDWriteFactory2,
    collection: IDWriteFontCollection,
}

impl Fonts {
    fn new() -> Result<Self, ExportError> {
        // SAFETY: plain DirectWrite calls with a local output location.
        unsafe {
            let factory: IDWriteFactory2 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_ISOLATED)
                .map_err(|e| text_error("DWriteCreateFactory", e))?;
            let mut collection = None;
            factory
                .GetSystemFontCollection(&mut collection, false)
                .map_err(|e| text_error("GetSystemFontCollection", e))?;
            let collection =
                collection.ok_or_else(|| ExportError::Text("no system font collection".into()))?;
            Ok(Fonts {
                factory,
                collection,
            })
        }
    }

    /// The face of `family` in `weight` (a simulated bold when the family has no bold face),
    /// or `None` when the family is not installed.
    fn face(
        &self,
        family: &str,
        weight: DWRITE_FONT_WEIGHT,
    ) -> Result<Option<IDWriteFontFace>, ExportError> {
        let name = HSTRING::from(family);
        let mut index = 0u32;
        let mut exists = BOOL(0);
        // SAFETY: `name` and the outputs are live locals for the calls.
        unsafe {
            self.collection
                .FindFamilyName(&name, &mut index, &mut exists)
                .map_err(|e| text_error("FindFamilyName", e))?;
            if !exists.as_bool() {
                return Ok(None);
            }
            let font = self
                .collection
                .GetFontFamily(index)
                .and_then(|family| {
                    family.GetFirstMatchingFont(
                        weight,
                        DWRITE_FONT_STRETCH_NORMAL,
                        DWRITE_FONT_STYLE_NORMAL,
                    )
                })
                .map_err(|e| text_error("GetFirstMatchingFont", e))?;
            font.CreateFontFace()
                .map(Some)
                .map_err(|e| text_error("CreateFontFace", e))
        }
    }
}

fn metrics(face: &IDWriteFontFace) -> DWRITE_FONT_METRICS {
    let mut metrics = DWRITE_FONT_METRICS::default();
    // SAFETY: `metrics` is a valid output location.
    unsafe { face.GetMetrics(&mut metrics) };
    metrics
}

/// The glyphs of a text in one face at one em size.
struct Run {
    glyphs: Vec<u16>,
    advances: Vec<f32>,
    /// The sum of the advances in pixels.
    width: f32,
    /// True when the face has no glyph for a character that is not a space.
    missing: bool,
}

fn shape(face: &IDWriteFontFace, text: &str, em: f32) -> Result<Run, ExportError> {
    let metrics = metrics(face);
    let scale = em / f32::from(metrics.designUnitsPerEm.max(1));
    let chars: Vec<char> = text.chars().collect();
    let codepoints: Vec<u32> = chars.iter().map(|&c| u32::from(c)).collect();
    let count = codepoints.len();
    let mut glyphs = vec![0u16; count];
    let mut glyph_metrics = vec![DWRITE_GLYPH_METRICS::default(); count];
    // SAFETY: every pointer points to a live local buffer of `count` elements.
    unsafe {
        face.GetGlyphIndices(codepoints.as_ptr(), count as u32, glyphs.as_mut_ptr())
            .map_err(|e| text_error("GetGlyphIndices", e))?;
        face.GetDesignGlyphMetrics(
            glyphs.as_ptr(),
            count as u32,
            glyph_metrics.as_mut_ptr(),
            false,
        )
        .map_err(|e| text_error("GetDesignGlyphMetrics", e))?;
    }
    let advances: Vec<f32> = glyph_metrics
        .iter()
        .map(|m| m.advanceWidth as f32 * scale)
        .collect();
    let missing = glyphs
        .iter()
        .zip(&chars)
        .any(|(&g, c)| g == 0 && !c.is_whitespace());
    Ok(Run {
        width: advances.iter().sum(),
        glyphs,
        advances,
        missing,
    })
}

/// The grayscale coverage of `run` with its origin at `origin_x` and its baseline at
/// `baseline_y`. No hinting.
fn rasterize(
    fonts: &Fonts,
    face: &IDWriteFontFace,
    run: &Run,
    em: f32,
    origin_x: f32,
    baseline_y: f32,
) -> Result<Coverage, ExportError> {
    // SAFETY: the glyph run points to the live buffers of `run`. The font face reference in
    // the glyph run is released after use; the alpha buffer has the size of the bounds.
    unsafe {
        let mut glyph_run = DWRITE_GLYPH_RUN {
            fontFace: ManuallyDrop::new(Some(face.clone())),
            fontEmSize: em,
            glyphCount: run.glyphs.len() as u32,
            glyphIndices: run.glyphs.as_ptr(),
            glyphAdvances: run.advances.as_ptr(),
            glyphOffsets: std::ptr::null(),
            isSideways: BOOL(0),
            bidiLevel: 0,
        };
        let analysis = fonts.factory.CreateGlyphRunAnalysis(
            &glyph_run,
            None,
            DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC,
            DWRITE_MEASURING_MODE_NATURAL,
            DWRITE_GRID_FIT_MODE_DISABLED,
            DWRITE_TEXT_ANTIALIAS_MODE_GRAYSCALE,
            origin_x,
            baseline_y,
        );
        ManuallyDrop::drop(&mut glyph_run.fontFace);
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

/// Draws `text` in Cascadia Mono of `weight` at `em` pixels with the center of its line box at
/// `center_x`, `center_y`. Grayscale anti-aliasing, no hinting.
fn coverage(
    text: &str,
    weight: DWRITE_FONT_WEIGHT,
    em: f32,
    center_x: f32,
    center_y: f32,
) -> Result<Coverage, ExportError> {
    let fonts = Fonts::new()?;
    let face = fonts
        .face(FAMILY, weight)?
        .ok_or_else(|| ExportError::Text(format!("the font {FAMILY} is not installed")))?;
    let metrics = metrics(&face);
    let scale = em / f32::from(metrics.designUnitsPerEm.max(1));
    let run = shape(&face, text, em)?;
    let ascent = f32::from(metrics.ascent) * scale;
    let descent = f32::from(metrics.descent) * scale;
    let origin_x = center_x - run.width / 2.0;
    let baseline_y = center_y - (ascent + descent) / 2.0 + ascent;
    rasterize(&fonts, &face, &run, em, origin_x, baseline_y)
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

/// A color in limited-range BT.709: luma and the 2 chroma values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Yuv {
    y: u32,
    u: u32,
    v: u32,
}

impl Yuv {
    const BLACK: Yuv = Yuv {
        y: Y_BLACK,
        u: UV_GRAY,
        v: UV_GRAY,
    };
    const WHITE: Yuv = Yuv {
        y: Y_WHITE,
        u: UV_GRAY,
        v: UV_GRAY,
    };

    fn from_rgb([r, g, b]: [u8; 3]) -> Self {
        let (r, g, b) = (
            f64::from(r) / 255.0,
            f64::from(g) / 255.0,
            f64::from(b) / 255.0,
        );
        let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        let cb = (b - luma) / 1.8556;
        let cr = (r - luma) / 1.5748;
        Yuv {
            y: (16.0 + 219.0 * luma).round() as u32,
            u: (128.0 + 224.0 * cb).round().clamp(16.0, 240.0) as u32,
            v: (128.0 + 224.0 * cr).round().clamp(16.0, 240.0) as u32,
        }
    }

    /// True for a luma below 50% (section 18.7 rule 3: the edge is then white).
    fn is_dark(self) -> bool {
        self.y < (16 + 235) / 2
    }
}

/// Where a shown line is on the picture: its slot and its time there (section 22.8,
/// `ClipEdits::placed_lines`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Place {
    slot: Slot,
    start_ms: u32,
    end_ms: u32,
    /// It shares its time with a different line: `Line` shows 1 row at a time.
    shared: bool,
}

/// The subtitles of an export: the style and the lines that the picture shows (the lines of
/// a muted track and of a hidden speaker are left out, sections 18.6 rule 10 and 22.6 rule
/// 4), each with its slot and the color of its speaker.
pub(crate) struct SubtitleSpec<'a> {
    style: &'a SubtitleStyle,
    lines: Vec<&'a SubtitleLine>,
    /// The place of each line of `lines`. `None`: the line takes no slot (no time in a kept
    /// range, or a third line that cannot wait).
    places: Vec<Option<Place>>,
    /// The color of each line of `lines`: the color of its speaker.
    colors: Vec<[u8; 3]>,
    /// The placed lines have 2 or more speakers: a group of 1 word in `Word pop` keeps the
    /// color of its speaker (section 22.8 rule 8).
    several: bool,
}

impl<'a> SubtitleSpec<'a> {
    /// The subtitles of `edits`, or `None` when no line shows.
    pub(crate) fn of(edits: &'a ClipEdits) -> Option<Self> {
        let subtitles = edits.subtitles.as_ref()?;
        let placed = edits.placed_lines();
        let (mut lines, mut places, mut colors) = (Vec::new(), Vec::new(), Vec::new());
        let mut speakers: Vec<u8> = Vec::new();
        for (index, line) in subtitles.lines.iter().enumerate() {
            if edits.track_muted(line.track) || subtitles.is_hidden(line.speaker) {
                continue;
            }
            let place = placed.iter().find(|p| p.line == index).map(|p| Place {
                slot: p.slot,
                start_ms: p.start_ms,
                end_ms: p.end_ms,
                shared: p.shared,
            });
            if place.is_some() && !speakers.contains(&line.speaker) {
                speakers.push(line.speaker);
            }
            lines.push(line);
            places.push(place);
            colors
                .push(parse_hex_color(subtitles.color_of(line.speaker)).unwrap_or([255, 255, 255]));
        }
        (!lines.is_empty()).then_some(SubtitleSpec {
            style: &subtitles.style,
            lines,
            places,
            colors,
            several: speakers.len() > 1,
        })
    }
}

/// What shows at one time: 1 or 2 rows of a line (`Line`), or a group of 1 to 3 words
/// (`Word pop`). It shows from `start_ms` to the start of the next piece, the last piece to
/// the end of its line.
struct Piece {
    start_ms: u32,
    /// The words of each row, as indexes into the words of the line.
    rows: Vec<Vec<usize>>,
}

/// One line, measured and cut into pieces.
struct LineLayout {
    runs: Vec<Run>,
    word_starts: Vec<u32>,
    pieces: Vec<Piece>,
}

/// The look of one line on the picture: its slot and its colors.
struct LineLook {
    slot: Slot,
    /// The color of the speaker.
    text: Yuv,
    /// The current word of `Word pop`: the highlight color, or white when the speaker has
    /// the highlight color (section 22.9 rule 5).
    current: Yuv,
    /// Black, or white for a dark color (section 18.7 rule 3).
    edge: Yuv,
}

/// The coverage of one piece: the edge box, the glyph coverage in it, and for each pixel the
/// word that covers it (`u8::MAX`: none).
struct Block {
    edge: Coverage,
    text: Vec<u8>,
    owner: Vec<u8>,
}

/// The blend of one state into NV12: `y = (y * keep + add) / 255`, the same for each chroma
/// value with its own `add`.
struct Blend {
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
    keep_y: Vec<u8>,
    add_y: Vec<u16>,
    keep_uv: Vec<u8>,
    add_u: Vec<u16>,
    add_v: Vec<u16>,
}

/// What one slot of the picture shows at one time: (line, piece, current word or
/// `usize::MAX`). The line is an index of the shown lines.
type State = (usize, usize, usize);

/// The block and the blend of one slot that stay in memory: the last piece and its blend.
type SlotCache = (Option<((usize, usize), Block)>, Option<(State, Blend)>);

/// The subtitles of an export, ready to blend into NV12 frames of one size. Each piece is
/// drawn when a frame first shows it; for each slot the last piece and the last blend stay
/// in memory.
pub(crate) struct SubtitleOverlay {
    fonts: Fonts,
    face: IDWriteFontFace,
    em: f32,
    ascent: f32,
    line_height: f32,
    space: f32,
    width: u32,
    height: u32,
    kind: SubtitleKind,
    center_x: f32,
    bottom_y: f32,
    several: bool,
    /// The time on the picture of each shown line (`0, 0`: it takes no slot), and its
    /// layout.
    lines: Vec<(u32, u32, LineLayout)>,
    looks: Vec<LineLook>,
    /// The last piece and blend of the lower slot.
    block: Option<((usize, usize), Block)>,
    blend: Option<(State, Blend)>,
    /// The last piece and blend of the upper slot.
    upper: SlotCache,
}

impl SubtitleOverlay {
    /// The overlay of `spec` on a `width` x `height` export picture (after the crop). A font
    /// that is not on the PC, or that lacks a glyph of the words, gives Cascadia Mono.
    pub(crate) fn new(
        spec: &SubtitleSpec<'_>,
        width: u32,
        height: u32,
    ) -> Result<Self, ExportError> {
        let style = spec.style;
        let fonts = Fonts::new()?;
        let em = (style.size.height_fraction(style.kind) * f64::from(height)) as f32;
        let fallback = || {
            fonts
                .face(DEFAULT_SUBTITLE_FONT, DWRITE_FONT_WEIGHT_BOLD)?
                .ok_or_else(|| {
                    ExportError::Text(format!("the font {DEFAULT_SUBTITLE_FONT} is not installed"))
                })
        };
        let mut face = match fonts.face(&style.font, DWRITE_FONT_WEIGHT_BOLD)? {
            Some(face) => face,
            None => fallback()?,
        };
        let mut layouts = Vec::new();
        for attempt in 0..2 {
            layouts.clear();
            let mut missing = false;
            for line in &spec.lines {
                let runs = line
                    .words
                    .iter()
                    .map(|w| shape(&face, &w.text, em))
                    .collect::<Result<Vec<_>, _>>()?;
                missing |= runs.iter().any(|r| r.missing);
                layouts.push(runs);
            }
            if !missing || attempt == 1 {
                break;
            }
            face = fallback()?;
        }
        let m = metrics(&face);
        let scale = em / f32::from(m.designUnitsPerEm.max(1));
        let ascent = f32::from(m.ascent) * scale;
        let line_height =
            (f32::from(m.ascent) + f32::from(m.descent) + f32::from(m.lineGap)) * scale;
        let space = shape(&face, " ", em)?.width;
        let max_width = 0.9 * width as f32;
        let lines = spec
            .lines
            .iter()
            .zip(layouts)
            .zip(&spec.places)
            .map(|((line, runs), place)| {
                let widths: Vec<f32> = runs.iter().map(|r| r.width).collect();
                let starts: Vec<u32> = line.words.iter().map(|w| w.start_ms).collect();
                // A line that shares its time with a different line shows 1 row at a time.
                let rows = if place.is_some_and(|p| p.shared) {
                    1
                } else {
                    2
                };
                let pieces = pieces(style.kind, line, &widths, space, max_width, rows);
                let (start, end) = place.map_or((0, 0), |p| (p.start_ms, p.end_ms));
                (
                    start,
                    end,
                    LineLayout {
                        runs,
                        word_starts: starts,
                        pieces,
                    },
                )
            })
            .collect();
        let highlight = parse_hex_color(&style.highlight).unwrap_or([255, 230, 0]);
        let looks = spec
            .colors
            .iter()
            .zip(&spec.places)
            .map(|(&color, place)| {
                let text = Yuv::from_rgb(color);
                LineLook {
                    slot: place.map_or(Slot::Lower, |p| p.slot),
                    text,
                    current: if color == highlight {
                        Yuv::WHITE
                    } else {
                        Yuv::from_rgb(highlight)
                    },
                    edge: if text.is_dark() {
                        Yuv::WHITE
                    } else {
                        Yuv::BLACK
                    },
                }
            })
            .collect();
        let position = style.block_position();
        Ok(SubtitleOverlay {
            fonts,
            face,
            em,
            ascent,
            line_height,
            space,
            width,
            height,
            kind: style.kind,
            center_x: (position.x * f64::from(width)) as f32,
            bottom_y: (position.y * f64::from(height)) as f32,
            several: spec.several,
            lines,
            looks,
            block: None,
            blend: None,
            upper: (None, None),
        })
    }

    /// What the lower and the upper slot show at the source time `source_ms`.
    fn states_at(&self, source_ms: f64) -> [Option<State>; 2] {
        let mut states = [None, None];
        for (index, (start, end, layout)) in self.lines.iter().enumerate() {
            if source_ms < f64::from(*start) || source_ms >= f64::from(*end) {
                continue;
            }
            let piece = layout
                .pieces
                .iter()
                .rposition(|p| source_ms >= f64::from(p.start_ms))
                .unwrap_or(0);
            let words: Vec<usize> = layout.pieces[piece].rows.concat();
            let current = match self.kind {
                SubtitleKind::Line => usize::MAX,
                // A group of 1 word keeps the color of its speaker when 2 or more speakers
                // show (section 22.8 rule 8).
                SubtitleKind::Pop if self.several && words.len() == 1 => usize::MAX,
                SubtitleKind::Pop => words
                    .iter()
                    .rev()
                    .find(|&&w| source_ms >= f64::from(layout.word_starts[w]))
                    .or(words.first())
                    .copied()
                    .unwrap_or(usize::MAX),
            };
            let slot = usize::from(self.looks[index].slot == Slot::Upper);
            states[slot].get_or_insert((index, piece, current));
        }
        states
    }

    /// What a frame of the source time `source_ms` shows: the lower slot, else the upper
    /// slot, or `None`.
    fn state_at(&self, source_ms: f64) -> Option<State> {
        let [lower, upper] = self.states_at(source_ms);
        lower.or(upper)
    }

    /// True if a frame that shows the source time `source_ms` shows a subtitle.
    pub(crate) fn shows(&self, source_ms: f64) -> bool {
        self.state_at(source_ms).is_some()
    }

    /// Draws the piece `piece` of line `line` in the slot of the line: the lower slot at the
    /// position of the style, the upper slot 1.6 text heights above it, or below it when the
    /// block has no room above (section 22.8 rules 2 and 9). The block stays inside the
    /// picture (section 18.8 rule 6).
    fn draw(&self, line: usize, piece: usize) -> Result<Block, ExportError> {
        let layout = &self.lines[line].2;
        let rows = &layout.pieces[piece].rows;
        let row_width = |row: &Vec<usize>| {
            row.iter().map(|&w| layout.runs[w].width).sum::<f32>()
                + self.space * row.len().saturating_sub(1) as f32
        };
        let (width, height) = (self.width as f32, self.height as f32);
        let block_width = rows.iter().map(row_width).fold(0.0, f32::max);
        let block_height = self.line_height * rows.len() as f32;
        let left = (self.center_x - block_width / 2.0).clamp(0.0, (width - block_width).max(0.0));
        let center = left + block_width / 2.0;
        let gap = SLOT_GAP_EM as f32 * self.em;
        let bottom = match self.looks[line].slot {
            Slot::Lower => self.bottom_y,
            Slot::Upper if self.bottom_y - gap - block_height >= 0.0 => self.bottom_y - gap,
            Slot::Upper => self.bottom_y + gap,
        };
        let top = (bottom - block_height).clamp(0.0, (height - block_height).max(0.0));
        let mut words: Vec<(usize, Coverage)> = Vec::new();
        for (r, row) in rows.iter().enumerate() {
            let baseline = top + r as f32 * self.line_height + self.ascent;
            let mut x = center - row_width(row) / 2.0;
            for &w in row {
                let run = &layout.runs[w];
                words.push((
                    w,
                    rasterize(&self.fonts, &self.face, run, self.em, x, baseline)?,
                ));
                x += run.width + self.space;
            }
        }
        let non_empty = words.iter().filter(|(_, c)| c.width > 0 && c.height > 0);
        let x0 = non_empty.clone().map(|(_, c)| c.left).min().unwrap_or(0);
        let y0 = non_empty.clone().map(|(_, c)| c.top).min().unwrap_or(0);
        let x1 = non_empty
            .clone()
            .map(|(_, c)| c.left + c.width as i32)
            .max()
            .unwrap_or(0);
        let y1 = non_empty
            .map(|(_, c)| c.top + c.height as i32)
            .max()
            .unwrap_or(0);
        let (bw, bh) = ((x1 - x0).max(0) as usize, (y1 - y0).max(0) as usize);
        let mut glyphs = Coverage {
            left: x0,
            top: y0,
            width: bw,
            height: bh,
            alpha: vec![0; bw * bh],
        };
        let mut owner_in_glyphs = vec![u8::MAX; bw * bh];
        for (w, c) in &words {
            for y in 0..c.height {
                for x in 0..c.width {
                    let a = c.alpha[y * c.width + x];
                    let gx = (c.left - x0) as usize + x;
                    let gy = (c.top - y0) as usize + y;
                    let i = gy * bw + gx;
                    if a > glyphs.alpha[i] {
                        glyphs.alpha[i] = a;
                        owner_in_glyphs[i] = (*w).min(254) as u8;
                    }
                }
            }
        }
        let (edge, text) = edge(&glyphs, (f64::from(self.em) * EDGE_FRACTION).max(1.0));
        let pad = (edge.width - glyphs.width) / 2;
        let mut owner = vec![u8::MAX; edge.width * edge.height];
        for y in 0..glyphs.height {
            let from = &owner_in_glyphs[y * bw..(y + 1) * bw];
            let at = (y + pad) * edge.width + pad;
            owner[at..at + bw].copy_from_slice(from);
        }
        Ok(Block { edge, text, owner })
    }

    /// The blend of `block` of a line with `look`, with `current` (the word in the current
    /// color, or `usize::MAX`).
    fn blend_of(&self, block: &Block, look: &LineLook, current: usize) -> Blend {
        let (width, height) = (self.width as i32, self.height as i32);
        let edge = &block.edge;
        let x0 = edge.left.clamp(0, width) as usize;
        let y0 = edge.top.clamp(0, height) as usize;
        let x1 = (edge.left + edge.width as i32).clamp(0, width) as usize;
        let y1 = (edge.top + edge.height as i32).clamp(0, height) as usize;
        let current = u8::try_from(current).unwrap_or(u8::MAX - 1).min(254);
        // (keep, add y, add u, add v) of the luma pixel x, y.
        let at = |x: usize, y: usize| -> (u32, u32, u32, u32) {
            if !(x0..x1).contains(&x) || !(y0..y1).contains(&y) {
                return (255, 0, 0, 0);
            }
            let i = (y as i32 - edge.top) as usize * edge.width + (x as i32 - edge.left) as usize;
            let (e, c) = (u32::from(edge.alpha[i]), u32::from(block.text[i]));
            let color = if block.owner[i] == current && self.kind == SubtitleKind::Pop {
                look.current
            } else {
                look.text
            };
            let outline = e * (255 - c) / 255;
            (
                (255 - e) * (255 - c) / 255,
                look.edge.y * outline + color.y * c,
                look.edge.u * outline + color.u * c,
                look.edge.v * outline + color.v * c,
            )
        };
        let mut keep_y = Vec::with_capacity((x1 - x0) * (y1 - y0));
        let mut add_y = Vec::with_capacity(keep_y.capacity());
        for y in y0..y1 {
            for x in x0..x1 {
                let (k, a, _, _) = at(x, y);
                keep_y.push(k as u8);
                add_y.push(a as u16);
            }
        }
        let (cx0, cy0) = (x0 / 2, y0 / 2);
        let (cx1, cy1) = (x1.div_ceil(2), y1.div_ceil(2));
        let n = (cx1 - cx0) * (cy1 - cy0);
        let (mut keep_uv, mut add_u, mut add_v) = (
            Vec::with_capacity(n),
            Vec::with_capacity(n),
            Vec::with_capacity(n),
        );
        for cy in cy0..cy1 {
            for cx in cx0..cx1 {
                let (mut k, mut u, mut v) = (0, 0, 0);
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let (kk, _, uu, vv) = at(2 * cx + dx, 2 * cy + dy);
                    k += kk;
                    u += uu;
                    v += vv;
                }
                keep_uv.push((k / 4) as u8);
                add_u.push((u / 4) as u16);
                add_v.push((v / 4) as u16);
            }
        }
        Blend {
            x0,
            y0,
            x1,
            y1,
            keep_y,
            add_y,
            keep_uv,
            add_u,
            add_v,
        }
    }

    /// Blends the subtitles of the source time `source_ms` into the NV12 frame `frame` in
    /// memory: the line of each slot that shows (section 22.8). A time without a subtitle
    /// leaves the frame as it is.
    pub(crate) fn blend(&mut self, frame: &Frame, source_ms: f64) -> Result<(), ExportError> {
        let [lower, upper] = self.states_at(source_ms);
        if let Some(state) = lower {
            let cache = (self.block.take(), self.blend.take());
            let (block, blend) = self.refresh(state, cache)?;
            blend.1.apply(frame)?;
            (self.block, self.blend) = (Some(block), Some(blend));
        }
        if let Some(state) = upper {
            let cache = std::mem::take(&mut self.upper);
            let (block, blend) = self.refresh(state, cache)?;
            blend.1.apply(frame)?;
            self.upper = (Some(block), Some(blend));
        }
        Ok(())
    }

    /// The block and the blend of `state`: from `cache` when they match, else drawn.
    #[allow(clippy::type_complexity)]
    fn refresh(
        &self,
        state: State,
        (block, blend): SlotCache,
    ) -> Result<(((usize, usize), Block), (State, Blend)), ExportError> {
        let key = (state.0, state.1);
        let block = match block {
            Some(block) if block.0 == key => block,
            _ => (key, self.draw(key.0, key.1)?),
        };
        let blend = match blend {
            Some(blend) if blend.0 == state => blend,
            _ => (
                state,
                self.blend_of(&block.1, &self.looks[state.0], state.2),
            ),
        };
        Ok((block, blend))
    }
}

/// Cuts a line into pieces: for `Line` the rows (greedy, at most `max_width` wide)
/// `rows_at_once` at a time (2, or 1 for a line that shares its time with a different line),
/// for `Word pop` groups of up to 3 words that fit `max_width`. A piece shows from its first
/// word (the first piece: from the line start) to the next piece (the last: to the line
/// end).
fn pieces(
    kind: SubtitleKind,
    line: &SubtitleLine,
    widths: &[f32],
    space: f32,
    max_width: f32,
    rows_at_once: usize,
) -> Vec<Piece> {
    let mut groups: Vec<Vec<Vec<usize>>> = Vec::new();
    match kind {
        SubtitleKind::Line => {
            let mut rows: Vec<Vec<usize>> = Vec::new();
            let mut row_width = 0.0;
            for (w, &width) in widths.iter().enumerate() {
                match rows.last_mut() {
                    Some(row) if row_width + space + width <= max_width => {
                        row.push(w);
                        row_width += space + width;
                    }
                    _ => {
                        rows.push(vec![w]);
                        row_width = width;
                    }
                }
            }
            groups.extend(rows.chunks(rows_at_once.max(1)).map(<[Vec<usize>]>::to_vec));
        }
        SubtitleKind::Pop => {
            let mut group: Vec<usize> = Vec::new();
            let mut group_width = 0.0;
            for (w, &width) in widths.iter().enumerate() {
                if !group.is_empty()
                    && (group.len() == 3 || group_width + space + width > max_width)
                {
                    groups.push(vec![std::mem::take(&mut group)]);
                }
                group_width = if group.is_empty() {
                    width
                } else {
                    group_width + space + width
                };
                group.push(w);
            }
            if !group.is_empty() {
                groups.push(vec![group]);
            }
        }
    }
    let starts: Vec<u32> = groups
        .iter()
        .enumerate()
        .map(|(i, rows)| {
            if i == 0 {
                line.start_ms
            } else {
                line.words[rows[0][0]].start_ms
            }
        })
        .collect();
    groups
        .into_iter()
        .zip(starts)
        .map(|(rows, start_ms)| Piece { start_ms, rows })
        .collect()
}

impl Blend {
    fn apply(&self, frame: &Frame) -> Result<(), ExportError> {
        // SAFETY: `frame.0` is a valid NV12 frame in memory of at least the picture size that
        // the blend was made for (checked below). `av_frame_make_writable` gives this frame
        // its own buffers. Every index stays inside the box, which is inside the picture.
        unsafe {
            let f = frame.0;
            if (*f).format != ffi::AV_PIX_FMT_NV12
                || ((*f).width as usize) < self.x1
                || ((*f).height as usize) < self.y1
            {
                return Err(ExportError::InvalidJob(
                    "the subtitles do not fit the frame".into(),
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
                let range = row * chroma_w..(row + 1) * chroma_w;
                let keep = &self.keep_uv[range.clone()];
                let add_u = &self.add_u[range.clone()];
                let add_v = &self.add_v[range];
                for (((pair, &k), &au), &av) in samples
                    .as_chunks_mut::<2>()
                    .0
                    .iter_mut()
                    .zip(keep)
                    .zip(add_u)
                    .zip(add_v)
                {
                    let k = u32::from(k);
                    pair[0] = ((u32::from(pair[0]) * k + u32::from(au)) / 255) as u8;
                    pair[1] = ((u32::from(pair[1]) * k + u32::from(av)) / 255) as u8;
                }
            }
        }
        Ok(())
    }
}

/// A font family of Windows for the select `Font` (`design/v2/spec.md` section 18.8).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FontFamily {
    /// The English name of the family, the value of `SubtitleStyle::font`.
    pub name: String,
    /// True when the family has a bold face. Without one, the export makes the regular face
    /// bolder (a simulated bold).
    pub bold: bool,
}

fn family_name(names: &IDWriteLocalizedStrings) -> Option<String> {
    let mut index = 0u32;
    let mut exists = BOOL(0);
    // SAFETY: the outputs are live locals; the buffer has the length that DirectWrite gave
    // plus the NUL.
    unsafe {
        names
            .FindLocaleName(w!("en-us"), &mut index, &mut exists)
            .ok()?;
        if !exists.as_bool() {
            index = 0;
        }
        let len = names.GetStringLength(index).ok()? as usize;
        let mut buffer = vec![0u16; len + 1];
        names.GetString(index, &mut buffer).ok()?;
        Some(String::from_utf16_lossy(&buffer[..len]))
    }
}

/// The font families of Windows (DirectWrite system fonts), A to Z, each with its bold face
/// or not (section 18.18, need 8).
pub fn font_families() -> Result<Vec<FontFamily>, ExportError> {
    let fonts = Fonts::new()?;
    let mut families = Vec::new();
    // SAFETY: plain DirectWrite calls on the system collection.
    unsafe {
        for index in 0..fonts.collection.GetFontFamilyCount() {
            let Ok(family) = fonts.collection.GetFontFamily(index) else {
                continue;
            };
            let Some(name) = family.GetFamilyNames().ok().and_then(|n| family_name(&n)) else {
                continue;
            };
            let bold = family
                .GetFirstMatchingFont(
                    DWRITE_FONT_WEIGHT_BOLD,
                    DWRITE_FONT_STRETCH_NORMAL,
                    DWRITE_FONT_STYLE_NORMAL,
                )
                .is_ok_and(|font| {
                    font.GetWeight().0 >= DWRITE_FONT_WEIGHT_SEMI_BOLD.0
                        && font.GetSimulations() == DWRITE_FONT_SIMULATIONS_NONE
                });
            families.push(FontFamily { name, bold });
        }
    }
    families.sort_by_key(|f| f.name.to_lowercase());
    families.dedup_by(|a, b| a.name == b.name);
    Ok(families)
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

    use fn8_types::edit::{
        Part, Speaker, Speed, SubtitlePosition, SubtitleWord, Subtitles, TrackMix, VoiceTrack,
    };
    use fn8_types::tracks::TrackId;

    /// An NV12 frame of `width` x `height` in neutral gray (Y 128, U and V 128).
    fn gray(width: usize, height: usize) -> Frame {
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
                std::ptr::write_bytes((*frame.0).data[plane], 128, stride * lines);
            }
        }
        frame
    }

    fn luma(frame: &Frame, x: usize, y: usize) -> u8 {
        // SAFETY: the callers read inside the picture of the frame.
        unsafe { *(*frame.0).data[0].add(y * (*frame.0).linesize[0] as usize + x) }
    }

    /// U and V of the chroma sample at `cx`, `cy`.
    fn chroma(frame: &Frame, cx: usize, cy: usize) -> (u8, u8) {
        // SAFETY: the callers read inside the chroma plane of the frame.
        unsafe {
            let at = (*frame.0).data[1].add(cy * (*frame.0).linesize[1] as usize + 2 * cx);
            (*at, *at.add(1))
        }
    }

    /// Words of `text`, 300 ms apart from `start_ms`.
    fn line(text: &str, start_ms: u32, end_ms: u32, track: VoiceTrack) -> SubtitleLine {
        SubtitleLine {
            start_ms,
            end_ms,
            words: text
                .split_whitespace()
                .enumerate()
                .map(|(i, w)| SubtitleWord {
                    text: w.into(),
                    start_ms: start_ms + 300 * i as u32,
                    end_ms: start_ms + 300 * i as u32 + 250,
                })
                .collect(),
            track,
            speaker: 0,
            unsure: None,
            share: None,
        }
    }

    /// Edits of a clip of earlier builds: the speakers come from the tracks in
    /// `style.color`.
    fn subtitled(lines: Vec<SubtitleLine>, style: SubtitleStyle) -> ClipEdits {
        ClipEdits {
            subtitles: Some(Subtitles::from_lines(style, lines)),
            ..ClipEdits::new(30_000)
        }
    }

    /// Edits with the lines `(speaker, text, start, end)` and the speakers 1 to 4 in the
    /// colors of their numbers: 1 White, 2 Cyan, 3 Green, 4 Pink.
    fn party(lines: &[(u8, &str, u32, u32)], style: SubtitleStyle) -> ClipEdits {
        let lines = lines
            .iter()
            .map(|&(speaker, text, start, end)| SubtitleLine {
                speaker,
                ..line(text, start, end, VoiceTrack::Discord)
            })
            .collect();
        let mut subtitles = Subtitles::from_lines(style, lines);
        subtitles.speakers = (1..=4)
            .map(|n| Speaker::new(n, VoiceTrack::Discord))
            .collect();
        subtitles.sort();
        let edits = ClipEdits {
            subtitles: Some(subtitles),
            ..ClipEdits::new(30_000)
        };
        edits.validate(30_000).unwrap();
        edits
    }

    /// The mean row of the chroma samples with the color `hex` (within 4 of its U and V),
    /// in luma rows, and their count.
    fn color_row(frame: &Frame, width: usize, height: usize, hex: &str) -> (f64, usize) {
        let want = Yuv::from_rgb(parse_hex_color(hex).unwrap());
        let (mut sum, mut count) = (0.0, 0);
        for cy in 0..height / 2 {
            for cx in 0..width / 2 {
                let (u, v) = chroma(frame, cx, cy);
                if u32::from(u).abs_diff(want.u) <= 4 && u32::from(v).abs_diff(want.v) <= 4 {
                    sum += 2.0 * cy as f64;
                    count += 1;
                }
            }
        }
        (if count > 0 { sum / count as f64 } else { 0.0 }, count)
    }

    /// The frame of `edits` at `t`.
    fn frame_at(edits: &ClipEdits, t: f64, width: usize, height: usize) -> Frame {
        let mut subs = overlay(edits, width as u32, height as u32);
        let frame = gray(width, height);
        subs.blend(&frame, t).unwrap();
        frame
    }

    const CYAN: &str = "#33E0FF";
    const GREEN: &str = "#5CFF5C";
    const PINK: &str = "#FF5CCD";

    /// Acceptance 4 of WP-SB4: 2 speakers at the same time show 2 lines in 2 slots, each in
    /// the color of its speaker. The line that started first is the lower line, and the
    /// upper line is 1.6 text heights above it (section 22.8 rules 2 to 4).
    #[test]
    fn two_lines_show_in_2_slots_with_2_colors() {
        let (width, height) = (960, 540);
        let edits = party(
            &[(2, "HHHH", 1_000, 4_000), (3, "HHHH", 2_000, 5_000)],
            SubtitleStyle::default(),
        );
        let both = frame_at(&edits, 2_500.0, width, height);
        let (cyan_y, cyan_n) = color_row(&both, width, height, CYAN);
        let (green_y, green_n) = color_row(&both, width, height, GREEN);
        assert!(
            cyan_n > 30 && green_n > 30,
            "{cyan_n} cyan, {green_n} green"
        );
        assert!(
            green_y < cyan_y,
            "the second speaker is above: {green_y} {cyan_y}"
        );
        let em = 0.055 * height as f64;
        let gap = cyan_y - green_y;
        assert!(
            (gap - 1.6 * em).abs() < 6.0,
            "{gap} px, 1.6 em is {}",
            1.6 * em
        );
        // The lower line is at the position of the style (the bottom at 92%).
        assert!(cyan_y < 0.92 * height as f64 && cyan_y > 0.92 * height as f64 - em);
        // The green line keeps the upper slot after the cyan line ends (rule 4).
        let later = frame_at(&edits, 4_500.0, width, height);
        let (alone_y, alone_n) = color_row(&later, width, height, GREEN);
        assert!(
            alone_n > 30 && (alone_y - green_y).abs() < 2.0,
            "{alone_y} {green_y}"
        );
        assert_eq!(color_row(&later, width, height, CYAN).1, 0);
    }

    /// Acceptance 4 of WP-SB4: a hidden speaker draws nothing, and its line takes no slot.
    #[test]
    fn a_hidden_speaker_draws_nothing() {
        let (width, height) = (960, 540);
        let mut edits = party(
            &[(2, "HHHH", 1_000, 4_000), (3, "HHHH", 2_000, 5_000)],
            SubtitleStyle::default(),
        );
        let shown = color_row(
            &frame_at(&edits, 2_500.0, width, height),
            width,
            height,
            CYAN,
        );
        edits
            .subtitles
            .as_mut()
            .unwrap()
            .speaker_mut(3)
            .unwrap()
            .hidden = true;
        let frame = frame_at(&edits, 2_500.0, width, height);
        assert_eq!(color_row(&frame, width, height, GREEN).1, 0);
        let (cyan_y, _) = color_row(&frame, width, height, CYAN);
        assert!(
            (cyan_y - shown.0).abs() < 2.0,
            "the cyan line stays in the lower slot"
        );
        let only_hidden = frame_at(&edits, 4_500.0, width, height);
        for y in (0..height).step_by(3) {
            for x in (0..width).step_by(3) {
                assert_eq!(luma(&only_hidden, x, y), 128, "a pixel changed at {x},{y}");
            }
        }
        edits
            .subtitles
            .as_mut()
            .unwrap()
            .speaker_mut(2)
            .unwrap()
            .hidden = true;
        assert!(
            SubtitleSpec::of(&edits).is_none(),
            "each speaker hidden: nothing to draw"
        );
    }

    /// The rows of the chroma samples with the color `hex` (within 6 of its U and V).
    fn rows_of(frame: &Frame, width: usize, height: usize, hex: &str) -> Vec<usize> {
        let want = Yuv::from_rgb(parse_hex_color(hex).unwrap());
        let mut rows = Vec::new();
        for cy in 0..height / 2 {
            for cx in 0..width / 2 {
                let (u, v) = chroma(frame, cx, cy);
                if u32::from(u).abs_diff(want.u) <= 6 && u32::from(v).abs_diff(want.v) <= 6 {
                    rows.push(2 * cy);
                }
            }
        }
        rows
    }

    /// Acceptance 4 of WP-SB4: `Word pop` with 2 speakers: 2 groups, each in the color of
    /// its speaker, each with its current word in the highlight color; a group of 1 word
    /// keeps the color of its speaker (section 22.8 rule 8).
    #[test]
    fn word_pop_with_2_speakers_has_2_groups_and_2_current_words() {
        let (width, height) = (960, 540);
        let style = SubtitleStyle {
            kind: SubtitleKind::Pop,
            ..SubtitleStyle::default()
        };
        let edits = party(
            &[
                (2, "aim one tap", 1_000, 2_500),
                (4, "push now go", 1_200, 2_700),
            ],
            style.clone(),
        );
        let frame = frame_at(&edits, 1_700.0, width, height);
        let cyan = rows_of(&frame, width, height, CYAN);
        let pink = rows_of(&frame, width, height, PINK);
        let yellow = rows_of(&frame, width, height, "#FFE600");
        assert!(
            cyan.len() > 30 && pink.len() > 30,
            "{} {}",
            cyan.len(),
            pink.len()
        );
        let band = |rows: &[usize]| (*rows.iter().min().unwrap(), *rows.iter().max().unwrap());
        let (cyan_band, pink_band) = (band(&cyan), band(&pink));
        assert!(pink_band.1 < cyan_band.0, "the second speaker is above");
        let inside = |b: (usize, usize)| yellow.iter().filter(|&&y| y >= b.0 && y <= b.1).count();
        assert!(
            inside(cyan_band) > 10,
            "the current word of the lower group"
        );
        assert!(
            inside(pink_band) > 10,
            "the current word of the upper group"
        );

        // A group of 1 word keeps the color of its speaker.
        let single = party(
            &[(2, "aim one tap", 1_000, 2_500), (4, "go", 1_200, 2_700)],
            style,
        );
        let frame = frame_at(&single, 1_700.0, width, height);
        let pink = rows_of(&frame, width, height, PINK);
        let yellow = rows_of(&frame, width, height, "#FFE600");
        let pink_band = band(&pink);
        assert!(pink.len() > 10);
        assert_eq!(
            yellow
                .iter()
                .filter(|&&y| y >= pink_band.0 && y <= pink_band.1)
                .count(),
            0,
            "the word of 1 has no highlight"
        );
        assert!(!yellow.is_empty(), "the group of 3 has its current word");
    }

    /// Acceptance 4 of WP-SB4: a third line waits for a free slot and takes the slot that
    /// frees first; with less than 0.5 s left it does not show (section 22.8 rule 6).
    #[test]
    fn a_third_line_waits_for_a_slot_or_does_not_show() {
        let (width, height) = (960, 540);
        let edits = party(
            &[
                (2, "HHHH", 1_000, 3_000),
                (4, "HHHH", 1_200, 5_000),
                (3, "HHHH", 1_500, 4_000),
            ],
            SubtitleStyle::default(),
        );
        let early = frame_at(&edits, 2_000.0, width, height);
        assert!(color_row(&early, width, height, CYAN).1 > 30);
        assert!(color_row(&early, width, height, PINK).1 > 30);
        assert_eq!(
            color_row(&early, width, height, GREEN).1,
            0,
            "the third line waits"
        );
        let (lower_y, _) = color_row(&early, width, height, CYAN);
        let late = frame_at(&edits, 3_500.0, width, height);
        let (green_y, green_n) = color_row(&late, width, height, GREEN);
        assert!(green_n > 30, "the third line shows in the freed slot");
        assert!((green_y - lower_y).abs() < 2.0, "{green_y} {lower_y}");
        // The same third line ending at 3.4 s has 0.4 s left: it does not show.
        let short = party(
            &[
                (2, "HHHH", 1_000, 3_000),
                (4, "HHHH", 1_200, 5_000),
                (3, "HHHH", 1_500, 3_400),
            ],
            SubtitleStyle::default(),
        );
        let frame = frame_at(&short, 3_200.0, width, height);
        assert_eq!(color_row(&frame, width, height, GREEN).1, 0);
        assert!(color_row(&frame, width, height, PINK).1 > 30);
    }

    fn overlay(edits: &ClipEdits, width: u32, height: u32) -> SubtitleOverlay {
        SubtitleOverlay::new(&SubtitleSpec::of(edits).unwrap(), width, height).unwrap()
    }

    /// The rows of the frame with mostly white pixels (Y 230 or more), as bands of rows.
    fn white_bands(frame: &Frame, width: usize, height: usize) -> Vec<(usize, usize)> {
        let mut bands: Vec<(usize, usize)> = Vec::new();
        for y in 0..height {
            let lit = (0..width).filter(|&x| luma(frame, x, y) >= 230).count();
            if lit > 0 {
                match bands.last_mut() {
                    Some(band) if band.1 + 1 >= y => band.1 = y,
                    _ => bands.push((y, y)),
                }
            }
        }
        bands
    }

    /// Acceptance 5: `Line` with 2 rows, at the default position (bottom center, 92%).
    #[test]
    fn line_style_shows_a_long_line_in_2_rows_at_the_bottom() {
        let (width, height) = (640usize, 360usize);
        let text = "he is low he is one shot push now push now go go go";
        let style = SubtitleStyle {
            size: fn8_types::edit::SubtitleSize::L,
            ..SubtitleStyle::default()
        };
        let edits = subtitled(vec![line(text, 1_000, 6_000, VoiceTrack::Discord)], style);
        let mut subs = overlay(&edits, width as u32, height as u32);
        let pieces = &subs.lines[0].2.pieces;
        assert_eq!(pieces[0].rows.len(), 2, "the first piece has 2 rows");
        let next = pieces.get(1).map(|p| (p.start_ms, p.rows[0][0]));
        let frame = gray(width, height);
        subs.blend(&frame, 1_000.0).unwrap();
        let bands = white_bands(&frame, width, height);
        assert_eq!(bands.len(), 2, "{bands:?}");
        // The bottom of the text is near 92% of the height (the descent is below the ink).
        let bottom = bands[1].1 as f64;
        assert!(
            bottom < 0.92 * 360.0 && bottom > 0.92 * 360.0 - 25.0,
            "{bottom}"
        );
        // Centered: the ink spreads to both halves the same.
        let blend = &subs.blend.as_ref().unwrap().1;
        let center = (blend.x0 + blend.x1) as f64 / 2.0;
        assert!((center - 320.0).abs() < 8.0, "{center}");
        // No pixel outside the subtitle box changed.
        assert_eq!(luma(&frame, 5, 5), 128);
        // The rows after the second row show when their first word starts.
        if let Some((start_ms, first)) = next {
            let words = &edits.subtitles.as_ref().unwrap().lines[0].words;
            assert_eq!(start_ms, words[first].start_ms);
        }
        assert!(subs.shows(5_999.0) && !subs.shows(6_000.0) && !subs.shows(999.0));
    }

    /// The x center of the pixels whose chroma has the hue of yellow (U well below gray).
    fn yellow_center(frame: &Frame, width: usize, height: usize) -> Option<f64> {
        let (mut sum, mut count) = (0.0, 0.0);
        for cy in 0..height / 2 {
            for cx in 0..width / 2 {
                if chroma(frame, cx, cy).0 < 90 {
                    sum += cx as f64 * 2.0;
                    count += 1.0;
                }
            }
        }
        (count > 0.0).then(|| sum / count)
    }

    /// Acceptance 5: `Word pop` gives the current word the highlight color, and only that
    /// word.
    #[test]
    fn word_pop_highlights_the_current_word() {
        let (width, height) = (960usize, 540usize);
        let style = SubtitleStyle {
            kind: SubtitleKind::Pop,
            ..SubtitleStyle::default()
        };
        // 3 words: one group. Starts at 1.0 s, 1.3 s and 1.6 s.
        let edits = subtitled(
            vec![line("aim one tap", 1_000, 2_500, VoiceTrack::Mic)],
            style,
        );
        let mut subs = overlay(&edits, width as u32, height as u32);
        assert_eq!(subs.lines[0].2.pieces.len(), 1);
        let at = |subs: &mut SubtitleOverlay, t: f64| {
            let frame = gray(width, height);
            subs.blend(&frame, t).unwrap();
            frame
        };
        let first = at(&mut subs, 1_100.0);
        let second = at(&mut subs, 1_400.0);
        let third = at(&mut subs, 2_400.0);
        let x = |f: &Frame| yellow_center(f, width, height).expect("a yellow word");
        let (a, b, c) = (x(&first), x(&second), x(&third));
        assert!(a < b && b < c, "the highlight moves right: {a} {b} {c}");
        // White text stays for the other words.
        assert!(white_bands(&second, width, height).len() == 1);
        // The default `Word pop` position: the bottom at 72% of the height.
        assert_eq!(subs.state_at(1_400.0), Some((0, 0, 1)));
        // Before the first word of the group starts, the first word is current.
        assert_eq!(subs.state_at(1_000.0), Some((0, 0, 0)));
    }

    #[test]
    fn word_pop_groups_have_at_most_3_words_that_fit() {
        let style = SubtitleStyle {
            kind: SubtitleKind::Pop,
            size: fn8_types::edit::SubtitleSize::L,
            ..SubtitleStyle::default()
        };
        let edits = subtitled(
            vec![line(
                "a b c d e f g extraordinarily",
                1_000,
                5_000,
                VoiceTrack::Mic,
            )],
            style,
        );
        // A 9:16 crop picture: 304 x 540.
        let subs = overlay(&edits, 304, 540);
        let pieces = &subs.lines[0].2.pieces;
        let sizes: Vec<usize> = pieces.iter().map(|p| p.rows[0].len()).collect();
        assert!(sizes.iter().all(|&n| (1..=3).contains(&n)), "{sizes:?}");
        assert_eq!(
            *sizes.last().unwrap(),
            1,
            "the long word is alone: {sizes:?}"
        );
        assert!(pieces.windows(2).all(|p| p[0].start_ms < p[1].start_ms));
        assert_eq!(pieces[0].start_ms, 1_000);
    }

    /// Acceptance 5: a user color shows with its luma and chroma; a dark color gets a white
    /// edge.
    #[test]
    fn a_user_color_and_a_dark_color_with_a_white_edge() {
        let (width, height) = (640usize, 360usize);
        let cyan = SubtitleStyle {
            color: "#33E0FF".into(),
            size: fn8_types::edit::SubtitleSize::L,
            ..SubtitleStyle::default()
        };
        let want = Yuv::from_rgb([0x33, 0xE0, 0xFF]);
        assert!(want.u > 150 && want.v < 100, "{want:?}");
        let edits = subtitled(vec![line("HHHH", 1_000, 3_000, VoiceTrack::Mic)], cyan);
        let mut subs = overlay(&edits, width as u32, height as u32);
        let frame = gray(width, height);
        subs.blend(&frame, 1_500.0).unwrap();
        let colored = (0..height / 2)
            .flat_map(|cy| (0..width / 2).map(move |cx| (cx, cy)))
            .filter(|&(cx, cy)| {
                let (u, v) = chroma(&frame, cx, cy);
                u32::from(u).abs_diff(want.u) <= 4 && u32::from(v).abs_diff(want.v) <= 4
            })
            .count();
        assert!(
            colored > 30,
            "{colored} chroma samples have the cyan of the text"
        );
        let lit = (0..height)
            .flat_map(|y| (0..width).map(move |x| (x, y)))
            .filter(|&(x, y)| u32::from(luma(&frame, x, y)).abs_diff(want.y) <= 2)
            .count();
        assert!(lit > 100, "{lit} pixels have the luma of the text");

        let dark = SubtitleStyle {
            color: "#202020".into(),
            size: fn8_types::edit::SubtitleSize::L,
            ..SubtitleStyle::default()
        };
        let edits = subtitled(vec![line("HHHH", 1_000, 3_000, VoiceTrack::Mic)], dark);
        let mut subs = overlay(&edits, width as u32, height as u32);
        let frame = gray(width, height);
        subs.blend(&frame, 1_500.0).unwrap();
        let white = (0..height)
            .flat_map(|y| (0..width).map(move |x| (x, y)))
            .filter(|&(x, y)| luma(&frame, x, y) >= 230)
            .count();
        assert!(white > 50, "{white} white edge pixels");
    }

    /// The glyph coverage of the first piece of a 1-line clip in the font `font`.
    fn glyphs_in(font: &str) -> Vec<u8> {
        let style = SubtitleStyle {
            font: font.into(),
            ..SubtitleStyle::default()
        };
        let edits = subtitled(
            vec![line("Ggwp team", 1_000, 3_000, VoiceTrack::Mic)],
            style,
        );
        overlay(&edits, 1280, 720).draw(0, 0).unwrap().text
    }

    /// Acceptance 5: a font other than Cascadia Mono changes the glyphs; a font that is not on
    /// the PC gives Cascadia Mono.
    #[test]
    fn another_font_changes_the_glyphs_and_a_missing_font_gives_cascadia_mono() {
        let families = font_families().unwrap();
        let arial = families
            .iter()
            .find(|f| f.name == "Arial")
            .expect("Arial is a Windows font");
        assert!(arial.bold);
        assert!(families.iter().any(|f| f.name == "Cascadia Mono"));
        for pair in families.windows(2) {
            assert!(pair[0].name.to_lowercase() <= pair[1].name.to_lowercase());
        }
        let default = glyphs_in(DEFAULT_SUBTITLE_FONT);
        assert_ne!(glyphs_in("Arial"), default);
        assert_eq!(glyphs_in("No Such Font 8"), default);
    }

    /// Acceptance 5: the position of the user moves the block, and the block stays inside the
    /// picture.
    #[test]
    fn the_position_moves_the_block_inside_the_picture() {
        let (width, height) = (800u32, 450u32);
        let at = |x: f64, y: f64| {
            let style = SubtitleStyle {
                position: Some(SubtitlePosition { x, y }),
                ..SubtitleStyle::default()
            };
            let edits = subtitled(
                vec![line("nice shot", 1_000, 3_000, VoiceTrack::Mic)],
                style,
            );
            let mut subs = overlay(&edits, width, height);
            let frame = gray(width as usize, height as usize);
            subs.blend(&frame, 1_000.0).unwrap();
            let b = &subs.blend.as_ref().unwrap().1;
            (b.x0, b.y0, b.x1, b.y1)
        };
        let (x0, _, x1, y1) = at(0.25, 0.5);
        let center = (x0 + x1) as f64 / 2.0;
        assert!((center - 200.0).abs() < 8.0, "{center}");
        assert!(
            (y1 as f64) < 0.5 * 450.0 + 10.0 && (y1 as f64) > 0.5 * 450.0 - 40.0,
            "{y1}"
        );
        let (_, y0, x1, y1) = at(1.0, 0.0);
        assert!(
            x1 <= 800 && x1 > 780,
            "the block ends at the right edge: {x1}"
        );
        assert!(y0 == 0 || y1 > 0, "the block is inside the top edge");
    }

    /// Acceptance 5: a line of a muted track is not drawn.
    #[test]
    fn a_muted_track_hides_its_lines() {
        let mut edits = subtitled(
            vec![
                line("mic words", 1_000, 2_000, VoiceTrack::Mic),
                line("discord words", 3_000, 4_000, VoiceTrack::Discord),
            ],
            SubtitleStyle::default(),
        );
        edits.tracks = vec![TrackMix {
            id: TrackId::Mic,
            gain_db: 0,
            muted: true,
        }];
        let subs = overlay(&edits, 640, 360);
        assert!(!subs.shows(1_500.0), "the muted Mic line shows");
        assert!(subs.shows(3_500.0));
        edits.tracks[0].id = TrackId::Discord;
        edits.tracks.push(TrackMix {
            id: TrackId::Mic,
            gain_db: 0,
            muted: true,
        });
        assert!(
            SubtitleSpec::of(&edits).is_none(),
            "both tracks muted: nothing to draw"
        );
    }

    /// Acceptance 5: a line in a removed part is not drawn, and a line in a 0.5x part shows
    /// twice as long, with the frame times of the export ([`crate::timeline::spans`]).
    #[test]
    fn cuts_and_speed_follow_the_frames_of_the_export() {
        let part = |start_ms, end_ms, removed, speed| Part {
            start_ms,
            end_ms,
            removed,
            speed,
        };
        let mut edits = subtitled(
            vec![
                line("normal speed", 500, 1_500, VoiceTrack::Mic),
                line("cut away", 2_500, 3_500, VoiceTrack::Mic),
                line("slow motion", 4_500, 5_500, VoiceTrack::Mic),
            ],
            SubtitleStyle::default(),
        );
        edits.parts = vec![
            part(0, 2_000, false, Speed::Normal),
            part(2_000, 4_000, true, Speed::Normal),
            part(4_000, 6_000, false, Speed::Half),
            part(6_000, 30_000, false, Speed::Normal),
        ];
        edits.validate(30_000).unwrap();
        let subs = overlay(&edits, 640, 360);
        let fps = 60;
        let mut frames = [0u32; 3];
        for span in crate::timeline::spans(&edits.kept_segments(), fps) {
            for k in span.k_start..span.k_end {
                let t = span.source_seconds(k, fps) * 1000.0;
                if let Some((line, _, _)) = subs.state_at(t) {
                    frames[line] += 1;
                }
            }
        }
        assert_eq!(frames[1], 0, "the line in the removed part shows");
        assert!((59..=61).contains(&frames[0]), "{frames:?}");
        assert!(frames[2].abs_diff(2 * frames[0]) <= 2, "{frames:?}");
    }
}
