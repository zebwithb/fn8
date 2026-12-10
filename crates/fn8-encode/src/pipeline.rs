use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use fn8_capture::{
    CaptureOptions, CaptureSession, CaptureTarget, CapturedFrame, GpuDevice, Nv12Converter, Pacer,
    SyntheticMode, SyntheticSource, Tick, TickAction, UpdateIntervalRatio, qpc_now,
};
use fn8_types::Ticks;
use fn8_types::media::{PacketSink, VideoStreamInfo};
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
use windows::Win32::System::Threading::{
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateEventW, CreateWaitableTimerExW, INFINITE,
    SetEvent, SetWaitableTimerEx, TIMER_ALL_ACCESS, WaitForMultipleObjects,
};

use crate::tap::{RegionTap, TapRunner};
use crate::{EncodeError, EncoderSettings, HwFrame, VideoEncoder};

/// Counters of a running [`VideoPipeline`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PipelineStats {
    /// Frames that Windows.Graphics.Capture delivered (or that the synthetic source drew).
    pub frames_captured: u64,
    /// New frames converted and encoded.
    pub frames_encoded: u64,
    /// Ticks without a new frame, encoded as a repeat of the last frame.
    pub frames_repeated: u64,
    /// Captured frames replaced by a newer frame before a tick: never encoded.
    pub frames_dropped: u64,
    /// Ticks skipped because the pipeline thread came late.
    pub ticks_missed: u64,
    /// Output frames where the bitrate budget made the encoder repeat the last frame instead
    /// of a new one (content that the encoder cannot compress enough). They are also counted in
    /// `frames_encoded` or `frames_repeated`.
    pub frames_held: u64,
    /// Frame pool recreations: frames that arrived with a content size other than the pool
    /// size, which is the condition on which `fn8-capture` calls
    /// `Direct3D11CaptureFramePool::Recreate` (a resolution change of the target).
    pub frames_pool_recreated: u64,
    /// Mean time of the `avcodec_send_frame` and `avcodec_receive_packet` calls per output frame.
    pub encode_time_mean: Duration,
    /// Longest such time.
    pub encode_time_max: Duration,
}

#[derive(Default)]
struct Counters {
    captured: AtomicU64,
    encoded: AtomicU64,
    repeated: AtomicU64,
    dropped: AtomicU64,
    missed: AtomicU64,
    held: AtomicU64,
    pool_recreated: AtomicU64,
    encode_nanos_total: AtomicU64,
    encode_nanos_max: AtomicU64,
}

impl Counters {
    fn snapshot(&self) -> PipelineStats {
        let encoded = self.encoded.load(Ordering::Relaxed);
        let repeated = self.repeated.load(Ordering::Relaxed);
        let outputs = encoded + repeated;
        let total = self.encode_nanos_total.load(Ordering::Relaxed);
        PipelineStats {
            frames_captured: self.captured.load(Ordering::Relaxed),
            frames_encoded: encoded,
            frames_repeated: repeated,
            frames_dropped: self.dropped.load(Ordering::Relaxed),
            ticks_missed: self.missed.load(Ordering::Relaxed),
            frames_held: self.held.load(Ordering::Relaxed),
            frames_pool_recreated: self.pool_recreated.load(Ordering::Relaxed),
            encode_time_mean: Duration::from_nanos(total.checked_div(outputs).unwrap_or(0)),
            encode_time_max: Duration::from_nanos(self.encode_nanos_max.load(Ordering::Relaxed)),
        }
    }

    fn add_encode_time(&self, time: Duration) {
        let nanos = time.as_nanos() as u64;
        self.encode_nanos_total.fetch_add(nanos, Ordering::Relaxed);
        self.encode_nanos_max.fetch_max(nanos, Ordering::Relaxed);
    }
}

/// Manual-reset Win32 event used to wake the pacer timer immediately on pipeline stop.
struct StopEvent(HANDLE);

// SAFETY: Win32 event handles are thread-safe kernel objects; `SetEvent` and
// `WaitForMultipleObjects` may run concurrently from different threads while open.
unsafe impl Send for StopEvent {}
// SAFETY: as above.
unsafe impl Sync for StopEvent {}

