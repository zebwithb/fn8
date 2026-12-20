//! The tokens of `design/v2/tokens.css` in Rust: the colors of the dark and the light theme,
//! the type scale, the sizes and the times of the motion.
//!
//! Each color is a gray (R = G = B). There is no radius: each corner is square. The type is
//! monospace: Cascadia Mono, else Consolas ([`pick_font`]).
//!
//! A test reads `tokens.css` and fails when a token here differs from the file
//! (`tests::tokens_match_css`). The window reads the current [`Theme`] with [`theme`].
//!
//! Not in GPUI 0.3.0: the letter spacing of an uppercase label (`--label-spacing`, 0.08 em).
//! A label is uppercase with no extra spacing.

use std::time::Duration;

use fn8_types::config::Theme as ThemeSetting;
use gpui::{App, FontWeight, Global, Rgba, SharedString, WindowAppearance};

/// A gray with full alpha: R = G = B = `value`.
const fn gray(value: u8) -> Rgba {
    gray_alpha(value, 1.0)
}

/// A gray with an alpha from 0 to 1.
const fn gray_alpha(value: u8, alpha: f32) -> Rgba {
    let level = value as f32 / 255.0;
    Rgba {
        r: level,
        g: level,
        b: level,
        a: alpha,
    }
}

/// The colors of one theme. Each field is the custom property of `tokens.css` with the same
/// name (`surface_raised` is `--surface-raised`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    /// `--bg`: the window background.
    pub bg: Rgba,
    /// `--surface`: top bar, sidebar, cards, panels, status bar.
    pub surface: Rgba,
    /// `--surface-raised`: menus, snackbars, tooltips.
    pub surface_raised: Rgba,
    /// `--surface-hover`: a hovered card or row.
    pub surface_hover: Rgba,
    /// `--selected`: the selected row of a list.
    pub selected: Rgba,
    /// `--control`: a button, an input or a select at rest.
    pub control: Rgba,
    /// `--control-hover`.
    pub control_hover: Rgba,
    /// `--control-press`.
    pub control_press: Rgba,
    /// `--sunken`: a progress track, a slider track.
    pub sunken: Rgba,
    /// `--video-bg`: the letterbox around the video, in both themes.
    pub video_bg: Rgba,
    /// `--stroke`: dividers and card borders.
    pub stroke: Rgba,
    /// `--stroke-control`: the border that identifies a control.
    pub stroke_control: Rgba,
    /// `--text`.
    pub text: Rgba,
    /// `--text-secondary`.
    pub text_secondary: Rgba,
    /// `--text-tertiary`: captions, placeholders, key hints.
    pub text_tertiary: Rgba,
    /// `--text-disabled`: disabled controls only.
    pub text_disabled: Rgba,
    /// `--inv`: the only emphasis (primary action, active value, over the limit).
    pub inv: Rgba,
    /// `--inv-hover`.
    pub inv_hover: Rgba,
    /// `--inv-press`.
    pub inv_press: Rgba,
    /// `--on-inv`: text on `inv`.
    pub on_inv: Rgba,
    /// `--mid`: the fill of the warning mark.
    pub mid: Rgba,
    /// `--on-mid`: text on `mid`.
    pub on_mid: Rgba,
    /// `--focus`: the focus ring.
    pub focus: Rgba,
    /// `--scrim`: a label cell on a picture.
    pub scrim: Rgba,
    /// `--on-scrim`: text on the scrim.
    pub on_scrim: Rgba,
    /// `--handle`: a trim handle, the selection frame, the playhead.
    pub handle: Rgba,
    /// `--on-handle`: the grip mark on a handle.
    pub on_handle: Rgba,
    /// `--lane-dim`: the part of a sound lane that the export drops.
    pub lane_dim: Rgba,
    /// `--video-text`: text that the user puts on the video, in both themes.
    pub video_text: Rgba,
    /// `--video-text-edge`: the edge around that text.
    pub video_text_edge: Rgba,
}

