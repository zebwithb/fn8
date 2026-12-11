//! The state of the detection (`Status.highlights`, `design/v2/spec.md` section 20.6): what
//! the highlights do for the game that records, and the detection that stopped.
//!
//! A pure state machine: the main loop gives it the settings, the game that records and the
//! facts of the picture (the tap, the window, the black bar test), and it gives the state,
//! the work of the detection thread ([`Work`]) and one log line for each change.

use std::time::{Duration, Instant};

use fn8_highlights::{detector_for, watch_state};
use fn8_types::config::HighlightsConfig;
use fn8_types::highlight::{DetectionState, HighlightsStatus, LostDetection, LostReason};

/// A change between `Watching` and `Lost` by the black bar test comes at most 1 time in this
/// time (WP-AC7, part 5.4). The shape test applies at once.
pub const BARS_HOLD: Duration = Duration::from_secs(10);

/// What the detection thread does, and whether the tap reads the parts of the picture of the
/// game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Work {
    /// No detection: the tap is off, and the thread waits for a command.
    Sleep,
    /// `Watching`: the tap reads the parts of the game at its interval (the kill feed of
    /// Valorant 2 times each second, the 2 parts of Overwatch 2 4 times each second), the
    /// detector finds the highlights, and the clip rule gives the plans of the automatic clips.
    Watch,
    /// `Lost` with the reason `black_bars`: the detector runs, so that the black bar test can
    /// end, but the thread drops each highlight and gives no plan.
    Bars,
    /// `Lost` with the reason `picture_shape` from the tap (the frames have a shape that the
    /// game has no place for): the tap stays on with no rectangle, so it makes no GPU read. The
    /// thread runs no detector; it only sees when the frames have a shape of the game again.
    Shape,
}

impl Work {
    /// True if the tap is on for this work.
    pub fn tap_on(self) -> bool {
        self != Work::Sleep
    }
}

/// Why the picture has the wrong shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    /// The frames are `width` x `height`, a shape with no place (the `NoRegion` sample of the
    /// tap).
    Frames(u32, u32),
    /// The buffer records a monitor, and the window of the game does not fill it.
    Window,
}

/// The state of the detection.
#[derive(Debug)]
pub struct Detection {
    config: HighlightsConfig,
    /// The game that the buffer records, as `Status.game`.
    game: Option<String>,
    /// The frames have a shape with no place: their size.
    frames: Option<(u32, u32)>,
    /// The buffer records a monitor, and the game window does not fill it.
    window: bool,
    /// The buffer records a monitor, the window of the game is gone and the game has no focus
    /// (the game closes): the monitor shows the desktop, not the game.
    gone: bool,
    /// The last result of the black bar test.
    bars: bool,
    /// The result of the black bar test that the state shows.
    bars_shown: bool,
    /// The time of the last change of `bars_shown`.
    bars_changed: Option<Instant>,
    state: DetectionState,
    reason: Option<Shape>,
    lost: Option<LostDetection>,
}

impl Detection {
    /// The state at a start of the recorder: no game, no lost detection.
    pub fn new(config: &HighlightsConfig) -> Detection {
        let state = watch_state(config, None);
        Detection {
            config: config.clone(),
            game: None,
            frames: None,
            window: false,
            gone: false,
            bars: false,
            bars_shown: false,
            bars_changed: None,
            state,
            reason: None,
            lost: None,
        }
    }

    /// `Status.highlights`.
    pub fn status(&self) -> HighlightsStatus {
        HighlightsStatus {
            state: self.state,
            lost: self.lost.clone(),
        }
    }

    /// The state now.
    pub fn state(&self) -> DetectionState {
        self.state
    }

    /// The game that the buffer records, for the highlights.
    pub fn game(&self) -> Option<&str> {
        self.game.as_deref()
    }

