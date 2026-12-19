//! The recorder core: video pipeline and audio capture into one packet ring.

use std::ffi::c_void;
use std::fmt;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use anyhow::Context;
use fn8_audio::{
    AudioCapture, AudioError, AudioPlan, AudioTarget, SilenceFiller, SourceKind, TalkSwitch,
    TrackSink,
};
pub use fn8_capture::monitor_of_window;
use fn8_capture::{CaptureTarget, GpuDevice, SyntheticMode, game_window, qpc_now};
use fn8_encode::{
    EncodeError, EncoderFamily, EncoderSettings, PipelineStats, RateControl, RegionTap,
    VideoPipeline,
};
use fn8_media::{AacEncoder, AacSink, TrackRing};
use fn8_ring::PacketRing;
use fn8_types::Ticks;
use fn8_types::budget::{
    MAX_BITS_PER_PIXEL, NO_AV1_MARK, OutputFormat, capped_bitrate, pick_output, video_bitrate,
};
use fn8_types::config::{
    AudioConfig, AudioSource as ConfigAudioSource, ClipEncode, EncodeProfile, SizeRule,
};
use fn8_types::media::{
    AudioChunk, AudioSink, AudioStreamInfo, Packet, PacketSink, StreamInfo, VideoCodec,
    VideoStreamInfo,
};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::IsWindow;

use crate::source_tracks::{RingTracks, TRACK_RING_MARGIN};
use crate::synthetic_audio::{SyntheticAudio, SyntheticSources};

/// Source size of the synthetic test pattern of `fn8.exe --synthetic`.
pub const SYNTHETIC_SIZE: (u32, u32) = (1920, 1080);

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
    /// A synthetic source of `size` (the source size for the budget). Nothing from the
    /// screen. Noise is drawn at half the size and scaled up to the output by the video
    /// processor: the encoder still cannot compress it, but the CPU noise buffer and its
    /// upload copies stay small (2 MB instead of 8 MB each at 1080p), so a memory test
    /// measures the recorder, not the source.
    Synthetic {
        /// Test pattern or noise.
        mode: SyntheticMode,
        /// The source size in pixels.
        size: (u32, u32),
    },
}

impl VideoInput {
    /// A synthetic source of [`SYNTHETIC_SIZE`].
    pub const fn synthetic(mode: SyntheticMode) -> VideoInput {
        VideoInput::Synthetic {
            mode,
            size: SYNTHETIC_SIZE,
        }
    }
}

/// Where the audio comes from.
#[derive(Clone, Debug, PartialEq)]
pub enum AudioInput {
    /// Live capture as the audio settings say (see [`start_audio_capture`]).
    Live {
        /// The audio settings: source, microphone. The AAC bitrate comes from
        /// [`ClipEncode::audio_bitrate`].
        config: AudioConfig,
        /// The game process for `source = game_only`. `None` records each app on its own.
        game_pid: Option<u32>,
        /// The push-to-talk state of the microphone (WP-MD5). The owner of the key events
        /// sets it; the capture reads it at each microphone packet, so a change of the
        /// setting needs no new capture.
        talk: Arc<TalkSwitch>,
    },
    /// A 440 Hz test tone as the game sound. Nothing from the audio devices.
    Synthetic,
    /// The game test tone and the chosen extra test sources (`synthetic_audio`), for tests of
    /// the separate tracks. Nothing from the audio devices.
    SyntheticSources(SyntheticSources),
}

impl AudioInput {
    /// False if the clips get no audio track (`source = off`).
    fn has_track(&self) -> bool {
        !matches!(self, AudioInput::Live { config, .. } if config.source == ConfigAudioSource::Off)
    }
}

