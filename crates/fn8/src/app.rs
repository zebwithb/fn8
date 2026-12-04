//! The console program: settings, game detection, the buffer, the save key, the save thread,
//! the tray icon, and the Win32 message loop.

#[path = "tray.rs"]
pub mod tray;

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::Context;
use crossbeam_channel::{Receiver, Sender, select};
use fn8_capture::{CaptureTarget, SyntheticMode, qpc_now};
use fn8_encode::PipelineStats;
use fn8_input::{GameWatcher, HotkeyListener};
use fn8_library::Library;
use fn8_ring::{PacketRing, RingStats};
use fn8_shell::{Sounds, Tray, TrayCommand, copy_file_to_clipboard};
use fn8_types::Ticks;
use fn8_types::config::CaptureMode;
use fn8_types::events::{GameEvent, InputEvent};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, RECT};
use windows::Win32::System::Threading::{CreateEventW, INFINITE, SetEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetClientRect, MSG, MsgWaitForMultipleObjects, PM_REMOVE, PeekMessageW,
    QS_ALLINPUT, TranslateMessage, WM_QUIT,
};

use crate::cli::{Args, USAGE};
use crate::game::{ArmedGame, GameCommand, GameController};
use crate::recorder::{
    AudioInput, Health, Recorder, RecorderConfig, VideoInput, monitor_of_window,
};
use crate::save::{SaveTarget, save_clip};
use crate::settings::{DESKTOP_NAME, RunSettings, config_path, load_config, resolve};
use crate::win::{MemoryUse, cpu_time, keep_mta_alive, memory_use, route_ctrl_c, trim_working_set};

use self::tray::{
    BufferStatus, MenuTarget, TooltipContext, TrayEvent, TrayStateMachine, apply_effects,
    embedded_icons, ensure_config_file, handle_tray_command, open_file_in_default_editor,
    open_folder_in_explorer,
};

static SAVED_WAV: &[u8] = include_bytes!("../../../assets/sounds/saved.wav");
static ERROR_WAV: &[u8] = include_bytes!("../../../assets/sounds/error.wav");

/// Console status interval.
const STATUS_EVERY: Duration = Duration::from_secs(10);
/// Interval of the default audio device check.
const DEVICE_CHECK_EVERY: Duration = Duration::from_secs(2);
/// Interval of the video health and window-capture check while buffering.
const VIDEO_CHECK_EVERY: Duration = Duration::from_millis(500);
/// The tray text after "waiting for".
const WAITING_FOR: &str = "a game";
/// Duration of the temporary "buffer is off" error tray notice after F8 while off.
const OFF_NOTICE_DURATION: Duration = Duration::from_secs(1);
/// Without one captured frame after this time, fn8 prints the borderless hint.
const NO_FRAMES_HINT_AFTER: Duration = Duration::from_secs(5);
/// The longest wait for a running save when fn8 stops.
const SAVE_DRAIN: Duration = Duration::from_secs(15);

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

