//! WASAPI process loopback (the game, Discord, the music apps and the apps of a Desktop clip),
//! the system loopback fallback, and the optional microphone.

use std::cell::RefCell;
use std::mem::size_of;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use fn8_types::Ticks;
use fn8_types::media::{AudioChunk, AudioSink};
use fn8_types::tracks::TrackId;
use wasapi::{
    AudioCaptureClient, AudioClient, BufferInfo, DeviceEnumerator, Direction,
    Handle as WasapiHandle, SampleType, StreamMode, WaveFormat,
};
use windows::Wdk::System::SystemServices::RtlGetVersion;
use windows::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, FILETIME, HANDLE, RPC_E_CHANGED_MODE, S_FALSE, S_OK,
    WAIT_OBJECT_0,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::SystemInformation::OSVERSIONINFOW;
use windows::Win32::System::Threading::{
    CreateEventW, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, SetEvent,
    WaitForMultipleObjects,
};
use windows::core::HRESULT;

use crate::apps::{AppPlanner, AppRouter, AppSource, LiveView, RouteRules};
use crate::denoise::{MicDenoiser, MicSteps, push_packet};
use crate::device::{MicEndpoint, choose_input_device, endpoint_name, enumerate_input_devices};
use crate::mic_watch::MicSlot;
use crate::mixer::{MultiStreamMixer, StreamId};
use crate::talk::{MicGate, TalkSwitch};

/// Output sample rate of [`AudioCapture`] in Hz.
pub const SAMPLE_RATE: u32 = 48_000;

/// Output channel count of [`AudioCapture`] (stereo).
pub const CHANNELS: u16 = 2;

/// Minimum Windows build that supports WASAPI process loopback (`AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK`).
pub const MIN_PROCESS_LOOPBACK_BUILD: u32 = 20_348;

const BYTES_PER_SAMPLE: usize = size_of::<f32>();
const BYTES_PER_FRAME: usize = CHANNELS as usize * BYTES_PER_SAMPLE;

/// Shared-mode buffer duration requested from WASAPI (`40 ms` in 100 ns units).
const LOOPBACK_BUFFER_DURATION_HNS: i64 = 400_000;

/// Maximum wait interval on the audio thread (`10 ms`) so mixed output advances in real time.
const WAIT_POLL_MS: u32 = 10;

/// Windows `MAXIMUM_WAIT_OBJECTS` limit for `WaitForMultipleObjects`.
const MAX_WAIT_HANDLES: usize = 64;

/// Lag behind the QPC clock before emitting mixed output while the stream runs.
///
/// Every capture stream delivers packets some time after the QPC time of their first
/// sample (typically 10 to 30 ms). Holding the output horizon 100 ms behind `now` lets
/// late packets from all streams (game, Discord, microphone) arrive and mix cleanly
/// before the chunk is emitted. Each emitted chunk still carries the true QPC capture
/// time of its first sample.
const REALTIME_MIX_LAG: Ticks = Ticks::from_millis(100);

/// Packet timestamps more than this far ahead of the QPC clock are treated as invalid,
/// so a corrupt timestamp cannot shift the mixer timeline far into the future.
const MAX_FUTURE_TIMESTAMP: Ticks = Ticks::from_millis(100);

/// Minimum step size (`10 ms` = 480 frames at 48 kHz) for real-time output chunks.
const REALTIME_EMIT_MIN_STEP: Ticks = Ticks::from_millis(10);

/// Audio source target for [`AudioCapture::start`] and [`AudioPlan::primary`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AudioTarget {
    /// Capture only the audio of `pid` and its child processes via WASAPI process loopback.
    /// If process loopback fails, [`AudioCapture`] records like [`AudioTarget::System`].
    Process(u32),
    /// No game: every app that plays sound, each by process loopback, in the `Game`,
    /// `Discord` and `Music` tracks (WP-A6). Without process loopback (Windows build before
    /// [`MIN_PROCESS_LOOPBACK_BUILD`], or activation fails), the loopback of the default
    /// output device as one `Game` track.
    System,
}

/// Multi-source capture plan passed to [`AudioCapture::start_plan`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioPlan {
    /// Primary audio source: a game process tree or all apps.
    pub primary: AudioTarget,
    /// Capture running Discord desktop clients (`Discord.exe`, `DiscordPTB.exe`,
    /// `DiscordCanary.exe`) via process loopback, as the `Discord` track. `false` keeps
    /// Discord out of every track. Ignored with the system loopback, which holds all sound.
    pub discord_voice: bool,
    /// Capture the music apps and browsers ([`crate::MUSIC_EXES`]) via process loopback, as
    /// the `Music` track (WP-A6). `false` keeps them out of every track. Ignored with the
    /// system loopback, which holds all sound.
    pub music: bool,
    /// Mix a Windows capture device (microphone) into the output.
    pub microphone: bool,
    /// Endpoint ID of the microphone (see [`crate::InputDevice::id`]). `None` = the Windows
    /// default input device, which follows a change of the default. A device that is not
    /// active at the start records the default device instead
    /// ([`AudioCapture::missing_microphone`]).
    pub microphone_device: Option<String>,
    /// Run the noise filter on the microphone (WP-MD4, `crate::denoise`): RNNoise cleans the
    /// microphone before it reaches its track and the mix. The other sources never pass
    /// through it. A change applies at the next start of the capture.
    pub noise_suppression: bool,
    /// The push-to-talk switch of the microphone (WP-MD5, [`crate::talk`]): the microphone
    /// reaches its track and the mix only while the switch says so, after the noise filter.
    /// The owner of the key events sets it while the capture runs. `None`: no gate.
    pub push_to_talk: Option<Arc<TalkSwitch>>,
}

/// Receives the sound of each source on its own, next to the mix (the separate tracks of
/// WP-A4). The chunks of all tracks have the times of the mix chunks of the same frames.
pub trait TrackSink: Send + Sync {
    /// One chunk of `track`: 48 kHz float with [`TrackId::channels`] channels (the
    /// microphone is the average of the mixer channels).
    fn push(&self, track: TrackId, chunk: AudioChunk);
}

/// Role of one audio source managed by [`AudioCapture`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SourceKind {
    /// Primary game process loopback (`AudioTarget::Process(pid)`).
    Game,
    /// System-wide output loopback (no process loopback on this PC).
    System,
    /// Discord voice client process loopback (`Discord.exe`, `DiscordPTB.exe`, `DiscordCanary.exe`).
    Discord,
    /// A music app or browser process loopback (the `Music` track).
    Music,
    /// One app of a Desktop clip (no game) in the `Game` track, by process loopback.
    App,
    /// Microphone: the chosen capture device or the Windows default input device.
    Microphone,
}

/// Current attachment state of one audio source in [`AudioCapture::sources`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceStatus {
    /// Role of this source in the mix.
    pub kind: SourceKind,
    /// Process ID for process-loopback sources, or `None` for system audio,
    /// microphone, or a waiting Discord or music slot when no such app runs.
    pub pid: Option<u32>,
    /// Optional executable or source label (for example `"Discord.exe"` or `"Spotify.exe"`).
    pub name: Option<String>,
    /// Whether the WASAPI stream for this source is currently open and capturing.
    pub attached: bool,
    /// Fallback reason or error text when the source fell back or is not attached.
    pub detail: Option<String>,
}

