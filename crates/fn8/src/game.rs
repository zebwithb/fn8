//! Game detection: turns the events of `fn8_input::GameWatcher` into buffer commands with the
//! rules of `fn8_games::GameIndex`, and plans the scans of the installed games. Pure logic: no
//! Windows calls and no threads, so tests feed it fake events, a fake clock and fake scans.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use fn8_games::{Decision, GameIndex, Reason, Scan};
use fn8_types::config::{BufferMode, GamesConfig};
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
    /// `capture.auto_buffer`: what the Off of the switch with 2 cells
    /// ([`GameController::manual_off`]) does. On: it ends with the game that runs, and the
    /// next game starts the buffer again. Off: it is the mode `Off`.
    pub auto_buffer: bool,
    /// `capture.desktop`: in `Auto`, the desktop records while no game is armed.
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
/// - When the armed window closes and another window of the same game got focus after it
///   armed (a splash window, or a window that the game made again), the game stays armed on
///   that window ([`GameController::window_closed`]).
/// - A second game that gets focus while one is armed: switch to it.
/// - The mode ([`GameController::set_mode`], `Request::SetBufferMode`, the tray): `Off`, no
///   game arms and nothing records, until `Auto` or `On`; `Auto`, games arm (and the desktop
///   records between them with `desktop`); `On`, the armed game records, else the desktop.
///   `Auto` and `On` arm the game that the Off of the switch stopped, also when another
///   window has focus, else the game in front.
/// - The Off of the switch with 2 cells ([`GameController::manual_off`]): with `auto_buffer`
///   the game that runs does not arm again until it exits or another game arms, and the mode
///   is `Auto`; without it, the mode `Off`.
/// - Scans: one at a time, and one more when a request comes while one runs. A program that
///   the index does not know, and that is fullscreen or below a library folder, gets a scan
///   when the last one started more than [`RESCAN_AFTER`] ago. Its decision waits for that
///   scan, or for a scan that runs already (the first scan at the start, the scan after a
///   config reload), at most [`SCAN_WAIT`].
/// - Each decision for a window writes one line ([`GameController::take_notes`]): which game
///   arms and why, or why a program does not arm. A program that does not arm for the same
///   reason again writes no new line.
pub struct GameController {
    index: GameIndex,
    starter: Box<dyn ScanStarter>,
    rules: BufferRules,
    /// The mode that the user selected.
    mode: BufferMode,
    /// The Off of the switch in `Auto`: no desktop until the next game arms or a new mode.
    held_off: bool,
    /// The game that the Off of the switch stopped (`auto_buffer`). It does not arm again
    /// until it exits or another game arms.
    paused_pid: Option<u32>,
    /// The armed game that the manual Off of `paused_pid` stopped, with the last window of
    /// it that had focus. A manual On or `Auto` arms it again.
    paused_game: Option<ArmedGame>,
    /// The last window of the armed game that got focus, when it is not the armed window.
    new_window: Option<isize>,
    force_next: bool,
    armed: Option<ArmedGame>,
    foreground: Option<ForegroundWindow>,
    scan_running: bool,
    scan_again: bool,
    last_scan: Option<Instant>,
    scanned: bool,
    /// The decision for the foreground window waits for the running scan until then.
    waiting_until: Option<Instant>,
    /// The decision lines that the app did not write yet.
    notes: Vec<String>,
    /// The programs and the reasons of the "does not arm" lines so far: each one once.
    noted: HashSet<(u32, Why)>,
}

/// Why a program does not arm.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Why {
    /// The rule of the index.
    Index(Reason),
    /// A manual Off stopped this game.
    Paused,
    /// The mode is `Off` until the user selects `Auto` or `On`.
    DetectionOff,
    /// The decision waits for the scan of the installed games.
    WaitsForScan,
}

impl Why {
    fn text(self) -> &'static str {
        match self {
            Why::Index(reason) => reason_text(reason),
            Why::Paused => "you turned the buffer off for this game, until it closes",
            Why::DetectionOff => "the buffer is Off until you select Auto or On",
            Why::WaitsForScan => "the decision waits up to 1 s for the scan of the games",
        }
    }
}

