//! The recorder core: video pipeline and audio capture into one packet ring.

use std::ffi::c_void;
use std::fmt;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Context;
use fn8_audio::{AudioCapture, AudioError, AudioPlan, AudioTarget, SourceKind};
use fn8_capture::{CaptureTarget, GpuDevice, SyntheticMode, qpc_now};
use fn8_encode::{EncoderSettings, PipelineStats, VideoPipeline};
use fn8_media::{AacEncoder, AacSink};
use fn8_ring::PacketRing;
use fn8_types::Ticks;
use fn8_types::budget::{DEFAULT_AUDIO_BITRATE, OutputFormat, pick_output, video_bitrate};
use fn8_types::config::{AudioConfig, AudioSource as ConfigAudioSource};
use fn8_types::media::{AudioSink, AudioStreamInfo, PacketSink, StreamInfo, VideoStreamInfo};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromWindow};
use windows::Win32::UI::WindowsAndMessaging::IsWindow;

use crate::synthetic_audio::SyntheticAudio;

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
    /// A 440 Hz test tone. Nothing from the audio devices.
    Synthetic,
}

impl AudioInput {
    /// The AAC bitrate in bits per second, or 0 if the clips get no audio track
    /// (`source = off`).
    fn bitrate(&self) -> u32 {
        match self {
            AudioInput::Live { config, .. } if config.source == ConfigAudioSource::Off => 0,
            AudioInput::Live { config, .. } => config.bitrate,
            AudioInput::Synthetic => DEFAULT_AUDIO_BITRATE,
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
/// - `microphone`: mixes the default microphone in.
pub fn start_audio_capture(
    audio: &AudioConfig,
    game_pid: Option<u32>,
    sink: Arc<dyn AudioSink>,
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
    };
    AudioCapture::start_plan(&plan, sink).map(Some)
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
    /// The video stopped (the reason) and the recorder restarted video and audio once.
    /// The ring was cleared.
    Restarted(String),
    /// The video stopped again, or the restart failed. Video and audio are stopped.
    Failed(String),
}

enum AudioSource {
    Live(AudioCapture),
    Synthetic(SyntheticAudio),
}

struct AudioRun {
    source: AudioSource,
    sink: Arc<AacSink>,
}

impl AudioRun {
    /// Stops the source, then pushes the last AAC packets into the ring.
    fn stop(self) {
        match self.source {
            AudioSource::Live(capture) => capture.stop(),
            AudioSource::Synthetic(tone) => tone.stop(),
        }
        if let Err(e) = self.sink.flush() {
            tracing::warn!("AAC flush failed: {e}");
        }
    }
}

/// The running buffer: video pipeline and audio capture push packets into one ring.
pub struct Recorder {
    device: GpuDevice,
    config: RecorderConfig,
    settings: EncoderSettings,
    ring: Arc<PacketRing>,
    video: Option<VideoPipeline>,
    video_info: VideoStreamInfo,
    source: (u32, u32),
    audio: Option<AudioRun>,
    audio_info: Option<AudioStreamInfo>,
    audio_label: String,
    started: Instant,
    restarted: bool,
    nvenc_open: Duration,
    fallback: Option<WindowFallback>,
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
        let mut fallback = None;
        let opened = match open_video(&device, config.video, bitrate, config.max_fps, &ring) {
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
                    open_video(&device, config.video, bitrate, config.max_fps, &ring)?
                }
                _ => return Err(e),
            },
        };
        let OpenedVideo {
            video,
            settings,
            source,
        } = opened;
        let video_info = video.stream_info().clone();
        let nvenc_open = video.encoder_open_time();
        let now = Instant::now();
        let mut recorder = Recorder {
            device,
            config,
            settings,
            ring,
            video: Some(video),
            video_info,
            source,
            audio: None,
            audio_info: None,
            audio_label: String::new(),
            started: now,
            restarted: false,
            nvenc_open,
            fallback,
            no_frame: NoFrameWatch::new(now),
        };
        recorder.start_audio();
        Ok(recorder)
    }

    /// The ring that holds the last seconds of packets.
    pub fn ring(&self) -> &Arc<PacketRing> {
        &self.ring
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
    /// restarts both once per run (`docs/PLAN.md` section 5.10).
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
        if self.restarted {
            return Health::Failed(reason);
        }
        self.restarted = true;
        self.ring.clear();
        match start_video(&self.device, self.config.video, &self.settings, &self.ring) {
            Ok(video) => {
                self.video_info = video.stream_info().clone();
                self.video = Some(video);
                self.started = Instant::now();
                self.no_frame = NoFrameWatch::new(self.started);
                self.start_audio();
                Health::Restarted(reason)
            }
            Err(e) => Health::Failed(format!("{reason}; restart failed: {e:#}")),
        }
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
            self.config.video,
            self.settings.bitrate,
            self.config.max_fps,
            &self.ring,
        ) {
            Ok(OpenedVideo {
                video,
                settings,
                source,
            }) => {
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

    /// Stops the live audio capture and starts it again with the same encoder, for example
    /// after the default output device changed. Synthetic audio is not restarted.
    pub fn restart_audio(&mut self) {
        let Some(run) = self.audio.take() else {
            return;
        };
        let sink = run.sink;
        match run.source {
            AudioSource::Live(capture) => capture.stop(),
            AudioSource::Synthetic(tone) => {
                self.audio = Some(AudioRun {
                    source: AudioSource::Synthetic(tone),
                    sink,
                });
                return;
            }
        }
        let AudioInput::Live { config, game_pid } = &self.config.audio else {
            return;
        };
        let audio_sink: Arc<dyn AudioSink> = sink.clone();
        match start_audio_capture(config, *game_pid, audio_sink) {
            Ok(Some(capture)) => {
                self.audio_label = live_label(&capture, config);
                self.audio = Some(AudioRun {
                    source: AudioSource::Live(capture),
                    sink,
                });
            }
            Ok(None) => self.audio_label = "off".into(),
            Err(e) => {
                // The stream info keeps its audio track: the ring still holds audio packets.
                tracing::warn!("audio restart failed: {e}");
                self.audio_label = format!("off (audio restart failed: {e})");
                if let Err(e) = sink.flush() {
                    tracing::warn!("AAC flush failed: {e}");
                }
            }
        }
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
            Ok(Some((run, info, label))) => {
                self.set_stream_info(Some(info));
                self.audio = Some(run);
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

    fn try_start_audio(&self) -> anyhow::Result<Option<(AudioRun, AudioStreamInfo, String)>> {
        let bitrate = self.config.audio.bitrate();
        if bitrate == 0 {
            return Ok(None);
        }
        let encoder = AacEncoder::new(fn8_audio::SAMPLE_RATE, fn8_audio::CHANNELS, bitrate)?;
        let info = encoder.info();
        let ring: Arc<dyn PacketSink> = self.ring.clone();
        let sink = Arc::new(AacSink::new(encoder, ring));
        let audio_sink: Arc<dyn AudioSink> = sink.clone();
        let (source, label) = match &self.config.audio {
            AudioInput::Live { config, game_pid } => {
                let Some(capture) = start_audio_capture(config, *game_pid, audio_sink)? else {
                    return Ok(None);
                };
                let label = live_label(&capture, config);
                (AudioSource::Live(capture), label)
            }
            AudioInput::Synthetic => (
                AudioSource::Synthetic(SyntheticAudio::start(audio_sink)?),
                "test tone".to_string(),
            ),
        };
        Ok(Some((AudioRun { source, sink }, info, label)))
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        if let Some(audio) = self.audio.take() {
            audio.stop();
        }
    }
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
    parts.push(if config.microphone {
        "microphone".into()
    } else {
        "microphone off".into()
    });
    parts.join(" + ")
}

/// A started video pipeline with its encoder settings and source size.
struct OpenedVideo {
    video: VideoPipeline,
    settings: EncoderSettings,
    source: (u32, u32),
}

/// Reads the source size, picks the output format for `bitrate` and starts the video.
fn open_video(
    device: &GpuDevice,
    input: VideoInput,
    bitrate: u32,
    max_fps: u32,
    ring: &Arc<PacketRing>,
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
    let output = pick_output(source.0, source.1, bitrate, max_fps);
    let settings = EncoderSettings::new(output, bitrate);
    let video = start_video(device, input, &settings, ring)?;
    Ok(OpenedVideo {
        video,
        settings,
        source,
    })
}

fn start_video(
    device: &GpuDevice,
    input: VideoInput,
    settings: &EncoderSettings,
    ring: &Arc<PacketRing>,
) -> anyhow::Result<VideoPipeline> {
    let sink: Arc<dyn PacketSink> = ring.clone();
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
