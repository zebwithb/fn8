//! The level meter of the microphone for the row `Mic level` of Settings > Audio (WP-U15,
//! `design/v2/spec.md` section 25, way 2: the app reads the microphone while the page is open).
//!
//! [`MicMeter::start`] opens a shared-mode WASAPI capture stream on the microphone of the
//! config, on its own thread, and gives the peak of each [`METER_WINDOW`] to a sink. The stream
//! has the rules of the microphone of the recorder (WP-A9, `mic_watch`): it opens again after
//! a read error or [`MIC_STALL`] without a packet, tries again every [`MIC_RETRY`] while it does
//! not open, and is [`MeterHealth::Muted`] after [`MIC_SILENT_LOG`] of only silent packets or
//! only zero samples. The recorder does not use this module: its stream stays as it is.
//!
//! With the noise filter on (WP-MD4, `audio.noise_suppression`), the meter runs its own
//! [`MicDenoiser`] on the samples, and the bar shows the level after the filter: what a clip
//! gets. The state of the stream (muted or not) still comes from the samples as they are.

use std::ops::ControlFlow;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use wasapi::{
    AudioCaptureClient, AudioClient, DeviceEnumerator, Direction, Handle as WasapiHandle,
    SampleType, StreamMode, WaveFormat,
};

use crate::capture::{AudioError, ComGuard, SAMPLE_RATE};
use crate::denoise::MicDenoiser;
use crate::device::{MicEndpoint, choose_input_device, enumerate_input_devices};
use crate::mic_watch::{MIC_RETRY, MIC_SILENT_LOG, MIC_STALL};

/// The length of one window of the meter: the sink gets 1 reading for each window.
pub const METER_WINDOW: Duration = Duration::from_millis(100);

/// The lowest level of a reading in dB below full scale. A window of only zeros reads this.
pub const METER_FLOOR_DB: i8 = -60;

/// The shared-mode buffer of the meter stream (40 ms in 100 ns units), as the recorder asks.
const METER_BUFFER_HNS: i64 = 400_000;

/// The longest wait of the meter thread for a packet: the stop of the meter takes at most this.
const METER_WAIT: Duration = Duration::from_millis(20);

/// The state of the meter stream (the values of `MicHealth` of section 25.10).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeterHealth {
    /// The stream gives packets.
    Open,
    /// The stream gives only silent packets or only zero samples for [`MIC_SILENT_LOG`].
    Muted,
    /// The first open, or a stop (a read error, or no packet for [`MIC_STALL`]), up to the
    /// first packet after it.
    Reopening,
    /// The last open failed: the meter tries again every [`MIC_RETRY`].
    Failed,
}

/// One reading of the meter: the state of the stream and the peak of the last window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MeterReading {
    /// The state of the stream at the end of the window.
    pub health: MeterHealth,
    /// The peak of the window in dB below full scale, rounded, from [`METER_FLOOR_DB`] to 0.
    /// [`METER_FLOOR_DB`] in each state other than [`MeterHealth::Open`].
    pub peak_db: i8,
}

/// The level of a peak sample value in dB below full scale: `20 log10(peak)`, rounded, clamped
/// to [`METER_FLOOR_DB`] to 0. Zero (and a value that is not a number) gives
/// [`METER_FLOOR_DB`].
pub fn peak_db(peak: f32) -> i8 {
    if peak.is_nan() || peak <= 0.0 {
        return METER_FLOOR_DB;
    }
    // The clamp keeps the value in the range of `i8`.
    (20.0 * peak.log10())
        .round()
        .clamp(f32::from(METER_FLOOR_DB), 0.0) as i8
}

/// The packets of one read of a meter stream.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct MeterPackets {
    /// The packets read.
    pub(crate) packets: u32,
    /// The largest absolute sample value of all channels; 0 for silent packets.
    pub(crate) peak: f32,
    /// The peak that the bar shows: of the sound after the noise filter when it is on, else
    /// `peak`.
    pub(crate) level: f32,
}

