//! The sound of the player: a source that the app gives (the mix of the tracks with the
//! edits), an output (WASAPI, or a fake in tests), and a thread that moves the samples from
//! the source to the output. The output opens on the first play with sound, and the frames
//! that it played are the clock of the picture.

use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

use crossbeam_channel::{Receiver, Sender, TryRecvError};

use crate::PlayerError;
use crate::clock::{SoundClock, TimeSource};

/// The format of the samples: interleaved `f32` samples, `channels` for each frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SoundFormat {
    /// Frames for each second.
    pub sample_rate: u32,
    /// Samples for each frame.
    pub channels: u16,
}

/// The sound that plays with the picture. The app implements it: the mix of the tracks of
/// the clip with the edits. It runs on the sound thread of the player.
pub trait SoundSource: Send + 'static {
    /// The format of the samples that [`SoundSource::fill`] writes.
    fn format(&self) -> SoundFormat;
    /// Moves to clip time `seconds`. The next samples play the clip at `rate` (1.0 is the
    /// normal speed): one second of samples covers `rate` seconds of the clip.
    fn seek(&mut self, seconds: f64, rate: f64);
    /// Writes the next samples into `samples` (whole frames), and silence after the end.
    fn fill(&mut self, samples: &mut [f32]);
}

/// A sound device. [`WasapiOutput`] is the real one; tests use a fake.
pub trait SoundOutput: Send + 'static {
    /// Opens a stream for `format`. The player calls it on its sound thread, on the first
    /// play with sound.
    fn open(self: Box<Self>, format: SoundFormat) -> Result<Box<dyn SoundStream>, PlayerError>;
}

/// An open stream of a [`SoundOutput`]. It lives on the sound thread of the player.
pub trait SoundStream {
    /// Starts to play the written samples.
    fn start(&mut self) -> Result<(), PlayerError>;
    /// Stops and drops the samples that the device did not play.
    fn stop(&mut self) -> Result<(), PlayerError>;
    /// Waits at most `timeout` until the device takes samples. Returns the number of frames
    /// that it takes now (0 after a timeout).
    fn wait(&mut self, timeout: Duration) -> Result<usize, PlayerError>;
    /// Writes whole frames of interleaved samples.
    fn write(&mut self, samples: &[f32]) -> Result<(), PlayerError>;
    /// The frames that the device played since [`SoundOutput::open`]. Dropped samples do not
    /// count.
    fn played(&mut self) -> Result<u64, PlayerError>;
}

/// A command to the sound thread.
enum Command {
    /// Plays from clip time `seconds` at `rate`.
    Play { seconds: f64, rate: f64 },
    /// Stops at once.
    Pause,
}

/// The sound thread of a player.
pub(crate) struct SoundThread {
    commands: Option<Sender<Command>>,
    clock: Arc<SoundClock>,
    thread: Option<JoinHandle<()>>,
}

impl SoundThread {
    /// Starts the thread. It opens `output` on the first [`SoundThread::play`].
    pub(crate) fn spawn(
        source: Box<dyn SoundSource>,
        output: Box<dyn SoundOutput>,
        time: Arc<dyn TimeSource>,
    ) -> Self {
        let format = source.format();
        let clock = Arc::new(SoundClock::new(time, format.sample_rate));
        let (commands, rx) = crossbeam_channel::unbounded();
        let thread = {
            let clock = Arc::clone(&clock);
            std::thread::Builder::new()
                .name("fn8-player-sound".into())
                .spawn(move || {
                    if let Err(e) = run(source, output, &rx, &clock) {
                        tracing::warn!("player sound stopped: {e}");
                    }
                    clock.fail();
                })
                .ok()
        };
        if thread.is_none() {
            clock.fail();
        }
        Self {
            commands: Some(commands),
            clock,
            thread,
        }
    }

    /// The clock of the output.
    pub(crate) fn clock(&self) -> &Arc<SoundClock> {
        &self.clock
    }

    /// Plays from clip time `seconds` at `rate`; also a seek while it plays.
    pub(crate) fn play(&self, seconds: f64, rate: f64) {
        self.send(Command::Play { seconds, rate });
    }

    /// Stops the sound.
    pub(crate) fn pause(&self) {
        self.send(Command::Pause);
    }

    fn send(&self, command: Command) {
        if let Some(commands) = &self.commands {
            // A closed channel means that the thread stopped; the clock reports it.
            let _ = commands.send(command);
        }
    }
}