    /// The work of the detection thread for the state now. While the window of the game is
    /// gone ([`Detection::set_window_gone`]) the thread sleeps: the state does not change.
    pub fn work(&self) -> Work {
        if self.gone {
            return Work::Sleep;
        }
        match (self.state, self.reason) {
            (DetectionState::Watching, _) => Work::Watch,
            (DetectionState::Lost, None) => Work::Bars,
            (DetectionState::Lost, Some(Shape::Frames(..))) => Work::Shape,
            _ => Work::Sleep,
        }
    }

    /// The time at which a waiting result of the black bar test can change the state.
    pub fn deadline(&self) -> Option<Instant> {
        if self.bars == self.bars_shown {
            return None;
        }
        self.bars_changed.map(|at| at + BARS_HOLD)
    }

    /// New settings (a reload). Returns the log line of a change of the state.
    pub fn set_config(
        &mut self,
        config: &HighlightsConfig,
        now: Instant,
        now_ms: u64,
    ) -> Option<String> {
        self.config = config.clone();
        self.update(now, now_ms)
    }

    /// The game that the buffer records now (`None`: the desktop, or no buffer). A new
    /// buffer starts with no fact of the picture.
    pub fn set_game(&mut self, game: Option<&str>, now: Instant, now_ms: u64) -> Option<String> {
        self.game = game.map(str::to_owned);
        self.frames = None;
        self.window = false;
        self.gone = false;
        self.bars = false;
        self.bars_shown = false;
        self.bars_changed = None;
        self.update(now, now_ms)
    }

    /// The tap gave no rectangle for frames of `width` x `height` (`Some`), or a picture again
    /// (`None`).
    pub fn set_frames(
        &mut self,
        frames: Option<(u32, u32)>,
        now: Instant,
        now_ms: u64,
    ) -> Option<String> {
        self.frames = frames;
        self.update(now, now_ms)
    }

    /// Whether the window of the game fills the monitor that the buffer records (`true` for
    /// a window capture).
    pub fn set_window_fills(&mut self, fills: bool, now: Instant, now_ms: u64) -> Option<String> {
        self.window = !fills;
        self.update(now, now_ms)
    }

    /// The buffer records a monitor, and the window of the game is gone while the game has no
    /// focus (`true`): the game closes, and the monitor shows the desktop until the buffer
    /// stops. A page with text on the desktop can look like a notice of a game, so the tap
    /// and the detection thread stop, and the open groups give no clip. This is no lost
    /// detection: the state and `Status.highlights` do not change, and no info bar shows.
    /// Returns the log line of a change that stops or starts the work.
    pub fn set_window_gone(&mut self, gone: bool) -> Option<String> {
        if gone == self.gone {
            return None;
        }
        let before = self.work();
        self.gone = gone;
        let game = self.game.as_deref().unwrap_or("the game");
        match (before == self.work(), gone) {
            (true, _) => None,
            (false, true) => Some(format!(
                "Highlights: the window of {game} is gone, and fn8 records the monitor: fn8 reads no part of the picture, and the open highlights give no clip."
            )),
            (false, false) => Some(format!(
                "Highlights: {game} has the focus again: fn8 reads the picture again."
            )),
        }
    }

    /// The result of the black bar test changed.
    pub fn set_bars(&mut self, bars: bool, now: Instant, now_ms: u64) -> Option<String> {
        self.bars = bars;
        self.update(now, now_ms)
    }

    /// Applies a waiting result of the black bar test when its time has come.
    pub fn tick(&mut self, now: Instant, now_ms: u64) -> Option<String> {
        self.update(now, now_ms)
    }

