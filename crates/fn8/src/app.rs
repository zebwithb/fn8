//! The console program: settings, game detection, the buffer, the save key, the save thread,
//! the tray icon, the IPC server for the fn8 app, and the Win32 message loop.

#[path = "tray.rs"]
pub mod tray;

use std::collections::HashMap;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, ExitCode, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::Context;
use crossbeam_channel::{Receiver, Sender, select};
use fn8_audio::TalkSwitch;
use fn8_capture::{CaptureTarget, SyntheticMode, game_window, qpc_now};
use fn8_encode::{PipelineStats, RegionTap};
use fn8_highlights::{ClipPlan, GameDetector, LogOnly, SAMPLE_INTERVAL, Switches, detector_for};
use fn8_input::{FULLSCREEN_SLACK_PX, GameWatcher, HotkeyKeys, HotkeyListener, Rect};
use fn8_library::{Library, LibraryError};
use fn8_media::{TrackRing, write_tracks};
use fn8_ring::{PacketRing, RingStats};
use fn8_shell::{BufferMode, Sounds, Tray, TrayCommand, copy_file_to_clipboard};
use fn8_types::Ticks;
use fn8_types::config::{AudioSource, CaptureMode, GamesConfig};
use fn8_types::events::{GameEvent, InputEvent, RecorderState};
use fn8_types::highlight::DetectionState;
use fn8_types::ipc::{BufferHealth, Event, PressResult, Request, Screen, Status, TestKey};
use fn8_types::tracks::tracks_path;
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows::Win32::System::Threading::{
    CREATE_NO_WINDOW, CreateEventW, GetCurrentThread, INFINITE, SetEvent, SetThreadPriority,
    THREAD_MODE_BACKGROUND_BEGIN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetClientRect, MSG, MsgWaitForMultipleObjects, PM_REMOVE, PeekMessageW,
    QS_ALLINPUT, TranslateMessage, WM_QUIT,
};

use crate::bookmarks::{Bookmarks, offsets};
use crate::buffer::{Previous, save_source};
use crate::cli::{Args, TestFault, USAGE, restart_args};
use crate::control::{BufferControl, Shown, Source, mode_of_switch, request};
use crate::disk::{
    DiskWatch, FixedFreeSpace, FreeSpace, SaveCheck, SystemFreeSpace, expected_clip_bytes, gb,
};
use crate::game::{ArmedGame, BufferRules, GameCommand, GameController, ScanStarter, Wanted};
use crate::health::{Verdict, Watchdog};
use crate::highlights::auto::{AutoSaved, save_highlight};
use crate::highlights::list::{ListDone, ListJob, ListThread, RecycleBin};
use crate::highlights::state::{Detection, Work};
use crate::highlights::worker::{Command as HighlightCommand, HighlightThread, Note, TapSource};
use crate::highlights::{
    FLUSH_WAIT, FrameSize, KILL_FEED_GAME, OVERWATCH_GAME, RING_MARGIN, game_rects, parts_line,
};
use crate::ipc::{IpcHost, IpcInput};
use crate::out::say;
use crate::press::{PressLog, PressTarget, SaveStart, on_save_key};
use crate::recorder::{
    AudioInput, Fault, Health, Recorder, RecorderConfig, SYNTHETIC_SIZE, VideoInput,
    WindowFallback, monitor_of_window, release_device,
};
use crate::save::{
    CutClip, NoClip, PendingTracks, SaveTarget, SavedClip, cut_clip, save_clip_file,
};
use crate::saver::{PressStart, SaveWork, Saver, TracksSender};
use crate::settings::{
    DESKTOP_NAME, ReloadPlan, RunSettings, config_path, load_config, resolve, save_buffer_mode,
    size_limit,
};
use crate::win::{
    InstanceLock, MemoryUse, cpu_time, keep_mta_alive, memory_use, route_ctrl_c, trim_working_set,
    wait_for_exit,
};

use self::tray::{
    BufferStatus, HighlightTip, TooltipContext, TrayAction, TrayEvent, TrayIcon, TrayStateMachine,
    allow_app_focus, apply_effects, embedded_icons, highlights_line, show_mode, start_app,
    tray_action,
};

static SAVED_WAV: &[u8] = include_bytes!("../../../assets/sounds/saved.wav");
static ERROR_WAV: &[u8] = include_bytes!("../../../assets/sounds/error.wav");
/// The sound of the mark key (WP-MD6): the save sound 1.5 times higher
/// (`design/sounds/make_sounds.py`).
static MARK_WAV: &[u8] = include_bytes!("../../../assets/sounds/mark.wav");

/// Exit code of a second `fn8.exe` while one runs.
pub const EXIT_ALREADY_RUNNING: u8 = 2;

/// Console status interval.
const STATUS_EVERY: Duration = Duration::from_secs(10);
/// Interval of the default audio device check and the audio stream check. A device change
/// or a failed stream restarts the audio within this time plus the start of the capture.
const DEVICE_CHECK_EVERY: Duration = Duration::from_secs(1);
/// Interval of the video health and window-capture check while buffering.
const VIDEO_CHECK_EVERY: Duration = Duration::from_millis(500);
/// Wait between two tries to start the buffer after the GPU device was lost.
const DEVICE_RETRY_EVERY: Duration = Duration::from_secs(2);
/// The tray text after "waiting for".
const WAITING_FOR: &str = "a game";
/// Duration of the temporary "buffer is off" error tray notice after F8 while off.
const OFF_NOTICE_DURATION: Duration = Duration::from_secs(1);
/// Without one captured frame after this time, fn8 prints the borderless hint.
const NO_FRAMES_HINT_AFTER: Duration = Duration::from_secs(5);
/// The longest wait for a running save when fn8 stops.
const SAVE_DRAIN: Duration = Duration::from_secs(15);
/// The longest save-key test (`Request::TestHotkey`).
const HOTKEY_TEST: Duration = Duration::from_secs(10);
/// The message for the fn8 app after a save request while the buffer is off.
const OFF_MESSAGE: &str = "The buffer is off. fn8 saved no clip.";
/// A video packet in the ring that is not older than this is fresh for the health check.
const FRESH_PACKET: Ticks = Ticks::from_secs(2);
/// The longest wait of `--after <pid>` for the process that started this one (`Restart`).
const RESTART_WAIT: Duration = Duration::from_secs(20);
/// A second click on the icon within this time does not open the app again (a double click
/// sends 2 clicks).
const OPEN_AGAIN_AFTER: Duration = Duration::from_secs(1);

/// How the main loop ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ending {
    /// fn8 stops: Ctrl+C, tray `Exit`, `Request::Quit`, `--run-for`.
    Quit,
    /// Tray `Restart`: a new fn8 starts after this one ends.
    Restart,
}

/// The one-line console status: what the buffer records, buffer seconds, ring MB, video
/// counters and working set.
pub fn status_line(
    label: &str,
    ring: RingStats,
    video: &PipelineStats,
    memory: MemoryUse,
) -> String {
    format!(
        "Buffer {} | {:.1} s | ring {:.1} MB | captured {} | encoded {} | repeated {} | held {} | ticks missed {} | RAM {:.0} MB",
        label,
        ring.video_span.as_secs_f64(),
        ring.bytes as f64 / 1e6,
        video.frames_captured,
        video.frames_encoded,
        video.frames_repeated,
        video.frames_held,
        video.ticks_missed,
        memory.working_set as f64 / 1e6
    )
}

/// Runs `fn8.exe` with the parsed flags until Ctrl+C, tray `Exit` or `Restart`, `Request::Quit`, or
/// `--run-for`. Exit code 1 if a save failed or the video stopped for good,
/// [`EXIT_ALREADY_RUNNING`] if another fn8 runs. `--self-test` runs the encoder test of
/// [`crate::self_test`] instead, also while another fn8 runs.
pub fn run(args: Args) -> anyhow::Result<ExitCode> {
    if args.help {
        say!("{USAGE}");
        return Ok(ExitCode::SUCCESS);
    }
    if args.self_test {
        return Ok(crate::self_test::run());
    }
    if let Some(pid) = args.after {
        // `Restart` of the tray: the old fn8 ends first, so its pipe and lock are free.
        wait_for_exit(pid, RESTART_WAIT);
    }
    let pipe = args.pipe.clone().unwrap_or_else(fn8_ipc::pipe_name);
    let Some(instance) = InstanceLock::acquire(&pipe)? else {
        eprintln!("fn8 already runs for this user. This second copy stops now.");
        return Ok(ExitCode::from(EXIT_ALREADY_RUNNING));
    };
    crate::out::init(
        args.console,
        fn8_types::logs::log_dir(|name| std::env::var_os(name).map(PathBuf::from)).as_deref(),
    );
    crate::ffmpeg_log::route_to_tracing();
    keep_mta_alive();
    let config_file = config_path();
    let config = load_config(config_file.as_deref())?;
    let settings = resolve(
        &config,
        &args,
        |name| std::env::var_os(name).map(PathBuf::from),
        |path| std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf()),
    )?;

    let (ctrl_tx, ctrl_rx) = crossbeam_channel::bounded(1);
    route_ctrl_c(ctrl_tx)?;

    let version = recorder_version();
    if args.console {
        say!("fn8 {version} runs. Press Ctrl+C to stop.");
    } else {
        say!("fn8 {version} runs.");
    }

    let (tray_tx, tray_rx) = crossbeam_channel::unbounded();
    let tray = if args.no_tray {
        None
    } else {
        Some(Tray::new(embedded_icons(), tray_tx).context("cannot create the tray icon")?)
    };

    let mut tray_model = TrayStateMachine::new(TooltipContext {
        seconds: settings.seconds,
        limit_bytes: settings.limit_bytes(),
    });
    apply_effects(tray.as_ref(), &[tray_model.initial_effect()]);

    let library = Arc::new(open_library(&settings)?);
    let sounds = settings
        .sound
        .then(|| Arc::new(Sounds::new(SAVED_WAV, ERROR_WAV)));
    let highlight_sounds = highlight_sounds(&settings, sounds.as_ref());

    let wake = Arc::new(WakeEvent::new()?);
    let (event_tx, event_rx) = crossbeam_channel::unbounded();

    let (input_tx, input_rx) = crossbeam_channel::unbounded();
    let hotkey = HotkeyListener::start(hotkeys(&settings), input_tx)
        .context("the save key listener does not start")?;
    // The push-to-talk state: the wake thread sets the key, the audio thread of each capture
    // reads it (WP-MD5). It is on only for a key that the listener watches: a push-to-talk key
    // on the main key of the save key or of the long key is ignored, and must not mute the mic.
    let talk = Arc::new(TalkSwitch::new());
    talk.reset(hotkeys(&settings).talk_key().is_some());
    // Unbounded: the watcher drops events when a bounded channel is full.
    let (game_tx, game_rx) = crossbeam_channel::unbounded();
    let watcher = if settings.synthetic {
        None
    } else {
        Some(GameWatcher::start(game_tx).context("game detection does not start")?)
    };
    let bridge = WakeBridge::start(
        ctrl_rx,
        input_rx,
        game_rx,
        Arc::clone(&talk),
        event_tx.clone(),
        Arc::clone(&wake),
    )?;

    let ipc = if args.no_ipc {
        None
    } else {
        let ipc_tx = event_tx.clone();
        let ipc_wake = Arc::clone(&wake);
        match IpcHost::start(&pipe, move |input| {
            let _ = ipc_tx.send(MainEvent::Ipc(input));
            ipc_wake.signal();
        }) {
            Ok(host) => Some(host),
            Err(e) => {
                say!("The pipe for the fn8 app does not start ({e:#}). The app cannot connect.");
                None
            }
        }
    };

    let scanner = ScanWorker {
        tx: event_tx.clone(),
        wake: Arc::clone(&wake),
    };
    let failures = Arc::new(AtomicU64::new(0));
    let saver = start_saver(event_tx.clone(), Arc::clone(&wake), Arc::clone(&failures))?;

    // The highlights: one region tap for each buffer of the run (it reads the parts of the
    // game that records: `LiveController::set_tap_game`), its thread, and the thread of the
    // list `Highlights`.
    let (tap, tap_receiver) = RegionTap::with_rects(SAMPLE_INTERVAL, |_, _| None);
    let tap_frames = Arc::new(FrameSize::default());
    let notes_tx = event_tx.clone();
    let notes_wake = Arc::clone(&wake);
    let highlights = HighlightThread::start(
        TapSource::new(tap_receiver, Arc::clone(&tap_frames)),
        Switches::from(&settings.highlights),
        Ticks::from_secs(i64::from(settings.seconds)),
        Arc::new(move |note: Note| {
            if note_line(&note) {
                return;
            }
            let _ = notes_tx.send(MainEvent::Highlights(note));
            notes_wake.signal();
        }),
    )?;
    let listed_tx = event_tx.clone();
    let listed_wake = Arc::clone(&wake);
    let list = ListThread::start(
        Box::new(RecycleBin),
        Arc::new(move |done: ListDone| {
            let _ = listed_tx.send(MainEvent::HighlightListed(done));
            listed_wake.signal();
        }),
    )?;
    let detection = Detection::new(&settings.highlights);
    say!("{}", highlights_start_line(&settings));

    let device = AudioDevice::new(
        watch_audio_devices(&settings),
        settings.audio.microphone,
        settings.audio.microphone_device.as_deref(),
        event_tx.clone(),
        Arc::clone(&wake),
    );

    let start_mode = settings.buffer_mode;
    let mut games = GameController::new(
        settings.games.clone(),
        buffer_rules(&settings),
        settings.buffer_mode,
        Box::new(scanner),
    );
    if settings.capture_foreground {
        games.force_next_foreground();
    }
    if !settings.synthetic {
        // The scan runs on its own thread: the hotkey, the tray and the watcher do not wait.
        games.request_scan(Instant::now());
    }
    let now = Instant::now();
    let stop_at = settings.run_for.map(|d| now + d);
    let mut faults: Vec<(Instant, TestFault)> = args
        .test_faults
        .iter()
        .map(|&(fault, after)| (now + after, fault))
        .collect();
    faults.sort_by_key(|&(at, _)| at);
    let first_scan_pending = !settings.synthetic;
    let free_space: Box<dyn FreeSpace> = match args.test_free_bytes {
        Some(free) => Box::new(FixedFreeSpace(free)),
        None => Box::new(SystemFreeSpace::default()),
    };
    // The first check runs at once, also before any buffer: a full drive shows at the start.
    let disk = DiskWatch::new(free_space, settings.out_dir.clone(), Instant::now());
    let mut ctrl = LiveController {
        global: settings.clone(),
        settings,
        args,
        config_file,
        recorder: None,
        target: None,
        buffer_name: String::new(),
        previous: None,
        library,
        saver,
        failures,
        sounds,
        highlight_sounds,
        mark_sound: Sounds::new(MARK_WAV, ERROR_WAV),
        device,
        event_tx,
        wake: Arc::clone(&wake),
        games,
        watcher,
        hotkey: Some(hotkey),
        ipc,
        last_sent: None,
        hotkey_test_until: None,
        hotkey_test_key: TestKey::Save,
        talk,
        bookmarks: Bookmarks::default(),
        presses: PressLog::default(),
        pending_rebuild: false,
        retry_at: None,
        faults,
        started: None,
        save_at: None,
        auto_saved: false,
        stop_at,
        next_status: None,
        next_device_check: None,
        next_video_check: None,
        off_notice_until: None,
        hinted: false,
        last_stats: None,
        video_failed: false,
        mic_reported: None,
        end: None,
        version,
        watchdog: None,
        failure: None,
        shown_mode: None,
        saved_mode: start_mode,
        buffer_restarts: 0,
        last_open: None,
        told_larger: None,
        game_window: None,
        setup_cpu: Duration::ZERO,
        first_scan_pending,
        tap,
        tap_frames,
        tap_game: None,
        highlights: Some(highlights),
        list: Some(list),
        detection,
        work: Work::Sleep,
        epoch: 0,
        describes: HashMap::new(),
        next_describe: 0,
        disk,
    };

    let run_loop = if ctrl.settings.synthetic {
        // A manual On: the test pattern stands for the desktop.
        ctrl.games.set_mode(BufferMode::On);
        match ctrl.start_recorder(BufferTarget::Synthetic) {
            Ok(status) => {
                let fx = tray_model.on_event(TrayEvent::BufferStarted(status));
                apply_effects(tray.as_ref(), &fx);
            }
            // Nothing could show the error state: stop as before.
            Err(e) if ctrl.stop_on_failure() => return Err(e),
            // The error state shows the reason (for example a GPU without a video encoder);
            // fn8 runs on and answers the fn8 app.
            Err(e) => {
                ctrl.start_failed(
                    &BufferTarget::Synthetic,
                    format!("{e:#}"),
                    &mut tray_model,
                    tray.as_ref(),
                );
            }
        }
        true
    } else {
        say!(
            "Waiting for a game. fn8 starts the buffer when a game gets focus ({} capture).",
            capture_mode_name(ctrl.settings.capture_mode)
        );
        let fx = tray_model.on_event(TrayEvent::WaitingForGame(WAITING_FOR.into()));
        apply_effects(tray.as_ref(), &fx);
        // `capture.desktop`: the desktop records until a game gets focus.
        ctrl.follow_games("fn8 started", &mut tray_model, tray.as_ref())
    };
    ctrl.setup_cpu = cpu_time();

    if run_loop {
        main_loop(
            &mut ctrl,
            &mut tray_model,
            tray.as_ref(),
            &tray_rx,
            &event_rx,
            &wake,
        );
    }

    let memory = memory_use();
    drop(tray);
    if let Some(hotkey) = ctrl.hotkey.take() {
        hotkey.stop();
    }
    if let Some(watcher) = ctrl.watcher.take() {
        watcher.stop();
    }
    if let Some(ipc) = ctrl.ipc.take() {
        ipc.stop();
    }
    bridge.stop();
    let video_failed = ctrl.video_failed;
    let ending = ctrl.end;
    let setup_cpu = ctrl.setup_cpu;
    let failed_saves = ctrl.finish_and_stop(memory)?;
    let total_cpu = cpu_time();
    say!(
        "CPU time {:.3} s, of which {:.3} s after the setup.",
        total_cpu.as_secs_f64(),
        total_cpu.saturating_sub(setup_cpu).as_secs_f64()
    );
    drop(instance);
    if ending == Some(Ending::Restart)
        && let Err(e) = start_again()
    {
        say!("fn8 did not start again: {e:#}");
    }

    Ok(if video_failed || failed_saves > 0 {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

/// Opens the clip index for the clip folder of `settings`.
fn open_library(settings: &RunSettings) -> anyhow::Result<Library> {
    Library::open(&settings.library_db, &settings.out_dir).with_context(|| {
        format!(
            "cannot open the library index {}",
            settings.library_db.display()
        )
    })
}

/// The sounds of an automatic save: the save sound only with `highlights.sound` (and no
/// `--no-sound`), at the volume of the section Save. `f8`: the sounds of F8, shared when
/// they exist.
fn highlight_sounds(settings: &RunSettings, f8: Option<&Arc<Sounds>>) -> Option<Arc<Sounds>> {
    settings.highlight_sound.then(|| match f8 {
        Some(sounds) => Arc::clone(sounds),
        None => Arc::new(Sounds::new(SAVED_WAV, ERROR_WAV)),
    })
}

/// The log line of the settings of the highlights at a start or a reload.
fn highlights_start_line(settings: &RunSettings) -> String {
    let h = &settings.highlights;
    if !h.enabled {
        return "Highlights: off (Save highlights is off).".to_owned();
    }
    let on_off = |on: bool| if on { "on" } else { "off" };
    let off = if h.games_off.is_empty() {
        String::new()
    } else {
        format!(", off for {}", h.games_off.join(", "))
    };
    format!(
        "Highlights: on. Kill {}, Multi-kill {}, Death {}, Ace {}, Clutch {} (step 1 finds kills and deaths), cap {:.1} GB, sound {}{off}.",
        on_off(h.kill),
        on_off(h.multi_kill),
        on_off(h.death),
        on_off(h.ace),
        on_off(h.clutch),
        h.cap() as f64 / 1e9,
        on_off(settings.highlight_sound),
    )
}

/// Writes the log line of a note of the detection thread (on that thread). True when the
/// note needs nothing more of the main loop.
fn note_line(note: &Note) -> bool {
    match note {
        Note::Highlight {
            highlight,
            evidence,
            dropped,
        } => {
            let ago = (qpc_now() - highlight.at).as_secs_f64();
            if *dropped {
                say!(
                    "Highlight dropped: {} {ago:.1} s ago, while no detection shows (no clip). {evidence}.",
                    highlight.kind.title()
                );
            } else {
                say!(
                    "Highlight: {} {ago:.1} s ago. {evidence}.",
                    highlight.kind.title()
                );
            }
            true
        }
        Note::LogOnly(LogOnly::SecondSet(highlight, evidence)) => {
            let ago = (qpc_now() - highlight.at).as_secs_f64();
            say!(
                "Highlight of the second set (box 0.20, 3 samples with the arrow; log only, no clip): {} {ago:.1} s ago. Row: {evidence}.",
                highlight.kind.title()
            );
            true
        }
        Note::LogOnly(LogOnly::Stopped(stopped)) => {
            let ago = (qpc_now() - stopped.at).as_secs_f64();
            say!(
                "Highlights: the rule stopped a sign {ago:.1} s ago (log only, no clip): {stopped}."
            );
            true
        }
        Note::Layout { lost } => {
            if *lost {
                say!(
                    "Highlights: the layout test fires: the kill feed rows end at another x (log only, Highlights stays on)."
                );
            } else {
                say!("Highlights: the layout test stops (log only).");
            }
            true
        }
        Note::Totals(totals) => {
            say!("Highlights: detector totals: {totals}.");
            true
        }
        Note::Quiet => {
            say!("Highlights: no picture of the parts for 2 s; the detector forgets its state.");
            true
        }
        Note::Region {
            sizes,
            place,
            interval,
            ..
        } => {
            if let Some(place) = place {
                say!("{}", parts_line(place, *interval));
            } else {
                let list: Vec<String> = sizes.iter().map(|(w, h)| format!("{w}x{h}")).collect();
                say!(
                    "Highlights: the tap reads {} {} as {} of {}, {} times each second.",
                    sizes.len(),
                    if sizes.len() == 1 { "part" } else { "parts" },
                    if sizes.len() == 1 {
                        "a picture"
                    } else {
                        "pictures"
                    },
                    list.join(" and "),
                    Ticks::PER_SECOND / interval.0.max(1)
                );
            }
            false
        }
        Note::Plan { .. } | Note::NoRegion { .. } | Note::Bars { .. } | Note::Described { .. } => {
            false
        }
    }
}

/// Starts the save workers (`fn8-save`, `fn8-auto-save`, and `fn8-tracks`). An F8 save sends
/// `MainEvent::SaveDone`; an automatic save that failed sends `MainEvent::AutoFailed`. Each
/// failed save counts in `failures` (the exit code).
fn start_saver(
    events: Sender<MainEvent>,
    wake: Arc<WakeEvent>,
    failures: Arc<AtomicU64>,
) -> anyhow::Result<Saver<SaveJob, AutoJob, TracksJob>> {
    Saver::start_with_tracks(
        |work: SaveWork<SaveJob, AutoJob>, tracks: &TracksSender<TracksJob>| match work {
            SaveWork::Press(job) => {
                let (report, failed) = job.run(tracks);
                (Some(report), failed.then(String::new))
            }
            SaveWork::Auto(job) => (None, job.run(tracks)),
        },
        move |(report, failure): (Option<SaveReport>, Option<String>)| {
            if let Some(reason) = &failure {
                failures.fetch_add(1, Ordering::Relaxed);
                if report.is_none() {
                    let _ = events.send(MainEvent::AutoFailed(reason.clone()));
                }
            }
            if let Some(report) = report {
                let _ = events.send(MainEvent::SaveDone(report));
            }
            wake.signal();
        },
        TracksJob::run,
    )
}

/// The version of this recorder for `Status.version`: the field `version` of `version.json`
/// next to `fn8.exe` (written by `fn8-update.exe`), else the version of the crate (a
/// development build).
fn recorder_version() -> String {
    let file = std::env::current_exe()
        .ok()
        .and_then(|exe| std::fs::read_to_string(exe.with_file_name("version.json")).ok());
    version_of(file.as_deref())
}

/// The field `version` of the text of `version.json`, else the version of the crate.
fn version_of(version_json: Option<&str>) -> String {
    version_json
        .and_then(|text| serde_json::from_str::<serde_json::Value>(text).ok())
        .and_then(|json| json.get("version")?.as_str().map(str::to_owned))
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_owned())
}

/// Starts this program again with the same flags and `--after <this process>`
/// (`cli::restart_args`): the new copy waits until this one ended.
fn start_again() -> anyhow::Result<()> {
    let exe = std::env::current_exe().context("the path of fn8.exe is unknown")?;
    Command::new(&exe)
        .args(restart_args(std::env::args().skip(1), std::process::id()))
        .creation_flags(CREATE_NO_WINDOW.0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .with_context(|| format!("cannot start {}", exe.display()))?;
    Ok(())
}

/// True when the client area extends past its monitor by more than the slack of the
/// fullscreen rule at an edge. Measured on the owner's PC: VALORANT had a client area of
/// 2576 x 1431 on a monitor of 2560 x 1440, and its window capture gave no frame in 3 of 3
/// sessions (WP-R3, item 6).
fn exceeds_monitor(client: Rect, monitor: Rect) -> bool {
    client.left < monitor.left - FULLSCREEN_SLACK_PX
        || client.top < monitor.top - FULLSCREEN_SLACK_PX
        || client.right > monitor.right + FULLSCREEN_SLACK_PX
        || client.bottom > monitor.bottom + FULLSCREEN_SLACK_PX
}

/// The client area of window `hwnd` in screen coordinates and the rectangle of its monitor,
/// or `None` if the window is gone.
fn client_and_monitor(hwnd: isize) -> Option<(Rect, Rect)> {
    let window = HWND(hwnd as *mut std::ffi::c_void);
    let mut client = RECT::default();
    // SAFETY: plain query into a local RECT; a stale handle makes the call fail.
    unsafe { GetClientRect(window, &mut client) }.ok()?;
    let mut origin = POINT::default();
    // SAFETY: `origin` is a local POINT; a stale handle makes the call fail.
    if !unsafe { ClientToScreen(window, &mut origin) }.as_bool() {
        return None;
    }
    // SAFETY: plain query; MONITOR_DEFAULTTONEAREST returns a monitor also for a stale handle.
    let monitor = unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST) };
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `info.cbSize` is set and `info` lives for the call.
    if !unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
        return None;
    }
    let client = Rect::new(
        origin.x,
        origin.y,
        origin.x + client.right,
        origin.y + client.bottom,
    );
    Some((client, Rect::from(info.rcMonitor)))
}

