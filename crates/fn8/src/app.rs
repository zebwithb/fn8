//! The console program: settings, the buffer, the save key, the save thread and the status.

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::Context;
use crossbeam_channel::{Receiver, Sender, select};
use fn8_capture::{SyntheticMode, qpc_now};
use fn8_encode::PipelineStats;
use fn8_input::HotkeyListener;
use fn8_library::Library;
use fn8_ring::{PacketRing, RingStats};
use fn8_shell::{Sounds, copy_file_to_clipboard};
use fn8_types::Ticks;
use fn8_types::events::InputEvent;

use crate::cli::{Args, USAGE};
use crate::recorder::{AudioInput, Health, Recorder, RecorderConfig, VideoInput};
use crate::save::{SaveTarget, save_clip};
use crate::settings::{RunSettings, config_path, load_config, resolve};
use crate::win::{
    MemoryUse, ProcessWatch, find_process, memory_use, route_ctrl_c, trim_working_set,
};

static SAVED_WAV: &[u8] = include_bytes!("../../../assets/sounds/saved.wav");
static ERROR_WAV: &[u8] = include_bytes!("../../../assets/sounds/error.wav");

/// Console status interval.
const STATUS_EVERY: Duration = Duration::from_secs(10);
/// Interval of the default audio device check.
const DEVICE_CHECK_EVERY: Duration = Duration::from_secs(2);
/// Without one captured frame after this time, fn8 prints the borderless hint.
const NO_FRAMES_HINT_AFTER: Duration = Duration::from_secs(5);
/// The longest wait for a running save when fn8 stops.
const SAVE_DRAIN: Duration = Duration::from_secs(15);
/// The main loop wakes at least this often.
const LOOP_WAKE: Duration = Duration::from_millis(250);