impl StopEvent {
    fn new() -> Result<Self, windows::core::Error> {
        // SAFETY: creates an unnamed, initially unsignaled manual-reset event.
        let handle = unsafe { CreateEventW(None, true, false, None)? };
        Ok(Self(handle))
    }

    fn signal(&self) {
        // SAFETY: `self.0` is a valid event handle owned by `Self`.
        let _ = unsafe { SetEvent(self.0) };
    }

    fn raw(&self) -> HANDLE {
        self.0
    }
}

impl Drop for StopEvent {
    fn drop(&mut self) {
        // SAFETY: `self.0` is owned by `Self` (shared via `Arc`) and closed once when dropped.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// High-resolution waitable timer (`CREATE_WAITABLE_TIMER_HIGH_RESOLUTION`) paired with a
/// stop event. Falls back to `std::thread::sleep` if the timer cannot be created.
struct PacerTimer {
    timer: Option<HANDLE>,
    stop_event: Option<Arc<StopEvent>>,
}

impl PacerTimer {
    fn new(stop_event: Option<Arc<StopEvent>>) -> Self {
        let timer = if stop_event.is_some() {
            // SAFETY: creates an unnamed high-resolution waitable timer with no global timer
            // resolution change (`timeBeginPeriod` is never called).
            match unsafe {
                CreateWaitableTimerExW(
                    None,
                    None,
                    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                    TIMER_ALL_ACCESS.0,
                )
            } {
                Ok(handle) => Some(handle),
                Err(e) => {
                    tracing::warn!(
                        "high-resolution waitable timer unavailable ({e}); falling back to thread sleep"
                    );
                    None
                }
            }
        } else {
            None
        };
        Self { timer, stop_event }
    }

    /// Waits for `wait` (100 ns QPC ticks) or until `stop_event` is signaled.
    /// Returns `true` if woken by `stop_event`.
    fn wait(&self, wait: Ticks) -> bool {
        if wait <= Ticks::ZERO {
            return false;
        }
        if let (Some(timer), Some(stop_event)) = (self.timer, self.stop_event.as_ref()) {
            let due_time = -wait.0;
            // SAFETY: `timer` is a valid waitable timer handle; `due_time` is negative
            // (relative 100 ns units) and no completion routine is used.
            let armed =
                unsafe { SetWaitableTimerEx(timer, &due_time, 0, None, None, None, 0) }.is_ok();
            if armed {
                let handles = [stop_event.raw(), timer];
                // SAFETY: both handles remain valid for the duration of this wait.
                let result = unsafe { WaitForMultipleObjects(&handles, false, INFINITE) };
                return result == WAIT_OBJECT_0;
            }
        }
        std::thread::sleep(Duration::from_nanos(wait.0 as u64 * 100));
        false
    }
}

impl Drop for PacerTimer {
    fn drop(&mut self) {
        if let Some(timer) = self.timer.take() {
            // SAFETY: `timer` was created by `CreateWaitableTimerExW` and is owned by `Self`.
            let _ = unsafe { CloseHandle(timer) };
        }
    }
}

/// Where a [`VideoPipeline`] gets its frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    /// Windows.Graphics.Capture of a monitor or a window.
    Capture {
        target: CaptureTarget,
        cursor: bool,
        min_update_interval_ratio: UpdateIntervalRatio,
    },
    /// A [`SyntheticSource`] that draws one new frame on every output tick.
    Synthetic {
        width: u32,
        height: u32,
        mode: SyntheticMode,
    },
}

/// Capture (or a synthetic source), pacer, converter and encoder on one thread ("fn8-video").
///
/// Each output tick encodes the newest captured frame, or repeats the last one, so the
/// stream has a constant frame rate. The tick number is the `pts`; the tick time is the
/// packet `time`.
pub struct VideoPipeline {
    stop: Arc<AtomicBool>,
    stop_event: Option<Arc<StopEvent>>,
    counters: Arc<Counters>,
    info: VideoStreamInfo,
    open_time: Duration,
    thread: Option<JoinHandle<Result<(), EncodeError>>>,
}

impl VideoPipeline {
    /// Opens the encoder, starts capture of `target` and the pipeline thread. Returns when
    /// the encoder is open and capture runs, or with the first error.
    pub fn start(
        device: &GpuDevice,
        target: CaptureTarget,
        cursor: bool,
        settings: &EncoderSettings,
        sink: Arc<dyn PacketSink>,
    ) -> Result<VideoPipeline, EncodeError> {
        Self::start_source(
            device,
            Source::Capture {
                target,
                cursor,
                min_update_interval_ratio: UpdateIntervalRatio::DEFAULT,
            },
            settings,
            sink,
            None,
        )
    }