impl Drop for SoundThread {
    fn drop(&mut self) {
        // Closing the channel ends the thread.
        self.commands = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The longest wait for the device, so that a command never waits longer.
const WAIT: Duration = Duration::from_millis(50);

fn run(
    mut source: Box<dyn SoundSource>,
    output: Box<dyn SoundOutput>,
    commands: &Receiver<Command>,
    clock: &SoundClock,
) -> Result<(), PlayerError> {
    let format = source.format();
    let channels = usize::from(format.channels.max(1));
    let mut output = Some(output);
    let mut stream: Option<Box<dyn SoundStream>> = None;
    let mut playing = false;
    let mut samples = Vec::new();
    loop {
        let command = if playing {
            match commands.try_recv() {
                Ok(c) => Some(c),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => break,
            }
        } else {
            // Paused: wait for a command, with no timer.
            match commands.recv() {
                Ok(c) => Some(c),
                Err(_) => break,
            }
        };
        match command {
            Some(Command::Play { seconds, rate }) => {
                source.seek(seconds, rate);
                let s = match (&mut stream, output.take()) {
                    (Some(s), _) => s,
                    (None, Some(out)) => stream.insert(out.open(format)?),
                    (None, None) => break,
                };
                if playing {
                    // A seek while playing: drop the samples of the old position.
                    s.stop()?;
                }
                s.start()?;
                playing = true;
                clock.report(s.played()?, true);
            }
            Some(Command::Pause) => {
                if let Some(s) = stream.as_mut().filter(|_| playing) {
                    s.stop()?;
                    clock.report(s.played()?, false);
                }
                playing = false;
            }
            None => {}
        }
        if let Some(s) = stream.as_mut().filter(|_| playing) {
            let frames = s.wait(WAIT)?;
            if frames > 0 {
                samples.clear();
                samples.resize(frames * channels, 0.0);
                source.fill(&mut samples);
                s.write(&samples)?;
            }
            clock.report(s.played()?, true);
        }
    }
    if let Some(s) = stream.as_mut().filter(|_| playing) {
        s.stop()?;
    }
    Ok(())
}

/// The default sound device of Windows, in shared mode (WASAPI). The stream opens on the
/// first play with sound and closes with the player.
#[derive(Clone, Copy, Debug, Default)]
pub struct WasapiOutput;

impl SoundOutput for WasapiOutput {
    fn open(self: Box<Self>, format: SoundFormat) -> Result<Box<dyn SoundStream>, PlayerError> {
        wasapi_out::open(format)
    }
}

#[cfg(windows)]
mod wasapi_out {
    use std::time::Duration;

    use wasapi::{
        AudioClient, AudioRenderClient, DeviceEnumerator, Direction, Handle, SampleType,
        StreamMode, WaveFormat,
    };

    use super::{SoundFormat, SoundStream};
    use crate::PlayerError;

    /// The buffer of the stream: long enough that a busy PC (a game) does not starve it.
    /// The latency does not matter, because the picture follows the sound.
    const BUFFER_HNS: i64 = 400_000;

    fn err(e: impl std::fmt::Display) -> PlayerError {
        PlayerError::Sound(e.to_string())
    }

    pub(super) fn open(format: SoundFormat) -> Result<Box<dyn SoundStream>, PlayerError> {
        // The sound thread is a new thread; a second call returns an error that changes
        // nothing.
        let _ = wasapi::initialize_mta();
        let device = DeviceEnumerator::new()
            .map_err(err)?
            .get_default_device(Direction::Render)
            .map_err(err)?;
        let mut client = device.get_iaudioclient().map_err(err)?;
        let channels = usize::from(format.channels.max(1));
        let wave = WaveFormat::new(
            32,
            32,
            SampleType::Float,
            format.sample_rate as usize,
            channels,
            None,
        );
        let mode = StreamMode::EventsShared {
            autoconvert: true,
            buffer_duration_hns: BUFFER_HNS,
        };
        client
            .initialize_client(&wave, Direction::Render, mode, None)
            .map_err(err)?;
        let event = client.set_get_eventhandle().map_err(err)?;
        let render = client.get_audiorenderclient().map_err(err)?;
        Ok(Box::new(Stream {
            client,
            render,
            event,
            channels,
            written: 0,
            dropped: 0,
            bytes: Vec::new(),
        }))
    }

    struct Stream {
        client: AudioClient,
        render: AudioRenderClient,
        event: Handle,
        channels: usize,
        /// Frames written since the open.
        written: u64,
        /// Frames written and dropped by a stop.
        dropped: u64,
        bytes: Vec<u8>,
    }

    impl SoundStream for Stream {
        fn start(&mut self) -> Result<(), PlayerError> {
            self.client.start_stream().map_err(err)
        }

        fn stop(&mut self) -> Result<(), PlayerError> {
            self.client.stop_stream().map_err(err)?;
            let waiting = self.client.get_current_padding().map_err(err)?;
            self.client.reset_stream().map_err(err)?;
            self.dropped += u64::from(waiting);
            Ok(())
        }

        fn wait(&mut self, timeout: Duration) -> Result<usize, PlayerError> {
            let ms = u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX);
            if self.event.wait_for_event(ms).is_err() {
                return Ok(0);
            }
            Ok(self.client.get_available_space_in_frames().map_err(err)? as usize)
        }

        fn write(&mut self, samples: &[f32]) -> Result<(), PlayerError> {
            self.bytes.clear();
            self.bytes.reserve(samples.len() * 4);
            for v in samples {
                self.bytes.extend_from_slice(&v.to_le_bytes());
            }
            self.render
                .write_to_device(&self.bytes, None)
                .map_err(err)?;
            self.written += (samples.len() / self.channels) as u64;
            Ok(())
        }

        fn played(&mut self) -> Result<u64, PlayerError> {
            let waiting = u64::from(self.client.get_current_padding().map_err(err)?);
            Ok(self.written.saturating_sub(self.dropped + waiting))
        }
    }
}

#[cfg(not(windows))]
mod wasapi_out {
    use super::{SoundFormat, SoundStream};
    use crate::PlayerError;