/// The buffer rules of `settings` for the game controller.
fn buffer_rules(settings: &RunSettings) -> BufferRules {
    BufferRules {
        desktop: settings.desktop,
    }
}

/// True if fn8 must watch the default audio devices: live audio that is not off.
fn watch_audio_devices(settings: &RunSettings) -> bool {
    !settings.synthetic && settings.audio.source != AudioSource::Off
}

fn print_start(settings: &RunSettings, label: &str, recorder: &Recorder) {
    let output = recorder.output();
    let source = recorder.source_size();
    if let Some(note) = recorder.gpu_note() {
        say!("{note}: fn8 uses {}.", recorder.adapter_name());
    }
    if let Some(fallback) = recorder.fallback() {
        say!("{fallback}. fn8 records the monitor of the game.");
    }
    if let Some(reason) = recorder.no_av1() {
        say!("No AV1 encoder ({reason}): fn8 records H.264.");
    }
    say!(
        "Buffer on: {label}, source {}x{}, output {}x{} at {} fps, video {}, clip {} s, {}, audio: {}.",
        source.0,
        source.1,
        output.width,
        output.height,
        output.fps,
        recorder.rate_text(),
        settings.seconds,
        settings.size_text(),
        recorder.audio_label()
    );
    if output.below_quality_floor {
        say!("The size limit is small for this clip length: the picture quality is low.");
    }
    say!(
        "GPU: {}. {} open {} ms. Clip folder: {}",
        recorder.adapter_name(),
        recorder.encoder_family().label(),
        recorder.encoder_open_time().as_millis(),
        settings.out_dir.display()
    );
    say!(
        "Press {} to save the last {} s.",
        settings.save_key.label(),
        settings.seconds
    );
    if let Some(long) = settings.long_key {
        say!(
            "Press {} to save the last {} s (long key).",
            long.label(),
            settings.long_seconds
        );
    }
    if let Some(mark) = settings.bookmark_key {
        say!("Press {} to mark a moment (mark key).", mark.label());
    }
    say!("{}", ring_line(settings, recorder));
}

/// The line of the memory of the packet ring: its length ([`RunSettings::ring_seconds`]) at
/// the bitrate of `recorder`. A long key of 5 min at 50 MB or an Advanced bitrate can hold
/// several hundred MB.
fn ring_line(settings: &RunSettings, recorder: &Recorder) -> String {
    let seconds = settings.ring_seconds();
    let megabytes = recorder.stream_bytes_per_second() * u64::from(seconds) / 1_000_000;
    format!("The buffer keeps {seconds} s of video: about {megabytes} MB of memory.")
}

/// `window` or `monitor`.
fn capture_mode_name(mode: CaptureMode) -> &'static str {
    match mode {
        CaptureMode::Window => "window",
        CaptureMode::Monitor => "monitor",
    }
}

/// What a buffer records.
#[derive(Clone, PartialEq)]
enum BufferTarget {
    /// The test pattern and the test tone (`--synthetic`). It stands for the desktop.
    Synthetic,
    /// The primary monitor and system audio, without a game.
    Desktop,
    /// A game: its window or its monitor, and its audio.
    Game(ArmedGame),
}

/// The keys of `settings` for the listener: the save key, the long key, the push-to-talk key
/// and the mark key.
fn hotkeys(settings: &RunSettings) -> HotkeyKeys {
    HotkeyKeys {
        save: settings.save_key,
        long: settings.long_key,
        talk: settings.audio.talk_chord(),
        bookmark: settings.bookmark_key,
    }
}

/// Events sent from background threads (Ctrl+C, hotkey, game watcher, save worker, IPC, the
/// highlights) to the Win32 main loop.
enum MainEvent {
    CtrlC,
    /// A press of the save key, or of the long key (`long`), at `time`.
    SaveKey {
        time: Ticks,
        long: bool,
    },
    /// The push-to-talk key went down (`down`) or up. The wake thread already set the
    /// [`TalkSwitch`]; the main loop runs the key test and sends the status.
    Talk {
        down: bool,
    },
    /// A press of the mark key at `time` (WP-MD6).
    BookmarkKey {
        time: Ticks,
    },
    Game(GameEvent),
    SaveDone(SaveReport),
    Ipc(IpcInput),
    /// A scan of the installed games ended.
    GamesScanned(fn8_games::Scan),
    /// A note of the detection thread.
    Highlights(Note),
    /// An automatic save failed, with the reason.
    AutoFailed(String),
    /// The list thread finished an automatic save: the replace and the cap ran.
    HighlightListed(ListDone),
    /// Windows reported an audio endpoint change (or a test fault injected one).
    AudioDeviceChanged,
}

/// Runs each scan of the installed games on a thread of its own (never on a capture, encode,
/// audio or save thread) and sends the result to the main loop.
struct ScanWorker {
    tx: Sender<MainEvent>,
    wake: Arc<WakeEvent>,
}

impl ScanStarter for ScanWorker {
    fn start(&self, config: GamesConfig) -> bool {
        let tx = self.tx.clone();
        let wake = Arc::clone(&self.wake);
        let spawned = std::thread::Builder::new()
            .name("fn8-games-scan".to_owned())
            .spawn(move || {
                // SAFETY: lowers the priority (CPU and I/O) of this thread only, so a game
                // that starts at the same time keeps its CPU time.
                let _ =
                    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN) };
                let scan = fn8_games::scan(&config);
                if tx.send(MainEvent::GamesScanned(scan)).is_ok() {
                    wake.signal();
                }
            });
        if let Err(e) = &spawned {
            tracing::warn!("the game scan does not start: {e}");
        }
        spawned.is_ok()
    }
}

/// `Status.game` and `Status.game_path`: the name and the program path of the recorded game.
/// The desktop and the test pattern give `None`.
pub(crate) fn status_game(armed: Option<&ArmedGame>) -> (Option<String>, Option<PathBuf>) {
    match armed {
        Some(game) => (
            Some(game.name.clone()),
            (!game.path.is_empty()).then(|| PathBuf::from(&game.path)),
        ),
        None => (None, None),
    }
}

/// What one save did, reported by the save thread to the main thread.
struct SaveReport {
    /// The clip file and its size, if fn8 wrote one (also a clip over the limit).
    clip: Option<(PathBuf, u64)>,
    /// Why the save failed, or `None`.
    error: Option<String>,
    /// The buffer held no clip yet (`save::NoClip`).
    no_frames: bool,
    /// An F8 clip of a game that fn8 watched: its file, its first video frame and its end,
    /// for its label and its marks.
    describe: Option<(PathBuf, Ticks, Ticks)>,
}

impl SaveReport {
    /// The result for the press log.
    fn press_result(&self) -> PressResult {
        match (&self.error, &self.clip) {
            (Some(_), _) if self.no_frames => PressResult::NoFrames,
            (Some(reason), _) => PressResult::SaveFailed {
                reason: reason.clone(),
            },
            (None, Some((path, bytes))) => PressResult::Saved {
                path: path.clone(),
                bytes: *bytes,
            },
            (None, None) => PressResult::SaveFailed {
                reason: "no clip file".into(),
            },
        }
    }
}

/// The line for a save request that did not come from the save key (the tray, the app,
/// `--save-after`). A started save writes its own line later.
fn say_save_start(start: SaveStart) {
    match start {
        SaveStart::Started => {}
        SaveStart::Busy => say!("A save is still running: this request is ignored."),
        SaveStart::BufferOff => say!("Buffer is off: clip not saved."),
        // `LiveController::request_save` wrote the line with the free bytes.
        SaveStart::DiskFull { .. } => {}
    }
}

/// True when the client area covers its monitor at each edge, up to 1% of the monitor size
/// (at least the slack of the fullscreen rule): a monitor capture then shows the picture of
/// the game in the place where the detector reads it. The measured VALORANT window (2576 x
/// 1431 on 2560 x 1440: 9 px short at the bottom) fills its monitor; a 4:3 window in the
/// middle or a window above the taskbar does not.
fn window_fills_monitor(client: Rect, monitor: Rect) -> bool {
    let slack_x = ((monitor.right - monitor.left) / 100).max(FULLSCREEN_SLACK_PX);
    let slack_y = ((monitor.bottom - monitor.top) / 100).max(FULLSCREEN_SLACK_PX);
    client.left <= monitor.left + slack_x
        && client.top <= monitor.top + slack_y
        && client.right >= monitor.right - slack_x
        && client.bottom >= monitor.bottom - slack_y
}

