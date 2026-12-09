//! Which app goes into which track (WP-A6): the music apps, the apps of a Desktop clip, and
//! the rules that keep each app in one track only.
//!
//! The owner (2026-12-06): "in one of recent clips i could tell game audio, discord audio and
//! music audio were all getting recorded, but i would like to split them all, is that
//! feasible without modifying the system too much (device?)". No device changes: WASAPI
//! process loopback taps the sound of one process tree on every output device.
//!
//! - [`TrackId::Discord`]: the root of each Discord client ([`crate::DISCORD_EXES`]).
//! - [`TrackId::Music`]: the root of each music app and browser ([`MUSIC_EXES`]). The owner
//!   accepts that all browser sound counts as music.
//! - [`TrackId::Game`]: the game tree (the primary source of the capture), or in a Desktop
//!   clip (no game) every other app that plays sound. fn8 finds those apps through the audio
//!   sessions of all active render devices.
//!
//! Process loopback always takes a whole process tree. So one app is never attached under a
//! process whose tree holds an app that is already attached (or the other way round), and a
//! Desktop app whose tree holds Discord, a music app or fn8 is left out.
//!
//! What stays out of a Desktop clip, and why:
//!
//! - The Windows system sounds session (process ID 0): it belongs to no app process tree, so
//!   process loopback cannot target it.
//! - fn8 itself ([`FN8_EXES`] and the recording process, with their child processes such as
//!   the WebView2 of the editor): the confirmation sound and the editor playback must not go
//!   into the clips.
//! - Discord with `audio.discord_voice = false`, and the music apps with `audio.music = false`.
//! - The Windows audio engine and the sound mixer apps ([`AUDIO_ROUTER_EXES`], for example
//!   SteelSeries Sonar or Voicemeeter): they play the sound of other apps again on the
//!   headset, so their tree would count those apps twice.
//! - A Desktop app whose process tree holds one of the apps above, for example
//!   `explorer.exe`: its own sound would bring theirs.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use fn8_types::tracks::TrackId;
use wasapi::{AudioSessionManager, DeviceEnumerator, Direction, SessionState};
use windows::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN,
};

use crate::discord::{
    AppRoot, ProcessInfo, find_app_roots, is_discord_exe, list_running_processes,
};

/// Executable names of the apps whose sound goes into the `Music` track: music players and
/// browsers (owner choice, 2026-12-06). `msedgewebview2.exe` is not in the list: fn8's own
/// window uses it.
pub const MUSIC_EXES: &[&str] = &[
    "Spotify.exe",
    "AppleMusic.exe",
    "iTunes.exe",
    "foobar2000.exe",
    "AIMP.exe",
    "MusicBee.exe",
    "vlc.exe",
    "TIDAL.exe",
    "Deezer.exe",
    "Amazon Music.exe",
    "chrome.exe",
    "msedge.exe",
    "firefox.exe",
    "brave.exe",
    "opera.exe",
    "vivaldi.exe",
    "zen.exe",
    "Arc.exe",
];

/// Executable names of fn8's own programs. Their sound never goes into a clip.
pub const FN8_EXES: &[&str] = &["fn8.exe", "fn8-ui.exe", "fn8-update.exe"];

/// Executable names of the Windows audio engine and of the sound mixer apps that play the
/// sound of other apps again (a mix sent to the headset). Their sound never goes into the
/// `Game` track of a Desktop clip: the apps in the mix are captured on their own.
pub const AUDIO_ROUTER_EXES: &[&str] = &[
    "audiodg.exe",
    "SteelSeriesSonar.exe",
    "voicemeeter.exe",
    "voicemeeter_x64.exe",
    "voicemeeterpro.exe",
    "voicemeeterpro_x64.exe",
    "voicemeeter8.exe",
    "voicemeeter8x64.exe",
    "WaveLink.exe",
    "NVIDIA Broadcast.exe",
];

/// Interval between process scans for Discord and music apps that start or exit.
pub(crate) const PROCESS_RESCAN_INTERVAL: Duration = Duration::from_secs(5);

/// Interval between reads of the audio sessions in a Desktop clip. A new app is attached
/// within this time plus one process scan after its first sound (limit: 2 s).
pub(crate) const SESSION_POLL_INTERVAL: Duration = Duration::from_secs(1);

/// Deepest process tree that the ancestor walk follows. It also ends a parent loop that a
/// reused process ID can make.
const MAX_TREE_DEPTH: usize = 64;