impl Palette {
    /// The dark theme (`:root` of `tokens.css`), the default.
    pub const DARK: Palette = Palette {
        bg: gray(0x00),
        surface: gray(0x0d),
        surface_raised: gray(0x17),
        surface_hover: gray(0x1f),
        selected: gray(0x26),
        control: gray(0x00),
        control_hover: gray(0x1f),
        control_press: gray(0x2e),
        sunken: gray(0x1f),
        video_bg: gray(0x00),
        stroke: gray(0x33),
        stroke_control: gray(0x8c),
        text: gray(0xf2),
        text_secondary: gray(0xbd),
        text_tertiary: gray(0x9e),
        text_disabled: gray(0x61),
        inv: gray(0xff),
        inv_hover: gray(0xd9),
        inv_press: gray(0xbf),
        on_inv: gray(0x00),
        mid: gray(0x8c),
        on_mid: gray(0x00),
        focus: gray(0xff),
        scrim: gray_alpha(0x00, 0.78),
        on_scrim: gray(0xff),
        handle: gray(0xff),
        on_handle: gray(0x00),
        lane_dim: gray_alpha(0x00, 0.72),
        video_text: gray(0xff),
        video_text_edge: gray(0x00),
    };

    /// The light theme (`:root[data-theme="light"]`): the dark tokens with its overrides.
    pub const LIGHT: Palette = Palette {
        bg: gray(0xff),
        surface: gray(0xf5),
        surface_raised: gray(0xff),
        surface_hover: gray(0xeb),
        selected: gray(0xe0),
        control: gray(0xff),
        control_hover: gray(0xeb),
        control_press: gray(0xd9),
        sunken: gray(0xe0),
        video_bg: gray(0x00),
        stroke: gray(0xcc),
        stroke_control: gray(0x6b),
        text: gray(0x0a),
        text_secondary: gray(0x40),
        text_tertiary: gray(0x57),
        text_disabled: gray(0xa3),
        inv: gray(0x00),
        inv_hover: gray(0x26),
        inv_press: gray(0x40),
        on_inv: gray(0xff),
        mid: gray(0x6b),
        on_mid: gray(0xff),
        focus: gray(0x00),
        scrim: gray_alpha(0x00, 0.78),
        on_scrim: gray(0xff),
        handle: gray(0xff),
        on_handle: gray(0x00),
        lane_dim: gray_alpha(0xff, 0.72),
        video_text: gray(0xff),
        video_text_edge: gray(0x00),
    };

    /// Each color with the name of its custom property in `tokens.css`.
    pub fn tokens(&self) -> [(&'static str, Rgba); 30] {
        [
            ("bg", self.bg),
            ("surface", self.surface),
            ("surface-raised", self.surface_raised),
            ("surface-hover", self.surface_hover),
            ("selected", self.selected),
            ("control", self.control),
            ("control-hover", self.control_hover),
            ("control-press", self.control_press),
            ("sunken", self.sunken),
            ("video-bg", self.video_bg),
            ("stroke", self.stroke),
            ("stroke-control", self.stroke_control),
            ("text", self.text),
            ("text-secondary", self.text_secondary),
            ("text-tertiary", self.text_tertiary),
            ("text-disabled", self.text_disabled),
            ("inv", self.inv),
            ("inv-hover", self.inv_hover),
            ("inv-press", self.inv_press),
            ("on-inv", self.on_inv),
            ("mid", self.mid),
            ("on-mid", self.on_mid),
            ("focus", self.focus),
            ("scrim", self.scrim),
            ("on-scrim", self.on_scrim),
            ("handle", self.handle),
            ("on-handle", self.on_handle),
            ("lane-dim", self.lane_dim),
            ("video-text", self.video_text),
            ("video-text-edge", self.video_text_edge),
        ]
    }
}

/// One step of the type scale: weight, size and line height in px.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TypeStyle {
    /// 400 or 700.
    pub weight: FontWeight,
    /// The font size in px.
    pub size: f32,
    /// The line height in px.
    pub line: f32,
}

impl TypeStyle {
    const fn new(weight: f32, size: f32, line: f32) -> Self {
        Self {
            weight: FontWeight(weight),
            size,
            line,
        }
    }
}

/// The type scale of `tokens.css` (`--font-*`).
pub mod font {
    use super::TypeStyle;

    /// `--font-caption`: 400 12/16.
    pub const CAPTION: TypeStyle = TypeStyle::new(400.0, 12.0, 16.0);
    /// `--font-caption-strong`: 700 12/16.
    pub const CAPTION_STRONG: TypeStyle = TypeStyle::new(700.0, 12.0, 16.0);
    /// `--font-body`: 400 13/20.
    pub const BODY: TypeStyle = TypeStyle::new(400.0, 13.0, 20.0);
    /// `--font-body-strong`: 700 13/20.
    pub const BODY_STRONG: TypeStyle = TypeStyle::new(700.0, 13.0, 20.0);
    /// `--font-subtitle`: 700 16/24.
    pub const SUBTITLE: TypeStyle = TypeStyle::new(700.0, 16.0, 24.0);
    /// `--font-title`: 700 24/32.
    pub const TITLE: TypeStyle = TypeStyle::new(700.0, 24.0, 32.0);
    /// `--font-display`: 700 40/48, the predicted size figure.
    pub const DISPLAY: TypeStyle = TypeStyle::new(700.0, 40.0, 48.0);