    pub(super) fn open(_format: SoundFormat) -> Result<Box<dyn SoundStream>, PlayerError> {
        Err(PlayerError::Sound("WASAPI is a Windows API".into()))
    }
}

#[cfg(test)]
pub(crate) mod fake {
    //! A sound output that takes the samples at the speed of a time source.

    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Arc, Mutex, PoisonError};
    use std::time::Duration;

    use super::{SoundFormat, SoundOutput, SoundSource, SoundStream};
    use crate::PlayerError;
    use crate::clock::TimeSource;

    /// What the fake device saw.
    #[derive(Default)]
    pub(crate) struct Log {
        /// Opens of the stream.
        pub(crate) opens: AtomicU64,
        /// Frames written.
        pub(crate) frames: AtomicU64,
        /// The first sample of each write.
        pub(crate) firsts: Mutex<Vec<f32>>,
    }

    /// A device whose played frames run `speed` times as fast as `time`.
    pub(crate) struct FakeOutput {
        pub(crate) time: Arc<dyn TimeSource>,
        pub(crate) speed: f64,
        pub(crate) log: Arc<Log>,
    }

    impl SoundOutput for FakeOutput {
        fn open(self: Box<Self>, format: SoundFormat) -> Result<Box<dyn SoundStream>, PlayerError> {
            self.log.opens.fetch_add(1, Ordering::Relaxed);
            Ok(Box::new(FakeStream {
                rate: f64::from(format.sample_rate),
                channels: usize::from(format.channels),
                base: 0,
                started: None,
                written: 0,
                time: self.time,
                speed: self.speed,
                log: self.log,
            }))
        }
    }

    struct FakeStream {
        rate: f64,
        channels: usize,
        /// Frames played before the last start.
        base: u64,
        /// The time of the last start, while it runs.
        started: Option<f64>,
        written: u64,
        time: Arc<dyn TimeSource>,
        speed: f64,
        log: Arc<Log>,
    }

    /// The device holds this many frames ahead.
    const BUFFER: u64 = 960;

    impl FakeStream {
        fn now_played(&self) -> u64 {
            self.started.map_or(self.base, |t| {
                let run = ((self.time.now() - t) * self.rate * self.speed) as u64;
                (self.base + run).min(self.written)
            })
        }
    }

    impl SoundStream for FakeStream {
        fn start(&mut self) -> Result<(), PlayerError> {
            self.started = Some(self.time.now());
            Ok(())
        }

        fn stop(&mut self) -> Result<(), PlayerError> {
            self.base = self.now_played();
            self.written = self.base;
            self.started = None;
            Ok(())
        }

        fn wait(&mut self, _timeout: Duration) -> Result<usize, PlayerError> {
            std::thread::sleep(Duration::from_millis(1));
            let space = (self.now_played() + BUFFER).saturating_sub(self.written);
            Ok(space as usize)
        }

        fn write(&mut self, samples: &[f32]) -> Result<(), PlayerError> {
            let frames = (samples.len() / self.channels) as u64;
            self.written += frames;
            self.log.frames.fetch_add(frames, Ordering::Relaxed);
            if let Some(first) = samples.first() {
                self.log
                    .firsts
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(*first);
            }
            Ok(())
        }

        fn played(&mut self) -> Result<u64, PlayerError> {
            Ok(self.now_played())
        }
    }

    /// A source whose sample value is the clip time of the last seek.
    pub(crate) struct MarkSource {
        pub(crate) format: SoundFormat,
        pub(crate) at: f32,
    }

    impl SoundSource for MarkSource {
        fn format(&self) -> SoundFormat {
            self.format
        }

        fn seek(&mut self, seconds: f64, _rate: f64) {
            self.at = seconds as f32;
        }

        fn fill(&mut self, samples: &mut [f32]) {
            samples.fill(self.at);
        }
    }
}