/// The one place that turns the audio settings into a live capture. `Ok(None)` for
/// `source = off`.
///
/// - `game_only` with a game process: process loopback of its process tree. Without a game
///   process, or when its loopback fails: each app that plays sound on its own (WP-A6), in
///   the `Game` track.
/// - `system`: each app that plays sound on its own, like `game_only` without a game.
///   Without process loopback on this PC, `fn8-audio` records the system loopback as one
///   `Game` track.
/// - `discord_voice`: the running Discord clients, in the `Discord` track.
/// - `music`: the running music apps and browsers, in the `Music` track (WP-A6).
/// - `microphone`: mixes the microphone in: `microphone_device` by its endpoint ID, or the
///   default input device. A chosen device that is missing records the default device
///   ([`Recorder::missing_microphone`]). `noise_suppression` runs the noise filter on it.
///   `talk` gates it (push-to-talk, WP-MD5): the microphone reaches its track and the mix
///   only while the switch is off or its key is held.
/// - Each source also goes on its own into `tracks` (the separate tracks of WP-A4).
pub fn start_audio_capture(
    audio: &AudioConfig,
    game_pid: Option<u32>,
    talk: &Arc<TalkSwitch>,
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
        music: audio.music,
        microphone: audio.microphone,
        microphone_device: audio.microphone_device.clone(),
        noise_suppression: audio.noise_suppression,
        push_to_talk: Some(Arc::clone(talk)),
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
    /// The encode settings (`Config::clip_encode`): the size rule, the frame rate, the
    /// resolution, the quality floor, the audio bitrate, the encoder speed and the GPU.
    pub encode: ClipEncode,
    /// Encoding profile: the codec and the order of the output formats.
    pub profile: EncodeProfile,
    /// Allow [`Recorder::inject`] (tests only). It routes the video packets through a gate
    /// that a fault can close.
    pub fault_hooks: bool,
    /// Make the AV1 encoder open fail (tests only), so the H.264 fallback runs.
    pub fault_no_av1: bool,
    /// See the GPU as one of this PCI vendor ID (tests only), for example 0x8086 for a GPU
    /// without a video encoder in fn8.
    pub fault_vendor: Option<u32>,
}

impl RecorderConfig {
    /// The AAC bitrate of the clips, or 0 if they get no audio track.
    fn audio_bitrate(&self) -> u32 {
        if self.audio.has_track() {
            self.encode.audio_bitrate
        } else {
            0
        }
    }

    /// The game process: the process of the live game audio (`AudioInput::Live`), the one
    /// place where the config names it. `None` for synthetic audio.
    fn game_pid(&self) -> Option<u32> {
        match &self.audio {
            AudioInput::Live { game_pid, .. } => *game_pid,
            _ => None,
        }
    }
}

/// The GPU has no video encoder that fn8 can use: a vendor without an encoder family (for
/// example Intel), or an H.264 encoder that does not open (for example AMD Navi 24, which
/// only decodes). The buffer does not start; `fn8.exe` shows this text as its error and
/// runs on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoVideoEncoder {
    /// The adapter description.
    pub adapter: String,
}

impl fmt::Display for NoVideoEncoder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "No video encoder on this GPU ({})", self.adapter)
    }
}

impl std::error::Error for NoVideoEncoder {}

fn no_video_encoder(device: &GpuDevice) -> anyhow::Error {
    anyhow::Error::new(NoVideoEncoder {
        adapter: device.adapter_name().to_owned(),
    })
}

/// The lengths that the 2 rings of a recorder keep, for the clip length `seconds` and the
/// margin `ring_margin` of [`Recorder::start_with_tap`]: the packet ring (video and mixed
/// sound) keeps `seconds + ring_margin`; the track ring (the separate tracks, 16-bit PCM)
/// keeps `seconds + TRACK_RING_MARGIN` and never the margin. So the long key (WP-MD1), which
/// puts the rest of its length into the margin, grows the packet ring only: 300 s of 4 tracks
/// would hold over 100 MB more, and a long clip has the mixed sound only.
pub fn ring_lengths(seconds: u32, ring_margin: Ticks) -> (Ticks, Ticks) {
    let clip = Ticks::from_secs(i64::from(seconds));
    (clip + ring_margin, clip + TRACK_RING_MARGIN)
}