/// Returns `true` when `exe` is in [`MUSIC_EXES`] (ASCII case-insensitive).
pub fn is_music_exe(exe: &str) -> bool {
    MUSIC_EXES.iter().any(|name| exe.eq_ignore_ascii_case(name))
}

/// Returns `true` when `exe` is in [`FN8_EXES`] (ASCII case-insensitive).
pub fn is_fn8_exe(exe: &str) -> bool {
    FN8_EXES.iter().any(|name| exe.eq_ignore_ascii_case(name))
}

/// Returns `true` when `exe` is in [`AUDIO_ROUTER_EXES`] (ASCII case-insensitive).
pub fn is_audio_router_exe(exe: &str) -> bool {
    AUDIO_ROUTER_EXES
        .iter()
        .any(|name| exe.eq_ignore_ascii_case(name))
}

/// Finds the root process of each running music app and browser tree in `processes`.
pub fn find_music_roots(processes: &[ProcessInfo]) -> Vec<AppRoot> {
    find_app_roots(processes, is_music_exe)
}

/// One audio session of a render device: an app that opened a sound stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AudioSession {
    /// The process that owns the session. `0` for the Windows system sounds session.
    pub pid: u32,
    /// The session plays sound now (`AudioSessionStateActive`).
    pub active: bool,
}

/// One app tree that the capture attaches by process loopback, and its track.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppSource {
    /// The process ID that the loopback targets (with its process tree).
    pub pid: u32,
    /// The executable file name, for the log.
    pub exe: String,
    /// The track of its sound.
    pub track: TrackId,
}

/// What [`route_sources`] attaches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RouteRules {
    /// The game process (the primary source of the capture), or `None` in a Desktop clip. An
    /// app tree that holds the game, or that the game tree holds, is not attached: the game
    /// wins (a browser game is in `Game` only).
    pub game_pid: Option<u32>,
    /// Attach the Discord clients to `Discord` (`audio.discord_voice`).
    pub discord: bool,
    /// Attach the music apps and browsers to `Music` (`audio.music`).
    pub music: bool,
    /// A Desktop clip: attach every other app with an active audio session to `Game`.
    pub desktop: bool,
    /// The process ID of the recording process (fn8).
    pub own_pid: u32,
}

/// The group of an app for the routing rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AppClass {
    Other,
    Fn8,
    Discord,
    Music,
    /// The audio engine or a sound mixer app ([`AUDIO_ROUTER_EXES`]).
    Router,
}

/// The parent links of a process snapshot.
struct ProcessTree<'a> {
    by_pid: HashMap<u32, &'a ProcessInfo>,
}

impl<'a> ProcessTree<'a> {
    fn new(processes: &'a [ProcessInfo]) -> ProcessTree<'a> {
        ProcessTree {
            by_pid: processes
                .iter()
                .filter(|p| p.pid != 0)
                .map(|p| (p.pid, p))
                .collect(),
        }
    }

    fn get(&self, pid: u32) -> Option<&'a ProcessInfo> {
        self.by_pid.get(&pid).copied()
    }

    /// `pid` and then its ancestors, nearest first.
    fn chain(&self, pid: u32) -> impl Iterator<Item = &'a ProcessInfo> + '_ {
        let mut next = self.get(pid);
        std::iter::from_fn(move || {
            let current = next?;
            next = (current.parent_pid != current.pid)
                .then(|| self.get(current.parent_pid))
                .flatten();
            Some(current)
        })
        .take(MAX_TREE_DEPTH)
    }

    /// True when `ancestor` is a strict ancestor of `pid`.
    fn is_ancestor(&self, ancestor: u32, pid: u32) -> bool {
        self.chain(pid).skip(1).any(|p| p.pid == ancestor)
    }

    /// True when one tree holds the other: the same process, or an ancestor either way.
    fn related(&self, a: u32, b: u32) -> bool {
        a == b || self.is_ancestor(a, b) || self.is_ancestor(b, a)
    }

    /// The nearest process of the chain of `pid` that belongs to fn8, Discord, a music app
    /// or a sound mixer app.
    fn class(&self, pid: u32, own_pid: u32) -> AppClass {
        for p in self.chain(pid) {
            if p.pid == own_pid || is_fn8_exe(&p.exe) {
                return AppClass::Fn8;
            }
            if is_discord_exe(&p.exe) {
                return AppClass::Discord;
            }
            if is_music_exe(&p.exe) {
                return AppClass::Music;
            }
            if is_audio_router_exe(&p.exe) {
                return AppClass::Router;
            }
        }
        AppClass::Other
    }

