//! Motion timings, easing curves and rules (`design/v2/spec.md` section 23, `ui/src/lib/motion.ts`).
//!
//! Pure timing and easing math with no DOM or animation framework.

/// The 5 animated motion tokens of `design/v2/spec.md` section 23.1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MotionToken {
    /// Progress `scaleX`, fold chevron turn, `Copied` check wipe, tooltip reveal (`100 ms`).
    Fast,
    /// Menus, popovers, snackbar in, new clip card and queue row reveal (`130 ms`).
    Enter,
    /// Menus, popovers, snackbar out, cleared queue rows out (`100 ms`).
    Exit,
    /// Segmented/switch indicator glide, list FLIP, timeline lane fold, workspace swap (`150 ms`).
    Move,
    /// Library to Editor shared-element transition and back (`180 ms`).
    Screen,
}

/// The 4 motion variants of `design/v2/spec.md` section 23.1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MotionVariant {
    /// Motion off or Windows reduced motion: every animated duration is 0 ms.
    Off,
    /// Crisp linear timings (`60` to `110 ms`).
    Snap,
    /// Recommended default (`100` to `180 ms`).
    Quick,
    /// Softer timings (`140` to `240 ms`).
    Calm,
}

/// Hover, press, focus, selection, drag, initial load and scroll stay instant (`0 ms`).
pub const DUR_INSTANT_MS: u32 = 0;
/// State lifetime for `Copied` and the 2 px frame of a new card (`2000 ms`, not an animation).
pub const DUR_CONFIRM_MS: u32 = 2_000;
/// State lifetime of a snackbar (`4000 ms`, unchanged under reduced motion).
pub const DUR_SNACKBAR_MS: u32 = 4_000;
/// State lifetime of a snackbar with `Undo` (`8000 ms`, unchanged under reduced motion).
pub const DUR_UNDO_MS: u32 = 8_000;
/// State lifetime of the tray `saving` flash (`1000 ms`, unchanged under reduced motion).
pub const DUR_TRAY_FLASH_MS: u32 = 1_000;

/// Quick variant duration in milliseconds for `token` (spec section 23.1).
pub const fn quick_duration_ms(token: MotionToken) -> u32 {
    variant_duration_ms(MotionVariant::Quick, token)
}

/// Duration in milliseconds of `token` for `variant` (spec section 23.1).
pub const fn variant_duration_ms(variant: MotionVariant, token: MotionToken) -> u32 {
    match (variant, token) {
        (MotionVariant::Off, _) => 0,
        (MotionVariant::Snap, MotionToken::Fast) => 60,
        (MotionVariant::Snap, MotionToken::Enter) => 80,
        (MotionVariant::Snap, MotionToken::Exit) => 60,
        (MotionVariant::Snap, MotionToken::Move) => 90,
        (MotionVariant::Snap, MotionToken::Screen) => 110,
        (MotionVariant::Quick, MotionToken::Fast) => 100,
        (MotionVariant::Quick, MotionToken::Enter) => 130,
        (MotionVariant::Quick, MotionToken::Exit) => 100,
        (MotionVariant::Quick, MotionToken::Move) => 150,
        (MotionVariant::Quick, MotionToken::Screen) => 180,
        (MotionVariant::Calm, MotionToken::Fast) => 140,
        (MotionVariant::Calm, MotionToken::Enter) => 180,
        (MotionVariant::Calm, MotionToken::Exit) => 130,
        (MotionVariant::Calm, MotionToken::Move) => 200,
        (MotionVariant::Calm, MotionToken::Screen) => 240,
    }
}

/// True when `ui.motion` is on and Windows reduced motion is off.
pub const fn is_motion_enabled(ui_motion: bool, reduced_motion: bool) -> bool {
    ui_motion && !reduced_motion
}

/// Active duration of `token` in milliseconds (`0` when motion is off or reduced).
pub const fn motion_duration_ms(token: MotionToken, ui_motion: bool, reduced_motion: bool) -> u32 {
    if is_motion_enabled(ui_motion, reduced_motion) {
        quick_duration_ms(token)
    } else {
        0
    }
}

/// Parse a CSS time value (`"130ms"`, `"0.15s"`, `"0"`) into milliseconds.
pub fn parse_css_ms(raw: &str) -> Option<f64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed == "0" {
        return Some(0.0);
    }
    let lower = trimmed.to_ascii_lowercase();
    if let Some(num) = lower.strip_suffix("ms") {
        return parse_non_negative_decimal(num);
    }
    if let Some(num) = lower.strip_suffix('s') {
        return parse_non_negative_decimal(num).map(|s| s * 1000.0);
    }
    None
}

/// Parse an unsigned decimal number matching `^\d+(?:\.\d+)?$`.
fn parse_non_negative_decimal(text: &str) -> Option<f64> {
    let mut parts = text.split('.');
    let whole = parts.next()?;
    if whole.is_empty() || !whole.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if let Some(frac) = parts.next()
        && (frac.is_empty() || !frac.bytes().all(|b| b.is_ascii_digit()) || parts.next().is_some())
    {
        return None;
    }
    text.parse::<f64>().ok()
}

/// A cubic Bézier easing curve `cubic-bezier(x1, y1, x2, y2)` with zero overshoot when `y1` and
/// `y2` lie in `[0, 1]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CubicBezier {
    /// First control point X.
    pub x1: f64,
    /// First control point Y.
    pub y1: f64,
    /// Second control point X.
    pub x2: f64,
    /// Second control point Y.
    pub y2: f64,
}

impl CubicBezier {
    /// Construct a cubic Bézier curve from its two control points.
    pub const fn new(x1: f64, y1: f64, x2: f64, y2: f64) -> Self {
        Self { x1, y1, x2, y2 }
    }

