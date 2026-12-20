//! The symbols of design v2 (`design/v2/build.py`, `ICONS`; the same paths as
//! `ui/src/lib/icons.ts`). Each one is a path on a 16 x 16 grid with straight lines only,
//! filled with the even-odd rule. A symbol takes the text color.
//!
//! The window draws a symbol with `gpui::svg()` from the asset `icons/<name>.svg`, which
//! [`Assets`] makes from the path.

use std::borrow::Cow;

use gpui::{AssetSource, SharedString};

/// One symbol of the design.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[allow(missing_docs)]
pub enum IconName {
    Check,
    Cross,
    Bang,
    Info,
    More,
    Minus,
    Star,
    StarOff,
    Play,
    Pause,
    Back,
    Down,
    Plus,
    Bin,
    Volume,
    Muted,
    Mute,
    Edit,
    StateOff,
    StateAuto,
    StateBuffering,
    StateSaving,
    StateError,
    Highlight,
    HighlightOff,
    Fold,
    Unfold,
    Voice,
    Subs,
    SubsOff,
}

/// The symbol of a state of the recorder or of a mark, as the screen rules of `fn8-view`
/// name it.
impl From<fn8_view::icon::Icon> for IconName {
    fn from(icon: fn8_view::icon::Icon) -> Self {
        use fn8_view::icon::Icon;
        match icon {
            Icon::StateOff => Self::StateOff,
            Icon::StateAuto => Self::StateAuto,
            Icon::StateBuffering => Self::StateBuffering,
            Icon::StateSaving => Self::StateSaving,
            Icon::StateError => Self::StateError,
            Icon::Bang => Self::Bang,
            Icon::Info => Self::Info,
        }
    }
}

impl IconName {
    /// Each symbol, in the order of `icons.ts`.
    pub const ALL: [IconName; 30] = [
        IconName::Check,
        IconName::Cross,
        IconName::Bang,
        IconName::Info,
        IconName::More,
        IconName::Minus,
        IconName::Star,
        IconName::StarOff,
        IconName::Play,
        IconName::Pause,
        IconName::Back,
        IconName::Down,
        IconName::Plus,
        IconName::Bin,
        IconName::Volume,
        IconName::Muted,
        IconName::Mute,
        IconName::Edit,
        IconName::StateOff,
        IconName::StateAuto,
        IconName::StateBuffering,
        IconName::StateSaving,
        IconName::StateError,
        IconName::Highlight,
        IconName::HighlightOff,
        IconName::Fold,
        IconName::Unfold,
        IconName::Voice,
        IconName::Subs,
        IconName::SubsOff,
    ];