/// The video rate of a run before the output format is known.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VideoRate {
    /// `SizeRule::Limit`: the budget bitrate for the limit and the clip length, capped at
    /// `MAX_BITS_PER_PIXEL` of the output.
    Budget(u32),
    /// `SizeRule::Bitrate`: this bitrate.
    Fixed(u32),
    /// `SizeRule::Quality`: constant quality.
    Quality(u8),
}

impl VideoRate {
    fn new(size: SizeRule, seconds: u32, audio_bitrate: u32) -> anyhow::Result<VideoRate> {
        Ok(match size {
            SizeRule::Limit(limit_bytes) => VideoRate::Budget(
                video_bitrate(limit_bytes, seconds, audio_bitrate).with_context(|| {
                    format!("{limit_bytes} bytes for {seconds} s leave no room for video")
                })?,
            ),
            SizeRule::Bitrate(bitrate) => VideoRate::Fixed(bitrate),
            SizeRule::Quality(q) => VideoRate::Quality(q),
        })
    }

    /// The bitrate for `pick_output`: `u32::MAX` for constant quality.
    fn pick_bitrate(self) -> u32 {
        match self {
            VideoRate::Budget(bitrate) | VideoRate::Fixed(bitrate) => bitrate,
            VideoRate::Quality(_) => u32::MAX,
        }
    }

    /// The rate control of the encoder at `output`.
    fn rate_control(self, output: &OutputFormat) -> RateControl {
        match self {
            VideoRate::Budget(bitrate) => RateControl::Bitrate(capped_bitrate(bitrate, output)),
            VideoRate::Fixed(bitrate) => RateControl::Bitrate(bitrate),
            VideoRate::Quality(q) => RateControl::Quality(q),
        }
    }
}

/// The last GPU name of `advanced.gpu` that was not present, so the warning comes once.
static MISSING_GPU: LazyLock<Mutex<Option<String>>> = LazyLock::new(|| Mutex::new(None));

/// The GPU device of the last recorder that started, and the `advanced.gpu` it was opened
/// for. The next recorder reuses it while it is not removed, so a switch between two sources
/// opens no new device: on NVIDIA each D3D11 device that had an encoder on it leaves 2
/// handles in the driver after it is freed (measured for WP-G3), so a new device for each
/// switch would leak handles. A device for a named adapter that is missing is not kept.
/// [`release_device`] frees it when no buffer runs.
static DEVICE: Mutex<Option<(Option<String>, GpuDevice)>> = Mutex::new(None);

/// Frees the kept GPU device ([`DEVICE`]): call it when no recorder runs. A recorder that
/// still runs keeps its own reference.
pub fn release_device() {
    *DEVICE.lock().unwrap_or_else(PoisonError::into_inner) = None;
}

/// True once Windows removed `device` (driver update, driver reset, GPU hang).
fn removed(device: &GpuDevice) -> bool {
    // SAFETY: plain query on a live device. It returns an error once the device is removed.
    unsafe { device.device().GetDeviceRemovedReason() }.is_err()
}

/// [`new_device`], or the kept device of the last start when it was opened for the same
/// `gpu` and is not removed. `fresh` always opens a new device (after a lost device).
fn open_device(gpu: Option<&str>, fresh: bool) -> anyhow::Result<(GpuDevice, Option<String>)> {
    let mut kept = DEVICE.lock().unwrap_or_else(PoisonError::into_inner);
    if !fresh
        && let Some((for_gpu, device)) = kept.as_ref()
        && for_gpu.as_deref() == gpu
        && !removed(device)
    {
        return Ok((device.clone(), None));
    }
    let (device, note) = new_device(gpu)?;
    *kept = note
        .is_none()
        .then(|| (gpu.map(str::to_owned), device.clone()));
    Ok((device, note))
}