/// The words of a rule of the index, for the log.
fn reason_text(reason: Reason) -> &'static str {
    match reason {
        Reason::NoPath => "Windows gave no program path (does it run as administrator?)",
        Reason::Denied => "it is in the Never list",
        Reason::Allowed => "it is in the Always list",
        Reason::AutoArmOff => "Auto start is off and it is not in the Always list",
        Reason::NotAGame => "it is no game (index file)",
        Reason::SteamTool => "it is a Steam tool",
        Reason::GameFolder => "it is in the folder of a game that the scan found",
        Reason::KnownExe => "it is a known game (index file)",
        Reason::LibraryFolder => "it is in a library folder",
        Reason::Fullscreen => "an unknown program with a fullscreen window",
        Reason::NotFullscreen => {
            "an unknown program without a fullscreen window of 640 x 360 or more"
        }
    }
}

/// `VALORANT-Win64-Shipping.exe, process 1234`, or `process 1234` without a file name.
fn program(window: &ForegroundWindow) -> String {
    if window.exe.is_empty() {
        format!("process {}", window.pid)
    } else {
        format!("{}, process {}", window.exe, window.pid)
    }
}

impl GameController {
    /// A controller in `mode`, with no game armed and no scan yet.
    pub fn new(
        games: GamesConfig,
        rules: BufferRules,
        mode: BufferMode,
        starter: Box<dyn ScanStarter>,
    ) -> GameController {
        GameController {
            index: GameIndex::new(games),
            starter,
            rules,
            mode,
            held_off: false,
            paused_pid: None,
            paused_game: None,
            new_window: None,
            force_next: false,
            armed: None,
            foreground: None,
            scan_running: false,
            scan_again: false,
            last_scan: None,
            scanned: false,
            waiting_until: None,
            notes: Vec::new(),
            noted: HashSet::new(),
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

    /// True while detection is on: fn8 watches for games (the mode is not `Off`).
    pub fn is_enabled(&self) -> bool {
        self.mode != BufferMode::Off
    }

    /// The mode that the app and the tray show (`Status.buffer_mode`): the selected mode, and
    /// `Off` while the Off of the switch holds a game that still runs.
    pub fn mode(&self) -> BufferMode {
        if self.holds_a_running_game_off() {
            BufferMode::Off
        } else {
            self.mode
        }
    }

    /// The mode that a restart of the recorder starts in (`capture.buffer_mode`): the selected
    /// mode. The hold of a game by the switch ends with that game, so it is `Auto` there.
    pub fn saved_mode(&self) -> BufferMode {
        self.mode
    }

    /// What the buffer must record now: the armed game; else the desktop in `On`, or in
    /// `Auto` with `desktop` and no Off of the switch; else nothing.
    pub fn wanted(&self) -> Wanted<'_> {
        match (&self.armed, self.mode) {
            (Some(game), _) => Wanted::Game(game),
            (None, BufferMode::On) => Wanted::Desktop,
            (None, BufferMode::Auto) if self.rules.desktop && !self.held_off => Wanted::Desktop,
            _ => Wanted::Nothing,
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

    /// The decision lines since the last call, oldest first: one for each decision that
    /// armed a game or that did not arm a program for a new reason.
    pub fn take_notes(&mut self) -> Vec<String> {
        std::mem::take(&mut self.notes)
    }

    /// Applies one watcher event at the time `now`.
    pub fn on_event(&mut self, event: &GameEvent, now: Instant) -> Option<GameCommand> {
        match event {
            GameEvent::Foreground(window) => {
                self.foreground = Some(window.clone());
                self.waiting_until = None;
                self.track_window(window);
                if !self.is_enabled() {
                    self.note_not_armed(window, Why::DetectionOff);
                    return None;
                }
                let decision = self.index.decide(window);
                if std::mem::take(&mut self.force_next) {
                    return self.apply(window, decision, true);
                }
                if decision.reason.wants_scan()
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
                        self.note_not_armed(window, Why::WaitsForScan);
                        return None;
                    }
                }
                self.apply(window, decision, false)
            }
            GameEvent::Exited { pid } => {
                if self.foreground.as_ref().is_some_and(|w| w.pid == *pid) {
                    self.foreground = None;
                    self.waiting_until = None;
                }
                if self.paused_pid == Some(*pid) {
                    self.paused_pid = None;
                    self.paused_game = None;
                }
                if self.armed.as_ref().is_some_and(|g| g.pid == *pid) {
                    self.new_window = None;
                    self.armed.take().map(GameCommand::Disarm)
                } else {
                    None
                }
            }
        }
    }

    /// Keeps the last window of the armed game and of the game that a manual Off stopped.
    fn track_window(&mut self, window: &ForegroundWindow) {
        if let Some(game) = &self.armed
            && game.pid == window.pid
        {
            self.new_window = (window.hwnd != game.hwnd).then_some(window.hwnd);
        }
        if let Some(game) = &mut self.paused_game
            && game.pid == window.pid
        {
            game.hwnd = window.hwnd;
        }
    }

    /// The window of the armed game closed (`recorder::Health::TargetClosed`). When another
    /// window of the game got focus after it armed (the game made its window again, or a
    /// splash window closed), the game stays armed on that window: the result is a `Switch`
    /// to it. Else the game is released, as [`GameController::release`] does, and its next
    /// focus arms it again.
    pub fn window_closed(&mut self) -> Option<GameCommand> {
        let new_window = self.new_window.take();
        let Some(hwnd) = new_window else {
            self.armed = None;
            return None;
        };
        let game = self.armed.as_mut()?;
        game.hwnd = hwnd;
        let game = game.clone();
        self.notes.push(format!(
            "Auto: {} ({}, process {}) stays armed: its window closed, and another window of it has focus.",
            game.name, game.exe, game.pid
        ));
        Some(GameCommand::Switch(game))
    }

    /// The Off of the switch with 2 cells (`SetBuffer { on: false }`). Without `auto_buffer`:
    /// the mode `Off`. With it: the mode is `Auto`, the armed game disarms, no desktop records
    /// until the next game arms or a new mode, and the game that runs (or waits for a scan)
    /// does not arm again until it exits or another game arms.
    pub fn manual_off(&mut self) -> Option<GameCommand> {
        if !self.rules.auto_buffer {
            return self.set_mode(BufferMode::Off);
        }
        self.mode = BufferMode::Auto;
        self.held_off = true;
        let waiting = self.waiting_until.take().is_some();
        let game = self.armed.take();
        self.new_window = None;
        let waiting_pid = waiting
            .then(|| self.foreground.as_ref().map(|w| w.pid))
            .flatten();
        self.paused_pid = game.as_ref().map(|g| g.pid).or(waiting_pid);
        self.paused_game.clone_from(&game);
        game.map(GameCommand::Disarm)
    }

    /// The On of the switch with 2 cells (`SetBuffer { on: true }`): the mode `On`.
    pub fn manual_on(&mut self) -> Option<GameCommand> {
        self.set_mode(BufferMode::On)
    }

    /// Selects `mode` (`SetBufferMode`, the tray). `Off` disarms the armed game: nothing
    /// records and no game arms until `Auto` or `On`. `Auto` and `On` arm the game that the
    /// Off of the switch stopped (its last window), else the game in front if the rules allow
    /// it; without a game, `On` records the desktop.
    pub fn set_mode(&mut self, mode: BufferMode) -> Option<GameCommand> {
        self.mode = mode;
        self.held_off = false;
        if mode == BufferMode::Off {
            self.waiting_until = None;
            self.paused_pid = None;
            self.paused_game = None;
            self.new_window = None;
            return self.armed.take().map(GameCommand::Disarm);
        }
        self.resume()
    }

    /// Ends a hold of the switch: the held game arms again (its last window), else the
    /// decision for the foreground window.
    fn resume(&mut self) -> Option<GameCommand> {
        self.paused_pid = None;
        let paused = self.paused_game.take();
        if self.armed.is_some() {
            return None;
        }
        let Some(game) = paused else {
            return self.decide_foreground();
        };
        self.notes.push(format!(
            "Auto: {} ({}, process {}) arms again: you turned the buffer on.",
            game.name, game.exe, game.pid
        ));
        self.noted.retain(|(pid, _)| *pid != game.pid);
        self.armed = Some(game.clone());
        Some(GameCommand::Arm(game))
    }

    /// Uses new rules at once (config reload). Turning `desktop` on ends an Off of the switch
    /// for the desktop; turning `auto_buffer` off ends the hold of a game (it arms at its next
    /// focus). The mode does not change.
    pub fn set_rules(&mut self, rules: BufferRules) {
        let old = std::mem::replace(&mut self.rules, rules);
        if rules.desktop && !old.desktop {
            self.held_off = false;
        }
        if !rules.auto_buffer {
            self.paused_pid = None;
            self.paused_game = None;
        }
    }

    /// Forgets the armed game without a command: its buffer did not start. The next focus on
    /// one of its windows arms it again.
    pub fn release(&mut self) -> Option<ArmedGame> {
        self.new_window = None;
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
        if !self.is_enabled() {
            return None;
        }
        let window = self.foreground.clone()?;
        let decision = self.index.decide(&window);
        self.apply(&window, decision, false)
    }

    /// Arms or switches to `window` when `decision` records, or `forced`
    /// (`--capture-foreground`). An arm ends a manual Off. Writes the line of the decision.
    fn apply(
        &mut self,
        window: &ForegroundWindow,
        decision: Decision,
        forced: bool,
    ) -> Option<GameCommand> {
        let switch = match &self.armed {
            Some(game) if game.pid == window.pid => return None,
            Some(_) => true,
            None => false,
        };
        if self.paused_pid == Some(window.pid) {
            self.note_not_armed(window, Why::Paused);
            return None;
        }
        if !decision.record && !forced {
            self.note_not_armed(window, Why::Index(decision.reason));
            return None;
        }
        let game = ArmedGame {
            pid: window.pid,
            hwnd: window.hwnd,
            exe: window.exe.clone(),
            name: decision.name,
            path: window.path.clone(),
        };
        let why = if forced {
            "--capture-foreground"
        } else {
            reason_text(decision.reason)
        };
        self.notes.push(format!(
            "Auto: {} ({}) {}: {why}.",
            game.name,
            program(window),
            if switch { "takes the buffer" } else { "arms" }
        ));
        self.noted.retain(|(pid, _)| *pid != window.pid);
        self.armed = Some(game.clone());
        self.new_window = None;
        self.held_off = false;
        self.paused_pid = None;
        self.paused_game = None;
        Some(if switch {
            GameCommand::Switch(game)
        } else {
            GameCommand::Arm(game)
        })
    }

    /// Writes the line "does not arm" for `window` and `why`, once for each program and
    /// reason.
    fn note_not_armed(&mut self, window: &ForegroundWindow, why: Why) {
        if self.noted.len() >= MAX_NOTED {
            self.noted.clear();
        }
        if self.noted.insert((window.pid, why)) {
            self.notes.push(format!(
                "Auto: {} does not arm: {}.",
                program(window),
                why.text()
            ));
        }
    }
}

/// The most remembered "does not arm" lines. More start the memory again: a program then
/// writes its line once more.
const MAX_NOTED: usize = 512;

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
        let mut c = GameController::new(games, rules, BufferMode::Auto, Box::new(starter.clone()));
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
        let mut c = GameController::new(
            GamesConfig::default(),
            MANUAL,
            BufferMode::Auto,
            Box::new(starter.clone()),
        );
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
        let mut c = GameController::new(
            GamesConfig::default(),
            MANUAL,
            BufferMode::Auto,
            Box::new(starter.clone()),
        );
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
        let mut c = GameController::new(
            GamesConfig::default(),
            MANUAL,
            BufferMode::Auto,
            Box::new(starter.clone()),
        );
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

