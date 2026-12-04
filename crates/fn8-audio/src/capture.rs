//! WASAPI process loopback, system loopback fallback, and optional microphone capture.

use std::mem::size_of;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock, mpsc};
use std::thread::{self, JoinHandle};

use fn8_types::Ticks;
use fn8_types::media::{AudioChunk, AudioSink};
use wasapi::{
    AudioCaptureClient, AudioClient, BufferInfo, DeviceEnumerator, Direction,
    Handle as WasapiHandle, SampleType, StreamMode, WaveFormat,
};
use windows::Wdk::System::SystemServices::RtlGetVersion;
use windows::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, FILETIME, HANDLE, S_FALSE, S_OK, WAIT_OBJECT_0,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::SystemInformation::OSVERSIONINFOW;
use windows::Win32::System::Threading::{
    CreateEventW, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, SetEvent,
    WaitForMultipleObjects,
};
use windows::core::HRESULT;

use crate::mixer::StreamMixer;
use crate::silence::{SilenceFiller, silence_frames_for_gap};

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

/// Maximum wait interval on the audio thread (`10 ms`) so silence gaps are filled in real time.
const WAIT_POLL_MS: u32 = 10;

/// Lag behind the QPC clock for silence fill while the stream runs.
///
/// A loopback packet reaches this thread some time after the QPC time of its first sample.
/// Silence emitted for that interval would force the filler to drop the start of the packet
/// (the onset of a sound). The lag must be longer than that delivery delay (one engine
/// period plus scheduling, typically 10 to 30 ms). The cost is only that, during silence,
/// chunks reach the encoder 100 ms late. Real packets pass at once.
const REALTIME_SILENCE_LAG: Ticks = Ticks::from_millis(100);

/// Packet timestamps more than this far ahead of the QPC clock are treated as invalid,
/// so a corrupt timestamp cannot make the filler emit a huge block of silence.
const MAX_FUTURE_TIMESTAMP: Ticks = Ticks::from_millis(100);

/// Minimum step size (`10 ms` = 480 frames at 48 kHz) for real-time silence chunks while idle.
const REALTIME_SILENCE_MIN_STEP: Ticks = Ticks::from_millis(10);

/// Maximum microphone FIFO depth (`500 ms` at 48 kHz). In steady state the FIFO holds the
/// delivery lag between microphone and game chunks, at most [`REALTIME_SILENCE_LAG`] plus jitter.
const MIC_FIFO_MAX_FRAMES: usize = (SAMPLE_RATE as usize) / 2;