/// Runs `fn8.exe` with the parsed flags until Ctrl+C, tray Quit, or `--run-for`. Exit code 1 if
/// a save failed or the video stopped for good.
pub fn run(args: Args) -> anyhow::Result<ExitCode> {
    if args.help {
        println!("{USAGE}");
        return Ok(ExitCode::SUCCESS);
    }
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

    println!("fn8 test build. Press Ctrl+C to stop.");

    let (tray_tx, tray_rx) = crossbeam_channel::unbounded();
    let tray = if args.no_tray {
        None
    } else {
        Some(Tray::new(embedded_icons(), tray_tx).context("cannot create the tray icon")?)
    };

    let mut tray_model = TrayStateMachine::new(TooltipContext {
        seconds: settings.seconds,
        limit_bytes: settings.limit_bytes,
    });
    apply_effects(tray.as_ref(), &[tray_model.initial_effect()]);

    let library = Arc::new(
        Library::open(&settings.library_db, &settings.out_dir).with_context(|| {
            format!(
                "cannot open the library index {}",
                settings.library_db.display()
            )
        })?,
    );
    let sounds = settings
        .sound
        .then(|| Arc::new(Sounds::new(SAVED_WAV, ERROR_WAV)));

    let wake = Arc::new(WakeEvent::new()?);
    let (event_tx, event_rx) = crossbeam_channel::unbounded();

    let (input_tx, input_rx) = crossbeam_channel::unbounded();
    let hotkey = HotkeyListener::start(settings.save_vk, input_tx)
        .context("the save key listener does not start")?;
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
        event_tx.clone(),
        Arc::clone(&wake),
    )?;

    let saver = Saver::start(
        SaveWorker {
            library,
            target: SaveTarget {
                out_dir: settings.out_dir.clone(),
                game_name: DESKTOP_NAME.to_string(),
                seconds: settings.seconds,
                limit_bytes: settings.limit_bytes,
                normalize: settings.audio.normalize,
            },
            clipboard: settings.clipboard,
            sounds: sounds.clone(),
            volume: settings.volume,
        },
        event_tx,
        Arc::clone(&wake),
    )?;

    let device = AudioDevice::new(
        !settings.synthetic && settings.audio.source != fn8_types::config::AudioSource::Off,
    );

    let mut games = GameController::new(settings.games.clone());
    if settings.capture_foreground {
        games.force_next_foreground();
    }
    let stop_at = settings.run_for.map(|d| Instant::now() + d);
    let mut ctrl = LiveController {
        settings,
        config_file,
        no_tray: args.no_tray,
        recorder: None,
        buffer_name: String::new(),
        saver,
        sounds,
        device,
        games,
        watcher,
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
    };

    if ctrl.settings.synthetic {
        let status = ctrl.start_recorder(BufferTarget::Synthetic)?;
        let fx = tray_model.on_event(TrayEvent::BufferStarted(status));
        apply_effects(tray.as_ref(), &fx);
    } else {
        println!(
            "Waiting for a game. fn8 starts the buffer when a game gets focus ({} capture).",
            capture_mode_name(ctrl.settings.capture_mode)
        );
        let fx = tray_model.on_event(TrayEvent::WaitingForGame(WAITING_FOR.into()));
        apply_effects(tray.as_ref(), &fx);
    }
    let setup_cpu = cpu_time();

    main_loop(
        &mut ctrl,
        &mut tray_model,
        tray.as_ref(),
        &tray_rx,
        &event_rx,
        &wake,
    );

    let memory = memory_use();
    drop(tray);
    hotkey.stop();
    if let Some(watcher) = ctrl.watcher.take() {
        watcher.stop();
    }
    bridge.stop();
    let video_failed = ctrl.video_failed;
    let failed_saves = ctrl.finish_and_stop(memory)?;
    let total_cpu = cpu_time();
    println!(
        "CPU time {:.3} s, of which {:.3} s after the setup.",
        total_cpu.as_secs_f64(),
        total_cpu.saturating_sub(setup_cpu).as_secs_f64()
    );

    Ok(if video_failed || failed_saves > 0 {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

fn print_start(settings: &RunSettings, label: &str, recorder: &Recorder) {
    let output = recorder.output();
    let source = recorder.source_size();
    if let Some(fallback) = recorder.fallback() {
        println!("{fallback}. fn8 records the monitor of the game.");
    }
    println!(
        "Buffer on: {label}, source {}x{}, output {}x{} at {} fps, video {:.2} Mbps, clip {} s, limit {} MB, audio: {}.",
        source.0,
        source.1,
        output.width,
        output.height,
        output.fps,
        f64::from(recorder.video_bitrate()) / 1e6,
        settings.seconds,
        settings.limit_bytes as f64 / 1e6,
        recorder.audio_label()
    );
    if output.below_quality_floor {
        println!("The size limit is small for this clip length: the picture quality is low.");
    }
    println!(
        "GPU: {}. NVENC open {} ms. Clip folder: {}",
        recorder.adapter_name(),
        recorder.encoder_open_time().as_millis(),
        settings.out_dir.display()
    );
    println!(
        "Press {} to save the last {} s.",
        key_name(settings.save_vk),
        settings.seconds
    );
}

/// `window` or `monitor`.
fn capture_mode_name(mode: CaptureMode) -> &'static str {
    match mode {
        CaptureMode::Window => "window",
        CaptureMode::Monitor => "monitor",
    }
}

/// What a buffer records.
enum BufferTarget {
    /// The test pattern and the test tone (`--synthetic`).
    Synthetic,
    /// The primary monitor and system audio, without a game (the user turned the buffer on).
    Desktop,
    /// A game: its window or its monitor, and its audio.
    Game(ArmedGame),
}

/// `F8` for 0x77, else the key code.
fn key_name(vk: u16) -> String {
    match vk {
        0x70..=0x87 => format!("F{}", vk - 0x6F),
        _ => format!("the key with code 0x{vk:02X}"),
    }
}

/// Events sent from background threads (Ctrl+C, hotkey, game watcher, save worker) to the
/// Win32 main loop.
enum MainEvent {
    CtrlC,
    SaveKey(Ticks),
    Game(GameEvent),
    SaveDone(SaveOutcome),
}

/// Result reported by [`SaveWorker`] back to the main thread.
enum SaveOutcome {
    Saved,
    Failed { reason: String },
}

/// Runtime state of the live recorder and its periodic timers.
struct LiveController {
    settings: RunSettings,
    config_file: Option<PathBuf>,
    no_tray: bool,
    recorder: Option<Recorder>,
    /// Clip folder and file name of the running buffer: the game name or `Desktop`.
    buffer_name: String,
    saver: Saver,
    sounds: Option<Arc<Sounds>>,
    device: AudioDevice,
    games: GameController,
    watcher: Option<GameWatcher>,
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
}

impl LiveController {
    fn start_recorder(&mut self, target: BufferTarget) -> anyhow::Result<BufferStatus> {
        let cursor = self.settings.cursor;
        let (name, video, game_pid) = match &target {
            BufferTarget::Synthetic => (
                "Test".to_string(),
                VideoInput::Synthetic(SyntheticMode::Pattern),
                None,
            ),
            BufferTarget::Desktop => (
                DESKTOP_NAME.to_string(),
                VideoInput::Capture {
                    target: CaptureTarget::primary_monitor(),
                    cursor,
                },
                None,
            ),
            BufferTarget::Game(game) => {
                let target = match self.settings.capture_mode {
                    CaptureMode::Window => CaptureTarget::Window(game.hwnd),
                    CaptureMode::Monitor => monitor_of_window(game.hwnd),
                };
                (
                    game.name(),
                    VideoInput::Capture { target, cursor },
                    Some(game.pid),
                )
            }
        };
        let audio = if self.settings.synthetic {
            AudioInput::Synthetic
        } else {
            AudioInput::Live {
                config: self.settings.audio.clone(),
                game_pid,
            }
        };
        let recorder = Recorder::start(RecorderConfig {
            video,
            audio,
            seconds: self.settings.seconds,
            limit_bytes: self.settings.limit_bytes,
            max_fps: self.settings.max_fps,
        })?;
        let status = BufferStatus {
            label: buffer_label(&name, &recorder),
            audio_label: recorder.audio_label().to_string(),
        };
        print_start(&self.settings, &status.label, &recorder);
        // The setup touched many pages that the buffer does not use again.
        trim_working_set();

        let now = Instant::now();
        self.recorder = Some(recorder);
        self.buffer_name = name;
        self.video_failed = false;
        self.off_notice_until = None;
        self.started = Some(now);
        if self.save_at.is_none() {
            self.save_at = self.settings.save_after.map(|d| now + d);
        }
        self.next_status = Some(now + STATUS_EVERY);
        self.next_device_check = Some(now + DEVICE_CHECK_EVERY);
        self.next_video_check = Some(now + VIDEO_CHECK_EVERY);
        self.hinted = self.settings.synthetic;
        Ok(status)
    }

    /// Tells the game watcher which process exit to report.
    fn watch_exit(&self, pid: Option<u32>) {
        if let Some(watcher) = &self.watcher {
            watcher.watch_exit(pid);
        }
    }

    /// Starts, switches or stops the buffer for a game command. Returns `false` when fn8 must
    /// stop (the buffer did not start in a run without a tray or with `--run-for`).
    fn on_game_command(
        &mut self,
        cmd: GameCommand,
        tray_model: &mut TrayStateMachine,
        tray: Option<&Tray>,
    ) -> bool {
        match cmd {
            GameCommand::Arm(game) | GameCommand::Switch(game) => {
                self.stop_recorder();
                match client_size(game.hwnd) {
                    Some((w, h)) => println!(
                        "Game: {} (process {}), window client {w}x{h}.",
                        game.exe, game.pid
                    ),
                    None => println!("Game: {} (process {}).", game.exe, game.pid),
                }
                self.watch_exit(Some(game.pid));
                match self.start_recorder(BufferTarget::Game(game)) {
                    Ok(status) => {
                        let fx = tray_model.on_event(TrayEvent::BufferStarted(status));
                        apply_effects(tray, &fx);
                    }
                    Err(err) => {
                        let reason = format!("{err:#}");
                        println!("Cannot start the buffer: {reason}");
                        play_error(&self.sounds, self.settings.volume);
                        self.games.release();
                        self.watch_exit(None);
                        self.video_failed = true;
                        let fx = tray_model.on_event(TrayEvent::VideoStopped(reason));
                        apply_effects(tray, &fx);
                        if self.no_tray || self.settings.run_for.is_some() {
                            return false;
                        }
                    }
                }
            }
            GameCommand::Disarm(game) => {
                self.stop_recorder();
                self.watch_exit(None);
                println!("{} ended. fn8 waits for a game.", game.exe);
                let fx = tray_model.on_event(TrayEvent::WaitingForGame(WAITING_FOR.into()));
                apply_effects(tray, &fx);
            }
        }
        true
    }

    fn stop_recorder(&mut self) {
        if let Some(rec) = self.recorder.take() {
            let ring = Arc::clone(rec.ring());
            match rec.stop() {
                Ok(stats) => self.last_stats = Some(stats),
                Err(e) => tracing::warn!("recorder stop failed: {e:#}"),
            }
            ring.clear();
            println!("Buffer off.");
        }
        self.started = None;
        self.next_status = None;
        self.next_device_check = None;
        self.next_video_check = None;
    }

    fn request_save(&self, press: Ticks) -> bool {
        if let Some(rec) = &self.recorder {
            self.saver
                .request(Arc::clone(rec.ring()), press, self.buffer_name.clone());
            true
        } else {
            println!("Buffer is off: clip not saved.");
            false
        }
    }

    fn next_deadline(&self) -> Option<Instant> {
        let mut candidates = [None; 8];
        let mut len = 0;
        let mut push = |opt: Option<Instant>| {
            if let Some(t) = opt {
                candidates[len] = Some(t);
                len += 1;
            }
        };

        push(self.off_notice_until);
        if !self.auto_saved && self.recorder.is_some() {
            push(self.save_at);
        }
        push(self.stop_at);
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
        let failed_saves = self.saver.finish();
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
            println!(
                "Stopped. Captured {}, encoded {}, repeated {}, dropped {}, held {}, ticks missed {}, frame pool recreated {}. RAM at the stop {:.0} MB.",
                stats.frames_captured,
                stats.frames_encoded,
                stats.frames_repeated,
                stats.frames_dropped,
                stats.frames_held,
                stats.ticks_missed,
                stats.frames_pool_recreated,
                memory.working_set as f64 / 1e6
            );
        } else {
            println!("Stopped.");
        }
        Ok(failed_saves)
    }
}

