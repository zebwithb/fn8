//! Game detection: turns the events of `fn8_input::GameWatcher` into buffer commands with the
//! rules of `fn8_games::GameIndex`, and plans the scans of the installed games. Pure logic: no
//! Windows calls and no threads, so tests feed it fake events, a fake clock and fake scans.

use std::time::{Duration, Instant};

use fn8_games::{Decision, GameIndex, Scan};
use fn8_types::config::GamesConfig;
use fn8_types::events::{ForegroundWindow, GameEvent};

/// A program that the index does not know gets a new scan when the last scan started longer
/// ago than this.
pub const RESCAN_AFTER: Duration = Duration::from_secs(60);
/// The longest time that the decision for such a program waits for its scan.
pub const SCAN_WAIT: Duration = Duration::from_secs(1);

/// A game that the buffer records.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArmedGame {
    /// The game process.
    pub pid: u32,
    /// The game window (`HWND` value) that had focus when the game armed.
    pub hwnd: isize,
    /// Executable file name, for example `VALORANT-Win64-Shipping.exe`.
    pub exe: String,
    /// The name of the game (`docs/games.md`, section "Names"), for example `VALORANT`: the
    /// clip folder, the clip file, the tray and `Status.game`.
    pub name: String,
    /// The full path of the program (`ForegroundWindow.path`): `Status.game_path`. Empty when
    /// Windows gave no path.
    pub path: String,
}

/// The rules of `capture.auto_buffer` and `capture.desktop` (`docs/games.md`, section "The
/// buffer follows the games").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BufferRules {
    /// `capture.auto_buffer`: a manual Off ends with the game that runs, and the next game
    /// starts the buffer again. Off: a manual Off turns game detection off until a manual On.
    pub auto_buffer: bool,
    /// `capture.desktop`: the desktop records while no game is armed.
    pub desktop: bool,
}

/// What the buffer must record now ([`GameController::wanted`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wanted<'a> {
    /// The armed game.
    Game(&'a ArmedGame),
    /// The desktop: the primary monitor and the system audio.
    Desktop,
    /// No buffer.
    Nothing,
}

/// How the armed game changed after an event. The buffer then follows
/// [`GameController::wanted`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GameCommand {
    /// No game was armed: the buffer records this game.
    Arm(ArmedGame),
    /// Another game got focus while one was armed: the buffer records this game.
    Switch(ArmedGame),
    /// The armed game ended, a manual Off stopped it, or a `deny` entry fits it.
    Disarm(ArmedGame),
}

/// Starts one scan of the installed games away from the main thread. The result comes back
/// through [`GameController::on_scan_done`].
pub trait ScanStarter {
    /// Starts a scan with `config`. `false` if no scan could start.
    fn start(&self, config: GamesConfig) -> bool;
}

/// What a finished scan changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScanDone {
    /// The first scan, or a scan with other games than the scan before it.
    pub changed: bool,
    /// The decision for the window that has focus, made again with the new scan.
    pub command: Option<GameCommand>,
}

/// The arming rules of `docs/games.md`.
///
/// - Arm when the index decides "record" for the foreground window.
/// - Stay armed while the game runs, also when it loses focus. Disarm when it exits.
/// - A second game that gets focus while one is armed: switch to it.
/// - A manual Off ([`GameController::manual_off`]): with `auto_buffer` the game that runs
///   does not arm again until it exits or another game arms; without it, nothing arms until
///   a manual On.
/// - [`GameController::wanted`]: the armed game, else the desktop with `desktop` or after a
///   manual On, else nothing.
/// - Scans: one at a time, and one more when a request comes while one runs. A program that
///   the index does not know, and that is fullscreen or below a library folder, gets a scan
///   when the last one started more than [`RESCAN_AFTER`] ago. Its decision waits for that
///   scan, or for a scan that runs already (the first scan at the start, the scan after a
///   config reload), at most [`SCAN_WAIT`].
pub struct GameController {
    index: GameIndex,
    starter: Box<dyn ScanStarter>,
    rules: BufferRules,
    /// Game detection is on. With `auto_buffer` always.
    enabled: bool,
    /// A manual Off: no desktop until the next game arms or a manual On.
    held_off: bool,
    /// A manual On without a game: the desktop records while no game is armed. Without
    /// `auto_buffer` only until the next game arms.
    manual_desktop: bool,
    /// With `auto_buffer`: the game that a manual Off stopped. It does not arm again until it
    /// exits or another game arms.
    paused_pid: Option<u32>,
    force_next: bool,
    armed: Option<ArmedGame>,
    foreground: Option<ForegroundWindow>,
    scan_running: bool,
    scan_again: bool,
    last_scan: Option<Instant>,
    scanned: bool,
    /// The decision for the foreground window waits for the running scan until then.
    waiting_until: Option<Instant>,
}