    /// Like [`VideoPipeline::start`], with an explicit [`UpdateIntervalRatio`] for WGC
    /// `MinUpdateInterval` experiments.
    pub fn start_with_update_ratio(
        device: &GpuDevice,
        target: CaptureTarget,
        cursor: bool,
        min_update_interval_ratio: UpdateIntervalRatio,
        settings: &EncoderSettings,
        sink: Arc<dyn PacketSink>,
    ) -> Result<VideoPipeline, EncodeError> {
        Self::start_source(
            device,
            Source::Capture {
                target,
                cursor,
                min_update_interval_ratio,
            },
            settings,
            sink,
            None,
        )
    }

    /// Like [`VideoPipeline::start`], with a [`RegionTap`]: while the tap is on, the video
    /// thread copies its rectangle of a new frame 1 time in each tap interval and gives the
    /// pictures to the receiver of the tap. The tap can be on or off at the start.
    pub fn start_with_tap(
        device: &GpuDevice,
        target: CaptureTarget,
        cursor: bool,
        settings: &EncoderSettings,
        sink: Arc<dyn PacketSink>,
        tap: &RegionTap,
    ) -> Result<VideoPipeline, EncodeError> {
        let source = Source::Capture {
            target,
            cursor,
            min_update_interval_ratio: UpdateIntervalRatio::DEFAULT,
        };
        Self::start_source(device, source, settings, sink, Some(tap))
    }

    /// Like [`VideoPipeline::start`], but a [`SyntheticSource`] of `width` x `height` draws a
    /// new frame on every output tick instead of a screen capture. Tests use it: it needs no
    /// window and records nothing from the screen. The packet times are on the QPC clock.
    pub fn start_synthetic(
        device: &GpuDevice,
        width: u32,
        height: u32,
        mode: SyntheticMode,
        settings: &EncoderSettings,
        sink: Arc<dyn PacketSink>,
    ) -> Result<VideoPipeline, EncodeError> {
        let source = Source::Synthetic {
            width,
            height,
            mode,
        };
        Self::start_source(device, source, settings, sink, None)
    }

    /// Like [`VideoPipeline::start_synthetic`], with a [`RegionTap`] (see
    /// [`VideoPipeline::start_with_tap`]).
    pub fn start_synthetic_with_tap(
        device: &GpuDevice,
        width: u32,
        height: u32,
        mode: SyntheticMode,
        settings: &EncoderSettings,
        sink: Arc<dyn PacketSink>,
        tap: &RegionTap,
    ) -> Result<VideoPipeline, EncodeError> {
        let source = Source::Synthetic {
            width,
            height,
            mode,
        };
        Self::start_source(device, source, settings, sink, Some(tap))
    }