/// The GPU device of a run: the adapter that `gpu` names (`advanced.gpu`), else the
/// high-performance adapter, the default of earlier builds. The second value says why a named
/// adapter is not used; the warning goes to the log once for each name.
///
/// Windows.Graphics.Capture also delivers frames of a monitor or window that another adapter
/// shows: Windows copies them between the GPUs through system memory, which is slower than
/// a capture on the adapter that shows the game (Microsoft, Windows.UI.Composition-Win32
/// Samples issue 61). So a chosen adapter records; it can cost more than the default.
fn new_device(gpu: Option<&str>) -> anyhow::Result<(GpuDevice, Option<String>)> {
    let mut note = None;
    if let Some(name) = gpu {
        match GpuDevice::new_on(name) {
            Ok(Some(device)) => return Ok((device, None)),
            Ok(None) => note = Some(format!("the GPU \"{name}\" is not present")),
            Err(e) => note = Some(format!("the GPU \"{name}\" does not start ({e})")),
        }
    }
    let device = GpuDevice::new_high_performance().context("no D3D11 GPU device")?;
    if let Some(note) = &note {
        let mut last = MISSING_GPU.lock().unwrap_or_else(PoisonError::into_inner);
        if last.as_deref() != gpu {
            tracing::warn!("{note}: fn8 uses {}", device.adapter_name());
            *last = gpu.map(str::to_owned);
        }
    }
    Ok((device, note))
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
    encoder_open: Duration,
    /// NVENC or AMF: the vendor of the GPU.
    family: EncoderFamily,
    /// The video rate of the run (size rule, clip length, audio bitrate).
    rate: VideoRate,
    /// Why the GPU of `advanced.gpu` is not used, or `None`.
    gpu_note: Option<String>,
    fallback: Option<WindowFallback>,
    /// The game window of the run ([`Recorder::window`]).
    window: Option<isize>,
    /// Why the profile wanted AV1 and the video runs H.264, or `None`.
    no_av1: Option<String>,
    no_frame: NoFrameWatch,
    /// The region tap of the highlights: each video pipeline of this recorder gets it.
    tap: Option<RegionTap>,
}

impl Recorder {
    /// [`Recorder::start_with_tap`] with no region tap and no margin of the ring.
    pub fn start(config: RecorderConfig) -> anyhow::Result<Recorder> {
        Self::start_with_tap(config, None, Ticks::ZERO)
    }