/// Audio source target for [`AudioCapture::start`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AudioTarget {
    /// Capture only the audio of `pid` and its child processes via WASAPI process loopback.
    /// If process loopback fails, [`AudioCapture::start`] falls back to [`AudioTarget::System`].
    Process(u32),
    /// Capture all system audio from the default output endpoint.
    System,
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
struct ComGuard {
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
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            // SAFETY: Balances the successful `CoInitializeEx` on the same thread after all COM
            // interfaces created in `run_worker` have already been dropped.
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

fn open_optional_microphone_stream() -> Option<OpenWasapiStream> {
    let mut client = match AudioClient::new_default_device_client(Direction::Capture) {
        Ok(c) => c,
        Err(_) => DeviceEnumerator::new()
            .and_then(|e| e.get_default_device(Direction::Capture))
            .and_then(|d| d.get_iaudioclient())
            .map_err(|e| {
                tracing::warn!("microphone device unavailable, continuing without mic: {e}");
                e
            })
            .ok()?,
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
        tracing::warn!("microphone format initialization failed, continuing without mic");
        return None;
    };

    let event = match client.set_get_eventhandle() {
        Ok(ev) => ev,
        Err(e) => {
            tracing::warn!("microphone event handle setup failed, continuing without mic: {e}");
            return None;
        }
    };
    let capture = match client.get_audiocaptureclient() {
        Ok(cap) => cap,
        Err(e) => {
            tracing::warn!("microphone capture service failed, continuing without mic: {e}");
            return None;
        }
    };
    if let Err(e) = client.start_stream() {
        tracing::warn!("microphone stream start failed, continuing without mic: {e}");
        return None;
    }

    Some(OpenWasapiStream {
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

/// Reads all queued microphone packets into `mixer`.
///
/// `align_start` holds the QPC start of the game timeline until the first microphone
/// packet arrives. That packet is preceded by silence for the time between both starts,
/// so microphone frame `k` lines up with game frame `k`.
fn drain_mic_packets(
    mic: &OpenWasapiStream,
    raw_buf: &mut Vec<u8>,
    decoded: &mut Vec<f32>,
    mixer: &mut StreamMixer,
    align_start: &mut Option<Ticks>,
) {
    let bytes_per_frame = mic.channels as usize * BYTES_PER_SAMPLE;
    loop {
        let next_frames = match mic.capture.get_next_packet_size() {
            Ok(Some(n)) if n > 0 => n as usize,
            Ok(_) => break,
            Err(err) => {
                tracing::debug!("microphone packet query error: {err}");
                break;
            }
        };
        let min_bytes = next_frames * bytes_per_frame;
        if raw_buf.len() < min_bytes {
            raw_buf.resize(min_bytes, 0);
        }
        match mic.capture.read_from_device(raw_buf) {
            Ok((frames_read, info)) if frames_read > 0 => {
                if let Some(start) = align_start.take()
                    && let Some(time) = packet_time(&info)
                {
                    mixer.push_mic_silence(silence_frames_for_gap(
                        time - start,
                        SAMPLE_RATE,
                        Ticks::ZERO,
                    ));
                }
                let valid_bytes = frames_read as usize * bytes_per_frame;
                decode_f32_le(&raw_buf[..valid_bytes], decoded);
                mixer.push_mic_samples(decoded, mic.channels);
            }
            Ok(_) => break,
            Err(err) => {
                tracing::debug!("microphone read error: {err}");
                break;
            }
        }
    }
}

fn drain_loopback_packets(
    loopback: &OpenWasapiStream,
    raw_buf: &mut Vec<u8>,
    filler: &mut SilenceFiller,
    out_chunks: &mut Vec<AudioChunk>,
) {
    loop {
        let next_frames = match loopback.capture.get_next_packet_size() {
            Ok(Some(n)) if n > 0 => n as usize,
            Ok(_) => break,
            Err(err) => {
                tracing::warn!("WASAPI loopback packet query error: {err}");
                break;
            }
        };
        let min_bytes = next_frames * BYTES_PER_FRAME;
        if raw_buf.len() < min_bytes {
            raw_buf.resize(min_bytes, 0);
        }
        match loopback.capture.read_from_device(raw_buf) {
            Ok((frames_read, info)) if frames_read > 0 => {
                let valid_bytes = frames_read as usize * BYTES_PER_FRAME;
                let mut samples = Vec::with_capacity(frames_read as usize * CHANNELS as usize);
                decode_f32_le(&raw_buf[..valid_bytes], &mut samples);

                let pkt_time = packet_time(&info)
                    .unwrap_or_else(|| filler.expected_next_time().unwrap_or_else(qpc_now_ticks));

                let chunk = AudioChunk {
                    time: pkt_time,
                    sample_rate: SAMPLE_RATE,
                    channels: CHANNELS,
                    samples,
                };
                filler.push_chunk(chunk, out_chunks);
            }
            Ok(_) => break,
            Err(err) => {
                tracing::warn!("WASAPI loopback read error: {err}");
                break;
            }
        }
    }
}

fn flush_chunks(
    pending: &mut Vec<AudioChunk>,
    mut mixer: Option<&mut StreamMixer>,
    sink: &dyn AudioSink,
) {
    for mut chunk in pending.drain(..) {
        if let Some(m) = mixer.as_deref_mut() {
            m.mix_into_chunk(&mut chunk);
        }
        sink.push(chunk);
    }
}

struct StartupOutcome {
    active_target: AudioTarget,
    fallback_reason: Option<String>,
}

fn run_audio_worker(
    target: AudioTarget,
    microphone: bool,
    sink: Arc<dyn AudioSink>,
    stop_flag: Arc<AtomicBool>,
    stop_event: Arc<EventHandle>,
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

    let (loopback, active_target, fallback_reason) = match open_with_fallback(
        target,
        open_process_loopback_stream,
        open_system_loopback_stream,
    ) {
        Ok(opened) => opened,
        Err(err) => {
            let _ = startup_tx.send(Err(err));
            return;
        }
    };

    if let Err(err) = loopback.client.start_stream() {
        let _ = startup_tx.send(Err(AudioError::Wasapi(err)));
        return;
    }
    let start_time = qpc_now_ticks();

    let mic_stream = if microphone {
        open_optional_microphone_stream()
    } else {
        None
    };
    let mut stream_mixer = mic_stream
        .as_ref()
        .map(|_| StreamMixer::new(CHANNELS, MIC_FIFO_MAX_FRAMES));

    if startup_tx
        .send(Ok(StartupOutcome {
            active_target,
            fallback_reason,
        }))
        .is_err()
    {
        let _ = loopback.client.stop_stream();
        if let Some(mic) = &mic_stream {
            let _ = mic.client.stop_stream();
        }
        return;
    }

    let mut filler = SilenceFiller::with_start_time(SAMPLE_RATE, CHANNELS, start_time);
    let mut loopback_raw_buf = vec![0_u8; SAMPLE_RATE as usize * BYTES_PER_FRAME];
    let mut mic_raw_buf = if mic_stream.is_some() {
        vec![0_u8; (SAMPLE_RATE as usize / 4) * BYTES_PER_FRAME]
    } else {
        Vec::new()
    };
    let mut mic_decoded_buf = Vec::new();
    let mut out_chunks = Vec::with_capacity(8);
    let mut mic_align_start = Some(start_time);

    loop {
        let wait_result = if let Some(mic) = &mic_stream {
            let handles = [
                stop_event.raw(),
                loopback.event.as_handle(),
                mic.event.as_handle(),
            ];
            // SAFETY: All three handles in `handles` remain open and valid for the duration of this loop.
            unsafe { WaitForMultipleObjects(&handles, false, WAIT_POLL_MS) }
        } else {
            let handles = [stop_event.raw(), loopback.event.as_handle()];
            // SAFETY: Both handles in `handles` remain open and valid for the duration of this loop.
            unsafe { WaitForMultipleObjects(&handles, false, WAIT_POLL_MS) }
        };

        let stopping = wait_result == WAIT_OBJECT_0 || stop_flag.load(Ordering::Acquire);

        if let (Some(mic), Some(mixer)) = (&mic_stream, stream_mixer.as_mut()) {
            drain_mic_packets(
                mic,
                &mut mic_raw_buf,
                &mut mic_decoded_buf,
                mixer,
                &mut mic_align_start,
            );
        }

        drain_loopback_packets(
            &loopback,
            &mut loopback_raw_buf,
            &mut filler,
            &mut out_chunks,
        );

        if stopping {
            let stop_time = qpc_now_ticks();
            let _ = loopback.client.stop_stream();
            if let Some(mic) = &mic_stream {
                let _ = mic.client.stop_stream();
            }
            drain_loopback_packets(
                &loopback,
                &mut loopback_raw_buf,
                &mut filler,
                &mut out_chunks,
            );
            filler.fill_until(stop_time, &mut out_chunks);
            flush_chunks(&mut out_chunks, stream_mixer.as_mut(), &*sink);
            break;
        }

        let now = qpc_now_ticks();
        let safe_fill_target = now - REALTIME_SILENCE_LAG;
        if let Some(expected) = filler.expected_next_time()
            && (safe_fill_target - expected) >= REALTIME_SILENCE_MIN_STEP
        {
            filler.fill_until(safe_fill_target, &mut out_chunks);
        }

        flush_chunks(&mut out_chunks, stream_mixer.as_mut(), &*sink);
    }
}

/// Active audio capture stream delivering 48 kHz, 32-bit float, stereo [`AudioChunk`]s.
pub struct AudioCapture {
    active_target: AudioTarget,
    fallback_reason: Option<String>,
    stop_flag: Arc<AtomicBool>,
    stop_event: Arc<EventHandle>,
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
        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_event = Arc::new(EventHandle::new_manual_reset()?);
        let (startup_tx, startup_rx) = mpsc::sync_channel(1);

        let worker_stop_flag = Arc::clone(&stop_flag);
        let worker_stop_event = Arc::clone(&stop_event);
        let worker = thread::Builder::new()
            .name("fn8-audio".to_owned())
            .spawn(move || {
                run_audio_worker(
                    target,
                    microphone,
                    sink,
                    worker_stop_flag,
                    worker_stop_event,
                    startup_tx,
                );
            })
            .map_err(AudioError::ThreadSpawn)?;

        match startup_rx.recv() {
            Ok(Ok(outcome)) => Ok(Self {
                active_target: outcome.active_target,
                fallback_reason: outcome.fallback_reason,
                stop_flag,
                stop_event,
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

    /// Returns the target actually being captured ([`AudioTarget::System`] if process loopback fell back).
    pub fn active_target(&self) -> AudioTarget {
        self.active_target
    }

    /// When [`AudioTarget::Process`] fell back to [`AudioTarget::System`], returns the reason.
    pub fn fallback_reason(&self) -> Option<&str> {
        self.fallback_reason.as_deref()
    }

    /// Stops audio capture, flushes silence up to the stop timestamp, and joins the worker thread.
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

    /// Result of one bounded live capture run.
    struct LiveRun {
        active_target: AudioTarget,
        fallback_reason: Option<String>,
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
        capture.stop();
        let stop = qpc_now_ticks();
        LiveRun {
            active_target,
            fallback_reason,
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
        assert_continuous_stream("live_process_loopback_self", &run, 2 * SAMPLE_RATE as usize);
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
        assert_continuous_stream("live_fallback", &run, SAMPLE_RATE as usize);
    }
}