    /// The name of the symbol in `icons.ts` (`state-off`).
    pub const fn name(self) -> &'static str {
        match self {
            IconName::Check => "check",
            IconName::Cross => "cross",
            IconName::Bang => "bang",
            IconName::Info => "info",
            IconName::More => "more",
            IconName::Minus => "minus",
            IconName::Star => "star",
            IconName::StarOff => "star-off",
            IconName::Play => "play",
            IconName::Pause => "pause",
            IconName::Back => "back",
            IconName::Down => "down",
            IconName::Plus => "plus",
            IconName::Bin => "bin",
            IconName::Volume => "volume",
            IconName::Muted => "muted",
            IconName::Mute => "mute",
            IconName::Edit => "edit",
            IconName::StateOff => "state-off",
            IconName::StateAuto => "state-auto",
            IconName::StateBuffering => "state-buffering",
            IconName::StateSaving => "state-saving",
            IconName::StateError => "state-error",
            IconName::Highlight => "highlight",
            IconName::HighlightOff => "highlight-off",
            IconName::Fold => "fold",
            IconName::Unfold => "unfold",
            IconName::Voice => "voice",
            IconName::Subs => "subs",
            IconName::SubsOff => "subs-off",
        }
    }

    /// The path data (`M`, `L`, `H`, `V`, `Z`) on the 16 x 16 grid.
    pub fn path(self) -> Cow<'static, str> {
        Cow::Borrowed(match self {
            IconName::Check => "M1.5 8.5 L3.5 6.5 L6.5 9.5 L12.5 3.5 L14.5 5.5 L6.5 13.5 Z",
            IconName::Cross => {
                "M3.4 2 L8 6.6 L12.6 2 L14 3.4 L9.4 8 L14 12.6 L12.6 14 L8 9.4 L3.4 14 L2 12.6 L6.6 8 L2 3.4 Z"
            }
            IconName::Bang => "M7 2 H9 V10 H7 Z M7 12 H9 V14 H7 Z",
            IconName::Info => "M7 2 H9 V4 H7 Z M7 6 H9 V14 H7 Z",
            IconName::More => {
                "M2 6.5 H5 V9.5 H2 Z M6.5 6.5 H9.5 V9.5 H6.5 Z M11 6.5 H14 V9.5 H11 Z"
            }
            IconName::Minus => "M3 7 H13 V9 H3 Z",
            IconName::Star => return Cow::Owned(star(1.0)),
            IconName::StarOff => return Cow::Owned(format!("{} {}", star(1.0), star(0.58))),
            IconName::Play => "M4 2 L13 8 L4 14 Z",
            IconName::Pause => "M3 2 H7 V14 H3 Z M9 2 H13 V14 H9 Z",
            IconName::Back => "M7 3 L2 8 L7 13 L8.4 11.6 L5.8 9 H14 V7 H5.8 L8.4 4.4 Z",
            IconName::Down => "M3 6 H13 L8 11 Z",
            IconName::Plus => "M7 2 H9 V7 H14 V9 H9 V14 H7 V9 H2 V7 H7 Z",
            IconName::Bin => {
                "M2 3 H6 V1.5 H10 V3 H14 V5 H2 Z M3 6 H13 V14.5 H3 Z M5.5 8 V12.5 H7 V8 Z M9 8 V12.5 H10.5 V8 Z"
            }
            IconName::Volume => {
                "M1.5 6 H4.5 L8.5 2 V14 L4.5 10 H1.5 Z M10.5 5 H12 V11 H10.5 Z M13.5 3 H15 V13 H13.5 Z"
            }
            IconName::Muted => {
                "M1.5 6 H4.5 L8.5 2 V14 L4.5 10 H1.5 Z M10 5.4 L11.1 4.3 L12.8 6 L14.5 4.3 L15.6 5.4 L13.9 7.1 L15.6 8.8 L14.5 9.9 L12.8 8.2 L11.1 9.9 L10 8.8 L11.7 7.1 Z"
            }
            IconName::Mute => {
                "M1.5 6 H4.5 L8.5 2 V14 L4.5 10 H1.5 Z M10.25 6.5 L11.25 5.5 L12.75 7 L14.25 5.5 L15.25 6.5 L13.75 8 L15.25 9.5 L14.25 10.5 L12.75 9 L11.25 10.5 L10.25 9.5 L11.75 8 Z"
            }
            IconName::Edit => {
                "M11.5 1.5 L14.5 4.5 L13 6 L10 3 Z M9 4 L12 7 L5.5 13.5 L1.5 14.5 L2.5 10.5 Z"
            }
            IconName::StateOff => "M1 1 H15 V15 H1 Z M3 3 V13 H13 V3 Z",
            IconName::StateAuto => {
                "M1 1 H6 V3 H3 V6 H1 Z M10 1 H15 V6 H13 V3 H10 Z M13 10 H15 V15 H10 V13 H13 Z M1 10 H3 V13 H6 V15 H1 Z"
            }
            IconName::StateBuffering => "M1 1 H15 V15 H1 Z M3 3 V13 H13 V3 Z M5 5 H11 V11 H5 Z",
            IconName::StateSaving => "M1 1 H15 V15 H1 Z M7 4 V8 H4 L8 12 L12 8 H9 V4 Z",
            IconName::StateError => {
                "M8 1 L15.5 14.5 H0.5 Z M7 6 V10 H9 V6 Z M7 11.5 V13.5 H9 V11.5 Z"
            }
            IconName::Highlight => "M8 1.5 L14.5 8 L8 14.5 L1.5 8 Z",
            IconName::HighlightOff => {
                "M8 1.5 L14.5 8 L8 14.5 L1.5 8 Z M8 4.5 L4.5 8 L8 11.5 L11.5 8 Z"
            }
            IconName::Fold => "M5 3 L11 8 L5 13 Z",
            IconName::Unfold => "M3 5 H13 L8 11 Z",
            IconName::Voice => {
                "M1 6 H3 V10 H1 Z M5 2.5 H7 V13.5 H5 Z M9 5 H11 V11 H9 Z M13 7 H15 V9 H13 Z"
            }
            IconName::Subs => "M1 2 H15 V14 H1 Z M3 4 V12 H13 V4 Z M5 8.5 H11 V10.5 H5 Z",
            IconName::SubsOff => {
                "M1 2 H15 V14 H1 Z M3 4 V12 H13 V4 Z M4.5 10.5 L10.5 4.5 L11.5 5.5 L5.5 11.5 Z"
            }
        })
    }

    /// The asset path of the symbol for `gpui::svg()`.
    pub fn asset(self) -> SharedString {
        format!("{ICON_DIR}{}.svg", self.name()).into()
    }

    /// The SVG document of the symbol.
    pub fn svg(self) -> String {
        format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 16 16\"><path fill-rule=\"evenodd\" d=\"{}\"/></svg>",
            self.path()
        )
    }
}