    /// Each step with the name of its custom property.
    pub const ALL: [(&str, TypeStyle); 7] = [
        ("font-caption", CAPTION),
        ("font-caption-strong", CAPTION_STRONG),
        ("font-body", BODY),
        ("font-body-strong", BODY_STRONG),
        ("font-subtitle", SUBTITLE),
        ("font-title", TITLE),
        ("font-display", DISPLAY),
    ];
}

/// The sizes of `tokens.css` in px: lines, the 4 px grid and the sizes of the parts.
pub mod size {
    /// `--icon-size`.
    pub const ICON: f32 = 16.0;
    /// `--line`.
    pub const LINE: f32 = 1.0;
    /// `--line-strong`.
    pub const LINE_STRONG: f32 = 2.0;
    /// `--space-1`.
    pub const SPACE_1: f32 = 4.0;
    /// `--space-2`.
    pub const SPACE_2: f32 = 8.0;
    /// `--space-3`.
    pub const SPACE_3: f32 = 12.0;
    /// `--space-4`.
    pub const SPACE_4: f32 = 16.0;
    /// `--space-5`.
    pub const SPACE_5: f32 = 20.0;
    /// `--space-6`.
    pub const SPACE_6: f32 = 24.0;
    /// `--space-8`.
    pub const SPACE_8: f32 = 32.0;
    /// `--space-10`.
    pub const SPACE_10: f32 = 40.0;
    /// `--space-12`.
    pub const SPACE_12: f32 = 48.0;
    /// `--topbar-height`.
    pub const TOPBAR_HEIGHT: f32 = 40.0;
    /// `--toolbar-height`.
    pub const TOOLBAR_HEIGHT: f32 = 44.0;
    /// `--statusbar-height`.
    pub const STATUSBAR_HEIGHT: f32 = 28.0;
    /// `--control-height`.
    pub const CONTROL_HEIGHT: f32 = 28.0;
    /// `--control-height-large`.
    pub const CONTROL_HEIGHT_LARGE: f32 = 36.0;
    /// `--sidebar-width`: the game list of the library, the section list of Settings.
    pub const SIDEBAR_WIDTH: f32 = 208.0;
    /// `--card-min-width`.
    pub const CARD_MIN_WIDTH: f32 = 240.0;
    /// `--panel-width`: the export panel.
    pub const PANEL_WIDTH: f32 = 320.0;
    /// `--settings-max-width`.
    pub const SETTINGS_MAX_WIDTH: f32 = 640.0;
    /// `--firstrun-width`.
    pub const FIRSTRUN_WIDTH: f32 = 480.0;
    /// `--handle-width`.
    pub const HANDLE_WIDTH: f32 = 12.0;
    /// `--filmstrip-height`.
    pub const FILMSTRIP_HEIGHT: f32 = 56.0;
    /// `--ruler-height`.
    pub const RULER_HEIGHT: f32 = 20.0;
    /// `--scrollbar-size`.
    pub const SCROLLBAR: f32 = 10.0;
    /// `--hatch-step`: the distance between the lines of a hatch.
    pub const HATCH_STEP: f32 = 5.0;
    /// `--lane-head-width`.
    pub const LANE_HEAD_WIDTH: f32 = 176.0;
    /// `--lane-height`.
    pub const LANE_HEIGHT: f32 = 44.0;
    /// `--lane-text-height`.
    pub const LANE_TEXT_HEIGHT: f32 = 20.0;
    /// `--handle-label-room`.
    pub const HANDLE_LABEL_ROOM: f32 = 24.0;