/// Milliseconds since 1970-01-01 00:00 UTC, for `KeyPress::at_ms`.
fn unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// The live recorder as the target of one save-key press.
struct SaveKeyPress<'a> {
    ctrl: &'a mut LiveController,
    tray_model: &'a mut TrayStateMachine,
    tray: Option<&'a Tray>,
}

impl PressTarget for SaveKeyPress<'_> {
    fn buffer(&self) -> Option<String> {
        self.ctrl
            .recorder
            .is_some()
            .then(|| self.ctrl.buffer_name.clone())
    }

    fn take_key_test(&mut self, long: bool) -> bool {
        let key = if long { TestKey::Long } else { TestKey::Save };
        self.ctrl.take_key_test(key)
    }

    fn key_test_pressed(&mut self) {
        self.ctrl.send_event(Event::HotkeyPressed);
    }

    fn request_save(&mut self, press: Ticks, long: bool) -> SaveStart {
        self.ctrl.request_save(press, long)
    }

    fn save_while_off(&mut self) {
        self.ctrl.save_while_off(self.tray_model, self.tray);
    }

    fn presses(&mut self) -> &mut PressLog {
        &mut self.ctrl.presses
    }
}

/// Runtime state of the live recorder and its periodic timers.
struct LiveController {
    /// The settings of the buffer that runs or starts next: [`LiveController::global`] with the
    /// override of the armed game on top (`RunSettings::for_game`, WP-MD7). Without a buffer,
    /// and for the desktop and the test pattern, they are the global settings.
    settings: RunSettings,
    /// The settings of the config and the flags for each game: a reload replaces them.
    global: RunSettings,
    /// The flags: a config reload applies them on top of the new file again.
    args: Args,
    config_file: Option<PathBuf>,
    recorder: Option<Recorder>,
    /// What the running buffer records. After a lost GPU device it stays while the recorder
    /// is stopped, so the buffer can start again.
    target: Option<BufferTarget>,
    /// Clip folder and file name of the running buffer: the game name or `Desktop`.
    buffer_name: String,
    /// The rings of the source before the last switch, for saves right after it
    /// (`buffer::Previous`).
    previous: Option<Previous>,
    library: Arc<Library>,
    saver: Saver<SaveJob, AutoJob, TracksJob>,
    /// The count of the failed saves (the exit code).
    failures: Arc<AtomicU64>,
    sounds: Option<Arc<Sounds>>,
    /// The sounds of an automatic save: only with `highlights.sound`.
    highlight_sounds: Option<Arc<Sounds>>,
    /// The sound of the mark key: [`MARK_WAV`] as its save sound, played only while `sounds`
    /// is on. `PlaySoundW` plays one sound for each process, so a mark during the save sound
    /// cuts it (and a save cuts the mark sound).
    mark_sound: Sounds,
    device: AudioDevice,
    event_tx: Sender<MainEvent>,
    wake: Arc<WakeEvent>,
    games: GameController,
    watcher: Option<GameWatcher>,
    hotkey: Option<HotkeyListener>,
    ipc: Option<IpcHost>,
    /// The last status sent to the fn8 app.
    last_sent: Option<Status>,
    /// The end of a running key test.
    hotkey_test_until: Option<Instant>,
    /// The key of the running key test (`Request::TestHotkey`): the save key, the long key,
    /// the push-to-talk key or the mark key.
    hotkey_test_key: TestKey,
    /// The push-to-talk state of the microphone (WP-MD5): on while `audio.push_to_talk_vk` is
    /// set, and the key state from the listener. Each live audio capture gates its
    /// microphone with it.
    talk: Arc<TalkSwitch>,
    /// The presses of the save key: the last one goes to the app (`Status::last_press`).
    presses: PressLog,
    /// The presses of the mark key (WP-MD6): each save takes the ones inside its clip.
    bookmarks: Bookmarks,
    /// A reload needs a new recorder, but a save runs: start it after the save.
    pending_rebuild: bool,
    /// The next try to start the buffer after the GPU device was lost.
    retry_at: Option<Instant>,
    /// `--test-fault` faults that are still to come, the earliest first.
    faults: Vec<(Instant, TestFault)>,
    started: Option<Instant>,
    save_at: Option<Instant>,
    auto_saved: bool,
    stop_at: Option<Instant>,
    next_status: Option<Instant>,
    next_device_check: Option<Instant>,
    next_video_check: Option<Instant>,
    off_notice_until: Option<Instant>,
    hinted: bool,
    last_stats: Option<PipelineStats>,
    video_failed: bool,
    /// The missing chosen microphone that fn8 last reported, so it reports each one once.
    mic_reported: Option<String>,
    /// How the main loop ends: set by Ctrl+C, the tray (`Exit`, `Restart`) and
    /// `Request::Quit`. A running save finishes first.
    end: Option<Ending>,
    /// `Status.version`: the version of this recorder.
    version: String,
    /// The health check of the running buffer (across its one restart).
    watchdog: Option<Watchdog>,
    /// Why the health check stopped the buffer, while the error state shows it.
    failure: Option<String>,
    /// The check mark of the tray now.
    shown_mode: Option<BufferMode>,
    /// The mode in `capture.buffer_mode`: the start mode, then the last mode that fn8 wrote.
    saved_mode: BufferMode,
    /// `Status.buffer_restarts`: the restarts of the buffer since the start.
    buffer_restarts: u32,
    /// The last time that a click on the icon opened the app.
    last_open: Option<Instant>,
    /// The game process whose window larger than its monitor fn8 reported, so it reports it
    /// once.
    told_larger: Option<u32>,
    /// The game window of the buffer: the window that the buffer captures, or whose monitor
    /// it records. It differs from `ArmedGame::hwnd` when the game made a new window after
    /// it armed (WP-R5).
    game_window: Option<isize>,
    /// The CPU time of the setup: the start, and the first scan of the installed games (a
    /// one-time cost). The rest is the cost of the run.
    setup_cpu: Duration,
    /// The first scan of the installed games did not end yet.
    first_scan_pending: bool,
    /// The region tap of the highlights: each buffer of the run gets it.
    tap: RegionTap,
    /// The frame size of the last call of the region function of the tap, for the detection
    /// thread (the place of the parts of the pictures that follow).
    tap_frames: Arc<FrameSize>,
    /// The game whose parts the tap reads now.
    tap_game: Option<&'static GameDetector>,
    /// The detection thread (`None` after the stop).
    highlights: Option<HighlightThread>,
    /// The thread of the list `Highlights` (`None` after the stop).
    list: Option<ListThread>,
    /// `Status.highlights` and the work of the detection.
    detection: Detection,
    /// The work that the tap and the detection thread have now.
    work: Work,
    /// The count of the flushes of the detection thread: a note with an older count belongs
    /// to an older buffer.
    epoch: u64,
    /// The F8 clips that wait for their description, by the number of the request.
    describes: HashMap<u64, PathBuf>,
    /// The number of the next description request.
    next_describe: u64,
    /// The free space of the drive of the clip folder: `Status.disk` and the save guard.
    disk: DiskWatch,
}

impl LiveController {
    fn start_recorder(&mut self, target: BufferTarget) -> anyhow::Result<BufferStatus> {
        let settings = match &target {
            BufferTarget::Game(game) => self.global.for_game(&game.exe, &game.path).0,
            BufferTarget::Synthetic | BufferTarget::Desktop => self.global.clone(),
        };
        self.use_settings(settings);
        let cursor = self.settings.cursor;
        let (name, video, armed) = match &target {
            BufferTarget::Synthetic => {
                let (name, mode) = if self.settings.kill_feed {
                    (KILL_FEED_GAME, SyntheticMode::KillFeed)
                } else if self.settings.overwatch {
                    (OVERWATCH_GAME, SyntheticMode::Overwatch)
                } else {
                    ("Test", SyntheticMode::Pattern)
                };
                let size = self.settings.synthetic_size.unwrap_or(SYNTHETIC_SIZE);
                (name.to_string(), VideoInput::Synthetic { mode, size }, None)
            }
            BufferTarget::Desktop => (
                DESKTOP_NAME.to_string(),
                VideoInput::Capture {
                    target: CaptureTarget::primary_monitor(),
                    cursor,
                },
                None,
            ),
            BufferTarget::Game(game) => {
                // The game can have made a new window since it armed: its handle is stale.
                let window = game_window(game.pid, game.hwnd).unwrap_or(game.hwnd);
                let target = match self.settings.capture_mode {
                    CaptureMode::Window => self.window_target(game, window),
                    CaptureMode::Monitor => monitor_of_window(window),
                };
                (
                    game.name.clone(),
                    VideoInput::Capture { target, cursor },
                    Some((game.pid, window)),
                )
            }
        };
        let audio = if self.settings.synthetic {
            AudioInput::Synthetic
        } else {
            AudioInput::Live {
                config: self.settings.audio.clone(),
                game_pid: armed.map(|(pid, _)| pid),
                talk: Arc::clone(&self.talk),
            }
        };
        // The tap is off before the change, so that one detector never gets the pictures of
        // 2 sources; the open groups of the old buffer are saved from its ring.
        self.highlight_flush("a new buffer starts");
        let ring_margin = self.ring_margin(self.settings.seconds);
        let started = Recorder::start_with_tap(
            RecorderConfig {
                video,
                audio,
                seconds: self.settings.seconds,
                encode: self.settings.encode.clone(),
                profile: self.settings.profile,
                fault_hooks: !self.args.test_faults.is_empty(),
                fault_no_av1: false,
                fault_vendor: self.args.test_vendor,
            },
            Some(&self.tap),
            ring_margin,
        );
        // The old recorder (if any) does not survive a failed switch: the error state shows.
        let recorder = match started {
            Ok(recorder) => recorder,
            Err(e) => {
                self.stop_recorder("the new buffer did not start");
                return Err(e);
            }
        };
        let game_window = match (&target, armed) {
            (BufferTarget::Game(game), Some((_, window))) => {
                let window = recorder.window().unwrap_or(window);
                say_window_change(game, window, &recorder);
                Some(window)
            }
            _ => None,
        };
        let status = BufferStatus {
            label: buffer_label(&name, &recorder),
            audio_label: recorder.audio_label().to_string(),
        };
        print_start(&self.settings, &status.label, &recorder);
        // The setup touched many pages that the buffer does not use again.
        trim_working_set();

        let now = Instant::now();
        // A switch: the new source records already, then the old recorder stops. Its ring
        // serves the saves until the new ring holds enough.
        if let Some(old) = self.recorder.replace(recorder) {
            let (previous, stats) = Previous::retire(old, std::mem::take(&mut self.buffer_name));
            match stats {
                Ok(stats) => self.last_stats = Some(stats),
                Err(e) => tracing::warn!("recorder stop failed: {e:#}"),
            }
            self.previous = Some(previous);
        }
        self.target = Some(target);
        self.game_window = game_window;
        self.retry_at = None;
        self.buffer_name = name;
        self.video_failed = false;
        self.off_notice_until = None;
        self.started = Some(now);
        if self.save_at.is_none() {
            self.save_at = self.settings.save_after.map(|d| now + d);
        }
        self.next_status = Some(now + STATUS_EVERY);
        self.next_device_check =
            (!self.device.has_notifications()).then_some(now + DEVICE_CHECK_EVERY);
        self.next_video_check = Some(now + VIDEO_CHECK_EVERY);
        self.hinted = self.settings.synthetic;
        self.watchdog = Some(Watchdog::new(now));
        self.disk.start(now);
        self.failure = None;
        // The old recorder stopped: the tap can serve the new buffer.
        self.watch_buffer();
        Ok(status)
    }

    /// The capture of `window` (the current window of `game`), or of its monitor when the
    /// client area is larger than the monitor (WP-R3, item 6). Such a window gave no frame in
    /// each measured session, and the switch after 3 s lost the clip ("Older clips are
    /// lost"): the monitor records from the start, and fn8 says why once for each game
    /// process.
    fn window_target(&mut self, game: &ArmedGame, window: isize) -> CaptureTarget {
        match client_and_monitor(window) {
            Some((client, monitor)) if exceeds_monitor(client, monitor) => {
                if self.told_larger != Some(game.pid) {
                    self.told_larger = Some(game.pid);
                    say!(
                        "{}: the window ({}x{}) is larger than its monitor ({}x{}). Windows gives no frames of such a window, so fn8 records the monitor.",
                        game.name,
                        client.right - client.left,
                        client.bottom - client.top,
                        monitor.right - monitor.left,
                        monitor.bottom - monitor.top
                    );
                }
                monitor_of_window(window)
            }
            _ => CaptureTarget::Window(window),
        }
    }

    /// Tells the game watcher which process exit to report: the armed game, else the game
    /// that a manual Off stopped.
    fn watch_exit(&self) {
        if let Some(watcher) = &self.watcher {
            watcher.watch_exit(self.games.exit_watch());
        }
    }

    /// What the desktop target records: the primary monitor, or the test pattern with
    /// `--synthetic`.
    fn desktop_target(&self) -> BufferTarget {
        if self.settings.synthetic {
            BufferTarget::Synthetic
        } else {
            BufferTarget::Desktop
        }
    }

    /// True if fn8 must stop when the buffer cannot run: nothing could show the error state
    /// (no tray icon and no pipe for the fn8 app).
    fn stop_on_failure(&self) -> bool {
        self.args.no_tray && self.ipc.is_none()
    }

    /// The buffer for `target` did not start: error sound, error state, and the game is
    /// released. Returns `false` when fn8 must stop.
    fn start_failed(
        &mut self,
        target: &BufferTarget,
        reason: String,
        tray_model: &mut TrayStateMachine,
        tray: Option<&Tray>,
    ) -> bool {
        say!("Cannot start the buffer: {reason}");
        play_error(&self.sounds, self.settings.volume);
        if matches!(target, BufferTarget::Game(_)) {
            self.games.release();
            self.watch_exit();
        }
        self.video_failed = true;
        let fx = tray_model.on_event(TrayEvent::VideoStopped(reason));
        apply_effects(tray, &fx);
        !self.stop_on_failure()
    }

    /// Says how the armed game changed, then makes the buffer follow the games. Returns
    /// `false` when fn8 must stop (the buffer did not start and nothing can show the error).
    fn on_game_command(
        &mut self,
        cmd: GameCommand,
        tray_model: &mut TrayStateMachine,
        tray: Option<&Tray>,
    ) -> bool {
        let why = match &cmd {
            GameCommand::Disarm(game) => {
                say!("{} ended.", game.name);
                format!("{} ended", game.name)
            }
            GameCommand::Arm(game) | GameCommand::Switch(game) => {
                format!("{} takes the buffer", game.name)
            }
        };
        self.follow_games(&why, tray_model, tray)
    }

    /// Writes the decision lines of the game rules (`GameController::take_notes`).
    fn say_game_notes(&mut self) {
        for line in self.games.take_notes() {
            say!("{line}");
        }
    }

    /// Makes the buffer record what the game rules want (`GameController::wanted`): the
    /// armed game, the desktop, or nothing. A new source starts before the old one stops
    /// (`buffer`). `why` is the reason of a stop for its log line. Returns `false` when fn8
    /// must stop (the buffer did not start and nothing can show the error).
    fn follow_games(
        &mut self,
        why: &str,
        tray_model: &mut TrayStateMachine,
        tray: Option<&Tray>,
    ) -> bool {
        self.say_game_notes();
        self.watch_exit();
        let wanted = match self.games.wanted() {
            Wanted::Game(game) => Some(BufferTarget::Game(game.clone())),
            Wanted::Desktop => Some(self.desktop_target()),
            Wanted::Nothing => None,
        };
        if wanted == self.target {
            // Nothing records before and after: only the tray can change. A manual Off held
            // the game that ran (`Off`); its exit makes fn8 wait for a game again (`Auto`).
            if wanted.is_none()
                && self.is_watching()
                && tray_model.icon() == TrayIcon::Off
                && tray_model.state() == RecorderState::Off
            {
                let fx = tray_model.on_event(TrayEvent::WaitingForGame(WAITING_FOR.into()));
                apply_effects(tray, &fx);
            }
            return true;
        }
        let Some(target) = wanted else {
            self.stop_recorder(why);
            // The next state of the tray (`show_rest`) shows the tooltip with this context.
            let _ = tray_model.set_context(TooltipContext {
                seconds: self.settings.seconds,
                limit_bytes: self.settings.limit_bytes(),
            });
            if self.is_watching() {
                say!("fn8 waits for a game.");
            }
            self.show_rest(tray_model, tray);
            return true;
        };
        if let BufferTarget::Game(game) = &target {
            say_game(game, &self.global.for_game(&game.exe, &game.path).1);
        }
        let started = self.start_recorder(target.clone());
        // The clip length of the tooltip is the length of the game (its override). The next
        // state of the tray (`BufferStarted`, or the error) shows the tooltip with it.
        let _ = tray_model.set_context(TooltipContext {
            seconds: self.settings.seconds,
            limit_bytes: self.settings.limit_bytes(),
        });
        match started {
            Ok(status) => {
                let fx = tray_model.on_event(TrayEvent::BufferStarted(status));
                apply_effects(tray, &fx);
                true
            }
            Err(err) => self.start_failed(&target, format!("{err:#}"), tray_model, tray),
        }
    }

    /// Shows the state without a buffer in the tray: `Auto` while fn8 waits for a game,
    /// else `Off`. Writes no line.
    fn show_rest(&self, tray_model: &mut TrayStateMachine, tray: Option<&Tray>) {
        let fx = if self.is_watching() {
            tray_model.on_event(TrayEvent::WaitingForGame(WAITING_FOR.into()))
        } else {
            tray_model.on_event(TrayEvent::BufferStopped)
        };
        apply_effects(tray, &fx);
    }