    /// The mode `On`: the game records while it runs, and the desktop before and after it.
    #[test]
    fn on_records_the_game_else_the_desktop() {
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
        assert_eq!(c.wanted(), Wanted::Desktop);
        assert_eq!(c.mode(), BufferMode::On);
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

    /// A config reload with new rules applies at once, and keeps the mode.
    #[test]
    fn new_rules_apply_at_once() {
        let t = Instant::now();
        let (mut c, _) = scanned_with(GamesConfig::default(), AUTO, t);
        c.set_rules(AUTO_DESKTOP);
        assert_eq!(c.wanted(), Wanted::Desktop);
        c.set_rules(AUTO);
        assert_eq!(c.wanted(), Wanted::Nothing);
        // `desktop` on ends an Off of the switch.
        c.manual_off();
        c.set_rules(AUTO_DESKTOP);
        assert_eq!(c.wanted(), Wanted::Desktop);

        // `auto_buffer` off, then an Off of the switch: the mode `Off`. A reload keeps it.
        c.set_rules(MANUAL);
        focus(&mut c, window(10, VALORANT, true), t);
        c.manual_off();
        assert_eq!(c.mode(), BufferMode::Off);
        assert_eq!(focus(&mut c, window(10, VALORANT, true), t), None);
        c.set_rules(AUTO);
        assert_eq!(c.mode(), BufferMode::Off);
        assert_eq!(
            armed_name(c.set_mode(BufferMode::Auto)).as_deref(),
            Some("VALORANT")
        );

        // `auto_buffer` off ends a hold: the stopped game arms at its next focus.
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

    const FN8_UI: &str = r"C:\Program Files\fn8\app\fn8-ui.exe";

    /// WP-R3 item 1, the root cause that the logs show: a game makes a second window (a
    /// splash window first, or a new window at a change of the display mode). The new window
    /// gets focus while the old one still exists, then the old one closes. Before: fn8
    /// released the game ("The game window closed."), and the buffer stayed off while the
    /// game ran, because no new focus change came. Now: the game stays armed on its new
    /// window.
    #[test]
    fn a_game_that_makes_a_new_window_stays_armed_on_it() {
        let t = Instant::now();
        let (mut c, _) = scanned_with(GamesConfig::default(), AUTO, t);
        let splash = window(10, VALORANT, false);
        assert!(matches!(
            focus(&mut c, splash, t),
            Some(GameCommand::Arm(_))
        ));
        let mut main = window(10, VALORANT, true);
        main.hwnd = 999;
        assert_eq!(focus(&mut c, main, t), None, "the same game: no new arm");
        let cmd = c.window_closed();
        assert!(
            matches!(&cmd, Some(GameCommand::Switch(g)) if g.pid == 10 && g.hwnd == 999),
            "{cmd:?}"
        );
        assert!(matches!(c.wanted(), Wanted::Game(g) if g.hwnd == 999));
        assert_eq!(c.exit_watch(), Some(10));
        let notes = c.take_notes();
        assert!(
            notes.last().is_some_and(|n| n.contains("stays armed")),
            "{notes:?}"
        );

        // Focus on the armed window again: no other window to move to. When it closes, the
        // game is released, and its next window with focus arms it.
        focus(&mut c, window(1, EXPLORER, true), t);
        assert_eq!(c.window_closed(), None);
        assert_eq!(c.wanted(), Wanted::Nothing);
        let mut next = window(10, VALORANT, true);
        next.hwnd = 1234;
        assert!(matches!(
            focus(&mut c, next, t),
            Some(GameCommand::Arm(g)) if g.hwnd == 1234
        ));
    }

    /// WP-R3 item 1, the second root cause ("turning the buffer on and off sometimes works,
    /// sometimes doesn't"): the user turns the buffer off for a game, then on again in the
    /// app or the tray, so the app or the taskbar has focus. Before: the desktop recorded,
    /// not the game. Now: the game records again, on its last window with focus.
    #[test]
    fn on_after_off_records_the_same_game_again() {
        let t = Instant::now();
        let (mut c, _) = scanned_with(GamesConfig::default(), AUTO, t);
        focus(&mut c, window(10, VALORANT, true), t);
        assert!(matches!(c.manual_off(), Some(GameCommand::Disarm(_))));
        focus(&mut c, window(2, FN8_UI, false), t);
        let cmd = c.manual_on();
        assert!(
            matches!(&cmd, Some(GameCommand::Arm(g)) if g.pid == 10),
            "{cmd:?}"
        );
        assert!(matches!(c.wanted(), Wanted::Game(g) if g.pid == 10));

        // The tray `Auto` does the same, with the last window of the game.
        c.manual_off();
        let mut other = window(10, VALORANT, true);
        other.hwnd = 777;
        assert_eq!(focus(&mut c, other, t), None, "the stopped game stays off");
        focus(&mut c, window(1, EXPLORER, true), t);
        let cmd = c.set_mode(BufferMode::Auto);
        assert!(
            matches!(&cmd, Some(GameCommand::Arm(g)) if g.pid == 10 && g.hwnd == 777),
            "{cmd:?}"
        );

        // After the exit of the stopped game, On has no game: the desktop records.
        c.manual_off();
        exited(&mut c, 10, t);
        focus(&mut c, window(2, FN8_UI, false), t);
        assert_eq!(c.manual_on(), None);
        assert_eq!(c.wanted(), Wanted::Desktop);
    }

    /// WP-R3 item 1: the cases of the brief with fake events and a fake clock.
    #[test]
    fn auto_arms_in_each_case_of_the_brief() {
        let t = Instant::now();

        // A game starts while the buffer was off by hand and no game ran.
        let (mut c, _) = scanned_with(GamesConfig::default(), AUTO, t);
        assert_eq!(c.manual_off(), None);
        let cmd = focus(&mut c, window(10, VALORANT, true), t);
        assert_eq!(armed_name(cmd).as_deref(), Some("VALORANT"));
        // `Follow games` off: the manual Off holds until a manual On, and the log says why.
        let (mut c, _) = scanned_with(GamesConfig::default(), MANUAL, t);
        c.manual_off();
        assert_eq!(focus(&mut c, window(10, VALORANT, true), t), None);
        let notes = c.take_notes();
        assert!(
            notes
                .iter()
                .any(|n| n.contains("the buffer is Off until you select Auto or On")),
            "{notes:?}"
        );

        // A game starts during a desktop buffer, and a second game takes the buffer.
        let (mut c, _) = scanned_with(GamesConfig::default(), AUTO_DESKTOP, t);
        assert_eq!(c.wanted(), Wanted::Desktop);
        assert!(matches!(
            focus(&mut c, window(10, VALORANT, true), t),
            Some(GameCommand::Arm(_))
        ));
        assert!(matches!(
            focus(&mut c, window(30, OVERWATCH, true), t),
            Some(GameCommand::Switch(g)) if g.pid == 30
        ));

        // fn8 starts again after an update while a game has focus: the first event comes
        // before the first scan ends. A known game arms at once. A game that only the scan
        // knows (in a window) arms when the scan ends.
        for rules in [AUTO, MANUAL] {
            let starter = FakeStarter::default();
            let mut c = GameController::new(
                GamesConfig::default(),
                rules,
                BufferMode::Auto,
                Box::new(starter),
            );
            c.request_scan(t);
            let cmd = focus(&mut c, window(10, VALORANT, false), t);
            assert_eq!(armed_name(cmd).as_deref(), Some("VALORANT"), "{rules:?}");

            let starter = FakeStarter::default();
            let mut c = GameController::new(
                GamesConfig::default(),
                rules,
                BufferMode::Auto,
                Box::new(starter),
            );
            c.request_scan(t);
            let quiet = window(50, r"E:\Games\Quiet\quiet.exe", false);
            assert_eq!(focus(&mut c, quiet, t), None);
            let mut scan = scan_with_valorant();
            scan.games.push(Game {
                id: "gog:1".into(),
                name: "Quiet Game".into(),
                source: Source::Gog,
                folder: PathBuf::from(r"E:\Games\Quiet"),
            });
            let done = c.on_scan_done(scan, t + Duration::from_secs(4));
            assert_eq!(armed_name(done.command).as_deref(), Some("Quiet Game"));

            // An unknown fullscreen game before the first scan ends: at most 1 s later.
            let starter = FakeStarter::default();
            let mut c = GameController::new(
                GamesConfig::default(),
                rules,
                BufferMode::Auto,
                Box::new(starter),
            );
            c.request_scan(t);
            let unknown = window(70, r"E:\Games\Loud\loud.exe", true);
            assert_eq!(focus(&mut c, unknown, t), None);
            assert_eq!(c.on_deadline(t + SCAN_WAIT / 2), None);
            let cmd = c.on_deadline(t + SCAN_WAIT);
            assert_eq!(armed_name(cmd).as_deref(), Some("loud"));
        }

        // Need 11 and 12 of spec section 21.14: `Off` from each state (a game, `Auto`, the
        // desktop) holds with each rule until `Auto` or `On`; `Auto` arms the game in front
        // at once.
        for rules in [AUTO, AUTO_DESKTOP, MANUAL, MANUAL_DESKTOP] {
            let (mut c, _) = scanned_with(GamesConfig::default(), rules, t);
            focus(&mut c, window(10, VALORANT, true), t);
            assert!(matches!(
                c.set_mode(BufferMode::Off),
                Some(GameCommand::Disarm(_))
            ));
            assert_eq!(c.wanted(), Wanted::Nothing, "{rules:?}");
            assert_eq!(focus(&mut c, window(11, VALORANT, true), t), None);
            c.set_rules(rules);
            assert_eq!(c.wanted(), Wanted::Nothing, "{rules:?}");
            assert_eq!(
                armed_name(c.set_mode(BufferMode::Auto)).as_deref(),
                Some("VALORANT")
            );

            // From the desktop and from `Auto` without a game.
            exited(&mut c, 11, t);
            focus(&mut c, window(1, EXPLORER, true), t);
            assert_eq!(c.set_mode(BufferMode::On), None);
            assert_eq!(c.wanted(), Wanted::Desktop, "{rules:?}");
            assert_eq!(c.set_mode(BufferMode::Auto), None);
            let auto_desktop = if rules.desktop {
                Wanted::Desktop
            } else {
                Wanted::Nothing
            };
            assert_eq!(c.wanted(), auto_desktop, "{rules:?}");
            assert_eq!(c.set_mode(BufferMode::Off), None);
            assert_eq!(c.wanted(), Wanted::Nothing, "{rules:?}");
            assert!(!c.is_enabled());
            assert_eq!(c.mode(), BufferMode::Off);
        }
    }

    /// WP-R3 acceptance 2: each decision writes exactly one line with its reason. The same
    /// program with the same reason writes no second line (no line at each Alt+Tab).
    #[test]
    fn each_decision_writes_one_line_with_its_reason() {
        let t = Instant::now();
        let (mut c, _) = scanned_with(GamesConfig::default(), AUTO, t);
        let lines = |c: &mut GameController, w: ForegroundWindow| {
            focus(c, w, t);
            c.take_notes()
        };
        let one = |notes: Vec<String>, part: &str| {
            assert_eq!(notes.len(), 1, "{notes:?}");
            assert!(notes[0].contains(part), "{notes:?}");
            assert!(!notes[0].contains('\n'));
        };
        one(
            lines(&mut c, window(1, EXPLORER, true)),
            "Auto: explorer.exe, process 1 does not arm: it is no game (index file).",
        );
        assert_eq!(
            lines(&mut c, window(1, EXPLORER, true)),
            Vec::<String>::new()
        );
        one(
            lines(&mut c, window(5, r"C:\Tools\notes.exe", false)),
            "does not arm: an unknown program without a fullscreen window",
        );
        one(
            lines(&mut c, window(6, r"C:\Windows\System32\msrdc.exe", true)),
            "Auto: msrdc.exe, process 6 does not arm: it is no game (index file).",
        );
        let mut no_path = window(7, "", true);
        no_path.exe.clear();
        one(
            lines(&mut c, no_path),
            "Auto: process 7 does not arm: Windows gave no program path",
        );
        one(
            lines(&mut c, window(10, VALORANT, true)),
            "Auto: VALORANT (VALORANT-Win64-Shipping.exe, process 10) arms: it is in the folder of a game that the scan found.",
        );
        one(
            lines(&mut c, window(30, OVERWATCH, true)),
            "Auto: Overwatch (Overwatch.exe, process 30) takes the buffer:",
        );
        c.manual_off();
        one(
            lines(&mut c, window(30, OVERWATCH, true)),
            "does not arm: you turned the buffer off for this game, until it closes.",
        );
        c.manual_on();
        one(
            c.take_notes(),
            "Overwatch (Overwatch.exe, process 30) arms again",
        );
        c.set_mode(BufferMode::Off);
        one(
            lines(&mut c, window(10, VALORANT, true)),
            "does not arm: the buffer is Off until you select Auto or On.",
        );
    }

    /// WP-R3 acceptance 4: `msrdc.exe` does not arm in fullscreen, and an unknown program
    /// in a window of 450 x 220 does not arm (its fullscreen flag is false: the watcher
    /// gives no fullscreen flag below 640 x 360, `fn8_input` test
    /// `a_small_client_area_is_never_fullscreen`).
    #[test]
    fn remote_desktop_and_a_small_unknown_window_do_not_arm() {
        let t = Instant::now();
        let (mut c, _) = scanned_with(GamesConfig::default(), AUTO, t);
        for exe in [
            r"C:\Program Files\WindowsApps\Microsoft.RemoteDesktop\msrdc.exe",
            r"C:\Windows\System32\mstsc.exe",
        ] {
            assert_eq!(focus(&mut c, window(20, exe, true), t), None, "{exe}");
        }
        let small = window(21, r"C:\Tools\Client\client.exe", false);
        assert_eq!(focus(&mut c, small, t), None);
        assert_eq!(c.wanted(), Wanted::Nothing);
    }
}
