//! WASAPI process loopback (game and Discord), system loopback fallback, and optional microphone capture.

use std::collections::HashSet;
use std::mem::size_of;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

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

use crate::device::{MicEndpoint, choose_input_device, endpoint_name, enumerate_input_devices};
use crate::discord::{DiscordRoot, find_running_discord_roots};
use crate::mixer::{MultiStreamMixer, StreamId};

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

/// Interval between rescans for newly started or exited Discord root processes.
const DISCORD_RESCAN_INTERVAL: Duration = Duration::from_secs(5);

/// Audio source target for [`AudioCapture::start`] and [`AudioPlan::primary`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AudioTarget {
    /// Capture only the audio of `pid` and its child processes via WASAPI process loopback.
    /// If process loopback fails, [`AudioCapture`] falls back to [`AudioTarget::System`].
    Process(u32),
    /// Capture all system audio from the default output endpoint.
    System,
}

/// Multi-source capture plan passed to [`AudioCapture::start_plan`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioPlan {
    /// Primary audio source: a game process tree or all system audio.
    pub primary: AudioTarget,
    /// Capture running Discord desktop clients (`Discord.exe`, `DiscordPTB.exe`,
    /// `DiscordCanary.exe`) via process loopback and mix them into the output.
    ///
    /// Ignored when `primary` is [`AudioTarget::System`] (or falls back to it),
    /// because system loopback already contains Discord audio.
    pub discord_voice: bool,
    /// Mix a Windows capture device (microphone) into the output.
    pub microphone: bool,
    /// Endpoint ID of the microphone (see [`crate::InputDevice::id`]). `None` = the Windows
    /// default input device, which follows a change of the default. A device that is not
    /// active at the start records the default device instead
    /// ([`AudioCapture::missing_microphone`]).
    pub microphone_device: Option<String>,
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
    /// System-wide output loopback (`AudioTarget::System`, requested or fallback).
    System,
    /// Discord voice client process loopback (`Discord.exe`, `DiscordPTB.exe`, `DiscordCanary.exe`).
    Discord,
    /// Microphone: the chosen capture device or the Windows default input device.
    Microphone,
}

/// Current attachment state of one audio source in [`AudioCapture::sources`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceStatus {
    /// Role of this source in the mix.
    pub kind: SourceKind,
    /// Process ID for process-loopback sources, or `None` for system audio,
    /// microphone, or a waiting Discord slot when no Discord process runs.
    pub pid: Option<u32>,
    /// Optional executable or source label (for example `"Discord.exe"` or `"DiscordPTB.exe"`).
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

