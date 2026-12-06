//! The recorder core: video pipeline and audio capture into one packet ring.

use std::ffi::c_void;
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use anyhow::Context;
use fn8_audio::{
    AudioCapture, AudioError, AudioPlan, AudioTarget, SilenceFiller, SourceKind, TrackSink,
};
use fn8_capture::{CaptureTarget, GpuDevice, SyntheticMode, qpc_now};
use fn8_encode::{EncodeError, EncoderSettings, PipelineStats, VideoPipeline};
use fn8_media::{AacEncoder, AacSink, TrackRing};
use fn8_ring::PacketRing;
use fn8_types::Ticks;
use fn8_types::budget::{
    DEFAULT_AUDIO_BITRATE, NO_AV1_MARK, OutputFormat, OutputRule, pick_output, video_bitrate,
};
use fn8_types::config::{AudioConfig, AudioSource as ConfigAudioSource, EncodeProfile};
use fn8_types::media::{
    AudioChunk, AudioSink, AudioStreamInfo, Packet, PacketSink, StreamInfo, VideoCodec,
    VideoStreamInfo,
};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromWindow};
use windows::Win32::UI::WindowsAndMessaging::IsWindow;

use crate::source_tracks::{RingTracks, TRACK_RING_MARGIN};
use crate::synthetic_audio::{SyntheticAudio, SyntheticSources};

/// Source size of the synthetic test pattern.
pub const SYNTHETIC_SIZE: (u32, u32) = (1920, 1080);
/// Noise is drawn at this size and scaled up to the output by the video processor. The
/// encoder still cannot compress it, but the CPU noise buffer and its upload copies stay
/// small (2 MB instead of 8 MB each), so a memory test measures the recorder, not the source.
pub const SYNTHETIC_NOISE_DRAW_SIZE: (u32, u32) = (960, 540);

/// After a start, the video watchdog waits this long before it expects packets.
const STARTUP_GRACE: Duration = Duration::from_secs(3);
/// No video packet for this long means the video pipeline is stuck (`docs/PLAN.md` 5.10).
const STALL: Ticks = Ticks::from_secs(2);
/// A window capture without a new frame while the game had focus for this long switches to
/// the monitor of the game (`docs/PLAN.md` section 5.2: exclusive fullscreen can stop WGC).
/// A game with focus draws all the time, so a window that sends no new frame does not reach
/// the screen through DWM.
pub const WINDOW_NO_FRAMES: Duration = Duration::from_secs(3);

/// Where the video comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VideoInput {
    /// A monitor or a window through Windows.Graphics.Capture. A window capture that does not
    /// start, or that gives no new frame for [`WINDOW_NO_FRAMES`] of focus time, switches to
    /// the monitor of that window.
    Capture {
        /// The monitor or the window.
        target: CaptureTarget,
        /// Draw the mouse cursor.
        cursor: bool,
    },
    /// A synthetic source. Its size for the budget is [`SYNTHETIC_SIZE`]. Nothing from the
    /// screen.
    Synthetic(SyntheticMode),
}

/// Where the audio comes from.
#[derive(Clone, Debug, PartialEq)]
pub enum AudioInput {
    /// Live capture as the audio settings say (see [`start_audio_capture`]).
    Live {
        /// The audio settings: source, microphone, bitrate.
        config: AudioConfig,
        /// The game process for `source = game_only`. `None` records system audio.
        game_pid: Option<u32>,
    },
    /// A 440 Hz test tone as the game sound. Nothing from the audio devices.
    Synthetic,
    /// The game test tone and the chosen extra test sources (`synthetic_audio`), for tests of
    /// the separate tracks. Nothing from the audio devices.
    SyntheticSources(SyntheticSources),
}

impl AudioInput {
    /// The AAC bitrate in bits per second, or 0 if the clips get no audio track
    /// (`source = off`).
    fn bitrate(&self) -> u32 {
        match self {
            AudioInput::Live { config, .. } if config.source == ConfigAudioSource::Off => 0,
            AudioInput::Live { config, .. } => config.bitrate,
            AudioInput::Synthetic | AudioInput::SyntheticSources(_) => DEFAULT_AUDIO_BITRATE,
        }
    }
}