    /// Stops the buffer and frees its rings, the old ring of a switch, and the kept GPU
    /// device. Writes one line with `why` when a buffer ran.
    fn stop_recorder(&mut self, why: &str) {
        // The open groups of the highlights are saved from the ring before it goes.
        self.highlight_flush(why);
        self.previous = None;
        let ran = self.recorder.is_some();
        if let Some(rec) = self.recorder.take() {
            let ring = Arc::clone(rec.ring());
            match rec.stop() {
                Ok(stats) => self.last_stats = Some(stats),
                Err(e) => tracing::warn!("recorder stop failed: {e:#}"),
            }
            ring.clear();
        }
        if ran {
            say!("Buffer off: {why}.");
        }
        // No recorder runs: the idle fn8 holds no GPU device.
        release_device();
        // The next buffer takes its own settings; until then the global settings show.
        self.use_settings(self.global.clone());
        self.target = None;
        self.retry_at = None;
        self.pending_rebuild = false;
        self.started = None;
        self.next_status = None;
        self.next_device_check = None;
        self.next_video_check = None;
        self.watchdog = None;
        self.watch_buffer();
    }

    /// Makes `settings` the settings of the buffer ([`LiveController::settings`]). A change
    /// of the microphone switch (the override of a game) also changes the microphone that the
    /// device check follows.
    fn use_settings(&mut self, settings: RunSettings) {
        if settings.audio.microphone != self.settings.audio.microphone {
            self.device.sync_chosen(
                settings.audio.microphone,
                settings.audio.microphone_device.as_deref(),
            );
        }
        self.settings = settings;
    }

    /// The game that the buffer records, for the highlights: the armed game, `VALORANT` for
    /// the kill feed of `--kill-feed`, `Overwatch` for the parts of `--overwatch`, or `None`
    /// (the desktop, the test pattern, no buffer).
    fn highlight_game(&self) -> Option<String> {
        self.recorder.as_ref()?;
        match &self.target {
            Some(BufferTarget::Game(game)) => Some(game.name.clone()),
            Some(BufferTarget::Synthetic) if self.settings.kill_feed => {
                Some(KILL_FEED_GAME.to_owned())
            }
            Some(BufferTarget::Synthetic) if self.settings.overwatch => {
                Some(OVERWATCH_GAME.to_owned())
            }
            _ => None,
        }
    }

    /// What the ring of a buffer with the clip length `seconds` keeps more than that length:
    /// the rest of the long length while a long key is set ([`RunSettings::long_margin`]),
    /// and [`RING_MARGIN`] while `Save highlights` is on.
    fn ring_margin(&self, seconds: u32) -> Ticks {
        let highlights = if self.settings.highlights.enabled {
            RING_MARGIN
        } else {
            Ticks::ZERO
        };
        self.settings.long_margin(seconds) + highlights
    }

    /// The switches of the settings and the clip length of the running buffer for the clip
    /// rule (the length of a buffer changes only with a new buffer, after its flush).
    fn send_rule(&self) {
        let seconds = self
            .recorder
            .as_ref()
            .map_or(self.settings.seconds, |rec| rec.config().seconds);
        if let Some(thread) = &self.highlights {
            thread.send(HighlightCommand::Rule {
                switches: Switches::from(&self.settings.highlights),
                length: Ticks::from_secs(i64::from(seconds)),
            });
        }
    }

    /// The state of the highlights for the buffer that runs now (after a start, a switch or
    /// a stop): the game and its detector, the parts and the interval of the tap, the window
    /// of a monitor capture, and the work of the tap and the thread. The detection thread logs
    /// the place of the parts for each frame size (`Note::Region`).
    fn watch_buffer(&mut self) {
        self.send_rule();
        let game = self.highlight_game();
        if let Some(line) = self
            .detection
            .set_game(game.as_deref(), Instant::now(), unix_ms())
        {
            say!("{line}");
        }
        let detector = game.as_deref().and_then(detector_for);
        self.set_tap_game(detector);
        self.check_window();
        self.apply_work();
    }

    /// The detector of the game that records: the tap reads the rectangles of its place at its
    /// interval (from its next tick, with no new pipeline), and the detection thread makes its
    /// detector. The region function writes the frame size for the detection thread.
    fn set_tap_game(&mut self, detector: Option<&'static GameDetector>) {
        if let Some(detector) = detector
            && self.tap_game.map(|g| g.game) != Some(detector.game)
        {
            let frames = Arc::clone(&self.tap_frames);
            self.tap.set_rects(detector.interval, move |w, h| {
                frames.set(w, h);
                game_rects(detector, w, h)
            });
            self.tap_game = Some(detector);
        }
        if let Some(thread) = &self.highlights {
            thread.send(HighlightCommand::Game(detector));
        }
    }

    /// The window of the game of a buffer that records a monitor, while the highlights know
    /// the game (a game in exclusive fullscreen records the monitor).
    fn monitor_window(&self) -> Option<isize> {
        match (&self.recorder, &self.target) {
            (Some(rec), Some(BufferTarget::Game(game)))
                if !matches!(
                    rec.video_input(),
                    VideoInput::Capture {
                        target: CaptureTarget::Window(_),
                        ..
                    }
                ) && self.detection.game().is_some() =>
            {
                Some(self.game_window.unwrap_or(game.hwnd))
            }
            _ => None,
        }
    }

    /// True when the buffer records a monitor, no window has the handle of its game, and the
    /// game has no focus: the game closes, and the monitor shows the desktop until the game
    /// ends. A game that made its window again has the focus, so it is not gone.
    fn window_gone(&self) -> bool {
        self.monitor_window()
            .is_some_and(|window| client_and_monitor(window).is_none())
            && !self.games.armed_has_focus()
    }

    /// `picture_shape` for a monitor capture: the window of the game must fill the monitor
    /// that the buffer records, else the parts are not where fn8 reads them. This holds for
    /// each game (a game in exclusive fullscreen records the monitor). And while the window
    /// of the game is gone ([`Self::window_gone`]) the tap and the detection thread stop, with
    /// no change of the state.
    fn check_window(&mut self) {
        let rect = self.monitor_window().map(client_and_monitor);
        let fills = rect.is_none_or(|opt| {
            opt.is_none_or(|(client, monitor)| window_fills_monitor(client, monitor))
        });
        if let Some(line) = self
            .detection
            .set_window_fills(fills, Instant::now(), unix_ms())
        {
            say!("{line}");
        }
        let gone = rect.is_some_and(|opt| opt.is_none()) && !self.games.armed_has_focus();
        if let Some(line) = self.detection.set_window_gone(gone) {
            say!("{line}");
        }
    }

    /// Gives the tap and the detection thread the work of the state now.
    fn apply_work(&mut self) {
        let work = self.detection.work();
        if work == self.work {
            return;
        }
        self.work = work;
        if let Some(thread) = &self.highlights {
            thread.send(HighlightCommand::Work(work));
        }
        self.tap.set_on(work.tap_on());
    }

    /// The tap goes off, and the detection thread gives the plans of its open groups and
    /// forgets everything (a stop or a change of the buffer, or a restart inside the
    /// recorder). Each plan is saved from the ring that holds it now; a ring that has no
    /// clip for it gives one log line.
    fn highlight_flush(&mut self, why: &str) {
        // A buffer that records a monitor stops after the window of its game closed: its last
        // pictures showed the desktop, so the detection thread forgets its open groups first.
        if self.window_gone() {
            if let Some(line) = self.detection.set_window_gone(true) {
                say!("{line}");
            }
            self.apply_work();
        }
        let Some(thread) = &self.highlights else {
            return;
        };
        self.tap.set_on(false);
        let plans = thread.flush(FLUSH_WAIT);
        // After the flush: the work `Sleep` forgets the open groups.
        self.work = Work::Sleep;
        thread.send(HighlightCommand::Work(Work::Sleep));
        let epoch = self.epoch;
        match plans {
            Some(plans) => {
                for plan in plans {
                    say!("Highlight clip {} closed early: {why}.", plan.label.text());
                    self.queue_plan(plan, epoch);
                }
            }
            None => say!(
                "Highlights: the detector did not answer within {} ms at the stop ({why}); its open highlights come later.",
                FLUSH_WAIT.as_millis()
            ),
        }
        self.epoch += 1;
    }

    /// Cuts the packets of `plan` from the ring of its buffer at once (a plan can come up to
    /// 3 s after its end) and queues its automatic save. `epoch`: the flushes before the
    /// plan; the plan of the buffer before the last flush takes the old ring of a switch.
    fn queue_plan(&mut self, plan: ClipPlan, epoch: u64) {
        let label = plan.label.text();
        let source = if epoch == self.epoch {
            self.recorder.as_ref().map(|rec| {
                (
                    Arc::clone(rec.ring()),
                    Arc::clone(rec.tracks()),
                    self.buffer_name.clone(),
                    size_limit(&rec.config().encode),
                    plan.end,
                )
            })
        } else if epoch + 1 == self.epoch {
            self.previous.as_ref().map(|old| {
                (
                    Arc::clone(old.ring()),
                    Arc::clone(old.tracks()),
                    old.name().to_owned(),
                    old.limit_bytes(),
                    plan.end.min(old.ended()),
                )
            })
        } else {
            None
        };
        let Some((ring, tracks, name, limit_bytes, end)) = source else {
            say!("Highlight not saved: the buffer stopped (clip {label}).");
            return;
        };
        if let SaveCheck::Full { free_bytes } = self
            .disk
            .before_save(expected_clip_bytes(limit_bytes, ring.stats().bytes))
        {
            say!(
                "Highlight not saved: the disk is full, {} free on the drive of the clip folder (clip {label}).",
                gb(free_bytes)
            );
            play_error(&self.highlight_sounds, self.settings.volume);
            return;
        }
        let cut = match cut_clip(&ring, &tracks, end, plan.end - plan.start) {
            Ok(cut) => cut,
            Err(e) => {
                say!("Highlight not saved: {e:#} (clip {label}).");
                return;
            }
        };
        let now = qpc_now();
        say!(
            "Highlight clip {label}: {} highlights, the clip ends {:.1} s ago. The automatic save starts.",
            plan.highlights.len(),
            (now - end).as_secs_f64()
        );
        let seconds = u32::try_from((plan.end - plan.start).as_millis() / 1000).unwrap_or(0);
        let bookmarks = self.bookmarks.presses();
        self.saver.push_auto(AutoJob {
            cut,
            plan,
            switches: Switches::from(&self.settings.highlights),
            cap: self.settings.highlights.cap(),
            library: Arc::clone(&self.library),
            target: SaveTarget {
                out_dir: self.settings.out_dir.clone(),
                game_name: name,
                seconds,
                limit_bytes,
                normalize: self.settings.audio.loudness_step(),
                balance: self.settings.audio.balance,
                long: false,
            },
            since: now,
            sounds: self.highlight_sounds.clone(),
            volume: self.settings.volume,
            bookmarks,
            list: self.list.as_ref().and_then(ListThread::sender),
        });
    }

    /// Handles one note of the detection thread.
    fn on_note(&mut self, note: Note) {
        let (now, now_ms) = (Instant::now(), unix_ms());
        let line = match note {
            Note::Plan { plan, epoch } => {
                self.queue_plan(plan, epoch);
                None
            }
            Note::NoRegion {
                width,
                height,
                epoch,
            } if epoch == self.epoch => {
                self.detection
                    .set_frames(Some((width, height)), now, now_ms)
            }
            Note::Region { epoch, .. } if epoch == self.epoch => {
                self.detection.set_frames(None, now, now_ms)
            }
            Note::Bars { bars, epoch } if epoch == self.epoch => {
                self.detection.set_bars(bars, now, now_ms)
            }
            Note::Described { id, plan } => {
                if let (Some(path), Some(plan), Some(list)) =
                    (self.describes.remove(&id), plan, &self.list)
                {
                    list.send(ListJob::Label {
                        library: Arc::clone(&self.library),
                        path,
                        label: plan.label,
                        marks: plan.marks(),
                    });
                }
                None
            }
            Note::NoRegion { .. }
            | Note::Region { .. }
            | Note::Bars { .. }
            | Note::Highlight { .. }
            | Note::LogOnly(_)
            | Note::Layout { .. }
            | Note::Totals(_)
            | Note::Quiet => None,
        };
        if let Some(line) = line {
            say!("{line}");
        }
        self.apply_work();
    }

    /// Line 2 of the tray menu and the end of the tooltip for the state of the highlights.
    fn show_highlights(&self, tray_model: &mut TrayStateMachine, tray: Option<&Tray>) {
        let state = self.detection.state();
        let game = self.detection.game();
        let tip = game.and_then(|_| HighlightTip::of(state));
        let fx = tray_model.set_highlights(highlights_line(state, game), tip);
        apply_effects(tray, &fx);
    }

    /// The game or `the desktop`, for the tooltips of the health check.
    fn source_words(&self) -> String {
        match &self.target {
            Some(BufferTarget::Game(game)) => game.name.clone(),
            _ => "the desktop".to_owned(),
        }
    }

    /// The health check found no video for 5 s: `Status.health` is `restarting` at once (the
    /// app and the tray get it before the restart), then fn8 starts the buffer again for the
    /// same target. The health check keeps its memory of this restart. Returns `false` when
    /// fn8 must stop.
    fn health_restart(
        &mut self,
        reason: String,
        tray_model: &mut TrayStateMachine,
        tray: Option<&Tray>,
    ) -> bool {
        let Some(target) = self.target.clone() else {
            return true;
        };
        say!("Health check: {reason}. fn8 starts the buffer again once. Older clips are lost.");
        self.buffer_restarts += 1;
        let mut dog = self
            .watchdog
            .take()
            .unwrap_or_else(|| Watchdog::new(Instant::now()));
        dog.restarted(Instant::now(), reason.clone());
        self.watchdog = Some(dog.clone());
        let restarting = TrayEvent::Restarting {
            source: self.source_words(),
        };
        let fx = tray_model.on_event(restarting.clone());
        apply_effects(tray, &fx);
        self.publish_status(tray_model, tray, false);

        self.stop_recorder(&reason);
        match self.start_recorder(target) {
            Ok(status) => {
                dog.restarted(Instant::now(), reason);
                self.watchdog = Some(dog);
                tray_model.on_event(TrayEvent::BufferStarted(status));
                // The tooltip says `restarting` until video comes.
                let fx = tray_model.on_event(restarting);
                apply_effects(tray, &fx);
                true
            }
            Err(err) => self.health_fail(
                format!("{reason}; the restart failed: {err:#}"),
                tray_model,
                tray,
            ),
        }
    }

    /// The health check found no video again after its restart (or the restart did not
    /// start): the buffer stops, `Status.error` is `No video`, `Status.health` is `failed`
    /// with `reason`, and the tray shows the Error icon. Returns `false` when fn8 must stop.
    fn health_fail(
        &mut self,
        reason: String,
        tray_model: &mut TrayStateMachine,
        tray: Option<&Tray>,
    ) -> bool {
        say!("Health check: {reason}. fn8 stops the buffer. Paste this line to the developer.");
        play_error(&self.sounds, self.settings.volume);
        let source = self.source_words();
        self.stop_recorder(&reason);
        self.video_failed = true;
        self.failure = Some(reason);
        let fx = tray_model.on_event(TrayEvent::NoVideo { source });
        apply_effects(tray, &fx);
        !self.stop_on_failure()
    }

    /// After a restart of the health check: when video comes again, the tooltip shows the
    /// buffer again (it said `restarting`).
    fn after_restart_video(&self, tray_model: &mut TrayStateMachine, tray: Option<&Tray>) {
        if let Some(rec) = &self.recorder {
            let fx = tray_model.on_event(TrayEvent::CaptureChanged {
                label: buffer_label(&self.buffer_name, rec),
            });
            apply_effects(tray, &fx);
        }
    }

    /// Starts the buffer again for the same target with the current settings (config
    /// reload). The clips in the ring are lost.
    fn rebuild(&mut self, tray_model: &mut TrayStateMachine, tray: Option<&Tray>) -> bool {
        self.pending_rebuild = false;
        let Some(target) = self.target.clone() else {
            return true;
        };
        say!("New settings: fn8 starts the buffer again. Older clips are lost.");
        self.stop_recorder("new settings");
        match self.start_recorder(target.clone()) {
            Ok(status) => {
                let fx = tray_model.on_event(TrayEvent::BufferStarted(status));
                apply_effects(tray, &fx);
                true
            }
            Err(err) => self.start_failed(&target, format!("{err:#}"), tray_model, tray),
        }
    }

    /// Starts a save of the clip at `press`: from the running buffer, or right after a switch
    /// from the ring of the old source (`buffer::save_source`). F8 comes first: while an
    /// automatic save runs, the save starts after it (one line says so). While fn8 watches
    /// the game, the clip rule learns the press, and the clip gets its label later. `long`:
    /// a press of the long key, which saves the last `clip.long_seconds` (`SaveTarget::long`).
    /// A drive without room for the clip (`disk::DiskWatch::before_save`) starts no save: the
    /// error sound and one line with the free bytes.
    fn request_save(&mut self, press: Ticks, long: bool) -> SaveStart {
        let live = self
            .recorder
            .as_ref()
            .map(|rec| (rec, self.buffer_name.as_str()));
        let Some(source) = save_source(live, self.previous.as_ref(), press) else {
            return SaveStart::BufferOff;
        };
        // A long clip ignores the size limit (it keeps every GOP), so it can need the whole ring.
        let ring_bytes = source.ring.stats().bytes;
        let expected = if long {
            ring_bytes as u64
        } else {
            expected_clip_bytes(source.limit_bytes, ring_bytes)
        };
        if let SaveCheck::Full { free_bytes } = self.disk.before_save(expected) {
            say!("{}", self.disk.line(free_bytes, expected));
            play_error(&self.sounds, self.settings.volume);
            return SaveStart::DiskFull { free_bytes };
        }
        let watched = source.wait && self.detection.state() == DetectionState::Watching;
        let started = self.saver.request(SaveJob {
            ring: source.ring,
            tracks: source.tracks,
            press: source.press,
            wait: source.wait,
            library: Arc::clone(&self.library),
            target: SaveTarget {
                out_dir: self.settings.out_dir.clone(),
                game_name: source.name,
                seconds: if long {
                    self.settings.long_seconds
                } else {
                    source.seconds
                },
                limit_bytes: source.limit_bytes,
                normalize: self.settings.audio.loudness_step(),
                balance: self.settings.audio.balance,
                long,
            },
            clipboard: self.settings.clipboard,
            sounds: self.sounds.clone(),
            volume: self.settings.volume,
            describe: watched,
            bookmarks: self.bookmarks.presses(),
        });
        match started {
            Some(start) => {
                if start == PressStart::AfterAuto {
                    say!("An automatic save runs: the F8 save starts when it ends.");
                }
                if watched && let Some(thread) = &self.highlights {
                    thread.send(HighlightCommand::ManualSave(source.press));
                }
                SaveStart::Started
            }
            None => SaveStart::Busy,
        }
    }