/// One capture stream of the meter: WASAPI, or a fake in the tests.
pub(crate) trait MeterSource {
    /// Reads all queued packets. `None` on a read error.
    fn read(&mut self) -> Option<MeterPackets>;
}

/// The stream of the meter, its health and the peak of the current window.
pub(crate) struct MeterCore<S> {
    source: Option<S>,
    health: MeterHealth,
    last_packet: Instant,
    /// The first packet of the current run of only zeros.
    zero_since: Option<Instant>,
    /// The next open attempt while `source` is `None`.
    retry_at: Instant,
    window_peak: f32,
}

impl<S: MeterSource> MeterCore<S> {
    /// No stream yet: the first [`MeterCore::service`] opens it.
    pub(crate) fn new(now: Instant) -> MeterCore<S> {
        MeterCore {
            source: None,
            health: MeterHealth::Reopening,
            last_packet: now,
            zero_since: None,
            retry_at: now,
            window_peak: 0.0,
        }
    }

    /// The open stream, if any.
    pub(crate) fn source(&self) -> Option<&S> {
        self.source.as_ref()
    }

    /// Reads the stream, then checks its health at `now`. A stopped stream is dropped and
    /// opened again with `open` (at once, then every [`MIC_RETRY`] while it fails).
    pub(crate) fn service(&mut self, now: Instant, open: &mut dyn FnMut() -> Result<S, String>) {
        if let Some(source) = &mut self.source {
            match source.read() {
                Some(read) if read.packets > 0 => self.observe(now, read),
                Some(_) if now.duration_since(self.last_packet) >= MIC_STALL => {
                    self.drop_source(now)
                }
                Some(_) => {}
                None => self.drop_source(now),
            }
        }
        if self.source.is_none() && now >= self.retry_at {
            match open() {
                Ok(source) => {
                    self.source = Some(source);
                    self.last_packet = now;
                    self.zero_since = None;
                    self.health = MeterHealth::Reopening;
                }
                Err(err) => {
                    if self.health != MeterHealth::Failed {
                        tracing::warn!(
                            retry_seconds = MIC_RETRY.as_secs(),
                            "the mic meter cannot open the microphone ({err}); retrying"
                        );
                    }
                    self.health = MeterHealth::Failed;
                    self.retry_at = now + MIC_RETRY;
                }
            }
        }
    }

    fn observe(&mut self, now: Instant, read: MeterPackets) {
        self.last_packet = now;
        if read.peak > 0.0 {
            self.window_peak = self.window_peak.max(read.level);
            self.zero_since = None;
            self.health = MeterHealth::Open;
            return;
        }
        let since = *self.zero_since.get_or_insert(now);
        self.health = if now.duration_since(since) >= MIC_SILENT_LOG {
            MeterHealth::Muted
        } else {
            MeterHealth::Open
        };
    }

    fn drop_source(&mut self, now: Instant) {
        self.source = None;
        self.health = MeterHealth::Reopening;
        self.retry_at = now;
    }

    /// The reading of the window that ends now. The next window starts at 0.
    pub(crate) fn take_reading(&mut self) -> MeterReading {
        let peak = std::mem::take(&mut self.window_peak);
        MeterReading {
            health: self.health,
            peak_db: if self.health == MeterHealth::Open {
                peak_db(peak)
            } else {
                METER_FLOOR_DB
            },
        }
    }
}