/// The one place that turns the audio settings into a live capture. `Ok(None)` for
/// `source = off`.
///
/// - `game_only` with a game process: process loopback of its process tree (falls back to
///   system audio inside `fn8-audio`). Without a game process: system audio.
/// - `system`: system audio.
/// - `discord_voice`: mixes the running Discord clients in (`fn8-audio` ignores it for system
///   audio, which already contains Discord).
/// - `microphone`: mixes the microphone in: `microphone_device` by its endpoint ID, or the
///   default input device. A chosen device that is missing records the default device
///   ([`Recorder::missing_microphone`]).
/// - Each source also goes on its own into `tracks` (the separate tracks of WP-A4).
pub fn start_audio_capture(
    audio: &AudioConfig,
    game_pid: Option<u32>,
    sink: Arc<dyn AudioSink>,
    tracks: Arc<dyn TrackSink>,
) -> Result<Option<AudioCapture>, AudioError> {
    let primary = match (audio.source, game_pid) {
        (ConfigAudioSource::Off, _) => return Ok(None),
        (ConfigAudioSource::GameOnly, Some(pid)) => AudioTarget::Process(pid),
        (ConfigAudioSource::GameOnly, None) | (ConfigAudioSource::System, _) => AudioTarget::System,
    };
    let plan = AudioPlan {
        primary,
        discord_voice: audio.discord_voice,
        microphone: audio.microphone,
        microphone_device: audio.microphone_device.clone(),
    };
    AudioCapture::start_plan_with_tracks(&plan, sink, tracks).map(Some)
}

/// What the recorder records.
#[derive(Clone, Debug, PartialEq)]
pub struct RecorderConfig {
    /// Video source.
    pub video: VideoInput,
    /// Audio source.
    pub audio: AudioInput,
    /// Clip length in seconds. The ring keeps this plus one GOP.
    pub seconds: u32,
    /// Size limit of a clip in bytes. It sets the video bitrate and the output format.
    pub limit_bytes: u64,
    /// Highest output frame rate.
    pub max_fps: u32,
    /// Encoding profile: the codec and the order of the output formats.
    pub profile: EncodeProfile,
    /// Allow [`Recorder::inject`] (tests only). It routes the video packets through a gate
    /// that a fault can close.
    pub fault_hooks: bool,
    /// Make the `av1_nvenc` open fail (tests only), so the H.264 fallback runs.
    pub fault_no_av1: bool,
}

/// The monitor that shows most of window `hwnd`, as a capture target.
pub fn monitor_of_window(hwnd: isize) -> CaptureTarget {
    // SAFETY: plain query; MONITOR_DEFAULTTONEAREST returns a monitor also for a stale handle.
    let monitor = unsafe { MonitorFromWindow(HWND(hwnd as *mut c_void), MONITOR_DEFAULTTONEAREST) };
    CaptureTarget::Monitor(monitor.0 as isize)
}

/// True while window `hwnd` exists.
fn window_exists(hwnd: isize) -> bool {
    // SAFETY: plain query; any handle value is allowed.
    unsafe { IsWindow(Some(HWND(hwnd as *mut c_void))) }.as_bool()
}

/// Why a window capture became a monitor capture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WindowFallback {
    /// The window capture did not start (the error text).
    StartFailed(String),
    /// The window gave no new frame while the game had focus for [`WINDOW_NO_FRAMES`].
    NoFrames,
}

impl WindowFallback {
    /// A short form for the tray tooltip.
    pub fn short(&self) -> &'static str {
        match self {
            WindowFallback::StartFailed(_) => "window capture failed",
            WindowFallback::NoFrames => "no window frames",
        }
    }
}

impl fmt::Display for WindowFallback {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WindowFallback::StartFailed(e) => write!(f, "the window capture did not start: {e}"),
            WindowFallback::NoFrames => write!(
                f,
                "the game window gave no new frame in {} s with focus (exclusive fullscreen?)",
                WINDOW_NO_FRAMES.as_secs()
            ),
        }
    }
}

/// Adds up the time that the game had focus since the last new frame of its window capture.
#[derive(Clone, Copy, Debug)]
pub struct NoFrameWatch {
    focused: Duration,
    last: Instant,
    frames: u64,
}

impl NoFrameWatch {
    /// Starts the count at `start` (the start of the window capture, no frames yet).
    pub fn new(start: Instant) -> NoFrameWatch {
        NoFrameWatch {
            focused: Duration::ZERO,
            last: start,
            frames: 0,
        }
    }

    /// `frames` is the count of captured frames so far. A new frame sets the focus time to
    /// zero. Else, if the game has focus now, adds the time since the last call. True when the
    /// focus time reached [`WINDOW_NO_FRAMES`].
    pub fn update(&mut self, now: Instant, focused: bool, frames: u64) -> bool {
        if frames != self.frames {
            self.frames = frames;
            self.focused = Duration::ZERO;
        } else if focused {
            self.focused += now.saturating_duration_since(self.last);
        }
        self.last = now;
        self.focused >= WINDOW_NO_FRAMES
    }
}

