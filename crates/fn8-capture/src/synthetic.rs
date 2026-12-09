use fn8_types::highlight::HighlightKind;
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
    /// A kill feed of Valorant in its region of the frame (x 0.68 to 1.00, y 0.07 to 0.42),
    /// on a flat background, under the moving square and the frame counter of `Pattern`. The
    /// rows follow [`SyntheticSource::KILL_FEED_SCRIPT`] by the frame number, so a test of the
    /// highlights needs no game and no injection. The rows have the sizes and the colours of
    /// `fn8_highlights::synthetic::Canvas` (WP-AC7). The right edge of the frame is not
    /// black, so the black bar test of the detector does not fire.
    KillFeed,
    /// The 2 parts of the picture of Overwatch 2 that its detector reads (the notice part: x
    /// 0.390 to 0.610, y 0.675 to 0.858; the band part: x 0.660 to 0.941, y 0.100 to 0.1454),
    /// on a flat background, over the moving square and the frame counter of `Pattern` (the
    /// parts are drawn last, so the square never crosses them). The signs follow
    /// [`SyntheticSource::OVERWATCH_SCRIPT`] by the frame number. The rectangles are the
    /// rectangles of `fn8_highlights::synthetic::overwatch` (WP-AC19).
    Overwatch,
}

/// A sign of the game in [`SyntheticSource::OVERWATCH_SCRIPT`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverwatchSign {
    /// The multi-kill line of this level (2 to 6) in the notice part.
    Line(u8),
    /// A death box in the notice part.
    DeathBox,
    /// The edge of the dark top band of a view in the band part.
    View,
}

/// One sign of [`SyntheticSource::OVERWATCH_SCRIPT`]: the first frame and the frame after the
/// last frame inside one period, and the sign.
pub type OverwatchRow = (u64, u64, OverwatchSign);

/// The notice part of [`SyntheticMode::Overwatch`]: its edges as fractions of the frame (left,
/// top, right, bottom; each edge rounded to the nearest pixel), and its grid (its size at
/// 1080p): the values of `fn8_highlights` (the game `Overwatch`).
const OW_NOTICE: ([f64; 4], (i32, i32)) = ([0.39, 0.675, 0.61, 0.858], (422, 198));
/// The band part of [`SyntheticMode::Overwatch`].
const OW_BAND: ([f64; 4], (i32, i32)) = ([0.66, 0.1, 0.941, 0.1454], (540, 49));
// The colours of the parts, as RGB bytes (the BGR values of
// `fn8_highlights::synthetic::overwatch`).
/// The background of the notice part.
const OW_NOTICE_BACKGROUND: [u8; 3] = [60, 70, 80];
/// The background of the band part: a scene in play.
const OW_BAND_BACKGROUND: [u8; 3] = [110, 120, 130];
/// The letters, the stars and the icon of the line.
const OW_WHITE: [u8; 3] = [255, 255, 255];
const OW_GREY_BOX: [u8; 3] = [210, 210, 210];
const OW_DARK_TEXT: [u8; 3] = [40, 40, 40];
/// The dark top band of a view.
const OW_TOP_BAND: [u8; 3] = [30, 30, 30];

/// One part of the frame of [`SyntheticMode::Overwatch`] and the scale of its grid.
struct PartGrid {
    /// Left, top, width and height of the part in pixels.
    part: [u32; 4],
    scale: (f64, f64),
}

impl PartGrid {
    fn new(width: u32, height: u32, (edges, grid): ([f64; 4], (i32, i32))) -> PartGrid {
        let edge = |size: u32, f: f64| (f64::from(size) * f).round_ties_even() as u32;
        let (left, top) = (edge(width, edges[0]), edge(height, edges[1]));
        let (right, bottom) = (edge(width, edges[2]), edge(height, edges[3]));
        let part = [left, top, right - left, bottom - top];
        PartGrid {
            part,
            scale: (
                f64::from(part[2]) / f64::from(grid.0),
                f64::from(part[3]) / f64::from(grid.1),
            ),
        }
    }

    /// Adds the rectangle (x0, y0, x1, y1) of the grid with an RGB colour. The corners scale
    /// and round as in `fn8_highlights::synthetic::overwatch::PartCanvas::draw`, and parts
    /// outside the part are cut.
    fn fill(&self, fills: &mut Vec<KillFeedFill>, [x0, y0, x1, y1]: [i32; 4], rgb: [u8; 3]) {
        let px = |v: i32, scale: f64, max: u32| {
            ((f64::from(v) * scale).round() as i64).clamp(0, i64::from(max)) as i32
        };
        let (x0, x1) = (
            px(x0, self.scale.0, self.part[2]),
            px(x1, self.scale.0, self.part[2]),
        );
        let (y0, y1) = (
            px(y0, self.scale.1, self.part[3]),
            px(y1, self.scale.1, self.part[3]),
        );
        if x1 > x0 && y1 > y0 {
            let (left, top) = (self.part[0] as i32, self.part[1] as i32);
            fills.push(([left + x0, top + y0, left + x1, top + y1], rgb));
        }
    }
}

