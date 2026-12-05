//! Design v2 in CPUI: the dark and light themes, the fonts, and the gray tokens.
//!
//! Each color has R = G = B (design v2 rule 1). Each radius is 0 (rule 2). All text uses
//! Cascadia Mono, then Consolas (rule 3). Motion is 0 (section 3.11).

use cpui::{Color, FontSet, FontSpec, Theme};

/// The gray tokens of `design/v2/tokens.css` for one theme, as 8-bit gray levels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tokens {
    /// `--bg`: the window background.
    pub bg: u8,
    /// `--surface`: top bar, sidebar, cards, status bar.
    pub surface: u8,
    /// `--surface-raised`: menus, tooltips.
    pub surface_raised: u8,
    /// `--surface-hover`: a hovered card or row.
    pub surface_hover: u8,
    /// `--selected`: the selected row of a list.
    pub selected: u8,
    /// `--control`: a button or input at rest.
    pub control: u8,
    /// `--control-hover`.
    pub control_hover: u8,
    /// `--control-press`.
    pub control_press: u8,
    /// `--sunken`: progress and slider tracks.
    pub sunken: u8,
    /// `--stroke`: dividers and card borders.
    pub stroke: u8,
    /// `--stroke-control`: borders that identify a control.
    pub stroke_control: u8,
    /// `--text`.
    pub text: u8,
    /// `--text-secondary`.
    pub text_secondary: u8,
    /// `--text-tertiary`: captions, placeholders, key hints.
    pub text_tertiary: u8,
    /// `--text-disabled`.
    pub text_disabled: u8,
    /// `--inv`: the inverse fill, the only emphasis.
    pub inv: u8,
    /// `--inv-hover`.
    pub inv_hover: u8,
    /// `--inv-press`.
    pub inv_press: u8,
    /// `--on-inv`: text on the inverse fill.
    pub on_inv: u8,
    /// `--mid`: the warning fill.
    pub mid: u8,
    /// `--on-mid`.
    pub on_mid: u8,
}

/// The black theme of `tokens.css` (`:root`).
pub const DARK: Tokens = Tokens {
    bg: 0x00,
    surface: 0x0d,
    surface_raised: 0x17,
    surface_hover: 0x1f,
    selected: 0x26,
    control: 0x00,
    control_hover: 0x1f,
    control_press: 0x2e,
    sunken: 0x1f,
    stroke: 0x33,
    stroke_control: 0x8c,
    text: 0xf2,
    text_secondary: 0xbd,
    text_tertiary: 0x9e,
    text_disabled: 0x61,
    inv: 0xff,
    inv_hover: 0xd9,
    inv_press: 0xbf,
    on_inv: 0x00,
    mid: 0x8c,
    on_mid: 0x00,
};

/// The white theme of `tokens.css` (`:root[data-theme="light"]`).
pub const LIGHT: Tokens = Tokens {
    bg: 0xff,
    surface: 0xf5,
    surface_raised: 0xff,
    surface_hover: 0xeb,
    selected: 0xe0,
    control: 0xff,
    control_hover: 0xeb,
    control_press: 0xd9,
    sunken: 0xe0,
    stroke: 0xcc,
    stroke_control: 0x6b,
    text: 0x0a,
    text_secondary: 0x40,
    text_tertiary: 0x57,
    text_disabled: 0xa3,
    inv: 0x00,
    inv_hover: 0x26,
    inv_press: 0x40,
    on_inv: 0xff,
    mid: 0x6b,
    on_mid: 0xff,
};

/// A gray color with the 8-bit level `level`.
pub fn gray(level: u8) -> Color {
    let v = u32::from(level);
    Color::hex((v << 16) | (v << 8) | v)
}

impl Tokens {
    /// The tokens of the dark or the light theme.
    pub fn of(dark: bool) -> Tokens {
        if dark { DARK } else { LIGHT }
    }