    fn start_source(
        device: &GpuDevice,
        source: Source,
        settings: &EncoderSettings,
        sink: Arc<dyn PacketSink>,
        tap: Option<&RegionTap>,
    ) -> Result<VideoPipeline, EncodeError> {
        let stop = Arc::new(AtomicBool::new(false));
        let stop_event = match StopEvent::new() {
            Ok(event) => Some(Arc::new(event)),
            Err(e) => {
                tracing::warn!(
                    "cannot create video stop event ({e}); falling back to thread sleep"
                );
                None
            }
        };
        let counters = Arc::new(Counters::default());
        let (ready_tx, ready_rx) = mpsc::channel();
        let device = device.clone();
        let settings = *settings;
        let thread_stop = Arc::clone(&stop);
        let thread_stop_event = stop_event.clone();
        let thread_counters = Arc::clone(&counters);
        let tap = tap.cloned();
        let thread = std::thread::Builder::new()
            .name("fn8-video".into())
            .spawn(move || {
                let setup = Setup::new(&device, source, &settings, &thread_counters);
                match setup {
                    Ok(setup) => {
                        let _ = ready_tx
                            .send(Ok((setup.encoder.stream_info(), setup.encoder.open_time())));
                        let tap = tap.map(|tap| TapRunner::new(&device, &tap));
                        let timer = PacerTimer::new(thread_stop_event);
                        setup.run(&thread_stop, &timer, &thread_counters, sink.as_ref(), tap)
                    }
                    Err(e) => {
                        let _ = ready_tx.send(Err(e));
                        Ok(())
                    }
                }
            })
            .map_err(|e| {
                EncodeError::InvalidSettings(format!("cannot start the video thread: {e}"))
            })?;
        match ready_rx.recv() {
            Ok(Ok((info, open_time))) => Ok(VideoPipeline {
                stop,
                stop_event,
                counters,
                info,
                open_time,
                thread: Some(thread),
            }),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(e)
            }
            Err(_) => {
                let _ = thread.join();
                Err(EncodeError::ThreadPanicked)
            }
        }
    }

    /// The stream description for the ring buffer and the muxer.
    pub fn stream_info(&self) -> &VideoStreamInfo {
        &self.info
    }

    /// How long the encoder open took.
    pub fn encoder_open_time(&self) -> Duration {
        self.open_time
    }

    /// The counters so far.
    pub fn stats(&self) -> PipelineStats {
        self.counters.snapshot()
    }

    /// False after the thread stopped on an error. [`VideoPipeline::stop`] returns the error.
    pub fn is_running(&self) -> bool {
        self.thread.as_ref().is_some_and(|t| !t.is_finished())
    }

    /// Stops capture, flushes the encoder into the sink and joins the thread.
    pub fn stop(mut self) -> Result<PipelineStats, EncodeError> {
        self.finish()?;
        Ok(self.counters.snapshot())
    }

    fn finish(&mut self) -> Result<(), EncodeError> {
        self.stop.store(true, Ordering::Release);
        if let Some(stop_event) = &self.stop_event {
            stop_event.signal();
        }
        match self.thread.take() {
            Some(thread) => thread.join().map_err(|_| EncodeError::ThreadPanicked)?,
            None => Ok(()),
        }
    }
}

impl Drop for VideoPipeline {
    fn drop(&mut self) {
        if let Err(e) = self.finish() {
            tracing::warn!("video pipeline stopped with an error: {e}");
        }
    }
}

/// A new frame for one tick: its texture and the size of the picture in it.
enum NewFrame {
    Captured(CapturedFrame),
    Synthetic {
        texture: ID3D11Texture2D,
        width: u32,
        height: u32,
    },
}

impl NewFrame {
    fn texture(&self) -> &ID3D11Texture2D {
        match self {
            NewFrame::Captured(frame) => frame.texture(),
            NewFrame::Synthetic { texture, .. } => texture,
        }
    }

    fn content_size(&self) -> (u32, u32) {
        match self {
            NewFrame::Captured(frame) => frame.content_size(),
            NewFrame::Synthetic { width, height, .. } => (*width, *height),
        }
    }
}

/// The frame input of the pipeline thread.
enum Input {
    Capture {
        pending: Arc<Mutex<Option<CapturedFrame>>>,
        pacer: Pacer,
        session: CaptureSession,
    },
    Synthetic {
        source: SyntheticSource,
        pacer: Pacer,
    },
}