/// The asset folder of the symbols.
const ICON_DIR: &str = "icons/";

/// The 5-point star of `icons.ts` (`star(scale)`), 2 decimals for each coordinate.
fn star(scale: f64) -> String {
    let points: Vec<String> = (0..10)
        .map(|index| {
            let radius = if index % 2 == 0 { 7.2 } else { 3.0 } * scale;
            let angle = std::f64::consts::PI * (f64::from(index) / 5.0 - 0.5);
            format!(
                "{:.2} {:.2}",
                8.0 + radius * angle.cos(),
                8.6 + radius * angle.sin()
            )
        })
        .collect();
    format!("M{} Z", points.join(" L"))
}

/// The assets of the app: the symbols as SVG documents (`icons/<name>.svg`). The app has no
/// other asset.
#[derive(Clone, Copy, Debug, Default)]
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        let Some(name) = path
            .strip_prefix(ICON_DIR)
            .and_then(|file| file.strip_suffix(".svg"))
        else {
            return Ok(None);
        };
        Ok(IconName::ALL
            .into_iter()
            .find(|icon| icon.name() == name)
            .map(|icon| Cow::Owned(icon.svg().into_bytes())))
    }

    fn list(&self, path: &str) -> gpui::Result<Vec<SharedString>> {
        if path.trim_end_matches('/') != ICON_DIR.trim_end_matches('/') {
            return Ok(Vec::new());
        }
        Ok(IconName::ALL.into_iter().map(IconName::asset).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ICONS_TS: &str = include_str!("../../../ui/src/lib/icons.ts");

    /// Each fixed path of `icons.ts` is the path of the same name here.
    #[test]
    fn paths_match_icons_ts() {
        let mut found = 0;
        for line in ICONS_TS.lines() {
            let line = line.trim();
            let Some((key, value)) = line.split_once(": \"") else {
                continue;
            };
            let name = key.trim_matches('"');
            let path = value.trim_end_matches("\",");
            let icon = IconName::ALL
                .into_iter()
                .find(|icon| icon.name() == name)
                .unwrap_or_else(|| panic!("icons.ts has {name}, IconName lacks it"));
            assert_eq!(icon.path(), path, "the path of {name} differs");
            found += 1;
        }
        // star and star-off are computed, not literal.
        assert_eq!(found, IconName::ALL.len() - 2);
    }

    #[test]
    fn star_matches_the_first_point_of_icons_ts() {
        // index 0: radius 7.2, angle -pi/2: (8, 1.4).
        assert!(star(1.0).starts_with("M8.00 1.40 L"));
    }

    #[test]
    fn assets_serve_each_symbol() {
        for icon in IconName::ALL {
            let svg = Assets.load(&icon.asset()).expect("load").expect("an svg");
            assert!(svg.starts_with(b"<svg"));
        }
        assert!(Assets.load("icons/none.svg").expect("load").is_none());
    }
}