/// Returns `true` when Discord process loopback should be active for `plan`
/// given the `active_primary` target actually opened.
///
/// With `primary = System` (or when `Process(pid)` falls back to `System`),
/// system audio already contains Discord, so Discord process loopback is ignored.
pub fn should_capture_discord(plan: &AudioPlan, active_primary: AudioTarget) -> bool {
    plan.discord_voice
        && !matches!(plan.primary, AudioTarget::System)
        && !matches!(active_primary, AudioTarget::System)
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

/// Selects `Process(pid)` when `open_process` succeeds, or falls back to `System` and
/// records the failure reason when `open_process` returns an error.
fn open_with_fallback<T, EProc, ESys>(
    target: AudioTarget,
    open_process: impl FnOnce(u32) -> Result<T, EProc>,
    open_system: impl FnOnce() -> Result<T, ESys>,
) -> Result<(T, AudioTarget, Option<String>), ESys>
where
    EProc: std::fmt::Display,
{
    match target {
        AudioTarget::System => {
            let stream = open_system()?;
            Ok((stream, AudioTarget::System, None))
        }
        AudioTarget::Process(pid) => match open_process(pid) {
            Ok(stream) => Ok((stream, AudioTarget::Process(pid), None)),
            Err(reason) => {
                let reason_text = reason.to_string();
                tracing::warn!(
                    pid,
                    reason = %reason_text,
                    "process loopback unavailable; falling back to system loopback"
                );
                let stream = open_system()?;
                Ok((stream, AudioTarget::System, Some(reason_text)))
            }
        },
    }
}

struct OpenWasapiStream {
    client: AudioClient,
    capture: AudioCaptureClient,
    event: WasapiHandle,
    channels: u16,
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

/// Opens and starts the microphone stream on `endpoint`.
fn open_microphone_stream(endpoint: &MicEndpoint) -> Result<OpenWasapiStream, String> {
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

/// Drains all queued packets from `stream` into `mixer` under `stream_id`.
///
/// Returns `false` when WASAPI reports a read/query error on the stream.
fn drain_stream_packets(
    stream: &OpenWasapiStream,
    stream_id: StreamId,
    label: &str,
    raw_buf: &mut Vec<u8>,
    decoded_buf: &mut Vec<f32>,
    mixer: &mut MultiStreamMixer,
) -> bool {
    let bytes_per_frame = stream.channels as usize * BYTES_PER_SAMPLE;
    loop {
        let next_frames = match stream.capture.get_next_packet_size() {
            Ok(Some(n)) if n > 0 => n as usize,
            Ok(_) => return true,
            Err(err) => {
                tracing::warn!(source = label, "WASAPI packet query error: {err}");
                return false;
            }
        };
        let min_bytes = next_frames * bytes_per_frame;
        if raw_buf.len() < min_bytes {
            raw_buf.resize(min_bytes, 0);
        }
        match stream.capture.read_from_device(raw_buf) {
            Ok((frames_read, info)) if frames_read > 0 => {
                let sample_count = frames_read as usize * stream.channels as usize;
                if info.flags.silent {
                    decoded_buf.clear();
                    decoded_buf.resize(sample_count, 0.0);
                } else {
                    let valid_bytes = frames_read as usize * bytes_per_frame;
                    decode_f32_le(&raw_buf[..valid_bytes], decoded_buf);
                }

                let pkt_time = packet_time(&info).unwrap_or_else(|| {
                    mixer
                        .stream_next_time(stream_id)
                        .unwrap_or_else(qpc_now_ticks)
                });
                mixer.push_samples(stream_id, pkt_time, decoded_buf, stream.channels);
            }
            Ok(_) => return true,
            Err(err) => {
                tracing::warn!(source = label, "WASAPI read error: {err}");
                return false;
            }
        }
    }
}

struct ActiveDiscordStream {
    pid: u32,
    exe: String,
    stream: OpenWasapiStream,
    stream_id: StreamId,
    failed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct FailedDiscordRoot {
    pid: u32,
    exe: String,
    error: String,
}

fn build_source_statuses(
    plan: &AudioPlan,
    active_target: AudioTarget,
    fallback_reason: Option<&str>,
    attached_discord: &[(u32, String)],
    failed_discord: &[FailedDiscordRoot],
    mic_state: Option<Result<(), &str>>,
) -> Vec<SourceStatus> {
    let mut out = Vec::new();

    match active_target {
        AudioTarget::Process(pid) => out.push(SourceStatus {
            kind: SourceKind::Game,
            pid: Some(pid),
            name: None,
            attached: true,
            detail: None,
        }),
        AudioTarget::System => out.push(SourceStatus {
            kind: SourceKind::System,
            pid: None,
            name: None,
            attached: true,
            detail: fallback_reason.map(str::to_owned),
        }),
    }

    if should_capture_discord(plan, active_target) {
        if attached_discord.is_empty() && failed_discord.is_empty() {
            out.push(SourceStatus {
                kind: SourceKind::Discord,
                pid: None,
                name: None,
                attached: false,
                detail: Some("Discord is not running".to_owned()),
            });
        } else {
            for (pid, exe) in attached_discord {
                out.push(SourceStatus {
                    kind: SourceKind::Discord,
                    pid: Some(*pid),
                    name: Some(exe.clone()),
                    attached: true,
                    detail: None,
                });
            }
            for failed in failed_discord {
                out.push(SourceStatus {
                    kind: SourceKind::Discord,
                    pid: Some(failed.pid),
                    name: Some(failed.exe.clone()),
                    attached: false,
                    detail: Some(failed.error.clone()),
                });
            }
        }
    }

    if let Some(mic) = mic_state {
        match mic {
            Ok(()) => out.push(SourceStatus {
                kind: SourceKind::Microphone,
                pid: None,
                name: None,
                attached: true,
                detail: None,
            }),
            Err(err) => out.push(SourceStatus {
                kind: SourceKind::Microphone,
                pid: None,
                name: None,
                attached: false,
                detail: Some(err.to_owned()),
            }),
        }
    }

    out
}

type DiscordScanner = Box<dyn FnMut() -> Vec<DiscordRoot> + Send>;

fn default_discord_scanner() -> DiscordScanner {
    Box::new(|| match find_running_discord_roots() {
        Ok(roots) => roots,
        Err(err) => {
            tracing::warn!("failed to enumerate processes for Discord scan: {err}");
            Vec::new()
        }
    })
}

fn open_and_start_process_loopback(pid: u32) -> Result<OpenWasapiStream, String> {
    let stream = open_process_loopback_stream(pid)?;
    stream
        .client
        .start_stream()
        .map_err(|e| format!("process loopback start failed for PID {pid}: {e}"))?;
    Ok(stream)
}

#[allow(clippy::too_many_arguments)]
fn reconcile_discord_sources(
    scanner: &mut DiscordScanner,
    exclude_pid: Option<u32>,
    discord_streams: &mut Vec<ActiveDiscordStream>,
    failed_discord: &mut Vec<FailedDiscordRoot>,
    mixer: &mut MultiStreamMixer,
    discord_group: Option<usize>,
    raw_buf: &mut Vec<u8>,
    decoded_buf: &mut Vec<f32>,
) {
    let mut desired = scanner();
    if let Some(primary_pid) = exclude_pid {
        desired.retain(|root| root.pid != primary_pid);
    }

    let desired_pids: HashSet<u32> = desired.iter().map(|r| r.pid).collect();

    // Detach streams whose process exited or whose WASAPI stream failed.
    let mut i = 0;
    while i < discord_streams.len() {
        let should_drop = discord_streams[i].failed
            || !desired_pids.contains(&discord_streams[i].pid)
            || verify_process_alive(discord_streams[i].pid).is_err();
        if should_drop {
            let entry = discord_streams.remove(i);
            let _ = entry.stream.client.stop_stream();
            if !entry.failed {
                let _ = drain_stream_packets(
                    &entry.stream,
                    entry.stream_id,
                    &entry.exe,
                    raw_buf,
                    decoded_buf,
                    mixer,
                );
            }
            mixer.remove_stream(entry.stream_id);
            tracing::info!(
                pid = entry.pid,
                exe = %entry.exe,
                "detached Discord audio source"
            );
        } else {
            i += 1;
        }
    }

    // Attach newly discovered Discord root processes.
    failed_discord.clear();
    for root in desired {
        if discord_streams.iter().any(|s| s.pid == root.pid) {
            continue;
        }
        match open_and_start_process_loopback(root.pid) {
            Ok(stream) => {
                let stream_id = add_stream(mixer, discord_group);
                tracing::info!(
                    pid = root.pid,
                    exe = %root.exe,
                    "attached Discord audio source"
                );
                discord_streams.push(ActiveDiscordStream {
                    pid: root.pid,
                    exe: root.exe,
                    stream,
                    stream_id,
                    failed: false,
                });
            }
            Err(err) => {
                tracing::warn!(
                    pid = root.pid,
                    exe = %root.exe,
                    error = %err,
                    "failed to attach Discord audio source"
                );
                failed_discord.push(FailedDiscordRoot {
                    pid: root.pid,
                    exe: root.exe,
                    error: err,
                });
            }
        }
    }
}

fn publish_statuses(
    shared: &Mutex<Vec<SourceStatus>>,
    plan: &AudioPlan,
    active_target: AudioTarget,
    fallback_reason: Option<&str>,
    discord_streams: &[ActiveDiscordStream],
    failed_discord: &[FailedDiscordRoot],
    mic_state: Option<Result<(), &str>>,
) {
    let attached_discord: Vec<(u32, String)> = discord_streams
        .iter()
        .map(|s| (s.pid, s.exe.clone()))
        .collect();
    let statuses = build_source_statuses(
        plan,
        active_target,
        fallback_reason,
        &attached_discord,
        failed_discord,
        mic_state,
    );
    if let Ok(mut guard) = shared.lock() {
        *guard = statuses;
    }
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

/// The tracks of a capture in file order: the primary source (the game, or system audio),
/// Discord voice when it is captured, the microphone when it opened. None without a
/// [`TrackSink`].
fn active_tracks(with_sink: bool, discord: bool, microphone: bool) -> Vec<TrackId> {
    if !with_sink {
        return Vec::new();
    }
    TrackId::ALL
        .into_iter()
        .filter(|id| match id {
            TrackId::Game => true,
            TrackId::Discord => discord,
            TrackId::Mic => microphone,
            TrackId::Music => false,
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
    active_target: AudioTarget,
    fallback_reason: Option<String>,
    missing_microphone: Option<String>,
    tracks: Vec<TrackId>,
}

/// Opens the microphone of `plan`: the chosen device, or the default device when none is
/// chosen or the chosen one is missing. Returns the stream or the error text, and the name
/// of a chosen device that is missing.
fn open_plan_microphone(plan: &AudioPlan) -> (Result<OpenWasapiStream, String>, Option<String>) {
    let (endpoint, mut missing) = resolve_microphone(plan.microphone_device.as_deref());
    let mut opened = open_microphone_stream(&endpoint);
    if let (Err(err), MicEndpoint::Device(id)) = (&opened, &endpoint) {
        // The device went away between the list and the open: record the default device.
        tracing::warn!(device = %id, "the chosen microphone does not open ({err}); using the default microphone");
        missing = Some(
            DeviceEnumerator::new()
                .map(|e| endpoint_name(&e, id))
                .unwrap_or_else(|_| id.clone()),
        );
        opened = open_microphone_stream(&MicEndpoint::Default);
    }
    if let Some(name) = &missing {
        tracing::warn!(device = %name, "the chosen microphone is missing; recording the default microphone");
    }
    (opened, missing)
}

#[allow(clippy::too_many_arguments)]
fn run_audio_worker(
    plan: AudioPlan,
    sink: Arc<dyn AudioSink>,
    track_sink: Option<Arc<dyn TrackSink>>,
    stop_flag: Arc<AtomicBool>,
    stop_event: Arc<EventHandle>,
    sources_state: Arc<Mutex<Vec<SourceStatus>>>,
    mut discord_scanner: DiscordScanner,
    exclude_primary_from_discord: bool,
    discord_rescan_interval: Duration,
    failed: Arc<AtomicBool>,
    startup_tx: mpsc::SyncSender<Result<StartupOutcome, AudioError>>,
) {
    // `_com` MUST remain the first binding so all COM interfaces drop before `CoUninitialize`.
    let _com = match ComGuard::init_mta() {
        Ok(guard) => guard,
        Err(err) => {
            let _ = startup_tx.send(Err(err));
            return;
        }
    };

    let (primary, active_target, fallback_reason) = match open_with_fallback(
        plan.primary,
        open_process_loopback_stream,
        open_system_loopback_stream,
    ) {
        Ok(opened) => opened,
        Err(err) => {
            let _ = startup_tx.send(Err(err));
            return;
        }
    };

    if let Err(err) = primary.client.start_stream() {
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

    let mut raw_buf = vec![0_u8; SAMPLE_RATE as usize * BYTES_PER_FRAME];
    let mut decoded_buf = Vec::with_capacity(SAMPLE_RATE as usize * CHANNELS as usize / 10);

    let discord_enabled = should_capture_discord(&plan, active_target);
    let exclude_pid = match active_target {
        AudioTarget::Process(pid) if exclude_primary_from_discord => Some(pid),
        _ => None,
    };

    let mut initial_discord_open: Vec<(u32, String, OpenWasapiStream)> = Vec::new();
    let mut failed_discord: Vec<FailedDiscordRoot> = Vec::new();

    if discord_enabled {
        let mut desired = discord_scanner();
        if let Some(primary_pid) = exclude_pid {
            desired.retain(|root| root.pid != primary_pid);
        }
        for root in desired {
            match open_and_start_process_loopback(root.pid) {
                Ok(stream) => {
                    tracing::info!(
                        pid = root.pid,
                        exe = %root.exe,
                        "attached Discord audio source"
                    );
                    initial_discord_open.push((root.pid, root.exe, stream));
                }
                Err(err) => {
                    tracing::warn!(
                        pid = root.pid,
                        exe = %root.exe,
                        error = %err,
                        "failed to attach Discord audio source"
                    );
                    failed_discord.push(FailedDiscordRoot {
                        pid: root.pid,
                        exe: root.exe,
                        error: err,
                    });
                }
            }
        }
    }
    let mut last_discord_scan = Instant::now();

    // Anchor the QPC timeline after all initial WASAPI streams are open and running,
    // right before returning from `start_plan`, so startup latency does not skew the
    // captured duration.
    let start_time = qpc_now_ticks();
    let tracks = active_tracks(track_sink.is_some(), discord_enabled, mic_stream.is_some());
    let group_channels: Vec<u16> = tracks.iter().map(|t| t.channels()).collect();
    let group_of = |id: TrackId| tracks.iter().position(|&t| t == id);
    let discord_group = group_of(TrackId::Discord);
    let mut mixer =
        MultiStreamMixer::with_groups(SAMPLE_RATE, CHANNELS, start_time, &group_channels);
    let primary_stream_id = add_stream(&mut mixer, group_of(TrackId::Game));
    let mic_stream_id = mic_stream
        .as_ref()
        .map(|_| add_stream(&mut mixer, group_of(TrackId::Mic)));
    let mut discord_streams: Vec<ActiveDiscordStream> = initial_discord_open
        .into_iter()
        .map(|(pid, exe, stream)| ActiveDiscordStream {
            pid,
            exe,
            stream,
            stream_id: add_stream(&mut mixer, discord_group),
            failed: false,
        })
        .collect();

    let mic_status = if !plan.microphone {
        None
    } else if mic_stream.is_some() {
        Some(Ok(()))
    } else {
        Some(Err(mic_error
            .as_deref()
            .unwrap_or("microphone unavailable")))
    };

    publish_statuses(
        &sources_state,
        &plan,
        active_target,
        fallback_reason.as_deref(),
        &discord_streams,
        &failed_discord,
        mic_status,
    );

    if startup_tx
        .send(Ok(StartupOutcome {
            active_target,
            fallback_reason: fallback_reason.clone(),
            missing_microphone,
            tracks: tracks.clone(),
        }))
        .is_err()
    {
        let _ = primary.client.stop_stream();
        if let Some(mic) = &mic_stream {
            let _ = mic.client.stop_stream();
        }
        for d in &discord_streams {
            let _ = d.stream.client.stop_stream();
        }
        return;
    }

    let mut out_chunks = Vec::with_capacity(8);
    let mut track_chunks: Vec<Vec<AudioChunk>> = vec![Vec::new(); tracks.len()];
    let mut wait_handles: Vec<HANDLE> = Vec::with_capacity(8);

    loop {
        wait_handles.clear();
        wait_handles.push(stop_event.raw());
        wait_handles.push(primary.event.as_handle());
        if let Some(mic) = &mic_stream {
            wait_handles.push(mic.event.as_handle());
        }
        for d in &discord_streams {
            if wait_handles.len() >= MAX_WAIT_HANDLES {
                break;
            }
            wait_handles.push(d.stream.event.as_handle());
        }

        // SAFETY: Every handle in `wait_handles` belongs to `stop_event` or an open WASAPI
        // stream kept alive for the entire call, and `1 <= wait_handles.len() <= 64`.
        let wait_result = unsafe { WaitForMultipleObjects(&wait_handles, false, WAIT_POLL_MS) };

        let stopping = wait_result == WAIT_OBJECT_0 || stop_flag.load(Ordering::Acquire);

        // A read error on the primary stream or the microphone (for example
        // `AUDCLNT_E_DEVICE_INVALIDATED` after the device was removed) does not heal by
        // itself. The owner of the capture sees it through `AudioCapture::has_failed` and
        // starts a new capture.
        if !drain_stream_packets(
            &primary,
            primary_stream_id,
            "primary",
            &mut raw_buf,
            &mut decoded_buf,
            &mut mixer,
        ) {
            failed.store(true, Ordering::Release);
        }

        if let (Some(mic), Some(mic_id)) = (&mic_stream, mic_stream_id)
            && !drain_stream_packets(
                mic,
                mic_id,
                "microphone",
                &mut raw_buf,
                &mut decoded_buf,
                &mut mixer,
            )
        {
            failed.store(true, Ordering::Release);
        }

        let mut any_discord_failed = false;
        for d in &mut discord_streams {
            if !drain_stream_packets(
                &d.stream,
                d.stream_id,
                &d.exe,
                &mut raw_buf,
                &mut decoded_buf,
                &mut mixer,
            ) {
                d.failed = true;
                any_discord_failed = true;
            }
        }

        if stopping {
            let stop_time = qpc_now_ticks();
            let _ = primary.client.stop_stream();
            if let Some(mic) = &mic_stream {
                let _ = mic.client.stop_stream();
            }
            for d in &discord_streams {
                let _ = d.stream.client.stop_stream();
            }

            let _ = drain_stream_packets(
                &primary,
                primary_stream_id,
                "primary",
                &mut raw_buf,
                &mut decoded_buf,
                &mut mixer,
            );
            if let (Some(mic), Some(mic_id)) = (&mic_stream, mic_stream_id) {
                let _ = drain_stream_packets(
                    mic,
                    mic_id,
                    "microphone",
                    &mut raw_buf,
                    &mut decoded_buf,
                    &mut mixer,
                );
            }
            for d in &discord_streams {
                if !d.failed {
                    let _ = drain_stream_packets(
                        &d.stream,
                        d.stream_id,
                        &d.exe,
                        &mut raw_buf,
                        &mut decoded_buf,
                        &mut mixer,
                    );
                }
            }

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

        if discord_enabled
            && (any_discord_failed || last_discord_scan.elapsed() >= discord_rescan_interval)
        {
            reconcile_discord_sources(
                &mut discord_scanner,
                exclude_pid,
                &mut discord_streams,
                &mut failed_discord,
                &mut mixer,
                discord_group,
                &mut raw_buf,
                &mut decoded_buf,
            );
            publish_statuses(
                &sources_state,
                &plan,
                active_target,
                fallback_reason.as_deref(),
                &discord_streams,
                &failed_discord,
                mic_status,
            );
            last_discord_scan = Instant::now();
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
    active_target: AudioTarget,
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
    ///   activation error), capture automatically falls back to [`AudioTarget::System`] and stores
    ///   the reason in [`AudioCapture::fallback_reason`].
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
                microphone,
                microphone_device: None,
            },
            sink,
        )
    }

    /// Starts multi-source audio capture according to `plan` and pushes mixed 48 kHz,
    /// 32-bit float, stereo [`AudioChunk`]s to `sink`.
    ///
    /// - Mixes the primary source, running Discord voice clients (`Discord.exe`,
    ///   `DiscordPTB.exe`, `DiscordCanary.exe`, rescanned every 5 s), and optional
    ///   microphone into one QPC-aligned track.
    /// - Ignores `plan.discord_voice` when `plan.primary` is [`AudioTarget::System`]
    ///   or falls back to it, because system loopback already contains Discord.
    /// - Opens the microphone `plan.microphone_device` by its endpoint ID, or the default
    ///   input device for `None`. A chosen device that is not active records the default
    ///   device: [`AudioCapture::missing_microphone`] gives its name.
    pub fn start_plan(plan: &AudioPlan, sink: Arc<dyn AudioSink>) -> Result<Self, AudioError> {
        Self::start_plan_internal(
            plan.clone(),
            sink,
            None,
            default_discord_scanner(),
            true,
            DISCORD_RESCAN_INTERVAL,
        )
    }

    /// Like [`AudioCapture::start_plan`], and pushes the sound of each source on its own into
    /// `tracks` (WP-A4): [`TrackId::Game`] (the primary source, also when it is system
    /// audio), [`TrackId::Discord`] (the sum of all Discord clients, while Discord voice is
    /// captured) and [`TrackId::Mic`] (mono, when the microphone opened). A track has
    /// chunks from the start of the capture to its stop, silence where its source gave no
    /// sound. [`AudioCapture::tracks`] lists the tracks.
    pub fn start_plan_with_tracks(
        plan: &AudioPlan,
        sink: Arc<dyn AudioSink>,
        tracks: Arc<dyn TrackSink>,
    ) -> Result<Self, AudioError> {
        Self::start_plan_internal(
            plan.clone(),
            sink,
            Some(tracks),
            default_discord_scanner(),
            true,
            DISCORD_RESCAN_INTERVAL,
        )
    }

    fn start_plan_internal(
        plan: AudioPlan,
        sink: Arc<dyn AudioSink>,
        track_sink: Option<Arc<dyn TrackSink>>,
        discord_scanner: DiscordScanner,
        exclude_primary_from_discord: bool,
        discord_rescan_interval: Duration,
    ) -> Result<Self, AudioError> {
        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_event = Arc::new(EventHandle::new_manual_reset()?);
        let sources_state = Arc::new(Mutex::new(Vec::new()));
        let failed = Arc::new(AtomicBool::new(false));
        let worker_failed = Arc::clone(&failed);
        let (startup_tx, startup_rx) = mpsc::sync_channel(1);

        let worker_stop_flag = Arc::clone(&stop_flag);
        let worker_stop_event = Arc::clone(&stop_event);
        let worker_sources = Arc::clone(&sources_state);
        let worker = thread::Builder::new()
            .name("fn8-audio".to_owned())
            .spawn(move || {
                run_audio_worker(
                    plan,
                    sink,
                    track_sink,
                    worker_stop_flag,
                    worker_stop_event,
                    worker_sources,
                    discord_scanner,
                    exclude_primary_from_discord,
                    discord_rescan_interval,
                    worker_failed,
                    startup_tx,
                );
            })
            .map_err(AudioError::ThreadSpawn)?;

        match startup_rx.recv() {
            Ok(Ok(outcome)) => Ok(Self {
                active_target: outcome.active_target,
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

    /// Returns the primary target actually being captured ([`AudioTarget::System`] if process loopback fell back).
    pub fn active_target(&self) -> AudioTarget {
        self.active_target
    }

    /// When [`AudioTarget::Process`] fell back to [`AudioTarget::System`], returns the reason.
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
    /// Includes the primary source, any Discord voice sources (or a waiting entry when
    /// `discord_voice` is active and no Discord client runs), and the microphone when enabled.
    pub fn sources(&self) -> Vec<SourceStatus> {
        self.sources_state
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    /// True after a read error on the primary stream or the microphone, for example when
    /// the device was removed. The stream does not recover: stop this capture and start a
    /// new one. Discord sources are not counted: the capture reattaches them by itself.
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
    fn fallback_helper_switches_to_system_and_preserves_reason() {
        let missing_pid = find_nonexistent_pid();
        let (stream_tag, active, reason) = open_with_fallback(
            AudioTarget::Process(missing_pid),
            |pid| -> Result<&'static str, String> {
                verify_process_alive(pid)?;
                Ok("process")
            },
            || -> Result<&'static str, &'static str> { Ok("system") },
        )
        .unwrap();

        assert_eq!(stream_tag, "system");
        assert_eq!(active, AudioTarget::System);
        let reason_str = reason.expect("fallback reason must be reported");
        assert!(!reason_str.is_empty());
        assert!(reason_str.contains(&missing_pid.to_string()));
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

    #[test]
    fn plan_rules_system_ignores_discord_voice() {
        let sys_plan = AudioPlan {
            primary: AudioTarget::System,
            discord_voice: true,
            microphone: false,
            microphone_device: None,
        };
        assert!(!should_capture_discord(&sys_plan, AudioTarget::System));

        let game_plan = AudioPlan {
            primary: AudioTarget::Process(4242),
            discord_voice: true,
            microphone: true,
            microphone_device: None,
        };
        assert!(should_capture_discord(
            &game_plan,
            AudioTarget::Process(4242)
        ));
        // If game process loopback falls back to System, system loopback already contains Discord.
        assert!(!should_capture_discord(&game_plan, AudioTarget::System));

        let discord_off = AudioPlan {
            primary: AudioTarget::Process(4242),
            discord_voice: false,
            microphone: false,
            microphone_device: None,
        };
        assert!(!should_capture_discord(
            &discord_off,
            AudioTarget::Process(4242)
        ));

        // Verify source status list omits Discord when System is active.
        let statuses = build_source_statuses(
            &sys_plan,
            AudioTarget::System,
            None,
            &[(999, "Discord.exe".to_owned())],
            &[],
            None,
        );
        assert_eq!(
            statuses,
            vec![SourceStatus {
                kind: SourceKind::System,
                pid: None,
                name: None,
                attached: true,
                detail: None,
            }]
        );
    }

    #[test]
    fn build_source_statuses_reports_game_discord_and_mic_states() {
        let plan = AudioPlan {
            primary: AudioTarget::Process(1000),
            discord_voice: true,
            microphone: true,
            microphone_device: None,
        };

        // Waiting for Discord + mic failed.
        let waiting = build_source_statuses(
            &plan,
            AudioTarget::Process(1000),
            None,
            &[],
            &[],
            Some(Err("no mic")),
        );
        assert_eq!(waiting.len(), 3);
        assert_eq!(waiting[0].kind, SourceKind::Game);
        assert_eq!(waiting[0].pid, Some(1000));
        assert!(waiting[0].attached);
        assert_eq!(waiting[1].kind, SourceKind::Discord);
        assert_eq!(waiting[1].pid, None);
        assert!(!waiting[1].attached);
        assert!(waiting[1].detail.is_some());
        assert_eq!(waiting[2].kind, SourceKind::Microphone);
        assert!(!waiting[2].attached);
        assert_eq!(waiting[2].detail.as_deref(), Some("no mic"));

        // Two attached Discord roots (Discord + DiscordPTB) + one failed + mic attached.
        let attached = build_source_statuses(
            &plan,
            AudioTarget::Process(1000),
            None,
            &[
                (2000, "Discord.exe".to_owned()),
                (3000, "DiscordPTB.exe".to_owned()),
            ],
            &[FailedDiscordRoot {
                pid: 4000,
                exe: "DiscordCanary.exe".to_owned(),
                error: "access error".to_owned(),
            }],
            Some(Ok(())),
        );
        assert_eq!(attached.len(), 5);
        assert!(attached[1].attached && attached[1].pid == Some(2000));
        assert!(attached[2].attached && attached[2].pid == Some(3000));
        assert!(!attached[3].attached && attached[3].pid == Some(4000));
        assert_eq!(attached[3].detail.as_deref(), Some("access error"));
        assert_eq!(attached[4].kind, SourceKind::Microphone);
        assert!(attached[4].attached);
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

    /// Captures `target` for `duration` with the microphone off.
    fn live_run(target: AudioTarget, duration: Duration) -> LiveRun {
        let sink = Arc::new(CollectingSink::default());
        let sink_dyn: Arc<dyn AudioSink> = sink.clone();
        let start = qpc_now_ticks();
        // `microphone = false`: the microphone is never opened.
        let capture = AudioCapture::start(target, false, sink_dyn).expect("capture must start");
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

    #[test]
    #[ignore = "touches live Windows WASAPI audio"]
    fn live_system_loopback() {
        let run = live_run(AudioTarget::System, Duration::from_secs(3));
        assert_eq!(run.active_target, AudioTarget::System);
        assert!(run.fallback_reason.is_none());
        assert_eq!(run.sources.len(), 1);
        assert_eq!(run.sources[0].kind, SourceKind::System);
        assert!(run.sources[0].attached);
        assert_continuous_stream("live_system_loopback", &run, 3 * SAMPLE_RATE as usize);
    }

    #[test]
    #[ignore = "touches live Windows WASAPI audio"]
    fn live_process_loopback_self() {
        let pid = std::process::id();
        let run = live_run(AudioTarget::Process(pid), Duration::from_secs(2));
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
        let plan = AudioPlan {
            primary: AudioTarget::Process(own_pid),
            discord_voice: true,
            // `microphone = false`: the microphone is never opened.
            microphone: false,
            microphone_device: None,
        };
        let sink = Arc::new(CollectingSink::default());
        let sink_dyn: Arc<dyn AudioSink> = sink.clone();
        let scanner: DiscordScanner = Box::new(move || {
            vec![DiscordRoot {
                pid: own_pid,
                exe: "self-secondary.exe".to_owned(),
            }]
        });

        let start = qpc_now_ticks();
        let tracks = Arc::new(CollectingTracks::default());
        let capture = AudioCapture::start_plan_internal(
            plan,
            sink_dyn,
            Some(tracks.clone()),
            scanner,
            false,
            DISCORD_RESCAN_INTERVAL,
        )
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
        let plan = AudioPlan {
            primary: AudioTarget::Process(own_pid),
            discord_voice: true,
            // `microphone = false`: the microphone is never opened.
            microphone: false,
            microphone_device: None,
        };
        let sink = Arc::new(CollectingSink::default());
        let sink_dyn: Arc<dyn AudioSink> = sink.clone();

        let secondary_visible = Arc::new(AtomicBool::new(false));
        let scanner_visible = Arc::clone(&secondary_visible);
        let scanner: DiscordScanner = Box::new(move || {
            if scanner_visible.load(Ordering::Acquire) {
                vec![DiscordRoot {
                    pid: own_pid,
                    exe: "dynamic-secondary.exe".to_owned(),
                }]
            } else {
                Vec::new()
            }
        });

        let start = qpc_now_ticks();
        let capture = AudioCapture::start_plan_internal(
            plan,
            sink_dyn,
            None,
            scanner,
            false,
            Duration::from_millis(150),
        )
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
        let plan = AudioPlan {
            primary: AudioTarget::Process(own_pid),
            discord_voice: true,
            // `microphone = false`: the microphone is never opened.
            microphone: false,
            microphone_device: None,
        };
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
        let run = live_run(AudioTarget::Process(pid), Duration::from_secs(2));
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
    fn live_process_loopback_missing_pid_falls_back_to_system() {
        let missing_pid = find_nonexistent_pid();
        let run = live_run(AudioTarget::Process(missing_pid), Duration::from_secs(1));
        assert_eq!(run.active_target, AudioTarget::System);
        let reason = run
            .fallback_reason
            .as_deref()
            .expect("a fallback must report a reason");
        println!("live_process_loopback_missing_pid_falls_back_to_system: reason={reason}");
        assert!(reason.contains(&missing_pid.to_string()));
        assert_eq!(run.sources.len(), 1);
        assert_eq!(run.sources[0].kind, SourceKind::System);
        assert!(run.sources[0].attached);
        assert_eq!(run.sources[0].detail.as_deref(), Some(reason));
        assert_continuous_stream("live_fallback", &run, SAMPLE_RATE as usize);
    }
}