impl Input {
    fn capture(
        device: &GpuDevice,
        target: CaptureTarget,
        cursor: bool,
        min_update_interval_ratio: UpdateIntervalRatio,
        fps: u32,
        counters: &Arc<Counters>,
    ) -> Result<Input, EncodeError> {
        let pending: Arc<Mutex<Option<CapturedFrame>>> = Arc::new(Mutex::new(None));
        // The pool starts at the target size, as in `CaptureSession::start`.
        let mut pool_size = target.source_size()?;
        let callback_pending = Arc::clone(&pending);
        let callback_counters = Arc::clone(counters);
        let session = CaptureSession::start(
            device,
            target,
            CaptureOptions {
                cursor,
                output_fps: fps,
                min_update_interval_ratio,
            },
            move |frame| {
                let content = frame.content_size();
                if content != pool_size && content.0 > 0 && content.1 > 0 {
                    pool_size = content;
                    callback_counters
                        .pool_recreated
                        .fetch_add(1, Ordering::Relaxed);
                }
                let replaced = {
                    let mut slot = callback_pending.lock().unwrap_or_else(|p| p.into_inner());
                    slot.replace(frame)
                };
                callback_counters.captured.fetch_add(1, Ordering::Relaxed);
                if replaced.is_some() {
                    callback_counters.dropped.fetch_add(1, Ordering::Relaxed);
                    // Drop the replaced frame (WinRT Close()) after releasing the mutex.
                    drop(replaced);
                }
            },
        )?;
        // Anchor the pacer after WinRT/WGC session startup so startup latency does not count
        // as missed ticks before the pacing loop begins.
        let pacer = Pacer::new(qpc_now(), fps);
        Ok(Input::Capture {
            pending,
            pacer,
            session,
        })
    }

    fn is_closed(&self) -> bool {
        match self {
            Input::Capture { session, .. } => session.is_closed(),
            Input::Synthetic { .. } => false,
        }
    }

    fn next_tick_time(&self) -> Ticks {
        match self {
            Input::Capture { pacer, .. } | Input::Synthetic { pacer, .. } => pacer.next_tick_time(),
        }
    }

    /// The tick at `now`, if one is due, and the new frame to encode on it.
    fn tick(&mut self, now: Ticks, counters: &Counters) -> Option<(Tick, Option<NewFrame>)> {
        match self {
            Input::Capture { pending, pacer, .. } => {
                if now < pacer.next_tick_time() {
                    return None;
                }
                let frame = pending.lock().unwrap_or_else(|p| p.into_inner()).take();
                if frame.is_some() {
                    pacer.on_frame();
                }
                let tick = pacer.on_tick(now)?;
                let frame = if tick.action == TickAction::New {
                    frame.map(NewFrame::Captured)
                } else {
                    None
                };
                Some((tick, frame))
            }
            Input::Synthetic { source, pacer } => {
                let tick = pacer.on_tick(now)?;
                let (width, height) = source.size();
                let texture = source.next_frame().clone();
                counters.captured.fetch_add(1, Ordering::Relaxed);
                // Mark the next tick as new as well: the source draws a frame on every tick.
                pacer.on_frame();
                Some((
                    tick,
                    Some(NewFrame::Synthetic {
                        texture,
                        width,
                        height,
                    }),
                ))
            }
        }
    }
}

struct Setup {
    encoder: VideoEncoder,
    converter: Nv12Converter,
    input: Input,
}

impl Setup {
    fn new(
        device: &GpuDevice,
        source: Source,
        settings: &EncoderSettings,
        counters: &Arc<Counters>,
    ) -> Result<Setup, EncodeError> {
        let encoder = VideoEncoder::open(device, settings)?;
        let output = settings.output;
        let converter = Nv12Converter::new(device, output.width, output.height)?;
        let input = match source {
            Source::Capture {
                target,
                cursor,
                min_update_interval_ratio,
            } => Input::capture(
                device,
                target,
                cursor,
                min_update_interval_ratio,
                output.fps,
                counters,
            )?,
            Source::Synthetic {
                width,
                height,
                mode,
            } => {
                let source = SyntheticSource::new(device, width, height, mode)?;
                let mut pacer = Pacer::new(qpc_now(), output.fps);
                pacer.on_frame();
                Input::Synthetic { source, pacer }
            }
        };
        Ok(Setup {
            encoder,
            converter,
            input,
        })
    }