/// A running meter: a thread with its own capture stream on the microphone. A drop (or
/// [`MicMeter::stop`]) closes the stream and ends the thread.
pub struct MicMeter {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl MicMeter {
    /// Starts the meter on `device` (an endpoint ID of [`crate::InputDevice::id`]; `None`: the
    /// default input device). The device is chosen as the recorder chooses it: a device that is
    /// not active, or that does not open, gives the default device. `noise_filter`: the bar
    /// shows the level after the noise filter of the recorder (`AudioPlan::noise_suppression`).
    ///
    /// `sink` gets 1 [`MeterReading`] for each [`METER_WINDOW`], on the meter thread. When it
    /// returns [`ControlFlow::Break`], the meter closes its stream and its thread ends
    /// ([`MicMeter::is_finished`]).
    pub fn start(
        device: Option<String>,
        noise_filter: bool,
        mut sink: impl FnMut(MeterReading) -> ControlFlow<()> + Send + 'static,
    ) -> Result<MicMeter, AudioError> {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let thread = thread::Builder::new()
            .name("fn8-mic-meter".into())
            .spawn(move || run_meter(device.as_deref(), noise_filter, &flag, &mut sink))
            .map_err(AudioError::ThreadSpawn)?;
        Ok(MicMeter {
            stop,
            thread: Some(thread),
        })
    }

    /// True when the thread ended: its sink returned [`ControlFlow::Break`].
    pub fn is_finished(&self) -> bool {
        self.thread.as_ref().is_none_or(JoinHandle::is_finished)
    }

    /// Closes the stream and waits for the end of the thread.
    pub fn stop(self) {
        drop(self);
    }
}

impl Drop for MicMeter {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            tracing::warn!("the mic meter thread panicked");
        }
    }
}

/// The meter thread: services the stream, and gives a reading at the end of each window.
fn run_meter(
    device: Option<&str>,
    noise_filter: bool,
    stop: &AtomicBool,
    sink: &mut dyn FnMut(MeterReading) -> ControlFlow<()>,
) {
    // `com` is the first binding, so the stream (in `core`) drops before `CoUninitialize`.
    let com = ComGuard::join();
    let mut open = || match &com {
        Ok(_) => open_meter_stream(device, noise_filter),
        Err(err) => Err(err.to_string()),
    };
    let mut core: MeterCore<WasapiMeterStream> = MeterCore::new(Instant::now());
    let mut window_end = Instant::now() + METER_WINDOW;
    while !stop.load(Ordering::Relaxed) {
        let now = Instant::now();
        core.service(now, &mut open);
        if now >= window_end {
            if sink(core.take_reading()).is_break() {
                break;
            }
            window_end += METER_WINDOW;
            if window_end <= now {
                window_end = now + METER_WINDOW;
            }
        }
        let wait = window_end
            .saturating_duration_since(Instant::now())
            .min(METER_WAIT);
        match core.source() {
            Some(stream) => stream.wait(wait),
            None => thread::sleep(wait),
        }
    }
    drop(core);
}

/// The WASAPI capture stream of the meter.
struct WasapiMeterStream {
    client: AudioClient,
    capture: AudioCaptureClient,
    event: WasapiHandle,
    channels: u16,
    raw: Vec<u8>,
    /// The noise filter, when it is on.
    filter: Option<MeterFilter>,
}

/// The noise filter of the meter and its buffers.
struct MeterFilter {
    denoise: MicDenoiser,
    decoded: Vec<f32>,
    cleaned: Vec<f32>,
}

impl MeterFilter {
    fn new() -> MeterFilter {
        MeterFilter {
            denoise: MicDenoiser::new(),
            decoded: Vec::new(),
            cleaned: Vec::new(),
        }
    }

    /// Runs one packet of `frames` frames through the filter and returns the peak of the
    /// cleaned samples that are ready. `bytes`: the 32-bit float samples (little endian), or
    /// `None` for a silent packet.
    fn level(&mut self, bytes: Option<&[u8]>, frames: usize, channels: u16) -> f32 {
        self.decoded.clear();
        match bytes {
            Some(bytes) => self.decoded.extend(
                bytes
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|&b| f32::from_le_bytes(b)),
            ),
            None => self.decoded.resize(frames * usize::from(channels), 0.0),
        }
        self.denoise
            .process(&self.decoded, channels, &mut self.cleaned);
        self.cleaned.iter().fold(0.0, |peak, s| peak.max(s.abs()))
    }
}