    fn depth(&self, pid: u32) -> usize {
        self.chain(pid).count()
    }

    /// Finds the root processes matching `is_member` using this tree's existing PID map,
    /// avoiding rebuilding a separate `HashMap` per category.
    fn find_roots(
        &self,
        processes: &[ProcessInfo],
        is_member: impl Fn(&str) -> bool,
    ) -> Vec<AppRoot> {
        let mut roots: Vec<AppRoot> = processes
            .iter()
            .filter(|p| p.pid != 0 && is_member(&p.exe))
            .filter(|p| {
                if p.parent_pid == p.pid {
                    return true;
                }
                match self.get(p.parent_pid) {
                    Some(parent) => !parent.exe.eq_ignore_ascii_case(&p.exe),
                    None => true,
                }
            })
            .map(|p| AppRoot {
                pid: p.pid,
                exe: p.exe.clone(),
            })
            .collect();
        roots.sort_by_key(|r| r.pid);
        roots.dedup_by_key(|r| r.pid);
        roots
    }
}

/// The app trees to attach, each with its track, so that no app is in two tracks.
///
/// - `processes`: the process snapshot. `sessions`: the audio sessions of all active render
///   devices (used only when `rules.desktop`). `keep`: the processes now attached to `Game`
///   in a Desktop clip; they stay while they run, also when their session went quiet.
/// - Order of priority: the game, Discord, music, the kept Desktop apps, then new Desktop
///   apps (nearest the top of their tree first, then by process ID). A tree related to one
///   that is taken (the same process, an ancestor or a descendant) is left out.
/// - A Desktop app is only an app outside fn8, Discord and the music apps, and its tree must
///   hold none of them (see the module documentation).
pub fn route_sources(
    processes: &[ProcessInfo],
    sessions: &[AudioSession],
    keep: &[u32],
    rules: &RouteRules,
) -> Vec<AppSource> {
    let tree = ProcessTree::new(processes);
    let mut taken: Vec<u32> = rules.game_pid.into_iter().collect();
    let mut out = Vec::new();
    let mut take = |pid: u32, exe: &str, track: TrackId, taken: &mut Vec<u32>| {
        if taken.iter().any(|&t| tree.related(t, pid)) {
            return;
        }
        taken.push(pid);
        out.push(AppSource {
            pid,
            exe: exe.to_owned(),
            track,
        });
    };

    if rules.discord {
        for root in tree.find_roots(processes, is_discord_exe) {
            if tree.class(root.pid, rules.own_pid) == AppClass::Discord {
                take(root.pid, &root.exe, TrackId::Discord, &mut taken);
            }
        }
    }
    if rules.music {
        for root in tree.find_roots(processes, is_music_exe) {
            if tree.class(root.pid, rules.own_pid) == AppClass::Music {
                take(root.pid, &root.exe, TrackId::Music, &mut taken);
            }
        }
    }
    if rules.desktop {
        let reserved: Vec<u32> = tree
            .by_pid
            .keys()
            .copied()
            .filter(|&pid| tree.class(pid, rules.own_pid) != AppClass::Other)
            .collect();
        let mut candidates: Vec<u32> = keep
            .iter()
            .copied()
            .filter(|&pid| tree.get(pid).is_some())
            .collect();
        let known: HashSet<u32> = candidates.iter().copied().collect();
        let mut fresh: Vec<u32> = sessions
            .iter()
            .filter(|s| s.active && s.pid != 0 && !known.contains(&s.pid))
            .map(|s| s.pid)
            .collect();
        fresh.sort_by_key(|&pid| (tree.depth(pid), pid));
        fresh.dedup();
        candidates.extend(fresh);
        for pid in candidates {
            let Some(process) = tree.get(pid) else {
                continue;
            };
            if tree.class(pid, rules.own_pid) != AppClass::Other
                || reserved.iter().any(|&r| tree.is_ancestor(pid, r))
            {
                continue;
            }
            take(pid, &process.exe, TrackId::Game, &mut taken);
        }
    }
    out
}

