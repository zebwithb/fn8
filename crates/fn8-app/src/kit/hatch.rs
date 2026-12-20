//! The hatch fill (`.size-meter-over`, the range of Quick cut, the cells of the mic meter):
//! diagonal lines on a `canvas`, because GPUI 0.3.0 has no repeating gradient. WP-GP6, WP-GP7 and
//! WP-GP9 use it.
//!
//! The rule of `design/v2/components.css` is
//! `repeating-linear-gradient(135deg, var(--text) 0, var(--text) 1px, var(--bg) 1px, var(--bg)
//! var(--hatch-step))`: lines from the bottom left to the top right, 1 px wide, with
//! `--hatch-step` (5 px) between them at a right angle to the lines. The canvas paints each
//! line as a stair of square device pixels (1 quad for each pixel), so the lines are as sharp as
//! the lines of the browser and a test can count them in the painted scene. A hatch of
//! 320 x 12 px paints about 550 quads.
//!
//! ```ignore
//! div().relative().h(px(12.0)).child(Hatch::new().absolute().top_0().right_0().bottom_0().w(px(40.0)))
//! ```

use gpui::{
    App, Bounds, Div, IntoElement, ParentElement as _, Pixels, RenderOnce, Rgba, StyleRefinement,
    Styled, Window, canvas, div, fill, point, prelude::FluentBuilder as _, px, size as area,
};

use crate::theme::{size, theme};

/// The background of a hatch.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Ground {
    /// `--bg` between the lines (`.size-meter-over`).
    Bg,
    /// No fill: the lines over what is below (`.ghost`, a cell of the mic meter).
    Clear,
}

/// Diagonal lines in a box. The box takes the size and the place that the caller gives it
/// (the hatch is [`Styled`]).
#[derive(IntoElement)]
pub struct Hatch {
    base: Div,
    line: Option<Rgba>,
    ground: Ground,
}

impl Default for Hatch {
    fn default() -> Self {
        Self::new()
    }
}

impl Hatch {
    /// Lines in `--text` on `--bg` (`.size-meter-over`).
    pub fn new() -> Self {
        Self {
            base: div(),
            line: None,
            ground: Ground::Bg,
        }
    }

    /// No fill between the lines (`.ghost`, a cell of the mic meter that is not lit).
    pub fn clear(mut self) -> Self {
        self.ground = Ground::Clear;
        self
    }

    /// The color of the lines (default: `--text`). A gray of the theme only.
    pub fn line(mut self, color: Rgba) -> Self {
        self.line = Some(color);
        self
    }
}

impl Styled for Hatch {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl RenderOnce for Hatch {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = theme(cx).colors;
        let line = self.line.unwrap_or(c.text);
        self.base
            .overflow_hidden()
            .when(self.ground == Ground::Bg, |el| el.bg(c.bg))
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| paint(bounds, line, window),
                )
                .size_full(),
            )
    }
}

/// The distance between 2 lines along a row, in device pixels: `--hatch-step` at a right
/// angle to the lines is `--hatch-step` times the square root of 2 along a row.
pub fn period(scale: f32) -> u32 {
    ((size::HATCH_STEP * std::f32::consts::SQRT_2 * scale).round() as u32).max(2)
}

/// The device pixels of the lines in a box of `width` x `height` device pixels: in each row
/// `y`, each `x` with `(x + y) % period == 0`, so a line rises to the right.
pub fn pixels(width: u32, height: u32, period: u32) -> impl Iterator<Item = (u32, u32)> {
    (0..height).flat_map(move |y| {
        let first = (period - y % period) % period;
        (first..width).step_by(period as usize).map(move |x| (x, y))
    })
}

/// Paint the lines in `bounds`.
fn paint(bounds: Bounds<Pixels>, line: Rgba, window: &mut Window) {
    let scale = window.scale_factor();
    let width = (f32::from(bounds.size.width) * scale).round() as u32;
    let height = (f32::from(bounds.size.height) * scale).round() as u32;
    let dot = px(1.0 / scale);
    for (x, y) in pixels(width, height, period(scale)) {
        let origin = point(
            bounds.origin.x + px(x as f32 / scale),
            bounds.origin.y + px(y as f32 / scale),
        );
        window.paint_quad(fill(Bounds::new(origin, area(dot, dot)), line));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lines_rise_to_the_right_at_the_step_of_the_design() {
        // 5 px at a right angle is 7 px along a row at the scale 1.
        assert_eq!(period(1.0), 7);
        assert_eq!(period(2.0), 14);
        let dots: Vec<_> = pixels(15, 3, 7).collect();
        // Row 0 starts at x 0, row 1 at x 6, row 2 at x 5: up and to the right.
        assert_eq!(
            dots,
            vec![(0, 0), (7, 0), (14, 0), (6, 1), (13, 1), (5, 2), (12, 2)]
        );
    }
}