/// The kill feed region of [`SyntheticMode::KillFeed`] in fractions of the frame (x, y, width,
/// height): the values of `fn8_highlights::FEED_REGION`.
const FEED: [f64; 4] = [0.68, 0.07, 0.32, 0.35];
/// The grid of the rows: the picture of the rule of `fn8_highlights` (410x252).
const GRID: (i32, i32) = (410, 252);

// The colours of the kill feed rows, as RGB bytes (the BGR values of
// `fn8_highlights::synthetic`, the rule of round 3).
/// The row (green minus red -2).
const DARK_ROW: [u8; 3] = [36, 34, 40];
/// The frame of the own portrait: yellow for the box, not strict yellow.
const MARK: [u8; 3] = [236, 200, 170];
/// The arrow at the own end of an own row: strict yellow.
const ARROW: [u8; 3] = [240, 230, 140];
const ALLY: [u8; 3] = [40, 200, 180];
const ENEMY: [u8; 3] = [220, 60, 60];
/// The weapon, and the portrait frame of other players.
const WHITE: [u8; 3] = [255, 255, 255];
/// The portraits inside the rows.
const FACE: [u8; 3] = [135, 140, 150];
/// The background of the whole frame.
const BACKGROUND: [u8; 3] = [130, 110, 90];

/// A rectangle of the frame (left, top, right, bottom in pixels) and its RGB colour.
pub type KillFeedFill = ([i32; 4], [u8; 3]);

/// One row of [`SyntheticSource::KILL_FEED_SCRIPT`]: the first frame and the frame after the
/// last frame inside one period, the row place (0 to 5 from the top), and the kind: `Kill` (an
/// own kill row), `Death` (an own death row), or `None` (a row of other players).
pub type KillFeedRow = (u64, u64, u32, Option<HighlightKind>);

/// The kill feed region of a frame and the scale of the grid of the rows in it.
struct FeedGrid {
    /// Left, top, width and height of the region in pixels
    /// (`fn8_highlights::FeedRegion::pixels`: each value rounded down).
    region: [u32; 4],
    scale: (f64, f64),
}

impl FeedGrid {
    fn new(width: u32, height: u32) -> FeedGrid {
        let part = |size: u32, fraction: f64| (f64::from(size) * fraction + 1e-6).floor() as u32;
        let region = [
            part(width, FEED[0]),
            part(height, FEED[1]),
            part(width, FEED[2]),
            part(height, FEED[3]),
        ];
        FeedGrid {
            region,
            scale: (
                f64::from(region[2]) / f64::from(GRID.0),
                f64::from(region[3]) / f64::from(GRID.1),
            ),
        }
    }

    /// Adds the rectangle (x0, y0, x1, y1) of the grid with an RGB colour. The corners scale
    /// and round as in `fn8_highlights::synthetic::Canvas::fill`, and parts outside the
    /// region are cut.
    fn fill(&self, fills: &mut Vec<KillFeedFill>, [x0, y0, x1, y1]: [i32; 4], rgb: [u8; 3]) {
        let px = |v: i32, scale: f64, max: u32| {
            ((f64::from(v) * scale).round() as i64).clamp(0, i64::from(max)) as i32
        };
        let (x0, x1) = (
            px(x0, self.scale.0, self.region[2]),
            px(x1, self.scale.0, self.region[2]),
        );
        let (y0, y1) = (
            px(y0, self.scale.1, self.region[3]),
            px(y1, self.scale.1, self.region[3]),
        );
        if x1 > x0 && y1 > y0 {
            let (left, top) = (self.region[0] as i32, self.region[1] as i32);
            fills.push(([left + x0, top + y0, left + x1, top + y1], rgb));
        }
    }