/// The result of [`Recorder::check_video`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Health {
    /// Video packets arrive, or a window capture waits for its first frame.
    Running,
    /// The window capture gave no frame (the reason): the video now comes from the monitor of
    /// the window. The ring was cleared. Audio runs on.
    SwitchedToMonitor(String),
    /// The captured window is gone. Video and audio are stopped.
    TargetClosed,
    /// The video stopped (the reason) and the recorder restarted video and audio: once per
    /// run for a stall, every time for a lost GPU device. The ring was cleared.
    Restarted(String),
    /// The video stopped again, or the restart failed. Video and audio are stopped.
    Failed(String),
    /// The GPU device was lost (driver update or reset) and no new device or video pipeline
    /// started yet. Video and audio are stopped. Start the recorder again later.
    DeviceLost(String),
}

/// A failure that [`Recorder::inject`] makes, for recovery tests without broken hardware.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// Video packets stop reaching the ring until the video starts again.
    VideoStall,
    /// Like `VideoStall`, and the next video check sees the GPU device as lost.
    GpuLost,
    /// The audio capture stops without an error, like a stream on a removed device.
    AudioSilent,
    /// The audio capture stops with a read error ([`Recorder::audio_failed`] is true).
    AudioFailed,
}

enum AudioSource {
    Live(AudioCapture),
    Synthetic(SyntheticAudio),
}

impl AudioSource {
    fn stop(self) {
        match self {
            AudioSource::Live(capture) => capture.stop(),
            AudioSource::Synthetic(tone) => tone.stop(),
        }
    }
}

/// The input of the audio track: fills the gap between two captures with silence, so the
/// audio stays in time with the video after an audio restart, and encodes AAC into the ring.
struct TrackInput {
    /// The gap filler and its reused output buffer.
    filler: Mutex<(SilenceFiller, Vec<AudioChunk>)>,
    aac: AacSink,
}

impl AudioSink for TrackInput {
    fn push(&self, chunk: AudioChunk) {
        let mut guard = self.filler.lock().unwrap_or_else(PoisonError::into_inner);
        let (filler, out) = &mut *guard;
        filler.push_chunk(chunk, out);
        for chunk in out.drain(..) {
            self.aac.push(chunk);
        }
    }
}

/// The audio track of the ring and the capture that feeds it. The capture can stop and
/// start again; the encoder stays.
struct AudioTrack {
    input: Arc<TrackInput>,
    source: Option<AudioSource>,
    /// [`Fault::AudioFailed`] stopped the source.
    failed: bool,
}

impl AudioTrack {
    /// Stops the source, then pushes the last AAC packets into the ring.
    fn stop(self) {
        if let Some(source) = self.source {
            source.stop();
        }
        if let Err(e) = self.input.aac.flush() {
            tracing::warn!("AAC flush failed: {e}");
        }
    }
}

/// Passes video packets to the ring while it is open (only with
/// [`RecorderConfig::fault_hooks`]).
struct VideoGate {
    ring: Arc<PacketRing>,
    open: AtomicBool,
}

impl PacketSink for VideoGate {
    fn push(&self, packet: Packet) {
        if self.open.load(Ordering::Relaxed) {
            self.ring.push(packet);
        }
    }
}

/// The running buffer: video pipeline and audio capture push packets into one ring.
pub struct Recorder {
    device: GpuDevice,
    config: RecorderConfig,
    settings: EncoderSettings,
    ring: Arc<PacketRing>,
    /// The packets of the separate tracks, next to `ring`.
    track_ring: Arc<TrackRing>,
    /// Where the video pipeline pushes its packets: the ring, or the gate in front of it.
    video_sink: Arc<dyn PacketSink>,
    gate: Option<Arc<VideoGate>>,
    video: Option<VideoPipeline>,
    video_info: VideoStreamInfo,
    source: (u32, u32),
    audio: Option<AudioTrack>,
    audio_info: Option<AudioStreamInfo>,
    audio_label: String,
    started: Instant,
    restarted: bool,
    /// [`Fault::GpuLost`] was injected and not yet seen by [`Recorder::check_video`].
    gpu_lost: bool,
    nvenc_open: Duration,
    fallback: Option<WindowFallback>,
    /// Why the profile wanted AV1 and the video runs H.264, or `None`.
    no_av1: Option<String>,
    no_frame: NoFrameWatch,
}