    /// Each size with the name of its custom property.
    pub const ALL: [(&str, f32); 31] = [
        ("icon-size", ICON),
        ("line", LINE),
        ("line-strong", LINE_STRONG),
        ("space-1", SPACE_1),
        ("space-2", SPACE_2),
        ("space-3", SPACE_3),
        ("space-4", SPACE_4),
        ("space-5", SPACE_5),
        ("space-6", SPACE_6),
        ("space-8", SPACE_8),
        ("space-10", SPACE_10),
        ("space-12", SPACE_12),
        ("topbar-height", TOPBAR_HEIGHT),
        ("toolbar-height", TOOLBAR_HEIGHT),
        ("statusbar-height", STATUSBAR_HEIGHT),
        ("control-height", CONTROL_HEIGHT),
        ("control-height-large", CONTROL_HEIGHT_LARGE),
        ("sidebar-width", SIDEBAR_WIDTH),
        ("card-min-width", CARD_MIN_WIDTH),
        ("panel-width", PANEL_WIDTH),
        ("settings-max-width", SETTINGS_MAX_WIDTH),
        ("firstrun-width", FIRSTRUN_WIDTH),
        ("handle-width", HANDLE_WIDTH),
        ("filmstrip-height", FILMSTRIP_HEIGHT),
        ("ruler-height", RULER_HEIGHT),
        ("scrollbar-size", SCROLLBAR),
        ("hatch-step", HATCH_STEP),
        ("lane-head-width", LANE_HEAD_WIDTH),
        ("lane-height", LANE_HEIGHT),
        ("lane-text-height", LANE_TEXT_HEIGHT),
        ("handle-label-room", HANDLE_LABEL_ROOM),
    ];
}

/// The times of `tokens.css` (`--dur-*`, spec section 23, the Quick variant).
pub mod motion {
    use std::time::Duration;

    /// `--dur-instant`: hover, press, focus, selection.
    pub const INSTANT: Duration = Duration::from_millis(0);
    /// `--dur-fast`: progress, the tooltip reveal.
    pub const FAST: Duration = Duration::from_millis(100);
    /// `--dur-enter`: menus, popovers, snackbar in.
    pub const ENTER: Duration = Duration::from_millis(130);
    /// `--dur-exit`: menus, popovers, snackbar out.
    pub const EXIT: Duration = Duration::from_millis(100);
    /// `--dur-move`: the indicator of a segmented control or a switch.
    pub const MOVE: Duration = Duration::from_millis(150);
    /// `--dur-screen`: the change between Library and Editor.
    pub const SCREEN: Duration = Duration::from_millis(180);
    /// `--dur-confirm`: the "Copied" state of a Copy button, the frame of a new card.
    pub const CONFIRM: Duration = Duration::from_millis(2000);
    /// `--dur-snackbar`: the life of a snackbar.
    pub const SNACKBAR: Duration = Duration::from_millis(4000);
    /// `--dur-undo`: the life of a snackbar with Undo.
    pub const UNDO: Duration = Duration::from_millis(8000);
    /// `--dur-tray-flash`: the "saving" flash of the tray.
    pub const TRAY_FLASH: Duration = Duration::from_millis(1000);

    /// Each time with the name of its custom property.
    pub const ALL: [(&str, Duration); 10] = [
        ("dur-instant", INSTANT),
        ("dur-fast", FAST),
        ("dur-enter", ENTER),
        ("dur-exit", EXIT),
        ("dur-move", MOVE),
        ("dur-screen", SCREEN),
        ("dur-confirm", CONFIRM),
        ("dur-snackbar", SNACKBAR),
        ("dur-undo", UNDO),
        ("dur-tray-flash", TRAY_FLASH),
    ];
}

/// The first font of `--font-mono`, which comes with Windows Terminal (Windows 11).
pub const FONT_PRIMARY: &str = "Cascadia Mono";
/// The fallback of `--font-mono`, in each Windows version since Vista.
pub const FONT_FALLBACK: &str = "Consolas";

/// The font of the app from the names of the installed fonts: Cascadia Mono, else Consolas.
pub fn pick_font(installed: &[String]) -> SharedString {
    if installed.iter().any(|name| name == FONT_PRIMARY) {
        FONT_PRIMARY.into()
    } else {
        FONT_FALLBACK.into()
    }
}

/// The theme of the window: dark or light, its colors and its font. A global of the app.
#[derive(Clone, Debug)]
pub struct Theme {
    /// `true`: the dark theme.
    pub dark: bool,
    /// The colors of the theme.
    pub colors: Palette,
    /// The family of each text: [`FONT_PRIMARY`] or [`FONT_FALLBACK`].
    pub font: SharedString,
}

impl Global for Theme {}

impl Theme {
    /// The dark or the light theme with `font`.
    pub fn new(dark: bool, font: SharedString) -> Self {
        Self {
            dark,
            colors: if dark { Palette::DARK } else { Palette::LIGHT },
            font,
        }
    }