    /// Adds the rectangle (x0, dy0, x1, dy1) of a row whose top is at line `y` of the grid:
    /// lines `y + dy0` to `y + dy1`.
    fn part(
        &self,
        fills: &mut Vec<KillFeedFill>,
        y: i32,
        [x0, dy0, x1, dy1]: [i32; 4],
        rgb: [u8; 3],
    ) {
        self.fill(fills, [x0, y + dy0, x1, y + dy1], rgb);
    }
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
    /// The fills of the frame of [`SyntheticMode::KillFeed`], kept between frames.
    fills: Vec<KillFeedFill>,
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
            fills: Vec::new(),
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
            SyntheticMode::Pattern | SyntheticMode::KillFeed | SyntheticMode::Overwatch => {}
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
            SyntheticMode::KillFeed => self.draw_kill_feed(slot),
            SyntheticMode::Overwatch => self.draw_overwatch(slot),
        }
        self.frame += 1;
        &self.textures[slot].0
    }

    /// The script of [`SyntheticMode::KillFeed`]: it repeats each [`Self::KILL_FEED_PERIOD`]
    /// frames. The frame numbers hold for [`Self::KILL_FEED_FPS`] frames each second: 2 own
    /// kills 9 s apart (7.0 s and 16.0 s), a row of other players (9.0 s) and an own death
    /// (18.0 s) in each period of 24 s. Each row shows for 5 s, as in the game. The first own
    /// kill comes 7 s after the start, so that a clip of the second kill starts 5 s or more
    /// before the first kill and replaces the clip of the first kill.
    pub const KILL_FEED_SCRIPT: &'static [KillFeedRow] = &[
        (420, 720, 0, Some(HighlightKind::Kill)),
        (540, 840, 1, None),
        (960, 1260, 0, Some(HighlightKind::Kill)),
        (1080, 1380, 1, Some(HighlightKind::Death)),
    ];

    /// The frames of one period of [`Self::KILL_FEED_SCRIPT`] (24 s).
    pub const KILL_FEED_PERIOD: u64 = 1440;

    /// The frame rate for which the frame numbers of [`Self::KILL_FEED_SCRIPT`] give their
    /// times. The source draws one frame for each tick of the pipeline.
    pub const KILL_FEED_FPS: u32 = 60;

    /// The fills of frame `frame` of [`SyntheticMode::KillFeed`] at `width` x `height` into
    /// `fills` (cleared first), in the order of drawing: the background, then the parts of
    /// each row that shows. The rows are the rectangles of `fn8_highlights::synthetic::Canvas`
    /// in the kill feed region (the table of the module `fn8_highlights::synthetic`): a row is
    /// 24 lines high from line `12 + 27 * slot` of the grid, and ends at x 396.
    pub fn kill_feed_fills(width: u32, height: u32, frame: u64, fills: &mut Vec<KillFeedFill>) {
        fills.clear();
        fills.push(([0, 0, width as i32, height as i32], BACKGROUND));
        let grid = FeedGrid::new(width, height);
        let at = frame % Self::KILL_FEED_PERIOD;
        for &(from, to, slot, kind) in Self::KILL_FEED_SCRIPT {
            if !(from..to).contains(&at) {
                continue;
            }
            let y = 12 + 27 * slot as i32;
            grid.part(fills, y, [116, 0, 396, 24], DARK_ROW);
            match kind {
                Some(HighlightKind::Death) => {
                    grid.part(fills, y, [116, 0, 152, 24], FACE);
                    grid.part(fills, y, [152, 0, 200, 24], ENEMY);
                    grid.part(fills, y, [207, 8, 235, 16], WHITE);
                    grid.part(fills, y, [240, 0, 342, 24], ALLY);
                    grid.part(fills, y, [344, 0, 382, 24], MARK);
                    grid.part(fills, y, [346, 2, 380, 22], FACE);
                    grid.part(fills, y, [384, 5, 396, 19], ARROW);
                }
                Some(_) | None => {
                    let own = kind.is_some();
                    if own {
                        grid.part(fills, y, [116, 5, 128, 19], ARROW);
                    }
                    grid.part(fills, y, [130, 0, 168, 24], if own { MARK } else { WHITE });
                    grid.part(fills, y, [132, 2, 166, 22], FACE);
                    grid.part(fills, y, [170, 0, 255, 24], ALLY);
                    grid.part(fills, y, [262, 8, 290, 16], WHITE);
                    grid.part(fills, y, [295, 0, 360, 24], ENEMY);
                    grid.part(fills, y, [360, 0, 396, 24], FACE);
                }
            }
        }
    }

    /// The script of [`SyntheticMode::Overwatch`]: it repeats each
    /// [`Self::OVERWATCH_PERIOD`] frames, with the frame numbers of [`Self::KILL_FEED_FPS`]
    /// frames each second. In each period of 24 s: a multi-kill line of level 2 from 7.0 s that
    /// goes to level 3 at 8.5 s and ends at 10.5 s (3 kills), a death box from 14.0 s to
    /// 17.0 s, and a view from 18.0 s to 22.0 s (the band with its edge) in which a line of
    /// level 2 shows from 19.0 s to 21.0 s (a line that a kill cam shows again: no kill).
    pub const OVERWATCH_SCRIPT: &'static [OverwatchRow] = &[
        (420, 510, OverwatchSign::Line(2)),
        (510, 630, OverwatchSign::Line(3)),
        (840, 1020, OverwatchSign::DeathBox),
        (1080, 1320, OverwatchSign::View),
        (1140, 1260, OverwatchSign::Line(2)),
    ];

    /// The frames of one period of [`Self::OVERWATCH_SCRIPT`] (24 s).
    pub const OVERWATCH_PERIOD: u64 = 1440;

    /// The fills of the 2 parts of frame `frame` of [`SyntheticMode::Overwatch`] at `width` x
    /// `height` into `fills` (cleared first), in the order of drawing: the background of the
    /// notice part and of the band part, then the signs that show. The rectangles are those of
    /// `fn8_highlights::synthetic::overwatch` (the table of that module) in the grid of each
    /// part at 1080p (422x198 and 540x49), scaled to the part.
    pub fn overwatch_fills(width: u32, height: u32, frame: u64, fills: &mut Vec<KillFeedFill>) {
        fills.clear();
        let notice = PartGrid::new(width, height, OW_NOTICE);
        let band = PartGrid::new(width, height, OW_BAND);
        notice.fill(
            fills,
            [0, 0, OW_NOTICE.1.0, OW_NOTICE.1.1],
            OW_NOTICE_BACKGROUND,
        );
        band.fill(fills, [0, 0, OW_BAND.1.0, OW_BAND.1.1], OW_BAND_BACKGROUND);
        let at = frame % Self::OVERWATCH_PERIOD;
        for &(from, to, sign) in Self::OVERWATCH_SCRIPT {
            if !(from..to).contains(&at) {
                continue;
            }
            match sign {
                OverwatchSign::Line(level) => {
                    let (left, right) = match level {
                        2 => (131, 287),
                        3 => (138, 281),
                        4 => (112, 306),
                        5 => (117, 301),
                        _ => (124, 294),
                    };
                    let mut x = left;
                    while x + 1 < right {
                        notice.fill(fills, [x, 34, x + 2, 59], OW_WHITE);
                        x += 4;
                    }
                    notice.fill(fills, [right - 1, 34, right + 1, 59], OW_WHITE);
                    for k in 0..i32::from(level.min(5)) {
                        notice.fill(
                            fills,
                            [left + 2 + 5 * k, 26, left + 4 + 5 * k, 31],
                            OW_WHITE,
                        );
                    }
                    notice.fill(fills, [left + 10, 60, left + 12, 68], OW_WHITE);
                }
                OverwatchSign::DeathBox => {
                    notice.fill(fills, [62, 120, 362, 148], OW_GREY_BOX);
                    for i in 0..8 {
                        notice.fill(fills, [100 + 30 * i, 130, 104 + 30 * i, 139], OW_DARK_TEXT);
                    }
                }
                OverwatchSign::View => band.fill(fills, [0, 0, 540, 30], OW_TOP_BAND),
            }
        }
    }

    /// The background, the moving square and the frame counter, then the 2 parts of Overwatch
    /// 2 on top.
    fn draw_overwatch(&mut self, slot: usize) {
        Self::overwatch_fills(self.width, self.height, self.frame, &mut self.fills);
        let rtv = &self.textures[slot].1;
        let background = BACKGROUND.map(|c| f32::from(c) / 255.0);
        // SAFETY: `rtv` is a render target view of this device; no rect: the whole texture.
        unsafe {
            self.context.ClearView(
                rtv,
                &[background[0], background[1], background[2], 1.0],
                None,
            );
        }
        self.draw_marks(rtv);
        for &([left, top, right, bottom], rgb) in &self.fills {
            let color = rgb.map(|c| f32::from(c) / 255.0);
            // SAFETY: `rtv` is a render target view of this device; each rect is inside the
            // texture (the fills are clamped to the parts, and the parts are inside the frame).
            unsafe {
                self.context.ClearView(
                    rtv,
                    &[color[0], color[1], color[2], 1.0],
                    Some(&[rect(left, top, right, bottom)]),
                );
            }
        }
    }

    /// The kill feed of the frame, then the moving square and the frame counter.
    fn draw_kill_feed(&mut self, slot: usize) {
        Self::kill_feed_fills(self.width, self.height, self.frame, &mut self.fills);
        let rtv = &self.textures[slot].1;
        for &([left, top, right, bottom], rgb) in &self.fills {
            let color = rgb.map(|c| f32::from(c) / 255.0);
            // SAFETY: `rtv` is a render target view of this device; each rect is inside the
            // texture (the fills are clamped to the frame).
            unsafe {
                self.context.ClearView(
                    rtv,
                    &[color[0], color[1], color[2], 1.0],
                    Some(&[rect(left, top, right, bottom)]),
                );
            }
        }
        self.draw_marks(rtv);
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