impl Recorder {
    /// Opens the GPU device and the encoder, and starts video and audio. Audio that fails
    /// to start is logged and the clips have no audio track.
    ///
    /// A window capture that does not start falls back to the monitor of the window
    /// ([`Recorder::fallback`] tells why).
    pub fn start(mut config: RecorderConfig) -> anyhow::Result<Recorder> {
        let device = GpuDevice::new_high_performance().context("no D3D11 GPU device")?;
        let audio_bitrate = config.audio.bitrate();
        let bitrate = video_bitrate(config.limit_bytes, config.seconds, audio_bitrate)
            .with_context(|| {
                format!(
                    "{} bytes for {} s leave no room for video",
                    config.limit_bytes, config.seconds
                )
            })?;
        let ring = Arc::new(PacketRing::new(Ticks::from_secs(i64::from(config.seconds))));
        let track_ring = Arc::new(TrackRing::new(
            Ticks::from_secs(i64::from(config.seconds)) + TRACK_RING_MARGIN,
        ));
        let gate = config.fault_hooks.then(|| {
            Arc::new(VideoGate {
                ring: Arc::clone(&ring),
                open: AtomicBool::new(true),
            })
        });
        let video_sink: Arc<dyn PacketSink> = match &gate {
            Some(gate) => gate.clone(),
            None => ring.clone(),
        };
        let mut fallback = None;
        let opened = match open_video(&device, &config, config.video, bitrate, true, &video_sink) {
            Ok(opened) => opened,
            Err(e) => match config.video {
                VideoInput::Capture {
                    target: CaptureTarget::Window(hwnd),
                    cursor,
                } => {
                    let reason = WindowFallback::StartFailed(format!("{e:#}"));
                    tracing::warn!("{reason}; fn8 captures the monitor of the window");
                    config.video = VideoInput::Capture {
                        target: monitor_of_window(hwnd),
                        cursor,
                    };
                    fallback = Some(reason);
                    open_video(&device, &config, config.video, bitrate, true, &video_sink)?
                }
                _ => return Err(e),
            },
        };
        let OpenedVideo {
            video,
            settings,
            source,
            no_av1,
        } = opened;
        let video_info = video.stream_info().clone();
        let nvenc_open = video.encoder_open_time();
        let now = Instant::now();
        let mut recorder = Recorder {
            device,
            config,
            settings,
            ring,
            track_ring,
            video_sink,
            gate,
            video: Some(video),
            video_info,
            source,
            audio: None,
            audio_info: None,
            audio_label: String::new(),
            started: now,
            restarted: false,
            gpu_lost: false,
            nvenc_open,
            fallback,
            no_av1,
            no_frame: NoFrameWatch::new(now),
        };
        recorder.start_audio();
        Ok(recorder)
    }

    /// The ring that holds the last seconds of packets.
    pub fn ring(&self) -> &Arc<PacketRing> {
        &self.ring
    }

    /// The packets of the separate tracks (game, Discord, microphone) for the same time as
    /// [`Recorder::ring`].
    pub fn tracks(&self) -> &Arc<TrackRing> {
        &self.track_ring
    }

    /// The settings that the recorder runs with. After a window fallback, `video` is the
    /// monitor of the window.
    pub fn config(&self) -> &RecorderConfig {
        &self.config
    }

    /// What the video records now: after a fallback, the monitor of the window.
    pub fn video_input(&self) -> VideoInput {
        self.config.video
    }

    /// Why a window capture became a monitor capture, or `None`.
    pub fn fallback(&self) -> Option<&WindowFallback> {
        self.fallback.as_ref()
    }

    /// The capture mode for the console and the tray: `window`, `monitor`,
    /// `monitor: <short fallback reason>` or `test pattern`.
    pub fn capture_label(&self) -> String {
        match (self.config.video, &self.fallback) {
            (VideoInput::Synthetic(_), _) => "test pattern".into(),
            (_, Some(fallback)) => format!("monitor: {}", fallback.short()),
            (
                VideoInput::Capture {
                    target: CaptureTarget::Window(_),
                    ..
                },
                None,
            ) => "window".into(),
            (_, None) => "monitor".into(),
        }
    }

    /// The source size in pixels at the start of the video (window, monitor or pattern).
    pub fn source_size(&self) -> (u32, u32) {
        self.source
    }

    /// The output size, frame rate and the quality flag.
    pub fn output(&self) -> OutputFormat {
        self.settings.output
    }

    /// The target video bitrate in bits per second.
    pub fn video_bitrate(&self) -> u32 {
        self.settings.bitrate
    }

    /// The encoder for the fn8 app, for example `h264_nvenc 1600x900 60 fps 4.94 Mbps`, or
    /// `h264_nvenc (no AV1) 1600x900 60 fps 4.94 Mbps` after the AV1 fallback.
    pub fn encoder_line(&self) -> String {
        let output = self.settings.output;
        let name = match self.settings.codec {
            VideoCodec::H264 => "h264_nvenc",
            VideoCodec::Av1 => "av1_nvenc",
        };
        let mark = if self.no_av1.is_some() {
            format!(" {NO_AV1_MARK}")
        } else {
            String::new()
        };
        format!(
            "{name}{mark} {}x{} {} fps {:.2} Mbps",
            output.width,
            output.height,
            output.fps,
            f64::from(self.settings.bitrate) / 1e6
        )
    }

    /// Why the profile wanted AV1 and the video runs H.264 (the GPU has no AV1 encoder), or
    /// `None`.
    pub fn no_av1(&self) -> Option<&str> {
        self.no_av1.as_deref()
    }

