//! A test tone in real time, for `--synthetic` runs: no live audio is read.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use fn8_capture::qpc_now;
use fn8_types::Ticks;
use fn8_types::media::{AudioChunk, AudioSink};

/// Sample rate of the tone, the same as the live capture.
const SAMPLE_RATE: u32 = 48_000;
const CHANNELS: u16 = 2;
/// Frames in one chunk: 10 ms, the WASAPI period.
const CHUNK_FRAMES: u64 = 480;
const TONE_HZ: f64 = 440.0;
/// About -12 dBFS. The tone goes only into the clip file, never to a speaker.
const AMPLITUDE: f64 = 0.25;

/// A 440 Hz sine tone, pushed as 10 ms [`AudioChunk`]s with QPC times, on its own thread.
pub struct SyntheticAudio {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl SyntheticAudio {
    /// Starts the tone thread.
    pub fn start(sink: Arc<dyn AudioSink>) -> std::io::Result<SyntheticAudio> {
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = Arc::clone(&stop);
        let thread = std::thread::Builder::new()
            .name("fn8-test-tone".into())
            .spawn(move || run(&thread_stop, sink.as_ref()))?;
        Ok(SyntheticAudio {
            stop,
            thread: Some(thread),
        })
    }

    /// Stops the thread. The last chunk ends at the stop time.
    pub fn stop(mut self) {
        self.finish();
    }

    fn finish(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for SyntheticAudio {
    fn drop(&mut self) {
        self.finish();
    }
}

fn frame_time(start: Ticks, frame: u64) -> Ticks {
    start
        + Ticks(
            (i128::from(frame) * i128::from(Ticks::PER_SECOND) / i128::from(SAMPLE_RATE)) as i64,
        )
}

fn run(stop: &AtomicBool, sink: &dyn AudioSink) {
    let start = qpc_now();
    let mut frame = 0u64;
    while !stop.load(Ordering::Acquire) {
        let due = frame_time(start, frame + CHUNK_FRAMES);
        let wait = due - qpc_now();
        if wait > Ticks::ZERO {
            std::thread::sleep(Duration::from_nanos(wait.0 as u64 * 100));
        }
        let mut samples = Vec::with_capacity(CHUNK_FRAMES as usize * usize::from(CHANNELS));
        for n in frame..frame + CHUNK_FRAMES {
            let phase = std::f64::consts::TAU * TONE_HZ * n as f64 / f64::from(SAMPLE_RATE);
            let value = (AMPLITUDE * phase.sin()) as f32;
            samples.extend([value; CHANNELS as usize]);
        }
        sink.push(AudioChunk {
            time: frame_time(start, frame),
            sample_rate: SAMPLE_RATE,
            channels: CHANNELS,
            samples,
        });
        frame += CHUNK_FRAMES;
    }
}