impl MenuTarget for LiveController {
    fn save_now(&mut self) -> bool {
        self.request_save(qpc_now())
    }

    fn stop_buffer(&mut self) {
        self.games.set_enabled(false);
        self.watch_exit(None);
        self.stop_recorder();
    }

    fn start_buffer(&mut self) -> Result<BufferStatus, String> {
        let target = if self.settings.synthetic {
            BufferTarget::Synthetic
        } else {
            match self.games.set_enabled(true) {
                Some(GameCommand::Arm(game) | GameCommand::Switch(game)) => {
                    self.watch_exit(Some(game.pid));
                    BufferTarget::Game(game)
                }
                Some(GameCommand::Disarm(_)) | None => BufferTarget::Desktop,
            }
        };
        let is_game = matches!(target, BufferTarget::Game(_));
        self.start_recorder(target).map_err(|e| {
            if is_game {
                self.games.release();
                self.watch_exit(None);
            }
            format!("{e:#}")
        })
    }

    fn open_library(&mut self) -> Result<(), String> {
        open_folder_in_explorer(&self.settings.out_dir).map_err(|e| format!("{e:#}"))
    }

    fn open_settings(&mut self) -> Result<(), String> {
        let Some(path) = self.config_file.as_deref() else {
            return Err("APPDATA is not set".into());
        };
        ensure_config_file(path).map_err(|e| format!("{e:#}"))?;
        open_file_in_default_editor(path).map_err(|e| format!("{e:#}"))
    }