impl WasapiMeterStream {
    /// Waits for the next packet, at most `timeout`.
    fn wait(&self, timeout: Duration) {
        let _ = self
            .event
            .wait_for_event(u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX));
    }
}

impl MeterSource for WasapiMeterStream {
    fn read(&mut self) -> Option<MeterPackets> {
        let bytes_per_frame = usize::from(self.channels) * size_of::<f32>();
        let mut read = MeterPackets::default();
        loop {
            let frames = match self.capture.get_next_packet_size() {
                Ok(Some(n)) if n > 0 => n as usize,
                Ok(_) => return Some(read),
                Err(err) => {
                    tracing::warn!("the mic meter cannot query a packet: {err}");
                    return None;
                }
            };
            if self.raw.len() < frames * bytes_per_frame {
                self.raw.resize(frames * bytes_per_frame, 0);
            }
            match self.capture.read_from_device(&mut self.raw) {
                Ok((frames_read, info)) if frames_read > 0 => {
                    read.packets += 1;
                    let valid = frames_read as usize * bytes_per_frame;
                    let bytes = (!info.flags.silent).then(|| &self.raw[..valid]);
                    let peak = bytes.map_or(0.0, peak_of);
                    read.peak = read.peak.max(peak);
                    let level = match &mut self.filter {
                        Some(filter) => filter.level(bytes, frames_read as usize, self.channels),
                        None => peak,
                    };
                    read.level = read.level.max(level);
                }
                Ok(_) => return Some(read),
                Err(err) => {
                    tracing::warn!("the mic meter cannot read a packet: {err}");
                    return None;
                }
            }
        }
    }
}

impl Drop for WasapiMeterStream {
    fn drop(&mut self) {
        let _ = self.client.stop_stream();
    }
}

/// The largest absolute value of the 32-bit float samples in `bytes` (little endian).
fn peak_of(bytes: &[u8]) -> f32 {
    let (samples, _) = bytes.as_chunks::<4>();
    samples
        .iter()
        .map(|&b| f32::from_le_bytes(b).abs())
        .fold(0.0, f32::max)
}

/// Opens the microphone of the config as the recorder does: the configured device when it is
/// active and opens, else the default device. `noise_filter`: the stream gets a noise filter.
fn open_meter_stream(
    configured: Option<&str>,
    noise_filter: bool,
) -> Result<WasapiMeterStream, String> {
    let endpoint = match configured {
        None => MicEndpoint::Default,
        Some(_) => {
            let devices = DeviceEnumerator::new()
                .map_err(|e| e.to_string())
                .and_then(|e| enumerate_input_devices(&e).map_err(|e| e.to_string()))
                .unwrap_or_default();
            choose_input_device(configured, &devices).endpoint
        }
    };
    let opened = match open_endpoint(&endpoint) {
        Err(_) if endpoint != MicEndpoint::Default => open_endpoint(&MicEndpoint::Default),
        opened => opened,
    };
    opened.map(|mut stream| {
        stream.filter = noise_filter.then(MeterFilter::new);
        stream
    })
}