    /// How long the NVENC open took at the start.
    pub fn encoder_open_time(&self) -> Duration {
        self.nvenc_open
    }

    /// The GPU adapter name.
    pub fn adapter_name(&self) -> &str {
        self.device.adapter_name()
    }

    /// What the audio track holds, for the console: for example "game audio" or
    /// "system audio (game audio failed: ...)".
    pub fn audio_label(&self) -> &str {
        &self.audio_label
    }

    /// The video counters, or zeros while the video is stopped.
    pub fn stats(&self) -> PipelineStats {
        self.video
            .as_ref()
            .map(VideoPipeline::stats)
            .unwrap_or_default()
    }

    /// Checks that video packets still arrive. If the pipeline stopped or no video packet
    /// came for 2 s, stops the audio too (so the ring does not grow with audio only) and
    /// restarts both once per run (`docs/PLAN.md` section 5.10). If the GPU device was lost,
    /// makes a new device and restarts both; this does not count as the one restart.
    ///
    /// A window capture: a closed window gives [`Health::TargetClosed`]. When `game_focused`
    /// adds up to [`WINDOW_NO_FRAMES`] without a new frame, the video switches to the monitor
    /// of the window. Until the first frame, the stall check waits.
    pub fn check_video(&mut self, game_focused: bool) -> Health {
        let Some(video) = &self.video else {
            return Health::Failed("video is stopped".into());
        };
        let running = video.is_running();
        if let VideoInput::Capture {
            target: CaptureTarget::Window(hwnd),
            cursor,
        } = self.config.video
        {
            if !window_exists(hwnd) {
                self.stop_media();
                return Health::TargetClosed;
            }
            if running {
                let frames = video.stats().frames_captured;
                if self.no_frame.update(Instant::now(), game_focused, frames) {
                    return self.switch_to_monitor(hwnd, cursor, WindowFallback::NoFrames);
                }
                if frames == 0 {
                    return Health::Running;
                }
            }
        }
        let stalled = self.started.elapsed() > STARTUP_GRACE
            && !self.ring.wait_for(qpc_now() - STALL, Duration::ZERO);
        if running && !stalled {
            return Health::Running;
        }
        let stopped = self.video.take().map(VideoPipeline::stop);
        let reason = match stopped {
            Some(Err(e)) => format!("video stopped: {e}"),
            _ if !running => "video stopped".to_string(),
            _ => "no video packet for 2 s".to_string(),
        };
        if let Some(audio) = self.audio.take() {
            audio.stop();
        }
        if self.device_lost() {
            return self.recover_device(&reason);
        }
        if self.restarted {
            return Health::Failed(reason);
        }
        self.restarted = true;
        self.ring.clear();
        match self.start_video_again() {
            Ok(()) => {
                self.start_audio();
                Health::Restarted(reason)
            }
            Err(e) => Health::Failed(format!("{reason}; restart failed: {e:#}")),
        }
    }

    /// True if the GPU device was removed (driver update, driver reset, GPU hang) or a
    /// [`Fault::GpuLost`] waits.
    fn device_lost(&mut self) -> bool {
        // SAFETY: plain query on a live device. It returns an error once the device is removed.
        let removed = unsafe { self.device.device().GetDeviceRemovedReason() }.is_err();
        std::mem::take(&mut self.gpu_lost) || removed
    }

    /// Makes a new GPU device and starts video and audio on it (`docs/PLAN.md` section 5.10).
    fn recover_device(&mut self, why: &str) -> Health {
        let reason = format!("GPU device lost ({why})");
        self.ring.clear();
        match GpuDevice::new_high_performance() {
            Ok(device) => self.device = device,
            Err(e) => return Health::DeviceLost(format!("{reason}; no new GPU device: {e}")),
        }
        match self.start_video_again() {
            Ok(()) => {
                self.start_audio();
                Health::Restarted(reason)
            }
            Err(e) => Health::DeviceLost(format!("{reason}; restart failed: {e:#}")),
        }
    }

    /// Starts the video with the same settings into the ring.
    fn start_video_again(&mut self) -> anyhow::Result<()> {
        if let Some(gate) = &self.gate {
            gate.open.store(true, Ordering::Relaxed);
        }
        let video = start_video(
            &self.device,
            self.config.video,
            &self.settings,
            &self.video_sink,
        )?;
        self.video_info = video.stream_info().clone();
        self.video = Some(video);
        self.started = Instant::now();
        self.no_frame = NoFrameWatch::new(self.started);
        Ok(())
    }