impl GameController {
    /// A controller with detection on, no game armed and no scan yet.
    pub fn new(
        games: GamesConfig,
        rules: BufferRules,
        starter: Box<dyn ScanStarter>,
    ) -> GameController {
        GameController {
            index: GameIndex::new(games),
            starter,
            rules,
            enabled: true,
            held_off: false,
            manual_desktop: false,
            paused_pid: None,
            force_next: false,
            armed: None,
            foreground: None,
            scan_running: false,
            scan_again: false,
            last_scan: None,
            scanned: false,
            waiting_until: None,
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

    /// True while detection is on: fn8 watches for games. With `auto_buffer` always.
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// What the buffer must record now: the armed game; else the desktop, when detection is
    /// on, no manual Off holds, and `desktop` or a manual On asks for it; else nothing.
    pub fn wanted(&self) -> Wanted<'_> {
        if let Some(game) = &self.armed {
            Wanted::Game(game)
        } else if self.enabled && !self.held_off && (self.rules.desktop || self.manual_desktop) {
            Wanted::Desktop
        } else {
            Wanted::Nothing
        }
    }

    /// The process whose exit the watcher must report: the armed game, else the game that a
    /// manual Off stopped.
    pub fn exit_watch(&self) -> Option<u32> {
        self.armed.as_ref().map(|game| game.pid).or(self.paused_pid)
    }

    /// True while a manual Off holds the game that still runs (`auto_buffer`): nothing
    /// records, and that game does not start the buffer again. The app shows `Off` for this,
    /// not `Auto` (design v2 section 17.13, need 2).
    pub fn holds_a_running_game_off(&self) -> bool {
        self.armed.is_none() && self.paused_pid.is_some()
    }

    /// True if the last foreground window belongs to the armed game.
    pub fn armed_has_focus(&self) -> bool {
        matches!(
            (&self.armed, &self.foreground),
            (Some(game), Some(window)) if game.pid == window.pid
        )
    }

    /// Applies one watcher event at the time `now`.
    pub fn on_event(&mut self, event: &GameEvent, now: Instant) -> Option<GameCommand> {
        match event {
            GameEvent::Foreground(window) => {
                self.foreground = Some(window.clone());
                self.waiting_until = None;
                if !self.enabled {
                    return None;
                }
                let mut decision = self.index.decide(window);
                if std::mem::take(&mut self.force_next) {
                    decision.record = true;
                } else if decision.reason.wants_scan()
                    && self
                        .armed
                        .as_ref()
                        .is_none_or(|game| game.pid != window.pid)
                {
                    if !self.scan_running
                        && self
                            .last_scan
                            .is_none_or(|at| now.saturating_duration_since(at) > RESCAN_AFTER)
                    {
                        self.request_scan(now);
                    }
                    // A scan that runs already (the first scan at the start) can name the
                    // program too.
                    if self.scan_running {
                        self.waiting_until = Some(now + SCAN_WAIT);
                        return None;
                    }
                }
                self.apply(window, decision)
            }
            GameEvent::Exited { pid } => {
                if self.foreground.as_ref().is_some_and(|w| w.pid == *pid) {
                    self.foreground = None;
                    self.waiting_until = None;
                }
                if self.paused_pid == Some(*pid) {
                    self.paused_pid = None;
                }
                if self.armed.as_ref().is_some_and(|g| g.pid == *pid) {
                    self.armed.take().map(GameCommand::Disarm)
                } else {
                    None
                }
            }
        }
    }

    /// A manual Off (tray "Buffer on", `SetBuffer { on: false }`). Disarms the armed game, and
    /// no desktop records until the next game arms or a manual On. With `auto_buffer` the game
    /// that runs (or waits for a scan) does not arm again until it exits or another game arms.
    /// Without `auto_buffer` detection is off until a manual On.
    pub fn manual_off(&mut self) -> Option<GameCommand> {
        self.held_off = true;
        self.manual_desktop = false;
        let waiting = self.waiting_until.take().is_some();
        if !self.rules.auto_buffer {
            self.enabled = false;
            return self.armed.take().map(GameCommand::Disarm);
        }
        let game = self.armed.take();
        let waiting_pid = waiting
            .then(|| self.foreground.as_ref().map(|w| w.pid))
            .flatten();
        self.paused_pid = game.as_ref().map(|g| g.pid).or(waiting_pid);
        game.map(GameCommand::Disarm)
    }

    /// A manual On: detection on, and the foreground window arms if the rules allow it. Else
    /// the desktop records ([`GameController::wanted`]): with `auto_buffer` while no game is
    /// armed until a manual Off, without it until the next game arms.
    pub fn manual_on(&mut self) -> Option<GameCommand> {
        self.enabled = true;
        self.held_off = false;
        self.paused_pid = None;
        if self.armed.is_some() {
            return None;
        }
        let command = self.decide_foreground();
        if self.armed.is_none() {
            self.manual_desktop = true;
        }
        command
    }

    /// Uses new rules at once (config reload). Turning `auto_buffer` on turns detection on
    /// and arms the foreground game if the rules allow it: that `Arm`. Turning `desktop` on
    /// ends a manual Off.
    pub fn set_rules(&mut self, rules: BufferRules) -> Option<GameCommand> {
        let old = std::mem::replace(&mut self.rules, rules);
        if rules.desktop && !old.desktop {
            self.held_off = false;
        }
        if !rules.auto_buffer {
            self.paused_pid = None;
            return None;
        }
        if self.enabled {
            return None;
        }
        self.enabled = true;
        self.decide_foreground()
    }

    /// Forgets the armed game without a command: its window closed, or its buffer did not
    /// start. The next focus on one of its windows arms it again.
    pub fn release(&mut self) -> Option<ArmedGame> {
        self.armed.take()
    }

    /// Uses new detection rules from the next focus change on (config reload) and scans
    /// again. When an entry of the new `games.deny` fits the program of the armed game, it
    /// disarms at once: the result is that `Disarm`. No other change disarms the armed game.
    pub fn set_games(&mut self, games: GamesConfig, now: Instant) -> Option<GameCommand> {
        self.index.set_config(games);
        self.request_scan(now);
        let denied = self
            .armed
            .as_ref()
            .is_some_and(|game| self.index.is_denied(&game.exe, &game.path));
        if denied {
            self.armed.take().map(GameCommand::Disarm)
        } else {
            None
        }
    }

    /// Starts a scan, or asks for one more after the running scan.
    pub fn request_scan(&mut self, now: Instant) {
        if self.scan_running {
            self.scan_again = true;
        } else if self.starter.start(self.index.config().clone()) {
            self.scan_running = true;
            self.last_scan = Some(now);
        }
    }

    /// Uses the result of the scan that ran. Starts the requested next scan. When no game is
    /// armed, or a decision waited for this scan, decides again for the window that has focus.
    pub fn on_scan_done(&mut self, scan: Scan, now: Instant) -> ScanDone {
        self.scan_running = false;
        let changed = !self.scanned || self.index.scan().games != scan.games;
        self.scanned = true;
        self.index.set_scan(scan);
        if std::mem::take(&mut self.scan_again) {
            self.request_scan(now);
        }
        let waited = self.waiting_until.take().is_some();
        let command = if waited || self.armed.is_none() {
            self.decide_foreground()
        } else {
            None
        };
        ScanDone { changed, command }
    }

    /// The time at which a decision that waits for a scan is made without it.
    pub fn deadline(&self) -> Option<Instant> {
        self.waiting_until
    }

    /// Makes a waiting decision without the scan when [`GameController::deadline`] passed.
    pub fn on_deadline(&mut self, now: Instant) -> Option<GameCommand> {
        if self.waiting_until.is_some_and(|until| now >= until) {
            self.waiting_until = None;
            self.decide_foreground()
        } else {
            None
        }
    }

    /// The decision for the foreground window with the current index.
    fn decide_foreground(&mut self) -> Option<GameCommand> {
        if !self.enabled {
            return None;
        }
        let window = self.foreground.clone()?;
        let decision = self.index.decide(&window);
        self.apply(&window, decision)
    }

    /// Arms or switches to `window` when `decision` records. An arm ends a manual Off.
    fn apply(&mut self, window: &ForegroundWindow, decision: Decision) -> Option<GameCommand> {
        let switch = match &self.armed {
            Some(game) if game.pid == window.pid => return None,
            Some(_) => true,
            None => false,
        };
        if !decision.record || self.paused_pid == Some(window.pid) {
            return None;
        }
        let game = ArmedGame {
            pid: window.pid,
            hwnd: window.hwnd,
            exe: window.exe.clone(),
            name: decision.name,
            path: window.path.clone(),
        };
        self.armed = Some(game.clone());
        self.held_off = false;
        self.paused_pid = None;
        if !self.rules.auto_buffer {
            self.manual_desktop = false;
        }
        Some(if switch {
            GameCommand::Switch(game)
        } else {
            GameCommand::Arm(game)
        })
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::path::PathBuf;
    use std::rc::Rc;

    use fn8_games::{Game, Source};
    use fn8_input::{Rect, is_fullscreen};
    use fn8_library::{LocalStamp, clip_path};

    use super::*;

    /// Records the configs of the scans that the controller starts.
    #[derive(Clone, Default)]
    struct FakeStarter(Rc<RefCell<Vec<GamesConfig>>>);

    impl ScanStarter for FakeStarter {
        fn start(&self, config: GamesConfig) -> bool {
            self.0.borrow_mut().push(config);
            true
        }
    }

    impl FakeStarter {
        fn count(&self) -> usize {
            self.0.borrow().len()
        }
    }

    const VALORANT: &str =
        r"C:\Riot Games\VALORANT\live\ShooterGame\Binaries\Win64\VALORANT-Win64-Shipping.exe";
    const OVERWATCH: &str = r"C:\Program Files (x86)\Overwatch\_retail_\Overwatch.exe";

    fn window(pid: u32, path: &str, fullscreen: bool) -> ForegroundWindow {
        ForegroundWindow {
            hwnd: pid as isize * 16,
            pid,
            exe: fn8_games::paths::last_part(path).into(),
            path: path.into(),
            fullscreen,
        }
    }

    fn scan_with_valorant() -> Scan {
        Scan {
            games: vec![
                Game {
                    id: "riot:valorant.live".into(),
                    name: "VALORANT".into(),
                    source: Source::Riot,
                    folder: PathBuf::from("C:/Riot Games/VALORANT/live"),
                },
                Game {
                    id: "battle_net:overwatch".into(),
                    name: "Overwatch".into(),
                    source: Source::BattleNet,
                    folder: PathBuf::from(r"C:\Program Files (x86)\Overwatch"),
                },
            ],
            ..Scan::default()
        }
    }

    /// The rules of earlier builds: a manual Off turns detection off, no desktop.
    const MANUAL: BufferRules = BufferRules {
        auto_buffer: false,
        desktop: false,
    };
    /// The defaults of the config: the buffer follows the games, no desktop.
    const AUTO: BufferRules = BufferRules {
        auto_buffer: true,
        desktop: false,
    };
    const AUTO_DESKTOP: BufferRules = BufferRules {
        auto_buffer: true,
        desktop: true,
    };
    const MANUAL_DESKTOP: BufferRules = BufferRules {
        auto_buffer: false,
        desktop: true,
    };

    /// A controller with `games` and [`MANUAL`] whose first scan has ended with
    /// [`scan_with_valorant`].
    fn scanned(games: GamesConfig, now: Instant) -> (GameController, FakeStarter) {
        scanned_with(games, MANUAL, now)
    }

    fn scanned_with(
        games: GamesConfig,
        rules: BufferRules,
        now: Instant,
    ) -> (GameController, FakeStarter) {
        let starter = FakeStarter::default();
        let mut c = GameController::new(games, rules, Box::new(starter.clone()));
        c.request_scan(now);
        let done = c.on_scan_done(scan_with_valorant(), now);
        assert!(done.changed && done.command.is_none());
        (c, starter)
    }

    fn exited(c: &mut GameController, pid: u32, now: Instant) -> Option<GameCommand> {
        c.on_event(&GameEvent::Exited { pid }, now)
    }

    const EXPLORER: &str = r"C:\Windows\explorer.exe";

    fn focus(c: &mut GameController, w: ForegroundWindow, now: Instant) -> Option<GameCommand> {
        c.on_event(&GameEvent::Foreground(w), now)
    }

    fn armed_name(cmd: Option<GameCommand>) -> Option<String> {
        match cmd {
            Some(GameCommand::Arm(game) | GameCommand::Switch(game)) => Some(game.name),
            _ => None,
        }
    }

    /// The measured cases of WP-G2: the window rectangles of the owner's PC.
    #[test]
    fn measured_cases_with_their_window_sizes() {
        let t = Instant::now();
        let primary = Rect::new(0, 0, 2560, 1440);
        let fs = |rect: Rect| is_fullscreen(rect, primary);
        let (mut c, _) = scanned(GamesConfig::default(), t);

        // (a) A program below the Riot game folder, 2560 x 1439 on 2560 x 1440.
        let cmd = focus(
            &mut c,
            window(10, VALORANT, fs(Rect::new(0, 0, 2560, 1439))),
            t,
        );
        assert_eq!(armed_name(cmd).as_deref(), Some("VALORANT"));
        c.release();

        // (b) ShareX with a window of 4480 x 1440 over 2 monitors.
        let sharex = window(
            11,
            r"C:\Program Files\ShareX\ShareX.exe",
            fs(Rect::new(-1920, 0, 2560, 1440)),
        );
        assert!(sharex.fullscreen);
        assert_eq!(focus(&mut c, sharex, t), None);

        // (c) NVIDIA Overlay with 2559 x 1440.
        let overlay = window(
            12,
            r"C:\Program Files\NVIDIA Corporation\NVIDIA app\CEF\NVIDIA Overlay.exe",
            fs(Rect::new(0, 0, 2559, 1440)),
        );
        assert!(overlay.fullscreen);
        assert_eq!(focus(&mut c, overlay, t), None);

        // (d) An unknown program: 2560 x 1439 is fullscreen, 2560 x 1437 is not.
        let narrow = window(14, r"C:\Other\unknown.exe", fs(Rect::new(0, 0, 2560, 1437)));
        assert_eq!(focus(&mut c, narrow, t), None);
        // The first scan started at `t`: within 60 s the decision does not wait.
        let unknown = window(13, r"C:\Other\unknown.exe", fs(Rect::new(0, 0, 2560, 1439)));
        assert_eq!(
            armed_name(focus(&mut c, unknown, t)).as_deref(),
            Some("unknown")
        );
    }

    #[test]
    fn a_known_game_arms_in_a_small_window_and_stays_on_at_a_focus_loss() {
        let t = Instant::now();
        let (mut c, _) = scanned(GamesConfig::default(), t);
        let cmd = focus(&mut c, window(10, VALORANT, false), t);
        assert!(matches!(&cmd, Some(GameCommand::Arm(g)) if g.name == "VALORANT" && g.pid == 10));
        assert!(c.armed_has_focus());
        // Alt+Tab to Discord and the desktop, then back.
        assert_eq!(
            focus(&mut c, window(20, r"C:\Apps\Discord\Discord.exe", false), t),
            None
        );
        assert!(!c.armed_has_focus());
        assert_eq!(
            focus(&mut c, window(1, r"C:\Windows\explorer.exe", true), t),
            None
        );
        assert_eq!(focus(&mut c, window(10, VALORANT, false), t), None);
        assert!(c.armed_has_focus());
        // Another process ends: no change. The game ends: disarm.
        assert_eq!(c.on_event(&GameEvent::Exited { pid: 20 }, t), None);
        assert!(
            matches!(c.on_event(&GameEvent::Exited { pid: 10 }, t), Some(GameCommand::Disarm(g)) if g.pid == 10)
        );
        assert_eq!(c.armed(), None);
    }

    #[test]
    fn a_second_game_with_focus_switches() {
        let t = Instant::now();
        let (mut c, _) = scanned(GamesConfig::default(), t);
        focus(&mut c, window(10, VALORANT, true), t);
        let cmd = focus(&mut c, window(30, OVERWATCH, false), t);
        assert!(matches!(&cmd, Some(GameCommand::Switch(g)) if g.name == "Overwatch"));
        assert_eq!(c.on_event(&GameEvent::Exited { pid: 10 }, t), None);
        assert_eq!(c.armed().map(|g| g.pid), Some(30));
    }

    #[test]
    fn auto_arm_off_leaves_only_the_allow_list() {
        let t = Instant::now();
        let games = GamesConfig {
            auto_arm: false,
            allow: vec![r"D:\Games\Celeste".into()],
            ..GamesConfig::default()
        };
        let (mut c, starter) = scanned(games, t);
        assert_eq!(focus(&mut c, window(10, VALORANT, true), t), None);
        assert_eq!(
            focus(
                &mut c,
                window(11, r"C:\Other\unknown.exe", true),
                t + RESCAN_AFTER * 2
            ),
            None
        );
        assert_eq!(
            starter.count(),
            1,
            "auto_arm off: no scan for an unknown program"
        );
        let cmd = focus(
            &mut c,
            window(12, r"D:\Games\Celeste\Celeste.exe", false),
            t,
        );
        assert_eq!(armed_name(cmd).as_deref(), Some("Celeste"));
    }

    #[test]
    fn deny_wins_and_a_denied_game_does_not_take_over() {
        let t = Instant::now();
        let games = GamesConfig {
            allow: vec!["overwatch.exe".into()],
            deny: vec!["Overwatch.exe".into()],
            ..GamesConfig::default()
        };
        let (mut c, _) = scanned(games, t);
        focus(&mut c, window(10, VALORANT, true), t);
        assert_eq!(focus(&mut c, window(30, OVERWATCH, true), t), None);
        assert_eq!(c.armed().map(|g| g.pid), Some(10));
    }

    #[test]
    fn an_unknown_program_gets_one_scan_in_60_s_and_its_decision_waits_for_it() {
        let t = Instant::now();
        let (mut c, starter) = scanned(GamesConfig::default(), t);
        let new_game = r"D:\Games\Brand New\bin\BrandNew.exe";
        let later = t + RESCAN_AFTER + Duration::from_secs(1);

        // A program in not_games gets no scan.
        assert_eq!(
            focus(&mut c, window(5, r"C:\Apps\ShareX\ShareX.exe", true), later),
            None
        );
        assert_eq!(starter.count(), 1);

        // An unknown fullscreen program: a scan starts and the decision waits.
        assert_eq!(focus(&mut c, window(40, new_game, true), later), None);
        assert_eq!(starter.count(), 2);
        assert_eq!(c.deadline(), Some(later + SCAN_WAIT));
        // The scan finds the game: the decision uses its name.
        let mut found = scan_with_valorant();
        found.games.push(Game {
            id: "epic:brandnew".into(),
            name: "Brand New".into(),
            source: Source::Epic,
            folder: PathBuf::from(r"D:\Games\Brand New"),
        });
        let done = c.on_scan_done(found, later);
        assert!(done.changed);
        assert_eq!(armed_name(done.command).as_deref(), Some("Brand New"));
        assert_eq!(c.deadline(), None);
        c.release();

        // Within 60 s of that scan: no new scan, the decision is made at once.
        let other = window(41, r"C:\Other\other.exe", true);
        assert_eq!(
            armed_name(focus(&mut c, other, later + Duration::from_secs(30))).as_deref(),
            Some("other")
        );
        assert_eq!(starter.count(), 2);
        c.release();

        // After 60 s a scan that ends too late: the deadline decides without it.
        let late = later + RESCAN_AFTER + Duration::from_secs(1);
        assert_eq!(
            focus(&mut c, window(42, r"C:\Other\third.exe", true), late),
            None
        );
        assert_eq!(starter.count(), 3);
        assert_eq!(c.on_deadline(late + SCAN_WAIT / 2), None);
        assert_eq!(
            armed_name(c.on_deadline(late + SCAN_WAIT)).as_deref(),
            Some("third")
        );
        // The scan ends later with the same games: no change, the armed game stays.
        let done = c.on_scan_done(scan_with_valorant(), late + Duration::from_secs(3));
        assert!(done.changed, "the Brand New game is gone");
        assert_eq!(done.command, None);
        let done = {
            c.request_scan(late + Duration::from_secs(4));
            c.on_scan_done(scan_with_valorant(), late + Duration::from_secs(5))
        };
        assert!(!done.changed);
    }

    #[test]
    fn a_scan_request_during_a_scan_gives_one_more_scan_after_it() {
        let t = Instant::now();
        let starter = FakeStarter::default();
        let mut c = GameController::new(GamesConfig::default(), MANUAL, Box::new(starter.clone()));
        c.request_scan(t);
        c.set_games(
            GamesConfig {
                auto_arm: false,
                ..GamesConfig::default()
            },
            t,
        );
        c.request_scan(t);
        assert_eq!(starter.count(), 1, "no second scan at the same time");
        c.on_scan_done(Scan::default(), t);
        assert_eq!(starter.count(), 2, "one more scan follows");
        assert!(
            !starter.0.borrow()[1].auto_arm,
            "the next scan uses the new settings"
        );
        c.on_scan_done(Scan::default(), t);
        assert_eq!(starter.count(), 2);
    }

    #[test]
    fn the_end_of_a_scan_decides_again_when_no_game_is_armed() {
        let t = Instant::now();
        let starter = FakeStarter::default();
        let mut c = GameController::new(GamesConfig::default(), MANUAL, Box::new(starter.clone()));
        c.request_scan(t);
        // Before the first scan the index knows Overwatch by its file name only.
        let small = window(30, r"E:\Blizzard\Overwatch\Overwatch.exe", false);
        assert_eq!(
            armed_name(focus(&mut c, small, t)).as_deref(),
            Some("Overwatch")
        );
        c.release();
        // An unknown program in a window: nothing until the scan names its folder.
        let mut scan = scan_with_valorant();
        scan.games.push(Game {
            id: "gog:1".into(),
            name: "Quiet Game".into(),
            source: Source::Gog,
            folder: PathBuf::from(r"E:\GOG\Quiet"),
        });
        assert_eq!(
            focus(&mut c, window(50, r"E:\GOG\Quiet\quiet.exe", false), t),
            None
        );
        let done = c.on_scan_done(scan, t);
        assert_eq!(armed_name(done.command).as_deref(), Some("Quiet Game"));
    }

    /// fn8 starts, or reloads its settings, while a launcher game has focus in fullscreen:
    /// the index does not know the game yet, and the scan that runs is new.
    #[test]
    fn a_decision_waits_for_a_scan_that_runs_also_when_that_scan_is_new() {
        let t = Instant::now();
        let starter = FakeStarter::default();
        let mut c = GameController::new(GamesConfig::default(), MANUAL, Box::new(starter.clone()));
        c.request_scan(t);
        let hades = window(
            60,
            r"D:\SteamLibrary\steamapps\common\Hades II\Ship\Hades2.exe",
            true,
        );
        assert_eq!(focus(&mut c, hades, t), None);
        assert_eq!(c.deadline(), Some(t + SCAN_WAIT));
        let mut scan = scan_with_valorant();
        scan.games.push(Game {
            id: "steam:1145350".into(),
            name: "Hades II".into(),
            source: Source::Steam,
            folder: PathBuf::from(r"D:\SteamLibrary\steamapps\common\Hades II"),
        });
        let done = c.on_scan_done(scan, t);
        assert_eq!(armed_name(done.command).as_deref(), Some("Hades II"));
        assert_eq!(starter.count(), 1, "no second scan");
    }

    /// `auto_buffer` off: the behavior of earlier builds.
    #[test]
    fn tray_off_blocks_arming_until_it_is_on_again() {
        let t = Instant::now();
        let (mut c, _) = scanned(GamesConfig::default(), t);
        focus(&mut c, window(10, VALORANT, true), t);
        assert!(matches!(c.manual_off(), Some(GameCommand::Disarm(_))));
        assert!(!c.is_enabled());
        assert_eq!(c.wanted(), Wanted::Nothing);
        assert_eq!(focus(&mut c, window(10, VALORANT, true), t), None);
        assert_eq!(armed_name(c.manual_on()).as_deref(), Some("VALORANT"));
        assert_eq!(c.manual_on(), None);
        c.manual_off();
        focus(&mut c, window(1, EXPLORER, true), t);
        assert_eq!(c.manual_on(), None);
    }

    /// `auto_buffer` off, `desktop` off: a manual On without a game records the desktop until
    /// a game arms; the exit of that game stops the buffer (earlier builds).
    #[test]
    fn manual_rules_record_the_desktop_only_until_the_next_game() {
        let t = Instant::now();
        let (mut c, _) = scanned(GamesConfig::default(), t);
        assert_eq!(c.wanted(), Wanted::Nothing);
        focus(&mut c, window(1, EXPLORER, true), t);
        assert_eq!(c.manual_on(), None);
        assert_eq!(c.wanted(), Wanted::Desktop);
        focus(&mut c, window(10, VALORANT, true), t);
        assert!(matches!(c.wanted(), Wanted::Game(g) if g.pid == 10));
        assert!(matches!(
            exited(&mut c, 10, t),
            Some(GameCommand::Disarm(_))
        ));
        assert_eq!(c.wanted(), Wanted::Nothing);
        assert!(c.is_enabled(), "fn8 watches for the next game");
    }

    /// `auto_buffer` on: a manual Off stops the game that runs now. That game does not arm
    /// again until it exits; the next game, or the same game after a new start, arms.
    #[test]
    fn auto_a_manual_off_ends_with_the_game_and_the_next_game_arms() {
        let t = Instant::now();
        let (mut c, _) = scanned_with(GamesConfig::default(), AUTO, t);
        focus(&mut c, window(10, VALORANT, true), t);
        assert!(matches!(c.manual_off(), Some(GameCommand::Disarm(g)) if g.pid == 10));
        assert_eq!(c.wanted(), Wanted::Nothing);
        assert!(c.is_enabled(), "fn8 still watches for games");
        assert!(
            c.holds_a_running_game_off(),
            "the top bar shows Off, not Auto"
        );
        assert_eq!(
            c.exit_watch(),
            Some(10),
            "the exit of the stopped game counts"
        );
        // Alt+Tab and back: the stopped game stays off.
        focus(&mut c, window(1, EXPLORER, true), t);
        assert_eq!(focus(&mut c, window(10, VALORANT, true), t), None);
        // The next game arms.
        let cmd = focus(&mut c, window(30, OVERWATCH, true), t);
        assert_eq!(armed_name(cmd).as_deref(), Some("Overwatch"));
        assert!(matches!(
            exited(&mut c, 30, t),
            Some(GameCommand::Disarm(_))
        ));
        assert_eq!(c.wanted(), Wanted::Nothing, "desktop off: fn8 waits");

        // The same game after its exit and a new start arms.
        focus(&mut c, window(10, VALORANT, true), t);
        c.manual_off();
        assert_eq!(exited(&mut c, 10, t), None);
        assert_eq!(c.exit_watch(), None);
        assert!(!c.holds_a_running_game_off(), "after the exit: Auto again");
        let cmd = focus(&mut c, window(11, VALORANT, true), t);
        assert_eq!(armed_name(cmd).as_deref(), Some("VALORANT"));
    }

    /// A manual Off while a decision waits for a scan stops that program too.
    #[test]
    fn auto_a_manual_off_while_a_decision_waits_stops_that_program() {
        let t = Instant::now();
        let (mut c, starter) = scanned_with(GamesConfig::default(), AUTO, t);
        let later = t + RESCAN_AFTER * 2;
        let new_game = window(40, r"D:\Games\Brand New\bin\BrandNew.exe", true);
        assert_eq!(focus(&mut c, new_game, later), None);
        assert_eq!(starter.count(), 2);
        assert_eq!(c.manual_off(), None);
        assert_eq!(c.deadline(), None);
        assert_eq!(c.on_scan_done(scan_with_valorant(), later).command, None);
        assert_eq!(c.armed(), None);
    }

    /// `desktop` on: the desktop records while no game is armed, a game takes over, and its
    /// exit goes back to the desktop. With `auto_buffer` on and off.
    #[test]
    fn desktop_on_goes_back_to_the_desktop_after_each_game() {
        let t = Instant::now();
        for rules in [AUTO_DESKTOP, MANUAL_DESKTOP] {
            let (mut c, _) = scanned_with(GamesConfig::default(), rules, t);
            assert_eq!(c.wanted(), Wanted::Desktop, "{rules:?}");
            focus(&mut c, window(10, VALORANT, true), t);
            assert!(matches!(c.wanted(), Wanted::Game(g) if g.pid == 10));
            focus(&mut c, window(30, OVERWATCH, true), t);
            assert!(matches!(c.wanted(), Wanted::Game(g) if g.pid == 30));
            exited(&mut c, 30, t);
            assert_eq!(c.wanted(), Wanted::Desktop, "{rules:?}");
            // The window of the game closed (release): back to the desktop as well.
            focus(&mut c, window(12, VALORANT, true), t);
            c.release();
            assert_eq!(c.wanted(), Wanted::Desktop, "{rules:?}");
        }
    }

    /// `auto_buffer` on, `desktop` on: a manual Off stops the desktop; games still arm, and
    /// after a game the desktop records again.
    #[test]
    fn auto_desktop_a_manual_off_holds_until_the_next_game() {
        let t = Instant::now();
        let (mut c, _) = scanned_with(GamesConfig::default(), AUTO_DESKTOP, t);
        assert_eq!(c.manual_off(), None);
        assert_eq!(c.wanted(), Wanted::Nothing);
        focus(&mut c, window(10, VALORANT, true), t);
        assert!(matches!(c.wanted(), Wanted::Game(_)));
        exited(&mut c, 10, t);
        assert_eq!(c.wanted(), Wanted::Desktop);

        // A manual Off during a game: its exit does not start the desktop.
        focus(&mut c, window(11, VALORANT, true), t);
        c.manual_off();
        exited(&mut c, 11, t);
        assert_eq!(c.wanted(), Wanted::Nothing);
        assert_eq!(c.manual_on(), None);
        assert_eq!(c.wanted(), Wanted::Desktop);
    }

    /// `auto_buffer` on, `desktop` off: a manual On without a game records the desktop
    /// between games for this session, until a manual Off.
    #[test]
    fn auto_a_manual_on_without_a_game_records_the_desktop_between_games() {
        let t = Instant::now();
        let (mut c, _) = scanned_with(GamesConfig::default(), AUTO, t);
        focus(&mut c, window(1, EXPLORER, true), t);
        assert_eq!(c.wanted(), Wanted::Nothing);
        assert_eq!(c.manual_on(), None);
        assert_eq!(c.wanted(), Wanted::Desktop);
        for pid in [10, 11] {
            let cmd = focus(&mut c, window(pid, VALORANT, true), t);
            assert_eq!(armed_name(cmd).as_deref(), Some("VALORANT"));
            exited(&mut c, pid, t);
            assert_eq!(c.wanted(), Wanted::Desktop, "after game {pid}");
        }
        c.manual_off();
        assert_eq!(c.wanted(), Wanted::Nothing);
        focus(&mut c, window(12, VALORANT, true), t);
        exited(&mut c, 12, t);
        assert_eq!(
            c.wanted(),
            Wanted::Nothing,
            "the manual Off ended the session desktop"
        );

        // A manual On with a game in front arms that game.
        focus(&mut c, window(13, VALORANT, true), t);
        c.manual_off();
        assert_eq!(armed_name(c.manual_on()).as_deref(), Some("VALORANT"));
    }

    /// A config reload with new rules applies at once.
    #[test]
    fn new_rules_apply_at_once() {
        let t = Instant::now();
        let (mut c, _) = scanned_with(GamesConfig::default(), AUTO, t);
        assert_eq!(c.set_rules(AUTO_DESKTOP), None);
        assert_eq!(c.wanted(), Wanted::Desktop);
        c.set_rules(AUTO);
        assert_eq!(c.wanted(), Wanted::Nothing);
        // `desktop` on ends a manual Off.
        c.manual_off();
        c.set_rules(AUTO_DESKTOP);
        assert_eq!(c.wanted(), Wanted::Desktop);

        // `auto_buffer` off, then a manual Off: detection is off. `auto_buffer` on again: the
        // game in front arms at once.
        c.set_rules(MANUAL);
        focus(&mut c, window(10, VALORANT, true), t);
        c.manual_off();
        assert!(!c.is_enabled());
        assert_eq!(focus(&mut c, window(10, VALORANT, true), t), None);
        assert_eq!(armed_name(c.set_rules(AUTO)).as_deref(), Some("VALORANT"));
        assert!(c.is_enabled());

        // `auto_buffer` off ends a pause: the stopped game arms at its next focus.
        c.manual_off();
        assert_eq!(focus(&mut c, window(10, VALORANT, true), t), None);
        c.set_rules(MANUAL_DESKTOP);
        assert!(c.is_enabled());
        assert_eq!(
            armed_name(focus(&mut c, window(10, VALORANT, true), t)).as_deref(),
            Some("VALORANT")
        );
    }

    #[test]
    fn forced_foreground_arms_the_first_window_only() {
        let t = Instant::now();
        let games = GamesConfig {
            auto_arm: false,
            ..GamesConfig::default()
        };
        let (mut c, _) = scanned(games, t);
        c.force_next_foreground();
        let code = r"C:\Apps\VS Code\Code.exe";
        assert_eq!(
            armed_name(focus(&mut c, window(5, code, false), t)).as_deref(),
            Some("Code")
        );
        c.on_event(&GameEvent::Exited { pid: 5 }, t);
        assert_eq!(focus(&mut c, window(6, code, false), t), None);
    }

    #[test]
    fn released_game_arms_again_on_its_next_focus() {
        let t = Instant::now();
        let (mut c, _) = scanned(GamesConfig::default(), t);
        focus(&mut c, window(10, VALORANT, true), t);
        assert_eq!(c.release().map(|g| g.pid), Some(10));
        let mut again = window(10, VALORANT, true);
        again.hwnd = 999;
        let cmd = focus(&mut c, again, t);
        assert!(matches!(cmd, Some(GameCommand::Arm(g)) if g.hwnd == 999));
    }

    /// After a reload, a new `deny` entry in each of its 3 forms stops the armed game at
    /// once. Other changes do not.
    #[test]
    fn a_reload_with_a_deny_entry_for_the_armed_game_disarms_it_at_once() {
        let t = Instant::now();
        let allow_valorant = GamesConfig {
            allow: vec!["valorant-win64-shipping.exe".into()],
            ..GamesConfig::default()
        };
        for deny in [
            "VALORANT-Win64-Shipping.exe",
            VALORANT,
            "c:/riot games/valorant/live",
        ] {
            let (mut c, _) = scanned(allow_valorant.clone(), t);
            focus(&mut c, window(10, VALORANT, true), t);
            let games = GamesConfig {
                deny: vec![deny.into()],
                ..allow_valorant.clone()
            };
            let cmd = c.set_games(games, t);
            assert!(
                matches!(&cmd, Some(GameCommand::Disarm(g)) if g.pid == 10),
                "{deny}: {cmd:?}"
            );
            assert_eq!(c.armed(), None);
            // It stays denied at its next focus.
            assert_eq!(focus(&mut c, window(10, VALORANT, true), t), None, "{deny}");
        }

        let (mut c, _) = scanned(allow_valorant.clone(), t);
        focus(&mut c, window(10, VALORANT, true), t);
        let off = GamesConfig {
            auto_arm: false,
            ..allow_valorant.clone()
        };
        assert_eq!(c.set_games(off, t), None, "auto_arm off");
        assert_eq!(
            c.set_games(GamesConfig::default(), t),
            None,
            "allow entry removed"
        );
        let other_deny = GamesConfig {
            deny: vec![r"C:\Riot Games\VALORANT\liv".into(), "cs2.exe".into()],
            ..GamesConfig::default()
        };
        assert_eq!(
            c.set_games(other_deny, t),
            None,
            "a deny entry for another program"
        );
        assert_eq!(c.armed().map(|g| g.pid), Some(10));
    }

    /// `Status.game` and the clip folder use the name of the armed game.
    #[test]
    fn the_clip_folder_has_the_name_of_the_game() {
        let t = Instant::now();
        let (mut c, _) = scanned(GamesConfig::default(), t);
        let Some(GameCommand::Arm(game)) = focus(&mut c, window(10, VALORANT, true), t) else {
            panic!("VALORANT must arm");
        };
        assert_eq!(game.exe, "VALORANT-Win64-Shipping.exe");
        let root = tempfile::tempdir().unwrap();
        let stamp = LocalStamp {
            year: 2026,
            month: 12,
            day: 6,
            hour: 21,
            minute: 30,
            second: 5,
        };
        let path = clip_path(root.path(), &game.name, stamp);
        assert_eq!(
            path,
            root.path()
                .join("VALORANT")
                .join("VALORANT 2026-12-06 21-30-05.mp4")
        );
        let (name, path) = crate::app::status_game(Some(&game));
        assert_eq!(name.as_deref(), Some("VALORANT"));
        assert_eq!(path, Some(PathBuf::from(VALORANT)));
        assert_eq!(crate::app::status_game(None), (None, None));
    }
}