/// Opens and starts a shared-mode capture stream on `endpoint`: 32-bit float at 48 kHz,
/// stereo, or mono when the device refuses stereo.
fn open_endpoint(endpoint: &MicEndpoint) -> Result<WasapiMeterStream, String> {
    let unavailable = |e: wasapi::WasapiError| format!("microphone device unavailable: {e}");
    let mut client = match endpoint {
        MicEndpoint::Default => match AudioClient::new_default_device_client(Direction::Capture) {
            Ok(client) => client,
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
        buffer_duration_hns: METER_BUFFER_HNS,
    };
    let format = |channels: usize| {
        WaveFormat::new(
            32,
            32,
            SampleType::Float,
            SAMPLE_RATE as usize,
            channels,
            None,
        )
    };
    let channels = if client
        .initialize_client(&format(2), Direction::Capture, mode, None)
        .is_ok()
    {
        2
    } else if client
        .initialize_client(&format(1), Direction::Capture, mode, None)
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
    Ok(WasapiMeterStream {
        client,
        capture,
        event,
        channels,
        raw: vec![0; SAMPLE_RATE as usize / 10 * 2 * size_of::<f32>()],
        filter: None,
    })
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use super::*;

    /// What a fake microphone gives at each read.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Behavior {
        /// 1 packet with this peak sample value (0: zeros or a silent packet).
        Packet(f32),
        /// 1 packet with this peak, and this level after the noise filter.
        Filtered(f32, f32),
        /// No packet, no error.
        Stalled,
        /// A read error.
        Fails,
    }

    struct FakeMic(Rc<Cell<Behavior>>);

    impl MeterSource for FakeMic {
        fn read(&mut self) -> Option<MeterPackets> {
            match self.0.get() {
                Behavior::Packet(peak) => Some(MeterPackets {
                    packets: 1,
                    peak,
                    level: peak,
                }),
                Behavior::Filtered(peak, level) => Some(MeterPackets {
                    packets: 1,
                    peak,
                    level,
                }),
                Behavior::Stalled => Some(MeterPackets::default()),
                Behavior::Fails => None,
            }
        }
    }

    /// A core, the behavior of its fake microphone, and the opens: `Ok` or the error of each.
    struct Bench {
        core: MeterCore<FakeMic>,
        behavior: Rc<Cell<Behavior>>,
        opens_fail: Rc<Cell<bool>>,
        opens: Rc<RefCell<u32>>,
        start: Instant,
    }

    impl Bench {
        fn new() -> Bench {
            let start = Instant::now();
            Bench {
                core: MeterCore::new(start),
                behavior: Rc::new(Cell::new(Behavior::Packet(0.5))),
                opens_fail: Rc::new(Cell::new(false)),
                opens: Rc::new(RefCell::new(0)),
                start,
            }
        }

        /// Services the core at `ms` after the start and returns its reading.
        fn at(&mut self, ms: u64) -> MeterReading {
            let behavior = Rc::clone(&self.behavior);
            let fail = Rc::clone(&self.opens_fail);
            let opens = Rc::clone(&self.opens);
            let mut open = move || {
                *opens.borrow_mut() += 1;
                if fail.get() {
                    Err("no device".to_owned())
                } else {
                    Ok(FakeMic(Rc::clone(&behavior)))
                }
            };
            self.core
                .service(self.start + Duration::from_millis(ms), &mut open);
            self.core.take_reading()
        }
    }

    #[test]
    fn peak_db_rounds_and_clamps_to_the_range_of_the_bar() {
        assert_eq!(peak_db(1.0), 0);
        assert_eq!(
            peak_db(2.0),
            0,
            "a float sample above full scale clamps to 0 dB"
        );
        assert_eq!(peak_db(0.5), -6);
        assert_eq!(peak_db(0.355), -9);
        assert_eq!(peak_db(0.001), -60);
        assert_eq!(peak_db(0.000_01), -60, "-100 dB clamps to the floor");
        assert_eq!(peak_db(0.0), -60, "only zeros read -60");
        assert_eq!(peak_db(f32::NAN), -60);
        assert_eq!(peak_of(&[]), 0.0);
        let bytes: Vec<u8> = [0.25_f32, -0.75, 0.5]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        assert_eq!(
            peak_of(&bytes),
            0.75,
            "the peak is the largest absolute value"
        );
    }

    #[test]
    fn the_first_open_reads_reopening_up_to_the_first_packet() {
        let mut bench = Bench::new();
        bench.behavior.set(Behavior::Stalled);
        let first = bench.at(0);
        assert_eq!(first.health, MeterHealth::Reopening);
        assert_eq!(first.peak_db, METER_FLOOR_DB);
        assert_eq!(*bench.opens.borrow(), 1);
        bench.behavior.set(Behavior::Packet(0.5));
        assert_eq!(
            bench.at(100),
            MeterReading {
                health: MeterHealth::Open,
                peak_db: -6
            }
        );
    }

    #[test]
    fn a_window_reads_its_own_peak_only() {
        let mut bench = Bench::new();
        bench.at(0);
        bench.behavior.set(Behavior::Packet(0.9));
        bench
            .core
            .service(bench.start + Duration::from_millis(50), &mut || {
                unreachable!("the stream is open")
            });
        bench.behavior.set(Behavior::Packet(0.1));
        assert_eq!(bench.at(100).peak_db, -1, "the larger peak of the window");
        assert_eq!(bench.at(200).peak_db, -20, "the next window starts again");
    }

    #[test]
    fn a_read_error_reopens_at_once() {
        let mut bench = Bench::new();
        bench.at(0);
        bench.behavior.set(Behavior::Fails);
        let reading = bench.at(100);
        // The read failed, and the reopen of the same service gave a new stream.
        assert_eq!(reading.health, MeterHealth::Reopening);
        assert_eq!(*bench.opens.borrow(), 2);
        bench.behavior.set(Behavior::Packet(0.5));
        assert_eq!(bench.at(200).health, MeterHealth::Open);
    }

    #[test]
    fn two_seconds_with_no_packet_reopen_the_stream() {
        let mut bench = Bench::new();
        bench.at(0);
        assert_eq!(bench.at(100).health, MeterHealth::Open);
        bench.behavior.set(Behavior::Stalled);
        let quiet = bench.at(2_000);
        assert_eq!(
            quiet.health,
            MeterHealth::Open,
            "1.9 s with no packet is no stop"
        );
        assert_eq!(quiet.peak_db, METER_FLOOR_DB);
        assert_eq!(*bench.opens.borrow(), 1);
        assert_eq!(bench.at(2_100).health, MeterHealth::Reopening);
        assert_eq!(*bench.opens.borrow(), 2, "MIC_STALL reopens the stream");
        // A device that stays listed but gives no packet: reopened every 2 s, still reopening.
        assert_eq!(bench.at(4_000).health, MeterHealth::Reopening);
        assert_eq!(*bench.opens.borrow(), 2);
        assert_eq!(bench.at(4_100).health, MeterHealth::Reopening);
        assert_eq!(*bench.opens.borrow(), 3);
    }

    #[test]
    fn a_failed_open_reads_failed_and_retries_every_two_seconds() {
        let mut bench = Bench::new();
        bench.opens_fail.set(true);
        assert_eq!(bench.at(0).health, MeterHealth::Failed);
        assert_eq!(bench.at(1_900).health, MeterHealth::Failed);
        assert_eq!(*bench.opens.borrow(), 1, "no retry before MIC_RETRY");
        assert_eq!(bench.at(2_000).health, MeterHealth::Failed);
        assert_eq!(*bench.opens.borrow(), 2);
        bench.opens_fail.set(false);
        assert_eq!(bench.at(3_900).health, MeterHealth::Failed);
        assert_eq!(
            bench.at(4_000).health,
            MeterHealth::Reopening,
            "open, no packet yet"
        );
        assert_eq!(*bench.opens.borrow(), 3);
        assert_eq!(bench.at(4_100).health, MeterHealth::Open);
    }

    #[test]
    fn ten_seconds_of_only_zeros_read_muted_and_a_sound_ends_it() {
        let mut bench = Bench::new();
        bench.behavior.set(Behavior::Packet(0.0));
        let start = bench.at(0);
        assert_eq!(start.health, MeterHealth::Reopening);
        let early = bench.at(100);
        assert_eq!(
            early.health,
            MeterHealth::Open,
            "before 10 s the bar is live"
        );
        assert_eq!(early.peak_db, METER_FLOOR_DB);
        assert_eq!(bench.at(10_000).health, MeterHealth::Open);
        let muted = bench.at(10_100);
        assert_eq!(muted.health, MeterHealth::Muted);
        assert_eq!(muted.peak_db, METER_FLOOR_DB);
        bench.behavior.set(Behavior::Packet(0.01));
        assert_eq!(
            bench.at(10_200),
            MeterReading {
                health: MeterHealth::Open,
                peak_db: -40
            }
        );
        assert_eq!(*bench.opens.borrow(), 1, "a muted microphone is kept");
    }

    /// WP-MD4: with the noise filter on, the bar shows the level after the filter, and the
    /// state of the stream follows the samples as they are.
    #[test]
    fn the_bar_shows_the_level_after_the_filter() {
        let mut bench = Bench::new();
        bench.behavior.set(Behavior::Filtered(0.5, 0.01));
        bench.at(0);
        assert_eq!(
            bench.at(100),
            MeterReading {
                health: MeterHealth::Open,
                peak_db: -40
            }
        );
        // The filter removed all sound: the stream is live, the bar reads the floor.
        bench.behavior.set(Behavior::Filtered(0.5, 0.0));
        for ms in (200..=11_000).step_by(100) {
            assert_eq!(
                bench.at(ms),
                MeterReading {
                    health: MeterHealth::Open,
                    peak_db: METER_FLOOR_DB
                },
                "at {ms} ms"
            );
        }
    }

    /// WP-MD4: with the noise filter on, each packet reads the peak of what the noise filter of
    /// the recorder gives for the same samples. On a voice-like tone with white noise, the
    /// pauses read 10 dB or more below the noise as it is, and silent packets read silence.
    #[test]
    fn the_meter_filter_reads_the_filtered_sound() {
        use crate::denoise::test_signal::{Lcg, in_pause, voice};

        let mut filter = MeterFilter::new();
        let mut recorder = MicDenoiser::new();
        let mut cleaned = Vec::new();
        let mut noise = Lcg(8);
        // Packets of 10 ms: the output of a packet is the input of the packet before it.
        let frames = SAMPLE_RATE as usize / 100;
        let (mut pause_raw, mut pause_level) = (0.0_f32, 0.0_f32);
        let mut previous: Option<(usize, f32)> = None;
        for packet in 0..300 {
            let first = packet * frames;
            let mono: Vec<f32> = (first..first + frames)
                .map(|i| voice(i) + 0.01 * noise.next())
                .collect();
            // The same sound in both channels, so the average to mono does not lower it.
            let bytes: Vec<u8> = mono
                .iter()
                .flat_map(|v| [v.to_le_bytes(), v.to_le_bytes()])
                .flatten()
                .collect();
            let level = filter.level(Some(&bytes), frames, 2);
            recorder.process(&mono, 1, &mut cleaned);
            let expected = cleaned.iter().fold(0.0_f32, |peak, s| peak.max(s.abs()));
            assert_eq!(level, expected, "packet {packet}");
            // After the first second: the pauses, by the packet that the output belongs to.
            if let Some((before, raw)) = previous
                && before >= SAMPLE_RATE as usize
                && (before..before + frames).all(in_pause)
            {
                pause_raw = pause_raw.max(raw);
                pause_level = pause_level.max(level);
            }
            previous = Some((first, peak_of(&bytes)));
        }
        let drop_db = 20.0 * (pause_raw / pause_level).log10();
        assert!(
            drop_db >= 10.0,
            "the noise in the pauses drops by {drop_db:.1} dB only"
        );
        // The first 2 silent packets still give the held sound of the last packet.
        let silent = (0..10)
            .map(|_| filter.level(None, frames, 2))
            .skip(2)
            .fold(0.0, f32::max);
        assert!(silent < 1e-3, "silent packets read {silent}");
    }
}