    fn play_error_sound(&mut self) {
        play_error(&self.sounds, self.settings.volume);
    }
}

/// Runs the Win32 message loop on the main thread, servicing tray menu events, hotkey/Ctrl+C/save
/// channels, and periodic timers with zero busy waiting via `MsgWaitForMultipleObjects`.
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
            let fx = handle_tray_command(cmd, tray_model, ctrl);
            apply_effects(tray, &fx);
            if tray_model.off_notice_active() && ctrl.off_notice_until.is_none() {
                ctrl.off_notice_until = Some(Instant::now() + OFF_NOTICE_DURATION);
            }
            if tray_model.quit_requested() {
                return;
            }
        }

        while let Ok(event) = event_rx.try_recv() {
            match event {
                MainEvent::CtrlC => {
                    let _ = tray_model.on_event(TrayEvent::Quit);
                    return;
                }
                MainEvent::SaveKey(time) => {
                    if !ctrl.request_save(time) {
                        play_error(&ctrl.sounds, ctrl.settings.volume);
                        let fx = tray_model.on_event(TrayEvent::SaveWhileOff);
                        apply_effects(tray, &fx);
                        if tray_model.off_notice_active() {
                            ctrl.off_notice_until = Some(Instant::now() + OFF_NOTICE_DURATION);
                        }
                    }
                }
                MainEvent::Game(event) => {
                    if let Some(cmd) = ctrl.games.on_event(&event)
                        && !ctrl.on_game_command(cmd, tray_model, tray)
                    {
                        return;
                    }
                }
                MainEvent::SaveDone(SaveOutcome::Saved) => {
                    let fx = tray_model.on_event(TrayEvent::SaveOk);
                    apply_effects(tray, &fx);
                }
                MainEvent::SaveDone(SaveOutcome::Failed { reason }) => {
                    let fx = tray_model.on_event(TrayEvent::SaveError(reason));
                    apply_effects(tray, &fx);
                }
            }
        }

        let now = Instant::now();

        if ctrl.off_notice_until.is_some_and(|until| now >= until) {
            ctrl.off_notice_until = None;
            let fx = tray_model.on_event(TrayEvent::OffNoticeExpired);
            apply_effects(tray, &fx);
        }

        if ctrl.save_at.is_some_and(|at| now >= at) && !ctrl.auto_saved && ctrl.recorder.is_some() {
            ctrl.auto_saved = true;
            println!("--save-after: saving now.");
            ctrl.request_save(qpc_now());
        }

        if ctrl.stop_at.is_some_and(|at| now >= at) {
            println!("--run-for: time is up.");
            return;
        }

        if ctrl.recorder.is_some() && ctrl.next_video_check.is_some_and(|at| now >= at) {
            ctrl.next_video_check = Some(now + VIDEO_CHECK_EVERY);
            let focused = ctrl.games.armed_has_focus();
            let health = ctrl
                .recorder
                .as_mut()
                .map_or(Health::Running, |rec| rec.check_video(focused));
            match health {
                Health::Running => {}
                Health::SwitchedToMonitor(reason) => {
                    println!(
                        "{reason}. fn8 records the monitor of the game now. Older clips are lost."
                    );
                    if let Some(rec) = &ctrl.recorder {
                        let label = buffer_label(&ctrl.buffer_name, rec);
                        let fx = tray_model.on_event(TrayEvent::CaptureChanged { label });
                        apply_effects(tray, &fx);
                    }
                }
                Health::TargetClosed => {
                    println!("The game window closed. fn8 waits for a game.");
                    ctrl.stop_recorder();
                    ctrl.games.release();
                    ctrl.watch_exit(None);
                    let fx = tray_model.on_event(TrayEvent::WaitingForGame(WAITING_FOR.into()));
                    apply_effects(tray, &fx);
                }
                Health::Restarted(reason) => {
                    println!(
                        "Video stopped ({reason}). fn8 restarted the buffer. Older clips are lost."
                    );
                    play_error(&ctrl.sounds, ctrl.settings.volume);
                    if let Some(rec) = &ctrl.recorder {
                        let fx = tray_model.on_event(TrayEvent::AudioUpdated {
                            audio_label: rec.audio_label().to_string(),
                        });
                        apply_effects(tray, &fx);
                    }
                }
                Health::Failed(reason) => {
                    println!(
                        "Video stopped again ({reason}). fn8 stops. Paste this line to the developer."
                    );
                    play_error(&ctrl.sounds, ctrl.settings.volume);
                    ctrl.stop_recorder();
                    ctrl.video_failed = true;
                    let fx = tray_model.on_event(TrayEvent::VideoStopped(reason));
                    apply_effects(tray, &fx);
                    if ctrl.no_tray || ctrl.settings.run_for.is_some() {
                        return;
                    }
                }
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
                println!(
                    "No frames from the screen. If the game runs in exclusive fullscreen, use borderless mode."
                );
            }
        }

        if ctrl.recorder.is_some() && ctrl.next_device_check.is_some_and(|at| now >= at) {
            ctrl.next_device_check = Some(now + DEVICE_CHECK_EVERY);
            if ctrl.device.changed() {
                println!("The audio output device changed. fn8 restarts the audio capture.");
                if let Some(rec) = &mut ctrl.recorder {
                    rec.restart_audio();
                    let fx = tray_model.on_event(TrayEvent::AudioUpdated {
                        audio_label: rec.audio_label().to_string(),
                    });
                    apply_effects(tray, &fx);
                }
            }
        }

        if let Some(rec) = &ctrl.recorder
            && ctrl.next_status.is_some_and(|at| now >= at)
        {
            ctrl.next_status = Some(now + STATUS_EVERY);
            println!(
                "{}",
                status_line(
                    &buffer_label(&ctrl.buffer_name, rec),
                    rec.ring().stats(),
                    &rec.stats(),
                    memory_use()
                )
            );
        }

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
/// the Win32 message loop immediately whenever an event arrives.
struct WakeBridge {
    stop_tx: Option<Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl WakeBridge {
    fn start(
        ctrl_rx: Receiver<()>,
        input_rx: Receiver<InputEvent>,
        game_rx: Receiver<GameEvent>,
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
                                let _ = event_tx.send(MainEvent::SaveKey(time));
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

fn play_error(sounds: &Option<Arc<Sounds>>, volume: u8) {
    if let Some(sounds) = sounds {
        sounds.play_error(volume);
    }
}

/// Watches the ID of the default audio output device.
struct AudioDevice {
    enumerator: Option<wasapi::DeviceEnumerator>,
    last: Option<String>,
}

impl AudioDevice {
    /// `watch` false gives a watcher that never reports a change (audio off or synthetic).
    fn new(watch: bool) -> AudioDevice {
        if !watch {
            return AudioDevice {
                enumerator: None,
                last: None,
            };
        }
        // The main thread joins the multithreaded COM apartment. An error means it is
        // already in one, which also works.
        let _ = wasapi::initialize_mta();
        let enumerator = wasapi::DeviceEnumerator::new()
            .map_err(|e| tracing::warn!("audio device check is off: {e}"))
            .ok();
        let mut device = AudioDevice {
            enumerator,
            last: None,
        };
        device.last = device.current();
        device
    }

    fn current(&self) -> Option<String> {
        let enumerator = self.enumerator.as_ref()?;
        enumerator
            .get_default_device(wasapi::Direction::Render)
            .and_then(|d| d.get_id())
            .ok()
    }

    /// True if the default output device is now another device than at the last call.
    fn changed(&mut self) -> bool {
        if self.enumerator.is_none() {
            return false;
        }
        let now = self.current();
        if now.is_none() || now == self.last {
            return false;
        }
        let changed = self.last.is_some();
        self.last = now;
        changed
    }
}

/// One save request sent to the background save thread.
struct SaveJob {
    ring: Arc<PacketRing>,
    press: Ticks,
    /// Clip folder and file name: the game name or `Desktop`.
    game_name: String,
}

/// What the save thread needs.
struct SaveWorker {
    library: Arc<Library>,
    target: SaveTarget,
    clipboard: bool,
    sounds: Option<Arc<Sounds>>,
    volume: u8,
}

impl SaveWorker {
    /// Saves one clip, then copies it to the clipboard and plays the sound. Returns the outcome
    /// for the tray and whether the save counts as a failure for the process exit code.
    fn save(&self, job: SaveJob) -> (SaveOutcome, bool) {
        let target = SaveTarget {
            game_name: job.game_name,
            ..self.target.clone()
        };
        let clip = match save_clip(&job.ring, &self.library, &target, job.press) {
            Ok(clip) => clip,
            Err(e) => {
                let reason = format!("{e:#}");
                println!("Save failed: {reason}");
                play_error(&self.sounds, self.volume);
                return (SaveOutcome::Failed { reason }, true);
            }
        };
        if clip.over_limit {
            println!("{}", clip.summary());
            println!("The clip is larger than the limit, so it is not on the clipboard.");
            play_error(&self.sounds, self.volume);
            return (
                SaveOutcome::Failed {
                    reason: "clip is larger than the limit".into(),
                },
                true,
            );
        }
        let mut line = clip.summary();
        if self.clipboard {
            match copy_file_to_clipboard(&clip.path) {
                Ok(()) => line.push_str(" | on the clipboard"),
                Err(e) => {
                    println!("{line}");
                    println!("Clipboard failed: {e}");
                    play_error(&self.sounds, self.volume);
                    return (
                        SaveOutcome::Failed {
                            reason: format!("clipboard failed: {e}"),
                        },
                        false,
                    );
                }
            }
        }
        println!("{line}");
        if let Some(sounds) = &self.sounds {
            sounds.play_saved(self.volume);
        }
        (SaveOutcome::Saved, false)
    }
}

/// The save thread ("fn8-save"). One save at a time: a request during a save is ignored.
struct Saver {
    jobs: Option<Sender<SaveJob>>,
    busy: Arc<AtomicBool>,
    failures: Arc<AtomicU64>,
    thread: Option<JoinHandle<()>>,
}

impl Saver {
    fn start(
        worker: SaveWorker,
        event_tx: Sender<MainEvent>,
        wake: Arc<WakeEvent>,
    ) -> anyhow::Result<Saver> {
        let (jobs, job_rx) = crossbeam_channel::bounded::<SaveJob>(1);
        let busy = Arc::new(AtomicBool::new(false));
        let failures = Arc::new(AtomicU64::new(0));
        let thread_busy = Arc::clone(&busy);
        let thread_failures = Arc::clone(&failures);
        let thread = std::thread::Builder::new()
            .name("fn8-save".into())
            .spawn(move || {
                for job in job_rx {
                    let (outcome, failed) = worker.save(job);
                    if failed {
                        thread_failures.fetch_add(1, Ordering::Relaxed);
                    }
                    thread_busy.store(false, Ordering::Release);
                    let _ = event_tx.send(MainEvent::SaveDone(outcome));
                    wake.signal();
                }
            })
            .context("cannot start the save thread")?;
        Ok(Saver {
            jobs: Some(jobs),
            busy,
            failures,
            thread: Some(thread),
        })
    }

    /// Starts a save of the clip that ends at `press` into the folder of `game_name`, unless a
    /// save runs.
    fn request(&self, ring: Arc<PacketRing>, press: Ticks, game_name: String) {
        if self.busy.swap(true, Ordering::AcqRel) {
            println!("A save is still running: this key press is ignored.");
            return;
        }
        if let Some(jobs) = &self.jobs
            && jobs
                .send(SaveJob {
                    ring,
                    press,
                    game_name,
                })
                .is_err()
        {
            self.busy.store(false, Ordering::Release);
        }
    }

    /// Waits for a running save (at most 15 s), stops the thread and returns the number of
    /// failed saves.
    fn finish(mut self) -> u64 {
        let deadline = Instant::now() + SAVE_DRAIN;
        if self.busy.load(Ordering::Acquire) {
            println!("Waiting for the running save.");
        }
        while self.busy.load(Ordering::Acquire) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        self.jobs = None;
        if !self.busy.load(Ordering::Acquire)
            && let Some(thread) = self.thread.take()
        {
            let _ = thread.join();
        }
        self.failures.load(Ordering::Relaxed)
    }
}