    /// A save request while the buffer is off: error sound, the short tray notice, and an
    /// error for the fn8 app (`docs/PLAN.md` section 5.10).
    fn save_while_off(&mut self, tray_model: &mut TrayStateMachine, tray: Option<&Tray>) {
        play_error(&self.sounds, self.settings.volume);
        let fx = tray_model.on_event(TrayEvent::SaveWhileOff);
        apply_effects(tray, &fx);
        if tray_model.off_notice_active() {
            self.off_notice_until = Some(Instant::now() + OFF_NOTICE_DURATION);
        }
        self.send_event(Event::Error {
            message: OFF_MESSAGE.into(),
        });
    }

    /// Ends a running key test of the app for `key`. True when one ran for that key: the press
    /// belongs to it, and the app learns of it. A test of another key stays.
    fn take_key_test(&mut self, key: TestKey) -> bool {
        if self.hotkey_test_until.is_some() && self.hotkey_test_key == key {
            self.hotkey_test_until = None;
            true
        } else {
            false
        }
    }

    /// A press of the mark key at `time` (WP-MD6): the key test of the app, or a mark. A mark
    /// writes no file: it waits in memory for the saves whose clip holds it (no press older
    /// than the longest ring stays), and plays the mark sound (the save sound 1.5 times higher)
    /// at half the volume while `Sound` is on. A press while no buffer runs, or of a mark key
    /// that a reload just turned off, does nothing and stays silent.
    fn on_bookmark_key(&mut self, time: Ticks) {
        let Some(key) = self.settings.bookmark_key else {
            return;
        };
        if self.take_key_test(TestKey::Bookmark) {
            self.send_event(Event::HotkeyPressed);
            say!(
                "Mark key {} pressed: the key test of the app took it.",
                key.label()
            );
            return;
        }
        // No buffer: nothing to mark, and a press stays silent (a desktop Mouse 4 click).
        if self.recorder.is_none() {
            return;
        }
        let seconds = self.settings.seconds;
        let keep = Ticks::from_secs(i64::from(seconds)) + self.ring_margin(seconds);
        self.bookmarks.push(time, keep);
        if self.sounds.is_some() {
            self.mark_sound.play_saved(self.settings.volume / 2);
        }
        say!("Mark key {} pressed: the moment is marked.", key.label());
    }

    /// Queues `event` for the fn8 app, if one is connected.
    fn send_event(&self, event: Event) {
        if let Some(ipc) = &self.ipc
            && ipc.is_connected()
        {
            ipc.send(event);
        }
    }

    /// When the running capture records the default microphone because the chosen one is
    /// missing: prints one line and sends `Event::Error` with the device name, once for each
    /// time the device goes missing.
    fn report_missing_microphone(&mut self) {
        let Some(rec) = &self.recorder else {
            return;
        };
        let missing = rec.missing_microphone();
        if missing == self.mic_reported.as_deref() {
            return;
        }
        let missing = missing.map(str::to_owned);
        if let Some(name) = &missing {
            let message = missing_microphone_message(name);
            say!("{message}");
            self.send_event(Event::Error { message });
        }
        self.mic_reported = missing;
    }

    /// The state for the fn8 app and the tray. The state comes from the real pipeline: a
    /// running recorder is `Buffering` (`Saving` during a save, `Error` after a save error),
    /// and without a recorder the state is never `Buffering`.
    fn status(&self, tray_model: &TrayStateMachine) -> Status {
        let tray_error =
            tray_model.state() == RecorderState::Error && !tray_model.off_notice_active();
        let state = match &self.recorder {
            Some(_) if self.saver.press_busy() => RecorderState::Saving,
            Some(_) if tray_error => RecorderState::Error,
            Some(_) => RecorderState::Buffering,
            None if tray_error => RecorderState::Error,
            None => RecorderState::Off,
        };
        let game = match (&self.recorder, &self.target) {
            (Some(_), Some(BufferTarget::Game(game))) => Some(game),
            _ => None,
        };
        let (mut game, game_path) = status_game(game);
        if game.is_none() {
            // `--kill-feed`, `--overwatch`: the test pattern counts as the game of the
            // highlights.
            game = self.highlight_game();
        }
        let health = match (&self.watchdog, &self.failure) {
            (Some(dog), _) if self.recorder.is_some() => dog.health(),
            (_, Some(reason)) if state == RecorderState::Error => BufferHealth::Failed {
                reason: reason.clone(),
            },
            _ => BufferHealth::Idle,
        };
        Status {
            state,
            game,
            game_path,
            watching: state == RecorderState::Off && self.is_watching(),
            clip_seconds: self.settings.seconds,
            // 0 for no size limit (Advanced: a fixed bitrate or constant quality).
            limit_bytes: self.settings.limit_bytes().unwrap_or(0),
            encoder: self
                .recorder
                .as_ref()
                .map(Recorder::encoder_line)
                .unwrap_or_default(),
            error: if state == RecorderState::Error {
                tray_model.error().map(str::to_owned)
            } else {
                None
            },
            last_press: self.presses.last().cloned(),
            health,
            buffer_restarts: self.buffer_restarts,
            buffer_mode: self.games.mode(),
            version: self.version.clone(),
            highlights: self.detection.status(),
            disk: self.disk.status(),
            mic_held: self.talk.mic_held(),
        }
    }

    /// True while no buffer runs and a game can start it (`Status.watching`).
    fn is_watching(&self) -> bool {
        self.recorder.is_none() && self.games.is_enabled()
    }

    /// Brings the tray and the fn8 app to the current state: the check mark of the tray (also
    /// with `force`, after a click that changed the mark by itself), and the status for the
    /// app when it changed, or always with `force`. A new error also goes out as
    /// `Event::Error`.
    fn publish_status(&mut self, tray_model: &TrayStateMachine, tray: Option<&Tray>, force: bool) {
        let mode = self.games.mode();
        if force || self.shown_mode != Some(mode) {
            show_mode(tray, mode);
            self.shown_mode = Some(mode);
        }
        let Some(ipc) = &self.ipc else {
            return;
        };
        if !ipc.is_connected() {
            return;
        }
        let status = self.status(tray_model);
        if !force && self.last_sent.as_ref() == Some(&status) {
            return;
        }
        let new_error = match (&self.last_sent, &status.error) {
            (Some(last), Some(error)) if last.error.as_ref() != Some(error) => Some(error.clone()),
            _ => None,
        };
        ipc.send(Event::Status(status.clone()));
        if let Some(message) = new_error {
            ipc.send(Event::Error { message });
        }
        self.last_sent = Some(status);
    }

    /// Checks whether the running audio capture must restart (after an endpoint notification,
    /// a fallback poll tick, or an audio stream failure).
    fn check_audio_restart(
        &mut self,
        check_device: bool,
        tray_model: &mut TrayStateMachine,
        tray: Option<&Tray>,
    ) {
        let device_changed = if check_device {
            self.device.changed(
                self.settings.audio.microphone,
                self.settings.audio.microphone_device.as_deref(),
            )
        } else {
            None
        };
        if let Some(rec) = &mut self.recorder {
            let why = if let Some(change) = device_changed {
                Some(change)
            } else if rec.audio_failed() {
                Some("The audio capture stopped with an error")
            } else {
                None
            };
            if let Some(why) = why {
                let start = Instant::now();
                rec.restart_audio();
                say!(
                    "{why}. fn8 restarted the audio capture in {} ms. Audio: {}.",
                    start.elapsed().as_millis(),
                    rec.audio_label()
                );
                let fx = tray_model.on_event(TrayEvent::AudioUpdated {
                    audio_label: rec.audio_label().to_string(),
                });
                apply_effects(tray, &fx);
            }
        }
    }

    /// Handles one request for the buffer from the tray or the app and writes its one line
    /// (`control::request`).
    fn buffer_request(
        &mut self,
        source: Source,
        mode: BufferMode,
        tray_model: &mut TrayStateMachine,
        tray: Option<&Tray>,
    ) {
        let line = request(
            &mut Requester {
                ctrl: self,
                tray_model,
                tray,
            },
            source,
            mode,
        );
        say!("{line}");
        self.save_mode();
    }

    /// Writes the selected mode to `capture.buffer_mode` when it changed, so a restart of the
    /// recorder starts in it. A failed write leaves one line and the running mode as it is.
    fn save_mode(&mut self) {
        let mode = self.games.mode();
        if mode == self.saved_mode {
            return;
        }
        let Some(path) = self.config_file.as_deref() else {
            return;
        };
        match save_buffer_mode(path, mode) {
            Ok(()) => self.saved_mode = mode,
            Err(e) => say!("The buffer mode was not saved in the config: {e:#}"),
        }
    }

    /// `Open fn8` and `Settings` of the tray, and a click on the icon: the running app shows
    /// its window (`Event::ShowWindow`), else fn8 starts `fn8-ui.exe`.
    fn open_app(&mut self, screen: Option<Screen>) {
        let now = Instant::now();
        if screen.is_none()
            && self
                .last_open
                .is_some_and(|at| now.saturating_duration_since(at) < OPEN_AGAIN_AFTER)
        {
            return;
        }
        self.last_open = Some(now);
        allow_app_focus();
        let on = if screen == Some(Screen::Settings) {
            " on Settings"
        } else {
            ""
        };
        if self.ipc.as_ref().is_some_and(IpcHost::is_connected) {
            self.send_event(Event::ShowWindow { screen });
            say!("Open fn8 from the tray: the window of the running app comes to the front{on}.");
            return;
        }
        let started = std::env::current_exe()
            .context("the path of fn8.exe is unknown")
            .and_then(|exe| start_app(&exe, screen));
        match started {
            Ok(()) => say!("Open fn8 from the tray: fn8 starts the app{on}."),
            Err(e) => say!("Open fn8 from the tray: the app does not start: {e:#}"),
        }
    }

    /// An edge of the push-to-talk key (`down`, else up). The wake thread already set
    /// `talk`, so the microphone follows without the main loop. A running test of that key
    /// takes its key-down. The status with the new `mic_held` goes out at the end of the
    /// loop turn.
    fn on_talk(&mut self, down: bool) {
        if down && self.take_key_test(TestKey::Talk) {
            self.send_event(Event::HotkeyPressed);
            say!("Push-to-talk test: fn8 received the key.");
        }
    }

    /// Answers one input of the IPC server.
    fn on_ipc(&mut self, input: IpcInput, tray_model: &mut TrayStateMachine, tray: Option<&Tray>) {
        let request = match input {
            IpcInput::Request(request) => request,
            IpcInput::ClientLeft => {
                self.hotkey_test_until = None;
                self.last_sent = None;
                return;
            }
        };
        match request {
            Request::GetStatus => self.publish_status(tray_model, tray, true),
            Request::SetBuffer { on } => {
                self.buffer_request(Source::App, mode_of_switch(on), tray_model, tray);
                self.publish_status(tray_model, tray, true);
            }
            Request::SetBufferMode { mode } => {
                self.buffer_request(Source::App, mode, tray_model, tray);
                self.publish_status(tray_model, tray, true);
            }
            Request::SaveNow => {
                let start = self.request_save(qpc_now(), false);
                say_save_start(start);
                if start == SaveStart::BufferOff {
                    self.save_while_off(tray_model, tray);
                }
            }
            Request::ReloadConfig => {
                if let Err(message) = self.reload(tray_model, tray) {
                    say!("The config did not change: {message}");
                    self.send_event(Event::Error { message });
                }
            }
            Request::TestHotkey { key } => {
                self.hotkey_test_until = Some(Instant::now() + HOTKEY_TEST);
                self.hotkey_test_key = key;
            }
            Request::CancelHotkeyTest => self.hotkey_test_until = None,
            Request::Quit => {
                say!("Quit request: fn8 stops after the running save.");
                self.end = Some(Ending::Quit);
            }
        }
    }

    /// Reads `config.toml` again and applies it (`docs/PLAN.md` section 5.9). An invalid
    /// file changes nothing and returns the reason. The plan compares the settings of the
    /// running buffer with the new settings for the same target, so a change of the override
    /// of the armed game applies like a change of the global setting, and a change of the
    /// override of another game applies at the next arm of that game.
    fn reload(
        &mut self,
        tray_model: &mut TrayStateMachine,
        tray: Option<&Tray>,
    ) -> Result<(), String> {
        let config = load_config(self.config_file.as_deref()).map_err(|e| format!("{e:#}"))?;
        let global = resolve(
            &config,
            &self.args,
            |name| std::env::var_os(name).map(PathBuf::from),
            |path| std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf()),
        )
        .map_err(|e| format!("{e:#}"))?;
        let new = match &self.target {
            Some(BufferTarget::Game(game)) => global.for_game(&game.exe, &game.path).0,
            _ => global.clone(),
        };
        let plan = ReloadPlan::between(&self.settings, &new);
        if plan.reopen_library {
            self.library = Arc::new(open_library(&new).map_err(|e| format!("{e:#}"))?);
        }
        // The push-to-talk switch follows the new key BEFORE the listener gets it: a key-down of
        // the new key right after `set_keys` must find the switch on (and an old held key ends
        // through the listener's `TalkUp`). The listener ignores a key on the main key of
        // another key, so the switch follows the key that the listener watches.
        let talk_key = hotkeys(&new).talk_key();
        if talk_key != hotkeys(&self.settings).talk_key() {
            self.talk.reset(talk_key.is_some());
            say!(
                "Push to talk: {}.",
                match (talk_key, new.audio.talk_chord()) {
                    (Some(key), _) => key.label(),
                    (None, Some(key)) => format!("{} is ignored, another key uses it", key.label()),
                    (None, None) => "off".to_owned(),
                }
            );
        }
        if plan.save_key
            && let Some(hotkey) = &self.hotkey
        {
            hotkey.set_keys(hotkeys(&new));
        }
        // The mark key off: its presses go, so no later save shows them.
        if new.bookmark_key.is_none() {
            self.bookmarks = Bookmarks::default();
        }
        if let Some(GameCommand::Disarm(game)) =
            self.games.set_games(new.games.clone(), Instant::now())
        {
            say!(
                "{} is in the Never list now: fn8 stops its buffer.",
                game.name
            );
        }
        self.games.set_rules(buffer_rules(&new));
        self.sounds = match (new.sound, self.sounds.take()) {
            (false, _) => None,
            (true, Some(sounds)) => Some(sounds),
            (true, None) => Some(Arc::new(Sounds::new(SAVED_WAV, ERROR_WAV))),
        };
        if watch_audio_devices(&new) != watch_audio_devices(&self.settings) {
            self.device = AudioDevice::new(
                watch_audio_devices(&new),
                new.audio.microphone,
                new.audio.microphone_device.as_deref(),
                self.event_tx.clone(),
                Arc::clone(&self.wake),
            );
            if self.recorder.is_some() {
                self.next_device_check = (!self.device.has_notifications())
                    .then_some(Instant::now() + DEVICE_CHECK_EVERY);
            }
        } else if new.audio.microphone != self.settings.audio.microphone
            || new.audio.microphone_device != self.settings.audio.microphone_device
        {
            self.device
                .sync_chosen(new.audio.microphone, new.audio.microphone_device.as_deref());
        }
        let highlights_changed = new.highlights != self.settings.highlights
            || new.highlight_sound != self.settings.highlight_sound;
        self.settings = new;
        self.global = global;
        if plan.reopen_library {
            self.disk
                .set_folder(self.settings.out_dir.clone(), Instant::now());
        }
        self.highlight_sounds = highlight_sounds(&self.settings, self.sounds.as_ref());
        if (highlights_changed || plan.ring_length)
            && let Some(rec) = &self.recorder
        {
            // The ring of the running buffer follows the switch `Save highlights` and the long
            // key at once: a longer length keeps its packets until it holds the new length, so
            // a clip of this buffer does not lose its first seconds; a shorter one drops the
            // oldest GOPs.
            let seconds = rec.config().seconds;
            rec.ring()
                .set_clip_length(Ticks::from_secs(i64::from(seconds)) + self.ring_margin(seconds));
        }
        if highlights_changed {
            // `[highlights]` applies at once: no new recorder, no new pipeline. A new cap
            // applies at the next automatic save.
            say!("{}", highlights_start_line(&self.settings));
            self.send_rule();
            if let Some(line) =
                self.detection
                    .set_config(&self.settings.highlights, Instant::now(), unix_ms())
            {
                say!("{line}");
            }
            self.check_window();
            self.apply_work();
        }
        say!(
            "Config reloaded: clip {} s, {}, save key {}, {}, {}.",
            self.settings.seconds,
            self.settings.size_text(),
            self.settings.save_key.label(),
            match self.settings.long_key {
                Some(long) => format!(
                    "long key {} ({} s)",
                    long.label(),
                    self.settings.long_seconds
                ),
                None => "no long key".to_owned(),
            },
            match self.settings.bookmark_key {
                Some(mark) => format!("mark key {}", mark.label()),
                None => "no mark key".to_owned(),
            }
        );
        if let Some(rec) = &self.recorder {
            say!("{}", ring_line(&self.settings, rec));
        }
        let fx = tray_model.set_context(TooltipContext {
            seconds: self.settings.seconds,
            limit_bytes: self.settings.limit_bytes(),
        });
        apply_effects(tray, &fx);

