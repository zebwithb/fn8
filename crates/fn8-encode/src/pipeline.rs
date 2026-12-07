use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use fn8_capture::{
    CaptureOptions, CaptureSession, CaptureTarget, CapturedFrame, FrameDecision, GpuDevice,
    Nv12Converter, Pacer, SyntheticMode, SyntheticSource, Tick, TickAction, qpc_now,
};
use fn8_types::Ticks;
use fn8_types::media::{PacketSink, VideoStreamInfo};
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;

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

/// State that the WGC callback and the pipeline thread share.
struct Shared {
    pacer: Pacer,
    frame: Option<CapturedFrame>,
}

/// Where a [`VideoPipeline`] gets its frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    /// Windows.Graphics.Capture of a monitor or a window.
    Capture { target: CaptureTarget, cursor: bool },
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
            Source::Capture { target, cursor },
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
        let source = Source::Capture { target, cursor };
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
        let counters = Arc::new(Counters::default());
        let (ready_tx, ready_rx) = mpsc::channel();
        let device = device.clone();
        let settings = *settings;
        let thread_stop = Arc::clone(&stop);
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
                        setup.run(&thread_stop, &thread_counters, sink.as_ref(), tap)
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
        shared: Arc<Mutex<Shared>>,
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
        fps: u32,
        counters: &Arc<Counters>,
    ) -> Result<Input, EncodeError> {
        let shared = Arc::new(Mutex::new(Shared {
            pacer: Pacer::new(qpc_now(), fps),
            frame: None,
        }));
        // The pool starts at the target size, as in `CaptureSession::start`.
        let mut pool_size = target.source_size()?;
        let callback_shared = Arc::clone(&shared);
        let callback_counters = Arc::clone(counters);
        let session = CaptureSession::start(
            device,
            target,
            CaptureOptions {
                cursor,
                output_fps: fps,
            },
            move |frame| {
                let content = frame.content_size();
                if content != pool_size && content.0 > 0 && content.1 > 0 {
                    pool_size = content;
                    callback_counters
                        .pool_recreated
                        .fetch_add(1, Ordering::Relaxed);
                }
                let mut shared = callback_shared.lock().unwrap_or_else(|p| p.into_inner());
                callback_counters.captured.fetch_add(1, Ordering::Relaxed);
                if shared.pacer.on_frame() == FrameDecision::ReplacesPending {
                    callback_counters.dropped.fetch_add(1, Ordering::Relaxed);
                }
                // The replaced frame drops here and goes back to the WGC pool.
                shared.frame = Some(frame);
            },
        )?;
        Ok(Input::Capture { shared, session })
    }

    fn is_closed(&self) -> bool {
        match self {
            Input::Capture { session, .. } => session.is_closed(),
            Input::Synthetic { .. } => false,
        }
    }

    fn next_tick_time(&self) -> Ticks {
        match self {
            Input::Capture { shared, .. } => lock(shared).pacer.next_tick_time(),
            Input::Synthetic { pacer, .. } => pacer.next_tick_time(),
        }
    }

    /// The tick at `now`, if one is due, and the new frame to encode on it.
    fn tick(&mut self, now: Ticks, counters: &Counters) -> Option<(Tick, Option<NewFrame>)> {
        match self {
            Input::Capture { shared, .. } => {
                let mut shared = lock(shared);
                let tick = shared.pacer.on_tick(now)?;
                let frame = if tick.action == TickAction::New {
                    shared.frame.take().map(NewFrame::Captured)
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

fn lock(shared: &Mutex<Shared>) -> std::sync::MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(|p| p.into_inner())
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
            Source::Capture { target, cursor } => {
                Input::capture(device, target, cursor, output.fps, counters)?
            }
            Source::Synthetic {
                width,
                height,
                mode,
            } => {
                let mut pacer = Pacer::new(qpc_now(), output.fps);
                pacer.on_frame();
                Input::Synthetic {
                    source: SyntheticSource::new(device, width, height, mode)?,
                    pacer,
                }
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
            if wait > Ticks::ZERO {
                std::thread::sleep(Duration::from_nanos(wait.0 as u64 * 100));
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
                let mut hw = self.encoder.get_frame()?;
                self.converter
                    .blit(frame.texture(), width, height, hw.texture(), hw.index())?;
                // The blit and the copy of the tap are queued; WGC may reuse the buffer now.
                drop(frame);
                let started = Instant::now();
                self.encoder.encode(&mut hw, pts, tick.time, sink)?;
                counters.add_encode_time(started.elapsed());
                counters.encoded.fetch_add(1, Ordering::Relaxed);
                last = Some(hw);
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
        drop(self.input);
        self.encoder.flush(sink)
    }
}
