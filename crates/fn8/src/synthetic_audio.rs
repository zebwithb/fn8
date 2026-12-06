//! Test tones in real time, for `--synthetic` runs and tests: no live audio is read.
//!
//! Each source is a sine at about -12 dBFS: the game 440 Hz (stereo), Discord voice 1000 Hz
//! (stereo), music 1600 Hz (stereo), the microphone 2500 Hz (mono). The tones go through the
//! same mixer as the live capture ([`MultiStreamMixer`] with one group for each track), into
//! the clip and the separate tracks, never to a speaker.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use fn8_audio::{MultiStreamMixer, StreamId, TrackSink};
use fn8_capture::qpc_now;
use fn8_types::Ticks;
use fn8_types::media::{AudioChunk, AudioSink};
use fn8_types::tracks::TrackId;

/// Sample rate of the tones, the same as the live capture.
const SAMPLE_RATE: u32 = 48_000;
const CHANNELS: u16 = 2;
/// Frames in one chunk: 10 ms, the WASAPI period.
const CHUNK_FRAMES: u64 = 480;
/// About -12 dBFS.
const AMPLITUDE: f64 = 0.25;

/// The frequency of the game tone in Hz.
pub const GAME_HZ: f64 = 440.0;
/// The frequency of the Discord tone in Hz.
pub const DISCORD_HZ: f64 = 1_000.0;
/// The frequency of the music tone in Hz.
pub const MUSIC_HZ: f64 = 1_600.0;
/// The frequency of the microphone tone in Hz.
pub const MIC_HZ: f64 = 2_500.0;

/// The test sources next to the game tone, which is always on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SyntheticSources {
    /// A Discord voice tone.
    pub discord: bool,
    /// A music tone (the `Music` track, WP-A6).
    pub music: bool,
    /// A microphone tone.
    pub microphone: bool,
}

impl SyntheticSources {
    /// The tracks of these sources, in file order.
    pub fn tracks(self) -> Vec<TrackId> {
        TrackId::ALL
            .into_iter()
            .filter(|id| match id {
                TrackId::Game => true,
                TrackId::Discord => self.discord,
                TrackId::Music => self.music,
                TrackId::Mic => self.microphone,
            })
            .collect()
    }
}

/// The frequency of the tone of `id`.
fn tone_hz(id: TrackId) -> f64 {
    match id {
        TrackId::Game => GAME_HZ,
        TrackId::Discord => DISCORD_HZ,
        TrackId::Music => MUSIC_HZ,
        TrackId::Mic => MIC_HZ,
    }
}

/// Makes the tones in 10 ms steps and mixes them like the live capture: the mix into an
/// [`AudioSink`], each source on its own into a [`TrackSink`].
pub struct ToneMixer {
    start: Ticks,
    frame: u64,
    /// The track of each mixer stream, in file order.
    streams: Vec<(TrackId, StreamId)>,
    mixer: MultiStreamMixer,
    sink: Arc<dyn AudioSink>,
    tracks: Option<Arc<dyn TrackSink>>,
    out: Vec<AudioChunk>,
    track_out: Vec<Vec<AudioChunk>>,
    samples: Vec<f32>,
}

impl ToneMixer {
    /// The tones of `sources` from `start` on. Without `tracks`, only the mix.
    pub fn new(
        sources: SyntheticSources,
        start: Ticks,
        sink: Arc<dyn AudioSink>,
        tracks: Option<Arc<dyn TrackSink>>,
    ) -> ToneMixer {
        let ids = sources.tracks();
        let group_channels: Vec<u16> = if tracks.is_some() {
            ids.iter().map(|id| id.channels()).collect()
        } else {
            Vec::new()
        };
        let mut mixer =
            MultiStreamMixer::with_groups(SAMPLE_RATE, CHANNELS, start, &group_channels);
        let streams = ids
            .iter()
            .enumerate()
            .map(|(group, &id)| (id, mixer.add_stream_to_group(group)))
            .collect();
        ToneMixer {
            start,
            frame: 0,
            streams,
            mixer,
            track_out: vec![Vec::new(); group_channels.len()],
            sink,
            tracks,
            out: Vec::new(),
            samples: Vec::with_capacity(CHUNK_FRAMES as usize * usize::from(CHANNELS)),
        }
    }

    /// The tracks that this mixer gives to its [`TrackSink`], in file order.
    pub fn tracks(&self) -> Vec<TrackId> {
        if self.tracks.is_some() {
            self.streams.iter().map(|&(id, _)| id).collect()
        } else {
            Vec::new()
        }
    }

    /// The QPC time at which the next step is complete.
    pub fn next_due(&self) -> Ticks {
        frame_time(self.start, self.frame + CHUNK_FRAMES)
    }

    /// Mixes the next 10 ms of each tone and pushes the mix and the tracks.
    pub fn step(&mut self) {
        let time = frame_time(self.start, self.frame);
        for &(id, stream) in &self.streams {
            let channels = id.channels();
            self.samples.clear();
            for n in self.frame..self.frame + CHUNK_FRAMES {
                let phase = std::f64::consts::TAU * tone_hz(id) * n as f64 / f64::from(SAMPLE_RATE);
                let value = (AMPLITUDE * phase.sin()) as f32;
                self.samples
                    .extend(std::iter::repeat_n(value, usize::from(channels)));
            }
            self.mixer
                .push_samples(stream, time, &self.samples, channels);
        }
        self.frame += CHUNK_FRAMES;
        self.mixer.emit_until_split(
            frame_time(self.start, self.frame),
            &mut self.out,
            &mut self.track_out,
        );
        for chunk in self.out.drain(..) {
            self.sink.push(chunk);
        }
        if let Some(tracks) = &self.tracks {
            for (&(id, _), chunks) in self.streams.iter().zip(self.track_out.iter_mut()) {
                for chunk in chunks.drain(..) {
                    tracks.push(id, chunk);
                }
            }
        }
    }
}

/// The test tones on their own thread, pushed in real time as 10 ms chunks with QPC times.
pub struct SyntheticAudio {
    tracks: Vec<TrackId>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl SyntheticAudio {
    /// Starts the tone thread for `sources`: the mix into `sink`, and each source on its own
    /// into `tracks`.
    pub fn start(
        sources: SyntheticSources,
        sink: Arc<dyn AudioSink>,
        tracks: Option<Arc<dyn TrackSink>>,
    ) -> std::io::Result<SyntheticAudio> {
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = Arc::clone(&stop);
        let mut tones = ToneMixer::new(sources, qpc_now(), sink, tracks);
        let track_ids = tones.tracks();
        let thread = std::thread::Builder::new()
            .name("fn8-test-tone".into())
            .spawn(move || {
                while !thread_stop.load(Ordering::Acquire) {
                    let wait = tones.next_due() - qpc_now();
                    if wait > Ticks::ZERO {
                        std::thread::sleep(Duration::from_nanos(wait.0 as u64 * 100));
                    }
                    tones.step();
                }
            })?;
        Ok(SyntheticAudio {
            tracks: track_ids,
            stop,
            thread: Some(thread),
        })
    }

    /// The tracks that the tones give to their [`TrackSink`], in file order.
    pub fn tracks(&self) -> &[TrackId] {
        &self.tracks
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
