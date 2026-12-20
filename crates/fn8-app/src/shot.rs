//! The checks of the look: on a picture of a view (RGBA pixels), on the painted scene, on the
//! accessibility tree and on the source. Each check returns the list of its failures (empty:
//! the check passes), so a test can print them all. Each check has a self-test with 1 bad
//! input (here, in `tests/look.rs` and in `tests/gpu_shot.rs`).
//!
//! - [`hue_failures`]: a pixel with a hue (R, G and B differ by more than [`HUE_TOLERANCE`]):
//!   a fill, a text or an icon in a color, outside the areas that may have color (the video
//!   picture, the color wheel).
//! - [`area_failures`]: a picture area that covers most of the window (a screen that declares
//!   itself a picture would skip the checks).
//! - [`scene_failures`]: a painted quad with a radius above 0, a fill or a border with a hue, a
//!   fill that is not 1 color, or an underline with a hue.
//! - [`tree_failures`]: a visible text of more than [`MAX_WORDS`] words that is not data
//!   ([`crate::kit::data`]), and a control with no name for a screen reader.
//! - [`focus_failures`]: a Tab stop that is no named control of the accessibility tree (a
//!   clickable element with no role and no name).
//! - [`source_failures`]: a string child of more than [`MAX_WORDS`] words (also wrapped, in
//!   `format!` or a constant of the file), which has no node in the accessibility tree, a
//!   clickable `div()` with no role (also when it is no Tab stop), and a rounded corner, which
//!   a picture or an image can have.
//! - [`quiet_app_failures`]: an app built with the real mic meter outside the real start.
//!
//! The pictures come from a hidden window on the GPU (`tests/gpu_shot.rs`): `scratch/gpui/`
//! at 1280 x 800 and 2560 x 1440, dark and light.

use gpui::{Bounds, Hsla, Quad, ScaledPixels, Underline};

/// The largest difference between R, G and B of a gray pixel: 1 step for the rounding of a
/// blend.
pub const HUE_TOLERANCE: u8 = 1;
/// The most words of a visible text that is not data (`design/v2/components.css`: a label
/// has 1 to 3 words, a screen has no sentence).
pub const MAX_WORDS: usize = 6;
/// The share of the pixels of a picture that 1 color may have: more is an empty picture.
pub const EMPTY_SHARE: f64 = 0.98;
/// The call of a rounded corner that the source check looks for (in 2 parts, so that this
/// file passes its own check).
const ROUNDED: &str = concat!(".", "rounded");
/// The calls that the source check looks for (in 2 parts, so that this file passes its own
/// check): a child, and a click.
const CHILD: &str = concat!(".chi", "ld(");
const ON_CLICK: &str = concat!(".on_", "click(");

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

/// The largest share of a picture that 1 picture area may cover. The video of the editor
/// covers about 70 % of a window of 2560 x 1440; an area on the root of a screen covers more
/// than 90 %, and the checks would skip that whole screen.
pub const MAX_AREA_SHARE: f64 = 0.8;

/// The picture areas of `allowed` that cover more than [`MAX_AREA_SHARE`] of a picture of
/// `width` x `height` (device px).
pub fn area_failures(allowed: &[Area], width: u32, height: u32) -> Vec<String> {
    let whole = f64::from(width) * f64::from(height);
    allowed
        .iter()
        .filter(|&&(_, _, w, h)| {
            whole > 0.0 && f64::from(w) * f64::from(h) > MAX_AREA_SHARE * whole
        })
        .map(|&(x, y, w, h)| {
            format!("the picture area at ({x}, {y}) {w} x {h} covers most of the window")
        })
        .collect()
}