/// The one-line console status: buffer seconds, ring MB, video counters and working set.
pub fn status_line(ring: RingStats, video: &PipelineStats, memory: MemoryUse) -> String {
    format!(
        "Buffer {:.1} s | ring {:.1} MB | captured {} | encoded {} | repeated {} | held {} | ticks missed {} | RAM {:.0} MB",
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

/// Runs `fn8.exe` with the parsed flags until Ctrl+C or `--run-for`. Exit code 1 if a save
/// failed or the video stopped for good.
pub fn run(args: Args) -> anyhow::Result<ExitCode> {
    if args.help {
        println!("{USAGE}");
        return Ok(ExitCode::SUCCESS);
    }
    crate::ffmpeg_log::route_to_tracing();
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
    if settings.audio.discord_voice && !settings.synthetic {
        println!("Discord voice is not in this build. The next build adds it.");
    }
    let game_pid = match wait_for_game(&settings, &ctrl_rx) {
        GameWait::NoGame => None,
        GameWait::Found(pid) => Some(pid),
        GameWait::Stopped => {
            println!("Stopped.");
            return Ok(ExitCode::SUCCESS);
        }
    };
    let game_watch = game_pid.and_then(ProcessWatch::open);
    let audio = if settings.synthetic {
        AudioInput::Synthetic
    } else {
        AudioInput::Live {
            config: settings.audio.clone(),
            game_pid,
        }
    };

    let library = Arc::new(
        Library::open(&settings.library_db, &settings.out_dir).with_context(|| {
            format!(
                "cannot open the library index {}",
                settings.library_db.display()
            )
        })?,
    );
    let mut recorder = Recorder::start(RecorderConfig {
        video: if settings.synthetic {
            VideoInput::Synthetic(SyntheticMode::Pattern)
        } else {
            VideoInput::Screen {
                cursor: settings.cursor,
            }
        },
        audio,
        seconds: settings.seconds,
        limit_bytes: settings.limit_bytes,
        max_fps: settings.max_fps,
    })?;
    print_start(&settings, &recorder);

    let sounds = settings
        .sound
        .then(|| Arc::new(Sounds::new(SAVED_WAV, ERROR_WAV)));
    let (input_tx, input_rx) = crossbeam_channel::unbounded();
    let hotkey = HotkeyListener::start(settings.save_vk, input_tx)
        .context("the save key listener does not start")?;
    let saver = Saver::start(SaveWorker {
        ring: Arc::clone(recorder.ring()),
        library,
        target: SaveTarget {
            out_dir: settings.out_dir.clone(),
            game_name: settings.game_name.clone(),
            seconds: settings.seconds,
            limit_bytes: settings.limit_bytes,
        },
        clipboard: settings.clipboard,
        sounds: sounds.clone(),
        volume: settings.volume,
    })?;
    // The setup touched many pages that the buffer does not use again.
    trim_working_set();

    let outcome = main_loop(
        &settings,
        &mut recorder,
        &saver,
        &sounds,
        &input_rx,
        &ctrl_rx,
        game_watch,
    );

    let memory = memory_use();
    hotkey.stop();
    let failed_saves = saver.finish();
    let stats = recorder.stop()?;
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
    Ok(if outcome == LoopEnd::VideoFailed || failed_saves > 0 {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

/// The result of [`wait_for_game`].
enum GameWait {
    /// No `--game`, or a `--synthetic` run.
    NoGame,
    /// The game process runs.
    Found(u32),
    /// Ctrl+C came during the wait.
    Stopped,
}

/// With `--game`, waits until the game process runs.
fn wait_for_game(settings: &RunSettings, ctrl_rx: &Receiver<()>) -> GameWait {
    let Some(exe) = settings.game_exe.as_deref().filter(|_| !settings.synthetic) else {
        return GameWait::NoGame;
    };
    let mut told = false;
    loop {
        if let Some(pid) = find_process(exe) {
            println!("Found {exe} (process {pid}).");
            return GameWait::Found(pid);
        }
        if !told {
            println!("Waiting for {exe}. Start the game now.");
            told = true;
        }
        if ctrl_rx.recv_timeout(Duration::from_secs(1)).is_ok() {
            return GameWait::Stopped;
        }
    }
}

fn print_start(settings: &RunSettings, recorder: &Recorder) {
    let output = recorder.output();
    println!(
        "Buffer on: {}x{} at {} fps, video {:.2} Mbps, clip {} s, limit {} MB, audio: {}.",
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

/// `F8` for 0x77, else the key code.
fn key_name(vk: u16) -> String {
    match vk {
        0x70..=0x87 => format!("F{}", vk - 0x6F),
        _ => format!("the key with code 0x{vk:02X}"),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LoopEnd {
    Stopped,
    VideoFailed,
}

fn main_loop(
    settings: &RunSettings,
    recorder: &mut Recorder,
    saver: &Saver,
    sounds: &Option<Arc<Sounds>>,
    input_rx: &Receiver<InputEvent>,
    ctrl_rx: &Receiver<()>,
    mut game_watch: Option<ProcessWatch>,
) -> LoopEnd {
    let started = Instant::now();
    let save_at = settings.save_after.map(|d| started + d);
    let mut auto_saved = false;
    let stop_at = settings.run_for.map(|d| started + d);
    let mut next_status = started + STATUS_EVERY;
    let mut next_device_check = started + DEVICE_CHECK_EVERY;
    let mut device = AudioDevice::new(
        !settings.synthetic && settings.audio.source != fn8_types::config::AudioSource::Off,
    );
    let mut hinted = settings.synthetic;
    loop {
        select! {
            recv(ctrl_rx) -> _ => return LoopEnd::Stopped,
            recv(input_rx) -> event => {
                if let Ok(InputEvent::SaveKey { time }) = event {
                    saver.request(time);
                }
            }
            default(LOOP_WAKE) => {}
        }
        let now = Instant::now();
        if save_at.is_some_and(|at| now >= at) && !auto_saved {
            auto_saved = true;
            println!("--save-after: saving now.");
            saver.request(qpc_now());
        }
        if stop_at.is_some_and(|at| now >= at) {
            println!("--run-for: time is up.");
            return LoopEnd::Stopped;
        }
        match recorder.check_video() {
            Health::Running => {}
            Health::Restarted(reason) => {
                println!(
                    "Video stopped ({reason}). fn8 restarted the buffer. Older clips are lost."
                );
                play_error(sounds, settings.volume);
            }
            Health::Failed(reason) => {
                println!(
                    "Video stopped again ({reason}). fn8 stops. Paste this line to the developer."
                );
                play_error(sounds, settings.volume);
                return LoopEnd::VideoFailed;
            }
        }
        if !hinted && now - started >= NO_FRAMES_HINT_AFTER && recorder.stats().frames_captured == 0
        {
            hinted = true;
            println!(
                "No frames from the screen. If the game runs in exclusive fullscreen, use borderless mode."
            );
        }
        if let Some(watch) = &game_watch
            && watch.has_exited()
        {
            game_watch = None;
            println!(
                "{} ended. The buffer keeps running. Press Ctrl+C to stop fn8.",
                settings.game_exe.as_deref().unwrap_or_default()
            );
        }
        if now >= next_device_check {
            next_device_check = now + DEVICE_CHECK_EVERY;
            if device.changed() {
                println!("The audio output device changed. fn8 restarts the audio capture.");
                recorder.restart_audio();
            }
        }
        if now >= next_status {
            next_status = now + STATUS_EVERY;
            println!(
                "{}",
                status_line(recorder.ring().stats(), &recorder.stats(), memory_use())
            );
        }
    }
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

/// What the save thread needs.
struct SaveWorker {
    ring: Arc<PacketRing>,
    library: Arc<Library>,
    target: SaveTarget,
    clipboard: bool,
    sounds: Option<Arc<Sounds>>,
    volume: u8,
}

impl SaveWorker {
    /// Saves one clip, then copies it to the clipboard and plays the sound. Returns false
    /// if the save failed or the clip is over the limit.
    fn save(&self, press: Ticks) -> bool {
        let clip = match save_clip(&self.ring, &self.library, &self.target, press) {
            Ok(clip) => clip,
            Err(e) => {
                println!("Save failed: {e:#}");
                play_error(&self.sounds, self.volume);
                return false;
            }
        };
        if clip.over_limit {
            println!("{}", clip.summary());
            println!("The clip is larger than the limit, so it is not on the clipboard.");
            play_error(&self.sounds, self.volume);
            return false;
        }
        let mut line = clip.summary();
        if self.clipboard {
            match copy_file_to_clipboard(&clip.path) {
                Ok(()) => line.push_str(" | on the clipboard"),
                Err(e) => {
                    println!("{line}");
                    println!("Clipboard failed: {e}");
                    play_error(&self.sounds, self.volume);
                    return true;
                }
            }
        }
        println!("{line}");
        if let Some(sounds) = &self.sounds {
            sounds.play_saved(self.volume);
        }
        true
    }
}

/// The save thread ("fn8-save"). One save at a time: a request during a save is ignored.
struct Saver {
    jobs: Option<Sender<Ticks>>,
    busy: Arc<AtomicBool>,
    failures: Arc<AtomicU64>,
    thread: Option<JoinHandle<()>>,
}

impl Saver {
    fn start(worker: SaveWorker) -> anyhow::Result<Saver> {
        let (jobs, job_rx) = crossbeam_channel::bounded::<Ticks>(1);
        let busy = Arc::new(AtomicBool::new(false));
        let failures = Arc::new(AtomicU64::new(0));
        let thread_busy = Arc::clone(&busy);
        let thread_failures = Arc::clone(&failures);
        let thread = std::thread::Builder::new()
            .name("fn8-save".into())
            .spawn(move || {
                for press in job_rx {
                    if !worker.save(press) {
                        thread_failures.fetch_add(1, Ordering::Relaxed);
                    }
                    thread_busy.store(false, Ordering::Release);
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

    /// Starts a save of the clip that ends at `press`, unless a save runs.
    fn request(&self, press: Ticks) {
        if self.busy.swap(true, Ordering::AcqRel) {
            println!("A save is still running: this key press is ignored.");
            return;
        }
        if let Some(jobs) = &self.jobs
            && jobs.send(press).is_err()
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