    /// The CPUI theme for these tokens. Each radius and the motion are 0.
    pub fn theme(&self) -> Theme {
        let g = |level: u8| gray(level);
        let mut theme = if self.bg == 0 {
            Theme::dark()
        } else {
            Theme::light()
        };
        theme.background = g(self.bg);
        theme.foreground = g(self.text);
        // CPUI fills text inputs and menus with `surface`; design v2 fills controls with
        // `--control`.
        theme.surface = g(self.control);
        theme.muted = g(self.sunken);
        theme.muted_foreground = g(self.text_tertiary);
        // CPUI frames text inputs with `border`; design v2 frames controls with
        // `--stroke-control`. fn8 draws its dividers (`--stroke`) itself.
        theme.border = g(self.stroke_control);
        theme.border_strong = g(self.stroke_control);
        theme.accent = g(self.inv);
        theme.accent_hover = g(self.inv_hover);
        theme.accent_active = g(self.inv_press);
        theme.accent_foreground = g(self.on_inv);
        theme.secondary = g(self.control_hover);
        theme.secondary_foreground = g(self.text);
        // Design v2 has no hue: an error is the inverse fill, a warning the mid gray.
        theme.danger = g(self.inv);
        theme.danger_hover = g(self.inv_hover);
        theme.danger_active = g(self.inv_press);
        theme.danger_foreground = g(self.on_inv);
        theme.success = g(self.inv);
        theme.success_foreground = g(self.on_inv);
        theme.warning = g(self.mid);
        theme.warning_foreground = g(self.on_mid);
        theme.ring = g(self.text);
        theme.shadow = g(0).alpha(0.0);
        theme.scrim = g(0).alpha(0.78);
        theme.tooltip = g(self.surface_raised);
        theme.tooltip_foreground = g(self.text);
        theme.selection = g(self.text_tertiary).alpha(0.45);
        theme.font_size = 13.0;
        theme.font_size_sm = 12.0;
        theme.font_size_heading = 16.0;
        theme.font_size_title = 24.0;
        theme.control_height_sm = 24.0;
        theme.control_height = 28.0;
        theme.control_height_lg = 36.0;
        theme.row_height = 28.0;
        theme.spacing = 8.0;
        theme.motion = 0.0;
        theme.with_radius(0.0)
    }
}

/// The fonts of design v2: Cascadia Mono, then Consolas, for all text. Both ship with
/// Windows 11; fn8 bundles no font file.
pub fn fonts() -> FontSet {
    let stack = || {
        vec![
            FontSpec::Name("Cascadia Mono".into()),
            FontSpec::Name("Consolas".into()),
        ]
    };
    let mut set = FontSet::default();
    set.ui = stack();
    set.mono = stack();
    set
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_gray(c: Color) -> bool {
        (c.r - c.g).abs() < 1e-6 && (c.g - c.b).abs() < 1e-6
    }

    #[test]
    fn both_themes_are_gray_square_and_still() {
        for dark in [true, false] {
            let t = Tokens::of(dark).theme();
            for c in [
                t.background,
                t.foreground,
                t.surface,
                t.muted,
                t.muted_foreground,
                t.border,
                t.border_strong,
                t.accent,
                t.accent_hover,
                t.accent_active,
                t.accent_foreground,
                t.secondary,
                t.secondary_foreground,
                t.danger,
                t.danger_foreground,
                t.success,
                t.warning,
                t.ring,
                t.scrim,
                t.tooltip,
                t.tooltip_foreground,
                t.selection,
            ] {
                assert!(is_gray(c), "{c:?} is not gray (dark = {dark})");
            }
            assert_eq!((t.radius_sm, t.radius, t.radius_lg), (0.0, 0.0, 0.0));
            assert_eq!(t.motion, 0.0);
            assert_eq!(t.is_dark(), dark);
        }
        assert_eq!(DARK.theme().accent, gray(0xff));
        assert_eq!(LIGHT.theme().accent, gray(0x00));
    }
}