    /// Computes the state again. Returns the log line of a change of the state or the reason.
    fn update(&mut self, now: Instant, now_ms: u64) -> Option<String> {
        if self.bars != self.bars_shown
            && self
                .bars_changed
                .is_none_or(|at| now.saturating_duration_since(at) >= BARS_HOLD)
        {
            self.bars_shown = self.bars;
            self.bars_changed = Some(now);
        }
        let base = watch_state(&self.config, self.game.as_deref());
        let (state, reason, lost_reason) = if base != DetectionState::Watching {
            (base, None, None)
        } else if let Some((width, height)) = self.frames {
            let shape = Shape::Frames(width, height);
            (
                DetectionState::Lost,
                Some(shape),
                Some(LostReason::PictureShape),
            )
        } else if self.window {
            (
                DetectionState::Lost,
                Some(Shape::Window),
                Some(LostReason::PictureShape),
            )
        } else if self.bars_shown {
            (DetectionState::Lost, None, Some(LostReason::BlackBars))
        } else {
            (DetectionState::Watching, None, None)
        };

        match (&mut self.lost, lost_reason, self.game.as_deref()) {
            (Some(lost), Some(reason), Some(game)) if lost.game == game => lost.reason = reason,
            (lost, Some(reason), Some(game)) => {
                *lost = Some(LostDetection {
                    game: game.to_owned(),
                    since_ms: now_ms,
                    reason,
                });
            }
            _ => {}
        }
        let clears = self.lost.as_ref().is_some_and(|lost| {
            !self.config.enabled
                || self.config.game_is_off(&lost.game)
                || (state == DetectionState::Watching && self.game.as_deref() == Some(&lost.game))
        });
        if clears {
            self.lost = None;
        }

        let changed = state != self.state || reason != self.reason;
        self.state = state;
        self.reason = reason;
        changed.then(|| self.line())
    }