    fn run(
        mut self,
        stop: &AtomicBool,
        timer: &PacerTimer,
        counters: &Counters,
        sink: &dyn PacketSink,
        mut tap: Option<TapRunner>,
    ) -> Result<(), EncodeError> {
        let mut last: Option<HwFrame> = None;
        while !stop.load(Ordering::Acquire) {
            if self.input.is_closed() {
                return Err(EncodeError::CaptureClosed);
            }
            let wait = self.input.next_tick_time() - qpc_now();
            if wait > Ticks::ZERO && timer.wait(wait) {
                break;
            }
            if stop.load(Ordering::Acquire) {
                break;
            }
            let Some((tick, frame)) = self.input.tick(qpc_now(), counters) else {
                continue;
            };
            counters.missed.fetch_add(tick.missed, Ordering::Relaxed);
            let pts = tick.index as i64;

            if let Some(frame) = frame {
                let (width, height) = frame.content_size();
                // The tap goes first: the Flush of its copy then submits only the copy, not
                // the blit of this tick.
                if let Some(tap) = tap.as_mut() {
                    tap.tick(tick.time, Some((frame.texture(), (width, height))));
                }
                if self.encoder.will_hold()
                    && let Some(hw) = last.as_mut()
                {
                    // Budget guard will repeat the last sent frame; release the captured frame
                    // immediately and skip allocating an NV12 pool frame and running the blit.
                    drop(frame);
                    let started = Instant::now();
                    self.encoder.encode(hw, pts, tick.time, sink)?;
                    counters.add_encode_time(started.elapsed());
                    counters.encoded.fetch_add(1, Ordering::Relaxed);
                } else {
                    let mut hw = self.encoder.get_frame()?;
                    self.converter.blit(
                        frame.texture(),
                        width,
                        height,
                        hw.texture(),
                        hw.index(),
                    )?;
                    // The blit and the copy of the tap are queued; WGC may reuse the buffer now.
                    drop(frame);
                    let started = Instant::now();
                    self.encoder.encode(&mut hw, pts, tick.time, sink)?;
                    counters.add_encode_time(started.elapsed());
                    counters.encoded.fetch_add(1, Ordering::Relaxed);
                    last = Some(hw);
                }
            } else {
                if let Some(tap) = tap.as_mut() {
                    tap.tick(tick.time, None);
                }
                if let Some(hw) = last.as_mut() {
                    let started = Instant::now();
                    self.encoder.encode(hw, pts, tick.time, sink)?;
                    counters.add_encode_time(started.elapsed());
                    counters.repeated.fetch_add(1, Ordering::Relaxed);
                }
            }
            counters
                .held
                .store(self.encoder.frames_held(), Ordering::Relaxed);
        }
        if let Some(tap) = tap.as_mut() {
            tap.finish();
        }
        drop(self.input);
        self.encoder.flush(sink)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pacer_timer_wakes_immediately_on_stop_event() {
        let stop = Arc::new(StopEvent::new().expect("create stop event"));
        let timer = PacerTimer::new(Some(Arc::clone(&stop)));
        assert!(timer.timer.is_some(), "high-resolution timer should open");
        let signaler = Arc::clone(&stop);
        let handle = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(20));
            signaler.signal();
        });
        let started = Instant::now();
        let stopped = timer.wait(Ticks::from_secs(5));
        let elapsed = started.elapsed();
        handle.join().unwrap();
        assert!(stopped, "stop event must wake wait");
        assert!(
            elapsed < Duration::from_millis(500),
            "stop wakeup took {elapsed:?}"
        );
    }

    #[test]
    fn pacer_timer_paces_60fps_and_144fps_without_missing_ticks() {
        let stop = Arc::new(StopEvent::new().expect("create stop event"));
        let timer = PacerTimer::new(Some(stop));
        assert!(timer.timer.is_some(), "high-resolution timer should open");

        for (fps, ticks) in [(60u32, 120u64), (144u32, 288u64)] {
            let mut pacer = Pacer::new(qpc_now(), fps);
            let mut missed = 0u64;
            let mut count = 0u64;
            while count < ticks {
                let wait = pacer.next_tick_time() - qpc_now();
                if wait > Ticks::ZERO {
                    assert!(!timer.wait(wait));
                }
                if let Some(tick) = pacer.on_tick(qpc_now()) {
                    missed += tick.missed;
                    count += 1;
                }
            }
            assert_eq!(missed, 0, "{fps} fps missed {missed} ticks");
        }
    }
}