    /// Opens the GPU device and the encoder, and starts video and audio. Audio that fails
    /// to start is logged and the clips have no audio track.
    ///
    /// The GPU is the adapter of `encode.gpu` when it is present, else the high-performance
    /// adapter ([`Recorder::gpu_note`] tells why). Its vendor picks NVENC or AMF; a GPU
    /// without an encoder gives a [`NoVideoEncoder`] error.
    ///
    /// A window capture that does not start falls back to the monitor of the window
    /// ([`Recorder::fallback`] tells why).
    ///
    /// `tap`: the region tap of the highlights. Each video pipeline of this recorder (also
    /// after a restart or a switch to the monitor) starts with it; it stays off until the
    /// caller turns it on. `ring_margin`: the packet ring keeps this much video more than the
    /// clip length ([`ring_lengths`]): the margin of the highlights, so that an automatic clip
    /// that the detector confirms a few seconds after its end still has its first seconds,
    /// and the rest of the long length while a long key is set.
    pub fn start_with_tap(
        mut config: RecorderConfig,
        tap: Option<&RegionTap>,
        ring_margin: Ticks,
    ) -> anyhow::Result<Recorder> {
        let (device, gpu_note) = open_device(config.encode.gpu.as_deref(), false)?;
        let vendor = config.fault_vendor.unwrap_or_else(|| device.vendor_id());
        let family = EncoderFamily::for_vendor(vendor).ok_or_else(|| no_video_encoder(&device))?;
        let rate = VideoRate::new(config.encode.size, config.seconds, config.audio_bitrate())?;
        let (packet_keep, track_keep) = ring_lengths(config.seconds, ring_margin);
        let ring = Arc::new(PacketRing::new(packet_keep));
        let track_ring = Arc::new(TrackRing::new(track_keep));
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
        // The game window of the run: the captured window, or the window whose monitor the
        // video records after a fallback.
        let mut window = match config.video {
            VideoInput::Capture {
                target: CaptureTarget::Window(hwnd),
                ..
            } => Some(hwnd),
            _ => None,
        };
        let plan = VideoPlan {
            device: &device,
            config: &config,
            family,
            rate,
            tap,
        };
        let (opened, input) = match plan.open(config.video, true, &video_sink) {
            Ok(opened) => (opened, config.video),
            Err(e) if e.is::<NoVideoEncoder>() => return Err(e),
            Err(e) => match config.video {
                VideoInput::Capture {
                    target: CaptureTarget::Window(hwnd),
                    cursor,
                } => {
                    let mut error = e;
                    // The handle can be stale: the game made a new window (WP-R5).
                    let new = config
                        .game_pid()
                        .and_then(|pid| game_window(pid, hwnd))
                        .filter(|&new| new != hwnd);
                    let mut opened = None;
                    if let Some(new) = new {
                        tracing::warn!(
                            "the window capture of Window({hwnd}) did not start ({error:#}); fn8 tries the current window of the game, Window({new})"
                        );
                        window = Some(new);
                        let input = VideoInput::Capture {
                            target: CaptureTarget::Window(new),
                            cursor,
                        };
                        match plan.open(input, true, &video_sink) {
                            Ok(started) => opened = Some((started, input)),
                            Err(e) if e.is::<NoVideoEncoder>() => return Err(e),
                            Err(e) => error = e,
                        }
                    }
                    match opened {
                        Some(opened) => opened,
                        None => {
                            let reason = WindowFallback::StartFailed(format!("{error:#}"));
                            tracing::warn!("{reason}; fn8 captures the monitor of the window");
                            let monitor = VideoInput::Capture {
                                target: monitor_of_window(window.unwrap_or(hwnd)),
                                cursor,
                            };
                            fallback = Some(reason);
                            (plan.open(monitor, true, &video_sink)?, monitor)
                        }
                    }
                }
                _ => return Err(e),
            },
        };
        config.video = input;
        let OpenedVideo {
            video,
            settings,
            source,
            no_av1,
        } = opened;
        let video_info = video.stream_info().clone();
        let encoder_open = video.encoder_open_time();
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
            encoder_open,
            family,
            rate,
            gpu_note,
            fallback,
            window,
            no_av1,
            no_frame: NoFrameWatch::new(now),
            tap: tap.cloned(),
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

    /// The game window of the run: the window that the video captures, or the window whose
    /// monitor it records after a fallback. A window that the start found again (the game
    /// made a new window) replaces the window of the config. `None` for a monitor or a
    /// synthetic input.
    pub fn window(&self) -> Option<isize> {
        self.window
    }

    /// The capture mode for the console and the tray: `window`, `monitor`,
    /// `monitor: <short fallback reason>` or `test pattern`.
    pub fn capture_label(&self) -> String {
        match (self.config.video, &self.fallback) {
            (VideoInput::Synthetic { .. }, _) => "test pattern".into(),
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

    /// The video rate: a bitrate (the budget, capped, or a fixed bitrate) or a constant
    /// quality.
    pub fn rate(&self) -> RateControl {
        self.settings.rate
    }

    /// The rate for the console and the status: for example `4.94 Mbps` or `quality 80`.
    pub fn rate_text(&self) -> String {
        match self.settings.rate {
            RateControl::Bitrate(bitrate) => format!("{:.2} Mbps", f64::from(bitrate) / 1e6),
            RateControl::Quality(q) => format!("quality {q}"),
        }
    }

    /// The bytes that one second of the clip stream takes in the packet ring: the video
    /// bitrate and the AAC bitrate. With constant quality the video has no bitrate, so this is
    /// the upper bound of the UI (2 x `MAX_BITS_PER_PIXEL` of the output).
    pub fn stream_bytes_per_second(&self) -> u64 {
        let output = self.settings.output;
        let video = match self.settings.rate {
            RateControl::Bitrate(bitrate) => u64::from(bitrate),
            RateControl::Quality(_) => {
                let pixels = u64::from(output.width) * u64::from(output.height);
                (2.0 * MAX_BITS_PER_PIXEL * (pixels * u64::from(output.fps)) as f64) as u64
            }
        };
        (video + u64::from(self.config.audio_bitrate())) / 8
    }

    /// The encoder for the fn8 app, for example `h264_nvenc 1600x900 60 fps 4.94 Mbps`,
    /// `h264_nvenc (no AV1) 1600x900 60 fps 4.94 Mbps` after the AV1 fallback, or
    /// `av1_amf 2560x1440 60 fps quality 80`.
    pub fn encoder_line(&self) -> String {
        let output = self.settings.output;
        let mark = if self.no_av1.is_some() {
            format!(" {NO_AV1_MARK}")
        } else {
            String::new()
        };
        format!(
            "{}{mark} {}x{} {} fps {}",
            self.settings.encoder_name(),
            output.width,
            output.height,
            output.fps,
            self.rate_text()
        )
    }

    /// NVENC or AMF.
    pub fn encoder_family(&self) -> EncoderFamily {
        self.family
    }

    /// Why the GPU of `advanced.gpu` is not used (it is not present), or `None`.
    pub fn gpu_note(&self) -> Option<&str> {
        self.gpu_note.as_deref()
    }

    /// Why the profile wanted AV1 and the video runs H.264 (the GPU has no AV1 encoder), or
    /// `None`.
    pub fn no_av1(&self) -> Option<&str> {
        self.no_av1.as_deref()
    }

    /// How long the encoder open took at the start.
    pub fn encoder_open_time(&self) -> Duration {
        self.encoder_open
    }

    /// The GPU adapter name.
    pub fn adapter_name(&self) -> &str {
        self.device.adapter_name()
    }

    /// What the audio track holds, for the console: for example "game audio + music
    /// (Spotify.exe) + microphone" or "apps (game audio failed: ...)".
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
        let removed = removed(&self.device);
        std::mem::take(&mut self.gpu_lost) || removed
    }

    /// Makes a new GPU device and starts video and audio on it (`docs/PLAN.md` section 5.10).
    fn recover_device(&mut self, why: &str) -> Health {
        let reason = format!("GPU device lost ({why})");
        self.ring.clear();
        match open_device(self.config.encode.gpu.as_deref(), true) {
            Ok((device, _)) => self.device = device,
            Err(e) => return Health::DeviceLost(format!("{reason}; no new GPU device: {e:#}")),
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
            self.tap.as_ref(),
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
        let plan = VideoPlan {
            device: &self.device,
            config: &self.config,
            family: self.family,
            rate: self.rate,
            tap: self.tap.as_ref(),
        };
        match plan.open(self.config.video, self.no_av1.is_none(), &self.video_sink) {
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
    /// start. Call [`Recorder::restart_audio`] to start the audio with them now. The AAC
    /// bitrate stays ([`ClipEncode::audio_bitrate`]): a new bitrate needs a new recorder.
    pub fn set_audio_config(&mut self, audio: &AudioConfig) {
        if let AudioInput::Live { config, .. } = &mut self.config.audio {
            *config = audio.clone();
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
        let bitrate = self.config.audio_bitrate();
        if bitrate == 0 {
            return Ok(None);
        }
        let encoder = AacEncoder::new_mix(fn8_audio::SAMPLE_RATE, fn8_audio::CHANNELS, bitrate)?;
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
        AudioInput::Live {
            config,
            game_pid,
            talk,
        } => start_audio_capture(config, *game_pid, talk, sink, tracks)?.map(|capture| {
            let label = live_label(&capture, config, *game_pid);
            (AudioSource::Live(capture), label)
        }),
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

fn live_label(capture: &AudioCapture, config: &AudioConfig, game_pid: Option<u32>) -> String {
    let base = match (capture.active_target(), capture.per_app()) {
        (AudioTarget::Process(_), _) => "game audio",
        (AudioTarget::System, true) => "apps",
        (AudioTarget::System, false) => "system audio",
    };
    let mut parts = vec![match capture.fallback_reason() {
        None => base.to_string(),
        Some(reason) if game_pid.is_some() => {
            format!("{base} (game audio failed: {reason})")
        }
        Some(reason) => format!("{base} (no process loopback: {reason})"),
    }];
    let sources = capture.sources();
    let attached = |kind: SourceKind| -> Vec<String> {
        sources
            .iter()
            .filter(|s| s.kind == kind && s.attached)
            .filter_map(|s| s.name.clone())
            .collect()
    };
    // Discord and music have an entry (waiting, attached or failed) while they are captured.
    let captured = |kind: SourceKind| sources.iter().any(|s| s.kind == kind);
    if captured(SourceKind::Discord) {
        let names = attached(SourceKind::Discord);
        parts.push(if names.is_empty() {
            "Discord voice (waiting for Discord)".to_string()
        } else {
            format!("Discord voice ({})", names.join(", "))
        });
    }
    if captured(SourceKind::Music) {
        let names = attached(SourceKind::Music);
        parts.push(if names.is_empty() {
            "music (waiting for a music app)".to_string()
        } else {
            format!("music ({})", names.join(", "))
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

/// What [`VideoPlan::open`] needs besides the input: the device, the settings, the encoder
/// family, the video rate and the region tap.
struct VideoPlan<'a> {
    device: &'a GpuDevice,
    config: &'a RecorderConfig,
    family: EncoderFamily,
    rate: VideoRate,
    tap: Option<&'a RegionTap>,
}

impl VideoPlan<'_> {
    /// Reads the source size of `input`, picks the output format (`budget::pick_output` with
    /// the rule of `encode` and the bitrate of the rate, `u32::MAX` for constant quality) and
    /// starts the video with the profile, the speed and the rate at that output.
    ///
    /// With `av1` and an AV1 profile, an encoder that does not open (no AV1 encoder in the
    /// GPU, or [`RecorderConfig::fault_no_av1`]) gives one warning and a start with H.264, the
    /// order of the profile and the H.264 quality floor. An H.264 encoder that does not open
    /// gives [`NoVideoEncoder`]. A capture failure is returned as it is.
    fn open(
        &self,
        input: VideoInput,
        av1: bool,
        sink: &Arc<dyn PacketSink>,
    ) -> anyhow::Result<OpenedVideo> {
        let config = self.config;
        let source = match input {
            VideoInput::Capture { target, .. } => target
                .source_size()
                .with_context(|| format!("cannot read the size of {target:?}"))?,
            VideoInput::Synthetic { size, .. } => size,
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
                self.rate.pick_bitrate(),
                config.encode.rule,
                encoding,
            );
            EncoderSettings {
                codec: encoding.codec,
                speed: config.encode.speed,
                ..EncoderSettings::new(self.family, output, self.rate.rate_control(&output))
            }
        };
        let wanted = settings_for(av1);
        let mut no_av1 = None;
        if wanted.codec == VideoCodec::Av1 {
            let started = if config.fault_no_av1 {
                Err(anyhow::anyhow!(
                    "{} does not open (test hook)",
                    wanted.encoder_name()
                ))
            } else {
                start_video(self.device, input, &wanted, sink, self.tap)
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
        let video = start_video(self.device, input, &settings, sink, self.tap).map_err(|e| {
            if encoder_failed(&e) {
                tracing::warn!("{} does not open: {e:#}", settings.encoder_name());
                no_video_encoder(self.device)
            } else {
                e
            }
        })?;
        Ok(OpenedVideo {
            video,
            settings,
            source,
            no_av1,
        })
    }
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
    tap: Option<&RegionTap>,
) -> anyhow::Result<VideoPipeline> {
    let sink = Arc::clone(sink);
    let pipeline = match (input, tap) {
        (VideoInput::Capture { target, cursor }, None) => {
            VideoPipeline::start(device, target, cursor, settings, sink)
        }
        (VideoInput::Capture { target, cursor }, Some(tap)) => {
            VideoPipeline::start_with_tap(device, target, cursor, settings, sink, tap)
        }
        (VideoInput::Synthetic { mode, size }, tap) => {
            let (width, height) = match mode {
                SyntheticMode::Pattern
                | SyntheticMode::Detail
                | SyntheticMode::KillFeed
                | SyntheticMode::Overwatch => size,
                SyntheticMode::Noise => (size.0 / 2, size.1 / 2),
            };
            match tap {
                Some(tap) => VideoPipeline::start_synthetic_with_tap(
                    device, width, height, mode, settings, sink, tap,
                ),
                None => VideoPipeline::start_synthetic(device, width, height, mode, settings, sink),
            }
        }
    };
    pipeline.context("the video pipeline does not start (capture or encoder)")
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

    /// WP-PF2 Decision 2.4: measures CPU time of the live AAC encoder (`AacEncoder::new`
    /// before vs `AacEncoder::new_mix` after) for 30 s of stereo broadband audio at 256 kbps.
    #[test]
    #[ignore = "measurement: run in a release build"]
    fn measure_live_aac_encoder_30s_256kbps() {
        use fn8_types::media::AudioChunk;

        const SR: u32 = 48_000;
        const BITRATE: u32 = 256_000;
        const SECONDS: usize = 30;
        let frames = SR as usize * SECONDS;
        let mut samples = Vec::with_capacity(frames * 2);
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        for n in 0..frames {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let noise = (seed >> 40) as f32 / (1u64 << 23) as f32 - 1.0;
            let t = n as f32 / SR as f32;
            let chord = (std::f32::consts::TAU * 220.0 * t).sin()
                + 0.5 * (std::f32::consts::TAU * 330.0 * t).sin()
                + 0.3 * (std::f32::consts::TAU * 554.0 * t).sin();
            samples.push(0.05 * chord + 0.06 * noise);
            samples.push(0.04 * chord - 0.06 * noise);
        }
        let chunk = AudioChunk {
            time: Ticks::ZERO,
            sample_rate: SR,
            channels: 2,
            samples,
        };

        let run_once = |mix: bool| -> (Duration, Duration, usize) {
            let mut enc = if mix {
                AacEncoder::new_mix(SR, 2, BITRATE).unwrap()
            } else {
                AacEncoder::new(SR, 2, BITRATE).unwrap()
            };
            let cpu0 = crate::win::cpu_time();
            let wall0 = Instant::now();
            let mut pkts = enc.encode(&chunk).unwrap().len();
            pkts += enc.flush().unwrap().len();
            (
                crate::win::cpu_time().saturating_sub(cpu0),
                wall0.elapsed(),
                pkts,
            )
        };

        // Warm up both paths once.
        let _ = run_once(false);
        let _ = run_once(true);

        let (mut before_cpu, mut after_cpu) = (Vec::new(), Vec::new());
        let (mut before_wall, mut after_wall) = (Vec::new(), Vec::new());
        for i in 0..5 {
            if i % 2 == 0 {
                let (c, w, _) = run_once(false);
                before_cpu.push(c);
                before_wall.push(w);
                let (c, w, _) = run_once(true);
                after_cpu.push(c);
                after_wall.push(w);
            } else {
                let (c, w, _) = run_once(true);
                after_cpu.push(c);
                after_wall.push(w);
                let (c, w, _) = run_once(false);
                before_cpu.push(c);
                before_wall.push(w);
            }
        }
        let median_ms = |v: &mut [Duration]| {
            v.sort();
            v[v.len() / 2].as_secs_f64() * 1e3
        };
        let b_cpu = median_ms(&mut before_cpu);
        let a_cpu = median_ms(&mut after_cpu);
        let b_wall = median_ms(&mut before_wall);
        let a_wall = median_ms(&mut after_wall);
        println!(
            "live AAC 30 s stereo 256 kbps: before (AacEncoder::new) CPU {b_cpu:.1} ms (wall {b_wall:.1} ms) -> after (AacEncoder::new_mix) CPU {a_cpu:.1} ms (wall {a_wall:.1} ms) | speedup {:.2}x",
            b_wall / a_wall.max(0.001)
        );
        assert!(
            a_wall < b_wall,
            "expected new_mix ({a_wall:.1} ms) faster than new ({b_wall:.1} ms)"
        );
    }
}
