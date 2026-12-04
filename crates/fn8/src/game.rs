//! Game detection rules: turns the events of `fn8_input::GameWatcher` and the games settings
//! into buffer commands. Pure logic: no Windows calls, so tests feed it fake events.

use fn8_input::should_arm;
use fn8_types::config::GamesConfig;
use fn8_types::events::{ForegroundWindow, GameEvent};

use crate::settings::game_name;

/// A game that the buffer records.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArmedGame {
    /// The game process.
    pub pid: u32,
    /// The game window (`HWND` value) that had focus when the game armed.
    pub hwnd: isize,
    /// Executable file name, for example `Overwatch.exe`.
    pub exe: String,
}

impl ArmedGame {
    /// The name for the clip folder, the clip file and the tray: `Overwatch.exe` gives
    /// `Overwatch`.
    pub fn name(&self) -> String {
        game_name(&self.exe)
    }

    fn from_window(window: &ForegroundWindow) -> ArmedGame {
        ArmedGame {
            pid: window.pid,
            hwnd: window.hwnd,
            exe: window.exe.clone(),
        }
    }
}

/// What the recorder must do after an event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GameCommand {
    /// No game was armed: start the buffer for this game.
    Arm(ArmedGame),
    /// Another game got focus while one was armed: stop the buffer and start it for this game.
    Switch(ArmedGame),
    /// The armed game ended, or detection was turned off: stop the buffer.
    Disarm(ArmedGame),
}

/// The arming rules of `docs/PLAN.md` section 5.2.
///
/// - Arm when `fn8_input::should_arm` is true for the foreground window.
/// - Stay armed while the game runs, also when it loses focus. Disarm when it exits.
/// - A second game that gets focus while one is armed: switch to it.
/// - While detection is off (tray "Buffer on" turned off), nothing arms.
#[derive(Clone, Debug)]
pub struct GameController {
    games: GamesConfig,
    enabled: bool,
    force_next: bool,
    armed: Option<ArmedGame>,
    foreground: Option<ForegroundWindow>,
}

impl GameController {
    /// A controller with detection on and no game armed.
    pub fn new(games: GamesConfig) -> GameController {
        GameController {
            games,
            enabled: true,
            force_next: false,
            armed: None,
            foreground: None,
        }
    }

    /// The next foreground window arms, whatever its exe and size (`--capture-foreground`).
    pub fn force_next_foreground(&mut self) {
        self.force_next = true;
    }

    /// The armed game, or `None`.
    pub fn armed(&self) -> Option<&ArmedGame> {
        self.armed.as_ref()
    }

    /// True while detection is on.
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// True if the last foreground window belongs to the armed game.
    pub fn armed_has_focus(&self) -> bool {
        matches!(
            (&self.armed, &self.foreground),
            (Some(game), Some(window)) if game.pid == window.pid
        )
    }

    /// Applies one watcher event.
    pub fn on_event(&mut self, event: &GameEvent) -> Option<GameCommand> {
        match event {
            GameEvent::Foreground(window) => {
                self.foreground = Some(window.clone());
                if !self.enabled {
                    return None;
                }
                let wants = std::mem::take(&mut self.force_next) || should_arm(window, &self.games);
                match &self.armed {
                    Some(game) if game.pid == window.pid => None,
                    Some(_) if wants => {
                        let game = ArmedGame::from_window(window);
                        self.armed = Some(game.clone());
                        Some(GameCommand::Switch(game))
                    }
                    Some(_) => None,
                    None if wants => {
                        let game = ArmedGame::from_window(window);
                        self.armed = Some(game.clone());
                        Some(GameCommand::Arm(game))
                    }
                    None => None,
                }
            }
            GameEvent::Exited { pid } => {
                if self.foreground.as_ref().is_some_and(|w| w.pid == *pid) {
                    self.foreground = None;
                }
                if self.armed.as_ref().is_some_and(|g| g.pid == *pid) {
                    self.armed.take().map(GameCommand::Disarm)
                } else {
                    None
                }
            }
        }
    }