/// An empty RGBA picture: more than [`EMPTY_SHARE`] of its pixels have 1 color, or it has
/// fewer than 3 colors.
pub fn picture_failures(rgba: &[u8]) -> Vec<String> {
    let mut counts = std::collections::HashMap::<[u8; 4], usize>::new();
    let pixels = rgba.as_chunks::<4>().0;
    for pixel in pixels {
        *counts.entry(*pixel).or_default() += 1;
    }
    let most = counts.values().copied().max().unwrap_or(0);
    let share = most as f64 / pixels.len().max(1) as f64;
    if counts.len() < 3 || share > EMPTY_SHARE {
        vec![format!(
            "the picture is empty: {} colors, 1 color has {:.1} % of the pixels",
            counts.len(),
            share * 100.0
        )]
    } else {
        Vec::new()
    }
}

/// The quads of a painted scene with a radius above 0, a fill or a border with a hue, or a
/// fill that is not 1 color; and the underlines with a hue.
pub fn scene_failures(quads: &[Quad], underlines: &[Underline]) -> Vec<String> {
    scene_failures_in(quads, underlines, &[])
}

/// [`scene_failures`] with the picture areas `allowed` (device px, `kit::picture_areas`): a
/// quad or an underline inside one of them may have a hue or a gradient; a radius above 0
/// still fails.
pub fn scene_failures_in(
    quads: &[Quad],
    underlines: &[Underline],
    allowed: &[Area],
) -> Vec<String> {
    let zero = ScaledPixels(0.0);
    let inside = |bounds: &Bounds<ScaledPixels>| {
        let (x, y) = (bounds.origin.x.0, bounds.origin.y.0);
        let (w, h) = (bounds.size.width.0, bounds.size.height.0);
        allowed.iter().any(|&(ax, ay, aw, ah)| {
            let (ax, ay, aw, ah) = (ax as f32, ay as f32, aw as f32, ah as f32);
            x >= ax && y >= ay && x + w <= ax + aw && y + h <= ay + ah
        })
    };
    let mut failures: Vec<String> = quads
        .iter()
        .filter_map(|quad| {
            let radii = &quad.corner_radii;
            let picture = inside(&quad.bounds);
            let fault = if radii.top_left > zero
                || radii.top_right > zero
                || radii.bottom_left > zero
                || radii.bottom_right > zero
            {
                "a corner is not square"
            } else if picture {
                return None;
            } else if has_hue(quad.border_color) {
                "the border color has a hue"
            } else if let Some(fill) = quad.background.as_solid() {
                if !has_hue(fill) {
                    return None;
                }
                "the fill has a hue"
            } else if format!("{:?}", quad.background).starts_with("LinearGradient") {
                "the fill is a gradient"
            } else {
                return None;
            };
            Some(format!("quad at {}: {fault}", bounds_text(&quad.bounds)))
        })
        .collect();
    failures.extend(
        underlines
            .iter()
            .filter(|line| has_hue(line.color) && !inside(&line.bounds))
            .map(|line| {
                format!(
                    "underline at {}: the color has a hue",
                    bounds_text(&line.bounds)
                )
            }),
    );
    failures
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

/// The nodes of the accessibility tree JSON of `Window::debug_a11y_tree_json`.
fn nodes(json: &str) -> Result<serde_json::Value, String> {
    let tree: serde_json::Value =
        serde_json::from_str(json).map_err(|error| format!("the tree is no JSON: {error}"))?;
    if tree
        .get("nodes")
        .and_then(|nodes| nodes.as_object())
        .is_none()
    {
        return Err("the tree has no nodes".to_owned());
    }
    Ok(tree)
}

/// A string field of the `aria` part of a node.
fn aria<'a>(node: &'a serde_json::Value, name: &str) -> Option<&'a str> {
    node.get("aria")
        .and_then(|aria| aria.get(name))
        .and_then(|value| value.as_str())
}