    /// Stops the window capture and starts the video on the monitor of window `hwnd`, with
    /// the output size for that monitor. The audio runs on.
    fn switch_to_monitor(&mut self, hwnd: isize, cursor: bool, why: WindowFallback) -> Health {
        if let Some(video) = self.video.take()
            && let Err(e) = video.stop()
        {
            tracing::warn!("window capture stopped with an error: {e}");
        }
        let reason = why.to_string();
        self.config.video = VideoInput::Capture {
            target: monitor_of_window(hwnd),
            cursor,
        };
        self.ring.clear();
        match open_video(
            &self.device,
            &self.config,
            self.config.video,
            self.settings.bitrate,
            self.no_av1.is_none(),
            &self.video_sink,
        ) {
            Ok(OpenedVideo {
                video,
                settings,
                source,
                no_av1,
            }) => {
                if no_av1.is_some() {
                    self.no_av1 = no_av1;
                }
                self.settings = settings;
                self.source = source;
                self.video_info = video.stream_info().clone();
                self.video = Some(video);
                self.started = Instant::now();
                self.set_stream_info(self.audio_info.clone());
                self.fallback = Some(why);
                Health::SwitchedToMonitor(reason)
            }
            Err(e) => {
                self.stop_media();
                Health::Failed(format!("{reason}; the monitor capture failed: {e:#}"))
            }
        }
    }

    /// Stops video and audio without a restart.
    fn stop_media(&mut self) {
        if let Some(video) = self.video.take()
            && let Err(e) = video.stop()
        {
            tracing::warn!("video stopped with an error: {e}");
        }
        if let Some(audio) = self.audio.take() {
            audio.stop();
        }
    }

    /// Uses new live audio settings (sources, Discord voice, microphone) at the next audio
    /// start. Call [`Recorder::restart_audio`] to start the audio with them now. The bitrate
    /// stays: a new bitrate needs a new recorder.
    pub fn set_audio_config(&mut self, audio: &AudioConfig) {
        if let AudioInput::Live { config, .. } = &mut self.config.audio {
            let bitrate = config.bitrate;
            *config = audio.clone();
            config.bitrate = bitrate;
        }
    }

    /// True if the audio capture had a read error (for example its device was removed).
    /// [`Recorder::restart_audio`] starts a new capture.
    pub fn audio_failed(&self) -> bool {
        self.audio.as_ref().is_some_and(|track| {
            track.failed || matches!(&track.source, Some(AudioSource::Live(c)) if c.has_failed())
        })
    }

    /// The name of the chosen microphone when the running capture records the default
    /// microphone because the chosen one was missing at the audio start.
    pub fn missing_microphone(&self) -> Option<&str> {
        match self.audio.as_ref()?.source.as_ref()? {
            AudioSource::Live(capture) => capture.missing_microphone(),
            AudioSource::Synthetic(_) => None,
        }
    }

    /// Stops the audio capture and starts it again into the same encoder, for example after
    /// the default audio device changed. The video and the ring run on. The time between the
    /// two captures becomes silence in the clip, so audio and video stay in time.
    pub fn restart_audio(&mut self) {
        let tracks = self.track_sink();
        let Some(track) = self.audio.as_mut() else {
            return;
        };
        if let Some(source) = track.source.take() {
            source.stop();
        }
        track.failed = false;
        let sink: Arc<dyn AudioSink> = track.input.clone();
        match start_source(&self.config.audio, sink, tracks) {
            Ok(Some((source, label))) => {
                track.source = Some(source);
                self.audio_label = label;
            }
            Ok(None) => self.audio_label = "off".into(),
            Err(e) => {
                // The stream info keeps its audio track: the ring still holds audio packets.
                tracing::warn!("audio restart failed: {e:#}");
                self.audio_label = format!("off (audio restart failed: {e:#})");
            }
        }
    }

    /// Makes a failure for a recovery test. Fails if the recorder runs without
    /// [`RecorderConfig::fault_hooks`], or for an audio fault without an audio track.
    pub fn inject(&mut self, fault: Fault) -> anyhow::Result<()> {
        let gate = self
            .gate
            .as_ref()
            .context("the recorder runs without fault hooks")?;
        match fault {
            Fault::VideoStall => gate.open.store(false, Ordering::Relaxed),
            Fault::GpuLost => {
                gate.open.store(false, Ordering::Relaxed);
                self.gpu_lost = true;
            }
            Fault::AudioSilent | Fault::AudioFailed => {
                let track = self.audio.as_mut().context("the clips have no audio")?;
                if let Some(source) = track.source.take() {
                    source.stop();
                }
                track.failed = fault == Fault::AudioFailed;
            }
        }
        Ok(())
    }

    /// Stops video and audio and flushes both encoders into the ring.
    pub fn stop(mut self) -> anyhow::Result<PipelineStats> {
        if let Some(audio) = self.audio.take() {
            audio.stop();
        }
        match self.video.take() {
            Some(video) => Ok(video.stop()?),
            None => Ok(PipelineStats::default()),
        }
    }