    /// Whether the setting `ui.theme` gives the dark theme, with `appearance` of Windows for
    /// `System`.
    pub fn is_dark(setting: ThemeSetting, appearance: WindowAppearance) -> bool {
        match setting {
            ThemeSetting::Dark => true,
            ThemeSetting::Light => false,
            ThemeSetting::System => matches!(
                appearance,
                WindowAppearance::Dark | WindowAppearance::VibrantDark
            ),
        }
    }

    /// Set the theme of the app: dark or light, with the font of the current theme (or the
    /// font that [`pick_font`] finds, the first time: a test or a picture; the app sets the font
    /// first with [`Theme::set_font`], from a list read on the background executor). Returns
    /// `true` when it changed.
    pub fn set(dark: bool, cx: &mut App) -> bool {
        if let Some(theme) = cx.try_global::<Theme>() {
            if theme.dark == dark {
                return false;
            }
            let font = theme.font.clone();
            cx.set_global(Theme::new(dark, font));
            return true;
        }
        let font = pick_font(&cx.text_system().all_font_names());
        cx.set_global(Theme::new(dark, font));
        true
    }

    /// Set the font of the theme (the dark theme until [`Theme::set`] runs).
    pub fn set_font(font: SharedString, cx: &mut App) {
        let dark = cx.try_global::<Theme>().is_none_or(|theme| theme.dark);
        cx.set_global(Theme::new(dark, font));
    }
}

/// The current theme. The dark theme with Consolas until [`Theme::set`] runs.
pub fn theme(cx: &App) -> &Theme {
    static DEFAULT: std::sync::LazyLock<Theme> =
        std::sync::LazyLock::new(|| Theme::new(true, FONT_FALLBACK.into()));
    cx.try_global::<Theme>().unwrap_or(&DEFAULT)
}