/// The failures of the accessibility tree of a window: a visible text of more than
/// [`MAX_WORDS`] words that is not data, and a control with no name. A tooltip may be a
/// sentence; its node is skipped. The check reads only the roles and the role descriptions,
/// so it works in a release build (which has no element IDs in the tree).
pub fn tree_failures(json: &str) -> Vec<String> {
    let tree = match nodes(json) {
        Ok(tree) => tree,
        Err(failure) => return vec![failure],
    };
    let mut failures = Vec::new();
    for node in tree["nodes"]
        .as_object()
        .into_iter()
        .flat_map(|n| n.values())
    {
        let role = aria(node, "role").unwrap_or_default();
        if role == "Tooltip" {
            continue;
        }
        let label = aria(node, "label").unwrap_or_default();
        if CONTROL_ROLES.contains(&role) && label.trim().is_empty() {
            failures.push(format!("a {role} has no name"));
        }
        let data = aria(node, "role_description") == Some(crate::kit::DATA_ROLE);
        if role == "Label" && !data {
            let text = aria(node, "value").unwrap_or_default();
            let words = text.split_whitespace().count();
            if words > MAX_WORDS {
                failures.push(format!("the text \"{text}\" has {words} words"));
            }
        }
    }
    failures
}

/// The failures of the focused element after a Tab: it must be a node of the accessibility
/// tree with a role and a name (a clickable element with no role and no name has no node).
pub fn focus_failures(json: &str) -> Vec<String> {
    let tree = match nodes(json) {
        Ok(tree) => tree,
        Err(failure) => return vec![failure],
    };
    let Some(focus) = tree.get("gpui_focus").and_then(|focus| focus.as_str()) else {
        return vec!["a Tab stop has no node in the accessibility tree".to_owned()];
    };
    let node = &tree["nodes"][focus];
    let role = aria(node, "role").unwrap_or_default();
    let label = aria(node, "label").unwrap_or_default();
    if role.is_empty() || role == "GenericContainer" || role == "Window" {
        vec![format!("the Tab stop {focus} has no role")]
    } else if label.trim().is_empty() {
        vec![format!("the Tab stop {focus} (a {role}) has no name")]
    } else {
        Vec::new()
    }
}