    fn set_stream_info(&mut self, audio: Option<AudioStreamInfo>) {
        self.audio_info = audio.clone();
        self.ring.set_stream_info(StreamInfo {
            video: self.video_info.clone(),
            audio,
        });
    }

    fn start_audio(&mut self) {
        match self.try_start_audio() {
            Ok(Some((track, info, label))) => {
                self.set_stream_info(Some(info));
                self.audio = Some(track);
                self.audio_label = label;
            }
            Ok(None) => {
                self.set_stream_info(None);
                self.audio_label = "off".into();
            }
            Err(e) => {
                tracing::warn!("audio does not start: {e:#}");
                self.set_stream_info(None);
                self.audio_label = format!("off (audio failed: {e:#})");
            }
        }
    }

    fn try_start_audio(&self) -> anyhow::Result<Option<(AudioTrack, AudioStreamInfo, String)>> {
        let bitrate = self.config.audio.bitrate();
        if bitrate == 0 {
            return Ok(None);
        }
        let encoder = AacEncoder::new(fn8_audio::SAMPLE_RATE, fn8_audio::CHANNELS, bitrate)?;
        let info = encoder.info();
        let ring: Arc<dyn PacketSink> = self.ring.clone();
        let input = Arc::new(TrackInput {
            filler: Mutex::new((
                SilenceFiller::new(fn8_audio::SAMPLE_RATE, fn8_audio::CHANNELS),
                Vec::new(),
            )),
            aac: AacSink::new(encoder, ring),
        });
        let sink: Arc<dyn AudioSink> = input.clone();
        // A new start (the recorder start or a restart after the ring was cleared) starts the
        // separate tracks again.
        self.track_ring.clear();
        let Some((source, label)) = start_source(&self.config.audio, sink, self.track_sink())?
        else {
            return Ok(None);
        };
        let track = AudioTrack {
            input,
            source: Some(source),
            failed: false,
        };
        Ok(Some((track, info, label)))
    }

    /// The sink of the separate tracks: each source into the track ring.
    fn track_sink(&self) -> Arc<dyn TrackSink> {
        Arc::new(RingTracks::new(Arc::clone(&self.track_ring)))
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        if let Some(audio) = self.audio.take() {
            audio.stop();
        }
    }
}

/// Starts the capture (or the test tones) that `input` names: the mix into `sink`, each
/// source on its own into `tracks`. `Ok(None)` for `source = off`.
fn start_source(
    input: &AudioInput,
    sink: Arc<dyn AudioSink>,
    tracks: Arc<dyn TrackSink>,
) -> anyhow::Result<Option<(AudioSource, String)>> {
    Ok(match input {
        AudioInput::Live { config, game_pid } => {
            start_audio_capture(config, *game_pid, sink, tracks)?.map(|capture| {
                let label = live_label(&capture, config);
                (AudioSource::Live(capture), label)
            })
        }
        AudioInput::Synthetic => Some((
            AudioSource::Synthetic(SyntheticAudio::start(
                SyntheticSources::default(),
                sink,
                Some(tracks),
            )?),
            "test tone".to_string(),
        )),
        AudioInput::SyntheticSources(sources) => {
            let tone = SyntheticAudio::start(*sources, sink, Some(tracks))?;
            let names: Vec<&str> = tone.tracks().iter().map(|t| t.title()).collect();
            let label = format!("test tones ({})", names.join(", "));
            Some((AudioSource::Synthetic(tone), label))
        }
    })
}

fn live_label(capture: &AudioCapture, config: &AudioConfig) -> String {
    let mut parts = vec![match (capture.active_target(), capture.fallback_reason()) {
        (AudioTarget::Process(_), _) => "game audio".to_string(),
        (AudioTarget::System, Some(reason)) => {
            format!("system audio (game audio failed: {reason})")
        }
        (AudioTarget::System, None) => "system audio".to_string(),
    }];
    if config.discord_voice && matches!(capture.active_target(), AudioTarget::Process(_)) {
        let attached: Vec<String> = capture
            .sources()
            .into_iter()
            .filter(|s| s.kind == SourceKind::Discord && s.attached)
            .map(|s| s.name.unwrap_or_else(|| "Discord".into()))
            .collect();
        parts.push(if attached.is_empty() {
            "Discord voice (waiting for Discord)".to_string()
        } else {
            format!("Discord voice ({})", attached.join(", "))
        });
    }
    parts.push(match (config.microphone, capture.missing_microphone()) {
        (false, _) => "microphone off".into(),
        (true, Some(name)) => format!("default microphone ({name} is missing)"),
        (true, None) => "microphone".into(),
    });
    parts.join(" + ")
}