    /// Turns detection off (`false`: disarms the armed game) or on (`true`: arms the
    /// foreground window if the rules allow it).
    pub fn set_enabled(&mut self, enabled: bool) -> Option<GameCommand> {
        self.enabled = enabled;
        if !enabled {
            return self.armed.take().map(GameCommand::Disarm);
        }
        if self.armed.is_some() {
            return None;
        }
        let window = self
            .foreground
            .as_ref()
            .filter(|w| should_arm(w, &self.games))?;
        let game = ArmedGame::from_window(window);
        self.armed = Some(game.clone());
        Some(GameCommand::Arm(game))
    }

    /// Forgets the armed game without a command: its window closed, or its buffer did not
    /// start. The next focus on one of its windows arms it again.
    pub fn release(&mut self) -> Option<ArmedGame> {
        self.armed.take()
    }

    /// Uses new detection rules from the next focus change on (config reload). The armed
    /// game stays armed, also if the new rules would not arm it.
    pub fn set_games(&mut self, games: GamesConfig) {
        self.games = games;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(pid: u32, exe: &str, fullscreen: bool) -> ForegroundWindow {
        ForegroundWindow {
            hwnd: pid as isize * 16,
            pid,
            exe: exe.into(),
            fullscreen,
        }
    }

    fn focus(c: &mut GameController, pid: u32, exe: &str, fullscreen: bool) -> Option<GameCommand> {
        c.on_event(&GameEvent::Foreground(window(pid, exe, fullscreen)))
    }

    fn game(pid: u32, exe: &str) -> ArmedGame {
        ArmedGame {
            pid,
            hwnd: pid as isize * 16,
            exe: exe.into(),
        }
    }

    #[test]
    fn arms_on_a_fullscreen_game_and_names_it() {
        let mut c = GameController::new(GamesConfig::default());
        let cmd = focus(&mut c, 10, "Overwatch.exe", true);
        assert_eq!(cmd, Some(GameCommand::Arm(game(10, "Overwatch.exe"))));
        assert_eq!(c.armed().map(ArmedGame::name).as_deref(), Some("Overwatch"));
        assert!(c.armed_has_focus());
    }

    #[test]
    fn explorer_browsers_and_windowed_apps_do_not_arm() {
        let mut c = GameController::new(GamesConfig::default());
        assert_eq!(focus(&mut c, 1, "explorer.exe", true), None);
        assert_eq!(focus(&mut c, 2, "chrome.exe", true), None);
        assert_eq!(focus(&mut c, 3, "msedge.exe", true), None);
        assert_eq!(focus(&mut c, 4, "eldenring.exe", false), None);
        assert_eq!(c.armed(), None);
    }

    #[test]
    fn stays_armed_on_focus_loss_and_disarms_on_exit() {
        let mut c = GameController::new(GamesConfig::default());
        focus(&mut c, 10, "Overwatch.exe", true);
        // Alt+Tab to Discord and the desktop, then back.
        assert_eq!(focus(&mut c, 20, "Discord.exe", false), None);
        assert!(!c.armed_has_focus());
        assert_eq!(focus(&mut c, 1, "explorer.exe", true), None);
        assert_eq!(focus(&mut c, 10, "Overwatch.exe", true), None);
        assert!(c.armed_has_focus());
        assert_eq!(c.armed(), Some(&game(10, "Overwatch.exe")));

        // Another process ends: no change.
        assert_eq!(c.on_event(&GameEvent::Exited { pid: 20 }), None);
        // The game ends.
        assert_eq!(
            c.on_event(&GameEvent::Exited { pid: 10 }),
            Some(GameCommand::Disarm(game(10, "Overwatch.exe")))
        );
        assert_eq!(c.armed(), None);
        assert!(!c.armed_has_focus());
        assert_eq!(c.on_event(&GameEvent::Exited { pid: 10 }), None);
    }

    #[test]
    fn a_second_game_with_focus_switches() {
        let mut c = GameController::new(GamesConfig::default());
        focus(&mut c, 10, "Overwatch.exe", true);
        assert_eq!(
            focus(&mut c, 30, "cs2.exe", true),
            Some(GameCommand::Switch(game(30, "cs2.exe")))
        );
        // The first game ends later: it is no longer armed, so nothing happens.
        assert_eq!(c.on_event(&GameEvent::Exited { pid: 10 }), None);
        assert_eq!(c.armed(), Some(&game(30, "cs2.exe")));
    }

    #[test]
    fn deny_list_wins_over_allow_list_and_fullscreen() {
        let mut c = GameController::new(GamesConfig {
            auto_arm: true,
            allow: vec!["Overwatch.exe".into()],
            deny: vec!["overwatch.exe".into(), "cs2.exe".into()],
        });
        assert_eq!(focus(&mut c, 10, "Overwatch.exe", true), None);
        assert_eq!(focus(&mut c, 30, "cs2.exe", true), None);
        assert_eq!(c.armed(), None);
        // A denied game does not take over an armed game either.
        focus(&mut c, 40, "eldenring.exe", true);
        assert_eq!(focus(&mut c, 30, "cs2.exe", true), None);
        assert_eq!(c.armed(), Some(&game(40, "eldenring.exe")));
    }

    #[test]
    fn auto_arm_off_arms_only_the_allow_list() {
        let mut c = GameController::new(GamesConfig {
            auto_arm: false,
            allow: vec!["Overwatch.exe".into()],
            deny: Vec::new(),
        });
        assert_eq!(focus(&mut c, 40, "eldenring.exe", true), None);
        // The allow list arms also a window that is not fullscreen.
        assert_eq!(
            focus(&mut c, 10, "Overwatch.exe", false),
            Some(GameCommand::Arm(game(10, "Overwatch.exe")))
        );
        assert_eq!(focus(&mut c, 40, "eldenring.exe", true), None);
    }

    #[test]
    fn tray_off_blocks_arming_until_it_is_on_again() {
        let mut c = GameController::new(GamesConfig::default());
        focus(&mut c, 10, "Overwatch.exe", true);
        assert_eq!(
            c.set_enabled(false),
            Some(GameCommand::Disarm(game(10, "Overwatch.exe")))
        );
        assert!(!c.is_enabled());
        assert_eq!(focus(&mut c, 30, "cs2.exe", true), None);
        assert_eq!(focus(&mut c, 10, "Overwatch.exe", true), None);
        assert_eq!(c.armed(), None);

        // On again while the game has focus: it arms at once.
        assert_eq!(
            c.set_enabled(true),
            Some(GameCommand::Arm(game(10, "Overwatch.exe")))
        );
        assert_eq!(c.set_enabled(true), None);

        // On again while the desktop has focus: nothing arms until a game gets focus.
        c.set_enabled(false);
        focus(&mut c, 1, "explorer.exe", true);
        assert_eq!(c.set_enabled(true), None);
        assert_eq!(
            focus(&mut c, 30, "cs2.exe", true),
            Some(GameCommand::Arm(game(30, "cs2.exe")))
        );
    }

    #[test]
    fn forced_foreground_arms_the_first_window_only() {
        let mut c = GameController::new(GamesConfig {
            auto_arm: false,
            ..GamesConfig::default()
        });
        c.force_next_foreground();
        assert_eq!(
            focus(&mut c, 5, "Code.exe", false),
            Some(GameCommand::Arm(game(5, "Code.exe")))
        );
        assert_eq!(
            c.on_event(&GameEvent::Exited { pid: 5 }),
            Some(GameCommand::Disarm(game(5, "Code.exe")))
        );
        assert_eq!(focus(&mut c, 6, "Code.exe", false), None);
    }

    #[test]
    fn released_game_arms_again_on_its_next_focus() {
        let mut c = GameController::new(GamesConfig::default());
        focus(&mut c, 10, "Overwatch.exe", true);
        assert_eq!(c.release(), Some(game(10, "Overwatch.exe")));
        let mut again = window(10, "Overwatch.exe", true);
        again.hwnd = 999;
        assert_eq!(
            c.on_event(&GameEvent::Foreground(again)),
            Some(GameCommand::Arm(ArmedGame {
                pid: 10,
                hwnd: 999,
                exe: "Overwatch.exe".into()
            }))
        );
    }
}
