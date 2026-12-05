//! Offscreen frames without a window, PNG files, and the design v2 pixel checks.

use std::path::Path;

use cpui::{App, Context, Offscreen, Rect, Snapshot};

use crate::media::{self, MediaError};
use crate::theme;
use crate::ui::Drawn;

/// An offscreen target with the design v2 fonts.
pub fn target(width: f32, height: f32, scale: f32) -> Result<Offscreen, cpui::Error> {
    Offscreen::with_fonts(width, height, scale, &theme::fonts())
}

/// Draws `frames` frames of `app` (layout settles over a few frames).
pub fn draw<A: App>(ctx: &mut Context, target: &mut Offscreen, app: &mut A, frames: usize) {
    for _ in 0..frames {
        ctx.frame(target, app);
    }
}

/// The pixels of `snapshot` as RGBA bytes.
pub fn rgba(snapshot: &Snapshot) -> Vec<u8> {
    let mut out = Vec::with_capacity(snapshot.pixels.len() * 4);
    for &p in &snapshot.pixels {
        out.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, p as u8, 0xff]);
    }
    out
}

/// Writes `snapshot` as a PNG file.
pub fn save_png(snapshot: &Snapshot, path: &Path) -> Result<(), MediaError> {
    let png = media::encode_png(snapshot.width, snapshot.height, &rgba(snapshot))?;
    std::fs::write(path, png).map_err(|e| MediaError::Ffmpeg("write png", e.to_string()))
}

/// A pixel that breaks a check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fault {
    /// Column in physical pixels.
    pub x: u32,
    /// Row in physical pixels.
    pub y: u32,
    /// The pixel, `0xRRGGBB`.
    pub color: u32,
}

fn rgb(p: u32) -> (i32, i32, i32) {
    (
        ((p >> 16) & 0xff) as i32,
        ((p >> 8) & 0xff) as i32,
        (p & 0xff) as i32,
    )
}

fn physical(r: Rect, scale: f32) -> (i64, i64, i64, i64) {
    (
        (r.x * scale).floor() as i64,
        (r.y * scale).floor() as i64,
        ((r.x + r.w) * scale).ceil() as i64,
        ((r.y + r.h) * scale).ceil() as i64,
    )
}

/// Pixels outside the pictures of `drawn` (thumbnails and video) where R, G and B differ.
pub fn colored_pixels(snapshot: &Snapshot, drawn: &[(Drawn, Rect)], scale: f32) -> Vec<Fault> {
    let pictures: Vec<_> = drawn
        .iter()
        .filter(|(kind, _)| *kind == Drawn::Picture)
        .map(|&(_, r)| physical(r, scale))
        .collect();
    let mut faults = Vec::new();
    let w = snapshot.width as usize;
    for (i, &p) in snapshot.pixels.iter().enumerate() {
        let (r, g, b) = rgb(p);
        if r == g && g == b {
            continue;
        }
        let (x, y) = ((i % w) as i64, (i / w) as i64);
        let inside = pictures
            .iter()
            .any(|&(x0, y0, x1, y1)| x >= x0 && x < x1 && y >= y0 && y < y1);
        if !inside {
            faults.push(Fault {
                x: x as u32,
                y: y as u32,
                color: p & 0xff_ffff,
            });
        }
    }
    faults
}

/// The largest difference of one channel between a corner pixel of a control and the
/// pixels at the middle of its two edges on that corner, per control. A rounded corner
/// shows the background in the corner pixel, so the difference is large; a square corner
/// has the edge color there.
pub fn corner_faults(
    snapshot: &Snapshot,
    drawn: &[(Drawn, Rect)],
    scale: f32,
    tolerance: i32,
) -> Vec<Fault> {
    let (w, h) = (i64::from(snapshot.width), i64::from(snapshot.height));
    let at = |x: i64, y: i64| snapshot.pixels[(y * w + x) as usize];
    let mut faults = Vec::new();
    for &(kind, r) in drawn {
        if kind == Drawn::Picture || r.w < 4.0 || r.h < 4.0 {
            continue;
        }
        // The outermost pixels of the control. The renderer snaps edges to whole pixels by
        // rounding.
        let x0 = (r.x * scale).round() as i64;
        let y0 = (r.y * scale).round() as i64;
        let x1 = ((r.x + r.w) * scale).round() as i64 - 1;
        let y1 = ((r.y + r.h) * scale).round() as i64 - 1;
        if x0 < 0 || y0 < 0 || x1 >= w || y1 >= h || x1 <= x0 + 2 || y1 <= y0 + 2 {
            continue;
        }
        let (xm, ym) = ((x0 + x1) / 2, (y0 + y1) / 2);
        for (cx, cy) in [(x0, y0), (x1, y0), (x0, y1), (x1, y1)] {
            let corner = rgb(at(cx, cy));
            for edge in [at(xm, cy), at(cx, ym)] {
                let e = rgb(edge);
                let diff = (corner.0 - e.0)
                    .abs()
                    .max((corner.1 - e.1).abs())
                    .max((corner.2 - e.2).abs());
                if diff > tolerance {
                    faults.push(Fault {
                        x: cx as u32,
                        y: cy as u32,
                        color: at(cx, cy) & 0xff_ffff,
                    });
                }
            }
        }
    }
    faults
}
