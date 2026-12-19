//! The checks of the look: on a picture of a view (RGBA pixels), on the painted scene, and on
//! the accessibility tree. Each check returns the list of its failures (empty: the check
//! passes), so a test can print them all.
//!
//! - [`hue_failures`]: a pixel with a hue (R, G and B differ by more than
//!   [`HUE_TOLERANCE`]), outside the areas that may have color (the video picture, the color
//!   wheel).
//! - [`corner_failures`]: a painted quad with a radius above 0, or a border color with a hue.
//! - [`tree_failures`]: a visible text of more than [`MAX_WORDS`] words that is not data
//!   ([`crate::kit::data`]), and a control with no name for a screen reader.
//!
//! The pictures come from a hidden window on the GPU (`tests/gpu_shot.rs`): `scratch/gpui/`
//! at 1280 x 800 and 2560 x 1440, dark and light.

use gpui::{Bounds, Hsla, Quad, ScaledPixels};

/// The largest difference between R, G and B of a gray pixel: 1 step for the rounding of a
/// blend.
pub const HUE_TOLERANCE: u8 = 1;
/// The most words of a visible text that is not data (`design/v2/components.css`: a label
/// has 1 to 3 words, a screen has no sentence).
pub const MAX_WORDS: usize = 6;

/// The roles of a control: each one needs a name.
const CONTROL_ROLES: [&str; 13] = [
    "Button",
    "Switch",
    "CheckBox",
    "RadioButton",
    "ComboBox",
    "Slider",
    "TextInput",
    "Tab",
    "MenuItem",
    "MenuItemRadio",
    "Link",
    "SpinButton",
    "Image",
];

/// A rectangle of a picture in pixels: x, y, width, height.
pub type Area = (u32, u32, u32, u32);

/// The pixels with a hue in an RGBA picture of `width` x `height`, outside `allowed` (at most
/// 10, then the count of the rest).
pub fn hue_failures(rgba: &[u8], width: u32, height: u32, allowed: &[Area]) -> Vec<String> {
    let mut failures = Vec::new();
    let mut more = 0usize;
    for (index, pixel) in rgba.as_chunks::<4>().0.iter().enumerate() {
        let (r, g, b) = (pixel[0], pixel[1], pixel[2]);
        if r.abs_diff(g) <= HUE_TOLERANCE
            && g.abs_diff(b) <= HUE_TOLERANCE
            && r.abs_diff(b) <= HUE_TOLERANCE
        {
            continue;
        }
        let x = index as u32 % width;
        let y = index as u32 / width;
        if y >= height
            || allowed
                .iter()
                .any(|&(ax, ay, aw, ah)| x >= ax && x < ax + aw && y >= ay && y < ay + ah)
        {
            continue;
        }
        if failures.len() < 10 {
            failures.push(format!("pixel ({x}, {y}) has a hue: rgb({r}, {g}, {b})"));
        } else {
            more += 1;
        }
    }
    if more > 0 {
        failures.push(format!("{more} more pixels have a hue"));
    }
    failures
}

/// The quads of a painted scene with a radius above 0, or with a border color that has a hue.
pub fn corner_failures(quads: &[Quad]) -> Vec<String> {
    let zero = ScaledPixels(0.0);
    quads
        .iter()
        .filter_map(|quad| {
            let radii = &quad.corner_radii;
            let round = radii.top_left > zero
                || radii.top_right > zero
                || radii.bottom_left > zero
                || radii.bottom_right > zero;
            let hue = has_hue(quad.border_color);
            (round || hue).then(|| {
                format!(
                    "quad at {:?}: {}",
                    bounds_text(&quad.bounds),
                    if round {
                        "a corner is not square"
                    } else {
                        "the border color has a hue"
                    }
                )
            })
        })
        .collect()
}

fn bounds_text(bounds: &Bounds<ScaledPixels>) -> String {
    format!(
        "({}, {}) {} x {}",
        bounds.origin.x.0, bounds.origin.y.0, bounds.size.width.0, bounds.size.height.0
    )
}

/// A color with a visible hue: saturation above 0 and alpha above 0.
fn has_hue(color: Hsla) -> bool {
    color.a > 0.0 && color.s > 0.001
}

/// The failures of the accessibility tree of a window (the JSON of
/// `Window::debug_a11y_tree_json`): a visible text of more than [`MAX_WORDS`] words that is
/// not data, and a control with no name. A tooltip may be a sentence; its node is skipped.
pub fn tree_failures(json: &str) -> Vec<String> {
    let tree: serde_json::Value = match serde_json::from_str(json) {
        Ok(tree) => tree,
        Err(error) => return vec![format!("the tree is no JSON: {error}")],
    };
    let Some(nodes) = tree.get("nodes").and_then(|nodes| nodes.as_object()) else {
        return vec!["the tree has no nodes".to_owned()];
    };
    let mut failures = Vec::new();
    for node in nodes.values() {
        let aria = node.get("aria");
        let field = |name: &str| {
            aria.and_then(|aria| aria.get(name))
                .and_then(|v| v.as_str())
        };
        let role = field("role").unwrap_or_default();
        let element = node
            .get("element_id")
            .and_then(|id| id.as_str())
            .unwrap_or_default();
        if role == "Tooltip" {
            continue;
        }
        if CONTROL_ROLES.contains(&role)
            && field("label").is_none_or(|label| label.trim().is_empty())
        {
            failures.push(format!("a {role} ({element}) has no name"));
        }
        let data = element.ends_with(&format!("-{}", crate::kit::DATA_SUFFIX));
        if role == "Label" && !data {
            let text = field("value").unwrap_or_default();
            let words = text.split_whitespace().count();
            if words > MAX_WORDS {
                failures.push(format!("the text \"{text}\" ({element}) has {words} words"));
            }
        }
    }
    failures
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hue_check_finds_one_red_pixel() {
        let mut picture = vec![30u8; 4 * 4 * 4];
        assert!(hue_failures(&picture, 4, 4, &[]).is_empty());
        // One red pixel at (2, 1).
        let at = (4 + 2) * 4;
        picture[at] = 200;
        let failures = hue_failures(&picture, 4, 4, &[]);
        assert_eq!(failures.len(), 1, "{failures:?}");
        assert!(failures[0].contains("(2, 1)"));
        // The same pixel inside an allowed area (the video) passes.
        assert!(hue_failures(&picture, 4, 4, &[(2, 1, 1, 1)]).is_empty());
    }

    #[test]
    fn tree_check_finds_a_sentence_and_a_nameless_control() {
        let good = r#"{"nodes": {
            "a": {"element_id": "label", "aria": {"role": "Label", "value": "Auto copy"}},
            "b": {"element_id": "go", "aria": {"role": "Button", "label": "Start"}},
            "c": {"element_id": "path-data", "aria": {"role": "Label", "value": "C:/Users/Sam/Videos/fn8 a b c d e f"}},
            "d": {"element_id": "tip", "aria": {"role": "Tooltip", "label": "fn8 records the desktop while no game runs"}}
        }}"#;
        assert_eq!(tree_failures(good), Vec::<String>::new());
        let sentence = r#"{"nodes": {
            "a": {"element_id": "x", "aria": {"role": "Label", "value": "one two three four five six seven"}}
        }}"#;
        assert_eq!(tree_failures(sentence).len(), 1);
        let nameless = r#"{"nodes": {"a": {"element_id": "b", "aria": {"role": "Button"}}}}"#;
        assert_eq!(tree_failures(nameless).len(), 1);
    }
}