/// A started video pipeline with its encoder settings and source size.
struct OpenedVideo {
    video: VideoPipeline,
    settings: EncoderSettings,
    source: (u32, u32),
    /// Why the profile wanted AV1 and the video runs H.264, or `None`.
    no_av1: Option<String>,
}

/// Reads the source size of `input`, picks the output format for `bitrate` and starts the
/// video with the profile and frame rate limit of `config`.
///
/// With `av1` and an AV1 profile, an encoder that does not open (no AV1 encoder in the GPU,
/// or [`RecorderConfig::fault_no_av1`]) gives one warning and a start with H.264, the order
/// of the profile and the H.264 quality floor. A capture failure is returned as it is.
fn open_video(
    device: &GpuDevice,
    config: &RecorderConfig,
    input: VideoInput,
    bitrate: u32,
    av1: bool,
    sink: &Arc<dyn PacketSink>,
) -> anyhow::Result<OpenedVideo> {
    let source = match input {
        VideoInput::Capture { target, .. } => target
            .source_size()
            .with_context(|| format!("cannot read the size of {target:?}"))?,
        VideoInput::Synthetic(_) => SYNTHETIC_SIZE,
    };
    anyhow::ensure!(
        source.0 > 0 && source.1 > 0,
        "the capture target has no size ({}x{})",
        source.0,
        source.1
    );
    let settings_for = |av1: bool| {
        let encoding = config.profile.encoding(av1);
        let output = pick_output(
            source.0,
            source.1,
            bitrate,
            OutputRule::auto(config.max_fps),
            encoding,
        );
        EncoderSettings {
            codec: encoding.codec,
            ..EncoderSettings::new(output, bitrate)
        }
    };
    let wanted = settings_for(av1);
    let mut no_av1 = None;
    if wanted.codec == VideoCodec::Av1 {
        let started = if config.fault_no_av1 {
            Err(anyhow::anyhow!("av1_nvenc does not open (test hook)"))
        } else {
            start_video(device, input, &wanted, sink)
        };
        match started {
            Ok(video) => {
                return Ok(OpenedVideo {
                    video,
                    settings: wanted,
                    source,
                    no_av1: None,
                });
            }
            Err(e) if config.fault_no_av1 || encoder_failed(&e) => {
                tracing::warn!("no AV1 encoder ({e:#}); fn8 records H.264");
                no_av1 = Some(format!("{e:#}"));
            }
            Err(e) => return Err(e),
        }
    }
    let settings = settings_for(false);
    let video = start_video(device, input, &settings, sink)?;
    Ok(OpenedVideo {
        video,
        settings,
        source,
        no_av1,
    })
}

/// True if `error` comes from the encoder open, not from the capture.
fn encoder_failed(error: &anyhow::Error) -> bool {
    matches!(
        error.downcast_ref::<EncodeError>(),
        Some(
            EncodeError::Ffmpeg { .. }
                | EncodeError::EncoderNotFound(_)
                | EncodeError::OptionsNotAccepted(_)
        )
    )
}

fn start_video(
    device: &GpuDevice,
    input: VideoInput,
    settings: &EncoderSettings,
    sink: &Arc<dyn PacketSink>,
) -> anyhow::Result<VideoPipeline> {
    let sink = Arc::clone(sink);
    let pipeline = match input {
        VideoInput::Capture { target, cursor } => {
            VideoPipeline::start(device, target, cursor, settings, sink)
        }
        VideoInput::Synthetic(mode) => {
            let (width, height) = match mode {
                SyntheticMode::Pattern => SYNTHETIC_SIZE,
                SyntheticMode::Noise => SYNTHETIC_NOISE_DRAW_SIZE,
            };
            VideoPipeline::start_synthetic(device, width, height, mode, settings, sink)
        }
    };
    pipeline.context("the video pipeline does not start (capture or NVENC)")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_frame_watch_counts_only_focus_time_without_new_frames() {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let mut watch = NoFrameWatch::new(t0);
        // 2.5 s with focus, then 10 s without focus: not yet.
        assert!(!watch.update(at(2_500), true, 0));
        assert!(!watch.update(at(12_500), false, 0));
        // 0.5 s more focus reaches 3 s.
        assert!(watch.update(at(13_000), true, 0));
    }

    #[test]
    fn no_frame_watch_restarts_on_a_new_frame() {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let mut watch = NoFrameWatch::new(t0);
        assert!(!watch.update(at(2_900), true, 0));
        // A frame came: the count starts again.
        assert!(!watch.update(at(3_000), true, 1));
        assert!(!watch.update(at(5_900), true, 1));
        assert!(watch.update(at(6_000), true, 1));
        // Frames every check never reach the limit.
        let mut busy = NoFrameWatch::new(t0);
        for i in 1..100u64 {
            assert!(!busy.update(at(i * 500), true, i));
        }
    }
}