        // The game rules and the buffer rules apply at once. A new source starts with the
        // new settings, so it needs no rebuild.
        let before = self.target.clone();
        self.follow_games("new settings", tray_model, tray);
        if self.recorder.is_none() || self.target != before {
            return Ok(());
        }
        if plan.rebuild {
            if self.saver.press_busy() {
                say!("A save runs: fn8 applies the new settings after it.");
                self.pending_rebuild = true;
            } else {
                self.rebuild(tray_model, tray);
            }
        } else if plan.restart_audio
            && let Some(rec) = &mut self.recorder
        {
            rec.set_audio_config(&self.settings.audio);
            rec.restart_audio();
            say!("New audio settings. Audio: {}.", rec.audio_label());
            let fx = tray_model.on_event(TrayEvent::AudioUpdated {
                audio_label: rec.audio_label().to_string(),
            });
            apply_effects(tray, &fx);
        }
        Ok(())
    }

    /// Makes a `--test-fault` failure in the running recorder.
    fn inject_fault(&mut self, fault: TestFault) {
        say!("Test fault: {}.", fault.name());
        let Some(rec) = self.recorder.as_mut() else {
            say!("No buffer runs: the test fault does nothing.");
            return;
        };
        let result = match fault {
            TestFault::VideoStall => rec.inject(Fault::VideoStall),
            TestFault::GpuLost => rec.inject(Fault::GpuLost),
            TestFault::AudioDeviceChange => {
                self.device.inject_change();
                rec.inject(Fault::AudioSilent)
            }
            TestFault::AudioStreamFail => rec.inject(Fault::AudioFailed),
        };
        if let Err(e) = result {
            say!("The test fault did not work: {e:#}");
        }
    }

    fn next_deadline(&self) -> Option<Instant> {
        let mut candidates = [None; 13];
        let mut len = 0;
        let mut push = |opt: Option<Instant>| {
            if let Some(t) = opt {
                candidates[len] = Some(t);
                len += 1;
            }
        };

        push(self.off_notice_until);
        push(self.games.deadline());
        if !self.auto_saved && self.recorder.is_some() {
            push(self.save_at);
        }
        push(self.stop_at);
        push(self.hotkey_test_until);
        push(self.retry_at);
        push(self.faults.first().map(|&(at, _)| at));
        push(self.detection.deadline());
        push(Some(self.disk.next_check()));
        if self.recorder.is_some() {
            push(self.next_video_check);
            push(self.next_device_check);
            push(self.next_status);
            if !self.hinted {
                push(self.started.map(|s| s + NO_FRAMES_HINT_AFTER));
            }
        }
        candidates[..len].iter().flatten().copied().min()
    }

    fn finish_and_stop(mut self, memory: MemoryUse) -> anyhow::Result<u64> {
        // The open groups of the highlights are saved from the ring before it goes.
        self.highlight_flush("fn8 stops");
        if self.saver.busy() {
            say!("Waiting for the running save.");
        }
        let ended = self.saver.finish(SAVE_DRAIN);
        if !ended {
            say!(
                "A save did not end within {} s: fn8 stops without it.",
                SAVE_DRAIN.as_secs()
            );
        }
        if let Some(list) = self.list.take()
            && !list.finish(SAVE_DRAIN)
        {
            say!(
                "The replace or the cap of the list Highlights did not end within {} s.",
                SAVE_DRAIN.as_secs()
            );
        }
        if let Some(thread) = self.highlights.take() {
            let cost = thread.stop();
            if self.settings.highlights.enabled {
                say!(
                    "Highlights: the detection thread used {:.3} s of CPU time (busy {:.3} s).",
                    cost.cpu.as_secs_f64(),
                    cost.busy.as_secs_f64()
                );
            }
        }
        let failed_saves = self.failures.load(Ordering::Relaxed);
        let stats = match self.recorder.take() {
            Some(rec) => {
                let ring = Arc::clone(rec.ring());
                let s = rec.stop()?;
                ring.clear();
                Some(s)
            }
            None => self.last_stats,
        };
        if let Some(stats) = stats {
            say!(
                "Stopped. Captured {}, encoded {}, repeated {}, dropped {}, held {}, ticks missed {}, frame pool recreated {}, encode mean {:.3} ms. RAM at the stop {:.0} MB.",
                stats.frames_captured,
                stats.frames_encoded,
                stats.frames_repeated,
                stats.frames_dropped,
                stats.frames_held,
                stats.ticks_missed,
                stats.frames_pool_recreated,
                stats.encode_time_mean.as_secs_f64() * 1e3,
                memory.working_set as f64 / 1e6
            );
        } else {
            say!("Stopped.");
        }
        Ok(failed_saves)
    }
}

/// The live recorder as the target of one request for the buffer (`control::request`).
struct Requester<'a> {
    ctrl: &'a mut LiveController,
    tray_model: &'a mut TrayStateMachine,
    tray: Option<&'a Tray>,
}

impl BufferControl for Requester<'_> {
    fn recording(&self) -> bool {
        self.ctrl.recorder.is_some()
    }

    fn shown(&self) -> Shown {
        Shown::of(&self.ctrl.status(self.tray_model))
    }

    fn apply(&mut self, mode: BufferMode) {
        let ctrl = &mut *self.ctrl;
        // A request of the user ends an error state of a buffer that no longer runs: the
        // rest state shows, unless the buffer that this request starts fails again.
        if ctrl.recorder.is_none() && self.tray_model.state() == RecorderState::Error {
            ctrl.failure = None;
            let fx = self.tray_model.on_event(TrayEvent::BufferStopped);
            apply_effects(self.tray, &fx);
        }
        ctrl.games.set_mode(mode);
        let why = match mode {
            BufferMode::Off => "you selected Off",
            BufferMode::Auto => "you selected Auto",
            BufferMode::On => "you selected On",
        };
        ctrl.follow_games(why, self.tray_model, self.tray);
        if ctrl.recorder.is_none() && self.tray_model.state() == RecorderState::Off {
            ctrl.show_rest(self.tray_model, self.tray);
        }
    }
}

/// Runs the Win32 message loop on the main thread, servicing tray menu events, hotkey/Ctrl+C/save
/// channels, IPC requests, and periodic timers with zero busy waiting via
/// `MsgWaitForMultipleObjects`.
fn main_loop(
    ctrl: &mut LiveController,
    tray_model: &mut TrayStateMachine,
    tray: Option<&Tray>,
    tray_rx: &Receiver<TrayCommand>,
    event_rx: &Receiver<MainEvent>,
    wake: &WakeEvent,
) {
    loop {
        if !pump_messages() {
            return;
        }

        while let Ok(cmd) = tray_rx.try_recv() {
            match tray_action(cmd) {
                TrayAction::Open(screen) => ctrl.open_app(screen),
                TrayAction::Buffer(mode) => {
                    ctrl.buffer_request(Source::Tray, mode, tray_model, tray);
                }
                TrayAction::Restart => {
                    say!("Restart from the tray: fn8 stops and starts again. The window stays.");
                    ctrl.end = Some(Ending::Restart);
                    return;
                }
                TrayAction::Exit => {
                    say!("Exit from the tray: fn8 and its window stop.");
                    ctrl.send_event(Event::Exit);
                    ctrl.end = Some(Ending::Quit);
                    return;
                }
            }
            // A click on a check item changed its mark by itself: show the state again.
            ctrl.publish_status(tray_model, tray, true);
        }

        while let Ok(event) = event_rx.try_recv() {
            match event {
                MainEvent::CtrlC => {
                    ctrl.end = Some(Ending::Quit);
                    return;
                }
                MainEvent::SaveKey { time, long } => {
                    let key = if long {
                        ctrl.settings.long_key
                    } else {
                        Some(ctrl.settings.save_key)
                    };
                    // A press of a long key that a reload just turned off has no key: no line.
                    if let Some(key) = key {
                        let mut target = SaveKeyPress {
                            ctrl: &mut *ctrl,
                            tray_model: &mut *tray_model,
                            tray,
                        };
                        let line = on_save_key(&mut target, &key.label(), long, time, unix_ms());
                        say!("{line}");
                    }
                }
                MainEvent::Talk { down } => ctrl.on_talk(down),
                MainEvent::BookmarkKey { time } => ctrl.on_bookmark_key(time),
                MainEvent::Game(event) => {
                    let cmd = ctrl.games.on_event(&event, Instant::now());
                    ctrl.say_game_notes();
                    if let Some(cmd) = cmd
                        && !ctrl.on_game_command(cmd, tray_model, tray)
                    {
                        return;
                    }
                }
                MainEvent::GamesScanned(scan) => {
                    if std::mem::take(&mut ctrl.first_scan_pending) {
                        ctrl.setup_cpu = cpu_time();
                    }
                    let summary = scan.summary();
                    let done = ctrl.games.on_scan_done(scan, Instant::now());
                    if done.changed {
                        say!("{summary}");
                    }
                    ctrl.say_game_notes();
                    if let Some(cmd) = done.command
                        && !ctrl.on_game_command(cmd, tray_model, tray)
                    {
                        return;
                    }
                }
                MainEvent::SaveDone(report) => {
                    if let Some(line) = ctrl.presses.save_done(report.press_result()) {
                        say!("{line}");
                    }
                    if let Some((path, start, end)) = report.describe.clone()
                        && let Some(thread) = &ctrl.highlights
                    {
                        let id = ctrl.next_describe;
                        ctrl.next_describe += 1;
                        ctrl.describes.insert(id, path);
                        thread.send(HighlightCommand::Describe { id, start, end });
                    }
                    if let Some((path, bytes)) = report.clip {
                        ctrl.send_event(Event::ClipSaved { path, bytes });
                    }
                    let fx = match report.error {
                        None => tray_model.on_event(TrayEvent::SaveOk),
                        Some(reason) => tray_model.on_event(TrayEvent::SaveError(reason)),
                    };
                    apply_effects(tray, &fx);
                    if ctrl.pending_rebuild
                        && !ctrl.saver.press_busy()
                        && !ctrl.rebuild(tray_model, tray)
                    {
                        return;
                    }
                }
                MainEvent::Ipc(input) => {
                    ctrl.on_ipc(input, tray_model, tray);
                    if ctrl.end.is_some() {
                        return;
                    }
                }
                MainEvent::Highlights(note) => ctrl.on_note(note),
                MainEvent::AutoFailed(reason) => ctrl.send_event(Event::Error {
                    message: format!("Highlight not saved: {reason}"),
                }),
                MainEvent::HighlightListed(done) => ctrl.send_event(Event::HighlightSaved {
                    path: done.path,
                    bytes: done.bytes,
                    replaced: done.replaced,
                    expired: done.expired,
                }),
                MainEvent::AudioDeviceChanged => {
                    ctrl.check_audio_restart(true, tray_model, tray);
                }
            }
        }

        let now = Instant::now();

        if let Some(line) = ctrl.detection.tick(now, unix_ms()) {
            say!("{line}");
            ctrl.apply_work();
        }
        if ctrl.off_notice_until.is_some_and(|until| now >= until) {
            ctrl.off_notice_until = None;
            let fx = tray_model.on_event(TrayEvent::OffNoticeExpired);
            apply_effects(tray, &fx);
        }

        let cmd = ctrl.games.on_deadline(now);
        ctrl.say_game_notes();
        if let Some(cmd) = cmd
            && !ctrl.on_game_command(cmd, tray_model, tray)
        {
            return;
        }

        if ctrl.hotkey_test_until.is_some_and(|until| now >= until) {
            ctrl.hotkey_test_until = None;
        }

        while let Some(&(at, fault)) = ctrl.faults.first()
            && now >= at
        {
            ctrl.faults.remove(0);
            ctrl.inject_fault(fault);
        }

        if ctrl.save_at.is_some_and(|at| now >= at) && !ctrl.auto_saved && ctrl.recorder.is_some() {
            ctrl.auto_saved = true;
            say!("--save-after: saving now.");
            say_save_start(ctrl.request_save(qpc_now(), false));
        }

        if ctrl.stop_at.is_some_and(|at| now >= at) {
            say!("--run-for: time is up.");
            return;
        }

        if ctrl.retry_at.is_some_and(|at| now >= at)
            && let Some(target) = ctrl.target.clone()
        {
            match ctrl.start_recorder(target.clone()) {
                Ok(status) => {
                    ctrl.buffer_restarts += 1;
                    say!("The GPU works again: the buffer runs.");
                    let fx = tray_model.on_event(TrayEvent::BufferStarted(status));
                    apply_effects(tray, &fx);
                }
                Err(e) => {
                    tracing::info!("the buffer does not start yet: {e:#}");
                    ctrl.target = Some(target);
                    ctrl.retry_at = Some(now + DEVICE_RETRY_EVERY);
                }
            }
        }

        if let (Some(previous), Some(rec)) = (&ctrl.previous, &ctrl.recorder)
            && previous.done(rec)
        {
            ctrl.previous = None;
        }

        if ctrl.recorder.is_some() && ctrl.next_video_check.is_some_and(|at| now >= at) {
            ctrl.next_video_check = Some(now + VIDEO_CHECK_EVERY);
            let focused = ctrl.games.armed_has_focus();
            let health = ctrl
                .recorder
                .as_mut()
                .map_or(Health::Running, |rec| rec.check_video(focused));
            match health {
                Health::Running => {
                    ctrl.check_window();
                    ctrl.apply_work();
                    if ctrl.next_device_check.is_none() {
                        ctrl.check_audio_restart(false, tray_model, tray);
                    }
                }
                Health::SwitchedToMonitor(reason) => {
                    say!(
                        "{reason}. fn8 records the monitor of the game now. Older clips are lost."
                    );
                    ctrl.highlight_flush("the capture changed to the monitor");
                    ctrl.watch_buffer();
                    if let Some(rec) = &ctrl.recorder {
                        let label = buffer_label(&ctrl.buffer_name, rec);
                        let fx = tray_model.on_event(TrayEvent::CaptureChanged { label });
                        apply_effects(tray, &fx);
                    }
                }
                Health::TargetClosed => {
                    say!("The game window closed.");
                    // The game stays armed on its new window, or it is released.
                    ctrl.games.window_closed();
                    if !ctrl.follow_games("the game window closed", tray_model, tray) {
                        return;
                    }
                }
                Health::Restarted(reason) => {
                    ctrl.buffer_restarts += 1;
                    say!(
                        "Video stopped ({reason}). fn8 restarted the buffer. Older clips are lost."
                    );
                    play_error(&ctrl.sounds, ctrl.settings.volume);
                    ctrl.highlight_flush("the buffer started again");
                    ctrl.watch_buffer();
                    if let Some(rec) = &ctrl.recorder {
                        let fx = tray_model.on_event(TrayEvent::AudioUpdated {
                            audio_label: rec.audio_label().to_string(),
                        });
                        apply_effects(tray, &fx);
                    }
                }
                Health::Failed(reason) => {
                    say!(
                        "Video stopped again ({reason}). fn8 stops the buffer. Paste this line to the developer."
                    );
                    play_error(&ctrl.sounds, ctrl.settings.volume);
                    ctrl.stop_recorder("the video stopped again");
                    ctrl.video_failed = true;
                    let fx = tray_model.on_event(TrayEvent::VideoStopped(reason));
                    apply_effects(tray, &fx);
                    if ctrl.stop_on_failure() {
                        return;
                    }
                }
                Health::DeviceLost(reason) => {
                    say!(
                        "{reason}. fn8 tries to start the buffer again every {} s.",
                        DEVICE_RETRY_EVERY.as_secs()
                    );
                    play_error(&ctrl.sounds, ctrl.settings.volume);
                    let target = ctrl.target.clone();
                    ctrl.stop_recorder("the GPU device was lost");
                    ctrl.target = target;
                    ctrl.retry_at = Some(now + DEVICE_RETRY_EVERY);
                    let fx = tray_model.on_event(TrayEvent::VideoStopped(reason));
                    apply_effects(tray, &fx);
                }
            }
        }

        // The health check: while a buffer runs, its ring must get video packets.
        let checked = match (&ctrl.recorder, &mut ctrl.watchdog) {
            (Some(rec), Some(dog)) => {
                let fresh = rec
                    .ring()
                    .wait_for(qpc_now() - FRESH_PACKET, Duration::ZERO);
                // A window capture of a game that is not in front waits for its first frame.
                let waits_for_window = matches!(
                    rec.config().video,
                    VideoInput::Capture {
                        target: CaptureTarget::Window(_),
                        ..
                    }
                ) && rec.stats().frames_captured == 0
                    && !ctrl.games.armed_has_focus();
                let before = dog.health();
                let verdict = dog.check(now, fresh, !waits_for_window);
                Some((before, dog.health(), verdict))
            }
            _ => None,
        };
        if let Some((before, after, verdict)) = checked {
            if matches!(before, BufferHealth::Restarting { .. }) && after == BufferHealth::Ok {
                say!("Health check: the buffer gets video again after the restart.");
                ctrl.after_restart_video(tray_model, tray);
            }
            let healthy = match verdict {
                Verdict::Fine => true,
                Verdict::Restart(reason) => ctrl.health_restart(reason, tray_model, tray),
                Verdict::Fail(reason) => ctrl.health_fail(reason, tray_model, tray),
            };
            if !healthy {
                return;
            }
        }

        if !ctrl.hinted
            && let Some(started) = ctrl.started
            && now.saturating_duration_since(started) >= NO_FRAMES_HINT_AFTER
        {
            ctrl.hinted = true;
            if let Some(rec) = &ctrl.recorder
                && rec.stats().frames_captured == 0
            {
                say!(
                    "No frames from the screen. If the game runs in exclusive fullscreen, use borderless mode."
                );
            }
        }

        if ctrl.recorder.is_some() && ctrl.next_device_check.is_some_and(|at| now >= at) {
            ctrl.next_device_check = Some(now + DEVICE_CHECK_EVERY);
            ctrl.check_audio_restart(true, tray_model, tray);
        }
        // The disk check runs also while no buffer runs: the bar of the app goes away when the
        // user frees space. With no ring, the expected clip is the size limit (or 0).
        if ctrl.disk.due(now) {
            let ring_bytes = ctrl
                .recorder
                .as_ref()
                .map_or(0, |rec| rec.ring().stats().bytes);
            let expected = expected_clip_bytes(ctrl.settings.limit_bytes(), ring_bytes);
            if let Some(line) = ctrl.disk.check(now, expected) {
                say!("{line}");
            }
        }

        ctrl.report_missing_microphone();

        if let Some(rec) = &ctrl.recorder
            && ctrl.next_status.is_some_and(|at| now >= at)
        {
            ctrl.next_status = Some(now + STATUS_EVERY);
            say!(
                "{}",
                status_line(
                    &buffer_label(&ctrl.buffer_name, rec),
                    rec.ring().stats(),
                    &rec.stats(),
                    memory_use()
                )
            );
        }

        ctrl.show_highlights(tray_model, tray);
        let fx = tray_model.set_disk(ctrl.disk.status().state);
        apply_effects(tray, &fx);
        ctrl.publish_status(tray_model, tray, false);

        // Drain any messages queued synchronously by our own calls (such as `Tray::set_state`)
        // before sleeping in `MsgWaitForMultipleObjects`.
        if !pump_messages() {
            return;
        }
        if !tray_rx.is_empty() || !event_rx.is_empty() {
            continue;
        }

        let timeout_ms = match ctrl.next_deadline() {
            None => INFINITE,
            Some(deadline) => {
                duration_to_wait_ms(deadline.saturating_duration_since(Instant::now()))
            }
        };
        if timeout_ms > 0 {
            wait_for_messages_or_event(wake, timeout_ms);
        }
    }
}