/// What the capture reads of the system: the processes and the audio sessions. Live: a
/// process snapshot and the session lists of the render devices. Tests use a fake.
pub(crate) trait SystemView {
    /// The running processes synchronously. Empty when the snapshot fails.
    fn processes(&mut self) -> Vec<ProcessInfo>;
    /// Requests a background process scan when supported. Returns `true` if queued
    /// asynchronously (delivered later by [`SystemView::poll_processes`]), or `false` to
    /// fall back to [`SystemView::processes`].
    fn request_processes(&mut self) -> bool {
        false
    }
    /// Returns a completed asynchronous process snapshot if one is ready.
    fn poll_processes(&mut self) -> Option<Vec<ProcessInfo>> {
        None
    }
    /// The audio sessions of all active render devices.
    fn sessions(&mut self) -> Vec<AudioSession>;
}

struct ScanShared {
    state: Mutex<ScanState>,
    wake: Condvar,
    ready: AtomicBool,
}

struct ScanState {
    stop: bool,
    requested: u64,
    latest: Option<Vec<ProcessInfo>>,
}

/// Low-priority background thread that runs `CreateToolhelp32Snapshot` off `fn8-audio`.
struct BackgroundProcessScanner {
    shared: Arc<ScanShared>,
    worker: Option<JoinHandle<()>>,
}

impl BackgroundProcessScanner {
    fn spawn<F>(mut scan: F) -> Result<Self, std::io::Error>
    where
        F: FnMut() -> Vec<ProcessInfo> + Send + 'static,
    {
        let shared = Arc::new(ScanShared {
            state: Mutex::new(ScanState {
                stop: false,
                requested: 0,
                latest: None,
            }),
            wake: Condvar::new(),
            ready: AtomicBool::new(false),
        });
        let worker_shared = Arc::clone(&shared);
        let worker = thread::Builder::new()
            .name("fn8-audio-scan".to_owned())
            .spawn(move || {
                // SAFETY: Setting the current thread to background scheduling mode is valid
                // for any thread; if Windows rejects it, we continue at normal priority.
                let _ =
                    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN) };
                let mut seen = 0u64;
                loop {
                    let target = {
                        let mut guard = worker_shared
                            .state
                            .lock()
                            .unwrap_or_else(|p| p.into_inner());
                        while !guard.stop && guard.requested == seen {
                            guard = worker_shared
                                .wake
                                .wait(guard)
                                .unwrap_or_else(|p| p.into_inner());
                        }
                        if guard.stop {
                            return;
                        }
                        guard.requested
                    };
                    let processes = scan();
                    {
                        let mut guard = worker_shared
                            .state
                            .lock()
                            .unwrap_or_else(|p| p.into_inner());
                        if guard.stop {
                            return;
                        }
                        guard.latest = Some(processes);
                        worker_shared.ready.store(true, Ordering::Release);
                    }
                    seen = target;
                }
            })?;
        Ok(Self {
            shared,
            worker: Some(worker),
        })
    }

    fn request(&self) {
        let mut guard = self.shared.state.lock().unwrap_or_else(|p| p.into_inner());
        guard.requested = guard.requested.wrapping_add(1);
        self.shared.wake.notify_one();
    }

    fn poll(&self) -> Option<Vec<ProcessInfo>> {
        if !self.shared.ready.load(Ordering::Acquire) {
            return None;
        }
        let mut guard = self.shared.state.lock().unwrap_or_else(|p| p.into_inner());
        self.shared.ready.store(false, Ordering::Release);
        guard.latest.take()
    }
}