    /// The log line of the state now.
    fn line(&self) -> String {
        let game = self.game.as_deref().unwrap_or("the game");
        match (self.state, self.reason) {
            (DetectionState::Off, _) => "Highlights: off.".to_owned(),
            (DetectionState::Idle, _) => match &self.game {
                Some(game) => format!(
                    "Highlights: on, no kind that the detector of {game} gives has its switch on."
                ),
                None => "Highlights: on, no game with a detector records.".to_owned(),
            },
            (DetectionState::Unsupported, _) => format!("Highlights: {game} has no detector."),
            (DetectionState::GameOff, _) => format!("Highlights: off for {game}."),
            (DetectionState::Watching, _) => format!("Highlights: watching {game}."),
            (DetectionState::Lost, Some(Shape::Frames(width, height))) => {
                let shapes = detector_for(game)
                    .map_or_else(|| "16:9".to_owned(), |detector| detector.shape_names());
                let aspect = f64::from(width) / f64::from(height.max(1));
                format!(
                    "Highlights: no detection in {game} (picture_shape): the frames are {width}x{height} ({aspect:.3}), not {shapes}. fn8 saves no highlight."
                )
            }
            (DetectionState::Lost, Some(Shape::Window)) => format!(
                "Highlights: no detection in {game} (picture_shape): fn8 records the monitor, and the game window does not fill it. fn8 saves no highlight."
            ),
            (DetectionState::Lost, None) => format!(
                "Highlights: no detection in {game} (black_bars): the picture has black bars at its sides. fn8 saves no highlight."
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GAME: &str = "VALORANT";

    fn on() -> HighlightsConfig {
        HighlightsConfig {
            enabled: true,
            ..HighlightsConfig::default()
        }
    }

    fn at(t0: Instant, s: u64) -> Instant {
        t0 + Duration::from_secs(s)
    }

    /// Each row of the table of spec 20.6 (the column `Settings > Highlights`, the state).
    #[test]
    fn each_row_of_the_table_of_section_20_6_gives_its_state() {
        let t0 = Instant::now();
        // `Save highlights` off.
        let mut d = Detection::new(&HighlightsConfig::default());
        d.set_game(Some(GAME), t0, 0);
        assert_eq!(d.state(), DetectionState::Off);
        assert_eq!(d.work(), Work::Sleep);
        // On, no game records.
        let mut d = Detection::new(&on());
        assert_eq!(d.state(), DetectionState::Idle);
        assert_eq!(d.work(), Work::Sleep);
        // On, a game with no detector records.
        d.set_game(Some("Elden Ring"), t0, 0);
        assert_eq!(d.state(), DetectionState::Unsupported);
        assert_eq!(d.work(), Work::Sleep);
        // On, fn8 watches the game.
        let line = d.set_game(Some(GAME), t0, 0);
        assert_eq!(d.state(), DetectionState::Watching);
        assert_eq!(d.work(), Work::Watch);
        assert_eq!(line.as_deref(), Some("Highlights: watching VALORANT."));
        // On, the detection stopped.
        d.set_frames(Some((2560, 1080)), t0, 5);
        assert_eq!(d.state(), DetectionState::Lost);
        assert_eq!(d.work(), Work::Shape);
        // On, the user turned the game off.
        let mut off = on();
        off.games_off = vec!["valorant".into()];
        d.set_config(&off, t0, 6);
        assert_eq!(d.state(), DetectionState::GameOff);
        assert_eq!(d.work(), Work::Sleep);
        // With each switch of a kind that the detector gives off: no work.
        let quiet = HighlightsConfig {
            kill: false,
            multi_kill: false,
            death: false,
            ..on()
        };
        d.set_config(&quiet, t0, 7);
        assert_eq!(d.state(), DetectionState::Idle);
        assert_eq!(d.work(), Work::Sleep);
    }

    /// The 2 reasons of `Lost`: the shape of the picture (from the tap or from the window) at
    /// once, and the black bars of the detector. The line of the shape names the shapes that
    /// the game reads.
    #[test]
    fn lost_has_the_reason_picture_shape_or_black_bars() {
        let t0 = Instant::now();
        let mut d = Detection::new(&on());
        d.set_game(Some(GAME), t0, 0);
        let line = d.set_frames(Some((2560, 1080)), t0, 1_000).unwrap();
        assert_eq!(
            line,
            "Highlights: no detection in VALORANT (picture_shape): the frames are 2560x1080 (2.370), not 16:9, 4:3 or 16:10. fn8 saves no highlight."
        );
        let status = d.status();
        assert_eq!(status.state, DetectionState::Lost);
        assert_eq!(
            status.lost,
            Some(LostDetection {
                game: GAME.into(),
                since_ms: 1_000,
                reason: LostReason::PictureShape,
            })
        );
        d.set_frames(None, t0, 2_000);
        assert_eq!(d.state(), DetectionState::Watching);

        let line = d.set_window_fills(false, t0, 3_000).unwrap();
        assert!(line.contains("window does not fill"), "{line}");
        assert_eq!(d.work(), Work::Sleep);
        assert_eq!(
            d.status().lost.map(|l| l.reason),
            Some(LostReason::PictureShape)
        );
        d.set_window_fills(true, t0, 4_000);
        assert_eq!(d.state(), DetectionState::Watching);

        let line = d.set_bars(true, at(t0, 1), 5_000).unwrap();
        assert!(
            line.contains("black_bars")
                && line.ends_with("black bars at its sides. fn8 saves no highlight."),
            "{line}"
        );
        assert_eq!(d.work(), Work::Bars);
        assert_eq!(
            d.status().lost.map(|l| l.reason),
            Some(LostReason::BlackBars)
        );
    }

    /// The window of the game is gone while fn8 records the monitor (the game closes, and the
    /// monitor shows the desktop): the work stops, the state stays, and this is no lost
    /// detection.
    #[test]
    fn a_window_that_is_gone_stops_the_work_and_is_no_lost_detection() {
        let t0 = Instant::now();
        let mut d = Detection::new(&on());
        d.set_game(Some(GAME), t0, 0);
        assert_eq!(
            (d.state(), d.work()),
            (DetectionState::Watching, Work::Watch)
        );
        let line = d.set_window_gone(true).unwrap();
        assert!(line.contains("is gone") && line.contains(GAME), "{line}");
        assert_eq!(
            (d.state(), d.work()),
            (DetectionState::Watching, Work::Sleep)
        );
        assert_eq!(d.status().lost, None);
        assert!(d.set_window_gone(true).is_none());
        // The game made its window again and has the focus: the work goes on.
        assert!(d.set_window_gone(false).unwrap().contains("again"));
        assert_eq!(d.work(), Work::Watch);
        // A new buffer starts with no fact of the window.
        d.set_window_gone(true);
        d.set_game(Some(GAME), t0, 1_000);
        assert_eq!(d.work(), Work::Watch);
        // With no work to stop, the fact gives no log line.
        d.set_window_fills(false, t0, 2_000);
        assert_eq!(d.work(), Work::Sleep);
        assert!(d.set_window_gone(true).is_none());
        assert!(d.set_window_gone(false).is_none());
    }

    /// A change between `Watching` and `Lost` by the black bar test comes at most 1 time in
    /// 10 s; the shape test applies at once.
    #[test]
    fn the_black_bar_test_changes_the_state_at_most_once_in_10_s() {
        let t0 = Instant::now();
        let mut d = Detection::new(&on());
        d.set_game(Some(GAME), t0, 0);
        d.set_bars(true, at(t0, 20), 0);
        assert_eq!(d.state(), DetectionState::Lost);
        // 3 s later the test passes again: the state waits until 10 s after the change.
        assert!(d.set_bars(false, at(t0, 23), 0).is_none());
        assert_eq!(d.state(), DetectionState::Lost);
        assert_eq!(d.deadline(), Some(at(t0, 30)));
        assert!(d.tick(at(t0, 29), 0).is_none());
        assert_eq!(d.state(), DetectionState::Lost);
        assert!(d.tick(at(t0, 30), 0).is_some());
        assert_eq!(d.state(), DetectionState::Watching);
        assert_eq!(d.deadline(), None);
        // A flicker inside the hold does not show.
        d.set_bars(true, at(t0, 31), 0);
        d.set_bars(false, at(t0, 32), 0);
        assert!(d.tick(at(t0, 41), 0).is_none());
        assert_eq!(d.state(), DetectionState::Watching);
        // The shape test applies at once, also inside the hold.
        d.set_bars(true, at(t0, 50), 0);
        d.set_bars(false, at(t0, 51), 0);
        d.set_frames(Some((1920, 1200)), at(t0, 52), 0);
        assert_eq!(d.state(), DetectionState::Lost);
        d.set_frames(None, at(t0, 53), 0);
        assert_eq!(d.state(), DetectionState::Lost, "the bars still show");
    }

    /// `lost` stays after the game closes, and goes away in 4 ways: the detection works again
    /// in that game, the user turns the game off, the user turns `Save highlights` off, a new
    /// start of the recorder.
    #[test]
    fn lost_stays_after_the_game_closes_and_goes_away_in_4_ways() {
        let t0 = Instant::now();
        let lost_then_closed = || {
            let mut d = Detection::new(&on());
            d.set_game(Some(GAME), t0, 0);
            d.set_frames(Some((1440, 1080)), t0, 7_000);
            d.set_game(None, t0, 8_000);
            assert_eq!(d.state(), DetectionState::Idle);
            assert_eq!(d.status().lost.unwrap().since_ms, 7_000);
            d
        };
        // Another game records: it stays.
        let mut d = lost_then_closed();
        d.set_game(Some("Elden Ring"), t0, 9_000);
        assert!(d.status().lost.is_some());

        // 1. The detection works again in that game.
        let mut d = lost_then_closed();
        d.set_game(Some(GAME), t0, 9_000);
        assert_eq!(d.state(), DetectionState::Watching);
        assert_eq!(d.status().lost, None);

        // 2. The user turns the game off.
        let mut d = lost_then_closed();
        let mut off = on();
        off.games_off = vec![GAME.into()];
        d.set_config(&off, t0, 9_000);
        assert_eq!(d.status().lost, None);

        // 3. The user turns `Save highlights` off.
        let mut d = lost_then_closed();
        d.set_config(&HighlightsConfig::default(), t0, 9_000);
        assert_eq!(d.status(), HighlightsStatus::default());

        // 4. A start of the recorder.
        assert_eq!(Detection::new(&on()).status().lost, None);
    }
}