/// Converts a duration into a Win32 wait timeout in milliseconds, rounding sub-millisecond
/// nonzero durations up to 1 ms to prevent short busy spins right before a deadline.
fn duration_to_wait_ms(dur: Duration) -> u32 {
    if dur.is_zero() {
        0
    } else {
        dur.as_millis().clamp(1, u128::from(u32::MAX - 1)) as u32
    }
}

/// Pumps all queued Win32 messages on the current thread. Returns `false` if `WM_QUIT` arrived.
fn pump_messages() -> bool {
    let mut msg = MSG::default();
    // SAFETY: Standard Win32 non-blocking message pump on the current thread.
    while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
        if msg.message == WM_QUIT {
            return false;
        }
        // SAFETY: `msg` was just populated by `PeekMessageW`.
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    true
}

/// Blocks until either `wake` is signaled, a Win32 message arrives, or `timeout_ms` elapses.
fn wait_for_messages_or_event(wake: &WakeEvent, timeout_ms: u32) {
    let handles = [wake.handle()];
    // SAFETY: `handles` holds one valid Win32 event handle for the duration of the wait.
    let _ = unsafe { MsgWaitForMultipleObjects(Some(&handles), false, timeout_ms, QS_ALLINPUT) };
}

/// Auto-reset Win32 event used to wake `MsgWaitForMultipleObjects` from background threads.
struct WakeEvent {
    handle: HANDLE,
}

// SAFETY: Win32 event handles can be signaled and closed across threads.
unsafe impl Send for WakeEvent {}
// SAFETY: `SetEvent` is thread-safe; `CloseHandle` runs once in `Drop`.
unsafe impl Sync for WakeEvent {}

impl WakeEvent {
    fn new() -> anyhow::Result<Self> {
        // SAFETY: Creates an unnamed auto-reset event initially nonsignaled.
        let handle = unsafe { CreateEventW(None, false, false, None) }
            .context("cannot create wake event")?;
        Ok(Self { handle })
    }

    fn signal(&self) {
        // SAFETY: `self.handle` is a valid event handle for the lifetime of `self`.
        let _ = unsafe { SetEvent(self.handle) };
    }

    fn handle(&self) -> HANDLE {
        self.handle
    }
}

impl Drop for WakeEvent {
    fn drop(&mut self) {
        // SAFETY: `self.handle` was created by `CreateEventW` and is closed once.
        let _ = unsafe { CloseHandle(self.handle) };
    }
}

