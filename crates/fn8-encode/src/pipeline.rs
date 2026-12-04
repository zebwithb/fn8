use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use fn8_capture::{
    CaptureOptions, CaptureSession, CaptureTarget, CapturedFrame, FrameDecision, GpuDevice,
    Nv12Converter, Pacer, TickAction, qpc_now,
};
use fn8_types::Ticks;
use fn8_types::media::{PacketSink, VideoStreamInfo};

use crate::{EncodeError, EncoderSettings, HwFrame, NvencEncoder};

/// Counters of a running [`VideoPipeline`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PipelineStats {
    /// Frames that Windows.Graphics.Capture delivered.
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
    /// of a new one (content that NVENC cannot compress enough). They are also counted in
    /// `frames_encoded` or `frames_repeated`.
    pub frames_held: u64,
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

/// Capture, pacer, converter and encoder on one thread ("fn8-video").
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
        let stop = Arc::new(AtomicBool::new(false));
        let counters = Arc::new(Counters::default());
        let (ready_tx, ready_rx) = mpsc::channel();
        let device = device.clone();
        let settings = *settings;
        let thread_stop = Arc::clone(&stop);
        let thread_counters = Arc::clone(&counters);
        let thread = std::thread::Builder::new()
            .name("fn8-video".into())
            .spawn(move || {
                let setup = Setup::new(&device, target, cursor, &settings, &thread_counters);
                match setup {
                    Ok(setup) => {
                        let _ = ready_tx
                            .send(Ok((setup.encoder.stream_info(), setup.encoder.open_time())));
                        setup.run(&thread_stop, &thread_counters, sink.as_ref())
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

struct Setup {
    encoder: NvencEncoder,
    converter: Nv12Converter,
    shared: Arc<Mutex<Shared>>,
    session: CaptureSession,
}

impl Setup {
    fn new(
        device: &GpuDevice,
        target: CaptureTarget,
        cursor: bool,
        settings: &EncoderSettings,
        counters: &Arc<Counters>,
    ) -> Result<Setup, EncodeError> {
        let encoder = NvencEncoder::open(device, settings)?;
        let output = settings.output;
        let converter = Nv12Converter::new(device, output.width, output.height)?;
        let shared = Arc::new(Mutex::new(Shared {
            pacer: Pacer::new(qpc_now(), output.fps),
            frame: None,
        }));
        let callback_shared = Arc::clone(&shared);
        let callback_counters = Arc::clone(counters);
        let session = CaptureSession::start(
            device,
            target,
            CaptureOptions {
                cursor,
                output_fps: output.fps,
            },
            move |frame| {
                let mut shared = callback_shared.lock().unwrap_or_else(|p| p.into_inner());
                callback_counters.captured.fetch_add(1, Ordering::Relaxed);
                if shared.pacer.on_frame() == FrameDecision::ReplacesPending {
                    callback_counters.dropped.fetch_add(1, Ordering::Relaxed);
                }
                // The replaced frame drops here and goes back to the WGC pool.
                shared.frame = Some(frame);
            },
        )?;
        Ok(Setup {
            encoder,
            converter,
            shared,
            session,
        })
    }

    fn run(
        mut self,
        stop: &AtomicBool,
        counters: &Counters,
        sink: &dyn PacketSink,
    ) -> Result<(), EncodeError> {
        let mut last: Option<HwFrame> = None;
        while !stop.load(Ordering::Acquire) {
            if self.session.is_closed() {
                return Err(EncodeError::CaptureClosed);
            }
            let next = self.lock_shared().pacer.next_tick_time();
            let wait = next - qpc_now();
            if wait > Ticks::ZERO {
                std::thread::sleep(Duration::from_nanos(wait.0 as u64 * 100));
            }
            let (tick, frame) = {
                let mut shared = self.lock_shared();
                let tick = shared.pacer.on_tick(qpc_now());
                let frame = match tick {
                    Some(t) if t.action == TickAction::New => shared.frame.take(),
                    _ => None,
                };
                (tick, frame)
            };
            let Some(tick) = tick else { continue };
            counters.missed.fetch_add(tick.missed, Ordering::Relaxed);
            let pts = tick.index as i64;

            if let Some(frame) = frame {
                let mut hw = self.encoder.get_frame()?;
                let (width, height) = frame.content_size();
                self.converter
                    .blit(frame.texture(), width, height, hw.texture(), hw.index())?;
                // The blit is queued; WGC may reuse the buffer now.
                drop(frame);
                let started = Instant::now();
                self.encoder.encode(&mut hw, pts, tick.time, sink)?;
                counters.add_encode_time(started.elapsed());
                counters.encoded.fetch_add(1, Ordering::Relaxed);
                last = Some(hw);
            } else if let Some(hw) = last.as_mut() {
                let started = Instant::now();
                self.encoder.encode(hw, pts, tick.time, sink)?;
                counters.add_encode_time(started.elapsed());
                counters.repeated.fetch_add(1, Ordering::Relaxed);
            }
            counters
                .held
                .store(self.encoder.frames_held(), Ordering::Relaxed);
        }
        drop(self.session);
        self.encoder.flush(sink)
    }

    fn lock_shared(&self) -> std::sync::MutexGuard<'_, Shared> {
        self.shared.lock().unwrap_or_else(|p| p.into_inner())
    }
}
