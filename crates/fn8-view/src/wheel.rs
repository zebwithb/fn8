//! The color wheel of a color control (WP-U12, `design/v2/spec.md` section 22.19, question 3):
//! 24 hues in steps of 15 degrees and 6 rings of lightness (full saturation), with White in the
//! middle. Each cell is a shape of straight lines. The arrow keys move on the wheel: Left and
//! Right change the hue, Up goes to a lighter ring and Down to a darker ring. The Rust form of
//! `ui/src/lib/wheel.ts`.

use fn8_types::edit::parse_hex_color;

use crate::edits::round_half_up;

/// The hues of the wheel: 24 steps of 15 degrees, red at the top.
pub const HUES: usize = 24;
/// The lightness of each ring in percent, from the middle (lightest) to the edge.
pub const RINGS: [u8; 6] = [90, 80, 70, 60, 50, 40];
/// The radius of the white middle, as a part of the wheel radius.
const MIDDLE: f64 = 0.16;
/// The width of a ring, as a part of the wheel radius.
const RING: f64 = (1.0 - MIDDLE) / RINGS.len() as f64;
/// The degrees between 2 hues.
const STEP: f64 = 360.0 / HUES as f64;

/// A place on the wheel: a hue (0 to 23) and a ring (0 to 5), or the white middle (`ring`
/// `None`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WheelCell {
    /// 0 to 23: the hue in steps of 15 degrees.
    pub hue: usize,
    /// 0 (lightest) to 5, or `None` for the white middle.
    pub ring: Option<usize>,
}

/// The white middle of the wheel.
pub const WHITE: WheelCell = WheelCell { hue: 0, ring: None };

/// An arrow key on the wheel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrow {
    /// The hue turns back.
    Left,
    /// The hue turns on.
    Right,
    /// The lighter ring.
    Up,
    /// The darker ring.
    Down,
}

/// `#RRGGBB` of hue `h` (degrees), saturation `s` and lightness `l` (0 to 1).
pub fn hsl_hex(h: f64, s: f64, l: f64) -> String {
    let a = s * l.min(1.0 - l);
    let part = |n: f64| {
        let k = (n + h / 30.0) % 12.0;
        let value = l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0);
        round_half_up(value * 255.0) as u8
    };
    format!("#{:02X}{:02X}{:02X}", part(0.0), part(8.0), part(4.0))
}

/// The color of a cell.
pub fn cell_color(cell: WheelCell) -> String {
    match cell.ring {
        None => "#FFFFFF".into(),
        Some(ring) => hsl_hex(cell.hue as f64 * STEP, 1.0, f64::from(RINGS[ring]) / 100.0),
    }
}

/// Each cell of the wheel: the white middle, then each ring from the middle out.
pub fn cells() -> impl Iterator<Item = WheelCell> {
    std::iter::once(WHITE).chain((0..RINGS.len()).flat_map(|ring| {
        (0..HUES).map(move |hue| WheelCell {
            hue,
            ring: Some(ring),
        })
    }))
}

/// The cell whose color is `hex`, or `None` when no cell has it (a color of a swatch or of the
/// hex field).
pub fn cell_of(hex: &str) -> Option<WheelCell> {
    let wanted = hex.to_ascii_uppercase();
    cells().find(|&cell| cell_color(cell) == wanted)
}