/// Bridges the read-only Ctrl+C, hotkey and game watcher channels onto [`MainEvent`] and wakes
/// the Win32 message loop immediately whenever an event arrives. The edges of the push-to-talk
/// key set `talk` here first, so the microphone does not wait for the main loop.
struct WakeBridge {
    stop_tx: Option<Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl WakeBridge {
    fn start(
        ctrl_rx: Receiver<()>,
        input_rx: Receiver<InputEvent>,
        game_rx: Receiver<GameEvent>,
        talk: Arc<TalkSwitch>,
        event_tx: Sender<MainEvent>,
        wake: Arc<WakeEvent>,
    ) -> anyhow::Result<Self> {
        let (stop_tx, stop_rx) = crossbeam_channel::bounded::<()>(1);
        let thread = std::thread::Builder::new()
            .name("fn8-wake".into())
            .spawn(move || {
                let mut game_rx = game_rx;
                loop {
                    select! {
                        recv(stop_rx) -> _ => break,
                        recv(ctrl_rx) -> msg => {
                            let _ = event_tx.send(MainEvent::CtrlC);
                            wake.signal();
                            if msg.is_err() {
                                break;
                            }
                        }
                        recv(input_rx) -> msg => match msg {
                            Ok(InputEvent::SaveKey { time }) => {
                                let _ = event_tx.send(MainEvent::SaveKey { time, long: false });
                                wake.signal();
                            }
                            Ok(InputEvent::LongKey { time }) => {
                                let _ = event_tx.send(MainEvent::SaveKey { time, long: true });
                                wake.signal();
                            }
                            Ok(InputEvent::TalkDown { .. }) => {
                                talk.set_held(true);
                                let _ = event_tx.send(MainEvent::Talk { down: true });
                                wake.signal();
                            }
                            Ok(InputEvent::TalkUp { .. }) => {
                                talk.set_held(false);
                                let _ = event_tx.send(MainEvent::Talk { down: false });
                                wake.signal();
                            }
                            Ok(InputEvent::BookmarkKey { time }) => {
                                let _ = event_tx.send(MainEvent::BookmarkKey { time });
                                wake.signal();
                            }
                            Err(_) => break,
                        },
                        recv(game_rx) -> msg => match msg {
                            Ok(event) => {
                                let _ = event_tx.send(MainEvent::Game(event));
                                wake.signal();
                            }
                            // The watcher stopped (or never started): its channel closed.
                            Err(_) => game_rx = crossbeam_channel::never(),
                        },
                    }
                }
            })
            .context("cannot start the event wake thread")?;
        Ok(Self {
            stop_tx: Some(stop_tx),
            thread: Some(thread),
        })
    }

    fn stop(mut self) {
        self.stop_tx = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The client area size of window `hwnd`, or `None` if the window is gone.
fn client_size(hwnd: isize) -> Option<(u32, u32)> {
    let mut rect = RECT::default();
    // SAFETY: plain query into a local RECT; a stale handle makes the call fail.
    unsafe { GetClientRect(HWND(hwnd as *mut std::ffi::c_void), &mut rect) }.ok()?;
    Some((
        (rect.right - rect.left).max(0) as u32,
        (rect.bottom - rect.top).max(0) as u32,
    ))
}

/// The game and the capture mode for the tray and the console, for example
/// `Overwatch (window)`.
fn buffer_label(name: &str, recorder: &Recorder) -> String {
    format!("{name} ({})", recorder.capture_label())
}

/// The one log line of a game window that fn8 found again (WP-R5): the handle of the armed
/// game, the window that the buffer uses, and whether its window capture started. Writes
/// nothing when the handle did not change and no window capture failed.
fn say_window_change(game: &ArmedGame, window: isize, recorder: &Recorder) {
    let failed = matches!(recorder.fallback(), Some(WindowFallback::StartFailed(_)));
    if window == game.hwnd && !failed {
        return;
    }
    let started = matches!(
        recorder.video_input(),
        VideoInput::Capture {
            target: CaptureTarget::Window(_),
            ..
        }
    );
    let new = if window == game.hwnd {
        "none".to_string()
    } else {
        format!("Window({window})")
    };
    tracing::info!(
        "game window of {} (process {}): old Window({}), new {new}, window capture started: {}",
        game.name,
        game.pid,
        game.hwnd,
        if started { "yes" } else { "no" }
    );
}

/// The console line for the game that the buffer records next. `own` names the settings that
/// the override of the game changed (`RunSettings::for_game`): `Custom settings: clip 60 s, mic
/// off.` at the end of the line.
fn say_game(game: &ArmedGame, own: &[String]) {
    let own = if own.is_empty() {
        String::new()
    } else {
        format!(" Custom settings: {}.", own.join(", "))
    };
    match client_size(game.hwnd) {
        Some((w, h)) => say!(
            "Game: {} ({}, process {}), window client {w}x{h}.{own}",
            game.name,
            game.exe,
            game.pid
        ),
        None => say!(
            "Game: {} ({}, process {}).{own}",
            game.name,
            game.exe,
            game.pid
        ),
    }
}

fn play_error(sounds: &Option<Arc<Sounds>>, volume: u8) {
    if let Some(sounds) = sounds {
        sounds.play_error(volume);
    }
}

/// Watches the IDs of the default audio output and input devices, and the state of the
/// chosen microphone, via `IMMNotificationClient` (with automatic fallback to 1 s polling if
/// COM notification registration fails).
struct AudioDevice {
    enumerator: Option<wasapi::DeviceEnumerator>,
    /// Active `IMMNotificationClient` registration; unregisters automatically on `Drop`.
    registration: Option<wasapi::DeviceEventRegistration>,
    /// Main-loop wakeup channel used by `inject_change` (test faults).
    notify: (Sender<MainEvent>, Arc<WakeEvent>),
    /// The last output and input device IDs.
    last: [Option<String>; 2],
    /// The chosen microphone and whether it was active at the last call.
    chosen: Option<(String, bool)>,
    /// A `--test-fault audio-device-change` waits.
    injected: bool,
}

impl AudioDevice {
    /// `watch` false gives a watcher that reports only injected changes (audio off or
    /// synthetic). When `watch` is true, registers an `IMMNotificationClient` whose callbacks
    /// do nothing except send `MainEvent::AudioDeviceChanged` and signal `wake`.
    fn new(
        watch: bool,
        microphone: bool,
        chosen: Option<&str>,
        events: Sender<MainEvent>,
        wake: Arc<WakeEvent>,
    ) -> AudioDevice {
        let mut device = AudioDevice {
            enumerator: None,
            registration: None,
            notify: (events.clone(), Arc::clone(&wake)),
            last: [None, None],
            chosen: None,
            injected: false,
        };
        if !watch {
            return device;
        }
        // The main thread joins the multithreaded COM apartment. An error means it is
        // already in one, which also works.
        let _ = wasapi::initialize_mta();
        device.enumerator = wasapi::DeviceEnumerator::new()
            .map_err(|e| tracing::warn!("audio device check is off: {e}"))
            .ok();
        device.last = [
            device.current(wasapi::Direction::Render),
            device.current(wasapi::Direction::Capture),
        ];
        device.sync_chosen(microphone, chosen);
        if let Some(enumerator) = &device.enumerator {
            let mut callbacks = wasapi::DeviceEventCallbacks::new();
            let tx1 = events.clone();
            let w1 = Arc::clone(&wake);
            callbacks.set_default_device_callback(move |_, _, _| {
                let _ = tx1.send(MainEvent::AudioDeviceChanged);
                w1.signal();
            });
            let tx2 = events.clone();
            let w2 = Arc::clone(&wake);
            callbacks.set_device_state_callback(move |_, _| {
                let _ = tx2.send(MainEvent::AudioDeviceChanged);
                w2.signal();
            });
            let tx3 = events.clone();
            let w3 = Arc::clone(&wake);
            callbacks.set_device_added_callback(move |_| {
                let _ = tx3.send(MainEvent::AudioDeviceChanged);
                w3.signal();
            });
            callbacks.set_device_removed_callback(move |_| {
                let _ = events.send(MainEvent::AudioDeviceChanged);
                wake.signal();
            });
            match enumerator.register_notification_callback(callbacks) {
                Ok(reg) => device.registration = Some(reg),
                Err(e) => {
                    tracing::warn!(
                        "audio endpoint notifications unavailable, falling back to 1 s poll: {e}"
                    );
                }
            }
        }
        device
    }

    /// True when Windows `IMMNotificationClient` callbacks are active (no 1 s COM poll needed).
    fn has_notifications(&self) -> bool {
        self.registration.is_some()
    }

    /// Refreshes the tracked chosen microphone state after a config reload.
    fn sync_chosen(&mut self, microphone: bool, chosen: Option<&str>) {
        let Some(enumerator) = self.enumerator.as_ref() else {
            self.chosen = None;
            return;
        };
        self.chosen = chosen.filter(|_| microphone).map(|id| {
            let active = fn8_audio::is_endpoint_active(enumerator, id);
            (id.to_owned(), active)
        });
    }

    /// The ID of the default device, without opening it.
    fn current(&self, direction: wasapi::Direction) -> Option<String> {
        let enumerator = self.enumerator.as_ref()?;
        enumerator
            .get_default_device(direction)
            .and_then(|d| d.get_id())
            .ok()
    }

    /// Makes the next [`AudioDevice::changed`] call return true (tests). Wakes the loop
    /// directly when endpoint notifications replace the 1 s poll timer.
    fn inject_change(&mut self) {
        self.injected = true;
        if self.has_notifications() {
            let _ = self.notify.0.send(MainEvent::AudioDeviceChanged);
            self.notify.1.signal();
        }
    }

    /// Why the audio must start again, or `None`:
    ///
    /// - The default output device is now another device than at the last call.
    /// - With `microphone` and no chosen device (`chosen` is `None`): the default input
    ///   device is another device.
    /// - With `microphone` and a chosen device: that device came back or went away.
    ///
    /// No default device (all unplugged) is no change.
    fn changed(&mut self, microphone: bool, chosen: Option<&str>) -> Option<&'static str> {
        const DEFAULT_CHANGED: &str = "The default audio device changed";
        if std::mem::take(&mut self.injected) {
            return Some(DEFAULT_CHANGED);
        }
        let enumerator = self.enumerator.as_ref()?;
        let mut changed = None;
        for (index, direction) in [wasapi::Direction::Render, wasapi::Direction::Capture]
            .into_iter()
            .enumerate()
        {
            let now = self.current(direction);
            if now.is_some() && now != self.last[index] {
                let counts = index == 0 || (microphone && chosen.is_none());
                if counts && self.last[index].is_some() {
                    changed = Some(DEFAULT_CHANGED);
                }
                self.last[index] = now;
            }
        }
        match chosen.filter(|_| microphone) {
            Some(id) => {
                let active = fn8_audio::is_endpoint_active(enumerator, id);
                if let Some((last_id, was_active)) = &self.chosen
                    && last_id == id
                    && *was_active != active
                {
                    changed = Some(if active {
                        "The chosen microphone came back"
                    } else {
                        "The chosen microphone went away"
                    });
                }
                self.chosen = Some((id.to_owned(), active));
            }
            None => self.chosen = None,
        }
        changed
    }
}

/// The console line and the `Event::Error` text when the chosen microphone `name` is missing.
fn missing_microphone_message(name: &str) -> String {
    format!("The microphone \"{name}\" is missing. fn8 records the default microphone.")
}

/// One save request for the save thread, with the settings at the time of the request.
struct SaveJob {
    ring: Arc<PacketRing>,
    tracks: Arc<TrackRing>,
    press: Ticks,
    /// Wait for a video packet after `press`: false for the ring of a stopped recorder.
    wait: bool,
    library: Arc<Library>,
    target: SaveTarget,
    clipboard: bool,
    sounds: Option<Arc<Sounds>>,
    volume: u8,
    /// fn8 watched the game at the press: the clip gets its label and its marks.
    describe: bool,
    /// The presses of the mark key at the request (WP-MD6): the clip keeps those inside it.
    bookmarks: Vec<Ticks>,
}

impl SaveJob {
    /// Saves one clip, copies it to the clipboard and plays the sound immediately, adds its
    /// row to the library, and hands off separate tracks to `fn8-tracks`. Returns the report
    /// and whether the save counts as a failure for the process exit code.
    fn run(self, tracks: &TracksSender<TracksJob>) -> (SaveReport, bool) {
        let saved = save_clip_file(
            &self.ring,
            &self.tracks,
            &self.target,
            self.press,
            self.wait,
        );
        let (mut clip, mut meta) = match saved {
            Ok(pair) => pair,
            Err(e) => {
                let reason = format!("{e:#}");
                say!("Save failed: {reason}");
                play_error(&self.sounds, self.volume);
                let report = SaveReport {
                    clip: None,
                    error: Some(reason),
                    no_frames: e.downcast_ref::<NoClip>().is_some(),
                    describe: None,
                };
                return (report, true);
            }
        };
        meta.bookmarks = offsets(&self.bookmarks, clip.start, clip.duration);
        let (mut report, failed) = finish_f8_save(
            &clip,
            || self.confirm(&clip),
            || {
                self.library
                    .add(&meta)
                    .context("the clip is saved, but the library index failed")
            },
            || play_error(&self.sounds, self.volume),
        );
        if failed && report.clip.is_none() {
            return (report, true);
        }
        if self.describe {
            report.describe = Some((clip.path.clone(), clip.start, self.press));
        }
        if let Some(pending) = clip.tracks.take() {
            tracks.push(TracksJob {
                clip_path: clip.path,
                pending,
                library: self.library,
                highlight: false,
            });
        }
        (report, failed)
    }

    /// The save line, the clipboard copy and the sound for `clip`.
    fn confirm(&self, clip: &SavedClip) -> (SaveReport, bool) {
        let file = Some((clip.path.clone(), clip.bytes));
        if clip.over_limit {
            say!("{}", clip.summary());
            say!("The clip is larger than the limit, so it is not on the clipboard.");
            play_error(&self.sounds, self.volume);
            let report = SaveReport {
                clip: file,
                error: Some("clip is larger than the limit".into()),
                no_frames: false,
                describe: None,
            };
            return (report, true);
        }
        let mut line = clip.summary();
        if self.clipboard {
            match copy_file_to_clipboard(&clip.path) {
                Ok(()) => line.push_str(" | on the clipboard"),
                Err(e) => {
                    say!("{line}");
                    say!("Clipboard failed: {e}");
                    play_error(&self.sounds, self.volume);
                    let report = SaveReport {
                        clip: file,
                        error: Some(format!("clipboard failed: {e}")),
                        no_frames: false,
                        describe: None,
                    };
                    return (report, false);
                }
            }
        }
        say!("{line}");
        if let Some(sounds) = &self.sounds {
            sounds.play_saved(self.volume);
        }
        let report = SaveReport {
            clip: file,
            error: None,
            no_frames: false,
            describe: None,
        };
        (report, false)
    }
}

/// Runs user confirmation (`confirm`: clipboard + save sound) before indexing in SQLite
/// (`add_row`), keeping `Event::ClipSaved` (`report.clip`) gated on a committed library row.
fn finish_f8_save(
    clip: &SavedClip,
    confirm: impl FnOnce() -> (SaveReport, bool),
    add_row: impl FnOnce() -> anyhow::Result<()>,
    on_index_error_sound: impl FnOnce(),
) -> (SaveReport, bool) {
    let result = confirm();
    if let Some(line) = clip.balance_line() {
        say!("{line}");
    }
    if let Err(e) = add_row() {
        let reason = format!("{e:#}");
        say!("Save failed: {reason}");
        if result.0.error.is_none() {
            on_index_error_sound();
        }
        let report = SaveReport {
            clip: None,
            error: Some(reason),
            no_frames: false,
            describe: None,
        };
        return (report, true);
    }
    result
}

/// Separate-tracks encode job for the background `fn8-tracks` worker thread.
struct TracksJob {
    clip_path: PathBuf,
    pending: PendingTracks,
    library: Arc<Library>,
    highlight: bool,
}

impl TracksJob {
    /// Writes `<clip>.tracks.m4a` and updates the library row. If the clip was removed or
    /// renamed before this job runs (or while it encodes), writes no tracks file and raises
    /// no error dialog (a log line only).
    fn run(self) {
        if !self.clip_path.is_file() {
            say!(
                "The separate tracks were skipped: {} is no longer on disk.",
                self.clip_path.display()
            );
            return;
        }
        let out = tracks_path(&self.clip_path);
        let written = match write_tracks(
            &self.pending.audio,
            self.pending.origin,
            self.pending.gains,
            &out,
        ) {
            Ok(Some(written)) => written,
            Ok(None) => return,
            Err(e) => {
                if !self.clip_path.is_file() {
                    say!(
                        "The separate tracks were skipped: {} is no longer on disk.",
                        self.clip_path.display()
                    );
                } else if self.highlight {
                    say!("The separate tracks of the highlight were not saved: {e:#}");
                } else {
                    say!("The separate tracks were not saved: {e:#}");
                }
                return;
            }
        };
        if !self.clip_path.is_file() {
            let _ = std::fs::remove_file(&out);
            say!(
                "The separate tracks were skipped: {} is no longer on disk.",
                self.clip_path.display()
            );
            return;
        }
        match self.library.set_tracks(&self.clip_path, &written.tracks) {
            Ok(()) => {}
            Err(LibraryError::NotFound(_)) => {
                let _ = std::fs::remove_file(&out);
                say!(
                    "The separate tracks were skipped: {} is no longer in the library.",
                    self.clip_path.display()
                );
            }
            Err(e) => {
                if self.highlight {
                    say!("The separate tracks of the highlight were not indexed: {e:#}");
                } else {
                    say!("The separate tracks were saved, but the library index failed: {e:#}");
                }
            }
        }
    }
}

/// One automatic save for the `fn8-auto-save` thread: the packets of a plan, cut when the
/// plan arrived, with the settings at that time.
struct AutoJob {
    cut: CutClip,
    plan: ClipPlan,
    switches: Switches,
    /// The cap of the list at the plan (a new cap applies at the next automatic save).
    cap: u64,
    library: Arc<Library>,
    target: SaveTarget,
    /// The arrival of the plan.
    since: Ticks,
    /// The save sound, only with `highlights.sound`.
    sounds: Option<Arc<Sounds>>,
    volume: u8,
    /// The list thread: the replace and the cap after a whole save.
    list: Option<Sender<ListJob>>,
    /// The presses of the mark key when the plan arrived (WP-MD6).
    bookmarks: Vec<Ticks>,
}

impl AutoJob {
    /// Writes the clip on the background `fn8-auto-save` thread, adds its row, hands off its
    /// tracks file to `fn8-tracks`, and gives it to the list thread. No clipboard, no tray, no
    /// `Event::ClipSaved`. Returns the reason of a failed save: then fn8 replaces nothing and
    /// applies no cap, and plays no sound.
    fn run(self, tracks: &TracksSender<TracksJob>) -> Option<String> {
        let saved = save_highlight(
            self.cut,
            &self.plan,
            &self.switches,
            &self.library,
            &self.target,
            self.since,
            &self.bookmarks,
        );
        let saved = match saved {
            Ok(AutoSaved::Saved { clip, mut saved }) => {
                if let Some(line) = saved.balance_line() {
                    say!("{line}");
                }
                if let Some(pending) = saved.tracks.take() {
                    tracks.push(TracksJob {
                        clip_path: saved.path,
                        pending,
                        library: Arc::clone(&self.library),
                        highlight: true,
                    });
                }
                Ok(Some(clip))
            }
            Ok(AutoSaved::NotSaved(reason)) => {
                say!("Highlight not saved: {reason}.");
                Ok(None)
            }
            Err(e) => Err(format!("{e:#}")),
        };
        match saved {
            Ok(Some(clip)) => {
                if let Some(sounds) = &self.sounds {
                    sounds.play_saved(self.volume);
                }
                if let Some(list) = &self.list {
                    let _ = list.send(ListJob::Added {
                        library: self.library,
                        clip,
                        switches: self.switches,
                        cap: self.cap,
                    });
                }
                None
            }
            Ok(None) => None,
            Err(reason) => {
                say!("Highlight not saved: {reason}");
                Some(reason)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WP-R3 item 6: the measured VALORANT window (client 2576 x 1431 on a monitor of
    /// 2560 x 1440) is larger than its monitor, so it records the monitor from the start. A
    /// borderless window of the monitor size, a window 1 px short (measured on another
    /// game) and a maximized window above the taskbar are not.
    #[test]
    fn a_window_larger_than_its_monitor_is_found() {
        let monitor = Rect::new(0, 0, 2560, 1440);
        assert!(exceeds_monitor(Rect::new(-8, 0, 2568, 1431), monitor));
        assert!(exceeds_monitor(Rect::new(0, 0, 2576, 1431), monitor));
        assert!(!exceeds_monitor(Rect::new(0, 0, 2560, 1440), monitor));
        assert!(!exceeds_monitor(Rect::new(0, 0, 2560, 1439), monitor));
        assert!(!exceeds_monitor(Rect::new(0, 23, 2560, 1400), monitor));
        assert!(!exceeds_monitor(Rect::new(-2, -2, 2562, 1442), monitor));
        // A second monitor on the left.
        let left = Rect::new(-1920, 0, 0, 1080);
        assert!(!exceeds_monitor(Rect::new(-1920, 0, 0, 1080), left));
        assert!(exceeds_monitor(Rect::new(-1928, 0, 8, 1080), left));
    }

    /// WP-AC7 (spec 20.6, `picture_shape`): a monitor capture shows the kill feed where the
    /// detector reads it only when the game window fills the monitor. A borderless window,
    /// the measured VALORANT window (larger than its monitor) and a window 1 px short fill
    /// it; a 4:3 window in the middle and a window above the taskbar do not.
    #[test]
    fn a_game_window_that_does_not_fill_its_monitor_is_found() {
        let monitor = Rect::new(0, 0, 2560, 1440);
        assert!(window_fills_monitor(Rect::new(0, 0, 2560, 1440), monitor));
        assert!(window_fills_monitor(Rect::new(0, 0, 2576, 1431), monitor));
        assert!(window_fills_monitor(Rect::new(0, 0, 2560, 1439), monitor));
        assert!(!window_fills_monitor(
            Rect::new(320, 0, 2240, 1440),
            monitor
        ));
        assert!(!window_fills_monitor(Rect::new(0, 0, 2560, 1400), monitor));
        let left = Rect::new(-1920, 0, 0, 1080);
        assert!(window_fills_monitor(Rect::new(-1920, 0, 0, 1080), left));
        assert!(!window_fills_monitor(
            Rect::new(-1600, 100, -320, 1060),
            left
        ));
    }

    /// WP-AC7, test 4: a save that fails changes nothing: no row, no replace, no cap, no
    /// sound; the reason comes back for `Event::Error`.
    #[test]
    fn an_automatic_save_that_fails_changes_nothing() {
        use fn8_highlights::Highlight;
        use fn8_types::highlight::{HighlightKind, HighlightLabel};

        let dir = tempfile::tempdir().unwrap();
        let library = Arc::new(Library::open(&dir.path().join("lib.db"), dir.path()).unwrap());
        let (ring, tracks, last) = crate::save::tests::make_quiet_ring_clip(4);
        let plan = ClipPlan {
            start: last - Ticks::from_secs(30),
            end: last,
            label: HighlightLabel::Kill,
            highlights: vec![Highlight {
                kind: HighlightKind::Kill,
                at: last - Ticks::from_secs(2),
            }],
        };
        // The clip folder is a file: the folder `Highlights` cannot be made.
        let blocked = dir.path().join("not a folder");
        std::fs::write(&blocked, b"x").unwrap();
        let (list_tx, list_rx) = crossbeam_channel::unbounded();
        let job = AutoJob {
            cut: cut_clip(&ring, &tracks, plan.end, plan.end - plan.start).unwrap(),
            plan,
            switches: Switches {
                kill: true,
                ..Switches::default()
            },
            cap: 1,
            library: Arc::clone(&library),
            target: SaveTarget {
                out_dir: blocked,
                game_name: KILL_FEED_GAME.into(),
                seconds: 30,
                limit_bytes: Some(20_000_000),
                normalize: false,
                balance: false,
                long: false,
            },
            since: last,
            sounds: None,
            volume: 0,
            list: Some(list_tx),
            bookmarks: Vec::new(),
        };
        let tracks = TracksSender::from_fn(|_| {});
        let reason = job.run(&tracks).expect("the save fails");
        assert!(reason.contains("cannot make the folder"), "{reason}");
        assert!(list_rx.try_recv().is_err(), "no replace and no cap");
        assert!(library.all_highlights().unwrap().is_empty());
    }

    /// WP-MD6: an F8 save (`SaveJob`) writes the presses of the mark key inside its file to the
    /// library row, in ms from its first frame; a press before the buffer stays out.
    #[test]
    fn an_f8_save_writes_its_marks_to_the_library_row() {
        let dir = tempfile::tempdir().unwrap();
        let library = Arc::new(Library::open(&dir.path().join("lib.db"), dir.path()).unwrap());
        let (ring, tracks, last) = crate::save::tests::make_quiet_ring_clip(4);
        let inside = last - Ticks::from_secs(2);
        let job = SaveJob {
            ring: Arc::new(ring),
            tracks: Arc::new(tracks),
            press: last,
            wait: false,
            library: Arc::clone(&library),
            target: SaveTarget {
                out_dir: dir.path().to_path_buf(),
                game_name: "Valorant".into(),
                seconds: 30,
                limit_bytes: Some(20_000_000),
                normalize: false,
                balance: false,
                long: false,
            },
            clipboard: false,
            sounds: None,
            volume: 0,
            describe: false,
            bookmarks: vec![last - Ticks::from_secs(60), inside],
        };
        let (report, failed) = job.run(&TracksSender::from_fn(|_| {}));
        assert!(!failed, "{:?}", report.error);
        let (path, _) = report.clip.expect("a clip");
        let row = library.get(&path).unwrap().expect("the row");
        let [mark] = row.bookmarks[..] else {
            panic!("marks {:?}", row.bookmarks);
        };
        // The file ends at the last frame: the mark is 2 s (and up to 1 frame) before its end.
        let from_end = i64::from(row.duration_ms) - i64::from(mark);
        assert!(
            (2_000..=2_050).contains(&from_end),
            "mark {mark} of {} ms",
            row.duration_ms
        );
    }

    /// `Status.version` is the version of `version.json`, else the version of the crate.
    #[test]
    fn the_version_comes_from_version_json() {
        let file = r#"{"version":"0.1.240","sha":"fc74e60","built_at":"2026-12-07T10:00:00Z"}"#;
        assert_eq!(version_of(Some(file)), "0.1.240");
        assert_eq!(version_of(None), env!("CARGO_PKG_VERSION"));
        assert_eq!(version_of(Some("not json")), env!("CARGO_PKG_VERSION"));
        assert_eq!(version_of(Some("{}")), env!("CARGO_PKG_VERSION"));
    }

    /// Finding 8: user confirmation (clipboard + save sound) runs before `library.add`, and
    /// `Event::ClipSaved` (`report.clip`) is emitted only after `library.add` succeeds.
    #[test]
    fn confirm_runs_before_library_add_and_clip_saved_requires_index_success() {
        use std::cell::RefCell;

        let clip = SavedClip {
            path: PathBuf::from(r"C:\clips\Test\clip.mp4"),
            bytes: 1_234,
            limit_bytes: Some(20_000_000),
            duration: Ticks::from_secs(4),
            start: Ticks::ZERO,
            gops_dropped: 0,
            over_limit: false,
            audio_packets: 10,
            loudness: None,
            balance: None,
            save_time: Duration::from_millis(50),
            tracks: None,
        };
        let order = RefCell::new(Vec::new());
        let (report, failed) = finish_f8_save(
            &clip,
            || {
                order.borrow_mut().push("confirm");
                (
                    SaveReport {
                        clip: Some((clip.path.clone(), clip.bytes)),
                        error: None,
                        no_frames: false,
                        describe: None,
                    },
                    false,
                )
            },
            || {
                order.borrow_mut().push("library.add");
                Ok(())
            },
            || order.borrow_mut().push("error_sound"),
        );
        assert_eq!(*order.borrow(), ["confirm", "library.add"]);
        assert!(!failed);
        assert_eq!(report.clip, Some((clip.path.clone(), clip.bytes)));
        assert!(report.error.is_none());

        // When `library.add` fails, `confirm` still ran first, and `report.clip` is cleared so
        // `Event::ClipSaved` does not fire without a committed library row.
        let fail_order = RefCell::new(Vec::new());
        let (report, failed) = finish_f8_save(
            &clip,
            || {
                fail_order.borrow_mut().push("confirm");
                (
                    SaveReport {
                        clip: Some((clip.path.clone(), clip.bytes)),
                        error: None,
                        no_frames: false,
                        describe: None,
                    },
                    false,
                )
            },
            || {
                fail_order.borrow_mut().push("library.add");
                anyhow::bail!("sqlite busy")
            },
            || fail_order.borrow_mut().push("error_sound"),
        );
        assert_eq!(
            *fail_order.borrow(),
            ["confirm", "library.add", "error_sound"]
        );
        assert!(failed);
        assert!(report.clip.is_none());
        assert!(report.error.unwrap().contains("sqlite busy"));
    }

    /// Finding 1.3: a clip removed before `fn8-tracks` runs gets no tracks file and no error.
    #[test]
    fn tracks_job_skips_deleted_clip_without_writing_tracks_file() {
        let dir = tempfile::tempdir().unwrap();
        let library = Arc::new(Library::open(&dir.path().join("lib.db"), dir.path()).unwrap());
        let (ring, tracks_ring, press) = crate::save::tests::make_quiet_ring_clip(2);
        let target = SaveTarget {
            out_dir: dir.path().to_path_buf(),
            game_name: "Overwatch".into(),
            seconds: 2,
            limit_bytes: Some(20_000_000),
            normalize: false,
            balance: false,
            long: false,
        };
        let (mut saved, _meta) =
            save_clip_file(&ring, &tracks_ring, &target, press, false).unwrap();
        let pending = saved.tracks.take().expect("clip has tracks");
        // Delete the clip before `TracksJob` runs.
        std::fs::remove_file(&saved.path).unwrap();
        let out = tracks_path(&saved.path);
        TracksJob {
            clip_path: saved.path,
            pending,
            library,
            highlight: false,
        }
        .run();
        assert!(!out.exists(), "no tracks file written for a deleted clip");
    }
}