impl Drop for BackgroundProcessScanner {
    fn drop(&mut self) {
        {
            let mut guard = self.shared.state.lock().unwrap_or_else(|p| p.into_inner());
            guard.stop = true;
            self.shared.wake.notify_all();
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn scan_live_processes() -> Vec<ProcessInfo> {
    list_running_processes().unwrap_or_else(|err| {
        tracing::warn!("failed to enumerate processes for the app scan: {err}");
        Vec::new()
    })
}

/// The live [`SystemView`]. Create and use it on the audio thread (COM objects).
pub(crate) struct LiveView {
    managers: Vec<AudioSessionManager>,
    devices_due: Option<Instant>,
    scanner: Option<BackgroundProcessScanner>,
    scanner_failed: bool,
}

impl LiveView {
    /// A view without session managers yet: the first session read lists the devices.
    pub(crate) fn new() -> LiveView {
        LiveView {
            managers: Vec::new(),
            devices_due: None,
            scanner: None,
            scanner_failed: false,
        }
    }

    /// The session managers of the active render devices. The list follows a device that
    /// was added or removed within [`PROCESS_RESCAN_INTERVAL`].
    fn refresh_devices(&mut self) {
        let now = Instant::now();
        if self.devices_due.is_some_and(|due| now < due) {
            return;
        }
        self.devices_due = Some(now + PROCESS_RESCAN_INTERVAL);
        let collection = match DeviceEnumerator::new()
            .and_then(|e| e.get_device_collection(Direction::Render))
        {
            Ok(c) => c,
            Err(err) => {
                tracing::warn!("cannot list the output devices: {err}");
                return;
            }
        };
        self.managers = (&collection)
            .into_iter()
            .filter_map(|device| device.and_then(|d| d.get_iaudiosessionmanager()).ok())
            .collect();
    }
}

impl SystemView for LiveView {
    fn processes(&mut self) -> Vec<ProcessInfo> {
        scan_live_processes()
    }

    fn request_processes(&mut self) -> bool {
        if self.scanner.is_none() && !self.scanner_failed {
            match BackgroundProcessScanner::spawn(scan_live_processes) {
                Ok(scanner) => self.scanner = Some(scanner),
                Err(err) => {
                    tracing::warn!(
                        "cannot start background process scanner ({err}); scanning on audio thread"
                    );
                    self.scanner_failed = true;
                }
            }
        }
        if let Some(scanner) = &self.scanner {
            scanner.request();
            true
        } else {
            false
        }
    }

    fn poll_processes(&mut self) -> Option<Vec<ProcessInfo>> {
        self.scanner
            .as_ref()
            .and_then(BackgroundProcessScanner::poll)
    }

    fn sessions(&mut self) -> Vec<AudioSession> {
        self.refresh_devices();
        let mut out = Vec::new();
        for manager in &self.managers {
            let Ok(sessions) = manager.get_audiosessionenumerator() else {
                continue;
            };
            let count = sessions.get_count().unwrap_or(0);
            for index in 0..count {
                let Ok(session) = sessions.get_session(index) else {
                    continue;
                };
                let (Ok(pid), Ok(state)) = (session.get_process_id(), session.get_state()) else {
                    continue;
                };
                out.push(AudioSession {
                    pid,
                    active: state == SessionState::Active,
                });
            }
        }
        out
    }
}

/// Picks the app trees that the capture attaches, and when (see [`AppRouter`]).
pub(crate) trait AppPlanner {
    /// The apps to attach when something changed or a scan was due at `now`, else `None`.
    /// `keep`: the Desktop apps attached now. `force`: scan now (after a stream failed).
    fn wanted(&mut self, now: Instant, keep: &[u32], force: bool) -> Option<Vec<AppSource>>;
}

/// Decides when the capture rereads the system and which apps it attaches: a process scan
/// every [`PROCESS_RESCAN_INTERVAL`], and in a Desktop clip the sessions every
/// [`SESSION_POLL_INTERVAL`] with a process scan as soon as an unknown process plays sound.
pub(crate) struct AppRouter {
    rules: RouteRules,
    view: Box<dyn SystemView>,
    processes: Vec<ProcessInfo>,
    sessions: Vec<AudioSession>,
    active: Vec<u32>,
    process_due: Option<Instant>,
    session_due: Option<Instant>,
}

impl AppRouter {
    /// A router that reads the system through `view`. The first [`AppPlanner::wanted`] call
    /// reads everything.
    pub(crate) fn new(rules: RouteRules, view: Box<dyn SystemView>) -> AppRouter {
        AppRouter {
            rules,
            view,
            processes: Vec::new(),
            sessions: Vec::new(),
            active: Vec::new(),
            process_due: None,
            session_due: None,
        }
    }
}

impl AppPlanner for AppRouter {
    fn wanted(&mut self, now: Instant, keep: &[u32], force: bool) -> Option<Vec<AppSource>> {
        let due = |at: Option<Instant>| force || at.is_none_or(|at| now >= at);
        let mut changed = false;
        if let Some(processes) = self.view.poll_processes() {
            self.processes = processes;
            changed = true;
        }
        let initial_scan = self.process_due.is_none();
        let mut scan_processes = due(self.process_due);
        if self.rules.desktop && due(self.session_due) {
            self.session_due = Some(now + SESSION_POLL_INTERVAL);
            self.sessions = self.view.sessions();
            let mut active: Vec<u32> = self
                .sessions
                .iter()
                .filter(|s| s.active && s.pid != 0)
                .map(|s| s.pid)
                .collect();
            active.sort_unstable();
            active.dedup();
            if active != self.active {
                changed = true;
                let known: HashSet<u32> = self.processes.iter().map(|p| p.pid).collect();
                scan_processes |= active.iter().any(|pid| !known.contains(pid));
                self.active = active;
            }
        }
        if scan_processes {
            self.process_due = Some(now + PROCESS_RESCAN_INTERVAL);
            if initial_scan || !self.view.request_processes() {
                self.processes = self.view.processes();
                changed = true;
            }
        }
        changed.then(|| route_sources(&self.processes, &self.sessions, keep, &self.rules))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(pid: u32, parent_pid: u32, exe: &str) -> ProcessInfo {
        ProcessInfo {
            pid,
            parent_pid,
            exe: exe.to_owned(),
        }
    }

    fn active(pid: u32) -> AudioSession {
        AudioSession { pid, active: true }
    }

    const OWN: u32 = 900;

    /// A desktop: explorer starts Steam (which starts a game), Spotify, Discord, a browser,
    /// fn8 (with its WebView2) and a video call app; svchost hosts an unrelated service.
    fn desktop() -> Vec<ProcessInfo> {
        vec![
            p(4, 0, "System"),
            p(10, 4, "svchost.exe"),
            p(100, 4, "explorer.exe"),
            p(200, 100, "steam.exe"),
            p(210, 200, "steamwebhelper.exe"),
            p(220, 200, "Portal2.exe"),
            p(300, 100, "Spotify.exe"),
            p(301, 300, "Spotify.exe"),
            p(400, 100, "Discord.exe"),
            p(401, 400, "Discord.exe"),
            p(500, 100, "zen.exe"),
            p(501, 500, "zen.exe"),
            p(800, 100, "fn8-ui.exe"),
            p(801, 800, "msedgewebview2.exe"),
            p(OWN, 800, "fn8.exe"),
            p(600, 100, "Zoom.exe"),
            p(1100, 100, "SteelSeriesGG.exe"),
            p(1101, 1100, "SteelSeriesSonar.exe"),
            p(1200, 4, "audiodg.exe"),
        ]
    }

    fn rules(game_pid: Option<u32>, desktop: bool) -> RouteRules {
        RouteRules {
            game_pid,
            discord: true,
            music: true,
            desktop,
            own_pid: OWN,
        }
    }

    fn by_track(sources: &[AppSource]) -> Vec<(u32, TrackId)> {
        sources.iter().map(|s| (s.pid, s.track)).collect()
    }

    #[test]
    fn music_list_matches_players_and_browsers_but_not_webview2() {
        for exe in [
            "spotify.exe",
            "Spotify.exe",
            "chrome.exe",
            "zen.exe",
            "ARC.EXE",
            "Amazon Music.exe",
        ] {
            assert!(is_music_exe(exe), "{exe}");
        }
        for exe in [
            "msedgewebview2.exe",
            "Discord.exe",
            "Overwatch.exe",
            "fn8.exe",
        ] {
            assert!(!is_music_exe(exe), "{exe}");
        }
        assert!(is_fn8_exe("FN8-UI.EXE"));
        assert!(is_audio_router_exe("steelseriessonar.exe"));
    }

    #[test]
    fn game_mode_attaches_discord_and_each_music_root() {
        let sources = route_sources(&desktop(), &[], &[], &rules(Some(220), false));
        assert_eq!(
            by_track(&sources),
            vec![
                (400, TrackId::Discord),
                (300, TrackId::Music),
                (500, TrackId::Music)
            ]
        );
        let off = RouteRules {
            discord: false,
            music: false,
            ..rules(Some(220), false)
        };
        assert!(route_sources(&desktop(), &[], &[], &off).is_empty());
    }

    /// Acceptance 4: a browser game is in `Game` only.
    #[test]
    fn a_browser_game_wins_over_music() {
        // The game is the browser root.
        let sources = route_sources(&desktop(), &[], &[], &rules(Some(500), false));
        assert_eq!(
            by_track(&sources),
            vec![(400, TrackId::Discord), (300, TrackId::Music)]
        );
        // The game is a browser child process: its root holds it.
        let sources = route_sources(&desktop(), &[], &[], &rules(Some(501), false));
        assert_eq!(
            by_track(&sources),
            vec![(400, TrackId::Discord), (300, TrackId::Music)]
        );
    }

    /// Acceptance 3 (routing): each app in its own track and in no other.
    #[test]
    fn desktop_routes_each_app_to_one_track() {
        let sessions = [
            active(220), // the game: Game
            active(210), // Steam's web helper: Game
            active(301), // Spotify child: in the Spotify tree
            active(401), // Discord child: in the Discord tree
            active(501), // browser child: in the browser tree
            active(801), // fn8's WebView2: never
            active(OWN), // fn8: never
            active(0),   // system sounds: never
            AudioSession {
                pid: 600,
                active: false,
            }, // silent call app
            active(100), // explorer: holds Spotify, Discord, fn8
            active(4242), // an unknown process: wait for the next scan
            active(1101), // Sonar plays the mix of the other apps again: never
            active(1100), // SteelSeries GG holds Sonar: left out
            active(1200), // the Windows audio engine: never
        ];
        let sources = route_sources(&desktop(), &sessions, &[], &rules(None, true));
        assert_eq!(
            by_track(&sources),
            vec![
                (400, TrackId::Discord),
                (300, TrackId::Music),
                (500, TrackId::Music),
                (210, TrackId::Game),
                (220, TrackId::Game),
            ]
        );
        // No app in 2 trees.
        let processes = desktop();
        let tree = ProcessTree::new(&processes);
        for (i, a) in sources.iter().enumerate() {
            for b in &sources[i + 1..] {
                assert!(!tree.related(a.pid, b.pid), "{a:?} and {b:?} overlap");
            }
        }
    }

    #[test]
    fn desktop_takes_the_top_of_a_tree_and_keeps_attached_apps() {
        let sessions = [active(220), active(200)];
        let sources = route_sources(&desktop(), &sessions, &[], &rules(None, true));
        // Steam holds the game: attaching Steam takes both.
        assert!(by_track(&sources).ends_with(&[(200, TrackId::Game)]));
        // An app attached before stays first, so the newer ancestor is left out.
        let kept = route_sources(&desktop(), &sessions, &[220], &rules(None, true));
        assert!(by_track(&kept).ends_with(&[(220, TrackId::Game)]));
        // A kept app that exited goes.
        let sources = route_sources(&desktop(), &[], &[220, 7777], &rules(None, true));
        assert!(by_track(&sources).ends_with(&[(220, TrackId::Game)]));
        assert!(sources.iter().all(|s| s.pid != 7777));
    }

    /// Acceptance 2 (routing): `audio.music = false` records no music app at all.
    #[test]
    fn music_off_keeps_music_apps_out_of_every_track() {
        let sessions = [active(301), active(501), active(220)];
        let off = RouteRules {
            music: false,
            discord: false,
            ..rules(None, true)
        };
        let sources = route_sources(&desktop(), &sessions, &[], &off);
        assert_eq!(by_track(&sources), vec![(220, TrackId::Game)]);
        // A Desktop app whose tree holds a music app is left out too.
        let mut processes = desktop();
        processes.push(p(700, 220, "chrome.exe"));
        let sources = route_sources(&processes, &[active(220)], &[], &off);
        assert!(sources.is_empty(), "{sources:?}");
    }

    struct FakeView {
        processes: Vec<ProcessInfo>,
        sessions: Vec<AudioSession>,
        process_reads: usize,
        session_reads: usize,
    }

    impl SystemView for std::rc::Rc<std::cell::RefCell<FakeView>> {
        fn processes(&mut self) -> Vec<ProcessInfo> {
            let mut view = self.borrow_mut();
            view.process_reads += 1;
            view.processes.clone()
        }
        fn sessions(&mut self) -> Vec<AudioSession> {
            let mut view = self.borrow_mut();
            view.session_reads += 1;
            view.sessions.clone()
        }
    }

    #[test]
    fn router_reads_sessions_each_second_and_processes_on_demand() {
        let view = std::rc::Rc::new(std::cell::RefCell::new(FakeView {
            processes: desktop(),
            sessions: Vec::new(),
            process_reads: 0,
            session_reads: 0,
        }));
        let mut router = AppRouter::new(rules(None, true), Box::new(view.clone()));
        let t0 = Instant::now();
        let first = router
            .wanted(t0, &[], false)
            .expect("the first call routes");
        assert_eq!(first.len(), 3);
        assert!(
            router
                .wanted(t0 + Duration::from_millis(500), &[], false)
                .is_none()
        );
        // Nothing changed at the next session read: no routing, no process scan.
        assert!(
            router
                .wanted(t0 + Duration::from_secs(1), &[], false)
                .is_none()
        );
        assert_eq!(view.borrow().process_reads, 1);
        assert_eq!(view.borrow().session_reads, 2);
        // A new process starts to play: one session read and one process scan later it routes.
        {
            let mut v = view.borrow_mut();
            v.processes.push(p(1000, 100, "Overwatch.exe"));
            v.sessions.push(active(1000));
        }
        let routed = router
            .wanted(t0 + Duration::from_secs(2), &[], false)
            .expect("a new session routes");
        assert!(routed.contains(&AppSource {
            pid: 1000,
            exe: "Overwatch.exe".into(),
            track: TrackId::Game
        }));
        assert_eq!(view.borrow().process_reads, 2);
        // The process scan is due 5 s after the last one.
        assert!(
            router
                .wanted(t0 + Duration::from_secs(6), &[1000], false)
                .is_none()
        );
        assert!(
            router
                .wanted(t0 + Duration::from_secs(7), &[1000], false)
                .is_some()
        );
        assert!(
            router
                .wanted(t0 + Duration::from_millis(7_100), &[1000], true)
                .is_some()
        );
    }

    #[test]
    fn router_in_game_mode_reads_no_sessions() {
        let view = std::rc::Rc::new(std::cell::RefCell::new(FakeView {
            processes: desktop(),
            sessions: vec![active(220)],
            process_reads: 0,
            session_reads: 0,
        }));
        let mut router = AppRouter::new(rules(Some(220), false), Box::new(view.clone()));
        let t0 = Instant::now();
        assert_eq!(router.wanted(t0, &[], false).unwrap().len(), 3);
        assert!(
            router
                .wanted(t0 + Duration::from_secs(3), &[], false)
                .is_none()
        );
        assert!(
            router
                .wanted(t0 + Duration::from_secs(5), &[], false)
                .is_some()
        );
        assert_eq!(view.borrow().session_reads, 0);
    }

    struct AsyncFakeView {
        initial: Vec<ProcessInfo>,
        scanner: BackgroundProcessScanner,
    }

    impl SystemView for AsyncFakeView {
        fn processes(&mut self) -> Vec<ProcessInfo> {
            self.initial.clone()
        }

        fn request_processes(&mut self) -> bool {
            self.scanner.request();
            true
        }

        fn poll_processes(&mut self) -> Option<Vec<ProcessInfo>> {
            self.scanner.poll()
        }

        fn sessions(&mut self) -> Vec<AudioSession> {
            Vec::new()
        }
    }

    #[test]
    fn background_scanner_runs_off_audio_thread_and_delivers_updates() {
        let caller_id = thread::current().id();
        let scan_thread_id = Arc::new(Mutex::new(None));
        let recorded_id = Arc::clone(&scan_thread_id);
        let updated = {
            let mut list = desktop();
            list.push(p(777, 100, "DiscordPTB.exe"));
            list
        };
        let scanner = BackgroundProcessScanner::spawn(move || {
            *recorded_id.lock().unwrap() = Some(thread::current().id());
            updated.clone()
        })
        .expect("spawn scanner");
        let view = AsyncFakeView {
            initial: desktop(),
            scanner,
        };
        let mut router = AppRouter::new(rules(Some(220), false), Box::new(view));
        let t0 = Instant::now();

        // First call scans synchronously so startup attaches initial sources immediately.
        let initial = router
            .wanted(t0, &[], true)
            .expect("initial scan routes immediately");
        assert_eq!(initial.len(), 3);
        assert!(scan_thread_id.lock().unwrap().is_none());

        // 5 s later: queues background scan without blocking; poll picks up the new DiscordPTB.
        assert!(
            router
                .wanted(t0 + PROCESS_RESCAN_INTERVAL, &[], false)
                .is_none()
        );
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut delivered = None;
        while Instant::now() < deadline {
            if let Some(sources) = router.wanted(
                t0 + PROCESS_RESCAN_INTERVAL + Duration::from_millis(10),
                &[],
                false,
            ) {
                delivered = Some(sources);
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
        let delivered = delivered.expect("background scan must deliver updated sources");
        assert!(
            delivered
                .iter()
                .any(|s| s.pid == 777 && s.track == TrackId::Discord)
        );
        let worker_id = scan_thread_id.lock().unwrap().expect("background scan ran");
        assert_ne!(
            worker_id, caller_id,
            "process scan must run off the caller (audio) thread"
        );
    }
}