/// How long a snackbar stays: 8 s with Undo, else 4 s.
pub fn snackbar_life(undo: bool) -> Duration {
    if undo { motion::UNDO } else { motion::SNACKBAR }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    const TOKENS_CSS: &str = include_str!("../../../design/v2/tokens.css");

    /// The custom properties of one block of `tokens.css` (the text between `{` and `}`
    /// after `selector`).
    fn block(selector: &str) -> BTreeMap<String, String> {
        let start = TOKENS_CSS
            .find(&format!("{selector} {{"))
            .unwrap_or_else(|| panic!("tokens.css has no block {selector}"));
        let body = &TOKENS_CSS[start..];
        let body = &body[body.find('{').expect("a block") + 1..body.find('}').expect("an end")];
        let mut out = BTreeMap::new();
        // Each declaration ends with `;`. Comments sit between declarations.
        let mut text = String::new();
        let mut rest = body;
        while let Some(open) = rest.find("/*") {
            text.push_str(&rest[..open]);
            let close = rest[open..].find("*/").expect("a closed comment") + open + 2;
            rest = &rest[close..];
        }
        text.push_str(rest);
        for declaration in text.split(';') {
            let declaration = declaration.trim();
            if let Some(property) = declaration.strip_prefix("--") {
                let (name, value) = property.split_once(':').expect("name: value");
                out.insert(name.trim().to_owned(), value.trim().to_owned());
            }
        }
        out
    }

    /// `#rrggbb` or `rgba(r, g, b, a)`.
    fn color(value: &str) -> Option<Rgba> {
        if let Some(hex) = value.strip_prefix('#') {
            let channel = |at: usize| u8::from_str_radix(&hex[at..at + 2], 16).ok();
            let (r, g, b) = (channel(0)?, channel(2)?, channel(4)?);
            return Some(Rgba {
                r: f32::from(r) / 255.0,
                g: f32::from(g) / 255.0,
                b: f32::from(b) / 255.0,
                a: 1.0,
            });
        }
        let inner = value.strip_prefix("rgba(")?.strip_suffix(')')?;
        let parts: Vec<f32> = inner
            .split(',')
            .map(|part| part.trim().parse().expect("a number"))
            .collect();
        Some(Rgba {
            r: parts[0] / 255.0,
            g: parts[1] / 255.0,
            b: parts[2] / 255.0,
            a: parts[3],
        })
    }

    fn same(a: Rgba, b: Rgba) -> bool {
        (a.r - b.r).abs() < 1e-6
            && (a.g - b.g).abs() < 1e-6
            && (a.b - b.b).abs() < 1e-6
            && (a.a - b.a).abs() < 1e-6
    }

    /// Fails for each color of `css` that `palette` lacks or has with another value.
    fn check_colors(css: &BTreeMap<String, String>, palette: &Palette, theme: &str) {
        let rust: BTreeMap<_, _> = palette.tokens().into_iter().collect();
        let mut colors = 0;
        for (name, value) in css {
            let Some(expected) = color(value) else {
                continue;
            };
            colors += 1;
            let actual = rust
                .get(name.as_str())
                .unwrap_or_else(|| panic!("{theme}: --{name} of tokens.css is not in Palette"));
            assert!(
                same(*actual, expected),
                "{theme}: --{name} is {value} in tokens.css but {actual:?} in Rust"
            );
        }
        assert_eq!(
            colors,
            rust.len(),
            "{theme}: Palette has a color that tokens.css lacks"
        );
    }

    #[test]
    fn tokens_match_css() {
        let dark = block(":root");
        let mut light = dark.clone();
        light.extend(block(":root[data-theme=\"light\"]"));
        check_colors(&dark, &Palette::DARK, "dark");
        check_colors(&light, &Palette::LIGHT, "light");

        // The sizes: each `Npx` token, and only those.
        let px: BTreeMap<String, f32> = dark
            .iter()
            .filter_map(|(name, value)| {
                let number = value.strip_suffix("px")?;
                Some((name.clone(), number.parse().ok()?))
            })
            .collect();
        let rust: BTreeMap<String, f32> = size::ALL
            .iter()
            .map(|(n, v)| ((*n).to_owned(), *v))
            .collect();
        assert_eq!(
            px, rust,
            "the px tokens of tokens.css and theme::size differ"
        );

        // The type scale: `weight size/line var(--font-mono)`.
        for (name, style) in font::ALL {
            let value = dark
                .get(name)
                .unwrap_or_else(|| panic!("tokens.css has no --{name}"));
            let mut parts = value.split_whitespace();
            let weight: f32 = parts.next().expect("weight").parse().expect("a weight");
            let (size, line) = parts.next().expect("size/line").split_once('/').expect("/");
            let size: f32 = size.trim_end_matches("px").parse().expect("a size");
            let line: f32 = line.trim_end_matches("px").parse().expect("a line");
            assert_eq!(
                (weight, size, line),
                (style.weight.0, style.size, style.line),
                "--{name} differs"
            );
        }
        let fonts = dark
            .keys()
            .filter(|n| n.starts_with("font-") && *n != "font-mono");
        assert_eq!(
            fonts.count(),
            font::ALL.len(),
            "a --font-* token is not in theme::font"
        );
        assert_eq!(
            dark.get("font-mono").map(String::as_str),
            Some("\"Cascadia Mono\", Consolas, monospace"),
            "the font list changed"
        );

        // The times.
        for (name, duration) in motion::ALL {
            let value = dark
                .get(name)
                .unwrap_or_else(|| panic!("tokens.css has no --{name}"));
            let ms: u64 = value.trim_end_matches("ms").parse().expect("ms");
            assert_eq!(Duration::from_millis(ms), duration, "--{name} differs");
        }
        let durations = dark.keys().filter(|n| n.starts_with("dur-"));
        assert_eq!(
            durations.count(),
            motion::ALL.len(),
            "a --dur-* token is not in theme::motion"
        );
    }

    #[test]
    fn tokens_are_gray() {
        for palette in [Palette::DARK, Palette::LIGHT] {
            for (name, value) in palette.tokens() {
                assert!(
                    value.r == value.g && value.g == value.b,
                    "--{name} has a hue: {value:?}"
                );
            }
        }
    }

    #[test]
    fn font_prefers_cascadia() {
        let with = vec!["Arial".to_owned(), FONT_PRIMARY.to_owned()];
        assert_eq!(pick_font(&with).as_ref(), FONT_PRIMARY);
        assert_eq!(pick_font(&["Arial".to_owned()]).as_ref(), FONT_FALLBACK);
    }

    #[test]
    fn system_theme_follows_windows() {
        assert!(Theme::is_dark(ThemeSetting::System, WindowAppearance::Dark));
        assert!(!Theme::is_dark(
            ThemeSetting::System,
            WindowAppearance::Light
        ));
        assert!(Theme::is_dark(ThemeSetting::Dark, WindowAppearance::Light));
        assert!(!Theme::is_dark(ThemeSetting::Light, WindowAppearance::Dark));
    }
}