/// The cell nearest to `hex` (by hue and lightness): the start of the arrow keys for a color
/// that no cell has. A text that is not `#RRGGBB` gives the white middle.
pub fn nearest_cell(hex: &str) -> WheelCell {
    if let Some(exact) = cell_of(hex) {
        return exact;
    }
    let Some(rgb) = parse_hex_color(hex) else {
        return WHITE;
    };
    let [r, g, b] = rgb.map(|c| f64::from(c) / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let light = (max + min) / 2.0;
    if max - min < 0.08 {
        return if light > 0.85 {
            WHITE
        } else {
            WheelCell {
                hue: 0,
                ring: Some(RINGS.len() - 1),
            }
        };
    }
    let d = max - min;
    let h = if max == r {
        ((g - b) / d + 6.0) % 6.0
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    let distance = |ring: usize| (f64::from(RINGS[ring]) / 100.0 - light).abs();
    let ring = (1..RINGS.len()).fold(0, |best, ring| {
        if distance(ring) < distance(best) {
            ring
        } else {
            best
        }
    });
    WheelCell {
        hue: round_half_up(h * 60.0 / STEP) as usize % HUES,
        ring: Some(ring),
    }
}

/// The cell after an arrow key: Left and Right turn the hue (`steps` at a time), Up goes to the
/// lighter ring (from ring 0 to the white middle), Down to the darker ring. `None`: the key
/// does nothing there.
pub fn move_cell(cell: WheelCell, key: Arrow, steps: usize) -> Option<WheelCell> {
    match (key, cell.ring) {
        (Arrow::Left | Arrow::Right, None) | (Arrow::Up, None) => None,
        (Arrow::Left, Some(_)) => Some(WheelCell {
            hue: (cell.hue + HUES - steps % HUES) % HUES,
            ..cell
        }),
        (Arrow::Right, Some(_)) => Some(WheelCell {
            hue: (cell.hue + steps) % HUES,
            ..cell
        }),
        (Arrow::Up, Some(ring)) => Some(WheelCell {
            ring: ring.checked_sub(1),
            ..cell
        }),
        (Arrow::Down, None) => Some(WheelCell {
            ring: Some(0),
            ..cell
        }),
        (Arrow::Down, Some(ring)) => (ring + 1 < RINGS.len()).then_some(WheelCell {
            ring: Some(ring + 1),
            ..cell
        }),
    }
}

/// A point at `radius` (a part of the wheel radius) and `angle` (degrees, 0 at the top,
/// clockwise) in a box of 100 x 100, rounded to 0.01.
fn point(radius: f64, angle: f64) -> [f64; 2] {
    let rad = angle.to_radians();
    let round = |n: f64| round_half_up(n * 100.0) / 100.0;
    [
        round(50.0 + 50.0 * radius * rad.sin()),
        round(50.0 - 50.0 * radius * rad.cos()),
    ]
}

/// The shape of a cell in a box of 100 x 100: the corners of a polygon of straight lines (the
/// path `M`, `L`, `Z` of `cellPath`). The middle has 24 corners, a ring cell 4.
pub fn cell_shape(cell: WheelCell) -> Vec<[f64; 2]> {
    match cell.ring {
        None => (0..HUES)
            .map(|i| point(MIDDLE, (i as f64 - 0.5) * STEP))
            .collect(),
        Some(ring) => {
            let inner = MIDDLE + RING * ring as f64;
            let outer = inner + RING;
            let from = (cell.hue as f64 - 0.5) * STEP;
            let to = (cell.hue as f64 + 0.5) * STEP;
            vec![
                point(inner, from),
                point(outer, from),
                point(outer, to),
                point(inner, to),
            ]
        }
    }
}

/// The words of a cell for a screen reader and for the data line: the hue in degrees and the
/// lightness.
pub fn cell_text(cell: WheelCell) -> String {
    match cell.ring {
        None => "White".into(),
        Some(ring) => format!("Hue {} · {}%", cell.hue * 15, RINGS[ring]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wheel_has_the_middle_and_6_rings_of_24_cells_with_distinct_colors() {
        let all: Vec<WheelCell> = cells().collect();
        assert_eq!(all.len(), 1 + 6 * 24);
        assert_eq!(all[0], WHITE);
        let mut colors: Vec<String> = all.iter().map(|&c| cell_color(c)).collect();
        colors.sort();
        colors.dedup();
        assert_eq!(colors.len(), all.len());
    }

    #[test]
    fn hues_and_rings_give_the_hsl_colors() {
        assert_eq!(hsl_hex(0.0, 1.0, 0.5), "#FF0000");
        assert_eq!(hsl_hex(120.0, 1.0, 0.5), "#00FF00");
        assert_eq!(hsl_hex(240.0, 1.0, 0.5), "#0000FF");
        assert_eq!(hsl_hex(0.0, 1.0, 0.9), "#FFCCCC");
        let red = WheelCell {
            hue: 0,
            ring: Some(4),
        };
        assert_eq!(cell_color(red), "#FF0000");
        assert_eq!(cell_of("#ff0000"), Some(red));
        assert_eq!(cell_of("#FFFFFF"), Some(WHITE));
        assert_eq!(cell_of("#123456"), None);
    }

    #[test]
    fn a_color_of_no_cell_starts_at_the_nearest_cell() {
        // Speaker Cyan #33E0FF: hue 191 degrees, lightness 60%.
        assert_eq!(
            nearest_cell("#33E0FF"),
            WheelCell {
                hue: 13,
                ring: Some(3),
            }
        );
        assert_eq!(nearest_cell("#F0F0F0"), WHITE);
        assert_eq!(
            nearest_cell("#202020"),
            WheelCell {
                hue: 0,
                ring: Some(5),
            }
        );
        assert_eq!(nearest_cell("cyan"), WHITE);
    }

    #[test]
    fn the_arrow_keys_turn_the_hue_and_change_the_ring() {
        let cell = WheelCell {
            hue: 0,
            ring: Some(0),
        };
        assert_eq!(move_cell(cell, Arrow::Left, 1).unwrap().hue, 23);
        assert_eq!(move_cell(cell, Arrow::Right, 6).unwrap().hue, 6);
        assert_eq!(move_cell(cell, Arrow::Up, 1), Some(WHITE));
        assert_eq!(move_cell(WHITE, Arrow::Up, 1), None);
        assert_eq!(move_cell(WHITE, Arrow::Left, 1), None);
        assert_eq!(move_cell(WHITE, Arrow::Down, 1), Some(cell));
        let edge = WheelCell {
            hue: 3,
            ring: Some(5),
        };
        assert_eq!(move_cell(edge, Arrow::Down, 1), None);
    }

    #[test]
    fn a_cell_is_a_polygon_inside_the_box_and_has_words() {
        let middle = cell_shape(WHITE);
        assert_eq!(middle.len(), 24);
        let first = cell_shape(WheelCell {
            hue: 0,
            ring: Some(0),
        });
        // Ring 0 from radius 0.16 to 0.30, hue 0 from -7.5 to 7.5 degrees.
        assert_eq!(
            first,
            [
                [48.96, 42.07],
                [48.04, 35.13],
                [51.96, 35.13],
                [51.04, 42.07]
            ]
        );
        for cell in cells() {
            for [x, y] in cell_shape(cell) {
                assert!((0.0..=100.0).contains(&x) && (0.0..=100.0).contains(&y));
            }
        }
        assert_eq!(cell_text(WHITE), "White");
        assert_eq!(
            cell_text(WheelCell {
                hue: 2,
                ring: Some(1),
            }),
            "Hue 30 · 80%"
        );
    }
}