    fn sample_x(&self, u: f64) -> f64 {
        ((1.0 - 3.0 * self.x2 + 3.0 * self.x1) * u + (3.0 * self.x2 - 6.0 * self.x1)) * u * u
            + 3.0 * self.x1 * u
    }

    fn sample_y(&self, u: f64) -> f64 {
        ((1.0 - 3.0 * self.y2 + 3.0 * self.y1) * u + (3.0 * self.y2 - 6.0 * self.y1)) * u * u
            + 3.0 * self.y1 * u
    }

    fn slope_x(&self, u: f64) -> f64 {
        (3.0 * (1.0 - 3.0 * self.x2 + 3.0 * self.x1) * u + 2.0 * (3.0 * self.x2 - 6.0 * self.x1))
            * u
            + 3.0 * self.x1
    }

    /// Solve the curve for progress `x` in `[0, 1]`.
    pub fn sample(&self, x: f64) -> f64 {
        if x <= 0.0 {
            return 0.0;
        }
        if x >= 1.0 {
            return 1.0;
        }
        let mut u = x;
        for _ in 0..6 {
            let err = self.sample_x(u) - x;
            if err.abs() < 1e-6 {
                break;
            }
            let d = self.slope_x(u);
            if d.abs() < 1e-6 {
                break;
            }
            u -= err / d;
        }
        if !(0.0..=1.0).contains(&u) || (self.sample_x(u) - x).abs() > 1e-4 {
            let mut lo = 0.0;
            let mut hi = 1.0;
            u = x;
            for _ in 0..12 {
                let cur = self.sample_x(u);
                if cur < x {
                    lo = u;
                } else {
                    hi = u;
                }
                u = (lo + hi) * 0.5;
            }
        }
        self.sample_y(u)
    }
}

/// Sharp deceleration, zero overshoot: `--ease-out` (`cubic-bezier(0.2, 0, 0, 1)`).
pub const EASE_OUT: CubicBezier = CubicBezier::new(0.2, 0.0, 0.0, 1.0);

/// Sharp exit: `--ease-in` (`cubic-bezier(0.4, 0, 1, 1)`).
pub const EASE_IN: CubicBezier = CubicBezier::new(0.4, 0.0, 1.0, 1.0);

/// Calm variant `--ease-out` (`cubic-bezier(0.16, 1, 0.3, 1)`).
pub const EASE_OUT_CALM: CubicBezier = CubicBezier::new(0.16, 1.0, 0.3, 1.0);

/// Sample [`EASE_OUT`] at progress `t` in `[0, 1]`.
pub fn ease_out(t: f64) -> f64 {
    EASE_OUT.sample(t)
}

/// Sample [`EASE_IN`] at progress `t` in `[0, 1]`.
pub fn ease_in(t: f64) -> f64 {
    EASE_IN.sample(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_variant_durations_match_spec_section_23_1() {
        assert_eq!(quick_duration_ms(MotionToken::Fast), 100);
        assert_eq!(quick_duration_ms(MotionToken::Enter), 130);
        assert_eq!(quick_duration_ms(MotionToken::Exit), 100);
        assert_eq!(quick_duration_ms(MotionToken::Move), 150);
        assert_eq!(quick_duration_ms(MotionToken::Screen), 180);
    }

    #[test]
    fn parse_css_ms_parses_ms_s_and_0() {
        assert_eq!(parse_css_ms("0ms"), Some(0.0));
        assert_eq!(parse_css_ms("0s"), Some(0.0));
        assert_eq!(parse_css_ms("0"), Some(0.0));
        assert_eq!(parse_css_ms("130ms"), Some(130.0));
        assert_eq!(parse_css_ms("0.18s"), Some(180.0));
        assert_eq!(parse_css_ms(" 100ms "), Some(100.0));
        assert_eq!(parse_css_ms(""), None);
    }

    #[test]
    fn ease_out_and_ease_in_stay_monotonic_inside_unit_interval_with_zero_overshoot() {
        for curve in [EASE_OUT, EASE_IN, CubicBezier::new(0.2, 0.0, 0.0, 1.0)] {
            assert_eq!(curve.sample(0.0), 0.0);
            assert_eq!(curve.sample(1.0), 1.0);
            let mut prev = 0.0;
            for i in 1..=100 {
                let y = curve.sample(f64::from(i) / 100.0);
                assert!(y >= prev - 1e-6, "non-monotonic at {i}: {y} < {prev}");
                assert!((0.0..=1.0).contains(&y), "overshoot at {i}: {y}");
                prev = y;
            }
        }
        assert!(ease_out(0.5) > 0.75);
        assert!(ease_in(0.5) < 0.35);
    }

    #[test]
    fn motion_off_or_reduced_forces_zero_duration_while_lifetimes_stay() {
        assert!(is_motion_enabled(true, false));
        assert!(!is_motion_enabled(false, false));
        assert!(!is_motion_enabled(true, true));
        assert!(!is_motion_enabled(false, true));

        for token in [
            MotionToken::Fast,
            MotionToken::Enter,
            MotionToken::Exit,
            MotionToken::Move,
            MotionToken::Screen,
        ] {
            assert_eq!(
                motion_duration_ms(token, true, false),
                quick_duration_ms(token)
            );
            assert_eq!(motion_duration_ms(token, false, false), 0);
            assert_eq!(motion_duration_ms(token, true, true), 0);
            assert_eq!(variant_duration_ms(MotionVariant::Off, token), 0);
        }
        assert_eq!(
            (
                DUR_INSTANT_MS,
                DUR_CONFIRM_MS,
                DUR_SNACKBAR_MS,
                DUR_UNDO_MS,
                DUR_TRAY_FLASH_MS,
            ),
            (0, 2_000, 4_000, 8_000, 1_000)
        );
    }
}