/// Error returned when [`AudioCapture`] cannot start.
#[derive(Debug, thiserror::Error)]
pub enum AudioError {
    /// Initializing COM on the audio worker thread failed.
    #[error("COM initialization failed on audio thread: {0}")]
    ComInit(#[source] windows::core::Error),
    /// Opening or starting the WASAPI stream failed.
    #[error("WASAPI error: {0}")]
    Wasapi(#[from] wasapi::WasapiError),
    /// Creating a Win32 synchronization primitive failed.
    #[error("Win32 error: {0}")]
    Windows(#[from] windows::core::Error),
    /// Spawning the audio capture thread failed.
    #[error("failed to spawn audio thread: {0}")]
    ThreadSpawn(#[source] std::io::Error),
    /// The audio worker thread exited before reporting its startup outcome.
    #[error("audio capture thread exited unexpectedly during startup")]
    StartupAborted,
}

/// Returns `true` when Discord process loopback should be active for `plan`.
/// `process_loopback`: the capture records by process loopback (false: the system loopback,
/// which already contains Discord).
pub fn should_capture_discord(plan: &AudioPlan, process_loopback: bool) -> bool {
    plan.discord_voice && process_loopback
}

/// Returns `true` when the music apps should be captured for `plan` (the `Music` track).
/// `process_loopback` as in [`should_capture_discord`].
pub fn should_capture_music(plan: &AudioPlan, process_loopback: bool) -> bool {
    plan.music && process_loopback
}

/// Thread-safe RAII wrapper around a manual-reset Win32 event `HANDLE`.
#[derive(Debug)]
struct EventHandle(HANDLE);

// SAFETY: A Win32 event kernel object handle created by `CreateEventW` is safe to signal
// and wait on concurrently from multiple threads, and is closed once in `Drop`.
unsafe impl Send for EventHandle {}
// SAFETY: Signaling and waiting on a Win32 event `HANDLE` is synchronized by the OS kernel.
unsafe impl Sync for EventHandle {}

impl EventHandle {
    fn new_manual_reset() -> Result<Self, windows::core::Error> {
        // SAFETY: Passing default security attributes and no name creates an unnamed manual-reset event.
        let handle = unsafe { CreateEventW(None, true, false, None)? };
        Ok(Self(handle))
    }

    fn signal(&self) {
        // SAFETY: `self.0` is a valid open event handle for the lifetime of `Self`.
        let _ = unsafe { SetEvent(self.0) };
    }

    fn raw(&self) -> HANDLE {
        self.0
    }
}

impl Drop for EventHandle {
    fn drop(&mut self) {
        // SAFETY: `self.0` was created by `CreateEventW` and is owned uniquely by `Self`.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Balances `CoInitializeEx` with `CoUninitialize` on thread exit.
pub(crate) struct ComGuard {
    should_uninit: bool,
}

impl ComGuard {
    fn init_mta() -> Result<Self, AudioError> {
        // SAFETY: Initializes COM in the multithreaded apartment for the current worker thread.
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if hr == S_OK || hr == S_FALSE {
            Ok(Self {
                should_uninit: true,
            })
        } else {
            Err(AudioError::ComInit(windows::core::Error::from(hr)))
        }
    }

    /// Like `init_mta`, but a thread that is already in a single-threaded apartment
    /// (`RPC_E_CHANGED_MODE`) stays in it: the device enumerator works there too.
    pub(crate) fn join() -> Result<Self, AudioError> {
        // SAFETY: Initializes COM in the multithreaded apartment for the calling thread.
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if hr == S_OK || hr == S_FALSE {
            Ok(Self {
                should_uninit: true,
            })
        } else if hr == RPC_E_CHANGED_MODE {
            Ok(Self {
                should_uninit: false,
            })
        } else {
            Err(AudioError::ComInit(windows::core::Error::from(hr)))
        }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            // SAFETY: Balances the successful `CoInitializeEx` on the same thread after all COM
            // interfaces created in `run_audio_worker` have already been dropped.
            unsafe { CoUninitialize() };
        }
    }
}

/// Reads the current `QueryPerformanceCounter` value converted to 100 ns [`Ticks`].
pub fn qpc_now_ticks() -> Ticks {
    static QPC_FREQ: OnceLock<i64> = OnceLock::new();
    let freq = *QPC_FREQ.get_or_init(|| {
        let mut f = 0_i64;
        // SAFETY: `QueryPerformanceFrequency` always succeeds on Windows XP and later and writes `f`.
        unsafe { QueryPerformanceFrequency(&mut f).expect("QueryPerformanceFrequency") };
        f.max(1)
    });

    let mut counter = 0_i64;
    // SAFETY: `QueryPerformanceCounter` always succeeds on Windows XP and later and writes `counter`.
    unsafe { QueryPerformanceCounter(&mut counter).expect("QueryPerformanceCounter") };

    let ticks_100ns = (counter as i128 * Ticks::PER_SECOND as i128 / freq as i128) as i64;
    Ticks(ticks_100ns)
}

/// Returns the true Windows OS build number via `RtlGetVersion`.
fn windows_build_number() -> u32 {
    let mut info = OSVERSIONINFOW {
        dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` is properly sized and writable for `RtlGetVersion`.
    let status = unsafe { RtlGetVersion(&mut info) };
    if status.is_ok() {
        info.dwBuildNumber
    } else {
        0
    }
}

/// Checks that `pid` refers to a currently running application process without injecting into it.
///
/// Opens the process with `PROCESS_QUERY_LIMITED_INFORMATION` only. If Windows reports
/// `ERROR_ACCESS_DENIED` (for example on a protected or elevated process), the process does
/// exist and `Ok(())` is returned so WASAPI activation can still be attempted.
fn verify_process_alive(pid: u32) -> Result<(), String> {
    if pid == 0 {
        return Err("process ID 0 is not a valid application process".to_owned());
    }

    // SAFETY: `OpenProcess` with `PROCESS_QUERY_LIMITED_INFORMATION` is read-only metadata access.
    let handle = match unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) } {
        Ok(h) => h,
        Err(err) => {
            if err.code() == HRESULT::from_win32(ERROR_ACCESS_DENIED.0) {
                return Ok(());
            }
            return Err(format!("process {pid} does not exist: {err}"));
        }
    };

    let mut creation = FILETIME::default();
    let mut exit = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    // SAFETY: `handle` has `PROCESS_QUERY_LIMITED_INFORMATION` access and all `FILETIME` pointers are valid.
    let times_res =
        unsafe { GetProcessTimes(handle, &mut creation, &mut exit, &mut kernel, &mut user) };
    // SAFETY: `handle` was returned by `OpenProcess` above and is not used after this point.
    let _ = unsafe { CloseHandle(handle) };

    if times_res.is_ok() && (exit.dwLowDateTime != 0 || exit.dwHighDateTime != 0) {
        return Err(format!("process {pid} has already exited"));
    }

    Ok(())
}

/// What a capture records as its base: the game tree, each app on its own, or the system
/// loopback.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    /// The game tree by process loopback (`AudioTarget::Process`).
    Game(u32),
    /// No game: each app by process loopback (a Desktop clip, WP-A6).
    Apps,
    /// No process loopback on this PC: the loopback of the default output device, as one
    /// `Game` track.
    SystemLoopback,
}

impl Mode {
    /// The target as [`AudioCapture::active_target`] reports it.
    fn target(self) -> AudioTarget {
        match self {
            Mode::Game(pid) => AudioTarget::Process(pid),
            Mode::Apps | Mode::SystemLoopback => AudioTarget::System,
        }
    }
}

/// Opens the primary source of `plan`: the game tree when it opens; else each app on its
/// own when process loopback works on this PC; else the system loopback. Returns the mode,
/// the primary stream (none for [`Mode::Apps`]) and the reason why the game or process
/// loopback is not recorded. `allow_process_loopback = false` forces the system loopback
/// (tests).
fn open_primary(
    plan: &AudioPlan,
    allow_process_loopback: bool,
) -> Result<(Mode, Option<OpenWasapiStream>, Option<String>), AudioError> {
    let available = if allow_process_loopback {
        Ok(())
    } else {
        Err("process loopback is off for this capture".to_owned())
    };
    let game_error = match (plan.primary, &available) {
        (AudioTarget::Process(pid), Ok(())) => match open_process_loopback_stream(pid) {
            Ok(stream) => return Ok((Mode::Game(pid), Some(stream), None)),
            Err(reason) => {
                tracing::warn!(pid, reason = %reason, "game process loopback unavailable; recording each app");
                Some(reason)
            }
        },
        _ => None,
    };
    match available.and_then(|()| probe_process_loopback()) {
        Ok(()) => Ok((Mode::Apps, None, game_error)),
        Err(why) => {
            tracing::warn!(
                reason = %why,
                "process loopback unavailable; recording the system loopback as one track"
            );
            let stream = open_system_loopback_stream()?;
            Ok((Mode::SystemLoopback, Some(stream), game_error.or(Some(why))))
        }
    }
}

/// Checks that process loopback works on this PC: activates (and drops) a loopback client
/// of this process. No sound plays and nothing shows in the Volume Mixer.
fn probe_process_loopback() -> Result<(), String> {
    open_process_loopback_stream(std::process::id()).map(drop)
}

struct OpenWasapiStream {
    client: AudioClient,
    capture: AudioCaptureClient,
    event: WasapiHandle,
    channels: u16,
    /// The noise filter of a microphone stream (`AudioPlan::noise_suppression`); `None` for
    /// every other stream. A `RefCell`, because a drain borrows the stream shared.
    denoise: Option<RefCell<MicDenoiser>>,
    /// The push-to-talk gate of a microphone stream (`AudioPlan::push_to_talk`); `None` for
    /// every other stream.
    gate: Option<RefCell<MicGate>>,
}

fn desired_stereo_float_format(channels: u16) -> WaveFormat {
    WaveFormat::new(
        32,
        32,
        SampleType::Float,
        SAMPLE_RATE as usize,
        channels as usize,
        None,
    )
}

fn open_process_loopback_stream(pid: u32) -> Result<OpenWasapiStream, String> {
    let build = windows_build_number();
    if build < MIN_PROCESS_LOOPBACK_BUILD {
        return Err(format!(
            "process loopback requires Windows build {MIN_PROCESS_LOOPBACK_BUILD} or later (detected build {build})"
        ));
    }

    verify_process_alive(pid)?;

    let format = desired_stereo_float_format(CHANNELS);
    let mut client = AudioClient::new_application_loopback_client(pid, true)
        .map_err(|e| format!("process loopback activation failed for PID {pid}: {e}"))?;

    let mode = StreamMode::EventsShared {
        autoconvert: true,
        buffer_duration_hns: LOOPBACK_BUFFER_DURATION_HNS,
    };
    client
        .initialize_client(&format, Direction::Capture, mode, None)
        .map_err(|e| format!("process loopback initialization failed for PID {pid}: {e}"))?;

    let event = client
        .set_get_eventhandle()
        .map_err(|e| format!("process loopback event setup failed for PID {pid}: {e}"))?;
    let capture = client
        .get_audiocaptureclient()
        .map_err(|e| format!("process loopback capture service failed for PID {pid}: {e}"))?;

    Ok(OpenWasapiStream {
        client,
        capture,
        event,
        channels: CHANNELS,
        denoise: None,
        gate: None,
    })
}

fn open_system_loopback_stream() -> Result<OpenWasapiStream, AudioError> {
    let format = desired_stereo_float_format(CHANNELS);
    let mut client = match AudioClient::new_default_device_client(Direction::Render) {
        Ok(c) => c,
        Err(_) => DeviceEnumerator::new()?
            .get_default_device(Direction::Render)?
            .get_iaudioclient()?,
    };

    let mode = StreamMode::EventsShared {
        autoconvert: true,
        buffer_duration_hns: LOOPBACK_BUFFER_DURATION_HNS,
    };
    client.initialize_client(&format, Direction::Capture, mode, None)?;
    let event = client.set_get_eventhandle()?;
    let capture = client.get_audiocaptureclient()?;

    Ok(OpenWasapiStream {
        client,
        capture,
        event,
        channels: CHANNELS,
        denoise: None,
        gate: None,
    })
}

/// The microphone endpoint for the configured device ID and, when that device is not
/// active, its name. `None` keeps the default device without a device list.
fn resolve_microphone(configured: Option<&str>) -> (MicEndpoint, Option<String>) {
    let Some(id) = configured else {
        return (MicEndpoint::Default, None);
    };
    let Ok(enumerator) = DeviceEnumerator::new() else {
        return (MicEndpoint::Default, Some(id.to_owned()));
    };
    let devices = enumerate_input_devices(&enumerator).unwrap_or_else(|err| {
        tracing::warn!("cannot list the microphones: {err}");
        Vec::new()
    });
    let choice = choose_input_device(Some(id), &devices);
    let missing = choice.missing.then(|| endpoint_name(&enumerator, id));
    (choice.endpoint, missing)
}

/// Opens and starts the microphone stream on `endpoint`, with the noise filter when
/// `noise_suppression` is on and the push-to-talk gate of `talk`.
fn open_microphone_stream(
    endpoint: &MicEndpoint,
    noise_suppression: bool,
    talk: Option<&Arc<TalkSwitch>>,
) -> Result<OpenWasapiStream, String> {
    let unavailable = |e: wasapi::WasapiError| format!("microphone device unavailable: {e}");
    let mut client = match endpoint {
        MicEndpoint::Default => match AudioClient::new_default_device_client(Direction::Capture) {
            Ok(c) => c,
            Err(_) => DeviceEnumerator::new()
                .and_then(|e| e.get_default_device(Direction::Capture))
                .and_then(|d| d.get_iaudioclient())
                .map_err(unavailable)?,
        },
        MicEndpoint::Device(id) => DeviceEnumerator::new()
            .and_then(|e| e.get_device(id))
            .and_then(|d| d.get_iaudioclient())
            .map_err(unavailable)?,
    };

    let mode = StreamMode::EventsShared {
        autoconvert: true,
        buffer_duration_hns: LOOPBACK_BUFFER_DURATION_HNS,
    };

    let chosen_channels = if client
        .initialize_client(
            &desired_stereo_float_format(2),
            Direction::Capture,
            mode,
            None,
        )
        .is_ok()
    {
        2
    } else if client
        .initialize_client(
            &desired_stereo_float_format(1),
            Direction::Capture,
            mode,
            None,
        )
        .is_ok()
    {
        1
    } else {
        return Err("microphone format initialization failed".to_owned());
    };

    let event = client
        .set_get_eventhandle()
        .map_err(|e| format!("microphone event handle setup failed: {e}"))?;
    let capture = client
        .get_audiocaptureclient()
        .map_err(|e| format!("microphone capture service failed: {e}"))?;
    client
        .start_stream()
        .map_err(|e| format!("microphone stream start failed: {e}"))?;

    Ok(OpenWasapiStream {
        client,
        capture,
        event,
        channels: chosen_channels,
        denoise: noise_suppression.then(|| RefCell::new(MicDenoiser::new())),
        gate: talk.map(|switch| RefCell::new(MicGate::new(Arc::clone(switch)))),
    })
}

fn decode_f32_le(bytes: &[u8], out: &mut Vec<f32>) {
    out.clear();
    let (chunks, _) = bytes.as_chunks::<BYTES_PER_SAMPLE>();
    out.reserve(chunks.len());
    for &b in chunks {
        out.push(f32::from_le_bytes(b));
    }
}

/// Returns the QPC time of a packet's first frame, or `None` when WASAPI flags the
/// timestamp as invalid, leaves it at zero, or puts it in the future.
fn packet_time(info: &BufferInfo) -> Option<Ticks> {
    if info.flags.timestamp_error || info.timestamp == 0 {
        return None;
    }
    let time = Ticks(i64::try_from(info.timestamp).ok()?);
    (time <= qpc_now_ticks() + MAX_FUTURE_TIMESTAMP).then_some(time)
}

/// The scratch buffers of the packet reads, shared by all streams of the audio thread.
pub(crate) struct DrainBuffers {
    raw: Vec<u8>,
    decoded: Vec<f32>,
    /// The output of the noise filter of the microphone.
    cleaned: Vec<f32>,
}

impl DrainBuffers {
    /// Buffers for 1 s of stereo float packets.
    pub(crate) fn new() -> DrainBuffers {
        DrainBuffers {
            raw: vec![0_u8; SAMPLE_RATE as usize * BYTES_PER_FRAME],
            decoded: Vec::with_capacity(SAMPLE_RATE as usize * CHANNELS as usize / 10),
            cleaned: Vec::with_capacity(SAMPLE_RATE as usize / 10),
        }
    }
}

/// The packets of one [`SourceStream::drain`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct DrainStats {
    /// The packets read.
    pub(crate) packets: u32,
    /// The packets flagged `AUDCLNT_BUFFERFLAGS_SILENT`.
    pub(crate) silent: u32,
}

/// One capture stream: WASAPI, or a fake in the tests.
pub(crate) trait SourceStream {
    /// Moves all queued packets into `mixer` under `id`. `None` on a read error.
    fn drain(
        &self,
        id: StreamId,
        label: &str,
        bufs: &mut DrainBuffers,
        mixer: &mut MultiStreamMixer,
    ) -> Option<DrainStats>;
    /// Stops the stream. The packets that are queued can still be drained.
    fn stop(&self);
}

impl SourceStream for OpenWasapiStream {
    fn drain(
        &self,
        id: StreamId,
        label: &str,
        bufs: &mut DrainBuffers,
        mixer: &mut MultiStreamMixer,
    ) -> Option<DrainStats> {
        let bytes_per_frame = self.channels as usize * BYTES_PER_SAMPLE;
        let mut stats = DrainStats::default();
        loop {
            let next_frames = match self.capture.get_next_packet_size() {
                Ok(Some(n)) if n > 0 => n as usize,
                Ok(_) => return Some(stats),
                Err(err) => {
                    tracing::warn!(source = label, "WASAPI packet query error: {err}");
                    return None;
                }
            };
            let min_bytes = next_frames * bytes_per_frame;
            if bufs.raw.len() < min_bytes {
                bufs.raw.resize(min_bytes, 0);
            }
            match self.capture.read_from_device(&mut bufs.raw) {
                Ok((frames_read, info)) if frames_read > 0 => {
                    let sample_count = frames_read as usize * self.channels as usize;
                    stats.packets += 1;
                    if info.flags.silent {
                        stats.silent += 1;
                        bufs.decoded.clear();
                        bufs.decoded.resize(sample_count, 0.0);
                    } else {
                        let valid_bytes = frames_read as usize * bytes_per_frame;
                        decode_f32_le(&bufs.raw[..valid_bytes], &mut bufs.decoded);
                    }

                    let mut denoise = self.denoise.as_ref().map(RefCell::borrow_mut);
                    let mut gate = self.gate.as_ref().map(RefCell::borrow_mut);
                    push_packet(
                        mixer,
                        id,
                        packet_time(&info),
                        &bufs.decoded,
                        self.channels,
                        MicSteps {
                            denoise: denoise.as_deref_mut(),
                            gate: gate.as_deref_mut(),
                        },
                        &mut bufs.cleaned,
                    );
                }
                Ok(_) => return Some(stats),
                Err(err) => {
                    tracing::warn!(source = label, "WASAPI read error: {err}");
                    return None;
                }
            }
        }
    }

    fn stop(&self) {
        let _ = self.client.stop_stream();
    }
}

/// One attached app tree.
struct ActiveApp<S> {
    source: AppSource,
    stream: S,
    stream_id: StreamId,
    failed: bool,
}

/// The app trees attached by process loopback (Discord, the music apps, the apps of a
/// Desktop clip), each in the mixer group of its track.
pub(crate) struct AppStreams<S> {
    active: Vec<ActiveApp<S>>,
    failed: Vec<(AppSource, String)>,
    /// The mixer group of each track: its position in the track list.
    tracks: Vec<TrackId>,
}

impl<S: SourceStream> AppStreams<S> {
    /// No streams yet. `tracks`: the tracks of the capture, in group order.
    pub(crate) fn new(tracks: &[TrackId]) -> AppStreams<S> {
        AppStreams {
            active: Vec::new(),
            failed: Vec::new(),
            tracks: tracks.to_vec(),
        }
    }

    /// Detaches the streams that failed or are no longer in `wanted`, then attaches each
    /// app of `wanted` that has no stream (`open` opens and starts its stream). An app that
    /// does not open is listed as failed until the next call.
    pub(crate) fn reconcile(
        &mut self,
        wanted: &[AppSource],
        open: &mut dyn FnMut(u32) -> Result<S, String>,
        bufs: &mut DrainBuffers,
        mixer: &mut MultiStreamMixer,
    ) {
        let is_wanted = |a: &ActiveApp<S>| {
            wanted
                .iter()
                .any(|w| w.pid == a.source.pid && w.track == a.source.track)
        };
        let (keep, drop): (Vec<_>, Vec<_>) = std::mem::take(&mut self.active)
            .into_iter()
            .partition(|a| !a.failed && is_wanted(a));
        self.active = keep;
        for entry in drop {
            entry.stream.stop();
            if !entry.failed {
                let _ = entry
                    .stream
                    .drain(entry.stream_id, &entry.source.exe, bufs, mixer);
            }
            mixer.remove_stream(entry.stream_id);
            tracing::info!(
                pid = entry.source.pid,
                exe = %entry.source.exe,
                track = entry.source.track.title(),
                "detached audio source"
            );
        }

        self.failed.clear();
        for source in wanted {
            if self
                .active
                .iter()
                .any(|a| a.source.pid == source.pid && a.source.track == source.track)
            {
                continue;
            }
            match open(source.pid) {
                Ok(stream) => {
                    let group = self.tracks.iter().position(|&t| t == source.track);
                    let stream_id = add_stream(mixer, group);
                    tracing::info!(
                        pid = source.pid,
                        exe = %source.exe,
                        track = source.track.title(),
                        "attached audio source"
                    );
                    self.active.push(ActiveApp {
                        source: source.clone(),
                        stream,
                        stream_id,
                        failed: false,
                    });
                }
                Err(err) => {
                    tracing::warn!(
                        pid = source.pid,
                        exe = %source.exe,
                        track = source.track.title(),
                        error = %err,
                        "failed to attach audio source"
                    );
                    self.failed.push((source.clone(), err));
                }
            }
        }
    }

    /// Drains every stream into `mixer`. True when a stream had a read error (it is
    /// detached at the next [`AppStreams::reconcile`]).
    pub(crate) fn drain(&mut self, bufs: &mut DrainBuffers, mixer: &mut MultiStreamMixer) -> bool {
        let mut any_failed = false;
        for a in &mut self.active {
            if !a.failed
                && a.stream
                    .drain(a.stream_id, &a.source.exe, bufs, mixer)
                    .is_none()
            {
                a.failed = true;
                any_failed = true;
            }
        }
        any_failed
    }

    /// Stops every stream.
    fn stop(&self) {
        for a in &self.active {
            a.stream.stop();
        }
    }

    /// The processes attached to the `Game` track (the apps of a Desktop clip).
    pub(crate) fn desktop_pids(&self) -> Vec<u32> {
        self.active
            .iter()
            .filter(|a| a.source.track == TrackId::Game)
            .map(|a| a.source.pid)
            .collect()
    }

    /// The attached apps.
    fn attached(&self) -> Vec<AppSource> {
        self.active.iter().map(|a| a.source.clone()).collect()
    }
}

/// The kind of source of an app in `track`.
fn app_kind(track: TrackId) -> SourceKind {
    match track {
        TrackId::Game => SourceKind::App,
        TrackId::Discord => SourceKind::Discord,
        TrackId::Music => SourceKind::Music,
        TrackId::Mic => SourceKind::Microphone,
    }
}

/// What [`build_source_statuses`] reports besides the apps.
#[derive(Clone, Copy)]
struct StatusBase<'a> {
    mode: Mode,
    fallback_reason: Option<&'a str>,
    discord: bool,
    music: bool,
    mic_state: Option<Result<(), &'a str>>,
}

/// The sources in the order of the tracks: the primary source (the game or the system
/// loopback; none for the apps of a Desktop clip), Discord, music, the Desktop apps and the
/// microphone. Discord and music show a waiting entry while no such app runs.
fn build_source_statuses(
    base: StatusBase<'_>,
    attached: &[AppSource],
    failed: &[(AppSource, String)],
) -> Vec<SourceStatus> {
    let mut out = Vec::new();

    match base.mode {
        Mode::Game(pid) => out.push(SourceStatus {
            kind: SourceKind::Game,
            pid: Some(pid),
            name: None,
            attached: true,
            detail: None,
        }),
        Mode::SystemLoopback => out.push(SourceStatus {
            kind: SourceKind::System,
            pid: None,
            name: None,
            attached: true,
            detail: base.fallback_reason.map(str::to_owned),
        }),
        Mode::Apps => {}
    }

    for (track, enabled, waiting) in [
        (
            TrackId::Discord,
            base.discord,
            Some("Discord is not running"),
        ),
        (TrackId::Music, base.music, Some("no music app is running")),
        (TrackId::Game, base.mode == Mode::Apps, None),
    ] {
        if !enabled {
            continue;
        }
        let attached: Vec<&AppSource> = attached.iter().filter(|s| s.track == track).collect();
        let failed: Vec<&(AppSource, String)> =
            failed.iter().filter(|(s, _)| s.track == track).collect();
        if let Some(waiting) = waiting
            && attached.is_empty()
            && failed.is_empty()
        {
            out.push(SourceStatus {
                kind: app_kind(track),
                pid: None,
                name: None,
                attached: false,
                detail: Some(waiting.to_owned()),
            });
        }
        for source in attached {
            out.push(SourceStatus {
                kind: app_kind(track),
                pid: Some(source.pid),
                name: Some(source.exe.clone()),
                attached: true,
                detail: None,
            });
        }
        for (source, error) in failed {
            out.push(SourceStatus {
                kind: app_kind(track),
                pid: Some(source.pid),
                name: Some(source.exe.clone()),
                attached: false,
                detail: Some(error.clone()),
            });
        }
    }

    if let Some(mic) = base.mic_state {
        out.push(SourceStatus {
            kind: SourceKind::Microphone,
            pid: None,
            name: None,
            attached: mic.is_ok(),
            detail: mic.err().map(str::to_owned),
        });
    }

    out
}

fn publish_statuses<S: SourceStream>(
    shared: &Mutex<Vec<SourceStatus>>,
    base: StatusBase<'_>,
    apps: &AppStreams<S>,
) {
    let statuses = build_source_statuses(base, &apps.attached(), &apps.failed);
    if let Ok(mut guard) = shared.lock() {
        *guard = statuses;
    }
}

/// Makes the planner of the app trees on the audio thread (COM objects stay on it).
type PlannerFactory = Box<dyn FnOnce(RouteRules) -> Box<dyn AppPlanner> + Send>;

/// The live planner: process scans and the audio sessions of the render devices.
fn live_planner() -> PlannerFactory {
    Box::new(|rules| Box::new(AppRouter::new(rules, Box::new(LiveView::new()))))
}

fn open_and_start_process_loopback(pid: u32) -> Result<OpenWasapiStream, String> {
    let stream = open_process_loopback_stream(pid)?;
    stream
        .client
        .start_stream()
        .map_err(|e| format!("process loopback start failed for PID {pid}: {e}"))?;
    Ok(stream)
}

fn flush_chunks(pending: &mut Vec<AudioChunk>, sink: &dyn AudioSink) {
    for chunk in pending.drain(..) {
        sink.push(chunk);
    }
}

/// Adds a stream to the mix and, if `group` is set, to that group output.
fn add_stream(mixer: &mut MultiStreamMixer, group: Option<usize>) -> StreamId {
    match group {
        Some(group) => mixer.add_stream_to_group(group),
        None => mixer.add_stream(),
    }
}

/// The tracks of a capture in file order: the primary source (the game, the Desktop apps,
/// or the system loopback), Discord voice and the music apps when they are captured, the
/// microphone when it opened. None without a [`TrackSink`].
fn active_tracks(with_sink: bool, discord: bool, music: bool, microphone: bool) -> Vec<TrackId> {
    if !with_sink {
        return Vec::new();
    }
    TrackId::ALL
        .into_iter()
        .filter(|id| match id {
            TrackId::Game => true,
            TrackId::Discord => discord,
            TrackId::Music => music,
            TrackId::Mic => microphone,
        })
        .collect()
}

/// Emits the mix up to `target` into `sink`, and track `tracks[i]` (group `i`) into
/// `track_sink`.
fn emit_mix(
    mixer: &mut MultiStreamMixer,
    target: Ticks,
    out: &mut Vec<AudioChunk>,
    track_out: &mut [Vec<AudioChunk>],
    tracks: &[TrackId],
    sink: &dyn AudioSink,
    track_sink: Option<&dyn TrackSink>,
) {
    mixer.emit_until_split(target, out, track_out);
    flush_chunks(out, sink);
    if let Some(track_sink) = track_sink {
        for (&id, chunks) in tracks.iter().zip(track_out.iter_mut()) {
            for chunk in chunks.drain(..) {
                track_sink.push(id, chunk);
            }
        }
    }
}

struct StartupOutcome {
    mode: Mode,
    fallback_reason: Option<String>,
    missing_microphone: Option<String>,
    tracks: Vec<TrackId>,
}

/// Opens the microphone of `plan`: the chosen device, or the default device when none is
/// chosen or the chosen one is missing. Returns the stream or the error text, and the name
/// of a chosen device that is missing.
fn open_plan_microphone(plan: &AudioPlan) -> (Result<OpenWasapiStream, String>, Option<String>) {
    let (endpoint, mut missing) = resolve_microphone(plan.microphone_device.as_deref());
    let talk = plan.push_to_talk.as_ref();
    let mut opened = open_microphone_stream(&endpoint, plan.noise_suppression, talk);
    if let (Err(err), MicEndpoint::Device(id)) = (&opened, &endpoint) {
        // The device went away between the list and the open: record the default device.
        tracing::warn!(device = %id, "the chosen microphone does not open ({err}); using the default microphone");
        missing = Some(
            DeviceEnumerator::new()
                .map(|e| endpoint_name(&e, id))
                .unwrap_or_else(|_| id.clone()),
        );
        opened = open_microphone_stream(&MicEndpoint::Default, plan.noise_suppression, talk);
    }
    if let Some(name) = &missing {
        tracing::warn!(device = %name, "the chosen microphone is missing; recording the default microphone");
    }
    (opened, missing)
}

/// The settings of [`run_audio_worker`] besides the plan and the sinks.
struct WorkerControl {
    stop_flag: Arc<AtomicBool>,
    stop_event: Arc<EventHandle>,
    sources_state: Arc<Mutex<Vec<SourceStatus>>>,
    planner: PlannerFactory,
    allow_process_loopback: bool,
    failed: Arc<AtomicBool>,
}

fn run_audio_worker(
    plan: AudioPlan,
    sink: Arc<dyn AudioSink>,
    track_sink: Option<Arc<dyn TrackSink>>,
    control: WorkerControl,
    startup_tx: mpsc::SyncSender<Result<StartupOutcome, AudioError>>,
) {
    let WorkerControl {
        stop_flag,
        stop_event,
        sources_state,
        planner,
        allow_process_loopback,
        failed,
    } = control;
    // `_com` MUST remain the first binding so all COM interfaces drop before `CoUninitialize`.
    let _com = match ComGuard::init_mta() {
        Ok(guard) => guard,
        Err(err) => {
            let _ = startup_tx.send(Err(err));
            return;
        }
    };

    let (mode, primary, fallback_reason) = match open_primary(&plan, allow_process_loopback) {
        Ok(opened) => opened,
        Err(err) => {
            let _ = startup_tx.send(Err(err));
            return;
        }
    };
    if let Some(primary) = &primary
        && let Err(err) = primary.client.start_stream()
    {
        let _ = startup_tx.send(Err(AudioError::Wasapi(err)));
        return;
    }

    let mut missing_microphone = None;
    let (mic_stream, mic_error): (Option<OpenWasapiStream>, Option<String>) = if plan.microphone {
        let (opened, missing) = open_plan_microphone(&plan);
        missing_microphone = missing;
        match opened {
            Ok(s) => (Some(s), None),
            Err(err) => {
                tracing::warn!("{err}, continuing without mic");
                (None, Some(err))
            }
        }
    } else {
        (None, None)
    };
    let has_mic = mic_stream.is_some();

    let mut bufs = DrainBuffers::new();
    let process_loopback = mode != Mode::SystemLoopback;
    let discord = should_capture_discord(&plan, process_loopback);
    let music = should_capture_music(&plan, process_loopback);
    let tracks = active_tracks(track_sink.is_some(), discord, music, has_mic);
    let group_channels: Vec<u16> = tracks.iter().map(|t| t.channels()).collect();
    let group_of = |id: TrackId| tracks.iter().position(|&t| t == id);

    let rules = RouteRules {
        game_pid: match mode {
            Mode::Game(pid) => Some(pid),
            Mode::Apps | Mode::SystemLoopback => None,
        },
        discord,
        music,
        desktop: mode == Mode::Apps,
        own_pid: std::process::id(),
    };
    let mut planner = (rules.discord || rules.music || rules.desktop).then(|| planner(rules));
    // Open the first app streams before the timeline starts, so the startup scans do not
    // count as recorded time.
    let initial = planner
        .as_mut()
        .and_then(|planner| planner.wanted(Instant::now(), &[], true))
        .unwrap_or_default();
    let mut opened_early: Vec<(u32, Result<OpenWasapiStream, String>)> = initial
        .iter()
        .map(|source| (source.pid, open_and_start_process_loopback(source.pid)))
        .collect();

    // Anchor the QPC timeline after all initial WASAPI streams are open and running,
    // right before returning from `start_plan`, so startup latency does not skew the
    // captured duration.
    let start_time = qpc_now_ticks();
    let mut mixer =
        MultiStreamMixer::with_groups(SAMPLE_RATE, CHANNELS, start_time, &group_channels);
    let primary_stream_id = primary
        .as_ref()
        .map(|_| add_stream(&mut mixer, group_of(TrackId::Game)));
    let mut mic = mic_stream.map(|stream| {
        let id = add_stream(&mut mixer, group_of(TrackId::Mic));
        MicSlot::new(stream, id, Instant::now())
    });
    // The same device (or the default device when it is gone), as at the start.
    let mut open_mic = || open_plan_microphone(&plan).0;
    let mut apps: AppStreams<OpenWasapiStream> = AppStreams::new(&tracks);
    apps.reconcile(
        &initial,
        &mut |pid| match opened_early.iter().position(|(p, _)| *p == pid) {
            Some(i) => opened_early.swap_remove(i).1,
            None => open_and_start_process_loopback(pid),
        },
        &mut bufs,
        &mut mixer,
    );
    let mut open = open_and_start_process_loopback;

    let mic_status = if !plan.microphone {
        None
    } else if has_mic {
        Some(Ok(()))
    } else {
        Some(Err(mic_error
            .as_deref()
            .unwrap_or("microphone unavailable")))
    };
    let status = StatusBase {
        mode,
        fallback_reason: fallback_reason.as_deref(),
        discord,
        music,
        mic_state: mic_status,
    };
    publish_statuses(&sources_state, status, &apps);

    let stop_all = |apps: &AppStreams<OpenWasapiStream>,
                    mic: &Option<MicSlot<OpenWasapiStream>>| {
        if let Some(primary) = &primary {
            primary.stop();
        }
        if let Some(mic) = mic {
            mic.stop();
        }
        apps.stop();
    };

    if startup_tx
        .send(Ok(StartupOutcome {
            mode,
            fallback_reason: fallback_reason.clone(),
            missing_microphone,
            tracks: tracks.clone(),
        }))
        .is_err()
    {
        stop_all(&apps, &mic);
        return;
    }

    let mut out_chunks = Vec::with_capacity(8);
    let mut track_chunks: Vec<Vec<AudioChunk>> = vec![Vec::new(); tracks.len()];
    let mut wait_handles: Vec<HANDLE> = Vec::with_capacity(8);

    loop {
        wait_handles.clear();
        wait_handles.push(stop_event.raw());
        wait_handles.extend(primary.iter().map(|p| p.event.as_handle()));
        wait_handles.extend(
            mic.as_ref()
                .and_then(MicSlot::stream)
                .map(|m| m.event.as_handle()),
        );
        for a in &apps.active {
            if wait_handles.len() >= MAX_WAIT_HANDLES {
                break;
            }
            wait_handles.push(a.stream.event.as_handle());
        }

        // SAFETY: Every handle in `wait_handles` belongs to `stop_event` or an open WASAPI
        // stream kept alive for the entire call, and `1 <= wait_handles.len() <= 64`.
        let wait_result = unsafe { WaitForMultipleObjects(&wait_handles, false, WAIT_POLL_MS) };

        let stopping = wait_result == WAIT_OBJECT_0 || stop_flag.load(Ordering::Acquire);

        // A read error on the primary stream (for example `AUDCLNT_E_DEVICE_INVALIDATED`
        // after the device was removed) does not heal by itself. The owner of the capture
        // sees it through `AudioCapture::has_failed` and starts a new capture. App streams
        // reattach by themselves. The microphone reopens by itself (WP-A9, `mic_watch`).
        if let (Some(stream), Some(id)) = (primary.as_ref(), primary_stream_id)
            && stream.drain(id, "primary", &mut bufs, &mut mixer).is_none()
        {
            failed.store(true, Ordering::Release);
        }
        if let Some(mic) = mic.as_mut() {
            mic.service(Instant::now(), &mut bufs, &mut mixer, &mut open_mic);
        }
        let any_app_failed = apps.drain(&mut bufs, &mut mixer);

        if stopping {
            let stop_time = qpc_now_ticks();
            stop_all(&apps, &mic);
            if let (Some(stream), Some(id)) = (primary.as_ref(), primary_stream_id) {
                let _ = stream.drain(id, "primary", &mut bufs, &mut mixer);
            }
            if let Some(mic) = &mic {
                mic.drain_last(&mut bufs, &mut mixer);
            }
            let _ = apps.drain(&mut bufs, &mut mixer);
            emit_mix(
                &mut mixer,
                stop_time,
                &mut out_chunks,
                &mut track_chunks,
                &tracks,
                &*sink,
                track_sink.as_deref(),
            );
            break;
        }

        if let Some(planner) = planner.as_mut()
            && let Some(wanted) =
                planner.wanted(Instant::now(), &apps.desktop_pids(), any_app_failed)
        {
            apps.reconcile(&wanted, &mut open, &mut bufs, &mut mixer);
            publish_statuses(&sources_state, status, &apps);
        }

        let now = qpc_now_ticks();
        let safe_emit_target = now - REALTIME_MIX_LAG;
        if (safe_emit_target - mixer.next_emit_time()) >= REALTIME_EMIT_MIN_STEP {
            emit_mix(
                &mut mixer,
                safe_emit_target,
                &mut out_chunks,
                &mut track_chunks,
                &tracks,
                &*sink,
                track_sink.as_deref(),
            );
        }
    }
}

/// Active audio capture stream delivering 48 kHz, 32-bit float, stereo [`AudioChunk`]s.
pub struct AudioCapture {
    mode: Mode,
    fallback_reason: Option<String>,
    missing_microphone: Option<String>,
    tracks: Vec<TrackId>,
    sources_state: Arc<Mutex<Vec<SourceStatus>>>,
    stop_flag: Arc<AtomicBool>,
    stop_event: Arc<EventHandle>,
    failed: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl AudioCapture {
    /// Starts capturing `target` at 48 kHz, 32-bit float, stereo and pushes [`AudioChunk`]s to `sink`.
    ///
    /// - [`AudioTarget::Process`]`(pid)` uses `wasapi::AudioClient::new_application_loopback_client(pid, true)`.
    ///   If process loopback fails (unsupported Windows build, non-existent/exited PID, or WASAPI
    ///   activation error), capture records like [`AudioTarget::System`] and stores the reason in
    ///   [`AudioCapture::fallback_reason`].
    /// - [`AudioTarget::System`] records each app that plays sound (no Discord and no music
    ///   apps: their switches are off here), or the system loopback without process loopback.
    /// - When `microphone` is `true`, the default capture device is mixed with loopback audio
    ///   using clipping-safe summation (`-1.0..=1.0`).
    pub fn start(
        target: AudioTarget,
        microphone: bool,
        sink: Arc<dyn AudioSink>,
    ) -> Result<Self, AudioError> {
        Self::start_plan(
            &AudioPlan {
                primary: target,
                discord_voice: false,
                music: false,
                microphone,
                microphone_device: None,
                noise_suppression: false,
                push_to_talk: None,
            },
            sink,
        )
    }

    /// Starts multi-source audio capture according to `plan` and pushes mixed 48 kHz,
    /// 32-bit float, stereo [`AudioChunk`]s to `sink`.
    ///
    /// - Mixes the primary source (the game tree, or each app that plays sound when there is
    ///   no game), running Discord voice clients, running music apps and browsers
    ///   ([`crate::MUSIC_EXES`]), and the optional microphone into one QPC-aligned track.
    ///   Discord and the music apps are rescanned every 5 s, the apps of a Desktop clip
    ///   every 1 s (their audio sessions). No app is in two sources ([`crate::route_sources`]).
    /// - Without process loopback (old Windows, or activation fails) records the system
    ///   loopback alone: it already holds Discord and the music apps.
    /// - Opens the microphone `plan.microphone_device` by its endpoint ID, or the default
    ///   input device for `None`. A chosen device that is not active records the default
    ///   device: [`AudioCapture::missing_microphone`] gives its name.
    pub fn start_plan(plan: &AudioPlan, sink: Arc<dyn AudioSink>) -> Result<Self, AudioError> {
        Self::start_plan_internal(plan.clone(), sink, None, live_planner(), true)
    }

    /// Like [`AudioCapture::start_plan`], and pushes the sound of each source on its own into
    /// `tracks` (WP-A4, WP-A6): [`TrackId::Game`] (the game tree, the apps of a Desktop clip,
    /// or the system loopback), [`TrackId::Discord`] (the sum of all Discord clients, while
    /// Discord voice is captured), [`TrackId::Music`] (the sum of the music apps, while they
    /// are captured) and [`TrackId::Mic`] (mono, when the microphone opened). A track has
    /// chunks from the start of the capture to its stop, silence where its source gave no
    /// sound. [`AudioCapture::tracks`] lists the tracks.
    pub fn start_plan_with_tracks(
        plan: &AudioPlan,
        sink: Arc<dyn AudioSink>,
        tracks: Arc<dyn TrackSink>,
    ) -> Result<Self, AudioError> {
        Self::start_plan_internal(plan.clone(), sink, Some(tracks), live_planner(), true)
    }

    fn start_plan_internal(
        plan: AudioPlan,
        sink: Arc<dyn AudioSink>,
        track_sink: Option<Arc<dyn TrackSink>>,
        planner: PlannerFactory,
        allow_process_loopback: bool,
    ) -> Result<Self, AudioError> {
        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_event = Arc::new(EventHandle::new_manual_reset()?);
        let sources_state = Arc::new(Mutex::new(Vec::new()));
        let failed = Arc::new(AtomicBool::new(false));
        let (startup_tx, startup_rx) = mpsc::sync_channel(1);

        let control = WorkerControl {
            stop_flag: Arc::clone(&stop_flag),
            stop_event: Arc::clone(&stop_event),
            sources_state: Arc::clone(&sources_state),
            planner,
            allow_process_loopback,
            failed: Arc::clone(&failed),
        };
        let worker = thread::Builder::new()
            .name("fn8-audio".to_owned())
            .spawn(move || run_audio_worker(plan, sink, track_sink, control, startup_tx))
            .map_err(AudioError::ThreadSpawn)?;

        match startup_rx.recv() {
            Ok(Ok(outcome)) => Ok(Self {
                mode: outcome.mode,
                fallback_reason: outcome.fallback_reason,
                missing_microphone: outcome.missing_microphone,
                tracks: outcome.tracks,
                sources_state,
                stop_flag,
                stop_event,
                failed,
                worker: Some(worker),
            }),
            Ok(Err(err)) => {
                let _ = worker.join();
                Err(err)
            }
            Err(_) => {
                let _ = worker.join();
                Err(AudioError::StartupAborted)
            }
        }
    }

    /// Returns the primary target actually being captured: [`AudioTarget::System`] when no
    /// game was asked for or its process loopback failed.
    pub fn active_target(&self) -> AudioTarget {
        self.mode.target()
    }

    /// True when the capture records each app on its own by process loopback (a Desktop
    /// clip), false for the game tree or the system loopback.
    pub fn per_app(&self) -> bool {
        self.mode == Mode::Apps
    }

    /// Why the game (with [`AudioTarget::Process`]) or process loopback (with the system
    /// loopback) is not recorded, or `None`.
    pub fn fallback_reason(&self) -> Option<&str> {
        self.fallback_reason.as_deref()
    }

    /// The name of the chosen microphone (`AudioPlan::microphone_device`) when it was not
    /// active at the start, so the capture records the default microphone instead. `None`
    /// when no device was chosen or the chosen device records.
    pub fn missing_microphone(&self) -> Option<&str> {
        self.missing_microphone.as_deref()
    }

    /// The separate tracks that this capture pushes to its [`TrackSink`], in file order.
    /// Empty for a capture without a track sink.
    pub fn tracks(&self) -> &[TrackId] {
        &self.tracks
    }

    /// Returns a snapshot of all audio sources currently tracked by this capture session.
    ///
    /// Includes the primary source, the Discord and music sources (or a waiting entry when
    /// they are captured and no such app runs), the apps of a Desktop clip, and the
    /// microphone when enabled.
    pub fn sources(&self) -> Vec<SourceStatus> {
        self.sources_state
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    /// True after a read error on the primary stream, for example when the device was
    /// removed. The stream does not recover: stop this capture and start a new one. App
    /// sources (Discord, music, Desktop apps) and the microphone are not counted: the
    /// capture reattaches and reopens them by itself.
    pub fn has_failed(&self) -> bool {
        self.failed.load(Ordering::Acquire)
    }

    /// Stops audio capture, flushes buffered and silent frames up to the stop timestamp,
    /// and joins the worker thread.
    pub fn stop(mut self) {
        self.shutdown_worker();
    }

    fn shutdown_worker(&mut self) {
        self.stop_flag.store(true, Ordering::Release);
        self.stop_event.signal();
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for AudioCapture {
    fn drop(&mut self) {
        self.shutdown_worker();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::time::Duration;

    use super::*;
    use crate::apps::{AudioSession, SystemView, route_sources};
    use crate::discord::{ProcessInfo, find_running_discord_roots};

    #[derive(Default)]
    struct CollectingSink {
        chunks: Mutex<Vec<AudioChunk>>,
    }

    impl AudioSink for CollectingSink {
        fn push(&self, chunk: AudioChunk) {
            self.chunks.lock().unwrap().push(chunk);
        }
    }

    impl CollectingSink {
        fn take_chunks(&self) -> Vec<AudioChunk> {
            std::mem::take(&mut *self.chunks.lock().unwrap())
        }
    }

    #[derive(Default)]
    struct CollectingTracks {
        chunks: Mutex<Vec<(TrackId, AudioChunk)>>,
    }

    impl TrackSink for CollectingTracks {
        fn push(&self, track: TrackId, chunk: AudioChunk) {
            self.chunks.lock().unwrap().push((track, chunk));
        }
    }

    fn find_nonexistent_pid() -> u32 {
        // Probe high multiples of 4 until the kernel confirms the PID does not exist.
        for candidate in (0x00FF_FE00..=0x00FF_FFFC).rev().step_by(4) {
            if verify_process_alive(candidate).is_err() {
                return candidate;
            }
        }
        u32::MAX
    }

    #[test]
    fn qpc_clock_is_monotonic_and_advances() {
        let t1 = qpc_now_ticks();
        thread::sleep(Duration::from_millis(15));
        let t2 = qpc_now_ticks();
        assert!(t2 > t1, "QPC ticks must advance: t1={t1:?}, t2={t2:?}");
        assert!(
            (t2 - t1) >= Ticks::from_millis(10),
            "expected at least 10 ms advance, got {:?}",
            t2 - t1
        );
    }

    #[test]
    fn verify_process_alive_accepts_self_and_rejects_missing_pids() {
        assert!(verify_process_alive(std::process::id()).is_ok());
        assert!(verify_process_alive(0).is_err());
        let missing = find_nonexistent_pid();
        let err = verify_process_alive(missing).unwrap_err();
        assert!(
            err.contains(&missing.to_string()),
            "error reason should mention PID {missing}, got: {err}"
        );
    }

    #[test]
    fn packet_time_rejects_flagged_zero_and_future_timestamps() {
        let now = qpc_now_ticks();
        let valid = BufferInfo::new(0, 0, now.0 as u64);
        assert_eq!(packet_time(&valid), Some(now));
        assert_eq!(packet_time(&BufferInfo::new(0, 0, 0)), None);
        // 0x4 is AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR.
        let flagged = BufferInfo::new(0x4, 0, now.0 as u64);
        assert_eq!(packet_time(&flagged), None);
        let future = now + Ticks::from_secs(10);
        assert_eq!(packet_time(&BufferInfo::new(0, 0, future.0 as u64)), None);
    }

    fn plan(primary: AudioTarget, discord_voice: bool, music: bool) -> AudioPlan {
        AudioPlan {
            primary,
            discord_voice,
            music,
            // `microphone = false`: the microphone is never opened.
            microphone: false,
            microphone_device: None,
            noise_suppression: false,
            push_to_talk: None,
        }
    }

    #[test]
    fn plan_rules_and_tracks_follow_the_switches() {
        let all = plan(AudioTarget::System, true, true);
        assert!(should_capture_discord(&all, true));
        assert!(should_capture_music(&all, true));
        // The system loopback already holds Discord and the music apps.
        assert!(!should_capture_discord(&all, false));
        assert!(!should_capture_music(&all, false));
        let off = plan(AudioTarget::Process(4242), false, false);
        assert!(!should_capture_discord(&off, true));
        assert!(!should_capture_music(&off, true));

        use TrackId::{Discord, Game, Mic, Music};
        assert_eq!(
            active_tracks(true, true, true, true),
            [Game, Discord, Music, Mic]
        );
        // Acceptance 2: `audio.music = false` gives no Music track.
        assert_eq!(active_tracks(true, true, false, true), [Game, Discord, Mic]);
        assert_eq!(active_tracks(true, false, false, false), [Game]);
        assert!(active_tracks(false, true, true, true).is_empty());
    }

    fn app(pid: u32, exe: &str, track: TrackId) -> AppSource {
        AppSource {
            pid,
            exe: exe.to_owned(),
            track,
        }
    }

    #[test]
    fn build_source_statuses_reports_each_source_in_track_order() {
        let base = StatusBase {
            mode: Mode::Game(1000),
            fallback_reason: None,
            discord: true,
            music: true,
            mic_state: Some(Err("no mic")),
        };
        // Waiting for Discord and music, the microphone failed.
        let waiting = build_source_statuses(base, &[], &[]);
        let kinds: Vec<SourceKind> = waiting.iter().map(|s| s.kind).collect();
        assert_eq!(
            kinds,
            [
                SourceKind::Game,
                SourceKind::Discord,
                SourceKind::Music,
                SourceKind::Microphone
            ]
        );
        assert_eq!(waiting[0].pid, Some(1000));
        assert!(waiting[0].attached);
        assert!(!waiting[1].attached && waiting[1].pid.is_none());
        assert_eq!(
            waiting[2].detail.as_deref(),
            Some("no music app is running")
        );
        assert_eq!(waiting[3].detail.as_deref(), Some("no mic"));

        // Two Discord clients, one music app that failed, the microphone attached.
        let attached = build_source_statuses(
            StatusBase {
                mic_state: Some(Ok(())),
                ..base
            },
            &[
                app(2000, "Discord.exe", TrackId::Discord),
                app(3000, "DiscordPTB.exe", TrackId::Discord),
            ],
            &[(
                app(4000, "Spotify.exe", TrackId::Music),
                "access error".into(),
            )],
        );
        assert_eq!(attached.len(), 5);
        assert!(attached[1].attached && attached[1].pid == Some(2000));
        assert!(attached[2].attached && attached[2].pid == Some(3000));
        assert_eq!(attached[3].kind, SourceKind::Music);
        assert!(!attached[3].attached && attached[3].pid == Some(4000));
        assert_eq!(attached[3].detail.as_deref(), Some("access error"));
        assert!(attached[4].attached && attached[4].kind == SourceKind::Microphone);

        // A Desktop clip: no primary entry, the apps of the Game track.
        let desktop = build_source_statuses(
            StatusBase {
                mode: Mode::Apps,
                discord: false,
                music: false,
                mic_state: None,
                ..base
            },
            &[app(5000, "Portal2.exe", TrackId::Game)],
            &[],
        );
        assert_eq!(desktop.len(), 1);
        assert_eq!(desktop[0].kind, SourceKind::App);
        assert_eq!(desktop[0].name.as_deref(), Some("Portal2.exe"));

        // The system loopback: one entry with the reason; Discord and music are in it.
        let system = build_source_statuses(
            StatusBase {
                mode: Mode::SystemLoopback,
                fallback_reason: Some("old Windows"),
                discord: false,
                music: false,
                mic_state: None,
            },
            &[],
            &[],
        );
        assert_eq!(
            system,
            vec![SourceStatus {
                kind: SourceKind::System,
                pid: None,
                name: None,
                attached: true,
                detail: Some("old Windows".into()),
            }]
        );
    }

    /// The simulated time of [`desktop_apps_land_in_their_tracks`], in frames since `T0`.
    type SimClock = std::rc::Rc<std::cell::Cell<u64>>;

    const T0: Ticks = Ticks::from_secs(1_000);

    fn frame_ticks(frame: u64) -> Ticks {
        T0 + Ticks((i128::from(frame) * i128::from(Ticks::PER_SECOND) / 48_000) as i64)
    }

    /// A fake app stream: a sine of `hz` from its attach time on, up to the simulated now.
    struct ToneStream {
        hz: f64,
        clock: SimClock,
        next: std::cell::Cell<u64>,
    }

    impl SourceStream for ToneStream {
        fn drain(
            &self,
            id: StreamId,
            _label: &str,
            _bufs: &mut DrainBuffers,
            mixer: &mut MultiStreamMixer,
        ) -> Option<DrainStats> {
            let (from, to) = (self.next.get(), self.clock.get());
            if to > from {
                let samples: Vec<f32> = (from..to)
                    .flat_map(|n| {
                        let v =
                            0.25 * (std::f64::consts::TAU * self.hz * n as f64 / 48_000.0).sin();
                        [v as f32; 2]
                    })
                    .collect();
                mixer.push_samples(id, frame_ticks(from), &samples, 2);
                self.next.set(to);
            }
            Some(DrainStats::default())
        }
        fn stop(&self) {}
    }

    /// The processes and sessions of the simulated PC.
    type SimSystem = std::rc::Rc<std::cell::RefCell<(Vec<ProcessInfo>, Vec<AudioSession>)>>;

    struct SimView(SimSystem);

    impl SystemView for SimView {
        fn processes(&mut self) -> Vec<ProcessInfo> {
            self.0.borrow().0.clone()
        }
        fn sessions(&mut self) -> Vec<AudioSession> {
            self.0.borrow().1.clone()
        }
    }

    fn proc(pid: u32, parent_pid: u32, exe: &str) -> ProcessInfo {
        ProcessInfo {
            pid,
            parent_pid,
            exe: exe.to_owned(),
        }
    }

    /// The power of `hz` in channel 0 of the stereo `samples` (Goertzel).
    fn tone_power(samples: &[f32], hz: f64) -> f64 {
        let k = 2.0 * (std::f64::consts::TAU * hz / 48_000.0).cos();
        let (mut s1, mut s2) = (0.0f64, 0.0f64);
        for &x in samples.iter().step_by(2) {
            let s0 = f64::from(x) + k * s1 - s2;
            s2 = s1;
            s1 = s0;
        }
        s1 * s1 + s2 * s2 - k * s1 * s2
    }

    /// Acceptance 3: a Desktop clip with fake sessions and fake app streams (no live audio).
    /// The game, Discord and Spotify each land in their own track and in no other; a call app
    /// whose session starts at 3 s lands in `Game` within 2 s of stream time.
    #[test]
    fn desktop_apps_land_in_their_tracks() {
        const GAME_HZ: f64 = 440.0;
        const DISCORD_HZ: f64 = 1_000.0;
        const MUSIC_HZ: f64 = 1_600.0;
        const LATE_HZ: f64 = 700.0;
        let hz_of = |pid: u32| match pid {
            220 => GAME_HZ,
            400 => DISCORD_HZ,
            300 => MUSIC_HZ,
            600 => LATE_HZ,
            other => panic!("PID {other} must not be attached"),
        };
        let active = |pid| AudioSession { pid, active: true };
        let system: SimSystem = std::rc::Rc::new(std::cell::RefCell::new((
            vec![
                proc(100, 4, "explorer.exe"),
                proc(200, 100, "steam.exe"),
                proc(220, 200, "Portal2.exe"),
                proc(300, 100, "Spotify.exe"),
                proc(301, 300, "Spotify.exe"),
                proc(400, 100, "Discord.exe"),
                proc(401, 400, "Discord.exe"),
                proc(900, 100, "fn8.exe"),
            ],
            vec![
                active(220),
                active(301),
                active(401),
                active(900),
                active(0),
            ],
        )));
        let rules = RouteRules {
            game_pid: None,
            discord: true,
            music: true,
            desktop: true,
            own_pid: 900,
        };
        let mut router = AppRouter::new(rules, Box::new(SimView(system.clone())));
        let tracks = active_tracks(true, true, true, false);
        let channels: Vec<u16> = tracks.iter().map(|t| t.channels()).collect();
        let mut mixer = MultiStreamMixer::with_groups(48_000, 2, T0, &channels);
        let mut apps: AppStreams<ToneStream> = AppStreams::new(&tracks);
        let clock: SimClock = std::rc::Rc::new(std::cell::Cell::new(0));
        let mut open = |pid: u32| -> Result<ToneStream, String> {
            Ok(ToneStream {
                hz: hz_of(pid),
                clock: clock.clone(),
                next: std::cell::Cell::new(clock.get()),
            })
        };
        let mut bufs = DrainBuffers::new();
        let (mut out, mut groups) = (Vec::new(), vec![Vec::new(); tracks.len()]);
        let mut track_samples: Vec<Vec<f32>> = vec![Vec::new(); tracks.len()];
        let base = Instant::now();
        for step in 1..=600u64 {
            let ms = step * 10;
            // Just after a session read (they come at 10 ms + n s): the worst case.
            if ms == 3_020 {
                let mut s = system.borrow_mut();
                s.0.push(proc(600, 100, "Zoom.exe"));
                s.1.push(active(600));
            }
            clock.set(step * 480);
            let now = base + Duration::from_millis(ms);
            if let Some(wanted) = router.wanted(now, &apps.desktop_pids(), false) {
                apps.reconcile(&wanted, &mut open, &mut bufs, &mut mixer);
            }
            assert!(!apps.drain(&mut bufs, &mut mixer));
            mixer.emit_until_split(frame_ticks(clock.get()), &mut out, &mut groups);
            out.clear();
            for (samples, chunks) in track_samples.iter_mut().zip(groups.iter_mut()) {
                for chunk in chunks.drain(..) {
                    samples.extend_from_slice(&chunk.samples);
                }
            }
        }

        assert_eq!(tracks, [TrackId::Game, TrackId::Discord, TrackId::Music]);
        let window = |samples: &[f32], from_ms: usize, to_ms: usize| -> Vec<f32> {
            samples[from_ms * 96..to_ms * 96].to_vec()
        };
        let tones = [GAME_HZ, DISCORD_HZ, MUSIC_HZ, LATE_HZ];
        for (track, own) in [
            (TrackId::Game, GAME_HZ),
            (TrackId::Discord, DISCORD_HZ),
            (TrackId::Music, MUSIC_HZ),
        ] {
            let samples = &track_samples[track.index()];
            assert!(
                samples.len().abs_diff(6 * 96_000) <= 4,
                "{track:?} covers the 6 s: {} samples",
                samples.len()
            );
            let early = window(samples, 1_000, 2_900);
            let powers = tones.map(|hz| tone_power(&early, hz));
            let own_power = tone_power(&early, own);
            println!("{track:?}: tone powers {powers:?}");
            assert!(own_power > 1e6, "{track:?} lacks its tone: {powers:?}");
            // A pure tone that is not there reads as leakage of the others (below 1e-6 of the
            // own tone); an app in a second track would read as loud as the own tone.
            for (hz, power) in tones.iter().zip(powers) {
                if *hz != own {
                    assert!(
                        power < own_power * 1e-4,
                        "{track:?} holds the {hz} Hz app too: {powers:?}"
                    );
                }
            }
        }
        // The late app is in Game only, from at most 2 s after its first sound.
        let game = &track_samples[TrackId::Game.index()];
        // 10 ms windows: the late tone reads about 3,600, the leakage of the game tone at
        // 700 Hz below 100.
        let onset_ms = (3_000..6_000)
            .step_by(10)
            .find(|&ms| tone_power(&window(game, ms, ms + 10), LATE_HZ) > 1_000.0)
            .expect("the late app reaches the Game track");
        println!("the late app starts in Game at {onset_ms} ms (its session started at 3020 ms)");
        assert!(
            onset_ms <= 3_020 + 2_000,
            "the late app came {onset_ms} ms in"
        );
        for (track, own) in [(TrackId::Discord, DISCORD_HZ), (TrackId::Music, MUSIC_HZ)] {
            let late = window(&track_samples[track.index()], 4_500, 5_900);
            assert!(
                tone_power(&late, LATE_HZ) < tone_power(&late, own) * 1e-4,
                "{track:?} holds the late app"
            );
        }
        // fn8 itself and the system sounds session are never attached.
        let attached: Vec<u32> = apps.attached().iter().map(|s| s.pid).collect();
        assert_eq!(attached, [400, 300, 220, 600]);
    }

    /// Result of one bounded live capture run.
    struct LiveRun {
        active_target: AudioTarget,
        fallback_reason: Option<String>,
        sources: Vec<SourceStatus>,
        start: Ticks,
        stop: Ticks,
        chunks: Vec<AudioChunk>,
    }

    /// Captures `target` for `duration` with the microphone, Discord and music off.
    /// `allow_process_loopback = false` forces the system loopback.
    fn live_run(target: AudioTarget, allow_process_loopback: bool, duration: Duration) -> LiveRun {
        let sink = Arc::new(CollectingSink::default());
        let sink_dyn: Arc<dyn AudioSink> = sink.clone();
        let start = qpc_now_ticks();
        let capture = AudioCapture::start_plan_internal(
            plan(target, false, false),
            sink_dyn,
            None,
            live_planner(),
            allow_process_loopback,
        )
        .expect("capture must start");
        thread::sleep(duration);
        let active_target = capture.active_target();
        let fallback_reason = capture.fallback_reason().map(str::to_owned);
        let sources = capture.sources();
        capture.stop();
        let stop = qpc_now_ticks();
        LiveRun {
            active_target,
            fallback_reason,
            sources,
            start,
            stop,
            chunks: sink.take_chunks(),
        }
    }

    /// QPC duration of `frames` at [`SAMPLE_RATE`].
    fn frames_to_ticks(frames: usize) -> Ticks {
        Ticks((frames as i128 * Ticks::PER_SECOND as i128 / SAMPLE_RATE as i128) as i64)
    }

    /// Fails unless `run` is one continuous 48 kHz stereo stream on the QPC clock:
    /// increasing times, no hole or overlap above 2 ms between chunks, first and last
    /// sample within 150 ms of the start and stop calls, and a frame count within 1%
    /// of `expected_frames`.
    fn assert_continuous_stream(name: &str, run: &LiveRun, expected_frames: usize) {
        let chunks = &run.chunks;
        assert!(!chunks.is_empty(), "{name}: no chunks arrived");
        for chunk in chunks {
            assert_eq!(chunk.sample_rate, SAMPLE_RATE);
            assert_eq!(chunk.channels, CHANNELS);
            assert!(chunk.frames() > 0);
            assert!(chunk.samples.iter().all(|s| s.is_finite()));
        }

        let mut max_boundary_error = Ticks::ZERO;
        for pair in chunks.windows(2) {
            assert!(
                pair[0].time < pair[1].time,
                "{name}: times must increase: {:?} then {:?}",
                pair[0].time,
                pair[1].time
            );
            let prev_end = pair[0].time + frames_to_ticks(pair[0].frames());
            let error = Ticks((pair[1].time - prev_end).0.abs());
            max_boundary_error = max_boundary_error.max(error);
        }
        assert!(
            max_boundary_error <= crate::silence::DEFAULT_MIN_SILENCE_GAP,
            "{name}: hole or overlap of {max_boundary_error:?} between chunks"
        );

        let edge_limit = Ticks::from_millis(150);
        let first = chunks[0].time;
        let last = chunks.last().unwrap();
        let end = last.time + frames_to_ticks(last.frames());
        let start_error = Ticks((first - run.start).0.abs());
        let stop_error = Ticks((run.stop - end).0.abs());
        assert!(
            start_error <= edge_limit,
            "{name}: first sample {start_error:?} away from start, not on the QPC clock"
        );
        assert!(
            stop_error <= edge_limit,
            "{name}: last sample {stop_error:?} away from stop"
        );

        let total_frames: usize = chunks.iter().map(AudioChunk::frames).sum();
        let diff = total_frames.abs_diff(expected_frames);
        let audible_chunks = chunks
            .iter()
            .filter(|c| c.samples.iter().any(|&s| s != 0.0))
            .count();
        println!(
            "{name}: chunks={} audible_chunks={audible_chunks} frames={total_frames} \
             expected={expected_frames} diff={diff} ({:.3}%) max_boundary_error={max_boundary_error:?} \
             start_error={start_error:?} stop_error={stop_error:?}",
            chunks.len(),
            diff as f64 * 100.0 / expected_frames as f64,
        );
        assert!(
            diff <= expected_frames / 100,
            "{name}: frame count {total_frames} outside 1% of {expected_frames}"
        );
    }

    /// A planner that attaches what `sources` returns, at every call.
    struct FnPlanner<F>(F);

    impl<F: FnMut() -> Vec<AppSource>> AppPlanner for FnPlanner<F> {
        fn wanted(&mut self, _now: Instant, _keep: &[u32], _force: bool) -> Option<Vec<AppSource>> {
            Some((self.0)())
        }
    }

    fn fn_planner(sources: impl FnMut() -> Vec<AppSource> + Send + 'static) -> PlannerFactory {
        Box::new(move |_rules| Box::new(FnPlanner(sources)))
    }

    #[test]
    #[ignore = "touches live Windows WASAPI audio"]
    fn live_system_loopback() {
        let run = live_run(AudioTarget::System, false, Duration::from_secs(3));
        assert_eq!(run.active_target, AudioTarget::System);
        assert_eq!(run.sources.len(), 1);
        assert_eq!(run.sources[0].kind, SourceKind::System);
        assert!(run.sources[0].attached);
        assert_eq!(
            run.sources[0].detail, run.fallback_reason,
            "the source names why there is no process loopback"
        );
        assert_continuous_stream("live_system_loopback", &run, 3 * SAMPLE_RATE as usize);
    }

    #[test]
    #[ignore = "touches live Windows WASAPI audio"]
    fn live_process_loopback_self() {
        let pid = std::process::id();
        let run = live_run(AudioTarget::Process(pid), true, Duration::from_secs(2));
        assert_eq!(
            run.active_target,
            AudioTarget::Process(pid),
            "process loopback of own PID fell back: {:?}",
            run.fallback_reason
        );
        assert!(run.fallback_reason.is_none());
        assert_eq!(run.sources.len(), 1);
        assert_eq!(run.sources[0].kind, SourceKind::Game);
        assert_eq!(run.sources[0].pid, Some(pid));
        assert!(run.sources[0].attached);
        assert_continuous_stream("live_process_loopback_self", &run, 2 * SAMPLE_RATE as usize);
    }

    #[test]
    #[ignore = "touches live Windows WASAPI audio"]
    fn live_plan_two_process_sources() {
        let own_pid = std::process::id();
        let plan = plan(AudioTarget::Process(own_pid), true, false);
        let sink = Arc::new(CollectingSink::default());
        let sink_dyn: Arc<dyn AudioSink> = sink.clone();
        // The planner gives this process as a second (Discord) source: the routing rules
        // would leave it out, because it is the game.
        let planner =
            fn_planner(move || vec![app(own_pid, "self-secondary.exe", TrackId::Discord)]);

        let start = qpc_now_ticks();
        let tracks = Arc::new(CollectingTracks::default());
        let capture =
            AudioCapture::start_plan_internal(plan, sink_dyn, Some(tracks.clone()), planner, true)
                .expect("two-source plan must start");
        assert_eq!(capture.tracks(), [TrackId::Game, TrackId::Discord]);
        thread::sleep(Duration::from_secs(2));
        let active_target = capture.active_target();
        let fallback_reason = capture.fallback_reason().map(str::to_owned);
        let sources = capture.sources();
        capture.stop();
        let stop = qpc_now_ticks();

        let run = LiveRun {
            active_target,
            fallback_reason,
            sources,
            start,
            stop,
            chunks: sink.take_chunks(),
        };

        assert_eq!(
            run.active_target,
            AudioTarget::Process(own_pid),
            "primary process loopback fell back: {:?}",
            run.fallback_reason
        );
        assert!(run.fallback_reason.is_none());
        println!("live_plan_two_process_sources: sources={:?}", run.sources);
        assert_eq!(run.sources.len(), 2, "expected primary + secondary sources");
        assert!(
            run.sources
                .iter()
                .all(|s| s.attached && s.pid == Some(own_pid)),
            "both sources must be attached to own PID {own_pid}: {:?}",
            run.sources
        );
        assert_continuous_stream(
            "live_plan_two_process_sources",
            &run,
            2 * SAMPLE_RATE as usize,
        );
        // Each track has a chunk with the same time and length as each mix chunk.
        let track_chunks = std::mem::take(&mut *tracks.chunks.lock().unwrap());
        for id in [TrackId::Game, TrackId::Discord] {
            let mine: Vec<&AudioChunk> = track_chunks
                .iter()
                .filter(|(t, _)| *t == id)
                .map(|(_, c)| c)
                .collect();
            assert_eq!(mine.len(), run.chunks.len(), "{id:?} chunk count");
            for (track, mix) in mine.iter().zip(&run.chunks) {
                assert_eq!(track.time, mix.time);
                assert_eq!(track.frames(), mix.frames());
                assert_eq!(track.channels, id.channels());
            }
        }
    }

    #[test]
    #[ignore = "touches live Windows WASAPI audio"]
    fn live_plan_dynamic_attach_and_drop() {
        let own_pid = std::process::id();
        let plan = plan(AudioTarget::Process(own_pid), true, false);
        let sink = Arc::new(CollectingSink::default());
        let sink_dyn: Arc<dyn AudioSink> = sink.clone();

        let secondary_visible = Arc::new(AtomicBool::new(false));
        let planner_visible = Arc::clone(&secondary_visible);
        let planner = fn_planner(move || {
            if planner_visible.load(Ordering::Acquire) {
                vec![app(own_pid, "dynamic-secondary.exe", TrackId::Discord)]
            } else {
                Vec::new()
            }
        });

        let start = qpc_now_ticks();
        let capture = AudioCapture::start_plan_internal(plan, sink_dyn, None, planner, true)
            .expect("dynamic plan must start");
        let active_start = qpc_now_ticks();

        // Phase 1: secondary not running yet -> waiting Discord entry.
        let initial = capture.sources();
        assert!(
            initial
                .iter()
                .any(|s| s.kind == SourceKind::Discord && !s.attached),
            "expected waiting Discord entry initially: {initial:?}"
        );

        // Phase 2: secondary starts -> attaches on rescan.
        secondary_visible.store(true, Ordering::Release);
        let attach_deadline = Instant::now() + Duration::from_secs(2);
        let mut attached = false;
        while Instant::now() < attach_deadline {
            if capture
                .sources()
                .iter()
                .any(|s| s.kind == SourceKind::Discord && s.attached && s.pid == Some(own_pid))
            {
                attached = true;
                break;
            }
            thread::sleep(Duration::from_millis(30));
        }
        assert!(attached, "secondary source must attach dynamically");

        thread::sleep(Duration::from_millis(300));

        // Phase 3: secondary exits -> detaches on rescan.
        secondary_visible.store(false, Ordering::Release);
        let detach_deadline = Instant::now() + Duration::from_secs(2);
        let mut detached = false;
        while Instant::now() < detach_deadline {
            if capture
                .sources()
                .iter()
                .all(|s| s.kind != SourceKind::Discord || !s.attached)
            {
                detached = true;
                break;
            }
            thread::sleep(Duration::from_millis(30));
        }
        assert!(detached, "secondary source must detach dynamically");

        thread::sleep(Duration::from_millis(300));
        let active_target = capture.active_target();
        let fallback_reason = capture.fallback_reason().map(str::to_owned);
        let sources = capture.sources();
        let active_stop = qpc_now_ticks();
        capture.stop();
        let stop = qpc_now_ticks();

        let elapsed_secs = (active_stop - active_start).as_secs_f64();
        let expected_frames = (elapsed_secs * SAMPLE_RATE as f64).round() as usize;
        let run = LiveRun {
            active_target,
            fallback_reason,
            sources,
            start,
            stop,
            chunks: sink.take_chunks(),
        };
        assert_continuous_stream("live_plan_dynamic_attach_and_drop", &run, expected_frames);
    }

    #[test]
    #[ignore = "touches live Windows WASAPI audio"]
    fn live_discord_attach() {
        let roots = find_running_discord_roots().expect("process enumeration must succeed");
        println!(
            "live_discord_attach: found {} Discord root(s): {:?}",
            roots.len(),
            roots
        );
        if roots.is_empty() {
            println!("skipped: Discord is not running");
            return;
        }

        let own_pid = std::process::id();
        let plan = plan(AudioTarget::Process(own_pid), true, false);
        let sink = Arc::new(CollectingSink::default());
        let sink_dyn: Arc<dyn AudioSink> = sink.clone();

        let start = qpc_now_ticks();
        let capture = AudioCapture::start_plan(&plan, sink_dyn).expect("plan must start");
        let active_start = qpc_now_ticks();

        let deadline = Instant::now() + Duration::from_secs(6);
        let mut attached_discord = Vec::new();
        while Instant::now() < deadline {
            let sources = capture.sources();
            attached_discord = sources
                .iter()
                .filter(|s| s.kind == SourceKind::Discord && s.attached)
                .cloned()
                .collect();
            if !attached_discord.is_empty() {
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }

        // Capture for at least 2 s total so we verify continuous mixed output too.
        let min_end = Instant::now() + Duration::from_secs(2);
        while Instant::now() < min_end {
            thread::sleep(Duration::from_millis(50));
        }

        let all_sources = capture.sources();
        let active_target = capture.active_target();
        let fallback_reason = capture.fallback_reason().map(str::to_owned);
        let active_stop = qpc_now_ticks();
        capture.stop();
        let stop = qpc_now_ticks();

        let chunks = sink.take_chunks();
        let total_frames: usize = chunks.iter().map(AudioChunk::frames).sum();
        let elapsed_secs = (active_stop - active_start).as_secs_f64();
        let expected_frames = (elapsed_secs * SAMPLE_RATE as f64).round() as usize;
        println!(
            "live_discord_attach: attached_discord={attached_discord:?} all_sources={all_sources:?} frames={total_frames}"
        );

        assert!(
            !attached_discord.is_empty(),
            "expected at least one Discord source attached within 6 s; sources={all_sources:?}"
        );
        let run = LiveRun {
            active_target,
            fallback_reason,
            sources: all_sources,
            start,
            stop,
            chunks,
        };
        assert_continuous_stream("live_discord_attach", &run, expected_frames);
    }

    /// Amplitude of the test tone: -120 dBFS, far below the noise floor of any DAC and
    /// amplifier, so nothing is audible on the owner's speakers.
    const TONE_AMPLITUDE: f32 = 1e-6;

    /// Renders a 500 Hz square wave at [`TONE_AMPLITUDE`] from this process to the default
    /// output for `duration`. Returns the QPC time just before the stream starts.
    fn render_inaudible_tone(duration: Duration) -> Ticks {
        let _com = ComGuard::init_mta().expect("COM");
        let mut client = AudioClient::new_default_device_client(Direction::Render).unwrap();
        let mode = StreamMode::EventsShared {
            autoconvert: true,
            buffer_duration_hns: LOOPBACK_BUFFER_DURATION_HNS,
        };
        client
            .initialize_client(
                &desired_stereo_float_format(CHANNELS),
                Direction::Render,
                mode,
                None,
            )
            .unwrap();
        let event = client.set_get_eventhandle().unwrap();
        let render = client.get_audiorenderclient().unwrap();
        let mut bytes = Vec::new();
        let mut frame_index = 0_u64;
        let start = qpc_now_ticks();
        client.start_stream().unwrap();
        let deadline = std::time::Instant::now() + duration;
        while std::time::Instant::now() < deadline {
            let frames = client.get_available_space_in_frames().unwrap();
            if frames > 0 {
                bytes.clear();
                for _ in 0..frames {
                    // 48 frames per half period: 500 Hz at 48 kHz.
                    let sample = if (frame_index / 48).is_multiple_of(2) {
                        TONE_AMPLITUDE
                    } else {
                        -TONE_AMPLITUDE
                    };
                    frame_index += 1;
                    for _ in 0..CHANNELS {
                        bytes.extend_from_slice(&sample.to_le_bytes());
                    }
                }
                render.write_to_device(&bytes, None).unwrap();
            }
            let _ = event.wait_for_event(100);
        }
        client.stop_stream().unwrap();
        start
    }

    /// Proves that real process loopback packets (not only silence fill) carry QPC times:
    /// this process plays an inaudible tone from 300 ms to 1,300 ms of a 2 s capture.
    ///
    /// It renders to the owner's default output device and adds a session to the Volume
    /// Mixer, so it runs only when the owner sets `FN8_ALLOW_AUDIO_RENDER=1`.
    #[test]
    #[ignore = "renders to the live default audio output; needs FN8_ALLOW_AUDIO_RENDER=1"]
    fn live_process_loopback_self_tone_is_on_qpc_clock() {
        if std::env::var("FN8_ALLOW_AUDIO_RENDER").as_deref() != Ok("1") {
            eprintln!("skipped: set FN8_ALLOW_AUDIO_RENDER=1 to render the inaudible test tone");
            return;
        }
        let pid = std::process::id();
        let tone = thread::spawn(|| {
            thread::sleep(Duration::from_millis(300));
            render_inaudible_tone(Duration::from_secs(1))
        });
        let run = live_run(AudioTarget::Process(pid), true, Duration::from_secs(2));
        let tone_start = tone.join().expect("tone thread");
        assert_eq!(run.active_target, AudioTarget::Process(pid));
        assert_continuous_stream("live_tone", &run, 2 * SAMPLE_RATE as usize);

        let audible: Vec<&AudioChunk> = run
            .chunks
            .iter()
            .filter(|c| c.samples.iter().any(|&s| s != 0.0))
            .collect();
        let first = audible
            .first()
            .expect("the tone must reach process loopback");
        let peak = audible
            .iter()
            .flat_map(|c| c.samples.iter())
            .fold(0.0_f32, |m, s| m.max(s.abs()));
        let audible_frames: usize = audible.iter().map(|c| c.frames()).sum();
        let onset_error = first.time - tone_start;
        println!(
            "live_tone: onset_error={onset_error:?} audible_frames={audible_frames} peak={peak:e}"
        );
        assert!(
            peak <= TONE_AMPLITUDE * 2.0,
            "only this process's tone may be captured, peak {peak}"
        );
        assert!(
            onset_error >= Ticks::from_millis(-20) && onset_error <= Ticks::from_millis(150),
            "first tone packet is {onset_error:?} from the render start, not on the QPC clock"
        );
        let tone_frames = SAMPLE_RATE as usize;
        assert!(
            audible_frames.abs_diff(tone_frames) <= tone_frames / 10,
            "captured {audible_frames} tone frames, expected {tone_frames} within 10%"
        );
    }

    #[test]
    #[ignore = "touches live Windows WASAPI audio"]
    fn live_process_loopback_missing_pid_records_each_app() {
        let missing_pid = find_nonexistent_pid();
        let run = live_run(
            AudioTarget::Process(missing_pid),
            true,
            Duration::from_secs(1),
        );
        assert_eq!(run.active_target, AudioTarget::System);
        let reason = run
            .fallback_reason
            .as_deref()
            .expect("a fallback must report a reason");
        println!("live_process_loopback_missing_pid_records_each_app: reason={reason}");
        assert!(reason.contains(&missing_pid.to_string()));
        assert!(
            run.sources
                .iter()
                .all(|s| s.kind == SourceKind::App && s.pid != Some(std::process::id())),
            "only the apps of a Desktop clip: {} sources",
            run.sources.len()
        );
        assert_continuous_stream("live_fallback", &run, SAMPLE_RATE as usize);
    }

    /// Acceptance 7: process loopback of each running music app root and each app with an
    /// audio session, for 3 s. Prints counts, scan times and levels by executable name only.
    #[test]
    #[ignore = "touches live Windows WASAPI audio"]
    fn live_music_and_session_apps() {
        let _com = ComGuard::init_mta().expect("COM");
        let mut view = LiveView::new();
        let timed = |f: &mut dyn FnMut()| {
            let t = Instant::now();
            f();
            t.elapsed()
        };
        let mut processes = Vec::new();
        let process_scan = timed(&mut || processes = view.processes());
        let mut sessions = Vec::new();
        let first_session_read = timed(&mut || sessions = view.sessions());
        let session_read = timed(&mut || sessions = view.sessions());
        let rules = RouteRules {
            game_pid: None,
            discord: true,
            music: true,
            desktop: true,
            own_pid: std::process::id(),
        };
        let mut sources = Vec::new();
        let routing = timed(&mut || sources = route_sources(&processes, &sessions, &[], &rules));
        let count = |track| sources.iter().filter(|s| s.track == track).count();
        println!(
            "processes {}, sessions {} ({} active); attach: Game {}, Discord {}, Music {}",
            processes.len(),
            sessions.len(),
            sessions.iter().filter(|s| s.active).count(),
            count(TrackId::Game),
            count(TrackId::Discord),
            count(TrackId::Music),
        );
        println!(
            "process scan {process_scan:?}, first session read {first_session_read:?}, \
             next session read {session_read:?}, routing {routing:?}"
        );

        let mut opened = Vec::new();
        let mut slowest_open = Duration::ZERO;
        let opening = Instant::now();
        for source in &sources {
            let t = Instant::now();
            match open_and_start_process_loopback(source.pid) {
                Ok(stream) => opened.push((source, stream)),
                Err(err) => println!("{} ({:?}): not attached: {err}", source.exe, source.track),
            }
            slowest_open = slowest_open.max(t.elapsed());
        }
        println!(
            "opened {} of {} loopback streams in {:?} (slowest {slowest_open:?})",
            opened.len(),
            sources.len(),
            opening.elapsed()
        );
        let channels = vec![CHANNELS; opened.len()];
        let start = qpc_now_ticks();
        let mut mixer = MultiStreamMixer::with_groups(SAMPLE_RATE, CHANNELS, start, &channels);
        let ids: Vec<StreamId> = (0..opened.len())
            .map(|g| mixer.add_stream_to_group(g))
            .collect();
        let mut bufs = DrainBuffers::new();
        let (mut out, mut groups) = (Vec::new(), vec![Vec::new(); opened.len()]);
        let mut levels = vec![(0.0f64, 0usize, 0.0f32); opened.len()];
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
            for ((_, stream), &id) in opened.iter().zip(&ids) {
                assert!(stream.drain(id, "live", &mut bufs, &mut mixer).is_some());
            }
            mixer.emit_until_split(qpc_now_ticks() - REALTIME_MIX_LAG, &mut out, &mut groups);
            out.clear();
            for (level, chunks) in levels.iter_mut().zip(groups.iter_mut()) {
                for chunk in chunks.drain(..) {
                    for &s in &chunk.samples {
                        level.0 += f64::from(s) * f64::from(s);
                        level.1 += 1;
                        level.2 = level.2.max(s.abs());
                    }
                }
            }
        }
        for ((source, stream), (sum, n, peak)) in opened.iter().zip(levels) {
            stream.stop();
            let db = |x: f64| if x > 0.0 { 10.0 * x.log10() } else { -96.0 };
            println!(
                "{} ({:?}): rms {:.1} dBFS, peak {:.1} dBFS, {:.2} s",
                source.exe,
                source.track,
                db(sum / n.max(1) as f64),
                db(f64::from(peak) * f64::from(peak)),
                n as f64 / f64::from(SAMPLE_RATE) / f64::from(CHANNELS),
            );
            assert!(n > 0, "{} gave no sound frames at all", source.exe);
        }
    }
}