/// The failures of 1 source file `file`:
///
/// - a string child of more than [`MAX_WORDS`] words (`.child(` has no node in the
///   accessibility tree, so [`tree_failures`] cannot see it): a literal, also on the line after
///   `.child(`, the literal of `.child(format!(..))` (its `{..}` parts do not count), and a
///   constant of the same file (`.child(TIP)` with `const TIP: &str = ".."`). A constant of
///   another file, a `String` that the code builds, or a function call is not checked: the
///   tree check sees each of them when it is drawn through [`crate::kit::text`];
/// - a clickable `div()` (`.on_click(`) with no `.role(` between the `div()` and the
///   `.on_click(`, also when it is no Tab stop. A click on a kit control
///   (`Button::new(..).on_click(..)`) is the kit's own role; a `::new(` inside a child of the
///   `div()` (`div().child(Icon::new(..)).on_click(..)`) is not;
/// - a rounded corner (`.rounded`), which the scene check cannot see on a picture or an image.
pub fn source_failures(file: &str, source: &str) -> Vec<String> {
    // The lines of comments are blank, so the line numbers stay.
    let code: String = source
        .lines()
        .map(|line| {
            if line.trim_start().starts_with("//") {
                ""
            } else {
                line
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    let line_of = |at: usize| code[..at].matches('\n').count() + 1;
    let mut failures = Vec::new();
    for (index, line) in code.lines().enumerate() {
        if line.contains(ROUNDED) {
            failures.push(format!("{file}:{}: a rounded corner", index + 1));
        }
    }
    let mut at = 0;
    while let Some(found) = code[at..].find(CHILD) {
        let start = at + found + CHILD.len();
        at = start;
        let rest = code[start..].trim_start();
        let text = if let Some(literal) = string_literal(rest) {
            Some(literal.to_owned())
        } else if let Some(inner) = rest.strip_prefix("format!(") {
            string_literal(inner.trim_start()).map(without_placeholders)
        } else {
            constant_name(rest).and_then(|name| constant_value(&code, name))
        };
        if let Some(text) = text {
            let words = text.split_whitespace().count();
            if words > MAX_WORDS {
                failures.push(format!(
                    "{file}:{}: a string child of {words} words",
                    line_of(start + (code[start..].len() - rest.len()))
                ));
            }
        }
    }
    let mut at = 0;
    while let Some(found) = code[at..].find(ON_CLICK) {
        let click = at + found;
        at = click + 1;
        let before = &code[..click];
        let Some(div) = before.rfind("div()") else {
            continue;
        };
        // A kit control owns the click when its `::new(` starts the chain of the click: the
        // parentheses between them never close a group that opened before the `::new(`.
        let control = before[div..].match_indices("::new(").any(|(new, _)| {
            let mut depth = 0i32;
            before[div + new..].chars().all(|c| {
                match c {
                    '(' => depth += 1,
                    ')' => depth -= 1,
                    _ => {}
                }
                depth >= 0
            })
        });
        if !control && !before[div..].contains(".role(") {
            failures.push(format!(
                "{file}:{}: a clickable element with no role",
                line_of(click)
            ));
        }
    }
    failures
}

/// The text of the string literal at the start of `text`, or `None`.
fn string_literal(text: &str) -> Option<&str> {
    let body = text.strip_prefix('"')?;
    let mut escaped = false;
    for (index, c) in body.char_indices() {
        match c {
            '\\' if !escaped => escaped = true,
            '"' if !escaped => return Some(&body[..index]),
            _ => escaped = false,
        }
    }
    None
}

/// `text` with each `{..}` part of a format string left out.
fn without_placeholders(text: &str) -> String {
    let mut out = String::new();
    let mut depth = 0;
    for c in text.chars() {
        match c {
            '{' => depth += 1,
            '}' if depth > 0 => depth -= 1,
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out
}

/// The name of a constant (`UPPER_CASE`) that is the whole argument at the start of `text`.
fn constant_name(text: &str) -> Option<&str> {
    let end = text
        .find(|c: char| !(c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_'))
        .unwrap_or(text.len());
    let name = &text[..end];
    let next = text[end..].trim_start();
    (end > 1 && next.starts_with(')') && name.starts_with(|c: char| c.is_ascii_uppercase()))
        .then_some(name)
}

/// The text of `const name: &str = "..";` in `code`, also with the literal on the next line.
fn constant_value(code: &str, name: &str) -> Option<String> {
    let declaration = format!("const {name}: &str =");
    let at = code.find(&declaration)? + declaration.len();
    string_literal(code[at..].trim_start()).map(str::to_owned)
}

/// The failures of 1 source file for the app of a test, a picture or `--demo`: the real mic
/// meter (`AppState::new`) is allowed only in `real_file`, the real start of the program; each
/// other app comes from [`crate::model::quiet_app`] and opens no microphone.
pub fn quiet_app_failures(file: &str, source: &str, real_file: &str) -> Vec<String> {
    let calls = source.matches(concat!("AppState", "::new(")).count();
    let allowed = usize::from(file.replace('\\', "/").ends_with(real_file));
    if calls > allowed {
        vec![format!(
            "{file}: {calls} apps with the real mic meter; use model::quiet_app"
        )]
    } else {
        Vec::new()
    }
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
    fn picture_check_finds_an_empty_picture() {
        let empty = vec![12u8; 100 * 4];
        assert_eq!(picture_failures(&empty).len(), 1);
        let mut drawn = empty.clone();
        for (index, pixel) in drawn.chunks_mut(4).enumerate().take(30) {
            pixel.copy_from_slice(&[(index * 8) as u8; 4]);
        }
        assert_eq!(picture_failures(&drawn), Vec::<String>::new());
    }

    #[test]
    fn tree_check_finds_a_sentence_and_a_nameless_control() {
        let good = r#"{"nodes": {
            "a": {"aria": {"role": "Label", "value": "Auto copy"}},
            "b": {"aria": {"role": "Button", "label": "Start"}},
            "c": {"aria": {"role": "Label", "value": "C:/Users/Sam/Videos/fn8 a b c d e f", "role_description": "data"}},
            "d": {"aria": {"role": "Tooltip", "label": "fn8 records the desktop while no game runs"}}
        }}"#;
        assert_eq!(tree_failures(good), Vec::<String>::new());
        let sentence = r#"{"nodes": {
            "a": {"aria": {"role": "Label", "value": "one two three four five six seven"}}
        }}"#;
        assert_eq!(tree_failures(sentence).len(), 1);
        let nameless = r#"{"nodes": {"a": {"aria": {"role": "Button"}}}}"#;
        assert_eq!(tree_failures(nameless).len(), 1);
    }

    #[test]
    fn focus_check_finds_a_tab_stop_with_no_node() {
        let named =
            r#"{"gpui_focus": "a", "nodes": {"a": {"aria": {"role": "Button", "label": "Copy"}}}}"#;
        assert_eq!(focus_failures(named), Vec::<String>::new());
        let none = r#"{"gpui_focus": null, "nodes": {"a": {"aria": {"role": "Window"}}}}"#;
        assert_eq!(focus_failures(none).len(), 1);
        let nameless = r#"{"gpui_focus": "a", "nodes": {"a": {"aria": {"role": "Button"}}}}"#;
        assert_eq!(focus_failures(nameless).len(), 1);
    }

    #[test]
    fn source_check_finds_a_sentence_and_a_round_corner() {
        let good = "div().child(\"?\").child(text(\"id\", \"Auto copy\"))";
        assert_eq!(source_failures("a.rs", good), Vec::<String>::new());
        let sentence = format!("div().child(\"{}\")", "one two three four five six seven");
        assert_eq!(source_failures("a.rs", &sentence).len(), 1);
        let round = format!("img(path){ROUNDED}(px(4.0))");
        let round = round.as_str();
        assert_eq!(source_failures("a.rs", round).len(), 1);
    }

    #[test]
    fn source_check_finds_a_wrapped_a_formatted_and_a_constant_sentence() {
        let wrapped = "div().child(\n    \"one two three four five six seven\",\n)";
        assert_eq!(
            source_failures("a.rs", wrapped),
            vec!["a.rs:2: a string child of 7 words"]
        );
        let formatted = "div().child(format!(\"{n} one two three four five six seven\"))";
        assert_eq!(source_failures("a.rs", formatted).len(), 1);
        let short = "div().child(format!(\"{count} clips\"))";
        assert!(source_failures("a.rs", short).is_empty());
        let constant = "const TIP: &str =\n    \"one two three four five six seven\";\nfn f() { div().child(TIP) }";
        assert_eq!(source_failures("a.rs", constant).len(), 1);
        let comment = "// div().child(\"one two three four five six seven\")";
        assert!(source_failures("a.rs", comment).is_empty());
    }

    #[test]
    fn source_check_finds_a_clickable_element_with_no_role() {
        // In 2 parts, so that this file passes its own check.
        let bare = concat!("div()\n    .id(\"x\")\n    .on_", "click(|_, _, _| {})");
        assert_eq!(
            source_failures("a.rs", bare),
            vec!["a.rs:3: a clickable element with no role"]
        );
        let named = "div().id(\"x\").role(Role::Button).on_click(|_, _, _| {})";
        assert!(source_failures("a.rs", named).is_empty());
        let control = "div().child(Button::new(\"copy\", \"Copy\").on_click(|_, _, _| {}))";
        assert!(source_failures("a.rs", control).is_empty());
        // A `::new(` of a kit control in a child of the `div()` gives the `div()` no role.
        let child = concat!(
            "div().id(\"x\").child(Icon::new(IconName::Check, c.text)).on_",
            "click(|_, _, _| {})"
        );
        assert_eq!(source_failures("a.rs", child).len(), 1);
    }

    #[test]
    fn quiet_app_check_finds_the_real_meter_outside_the_real_start() {
        let real = concat!("AppState", "::new(backend, updated)");
        assert!(quiet_app_failures("src/shell/mod.rs", real, "src/shell/mod.rs").is_empty());
        assert_eq!(
            quiet_app_failures("tests/model.rs", real, "src/shell/mod.rs").len(),
            1
        );
    }
}
